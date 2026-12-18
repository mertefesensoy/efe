//! Stage G3b2 (decisions 181 and 192–196): lists and generic enums carry
//! their type arguments from construction, and where a value of a type not
//! fully known statically meets a typed parameter, `let`, field or return,
//! a check compares what it carries, at the same cost at any size.

mod common;

use std::time::{Duration, Instant};

use common::{error, outcome, run};
use efe_interp::Options;

/// A function that hides its argument's type: what it returns is untyped.
const U: &str = "fn u(x) -> _ {\n    x\n}\n\n";

fn with_u(rest: &str) -> String {
    format!("{U}{rest}")
}

#[test]
fn the_named_cases_fail_at_the_call() {
    // Decision 196's named cases, from untyped code.
    let e = error(&with_u(
        "fn same[type T](a: T, b: T) -> T {\n    a\n}\n\nfn main() {\n    print(same(u(1), u(\"a\")));\n}\n",
    ));
    assert!(
        e.starts_with(
            "runtime error: `same`'s `T` is `{integer}` from its first argument but `str` from its second\n  --> t.efe:10:11"
        ),
        "{e}"
    );
    let e = error(&with_u(
        "fn count[type K](xs: list[K]) -> i64 where K: key {\n    len(xs)\n}\n\nfn main() {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 1.5);\n    print(count(xs));\n}\n",
    ));
    assert!(
        e.starts_with(
            "runtime error: `count`'s `K` is `{float}` from its first argument, which isn't `key`\n"
        ),
        "{e}"
    );
    let e = error(&with_u(
        "fn get(o: Option[i64]) -> i64 {\n    match o {\n        Option.Some(v) => v,\n        Option.None => 0,\n    }\n}\n\nfn wrap(x) -> _ {\n    Option.Some(v: x)\n}\n\nfn main() {\n    print(get(wrap(5)));\n    print(get(wrap(\"five\")));\n}\n",
    ));
    assert!(
        e.starts_with(
            "runtime error: argument `o` of `get` should be `Option[i64]`, but it is `Option[str]`\n  --> t.efe:18:11"
        ),
        "{e}"
    );
}

#[test]
fn the_typed_arguments_seed_the_binding() {
    // Decision 195: `same(x, u)` with `x: i64` checks `u` against `i64`.
    let e = error(&with_u(
        "fn same[type T](a: T, b: T) -> T {\n    a\n}\n\nfn main() {\n    let x: i64 = 3;\n    print(same(x, u(\"a\")));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: `same`'s `T` is `i64` from its first argument but `str` from its second\n"),
        "{e}"
    );
    // A weak literal takes the type it meets, as typed `same(1_u8, 1)`
    // does: no clash, in either order.
    let src = with_u(
        "fn same[type T](a: T, b: T) -> T {\n    a\n}\n\nfn main() {\n    print(same(1_u8, 1), same(u(1_u8), u(1)), same(u(1), u(2_u8)));\n}\n",
    );
    assert_eq!(run(&src), "1 1 1\n");
}

#[test]
fn every_boundary_checks_what_a_value_carries() {
    let header = "struct Names {\n    xs: list[str];\n}\n\nfn firsts(xs: list[str]) -> str {\n    xs[0]\n}\n\nfn names(x) -> list[str] {\n    u(x)\n}\n\n";
    let ok = with_u(&format!(
        "{header}fn main() {{\n    let a: list[str] = u([\"a\"]);\n    let n = Names(xs: u([\"b\"]));\n    print(firsts(u([\"c\"])), a, n.xs, names([\"d\"]));\n}}\n"
    ));
    assert_eq!(run(&ok), "c [\"a\"] [\"b\"] [\"d\"]\n");
    let ints =
        "{\n        let mut xs: _ = u([\"a\"]);\n        xs = [];\n        push(xs, 1)\n    }";
    for (body, want) in [
        (
            format!("print(firsts(u({ints})));"),
            "runtime error: argument `xs` of `firsts` should be `list[str]`, but it is `list[{integer}]`\n",
        ),
        (
            format!("let a: list[str] = u({ints});"),
            "runtime error: this value should be `list[str]`, but it is `list[{integer}]`\n",
        ),
        (
            format!("let n = Names(xs: u({ints}));"),
            "runtime error: this field's value should be `list[str]`, but it is `list[{integer}]`\n",
        ),
        (
            format!("print(names({ints}));"),
            "runtime error: the returned value should be `list[str]`, but it is `list[{integer}]`\n",
        ),
    ] {
        let e = error(&with_u(&format!("{header}fn main() {{\n    {body}\n}}\n")));
        assert!(e.starts_with(want), "{body}\n{e}");
    }
}

#[test]
fn a_list_holds_one_kind_element_type_and_rank() {
    // Decision 193: a change that brings a different kind, element type or
    // rank is an error where it happens.
    for (change, want) in [
        (
            "push(xs, \"a\")",
            "runtime error: `push` can't put a `str` in a `list[{integer}]`\n",
        ),
        (
            "insert(xs, 0, true)",
            "runtime error: `insert` can't put a `bool` in a `list[{integer}]`\n",
        ),
        (
            "concat(xs, [\"b\"])",
            "runtime error: `concat` can't join a `list[{integer}]` and a `list[str]`\n",
        ),
    ] {
        let e = error(&with_u(&format!(
            "fn main() {{\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 1);\n    xs = {change};\n}}\n"
        )));
        assert!(e.starts_with(want), "{change}\n{e}");
    }
    // Weak integers take a float type: no clash, the list becomes `f32`.
    let src = with_u(
        "fn main() {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 1);\n    xs = insert(xs, 0, 1.5_f32);\n    print(xs);\n}\n",
    );
    assert_eq!(run(&src), "[1.5, 1]\n");
    let e = error(&with_u(
        "fn main() {\n    let mut xs: _ = u([\"a\"]);\n    xs[0] = 2;\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: `xs[i] = …` can't put a `{integer}` in a `list[str]`\n"),
        "{e}"
    );
    let e = error(&with_u(
        "fn mix(a, b) -> _ {\n    [a, b]\n}\n\nfn main() {\n    let xs = mix(\"a\", [\"b\"]);\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: a list can't hold both `str` and `list[str]`\n"),
        "{e}"
    );
    // A typed list keeps its element type: an untyped helper can't add to
    // it what it doesn't hold.
    let e = error(&with_u(
        "fn add(xs, x) -> _ {\n    push(xs, x)\n}\n\nfn main() {\n    let xs: list[i64] = [1, 2];\n    let ys = add(xs, \"three\");\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: `push` can't put a `str` in a `list[i64]`\n"),
        "{e}"
    );
}

#[test]
fn sizes_that_differ_widen_and_are_left_to_the_item_reads() {
    // Decision 193: a list of variable-length sequences is normal; a typed
    // parameter with a size variable checks element type and rank only.
    // `pair` ties the list's sizes to `y`'s through `N`.
    let pair = "fn pair(xs: list[tensor[i64; N]], y: tensor[i64; N]) -> i64 {\n    len(xs)\n}\n\nfn seqs(a, b) -> _ {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, a);\n    xs = push(xs, b);\n    xs\n}\n\n";
    let main = |a: &str, b: &str, y: &str| {
        with_u(&format!(
            "{pair}fn main() {{\n    print(pair(seqs({a}, {b}), {y}));\n}}\n"
        ))
    };
    // Sizes that differ widen to `_`: dtype and rank are checked, sizes
    // left to the item reads, so any `y` passes.
    assert_eq!(run(&main("[1, 2]", "[3, 4, 5]", "[9]")), "2\n");
    // Sizes the list knows bind `N`: `y` must agree.
    assert_eq!(run(&main("[1, 2, 3]", "[4, 5, 6]", "[7, 8, 9]")), "2\n");
    let e = error(&main("[1, 2, 3]", "[4, 5, 6]", "[7, 8]"));
    assert!(
        e.starts_with("runtime error: argument `y` of `pair` should be"),
        "{e}"
    );
    // A different element type still fails at the call, a different rank
    // at the change.
    let e = error(&main("[1, 2]", "[1.5]", "[9]"));
    assert!(
        e.starts_with(
            "runtime error: argument `xs` of `pair` should be `list[tensor[i64; N]]`, but it is `list[tensor[{float}; _]]`\n"
        ),
        "{e}"
    );
    let e = error(&main("[1, 2]", "[[1]]", "[9]"));
    assert!(e.starts_with("runtime error: `push` can't put a `tensor[{integer}; 1, 1]` in a `list[tensor[{integer}; 2]]`\n"), "{e}");
}

#[test]
fn what_nothing_has_fixed_passes() {
    // `[]` and `Option.None` built where nothing fixed their type carry an
    // unknown one, which any boundary takes; later items fill it in.
    let src = with_u(
        "fn n(xs: list[i64]) -> i64 {\n    len(xs)\n}\n\nfn get(o: Option[str]) -> str {\n    match o {\n        Option.Some(v) => v,\n        Option.None => \"none\",\n    }\n}\n\nfn none(x) -> _ {\n    Option.None\n}\n\nfn main() {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    print(n(xs), get(none(1)));\n}\n",
    );
    assert_eq!(run(&src), "0 none\n");
}

#[test]
fn building_an_inconsistent_generic_enum_is_an_error() {
    // Decision 181: in untyped code a generic enum takes its arguments from
    // its fields.
    let e = error(&with_u(
        "enum Two[type T] {\n    Both(a: T, b: T),\n}\n\nfn both(a, b) -> _ {\n    Two.Both(a: a, b: b)\n}\n\nfn main() {\n    print(both(1, 2));\n    print(both(1, \"x\"));\n}\n",
    ));
    assert!(
        e.starts_with("1\n") || e.contains("runtime error: `Two.Both`'s `T` is `{integer}` from field `a` but `str` from field `b`\n"),
        "{e}"
    );
}

#[test]
fn a_check_walks_a_deep_type_and_a_deep_list_still_works() {
    // 250 levels of `list[…]` built by untyped code reach a typed
    // parameter: the check walks the type, not the items.
    let ty = format!("{}str{}", "list[".repeat(250), "]".repeat(250));
    let src = with_u(&format!(
        "fn depth(x: {ty}) -> i64 {{\n    1\n}}\n\nfn deep(n) -> _ {{\n    let mut l: _ = u([\"a\"]);\n    for i in 0..n {{\n        l = [l];\n    }}\n    l\n}}\n\nfn main() {{\n    print(depth(deep(249)));\n}}\n"
    ));
    assert_eq!(run(&src), "1\n");
    let e = error(&src.replace("deep(249)", "deep(248)"));
    assert!(e.contains("argument `x` of `depth` should be"), "{e}");
    // A list a million deep carries a type a million deep: built, compared
    // and dropped in constant stack (decision 183's acceptance still holds).
    let src = with_u(
        "fn deep(n) -> _ {\n    let mut l: _ = u([\"a\"]);\n    for i in 0..n {\n        l = [l];\n    }\n    l\n}\n\nfn main() {\n    let a = deep(1000000);\n    let b = deep(1000000);\n    print(a == b, len([a, b]));\n}\n",
    );
    assert_eq!(run(&src), "true 2\n");
}

#[test]
fn typed_code_emits_no_check_and_a_typed_push_shares_one_node() {
    // Decision 192: a call of typed values emits nothing; pushing values
    // built at one site compares their carried type by pointer.
    let src = "fn add(xs: list[Option[i64]], i: i64) -> list[Option[i64]] {\n    push(xs, Option.Some(v: i))\n}\n\nfn main() {\n    let mut xs: list[Option[i64]] = [];\n    for i in 0..N {\n        xs = add(xs, i);\n    }\n    print(len(xs));\n}\n";
    let small_src = src.replace('N', "10");
    let ir = efe_ir::lower_source(&small_src)
        .map(|m| efe_ir::print(&m, &small_src))
        .expect("lowers");
    assert!(!ir.contains("check"), "{ir}");
    let time = |n: usize| {
        let t = Instant::now();
        let (out, stats) =
            outcome(&src.replace('N', &n.to_string()), &Options::default()).expect("runs");
        assert_eq!(out, format!("{n}\n"));
        assert_eq!(stats.copies, 0);
        t.elapsed()
    };
    let (small, big) = (time(20_000), time(80_000));
    assert!(
        big < small * 8 + Duration::from_millis(200),
        "80000 took {big:?}, 20000 took {small:?}: not linear"
    );
}

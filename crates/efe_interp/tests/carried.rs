//! Stage G3b2 (decisions 181 and 192–196): lists and generic enums carry
//! their type arguments from construction, and where a value of a type not
//! fully known statically meets a typed parameter, `let`, field or return,
//! a check compares what it carries, at the same cost at any size.

mod common;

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
    // Since decision 197 the earlier weak `1` converts too, as typed code's
    // `[1.5, 1]` in a `list[f32]` holds `1.0`.
    assert_eq!(run(&src), "[1.5, 1.0]\n");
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
    // That it costs the same at any length is `work.rs`'s test: comparing
    // the items again would allocate and copy nothing.
    let (out, stats) = outcome(&src.replace('N', "80000"), &Options::default()).expect("runs");
    assert_eq!(out, "80000\n");
    assert_eq!(stats.copies, 0);
}

/// An untyped list of `n` weak numbers, each a literal `7` (a loop
/// variable is a typed `i64`, so it wouldn't be weak).
const WEAK: &str = "fn weak(n) -> _ {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    for i in 0..n {\n        xs = push(xs, 7);\n    }\n    xs\n}\n\n";

#[test]
fn typed_push_settles_a_list_built_by_generic_code() {
    // The empty list carries an unknown element. The first push must
    // settle it even when both operands have concrete static types.
    let src = with_u(
        r#"fn fresh[type T]() -> list[T] {
    []
}

fn main() {
    let mut xs: list[i64] = fresh();
    xs = push(xs, 1);
    let ys = push(u(xs), "oops");
    print(ys);
}
"#,
    );
    let e = error(&src);
    assert!(
        e.contains("`push` can't put a `str` in a `list[i64]`"),
        "{e}"
    );
}

#[test]
fn weak_numbers_convert_at_the_change() {
    // Decision 197: an item joining a list of known element type takes it;
    // one it can't hold fails at the change, naming the item and value.
    let e = error(&with_u(
        "fn f(xs: list[u8], x) -> list[u8] {\n    push(xs, x)\n}\n\nfn main() {\n    print(f([1_u8, 2_u8, 3_u8], 300));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: this item can't become `u8`: can't convert 300 to `u8`, which holds 0 to 255\n --> t.efe:6:5"),
        "{e}"
    );
    // So does one that joins a list whose type only its items say.
    let e = error(&with_u(
        "fn main() {\n    let xs: list[u8] = [1, 2, 3];\n    let ys: _ = u(xs);\n    print(push(ys, 300));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: item 3 is 300, and `u8` holds only 0 to 255\n --> t.efe:"),
        "{e}"
    );
    // A list whose type turns known converts its earlier weak items once;
    // a weak field takes the type its sibling fixed.
    let src = with_u(
        "enum Two[type T] {\n    Both(a: T, b: T),\n}\n\nfn both(a, b) -> _ {\n    Two.Both(a: a, b: b)\n}\n\nfn main() {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 1);\n    xs = push(xs, 2.5_f32);\n    print(xs, both(1, 2.5_f32));\n}\n",
    );
    assert_eq!(run(&src), "[1.0, 2.5] Two.Both(a: 1.0, b: 2.5)\n");
}

#[test]
fn weak_numbers_convert_once_at_a_typed_boundary() {
    // Decision 197's error names the item and its value.
    let e = error(&with_u(&format!(
        "{WEAK}fn g(xs: list[u8]) -> i64 {{\n    len(xs)\n}}\n\nfn main() {{\n    let mut xs = weak(3);\n    xs = push(xs, 300);\n    print(g(xs));\n}}\n"
    )));
    assert!(
        e.starts_with("runtime error: item 3 is 300, and `u8` holds only 0 to 255\n"),
        "{e}"
    );
    // A generic struct's weak list, and a weak number at a type variable a
    // typed argument bound.
    let e = error(&with_u(
        "struct Box[type T] {\n    v: T;\n}\n\nfn boxed(x) -> _ {\n    Box(v: x)\n}\n\nfn same[type T](a: T, b: T) -> i64 {\n    1\n}\n\nfn main() {\n    print(same(Box(v: 5_u8), u(boxed(7))));\n    print(same(Box(v: 5_u8), u(boxed(300))));\n}\n",
    ));
    assert!(
        e.starts_with(
            "runtime error: argument `b` of `same` can't become `Box[u8]`: field `v` is 300, and `u8` holds only 0 to 255\n  --> t.efe:19:11"
        ),
        "{e}"
    );
    // Condition 4: a weak float rounds once to the target, as typed code
    // rounds its literal: through `f32` first would give 1.0.
    let src = with_u(
        "fn h(xs: list[f16]) -> list[f16] {\n    xs\n}\n\nfn main() {\n    let typed: list[f16] = [1.0004882812509095];\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 1.0004882812509095);\n    print(typed, h(xs), f16(f32(1.0004882812509095)));\n}\n",
    );
    assert_eq!(run(&src), "[1.001] [1.001] 1.0\n");
}

#[test]
fn a_weak_list_a_million_deep_passes_a_typed_boundary() {
    // Decision 197's acceptance: nothing converts by recursion. The list's
    // innermost item is weak, so every level carries a weak type.
    let src = with_u(
        "fn outer(x: list[list[str]]) -> i64 {\n    len(x)\n}\n\nfn top(x: list[str]) -> i64 {\n    len(x)\n}\n\nfn deep(n) -> _ {\n    let mut l: _ = u([\"a\"]);\n    l = [];\n    l = push(l, 7);\n    for i in 0..n {\n        l = [l];\n    }\n    l\n}\n\nfn takes(x) -> _ {\n    outer(x)\n}\n\nfn main() {\n    let l = deep(1000000);\n    print(len(l));\n    print(takes(l));\n}\n",
    );
    let e = error(&src);
    assert!(
        e.starts_with("1\n") || e.contains("argument `x` of `outer` should be"),
        "{e}"
    );
    // A boundary that knows nothing about the numbers converts nothing.
    let src = with_u(
        "fn any_list[type T](x: list[T]) -> i64 {\n    len(x)\n}\n\nfn deep(n) -> _ {\n    let mut l: _ = u([\"a\"]);\n    l = [];\n    l = push(l, 7);\n    for i in 0..n {\n        l = [l];\n    }\n    l\n}\n\nfn main() {\n    print(any_list(deep(1000000)));\n}\n",
    );
    assert_eq!(run(&src), "1\n");
}

/// An untyped list of integers, where `list[str]` is declared below.
const NUMS: &str = "fn nums() -> _ {\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    xs = push(xs, 7);\n    xs\n}\n\n";

#[test]
fn calls_and_fields_found_by_name_are_checked_too() {
    // A layer's method has a `check.call`; a method or a field found by
    // name, of a value whose type wasn't known statically, is checked where
    // the interpreter finds it.
    let layer =
        "layer L {\n    fn count(self, xs: list[str]) -> i64 {\n        len(xs)\n    }\n}\n\n";
    for (body, want) in [
        (
            "    let l = L();\n    print(l.count(nums()));",
            "runtime error: argument `xs` of `L.count` should be `list[str]`, but it is `list[{integer}]`\n",
        ),
        (
            "    print(go(L()));",
            "runtime error: argument `xs` of `L.count` should be `list[str]`, but it is `list[{integer}]`\n",
        ),
        (
            "    print(set(S(xs: [\"a\"])));",
            "runtime error: field `xs` of `S` should be `list[str]`, but it is `list[{integer}]`\n",
        ),
    ] {
        let e = error(&with_u(&format!(
            "{NUMS}{layer}fn go(l) -> _ {{\n    l.count(nums())\n}}\n\nstruct S {{\n    xs: list[str];\n}}\n\nfn set(s) -> _ {{\n    let mut t = s;\n    t.xs = nums();\n    t\n}}\n\nfn main() {{\n{body}\n}}\n"
        )));
        assert!(e.starts_with(want), "{body}\n{e}");
    }
}

#[test]
fn a_type_variable_binds_one_size() {
    // Typed `same(zeros(2), zeros(3))` is a compile error: a type variable
    // is one type, so its binding doesn't widen sizes as a list's does.
    let e = error(&with_u(
        "fn same[type T](a: T, b: T) -> i64 {\n    1\n}\n\nfn main() {\n    print(same(zeros(2), u(zeros(3))));\n}\n",
    ));
    assert!(
        e.starts_with(
            "runtime error: `same`'s `T` is `tensor[{float}; 2]` from its first argument but `tensor[{float}; 3]` from its second\n"
        ),
        "{e}"
    );
}

#[test]
fn a_weak_number_takes_only_a_type_of_its_kind() {
    // As typed code refuses `let b: bool = 300;` and `let n: i64 = 2.5;`.
    for (body, want) in [
        (
            "    let b: bool = u(300);",
            "runtime error: this value should be `bool`, but it is `{integer}`\n",
        ),
        (
            "    let n: i64 = u(2.5);",
            "runtime error: this value should be `i64`, but it is `{float}`\n",
        ),
    ] {
        let e = error(&with_u(&format!("fn main() {{\n{body}\n}}\n")));
        assert!(e.starts_with(want), "{body}\n{e}");
    }
    assert_eq!(
        run(&with_u(
            "fn main() {\n    let f: f32 = u(7);\n    let k: u8 = u(7);\n    print(f, k);\n}\n"
        )),
        "7.0 7\n"
    );
}

/// Decision 252 (b): a list whose size the checker left open carries what an
/// annotated one does. It used to carry nothing, so the first program ran on
/// where the second, with the same IR text, stopped.
#[test]
fn a_size_left_open_is_carried_as_unknown() {
    let program = |make: &str| {
        format!(
            "fn sized(xs: list[tensor[f32; N]], y: tensor[f32; N]) -> i64 {{ len(xs) }}
             fn want(xs: list[str]) -> i64 {{ len(xs) }}
             fn id(u) -> _ {{ u }}
             fn main() {{ {make} print(sized(e, ones(3))); print(want(id(e))); }}"
        )
    };
    for make in ["let e = [];", "let e: list[tensor[f32; _]] = [];"] {
        let e = common::error(&program(make));
        assert!(
            e.starts_with(
                "runtime error: argument `xs` of `want` should be `list[str]`, but it is `list[tensor[f32; _]]`"
            ),
            "{make}\n{e}"
        );
    }
}

/// A generic call converts its untyped arguments to the type the call settles
/// on (decision 268), whichever argument settles it. They used to go in as
/// they were, so a `u8` of 200 added to itself printed 400.
#[test]
fn a_generic_call_converts_what_it_is_given() {
    let head = "fn pick[type T](a: T, b: T) -> T {\n    b\n}\n\nfn either(a: tensor[E; 2], b: tensor[E; 2]) -> tensor[E; 2] {\n    b\n}\n\nlayer L {\n    param w: tensor[f32; 2];\n    fn pick[type T](self, a: T, b: T) -> T {\n        b\n    }\n}\n\n";
    let go = |body: &str, arg: &str| {
        with_u(&format!(
            "{head}fn go(v) {{\n    let m: map[str, u8] = [:];\n    let x: u8 = 1;\n    {body}\n}}\n\nfn main() {{\n    go({arg});\n}}\n"
        ))
    };
    for body in [
        "let y = get_or(m, \"z\", v); print(y + y);",
        "let y = pick(x, v); print(y + y);",
        "let y = L(w: ones(2)).pick(x, v); print(y + y);",
        "let y = u(L(w: ones(2))).pick(x, v); print(y + y);",
        "let mut n = m; n[\"k\"] = get_or(n, \"k\", v) + 0; print(n[\"k\"] + n[\"k\"]);",
    ] {
        assert_eq!(run(&go(body, "7")), "14\n", "{body}");
        let e = error(&go(body, "200"));
        assert!(e.contains("`+` overflows `u8`"), "{body}: {e}");
    }
    // One that can't is the call's error, naming the argument and the type.
    let e = error(&go("print(pick(x, v));", "300"));
    assert!(
        e.starts_with(
            "runtime error: argument `b` of `pick` can't become `u8`: can't convert 300 to `u8`"
        ),
        "{e}"
    );
    let e = error(&go("print(get_or(m, \"z\", v));", "300"));
    assert!(
        e.starts_with("runtime error: argument `d` of `get_or` can't become `u8`"),
        "{e}"
    );
    // An element type too, whichever side has it.
    for body in ["either(f64(ones(2)), v)", "either(v, f64(ones(2))) + v"] {
        let src = go(
            &format!("let r: tensor[f64; 2] = {body}; print(r);"),
            "[1.5, 2.5]",
        );
        run(&src);
    }
    // Only untyped arguments: they stay as they are, and nothing claims more.
    assert_eq!(run(&go("print(pick(v, v), pick(v, 0.5));", "2")), "2 0.5\n");
}

/// An argument whose type is known in part meets a type variable as an untyped
/// one does. `list[str]` came back from a call printed `list[i64]`.
#[test]
fn a_partly_typed_argument_is_checked_at_the_call() {
    let head = "fn add[type T](l: list[T], x: T) -> list[T] {\n    push(l, x)\n}\n\nfn cast[type T](x) -> T {\n    x\n}\n\n";
    let go = |body: &str| {
        error(&with_u(&format!(
            "{head}fn go(m: map[str, list[i64]], k: list, l: list[tensor[f32; 2]], v: tensor[f32; _], d: tensor[f32]) {{\n    {body}\n}}\n\nfn main() {{\n    go([:], u([\"a\"]), [], ones(3), ones(2, 2));\n}}\n"
        )))
    };
    let e = go("print(get_or(m, \"z\", k));");
    assert!(
        e.starts_with("runtime error: `get_or`'s `V` is `list[i64]` from its first argument but `list[str]` from its third\n")
            || e.starts_with("runtime error: argument `d` of `get_or`"),
        "{e}"
    );
    let e = go("let n = push(l, ones(2)); print(add(n, v));");
    assert!(e.starts_with("runtime error: `add`'s `T` is `tensor[f32; 2]` from its first argument but `tensor[f32; 3]` from its second\n"), "{e}");
    let e = go("let n = push(l, ones(2)); print(add(n, d));");
    assert!(e.contains("`tensor[f32; 2, 2]` from its second"), "{e}");
    // A result only its context types.
    let e = go("let n: i64 = cast(k); print(n);");
    assert!(
        e.starts_with("runtime error: this value should be `i64`, but it is `list`\n"),
        "{e}"
    );
}

/// The order of a call's arguments doesn't matter: an untyped literal takes
/// the type of an untyped argument beside it, which `two(7, u)` refused.
#[test]
fn a_literal_takes_the_type_of_an_untyped_argument() {
    let src = |e: &str, u: &str| {
        with_u(&format!(
            "fn two(x: tensor[E], y: tensor[E]) -> tensor[E] {{\n    y\n}}\n\nfn pair[type A](x: A, y: A) -> A {{\n    y\n}}\n\nfn go(u) {{\n    print({e});\n}}\n\nfn main() {{\n    go(u({u}));\n}}\n"
        ))
    };
    for (e, u, want) in [
        ("two(7, u)", "1.5_f64", "1.5"),
        ("two(u, 7)", "1.5_f64", "7.0"),
        ("two(0.5, u)", "f16(2.0)", "2.0"),
        ("two([1, 2], u)", "f64([1.5, 2.5])", "[1.5, 2.5]"),
        ("pair(7, u)", "1.5_f64", "1.5"),
        ("pair(u, 7)", "1.5_f64", "7.0"),
        ("two(7, u)", "8", "8"),
    ] {
        assert_eq!(run(&src(e, u)), format!("{want}\n"), "{e}, {u}");
    }
    // One that can't become it names what the other settled.
    for (e, name) in [("two(u, 0.5)", "y"), ("two(0.5, u)", "x")] {
        let got = error(&src(e, "3_i64"));
        assert!(
            got.starts_with(&format!(
                "runtime error: argument `{name}` of `two` should be `tensor[E]` (with E = i64), but it is `{{float}}`\n"
            )),
            "{e}: {got}"
        );
    }
}

/// A bound on an element type holds for untyped callers too, of a function and
/// of a method, also one found by name (decision 255).
#[test]
fn a_bound_on_an_element_type_holds_for_untyped_values() {
    let head = "layer L {\n    param w: tensor[f32; 1] = ones(1);\n    fn m(self, x: tensor[E; ..S]) -> tensor[E; ..S] where E: float {\n        x * 0.5\n    }\n}\n\nfn half(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float {\n    x * 0.5\n}\n\nfn pick(x: tensor[f32; _], i: tensor[I; _]) -> f32 where I: int {\n    x[i[0]]\n}\n\nfn twice(x: tensor[E; ..S]) -> tensor[E; ..S] where E: number {\n    x + x\n}\n\nfn two(x: tensor[E], y: tensor[E]) -> tensor[E] {\n    y\n}\n\n";
    let src = |e: &str, u: &str| {
        with_u(&format!(
            "{head}fn go(l: L, k, u) {{\n    print({e});\n}}\n\nfn main() {{\n    go(L(), u(L()), u({u}));\n}}\n"
        ))
    };
    for (e, u, want) in [
        (
            "half(u)",
            "1_i64",
            "`half`'s `E` is `i64` from its first argument, which isn't `float`",
        ),
        (
            "half(u)",
            "true",
            "`half`'s `E` is `bool` from its first argument, which isn't `float`",
        ),
        (
            "l.m(u)",
            "1_i64",
            "`L.m`'s `E` is `i64` from its second argument, which isn't `float`",
        ),
        (
            "k.m(u)",
            "1_i64",
            "`L.m`'s `E` is `i64` from its second argument, which isn't `float`",
        ),
        (
            "pick(ones(3), u)",
            "[0.5]",
            "`pick`'s `I` is `{float}` from its second argument, which isn't `int`",
        ),
        (
            "twice(u)",
            "true",
            "`twice`'s `E` is `bool` from its first argument, which isn't `number`",
        ),
        (
            "finite(u)",
            "1_i64",
            "`finite` needs a float element type, but this is `i64`",
        ),
        // The type another argument settled is named.
        (
            "two(u, 0.5)",
            "3_i64",
            "argument `y` of `two` should be `tensor[E]` (with E = i64), but it is `{float}`",
        ),
        (
            "two(0.5, u)",
            "3_i64",
            "argument `x` of `two` should be `tensor[E]` (with E = i64), but it is `{float}`",
        ),
    ] {
        let got = error(&src(e, u));
        assert!(
            got.starts_with(&format!("runtime error: {want}\n")),
            "{e}, {u}: {got}"
        );
    }
    for (e, u, want) in [
        ("half(u)", "f16(1.0)", "0.5"),
        ("half(u)", "0.5", "0.25"),
        // An untyped integer becomes a float, as in typed code.
        ("half(u)", "7", "3.5"),
        ("k.m(u)", "f16([1.0, 3.0])", "[0.5, 1.5]"),
        ("twice(u)", "3_u8", "6"),
        // The order of the arguments doesn't matter.
        ("two(7, u)", "1.5_f64", "1.5"),
        ("two(u, 7)", "1.5_f64", "7.0"),
    ] {
        assert_eq!(run(&src(e, u)), format!("{want}\n"), "{e}, {u}");
    }
}

/// A struct's or enum's `where` clause holds where a value is built or
/// written, not only where it later meets a typed place (decision 263).
#[test]
fn a_where_clause_holds_where_a_value_is_built_or_written() {
    let head = "struct S[type K] where K: key {\n    k: K;\n    n: i64;\n}\n\nstruct W[type T] where T: eq {\n    l: list[T];\n}\n\nenum E[type K] where K: key {\n    One(k: K),\n    Two(a: K, b: K),\n    None,\n}\n\nlayer L {\n    param w: tensor[f32; 1] = ones(1);\n}\n\n";
    let src = |body: &str, u: &str| {
        with_u(&format!(
            "{head}fn go(s, u, n) {{\n    {body}\n}}\n\nfn main() {{\n    go(u(S(k: 1, n: 0)), u({u}), u(E.None));\n}}\n"
        ))
    };
    for (body, u, want) in [
        (
            "print(S(k: u, n: 1));",
            "1.5",
            "`S`'s `K` is `{float}`, which isn't `key`",
        ),
        (
            "print(S(k: u, n: 1));",
            "f16(ones(2))",
            "`S`'s `K` is `tensor[f16; 2]`, which isn't `key`",
        ),
        (
            "print(W(l: [u]));",
            "L()",
            "`W`'s `T` is `L`, which isn't `eq`",
        ),
        (
            "let mut t = s; t.k = u; print(t);",
            "f32(1.5)",
            "`S`'s `K` is `f32`, which isn't `key`",
        ),
        (
            "print(E.One(k: u));",
            "1.5",
            "`E`'s `K` is `{float}`, which isn't `key`",
        ),
        (
            "print(E.Two(a: u, b: u));",
            "[1.5_f64, 2.0]",
            "`E`'s `K` is `tensor[f64; 2]`, which isn't `key`",
        ),
    ] {
        let got = error(&src(body, u));
        assert!(
            got.starts_with(&format!("runtime error: {want}\n")),
            "{body}, {u}: {got}"
        );
    }
    for (body, u, want) in [
        ("print(S(k: u, n: 1));", "\"a\"", "S(k: \"a\", n: 1)"),
        ("print(W(l: [u]));", "1.5", "W(l: [1.5])"),
        (
            "let mut t = s; t.k = u; t.n = 3; print(t);",
            "7",
            "S(k: 7, n: 3)",
        ),
        ("print(E.One(k: u), n);", "true", "E.One(k: true) E.None"),
    ] {
        assert_eq!(run(&src(body, u)), format!("{want}\n"), "{body}, {u}");
    }
}

/// An item of the wrong type, its size included, stops where it enters, and the
/// message says what it is there: an item, a key, a value or a field (decision
/// 265). `push(l, u)` let a size-3 tensor into a list of size 2.
#[test]
fn an_item_of_another_type_stops_where_it_enters() {
    let src = |body: &str, u: &str| {
        with_u(&format!(
            "enum Two[type T] {{\n    Two(a: T, b: T),\n}}\n\nfn go(l: list[tensor[f32; 2]], m: map[str, tensor[f32; 2]], n: list[u8], u) {{\n    let mut l = l;\n    let mut m = m;\n    {body}\n}}\n\nfn main() {{\n    go([ones(2)], [\"a\": ones(2)], [1], u({u}));\n}}\n"
        ))
    };
    let size = "should be `tensor[f32; 2]`, but it is `tensor[f32; 3]`";
    for (body, u, want) in [
        ("print(push(l, u));", "ones(3)", format!("this item {size}")),
        (
            "print(insert(l, 0, u));",
            "ones(3)",
            format!("this item {size}"),
        ),
        (
            "print(concat(l, u));",
            "[\"x\"]",
            "this list should be `list[tensor[f32; 2]]`, but it is `list[str]`".to_owned(),
        ),
        (
            "l[0] = u; print(l);",
            "ones(3)",
            format!("this item {size}"),
        ),
        (
            "m[\"a\"] = u; print(m);",
            "ones(3)",
            format!("this value {size}"),
        ),
        (
            "m[u] = ones(2); print(m);",
            "1",
            "this key should be `str`, but it is `{integer}`".to_owned(),
        ),
        (
            "let k: map[str, tensor[f32; 2]] = [\"a\": u]; print(k);",
            "ones(3)",
            format!("this value {size}"),
        ),
        (
            "let k: map[str, tensor[f32; 2]] = [u: ones(2)]; print(k);",
            "1",
            "this key should be `str`, but it is `{integer}`".to_owned(),
        ),
        (
            "let k: list[tensor[f32; 2]] = [ones(2), u]; print(k);",
            "ones(3)",
            format!("this item {size}"),
        ),
        (
            "print(Two.Two(a: ones(2), b: u));",
            "ones(3)",
            format!("field `b` of `Two.Two` {size}"),
        ),
        (
            "if true { l = push(l, u); } print(l);",
            "\"a\"",
            "this item should be `tensor[f32; 2]`, but it is `str`".to_owned(),
        ),
        (
            "print(push(n, u));",
            "300",
            "this item can't become `u8`: can't convert 300 to `u8`, which holds 0 to 255"
                .to_owned(),
        ),
    ] {
        let got = error(&src(body, u)).replace("tensor[{float}; 3]`\n", "tensor[f32; 3]`\n");
        assert!(
            got.starts_with(&format!("runtime error: {want}\n")),
            "{body}: {got}"
        );
    }
    for (body, u, want) in [
        ("print(push(l, u));", "ones(2)", "[[1.0, 1.0], [1.0, 1.0]]"),
        ("print(concat(l, u));", "[]", "[[1.0, 1.0]]"),
        ("print(push(n, u));", "3", "[1, 3]"),
    ] {
        assert_eq!(run(&src(body, u)), format!("{want}\n"), "{body}");
    }
}

/// An enum built from a value of open size carries the value's own, so an
/// annotation that names the size stops another one.
#[test]
fn an_enum_carries_the_sizes_of_its_values() {
    let src = |ty: &str, e: &str, n: usize| {
        format!(
            "fn some(x: tensor[f32; _]) -> Option[tensor[f32; _]] {{\n    Option.Some(v: x)\n}}\n\nfn go(x: tensor[f32; _]) {{\n    let o: {ty} = {e};\n    print(o);\n}}\n\nfn main() {{\n    go(ones({n}));\n}}\n"
        )
    };
    for (ty, e) in [
        ("Option[tensor[f32; 2]]", "Option.Some(v: x)"),
        ("Option[tensor[f32; 2]]", "some(x)"),
        ("Result[tensor[f32; 2], str]", "Result.Ok(v: x)"),
    ] {
        run(&src(ty, e, 2));
        let got = error(&src(ty, e, 3));
        assert!(
            got.contains(&format!("should be `{}", &ty[..3]))
                || got.contains("should be `tensor[f32; 2]`"),
            "{e}: {got}"
        );
    }
}

/// A constructor remembers the last sizes it saw, and only those: other sizes,
/// another element type or an untyped number give the enum its own type.
#[test]
fn a_constructor_s_sizes_change_with_its_values() {
    let src = with_u(
        "fn some(x: tensor[f32; _]) -> Option[tensor[f32; _]] {\n    Option.Some(v: x)\n}\n\nfn two(l: Option[tensor[f32; 2]]) {\n    print(l);\n}\n\nfn main() {\n    for n in [2, 2, 3, 2] {\n        let o = some(ones(n));\n        if n == 2 {\n            two(u(o));\n        } else {\n            two(u(o));\n        }\n    }\n}\n",
    );
    let e = error(&src);
    assert!(
        e.starts_with("runtime error: argument `l` of `two` should be `Option[tensor[f32; 2]]`, but it is `Option[tensor[f32; 3]]`\n"),
        "{e}"
    );
}

/// What `struct Q[N]` programs share: a list of `Q`s of one size, or of two.
const SIZED: &str = "struct Q[N] { a: tensor[f32; N]; }
struct Batch[N, type T] { x: list[tensor[f32; N]]; tag: T; }
fn u(x) -> _ { x }
fn q2() -> Q[2] { Q(a: ones(2)) }
fn q3() -> Q[3] { Q(a: ones(3)) }
fn r2() -> list[tensor[f32; 2]] { [ones(2)] }
fn r3() -> list[tensor[f32; 3]] { [ones(3)] }
fn twos(l: list[Q[2]]) -> i64 { len(l) }
fn keyed(m: map[str, Q[2]]) -> i64 { len(m) }
fn some(o: Option[Q[2]]) -> i64 { match o { Option.Some(v) => len(v.a), Option.None => 0 } }
fn batches(l: list[Batch[2, i64]]) -> i64 { len(l) }
";

#[test]
fn a_struct_carries_its_sizes() {
    // Decision 272: the boundary sees the sizes of the structs inside.
    let main = |call: &str| format!("{SIZED}fn main() {{ print({call}); }}\n");
    for (call, out) in [
        ("twos(u([q2(), q2()]))", "2\n"),
        ("keyed(u([\"a\": q2()]))", "1\n"),
        ("some(u(Option.Some(v: q2())))", "2\n"),
        ("some(u(Option.None))", "0\n"),
        // Sizes that differ widen, as a tensor's do, and pass.
        ("twos(u(push(u([q2()]), q3())))", "2\n"),
        ("batches(u([Batch(x: r2(), tag: 1)]))", "1\n"),
        // Nothing in it says a size yet.
        ("batches(u([Batch(x: [], tag: 1)]))", "1\n"),
    ] {
        assert_eq!(run(&main(call)), out, "{call}");
    }
    for (call, want, got) in [
        (
            "twos(u([q3()]))",
            "argument `l` of `twos` should be `list[Q[2]]`",
            "list[Q[3]]",
        ),
        (
            "keyed(u([\"a\": q3()]))",
            "argument `m` of `keyed` should be `map[str, Q[2]]`",
            "map[str, Q[3]]",
        ),
        (
            "some(u(Option.Some(v: q3())))",
            "argument `o` of `some` should be `Option[Q[2]]`",
            "Option[Q[3]]",
        ),
        // The size comes from what the list inside carries.
        (
            "batches(u([Batch(x: r3(), tag: 1)]))",
            "argument `l` of `batches` should be `list[Batch[2, i64]]`",
            "list[Batch[3, i64]]",
        ),
    ] {
        let e = error(&main(call));
        let want = format!("runtime error: {want}, but it is `{got}`\n");
        assert!(e.starts_with(&want), "{call}\n{e}");
    }
}

#[test]
fn fields_of_one_type_whose_sizes_are_open_may_differ() {
    // Typed code that says `_` for a size promises nothing about it.
    let src = "enum Two[type T] { Of(a: T, b: T), No }
struct Both[type T] { a: T; b: T; }
fn u(x) -> _ { x }
fn go(x: tensor[f32; _], y: tensor[f32; _]) {
    print(Two.Of(a: x, b: y), Both(a: x, b: y));
    print(u([Two.Of(a: x, b: y)]), u([Both(a: x, b: y)]));
}
fn main() { go(ones(1), ones(2)); }
";
    assert_eq!(
        run(src),
        "Two.Of(a: [1.0], b: [1.0, 1.0]) Both(a: [1.0], b: [1.0, 1.0])\n\
         [Two.Of(a: [1.0], b: [1.0, 1.0])] [Both(a: [1.0], b: [1.0, 1.0])]\n"
    );
    // Where nothing says what `T` is, one enum still has one size for it.
    let e = error(
        "enum Two[type T] { Of(a: T, b: T), No }
fn u(x) -> _ { x }
fn main() { print(Two.Of(a: u(ones(1)), b: u(ones(2)))); }
",
    );
    assert!(e.contains("`Two.Of`'s `T` is"), "{e}");
}

#[test]
fn a_type_parameter_is_what_the_arguments_made_it() {
    // An untyped value that a generic function gives out as its `T` used to
    // pass whatever it was: the call printed `i64` and held a text.
    let decls = "struct S[type T] { a: T; b: T; }
fn u(x) -> _ { x }
fn pick[type T](a: T, x) -> T { x }
fn put[type T](a: T, x) -> T { let mut y = a; y = x; y }
fn both[type T](a: T, x) -> S[T] { S(a: a, b: x) }
fn add[type T](l: list[T], x) -> list[T] { push(l, x) }
fn cast[type T](x) -> T { x }
fn two[type T](x, y) -> list[T] { let l: list[T] = [x, y]; l }
";
    let main = |body: &str| format!("{decls}fn main() {{ {body} }}\n");
    for (body, out) in [
        (
            "print(pick(1_i64, u(2_i64)), put(\"a\", u(\"b\")));",
            "2 b\n",
        ),
        // An untyped number takes the type, as an argument does.
        (
            "let x = pick(200_u8, u(7)); print(x, x + 200 - 200);",
            "7 7\n",
        ),
        (
            "print(both(1_i64, u(2)), add([1.5_f32], u(2)));",
            "S(a: 1, b: 2) [1.5, 2.0]\n",
        ),
        // Only the context says what `T` is: the first value does.
        ("let n: i64 = cast(u(3)); print(n);", "3\n"),
        ("let l: list[i64] = two(u(1), u(2)); print(l);", "[1, 2]\n"),
    ] {
        assert_eq!(run(&main(body)), out, "{body}");
    }
    for (body, want) in [
        (
            "print(pick(1_i64, u(\"s\")));",
            "the returned value should be `T` (with T = i64), but it is `str`",
        ),
        (
            "print(put(1_i64, u(2.5)));",
            "this value should be `T` (with T = i64), but it is `{float}`",
        ),
        (
            "print(both(1_i64, u(true)));",
            "this field's value should be `T` (with T = i64), but it is `bool`",
        ),
        (
            "print(add([1_i64], u(\"s\")));",
            "this item should be `T` (with T = i64), but it is `str`",
        ),
        (
            "print(pick(1_u8, u(300)));",
            "the returned value can't become `u8`: can't convert 300 to `u8`",
        ),
        (
            "let l: list[i64] = two(u(1_i64), u(\"s\"));",
            "this item should be `T` (with T = i64), but it is `str`",
        ),
    ] {
        let e = error(&main(body));
        assert!(
            e.starts_with(&format!("runtime error: {want}")),
            "{body}\n{e}"
        );
    }
}

#[test]
fn a_struct_s_fields_agree_on_a_type_parameter() {
    // As an enum's do (decision 193). A list of `S[i64]` could hold one whose
    // second field was a text, and reading it printed `i64`.
    let decls = "struct S[type T] { a: T; b: T; }
struct M[type T] { m: map[str, T]; x: T; }
fn u(x) -> _ { x }
fn sum2(l: list[S[i64]]) -> i64 { l[0].a + l[0].b }
fn bytes_of(l: list[S[u8]]) -> u8 { l[0].a + l[0].b }
";
    let main = |body: &str| format!("{decls}fn main() {{ {body} }}\n");
    for (body, out) in [
        ("print(sum2(u([S(a: u(1_i64), b: u(2_i64))])));", "3\n"),
        // An untyped number takes the other field's type.
        ("print(bytes_of(u([S(a: u(1), b: u(2_u8))])));", "3\n"),
        (
            "let mut s: _ = u(S(a: 1_u8, b: 2_u8)); s.b = u(3); print(bytes_of(u([s])));",
            "4\n",
        ),
        // Sizes may differ.
        (
            "print(S(a: u(ones(1)), b: u(ones(2))));",
            "S(a: [1.0], b: [1.0, 1.0])\n",
        ),
        (
            "print(M(m: u([\"k\": 1_u8]), x: u(2)));",
            "M(m: [\"k\": 1], x: 2)\n",
        ),
    ] {
        assert_eq!(run(&main(body)), out, "{body}");
    }
    for (body, want) in [
        (
            "print(S(a: u(1_i64), b: u(\"s\")));",
            "`S`'s `T` is `i64` from field `a` but `str` from field `b`",
        ),
        (
            "print(M(m: u([\"k\": 1_u8]), x: u(\"s\")));",
            "`M`'s `T` is `u8` from field `m` but `str` from field `x`",
        ),
        (
            "print(S(a: u(ones(1)), b: u(ones(1, 1))));",
            "`S`'s `T` is `tensor[{float}; 1]` from field `a` but `tensor[{float}; 1, 1]` from field `b`",
        ),
        // A write by name, and one of a value whose type isn't known.
        (
            "let mut s: _ = u(S(a: 1_i64, b: 2_i64)); s.b = \"s\"; print(s);",
            "`S`'s `T` is `i64` from field `a` but `str` from field `b`",
        ),
        (
            "let mut s = S(a: u(1_i64), b: u(2_i64)); s.b = u(\"s\"); print(s);",
            "`S`'s `T` is `i64` from field `a` but `str` from field `b`",
        ),
        (
            "print(S(a: u(1_u8), b: u(300)));",
            "field `b` is 300, and `u8` holds only 0 to 255",
        ),
    ] {
        let e = error(&main(body));
        assert!(
            e.starts_with(&format!("runtime error: {want}")),
            "{body}\n{e}"
        );
    }
}

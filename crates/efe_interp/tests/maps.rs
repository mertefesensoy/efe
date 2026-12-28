//! Stage G3c (decisions 163, 164, 168, 200–207): maps when the program
//! runs: insertion order, the map functions, errors naming the key, the
//! types maps carry, and their cost.

mod common;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{error, outcome, run};
use efe_interp::Options;

/// Held by the tests that build a million of something, so they never run beside
/// each other.
static HEAVY: Mutex<()> = Mutex::new(());

fn heavy() -> std::sync::MutexGuard<'static, ()> {
    HEAVY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A function that hides its argument's type: what it returns is untyped.
const U: &str = "fn u(x) -> _ {\n    x\n}\n\n";

fn with_u(rest: &str) -> String {
    format!("{U}{rest}")
}

#[test]
fn a_map_keeps_insertion_order() {
    // Decision 163: a replaced key keeps its place; a key removed and
    // inserted again goes to the end.
    let src = "fn main() {\n    let mut m = [\"b\": 1, \"a\": 2, \"c\": 3];\n    m[\"a\"] = 20;\n    m = remove(m, \"b\");\n    m[\"b\"] = 10;\n    m[\"d\"] = 4;\n    print(m, keys(m), values(m), len(m));\n}\n";
    assert_eq!(
        run(src),
        "[\"a\": 20, \"c\": 3, \"b\": 10, \"d\": 4] [\"a\", \"c\", \"b\", \"d\"] [20, 3, 10, 4] 4\n"
    );
}

#[test]
fn the_map_functions() {
    let src = "fn main() {\n    let m = [1: \"one\", 2: \"two\"];\n    let e: map[str, i64] = [:];\n    print(get(m, 1), get(m, 3), has(m, 2), has(m, 3), get_or(m, 3, \"none\"), e, len(e));\n}\n";
    assert_eq!(
        run(src),
        "Option.Some(v: \"one\") Option.None true false none [:] 0\n"
    );
}

#[test]
fn removals_keep_order_and_lookups_right() {
    // The delete path: tombstones in the table, holes in the entries, and
    // compaction once holes outnumber both the live entries and 8. 5,000
    // inserts, 3,333 removals, 1,667 inserted again; then one key removed
    // and inserted again 20,000 times.
    let src = "fn main() {\n    let mut m: map[i64, i64] = [:];\n    for i in 0..5000 {\n        m[i] = i;\n    }\n    for i in 0..5000 {\n        if i % 3 != 0 {\n            m = remove(m, i);\n        }\n    }\n    for i in 0..5000 {\n        if i % 3 == 1 {\n            m[i] = 0 - i;\n        }\n    }\n    let ks = keys(m);\n    print(len(m), has(m, 2), has(m, 1), m[1], m[3], get(m, 4999));\n    print(ks[0], ks[1], ks[1666], ks[1667], ks[len(ks) - 1]);\n    let mut ok = true;\n    for i in 0..5000 {\n        let want = i % 3 != 2;\n        if has(m, i) != want {\n            ok = false;\n        }\n    }\n    for i in 0..20000 {\n        m = remove(m, 0);\n        m[0] = i;\n    }\n    let ks = keys(m);\n    print(ok, len(m), m[0], ks[0], ks[len(ks) - 1]);\n}\n";
    assert_eq!(
        run(src),
        "3334 false true -1 3 Option.Some(v: -4999)\n0 3 4998 1 4999\ntrue 3334 19999 3 0\n"
    );
}

#[test]
fn computed_keys_that_turn_out_equal_keep_the_later_value() {
    // Decision 203's run-time half, at a typed `map.new` and an untyped
    // one: the later value wins, at the first key's position.
    let src = with_u(
        "fn f(a: str, b: str) -> map[str, i64] {\n    [a: 1, \"y\": 2, b: 3]\n}\n\nfn g(a, b) -> _ {\n    [a: 1, \"y\": 2, b: 3]\n}\n\nfn main() {\n    print(f(\"x\", \"x\"), g(\"x\", \"x\"), f(\"x\", \"z\"));\n}\n",
    );
    assert_eq!(
        run(&src),
        "[\"x\": 3, \"y\": 2] [\"x\": 3, \"y\": 2] [\"x\": 1, \"y\": 2, \"z\": 3]\n"
    );
}

#[test]
fn an_untyped_read_with_a_key_of_another_kind_fails() {
    // Typed code refuses these while compiling; untyped code at the read
    // (decision 196), checked only when the lookup misses.
    for (expr, want) in [
        ("has(m, 1)", "this map's keys are `str`, not `{integer}`"),
        ("get(m, 1)", "this map's keys are `str`, not `{integer}`"),
        ("m[1]", "this map's keys are `str`, not `{integer}`"),
        ("remove(m, 1)", "this map's keys are `str`, not `{integer}`"),
        ("m[1.5]", "this map's keys are `str`, not `{float}`"),
        ("m[1..]", "a map is read by a key, not sliced"),
        (
            "get_or(m, 1, 0)",
            "`get_or`'s `K` is `str` from its first argument but `{integer}` from its second",
        ),
    ] {
        let e = error(&with_u(&format!(
            "fn main() {{\n    let m = u([\"k\": 1]);\n    print({expr});\n}}\n"
        )));
        assert!(
            e.starts_with(&format!("runtime error: {want}\n")),
            "{expr}\n{e}"
        );
    }
    // A key of the map's kind that isn't there is no error.
    let src = with_u(
        "fn main() {\n    let m = u([\"k\": 1]);\n    print(has(m, \"z\"), get(m, \"z\"), get_or(m, \"z\", 0));\n}\n",
    );
    assert_eq!(run(&src), "false Option.None 0\n");
}

#[test]
fn an_untyped_index_of_any_value_fails_cleanly() {
    // Choice 5: the checker leaves an unknown value's index to the run,
    // so each of these is a rendered error on its line, never an internal
    // one.
    for (expr, want) in [
        (
            "u(zeros(3))[\"a\"]",
            "an index must be an integer scalar or a range",
        ),
        (
            "u(\"abc\")[\"a\"]",
            "an index must be an integer, not `str`",
        ),
        (
            "u([\"a\"])[\"x\"]",
            "an index must be an integer, not `str`",
        ),
        (
            "u([\"a\"])[3]",
            "index 3 is out of range for a list of length 1",
        ),
    ] {
        let e = error(&with_u(&format!("fn main() {{\n    print({expr});\n}}\n")));
        assert!(
            e.starts_with(&format!("runtime error: {want}\n")) && e.contains("t.efe:6:"),
            "{expr}\n{e}"
        );
    }
}

#[test]
fn get_s_option_needs_no_name() {
    // Decision 174 counts a value's type as a use: a program calling `get`
    // gets the prelude's `Option` without naming it, and the prelude's
    // `std.Option` beside its own.
    let src = "fn main() {\n    let m = [\"a\": 1];\n    print(get(m, \"a\"), get(m, \"b\"));\n}\n";
    assert_eq!(run(src), "Option.Some(v: 1) Option.None\n");
    let src = "enum Option {\n    Mine,\n}\n\nfn main() {\n    let m = [\"a\": 1];\n    print(get(m, \"a\"), Option.Mine);\n}\n";
    assert_eq!(run(src), "std.Option.Some(v: 1) Option.Mine\n");
}

#[test]
fn packed_and_weak_integer_lists_find_the_same_map_key() {
    let src = with_u(
        r#"fn weak_key() -> _ {
    let mut xs = u([]);
    xs = push(xs, 12);
    xs = push(xs, -4);
    xs
}

fn main() {
    let key: list[i64] = [12, -4];
    let mut m: map[list[i64], i64] = [:];
    m[key] = 7;
    let weak = weak_key();
    let other: list[i64] = [12, 4];
    print(u(key) == weak, has(u(m), weak), u(m)[weak], has(u(m), other));
}
"#,
    );
    assert_eq!(run(&src), "true true 7 false\n");
}

#[test]
fn maps_compare_by_pairs_in_any_order() {
    // Decision 202: `==` ignores order; text prints quoted (decision 182).
    let src = "fn main() {\n    let a = [\"x\": 1, \"y\": 2];\n    let b = [\"y\": 2, \"x\": 1];\n    let c = [\"x\": 1, \"y\": 3];\n    print(a == b, a != c, [\"a, b\": \"c\"]);\n}\n";
    assert_eq!(run(src), "true true [\"a, b\": \"c\"]\n");
}

#[test]
fn a_missing_key_is_an_error_naming_it() {
    // Decision 164: reading or removing a missing key.
    for (body, want) in [
        (
            "    let m = [\"a\": 1];\n    print(m[\"b\"]);",
            "runtime error: the key \"b\" isn't in this map\n",
        ),
        (
            "    let m = [\"a\": 1];\n    let n = remove(m, \"b\");",
            "runtime error: the key \"b\" isn't in this map\n",
        ),
        (
            "    let m = [7: 1];\n    print(m[8]);",
            "runtime error: the key 8 isn't in this map\n",
        ),
    ] {
        let e = error(&format!("fn main() {{\n{body}\n}}\n"));
        assert!(e.starts_with(want), "{body}\n{e}");
        assert!(e.contains("= help: test it with `has(m, k)`"), "{e}");
    }
}

#[test]
fn an_untyped_map_keeps_one_key_type_and_one_value_type() {
    // Decision 204, as a list's (decision 193): a clash is an error where
    // it happens; a key with a float inside never is one (decision 163).
    for (body, want) in [
        (
            "    let mut m = u([\"a\": 1]);\n    m[2] = 3;",
            "runtime error: `m[k] = …` can't put a key of type `{integer}` in a `map[str, i64]`\n",
        ),
        (
            "    let mut m = u([\"a\": 1]);\n    m[\"b\"] = \"c\";",
            "runtime error: `m[k] = …` can't put a value of type `str` in a `map[str, i64]`\n",
        ),
        (
            "    let mut m = u([:]);\n    m[1.5] = 3;",
            "runtime error: a map's key can't have a float inside, and this one is `{float}`\n",
        ),
    ] {
        let e = error(&with_u(
            &format!("fn none() -> _ {{\n    [:]\n}}\n\nfn main() {{\n{body}\n}}\n")
                .replace("u([:])", "none()"),
        ));
        assert!(e.starts_with(want), "{body}\n{e}");
    }
}

#[test]
fn a_map_s_types_are_checked_at_a_typed_boundary() {
    // Decision 204: what a map carries, compared in constant time.
    let e = error(&with_u(
        "fn total(m: map[str, i64]) -> i64 {\n    len(m)\n}\n\nfn main() {\n    print(total(u([\"a\": \"b\"])));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: argument `m` of `total` should be `map[str, i64]`, but it is `map[str, str]`\n"),
        "{e}"
    );
}

#[test]
fn every_boundary_checks_a_map_s_types() {
    // A `let`, a field and a return, each with a map whose keys or values
    // are of another kind (found by the boundary fuzzer: the checks passed
    // any map).
    let put = "fn mempty() -> _ {\n    [:]\n}\n\nfn put(m, k, v) -> _ {\n    let mut n = m;\n    n[k] = v;\n    n\n}\n\nstruct F {\n    x: map[i64, list[i64]];\n}\n\nfn ret() -> map[str, i64] {\n    u(put(mempty(), 1, 2))\n}\n\n";
    for (body, want) in [
        (
            "    let a: map[i64, list[i64]] = u(put(mempty(), \"k\", Option.Some(v: \"s\")));",
            "runtime error: this value should be `map[i64, list[i64]]`, but it is `map[str, Option[str]]`\n",
        ),
        (
            "    let f = F(x: u(put(mempty(), 3, Option.Some(v: \"s\"))));",
            "runtime error: this field's value should be `map[i64, list[i64]]`, but it is `map[{integer}, Option[str]]`\n",
        ),
        (
            "    let r = ret();",
            "runtime error: the returned value should be `map[str, i64]`, but it is `map[{integer}, {integer}]`\n",
        ),
    ] {
        let e = error(&with_u(&format!(
            "{put}fn main() {{\n{body}\n    print(1);\n}}\n"
        )));
        assert!(e.starts_with(want), "{body}\n{e}");
    }
}

#[test]
fn a_typed_insert_settles_a_map_built_by_generic_code() {
    // A generic function's `[:]` carries unknown types; the first typed
    // insert fixes them, so an untyped insert of another kind fails.
    let src = with_u(
        "fn fresh[type K, type V]() -> map[K, V] {\n    [:]\n}\n\nfn put(m, k, v) -> _ {\n    let mut n = m;\n    n[k] = v;\n    n\n}\n\nfn main() {\n    let mut m: map[str, i64] = fresh();\n    m[\"a\"] = 1;\n    let n = put(u(m), \"b\", \"oops\");\n    print(n);\n}\n",
    );
    let e = error(&src);
    assert!(
        e.starts_with(
            "runtime error: `m[k] = …` can't put a value of type `str` in a `map[str, i64]`\n"
        ),
        "{e}"
    );
}

#[test]
fn weak_keys_and_values_convert() {
    // Decision 197 for maps: at a boundary and at a change, naming the
    // entry and the value.
    let weak = "fn weak() -> _ {\n    let mut m = none();\n    m[\"a\"] = 7;\n    m[\"b\"] = 300;\n    m\n}\n\nfn none() -> _ {\n    [:]\n}\n\n";
    let e = error(&with_u(&format!(
        "{weak}fn small(m: map[str, u8]) -> i64 {{\n    len(m)\n}}\n\nfn main() {{\n    print(small(weak()));\n}}\n"
    )));
    assert!(
        e.starts_with("runtime error: the value of entry 1 is 300, and `u8` holds only 0 to 255\n"),
        "{e}"
    );
    let src = with_u(&format!(
        "{weak}fn wide(m: map[str, f32]) -> map[str, f32] {{\n    m\n}}\n\nfn main() {{\n    print(wide(weak()));\n}}\n"
    ));
    assert_eq!(run(&src), "[\"a\": 7.0, \"b\": 300.0]\n");
    // A typed map takes a weak value at the change.
    let e = error(&with_u(
        "fn put(m, v) -> _ {\n    let mut n = m;\n    n[\"x\"] = v;\n    n\n}\n\nfn main() {\n    let m: map[str, u8] = [\"a\": 1];\n    print(put(m, 300));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: the value of entry 1 is 300, and `u8` holds only 0 to 255\n"),
        "{e}"
    );
}

/// The entries a big-map test uses: a million in release, fewer in a debug
/// build, which runs the same paths more slowly.
fn big() -> usize {
    if cfg!(debug_assertions) {
        100_000
    } else {
        1_000_000
    }
}

#[test]
fn a_million_entry_map_is_built_compared_printed_and_dropped() {
    let _one = heavy();
    // Decision 207's acceptance, in release.
    let n = big();
    let src = format!(
        "fn build(n: i64) -> map[i64, i64] {{\n    let mut m: map[i64, i64] = [:];\n    for i in 0..n {{\n        m[i] = i * 2;\n    }}\n    m\n}}\n\nfn main() {{\n    let a = build({n});\n    let b = build({n});\n    print(len(a), a == b, a[{last}]);\n    let s = str(a);\n    print(len(s) > {n});\n}}\n",
        last = n - 1
    );
    assert_eq!(run(&src), format!("{n} true {}\ntrue\n", 2 * (n - 1)));
}

/// `==` looks up every key first. The values then compare in the left map's order, each one
/// completely before the next (decision 310). A pair that differs gives `false`, and one that
/// can't be compared is an error, so what comes first decides.
#[test]
fn map_values_compare_from_first_to_last() {
    // `lists` gives a map from "a" and "b" to lists, whose items may differ in kind.
    const HEAD: &str = "\
fn u(x) -> _ { x }
struct Box[type T] { v: T; }
fn lists(a, b) -> _ { let mut m = u([:]); m[\"a\"] = a; m[\"b\"] = b; m }
fn one(a) -> _ { let mut m = u([:]); m[\"a\"] = a; m }
fn swapped(a, b) -> _ { let mut m = u([:]); m[\"b\"] = b; m[\"a\"] = a; m }
fn ints() -> _ { push([], 1) }
fn strs() -> _ { push([], \"x\") }
fn both() -> _ { push(push([], \"x\"), \"y\") }
";
    // Beside `ints`, `both` differs in its length and `strs` can't be compared.
    let differs_first = "lists(both(), strs())";
    let error_first = "lists(strs(), both())";
    let clash = "`==` compares two values of one type, not `i64` and `str`";
    let check = |left: &str, right: &str, gives: Option<&str>| {
        let src = format!("{HEAD}fn main() {{ print({left} == {right}); }}\n");
        match gives {
            Some(want) => assert_eq!(run(&src), want, "{src}"),
            None => assert!(error(&src).contains(clash), "{src}"),
        }
    };
    let ints = "lists(ints(), ints())";
    check(ints, differs_first, Some("false\n"));
    check(ints, error_first, None);
    // By the left map's order, whatever the right one's is.
    check("swapped(ints(), ints())", differs_first, None);
    check("swapped(ints(), ints())", error_first, Some("false\n"));
    check(ints, "swapped(both(), strs())", Some("false\n"));
    check(ints, "swapped(strs(), both())", None);
    // The same inside a list, a struct and another map.
    for (open, close) in [("push([], ", ")"), ("Box(v: ", ")"), ("one(", ")")] {
        let inside = |m: &str| format!("u({open}{m}{close})");
        check(&inside(ints), &inside(differs_first), Some("false\n"));
        check(&inside(ints), &inside(error_first), None);
    }
    // Each value completely before the next: here both are maps, and the one in "b" can't
    // be compared.
    let nested = |a: &str, b: &str| format!("lists({a}, {b})");
    let (left, clashes) = (nested(ints, ints), "lists(strs(), strs())");
    check(&left, &nested(differs_first, clashes), Some("false\n"));
    check(&left, &nested(error_first, "lists(both(), both())"), None);
    check(&left, &nested(clashes, differs_first), None);
    // A key that is missing decides before any value.
    let mut missing = String::from("fn other(a) -> _ { let mut m = u([:]); ");
    missing.push_str("m[\"a\"] = a; m[\"c\"] = a; m }\n");
    let src = format!("{HEAD}{missing}fn main() {{ print({ints} == other(strs())); }}\n");
    assert_eq!(run(&src), "false\n");
}

#[test]
fn an_untyped_map_nested_a_million_deep_needs_no_recursion() {
    let _one = heavy();
    // Decision 207's acceptance: built, compared, printed and dropped in
    // constant stack.
    let src = with_u(
        "fn deep(n) -> _ {\n    let mut m = u([\"k\": 0]);\n    for i in 0..n {\n        m = [\"k\": m];\n    }\n    m\n}\n\nfn main() {\n    let a = deep(1000000);\n    let b = deep(1000000);\n    print(a == b, len(a));\n    let s = str(a);\n    print(len(s));\n}\n",
    );
    // `["k": ` and `]`, 7 characters a level, around `["k": 0]`.
    assert_eq!(run(&src), "true 1\n7000008\n");
}

/// Prints how long a typed loop of inserts takes with and without map types
/// (`Options::map_types`), which decision 204 wants to be the same within noise. Nothing here
/// can fail for being slow: a busy machine stretches either run. What a typed insert must not
/// do is counted instead, by `a_typed_insert_compares_no_types` in `src/work.rs` and
/// `typed_inserts_allocate_what_inserts_do` in `allocations.rs`. The figures count only in a
/// release build on a quiet machine:
/// `cargo test --release -p efe_interp --test maps how_long -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, run explicitly with --ignored"]
fn how_long_typed_inserts_take() {
    let _one = heavy();
    // Distinct keys: every step inserts, and the table grows.
    let n = if cfg!(debug_assertions) {
        200_000
    } else {
        1_000_000
    };
    let src = format!(
        "fn main() {{\n    let mut m: map[i64, i64] = [:];\n    for i in 0..{n} {{\n        m[i] = i;\n    }}\n    print(len(m));\n}}\n"
    );
    let off = Options {
        map_types: false,
        ..Options::default()
    };
    let time = |o: &Options| {
        let t = Instant::now();
        let (out, stats) = outcome(&src, o).expect("runs");
        assert_eq!(out, format!("{n}\n"));
        assert_eq!(stats.copies, 0);
        t.elapsed()
    };
    let (mut with, mut without) = (Duration::MAX, Duration::MAX);
    for _ in 0..5 {
        with = with.min(time(&Options::default()));
        without = without.min(time(&off));
    }
    println!("{n} typed inserts: {with:?} with map types, {without:?} without (best of 5)");
}

/// A weak map converts where a struct or an enum that holds it meets its
/// type, as one met directly does: the conversion of a struct looked at every
/// kind of field but a map, and dropped the converted one.
#[test]
fn a_weak_map_inside_a_struct_converts() {
    let head = "struct Box[type T] {\n    v: T;\n}\n\nfn none() -> _ {\n    [:]\n}\n\nfn weak(x) -> _ {\n    let mut m: _ = none();\n    m[\"a\"] = x;\n    m\n}\n\n";
    let run_it = |ty: &str, body: &str, arg: &str| {
        let src = with_u(&format!(
            "{head}fn go(b: {ty}) {{\n    {body}\n}}\n\nfn main() {{\n    go(u({arg}));\n}}\n"
        ));
        outcome(&src, &Options::default()).map(|(out, _)| out)
    };
    let sum = "print(b.v[\"a\"] + b.v[\"a\"]);";
    // 200 fits a `u8`, and twice as much doesn't. It printed 400.
    let e = run_it("Box[map[str, u8]]", sum, "Box(v: weak(200))").expect_err("overflows");
    assert!(e.contains("`+` overflows `u8`"), "{e}");
    // An integer among floats prints as one. It printed 7.
    let shown = run_it("Box[map[str, f32]]", "print(b.v);", "Box(v: weak(7))");
    assert_eq!(shown.as_deref(), Ok("[\"a\": 7.0]\n"));
    // Deeper, and through an enum.
    let e = run_it(
        "Box[Box[Option[map[str, u8]]]]",
        "match b.v.v {\n        Option.Some(v: m) => print(m[\"a\"] + m[\"a\"]),\n        Option.None => {}\n    }",
        "Box(v: Box(v: Option.Some(v: weak(200))))",
    )
    .expect_err("overflows");
    assert!(e.contains("`+` overflows `u8`"), "{e}");
    // A value that can't convert is still named where it is.
    let e = run_it("Box[map[str, u8]]", sum, "Box(v: weak(300))").expect_err("too large");
    assert!(e.contains("is 300, and `u8` holds only 0 to 255"), "{e}");
}

/// A map carries the types its values have. A value whose type leaves its
/// rank or size open used to go in without joining them, so the map went on
/// carrying `tensor[f32; 2]` with something else inside, and later checks
/// believed it.
#[test]
fn a_map_s_types_follow_what_enters() {
    let go = |size: &str, body: &str| {
        with_u(&format!(
            "fn go(m: map[str, tensor[f32; {size}]], r: tensor[f32], s: tensor[f32; _]) {{\n    let mut n = m;\n    {body}\n}}\n\nfn main() {{\n    let m: map[str, tensor[f32; 2]] = [\"a\": ones(2)];\n    go(m, ones(2, 2), ones(3));\n}}\n"
        ))
    };
    // Another rank never fits.
    for size in ["2", "_"] {
        let e = error(&go(size, "n[\"b\"] = r;"));
        assert!(
            e.contains("this value should be `tensor[f32; ")
                && e.contains("`, but it is `tensor[f32; 2, 2]`"),
            "{e}"
        );
    }
    // Nor does another size where the map's type names one.
    let e = error(&go("2", "n[\"b\"] = s;"));
    assert!(
        e.contains("this value should be `tensor[f32; 2]`, but it is `tensor[f32; 3]`"),
        "{e}"
    );
    // Where it doesn't, another size widens what the map carries, as a list's
    // push does.
    let (_, stats) = outcome(&go("_", "n[\"b\"] = s;"), &Options::default()).expect("runs");
    assert!(stats.copies <= 1);
}

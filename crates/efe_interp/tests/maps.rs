//! Stage G3c (decisions 163, 164, 168, 200–207): maps when the program
//! runs: insertion order, the map functions, errors naming the key, the
//! types maps carry, and their cost.

mod common;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{error, outcome, run};
use efe_interp::Options;

/// Held by the tests that time or build a million of something, so they
/// never run beside each other: decision 204's 10% bound would otherwise
/// measure the other tests (it did, once: 799 ms against 678 ms beside them,
/// 504 against 500 alone).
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

#[test]
fn a_weak_map_converts_once_for_a_loop_of_calls() {
    let _one = heavy();
    // Decision 204: a weak map passed again and again keeps its converted
    // copy, as a list does (decision 197).
    let src = |n: usize| {
        with_u(&format!(
            "fn none() -> _ {{\n    [:]\n}}\n\nfn weak(n) -> _ {{\n    let mut m = none();\n    for i in 0..n {{\n        m[i] = 7;\n    }}\n    m\n}}\n\nfn peek(m: map[i64, u8], i: i64) -> u8 {{\n    m[i]\n}}\n\nfn walk(m, n) -> _ {{\n    let mut s = 0;\n    for i in 0..n {{\n        s = s + i64(peek(m, i));\n    }}\n    s\n}}\n\nfn main() {{\n    print(walk(weak({n}), {n}));\n}}\n"
        ))
    };
    let time = |n: usize| {
        let t = Instant::now();
        let (out, _) = outcome(&src(n), &Options::default()).expect("runs");
        assert_eq!(out, format!("{}\n", 7 * n));
        t.elapsed()
    };
    let (small, big) = (time(10_000), time(40_000));
    assert!(
        big < small * 8 + Duration::from_millis(300),
        "40000 calls took {big:?}, 10000 took {small:?}: not linear"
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

#[test]
fn typed_inserts_cost_what_inserts_cost() {
    let _one = heavy();
    // Decision 204's acceptance: a typed loop of inserts within noise of the
    // same loop without map types (`Options::map_types` off).
    let n = if cfg!(debug_assertions) {
        200_000
    } else {
        1_000_000
    };
    let src = format!(
        "fn main() {{\n    let mut m: map[i64, i64] = [:];\n    for i in 0..{n} {{\n        m[i % 1000] = i;\n    }}\n    print(len(m));\n}}\n"
    );
    let off = Options {
        map_types: false,
        ..Options::default()
    };
    let time = |o: &Options| {
        let t = Instant::now();
        let (out, stats) = outcome(&src, o).expect("runs");
        assert_eq!(out, "1000\n");
        assert_eq!(stats.copies, 0);
        t.elapsed()
    };
    let (mut with, mut without) = (Duration::MAX, Duration::MAX);
    for _ in 0..5 {
        with = with.min(time(&Options::default()));
        without = without.min(time(&off));
    }
    eprintln!("{n} typed inserts: {with:?} with map types, {without:?} without (best of 5)");
    assert!(
        with < without + without / 10 + Duration::from_millis(30),
        "with map types {with:?}, without {without:?}"
    );
}

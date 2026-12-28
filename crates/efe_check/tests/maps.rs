//! Stage G3c: maps (decisions 163, 164, 168, 200–205). Each rule's types,
//! and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

#[test]
fn a_map_literal_is_typed_by_its_entries_or_its_context() {
    let src = "fn main() {\n    let a = [\"x\": 1, \"y\": 2];\n    let b: map[str, f32] = [\"x\": 1];\n    let c: map[i64, list[i64]] = [1: [2, 3]];\n    let d: map[str, i64] = [:];\n    let e = [true: \"t\"];\n    print(a, b, c, d, e);\n}";
    clean(src);
    assert_eq!(type_of(src, "a", 0), "map[str, i64]");
    assert_eq!(type_of(src, "b", 0), "map[str, f32]");
    assert_eq!(type_of(src, "c", 0), "map[i64, list[i64]]");
    assert_eq!(type_of(src, "d", 0), "map[str, i64]");
    assert_eq!(type_of(src, "e", 0), "map[bool, str]");
}

#[test]
fn maps_make_a_list() {
    // Decision 160's rule counts a map as text and records count (found by
    // the boundary fuzzer: `[["a": 1]]` was taken for a tensor).
    let src = "fn main() {\n    let l = [[\"a\": 1], [\"b\": 2]];\n    print(l);\n}";
    clean(src);
    assert_eq!(type_of(src, "l", 0), "list[map[str, i64]]");
}

#[test]
fn an_empty_map_needs_its_types() {
    let e = one_error("fn main() {\n    let d = [:];\n}");
    assert_eq!(e.0, K::CannotInfer);
    assert!(e.1.contains("the key type of `[:]`"), "{e:?}");
}

#[test]
fn an_empty_map_takes_its_types_from_any_typed_position() {
    // Decision 171's positions: the other branch of an `if` or a `match`,
    // the other side of `==`, an argument, a return, a field.
    let src = "struct S {\n    m: map[str, i64];\n}\n\nfn e() -> map[str, i64] {\n    [:]\n}\n\nfn main() {\n    let m: map[str, i64] = [\"a\": 1];\n    let c = len(m) > 0;\n    let i = if c { m } else { [:] };\n    let j = match c { true => [:], false => m };\n    let same = m == [:];\n    let mm: map[str, map[str, i64]] = [:];\n    let d = get_or(mm, \"k\", [:]);\n    let s = S(m: [:]);\n    print(i, j, same, d, e(), s.m);\n}";
    clean(src);
    assert_eq!(type_of(src, "i", 0), "map[str, i64]");
    assert_eq!(type_of(src, "j", 0), "map[str, i64]");
    assert_eq!(type_of(src, "d", 0), "map[str, i64]");
}

#[test]
fn a_key_known_twice_is_an_error() {
    // Decision 203: keys known while compiling; computed keys aren't.
    for (lit, key) in [
        ("[\"a\": 1, \"a\": 2]", "\"a\""),
        ("[1: \"x\", 1: \"y\"]", "1"),
        ("[true: 1, true: 2]", "true"),
    ] {
        let e = one_error(&format!("fn main() {{\n    let m = {lit};\n}}"));
        assert_eq!(e.0, K::Mismatch, "{lit}");
        assert_eq!(
            e.1,
            format!("the key {key} is given twice in this map"),
            "{lit}"
        );
    }
    clean("fn f(a: str, b: str) {\n    let m = [a: 1, b: 2];\n}");
}

#[test]
fn a_map_s_key_is_a_key() {
    // Decision 163: no float inside a key; a map is never one (decision
    // 202); a tensor isn't either.
    for (src, shown) in [
        ("fn f(m: map[f32, i64]) {\n}", "f32"),
        ("fn f(m: map[list[f64], i64]) {\n}", "list[f64]"),
        ("fn f(m: map[map[str, i64], i64]) {\n}", "map[str, i64]"),
        ("fn main() {\n    let m = [1.5: \"a\"];\n}", "f32"),
    ] {
        let found = errors(src);
        assert!(
            found.iter().any(|e| e.0 == K::Bound
                && e.1 == format!("`{shown}` can't be `map`'s `K`, which must be `key`")),
            "{src}\n{found:#?}"
        );
    }
    clean(
        "struct P {\n    a: i64;\n    b: str;\n}\n\nfn f(m: map[P, i64], n: map[list[str], bool]) {\n}",
    );
    // A signature's type variable takes the bound (implied, decision 173).
    clean(
        "fn count[type K](xs: list[K]) -> map[K, i64] {\n    let mut m: map[K, i64] = [:];\n    for x in xs {\n        m[x] = get_or(m, x, 0) + 1;\n    }\n    m\n}",
    );
}

#[test]
fn reading_and_writing_a_map() {
    let src = "fn main() {\n    let mut m: map[str, i64] = [:];\n    m[\"a\"] = 1;\n    let v = m[\"a\"];\n    let g = get(m, \"a\");\n    let h = has(m, \"b\");\n    let k = keys(m);\n    let w = values(m);\n    let n = len(m);\n    m = remove(m, \"a\");\n    let o = get_or(m, \"z\", 7);\n    print(v, g, h, k, w, n, o);\n}";
    clean(src);
    assert_eq!(type_of(src, "v", 0), "i64");
    assert_eq!(type_of(src, "g", 0), "Option[i64]");
    assert_eq!(type_of(src, "h", 0), "bool");
    assert_eq!(type_of(src, "k", 0), "list[str]");
    assert_eq!(type_of(src, "w", 0), "list[i64]");
    assert_eq!(type_of(src, "o", 0), "i64");
}

#[test]
fn a_map_s_misuses_are_errors() {
    for (body, kind, message) in [
        (
            "    let m = [\"a\": 1];\n    let v = m[2];",
            K::Mismatch,
            "this map's keys are `str`, not `{integer}`",
        ),
        (
            "    let m = [\"a\": 1];\n    let v = m[\"a\", \"b\"];",
            K::Index,
            "a map takes one key, not 2",
        ),
        (
            "    let m = [\"a\": 1];\n    for k in m {\n    }",
            K::WrongOperand,
            "a `for` loop doesn't run over a map: say whether it walks the keys or the values",
        ),
        (
            "    let m = [\"a\": 1];\n    let n = m + m;",
            K::WrongOperand,
            "`+` doesn't apply to maps: they compare with `==` and `!=` only",
        ),
        (
            "    let m = [\"a\": 1];\n    let n = remove(m, 1);",
            K::Mismatch,
            "this map's keys are `str`, not `{integer}`",
        ),
        (
            "    let m = [\"a\": 1];\n    let n = len(m, axis: 0);",
            K::WrongOperand,
            "`len` of a map takes no `axis:`: it counts entries",
        ),
    ] {
        let e = one_error(&format!("fn main() {{\n{body}\n}}"));
        assert_eq!((e.0, e.1.as_str()), (kind, message), "{body}");
    }
    // `for k in m` says which to walk.
    let e = one_error("fn main() {\n    let m = [\"a\": 1];\n    for k in m {\n    }\n}");
    assert_eq!(
        e.4.as_deref(),
        Some("walk the keys, as in `for k in keys(m)`, or `values(m)`")
    );
}

#[test]
fn maps_compare_when_their_values_do() {
    // Decision 202: `==` by pairs; a map of tensors doesn't compare.
    clean("fn main() {\n    let a = [\"x\": 1];\n    let b = a == [\"x\": 2];\n}");
    let found = errors("fn f(m: map[str, tensor[f32; 3]]) -> bool {\n    m == m\n}");
    assert!(!found.is_empty(), "{found:#?}");
}

#[test]
fn removing_from_a_map_and_dropping_it_is_an_error() {
    // Decision 162's rule covers `remove(m, k)`.
    let e = one_error("fn main() {\n    let m = [\"a\": 1];\n    remove(m, \"a\");\n}");
    assert_eq!(e.0, K::DroppedChange);
}

/// `remove` of a value of unknown type may be the list's or the map's (decision 312): any key
/// fits, by position or by name. The rest is checked as before.
#[test]
fn remove_of_an_unknown_value_takes_any_key() {
    let program = |body: &str| format!("fn u(x) -> _ {{ x }}\nfn main() {{\n    {body}\n}}");
    for key in [
        "1",
        "1_u8",
        "\"a\"",
        "true",
        "1.5",
        "[]",
        "[1]",
        "[:]",
        "0..1",
        "Option.None",
        "Option.Some(v: 1)",
        "Option.Some(v: [])",
        "u(1)",
    ] {
        // `has` has always taken any key of an unknown map.
        for call in [
            "has(u([:]), K)",
            "remove(u([:]), K)",
            "remove(u([:]), i: K)",
            "remove(i: K, xs: u([:]))",
        ] {
            clean(&program(&format!("let r = {};", call.replace('K', key))));
        }
    }
    let count = "`remove` takes 2 arguments, but 3 were given";
    let index = "mismatched types: argument `i` of `remove` should be `i64`, but this is `str`";
    for (body, kind, message) in [
        // Of a value of unknown type.
        ("let r = remove(u(1), 1, 2);", K::Arguments, count),
        (
            "let r = remove(u(1));",
            K::Arguments,
            "`remove` is missing the argument `i`",
        ),
        (
            "let r = remove(u(1), k: 1);",
            K::Arguments,
            "`remove` has no parameter `k`",
        ),
        (
            "remove(u(1), 1);",
            K::DroppedChange,
            "`remove` returns the changed list, and dropping it loses the change",
        ),
        // Of a list or a map that is known, also with items that aren't.
        ("let r = remove(push([], 1), \"a\");", K::Mismatch, index),
        ("let r = remove(push([], u(1)), \"a\");", K::Mismatch, index),
        (
            "let r = remove([u(1): u(2), 1: 2], 1, 2);",
            K::Arguments,
            "`remove` of a map takes the map and a key, not 3 arguments",
        ),
        (
            "let r = remove([1: 2], \"a\");",
            K::Mismatch,
            "this map's keys are `{integer}`, not `str`",
        ),
    ] {
        let e = one_error(&program(body));
        assert_eq!((e.0, e.1.as_str()), (kind, message), "{body}");
    }
}

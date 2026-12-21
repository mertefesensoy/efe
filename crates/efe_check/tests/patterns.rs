//! Stage G2b: literal, range, constant and or-patterns, integer and `bool`
//! coverage, and arms or alternatives that can never match (decisions 143,
//! 146, 147, 153–156).

mod common;

use common::{clean, errors, one_error};
use efe_check::CheckErrorKind as K;

fn in_fn(sig: &str, body: &str) -> String {
    format!("fn f({sig}) -> i64 {{\n    match x {{\n{body}\n    }}\n}}")
}

#[test]
fn a_type_covered_by_its_patterns_needs_no_wildcard() {
    clean(&in_fn("x: bool", "        true => 1,\n        false => 0,"));
    clean(&in_fn(
        "x: i8",
        "        ..0 => -1,\n        0 => 0,\n        1.. => 1,",
    ));
    clean(&in_fn(
        "x: u8",
        "        ..0x80 => 0,\n        0x80.. => 1,",
    ));
    clean(&in_fn(
        "x: i4",
        "        -8..0 | 0..7 => 0,\n        7 => 1,",
    ));
}

#[test]
fn an_uncovered_integer_match_names_its_gaps_as_patterns() {
    let e = one_error(&in_fn(
        "x: u8",
        "        0x30..0x3A => 0,\n        0x41 => 1,",
    ));
    assert_eq!(e.0, K::NotExhaustive);
    assert_eq!(
        e.1,
        "this `match` doesn't cover `..48`, `58..65` and `66..`"
    );
    assert_eq!(e.2, "x");
    let e = one_error(&in_fn("x: bool", "        true => 1,"));
    assert_eq!(e.1, "this `match` doesn't cover `false`");
    let e = one_error(&in_fn("x: str", "        \"a\" => 1,"));
    assert_eq!(e.1, "a `match` on `str` needs a `_` arm");
    let e = one_error("fn f() -> i64 {\n    match 3 {\n        3 => 1,\n    }\n}");
    assert_eq!(e.1, "a `match` on `{integer}` needs a `_` arm");
    assert_eq!(
        e.4.as_deref(),
        Some("its type, and so its range, is known only when the program runs")
    );
}

#[test]
fn a_wildcard_after_everything_is_covered_can_never_match() {
    // Decision 153, found in G2a's review.
    let src = "enum Shape {\n    Circle(r: f32),\n    Rect(w: f32, h: f32),\n    Empty,\n}\n\nfn f(s: Shape) -> f32 {\n    match s {\n        Shape.Circle(r) => r,\n        Shape.Rect(..) => 1.0,\n        Shape.Empty => 2.0,\n        _ => 0.0,\n    }\n}";
    let e = one_error(src);
    assert_eq!(e.0, K::Unreachable);
    assert_eq!(e.1, "this arm can never match");
    assert_eq!(e.2, "_");
    assert_eq!(
        e.4.as_deref(),
        Some("every variant of `Shape` is already covered")
    );

    let e = one_error(&in_fn(
        "x: u8",
        "        ..0x80 => 0,\n        0x80.. => 1,\n        _ => 2,",
    ));
    assert_eq!(e.4.as_deref(), Some("every `u8` is already covered"));
    let e = one_error(&in_fn(
        "x: bool",
        "        true => 1,\n        false => 0,\n        _ => 2,",
    ));
    assert_eq!(
        e.4.as_deref(),
        Some("`true` and `false` are already covered")
    );
}

#[test]
fn a_covered_literal_range_or_alternative_can_never_match() {
    let e = one_error(&in_fn(
        "x: u8",
        "        0x30 => 0,\n        0x30 => 1,\n        _ => 2,",
    ));
    assert_eq!(e.1, "this arm can never match");
    assert_eq!(e.4.as_deref(), Some("`0x30` at 3:9 already matches it"));

    // Decision 155: each alternative, even in an arm that can match.
    let e = one_error(&in_fn(
        "x: u8",
        "        0x30..0x3A => 0,\n        0x35 | 0x41 => 1,\n        _ => 2,",
    ));
    assert_eq!(e.1, "this alternative can never match");
    assert_eq!(e.2, "0x35");
    assert_eq!(
        e.4.as_deref(),
        Some("`0x30..0x3A` at 3:9 already matches it")
    );

    // Covered by several earlier patterns together.
    let e = one_error(&in_fn(
        "x: u8",
        "        0..10 => 0,\n        10..20 => 1,\n        5..15 => 2,\n        _ => 3,",
    ));
    assert_eq!(e.2, "5..15");
    assert_eq!(
        e.4.as_deref(),
        Some("the patterns before it already match every value it does")
    );

    // Partial overlap is fine: the first arm wins.
    clean(&in_fn(
        "x: u8",
        "        0..10 => 0,\n        5..20 => 1,\n        _ => 2,",
    ));

    let e = one_error(&in_fn(
        "x: str",
        "        \"a\" => 1,\n        \"b\" | \"a\" => 2,\n        _ => 0,",
    ));
    assert_eq!(e.2, "\"a\"");
    assert_eq!(e.4.as_deref(), Some("`\"a\"` at 3:9 already matches it"));
}

#[test]
fn numbers_and_bounds_fit_the_value_s_type() {
    let e = one_error(&in_fn("x: u8", "        0x100 => 1,\n        _ => 0,"));
    assert_eq!(e.0, K::LiteralRange);
    assert_eq!(
        e.1,
        "integer literal `0x100` doesn't fit `u8`, which holds 0 to 255"
    );
    let e = one_error(&in_fn("x: u8", "        -1..5 => 1,\n        _ => 0,"));
    assert_eq!(
        e.1,
        "integer literal `-1` doesn't fit `u8`, which holds 0 to 255"
    );
    let e = one_error(&in_fn("x: u8", "        5..5 => 1,\n        _ => 0,"));
    assert_eq!(e.0, K::Unreachable);
    assert_eq!(e.1, "the range `5..5` is empty, so it can never match");
    let e = one_error(&in_fn("x: u8", "        5_u16 => 1,\n        _ => 0,"));
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "this pattern is a `u16`, but the value matched is a `u8`"
    );
}

#[test]
fn constants_known_while_compiling_are_patterns() {
    // Decision 154: top-level and local, integer, `bool` and `str`.
    let src = "let ZERO = 0x30;\nlet LIMIT: u8 = 0x3A;\nlet KW = \"fn\";\nlet ON = true;\n\nfn f(x: u8, w: str, b: bool) -> i64 {\n    let a = 0x61;\n    let z: u8 = 0x7B;\n    let kw = \"let\";\n    let off = false;\n    let n = match x {\n        ZERO..LIMIT => 1,\n        a..z => 2,\n        _ => 0,\n    };\n    let m = match w {\n        KW | kw => 1,\n        _ => 0,\n    };\n    let k = match b {\n        ON => 1,\n        off => 0,\n    };\n    n + m + k\n}";
    clean(src);

    let e = one_error(
        "let BIG = 300;\n\nfn f(x: u8) -> i64 {\n    match x {\n        BIG => 1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(e.0, K::LiteralRange);
    assert_eq!(e.1, "`BIG` is 300, and `u8` holds only 0 to 255");

    let e = one_error(
        "let K: u16 = 5;\n\nfn f(x: u8) -> i64 {\n    match x {\n        K => 1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(
        e.1,
        "this pattern is a `u16`, but the value matched is a `u8`"
    );
}

#[test]
fn typed_integer_initializers_are_known_at_their_checked_widths() {
    clean(
        "let BASE: u8 = 4;
        let END: u8 = (BASE + 3) * 2;
        fn f(x: u8) -> i64 {
            let low: u8 = END - 3;
            let high = (END + 1);
            let low: u8 = low & 0x0F;
            match x { low..high => 1, _ => 0 }
        }",
    );
    clean(
        "fn f(x: i4, y: u64) -> i64 {
            let min = -8_i4;
            let shifted = min >> 1;
            let top: u64 = 18446744073709551614_u64;
            let max = top + 1;
            (match x { shifted => 1, _ => 0 }) + (match y { max => 1, _ => 0 })
        }",
    );
}

#[test]
fn a_failed_typed_fold_is_reported_only_when_a_pattern_needs_it() {
    clean("fn f() -> u8 { let a: u8 = 250; let n: u8 = (a + 9) - 4; n }");
    for (init, pattern, reason) in [
        ("(a + 9) - 4", "..bound", "`250 + 9` overflows `u8`"),
        ("a / (a - a)", "bound", "`250 / 0` divides by zero"),
        ("a << (a - 242)", "bound", "`250 << 8` has an invalid count"),
        ("-a", "bound", "`-(250)` overflows `u8`"),
    ] {
        let source = format!(
            "fn f(x: u8) -> i64 {{
                let a: u8 = 250;
                let value: u8 = {init};
                let bound = value;
                match x {{ {pattern} => 1, _ => 0 }}
            }}"
        );
        let diagnostics = errors(&source);
        let error = diagnostics.iter().find(|e| e.0 == K::NotConstant).unwrap();
        assert_eq!(error.2, "bound");
        assert!(error.1.contains(reason), "{diagnostics:?}");
    }
    let e = one_error(
        "fn f(x: u8) -> i64 {
            let mut base: u8 = 1;
            let typed: u8 = base + 1;
            base = 2;
            match x { typed => 1, _ => 0 }
        }",
    );
    assert_eq!(e.0, K::NotConstant);
    assert_eq!(e.2, "typed");
}

#[test]
fn integer_union_keeps_the_first_covering_alternative_in_source_order() {
    let e = one_error(&in_fn(
        "x: u8",
        "        10..20 => 0,\n        0..19 => 1,\n        12..15 => 2,\n        _ => 3,",
    ));
    assert_eq!(e.4.as_deref(), Some("`10..20` at 3:9 already matches it"));
    clean(&in_fn(
        "x: u64",
        "        18446744073709551615 => 0,\n        0 => 1,\n        1..18446744073709551615 => 2,",
    ));
}

#[test]
fn other_names_are_not_patterns() {
    for (decl, name) in [("    let mut m = 3;\n", "m"), ("    let c = g();\n", "c")] {
        let src = format!(
            "fn g() -> u8 {{\n    3\n}}\n\nfn f(x: u8, k: u8) -> i64 {{\n{decl}    match x {{\n        {name} => 1,\n        _ => 0,\n    }}\n}}"
        );
        let e = one_error(&src);
        assert_eq!(e.0, K::NotConstant);
        assert_eq!(
            e.1,
            format!("`{name}` is not a constant known while compiling, so it can't be a pattern")
        );
        assert_eq!(
            e.4.as_deref(),
            Some(format!("compare it in an `if` instead, as in `if v == {name} {{ … }}`").as_str())
        );
    }
    let e = one_error(&in_fn("x: u8, k: u8", "        k => 1,\n        _ => 0,"));
    assert_eq!(e.0, K::NotConstant);
}

#[test]
fn a_pattern_has_the_value_s_kind() {
    let e = one_error(&in_fn("x: u8", "        1.5 => 1,\n        _ => 0,"));
    assert_eq!(e.1, "there are no float patterns");
    assert_eq!(
        e.4.as_deref(),
        Some("compare floats in an `if`, as in `if x < 0.5 { … }`")
    );
    let e = one_error(&in_fn("x: u8", "        \"a\" => 1,\n        _ => 0,"));
    assert_eq!(
        e.1,
        "this pattern is a `str`, but the value matched is a `u8`"
    );
    let e = one_error(&in_fn(
        "x: str",
        "        true..false => 1,\n        _ => 0,",
    ));
    assert_eq!(e.1, "a range pattern's bounds are integers");
    // A value of unknown type takes its first pattern's kind.
    let e = one_error(
        "fn f(x) -> _ {\n    match x {\n        1 => 1,\n        \"a\" => 2,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(
        e.1,
        "this pattern is a `str`, but an earlier arm matches an integer"
    );
    let errs = errors(&in_fn("x: f32", "        _ => 1,"));
    assert!(errs.is_empty(), "{errs:#?}");
}

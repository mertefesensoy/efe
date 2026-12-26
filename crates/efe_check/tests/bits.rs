//! Stage G1b: bit operations and integer literal forms (decisions 107, 116,
//! 117 and 120's D2, D3 and D6). Each rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

#[test]
fn and_or_xor_keep_the_operands_type() {
    let src = "fn f(a: u8, b: u8, t: tensor[i32; 4], k: i32) {\n    let x = a & b;\n    let y = a | b;\n    let z = a ^ b;\n    let w = t & k;\n    let v = t | 0xF0;\n    let u = a & 0x0F;\n}";
    clean(src);
    for e in ["a & b", "a | b", "a ^ b", "a & 0x0F"] {
        assert_eq!(type_of(src, e, 0), "u8", "{e}");
    }
    assert_eq!(type_of(src, "t & k", 0), "tensor[i32; 4]");
    assert_eq!(type_of(src, "t | 0xF0", 0), "tensor[i32; 4]");
}

#[test]
fn a_shift_has_the_left_type_and_any_integer_count() {
    // Decision 117: the count may be any integer type.
    let src = "fn f(x: u8, n: i64, m: u32, t: tensor[i16; 3]) {\n    let a = x << n;\n    let b = x >> m;\n    let c = 1 << n;\n    let d = t << 2;\n    let e = t >> [1_u8, 2, 3];\n}";
    clean(src);
    assert_eq!(type_of(src, "x << n", 0), "u8");
    assert_eq!(type_of(src, "x >> m", 0), "u8");
    // An untyped left side keeps its own type, `i64` by default.
    assert_eq!(type_of(src, "1 << n", 0), "i64");
    assert_eq!(type_of(src, "t << 2", 0), "tensor[i16; 3]");
    assert_eq!(type_of(src, "t >> [1_u8, 2, 3]", 0), "tensor[i16; 3]");
    // The left side takes its type from the context, as `+` does.
    clean("fn f(n: i64) -> u8 {\n    1 << n\n}");
}

#[test]
fn not_is_bitwise_on_integers_and_logical_on_bool() {
    let src = "fn f(a: u8, p: bool, t: tensor[i4; 2]) {\n    let x = !a;\n    let y = !p;\n    let z = !t;\n    let m: u8 = !0;\n}";
    clean(src);
    assert_eq!(type_of(src, "!a", 0), "u8");
    assert_eq!(type_of(src, "!p", 0), "bool");
    assert_eq!(type_of(src, "!t", 0), "tensor[i4; 2]");
    let e = one_error("fn f(x: f32) { let y = !x; }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`!` needs a `bool` or an integer, not `f32`");
    assert_eq!(e.4.as_deref(), Some("use `-` to negate a number"));
    let e = one_error("fn f(x: tensor[E; N]) -> tensor[E; N] { !x }");
    assert_eq!(e.1, "`!` needs a `bool` or an integer, not `E`");
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature, as in `where E: int`, for bitwise not")
    );
    clean("fn f(x: tensor[E; N]) -> tensor[E; N] where E: int {\n    !x\n}");
}

#[test]
fn bit_operators_need_one_integer_type() {
    let e = one_error("fn f(a: i32, b: i64) { let c = a & b; }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(
        e.1,
        "`&` needs one element type on both sides, but these are `i32` and `i64`"
    );
    one_error("fn f(a: u8, b: i8) { let c = a | b; }");
    one_error("fn f(a: u16, b: u32) { let c = a ^ b; }");
}

#[test]
fn bit_operators_reject_bool_and_floats_with_hints() {
    let cases = [
        (
            "p & q",
            "`&` works on integers, not `bool`",
            "for logic on `bool`, use `&&`",
        ),
        (
            "p | q",
            "`|` works on integers, not `bool`",
            "for logic on `bool`, use `||`",
        ),
        (
            "p ^ q",
            "`^` works on integers, not `bool`",
            "for exclusive or on `bool`, use `!=`",
        ),
        (
            "x ^ 2.0",
            "`^` works on integers, not `f32`",
            "`^` is exclusive or; for a power, write `x ** 2.0`",
        ),
    ];
    for (expr, message, hint) in cases {
        let src = format!("fn f(p: bool, q: bool, x: f32) {{ let y = {expr}; }}");
        let e = one_error(&src);
        assert_eq!(e.0, K::WrongOperand, "{expr}");
        assert_eq!(e.1, message, "{expr}");
        assert_eq!(e.4.as_deref(), Some(hint), "{expr}");
    }
    // The `**` hint's own code checks.
    clean("fn f(x: f32) -> f32 {\n    x ** 2.0\n}");
    let e = one_error("fn f(x: f32) { let y = x << 1; }");
    assert_eq!(e.1, "`<<` works on integers, not `f32`");
    assert_eq!(e.4, None);
    let e = one_error("fn f(x: u8, y: f32) { let z = x >> y; }");
    assert_eq!(e.1, "`>>` works on integers, not `f32`");
    let e = one_error("fn f() { let z = 1.5 & 1; }");
    assert_eq!(e.1, "`&` works on integers, not `{float}`");
    // A dtype variable needs `int`.
    let e = one_error("fn f(x: tensor[E; N]) -> tensor[E; N] where E: number { x & x }");
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: int`")
    );
    clean("fn f(x: tensor[E; N], n: i64) -> tensor[E; N] where E: int {\n    (x & x) << n\n}");
}

#[test]
fn shift_counts_known_here_are_checked_per_type() {
    // Decision 107: a count that is negative or at least the width is a
    // compile error when it is known, for every integer type, `i4` too.
    let widths = [
        ("i4", 4),
        ("i8", 8),
        ("u8", 8),
        ("i16", 16),
        ("u16", 16),
        ("i32", 32),
        ("u32", 32),
        ("i64", 64),
        ("u64", 64),
    ];
    for (ty, w) in widths {
        clean(&format!(
            "fn f(x: {ty}) {{ let a = x << {}; let b = x >> 0; }}",
            w - 1
        ));
        let e = one_error(&format!("fn f(x: {ty}) {{ let a = x << {w}; }}"));
        assert_eq!(e.0, K::WrongOperand, "{ty}");
        assert_eq!(
            e.1,
            format!(
                "shift count {w} is out of range for `{ty}`, which has {w} bits: it must be 0 to {}",
                w - 1
            )
        );
        assert_eq!(e.2, w.to_string());
        let e = one_error(&format!("fn f(x: {ty}) {{ let a = x >> -1; }}"));
        assert_eq!(e.1, "a shift count can't be negative: -1");
    }
    // Literals that no `i64` holds, or only its lowest value, whose digits
    // alone don't fit one. They passed, and stopped when the program ran.
    for (ty, w) in widths {
        for op in ["<<", ">>"] {
            for (count, value) in [
                ("9223372036854775807", "9223372036854775807"),
                ("9223372036854775808", "9223372036854775808"),
                ("(9223372036854775808)", "9223372036854775808"),
                ("9223372036854775808_u64", "9223372036854775808"),
                ("0xFFFF_FFFF_FFFF_FFFF", "18446744073709551615"),
                ("18446744073709551615", "18446744073709551615"),
            ] {
                let e = one_error(&format!("fn f(x: {ty}) {{ let a = x {op} {count}; }}"));
                assert_eq!(e.0, K::WrongOperand, "{ty} {op} {count}");
                assert_eq!(
                    e.1,
                    format!(
                        "shift count {value} is out of range for `{ty}`, which has {w} bits: it must be 0 to {}",
                        w - 1
                    )
                );
                assert_eq!(e.2, count, "{ty} {op}");
            }
            for count in ["-9223372036854775808", "-(9223372036854775808)"] {
                let e = one_error(&format!("fn f(x: {ty}) {{ let a = x {op} {count}; }}"));
                assert_eq!(e.1, "a shift count can't be negative: -9223372036854775808");
                assert_eq!(e.2, count, "{ty} {op}");
            }
        }
    }
    // Beyond every integer type, the literal alone is the error.
    for count in ["18446744073709551616", "-9223372036854775809"] {
        let e = one_error(&format!("fn f(x: i64) {{ let a = x << {count}; }}"));
        assert_eq!(e.0, K::LiteralRange, "{count}");
    }
    // A count from a constant, and the left side's type from the context.
    let e = one_error("let K = 9;\nfn f(x: u8) { let a = x << K; }");
    assert_eq!(e.2, "K");
    let e = one_error("fn f() { let a: i4 = 1 << 5; }");
    assert_eq!(
        e.1,
        "shift count 5 is out of range for `i4`, which has 4 bits: it must be 0 to 3"
    );
    // An untyped left side is an `i64`.
    let e = one_error("fn f() { let a = 1 << 64; }");
    assert!(e.1.contains("for `i64`"), "{}", e.1);
    // A count known only when the program runs is checked then.
    clean("fn f(x: u8, n: i64) { let a = x << n; }");
}

#[test]
fn radix_literals_are_values_in_any_integer_type() {
    // Decision 116: a radix literal is a value; its range is checked as a
    // decimal one is (decision 77), and its text is shown as written.
    clean(
        "fn f() {\n    let a: u8 = 0xFF;\n    let b: i8 = -0x80;\n    let c: i4 = 0b111;\n    let d: u64 = 0xFFFF_FFFF_FFFF_FFFF;\n    let e = 0o17 + 017;\n    let g: f32 = 0x10;\n}",
    );
    let e = one_error("fn f() { let a: u8 = 0x100; }");
    assert_eq!(e.0, K::LiteralRange);
    assert_eq!(
        e.1,
        "integer literal `0x100` doesn't fit `u8`, which holds 0 to 255"
    );
    let e = one_error("fn f() { let a = 0xFF_i8; }");
    assert_eq!(
        e.1,
        "integer literal `0xFF_i8` doesn't fit `i8`, which holds -128 to 127"
    );
    let e = one_error("fn f() { let a: i4 = 0b1000; }");
    assert_eq!(
        e.1,
        "integer literal `0b1000` doesn't fit `i4`, which holds -8 to 7"
    );
    // An integer literal of a float type: the float's range, by its value.
    let e = one_error("fn f() { let a: f8e4m3 = 0x1FF; }");
    assert_eq!(
        e.1,
        "integer literal `0x1FF` is beyond the finite range of `f8e4m3`"
    );
    // 2**64 is an `i64` literal that doesn't fit, as in decimal (a `let
    // mut` is an `i64`; an immutable `let` would adapt, decision 128).
    let e = one_error("fn f() { let mut a = 0x1_0000_0000_0000_0000; }");
    assert!(e.1.contains("doesn't fit `i64`"), "{}", e.1);
    // 2**128 is beyond every integer type; reported as its decimal
    // spelling is, with the text as written.
    let hex = format!("0x1{}", "0".repeat(32));
    let decimal = "340282366920938463463374607431768211456";
    let h = one_error(&format!("fn f() {{ let a = {hex}; }}"));
    let d = one_error(&format!("fn f() {{ let a = {decimal}; }}"));
    assert_eq!(h.1.replace(&hex, decimal), d.1);
}

#[test]
fn constants_fold_through_bit_operators() {
    // A constant from bit operators is a size like any other: `K` is 8.
    clean(
        "let K = 1 << 3;\nlet M = 0xF0 >> 4;\nfn f(x: tensor[f32; K], y: tensor[f32; M]) -> tensor[f32; 8] {\n    x\n}\nfn g(y: tensor[f32; 15]) -> tensor[f32; M] {\n    y\n}",
    );
    let e = one_error(
        "let K = 0b1010 & 0b0110;\nfn f(x: tensor[f32; K]) -> tensor[f32; 3] {\n    x\n}",
    );
    assert_eq!(e.0, K::Mismatch);
    // Hex sizes in a type.
    clean("fn f(x: tensor[f32; 0x10]) -> tensor[f32; 16] {\n    x\n}");
    assert!(errors("let K = 1 << 3;\nfn f(x: tensor[f32; K]) {}").is_empty());
}

#[test]
fn a_shift_folds_only_with_the_width_it_will_have() {
    // `0x80_u8 << 1` is 0 when the program runs (the bit is pushed out), so
    // indexing with it is fine: the checker must not believe 256.
    clean("fn f() -> u8 {\n    \"abc\"[0x80_u8 << 1]\n}");
    // An untyped left side gets its width later (it may become an `i4`), so
    // nothing is folded; an untyped constant runs as an `i64` and folds.
    clean("let W = 0x80 << 1;\nfn g(x: tensor[f32; W]) -> tensor[f32; 256] {\n    x\n}");
    // In a body, an untyped `0x80 << 1` isn't folded: its width comes
    // later, so the offset is checked when the program runs.
    clean("fn f() -> u8 {\n    \"abc\"[0x80 << 1]\n}");
}

#[test]
fn constants_built_from_bit_operators_stay_untyped() {
    // Decision 40: an unannotated constant adapts to each use, as `63`
    // would; one built with bit operators too.
    clean(
        "let MASK = (1 << 6) - 1;\nlet HIGH = 0xF0 | 0x0F;\nfn f(op: u32, b: u8) -> u32 {\n    let low = b & HIGH;\n    op & MASK\n}",
    );
}

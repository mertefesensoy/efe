//! Decision 128 (Stage G1d): an immutable `let` without an annotation whose
//! value is a constant expression (number literals, arithmetic and bit
//! operators, constants) adapts to each use, like a top-level constant. Its
//! value is computed where the `let` is, weak (an `i64` or `f64`), and each
//! use converts it with an `adapt` op. A `let mut` keeps a fixed type
//! (decision 40).

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

/// The first compile error of `src`, with its hint: `message | hint`.
fn compile_error(src: &str) -> String {
    let parsed = efe_parser::parse(src);
    let resolved = efe_resolve::resolve(src, &parsed.file);
    let checked = efe_check::check(src, &parsed.file, &resolved);
    let e = checked.diagnostics.first().expect("a compile error");
    format!("{} | {}", e.message, e.hint.clone().unwrap_or_default())
}

fn main_body(body: &str) -> String {
    format!("fn main() {{\n{body}\n}}\n")
}

#[test]
fn a_local_mask_adapts_to_each_use() {
    // The owner's case: a compile error before G1d.
    let src = main_body(
        "    let w = 0xFFFF_u32;\n    let b = 0xFF_u8;\n    let mask = 0x3F;\n    print(w & mask, b & mask, mask);",
    );
    assert_eq!(run(&src), "63 63 63\n");
    // `!m` takes the `u8` first, as `!0x0F` would beside a `u8`.
    let src = main_body("    let b = 0xFF_u8;\n    let m = 0x0F;\n    print(b & !m);");
    assert_eq!(run(&src), "240\n");
    // A constant built from another, or from a top-level one.
    let src = format!(
        "let TOP = 0x30;\n\n{}",
        main_body(
            "    let w = 0xFFFF_u32;\n    let low = 0x0F;\n    let both = low | TOP;\n    let both = both + 1;\n    print(w & both, 0xFF_u8 & both);"
        )
    );
    assert_eq!(run(&src), "64 64\n");
    // A float constant meets `bf16` and `f32`.
    let src = main_body("    let lr = 0.1;\n    print(1.0_bf16 * lr, 1.0_f32 * lr, 2.0_f16 * lr);");
    assert_eq!(run(&src), "0.1 0.1 0.2\n");
    // A size, as before.
    let src = main_body("    let n = 3;\n    print(zeros(n), len(zeros(n)));");
    assert_eq!(run(&src), "[0.0, 0.0, 0.0] 3\n");
}

#[test]
fn the_value_is_computed_where_the_let_is() {
    // The owner's case for keeping it local: a `let` in a function never
    // called computes nothing, so `1 / 0` there stops nothing.
    let src =
        "fn never() {\n    let d = 1 / 0;\n    print(d);\n}\n\nfn main() {\n    print(1);\n}\n";
    assert_eq!(run(src), "1\n");
    // Called, it fails there.
    let src = "fn sometimes() {\n    let d = 1 / 0;\n    print(d);\n}\n\nfn main() {\n    sometimes();\n}\n";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: integer division by zero: 1 / 0"),
        "{e}"
    );
    assert!(e.contains("t.efe:2:13"), "{e}");
}

#[test]
fn a_float_expression_rounds_once_from_f64() {
    // A deliberate change (decision 128): computed as an `f64` and rounded
    // once at its use, as a top-level constant is, where it used to round
    // each step in `f32` (0.21000001).
    let local = main_body("    let t = 0.1 * 0.1 + 0.2;\n    print(t);");
    let top = "let T = 0.1 * 0.1 + 0.2;\n\nfn main() {\n    print(T);\n}\n";
    assert_eq!(run(&local), "0.21\n");
    assert_eq!(run(top), "0.21\n");
    // A `let mut` still computes in `f32`.
    let fixed = main_body("    let mut t = 0.1 * 0.1 + 0.2;\n    print(t);");
    assert_eq!(run(&fixed), "0.21000001\n");
}

#[test]
fn a_value_that_doesnt_fit_its_use_is_an_error_there() {
    // Typed, the value is known while compiling, so the use is a compile
    // error, as `b + 300` is (decision 137), local or top-level.
    let local = main_body("    let b = 1_u8;\n    let k = 300;\n    print(b + k);");
    assert_eq!(
        compile_error(&local),
        "`k` is 300, and `u8` holds only 0 to 255 | "
    );
    // A constant from bit operators gets the decision-125 hint.
    for src in [
        main_body("    let x = 1_i8;\n    let k = 1 << 7;\n    print(x & k);"),
        "let K = 1 << 7;\n\nfn main() {\n    let x = 1_i8;\n    print(x & K);\n}\n".to_owned(),
    ] {
        let e = compile_error(&src);
        assert!(e.contains("is 128, and `i8` holds only -128 to 127"), "{e}");
        assert!(e.contains("as in `!i8(0x0F)`"), "{e}");
    }
    // Untyped, the use's type is known only when the program runs: an error
    // there, at the use, with the hint where bit operators made the value.
    let src = "fn u(x) {\n    let k = 300;\n    print(x + k);\n}\n\nfn main() {\n    u(1_u8);\n}\n";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: can't convert 300 to `u8`, which holds 0 to 255"),
        "{e}"
    );
    assert!(e.contains("t.efe:3:11") && !e.contains("help:"), "{e}");
    let src =
        "let K = 1 << 7;\n\nfn u(x) {\n    print(x & K);\n}\n\nfn main() {\n    u(1_i8);\n}\n";
    let e = error(src);
    assert!(
        e.contains("can't convert 128 to `i8`") && e.contains("as in `!i8(0x0F)`"),
        "{e}"
    );
    // A weak literal holds `u64` values too: a full 64-bit mask works locally.
    let src = main_body(
        "    let all = 0xFFFF_FFFF_FFFF_FFFF;\n    let x = 12345678901_u64;\n    print(x & all);",
    );
    assert_eq!(run(&src), "12345678901\n");
}

#[test]
fn adaptive_locals_move_like_any_value() {
    // An adaptive local read once moves into its `adapt`; read in a loop,
    // it is shared. Either way the output is the same with moves off.
    let src = main_body(
        "    let mask = 0x0F;\n    let mut sum = 0_u32;\n    for i in 0..4 {\n        sum = sum + (u32(i) & mask);\n    }\n    let once = 0x30;\n    print(sum, 0xFF_u8 & once);",
    );
    let on = outcome(&src, &Options::default()).expect("runs").0;
    let off = outcome(
        &src,
        &Options {
            moves: false,
            ..Options::default()
        },
    )
    .expect("runs")
    .0;
    assert_eq!(on, "6 48\n");
    assert_eq!(on, off);
}

#[test]
fn a_top_level_constant_is_weak_like_a_local_one() {
    // Decision 136: computed as a weak value, so it holds `u64` values and
    // `i64::MAX + 1`, which a typed `i64` computation refused at start.
    let src = "let ALL = 0xFFFF_FFFF_FFFF_FFFF;\nlet K = 9223372036854775807 + 1;\n\nfn main() {\n    let x = 12345678901_u64;\n    print(x & ALL, K, 1_u64 + K);\n}\n";
    assert_eq!(
        run(src),
        "12345678901 9223372036854775808 9223372036854775809\n"
    );
    // Floats are computed in `f64` as before, and convert at each use.
    let src = "let LR = 0.1;\nlet T = 0.1 * 0.1 + 0.2;\n\nfn main() {\n    print(1.0_bf16 * LR, 1.0_f32 * LR, LR, T);\n}\n";
    assert_eq!(run(src), "0.1 0.1 0.1 0.21\n");
}

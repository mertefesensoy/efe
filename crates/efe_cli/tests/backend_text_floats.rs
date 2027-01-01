//! What the backend prints and refuses for floats that are shown, or become another number.

mod backend_common;

use backend_common::texts::text_with_globals;
use backend_common::{assemble, compile, program, program_part, well_formed};

/// The code of `print`, and of each conversion that can fail.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_text_of_printed_floats() {
    text_with_globals("float_text");
}

/// A constant becomes an `f32` while compiling. The checker refuses one that no `f32` holds, but
/// somebody may write such an IR. Then the program is compiled, and a run that gets there stops.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_constant_that_no_f32_holds() {
    let src = "fn same(a: f32) -> f32 { a }\nfn main() {\n    let n = 2.5;\n    print(same(n), f32(n), n);\n}\n";
    let checks = |digits: &str| {
        let mut out = program(src);
        let old = "const 2.5 : {float}";
        assert_eq!(out.ir.matches(old).count(), 1, "{}", out.ir);
        out.ir = out.ir.replace(old, &format!("const {digits} : {{float}}"));
        let got = compile(&[out]).remove(0);
        assert!(!got.starts_with("error"), "{digits}: {got}");
        well_formed(&got);
        assert_eq!(assemble(&got, None), "", "{digits}");
        program_part(&got)
            .matches("call rt.fail.adapt_float")
            .count()
    };
    assert_eq!(checks("2.5"), 0);
    assert_eq!(checks("3.4028235677973362e38"), 0);
    // One check, for `same(n)`. `f32(n)` gives an infinity.
    assert_eq!(checks("3.4028235677973366e38"), 1);
    assert_eq!(checks("-1e39"), 1);
}

/// The checker makes no number without a type from one that has a type, but somebody may write
/// such an IR.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn refuses_to_take_the_type_of_a_float() {
    let src = "fn f(a: f32) -> i32 { i32(a) }\nfn main() { print(f(1.5)); }\n";
    for to in ["{integer}", "{float}"] {
        let mut other = program(src);
        let old = "convert %a : i32";
        assert_eq!(other.ir.matches(old).count(), 1, "{}", other.ir);
        other.ir = other.ir.replace(old, &format!("convert %a : {to}"));
        assert_eq!(
            compile(&[other])[0],
            format!(
                "error: main.efe:1:23: the native backend can't compile `convert` of `f32` as `{to}` yet"
            )
        );
    }
}

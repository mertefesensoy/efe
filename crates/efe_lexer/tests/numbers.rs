//! Integer and float literals, separators, exponents and dtype suffixes.

mod common;

use common::{errs, float, ident, int, kinds};
use efe_lexer::{Dtype, LexErrorKind as E, TokenKind as K};

fn int_s(digits: &str, dtype: Dtype) -> K<'_> {
    K::Int {
        digits,
        suffix: Some(dtype),
    }
}

fn float_s(digits: &str, dtype: Dtype) -> K<'_> {
    K::Float {
        digits,
        suffix: Some(dtype),
    }
}

#[test]
fn integers() {
    assert_eq!(kinds("0"), [int("0")]);
    assert_eq!(kinds("42"), [int("42")]);
    assert_eq!(kinds("007"), [int("007")]);
    assert_eq!(
        kinds("1_000_000"),
        [int("1_000_000")],
        "digit slice keeps separators"
    );
}

#[test]
fn floats() {
    assert_eq!(kinds("1e-4"), [float("1e-4")]);
    assert_eq!(kinds("3.0E+10"), [float("3.0E+10")]);
    assert_eq!(kinds("2.5e-3_bf16"), [float_s("2.5e-3", Dtype::Bf16)]);
    assert_eq!(kinds("1.5"), [float("1.5")]);
    assert_eq!(kinds("6.02e23"), [float("6.02e23")]);
    assert_eq!(kinds("1E5"), [float("1E5")]);
    assert_eq!(kinds("1_000.000_1"), [float("1_000.000_1")]);
    assert_eq!(
        kinds("1e1_0"),
        [float("1e1_0")],
        "the same separator rule applies in exponents"
    );
}

#[test]
fn dot_after_digits() {
    assert_eq!(kinds("0..10"), [int("0"), K::DotDot, int("10")]);
    assert_eq!(kinds("1.*x"), [int("1"), K::DotStar, ident("x")]);
    assert_eq!(kinds("t.T"), [ident("t"), K::Dot, ident("T")]);
    assert_eq!(kinds(".5"), [K::Dot, int("5")]);
    assert_eq!(kinds("1."), [int("1"), K::Dot]);
    assert_eq!(kinds("1.e5"), [int("1"), K::Dot, ident("e5")]);
    assert_eq!(kinds("1..=2"), [int("1"), K::DotDot, K::Eq, int("2")]);
    assert_eq!(kinds("1.5.6"), [float("1.5"), K::Dot, int("6")]);
}

#[test]
fn chained_tuple_like_access_lexes_a_float() {
    // Documented quirk shared with Rust: `x.0.1` holds the float `0.1`. A parser
    // that wants tuple indexing must split it.
    assert_eq!(kinds("x.0.1"), [ident("x"), K::Dot, float("0.1")]);
}

#[test]
fn negative_numbers_are_minus_then_literal() {
    assert_eq!(kinds("-1"), [K::Minus, int("1")]);
    assert_eq!(kinds("-1e-4"), [K::Minus, float("1e-4")]);
    assert_eq!(kinds("x-1"), [ident("x"), K::Minus, int("1")]);
}

#[test]
fn spec_suffix_examples() {
    assert_eq!(kinds("1e-4_f16"), [float_s("1e-4", Dtype::F16)]);
    assert_eq!(kinds("0.5_bf16"), [float_s("0.5", Dtype::Bf16)]);
    assert_eq!(kinds("8_i4"), [int_s("8", Dtype::I4)]);
    assert_eq!(kinds("1_000_f32"), [int_s("1_000", Dtype::F32)]);
}

#[test]
fn every_dtype_suffix() {
    for dtype in Dtype::ALL {
        let on_int = format!("7_{dtype}");
        assert_eq!(kinds(&on_int), [int_s("7", dtype)], "{on_int}");
        let on_float = format!("0.25_{dtype}");
        assert_eq!(kinds(&on_float), [float_s("0.25", dtype)], "{on_float}");
        let on_exp = format!("1e-3_{dtype}");
        assert_eq!(kinds(&on_exp), [float_s("1e-3", dtype)], "{on_exp}");
    }
}

#[test]
fn suffix_need_not_fit_the_literal() {
    assert_eq!(kinds("3_f32"), [int_s("3", Dtype::F32)]);
    assert_eq!(kinds("0.5_i8"), [float_s("0.5", Dtype::I8)]);
}

#[test]
fn suffix_ends_at_non_identifier_char() {
    assert_eq!(kinds("2_u8+1"), [int_s("2", Dtype::U8), K::Plus, int("1")]);
    assert_eq!(
        kinds("[4_i64]"),
        [K::LBracket, int_s("4", Dtype::I64), K::RBracket]
    );
}

#[test]
fn unknown_suffix_is_one_error() {
    assert_eq!(kinds("3_f128"), [K::Error]);
    assert_eq!(errs("3_f128"), [(E::UnknownSuffix, "3_f128")]);
    assert_eq!(errs("1.5_foo + 1"), [(E::UnknownSuffix, "1.5_foo")]);
    assert_eq!(
        errs("3_F32"),
        [(E::UnknownSuffix, "3_F32")],
        "suffixes are case-sensitive"
    );
    assert_eq!(errs("1_f32x"), [(E::UnknownSuffix, "1_f32x")]);
    assert_eq!(errs("1_f32_0"), [(E::UnknownSuffix, "1_f32_0")]);
}

#[test]
fn trailing_underscore() {
    assert_eq!(kinds("1_"), [K::Error]);
    assert_eq!(errs("1_"), [(E::TrailingUnderscore, "1_")]);
    assert_eq!(kinds("1_ + 2"), [K::Error, K::Plus, int("2")]);
    assert_eq!(
        errs("1__000"),
        [(E::TrailingUnderscore, "1__000")],
        "one error for the run"
    );
    assert_eq!(errs("1.5_"), [(E::TrailingUnderscore, "1.5_")]);
    assert_eq!(errs("1_∇"), [(E::TrailingUnderscore, "1_∇")]);
}

#[test]
fn identifier_chars_glued_to_a_number() {
    assert_eq!(kinds("3abc"), [K::Error]);
    assert_eq!(errs("3abc"), [(E::IdentAfterNumber, "3abc")]);
    assert_eq!(errs("2else"), [(E::IdentAfterNumber, "2else")]);
    assert_eq!(errs("1ex"), [(E::IdentAfterNumber, "1ex")]);
    assert_eq!(errs("3θ"), [(E::IdentAfterNumber, "3θ")]);
    assert_eq!(errs("1.5x₁"), [(E::IdentAfterNumber, "1.5x₁")]);
    assert_eq!(kinds("3abc + 4"), [K::Error, K::Plus, int("4")]);
}

#[test]
fn exponent_without_digits() {
    assert_eq!(errs("1e"), [(E::MissingExponentDigits, "1e")]);
    assert_eq!(errs("1e+"), [(E::MissingExponentDigits, "1e+")]);
    assert_eq!(errs("1E-"), [(E::MissingExponentDigits, "1E-")]);
    assert_eq!(errs("2.5e"), [(E::MissingExponentDigits, "2.5e")]);
    assert_eq!(
        errs("1e+x"),
        [(E::MissingExponentDigits, "1e+x")],
        "one error for the run"
    );
    assert_eq!(kinds("1e;"), [K::Error, K::Semi]);
    assert_eq!(kinds("1e-*2"), [K::Error, K::Star, int("2")]);
}

#[test]
fn superscript_after_a_number_is_separate() {
    // `²` is not an identifier char, so it is not glued onto the number.
    assert_eq!(kinds("3²"), [int("3"), K::Error]);
}

// ----- Hex, octal and binary literals (decision 116) -----

#[test]
fn radix_literals_keep_their_prefix_and_separators() {
    use efe_lexer::{Dtype, int_value};
    let cases: [(&str, &str, Option<Dtype>, u128); 9] = [
        ("0x3F", "0x3F", None, 0x3F),
        ("0xdead_BEEF", "0xdead_BEEF", None, 0xDEAD_BEEF),
        ("0b1010", "0b1010", None, 10),
        ("0b1010_0101", "0b1010_0101", None, 0xA5),
        ("0o17", "0o17", None, 15),
        ("0xFF_u8", "0xFF", Some(Dtype::U8), 255),
        ("0b111_i4", "0b111", Some(Dtype::I4), 7),
        (
            "0x8000_0000_u32",
            "0x8000_0000",
            Some(Dtype::U32),
            0x8000_0000,
        ),
        ("0x1_f3", "0x1_f3", None, 0x1F3),
    ];
    for (src, digits, suffix, value) in cases {
        assert_eq!(kinds(src), [K::Int { digits, suffix }], "{src}");
        assert_eq!(int_value(digits), Some(value), "{src}");
    }
    // A leading zero alone is decimal, as in Rust.
    assert_eq!(kinds("017"), [int("017")]);
    assert_eq!(int_value("017"), Some(17));
    // `.` after a radix literal is a field or a range, not a fraction.
    assert_eq!(kinds("0x1..4"), [int("0x1"), K::DotDot, int("4")]);
    assert_eq!(kinds("0b1.x"), [int("0b1"), K::Dot, ident("x")]);
}

#[test]
fn radix_literal_errors() {
    let cases: [(&str, E); 16] = [
        ("0x", E::MissingRadixDigits(16)),
        ("0b", E::MissingRadixDigits(2)),
        ("0o_7", E::MissingRadixDigits(8)),
        (
            "0b102",
            E::InvalidDigit {
                base: 2,
                digit: '2',
            },
        ),
        (
            "0b2",
            E::InvalidDigit {
                base: 2,
                digit: '2',
            },
        ),
        (
            "0o18",
            E::InvalidDigit {
                base: 8,
                digit: '8',
            },
        ),
        (
            "0xFG",
            E::InvalidDigit {
                base: 16,
                digit: 'G',
            },
        ),
        (
            "0xg",
            E::InvalidDigit {
                base: 16,
                digit: 'g',
            },
        ),
        ("0x1.5", E::RadixNotInteger(16)),
        ("0x1_f32", E::RadixNotInteger(16)),
        ("0xA_bf16", E::RadixNotInteger(16)),
        ("0b1_f64", E::RadixNotInteger(2)),
        ("0x1_", E::TrailingUnderscore),
        ("0x1__2", E::TrailingUnderscore),
        ("0b1_u8x", E::UnknownSuffix),
        ("0X1F", E::UppercaseRadixPrefix('X')),
    ];
    for (src, kind) in cases {
        assert_eq!(kinds(src), [K::Error], "{src}");
        assert_eq!(errs(src), [(kind, src)], "{src}");
    }
    assert_eq!(errs("0B1"), [(E::UppercaseRadixPrefix('B'), "0B1")]);
    assert_eq!(errs("0O7"), [(E::UppercaseRadixPrefix('O'), "0O7")]);
    // As `1_f32x` is in decimal: the run after `_` isn't a suffix.
    assert_eq!(errs("0xFF_u8θ"), [(E::UnknownSuffix, "0xFF_u8θ")]);
    assert_eq!(errs("0xFFθ"), [(E::IdentAfterNumber, "0xFFθ")]);
    // The bad literal is one token; lexing goes on after it.
    assert_eq!(kinds("0b12 + 1"), [K::Error, K::Plus, int("1")]);
}

#[test]
fn a_long_radix_literal_lexes_in_linear_time() {
    // Each `_` looks at most 7 chars ahead for a suffix, so 100,000
    // separators take one pass (a look at the whole rest at every `_` would
    // be 10^10 steps).
    let src = format!("0x{}1", "1_".repeat(100_000));
    let start = std::time::Instant::now();
    let out = efe_lexer::lex(&src);
    assert!(out.errors.is_empty());
    assert!(matches!(out.tokens[0].kind, K::Int { suffix: None, .. }));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    // A suffix after many separators is still found.
    let src = format!("0b{}1_u64", "1_".repeat(10_000));
    let out = efe_lexer::lex(&src);
    assert!(matches!(
        out.tokens[0].kind,
        K::Int {
            suffix: Some(efe_lexer::Dtype::U64),
            ..
        }
    ));
}

//! Keywords and identifiers, including Unicode, `∇`/`∂`, subscripts and superscripts.

mod common;

use common::{errs, ident, kinds};
use efe_lexer::{LexErrorKind, TokenKind as K, lex};

#[test]
fn every_keyword() {
    let src = "fn let mut tensor grad layer if else for while return true false";
    assert_eq!(
        kinds(src),
        [
            K::Fn,
            K::Let,
            K::Mut,
            K::Tensor,
            K::Grad,
            K::Layer,
            K::If,
            K::Else,
            K::For,
            K::While,
            K::Return,
            K::True,
            K::False,
        ]
    );
}

#[test]
fn keyword_prefixes_and_extensions_are_identifiers() {
    assert_eq!(
        kinds("layers gradient"),
        [ident("layers"), ident("gradient")]
    );
    for name in [
        "tensors", "iff", "fn_", "_fn", "Fn", "LET", "return2", "falsey", "in",
    ] {
        assert_eq!(kinds(name), [ident(name)], "{name:?}");
    }
}

#[test]
fn ascii_identifiers() {
    assert_eq!(kinds("_"), [ident("_")]);
    assert_eq!(kinds("__init__"), [ident("__init__")]);
    assert_eq!(kinds("x1y2"), [ident("x1y2")]);
    assert_eq!(
        kinds("snake_case CamelCase"),
        [ident("snake_case"), ident("CamelCase")]
    );
}

#[test]
fn greek_identifiers() {
    assert_eq!(kinds("θ"), [ident("θ")]);
    assert_eq!(
        kinds("α β_2 Σ λx"),
        [ident("α"), ident("β_2"), ident("Σ"), ident("λx")]
    );
    assert_eq!(kinds("let θ = μ + σ;")[1], ident("θ"));
}

#[test]
fn nabla_and_partial() {
    assert_eq!(kinds("∇loss"), [ident("∇loss")]);
    assert_eq!(kinds("∂L"), [ident("∂L")]);
    assert_eq!(kinds("∂L/∂θ"), [ident("∂L"), K::Slash, ident("∂θ")]);
    assert_eq!(kinds("x∇"), [ident("x∇")]);
}

#[test]
fn subscript_digits_continue_identifiers() {
    assert_eq!(kinds("x₁"), [ident("x₁")]);
    assert_eq!(kinds("W₁₂ + b₀"), [ident("W₁₂"), K::Plus, ident("b₀")]);
}

#[test]
fn subscript_letters_continue_but_do_not_start() {
    assert_eq!(kinds("xᵢ"), [ident("xᵢ")]);
    assert_eq!(
        kinds("aₙ₋"),
        [ident("aₙ"), K::Error],
        "subscript minus is not a name char"
    );
    assert_eq!(kinds("ᵢx"), [K::Error, ident("x")]);
    assert_eq!(kinds("₁x"), [K::Error, ident("x")]);
}

#[test]
fn superscript_digit_is_not_part_of_a_name() {
    assert_eq!(kinds("x²"), [ident("x"), K::Error]);
    assert_eq!(
        errs("x²"),
        [(
            LexErrorKind::UnexpectedChar {
                first: '²',
                count: 1
            },
            "²"
        )]
    );
    let hint = lex("x²").errors[0].hint().unwrap();
    assert!(hint.contains("x ** 2"), "{hint}");
}

#[test]
fn superscript_letters_are_not_part_of_a_name() {
    // Without the superscript table, `is_alphabetic` would accept all of these.
    assert_eq!(kinds("xⁿ"), [ident("x"), K::Error]);
    assert_eq!(kinds("Aᵀ"), [ident("A"), K::Error]);
    assert_eq!(kinds("eⁱ"), [ident("e"), K::Error]);
    assert_eq!(kinds("Aᵀ @ B"), [ident("A"), K::Error, K::At, ident("B")]);
}

#[test]
fn combining_marks_are_not_identifier_chars() {
    // A known gap versus UAX #31: decomposed `é` (e + U+0301) splits.
    assert_eq!(kinds("e\u{301}"), [ident("e"), K::Error]);
    // Precomposed `é` (U+00E9) is alphabetic and fine.
    assert_eq!(kinds("\u{E9}t\u{E9}"), [ident("\u{E9}t\u{E9}")]);
}

#[test]
fn math_symbols_other_than_nabla_and_partial_are_errors() {
    assert_eq!(kinds("∑x"), [K::Error, ident("x")]);
    assert_eq!(kinds("a → b"), [ident("a"), K::Error, ident("b")]);
}

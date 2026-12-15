//! Operators and delimiters, including maximal munch and the lone `|` / `&` errors.

mod common;

use common::{errs, float, ident, int, kinds};
use efe_lexer::{LexErrorKind, TokenKind as K, lex};

#[test]
fn every_fixed_token_lexes_alone() {
    for kind in K::FIXED {
        let text = kind.fixed_text().unwrap();
        assert_eq!(kinds(text), [kind], "{text:?}");
    }
}

#[test]
fn all_fixed_tokens_in_one_line() {
    let src: Vec<&str> = K::FIXED.iter().map(|k| k.fixed_text().unwrap()).collect();
    assert_eq!(kinds(&src.join(" ")), K::FIXED);
}

#[test]
fn tensor_expressions() {
    assert_eq!(kinds("q @ k"), [ident("q"), K::At, ident("k")]);
    assert_eq!(kinds("x ** 2"), [ident("x"), K::StarStar, int("2")]);
    assert_eq!(
        kinds("x |> norm |> relu"),
        [
            ident("x"),
            K::PipeGt,
            ident("norm"),
            K::PipeGt,
            ident("relu")
        ]
    );
    assert_eq!(kinds("a .* b"), [ident("a"), K::DotStar, ident("b")]);
    assert_eq!(
        kinds("(q@k.T)**0.5"),
        [
            K::LParen,
            ident("q"),
            K::At,
            ident("k"),
            K::Dot,
            ident("T"),
            K::RParen,
            K::StarStar,
            float("0.5"),
        ]
    );
}

#[test]
fn logical_and_remainder_operators() {
    assert_eq!(kinds("!a"), [K::Bang, ident("a")]);
    assert_eq!(kinds("a && b"), [ident("a"), K::AmpAmp, ident("b")]);
    assert_eq!(kinds("a || b"), [ident("a"), K::PipePipe, ident("b")]);
    assert_eq!(kinds("a != b"), [ident("a"), K::BangEq, ident("b")]);
    assert_eq!(kinds("a % b"), [ident("a"), K::Percent, ident("b")]);
    assert_eq!(kinds("!!a"), [K::Bang, K::Bang, ident("a")]);
}

#[test]
fn pipe_pipe_beats_pipe_gt() {
    // Maximal munch takes `||` first, leaving `>`.
    assert_eq!(
        kinds("x ||> f"),
        [ident("x"), K::PipePipe, K::Gt, ident("f")]
    );
}

#[test]
fn lone_ampersand_is_an_error_with_hint() {
    assert_eq!(kinds("a & b"), [ident("a"), K::Error, ident("b")]);
    assert_eq!(errs("a & b"), [(LexErrorKind::LoneAmpersand, "&")]);
    let out = lex("a & b");
    assert_eq!(out.errors[0].hint().as_deref(), Some("did you mean &&?"));
    assert_eq!(
        out.errors[0].to_string(),
        "1:3: unexpected `&`; help: did you mean &&?"
    );
}

#[test]
fn lone_pipe_is_an_error_with_hint() {
    assert_eq!(kinds("a | b"), [ident("a"), K::Error, ident("b")]);
    assert_eq!(errs("a | b"), [(LexErrorKind::LonePipe, "|")]);
    let out = lex("a | b");
    assert_eq!(
        out.errors[0].hint().as_deref(),
        Some("did you mean || or |>?")
    );
    assert!(out.errors[0].to_string().contains("did you mean || or |>?"));
}

#[test]
fn maximal_munch() {
    assert_eq!(kinds("..."), [K::DotDot, K::Dot]);
    assert_eq!(kinds("..*"), [K::DotDot, K::Star]);
    assert_eq!(kinds(".**"), [K::DotStar, K::Star]);
    assert_eq!(kinds("***"), [K::StarStar, K::Star]);
    assert_eq!(kinds("!="), [K::BangEq]);
    assert_eq!(kinds("!=="), [K::BangEq, K::Eq]);
    assert_eq!(kinds("! ="), [K::Bang, K::Eq]);
    assert_eq!(kinds("==="), [K::EqEq, K::Eq]);
    assert_eq!(kinds("=>"), [K::Eq, K::Gt]);
    assert_eq!(kinds("<=>"), [K::LtEq, K::Gt]);
    assert_eq!(kinds("<-"), [K::Lt, K::Minus]);
    assert_eq!(kinds("-->"), [K::Minus, K::Arrow]);
    assert_eq!(kinds("|>>"), [K::PipeGt, K::Gt]);
    assert_eq!(kinds("|||"), [K::PipePipe, K::Error]);
    assert_eq!(kinds("&&&"), [K::AmpAmp, K::Error]);
    assert_eq!(kinds("a/b"), [ident("a"), K::Slash, ident("b")]);
    assert_eq!(kinds("a/ /b"), [ident("a"), K::Slash, K::Slash, ident("b")]);
}

#[test]
fn delimiters() {
    assert_eq!(
        kinds("f(a[0], {b: c});"),
        [
            ident("f"),
            K::LParen,
            ident("a"),
            K::LBracket,
            int("0"),
            K::RBracket,
            K::Comma,
            K::LBrace,
            ident("b"),
            K::Colon,
            ident("c"),
            K::RBrace,
            K::RParen,
            K::Semi,
        ]
    );
}

#[test]
fn arrow_in_signature() {
    assert_eq!(
        kinds("fn f(x: tensor) -> tensor"),
        [
            K::Fn,
            ident("f"),
            K::LParen,
            ident("x"),
            K::Colon,
            K::Tensor,
            K::RParen,
            K::Arrow,
            K::Tensor,
        ]
    );
}

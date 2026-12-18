//! Operators and delimiters, including maximal munch among `|`, `||`, `|>`,
//! `&`, `&&`, `<<` and `>>`.

mod common;

use common::{float, ident, int, kinds};
use efe_lexer::{TokenKind as K, lex};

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
fn bit_operators() {
    // Decision 107: `& | ^ << >>`, Rust's symbols.
    assert_eq!(kinds("a & b"), [ident("a"), K::Amp, ident("b")]);
    assert_eq!(kinds("a | b"), [ident("a"), K::Pipe, ident("b")]);
    assert_eq!(kinds("a ^ b"), [ident("a"), K::Caret, ident("b")]);
    assert_eq!(kinds("a << b"), [ident("a"), K::LtLt, ident("b")]);
    assert_eq!(kinds("a >> b"), [ident("a"), K::GtGt, ident("b")]);
    assert_eq!(kinds("!x"), [K::Bang, ident("x")]);
    assert!(lex("a & b | c ^ d << 1 >> 2").errors.is_empty());
}

#[test]
fn pipes_and_ampersands_by_maximal_munch() {
    // `||` and `|>` win over `|`; `&&` over `&` (decision 107).
    assert_eq!(kinds("a|b"), [ident("a"), K::Pipe, ident("b")]);
    assert_eq!(
        kinds("a | |> f"),
        [ident("a"), K::Pipe, K::PipeGt, ident("f")]
    );
    assert_eq!(kinds("a||b"), [ident("a"), K::PipePipe, ident("b")]);
    assert_eq!(kinds("a|>f"), [ident("a"), K::PipeGt, ident("f")]);
    assert_eq!(kinds("a| |b"), [ident("a"), K::Pipe, K::Pipe, ident("b")]);
    assert_eq!(kinds("a&b"), [ident("a"), K::Amp, ident("b")]);
    assert_eq!(kinds("a&&b"), [ident("a"), K::AmpAmp, ident("b")]);
    assert_eq!(kinds("a& &b"), [ident("a"), K::Amp, K::Amp, ident("b")]);
    assert_eq!(kinds("a&&&b"), [ident("a"), K::AmpAmp, K::Amp, ident("b")]);
}

#[test]
fn shifts_by_maximal_munch() {
    assert_eq!(kinds("a<<b"), [ident("a"), K::LtLt, ident("b")]);
    assert_eq!(kinds("a>>b"), [ident("a"), K::GtGt, ident("b")]);
    assert_eq!(kinds("<<="), [K::LtLt, K::Eq]);
    assert_eq!(kinds(">>="), [K::GtGt, K::Eq]);
    assert_eq!(kinds("<<<"), [K::LtLt, K::Lt]);
    assert_eq!(kinds(">>>"), [K::GtGt, K::Gt]);
    assert_eq!(kinds("< <"), [K::Lt, K::Lt]);
    assert_eq!(kinds("a<-1"), [ident("a"), K::Lt, K::Minus, int("1")]);
    assert_eq!(kinds("a<<-1"), [ident("a"), K::LtLt, K::Minus, int("1")]);
    assert_eq!(kinds("x->y"), [ident("x"), K::Arrow, ident("y")]);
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
    // `=>` is one token since Stage G2 (a `match` arm).
    assert_eq!(kinds("=>"), [K::FatArrow]);
    assert_eq!(kinds("==>"), [K::EqEq, K::Gt]);
    assert_eq!(kinds("=>="), [K::FatArrow, K::Eq]);
    assert_eq!(kinds("= >"), [K::Eq, K::Gt]);
    assert_eq!(kinds("a=>b"), [ident("a"), K::FatArrow, ident("b")]);
    assert_eq!(kinds("<=>"), [K::LtEq, K::Gt]);
    assert_eq!(kinds("<-"), [K::Lt, K::Minus]);
    assert_eq!(kinds("-->"), [K::Minus, K::Arrow]);
    assert_eq!(kinds("|>>"), [K::PipeGt, K::Gt]);
    assert_eq!(kinds("|||"), [K::PipePipe, K::Pipe]);
    assert_eq!(kinds("&&&"), [K::AmpAmp, K::Amp]);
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

#[test]
fn match_is_a_keyword_and_enum_a_name() {
    // Stage G2 (decision 150): `match` is a keyword, exact spelling only;
    // `enum` stays an identifier, contextual like `struct`.
    assert_eq!(kinds("match enum"), [K::Match, ident("enum")]);
    assert_eq!(
        kinds("enums matched Match _match"),
        [
            ident("enums"),
            ident("matched"),
            ident("Match"),
            ident("_match")
        ]
    );
}

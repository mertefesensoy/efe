//! Lines, columns, spans, `preceded_by_newline`, the BOM, and the `Eof` token.

mod common;

use common::{checked, ident, int, kinds};
use efe_lexer::{LexErrorKind, Span, Token, TokenKind as K, lex};

fn line_col(src: &str) -> Vec<(u32, u32)> {
    checked(src)
        .tokens
        .iter()
        .map(|t| (t.line, t.col))
        .collect()
}

fn newline_flags(src: &str) -> Vec<bool> {
    checked(src)
        .tokens
        .iter()
        .map(|t| t.preceded_by_newline)
        .collect()
}

#[test]
fn empty_input_gives_only_eof() {
    let out = lex("");
    assert_eq!(out.tokens.len(), 1);
    let eof = out.tokens[0];
    assert_eq!(eof.kind, K::Eof);
    assert_eq!(eof.span, Span::new(0, 0));
    assert_eq!((eof.line, eof.col, eof.preceded_by_newline), (1, 1, false));
    assert!(out.errors.is_empty());
}

#[test]
fn eof_after_trailing_whitespace() {
    let out = lex("x  \n ");
    let eof = *out.tokens.last().unwrap();
    assert_eq!(eof.span, Span::new(5, 5));
    assert_eq!((eof.line, eof.col, eof.preceded_by_newline), (2, 2, true));
}

#[test]
fn preceded_by_newline_across_lines() {
    assert_eq!(
        newline_flags("a b\nc\n\n  d"),
        [false, false, true, true, false]
    );
    assert_eq!(
        newline_flags("\n\nx"),
        [true, false],
        "leading blank lines count"
    );
    assert_eq!(
        newline_flags("x"),
        [false, false],
        "the first token has none before it"
    );
}

#[test]
fn preceded_by_newline_across_comments() {
    // The line break that ends a skipped comment counts.
    assert_eq!(newline_flags("a // c\nb"), [false, true, false]);
    assert_eq!(newline_flags("// first\nx"), [true, false]);
    assert_eq!(
        newline_flags("a //// four\n// two\nb"),
        [false, true, false]
    );
    assert_eq!(newline_flags("/// doc\nx"), [false, true, false]);
    assert_eq!(newline_flags("a\n\n// c\n\nb"), [false, true, false]);
}

#[test]
fn crlf_counts_as_one_line_break() {
    assert_eq!(
        kinds("a\r\nb\r\n\r\nc"),
        [ident("a"), ident("b"), ident("c")]
    );
    assert_eq!(
        line_col("a\r\nb\r\n\r\nc"),
        [(1, 1), (2, 1), (4, 1), (4, 2)]
    );
    assert_eq!(newline_flags("a\r\nb"), [false, true, false]);
}

#[test]
fn lone_cr_is_a_line_break() {
    assert_eq!(line_col("a\rb"), [(1, 1), (2, 1), (2, 2)]);
    assert_eq!(
        line_col("a\r\r\nb"),
        [(1, 1), (3, 1), (3, 2)],
        "\\r then \\r\\n is two breaks"
    );
    assert_eq!(
        line_col("a\n\rb"),
        [(1, 1), (3, 1), (3, 2)],
        "\\n then \\r is two breaks"
    );
    assert_eq!(newline_flags("a\rb"), [false, true, false]);
}

#[test]
fn columns_count_chars_not_bytes() {
    let src = "θ = ∇loss + 1";
    let toks: Vec<Token<'_>> = lex(src).tokens;
    let got: Vec<_> = toks.iter().map(|t| (t.kind, t.col, t.span)).collect();
    assert_eq!(
        got,
        [
            (ident("θ"), 1, Span::new(0, 2)),
            (K::Eq, 3, Span::new(3, 4)),
            (ident("∇loss"), 5, Span::new(5, 12)),
            (K::Plus, 11, Span::new(13, 14)),
            (int("1"), 13, Span::new(15, 16)),
            (K::Eof, 14, Span::new(16, 16)),
        ]
    );
}

#[test]
fn columns_after_astral_chars() {
    // `🦀` is 4 bytes, one column (and an error).
    let out = lex("🦀 x");
    assert_eq!((out.tokens[1].kind, out.tokens[1].col), (ident("x"), 3));
    assert_eq!(out.tokens[1].span, Span::new(5, 6));
}

#[test]
fn tab_is_one_column() {
    assert_eq!(line_col("\tx\t\ty"), [(1, 2), (1, 5), (1, 6)]);
}

#[test]
fn bom_at_start_is_skipped_without_a_column() {
    let src = "\u{FEFF}fn x";
    let out = lex(src);
    assert!(out.errors.is_empty());
    assert_eq!(out.tokens[0].kind, K::Fn);
    assert_eq!((out.tokens[0].line, out.tokens[0].col), (1, 1));
    assert_eq!(out.tokens[0].span, Span::new(3, 5));
    assert!(!out.tokens[0].preceded_by_newline);
    assert_eq!(kinds("\u{FEFF}"), []);
}

#[test]
fn bom_elsewhere_is_an_error() {
    let out = lex("a\u{FEFF}b");
    assert_eq!(
        out.tokens.iter().map(|t| t.kind).collect::<Vec<_>>()[..3],
        [ident("a"), K::Error, ident("b")]
    );
    assert_eq!(
        out.errors[0].kind,
        LexErrorKind::UnexpectedChar {
            first: '\u{FEFF}',
            count: 1
        }
    );
    assert!(out.errors[0].hint().unwrap().contains("byte order mark"));
    assert_eq!(
        lex("\u{FEFF}\u{FEFF}x").errors.len(),
        1,
        "only the first BOM is allowed"
    );
}

#[test]
fn token_size() {
    let size = std::mem::size_of::<Token<'_>>();
    println!("size_of::<Token>() = {size} bytes");
    // Guard against accidental growth: TokenKind (24) + Span (16) + line/col (8) + bool.
    assert!(size <= 56, "Token grew to {size} bytes");
}

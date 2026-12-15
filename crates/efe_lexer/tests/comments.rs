//! `//` comments (skipped), `///` doc comments (tokens), `////` (skipped).

mod common;

use common::{ident, kinds};
use efe_lexer::{TokenKind as K, lex};

#[test]
fn line_comment_is_skipped() {
    assert_eq!(kinds("x // a comment\ny"), [ident("x"), ident("y")]);
    assert_eq!(kinds("// only a comment"), []);
    assert_eq!(kinds("//"), []);
}

#[test]
fn doc_comment_is_a_token() {
    let src = "/// Docs here\nfn";
    assert_eq!(kinds(src), [K::DocComment(" Docs here"), K::Fn]);
    let doc = lex(src).tokens[0];
    assert_eq!(
        &src[doc.span], "/// Docs here",
        "the span includes the slashes"
    );
    assert_eq!(kinds("///x"), [K::DocComment("x")]);
    assert_eq!(kinds("///"), [K::DocComment("")]);
}

#[test]
fn four_or_more_slashes_is_a_regular_comment() {
    assert_eq!(kinds("//// not a doc\nx"), [ident("x")]);
    assert_eq!(kinds("/////////"), []);
}

#[test]
fn comment_on_last_line_without_newline() {
    assert_eq!(kinds("x\n// end"), [ident("x")]);
    assert_eq!(kinds("x // end"), [ident("x")]);
    let out = lex("x // end");
    assert_eq!(out.tokens.last().unwrap().span.start, "x // end".len());
    assert_eq!(
        kinds("x\n/// doc at end"),
        [ident("x"), K::DocComment(" doc at end")]
    );
}

#[test]
fn doc_comment_excludes_cr_of_crlf() {
    assert_eq!(kinds("/// hi\r\nx"), [K::DocComment(" hi"), ident("x")]);
}

#[test]
fn lone_cr_ends_a_comment() {
    let out = lex("// a\rx");
    assert_eq!(out.tokens[0].kind, ident("x"));
    assert_eq!((out.tokens[0].line, out.tokens[0].col), (2, 1));
}

#[test]
fn comments_may_hold_anything() {
    // Characters that are errors between tokens are fine inside comments.
    let src = "// NBSP\u{A0} EM\u{2003} ² $ \" ' \\q 🦀\nx";
    assert_eq!(kinds(src), [ident("x")]);
    assert!(lex(src).errors.is_empty());
    assert_eq!(
        kinds("///\u{A0}²\nx"),
        [K::DocComment("\u{A0}²"), ident("x")]
    );
}

#[test]
fn no_block_comments() {
    assert_eq!(
        kinds("/* x */"),
        [K::Slash, K::Star, ident("x"), K::Star, K::Slash]
    );
}

#[test]
fn doc_comment_after_code_on_same_line() {
    let out = lex("x /// trailing doc\ny");
    let k: Vec<_> = out
        .tokens
        .iter()
        .map(|t| (t.kind, t.preceded_by_newline))
        .collect();
    assert_eq!(
        k,
        [
            (ident("x"), false),
            (K::DocComment(" trailing doc"), false),
            (ident("y"), true),
            (K::Eof, false),
        ]
    );
}

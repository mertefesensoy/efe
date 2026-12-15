//! String literals: escapes, bad escapes, unterminated strings, and `unescape`.

mod common;

use std::borrow::Cow;

use common::{errs, ident, kinds};
use efe_lexer::{LexErrorKind as E, TokenKind as K, lex, unescape};

#[test]
fn simple_strings() {
    assert_eq!(kinds(r#""hello""#), [K::Str("hello")]);
    assert_eq!(kinds(r#""""#), [K::Str("")]);
    assert_eq!(kinds(r#""θ ∇ 🦀""#), [K::Str("θ ∇ 🦀")]);
    assert_eq!(kinds(r#""// not a comment""#), [K::Str("// not a comment")]);
    let out = lex(r#"x = "hi";"#);
    assert_eq!(
        &r#"x = "hi";"#[out.tokens[2].span], r#""hi""#,
        "span includes quotes"
    );
}

#[test]
fn payload_is_raw_and_unescape_processes_it() {
    let src = r#""a\nb\t\"q\"\\\0\r""#;
    let [K::Str(raw)] = kinds(src)[..] else {
        panic!("expected one Str")
    };
    assert_eq!(raw, r#"a\nb\t\"q\"\\\0\r"#);
    assert_eq!(unescape(raw), "a\nb\t\"q\"\\\0\r");
}

#[test]
fn unescape_borrows_when_there_is_nothing_to_do() {
    let [K::Str(raw)] = kinds(r#""no escapes""#)[..] else {
        panic!()
    };
    assert!(matches!(unescape(raw), Cow::Borrowed("no escapes")));
}

#[test]
fn invalid_escape_makes_the_whole_string_one_error_token() {
    let src = r#""a\qb" x"#;
    assert_eq!(kinds(src), [K::Error, ident("x")]);
    assert_eq!(
        errs(src),
        [(E::InvalidEscape('q'), r"\q")],
        "the error points at the escape"
    );
    let out = lex(src);
    assert_eq!(
        &src[out.tokens[0].span], r#""a\qb""#,
        "the token covers the whole literal"
    );
    assert_eq!(out.errors[0].col, 3);
}

#[test]
fn several_bad_escapes_give_several_errors() {
    let src = r#""\q ok \w \n""#;
    assert_eq!(kinds(src), [K::Error]);
    assert_eq!(
        errs(src),
        [
            (E::InvalidEscape('q'), r"\q"),
            (E::InvalidEscape('w'), r"\w")
        ]
    );
}

#[test]
fn unterminated_at_end_of_line_resumes_on_next_line() {
    let src = "\"abc\nlet x";
    assert_eq!(kinds(src), [K::Error, K::Let, ident("x")]);
    assert_eq!(errs(src), [(E::UnterminatedString, "\"abc")]);
    let out = lex(src);
    assert_eq!((out.tokens[1].line, out.tokens[1].col), (2, 1));
    assert!(out.tokens[1].preceded_by_newline);
}

#[test]
fn unterminated_at_end_of_file() {
    assert_eq!(kinds("x = \"abc"), [ident("x"), K::Eq, K::Error]);
    assert_eq!(errs("x = \"abc"), [(E::UnterminatedString, "\"abc")]);
    assert_eq!(errs("\""), [(E::UnterminatedString, "\"")]);
}

#[test]
fn unterminated_with_crlf_and_lone_cr() {
    assert_eq!(kinds("\"abc\r\nx"), [K::Error, ident("x")]);
    assert_eq!(errs("\"abc\r\nx"), [(E::UnterminatedString, "\"abc")]);
    assert_eq!(kinds("\"abc\rx"), [K::Error, ident("x")]);
}

#[test]
fn backslash_before_line_end_does_not_escape_it() {
    let src = "\"abc\\\nx";
    assert_eq!(kinds(src), [K::Error, ident("x")]);
    assert_eq!(
        errs(src),
        [(E::UnterminatedString, "\"abc\\")],
        "no InvalidEscape error"
    );
    assert_eq!(errs("\"abc\\"), [(E::UnterminatedString, "\"abc\\")]);
}

#[test]
fn unterminated_error_comes_before_escape_errors() {
    // Errors stay in source order: the open string starts before its bad escape.
    assert_eq!(
        errs("\"\\q"),
        [
            (E::UnterminatedString, "\"\\q"),
            (E::InvalidEscape('q'), "\\q")
        ]
    );
}

#[test]
fn non_ascii_whitespace_inside_strings_is_content() {
    let src = "\"a\u{A0}b\u{2003}c\"";
    assert_eq!(kinds(src), [K::Str("a\u{A0}b\u{2003}c")]);
    assert!(lex(src).errors.is_empty());
}

#[test]
fn escaped_quote_does_not_close() {
    assert_eq!(kinds(r#""say \"hi\"" + 1"#)[0], K::Str(r#"say \"hi\""#));
}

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

// ----- `\u{…}` escapes (Stage G1a) -----

#[test]
fn unicode_escapes_are_valid() {
    for src in [
        r#""\u{41}""#,
        r#""\u{15e}ensoy""#,
        r#""\u{15E}""#,
        r#""\u{1F600}""#,
        r#""\u{10FFFF}""#,
        r#""\u{0}""#,
        r#""\u{00000A}""#,
    ] {
        let [K::Str(raw)] = kinds(src)[..] else {
            panic!("{src} should lex as one string")
        };
        assert!(lex(src).errors.is_empty(), "{src}");
        assert!(!unescape(raw).contains('\\'), "{src}");
    }
    let [K::Str(raw)] = kinds(r#""\u{15e}ensoy""#)[..] else {
        panic!()
    };
    assert_eq!(unescape(raw), "Şensoy");
}

#[test]
fn each_bad_unicode_escape_has_its_own_error() {
    use efe_lexer::UnicodeEscapeError as U;
    let cases: [(&str, U, &str); 7] = [
        (r#""\u41""#, U::NoBrace, r"\u"),
        (r#""\u{}""#, U::Empty, r"\u{}"),
        (r#""\u{1234567}""#, U::TooLong, r"\u{1234567}"),
        (r#""\u{4g1}""#, U::BadChar('g'), r"\u{4g"),
        (r#""\u{41""#, U::Unclosed, r"\u{41"),
        (r#""\u{D800}""#, U::Surrogate(0xD800), r"\u{D800}"),
        (r#""\u{110000}""#, U::TooLarge(0x11_0000), r"\u{110000}"),
    ];
    for (src, problem, covered) in cases {
        assert_eq!(kinds(src), [K::Error], "{src}");
        assert_eq!(
            errs(src),
            [(E::InvalidUnicodeEscape(problem), covered)],
            "{src}"
        );
    }
}

#[test]
fn an_unclosed_unicode_escape_at_the_line_end_is_also_an_open_string() {
    assert_eq!(
        errs("\"\\u{41\nx"),
        [
            (E::UnterminatedString, "\"\\u{41"),
            (
                E::InvalidUnicodeEscape(efe_lexer::UnicodeEscapeError::Unclosed),
                "\\u{41"
            )
        ]
    );
}

#[test]
fn escape_is_the_inverse_of_unescape() {
    use efe_lexer::escape;
    let mut samples: Vec<String> = (0u32..0x250)
        .chain([
            0x2028, 0x2029, 0x200B, 0x202E, 0xFEFF, 0xFE0F, 0xE000, 0x1F600, 0x10FFFF,
        ])
        .filter_map(char::from_u32)
        .map(|c| format!("a{c}b"))
        .collect();
    samples
        .extend(["", "\\", "\"", "\\u{41}", "{x}", "Şensoy", "\r\n", "\\\"\\"].map(str::to_owned));
    for text in samples {
        let escaped = escape(&text);
        assert_eq!(unescape(&escaped), text, "{text:?}");
        let src = format!("\"{escaped}\"");
        let out = lex(&src);
        assert!(
            out.errors.is_empty(),
            "{text:?} -> {src:?}: {:?}",
            out.errors
        );
        assert_eq!(out.tokens.len(), 2, "{src:?}");
        assert!(matches!(out.tokens[0].kind, K::Str(raw) if unescape(raw) == text));
    }
}

// ----- `f"…"` strings (Stage G1c, decisions 110 and 112) -----

#[test]
fn an_fstring_is_one_token() {
    assert_eq!(
        kinds(r#"f"step {i} loss {l:.3}""#),
        [K::FStr("step {i} loss {l:.3}")]
    );
    assert_eq!(kinds(r#"f"""#), [K::FStr("")]);
    assert_eq!(kinds(r#"f"{{literal}} {x}""#), [K::FStr("{{literal}} {x}")]);
    assert_eq!(
        kinds(r#"f"{mean(softmax(x, axis: 1)):.3}""#),
        [K::FStr("{mean(softmax(x, axis: 1)):.3}")]
    );
    assert_eq!(
        kinds(r#"f"{if c { a } else { b }}""#),
        [K::FStr("{if c { a } else { b }}")]
    );
    assert_eq!(kinds(r#"f"\t\u{7B}{x}\"""#), [K::FStr(r#"\t\u{7B}{x}\""#)]);
    // Only `f` right before the quote: `f "x"` and `xf"x"` are a name and a string.
    assert_eq!(kinds(r#"f "x""#), [ident("f"), K::Str("x")]);
    assert_eq!(kinds(r#"xf"x""#), [ident("xf"), K::Str("x")]);
    assert_eq!(
        kinds(r#"f(x)"#),
        [ident("f"), K::LParen, ident("x"), K::RParen]
    );
}

#[test]
fn fstring_errors_point_at_their_parts() {
    let cases: [(&str, E, &str); 8] = [
        (r#"f"{x""#, E::UnclosedInterpolation, "{"),
        (r#"f"a {} b""#, E::EmptyInterpolation, "{}"),
        (r#"f"a { } b""#, E::EmptyInterpolation, "{ }"),
        // A comment is no value either.
        (r#"f"a {//x} b""#, E::EmptyInterpolation, "{//x}"),
        (r#"f"a {  // x} b""#, E::EmptyInterpolation, "{  // x}"),
        (r#"f"a } b""#, E::LoneCloseBrace, "}"),
        (
            r#"f"{x $ y}""#,
            E::UnexpectedChar {
                first: '$',
                count: 1,
            },
            "$",
        ),
        (r#"f"\q{x}""#, E::InvalidEscape('q'), r"\q"),
    ];
    for (src, kind, covered) in cases {
        assert_eq!(kinds(src), [K::Error], "{src}");
        assert_eq!(errs(src), [(kind, covered)], "{src}");
    }
    // Each hole has its own error, and a comment behind a value is fine.
    assert_eq!(
        errs(r#"f"{//a} {x} {//b}""#),
        [
            (E::EmptyInterpolation, "{//a}"),
            (E::EmptyInterpolation, "{//b}"),
        ]
    );
    assert_eq!(kinds(r#"f"{x // y}""#), [K::FStr("{x // y}")]);
    // A string inside a hole ends the f-string there: the hole is unclosed.
    let src = r#"f"{g("a")}""#;
    assert_eq!(errs(src)[0], (E::UnclosedInterpolation, "{"));
    // An f-string is one line.
    assert_eq!(
        errs("f\"{x\nlet"),
        [
            (E::UnterminatedString, "f\"{x"),
            (E::UnclosedInterpolation, "{"),
        ]
    );
    assert_eq!(errs("f\"ab\n"), [(E::UnterminatedString, "f\"ab")]);
    // The position of an error inside a hole is its place in the line.
    let out = lex(r#"let s = f"{a $}";"#);
    assert_eq!((out.errors[0].line, out.errors[0].col), (1, 14));
}

//! Error recovery, run coalescing, rendering, and the `tokenize` wrapper.

mod common;

use common::{errs, ident, int, kinds};
use efe_lexer::{LexErrorKind as E, TokenKind as K, lex, render_error, tokenize};

#[test]
fn several_invalid_chars_all_reported_and_lexing_continues() {
    let src = "let a = 1 $ 2;\nlet b = #x;\nlet c = a ? b;\nlet d = 3 ` 4;\n";
    let out = lex(src);
    let found: Vec<_> = out.errors.iter().map(|e| (e.kind, e.line, e.col)).collect();
    assert_eq!(
        found,
        [
            (
                E::UnexpectedChar {
                    first: '$',
                    count: 1
                },
                1,
                11
            ),
            (
                E::UnexpectedChar {
                    first: '#',
                    count: 1
                },
                2,
                9
            ),
            (
                E::UnexpectedChar {
                    first: '?',
                    count: 1
                },
                3,
                11
            ),
            (
                E::UnexpectedChar {
                    first: '`',
                    count: 1
                },
                4,
                11
            ),
        ]
    );
    // The good tokens after the last error are all still there.
    let last_line: Vec<_> = out
        .tokens
        .iter()
        .filter(|t| t.line == 4)
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        last_line,
        [
            K::Let,
            ident("d"),
            K::Eq,
            int("3"),
            K::Error,
            int("4"),
            K::Semi
        ]
    );
    assert_eq!(out.tokens.iter().filter(|t| t.kind == K::Error).count(), 4);
}

#[test]
fn a_run_of_invalid_chars_is_one_error() {
    assert_eq!(kinds("a $#? b"), [ident("a"), K::Error, ident("b")]);
    assert_eq!(
        errs("a $#? b"),
        [(
            E::UnexpectedChar {
                first: '$',
                count: 3
            },
            "$#?"
        )]
    );
    assert_eq!(errs("a $ # b").len(), 2, "whitespace splits runs");
    assert_eq!(
        errs("x²³"),
        [(
            E::UnexpectedChar {
                first: '²',
                count: 2
            },
            "²³"
        )]
    );
}

#[test]
fn runs_end_at_any_token_start() {
    assert_eq!(kinds("$x$"), [K::Error, ident("x"), K::Error]);
    assert_eq!(kinds("$1$"), [K::Error, int("1"), K::Error]);
    assert_eq!(kinds("$($"), [K::Error, K::LParen, K::Error]);
}

#[test]
fn lone_pipe_and_ampersand_never_join_a_run() {
    assert_eq!(
        errs("$|$&$"),
        [
            (
                E::UnexpectedChar {
                    first: '$',
                    count: 1
                },
                "$"
            ),
            (E::LonePipe, "|"),
            (
                E::UnexpectedChar {
                    first: '$',
                    count: 1
                },
                "$"
            ),
            (E::LoneAmpersand, "&"),
            (
                E::UnexpectedChar {
                    first: '$',
                    count: 1
                },
                "$"
            ),
        ]
    );
}

#[test]
fn non_ascii_whitespace_is_an_error() {
    let src = "let\u{A0}x = 1;";
    assert_eq!(
        kinds(src),
        [K::Let, K::Error, ident("x"), K::Eq, int("1"), K::Semi]
    );
    assert_eq!(
        errs(src),
        [(
            E::InvalidWhitespace {
                first: '\u{A0}',
                count: 1
            },
            "\u{A0}"
        )]
    );
    assert_eq!(
        errs("a\u{2003}b"),
        [(
            E::InvalidWhitespace {
                first: '\u{2003}',
                count: 1
            },
            "\u{2003}"
        )]
    );
    let hint = lex(src).errors[0].hint().unwrap();
    assert!(hint.contains("PDF"), "{hint}");
}

#[test]
fn whitespace_and_other_invalid_chars_form_separate_runs() {
    assert_eq!(
        errs("a\u{A0}\u{2003}b"),
        [(
            E::InvalidWhitespace {
                first: '\u{A0}',
                count: 2
            },
            "\u{A0}\u{2003}"
        )]
    );
    assert_eq!(
        errs("a\u{A0}$b"),
        [
            (
                E::InvalidWhitespace {
                    first: '\u{A0}',
                    count: 1
                },
                "\u{A0}"
            ),
            (
                E::UnexpectedChar {
                    first: '$',
                    count: 1
                },
                "$"
            ),
        ]
    );
    // Vertical tab and form feed are Unicode whitespace but not allowed.
    assert_eq!(errs("a\u{0B}\u{0C}b").len(), 1);
}

#[test]
fn assorted_invalid_chars() {
    assert_eq!(kinds("🦀"), [K::Error]);
    assert_eq!(kinds("\u{0}"), [K::Error]);
    assert_eq!(kinds("\\"), [K::Error]);
    let zwsp = lex("a\u{200B}b");
    assert_eq!(zwsp.errors.len(), 1);
    assert!(zwsp.errors[0].hint().unwrap().contains("zero-width"));
    let quote = lex("'a'");
    assert_eq!(quote.errors.len(), 2);
    assert!(quote.errors[0].hint().unwrap().contains("double quotes"));
}

#[test]
fn messages_show_quotes_and_backslashes_unescaped() {
    let message = |src: &str| lex(src).errors[0].kind.to_string();
    assert_eq!(message("'a'"), "unexpected character `'` (U+0027)");
    assert_eq!(message("\\"), "unexpected character `\\` (U+005C)");
    // `\'` is a common habit from C and Python; it must read as itself.
    assert_eq!(message(r#""don\'t""#), r"invalid escape sequence `\'`");
    // Invisible characters are still escaped so the message shows something.
    assert_eq!(
        message("e\u{301}"),
        r"unexpected character `\u{301}` (U+0301)"
    );
}

#[test]
fn all_error_kinds_in_one_pass() {
    let src = "$ \u{A0} | & \"\\q\" 1e 1_ 3_f128 3abc \"open";
    let kinds: Vec<_> = lex(src).errors.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            E::UnexpectedChar {
                first: '$',
                count: 1
            },
            E::InvalidWhitespace {
                first: '\u{A0}',
                count: 1
            },
            E::LonePipe,
            E::LoneAmpersand,
            E::InvalidEscape('q'),
            E::MissingExponentDigits,
            E::TrailingUnderscore,
            E::UnknownSuffix,
            E::IdentAfterNumber,
            E::UnterminatedString,
        ]
    );
}

#[test]
fn render_error_draws_carets_under_the_span() {
    let src = "let x = 3abc;\nlet y = a | b;";
    let out = lex(src);
    assert_eq!(out.errors.len(), 2);
    assert_eq!(
        render_error(src, &out.errors[0]),
        "error: identifier characters directly after a number\n --> 1:9\n  |\n1 | let x = 3abc;\n  |         ^^^^\n  = help: put a space between the number and the name, or use a dtype suffix such as `_f32`\n"
    );
    assert_eq!(
        render_error(src, &out.errors[1]),
        "error: unexpected `|`\n --> 2:11\n  |\n2 | let y = a | b;\n  |           ^\n  = help: did you mean || or |>?\n"
    );
}

#[test]
fn render_error_after_multibyte_chars() {
    let src = "θ₁ = ∇L ** 2 # note";
    let out = lex(src);
    let report = render_error(src, &out.errors[0]);
    assert!(
        report.contains("1 | θ₁ = ∇L ** 2 # note\n  |              ^\n"),
        "{report}"
    );
}

#[test]
fn tokenize_is_ok_only_without_errors() {
    let ok = tokenize("let x = 1;").expect("valid source");
    assert_eq!(ok.last().unwrap().kind, K::Eof);
    assert_eq!(ok, lex("let x = 1;").tokens);
    let err = tokenize("let x = $ | 1;").expect_err("invalid source");
    assert_eq!(err.len(), 2);
    assert_eq!(err, lex("let x = $ | 1;").errors);
}

#[test]
fn errors_display_with_position() {
    let out = lex("\n  3abc");
    assert_eq!(
        out.errors[0].to_string(),
        "2:3: identifier characters directly after a number; help: put a space between the number and the name, or use a dtype suffix such as `_f32`"
    );
    let boxed: Box<dyn std::error::Error> = Box::new(out.errors[0]);
    assert!(boxed.to_string().starts_with("2:3: "));
}

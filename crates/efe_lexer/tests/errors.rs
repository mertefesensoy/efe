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
    let quote = lex("'a'");
    assert_eq!(quote.errors.len(), 2);
    assert!(quote.errors[0].hint().unwrap().contains("double quotes"));
}

const NFD_HINT: &str = "combining mark, the file may be NFD; save it as NFC";

#[test]
fn decomposed_letter_gets_the_nfd_hint() {
    // `ş` stored as `s` + U+0327 COMBINING CEDILLA, as PDF copy-paste or a Mac may do.
    let src = "let s\u{327}imdi = 1;";
    assert_eq!(
        kinds(src),
        [
            K::Let,
            ident("s"),
            K::Error,
            ident("imdi"),
            K::Eq,
            int("1"),
            K::Semi
        ]
    );
    let out = lex(src);
    assert_eq!(out.errors.len(), 1);
    assert_eq!(
        out.errors[0].kind,
        E::UnexpectedChar {
            first: '\u{327}',
            count: 1
        }
    );
    assert_eq!(out.errors[0].hint().as_deref(), Some(NFD_HINT));
    let report = render_error(src, &out.errors[0]);
    assert!(
        report.ends_with(&format!("  = help: {NFD_HINT}\n")),
        "{report}"
    );
}

#[test]
fn typed_and_decomposed_turkish_word() {
    // Typed normally (NFC), ŞİMDİ is one identifier.
    assert_eq!(kinds("ŞİMDİ"), [ident("ŞİMDİ")]);
    // Decomposed (NFD): Ş = S + U+0327 and İ = I + U+0307, so each mark is an
    // error, and each error carries the NFD hint.
    let nfd = "S\u{327}I\u{307}MDI\u{307}";
    assert_eq!(
        kinds(nfd),
        [
            ident("S"),
            K::Error,
            ident("I"),
            K::Error,
            ident("MDI"),
            K::Error
        ]
    );
    let hints: Vec<_> = lex(nfd).errors.iter().map(|e| e.hint().unwrap()).collect();
    assert_eq!(hints, [NFD_HINT; 3]);
}

#[test]
fn nfd_hint_covers_other_scripts() {
    // Japanese が stored as か + U+3099, as macOS file names do.
    assert_eq!(
        lex("か\u{3099}").errors[0].hint().as_deref(),
        Some(NFD_HINT)
    );
    // Decomposed é (U+0301) and ö (U+0308).
    assert_eq!(lex("e\u{301}").errors[0].hint().as_deref(), Some(NFD_HINT));
    assert_eq!(lex("o\u{308}").errors[0].hint().as_deref(), Some(NFD_HINT));
}

#[test]
fn invisible_characters_are_named_in_the_hint() {
    let src = "a\u{200B}b";
    assert_eq!(kinds(src), [ident("a"), K::Error, ident("b")]);
    let out = lex(src);
    assert_eq!(
        out.errors[0].hint().as_deref(),
        Some("invisible character U+200B; delete it")
    );
    // The caret sits under nothing visible; the help line says what is there.
    let report = render_error(src, &out.errors[0]);
    assert!(
        report.ends_with("  = help: invisible character U+200B; delete it\n"),
        "{report}"
    );

    let named = |src: &str| lex(src).errors[0].hint().unwrap().into_owned();
    assert_eq!(named("x\u{202E}y"), "invisible character U+202E; delete it");
    assert_eq!(named("x\u{2062}y"), "invisible character U+2062; delete it");
    assert_eq!(named("x\u{AD}y"), "invisible character U+00AD; delete it");
    assert_eq!(named("\u{0}"), "invisible character U+0000; delete it");
    assert_eq!(named("\u{7F}"), "invisible character U+007F; delete it");
}

#[test]
fn bom_in_the_middle_is_named_in_the_hint() {
    let out = lex("a\u{FEFF}b");
    assert_eq!(
        out.errors[0].hint().as_deref(),
        Some(
            "invisible character U+FEFF (byte order mark), only allowed at the very start of a file"
        )
    );
}

#[test]
fn visible_chars_get_no_invisible_hint() {
    assert_eq!(lex("$").errors[0].hint(), None);
    assert_eq!(lex("🦀").errors[0].hint(), None);
    // ARABIC NUMBER SIGN is a format character, but it is visible.
    assert_eq!(lex("\u{600}").errors[0].hint(), None);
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
    let src = "$ \u{A0} | & \"\\q\" \"\\u{D800}\" 1e 1_ 3_f128 3abc \"open";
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
            E::InvalidUnicodeEscape(efe_lexer::UnicodeEscapeError::Surrogate(0xD800)),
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

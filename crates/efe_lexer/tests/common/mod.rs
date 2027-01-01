//! Helpers shared by the integration tests, above all [`check_invariants`]: the
//! structural checks that must hold for every input, used by the targeted tests,
//! the sample-file test and the fuzz test alike.

#![allow(dead_code)] // each test crate uses a different subset

use efe_lexer::{LexErrorKind, LexOutput, Span, TokenKind, lex, render_error, tokenize, unescape};

/// Lexes `src`, checks every invariant, and returns the whole output.
pub fn checked(src: &str) -> LexOutput<'_> {
    let out = lex(src);
    check_invariants(src, &out);
    out
}

/// Lexes `src`, checks every invariant, and returns the token kinds without the
/// final `Eof`.
pub fn kinds(src: &str) -> Vec<TokenKind<'_>> {
    let out = checked(src);
    let mut kinds: Vec<_> = out.tokens.iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(TokenKind::Eof));
    kinds
}

/// Lexes `src`, checks every invariant, and returns each error's kind with the
/// source text it covers.
pub fn errs(src: &str) -> Vec<(LexErrorKind, &str)> {
    checked(src)
        .errors
        .iter()
        .map(|e| (e.kind, &src[e.span]))
        .collect()
}

pub fn ident(text: &str) -> TokenKind<'_> {
    TokenKind::Ident(text)
}

pub fn int(digits: &str) -> TokenKind<'_> {
    TokenKind::Int {
        digits,
        suffix: None,
    }
}

pub fn float(digits: &str) -> TokenKind<'_> {
    TokenKind::Float {
        digits,
        suffix: None,
    }
}

/// Rebuilds a token's source text from its kind alone. `None` for `Error`, whose
/// text the kind does not record. Comparing this with `&src[span]` checks spans and
/// payloads against each other instead of against themselves.
pub fn reconstruct(kind: TokenKind<'_>) -> Option<String> {
    if let Some(text) = kind.fixed_text() {
        return Some(text.to_owned());
    }
    Some(match kind {
        TokenKind::Ident(name) => name.to_owned(),
        TokenKind::Int { digits, suffix } | TokenKind::Float { digits, suffix } => match suffix {
            Some(dtype) => format!("{digits}_{dtype}"),
            None => digits.to_owned(),
        },
        TokenKind::Str(raw) => format!("\"{raw}\""),
        TokenKind::FStr(raw) => format!("f\"{raw}\""),
        TokenKind::DocComment(text) => format!("///{text}"),
        TokenKind::Eof => String::new(),
        TokenKind::Error => return None,
        other => unreachable!("fixed kind {other:?} has fixed_text"),
    })
}

/// Line and column of every char boundary, computed independently of the lexer:
/// `\n`, lone `\r` and `\r\n` (once) end lines, a BOM at offset 0 takes no column,
/// every other char takes one column.
pub fn positions(src: &str) -> Vec<Option<(u32, u32)>> {
    let mut table = vec![None; src.len() + 1];
    let (mut line, mut col) = (1u32, 1u32);
    for (i, c) in src.char_indices() {
        table[i] = Some((line, col));
        if i == 0 && c == '\u{FEFF}' {
            continue;
        }
        let ends_line = c == '\n' || (c == '\r' && !src[i + 1..].starts_with('\n'));
        if ends_line {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    table[src.len()] = Some((line, col));
    table
}

/// Checks that the bytes `from..to` hold only trivia: ASCII whitespace, a BOM at
/// offset 0, and regular `//` comments (never a `///` doc comment, which is a token).
fn check_gap(src: &str, from: usize, to: usize) {
    let mut offset = from;
    while offset < to {
        let rest = &src[offset..to];
        if offset == 0 && rest.starts_with('\u{FEFF}') {
            offset += '\u{FEFF}'.len_utf8();
            continue;
        }
        let c = rest.chars().next().unwrap();
        if matches!(c, ' ' | '\t' | '\n' | '\r') {
            offset += 1;
            continue;
        }
        if rest.starts_with("//") {
            let is_doc_comment = rest.starts_with("///") && !rest.starts_with("////");
            assert!(
                !is_doc_comment,
                "doc comment skipped as trivia at byte {offset} in {src:?}"
            );
            match rest.find(['\n', '\r']) {
                Some(len) => offset += len,
                None => {
                    assert_eq!(
                        to,
                        src.len(),
                        "comment cut short at byte {offset} in {src:?}"
                    );
                    offset = to;
                }
            }
            continue;
        }
        panic!("non-trivia {c:?} lost between tokens at byte {offset} in {src:?}");
    }
}

/// Checks every structural invariant of a lexing result.
///
/// Tokens:
/// - exactly one `Eof`, last, with span `len..len`;
/// - spans in bounds, on char boundaries, non-empty (except `Eof`), ordered and
///   non-overlapping, never crossing a line break;
/// - `&src[span]` equals the text rebuilt from the kind (all but `Error`);
/// - identifiers are never keywords;
/// - the gaps between tokens hold only trivia, so no source is silently lost;
/// - `preceded_by_newline` is true exactly when the gap holds a line break;
/// - `line`/`col` match an independent recomputation.
///
/// Errors:
/// - non-empty, in bounds, single-line, in source order, with correct line/col;
/// - each lies inside an `Error` token, and each `Error` token holds at least one;
/// - `render_error` handles every one.
///
/// API agreement: `tokenize` is `Ok` exactly when there are no errors and returns
/// the same tokens or errors; `unescape` handles every string payload.
pub fn check_invariants(src: &str, out: &LexOutput<'_>) {
    let tokens = &out.tokens;
    let last = tokens
        .last()
        .expect("the token stream always ends with Eof");
    assert_eq!(
        last.kind,
        TokenKind::Eof,
        "last token must be Eof in {src:?}"
    );
    assert_eq!(last.span, Span::new(src.len(), src.len()));
    assert_eq!(
        tokens.iter().filter(|t| t.kind == TokenKind::Eof).count(),
        1
    );

    let pos = positions(src);
    let mut prev_end = 0;
    for tok in tokens {
        let span = tok.span;
        assert!(
            span.start <= span.end && span.end <= src.len(),
            "{tok:?} out of bounds"
        );
        assert!(src.is_char_boundary(span.start) && src.is_char_boundary(span.end));
        assert!(
            prev_end <= span.start,
            "{tok:?} overlaps the previous token in {src:?}"
        );
        if tok.kind != TokenKind::Eof {
            assert!(!span.is_empty(), "empty token {tok:?} in {src:?}");
        }

        let text = &src[span];
        assert!(!text.contains(['\n', '\r']), "{tok:?} crosses a line break");
        if let Some(expected) = reconstruct(tok.kind) {
            assert_eq!(
                text, expected,
                "span text disagrees with {tok:?} in {src:?}"
            );
        }
        if let TokenKind::Ident(name) = tok.kind {
            assert_eq!(
                TokenKind::keyword(name),
                None,
                "keyword {name:?} lexed as Ident"
            );
        }
        if let TokenKind::Str(raw) = tok.kind {
            let _ = unescape(raw);
        }
        // A clean f-string's parts tile its text, and each hole's expression
        // lexes cleanly on its own.
        if let TokenKind::FStr(raw) = tok.kind {
            let mut at = 0;
            for part in efe_lexer::fstr_parts(raw) {
                match part {
                    efe_lexer::FStrPart::Text { start, end } => {
                        assert_eq!(start, at, "{raw:?}");
                        at = end;
                    }
                    efe_lexer::FStrPart::Hole { start, end, spec } => {
                        assert_eq!(raw.get(start - 1..start), Some("{"), "{raw:?}");
                        assert!(
                            efe_lexer::lex_part(&raw[start..end]).errors.is_empty(),
                            "{raw:?}"
                        );
                        at = spec.map_or(end, |(_, b)| b) + 1;
                    }
                }
                let _ = efe_lexer::unescape_fstr(raw);
            }
            assert_eq!(at, raw.len(), "{raw:?}");
        }

        check_gap(src, prev_end, span.start);
        let gap = &src[prev_end..span.start];
        assert_eq!(
            tok.preceded_by_newline,
            gap.contains(['\n', '\r']),
            "preceded_by_newline wrong for {tok:?} in {src:?}"
        );
        assert_eq!(
            Some((tok.line, tok.col)),
            pos[span.start],
            "line/col wrong for {tok:?} in {src:?}"
        );
        prev_end = span.end;
    }

    let error_spans: Vec<Span> = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Error)
        .map(|t| t.span)
        .collect();
    let mut prev_start = 0;
    for err in &out.errors {
        let span = err.span;
        assert!(
            !span.is_empty() && span.end <= src.len(),
            "{err:?} has a bad span"
        );
        assert!(src.is_char_boundary(span.start) && src.is_char_boundary(span.end));
        assert!(
            !src[span].contains(['\n', '\r']),
            "{err:?} crosses a line break"
        );
        assert!(prev_start <= span.start, "errors out of order in {src:?}");
        prev_start = span.start;
        assert_eq!(
            Some((err.line, err.col)),
            pos[span.start],
            "line/col wrong for {err:?}"
        );
        assert!(
            error_spans.iter().any(|s| s.contains(span)),
            "{err:?} is not inside an Error token in {src:?}"
        );
        let report = render_error(src, err);
        assert!(report.contains('^') && report.starts_with("error: "));
    }
    for span in &error_spans {
        assert!(
            out.errors.iter().any(|e| span.contains(e.span)),
            "Error token at {span:?} has no error in {src:?}"
        );
    }

    match tokenize(src) {
        Ok(toks) => {
            assert!(out.errors.is_empty());
            assert_eq!(&toks, tokens);
        }
        Err(errors) => assert_eq!(errors, out.errors),
    }
}

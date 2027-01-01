//! Human-readable error reports with a caret line.

use std::fmt::Write as _;

use crate::chars::is_line_break;
use crate::visible::{visible, visible_line, width};
use crate::{LexError, Span};

/// Renders `err` as a multi-line report: the message, its position, the source
/// line, and a row of `^` under the error's span, then a help line if the error
/// has a hint.
///
/// ```text
/// error: unexpected `|`
///  --> 1:7
///   |
/// 1 | x = a | b
///   |       ^
///   = help: did you mean || or |>?
/// ```
///
/// Caret position and width count chars, not bytes, so they line up under
/// multi-byte characters such as `θ`. Tabs before the span are copied into the
/// caret line so the carets stay aligned in a terminal. Wide characters such as
/// CJK or emoji still take one caret each.
///
/// Control characters, and those that change the direction of text, are shown as
/// `\u{1b}` everywhere in the report ([`visible`]). The carets cover that whole form,
/// and the position still counts one column for it. Only a tab in the source line stays.
///
/// `src` should be the text `err` came from. Never panics: a span that does not
/// fit `src` is clamped to it.
///
/// This is [`render_report`] with the error's own message and hint.
#[must_use]
pub fn render_error(src: &str, err: &LexError) -> String {
    let message = err.kind.to_string();
    let hint = err.hint();
    render_report(src, err.span, err.line, err.col, &message, hint.as_deref())
}

/// Renders any message at any span in the same format as [`render_error`]: the
/// message, `line:col`, the source line, a caret line under the span, and a help
/// line when `hint` is `Some`.
///
/// Later stages of the toolchain (the parser, and whatever follows it) use this
/// to report their own errors in exactly the lexer's format.
///
/// ```
/// use efe_lexer::{Span, render_report};
///
/// let src = "let x = 1\nlet y = 2;";
/// let report = render_report(src, Span::new(9, 9), 1, 10, "expected `;`", None);
/// assert_eq!(report, "error: expected `;`\n --> 1:10\n  |\n1 | let x = 1\n  |          ^\n");
/// ```
///
/// - `line` and `col` are printed as given; they should be the 1-based position
///   of `span.start`, as on tokens and errors.
/// - The carets cover the part of the span on its first line, with at least one
///   caret, so an empty span (an insertion point) shows a single caret.
/// - Never panics: a span that does not fit `src` is clamped to it.
#[must_use]
pub fn render_report(
    src: &str,
    span: Span,
    line: u32,
    col: u32,
    message: &str,
    hint: Option<&str>,
) -> String {
    render(src, span, line, col, message, None, hint)
}

/// Like [`render_report`], with a short `label` after the carets. Shape errors
/// use it to show the shapes right under the expression they belong to.
///
/// ```
/// use efe_lexer::{Span, render_labeled_report};
///
/// let src = "let y = h @ W;";
/// let report = render_labeled_report(
///     src,
///     Span::new(8, 13),
///     1,
///     9,
///     "matmul inner dimensions don't match",
///     "[B, D] @ [V, D]: D ≠ V",
///     None,
/// );
/// assert_eq!(
///     report,
///     "error: matmul inner dimensions don't match\n --> 1:9\n  |\n1 | let y = h @ W;\n  |         ^^^^^ [B, D] @ [V, D]: D ≠ V\n"
/// );
/// ```
///
/// - The label follows the carets after one space, on the caret line. When the
///   span covers several lines, the carets cover only its part on the first
///   line, as in [`render_report`], and the label follows them there.
/// - An empty label is the same as no label: the output is exactly
///   [`render_report`]'s.
/// - The label should be one line; any line break in it is printed as a space,
///   so the report keeps its shape.
#[must_use]
pub fn render_labeled_report(
    src: &str,
    span: Span,
    line: u32,
    col: u32,
    message: &str,
    label: &str,
    hint: Option<&str>,
) -> String {
    let label = (!label.is_empty()).then_some(label);
    render(src, span, line, col, message, label, hint)
}

/// The shared body of [`render_report`] and [`render_labeled_report`].
fn render(
    src: &str,
    span: Span,
    line: u32,
    col: u32,
    message: &str,
    label: Option<&str>,
    hint: Option<&str>,
) -> String {
    let start = floor_char_boundary(src, span.start);
    let end = floor_char_boundary(src, span.end).max(start);

    // The line holding `start`: back to just after the previous line break...
    let mut line_start = src
        .get(..start)
        .and_then(|before| before.rfind(is_line_break))
        .map_or(0, |i| i + 1);
    // ...not counting a byte order mark at offset 0, which takes no column.
    if line_start == 0 && src.starts_with('\u{FEFF}') {
        line_start = '\u{FEFF}'.len_utf8().min(start);
    }
    // ...and forward to the next line break.
    let line_end = src
        .get(start..)
        .and_then(|after| after.find(is_line_break))
        .map_or(src.len(), |i| start + i);

    let line_text = src.get(line_start..line_end).unwrap_or("");
    let before = src.get(line_start..start).unwrap_or("");
    let marked = src.get(start..end.min(line_end)).unwrap_or("");

    let mut padding = String::new();
    for c in before.chars() {
        if c == '\t' {
            padding.push('\t');
        } else {
            padding.extend(std::iter::repeat_n(' ', width(c)));
        }
    }
    let carets = "^".repeat(marked.chars().map(width).sum::<usize>().max(1));

    let line_no = line.to_string();
    let gutter = " ".repeat(line_no.len());

    let mut out = String::new();
    // Writing to a String cannot fail.
    let _ = writeln!(out, "error: {}", visible(message));
    let _ = writeln!(out, "{gutter}--> {line}:{col}");
    let _ = writeln!(out, "{gutter} |");
    let _ = writeln!(out, "{line_no} | {}", visible_line(line_text));
    match label {
        Some(label) => {
            let label: String = label
                .chars()
                .map(|c| if is_line_break(c) { ' ' } else { c })
                .collect();
            let _ = writeln!(out, "{gutter} | {padding}{carets} {}", visible(&label));
        }
        None => {
            let _ = writeln!(out, "{gutter} | {padding}{carets}");
        }
    }
    if let Some(hint) = hint {
        let _ = writeln!(out, "{gutter} = help: {}", visible(hint));
    }
    out
}

/// The largest char boundary of `s` that is `<= index`, clamped to `s.len()`.
fn floor_char_boundary(s: &str, index: usize) -> usize {
    let mut i = index.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LexErrorKind, Span};

    fn err(kind: LexErrorKind, start: usize, end: usize, line: u32, col: u32) -> LexError {
        LexError {
            kind,
            span: Span::new(start, end),
            line,
            col,
        }
    }

    #[test]
    fn caret_under_span() {
        let src = "x = 0X1F";
        let out = render_error(
            src,
            &err(LexErrorKind::UppercaseRadixPrefix('X'), 4, 8, 1, 5),
        );
        let expected = "error: the prefix `0X` must be lowercase\n --> 1:5\n  |\n1 | x = 0X1F\n  |     ^^^^\n  = help: write the prefix in lowercase: `0x`\n";
        assert_eq!(out, expected);
    }

    #[test]
    fn carets_count_chars_not_bytes() {
        // `θθ` is 4 bytes but 2 columns: the `$$` run starts at byte 11 but column 10.
        let src = "let θθ = $$;";
        let e = err(
            LexErrorKind::UnexpectedChar {
                first: '$',
                count: 2,
            },
            11,
            13,
            1,
            10,
        );
        let out = render_error(src, &e);
        assert!(out.contains("1 | let θθ = $$;\n  |          ^^\n"), "{out}");
    }

    #[test]
    fn picks_the_right_line_with_crlf_and_lone_cr() {
        let src = "a\r\nb\rc $";
        let out = render_error(
            src,
            &err(
                LexErrorKind::UnexpectedChar {
                    first: '$',
                    count: 1,
                },
                7,
                8,
                3,
                3,
            ),
        );
        assert!(out.contains("3 | c $\n  |   ^\n"), "{out}");
    }

    #[test]
    fn tabs_are_copied_into_the_padding() {
        let src = "\tx = $y";
        let dollar = LexErrorKind::UnexpectedChar {
            first: '$',
            count: 1,
        };
        let out = render_error(src, &err(dollar, 5, 6, 1, 6));
        assert!(out.contains("1 | \tx = $y\n  | \t    ^\n"), "{out}");
    }

    #[test]
    fn bom_takes_no_column() {
        let src = "\u{FEFF}$";
        let out = render_error(
            src,
            &err(
                LexErrorKind::UnexpectedChar {
                    first: '$',
                    count: 1,
                },
                3,
                4,
                1,
                1,
            ),
        );
        assert!(out.contains("1 | $\n  | ^\n"), "{out:?}");
    }

    #[test]
    fn wide_gutter_for_big_line_numbers() {
        let src = "$";
        let out = render_error(
            src,
            &err(
                LexErrorKind::UnexpectedChar {
                    first: '$',
                    count: 1,
                },
                0,
                1,
                120,
                1,
            ),
        );
        assert!(
            out.starts_with(
                "error: unexpected character `$` (U+0024)\n   --> 120:1\n    |\n120 | $\n    | ^\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn render_report_matches_render_error_part_for_part() {
        let src = "x = 0X1F";
        let e = err(LexErrorKind::UppercaseRadixPrefix('X'), 4, 8, 1, 5);
        let message = e.kind.to_string();
        let hint = e.hint();
        assert_eq!(
            render_report(src, e.span, e.line, e.col, &message, hint.as_deref()),
            render_error(src, &e)
        );
        // Without a hint there is no help line; an empty span still gets a caret.
        let out = render_report(src, Span::new(8, 8), 1, 9, "expected `;`", None);
        assert_eq!(
            out,
            "error: expected `;`\n --> 1:9\n  |\n1 | x = 0X1F\n  |         ^\n"
        );
    }

    #[test]
    fn a_label_follows_the_carets() {
        let src = "let logits = h @ W_out;";
        let out = render_labeled_report(
            src,
            Span::new(13, 22),
            14,
            14,
            "matmul inner dimensions don't match",
            "[B, T, D] @ [V, D]: D ≠ V",
            Some("did you mean `h @ W_out.T`?"),
        );
        assert_eq!(
            out,
            "error: matmul inner dimensions don't match\n  --> 14:14\n   |\n14 | let logits = h @ W_out;\n   |              ^^^^^^^^^ [B, T, D] @ [V, D]: D ≠ V\n   = help: did you mean `h @ W_out.T`?\n"
        );
    }

    #[test]
    fn an_empty_label_is_no_label() {
        let src = "x = a | b";
        let span = Span::new(6, 7);
        assert_eq!(
            render_labeled_report(src, span, 1, 7, "m", "", Some("h")),
            render_report(src, span, 1, 7, "m", Some("h"))
        );
    }

    #[test]
    fn a_label_on_a_multiline_span_stays_on_the_first_line() {
        // The span runs from `a` to the end of the second line; the carets
        // cover `a + (b` and the label follows them, one line, no breaks.
        let src = "a + (b\n  + c)";
        let out = render_labeled_report(src, Span::new(0, 13), 1, 1, "m", "two\nlines", None);
        assert_eq!(
            out,
            "error: m\n --> 1:1\n  |\n1 | a + (b\n  | ^^^^^^ two lines\n"
        );
    }

    /// Before the carets, under them and behind them, with a tab, and next to the letters
    /// `\u{1b}`, which the source really has.
    #[test]
    fn hidden_characters_are_shown_and_the_carets_stay_under_their_place() {
        let src = "\t\u{1b}\u{202e}ä\\u{1b} = x\u{7f}\ty; //\u{85}\u{200b}";
        let start = src.find('x').unwrap();
        let end = src.find(';').unwrap();
        let out = render_report(src, Span::new(start, end), 1, 14, "m", None);
        assert_eq!(
            out,
            format!(
                "error: m\n --> 1:14\n  |\n1 | \t\\u{{1b}}\\u{{202e}}ä\\u{{1b}} = x\\u{{7f}}\ty; //\\u{{85}}\u{200b}\n  | \t{}{}\n",
                " ".repeat(6 + 8 + 1 + 6 + 3),
                "^".repeat(1 + 6 + 1 + 1)
            )
        );
    }

    #[test]
    fn hidden_characters_in_the_words_are_shown_too() {
        let out = render_labeled_report(
            "x",
            Span::new(0, 1),
            1,
            1,
            "a\u{1b}[2J\nb\t",
            "c\u{2066}\nd",
            Some("e\u{9b}f"),
        );
        assert_eq!(
            out,
            "error: a\\u{1b}[2J\\u{a}b\\u{9}\n --> 1:1\n  |\n1 | x\n  | ^ c\\u{2066} d\n  = help: e\\u{9b}f\n"
        );
    }

    #[test]
    fn never_panics_on_a_span_from_elsewhere() {
        let e = err(LexErrorKind::UnterminatedString, 3, 400, 9, 9);
        for src in ["", "θ", "ab\ncd", "\u{FEFF}"] {
            let out = render_error(src, &e);
            assert!(out.contains('^'));
        }
        // A span that starts inside a multi-byte char is moved to its start.
        let inside = err(
            LexErrorKind::UnexpectedChar {
                first: 'θ',
                count: 1,
            },
            1,
            2,
            1,
            1,
        );
        assert!(render_error("θ", &inside).contains("1 | θ\n  | ^\n"));
    }
}

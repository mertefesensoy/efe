//! Human-readable diagnostic reports, in the lexer's caret format.

use efe_lexer::{render_error, render_report};

use crate::Diagnostic;

/// Renders `d` as a multi-line report: the message, its position, the source
/// line, a row of `^` under the span, and a help line if there is a hint.
///
/// Lexing errors go through the lexer's own [`render_error`]; parse errors go
/// through [`render_report`], the lexer's renderer for any message at any span.
/// So every diagnostic the toolchain prints has the same shape:
///
/// ```text
/// error: expected `;`
///  --> 1:10
///   |
/// 1 | let x = 1
///   |          ^
/// ```
///
/// An empty span (an insertion point such as a missing `;`) gets one caret.
/// `src` should be the text `d` came from. Never panics: a span that does not
/// fit `src` is clamped to it.
#[must_use]
pub fn render_diagnostic(src: &str, d: &Diagnostic) -> String {
    match d {
        Diagnostic::Lex(err) => render_error(src, err),
        Diagnostic::Parse(err) => {
            let message = err.kind.to_string();
            render_report(
                src,
                err.span,
                err.line,
                err.col,
                &message,
                err.hint.as_deref(),
            )
        }
    }
}

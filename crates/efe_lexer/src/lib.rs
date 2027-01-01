//! The lexer for `.efe` source files: the first stage of the `efe` toolchain for
//! Efe, an AI-focused systems programming language.
//!
//! The lexer turns source text into [`Token`]s. It is zero-copy (identifier,
//! literal and doc comment payloads are slices of the source), records byte
//! [`Span`]s plus 1-based line and char-column positions, and recovers from every
//! error: one pass reports all problems, and the token stream stays usable.
//!
//! ```
//! use efe_lexer::{lex, Dtype, TokenKind};
//!
//! let src = "let y = x @ W₁ |> relu;\nlet lr = 3e-4_bf16;";
//! let out = lex(src);
//! assert!(out.errors.is_empty());
//!
//! let kinds: Vec<_> = out.tokens.iter().map(|t| t.kind).collect();
//! assert_eq!(kinds[..4], [TokenKind::Let, TokenKind::Ident("y"), TokenKind::Eq, TokenKind::Ident("x")]);
//! assert_eq!(kinds[4], TokenKind::At);
//!
//! // The second `let` starts a new line.
//! let second_let = &out.tokens[9];
//! assert_eq!((second_let.kind, second_let.line, second_let.col), (TokenKind::Let, 2, 1));
//! assert!(second_let.preceded_by_newline);
//!
//! // Spans index the source directly.
//! let lr = &out.tokens[12];
//! assert_eq!(&src[lr.span], "3e-4_bf16");
//! assert_eq!(lr.kind, TokenKind::Float { digits: "3e-4", suffix: Some(Dtype::Bf16) });
//! ```
//!
//! Errors come with positions and can be rendered with a caret line:
//!
//! ```
//! let src = "a $ b";
//! let out = efe_lexer::lex(src);
//! assert_eq!(out.errors.len(), 1);
//! let report = efe_lexer::render_error(src, &out.errors[0]);
//! assert!(report.contains("1 | a $ b\n  |   ^\n"));
//! assert!(report.contains("unexpected character `$`"));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod chars;
mod error;
mod fstr;
mod lexer;
mod number;
mod render;
mod span;
mod token;
mod unescape;

pub use error::{LexError, LexErrorKind, UnicodeEscapeError};
pub use fstr::{FStrPart, fstr_parts, unescape_fstr};
pub use number::int_value;
pub use render::{render_error, render_labeled_report, render_report};
pub use span::Span;
pub use token::{Dtype, Token, TokenKind};
pub use unescape::{escape, unescape};

/// Everything one lexing pass produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput<'a> {
    /// All tokens in source order, `Error` tokens included. Spans are ordered and
    /// never overlap. The last token is always the single `Eof`, at `len..len`.
    pub tokens: Vec<Token<'a>>,
    /// All errors, in source order. Each lies inside the span of an `Error` token;
    /// a string with several bad escapes has several errors under one `Error`
    /// token.
    pub errors: Vec<LexError>,
}

impl LexOutput<'_> {
    /// True if lexing found at least one error.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// Lexes `src` into tokens and errors in one pass.
///
/// Never panics, on any input. Lexing continues after every error, so all errors
/// in the file are reported together, and each bad region also appears in the
/// token stream as an [`Error`](TokenKind::Error) token so a parser can tell
/// something was there. Allocates only the two output vectors.
#[must_use]
pub fn lex(src: &str) -> LexOutput<'_> {
    lexer::Lexer::new(src).run()
}

/// Lexes a part of a file that isn't its start, such as the expression in a hole
/// of an `f"…"` string.
///
/// Like [`lex`], but a byte order mark at offset 0 is an error, as it is anywhere
/// else in a file. Offsets, lines and columns count from the start of `text`.
#[must_use]
pub fn lex_part(text: &str) -> LexOutput<'_> {
    lexer::Lexer::part(text).run()
}

/// Lexes `src`, returning the tokens only if there were no errors.
///
/// A thin wrapper over [`lex`]: `Ok` holds exactly what `lex` returns as `tokens`
/// (ending with `Eof`); `Err` holds every error.
pub fn tokenize(src: &str) -> Result<Vec<Token<'_>>, Vec<LexError>> {
    let LexOutput { tokens, errors } = lex(src);
    if errors.is_empty() {
        Ok(tokens)
    } else {
        Err(errors)
    }
}

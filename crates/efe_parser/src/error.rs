//! Parse errors and the combined diagnostic type.

use std::borrow::Cow;
use std::fmt;

use efe_lexer::{LexError, Span, TokenKind};

/// One problem found while lexing or parsing, as returned by [`parse`](crate::parse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnostic {
    /// A lexing error, passed through unchanged from `efe_lexer`.
    Lex(LexError),
    /// A parse error.
    Parse(ParseError),
}

impl Diagnostic {
    /// The source bytes the diagnostic points at. Empty for an insertion point,
    /// such as a missing `;`.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            Self::Lex(e) => e.span,
            Self::Parse(e) => e.span,
        }
    }

    /// 1-based line of the span's start.
    #[must_use]
    pub fn line(&self) -> u32 {
        match self {
            Self::Lex(e) => e.line,
            Self::Parse(e) => e.line,
        }
    }

    /// 1-based column of the span's start, counted in chars.
    #[must_use]
    pub fn col(&self) -> u32 {
        match self {
            Self::Lex(e) => e.col,
            Self::Parse(e) => e.col,
        }
    }

    /// The message alone, without position or hint.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Lex(e) => e.kind.to_string(),
            Self::Parse(e) => e.kind.to_string(),
        }
    }

    /// A short suggestion for fixing the problem, if there is one.
    #[must_use]
    pub fn hint(&self) -> Option<Cow<'static, str>> {
        match self {
            Self::Lex(e) => e.hint(),
            Self::Parse(e) => e.hint.clone(),
        }
    }
}

impl fmt::Display for Diagnostic {
    /// Formats as `line:col: message`, then `; help: hint` when there is a hint,
    /// exactly like [`LexError`]'s `Display`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lex(e) => e.fmt(f),
            Self::Parse(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Diagnostic {}

/// One parse error, located in the source.
///
/// Unlike [`LexError`], a parse error can carry a hint built from the source
/// (`use Config(d: 512)`), so the hint is stored rather than derived from the
/// kind. It still borrows nothing and can outlive the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// What went wrong.
    pub kind: ParseErrorKind,
    /// The offending source. Empty for an insertion point, such as the place a
    /// missing `;` belongs.
    pub span: Span,
    /// 1-based line of the span's start.
    pub line: u32,
    /// 1-based column of the span's start, counted in chars.
    pub col: u32,
    /// A short suggestion for fixing the error, if there is one.
    pub hint: Option<Cow<'static, str>>,
}

impl fmt::Display for ParseError {
    /// Formats as `line:col: message`, then `; help: hint` when there is a hint.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.kind)?;
        if let Some(hint) = &self.hint {
            write!(f, "; help: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}

/// The kinds of parse error. `Display` gives the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// Something other than what the grammar allows here.
    Unexpected {
        /// What was expected, ready for the message: "`;`", "an expression".
        expected: &'static str,
        /// What was found.
        found: Found,
    },
    /// A `;` is missing at the end of a line. The span is the empty insertion
    /// point right after the previous token.
    MissingSemi,
    /// An opening delimiter that is never closed. The span is the opener; the
    /// hint says where the closer was expected.
    Unclosed {
        /// The opener: `(`, `[` or `{`.
        delim: &'static str,
    },
    /// A closing delimiter of the wrong kind, with no opener of its own kind
    /// waiting: `f(a]`. It is taken as the expected closer.
    MismatchedDelimiter {
        /// The closer that was expected.
        expected: &'static str,
        /// The closer that was found.
        found: &'static str,
    },
    /// A closing delimiter with nothing to close, at the start of a statement.
    UnmatchedCloser {
        /// The closer found.
        delim: &'static str,
    },
    /// `a < b < c`: comparisons are non-associative.
    ChainedComparison,
    /// `a..b..c`: ranges are non-associative.
    ChainedRange,
    /// The left side of `=` is not a name, field access or index.
    InvalidAssignTarget,
    /// `let mut` at the top level, where constants are immutable.
    TopLevelMut,
    /// A tensor element type that is not `bool` or a dtype.
    UnknownDtype,
    /// A tensor dimension that is not a name, a plain integer or `_`.
    InvalidDim,
    /// A positional call argument after a named one.
    PositionalAfterNamed,
    /// `grad(…)` without exactly one positional argument.
    GradPositional,
    /// `grad(…)` without a `wrt:` argument.
    GradMissingWrt,
    /// `grad(…)` with a named argument other than a single `wrt:`.
    GradExtraNamed,
    /// A `///` doc comment that is not right before an item, layer member or
    /// struct field.
    StrayDocComment,
    /// Brackets, blocks and prefix operators nested deeper than
    /// [`MAX_NESTING`](crate::MAX_NESTING).
    NestingTooDeep,
    /// An expression tree deeper than [`MAX_EXPR_DEPTH`](crate::MAX_EXPR_DEPTH),
    /// counting each operator of a chain.
    ExpressionTooDeep,
    /// `Config { d: 512 }`: struct literals are planned for v2.
    StructLiteral,
    /// An operator other than `+`, `-` and `*` in a dimension: `D / 2`,
    /// `D % 2`, `D ** 2`, or a leading `-`.
    DimOperator,
    /// `_` as part of a dimension expression, as in `_ * 2`.
    UnknownInDimExpr,
    /// A second `..` in one tensor shape.
    TwoRests,
    /// `..` outside a tensor shape, as in a struct's dimension arguments.
    RestOutsideShape,
    /// A `where` bound that is not `float`, `int` or `number`.
    UnknownBound,
    /// `x.0`: field names must be identifiers.
    NumericField,
    /// `1.foo`, `"s".len`: literals have no fields or methods.
    FieldOnLiteral,
    /// `(a, b)`: there are no tuples.
    Tuple,
    /// A `fn`, `layer` or `struct` declaration inside a block.
    NestedItem {
        /// The declaration keyword.
        keyword: &'static str,
    },
    /// A `;` with no statement before it.
    StraySemi,
}

impl fmt::Display for ParseErrorKind {
    /// The error message alone, without position or hint.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unexpected { expected, found } => write!(f, "expected {expected}, found {found}"),
            Self::MissingSemi => f.write_str("expected `;`"),
            Self::Unclosed { delim } => write!(f, "unclosed `{delim}`"),
            Self::MismatchedDelimiter { expected, found } => {
                write!(
                    f,
                    "mismatched closing delimiter: expected `{expected}`, found `{found}`"
                )
            }
            Self::UnmatchedCloser { delim } => write!(f, "unmatched `{delim}`"),
            Self::ChainedComparison => f.write_str("comparison operators cannot be chained"),
            Self::ChainedRange => f.write_str("range operators cannot be chained"),
            Self::InvalidAssignTarget => f.write_str("invalid assignment target"),
            Self::TopLevelMut => f.write_str("`let mut` is not allowed at the top level"),
            Self::UnknownDtype => f.write_str("unknown element type"),
            Self::InvalidDim => f.write_str("invalid dimension"),
            Self::PositionalAfterNamed => f.write_str("positional argument after a named argument"),
            Self::GradPositional => f.write_str("`grad` takes exactly one positional argument"),
            Self::GradMissingWrt => f.write_str("`grad` needs a `wrt:` argument"),
            Self::GradExtraNamed => {
                f.write_str("`grad` takes no named argument other than one `wrt:`")
            }
            Self::StrayDocComment => {
                f.write_str("doc comment is not attached to an item, member or field")
            }
            Self::NestingTooDeep => f.write_str("nesting too deep"),
            Self::ExpressionTooDeep => f.write_str("expression too deep"),
            Self::StructLiteral => f.write_str("struct literals are not supported yet"),
            Self::DimOperator => f.write_str("only `+`, `-` and `*` are allowed in a dimension"),
            Self::UnknownInDimExpr => f.write_str("`_` can't be part of a dimension expression"),
            Self::TwoRests => f.write_str("a tensor shape can hold only one `..`"),
            Self::RestOutsideShape => {
                f.write_str("`..` can only stand for dimensions in a tensor shape")
            }
            Self::UnknownBound => f.write_str("unknown bound"),
            Self::NumericField => f.write_str("numeric fields are not supported"),
            Self::FieldOnLiteral => f.write_str("literals have no fields or methods"),
            Self::Tuple => f.write_str("tuples are not supported"),
            Self::NestedItem { keyword } => {
                write!(
                    f,
                    "`{keyword}` declarations are only allowed at the top level"
                )
            }
            Self::StraySemi => f.write_str("unnecessary `;`"),
        }
    }
}

/// What the parser found where it expected something else: a token's class, or
/// its spelling for keywords, operators and delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Found {
    /// A keyword, operator or delimiter, by spelling.
    Token(&'static str),
    /// An identifier.
    Ident,
    /// An integer literal.
    Int,
    /// A float literal.
    Float,
    /// A string literal.
    Str,
    /// An interpolated string, `f"…"` (Stage G1c).
    FStr,
    /// A `///` doc comment.
    DocComment,
    /// Source the lexer could not tokenize. Never shown: the parser does not
    /// report errors at lexer `Error` tokens, which the lexer already reported.
    LexError,
    /// The end of the file.
    Eof,
}

impl Found {
    /// Describes a token kind.
    #[must_use]
    pub fn of(kind: TokenKind<'_>) -> Self {
        if let Some(text) = kind.fixed_text() {
            return Self::Token(text);
        }
        match kind {
            TokenKind::Ident(_) => Self::Ident,
            TokenKind::Int { .. } => Self::Int,
            TokenKind::Float { .. } => Self::Float,
            TokenKind::Str(_) => Self::Str,
            TokenKind::FStr(_) => Self::FStr,
            TokenKind::DocComment(_) => Self::DocComment,
            TokenKind::Eof => Self::Eof,
            _ => Self::LexError,
        }
    }
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Token(text) => write!(f, "`{text}`"),
            Self::Ident => f.write_str("an identifier"),
            Self::Int => f.write_str("an integer"),
            Self::Float => f.write_str("a float"),
            Self::Str => f.write_str("a string"),
            Self::FStr => f.write_str("an f-string"),
            Self::DocComment => f.write_str("a doc comment"),
            Self::LexError => f.write_str("invalid input"),
            Self::Eof => f.write_str("the end of the file"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perr(kind: ParseErrorKind, hint: Option<&'static str>) -> ParseError {
        ParseError {
            kind,
            span: Span::new(4, 5),
            line: 2,
            col: 3,
            hint: hint.map(Cow::Borrowed),
        }
    }

    #[test]
    fn display_matches_the_lexer_format() {
        let e = perr(ParseErrorKind::MissingSemi, None);
        assert_eq!(e.to_string(), "2:3: expected `;`");
        let e = perr(
            ParseErrorKind::StrayDocComment,
            Some("use // for ordinary comments"),
        );
        assert_eq!(
            e.to_string(),
            "2:3: doc comment is not attached to an item, member or field; help: use // for ordinary comments"
        );
        let d = Diagnostic::Parse(e.clone());
        assert_eq!(d.to_string(), e.to_string());
        assert_eq!((d.line(), d.col(), d.span()), (2, 3, Span::new(4, 5)));
    }

    #[test]
    fn found_describes_tokens() {
        assert_eq!(Found::of(TokenKind::Let).to_string(), "`let`");
        assert_eq!(
            Found::of(TokenKind::Ident("x")).to_string(),
            "an identifier"
        );
        assert_eq!(Found::of(TokenKind::Eof).to_string(), "the end of the file");
        let kind = ParseErrorKind::Unexpected {
            expected: "`;`",
            found: Found::of(TokenKind::RParen),
        };
        assert_eq!(kind.to_string(), "expected `;`, found `)`");
    }

    #[test]
    fn is_a_std_error() {
        let boxed: Box<dyn std::error::Error> =
            Box::new(Diagnostic::Parse(perr(ParseErrorKind::Tuple, None)));
        assert!(boxed.to_string().contains("tuples are not supported"));
    }
}

//! The parser for `.efe` source files: the second stage of the `efe` toolchain
//! for Efe, an AI-focused systems programming language.
//!
//! The parser turns the lexer's tokens into a syntax tree ([`File`]). The tree is
//! zero-copy (names and literals are slices of the source), every node has a
//! byte [`Span`], and parsing recovers from errors: one pass reports every
//! problem, lexing and parsing alike, and builds `Error` nodes where the source
//! could not be parsed.
//!
//! ```
//! use efe_parser::{parse, to_sexpr};
//!
//! let src = "fn mlp(x, W₁, b) {\n    x @ W₁ + b |> relu\n}\n";
//! let out = parse(src);
//! assert!(out.diagnostics.is_empty());
//! assert_eq!(
//!     to_sexpr(&out.file),
//!     "(file\n  (fn mlp (x W₁ b) (block (pipe (+ (@ x W₁) b) relu))))"
//! );
//! ```
//!
//! Diagnostics come sorted by position and render in the lexer's caret format:
//!
//! ```
//! let src = "let a = 1\nlet b = a < 2 < 3;\n";
//! let out = efe_parser::parse(src);
//! assert_eq!(out.diagnostics.len(), 2);
//! let first = efe_parser::render_diagnostic(src, &out.diagnostics[0]);
//! assert!(first.starts_with("error: expected `;`\n --> 1:10\n"));
//! let second = efe_parser::render_diagnostic(src, &out.diagnostics[1]);
//! assert!(second.contains("= help: use a < 2 && 2 < 3"));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod ast;
mod error;
mod parser;
mod render;
mod sexpr;

pub use ast::{
    Arg, Arm, BinaryOp, Block, Bound, BoundKind, ConstDecl, Dim, DimKind, DimOp, Elem, ElemType,
    EnumDecl, Expr, ExprKind, Field, FieldPattern, File, FnDecl, Ident, IfExpr, Import, InterpPart,
    Item, ItemKind, LayerDecl, LayerMember, Lit, MatchExpr, MemberKind, Param, Pattern,
    PatternKind, QualifiedType, Stmt, StmtKind, StructDecl, Type, TypeArg, TypeKind, UnaryOp,
    Variant, VariantField,
};
pub use efe_lexer::{Dtype, LexError, Span, Token, TokenKind};
pub use error::{Diagnostic, Found, ParseError, ParseErrorKind};
pub use parser::{MAX_EXPR_DEPTH, MAX_NESTING};

/// The most dimensions a tensor has, as NumPy's limit (Stage G3b2, decision
/// 194). A type, a literal or a size list past it is a compile error; a
/// tensor that would grow past it when the program runs is a runtime error.
pub const MAX_RANK: usize = 64;
pub use render::render_diagnostic;
pub use sexpr::to_sexpr;

/// Everything one parse produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOutput<'a> {
    /// The syntax tree. Always present: where the source could not be parsed it
    /// holds `Error` nodes.
    pub file: File<'a>,
    /// Every lexing and parsing problem, sorted by span start. At equal starts,
    /// lexing errors come first.
    pub diagnostics: Vec<Diagnostic>,
}

impl ParseOutput<'_> {
    /// True if lexing or parsing found at least one problem.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty()
    }
}

/// Lexes and parses `src` in one pass.
///
/// Never panics, on any input. Every lexing error is passed through as
/// [`Diagnostic::Lex`]; the parser never adds a second diagnostic for the same
/// bad source. Parsing continues after every error, so all problems in the file
/// are reported together.
#[must_use]
pub fn parse(src: &str) -> ParseOutput<'_> {
    parse_region(src, Span::new(0, src.len())).expect("whole source range")
}

/// Parses one file in a source bundle. Token and syntax spans are offsets
/// into the bundle and diagnostic positions are file-relative. Lexing
/// stops at the end of this file, even when it contains an unterminated
/// string or comment. Invalid ranges return `None`.
#[must_use]
pub fn parse_region(src: &str, range: Span) -> Option<ParseOutput<'_>> {
    let local = src.get(range.range())?;
    let mut lexed = efe_lexer::lex(local);
    if range.start != 0 {
        for token in &mut lexed.tokens {
            token.span.start += range.start;
            token.span.end += range.start;
        }
        for error in &mut lexed.errors {
            error.span.start += range.start;
            error.span.end += range.start;
        }
    }
    let (mut file, mut parse_errors) = parser::Parser::new(src, &lexed.tokens).run();
    file.span = range;
    if range.start != 0 {
        for error in &mut parse_errors {
            (error.line, error.col) =
                parser::position_of(local, error.span.start.saturating_sub(range.start));
        }
    }
    let mut diagnostics: Vec<Diagnostic> = lexed
        .errors
        .into_iter()
        .map(Diagnostic::Lex)
        .chain(parse_errors.into_iter().map(Diagnostic::Parse))
        .collect();
    // A stable sort keeps lexing errors before parse errors at the same start.
    diagnostics.sort_by_key(|d| d.span().start);
    Some(ParseOutput { file, diagnostics })
}

/// Parses an existing token stream, which should come from lexing `src`.
///
/// The diagnostics are parse errors only; lexing errors are wherever the tokens
/// came from. Never panics, whatever the slice holds: tokens after the first
/// `Eof` are ignored, a missing `Eof` is supplied at the end of `src`, and spans
/// that do not fit `src` are tolerated (though the tree is then meaningless).
#[must_use]
pub fn parse_tokens<'a>(src: &'a str, tokens: &[Token<'a>]) -> ParseOutput<'a> {
    let (file, parse_errors) = parser::Parser::new(src, tokens).run();
    let mut diagnostics: Vec<Diagnostic> =
        parse_errors.into_iter().map(Diagnostic::Parse).collect();
    diagnostics.sort_by_key(|d| d.span().start);
    ParseOutput { file, diagnostics }
}

#[cfg(test)]
mod tests {
    use std::mem::size_of;

    use super::*;

    /// Guards the size of the main node types (64-bit targets). Growing one is
    /// allowed, but should be a decision: these sizes are in the docs.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn node_sizes() {
        let sizes = [
            ("Expr", size_of::<Expr<'_>>()),
            ("Stmt", size_of::<Stmt<'_>>()),
            ("Item", size_of::<Item<'_>>()),
            ("Type", size_of::<Type<'_>>()),
            ("Block", size_of::<Block<'_>>()),
            ("Diagnostic", size_of::<Diagnostic>()),
        ];
        println!("{sizes:?}");
        // Measured with rustc 1.95 on x86_64: 64, 200, 272, 80, 48, 88. Stage
        // 2a grew `Type` by 16 bytes (struct dimension arguments and dtype
        // variables), and with it `Stmt` and `Item`. Stage 2c grew `Item` by
        // 24 (a function's `where` bounds); items are not on a recursion path.
        // Stage G3a grew `Item` by 24 more (a function's type parameters,
        // `fn first[type T]`), to 272; `Expr`, `Stmt` and `Type` kept their
        // sizes.
        assert!(size_of::<Expr<'_>>() <= 64, "{sizes:?}");
        assert!(size_of::<Stmt<'_>>() <= 200, "{sizes:?}");
        assert!(size_of::<Item<'_>>() <= 272, "{sizes:?}");
        assert!(size_of::<Type<'_>>() <= 80, "{sizes:?}");
        assert!(size_of::<Block<'_>>() <= 48, "{sizes:?}");
        assert!(size_of::<Diagnostic>() <= 88, "{sizes:?}");
    }
}

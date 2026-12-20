//! Name-resolution errors.

use std::fmt;

use efe_parser::Span;

/// One name-resolution problem, located in the source.
///
/// Messages name the identifier involved ("`Wq` is not defined"), so they are
/// built when the error is found and stored as text. The error owns its data
/// and does not borrow the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError {
    /// What went wrong, for matching in code and tests.
    pub kind: ResolveErrorKind,
    /// The message, without position or hint.
    pub message: String,
    /// The name the error is about.
    pub span: Span,
    /// 1-based line of the span's start.
    pub line: u32,
    /// 1-based column of the span's start, counted in chars.
    pub col: u32,
    /// A short suggestion for fixing it, if there is one ("did you mean `W_q`?").
    pub hint: Option<String>,
}

impl fmt::Display for ResolveError {
    /// Formats as `line:col: message`, then `; help: hint` when there is a hint,
    /// like the lexer's and the parser's errors.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)?;
        if let Some(hint) = &self.hint {
            write!(f, "; help: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ResolveError {}

/// The kinds of name-resolution error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ResolveErrorKind {
    /// An import could not be resolved to a loaded module.
    UnknownModule,
    /// A module has no item of this name.
    UnknownExport,
    /// An import's binding collides with an item or another import.
    ImportClash,
    /// An imported item is private, or a public signature exposes a private type.
    PrivateItem,
    /// A tensor type with more than 64 dimensions (Stage G3b2, decision
    /// 194).
    RankLimit,
    /// A name used as a value that nothing declares.
    Undefined,
    /// A name used as a type that nothing declares.
    UndefinedType,
    /// A dimension name in a function body, a constant or a struct field that is
    /// neither a constant nor a dimension variable of the enclosing signature.
    UndefinedDim,
    /// A name of the wrong kind for where it is used, such as a function used as
    /// a type, or a type used as a value.
    WrongKind,
    /// A second declaration of a name in the same item scope: two top-level
    /// items, two parameters of one function, two members of one layer, or two
    /// fields of one struct.
    Duplicate,
    /// The same named argument twice in one call.
    DuplicateArgument,
    /// `self.name` where the layer has no member `name`.
    UnknownMember,
    /// `Shape.Name` where the enum `Shape` has no variant `Name` (Stage G2).
    UnknownVariant,
    /// A name bound in an alternative of an or-pattern, which binds no names
    /// in G2 (decision 143).
    OrPatternBinding,
    /// `first[i64](xs)`: a call naming type arguments, which are inferred
    /// (Stage G3a, decision 172).
    TypeArgsInCall,
    /// `self` declared where it is not allowed: anywhere but the first parameter
    /// of a layer method, or with a type annotation.
    InvalidSelf,
    /// `self` used where no `self` parameter is in scope.
    SelfUnavailable,
    /// A signature variable named only once in its function or layer: a
    /// dimension, rank or dtype variable. It relates nothing to anything, so it
    /// is a typo for another name, or should be `_` (or `..` for a rank). Also
    /// a struct dimension that no field uses. The error is at the only
    /// occurrence, which still resolves to the variable.
    SingleUseDim,
    /// `Batch[B]` with the wrong number of dimensions, or dimensions given to
    /// something that takes none (a layer, a built-in type, a struct without a
    /// dimension list).
    DimArity,
    /// A `let` or `for` variable with the name of a dimension, rank or dtype
    /// variable in scope: the value and the shape would differ.
    ShadowsSignatureVariable,
    /// A function without a body outside the standard library.
    MissingBody,
    /// A `where` bound on a name that isn't one of the function's
    /// element-type variables, or a second bound on one.
    BadBound,
}

/// Renders `err` in the lexer's caret format: the message, `line:col`, the source
/// line, a row of `^` under the name, and a help line if there is a hint.
#[must_use]
pub fn render_resolve_error(src: &str, err: &ResolveError) -> String {
    efe_lexer::render_report(
        src,
        err.span,
        err.line,
        err.col,
        &err.message,
        err.hint.as_deref(),
    )
}

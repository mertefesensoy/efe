//! Type and shape errors.

use std::fmt;

use efe_parser::Span;

/// One type or shape problem, located in the source.
///
/// Messages name the types and sizes involved, so they are built when the
/// error is found and stored as text. A shape error also carries a short
/// `label`, printed after the carets: `[B, T, D] @ [V, D]: D ≠ V`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    /// What went wrong, for matching in code and tests.
    pub kind: CheckErrorKind,
    /// The message, without position, label or hint.
    pub message: String,
    /// The expression or name the error is about.
    pub span: Span,
    /// 1-based line of the span's start.
    pub line: u32,
    /// 1-based column of the span's start, counted in chars.
    pub col: u32,
    /// A short note printed after the carets, if any.
    pub label: Option<String>,
    /// A suggestion for fixing it, if there is one.
    pub hint: Option<String>,
}

impl fmt::Display for CheckError {
    /// Formats as `line:col: message`, then ` (label)` and `; help: hint` when
    /// present.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.message)?;
        if let Some(label) = &self.label {
            write!(f, " ({label})")?;
        }
        if let Some(hint) = &self.hint {
            write!(f, "; help: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CheckError {}

/// The kinds of type and shape error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CheckErrorKind {
    /// File I/O reached from a module initializer or a differentiated call.
    FileEffect,
    /// The inferred type of a public constant exposes a private type.
    PrivateType,
    /// A value of one type where another is expected (an annotation, an
    /// argument, a return value, a branch of `if`).
    Mismatch,
    /// A tensor with more than 64 dimensions: a literal or a list of sizes
    /// (Stage G3b2, decision 194).
    RankLimit,
    /// Two element types that must be the same are not: `bf16 + f32`, or an
    /// integer mixed with a float.
    DtypeMismatch,
    /// Two shapes that can't combine elementwise.
    ShapeMismatch,
    /// The inner dimensions of `@` differ, or an operand of `@` has rank 0.
    MatmulMismatch,
    /// `*` between two tensors: it needs a scalar on one side.
    NeedsScalar,
    /// An operand of the wrong kind: a struct in arithmetic, a number where a
    /// `bool` is needed, a condition that isn't a `bool` scalar.
    WrongOperand,
    /// A call of something that isn't a function, a struct, or a dtype.
    NotCallable,
    /// A function's arguments: too many, a missing one, or a label it doesn't
    /// have.
    Arguments,
    /// A dimension, rank or dtype variable of a signature that no parameter
    /// determines, so no call can infer it.
    CannotInfer,
    /// An assignment to something not declared `let mut`.
    NotMutable,
    /// A return value that doesn't fit, or a missing one.
    Return,
    /// A field or member that doesn't exist, or a member used the wrong way.
    NoField,
    /// An index that doesn't fit the tensor: too many, or not an integer.
    Index,
    /// A constant defined in terms of itself.
    ConstCycle,
    /// A size that overflowed, or grew past 64 terms.
    DimTooComplex,
    /// Something the checker doesn't support yet.
    Unsupported,
    /// A layer that contains itself, directly or through other layers.
    LayerCycle,
    /// An integer literal outside the range of the type it has, or beyond
    /// what any integer type holds.
    LiteralRange,
    /// An integer constant computed with `/` used as a float: `let q = 7 /
    /// 2;` is 3, where `x * (7 / 2)` with a float `x` divides exactly.
    IntegerDivision,
    /// A layer built without any member that gives a size one of the
    /// initializers it runs reads.
    LayerSize,
    /// A `grad`'s `wrt:` that isn't a parameter of the enclosing function
    /// or a path of field and member accesses from one, or that names a
    /// buffer (decision 66).
    WrtPath,
    /// A `match` arm that can never match: a variant matched by an earlier
    /// arm, or any arm after `_` (decision 147).
    Unreachable,
    /// A `match` that doesn't cover every variant of its enum and has no `_`
    /// arm, or one on another type without `_` (decisions 143 and 145).
    NotExhaustive,
    /// A struct that contains itself without an enum in between, so no value
    /// of it can be built (decision 144).
    StructCycle,
    /// A name in a pattern that isn't a constant known while compiling
    /// (decision 154).
    NotConstant,
    /// The result of `push`, `pop`, `insert` or `remove` dropped (Stage G3b,
    /// decision 162): it is the changed list, so the change would be lost.
    DroppedChange,
    /// A type argument that doesn't meet its parameter's bound (`eq`,
    /// `key`; Stage G3a, decision 173), or a type variable used in a way
    /// its bounds don't allow.
    Bound,
}

/// Renders `err` in the lexer's caret format, with its label after the carets.
#[must_use]
pub fn render_check_error(src: &str, err: &CheckError) -> String {
    efe_lexer::render_labeled_report(
        src,
        err.span,
        err.line,
        err.col,
        &err.message,
        err.label.as_deref().unwrap_or(""),
        err.hint.as_deref(),
    )
}

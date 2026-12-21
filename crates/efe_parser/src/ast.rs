//! The syntax tree: what the parser produces.
//!
//! # Shape
//!
//! - **Zero-copy.** Names, literal digits, string payloads and doc comment text
//!   are `&'a str` slices of the source, taken from the lexer's tokens. Children
//!   are held in `Box` and `Vec` only.
//! - **Spans everywhere.** Every node carries a [`Span`] (byte offsets into the
//!   source), and a parent's span contains the spans of all its children.
//! - **Recovery.** [`ItemKind`], [`StmtKind`], [`ExprKind`] and [`TypeKind`] each
//!   have an `Error` variant. The parser builds one where the source could not be
//!   parsed, reports a diagnostic (unless the lexer already did), and keeps going.
//!
//! # Depth
//!
//! Every tree the parser returns is shallow enough to walk recursively: brackets,
//! blocks and prefix operators nest at most [`MAX_NESTING`](crate::MAX_NESTING)
//! levels, and an expression tree, counting each operator of a chain such as
//! `a + b + c`, is at most about [`MAX_EXPR_DEPTH`](crate::MAX_EXPR_DEPTH) levels
//! deep. Deeper source is reported and replaced by an `Error` node.

use efe_lexer::{Dtype, Span};

/// A whole source file: its items in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File<'a> {
    /// Module imports, in their source order.
    pub imports: Vec<Import<'a>>,
    /// The top-level items, including `Error` items where parsing failed.
    pub items: Vec<Item<'a>>,
    /// The start offsets of public items, in source order.
    pub public_items: Vec<usize>,
    /// The whole source, `0..src.len()`.
    pub span: Span,
}

impl File<'_> {
    /// Whether a top-level item in this file is exported.
    #[must_use]
    pub fn is_public(&self, item: &Item<'_>) -> bool {
        self.public_items.binary_search(&item.span.start).is_ok()
    }
}

/// A dotted module path and its optional local alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import<'a> {
    /// The components after `import`.
    pub path: Vec<Ident<'a>>,
    /// The name after `as`, if present.
    pub alias: Option<Ident<'a>>,
    /// The entire declaration.
    pub span: Span,
}

impl<'a> Import<'a> {
    /// The binding visible in the importing module.
    #[must_use]
    pub fn binding(&self) -> Option<Ident<'a>> {
        self.alias.or_else(|| self.path.last().copied())
    }

    /// The module's dotted name.
    #[must_use]
    pub fn module_name(&self) -> String {
        self.path
            .iter()
            .map(|part| part.name)
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// A name together with where it was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ident<'a> {
    /// The name, as written: `x`, `W₁`, `∂L`.
    pub name: &'a str,
    /// The identifier token's span.
    pub span: Span,
}

// ----- Items -----

/// A top-level item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item<'a> {
    /// The `///` doc comments right before the item, one entry per line, each
    /// holding the text after the three slashes (leading space kept).
    pub docs: Vec<&'a str>,
    /// What the item is.
    pub kind: ItemKind<'a>,
    /// From the first doc comment (or the keyword) to the end of the item.
    pub span: Span,
}

/// The kinds of [`Item`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind<'a> {
    /// `fn name(params) -> type { body }`, or a declaration without a body,
    /// `fn name(params) -> type;`
    Fn(FnDecl<'a>),
    /// `layer Name { members }`
    Layer(LayerDecl<'a>),
    /// `struct Name { fields }` or `struct Name[B, T] { fields }`
    Struct(StructDecl<'a>),
    /// `enum Name { Variant(field: type, …), Variant, … }` (Stage G2)
    Enum(EnumDecl<'a>),
    /// A top-level constant: `let NAME [: type] = value;`
    Const(ConstDecl<'a>),
    /// Source that could not be parsed as an item.
    Error,
}

/// A function: a top-level item or a layer member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnDecl<'a> {
    /// The function's name.
    pub name: Ident<'a>,
    /// Its type parameters, `fn first[type T](…)` (Stage G3a, decision 161),
    /// in order; empty without `[...]`.
    pub type_params: Vec<Ident<'a>>,
    /// The parameters, in order.
    pub params: Vec<Param<'a>>,
    /// The return type after `->`, if written.
    pub ret: Option<Type<'a>>,
    /// The bounds of its `where` clause, in order; empty without one.
    pub bounds: Vec<Bound<'a>>,
    /// The body, or `None` for a declaration ending in `;`. The grammar allows
    /// one anywhere; name resolution accepts it only in the standard library,
    /// which declares the built-ins this way.
    pub body: Option<Block<'a>>,
}

/// One bound of a `where` clause: `E: float`, or `K: key` (Stage G3a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound<'a> {
    /// The element-type or type variable it limits.
    pub var: Ident<'a>,
    /// What the variable must be.
    pub kind: BoundKind,
    /// From the variable to the bound's name.
    pub span: Span,
}

/// What a `where` bound requires of an element-type variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoundKind {
    /// `float`: a floating-point type (`f16`, `bf16`, `f32`, `f64`, `f8e4m3`,
    /// `f8e5m2`).
    Float,
    /// `int`: an integer type, signed or unsigned.
    Int,
    /// `number`: any numeric type, but not `bool`.
    Number,
    /// `eq`: a type variable whose values `==` compares (Stage G3a,
    /// decision 167).
    Eq,
    /// `key`: a type variable whose values can be a map's keys: comparable,
    /// with no float anywhere inside (decisions 163, 167).
    Key,
}

impl BoundKind {
    /// Every bound, in the order they are listed in messages.
    pub const ALL: [Self; 5] = [Self::Float, Self::Int, Self::Number, Self::Eq, Self::Key];

    /// True for a bound on a type variable (`eq`, `key`); false for one on
    /// an element-type variable (`float`, `int`, `number`).
    #[must_use]
    pub const fn on_types(self) -> bool {
        matches!(self, Self::Eq | Self::Key)
    }

    /// The bound named `name`, if there is one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.as_str() == name)
    }

    /// The bound's name, as written.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Float => "float",
            Self::Int => "int",
            Self::Number => "number",
            Self::Eq => "eq",
            Self::Key => "key",
        }
    }
}

/// One function parameter: `x` or `x: type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param<'a> {
    /// The parameter's name.
    pub name: Ident<'a>,
    /// The type annotation, which is optional.
    pub ty: Option<Type<'a>>,
    /// From the name to the end of the type (or of the name).
    pub span: Span,
}

/// `layer Name { members }`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerDecl<'a> {
    /// The layer's name.
    pub name: Ident<'a>,
    /// The members, in source order.
    pub members: Vec<LayerMember<'a>>,
}

/// One member of a layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerMember<'a> {
    /// The `///` doc comments right before the member.
    pub docs: Vec<&'a str>,
    /// What the member is.
    pub kind: MemberKind<'a>,
    /// From the first doc comment (or the first token) to the end of the member.
    pub span: Span,
}

/// The kinds of [`LayerMember`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberKind<'a> {
    /// `param name: type [= init];` — a trainable parameter.
    Param {
        /// The field's name.
        name: Ident<'a>,
        /// The field's type.
        ty: Type<'a>,
        /// The value it starts with when the layer is built, if written.
        init: Option<Expr<'a>>,
    },
    /// `buffer name: type [= init];` — state that is not trained, such as a
    /// mask.
    Buffer {
        /// The field's name.
        name: Ident<'a>,
        /// The field's type.
        ty: Type<'a>,
        /// The value it starts with when the layer is built, if written.
        init: Option<Expr<'a>>,
    },
    /// A method, such as `forward`.
    Fn(FnDecl<'a>),
}

/// `struct Name { fields }`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDecl<'a> {
    /// The struct's name.
    pub name: Ident<'a>,
    /// The dimension parameters in `struct Batch[B, T]`, in order; empty when
    /// there is no `[...]`. Field shapes use them, and a use of the struct as a
    /// type may name them: `Batch[B, T]`.
    pub dims: Vec<Ident<'a>>,
    /// Its type parameters, after the dimensions: `struct Pair[type A, type
    /// B]` (Stage G3a, decision 161).
    pub type_params: Vec<Ident<'a>>,
    /// The bounds of its `where` clause (decision 173); empty without one.
    pub bounds: Vec<Bound<'a>>,
    /// The fields, in source order.
    pub fields: Vec<Field<'a>>,
}

/// An enum (Stage G2, decision 142): `enum Shape { Circle(r: f32), Empty }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDecl<'a> {
    /// The enum's name.
    pub name: Ident<'a>,
    /// Its type parameters: `enum Option[type T]` (Stage G3a, decision
    /// 161).
    pub type_params: Vec<Ident<'a>>,
    /// The bounds of its `where` clause (decision 173); empty without one.
    pub bounds: Vec<Bound<'a>>,
    /// The variants, in source order.
    pub variants: Vec<Variant<'a>>,
}

/// One variant of an enum: `Circle(r: f32)`, or `Empty` without fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant<'a> {
    /// The `///` doc comments right before the variant.
    pub docs: Vec<&'a str>,
    /// The variant's name.
    pub name: Ident<'a>,
    /// Its fields, named, in source order; empty without `( … )`.
    pub fields: Vec<VariantField<'a>>,
    /// From the first doc comment (or the name) to the end of the variant.
    pub span: Span,
}

/// One field of a variant: `name: type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantField<'a> {
    /// The field's name.
    pub name: Ident<'a>,
    /// The field's type.
    pub ty: Type<'a>,
    /// From the name to the end of the type.
    pub span: Span,
}

/// One struct field: `name: type;`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field<'a> {
    /// The `///` doc comments right before the field.
    pub docs: Vec<&'a str>,
    /// The field's name.
    pub name: Ident<'a>,
    /// The field's type.
    pub ty: Type<'a>,
    /// From the first doc comment (or the name) to the `;`.
    pub span: Span,
}

/// A top-level constant: `let NAME [: type] = value;`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstDecl<'a> {
    /// The constant's name.
    pub name: Ident<'a>,
    /// The type annotation, if written.
    pub ty: Option<Type<'a>>,
    /// The value.
    pub value: Expr<'a>,
}

// ----- Statements and blocks -----

/// `{ stmt* [tail] }`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block<'a> {
    /// The statements, in order.
    pub stmts: Vec<Stmt<'a>>,
    /// The final expression without a `;`, which is the block's value.
    pub tail: Option<Box<Expr<'a>>>,
    /// From `{` to `}`.
    pub span: Span,
}

/// A statement inside a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stmt<'a> {
    /// What the statement is.
    pub kind: StmtKind<'a>,
    /// From the first token to the `;` (or the closing `}` of a block-like
    /// statement).
    pub span: Span,
}

/// The kinds of [`Stmt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StmtKind<'a> {
    /// `let [mut] name [: type] = value;`
    Let {
        /// True for `let mut`.
        mutable: bool,
        /// The bound name.
        name: Ident<'a>,
        /// The type annotation, if written.
        ty: Option<Type<'a>>,
        /// The value.
        value: Expr<'a>,
    },
    /// `place = value;` where the place is a name, a field access or an index.
    /// Assignment is a statement, never an expression.
    Assign {
        /// What is assigned to. An invalid target is replaced by an `Error` expression.
        target: Expr<'a>,
        /// The new value.
        value: Expr<'a>,
    },
    /// `return [value];`
    Return(Option<Expr<'a>>),
    /// An expression used as a statement: `expr;`, or an `if` or block in
    /// statement position, which needs no `;`.
    Expr(Expr<'a>),
    /// `for var in iter { body }`
    For {
        /// The loop variable.
        var: Ident<'a>,
        /// What is iterated over.
        iter: Expr<'a>,
        /// The loop body.
        body: Block<'a>,
    },
    /// `while cond { body }`
    While {
        /// The loop condition.
        cond: Expr<'a>,
        /// The loop body.
        body: Block<'a>,
    },
    /// Source that could not be parsed as a statement.
    Error,
}

// ----- Expressions -----

/// An expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr<'a> {
    /// What the expression is.
    pub kind: ExprKind<'a>,
    /// From its first token to its last.
    pub span: Span,
}

/// The kinds of [`Expr`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind<'a> {
    /// A name: `x`, `W₁`, `param` (contextual keywords are ordinary names here).
    Name(&'a str),
    /// A literal.
    Lit(Lit<'a>),
    /// An array literal: `[a, b, c]`.
    Array(Vec<Expr<'a>>),
    /// A map literal: `["a": 1, "b": 2]`, or `[:]` when empty (Stage G3c,
    /// decision 200). Each entry is a key and its value.
    Map(Vec<(Expr<'a>, Expr<'a>)>),
    /// A parenthesized expression: `(e)`. Kept so spans and assignment targets
    /// stay exact.
    Paren(Box<Expr<'a>>),
    /// A prefix operation: `-x`, `!x`.
    Unary {
        /// The operator.
        op: UnaryOp,
        /// The operand.
        operand: Box<Expr<'a>>,
    },
    /// A binary operation, including the pipe `x |> f` and power `x ** 2`.
    Binary {
        /// The operator.
        op: BinaryOp,
        /// The left operand.
        lhs: Box<Expr<'a>>,
        /// The right operand.
        rhs: Box<Expr<'a>>,
    },
    /// A range: `a..b`, `a..`, `..b` or `..`.
    Range {
        /// The start, if written.
        start: Option<Box<Expr<'a>>>,
        /// The end (exclusive), if written.
        end: Option<Box<Expr<'a>>>,
    },
    /// A call: `f(a, b, key: v)`. Structs and layers are built this way too:
    /// `Config(d: 512)`.
    Call {
        /// What is called.
        callee: Box<Expr<'a>>,
        /// The arguments: positional ones first, then named ones.
        args: Vec<Arg<'a>>,
    },
    /// An index: `x[i, j]`, `x[.., 0]`.
    Index {
        /// What is indexed.
        base: Box<Expr<'a>>,
        /// The indices, at least one.
        indices: Vec<Expr<'a>>,
    },
    /// A field access: `x.name`.
    Field {
        /// The expression whose field is read.
        base: Box<Expr<'a>>,
        /// The field's name.
        name: Ident<'a>,
    },
    /// `grad(expr, wrt: x)`
    Grad {
        /// What is differentiated.
        expr: Box<Expr<'a>>,
        /// What it is differentiated with respect to.
        wrt: Box<Expr<'a>>,
    },
    /// `if cond { … } [else …]`
    If(Box<IfExpr<'a>>),
    /// `match value { pattern => value, … }` (Stage G2)
    Match(Box<MatchExpr<'a>>),
    /// A block used as a value: `{ stmts; tail }`.
    Block(Box<Block<'a>>),
    /// An interpolated string, `f"step {i} loss {l:.3}"` (decisions 110 and
    /// 112): its text and holes in order.
    Interp(Vec<InterpPart<'a>>),
    /// Source that could not be parsed as an expression.
    Error,
}

/// One part of an interpolated string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterpPart<'a> {
    /// Text, as written: escapes and `{{`/`}}` unprocessed
    /// (`efe_lexer::unescape_fstr` processes them).
    Text {
        /// The raw text.
        raw: &'a str,
        /// Where it is.
        span: Span,
    },
    /// A `{value}` or `{value:spec}` hole.
    Hole {
        /// The value.
        expr: Expr<'a>,
        /// The format spec after the `:`, as written, and where it is.
        spec: Option<(&'a str, Span)>,
    },
}

/// A literal, keeping the lexer's payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit<'a> {
    /// An integer: its digits as written (`1_000`) and optional dtype suffix.
    Int {
        /// The digits, `_` separators included. The value is not computed.
        digits: &'a str,
        /// The dtype suffix, if any.
        suffix: Option<Dtype>,
    },
    /// A float: its text as written without the suffix (`2.5e-3`) and optional
    /// dtype suffix.
    Float {
        /// The literal text, without the suffix.
        digits: &'a str,
        /// The dtype suffix, if any.
        suffix: Option<Dtype>,
    },
    /// A string: the raw text between the quotes, escapes not processed.
    Str(&'a str),
    /// `true` or `false`.
    Bool(bool),
}

/// A prefix operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// `-` negation
    Neg,
    /// `!`: logical not on a `bool`, bitwise not on an integer
    Not,
}

/// A binary operator, from loosest to tightest binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// `||`
    Or,
    /// `&&`
    And,
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `<=`
    Le,
    /// `>=`
    Ge,
    /// `|>`: `x |> f` passes `x` through `f`.
    Pipe,
    /// `|` bitwise or
    BitOr,
    /// `^` bitwise exclusive or
    BitXor,
    /// `&` bitwise and
    BitAnd,
    /// `<<` shift left
    Shl,
    /// `>>` shift right (arithmetic on signed integers)
    Shr,
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `@` matrix multiplication
    MatMul,
    /// `.*` elementwise multiplication
    ElemMul,
    /// `**` power
    Pow,
}

impl BinaryOp {
    /// The operator's source spelling, such as `"|>"` or `".*"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Or => "||",
            Self::And => "&&",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::Pipe => "|>",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::BitAnd => "&",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::MatMul => "@",
            Self::ElemMul => ".*",
            Self::Pow => "**",
        }
    }

    /// True for the six comparison operators, which do not chain.
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge
        )
    }
}

/// One call argument: positional (`x`) or named (`key: x`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg<'a> {
    /// The name of a named argument; `None` for a positional one.
    pub name: Option<Ident<'a>>,
    /// The argument's value.
    pub value: Expr<'a>,
    /// From the name (or the value) to the end of the value.
    pub span: Span,
}

/// `if cond { … } [else …]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfExpr<'a> {
    /// The condition.
    pub cond: Expr<'a>,
    /// The block run when the condition holds.
    pub then_block: Block<'a>,
    /// The `else` branch: an expression whose kind is [`ExprKind::If`] (for
    /// `else if`) or [`ExprKind::Block`], or [`ExprKind::Error`] where it could
    /// not be parsed (an `else if` past the nesting limit).
    pub else_branch: Option<Expr<'a>>,
}

/// `match value { pattern => value, … }` (Stage G2, decisions 142–148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchExpr<'a> {
    /// The value matched.
    pub scrutinee: Expr<'a>,
    /// The arms, in source order: the first that matches is taken.
    pub arms: Vec<Arm<'a>>,
}

/// One arm of a `match`: `pattern => value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arm<'a> {
    /// What the arm matches.
    pub pattern: Pattern<'a>,
    /// Its value.
    pub body: Expr<'a>,
    /// From the pattern to the end of the value.
    pub span: Span,
}

/// A pattern of a `match` arm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern<'a> {
    /// What it is.
    pub kind: PatternKind<'a>,
    /// Where it is.
    pub span: Span,
}

/// The kinds of pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternKind<'a> {
    /// `_`: anything.
    Wild,
    /// A variant, qualified, binding fields by name: `Shape.Rect(w, h:
    /// height)`, `Shape.Rect(w, ..)`, `Shape.Empty` (decision 148).
    Variant {
        /// The import qualifier in `module.Enum.Variant`, if written.
        module: Option<Ident<'a>>,
        /// The enum's name, as written.
        enum_name: Ident<'a>,
        /// The variant's name.
        variant: Ident<'a>,
        /// The fields bound, each by name.
        fields: Vec<FieldPattern<'a>>,
        /// True if `..` stands for the fields not named.
        rest: bool,
    },
    /// A literal (Stage G2b, decision 143): an integer, a `str`, `true` or
    /// `false`. A float is kept so the checker can report it: there are no
    /// float patterns.
    Lit {
        /// The literal.
        lit: Lit<'a>,
        /// True if a `-` was written right before it.
        negative: bool,
    },
    /// A constant's name (decision 154): a top-level constant or an
    /// immutable local whose value is known while compiling. A pattern never
    /// binds a bare name.
    Name(Ident<'a>),
    /// A half-open integer range (decision 146): `0x30..0x3A` (start
    /// included, end excluded), `0x80..` to the type's end, `..0x30` from
    /// its start. Each bound is a `Lit` or `Name` pattern; at least one is
    /// written.
    Range {
        /// The first value matched, if written.
        start: Option<Box<Pattern<'a>>>,
        /// The first value after the range, if written.
        end: Option<Box<Pattern<'a>>>,
    },
    /// Alternatives, at least two: `A | B` (decision 143). They bind no
    /// names in G2, and none is itself an `Or`.
    Or(Vec<Pattern<'a>>),
    /// A pattern that could not be parsed (already reported).
    Error,
}

/// One field of a variant pattern: `w` (bound as `w`), `w: width` (bound as
/// `width`), or `w: _` (not bound).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldPattern<'a> {
    /// The field's name.
    pub field: Ident<'a>,
    /// The name it is bound to; `_` for none.
    pub bind: Ident<'a>,
    /// From the field's name to the end of the binding.
    pub span: Span,
}

// ----- Types -----

/// A type annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Type<'a> {
    /// What the type is.
    pub kind: TypeKind<'a>,
    /// From the first token to the last (`tensor` to `]`).
    pub span: Span,
}

/// The kinds of [`Type`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind<'a> {
    /// A named type: `f32`, `bool`, a struct or a layer name, or a dtype
    /// variable declared in the same signature.
    Named(&'a str),
    /// An imported type, such as `model.Config` or `model.Box[i64]`.
    Qualified(Box<QualifiedType<'a>>),
    /// A struct, enum or generic type named with its arguments: `Batch[B,
    /// T]`, `Option[i64]`, `Pair[str, Option[T]]` (Stage G3a). A bare name
    /// is parsed as a dimension; the declaration's parameter at its place
    /// decides whether it is a size or a type.
    Applied {
        /// The type's name.
        name: Ident<'a>,
        /// The arguments, in the order the type declares its parameters.
        args: Vec<TypeArg<'a>>,
    },
    /// `tensor[dtype]` or `tensor[dtype; dims]`.
    Tensor {
        /// The element type.
        elem: Elem<'a>,
        /// Where the element type was written.
        elem_span: Span,
        /// The shape. `None` for `tensor[f16]`: the rank is not known. It holds
        /// at most one [`DimKind::Rest`].
        dims: Option<Vec<Dim<'a>>>,
    },
    /// Source that could not be parsed as a type.
    Error,
}

/// An import binding followed by the type selected from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifiedType<'a> {
    /// The local name of the imported module.
    pub module: Ident<'a>,
    /// The type name and any arguments, excluding the qualifier.
    pub ty: Type<'a>,
}

/// One argument of `Name[…]` (Stage G3a): a size, or a type that can't be
/// read as a size (`tensor[…]`, `Option[i64]`). A bare name is a `Dim`,
/// which the declaration may take as a type instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeArg<'a> {
    /// A dimension, or a bare name.
    Dim(Dim<'a>),
    /// A type.
    Type(Type<'a>),
}

/// What the element-type slot of a tensor type holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elem<'a> {
    /// A concrete element type: `f16`, `bool`.
    Known(ElemType),
    /// A dtype variable: a name whose first letter is uppercase, such as `E`.
    /// Only a function signature may declare one.
    Var(&'a str),
    /// `_`: any element type.
    Any,
}

/// The element type of a tensor: a numeric dtype or `bool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElemType {
    /// `bool`
    Bool,
    /// A numeric dtype, spelled like a literal suffix: `f16`, `bf16`, `i8`, …
    Num(Dtype),
}

impl ElemType {
    /// Looks up an element type by name: `bool` or a [`Dtype`] suffix spelling.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        if name == "bool" {
            Some(Self::Bool)
        } else {
            Dtype::from_suffix(name).map(Self::Num)
        }
    }

    /// The element type's spelling, such as `"bool"` or `"bf16"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Num(dtype) => dtype.as_str(),
        }
    }
}

/// One dimension of a tensor shape, or of a struct's dimension arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dim<'a> {
    /// What the dimension is.
    pub kind: DimKind<'a>,
    /// From the dimension's first token to its last. Parentheses around a
    /// dimension are not part of its span, so a name's span is just the name.
    pub span: Span,
}

/// The kinds of [`Dim`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DimKind<'a> {
    /// A named size, such as `B` or `seq`.
    Named(&'a str),
    /// A fixed size: the integer's digits as written (`512`, `1_024`).
    Fixed(&'a str),
    /// `_`: a size that is not known.
    Unknown,
    /// `..S` or `..`: any number of dimensions, possibly none. `..S` names them
    /// (a rank variable); `..` leaves them unnamed. Only in a tensor shape, at
    /// most one per shape.
    Rest(Option<Ident<'a>>),
    /// `a + b`, `a - b` or `a * b` over sizes. The operands are never
    /// [`DimKind::Unknown`] or [`DimKind::Rest`].
    Binary {
        /// The operator.
        op: DimOp,
        /// The left operand.
        lhs: Box<Dim<'a>>,
        /// The right operand.
        rhs: Box<Dim<'a>>,
    },
}

/// The operators of dimension arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
}

impl DimOp {
    /// The operator as written: `"+"`, `"-"` or `"*"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
        }
    }
}

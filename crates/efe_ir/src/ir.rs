//! The IR's data types.
//!
//! - A [`Module`] holds [`Function`]s, the layouts of structs and layers, and
//!   [`Global`]s (top-level constants).
//! - A function's body is a [`Region`]: a list of [`Op`]s. Every op defines
//!   one value ([`ValueId`]), has a type (the checker's [`Ty`], symbolic
//!   sizes kept) and the [`Span`] of the source it came from. Ops with no
//!   meaningful value (`local.set`, `print`, `for`) define a `()` value.
//! - `if`, `for`, `while` and a short-circuit of unknown rank hold nested
//!   regions. A region ends in a terminator: `yield`, `return`, `condition`
//!   (a `while` condition) or `unreachable`.
//! - `let mut` variables live in slots ([`SlotId`]), read and written with
//!   `local.get` and `local.set`; every other value is SSA.

use efe_check::ty::Ty;
use efe_parser::{BoundKind, Span};
use efe_resolve::{DefId, DefKind};

/// A value of one function: a parameter, an op's result, or a loop variable.
/// Numbered from 0 in each function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ValueId(pub u32);

/// A slot of one function, holding a `let mut` variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotId(pub u32);

/// A function of the module: an index into [`Module::functions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FuncId(pub u32);

/// A top-level constant: an index into [`Module::globals`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GlobalId(pub u32);

/// A struct's layout: an index into [`Module::structs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StructId(pub u32);

/// A layer's layout: an index into [`Module::layers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub u32);

/// A lowered program.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// Every function: the file's functions, layer methods, one per member
    /// initializer, and one per constant (its init).
    pub functions: Vec<Function>,
    /// The top-level constants, in the order they are evaluated: dependencies
    /// first, ties broken by source order.
    pub globals: Vec<Global>,
    /// Every struct, in source order.
    pub structs: Vec<StructLayout>,
    /// Every enum, in source order (Stage G2).
    pub enums: Vec<EnumLayout>,
    /// Every layer, in source order.
    pub layers: Vec<LayerLayout>,
    /// The name and kind of every declaration of the source, indexed by
    /// [`DefId`]. Types name sizes, structs and layers by their `DefId`.
    pub defs: Vec<DefInfo>,
    /// `fn main()`, if the file has a top-level function of that name.
    pub main: Option<FuncId>,
    /// The length of the source, in bytes: every span lies within it.
    pub source_len: usize,
    /// The prelude's functions written in Efe this program uses (Stage G3b,
    /// decision 187): where each was appended to the source, and where it
    /// is in `std/prelude.efe`. A span inside one is a position in the
    /// prelude.
    pub prelude: Vec<PreludeSegment>,
}

/// One of the prelude's functions, appended to a program's source: `len`
/// bytes at `at` in the source lowered are `len` bytes at `from` in
/// `std/prelude.efe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreludeSegment {
    /// Where it starts in the source lowered.
    pub at: usize,
    /// Where it starts in `std/prelude.efe`.
    pub from: usize,
    /// Its length, in bytes.
    pub len: usize,
}

impl PreludeSegment {
    /// `offset` in the source lowered as an offset in `std/prelude.efe`,
    /// if it lies in one of `segments`.
    #[must_use]
    pub fn map(segments: &[Self], offset: usize) -> Option<usize> {
        segments
            .iter()
            .find(|s| s.at <= offset && offset <= s.at + s.len)
            .map(|s| s.from + (offset - s.at))
    }
}

impl Module {
    /// The function `id`.
    ///
    /// # Panics
    ///
    /// If `id` is not one of this module's.
    #[must_use]
    pub fn function(&self, id: FuncId) -> &Function {
        &self.functions[id.0 as usize]
    }

    /// The function named `name` (`main`, `Attention.forward`), if any.
    #[must_use]
    pub fn function_named(&self, name: &str) -> Option<FuncId> {
        self.functions
            .iter()
            .position(|f| f.name == name)
            .and_then(|i| u32::try_from(i).ok())
            .map(FuncId)
    }

    /// The name of declaration `def`, or `?` if it is not one of the source's.
    #[must_use]
    pub fn def_name(&self, def: DefId) -> &str {
        self.defs
            .get(def.0 as usize)
            .map_or("?", |d| d.name.as_str())
    }

    /// The layout of struct `def`.
    #[must_use]
    pub fn struct_of(&self, def: DefId) -> Option<&StructLayout> {
        self.structs.iter().find(|s| s.def == def)
    }

    /// The layout of enum `def`.
    #[must_use]
    pub fn enum_of(&self, def: DefId) -> Option<&EnumLayout> {
        self.enums.iter().find(|e| e.def == def)
    }

    /// The layout of a standard enum, including when a program shadows it.
    #[must_use]
    pub fn prelude_enum(&self, name: &str) -> Option<&EnumLayout> {
        self.enums
            .iter()
            .find(|e| e.prelude && (e.name == name || e.name.strip_prefix("std.") == Some(name)))
    }

    /// Whether a valid entry accepts a list of program arguments. Returns
    /// `None` for a missing entry or a signature the driver cannot call.
    #[must_use]
    pub fn main_accepts_args(&self) -> Option<bool> {
        let function = self.function(self.main?);
        if function.ret != Ty::Unit
            && !matches!(&function.ret, Ty::Enum { def, .. }
                if self.prelude_enum("Result").is_some_and(|layout| layout.def == *def))
        {
            return None;
        }
        match function.params.as_slice() {
            [] => Some(false),
            [param] if param.ty.list_elem() == Some(&Ty::Str) => Some(true),
            _ => None,
        }
    }

    /// The layout of layer `def`.
    #[must_use]
    pub fn layer_of(&self, def: DefId) -> Option<&LayerLayout> {
        self.layers.iter().find(|l| l.def == def)
    }

    /// The global for constant `def`.
    #[must_use]
    pub fn global_of(&self, def: DefId) -> Option<GlobalId> {
        self.globals
            .iter()
            .position(|g| g.def == def)
            .and_then(|i| u32::try_from(i).ok())
            .map(GlobalId)
    }
}

/// A declaration's name and kind, copied from the resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefInfo {
    /// The declared name.
    pub name: String,
    /// What was declared.
    pub kind: DefKind,
}

/// A top-level constant.
#[derive(Debug, Clone, PartialEq)]
pub struct Global {
    /// The constant's declaration.
    pub def: DefId,
    /// Its name.
    pub name: String,
    /// The type of the value its init computes. An untyped constant is
    /// computed as `i64` or `f64`, and each use converts it.
    pub ty: Ty,
    /// True for an untyped constant (Go-like, as `let WARMUP = 1_000;`): each
    /// use converts the value to that use's type.
    pub untyped: bool,
    /// The function that computes it: no parameters, returns the value.
    pub init: FuncId,
    /// The declaration's span.
    pub span: Span,
}

/// A struct's fields, in declared order.
#[derive(Debug, Clone, PartialEq)]
pub struct StructLayout {
    /// The struct's declaration.
    pub def: DefId,
    /// Its name.
    pub name: String,
    /// Its dimension variables (`struct Batch[B, T]`), in order.
    pub dims: Vec<DefId>,
    /// Its type parameters (`struct Box[type T]`; Stage G3a), in order: a
    /// field's type may name them, and each value fills them in.
    pub type_params: Vec<DefId>,
    /// The bounds on its type parameters (`where K: key`), sorted by
    /// parameter (Stage G3b2).
    pub bounds: Vec<(DefId, BoundKind)>,
    /// Its fields, in declared order.
    pub fields: Vec<FieldLayout>,
    /// The declaration's span.
    pub span: Span,
}

/// One struct field.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldLayout {
    /// The field's name.
    pub name: String,
    /// Its type, in terms of the struct's own dimensions.
    pub ty: Ty,
}

/// An enum's variants, in declared order (Stage G2). A value is one variant,
/// with that variant's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumLayout {
    /// The enum's declaration.
    pub def: DefId,
    /// Its name.
    pub name: String,
    /// Its type parameters (`enum Option[type T]`; Stage G3a), in order.
    pub type_params: Vec<DefId>,
    /// The bounds on its type parameters, sorted by parameter (Stage G3b2).
    pub bounds: Vec<(DefId, BoundKind)>,
    /// True for the standard library's `Option` and `Result`, present only
    /// when the program uses them and printed first (decision 174).
    pub prelude: bool,
    /// Its variants, in declared order: a variant's index is its place here.
    pub variants: Vec<VariantLayout>,
    /// The declaration's span.
    pub span: Span,
}

/// One variant of an enum.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantLayout {
    /// The variant's declaration.
    pub def: DefId,
    /// Its name.
    pub name: String,
    /// Its fields, in declared order.
    pub fields: Vec<FieldLayout>,
}

/// One alternative of a `match` arm's pattern. Literals, ranges and
/// constants are folded to their values (decision 156).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArmPattern {
    /// Variant `variant` (its index in the layout) of enum `def`.
    Variant {
        /// The enum.
        def: DefId,
        /// The variant's index.
        variant: u32,
    },
    /// One integer (Stage G2b).
    Int(i128),
    /// The integers from `start` (included) to `end` (excluded); a bound
    /// left out is the matched value's type's own.
    Range {
        /// The first integer matched, if written.
        start: Option<i128>,
        /// The first integer after the range, if written.
        end: Option<i128>,
    },
    /// `true` or `false`.
    Bool(bool),
    /// A text.
    Str(String),
    /// `_`: anything.
    Wild,
}

/// One arm of a `match`: its pattern's alternatives, the fields it binds,
/// and its body.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    /// What the arm matches: one alternative, or several (`A | B`), any of
    /// which matching runs the arm.
    pub patterns: Vec<ArmPattern>,
    /// The fields the arm binds: each field's index in the variant, and the
    /// value defined at the start of `body` that holds it. In field order;
    /// only an arm whose one alternative is a variant binds any.
    pub binds: Vec<(u32, ValueId)>,
    /// Run when the pattern matches. It ends as an `if`'s region does.
    pub body: Region,
}

/// A layer's members and methods.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerLayout {
    /// The layer's declaration.
    pub def: DefId,
    /// Its name.
    pub name: String,
    /// Its dimension variables, in the order they first appear.
    pub dims: Vec<DefId>,
    /// Its params and buffers, in declared order. Methods are not values.
    pub members: Vec<MemberLayout>,
    /// Its methods, by name.
    pub methods: Vec<(String, FuncId)>,
    /// The declaration's span.
    pub span: Span,
}

impl LayerLayout {
    /// The index of the member named `name`.
    #[must_use]
    pub fn member_index(&self, name: &str) -> Option<usize> {
        self.members.iter().position(|m| m.name == name)
    }

    /// The method named `name`.
    #[must_use]
    pub fn method(&self, name: &str) -> Option<FuncId> {
        self.methods
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, f)| *f)
    }
}

/// Whether a layer member is trained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberRole {
    /// `param`: trained; its gradient is taken.
    Param,
    /// `buffer`: state that isn't trained; a gradient's buffers are zero.
    Buffer,
}

/// One layer member: a param or a buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberLayout {
    /// The member's name.
    pub name: String,
    /// Param or buffer.
    pub role: MemberRole,
    /// Its type, in terms of the layer's own dimensions.
    pub ty: Ty,
    /// The function that computes its initializer, if it has one. Its
    /// parameters are the layer's sizes the initializer reads.
    pub init: Option<FuncId>,
}

/// What a function was lowered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnKind {
    /// A top-level `fn`.
    Item(DefId),
    /// A layer's method.
    Method {
        /// The layer.
        layer: DefId,
        /// The method's declaration.
        def: DefId,
    },
    /// A layer member's initializer.
    Init {
        /// The layer.
        layer: DefId,
        /// The member's index in the layer's layout.
        member: u32,
    },
    /// A constant's value.
    GlobalInit(DefId),
}

/// One function parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// The parameter's name (`self` for a method's first).
    pub name: String,
    /// The value it binds in the body.
    pub value: ValueId,
    /// Its type; `unknown` when it has no annotation.
    pub ty: Ty,
    /// For an initializer's parameter: the layer size it carries.
    pub size_of: Option<DefId>,
}

/// A slot for a `let mut` variable.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    /// The variable's name.
    pub name: String,
    /// Its type.
    pub ty: Ty,
}

/// A function: parameters, a return type and a body.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// Its name: `report`, `Attention.forward`, `Mlp.init.W1`, `D.init`.
    pub name: String,
    /// What it was lowered from.
    pub kind: FnKind,
    /// Its parameters, in order. A method's first is `self`.
    pub params: Vec<Param>,
    /// The declared return type; `()` for none.
    pub ret: Ty,
    /// The dimension, rank and element-type variables its signature declares,
    /// bound afresh at each call from the arguments.
    pub vars: Vec<DefId>,
    /// True for one of the prelude's functions written in Efe (Stage G3b,
    /// decision 185): printed first, its positions in the prelude.
    pub prelude: bool,
    /// Its type parameters (`fn first[type T]`; Stage G3a). One function
    /// serves every type: values of a type variable are passed as they are,
    /// and a backend may specialize it per type later (decision 167).
    pub type_params: Vec<DefId>,
    /// The bounds on its element-type variables (`where E: float`, decision
    /// 255), then those on its type parameters, own and implied (`where T:
    /// eq`; decision 173), each in the brackets' order: a `check.call` holds
    /// the arguments of a call from untyped code to them (Stage G3b2).
    pub bounds: Vec<(DefId, BoundKind)>,
    /// Its `let mut` slots.
    pub slots: Vec<Slot>,
    /// Its body. It ends in `return` (or `unreachable`).
    pub body: Region,
    /// The type of every value, indexed by [`ValueId`].
    pub values: Vec<Ty>,
    /// True if the body contains a `grad`: a call records a tape (Stage 3c).
    pub tape: bool,
    /// The declaration's span.
    pub span: Span,
}

/// A list of ops, ending in a terminator.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Region {
    /// The ops, in order.
    pub ops: Vec<Op>,
}

/// One operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    /// The value it defines.
    pub result: ValueId,
    /// The type of that value.
    pub ty: Ty,
    /// The source it came from.
    pub span: Span,
    /// What it does.
    pub kind: OpKind,
}

/// A literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Const {
    /// An integer, negative after folding a `-`.
    Int(i128),
    /// A float, as written without `_` separators (`3e-4`, `-1000.0`), so the
    /// value can be read exactly in its own type.
    Float(String),
    /// `true` or `false`.
    Bool(bool),
    /// A string, escapes processed.
    Str(String),
    /// `()`: the value of a block without a tail, used as a value.
    Unit,
}

/// A prefix operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnOp {
    /// `-x`
    Neg,
    /// `!x`: logical not on a `bool`, bitwise not on an integer.
    Not,
}

/// An elementwise or matrix operator. `*` and `.*` are both `Mul`: the
/// checker made sure `*` has a scalar side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*` and `.*`
    Mul,
    /// `/` (integers truncate)
    Div,
    /// `%` (the remainder of truncating division)
    Rem,
    /// `**`
    Pow,
    /// `@`
    MatMul,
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
    /// `&&` on tensors: elementwise, both sides evaluated.
    And,
    /// `||` on tensors: elementwise, both sides evaluated.
    Or,
    /// `&`: bitwise and of two integers of one type.
    BitAnd,
    /// `|`: bitwise or of two integers of one type.
    BitOr,
    /// `^`: bitwise exclusive or of two integers of one type.
    BitXor,
    /// `<<`: shift left by a count of any integer type; bits pushed out are
    /// discarded (decision 117).
    Shl,
    /// `>>`: shift right, arithmetic on signed integers (decision 107).
    Shr,
}

impl BinOp {
    /// The op's name in the text form.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
            Self::Div => "div",
            Self::Rem => "rem",
            Self::Pow => "pow",
            Self::MatMul => "matmul",
            Self::Eq => "eq",
            Self::Ne => "ne",
            Self::Lt => "lt",
            Self::Gt => "gt",
            Self::Le => "le",
            Self::Ge => "ge",
            Self::And => "and",
            Self::Or => "or",
            Self::BitAnd => "bitand",
            Self::BitOr => "bitor",
            Self::BitXor => "bitxor",
            Self::Shl => "shl",
            Self::Shr => "shr",
        }
    }

    /// The source operator.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::Pow => "**",
            Self::MatMul => "@",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::And => "&&",
            Self::Or => "||",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::Shl => "<<",
            Self::Shr => ">>",
        }
    }
}

/// `&&` or `||`, for a short-circuit whose left side's rank isn't known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Logic {
    /// `&&`
    And,
    /// `||`
    Or,
}

/// A built-in function, from the standard library or typed by the checker's
/// rules. `print`, `norm` of a layer and conversions have ops of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // each variant is the built-in of the same name
pub enum Builtin {
    Abs,
    Exp,
    Log,
    Sqrt,
    Round,
    Floor,
    Ceil,
    Sin,
    Cos,
    Tanh,
    Relu,
    Gelu,
    Sigmoid,
    Softmax,
    Sum,
    Mean,
    Max,
    Min,
    Norm,
    Argmax,
    ZerosLike,
    OnesLike,
    Finite,
    CrossEntropy,
    Embed,
    Unembed,
    Len,
    Transpose,
    Reshape,
    Zeros,
    Ones,
    Normal,
    Uniform,
    Expand,
    Maximum,
    Minimum,
    Parameters,
    LoadIdx,
    LoadBytes,
    ReadText,
    ReadBytes,
    WriteText,
    WriteBytes,
    Randint,
    Sample,
    PrintText,
    Bytes,
    FromUtf8,
    FromUtf8Lossy,
    /// Every `parse_<type>` (decision 108); the type is the op's.
    Parse,
    /// The bits of a number, as the unsigned integer of its width (decision
    /// 285).
    ToBits,
    /// Every `<type>_from_bits` (decision 285); the type is the op's.
    FromBits,
    /// `+`, `-` and `*` on integers, modulo 2^width (decision 285).
    WrappingAdd,
    WrappingSub,
    WrappingMul,
    /// The list functions (Stage G3b, decisions 162, 165, 168, 184).
    Push,
    Pop,
    Insert,
    Remove,
    Last,
    Concat,
    Chars,
    /// A map's value as an `Option` (Stage G3c): `get %m, %k`.
    Get,
    /// True if a key is in a map.
    Has,
    /// A map's keys, as a list in insertion order.
    Keys,
    /// A map's values, as a list in the order of their keys.
    Values,
    /// A value of an interpolated string with its format spec (decisions
    /// 112, 123): `format %v, %spec`. Not callable by name.
    Format,
}

impl Builtin {
    /// Every built-in, in the order of the prelude, then the special ones.
    pub const ALL: [Self; 67] = [
        Self::Abs,
        Self::Exp,
        Self::Log,
        Self::Sqrt,
        Self::Round,
        Self::Floor,
        Self::Ceil,
        Self::Sin,
        Self::Cos,
        Self::Tanh,
        Self::Relu,
        Self::Gelu,
        Self::Sigmoid,
        Self::Softmax,
        Self::Sum,
        Self::Mean,
        Self::Max,
        Self::Min,
        Self::Norm,
        Self::Argmax,
        Self::ZerosLike,
        Self::OnesLike,
        Self::Finite,
        Self::CrossEntropy,
        Self::Embed,
        Self::Unembed,
        Self::Len,
        Self::Transpose,
        Self::Reshape,
        Self::Zeros,
        Self::Ones,
        Self::Normal,
        Self::Uniform,
        Self::Expand,
        Self::Maximum,
        Self::Minimum,
        Self::Parameters,
        Self::LoadIdx,
        Self::LoadBytes,
        Self::ReadText,
        Self::ReadBytes,
        Self::WriteText,
        Self::WriteBytes,
        Self::Randint,
        Self::Sample,
        Self::PrintText,
        Self::Bytes,
        Self::FromUtf8,
        Self::FromUtf8Lossy,
        Self::Parse,
        Self::ToBits,
        Self::FromBits,
        Self::WrappingAdd,
        Self::WrappingSub,
        Self::WrappingMul,
        Self::Push,
        Self::Pop,
        Self::Insert,
        Self::Remove,
        Self::Last,
        Self::Concat,
        Self::Chars,
        Self::Get,
        Self::Has,
        Self::Keys,
        Self::Values,
        Self::Format,
    ];

    /// The built-in's name, as called.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Abs => "abs",
            Self::Exp => "exp",
            Self::Log => "log",
            Self::Sqrt => "sqrt",
            Self::Round => "round",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tanh => "tanh",
            Self::Relu => "relu",
            Self::Gelu => "gelu",
            Self::Sigmoid => "sigmoid",
            Self::Softmax => "softmax",
            Self::Sum => "sum",
            Self::Mean => "mean",
            Self::Max => "max",
            Self::Min => "min",
            Self::Norm => "norm",
            Self::Argmax => "argmax",
            Self::ZerosLike => "zeros_like",
            Self::OnesLike => "ones_like",
            Self::Finite => "finite",
            Self::CrossEntropy => "cross_entropy",
            Self::Embed => "embed",
            Self::Unembed => "unembed",
            Self::Len => "len",
            Self::Transpose => "transpose",
            Self::Reshape => "reshape",
            Self::Zeros => "zeros",
            Self::Ones => "ones",
            Self::Normal => "normal",
            Self::Uniform => "uniform",
            Self::Expand => "expand",
            Self::Maximum => "maximum",
            Self::Minimum => "minimum",
            Self::Parameters => "parameters",
            Self::LoadIdx => "load_idx",
            Self::LoadBytes => "load_bytes",
            Self::ReadText => "read_text",
            Self::ReadBytes => "read_bytes",
            Self::WriteText => "write_text",
            Self::WriteBytes => "write_bytes",
            Self::Randint => "randint",
            Self::Sample => "sample",
            Self::PrintText => "print_text",
            Self::Bytes => "bytes",
            Self::FromUtf8 => "from_utf8",
            Self::FromUtf8Lossy => "from_utf8_lossy",
            Self::Parse => "parse",
            Self::ToBits => "to_bits",
            Self::FromBits => "from_bits",
            Self::WrappingAdd => "wrapping_add",
            Self::WrappingSub => "wrapping_sub",
            Self::WrappingMul => "wrapping_mul",
            Self::Push => "push",
            Self::Pop => "pop",
            Self::Insert => "insert",
            Self::Remove => "remove",
            Self::Last => "last",
            Self::Concat => "concat",
            Self::Chars => "chars",
            Self::Get => "get",
            Self::Has => "has",
            Self::Keys => "keys",
            Self::Values => "values",
            Self::Format => "format",
        }
    }

    /// The built-in called `name`. Every `parse_<type>` is [`Self::Parse`],
    /// and every `<type>_from_bits` of the prelude is [`Self::FromBits`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let parse = name
            .strip_prefix("parse_")
            .is_some_and(|t| t == "bool" || efe_parser::Dtype::from_suffix(t).is_some());
        if parse {
            return Some(Self::Parse);
        }
        // Not `i4`, which has no unsigned type of its width, nor the unsigned
        // types, which are their own bits.
        let from_bits = name
            .strip_suffix("_from_bits")
            .and_then(efe_parser::Dtype::from_suffix)
            .is_some_and(|d| efe_check::bits::bits_type(d).is_some_and(|u| u != d));
        if from_bits {
            return Some(Self::FromBits);
        }
        Self::ALL.into_iter().find(|b| b.name() == name)
    }
}

/// What an op does with the items of a list, a map or a generic enum. The
/// specification's "Items" section has the ops of the first two kinds, and
/// the inventory test compares it with [`OpKind::items`] and
/// [`Builtin::items`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Items {
    /// It gives an item, which is matched with its printed type (decision
    /// 272).
    Read,
    /// It takes a container as a whole, and gives no item of it: another
    /// container that carries the type on, or something without sizes.
    Whole,
    /// It takes no container, or hands one on as it is.
    None,
}

impl Builtin {
    /// What the built-in does with a container's items. No arm for the rest:
    /// a new built-in has to say.
    #[must_use]
    pub const fn items(self) -> Items {
        match self {
            Self::Last => Items::Read,
            Self::Len
            | Self::Push
            | Self::Pop
            | Self::Insert
            | Self::Remove
            | Self::Concat
            | Self::Get
            | Self::Has
            | Self::Keys
            | Self::Values
            | Self::Format => Items::Whole,
            Self::Abs
            | Self::Exp
            | Self::Log
            | Self::Sqrt
            | Self::Round
            | Self::Floor
            | Self::Ceil
            | Self::Sin
            | Self::Cos
            | Self::Tanh
            | Self::Relu
            | Self::Gelu
            | Self::Sigmoid
            | Self::Softmax
            | Self::Sum
            | Self::Mean
            | Self::Max
            | Self::Min
            | Self::Norm
            | Self::Argmax
            | Self::ZerosLike
            | Self::OnesLike
            | Self::Finite
            | Self::CrossEntropy
            | Self::Embed
            | Self::Unembed
            | Self::Transpose
            | Self::Reshape
            | Self::Zeros
            | Self::Ones
            | Self::Normal
            | Self::Uniform
            | Self::Expand
            | Self::Maximum
            | Self::Minimum
            | Self::Parameters
            | Self::LoadIdx
            | Self::LoadBytes
            | Self::ReadText
            | Self::ReadBytes
            | Self::WriteText
            | Self::WriteBytes
            | Self::Randint
            | Self::Sample
            | Self::PrintText
            | Self::Bytes
            | Self::FromUtf8
            | Self::FromUtf8Lossy
            | Self::Parse
            | Self::ToBits
            | Self::FromBits
            | Self::WrappingAdd
            | Self::WrappingSub
            | Self::WrappingMul
            | Self::Chars => Items::None,
        }
    }
}

/// A named option of a built-in call: `axis:`, `mean:`, `std:`, `low:`,
/// `high:`, `temperature:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinOpt {
    /// `axis:` on `len`, the reductions, `argmax` and `softmax`.
    Axis,
    /// `mean:` on `normal`.
    Mean,
    /// `std:` on `normal`.
    Std,
    /// `low:` on `uniform`.
    Low,
    /// `high:` on `uniform`.
    High,
    /// `temperature:` on `sample`.
    Temperature,
}

impl BuiltinOpt {
    /// The option's label.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Axis => "axis",
            Self::Mean => "mean",
            Self::Std => "std",
            Self::Low => "low",
            Self::High => "high",
            Self::Temperature => "temperature",
        }
    }

    /// The option labelled `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Axis,
            Self::Mean,
            Self::Std,
            Self::Low,
            Self::High,
            Self::Temperature,
        ]
        .into_iter()
        .find(|o| o.name() == name)
    }
}

/// Why a `check` op checks a value against its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckReason {
    /// A `let` annotation more precise than the value's static type.
    Annotation,
    /// The right side of a short-circuiting `&&`/`||` must be a scalar
    /// `bool` when its rank isn't known statically (decision 74).
    ScalarLogic,
    /// What `load_idx` read, against the `let` annotation it initializes
    /// (decision 58).
    Loaded,
    /// What `load_bytes` read, against the `let` annotation it initializes
    /// (decision 90).
    LoadedBytes,
    /// The value a body without `->` ends with, when its type isn't known
    /// statically: it must be `()` (decision 126).
    DroppedTail,
    /// The value `return` is given in a function without `->`, when its
    /// type isn't known statically: it must be `()` (decision 126).
    DroppedReturn,
    /// A field's value whose type isn't fully known statically, against the
    /// field's type, where it carries a list's element type or a generic
    /// type's arguments (Stage G3b2, decision 192).
    Field,
    /// A returned value whose type isn't fully known statically, against
    /// the declared return type, as for a field (decision 192).
    Return,
    /// A value that enters a list, a map or a generic enum and whose type
    /// isn't fully known statically, against the item type the container's
    /// static type gives (decision 265). The items of a literal too. The op
    /// that takes the value says whether it is a map's key or its value.
    Item,
}

impl CheckReason {
    /// Every reason, in declaration order.
    pub const ALL: [Self; 9] = [
        Self::Annotation,
        Self::ScalarLogic,
        Self::Loaded,
        Self::LoadedBytes,
        Self::DroppedTail,
        Self::DroppedReturn,
        Self::Field,
        Self::Return,
        Self::Item,
    ];

    /// The reason's name in the text form: `check %3, loaded_bytes`. A
    /// backend reading the text picks the runtime message by it (decision
    /// 111).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Annotation => "annotation",
            Self::ScalarLogic => "scalar_logic",
            Self::Loaded => "loaded",
            Self::LoadedBytes => "loaded_bytes",
            Self::DroppedTail => "dropped_tail",
            Self::DroppedReturn => "dropped_return",
            Self::Field => "field",
            Self::Return => "return",
            Self::Item => "item",
        }
    }

    /// The reason a text name stands for, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == name)
    }
}

/// What an op does. Operands are [`ValueId`]s of the same function.
#[derive(Debug, Clone, PartialEq)]
pub enum OpKind {
    // ----- Values -----
    /// A literal, of the op's type.
    Const(Const),
    /// A top-level constant's value, converted to the op's type when the
    /// constant is untyped.
    GlobalGet(GlobalId),
    /// The size of dimension `axis` of `value` (negative counts from the
    /// end), as the op's type: a size read as a number.
    Dim {
        /// The tensor.
        value: ValueId,
        /// The dimension.
        axis: i64,
    },
    /// A layer size that no member given to a construction binds, read by an
    /// initializer: raises a runtime error naming it.
    DimUnbound {
        /// The size's name.
        name: String,
        /// The layer's name.
        layer: String,
    },
    /// `-x` or `!x`.
    Unary(UnOp, ValueId),
    /// `a op b`, elementwise with trailing-dims broadcasting, or `@`.
    Binary(BinOp, ValueId, ValueId),
    /// Converts to the op's element type, keeping the shape: `f32(x)`.
    Convert(ValueId),
    /// A use of an adaptive local (`let mask = 0x3F;`, decision 128): its
    /// weak value, computed as an `i64` or `f64` where the `let` is, takes
    /// the op's element type as a weak value does, the conversion a
    /// `global.get` of an untyped constant performs. An integer the type
    /// can't hold, or a float too large for it, is a runtime error.
    Adapt(ValueId),
    /// `[a, b, …]`: the items stacked along a new first dimension.
    Array(Vec<ValueId>),
    /// `[a, b, …]` as a list (Stage G3b, decision 160): `list.new %a, %b`,
    /// its items in order; `list.new` alone is `[]`.
    ListNew(Vec<ValueId>),
    /// `[k: v, …]` as a map (Stage G3c, decision 200): `map.new %k: %v, …`,
    /// its keys and values alternating in order; `map.new` alone is `[:]`.
    MapNew(Vec<ValueId>),
    /// `a..b`, `a..`, `..b` or `..`: for a loop or a slice.
    Range {
        /// The start, if written.
        start: Option<ValueId>,
        /// The end (exclusive), if written.
        end: Option<ValueId>,
    },
    /// `x[i, a..b, …]`: an integer index drops a dimension, a range slices it.
    Index {
        /// The tensor.
        base: ValueId,
        /// One integer or range per leading dimension.
        indices: Vec<ValueId>,
    },
    /// `x` with the elements at `indices` replaced by `value`: the value
    /// form of `x[i] = v` (tensors are values).
    IndexSet {
        /// The tensor.
        base: ValueId,
        /// One integer or range per leading dimension.
        indices: Vec<ValueId>,
        /// The new elements.
        value: ValueId,
    },
    /// A struct field or a layer member. `index` is its place in the layout;
    /// `None` when the base's type isn't known statically, and the name is
    /// looked up when the program runs (where `T` on a tensor transposes).
    Field {
        /// The struct or layer.
        base: ValueId,
        /// The field's name.
        name: String,
        /// Its index in the layout, if known.
        index: Option<u32>,
    },
    /// The struct or layer `base` with one field replaced: the value form of
    /// `s.f = v`.
    FieldSet {
        /// The struct or layer.
        base: ValueId,
        /// The field's name.
        name: String,
        /// Its index in the layout, if known.
        index: Option<u32>,
        /// The new value.
        value: ValueId,
    },
    /// A struct value, its fields in declared order.
    StructNew {
        /// The struct.
        def: DefId,
        /// One value per field.
        fields: Vec<ValueId>,
    },
    /// An enum value (Stage G2): variant `variant` of enum `def`, with one
    /// value per field of that variant, in declared order.
    EnumNew {
        /// The enum.
        def: DefId,
        /// The variant's index in the enum's layout.
        variant: u32,
        /// One value per field.
        fields: Vec<ValueId>,
    },
    /// A layer value, its params and buffers in declared order.
    LayerNew {
        /// The layer.
        def: DefId,
        /// One value per member.
        members: Vec<ValueId>,
    },
    /// A call of a function of the module, arguments in parameter order.
    Call {
        /// The callee.
        func: FuncId,
        /// One value per parameter.
        args: Vec<ValueId>,
    },
    /// A method call on a value whose type isn't known statically: the
    /// method is found by name, and the arguments paired by position and
    /// label, when the program runs.
    CallMethod {
        /// The receiver: `self` of the call.
        base: ValueId,
        /// The method's name.
        name: String,
        /// The arguments as written, after `self`: an optional label each.
        args: Vec<(Option<String>, ValueId)>,
    },
    /// A built-in call: arguments in parameter order, then named options.
    Builtin {
        /// The built-in.
        func: Builtin,
        /// The arguments.
        args: Vec<ValueId>,
        /// `axis:`, `std:` and the like.
        options: Vec<(BuiltinOpt, ValueId)>,
    },
    /// `print(…)`: each argument, with its label if it had one.
    Print(Vec<(Option<String>, ValueId)>),
    /// `grad(loss, wrt: x)`: the gradient of a scalar loss with respect to a
    /// tensor or a layer.
    Grad {
        /// The loss.
        loss: ValueId,
        /// What it is differentiated with respect to.
        wrt: ValueId,
    },
    /// `value`, checked against the op's type when the program runs.
    Check {
        /// The value.
        value: ValueId,
        /// Why.
        reason: CheckReason,
    },
    /// The arguments of a call to `func`, checked against its parameter
    /// types before it (Stage G3b2, decisions 192 and 195): emitted only
    /// where an argument's type isn't fully known statically and its
    /// parameter's carries a list's element type, a generic type's
    /// arguments or a type variable. One binding of the callee's type
    /// variables serves every argument, and their bounds hold. Yields `()`.
    CheckCall {
        /// The callee.
        func: FuncId,
        /// Every argument, in parameter order.
        args: Vec<ValueId>,
    },
    /// Reads a slot.
    LocalGet(SlotId),
    /// Writes a slot.
    LocalSet(SlotId, ValueId),

    // ----- Ops with regions -----
    /// `if cond { … } else { … }`. With a value, both regions yield one (or
    /// leave the function); with type `()`, they yield nothing.
    If {
        /// A scalar `bool`.
        cond: ValueId,
        /// Run when `cond` holds.
        then_region: Region,
        /// Run otherwise.
        else_region: Region,
    },
    /// `match value { … }` (Stage G2): the first arm whose pattern matches
    /// `value` runs, with its binds defined; it ends as an `if`'s region
    /// does. The arms cover every variant of their enum or include `_`; a
    /// value of another type, possible only when `value`'s type isn't known
    /// statically, is a runtime error.
    Match {
        /// The value matched.
        value: ValueId,
        /// The arms, in source order.
        arms: Vec<MatchArm>,
    },
    /// `for var in range { body }`.
    For {
        /// The range: its start and end must be set.
        range: ValueId,
        /// The loop variable, defined at the start of the body.
        var: ValueId,
        /// The body; it yields nothing.
        body: Region,
    },
    /// `while cond { body }`: `cond` ends in `condition`.
    While {
        /// Computes the condition.
        cond: Region,
        /// The body; it yields nothing.
        body: Region,
    },
    /// `a && b` or `a || b` where `a`'s rank isn't known statically: a scalar
    /// `a` short-circuits (and `rhs` must then yield a scalar `bool`); a
    /// tensor `a` runs `rhs` and combines elementwise.
    LogicThen {
        /// `&&` or `||`.
        op: Logic,
        /// The left side.
        lhs: ValueId,
        /// Computes the right side; it yields it.
        rhs: Region,
    },

    // ----- Terminators -----
    /// Ends an `if` or short-circuit region with its value, or a loop body
    /// with none.
    Yield(Option<ValueId>),
    /// Leaves the function, from any region.
    Return(Option<ValueId>),
    /// Ends a `while` condition: loop while it holds.
    Condition(ValueId),
    /// Ends a region whose end can't be reached (every branch before it
    /// returned).
    Unreachable,
}

impl OpKind {
    /// What the op does with the items of a container it takes. No arm for the
    /// rest: a new op has to say.
    #[must_use]
    pub const fn items(&self) -> Items {
        match self {
            // `index` of a range is a list as a whole; the type tells.
            Self::Index { .. }
            | Self::For { .. }
            | Self::Match { .. }
            | Self::Call { .. }
            | Self::CallMethod { .. } => Items::Read,
            Self::Binary(BinOp::Eq | BinOp::Ne, ..)
            | Self::ListNew(_)
            | Self::MapNew(_)
            | Self::EnumNew { .. }
            | Self::IndexSet { .. }
            | Self::Print(_) => Items::Whole,
            Self::Builtin { func, .. } => func.items(),
            Self::Const(_)
            | Self::GlobalGet(_)
            | Self::Dim { .. }
            | Self::DimUnbound { .. }
            | Self::Unary(..)
            | Self::Binary(..)
            | Self::Convert(_)
            | Self::Adapt(_)
            | Self::Array(_)
            | Self::Range { .. }
            | Self::Field { .. }
            | Self::FieldSet { .. }
            | Self::StructNew { .. }
            | Self::LayerNew { .. }
            | Self::Grad { .. }
            | Self::Check { .. }
            | Self::CheckCall { .. }
            | Self::LocalGet(_)
            | Self::LocalSet(..)
            | Self::If { .. }
            | Self::While { .. }
            | Self::LogicThen { .. }
            | Self::Yield(_)
            | Self::Return(_)
            | Self::Condition(_)
            | Self::Unreachable => Items::None,
        }
    }

    /// True for the four terminators.
    #[must_use]
    pub const fn is_terminator(&self) -> bool {
        matches!(
            self,
            Self::Yield(_) | Self::Return(_) | Self::Condition(_) | Self::Unreachable
        )
    }

    /// The op's name in the text form.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Const(_) => "const",
            Self::GlobalGet(_) => "global.get",
            Self::Dim { .. } => "dim",
            Self::DimUnbound { .. } => "dim.unbound",
            Self::Unary(UnOp::Neg, _) => "neg",
            Self::Unary(UnOp::Not, _) => "not",
            Self::Binary(op, ..) => op.name(),
            Self::Convert(_) => "convert",
            Self::Adapt(_) => "adapt",
            Self::Array(_) => "array",
            Self::ListNew(_) => "list.new",
            Self::MapNew(_) => "map.new",
            Self::Range { .. } => "range",
            Self::Index { .. } => "index",
            Self::IndexSet { .. } => "index_set",
            Self::Field { .. } => "field",
            Self::FieldSet { .. } => "field_set",
            Self::StructNew { .. } => "struct.new",
            Self::EnumNew { .. } => "enum.new",
            Self::LayerNew { .. } => "layer.new",
            Self::Call { .. } => "call",
            Self::CallMethod { .. } => "call.method",
            Self::Builtin { func, .. } => func.name(),
            Self::Print(_) => "print",
            Self::Grad { .. } => "grad",
            Self::Check { .. } => "check",
            Self::CheckCall { .. } => "check.call",
            Self::LocalGet(_) => "local.get",
            Self::LocalSet(..) => "local.set",
            Self::If { .. } => "if",
            Self::Match { .. } => "match",
            Self::For { .. } => "for",
            Self::While { .. } => "while",
            Self::LogicThen { op: Logic::And, .. } => "and_then",
            Self::LogicThen { op: Logic::Or, .. } => "or_else",
            Self::Yield(_) => "yield",
            Self::Return(_) => "return",
            Self::Condition(_) => "condition",
            Self::Unreachable => "unreachable",
        }
    }

    /// The values this op reads directly (not those its regions read).
    #[must_use]
    pub fn operands(&self) -> Vec<ValueId> {
        match self {
            Self::Const(_)
            | Self::GlobalGet(_)
            | Self::DimUnbound { .. }
            | Self::LocalGet(_)
            | Self::While { .. }
            | Self::Unreachable => Vec::new(),
            Self::Dim { value, .. }
            | Self::Unary(_, value)
            | Self::Convert(value)
            | Self::Adapt(value)
            | Self::Check { value, .. }
            | Self::LocalSet(_, value)
            | Self::Condition(value) => vec![*value],
            Self::Binary(_, a, b) => vec![*a, *b],
            Self::Array(items) | Self::ListNew(items) | Self::MapNew(items) => items.clone(),
            Self::Range { start, end } => start.iter().chain(end.iter()).copied().collect(),
            Self::Index { base, indices } => {
                let mut v = vec![*base];
                v.extend(indices);
                v
            }
            Self::IndexSet {
                base,
                indices,
                value,
            } => {
                let mut v = vec![*base];
                v.extend(indices);
                v.push(*value);
                v
            }
            Self::Field { base, .. } => vec![*base],
            Self::FieldSet { base, value, .. } => vec![*base, *value],
            Self::StructNew { fields: items, .. }
            | Self::EnumNew { fields: items, .. }
            | Self::LayerNew { members: items, .. }
            | Self::Call { args: items, .. }
            | Self::CheckCall { args: items, .. } => items.clone(),
            Self::CallMethod { base, args, .. } => {
                let mut v = vec![*base];
                v.extend(args.iter().map(|(_, a)| *a));
                v
            }
            Self::Builtin { args, options, .. } => {
                let mut v = args.clone();
                v.extend(options.iter().map(|(_, a)| *a));
                v
            }
            Self::Print(args) => args.iter().map(|(_, a)| *a).collect(),
            Self::Grad { loss, wrt } => vec![*loss, *wrt],
            Self::If { cond, .. } => vec![*cond],
            Self::Match { value, .. } => vec![*value],
            Self::For { range, .. } => vec![*range],
            Self::LogicThen { lhs, .. } => vec![*lhs],
            Self::Yield(v) | Self::Return(v) => v.iter().copied().collect(),
        }
    }

    /// The regions this op holds, in order.
    #[must_use]
    pub fn regions(&self) -> Vec<&Region> {
        match self {
            Self::If {
                then_region,
                else_region,
                ..
            } => vec![then_region, else_region],
            Self::Match { arms, .. } => arms.iter().map(|a| &a.body).collect(),
            Self::For { body, .. } => vec![body],
            Self::While { cond, body } => vec![cond, body],
            Self::LogicThen { rhs, .. } => vec![rhs],
            _ => Vec::new(),
        }
    }
}

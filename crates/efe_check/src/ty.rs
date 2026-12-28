//! Types.
//!
//! - **Tensors** carry an element type ([`Dt`]) and a [`Shape`]. A scalar is a
//!   tensor of rank 0: `f32` is `tensor[f32]` with no dimensions.
//! - **Structs** carry their dimensions; **layers** are named.
//! - [`Ty::Unknown`] is gradual: it matches anything, and anything built from
//!   it is unknown too. Untyped parameters and the built-ins' results (until
//!   the library gives them signatures) are unknown.
//! - [`Ty::Error`] marks a value whose error was already reported. It also
//!   matches anything, so one mistake gives one error.

use efe_parser::ElemType;
use efe_resolve::DefId;

use crate::dim::{Atom, Dim, Poly};

/// An element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dt {
    /// A concrete element type: `f16`, `i64`, `bool`.
    Known(ElemType),
    /// A dtype variable of the function being checked (`E`): one fixed,
    /// unknown element type.
    Param(DefId),
    /// An inference variable: a literal's type, or a callee's dtype variable at
    /// one call. Solved by unification; see `infer.rs`.
    Var(u32),
    /// Any element type (`_`, or nothing known).
    Unknown,
    /// A weak value's element type (C4): no context determined it, so it is
    /// computed as an `i64` or `f64` and takes the type it meets when the
    /// program runs. Only lowering makes it, from the checker's weak values;
    /// written `{integer}` or `{float}`, as messages write them (decision
    /// 136).
    Weak(WeakKind),
}

/// The kind of a weak value: what it may become.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeakKind {
    /// An integer, which may become any number type.
    Int,
    /// A float, which may become any float type.
    Float,
}

/// What stands for any number of dimensions in a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rest {
    /// A rank variable of the function being checked (`..S`).
    Param(DefId),
    /// A callee's rank variable at one call, numbered per call.
    Fresh(u32),
    /// Any number of dimensions (`..`, or the rank is not known).
    Unknown,
}

/// A tensor's shape: known dimensions, possibly around one rest.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Shape {
    /// The dimensions before the rest, or all of them when there is no rest.
    pub prefix: Vec<Dim>,
    /// Any number of dimensions in the middle.
    pub rest: Option<Rest>,
    /// The dimensions after the rest.
    pub suffix: Vec<Dim>,
}

impl Shape {
    /// A shape of known rank.
    #[must_use]
    pub fn known(dims: Vec<Dim>) -> Self {
        Self {
            prefix: dims,
            rest: None,
            suffix: Vec::new(),
        }
    }

    /// A shape whose rank is not known.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            prefix: Vec::new(),
            rest: Some(Rest::Unknown),
            suffix: Vec::new(),
        }
    }

    /// The dimensions, if the rank is known.
    #[must_use]
    pub fn dims(&self) -> Option<&[Dim]> {
        match self.rest {
            None => Some(&self.prefix),
            Some(_) => None,
        }
    }

    /// True for rank 0: a scalar.
    #[must_use]
    pub fn is_scalar(&self) -> bool {
        self.rest.is_none() && self.prefix.is_empty()
    }

    /// The dimensions known at the end of the shape: all of them without a
    /// rest, the suffix with one.
    #[must_use]
    pub fn known_tail(&self) -> &[Dim] {
        match self.rest {
            None => &self.prefix,
            Some(_) => &self.suffix,
        }
    }
}

/// A tensor's type. A scalar is a tensor of rank 0.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TensorTy {
    /// The element type.
    pub dtype: Dt,
    /// The shape.
    pub shape: Shape,
    /// For a rank-0 integer, its value as a size when it is known: a literal,
    /// a dimension read as a value, a constant, or `+ - *` over those. Slices
    /// compute their sizes from it (`x[1..]` on `T` gives `T - 1`).
    pub value: Option<Poly>,
}

/// A type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    /// A tensor or a scalar. Boxed, so a Ty is small: the checker keeps
    /// types in the frames of its recursive functions.
    Tensor(Box<TensorTy>),
    /// A struct, with its dimensions in declared order (unknown when a plain
    /// `Batch` does not name them), then its type arguments (Stage G3a).
    Struct {
        /// The struct.
        def: DefId,
        /// Its dimensions.
        dims: Vec<Dim>,
        /// Its type arguments, one per type parameter.
        args: Vec<Ty>,
    },
    /// A layer. `own` is true for `self` inside the layer's own methods, where
    /// the layer's dimension variables are fixed sizes; from outside they are
    /// unknown.
    Layer {
        /// The layer.
        def: DefId,
        /// True for `self` in the layer's methods.
        own: bool,
    },
    /// An enum's value (Stage G2): one of its variants, with its fields.
    Enum {
        /// The enum.
        def: DefId,
        /// Its type arguments, one per type parameter (Stage G3a).
        args: Vec<Ty>,
    },
    /// A type variable, `T` of `[type T]`, inside the generic code that
    /// declares it (Stage G3a): opaque, unless a bound allows more.
    Param(DefId),
    /// A type argument nothing has fixed yet (Stage G3a, decision 171): the
    /// `T` of `Option.None`, filled in by the typed position the value
    /// meets. One left open when its function is checked is an error.
    Hole(u32),
    /// A list, `list[T]` (Stage G3b, decision 160): its one type argument,
    /// the element type, in `args` as an enum's or a struct's are, so every
    /// walk over type arguments covers it.
    List {
        /// The element type, alone.
        args: Vec<Ty>,
    },
    /// A map, `map[K, V]` (Stage G3c, decision 200): the key type and the
    /// value type, in `args` as a list's element type is.
    Map {
        /// The key type, then the value type.
        args: Vec<Ty>,
    },
    /// A string literal.
    Str,
    /// The value of a statement, or of a function without `->`.
    Unit,
    /// An integer range, `a..b`: what a `for` loop runs over.
    Range,
    /// The type of a branch that does not finish (it ends in `return`): it fits
    /// any type.
    Never,
    /// Not known: matches anything (gradual).
    Unknown,
    /// Already reported: matches anything, and is never reported again.
    Error,
}

impl Ty {
    /// A tensor type.
    #[must_use]
    pub fn tensor(dtype: Dt, shape: Shape) -> Self {
        Self::from_tensor(TensorTy {
            dtype,
            shape,
            value: None,
        })
    }

    /// A tensor type from its parts.
    #[must_use]
    pub fn from_tensor(t: TensorTy) -> Self {
        Self::Tensor(Box::new(t))
    }

    /// A scalar of `dtype`.
    #[must_use]
    pub fn scalar(dtype: Dt) -> Self {
        Self::tensor(dtype, Shape::known(Vec::new()))
    }

    /// True for the two types that match anything.
    #[must_use]
    pub fn is_gradual(&self) -> bool {
        matches!(self, Self::Unknown | Self::Error)
    }

    /// `list[elem]`.
    #[must_use]
    pub fn list(elem: Ty) -> Self {
        Self::List { args: vec![elem] }
    }

    /// `map[key, value]`.
    #[must_use]
    pub fn map(key: Ty, value: Ty) -> Self {
        Self::Map {
            args: vec![key, value],
        }
    }

    /// A map's key and value types: unknown where not written, `None` for
    /// anything else.
    #[must_use]
    pub fn map_args(&self) -> Option<(&Ty, &Ty)> {
        match self {
            Self::Map { args } => Some((
                args.first().unwrap_or(&Self::Unknown),
                args.get(1).unwrap_or(&Self::Unknown),
            )),
            _ => None,
        }
    }

    /// A list's element type: unknown for a list whose element type isn't
    /// written, `None` for anything else.
    #[must_use]
    pub fn list_elem(&self) -> Option<&Ty> {
        match self {
            Self::List { args } => Some(args.first().unwrap_or(&Self::Unknown)),
            _ => None,
        }
    }

    /// The type arguments of an enum, a struct or a list (a list's element
    /// type); none for anything else.
    #[must_use]
    pub fn type_args(&self) -> &[Ty] {
        match self {
            Self::Enum { args, .. }
            | Self::Struct { args, .. }
            | Self::List { args }
            | Self::Map { args } => args,
            _ => &[],
        }
    }

    /// `self` with `f` applied to each type argument of an enum, a struct or
    /// a list; anything else as it is.
    #[must_use]
    pub fn map_type_args(&self, mut f: impl FnMut(&Ty) -> Ty) -> Self {
        match self {
            Self::Enum { def, args } => Self::Enum {
                def: *def,
                args: args.iter().map(&mut f).collect(),
            },
            Self::Struct { def, dims, args } => Self::Struct {
                def: *def,
                dims: dims.clone(),
                args: args.iter().map(&mut f).collect(),
            },
            Self::List { args } => Self::List {
                args: args.iter().map(&mut f).collect(),
            },
            Self::Map { args } => Self::Map {
                args: args.iter().map(&mut f).collect(),
            },
            other => other.clone(),
        }
    }
}

/// How to name things when writing a type.
pub trait Names {
    /// The name declared by `def`.
    fn def_name(&self, def: DefId) -> String;
    /// The text of an inference variable that is still open: `{integer}`,
    /// `{float}`, or `_`.
    fn var_text(&self, var: u32) -> String;
    /// The text of layer `def`'s type; `own` is true for `self` inside the
    /// layer's own methods. Diagnostics write the layer's name either way;
    /// the IR printer marks the own view (decision 248).
    fn layer_name(&self, def: DefId, own: bool) -> String {
        let _ = own;
        self.def_name(def)
    }
    /// The text of a type argument that may be anything. Diagnostics write
    /// `_`, as an annotation does; the IR printer, `unknown`, since `_` is a
    /// scalar of unknown element type there (decision 249).
    fn any_argument(&self) -> &'static str {
        "_"
    }
}

/// Writes `ty` the way a user would: `tensor[bf16; B, _, 4 * D]`, `f32` for a
/// scalar, `Config`, `Batch[B, T]`.
pub fn write_ty(out: &mut String, ty: &Ty, names: &impl Names) {
    match ty {
        Ty::Tensor(t) => write_tensor(out, t, names),
        Ty::Struct { def, dims, args } => {
            out.push_str(&names.def_name(*def));
            let dims_known = dims.iter().any(|d| *d != Dim::Unknown);
            let args_known = args.iter().any(|a| !matches!(a, Ty::Unknown));
            if dims_known || args_known {
                out.push('[');
                write_dims(out, dims, names);
                for (i, a) in args.iter().enumerate() {
                    if i > 0 || !dims.is_empty() {
                        out.push_str(", ");
                    }
                    write_arg(out, a, names);
                }
                out.push(']');
            }
        }
        Ty::Enum { def, args } => {
            out.push_str(&names.def_name(*def));
            if args.iter().any(|a| !matches!(a, Ty::Unknown)) {
                out.push('[');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_arg(out, a, names);
                }
                out.push(']');
            }
        }
        Ty::List { args } => {
            out.push_str("list[");
            write_arg(out, args.first().unwrap_or(&Ty::Unknown), names);
            out.push(']');
        }
        Ty::Map { args } => {
            out.push_str("map[");
            write_arg(out, args.first().unwrap_or(&Ty::Unknown), names);
            out.push_str(", ");
            write_arg(out, args.get(1).unwrap_or(&Ty::Unknown), names);
            out.push(']');
        }
        Ty::Param(def) => out.push_str(&names.def_name(*def)),
        // Not `_`, which a program can write (decision 347).
        Ty::Hole(_) => out.push('…'),
        Ty::Layer { def, own } => out.push_str(&names.layer_name(*def, *own)),
        Ty::Str => out.push_str("str"),
        Ty::Unit => out.push_str("()"),
        Ty::Range => out.push_str("range"),
        Ty::Never => out.push_str("never"),
        Ty::Unknown => out.push_str("unknown"),
        Ty::Error => out.push_str("{error}"),
    }
}

/// A type argument: `_` for an unknown one.
fn write_arg(out: &mut String, a: &Ty, names: &impl Names) {
    match a {
        Ty::Unknown => out.push_str(names.any_argument()),
        other => write_ty(out, other, names),
    }
}

/// The text of `ty`.
pub fn ty_text(ty: &Ty, names: &impl Names) -> String {
    let mut out = String::new();
    write_ty(&mut out, ty, names);
    out
}

fn write_tensor(out: &mut String, t: &TensorTy, names: &impl Names) {
    if t.shape.is_scalar() {
        write_dt(out, t.dtype, names);
        return;
    }
    out.push_str("tensor[");
    write_dt(out, t.dtype, names);
    if t.shape.rest == Some(Rest::Unknown) && t.shape.prefix.is_empty() && t.shape.suffix.is_empty()
    {
        out.push(']');
        return;
    }
    out.push_str("; ");
    write_shape_dims(out, &t.shape, names);
    out.push(']');
}

/// Writes an element type.
pub fn write_dt(out: &mut String, dt: Dt, names: &impl Names) {
    match dt {
        Dt::Known(e) => out.push_str(e.as_str()),
        Dt::Param(def) => out.push_str(&names.def_name(def)),
        Dt::Var(v) => out.push_str(&names.var_text(v)),
        Dt::Unknown => out.push('_'),
        Dt::Weak(WeakKind::Int) => out.push_str("{integer}"),
        Dt::Weak(WeakKind::Float) => out.push_str("{float}"),
    }
}

/// Writes a shape's dimensions, comma-separated, as in a label: `B, _, D`,
/// `..S, V`.
pub fn write_shape_dims(out: &mut String, shape: &Shape, names: &impl Names) {
    let mut first = true;
    let mut sep = |out: &mut String| {
        if !first {
            out.push_str(", ");
        }
        first = false;
    };
    for d in &shape.prefix {
        sep(out);
        write_dim(out, d, names);
    }
    if let Some(rest) = shape.rest {
        sep(out);
        out.push_str("..");
        if let Rest::Param(def) = rest {
            out.push_str(&names.def_name(def));
        }
    }
    for d in &shape.suffix {
        sep(out);
        write_dim(out, d, names);
    }
}

/// Writes a shape in brackets, as in a label: `[B, T, D]`, `[]`.
pub fn shape_text(shape: &Shape, names: &impl Names) -> String {
    let mut out = String::from("[");
    write_shape_dims(&mut out, shape, names);
    out.push(']');
    out
}

fn write_dims(out: &mut String, dims: &[Dim], names: &impl Names) {
    for (i, d) in dims.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_dim(out, d, names);
    }
}

/// Writes one dimension: its polynomial, or `_`.
pub fn write_dim(out: &mut String, dim: &Dim, names: &impl Names) {
    match dim {
        Dim::Unknown => out.push('_'),
        Dim::Known(p) => p.write(out, &|atom| match atom {
            Atom::Name(def) => names.def_name(def),
            Atom::Fresh(_) => "_".to_owned(),
        }),
    }
}

/// The text of one dimension.
pub fn dim_text(dim: &Dim, names: &impl Names) -> String {
    let mut out = String::new();
    write_dim(&mut out, dim, names);
    out
}

/// True for a floating-point element type.
#[must_use]
pub fn is_float(e: ElemType) -> bool {
    matches!(e, ElemType::Num(d) if d.as_str().starts_with('f') || d.as_str() == "bf16")
}

/// True for an integer element type (signed or unsigned).
#[must_use]
pub fn is_int(e: ElemType) -> bool {
    matches!(e, ElemType::Num(d) if d.as_str().starts_with('i') || d.as_str().starts_with('u'))
}

/// `f32`, the default for a float literal.
#[must_use]
pub fn f32_ty() -> ElemType {
    ElemType::from_name("f32").unwrap_or(ElemType::Bool)
}

/// `u8`, a byte: what `load_bytes` reads and `print_text` prints.
#[must_use]
pub fn u8_ty() -> ElemType {
    ElemType::from_name("u8").unwrap_or(ElemType::Bool)
}

/// `i64`, the default for an integer literal.
#[must_use]
pub fn i64_ty() -> ElemType {
    ElemType::from_name("i64").unwrap_or(ElemType::Bool)
}

/// `bool`.
#[must_use]
pub fn bool_ty() -> ElemType {
    ElemType::Bool
}

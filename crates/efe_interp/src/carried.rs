//! Carried types (Stage G3b2, decisions 181 and 193).
//!
//! A list carries its element type, and a generic enum value its type
//! arguments, from the moment it is built, so a typed boundary checks a
//! value built by untyped code at the same cost at any size: it compares
//! the carried type, never the items.
//!
//! - **What is carried.** A tensor's element type, rank and sizes; `str`;
//!   an enum's or a struct's declaration and type arguments; a list's
//!   element type. A part nothing has fixed yet is unknown, and later items
//!   fill it in. Sizes that differ between items widen to `_` (a list of
//!   variable-length sequences is normal), while a different kind, element
//!   type or rank is a runtime error at the change.
//! - **Where it comes from.** A site whose static type is closed (no unknown
//!   or variable part) stamps it, interned, so values built at sites of one
//!   type share one node and `push` compares them by pointer first. Other
//!   sites derive it from their items or fields.
//! - **Flags.** Each node records, when it is made, whether a float, a
//!   value `==` can't compare, or an unknown part is anywhere inside, so a
//!   bound (`eq`, `key`) is checked without walking a deep type.
//! - **No recursion.** A carried type can be as deep as the value (untyped
//!   `l = [l]` a million times), so it is dropped, compared and printed
//!   without recursion, or with a depth limit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use efe_check::dim::Dim;
use efe_check::ty::{Dt, Ty, WeakKind};
use efe_ir::Module;
use efe_parser::{BoundKind, ElemType};
use efe_resolve::DefId;

use crate::value::{Tensor, Value};

/// A float is somewhere inside: not a `key` (decision 163).
pub(crate) const FLOAT: u8 = 1;
/// Something `==` doesn't compare is inside: a tensor of rank 1 or more, a
/// layer, `()` or a range (decision 149). Neither `eq` nor `key`.
pub(crate) const NOT_EQ: u8 = 2;
/// A part isn't known yet. A bound passes it: only what is known fails.
pub(crate) const UNKNOWN: u8 = 4;

/// The deepest a carried type is rebuilt or printed. Past it, a join gives
/// unknown and text gives `…`: the check stops there instead of using the
/// stack (a type that deep comes only from untyped `l = [l]`).
const MAX_DEPTH: usize = 256;

/// A carried element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RtDt {
    /// A concrete element type.
    Known(ElemType),
    /// A weak integer: it takes any number type it meets.
    WeakInt,
    /// A weak float: it takes any float type it meets.
    WeakFloat,
}

/// What a carried type is.
pub(crate) enum RtKind {
    /// Nothing is known yet.
    Unknown,
    /// A tensor or a scalar: its element type, and its sizes (`None` for an
    /// unknown rank; a `None` size is `_`, sizes that differ).
    Tensor {
        dt: RtDt,
        dims: Option<Box<[Option<usize>]>>,
    },
    Str,
    Unit,
    Range,
    Layer(DefId),
    /// A struct and its type arguments (none for a struct without type
    /// parameters).
    Struct(DefId, Box<[Rc<RtTy>]>),
    /// An enum and its type arguments (none for an enum without type
    /// parameters, decision 145).
    Enum(DefId, Box<[Rc<RtTy>]>),
    /// A list and its element type.
    List(Rc<RtTy>),
}

/// A carried type: what it is, and its flags ([`FLOAT`], [`NOT_EQ`],
/// [`UNKNOWN`]), computed once when it is made.
pub(crate) struct RtTy {
    pub(crate) kind: RtKind,
    pub(crate) flags: u8,
}

impl Default for RtTy {
    fn default() -> Self {
        Self {
            kind: RtKind::Unknown,
            flags: UNKNOWN,
        }
    }
}

impl RtTy {
    /// True if a bound holds: only what is known can fail it.
    pub(crate) fn satisfies(&self, bound: BoundKind) -> bool {
        match bound {
            BoundKind::Eq => self.flags & NOT_EQ == 0,
            BoundKind::Key => self.flags & (NOT_EQ | FLOAT) == 0,
            // Dtype bounds belong to dtype variables, which carry nothing.
            BoundKind::Float | BoundKind::Int | BoundKind::Number => true,
        }
    }
}

/// Taken apart one node at a time: a type as deep as a million nested
/// lists is freed in constant stack.
impl Drop for RtTy {
    fn drop(&mut self) {
        let mut work: Vec<Rc<Self>> = Vec::new();
        take_children(&mut self.kind, &mut work);
        while let Some(rc) = work.pop() {
            if let Ok(mut inner) = Rc::try_unwrap(rc) {
                take_children(&mut inner.kind, &mut work);
            }
        }
    }
}

fn take_children(kind: &mut RtKind, work: &mut Vec<Rc<RtTy>>) {
    match std::mem::replace(kind, RtKind::Unknown) {
        RtKind::Struct(_, args) | RtKind::Enum(_, args) => work.extend(args.into_vec()),
        RtKind::List(elem) => work.push(elem),
        _ => {}
    }
}

/// Shallow, so a deep type never recurses: the kind and its flags.
impl fmt::Debug for RtTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match &self.kind {
            RtKind::Unknown => "unknown",
            RtKind::Tensor { .. } => "tensor",
            RtKind::Str => "str",
            RtKind::Unit => "()",
            RtKind::Range => "range",
            RtKind::Layer(_) => "layer",
            RtKind::Struct(..) => "struct",
            RtKind::Enum(..) => "enum",
            RtKind::List(_) => "list",
        };
        write!(f, "RtTy({kind}, flags {})", self.flags)
    }
}

/// A clash: two types that one list or one type variable can't both hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clash;

/// The carried types of one run: the module's declarations' flags, and the
/// shared nodes.
pub(crate) struct Types<'m> {
    m: &'m Module,
    /// Each enum's and struct's flags from its fields, its type parameters
    /// counting for nothing (their arguments add their own).
    def_flags: HashMap<DefId, u8>,
    unknown: Rc<RtTy>,
    text: Rc<RtTy>,
    unit: Rc<RtTy>,
    range: Rc<RtTy>,
    /// One node per declaration without type arguments: a non-generic enum,
    /// struct or layer.
    plain: RefCell<HashMap<DefId, Rc<RtTy>>>,
    /// One node per closed static type, so sites of one type share it.
    interned: RefCell<HashMap<Ty, Option<Rc<RtTy>>>>,
}

impl<'m> Types<'m> {
    pub(crate) fn new(m: &'m Module) -> Self {
        let leaf = |kind, flags| Rc::new(RtTy { kind, flags });
        Self {
            m,
            def_flags: declaration_flags(m),
            unknown: Rc::new(RtTy::default()),
            text: leaf(RtKind::Str, 0),
            unit: leaf(RtKind::Unit, NOT_EQ),
            range: leaf(RtKind::Range, NOT_EQ),
            plain: RefCell::new(HashMap::new()),
            interned: RefCell::new(HashMap::new()),
        }
    }

    /// The unknown type, shared.
    pub(crate) fn unknown(&self) -> Rc<RtTy> {
        Rc::clone(&self.unknown)
    }

    /// `str`, shared.
    pub(crate) fn text(&self) -> Rc<RtTy> {
        Rc::clone(&self.text)
    }

    /// A node of `kind`, with its flags.
    pub(crate) fn node(&self, kind: RtKind) -> Rc<RtTy> {
        let flags = match &kind {
            RtKind::Unknown => UNKNOWN,
            RtKind::Tensor { dt, dims } => {
                let mut f = match dt {
                    RtDt::Known(ElemType::Num(d)) if crate::value::is_float(*d) => FLOAT,
                    RtDt::WeakFloat => FLOAT,
                    _ => 0,
                };
                match dims {
                    None => f |= UNKNOWN,
                    Some(d) if !d.is_empty() => f |= NOT_EQ,
                    Some(_) => {}
                }
                f
            }
            RtKind::Str => 0,
            RtKind::Unit | RtKind::Range | RtKind::Layer(_) => NOT_EQ,
            RtKind::Struct(def, args) | RtKind::Enum(def, args) => args
                .iter()
                .fold(self.def_flags.get(def).copied().unwrap_or(0), |f, a| {
                    f | a.flags
                }),
            RtKind::List(elem) => elem.flags,
        };
        Rc::new(RtTy { kind, flags })
    }

    /// The node of a declaration without type arguments.
    pub(crate) fn plain(&self, def: DefId, layer: bool) -> Rc<RtTy> {
        if let Some(n) = self.plain.borrow().get(&def) {
            return Rc::clone(n);
        }
        let kind = if layer {
            RtKind::Layer(def)
        } else if self.m.enum_of(def).is_some() {
            RtKind::Enum(def, Box::new([]))
        } else {
            RtKind::Struct(def, Box::new([]))
        };
        let n = self.node(kind);
        self.plain.borrow_mut().insert(def, Rc::clone(&n));
        n
    }

    /// The carried type of a closed static type, interned: `None` if any
    /// part is unknown or variable (a type parameter, a dimension variable,
    /// a rest, a weak or unknown element type).
    pub(crate) fn closed(&self, ty: &Ty) -> Option<Rc<RtTy>> {
        if let Some(n) = self.interned.borrow().get(ty) {
            return n.clone();
        }
        let n = self.closed_uncached(ty, 0);
        self.interned.borrow_mut().insert(ty.clone(), n.clone());
        n
    }

    fn closed_uncached(&self, ty: &Ty, depth: usize) -> Option<Rc<RtTy>> {
        if depth > MAX_DEPTH {
            return None;
        }
        let kind = match ty {
            Ty::Tensor(t) => {
                let Dt::Known(e) = t.dtype else { return None };
                if t.shape.rest.is_some() {
                    return None;
                }
                let mut dims = Vec::with_capacity(t.shape.prefix.len());
                for d in &t.shape.prefix {
                    dims.push(match d {
                        Dim::Unknown => None,
                        Dim::Known(p) => Some(usize::try_from(p.as_constant()?).ok()?),
                    });
                }
                RtKind::Tensor {
                    dt: RtDt::Known(e),
                    dims: Some(dims.into_boxed_slice()),
                }
            }
            Ty::Str => return Some(self.text()),
            Ty::Unit => return Some(Rc::clone(&self.unit)),
            Ty::Range => return Some(Rc::clone(&self.range)),
            Ty::Layer { def, .. } => return Some(self.plain(*def, true)),
            Ty::Enum { def, args } | Ty::Struct { def, args, .. } if args.is_empty() => {
                return Some(self.plain(*def, false));
            }
            Ty::Enum { def, args } => RtKind::Enum(*def, self.closed_args(args, depth)?),
            Ty::Struct { def, args, .. } => RtKind::Struct(*def, self.closed_args(args, depth)?),
            Ty::List { args } => RtKind::List(self.closed_uncached(args.first()?, depth + 1)?),
            _ => return None,
        };
        Some(self.node(kind))
    }

    fn closed_args(&self, args: &[Ty], depth: usize) -> Option<Box<[Rc<RtTy>]>> {
        args.iter()
            .map(|a| self.closed_uncached(a, depth + 1))
            .collect()
    }

    /// The carried element type of a tensor.
    pub(crate) fn tensor_dt(t: &Tensor) -> RtDt {
        if t.weak && t.dtype() != ElemType::Bool {
            if t.is_float() {
                RtDt::WeakFloat
            } else {
                RtDt::WeakInt
            }
        } else {
            RtDt::Known(t.dtype())
        }
    }

    /// The type a value carries, or has: a list's and a generic enum's are
    /// carried; a struct's type arguments come from its fields.
    pub(crate) fn of_value(&self, v: &Value) -> Rc<RtTy> {
        match v {
            Value::Tensor(t) => self.node(RtKind::Tensor {
                dt: Self::tensor_dt(t),
                dims: Some(t.shape.iter().map(|&n| Some(n)).collect()),
            }),
            Value::Str(_) => self.text(),
            Value::Unit => Rc::clone(&self.unit),
            Value::Range(..) => Rc::clone(&self.range),
            Value::Moved => self.unknown(),
            Value::List(l) => self.node(RtKind::List(Rc::clone(&l.elem))),
            Value::Enum(e) => match &e.ty {
                Some(t) => Rc::clone(t),
                None => self.plain(e.def, false),
            },
            Value::Layer(a) => self.plain(a.def, true),
            Value::Struct(a) => {
                let Some(layout) = self.m.struct_of(a.def) else {
                    return self.unknown();
                };
                if layout.type_params.is_empty() {
                    return self.plain(a.def, false);
                }
                let mut binds = vec![None; layout.type_params.len()];
                for (f, val) in layout.fields.iter().zip(&a.fields) {
                    let got = self.of_value(val);
                    // A clash can't happen: the fields conformed when the
                    // struct was built.
                    let _ = self.bind_params(&f.ty, &got, &layout.type_params, &mut binds, 0);
                }
                let args = binds
                    .into_iter()
                    .map(|b| b.unwrap_or_else(|| self.unknown()))
                    .collect();
                self.node(RtKind::Struct(a.def, args))
            }
        }
    }

    /// Binds the type parameters `params` that `want` names, from `got`:
    /// each binding is joined with what an earlier part bound, and a clash
    /// gives the parameter's index. Other parts aren't compared.
    pub(crate) fn bind_params(
        &self,
        want: &Ty,
        got: &Rc<RtTy>,
        params: &[DefId],
        binds: &mut [Option<Rc<RtTy>>],
        depth: usize,
    ) -> Result<(), usize> {
        if depth > MAX_DEPTH || matches!(got.kind, RtKind::Unknown) {
            return Ok(());
        }
        match (want, &got.kind) {
            (Ty::Param(p), _) => {
                let Some(i) = params.iter().position(|q| q == p) else {
                    return Ok(());
                };
                let joined = match &binds[i] {
                    None => Rc::clone(got),
                    Some(old) => self.join(old, got).map_err(|Clash| i)?,
                };
                binds[i] = Some(joined);
                Ok(())
            }
            (Ty::List { args }, RtKind::List(elem)) => match args.first() {
                Some(a) => self.bind_params(a, elem, params, binds, depth + 1),
                None => Ok(()),
            },
            (Ty::Enum { def, args } | Ty::Struct { def, args, .. }, RtKind::Enum(d, got_args))
            | (
                Ty::Enum { def, args } | Ty::Struct { def, args, .. },
                RtKind::Struct(d, got_args),
            ) if def == d => {
                for (a, g) in args.iter().zip(got_args.iter()) {
                    self.bind_params(a, g, params, binds, depth + 1)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The type that holds both `a` and `b`: unknown parts filled in, sizes
    /// that differ widened to `_`. A different kind, element type or rank
    /// clashes. `a` itself when it already holds `b`, so a list keeps its
    /// node.
    pub(crate) fn join(&self, a: &Rc<RtTy>, b: &Rc<RtTy>) -> Result<Rc<RtTy>, Clash> {
        if holds(a, b)? {
            return Ok(Rc::clone(a));
        }
        self.join_at(a, b, 0)
    }

    fn join_at(&self, a: &Rc<RtTy>, b: &Rc<RtTy>, depth: usize) -> Result<Rc<RtTy>, Clash> {
        if Rc::ptr_eq(a, b) {
            return Ok(Rc::clone(a));
        }
        if depth > MAX_DEPTH {
            // Past the limit, nothing more is checked.
            return Ok(self.unknown());
        }
        let kind = match (&a.kind, &b.kind) {
            (RtKind::Unknown, _) => return Ok(Rc::clone(b)),
            (_, RtKind::Unknown) => return Ok(Rc::clone(a)),
            (RtKind::Tensor { dt: da, dims: xa }, RtKind::Tensor { dt: db, dims: xb }) => {
                let dt = join_dt(*da, *db)?;
                let dims = match (xa, xb) {
                    (None, x) | (x, None) => x.clone(),
                    (Some(p), Some(q)) => {
                        if p.len() != q.len() {
                            return Err(Clash);
                        }
                        Some(
                            p.iter()
                                .zip(q.iter())
                                .map(|(x, y)| if x == y { *x } else { None })
                                .collect(),
                        )
                    }
                };
                RtKind::Tensor { dt, dims }
            }
            (RtKind::Enum(d, x), RtKind::Enum(e, y))
            | (RtKind::Struct(d, x), RtKind::Struct(e, y)) => {
                if d != e {
                    return Err(Clash);
                }
                if x.is_empty() || y.is_empty() {
                    return Ok(Rc::clone(if x.is_empty() { b } else { a }));
                }
                let args = x
                    .iter()
                    .zip(y.iter())
                    .map(|(p, q)| self.join_at(p, q, depth + 1))
                    .collect::<Result<Box<[_]>, Clash>>()?;
                if matches!(a.kind, RtKind::Enum(..)) {
                    RtKind::Enum(*d, args)
                } else {
                    RtKind::Struct(*d, args)
                }
            }
            (RtKind::List(x), RtKind::List(y)) => RtKind::List(self.join_at(x, y, depth + 1)?),
            (RtKind::Layer(d), RtKind::Layer(e)) if d == e => return Ok(Rc::clone(a)),
            (RtKind::Str, RtKind::Str)
            | (RtKind::Unit, RtKind::Unit)
            | (RtKind::Range, RtKind::Range) => return Ok(Rc::clone(a)),
            _ => return Err(Clash),
        };
        Ok(self.node(kind))
    }

    /// The carried type of a list after `v` joins it, or `None` when it
    /// already holds `v` (the common case, decided without building a node
    /// for a tensor, a list or an enum).
    pub(crate) fn add(&self, carried: &Rc<RtTy>, v: &Value) -> Result<Option<Rc<RtTy>>, Clash> {
        match (&carried.kind, v) {
            (
                RtKind::Tensor {
                    dt,
                    dims: Some(dims),
                },
                Value::Tensor(t),
            ) if join_dt(*dt, Self::tensor_dt(t)) == Ok(*dt)
                && dims.len() == t.shape.len()
                && dims
                    .iter()
                    .zip(&t.shape)
                    .all(|(d, n)| d.is_none_or(|d| d == *n)) =>
            {
                return Ok(None);
            }
            (RtKind::Str, Value::Str(_)) => return Ok(None),
            (RtKind::List(elem), Value::List(l)) if holds(elem, &l.elem)? => return Ok(None),
            (_, Value::Enum(e)) if !matches!(carried.kind, RtKind::Unknown) => {
                if let Some(t) = &e.ty {
                    if holds(carried, t)? {
                        return Ok(None);
                    }
                } else if matches!(&carried.kind, RtKind::Enum(d, _) if *d == e.def) {
                    return Ok(None);
                }
            }
            _ => {}
        }
        let got = self.of_value(v);
        let joined = self.join(carried, &got)?;
        Ok((!Rc::ptr_eq(&joined, carried)).then_some(joined))
    }

    /// The carried type as a program writes it: `list[i64]`,
    /// `Option[str]`, `tensor[f32; 3, _]`. Past [`MAX_DEPTH`], `…`.
    pub(crate) fn show(&self, t: &RtTy) -> String {
        let mut out = String::new();
        self.write(&mut out, t, 0);
        out
    }

    fn write(&self, out: &mut String, t: &RtTy, depth: usize) {
        if depth > 16 {
            out.push('…');
            return;
        }
        match &t.kind {
            RtKind::Unknown => out.push('_'),
            RtKind::Tensor { dt, dims } => {
                let dt = match dt {
                    RtDt::Known(e) => e.as_str(),
                    RtDt::WeakInt => "{integer}",
                    RtDt::WeakFloat => "{float}",
                };
                match dims {
                    Some(d) if d.is_empty() => out.push_str(dt),
                    Some(d) => {
                        let sizes: Vec<String> = d
                            .iter()
                            .map(|n| n.map_or_else(|| "_".to_owned(), |n| n.to_string()))
                            .collect();
                        out.push_str(&format!("tensor[{dt}; {}]", sizes.join(", ")));
                    }
                    None => out.push_str(&format!("tensor[{dt}; ..]")),
                }
            }
            RtKind::Str => out.push_str("str"),
            RtKind::Unit => out.push_str("()"),
            RtKind::Range => out.push_str("range"),
            RtKind::Layer(d) => out.push_str(self.m.def_name(*d)),
            RtKind::Struct(d, args) | RtKind::Enum(d, args) => {
                out.push_str(self.m.def_name(*d));
                // A struct's sizes aren't carried: `_`, so the text reads
                // like the type it is compared with (`Batch[_, i64]`).
                let sizes = match &t.kind {
                    RtKind::Struct(..) if !args.is_empty() => {
                        self.m.struct_of(*d).map_or(0, |s| s.dims.len())
                    }
                    _ => 0,
                };
                if !args.is_empty() {
                    out.push('[');
                    for i in 0..sizes {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        out.push('_');
                    }
                    for (i, a) in args.iter().enumerate() {
                        if i + sizes > 0 {
                            out.push_str(", ");
                        }
                        self.write(out, a, depth + 1);
                    }
                    out.push(']');
                }
            }
            RtKind::List(e) => {
                out.push_str("list[");
                self.write(out, e, depth + 1);
                out.push(']');
            }
        }
    }
}

/// The element type that holds both: unknown filled in, a weak number
/// taking a known type it fits. A different known type, or a weak float
/// beside an integer type, clashes.
fn join_dt(a: RtDt, b: RtDt) -> Result<RtDt, Clash> {
    let numeric = |e: ElemType| matches!(e, ElemType::Num(_));
    let float = |e: ElemType| matches!(e, ElemType::Num(d) if crate::value::is_float(d));
    match (a, b) {
        (RtDt::Known(x), RtDt::Known(y)) if x == y => Ok(a),
        (RtDt::Known(k), RtDt::WeakInt) | (RtDt::WeakInt, RtDt::Known(k)) if numeric(k) => {
            Ok(RtDt::Known(k))
        }
        (RtDt::Known(k), RtDt::WeakFloat) | (RtDt::WeakFloat, RtDt::Known(k)) if float(k) => {
            Ok(RtDt::Known(k))
        }
        (RtDt::WeakInt, RtDt::WeakInt) => Ok(RtDt::WeakInt),
        (RtDt::WeakInt | RtDt::WeakFloat, RtDt::WeakInt | RtDt::WeakFloat) => Ok(RtDt::WeakFloat),
        _ => Err(Clash),
    }
}

/// True if `a` already holds `b`: joining would give `a`. Walked with a
/// work list, so two separately built types a million levels deep compare
/// in constant stack.
pub(crate) fn holds(a: &Rc<RtTy>, b: &Rc<RtTy>) -> Result<bool, Clash> {
    let mut work: Vec<(&Rc<RtTy>, &Rc<RtTy>)> = vec![(a, b)];
    let mut held = true;
    while let Some((x, y)) = work.pop() {
        if Rc::ptr_eq(x, y) {
            continue;
        }
        match (&x.kind, &y.kind) {
            (_, RtKind::Unknown) => {}
            (RtKind::Unknown, _) => held = false,
            (RtKind::Tensor { dt: dx, dims: xx }, RtKind::Tensor { dt: dy, dims: xy }) => {
                if join_dt(*dx, *dy)? != *dx {
                    held = false;
                }
                match (xx, xy) {
                    (_, None) => {}
                    (None, Some(_)) => held = false,
                    (Some(p), Some(q)) => {
                        if p.len() != q.len() {
                            return Err(Clash);
                        }
                        if p.iter().zip(q.iter()).any(|(m, n)| m.is_some() && m != n) {
                            held = false;
                        }
                    }
                }
            }
            (RtKind::Enum(d, p), RtKind::Enum(e, q))
            | (RtKind::Struct(d, p), RtKind::Struct(e, q)) => {
                if d != e {
                    return Err(Clash);
                }
                if p.is_empty() && !q.is_empty() {
                    held = false;
                } else if !q.is_empty() {
                    work.extend(p.iter().zip(q.iter()));
                }
            }
            (RtKind::List(p), RtKind::List(q)) => work.push((p, q)),
            (RtKind::Layer(d), RtKind::Layer(e)) if d == e => {}
            (RtKind::Str, RtKind::Str)
            | (RtKind::Unit, RtKind::Unit)
            | (RtKind::Range, RtKind::Range) => {}
            _ => return Err(Clash),
        }
    }
    Ok(held)
}

/// Each enum's and struct's flags from its fields' declared types, to a
/// fixed point (a declaration may contain itself through an enum).
fn declaration_flags(m: &Module) -> HashMap<DefId, u8> {
    let mut flags: HashMap<DefId, u8> = HashMap::new();
    loop {
        let mut changed = false;
        let decls = m
            .enums
            .iter()
            .map(|e| {
                (
                    e.def,
                    e.variants
                        .iter()
                        .flat_map(|v| &v.fields)
                        .collect::<Vec<_>>(),
                )
            })
            .chain(m.structs.iter().map(|s| (s.def, s.fields.iter().collect())));
        for (def, fields) in decls {
            let f = fields
                .iter()
                .fold(0, |f, field| f | static_flags(&field.ty, &flags, 0));
            if flags.get(&def).copied().unwrap_or(0) != f {
                flags.insert(def, f);
                changed = true;
            }
        }
        if !changed {
            return flags;
        }
    }
}

/// The flags a declared field type gives, its type parameters nothing.
fn static_flags(ty: &Ty, defs: &HashMap<DefId, u8>, depth: usize) -> u8 {
    if depth > MAX_DEPTH {
        return 0;
    }
    match ty {
        Ty::Param(_) | Ty::Unknown | Ty::Hole(_) | Ty::Error | Ty::Str | Ty::Never => 0,
        Ty::Tensor(t) => {
            let float = match t.dtype {
                Dt::Known(ElemType::Num(d)) if crate::value::is_float(d) => FLOAT,
                Dt::Weak(WeakKind::Float) => FLOAT,
                _ => 0,
            };
            let scalar =
                t.shape.rest.is_none() && t.shape.prefix.is_empty() && t.shape.suffix.is_empty();
            float | if scalar { 0 } else { NOT_EQ }
        }
        Ty::Enum { def, args } | Ty::Struct { def, args, .. } => args
            .iter()
            .fold(defs.get(def).copied().unwrap_or(0), |f, a| {
                f | static_flags(a, defs, depth + 1)
            }),
        Ty::List { args } => args
            .iter()
            .fold(0, |f, a| f | static_flags(a, defs, depth + 1)),
        Ty::Unit | Ty::Range | Ty::Layer { .. } => NOT_EQ,
    }
}

//! Carried types (Stage G3b2, decisions 181 and 193).
//!
//! A list carries its element type, and a generic enum value its type
//! arguments, from the moment it is built, so a typed boundary checks a
//! value built by untyped code at the same cost at any size: it compares
//! the carried type, never the items.
//!
//! - **What is carried.** A tensor's element type, rank and sizes; `str`;
//!   an enum's or a struct's declaration and type arguments, and a struct's
//!   sizes (decision 272); a list's element type. A part nothing has fixed yet is unknown, and later items
//!   fill it in. Sizes that differ between items widen to `_` (a list of
//!   variable-length sequences is normal), while a different kind, element
//!   type or rank is a runtime error at the change.
//! - **Where it comes from.** A site whose static type is closed (no unknown
//!   or variable part) stamps it, interned, so values built at sites of one
//!   type share one node and `push` compares them by pointer first. Other
//!   sites derive it from their items or fields.
//! - **Flags.** Each node records, when it is made, whether a float, a
//!   value `==` can't compare, an unknown part or an open size is anywhere
//!   inside, so a bound (`eq`, `key`) is checked, and an item read, without
//!   walking a deep type.
//! - **No recursion.** A carried type can be as deep as the value (untyped
//!   `l = [l]` a million times), so it is dropped, compared and printed
//!   without recursion, or with a depth limit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use efe_check::dim::{Atom, Dim};
use efe_check::ty::{Dt, TensorTy, Ty, WeakKind};
use efe_ir::{Module, StructLayout};
use efe_parser::{BoundKind, ElemType};
use efe_resolve::DefId;

use crate::interp::names_size;
use crate::value::{Agg, Tensor, Value};

/// A float is somewhere inside: not a `key` (decision 163).
pub(crate) const FLOAT: u8 = 1;
/// Something `==` doesn't compare is inside: a tensor of rank 1 or more, a
/// layer, `()` or a range (decision 149). Neither `eq` nor `key`.
pub(crate) const NOT_EQ: u8 = 2;
/// A part isn't known yet. A bound passes it: only what is known fails.
pub(crate) const UNKNOWN: u8 = 4;
/// A shared node, one per type in the run (a scalar, a declaration, a
/// closed static type), so an enum of shared arguments can be shared too.
/// Not a property of the type: bounds ignore it.
pub(crate) const SHARED: u8 = 8;
/// A weak number is inside: the value converts where it meets a known
/// number type (decision 197). Bounds ignore it.
pub(crate) const WEAK: u8 = 16;
/// A known element type is inside: as a conversion's target, something to
/// convert to. Bounds ignore it.
pub(crate) const HAS_DT: u8 = 32;
/// A map is inside: `eq` it may be, a `key` never (decision 202).
pub(crate) const NOT_KEY: u8 = 64;
/// A size is open: `_` in a tensor or a struct, or a layer, whose sizes are
/// never carried. An item read from a container with it is compared with its
/// printed type (decision 272).
pub(crate) const OPEN: u8 = 128;

/// Every type parameter: two sizes one binds are widened to `_`.
pub(crate) const LOOSE: u128 = u128::MAX;

/// The deepest a carried type is rebuilt or printed. Past it, a join gives
/// unknown and text gives `…`: the check stops there instead of using the
/// stack (a type that deep comes only from untyped `l = [l]`).
const MAX_DEPTH: usize = 256;

/// A carried element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RtDt {
    /// A concrete element type.
    Known(ElemType),
    /// A weak integer: it takes any number type it meets.
    WeakInt,
    /// A weak float: it takes any float type it meets.
    WeakFloat,
}

/// A struct's sizes, in the order it declares them.
pub(crate) type Sizes = Box<[Option<usize>]>;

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
    /// A struct, its type arguments (none for a struct without type
    /// parameters) and its sizes (`None` for one that isn't known, or that
    /// differs between the items of a list).
    Struct(DefId, Box<[Rc<RtTy>]>, Sizes),
    /// An enum and its type arguments (none for an enum without type
    /// parameters, decision 145).
    Enum(DefId, Box<[Rc<RtTy>]>),
    /// A list and its element type.
    List(Rc<RtTy>),
    /// A map and its key and value types (Stage G3c).
    Map(Rc<RtTy>, Rc<RtTy>),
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
            BoundKind::Key => self.flags & (NOT_EQ | FLOAT | NOT_KEY) == 0,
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
        RtKind::Struct(_, args, _) | RtKind::Enum(_, args) => work.extend(args.into_vec()),
        RtKind::List(elem) => work.push(elem),
        RtKind::Map(k, v) => {
            work.push(k);
            work.push(v);
        }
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
            RtKind::Map(..) => "map",
        };
        write!(f, "RtTy({kind}, flags {})", self.flags)
    }
}

/// A clash: two types that one list or one type variable can't both hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clash;

/// A struct's field whose value doesn't agree with the earlier ones on what a
/// type parameter is.
pub(crate) struct FieldClash {
    pub(crate) param: usize,
    /// What the earlier fields made it.
    pub(crate) bound: Option<Rc<RtTy>>,
    pub(crate) field: usize,
    pub(crate) got: Rc<RtTy>,
}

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
    /// One node per scalar element type, shared by every scalar.
    scalars: RefCell<HashMap<RtDt, Rc<RtTy>>>,
    /// One node per enum of at most two shared arguments, so values built
    /// where their type isn't closed (`Option.Some(v: x)` in untyped code)
    /// share it. Bounded by the program's types: only shared arguments key
    /// it.
    enums: RefCell<HashMap<(DefId, usize, usize), Rc<RtTy>>>,
    /// The untyped numbers found in enum values.
    pub(crate) memo: RefCell<crate::misfits::Memo>,
    /// What a value without any leaves, shared.
    pub(crate) nothing: crate::misfits::Lefts,
}

impl<'m> Types<'m> {
    /// The module, for its declarations.
    pub(crate) fn module(&self) -> &'m Module {
        self.m
    }

    pub(crate) fn new(m: &'m Module) -> Self {
        let leaf = |kind, flags| {
            Rc::new(RtTy {
                kind,
                flags: flags | SHARED,
            })
        };
        Self {
            m,
            def_flags: declaration_flags(m),
            unknown: leaf(RtKind::Unknown, UNKNOWN),
            text: leaf(RtKind::Str, 0),
            unit: leaf(RtKind::Unit, NOT_EQ),
            range: leaf(RtKind::Range, NOT_EQ),
            plain: RefCell::new(HashMap::new()),
            interned: RefCell::new(HashMap::new()),
            scalars: RefCell::new(HashMap::new()),
            enums: RefCell::new(HashMap::new()),
            memo: RefCell::default(),
            nothing: Rc::default(),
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

    /// A node of `kind`, with its flags; a scalar's is shared.
    pub(crate) fn node(&self, kind: RtKind) -> Rc<RtTy> {
        if let RtKind::Tensor { dt, dims: Some(d) } = &kind {
            if d.is_empty() {
                return self.scalar(*dt);
            }
        }
        self.fresh(kind)
    }

    /// The shared node of a scalar of element type `dt`.
    fn scalar(&self, dt: RtDt) -> Rc<RtTy> {
        if let Some(n) = self.scalars.borrow().get(&dt) {
            return Rc::clone(n);
        }
        let n = self.shared(RtKind::Tensor {
            dt,
            dims: Some(Box::new([])),
        });
        self.scalars.borrow_mut().insert(dt, Rc::clone(&n));
        n
    }

    /// A fresh node marked shared.
    fn shared(&self, kind: RtKind) -> Rc<RtTy> {
        let mut n = self.fresh(kind);
        if let Some(t) = Rc::get_mut(&mut n) {
            t.flags |= SHARED;
        }
        n
    }

    /// The node of enum `def` with `args`: shared when every argument is
    /// and there are at most two; marked shared itself only for a closed
    /// static type (`closed`), so a chain of derived nodes never keys the
    /// cache and nothing is held past its values.
    pub(crate) fn enum_node(&self, def: DefId, args: Box<[Rc<RtTy>]>, closed: bool) -> Rc<RtTy> {
        let key = match &*args {
            [a] if a.flags & SHARED != 0 => Some((def, Rc::as_ptr(a) as usize, 0)),
            [a, b] if a.flags & b.flags & SHARED != 0 => {
                Some((def, Rc::as_ptr(a) as usize, Rc::as_ptr(b) as usize))
            }
            _ => None,
        };
        let Some(key) = key else {
            return if closed {
                self.shared(RtKind::Enum(def, args))
            } else {
                self.fresh(RtKind::Enum(def, args))
            };
        };
        if let Some(n) = self.enums.borrow().get(&key) {
            if !closed || n.flags & SHARED != 0 {
                return Rc::clone(n);
            }
        }
        let n = if closed {
            self.shared(RtKind::Enum(def, args))
        } else {
            self.fresh(RtKind::Enum(def, args))
        };
        self.enums.borrow_mut().insert(key, Rc::clone(&n));
        n
    }

    fn fresh(&self, kind: RtKind) -> Rc<RtTy> {
        let flags = match &kind {
            RtKind::Unknown => UNKNOWN,
            RtKind::Tensor { dt, dims } => {
                let mut f = match dt {
                    RtDt::Known(ElemType::Num(d)) if crate::value::is_float(*d) => FLOAT | HAS_DT,
                    RtDt::Known(_) => HAS_DT,
                    RtDt::WeakFloat => FLOAT | WEAK,
                    RtDt::WeakInt => WEAK,
                };
                match dims {
                    None => f |= UNKNOWN | OPEN,
                    Some(d) if !d.is_empty() => f |= NOT_EQ | open_flag(d),
                    Some(_) => {}
                }
                f
            }
            RtKind::Str => 0,
            RtKind::Unit | RtKind::Range => NOT_EQ,
            RtKind::Layer(_) => NOT_EQ | OPEN,
            RtKind::Struct(def, args, _) | RtKind::Enum(def, args) => {
                let own = match &kind {
                    RtKind::Struct(_, _, sizes) => open_flag(sizes),
                    _ => 0,
                };
                args.iter().fold(
                    self.def_flags.get(def).copied().unwrap_or(0) | own,
                    |f, a| f | (a.flags & !SHARED),
                )
            }
            RtKind::List(elem) => elem.flags & !SHARED,
            // Compared by its values; never a key.
            RtKind::Map(k, v) => {
                (v.flags | (k.flags & (UNKNOWN | WEAK | HAS_DT | OPEN))) & !SHARED | NOT_KEY
            }
        };
        Rc::new(RtTy { kind, flags })
    }

    /// The node of a declaration without type arguments and sizes.
    pub(crate) fn plain(&self, def: DefId, layer: bool) -> Rc<RtTy> {
        if let Some(n) = self.plain.borrow().get(&def) {
            return Rc::clone(n);
        }
        let kind = if layer {
            RtKind::Layer(def)
        } else if self.m.enum_of(def).is_some() {
            RtKind::Enum(def, Box::new([]))
        } else {
            RtKind::Struct(def, Box::new([]), Box::new([]))
        };
        let n = self.shared(kind);
        self.plain.borrow_mut().insert(def, Rc::clone(&n));
        n
    }

    /// The carried type of a closed static type, interned: `None` if any
    /// part is unknown or variable (a type parameter, a dimension variable,
    /// a rest, a weak or unknown element type).
    pub(crate) fn closed(&self, ty: &Ty) -> Option<Rc<RtTy>> {
        self.closed_at(ty, 0)
    }

    fn closed_at(&self, ty: &Ty, depth: usize) -> Option<Rc<RtTy>> {
        if let Some(n) = self.interned.borrow().get(ty) {
            return n.clone();
        }
        let n = self.closed_uncached(ty, depth);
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
                RtKind::Tensor {
                    dt: RtDt::Known(e),
                    dims: Some(
                        t.shape
                            .prefix
                            .iter()
                            .map(closed_dim)
                            .collect::<Option<_>>()?,
                    ),
                }
            }
            Ty::Str => return Some(self.text()),
            Ty::Unit => return Some(Rc::clone(&self.unit)),
            Ty::Range => return Some(Rc::clone(&self.range)),
            Ty::Layer { def, .. } => return Some(self.plain(*def, true)),
            Ty::Enum { def, args } if args.is_empty() => {
                return Some(self.plain(*def, false));
            }
            Ty::Struct { def, dims, args } if args.is_empty() && dims.is_empty() => {
                return Some(self.plain(*def, false));
            }
            Ty::Enum { def, args } => {
                return Some(self.enum_node(*def, self.closed_args(args, depth)?, true));
            }
            Ty::Struct { def, dims, args } => RtKind::Struct(
                *def,
                self.closed_args(args, depth)?,
                dims.iter().map(closed_dim).collect::<Option<_>>()?,
            ),
            Ty::List { args } => RtKind::List(self.closed_at(args.first()?, depth + 1)?),
            Ty::Map { args } => RtKind::Map(
                self.closed_at(args.first()?, depth + 1)?,
                self.closed_at(args.get(1)?, depth + 1)?,
            ),
            _ => return None,
        };
        Some(match kind {
            RtKind::Tensor {
                dims: Some(ref d), ..
            } if d.is_empty() => self.node(kind),
            kind => self.shared(kind),
        })
    }

    fn closed_args(&self, args: &[Ty], depth: usize) -> Option<Box<[Rc<RtTy>]>> {
        args.iter().map(|a| self.closed_at(a, depth + 1)).collect()
    }

    /// What a value of static type `ty` converts to (decision 197): its
    /// known parts, with `params` read as `args` and anything not known
    /// unknown. A closed type is its interned node.
    pub(crate) fn target(
        &self,
        ty: &Ty,
        params: &[DefId],
        args: &[Rc<RtTy>],
        depth: usize,
    ) -> Rc<RtTy> {
        if depth > MAX_DEPTH {
            return self.unknown();
        }
        if params.is_empty() {
            if let Some(n) = self.closed(ty) {
                return n;
            }
        }
        match ty {
            Ty::Param(p) => params
                .iter()
                .position(|q| q == p)
                .and_then(|i| args.get(i))
                .map_or_else(|| self.unknown(), Rc::clone),
            Ty::Tensor(t) => {
                let Dt::Known(e) = t.dtype else {
                    return self.unknown();
                };
                let dims = if t.shape.rest.is_some() {
                    None
                } else {
                    Some(t.shape.prefix.iter().map(constant_dim).collect())
                };
                self.node(RtKind::Tensor {
                    dt: RtDt::Known(e),
                    dims,
                })
            }
            Ty::Str => self.text(),
            Ty::Unit => Rc::clone(&self.unit),
            Ty::Range => Rc::clone(&self.range),
            Ty::Layer { def, .. } => self.plain(*def, true),
            Ty::Enum { def, args: a } if a.is_empty() => self.plain(*def, false),
            Ty::Struct { def, dims, args: a } if a.is_empty() && dims.is_empty() => {
                self.plain(*def, false)
            }
            Ty::Enum { def, args: a } => {
                let a = a
                    .iter()
                    .map(|x| self.target(x, params, args, depth + 1))
                    .collect();
                self.enum_node(*def, a, false)
            }
            Ty::Struct { def, dims, args: a } => {
                let a = a
                    .iter()
                    .map(|x| self.target(x, params, args, depth + 1))
                    .collect();
                let sizes = dims.iter().map(constant_dim).collect();
                self.node(RtKind::Struct(*def, a, sizes))
            }
            Ty::List { args: a } => match a.first() {
                Some(x) => self.node(RtKind::List(self.target(x, params, args, depth + 1))),
                None => self.unknown(),
            },
            Ty::Map { args: a } => match (a.first(), a.get(1)) {
                (Some(k), Some(v)) => self.node(RtKind::Map(
                    self.target(k, params, args, depth + 1),
                    self.target(v, params, args, depth + 1),
                )),
                _ => self.unknown(),
            },
            _ => self.unknown(),
        }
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
    /// carried; a struct's type arguments and sizes come from its fields.
    pub(crate) fn of_value(&self, v: &Value) -> Rc<RtTy> {
        crate::work::compared();
        match v {
            Value::Tensor(t) => self.node(RtKind::Tensor {
                dt: Self::tensor_dt(t),
                dims: Some(t.shape().iter().map(|&n| Some(n)).collect()),
            }),
            Value::Str(_) => self.text(),
            Value::Unit => Rc::clone(&self.unit),
            Value::Range(..) => Rc::clone(&self.range),
            Value::Moved(was) => was.ty().cloned().unwrap_or_else(|| self.unknown()),
            Value::List(l) => self.node(RtKind::List(Rc::clone(&l.elem))),
            Value::Map(m) => self.node(RtKind::Map(Rc::clone(&m.key), Rc::clone(&m.val))),
            Value::Enum(e) => match &e.ty {
                Some(t) => Rc::clone(t),
                None => self.plain(e.def, false),
            },
            Value::Layer(a) => self.plain(a.def, true),
            Value::Struct(a) => {
                let Some(layout) = self.m.struct_of(a.def) else {
                    return self.unknown();
                };
                if layout.type_params.is_empty() && layout.dims.is_empty() {
                    return self.plain(a.def, false);
                }
                // A clash can't happen: the fields agreed when the struct was
                // built or written.
                let args = self.struct_args(a, layout).unwrap_or_else(|_| {
                    layout.type_params.iter().map(|_| self.unknown()).collect()
                });
                let sizes = layout.dims.iter().map(|d| self.size_of(a, *d)).collect();
                self.node(RtKind::Struct(a.def, args, sizes))
            }
        }
    }

    /// The type arguments struct `a` has by what its fields hold. Two sizes
    /// that differ are `_`; a different kind, element type or rank clashes.
    pub(crate) fn struct_args(
        &self,
        a: &Agg,
        layout: &StructLayout,
    ) -> Result<Box<[Rc<RtTy>]>, FieldClash> {
        let params = &layout.type_params;
        if params.is_empty() {
            return Ok(Box::new([]));
        }
        let mut binds = vec![None; params.len()];
        for (i, (f, val)) in layout.fields.iter().zip(a.fields.iter()).enumerate() {
            if names_param(&f.ty) {
                let got = self.of_value(val);
                if let Err(param) = self.bind_params(&f.ty, &got, params, &mut binds, LOOSE, 0) {
                    return Err(FieldClash {
                        param,
                        bound: binds.swap_remove(param),
                        field: i,
                        got,
                    });
                }
            }
        }
        Ok(binds
            .into_iter()
            .map(|b| b.unwrap_or_else(|| self.unknown()))
            .collect())
    }

    /// The size `d` of struct `a`, by the first field that has it: a tensor's
    /// shape, a struct's own size, or what a list, map or enum carries. `None`
    /// where only containers could say and they leave it open.
    pub(crate) fn size_of(&self, a: &Agg, d: DefId) -> Option<usize> {
        let layout = self.m.struct_of(a.def)?;
        layout
            .fields
            .iter()
            .zip(a.fields.iter())
            .find_map(|(f, v)| match (&f.ty, v) {
                (Ty::Tensor(t), Value::Tensor(x)) => {
                    let n = x.shape();
                    size_at(t, d, n.len()).and_then(|i| n.get(i).copied())
                }
                (Ty::Struct { dims, .. }, Value::Struct(b)) => {
                    let i = dims.iter().position(|x| is_var(x, d))?;
                    self.size_of(b, *self.m.struct_of(b.def)?.dims.get(i)?)
                }
                (ty @ (Ty::List { .. } | Ty::Map { .. } | Ty::Enum { .. }), v)
                    if names_size(ty, d) =>
                {
                    size_in(ty, &self.of_value(v), d)
                }
                // Its value moved out: the type it left says (decision 292).
                (ty, Value::Moved(was)) => size_in(ty, was.ty()?, d),
                _ => None,
            })
    }

    /// Binds the type parameters `params` that `want` names, from `got`:
    /// each binding is joined with what an earlier part bound, and a clash
    /// gives the parameter's index. Two sizes that differ clash, or are `_`
    /// for the parameters in the mask `loose`. Other parts aren't compared.
    pub(crate) fn bind_params(
        &self,
        want: &Ty,
        got: &Rc<RtTy>,
        params: &[DefId],
        binds: &mut [Option<Rc<RtTy>>],
        loose: u128,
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
                    Some(old) if loose & 1 << (i % 128) == 0 => {
                        self.unify(old, got).map_err(|Clash| i)?
                    }
                    Some(old) => self.join(old, got).map_err(|Clash| i)?,
                };
                binds[i] = Some(joined);
                Ok(())
            }
            (Ty::List { args }, RtKind::List(elem)) => match args.first() {
                Some(a) => self.bind_params(a, elem, params, binds, loose, depth + 1),
                None => Ok(()),
            },
            (Ty::Map { args }, RtKind::Map(k, v)) => {
                if let Some(a) = args.first() {
                    self.bind_params(a, k, params, binds, loose, depth + 1)?;
                }
                match args.get(1) {
                    Some(a) => self.bind_params(a, v, params, binds, loose, depth + 1),
                    None => Ok(()),
                }
            }
            (Ty::Enum { def, args }, RtKind::Enum(d, got_args))
            | (Ty::Struct { def, args, .. }, RtKind::Struct(d, got_args, _))
                if def == d =>
            {
                for (a, g) in args.iter().zip(got_args.iter()) {
                    self.bind_params(a, g, params, binds, loose, depth + 1)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// `ty`, what a value carries, once its untyped numbers have become what
    /// `target` says: everything else stays, sizes too. As the specification
    /// has it, a carried type only gains, so an emptied list still carries one.
    pub(crate) fn settle(&self, ty: &Rc<RtTy>, target: &Rc<RtTy>, depth: usize) -> Rc<RtTy> {
        if ty.flags & WEAK == 0 || target.flags & HAS_DT == 0 || depth > MAX_DEPTH {
            return Rc::clone(ty);
        }
        let all = |a: &[Rc<RtTy>], b: &[Rc<RtTy>]| {
            let settled = |(a, b)| self.settle(a, b, depth + 1);
            a.iter().zip(b).map(settled).collect()
        };
        match (&ty.kind, &target.kind) {
            (RtKind::Tensor { dt, dims }, RtKind::Tensor { dt: to, .. }) => {
                match join_dt(*dt, *to) {
                    Ok(dt) => self.node(RtKind::Tensor {
                        dt,
                        dims: dims.clone(),
                    }),
                    Err(Clash) => Rc::clone(ty),
                }
            }
            (RtKind::List(a), RtKind::List(b)) => {
                self.node(RtKind::List(self.settle(a, b, depth + 1)))
            }
            (RtKind::Map(k, v), RtKind::Map(kt, vt)) => self.node(RtKind::Map(
                self.settle(k, kt, depth + 1),
                self.settle(v, vt, depth + 1),
            )),
            (RtKind::Struct(d, a, sizes), RtKind::Struct(e, b, _)) if d == e => {
                self.node(RtKind::Struct(*d, all(a, b), sizes.clone()))
            }
            (RtKind::Enum(d, a), RtKind::Enum(e, b)) if d == e => {
                self.enum_node(*d, all(a, b), false)
            }
            _ => Rc::clone(ty),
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
        self.join_at(a, b, 0, false)
    }

    /// The one type a type variable binds when `a` meets `b`, as typed
    /// inference has it: as [`Types::join`], except that two known sizes
    /// that differ clash instead of widening (`same(zeros(2), zeros(3))`
    /// is a compile error), and a `_` on the left stays `_`.
    pub(crate) fn unify(&self, a: &Rc<RtTy>, b: &Rc<RtTy>) -> Result<Rc<RtTy>, Clash> {
        if holds(a, b)? {
            return Ok(Rc::clone(a));
        }
        self.join_at(a, b, 0, true)
    }

    fn join_at(
        &self,
        a: &Rc<RtTy>,
        b: &Rc<RtTy>,
        depth: usize,
        strict: bool,
    ) -> Result<Rc<RtTy>, Clash> {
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
                    (Some(p), Some(q)) => Some(join_sizes(p, q, strict)?),
                };
                RtKind::Tensor { dt, dims }
            }
            (RtKind::Enum(d, x), RtKind::Enum(e, y)) => {
                if d != e {
                    return Err(Clash);
                }
                if x.is_empty() || y.is_empty() {
                    return Ok(Rc::clone(if x.is_empty() { b } else { a }));
                }
                RtKind::Enum(*d, self.join_args(x, y, depth, strict)?)
            }
            (RtKind::Struct(d, x, m), RtKind::Struct(e, y, n)) => {
                if d != e {
                    return Err(Clash);
                }
                RtKind::Struct(
                    *d,
                    self.join_args(x, y, depth, strict)?,
                    join_sizes(m, n, strict)?,
                )
            }
            (RtKind::List(x), RtKind::List(y)) => {
                RtKind::List(self.join_at(x, y, depth + 1, strict)?)
            }
            (RtKind::Map(k1, v1), RtKind::Map(k2, v2)) => RtKind::Map(
                self.join_at(k1, k2, depth + 1, strict)?,
                self.join_at(v1, v2, depth + 1, strict)?,
            ),
            (RtKind::Layer(d), RtKind::Layer(e)) if d == e => return Ok(Rc::clone(a)),
            (RtKind::Str, RtKind::Str)
            | (RtKind::Unit, RtKind::Unit)
            | (RtKind::Range, RtKind::Range) => return Ok(Rc::clone(a)),
            _ => return Err(Clash),
        };
        Ok(self.node(kind))
    }

    fn join_args(
        &self,
        x: &[Rc<RtTy>],
        y: &[Rc<RtTy>],
        depth: usize,
        strict: bool,
    ) -> Result<Box<[Rc<RtTy>]>, Clash> {
        x.iter()
            .zip(y)
            .map(|(p, q)| self.join_at(p, q, depth + 1, strict))
            .collect()
    }

    /// The carried type of a list after `v` joins it, or `None` when it
    /// already holds `v` (the common case, decided without building a node
    /// for a tensor, a list or an enum).
    pub(crate) fn add(&self, carried: &Rc<RtTy>, v: &Value) -> Result<Option<Rc<RtTy>>, Clash> {
        crate::work::compared();
        match (&carried.kind, v) {
            (
                RtKind::Tensor {
                    dt,
                    dims: Some(dims),
                },
                Value::Tensor(t),
            ) if join_dt(*dt, Self::tensor_dt(t)) == Ok(*dt)
                && dims.len() == t.shape().len()
                && dims
                    .iter()
                    .zip(t.shape())
                    .all(|(d, n)| d.is_none_or(|d| d == *n)) =>
            {
                return Ok(None);
            }
            (RtKind::Str, Value::Str(_)) => return Ok(None),
            // A struct of the sizes the list carries: no node is built.
            (RtKind::Struct(d, args, sizes), Value::Struct(a))
                if *d == a.def
                    && args.is_empty()
                    && self.m.struct_of(a.def).is_some_and(|l| {
                        l.dims
                            .iter()
                            .zip(sizes.iter())
                            .all(|(d, n)| n.is_none() || *n == self.size_of(a, *d))
                    }) =>
            {
                return Ok(None);
            }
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
            RtKind::Struct(d, args, _) | RtKind::Enum(d, args) => {
                out.push_str(self.m.def_name(*d));
                let sizes: &[Option<usize>] = match &t.kind {
                    RtKind::Struct(_, _, sizes) => sizes,
                    _ => &[],
                };
                if args.len() + sizes.len() > 0 {
                    out.push('[');
                    for (i, n) in sizes.iter().enumerate() {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        out.push_str(&n.map_or_else(|| "_".to_owned(), |n| n.to_string()));
                    }
                    for (i, a) in args.iter().enumerate() {
                        if i + sizes.len() > 0 {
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
            RtKind::Map(k, v) => {
                out.push_str("map[");
                self.write(out, k, depth + 1);
                out.push_str(", ");
                self.write(out, v, depth + 1);
                out.push(']');
            }
        }
    }
}

/// [`OPEN`] if a size is `_`.
fn open_flag(sizes: &[Option<usize>]) -> u8 {
    if sizes.contains(&None) { OPEN } else { 0 }
}

/// The sizes that hold both: one that differs is `_`, or a clash if `strict`,
/// where a `_` on the left stays `_`.
fn join_sizes(p: &[Option<usize>], q: &[Option<usize>], strict: bool) -> Result<Sizes, Clash> {
    if p.len() != q.len() {
        return Err(Clash);
    }
    p.iter()
        .zip(q)
        .map(|(x, y)| match (x, y) {
            _ if x == y => Ok(*x),
            (Some(_), Some(_)) if strict => Err(Clash),
            (Some(_), None) if strict => Ok(*x),
            _ => Ok(None),
        })
        .collect()
}

/// A size as a closed type carries it: `Some(None)` for `_`, and `None` for
/// one that isn't a constant.
fn closed_dim(d: &Dim) -> Option<Option<usize>> {
    match d {
        Dim::Unknown => Some(None),
        Dim::Known(p) => Some(Some(usize::try_from(p.as_constant()?).ok()?)),
    }
}

/// A constant size, or `None`.
fn constant_dim(d: &Dim) -> Option<usize> {
    closed_dim(d).flatten()
}

/// True if `d` is the size variable `var` alone.
fn is_var(d: &Dim, var: DefId) -> bool {
    d.poly().and_then(|p| p.as_atom()) == Some(Atom::Name(var))
}

/// Where a tensor of type `t` and rank `rank` has the size `var`.
fn size_at(t: &TensorTy, var: DefId, rank: usize) -> Option<usize> {
    let (p, s) = (&t.shape.prefix, &t.shape.suffix);
    p.iter().position(|d| is_var(d, var)).or_else(|| {
        let i = s.iter().position(|d| is_var(d, var))?;
        rank.checked_sub(s.len()).map(|start| start + i)
    })
}

/// The size `var`, written in `ty`, that the carried type `got` says.
fn size_in(ty: &Ty, got: &RtTy, var: DefId) -> Option<usize> {
    let args =
        |args: &[Ty], got: &[Rc<RtTy>]| args.iter().zip(got).find_map(|(a, g)| size_in(a, g, var));
    match (ty, &got.kind) {
        (Ty::Tensor(t), RtKind::Tensor { dims: Some(n), .. }) => {
            size_at(t, var, n.len()).and_then(|i| n.get(i).copied().flatten())
        }
        (Ty::Struct { dims, args: a, .. }, RtKind::Struct(_, b, n)) => dims
            .iter()
            .position(|d| is_var(d, var))
            .and_then(|i| n.get(i).copied().flatten())
            .or_else(|| args(a, b)),
        (Ty::Enum { args: a, .. }, RtKind::Enum(_, b)) => args(a, b),
        (Ty::List { args: a }, RtKind::List(b)) => size_in(a.first()?, b, var),
        (Ty::Map { args: a }, RtKind::Map(k, v)) => {
            size_in(a.first()?, k, var).or_else(|| size_in(a.get(1)?, v, var))
        }
        _ => None,
    }
}

/// True if `ty` names a type parameter.
pub(crate) fn names_param(ty: &Ty) -> bool {
    match ty {
        Ty::Param(_) => true,
        Ty::Enum { args, .. } | Ty::Struct { args, .. } | Ty::List { args } | Ty::Map { args } => {
            args.iter().any(names_param)
        }
        _ => false,
    }
}

/// True if the checker knows all of the key type `ty`, up to type parameters, which each
/// call has one type for. So two values of this static type have one type when they run.
pub(crate) fn known_key(ty: &Ty, depth: usize) -> bool {
    match ty {
        _ if depth > MAX_DEPTH => false,
        Ty::Tensor(t) => {
            matches!(t.dtype, Dt::Known(_)) && t.shape.prefix.is_empty() && t.shape.rest.is_none()
        }
        Ty::Str | Ty::Param(_) => true,
        Ty::Struct { dims, args, .. } => {
            dims.is_empty() && args.iter().all(|a| known_key(a, depth + 1))
        }
        Ty::Enum { args, .. } | Ty::List { args } => args.iter().all(|a| known_key(a, depth + 1)),
        _ => false,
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
            (RtKind::Struct(d, p, m), RtKind::Struct(e, q, n)) => {
                if d != e {
                    return Err(Clash);
                }
                if m.iter().zip(n.iter()).any(|(m, n)| m.is_some() && m != n) {
                    held = false;
                }
                work.extend(p.iter().zip(q.iter()));
            }
            (RtKind::Enum(d, p), RtKind::Enum(e, q)) => {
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
            (RtKind::Map(a, b), RtKind::Map(c, d)) => {
                work.push((a, c));
                work.push((b, d));
            }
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
        // Compared by its values; never a key (decision 202).
        Ty::Map { args } => NOT_KEY | args.get(1).map_or(0, |a| static_flags(a, defs, depth + 1)),
        Ty::Unit | Ty::Range | Ty::Layer { .. } => NOT_EQ,
    }
}

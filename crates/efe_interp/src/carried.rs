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
//!   `l = [l]` a million times), so it is dropped, compared, joined and
//!   rebuilt with work lists, at any depth (decision 308). Only the text of an
//!   error stops at a depth.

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

/// How many levels of a type the text of an error shows. Past them, `…`.
const SHOWN: usize = 16;

/// Types to compare: a written one, and what a value carries for it.
pub(crate) type Pair<'t> = (&'t Ty, &'t Rc<RtTy>);

/// Pairs of types still to compare, in the order a reader has them. The first
/// of some new ones is handed out next without being stored, so a type that is
/// only deep allocates nothing.
pub(crate) struct Pairs<'t> {
    next: Option<Pair<'t>>,
    rest: Vec<Pair<'t>>,
}

impl<'t> Pairs<'t> {
    pub(crate) fn new(want: &'t Ty, got: &'t Rc<RtTy>) -> Self {
        Self {
            next: Some((want, got)),
            rest: Vec::new(),
        }
    }

    /// The next pair.
    pub(crate) fn pop(&mut self) -> Option<Pair<'t>> {
        self.next.take().or_else(|| self.rest.pop())
    }

    /// The parts of the pair handed out last.
    pub(crate) fn add<G>(&mut self, want: &'t [Ty], got: G)
    where
        G: IntoIterator<Item = &'t Rc<RtTy>>,
        G::IntoIter: DoubleEndedIterator + ExactSizeIterator,
    {
        let mut parts = want.iter().zip(got);
        self.next = parts.next();
        self.rest.extend(parts.rev());
    }
}

/// What the variables in a type stand for in one call.
#[derive(Clone, Copy, Default)]
pub(crate) struct Stands<'a> {
    /// The type parameters, and the type of each.
    pub(crate) params: &'a [DefId],
    pub(crate) args: &'a [Rc<RtTy>],
    /// The element-type variables that are bound.
    pub(crate) dtypes: Option<&'a HashMap<DefId, ElemType>>,
}

/// Each element type that a value of type `got` has where `want` names an element-type
/// variable, with the variable. Without recursion.
pub(crate) fn named_elements(want: &Ty, got: &Rc<RtTy>, mut found: impl FnMut(DefId, RtDt)) {
    let mut todo = Pairs::new(want, got);
    while let Some((want, got)) = todo.pop() {
        match (want, &got.kind) {
            (Ty::Tensor(t), RtKind::Tensor { dt, .. }) => {
                if let Dt::Param(var) = t.dtype {
                    found(var, *dt);
                }
            }
            (Ty::Enum { def, args }, RtKind::Enum(d, have))
            | (Ty::Struct { def, args, .. }, RtKind::Struct(d, have, _))
                if d == def =>
            {
                todo.add(args, have.iter());
            }
            (Ty::List { args }, RtKind::List(item)) => todo.add(args, [item]),
            (Ty::Map { args }, RtKind::Map(k, v)) => todo.add(args, [k, v]),
            _ => {}
        }
    }
}

/// The type arguments of `ty`: a list's item type and a map's two among them.
fn type_args(ty: &Ty) -> &[Ty] {
    match ty {
        Ty::Enum { args, .. } | Ty::Struct { args, .. } | Ty::List { args } | Ty::Map { args } => {
            args
        }
        _ => &[],
    }
}

/// `ty` and every type in it, each before its arguments, without recursion.
pub(crate) fn parts(ty: &Ty) -> impl Iterator<Item = &Ty> {
    let (mut next, mut rest) = (Some(ty), Vec::new());
    std::iter::from_fn(move || {
        let ty = next.take().or_else(|| rest.pop())?;
        let mut args = type_args(ty).iter();
        next = args.next();
        rest.extend(args.rev());
        Some(ty)
    })
}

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

/// A closed type by its parts, which are shared nodes and so stand for
/// themselves by address: two closed types are one node if they are equal.
#[derive(PartialEq, Eq, Hash)]
enum Closed {
    Tensor(ElemType, Sizes),
    List(usize),
    Map(usize, usize),
    Struct(DefId, Box<[usize]>, Sizes),
    Enum(DefId, Box<[usize]>),
}

/// What [`Types::settle`] gave for the deep types of one conversion. A value
/// settles its type at every level, and each is a part of the one above, so
/// without this a deep value would cost the square of its depth. The nodes are
/// kept, since their addresses are the key.
#[derive(Default)]
pub(crate) struct Settled {
    /// Kept from the first type that is more than [`Settled::DEEP`] levels deep.
    seen: Option<Pointers>,
}

/// A type, its target and what the type settled as, by the addresses of the
/// first two.
type Pointers = HashMap<(usize, usize), [Rc<RtTy>; 3]>;

impl Settled {
    const DEEP: usize = 64;

    fn key(ty: &Rc<RtTy>, target: &Rc<RtTy>) -> (usize, usize) {
        (Rc::as_ptr(ty) as usize, Rc::as_ptr(target) as usize)
    }

    fn get(&self, ty: &Rc<RtTy>, target: &Rc<RtTy>) -> Option<Rc<RtTy>> {
        let [_, _, settled] = self.seen.as_ref()?.get(&Self::key(ty, target))?;
        Some(Rc::clone(settled))
    }
}

/// A step of joining two types, or of settling one: a pair to visit, or a node
/// like this one to make from the last parts done, with these sizes.
enum Step<'t> {
    Go(&'t Rc<RtTy>, &'t Rc<RtTy>),
    Make(&'t Rc<RtTy>, &'t Rc<RtTy>, Sizes),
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
    interned: RefCell<HashMap<Closed, Rc<RtTy>>>,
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
        let (t, closed) = self.written(ty, Stands::default());
        closed.then_some(t)
    }

    /// What a value of static type `ty` converts to (decision 197): its
    /// known parts, with `params` read as `args` and anything not known
    /// unknown. A closed type is its interned node.
    pub(crate) fn target(&self, ty: &Ty, params: &[DefId], args: &[Rc<RtTy>]) -> Rc<RtTy> {
        let dtypes = None;
        let stands = Stands {
            params,
            args,
            dtypes,
        };
        self.target_in(ty, stands)
    }

    /// [`Types::target`] of a type that also names element-type variables.
    pub(crate) fn target_in(&self, ty: &Ty, stands: Stands<'_>) -> Rc<RtTy> {
        self.written(ty, stands).0
    }

    /// The node of `ty` as [`Types::target`] has it, and whether it is closed.
    fn written(&self, ty: &Ty, stands: Stands<'_>) -> (Rc<RtTy>, bool) {
        // Lists around a type need only be counted.
        let (mut inner, mut lists) = (ty, 0);
        while let Ty::List { args } = inner {
            let [elem] = args.as_slice() else { break };
            (inner, lists) = (elem, lists + 1);
        }
        let mut node = self
            .written_leaf(inner, stands)
            .unwrap_or_else(|| self.written_parts(inner, stands));
        for _ in 0..lists {
            node = self.written_list(node);
        }
        node
    }

    fn written_list(&self, (elem, closed): (Rc<RtTy>, bool)) -> (Rc<RtTy>, bool) {
        if !closed {
            return (self.node(RtKind::List(elem)), false);
        }
        let key = Closed::List(Rc::as_ptr(&elem) as usize);
        (self.intern(key, || self.shared(RtKind::List(elem))), true)
    }

    /// [`Types::written`] of a type with arguments, built from its innermost
    /// types outwards, with a work list.
    fn written_parts(&self, ty: &Ty, stands: Stands<'_>) -> (Rc<RtTy>, bool) {
        // A type, and whether its arguments are done.
        let mut work = vec![(ty, false)];
        let mut done: Vec<(Rc<RtTy>, bool)> = Vec::new();
        while let Some((ty, ready)) = work.pop() {
            let inner = type_args(ty);
            if ready && matches!(ty, Ty::List { .. }) {
                let elem = done.pop().unwrap_or_else(|| (self.unknown(), false));
                done.push(self.written_list(elem));
            } else if ready {
                let inner = done.split_off(done.len() - inner.len());
                done.push(self.written_node(ty, inner));
            } else if let Some(leaf) = self.written_leaf(ty, stands) {
                done.push(leaf);
            } else {
                work.push((ty, true));
                work.extend(inner.iter().rev().map(|a| (a, false)));
            }
        }
        done.pop().unwrap_or_else(|| (self.unknown(), false))
    }

    /// [`Types::written`] of a type without arguments and sizes of its own.
    fn written_leaf(&self, ty: &Ty, stands: Stands<'_>) -> Option<(Rc<RtTy>, bool)> {
        Some(match ty {
            Ty::Param(p) => {
                let arg = stands.params.iter().position(|q| q == p);
                let arg = arg.and_then(|i| stands.args.get(i));
                (arg.map_or_else(|| self.unknown(), Rc::clone), false)
            }
            Ty::Tensor(t) => {
                let known = match t.dtype {
                    Dt::Known(e) => Some(e),
                    Dt::Param(d) => stands.dtypes.and_then(|of| of.get(&d).copied()),
                    _ => None,
                };
                let Some(e) = known else {
                    return Some((self.unknown(), false));
                };
                if t.shape.rest.is_some() {
                    let dt = RtDt::Known(e);
                    return Some((self.node(RtKind::Tensor { dt, dims: None }), false));
                }
                self.written_tensor(e, &t.shape.prefix)
            }
            Ty::Str => (self.text(), true),
            Ty::Unit => (Rc::clone(&self.unit), true),
            Ty::Range => (Rc::clone(&self.range), true),
            Ty::Layer { def, .. } => (self.plain(*def, true), true),
            Ty::Enum { def, args } if args.is_empty() => (self.plain(*def, false), true),
            Ty::Struct { def, dims, args } if args.is_empty() && dims.is_empty() => {
                (self.plain(*def, false), true)
            }
            Ty::Enum { .. } | Ty::Struct { .. } => return None,
            Ty::List { args } if args.len() == 1 => return None,
            Ty::Map { args } if args.len() == 2 => return None,
            _ => (self.unknown(), false),
        })
    }

    fn written_tensor(&self, e: ElemType, shape: &[Dim]) -> (Rc<RtTy>, bool) {
        let dt = RtDt::Known(e);
        if shape.is_empty() {
            return (self.scalar(dt), true);
        }
        let dims: Sizes = shape.iter().map(constant_dim).collect();
        if shape.iter().any(|d| closed_dim(d).is_none()) {
            let dims = Some(dims);
            return (self.node(RtKind::Tensor { dt, dims }), false);
        }
        let key = Closed::Tensor(e, dims.clone());
        let dims = Some(dims);
        let node = || self.shared(RtKind::Tensor { dt, dims });
        (self.intern(key, node), true)
    }

    /// [`Types::written`] of a map, a struct or an enum whose arguments are done.
    fn written_node(&self, ty: &Ty, inner: Vec<(Rc<RtTy>, bool)>) -> (Rc<RtTy>, bool) {
        let mut closed = inner.iter().all(|(_, closed)| *closed);
        let at: Box<[usize]> = inner.iter().map(|(t, _)| Rc::as_ptr(t) as usize).collect();
        let args: Box<[Rc<RtTy>]> = inner.into_iter().map(|(t, _)| t).collect();
        let (key, kind) = match (ty, &*args) {
            (Ty::Map { .. }, [k, v]) => (
                Closed::Map(at[0], at[1]),
                RtKind::Map(Rc::clone(k), Rc::clone(v)),
            ),
            (Ty::Struct { def, dims, .. }, _) => {
                closed &= dims.iter().all(|d| closed_dim(d).is_some());
                let sizes: Sizes = dims.iter().map(constant_dim).collect();
                (
                    Closed::Struct(*def, at, sizes.clone()),
                    RtKind::Struct(*def, args, sizes),
                )
            }
            (Ty::Enum { def, .. }, _) => {
                let node = |closed| self.enum_node(*def, args, closed);
                return match closed {
                    true => (self.intern(Closed::Enum(*def, at), || node(true)), true),
                    false => (node(false), false),
                };
            }
            _ => return (self.unknown(), false),
        };
        match closed {
            true => (self.intern(key, || self.shared(kind)), true),
            false => (self.node(kind), false),
        }
    }

    /// The one node of the closed type `key`, made by `node` the first time.
    fn intern(&self, key: Closed, node: impl FnOnce() -> Rc<RtTy>) -> Rc<RtTy> {
        if let Some(n) = self.interned.borrow().get(&key) {
            return Rc::clone(n);
        }
        let n = node();
        self.interned.borrow_mut().insert(key, Rc::clone(&n));
        n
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
                if let Err(param) = self.bind_params(&f.ty, &got, params, &mut binds, LOOSE) {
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
    ) -> Result<(), usize> {
        let mut todo = Pairs::new(want, got);
        while let Some((want, got)) = todo.pop() {
            match (want, &got.kind) {
                (_, RtKind::Unknown) => {}
                (Ty::Param(p), _) => {
                    let Some(i) = params.iter().position(|q| q == p) else {
                        continue;
                    };
                    let joined = match &binds[i] {
                        None => Rc::clone(got),
                        Some(old) if loose & 1 << (i % 128) == 0 => {
                            self.unify(old, got).map_err(|Clash| i)?
                        }
                        Some(old) => self.join(old, got).map_err(|Clash| i)?,
                    };
                    binds[i] = Some(joined);
                }
                (Ty::List { args }, RtKind::List(elem)) => todo.add(args, [elem]),
                (Ty::Map { args }, RtKind::Map(k, v)) => todo.add(args, [k, v]),
                (Ty::Enum { def, args }, RtKind::Enum(d, got))
                | (Ty::Struct { def, args, .. }, RtKind::Struct(d, got, _))
                    if def == d =>
                {
                    todo.add(args, got.iter());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// `ty`, what a value carries, once its untyped numbers have become what
    /// `target` says: everything else stays, sizes too. As the specification
    /// has it, a carried type only gains, so an emptied list still carries one.
    pub(crate) fn settle(
        &self,
        ty: &Rc<RtTy>,
        target: &Rc<RtTy>,
        settled: &mut Settled,
    ) -> Rc<RtTy> {
        if let Some(t) = settled.get(ty, target) {
            return t;
        }
        // Lists around a type need only be counted.
        let (mut from, mut to, mut lists) = (ty, target, 0);
        while lists < Settled::DEEP {
            crate::work::compared();
            if let Some(mut t) = self.settle_leaf(from, to) {
                for _ in 0..lists {
                    t = self.node(RtKind::List(t));
                }
                return t;
            }
            let (RtKind::List(a), RtKind::List(b)) = (&from.kind, &to.kind) else {
                break;
            };
            (from, to, lists) = (a, b, lists + 1);
        }
        let mut work = vec![Step::Go(ty, target)];
        let mut done: Vec<Rc<RtTy>> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                Step::Go(ty, target) => {
                    crate::work::compared();
                    if let Some(leaf) = self.settle_leaf(ty, target) {
                        done.push(leaf);
                        continue;
                    }
                    if let Some(t) = settled.get(ty, target) {
                        done.push(t);
                        continue;
                    }
                    if work.len() > Settled::DEEP {
                        settled.seen.get_or_insert_default();
                    }
                    let sizes = match &ty.kind {
                        RtKind::Struct(_, _, sizes) => sizes.clone(),
                        _ => Box::default(),
                    };
                    work.push(Step::Make(ty, target, sizes));
                    go(&mut work, &ty.kind, &target.kind);
                }
                Step::Make(ty, target, sizes) => {
                    let made = match self.remake(&ty.kind, sizes, &mut done) {
                        RtKind::Enum(d, args) => self.enum_node(d, args, false),
                        kind => self.node(kind),
                    };
                    if let Some(seen) = &mut settled.seen {
                        let nodes = [ty, target, &made].map(Rc::clone);
                        seen.insert(Settled::key(ty, target), nodes);
                    }
                    done.push(made);
                }
            }
        }
        done.pop().unwrap_or_else(|| Rc::clone(ty))
    }

    /// [`Types::settle`] where that needs no parts; `None` for two types of
    /// one kind that have some.
    fn settle_leaf(&self, ty: &Rc<RtTy>, target: &Rc<RtTy>) -> Option<Rc<RtTy>> {
        if ty.flags & WEAK == 0 || target.flags & HAS_DT == 0 {
            return Some(Rc::clone(ty));
        }
        match (&ty.kind, &target.kind) {
            (RtKind::Tensor { dt, dims }, RtKind::Tensor { dt: to, .. }) => {
                Some(match join_dt(*dt, *to) {
                    Ok(dt) => self.node(RtKind::Tensor {
                        dt,
                        dims: dims.clone(),
                    }),
                    Err(Clash) => Rc::clone(ty),
                })
            }
            (RtKind::List(_), RtKind::List(_)) | (RtKind::Map(..), RtKind::Map(..)) => None,
            (RtKind::Struct(d, a, _), RtKind::Struct(e, b, _))
            | (RtKind::Enum(d, a), RtKind::Enum(e, b))
                if d == e && a.len() == b.len() =>
            {
                None
            }
            _ => Some(Rc::clone(ty)),
        }
    }

    /// The kind of `like`, a type with parts, over the last nodes of `done`.
    fn remake(&self, like: &RtKind, sizes: Sizes, done: &mut Vec<Rc<RtTy>>) -> RtKind {
        let mut take = |n: usize| done.split_off(done.len() - n);
        match like {
            RtKind::Struct(d, args, _) => {
                RtKind::Struct(*d, take(args.len()).into_boxed_slice(), sizes)
            }
            RtKind::Enum(d, args) => RtKind::Enum(*d, take(args.len()).into_boxed_slice()),
            RtKind::Map(..) => {
                let v = done.pop().unwrap_or_else(|| self.unknown());
                let k = done.pop().unwrap_or_else(|| self.unknown());
                RtKind::Map(k, v)
            }
            // Only types with parts come here.
            _ => RtKind::List(done.pop().unwrap_or_else(|| self.unknown())),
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
        self.join_parts(a, b, false)
    }

    /// The one type a type variable binds when `a` meets `b`, as typed
    /// inference has it: as [`Types::join`], except that two known sizes
    /// that differ clash instead of widening (`same(zeros(2), zeros(3))`
    /// is a compile error), and a `_` on the left stays `_`.
    pub(crate) fn unify(&self, a: &Rc<RtTy>, b: &Rc<RtTy>) -> Result<Rc<RtTy>, Clash> {
        if holds(a, b)? {
            return Ok(Rc::clone(a));
        }
        self.join_parts(a, b, true)
    }

    /// The join of two types, with a work list: their parts are joined before
    /// the node that holds them is made.
    fn join_parts(&self, a: &Rc<RtTy>, b: &Rc<RtTy>, strict: bool) -> Result<Rc<RtTy>, Clash> {
        if let Some(leaf) = self.join_leaf(a, b, strict)? {
            return Ok(leaf);
        }
        let mut work = vec![Step::Go(a, b)];
        let mut done: Vec<Rc<RtTy>> = Vec::new();
        while let Some(step) = work.pop() {
            match step {
                Step::Go(a, b) => {
                    crate::work::compared();
                    if let Some(leaf) = self.join_leaf(a, b, strict)? {
                        done.push(leaf);
                        continue;
                    }
                    let sizes = match (&a.kind, &b.kind) {
                        (RtKind::Struct(_, _, m), RtKind::Struct(_, _, n)) => {
                            join_sizes(m, n, strict)?
                        }
                        _ => Box::default(),
                    };
                    work.push(Step::Make(a, b, sizes));
                    go(&mut work, &a.kind, &b.kind);
                }
                Step::Make(a, _, sizes) => {
                    let kind = self.remake(&a.kind, sizes, &mut done);
                    done.push(self.node(kind));
                }
            }
        }
        done.pop().ok_or(Clash)
    }

    /// The join of two types where that needs no parts; `None` for two of one
    /// kind that have some.
    fn join_leaf(
        &self,
        a: &Rc<RtTy>,
        b: &Rc<RtTy>,
        strict: bool,
    ) -> Result<Option<Rc<RtTy>>, Clash> {
        if Rc::ptr_eq(a, b) {
            return Ok(Some(Rc::clone(a)));
        }
        Ok(Some(match (&a.kind, &b.kind) {
            (RtKind::Unknown, _) => Rc::clone(b),
            (_, RtKind::Unknown) => Rc::clone(a),
            (RtKind::Tensor { dt: da, dims: xa }, RtKind::Tensor { dt: db, dims: xb }) => {
                let dt = join_dt(*da, *db)?;
                let dims = match (xa, xb) {
                    (None, x) | (x, None) => x.clone(),
                    (Some(p), Some(q)) => Some(join_sizes(p, q, strict)?),
                };
                self.node(RtKind::Tensor { dt, dims })
            }
            (RtKind::Enum(d, x), RtKind::Enum(e, y)) if d == e => match (x.len(), y.len()) {
                (0, _) => Rc::clone(b),
                (_, 0) => Rc::clone(a),
                _ => return Ok(None),
            },
            (RtKind::Struct(d, ..), RtKind::Struct(e, ..)) if d == e => return Ok(None),
            (RtKind::List(_), RtKind::List(_)) | (RtKind::Map(..), RtKind::Map(..)) => {
                return Ok(None);
            }
            (RtKind::Layer(d), RtKind::Layer(e)) if d == e => Rc::clone(a),
            (RtKind::Str, RtKind::Str)
            | (RtKind::Unit, RtKind::Unit)
            | (RtKind::Range, RtKind::Range) => Rc::clone(a),
            _ => return Err(Clash),
        }))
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
    /// `Option[str]`, `tensor[f32; 3, _]`. Past [`SHOWN`] levels, `…`.
    pub(crate) fn show(&self, t: &RtTy) -> String {
        let mut out = String::new();
        self.write(&mut out, t, 0);
        out
    }

    fn write(&self, out: &mut String, t: &RtTy, depth: usize) {
        if depth > SHOWN {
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

/// Adds the parts of two types of one kind to `work`, the first on top.
fn go<'t>(work: &mut Vec<Step<'t>>, a: &'t RtKind, b: &'t RtKind) {
    match (a, b) {
        (RtKind::List(x), RtKind::List(y)) => work.push(Step::Go(x, y)),
        (RtKind::Map(k1, v1), RtKind::Map(k2, v2)) => {
            work.push(Step::Go(v1, v2));
            work.push(Step::Go(k1, k2));
        }
        (RtKind::Struct(_, x, _), RtKind::Struct(_, y, _))
        | (RtKind::Enum(_, x), RtKind::Enum(_, y)) => {
            work.extend(x.iter().zip(y.iter()).rev().map(|(x, y)| Step::Go(x, y)));
        }
        _ => {}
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

/// The size `var`, written in `ty`, that the carried type `got` says: the
/// first one that it knows.
fn size_in(ty: &Ty, got: &Rc<RtTy>, var: DefId) -> Option<usize> {
    let mut todo = Pairs::new(ty, got);
    while let Some((ty, got)) = todo.pop() {
        let size = match (ty, &got.kind) {
            (Ty::Tensor(t), RtKind::Tensor { dims: Some(n), .. }) => {
                size_at(t, var, n.len()).and_then(|i| n.get(i).copied().flatten())
            }
            (Ty::Struct { dims, args, .. }, RtKind::Struct(_, got, n)) => {
                todo.add(args, got.iter());
                let i = dims.iter().position(|d| is_var(d, var));
                i.and_then(|i| n.get(i).copied().flatten())
            }
            (Ty::Enum { args, .. }, RtKind::Enum(_, got)) => {
                todo.add(args, got.iter());
                None
            }
            (Ty::List { args }, RtKind::List(elem)) => {
                todo.add(args, [elem]);
                None
            }
            (Ty::Map { args }, RtKind::Map(k, v)) => {
                todo.add(args, [k, v]);
                None
            }
            _ => None,
        };
        if size.is_some() {
            return size;
        }
    }
    None
}

/// True if `ty` names a type parameter.
pub(crate) fn names_param(ty: &Ty) -> bool {
    parts(ty).any(|t| matches!(t, Ty::Param(_)))
}

/// True if `ty` names an element-type variable.
pub(crate) fn names_element(ty: &Ty) -> bool {
    parts(ty).any(|t| matches!(t, Ty::Tensor(t) if matches!(t.dtype, Dt::Param(_))))
}

/// True if `a` and `b` are one key type that the checker knows all of, up to type
/// parameters, which each call has one type for. So two values of these static types have
/// one type when they run. The walk doesn't recurse (decision 308).
pub(crate) fn one_known_key(a: &Ty, b: &Ty) -> bool {
    // The parts come in one order, each before its arguments: where all agree so far, the
    // next two are at the same place.
    let mut others = parts(b);
    parts(a).all(|a| {
        others.next().is_some_and(|b| match (a, b) {
            (Ty::Tensor(t), Ty::Tensor(u)) => {
                matches!(t.dtype, Dt::Known(_))
                    && t.shape.prefix.is_empty()
                    && t.shape.rest.is_none()
                    && t == u
            }
            (Ty::Str, Ty::Str) | (Ty::List { .. }, Ty::List { .. }) => true,
            (Ty::Param(p), Ty::Param(q)) => p == q,
            (Ty::Enum { def: d, args: x }, Ty::Enum { def: e, args: y }) => {
                d == e && x.len() == y.len()
            }
            (
                Ty::Struct {
                    def: d,
                    dims,
                    args: x,
                },
                Ty::Struct {
                    def: e,
                    dims: others,
                    args: y,
                },
            ) => d == e && dims.is_empty() && others.is_empty() && x.len() == y.len(),
            _ => false,
        })
    })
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
                .fold(0, |f, field| f | static_flags(&field.ty, &flags));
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
fn static_flags(ty: &Ty, defs: &HashMap<DefId, u8>) -> u8 {
    let (mut flags, mut work) = (0, vec![ty]);
    while let Some(ty) = work.pop() {
        flags |= match ty {
            Ty::Param(_) | Ty::Unknown | Ty::Hole(_) | Ty::Error | Ty::Str | Ty::Never => 0,
            Ty::Tensor(t) => {
                let float = match t.dtype {
                    Dt::Known(ElemType::Num(d)) if crate::value::is_float(d) => FLOAT,
                    Dt::Weak(WeakKind::Float) => FLOAT,
                    _ => 0,
                };
                let shape = &t.shape;
                let scalar =
                    shape.rest.is_none() && shape.prefix.is_empty() && shape.suffix.is_empty();
                float | if scalar { 0 } else { NOT_EQ }
            }
            Ty::Enum { def, args } | Ty::Struct { def, args, .. } => {
                work.extend(args);
                defs.get(def).copied().unwrap_or(0)
            }
            Ty::List { args } => {
                work.extend(args);
                0
            }
            // Compared by its values; never a key (decision 202).
            Ty::Map { args } => {
                work.extend(args.get(1));
                NOT_KEY
            }
            Ty::Unit | Ty::Range | Ty::Layer { .. } => NOT_EQ,
        };
    }
    flags
}

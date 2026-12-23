//! The check of an item when it is read (decisions 272 and 273).
//!
//! A list, a map or a generic enum may carry a size its printed type names as
//! `_`. An item read from it may not: it is matched with the type the IR
//! prints for it, where it is read. Two things keep that cheap:
//!
//! - whether the printed type of a value names a size is settled when the
//!   program is loaded ([`claims_of`]);
//! - whether a carried type has an open size is one flag of its node
//!   ([`OPEN`]). Without it every item has the sizes the type names, since the
//!   container was held to its type where it was built or crossed a boundary.
//!
//! Which ops read an item is [`efe_ir::OpKind::items`], the list the
//! specification has.

use std::rc::Rc;

use efe_check::dim::{Atom, Dim, Poly};
use efe_check::ty::{Dt, Rest, Shape, Ty};
use efe_ir::{Function, Items, MatchArm, Module, OpKind, ValueId};
use efe_parser::Span;
use efe_resolve::DefId;

use super::checks::Binds;
use super::{Env, Frame, Interp, R, to_i64};
use crate::carried::{OPEN, RtDt, RtKind, RtTy, names_param};
use crate::error::Fail;
use crate::value::{ListVal, Value};

/// True if `ty` names a size: in itself, in what it holds, or as `own @Lin`,
/// whose sizes are those of the layer whose method this is.
fn names_sizes(ty: &Ty) -> bool {
    let known = |d: &Dim| matches!(d, Dim::Known(_));
    match ty {
        Ty::Tensor(t) => {
            t.shape.prefix.iter().chain(&t.shape.suffix).any(known)
                || matches!(t.shape.rest, Some(Rest::Param(_)))
        }
        Ty::Struct { dims, args, .. } => dims.iter().any(known) || args.iter().any(names_sizes),
        Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => {
            args.iter().any(names_sizes)
        }
        Ty::Layer { own, .. } => *own,
        _ => false,
    }
}

/// True if a call of `f` can give a value whose sizes only its caller's type
/// says: `f` returns a type parameter, or a size or rank that no tensor among
/// its parameters binds.
fn returns_what_it_reads(f: &Function) -> bool {
    let bound = |d: DefId| {
        f.params.iter().any(|p| {
            let Ty::Tensor(t) = &p.ty else { return false };
            t.shape.rest == Some(Rest::Param(d))
                || t.shape
                    .prefix
                    .iter()
                    .chain(&t.shape.suffix)
                    .any(|x| x.poly().and_then(|p| p.as_atom()) == Some(Atom::Name(d)))
        })
    };
    names_param(&f.ret) || f.vars.iter().any(|v| names_var(&f.ret, *v) && !bound(*v))
}

/// True if `ty` has the size or rank variable `d`.
fn names_var(ty: &Ty, d: DefId) -> bool {
    let rank = |ty: &Ty| matches!(ty, Ty::Tensor(t) if t.shape.rest == Some(Rest::Param(d)));
    super::names_size(ty, d)
        || match ty {
            Ty::Enum { args, .. }
            | Ty::Struct { args, .. }
            | Ty::List { args }
            | Ty::Map { args } => args.iter().any(|a| names_var(a, d)),
            _ => rank(ty),
        }
}

/// For each value of `f`, whether it is an item that is matched with its
/// printed type when it is read.
pub(super) fn claims_of(m: &Module, f: &Function) -> Vec<bool> {
    let mut out = vec![false; f.values.len()];
    let named = |v: ValueId| f.values.get(v.0 as usize).is_some_and(names_sizes);
    let mut work = vec![&f.body];
    while let Some(r) = work.pop() {
        for op in &r.ops {
            work.extend(op.kind.regions());
            if op.kind.items() != Items::Read {
                continue;
            }
            match &op.kind {
                OpKind::For { var, .. } => out[var.0 as usize] = named(*var),
                OpKind::Match { arms, .. } => {
                    for (_, b) in arms.iter().flat_map(|a| &a.binds) {
                        out[b.0 as usize] = named(*b);
                    }
                }
                OpKind::Call { func, .. } => {
                    out[op.result.0 as usize] =
                        named(op.result) && returns_what_it_reads(m.function(*func));
                }
                _ => out[op.result.0 as usize] = named(op.result),
            }
        }
    }
    out
}

/// For each parameter of `f`, whether its type names a size inside a
/// container, which entering the call compares with what the argument carries.
pub(super) fn sized_containers(m: &Module, f: &Function) -> Vec<bool> {
    let holds = |ty: &Ty| match ty {
        Ty::List { .. } | Ty::Map { .. } | Ty::Enum { .. } => names_sizes(ty),
        Ty::Struct { def, .. } => names_sizes(ty) && holds_container(m, *def, 0),
        _ => false,
    };
    f.params.iter().map(|p| holds(&p.ty)).collect()
}

/// True if a field of struct `def`, or of a struct in it, is a list, a map, an
/// enum or of a type parameter.
fn holds_container(m: &Module, def: DefId, depth: usize) -> bool {
    m.struct_of(def).is_some_and(|s| {
        s.fields.iter().any(|f| match &f.ty {
            Ty::List { .. } | Ty::Map { .. } | Ty::Enum { .. } | Ty::Param(_) => true,
            // A struct holds itself only through a container.
            Ty::Struct { def, .. } => depth < 64 && holds_container(m, *def, depth + 1),
            _ => false,
        })
    })
}

/// What a container carries, kept for the message of a call's result: the
/// container itself has moved into the call.
pub(super) enum Kept {
    List(Rc<RtTy>),
    Map(Rc<RtTy>, Rc<RtTy>),
    Enum(Rc<RtTy>),
}

/// The first container with an open size that `v` is, or that a field of it is.
fn open_container(v: &Value) -> Option<Kept> {
    match v {
        Value::List(l) if l.elem.flags & OPEN != 0 => Some(Kept::List(Rc::clone(&l.elem))),
        Value::Map(m) if (m.key.flags | m.val.flags) & OPEN != 0 => {
            Some(Kept::Map(Rc::clone(&m.key), Rc::clone(&m.val)))
        }
        Value::Enum(e) => {
            e.ty.as_ref()
                .filter(|t| t.flags & OPEN != 0)
                .map(|t| Kept::Enum(Rc::clone(t)))
        }
        Value::Struct(a) | Value::Layer(a) => a.fields.iter().find_map(open_container),
        _ => None,
    }
}

/// True if a tensor of the sizes `got`, `None` for `_`, surely has those that
/// `shape` names: constants, and variables bound already.
fn sizes_fit(shape: &Shape, got: impl ExactSizeIterator<Item = Option<usize>>, env: &Env) -> bool {
    shape.rest.is_none()
        && shape.prefix.len() == got.len()
        && shape.prefix.iter().zip(got).all(|(d, n)| match (d, n) {
            (Dim::Unknown, _) | (_, None) => true,
            (Dim::Known(p), Some(n)) => {
                let want = p.as_constant().or_else(|| match p.as_atom() {
                    Some(Atom::Name(d)) => env.dims.get(&d).copied(),
                    _ => None,
                });
                want == Some(to_i64(n))
            }
        })
}

/// [`Interp::fits_at_once`] for a list's items: `elem` is the type the list
/// carries for them, `ty` the one that is printed. A `_` it carries passes,
/// since the list may stay open.
fn carried_at_once(ty: &Ty, elem: &RtTy, env: &Env) -> bool {
    crate::work::compared();
    let (
        Ty::Tensor(t),
        RtKind::Tensor {
            dt: RtDt::Known(e),
            dims: Some(dims),
        },
    ) = (ty, &elem.kind)
    else {
        return false;
    };
    t.dtype == Dt::Known(*e) && sizes_fit(&t.shape, dims.iter().copied(), env)
}

impl<'m> Interp<'m, '_> {
    /// True if value `id` is an item matched with its printed type.
    #[inline(always)]
    pub(super) fn claims(&self, fr: &Frame, id: ValueId) -> bool {
        self.claims[fr.func.0 as usize][id.0 as usize]
    }

    /// `v`, read as value `id` from a container whose carried type has the
    /// flags `flags`, matched with `id`'s printed type where a size of it is
    /// open. `what` names it in the message, asked for only on a mismatch.
    #[inline(always)]
    pub(super) fn read_item(
        &self,
        fr: &mut Frame,
        id: ValueId,
        flags: u8,
        v: Value,
        at: Span,
        what: impl FnOnce(&Self) -> String,
    ) -> R<Value> {
        if flags & OPEN == 0 || !self.claims(fr, id) {
            return Ok(v);
        }
        self.match_item(fr, id, v, at, what)
    }

    /// `v` matched with the printed type of `id`. A size variable of the
    /// function that nothing has bound yet takes the value's size, for the
    /// rest of the call.
    #[inline(never)]
    pub(super) fn match_item(
        &self,
        fr: &mut Frame,
        id: ValueId,
        v: Value,
        at: Span,
        what: impl FnOnce(&Self) -> String,
    ) -> R<Value> {
        let ty = &self.m.function(fr.func).values[id.0 as usize];
        if self.fits_at_once(&v, ty, &fr.env) {
            return Ok(v);
        }
        self.match_whole(&v, ty, &mut fr.env).map_err(|e| {
            let what = what(self);
            let shown = self.types.show(&self.types.of_value(&v));
            let e = self.mismatch(e, &what, ty, &shown, &fr.env).hint(
                "a container that carries `_` for a size may hold items of any size there, \
                 so each one is compared with its type when it is read",
            );
            self.fail(e, at)
        })
    }

    /// True if `v` is a tensor with the sizes `ty` names, or a list that
    /// carries them, and all are known already. False says nothing: the full
    /// comparison decides.
    fn fits_at_once(&self, v: &Value, ty: &Ty, env: &Env) -> bool {
        match (ty, v) {
            (Ty::Tensor(t), Value::Tensor(x)) => {
                sizes_fit(&t.shape, x.shape().iter().map(|n| Some(*n)), env)
            }
            (Ty::List { args }, Value::List(l)) => args
                .first()
                .is_some_and(|a| carried_at_once(a, &l.elem, env)),
            _ => false,
        }
    }

    /// `v` against `ty`: itself, then what the containers in it carry, whose
    /// open sizes pass, then the sizes written as arithmetic.
    fn match_whole(&self, v: &Value, ty: &Ty, env: &mut Env) -> Result<Value, Fail> {
        let mut deferred = Vec::new();
        let new = self.conform(v.clone(), ty, env, &mut deferred)?;
        if self.carried_sizes(&new, ty, env, &mut deferred).is_some() {
            return Err(Fail::new(""));
        }
        self.deferred(deferred, env, "an item that is read")?;
        Ok(new)
    }

    /// The sizes argument `v` carries, matched with those its parameter's type
    /// `ty` names, once the tensors are: the text of the carried type if they
    /// don't fit. It binds the size variables only containers know.
    #[inline(never)]
    pub(super) fn argument_sizes(
        &self,
        v: &Value,
        ty: &Ty,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Option<String> {
        // A list's element type directly, without a node for the list.
        if let (Ty::List { args }, Value::List(l)) = (ty, v) {
            if args
                .first()
                .is_some_and(|a| carried_at_once(a, &l.elem, env))
            {
                return None;
            }
            let fits = args.first().is_none_or(|a| {
                self.fit(a, &l.elem, env, deferred, &mut Binds::new(), 0, 0)
                    .is_ok()
            });
            if fits {
                return None;
            }
            return Some(self.types.show(&self.types.of_value(v)));
        }
        self.carried_sizes(v, ty, env, deferred)
    }

    /// The bindings of `arm`, just made from an enum that carries `ty`.
    #[inline(never)]
    pub(super) fn match_bindings(
        &self,
        fr: &mut Frame,
        arm: &MatchArm,
        ty: &Rc<RtTy>,
        at: Span,
    ) -> R<()> {
        for (i, b) in &arm.binds {
            if !self.claims(fr, *b) {
                continue;
            }
            if let Some(v) = fr.values[b.0 as usize].take() {
                let v = self.match_item(fr, *b, v, at, |this| {
                    let name = arm
                        .patterns
                        .iter()
                        .find_map(|p| match p {
                            efe_ir::ArmPattern::Variant { def, variant } => {
                                let v = this.m.enum_of(*def)?.variants.get(*variant as usize)?;
                                v.fields.get(*i as usize).map(|f| f.name.as_str())
                            }
                            _ => None,
                        })
                        .unwrap_or("?");
                    format!("field `{name}` of the `{}`", this.types.show(ty))
                })?;
                fr.values[b.0 as usize] = Some(v);
            }
        }
        Ok(())
    }

    /// Item `i` of `list`, read as value `id`.
    #[inline(always)]
    pub(super) fn read_list(
        &self,
        fr: &mut Frame,
        id: ValueId,
        list: &ListVal,
        v: Value,
        at: Span,
    ) -> R<Value> {
        self.read_item(fr, id, list.elem.flags, v, at, |this| {
            this.item_of(&Kept::List(Rc::clone(&list.elem)))
        })
    }

    /// What a message calls an item read from a container.
    #[cold]
    pub(super) fn item_of(&self, from: &Kept) -> String {
        match from {
            Kept::List(_) => format!("this item of a `{}`", self.kept_text(from)),
            Kept::Map(..) => format!("this value of a `{}`", self.kept_text(from)),
            Kept::Enum(_) => format!("this field of the `{}`", self.kept_text(from)),
        }
    }

    fn kept_text(&self, from: &Kept) -> String {
        let t = match from {
            Kept::List(e) => self.types.node(RtKind::List(Rc::clone(e))),
            Kept::Map(k, v) => self.types.node(RtKind::Map(Rc::clone(k), Rc::clone(v))),
            Kept::Enum(t) => Rc::clone(t),
        };
        self.types.show(&t)
    }

    /// The first container with an open size among `args`.
    pub(super) fn open_argument(args: &[Value]) -> Option<Kept> {
        args.iter().find_map(open_container)
    }

    /// What a message calls the result of a call of `name`, which read it from
    /// `from`, if a container was seen.
    #[cold]
    pub(super) fn result_of(&self, name: &str, from: Option<&Kept>) -> String {
        match from {
            Some(k) => format!("what `{name}` read from a `{}`", self.kept_text(k)),
            None => format!("what `{name}` returned"),
        }
    }
}

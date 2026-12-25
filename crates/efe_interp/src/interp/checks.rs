//! The run-time checks of carried types (Stage G3b2, decisions 181 and
//! 192–195): what a list or a generic enum carries when it is built or
//! changed, and the checks where a value of a type not fully known
//! statically meets a typed parameter, `let`, field or return.

use std::collections::HashMap;
use std::rc::Rc;

use efe_check::dim::{Dim, Poly};
use efe_check::ty::{Dt, Rest, Ty};
use efe_ir::{CheckReason, FieldLayout, FuncId, Op, OpKind, ValueId};
use efe_parser::{BoundKind, Dtype, ElemType};
use efe_resolve::DefId;

use super::sites::Site;
use super::{Env, Frame, Interp, ModuleNames, R, subst_params, write_ty};
use crate::carried::{
    Clash, HAS_DT, LOOSE, Pairs, RtDt, RtKind, RtTy, SHARED, Settled, Stands, Types, WEAK,
    named_elements, names_element, names_param,
};
use crate::error::Fail;
use crate::misfits::{Left, Part, Place, Was, holds_weak};
use crate::value::{Agg, ListVal, Value};

/// Why a value doesn't fit a type.
pub(super) enum Misfit {
    /// It isn't of the type.
    Type,
    /// A type variable that an earlier part bound to `first` (from
    /// argument or field `src`) meets `second`, which clashes with it.
    Var {
        param: DefId,
        first: Rc<RtTy>,
        src: usize,
        second: Rc<RtTy>,
    },
}

/// The bindings of type variables during one check: the type and where it
/// came from (an argument's or a field's index).
pub(super) type Binds = HashMap<DefId, (Rc<RtTy>, usize)>;

/// True if a value of type `want` carries something a run-time check of a
/// value of unknown type compares: a list's element type, a generic type's
/// arguments, a struct's sizes, which only a list in it may know, or a type
/// variable. A tensor, `str` or another record is checked by `conform` alone.
pub(crate) fn carries(want: &Ty) -> bool {
    match want {
        Ty::List { .. } | Ty::Map { .. } | Ty::Param(_) => true,
        Ty::Enum { args, .. } => !args.is_empty(),
        Ty::Struct { dims, args, .. } => !args.is_empty() || !dims.is_empty(),
        _ => false,
    }
}

/// True if `f` has a `check` against a type that names a type parameter.
pub(super) fn checks_params(f: &efe_ir::Function) -> bool {
    let mut work = vec![&f.body];
    while !f.type_params.is_empty() {
        let Some(r) = work.pop() else { break };
        for op in &r.ops {
            if matches!(op.kind, OpKind::Check { .. }) && names_param(&op.ty) {
                return true;
            }
            work.extend(op.kind.regions());
        }
    }
    false
}

/// What the weak arguments that meet one element-type variable say of it.
#[derive(Default)]
struct Vote {
    /// One is a float.
    float: bool,
    /// A finite float is beyond `f32`.
    above_f32: bool,
    /// An integer is above `i64`.
    above_i64: bool,
}

impl Vote {
    /// The type they settle on, where the variable's bound asks for a float or not.
    fn decide(&self, float_bound: bool) -> Dtype {
        match self {
            Vote { float: true, .. } if self.above_f32 => Dtype::F64,
            Vote { float: true, .. } => Dtype::F32,
            _ if float_bound => Dtype::F32,
            _ if self.above_i64 => Dtype::U64,
            _ => Dtype::I64,
        }
    }
}

/// The vote on `var`. A function has few variables, so a list of them does.
fn vote_of(votes: &mut Vec<(DefId, Vote)>, var: DefId) -> &mut Vote {
    let at = votes.iter().position(|(v, _)| *v == var);
    let at = at.unwrap_or_else(|| {
        votes.push((var, Vote::default()));
        votes.len() - 1
    });
    &mut votes[at].1
}

/// `first`, `second`, … for the argument or field at `i`.
pub(super) fn ordinal(i: usize) -> String {
    const WORDS: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ];
    WORDS
        .get(i)
        .map_or_else(|| format!("{}th", i + 1), |w| (*w).to_owned())
}

/// True if a value of element type `dt` may stand where `e` is expected: a
/// weak number takes a type of its kind.
fn dt_fits(dt: RtDt, e: ElemType) -> bool {
    let float = matches!(e, ElemType::Num(d) if crate::value::is_float(d));
    match dt {
        RtDt::Known(x) => x == e,
        RtDt::WeakInt => matches!(e, ElemType::Num(_)),
        RtDt::WeakFloat => float,
    }
}

impl<'m> Interp<'m, '_> {
    // ----- What a value carries when it is built -----

    /// The element type a new list carries: its site's static type when
    /// that is closed (interned, so lists of one type share it), else what
    /// its items have, joined. Items of a different kind, element type or
    /// rank are an error (decision 193).
    pub(super) fn new_list(&self, site: &Site, items: Vec<Value>) -> Result<Value, Fail> {
        if let Site::List(elem) = site {
            return Ok(Value::List(Rc::new(ListVal::new(items, Rc::clone(elem)))));
        }
        let mut elem = self.types.unknown();
        for item in &items {
            match self.types.add(&elem, item) {
                Ok(Some(joined)) => elem = joined,
                Ok(None) => {}
                Err(Clash) => {
                    let got = self.types.of_value(item);
                    return Err(Fail::new(format!(
                        "a list can't hold both `{}` and `{}`",
                        self.types.show(&elem),
                        self.types.show(&got)
                    ))
                    .hint(ONE_KIND));
                }
            }
        }
        let mut items = items;
        // Items joined to a known type convert to it, as `retype` does.
        if elem.flags & HAS_DT != 0 {
            for (i, it) in items.iter_mut().enumerate() {
                if holds_weak(it) {
                    let v = std::mem::replace(it, Value::Unit);
                    *it = self.convert(v, &elem, Spot::Item(i))?;
                }
            }
        }
        Ok(Value::List(Rc::new(ListVal::new(items, elem))))
    }

    /// The carried element type after `item` joins `list`, or `None` if it
    /// already holds it; a clash is an error naming `what` did it (`push`,
    /// `xs[i] = …`), formatted only then.
    pub(super) fn list_add(
        &self,
        list: &ListVal,
        item: Value,
        at: usize,
        what: &str,
    ) -> Result<(Value, Option<Rc<RtTy>>), Fail> {
        // A weak number takes the list's known type at the change (decision
        // 197): 300 into a `list[u8]` fails here, naming the item.
        let item = if list.elem.flags & HAS_DT != 0 && holds_weak(&item) {
            self.convert(item, &list.elem, Spot::Item(at))?
        } else {
            item
        };
        let elem = self.types.add(&list.elem, &item).map_err(|Clash| {
            let got = self.types.of_value(&item);
            Fail::new(format!(
                "`{what}` can't put a `{}` in a `list[{}]`",
                self.types.show(&got),
                self.types.show(&list.elem)
            ))
            .hint(ONE_KIND)
        })?;
        Ok((item, elem))
    }

    /// `list` now carrying `elem`: where it carried weak numbers that
    /// `elem` gives a type, its items convert, once (decision 197).
    pub(super) fn retype(&self, list: &mut ListVal, elem: Rc<RtTy>) -> Result<(), Fail> {
        if list.elem.flags & WEAK != 0 && elem.flags & HAS_DT != 0 {
            list.forget_misfits();
            for (i, it) in list.items.values_mut().iter_mut().enumerate() {
                if holds_weak(it) {
                    let v = std::mem::replace(it, Value::Unit);
                    *it = self.convert(v, &elem, Spot::Item(i))?;
                }
            }
        }
        list.items.pack(&elem);
        list.elem = elem;
        Ok(())
    }

    /// The carried element type of `concat(a, b)`.
    pub(super) fn list_join(&self, a: &ListVal, b: &ListVal) -> Result<Rc<RtTy>, Fail> {
        if Rc::ptr_eq(&a.elem, &b.elem) {
            return Ok(Rc::clone(&a.elem));
        }
        self.types.join(&a.elem, &b.elem).map_err(|Clash| {
            Fail::new(format!(
                "`concat` can't join a `list[{}]` and a `list[{}]`",
                self.types.show(&a.elem),
                self.types.show(&b.elem)
            ))
            .hint(ONE_KIND)
        })
    }

    /// A generic enum value's carried type (decision 193): its site's
    /// static type when that is closed, else its arguments from its fields,
    /// what the static type fixes seeding them. Fields that bind one type
    /// variable to clashing types are an error; two sizes don't clash for a
    /// parameter in the mask `loose`. `None` for an enum without type
    /// parameters.
    pub(super) fn enum_carried(
        &self,
        def: DefId,
        variant: u32,
        site: &Site,
        loose: u128,
        fields: &mut [Value],
    ) -> Result<Option<Rc<RtTy>>, Fail> {
        let Some(layout) = self.m.enum_of(def) else {
            return Ok(None);
        };
        if layout.type_params.is_empty() {
            return Ok(None);
        }
        if let Site::Enum(closed) = site {
            return Ok(Some(Rc::clone(closed)));
        }
        let params = &layout.type_params;
        if let Site::Sized(_, last) = site {
            let last = last.borrow();
            if let Some(t) = last.as_ref().filter(|t| {
                let fields_of = layout.variants.get(variant as usize).map(|v| &v.fields);
                same_sizes(&self.types, t, params, fields_of.map_or(&[], |f| f), fields)
            }) {
                return Ok(Some(Rc::clone(t)));
            }
        }
        // On the stack for up to four type parameters: this runs for every
        // value built where its type isn't closed.
        let n = params.len();
        let (mut small, mut small_from): ([Option<Rc<RtTy>>; 4], [Option<usize>; 4]) =
            Default::default();
        let mut big: Vec<Option<Rc<RtTy>>> = Vec::new();
        let mut big_from: Vec<Option<usize>> = Vec::new();
        if n > 4 {
            big.resize(n, None);
            big_from.resize(n, None);
        }
        let (binds, from): (&mut [Option<Rc<RtTy>>], &mut [Option<usize>]) = if n <= 4 {
            (&mut small[..n], &mut small_from[..n])
        } else {
            (&mut big, &mut big_from)
        };
        if let Site::Partial(args, _) | Site::Sized(args, _) = site {
            for (b, a) in binds.iter_mut().zip(args) {
                b.clone_from(a);
            }
        }
        let names = layout.variants.get(variant as usize);
        let declared = names.map(|v| v.fields.as_slice()).unwrap_or_default();
        // A field of this enum (a list's tail) whose arguments end up the
        // same lends its node, so a chain shares one.
        let mut same: Option<Rc<RtTy>> = None;
        for (i, (f, val)) in declared.iter().zip(fields.iter()).enumerate() {
            let got = self.types.of_value(val);
            if let Value::Enum(e) = val {
                if e.def == def {
                    same.clone_from(&e.ty);
                }
            }
            // Which parameters were bound before this field (a mask: an enum
            // has a handful), to say where a clash's first binding came from.
            let before = binds.iter().enumerate().fold(0u128, |m, (k, b)| {
                if b.is_some() { m | 1 << (k % 128) } else { m }
            });
            if let Err(k) = self.types.bind_params(&f.ty, &got, params, binds, loose) {
                let owner = format!("{}.{}", layout.name, names.map_or("?", |v| v.name.as_str()));
                let earlier = match from[k] {
                    Some(j) => format!("field `{}`", declared[j].name),
                    None => "its type".to_owned(),
                };
                return Err(Fail::new(format!(
                    "`{owner}`'s `{}` is `{}` from {earlier} but `{}` from field `{}`",
                    self.m.def_name(params[k]),
                    binds[k]
                        .as_ref()
                        .map_or_else(|| "_".to_owned(), |b| self.types.show(b)),
                    self.types.show(&got),
                    f.name
                )));
            }
            for (k, b) in binds.iter().enumerate() {
                if b.is_some() && before & (1 << (k % 128)) == 0 {
                    from[k] = Some(i);
                }
            }
        }
        let reused = same.filter(|t| match &t.kind {
            RtKind::Enum(_, theirs) => {
                theirs.len() == binds.len()
                    && theirs
                        .iter()
                        .zip(binds.iter())
                        .all(|(x, b)| b.as_ref().is_some_and(|b| Rc::ptr_eq(x, b)))
            }
            _ => false,
        });
        let ty = match reused {
            Some(t) => t,
            None => {
                let args: Box<[Rc<RtTy>]> = binds
                    .iter_mut()
                    .map(|b| b.take().unwrap_or_else(|| self.types.unknown()))
                    .collect();
                self.types.enum_node(def, args, false)
            }
        };
        // A weak field takes the type the other fields fixed, as typed code
        // gives a literal its type (decision 197): `Two.Both(a: 1, b:
        // 2_u8)` holds two `u8`s.
        if let RtKind::Enum(_, args) = &ty.kind {
            if args.iter().any(|a| a.flags & HAS_DT != 0) {
                for (f, val) in declared.iter().zip(fields.iter_mut()) {
                    if holds_weak(val) {
                        let t = self.types.target(&f.ty, params, args);
                        let v = std::mem::replace(val, Value::Unit);
                        *val = self.convert(v, &t, Spot::Field(f.name.as_str()))?;
                    }
                }
            }
        }
        if let Site::Sized(_, last) = site {
            *last.borrow_mut() = Some(Rc::clone(&ty));
        }
        Ok(Some(ty))
    }

    // ----- Checking a value against a type -----

    /// `got` checked against `want`: kinds, element types, ranks and known
    /// sizes, binding in `env` the sizes and element types not bound yet,
    /// and in `binds` the type variables. An unknown part passes, and a
    /// size widened to `_` is left to the item reads (decision 193).
    pub(super) fn fit(
        &self,
        want: &Ty,
        got: &Rc<RtTy>,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
        binds: &mut Binds,
        src: usize,
    ) -> Result<(), Misfit> {
        let mut todo = Pairs::new(want, got);
        while let Some((want, got)) = todo.pop() {
            crate::work::compared();
            if !matches!(got.kind, RtKind::Unknown) {
                self.fit_node(want, got, env, deferred, binds, src, &mut todo)?;
            }
        }
        Ok(())
    }

    /// [`Interp::fit`] of one node: its parts are added to `todo`.
    #[allow(clippy::too_many_arguments)]
    fn fit_node<'t>(
        &self,
        want: &'t Ty,
        got: &'t Rc<RtTy>,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
        binds: &mut Binds,
        src: usize,
        todo: &mut Pairs<'t>,
    ) -> Result<(), Misfit> {
        match want {
            Ty::Unknown | Ty::Error | Ty::Never | Ty::Hole(_) => Ok(()),
            Ty::Param(p) => match binds.get(p) {
                None => {
                    binds.insert(*p, (Rc::clone(got), src));
                    Ok(())
                }
                Some((old, from)) => match self.types.unify(old, got) {
                    Ok(joined) => {
                        let from = *from;
                        binds.insert(*p, (joined, from));
                        Ok(())
                    }
                    Err(Clash) => Err(Misfit::Var {
                        param: *p,
                        first: Rc::clone(old),
                        src: *from,
                        second: Rc::clone(got),
                    }),
                },
            },
            Ty::Tensor(tt) => {
                let RtKind::Tensor { dt, dims } = &got.kind else {
                    return Err(Misfit::Type);
                };
                match tt.dtype {
                    Dt::Known(e) if !dt_fits(*dt, e) => return Err(Misfit::Type),
                    Dt::Param(d) => match (env.dtypes.get(&d), dt) {
                        // Bound, it is the type it stands for.
                        (Some(bound), _) if !dt_fits(*dt, *bound) => return Err(Misfit::Type),
                        (None, RtDt::Known(e)) => {
                            env.dtypes.insert(d, *e);
                        }
                        _ => {}
                    },
                    _ => {}
                }
                let Some(dims) = dims else { return Ok(()) };
                let shape = &tt.shape;
                let (p, s) = (shape.prefix.len(), shape.suffix.len());
                match shape.rest {
                    None if dims.len() != p => return Err(Misfit::Type),
                    Some(_) if dims.len() < p + s => return Err(Misfit::Type),
                    _ => {}
                }
                let tail = &dims[dims.len() - s..];
                for (d, n) in shape
                    .prefix
                    .iter()
                    .zip(dims.iter())
                    .chain(shape.suffix.iter().zip(tail))
                {
                    if let Some(n) = n {
                        let n = i64::try_from(*n).unwrap_or(i64::MAX);
                        self.dim(d, n, env, deferred).map_err(|_| Misfit::Type)?;
                    }
                }
                if let Some(Rest::Param(r)) = shape.rest {
                    let middle: Option<Vec<usize>> =
                        dims[p..dims.len() - s].iter().copied().collect();
                    if let Some(middle) = middle {
                        match env.rests.get(&r) {
                            Some(bound) if *bound != middle => return Err(Misfit::Type),
                            Some(_) => {}
                            None => {
                                env.rests.insert(r, middle);
                            }
                        }
                    }
                }
                Ok(())
            }
            Ty::Str => matches!(got.kind, RtKind::Str)
                .then_some(())
                .ok_or(Misfit::Type),
            Ty::Unit => matches!(got.kind, RtKind::Unit)
                .then_some(())
                .ok_or(Misfit::Type),
            Ty::Range => matches!(got.kind, RtKind::Range)
                .then_some(())
                .ok_or(Misfit::Type),
            Ty::Layer { def, .. } => matches!(&got.kind, RtKind::Layer(d) if d == def)
                .then_some(())
                .ok_or(Misfit::Type),
            Ty::Enum { def, args } => {
                let RtKind::Enum(d, got_args) = &got.kind else {
                    return Err(Misfit::Type);
                };
                if d != def {
                    return Err(Misfit::Type);
                }
                todo.add(args, got_args.iter());
                Ok(())
            }
            Ty::Struct { def, dims, args } => {
                let RtKind::Struct(d, got_args, sizes) = &got.kind else {
                    return Err(Misfit::Type);
                };
                if d != def {
                    return Err(Misfit::Type);
                }
                for (d, n) in dims.iter().zip(sizes.iter()) {
                    if let Some(n) = n {
                        let n = i64::try_from(*n).unwrap_or(i64::MAX);
                        self.dim(d, n, env, deferred).map_err(|_| Misfit::Type)?;
                    }
                }
                todo.add(args, got_args.iter());
                Ok(())
            }
            Ty::List { args } => {
                let RtKind::List(elem) = &got.kind else {
                    return Err(Misfit::Type);
                };
                todo.add(args, [elem]);
                Ok(())
            }
            Ty::Map { args } => {
                let RtKind::Map(k, v) = &got.kind else {
                    return Err(Misfit::Type);
                };
                todo.add(args, [k, v]);
                Ok(())
            }
        }
    }

    /// What the item `v`, checked in function `func`, is to the op that takes
    /// it: a map's key or its value, an enum's field, or an item (decision
    /// 265). Walks the function, so only a failed check asks.
    #[cold]
    pub(super) fn item_name(&self, func: FuncId, v: ValueId) -> String {
        let mut regions = vec![&self.m.function(func).body];
        while let Some(r) = regions.pop() {
            for op in &r.ops {
                regions.extend(op.kind.regions());
                let Some(i) = op.kind.operands().iter().position(|x| *x == v) else {
                    continue;
                };
                let of = |base: ValueId| self.m.function(func).values.get(base.0 as usize);
                return match &op.kind {
                    OpKind::MapNew(_) if i % 2 == 0 => "this key".to_owned(),
                    OpKind::MapNew(_) => "this value".to_owned(),
                    OpKind::IndexSet { base, .. } if matches!(of(*base), Some(Ty::Map { .. })) => {
                        if i == 1 { "this key" } else { "this value" }.to_owned()
                    }
                    OpKind::EnumNew { def, variant, .. } => self
                        .m
                        .enum_of(*def)
                        .and_then(|e| e.variants.get(*variant as usize))
                        .and_then(|x| Some((x, x.fields.get(i)?)))
                        .map_or_else(
                            || "this item".to_owned(),
                            |(x, f)| {
                                format!(
                                    "field `{}` of `{}.{}`",
                                    f.name,
                                    self.m.def_name(*def),
                                    x.name
                                )
                            },
                        ),
                    OpKind::Builtin {
                        func: efe_ir::Builtin::Concat,
                        ..
                    } => "this list".to_owned(),
                    _ => "this item".to_owned(),
                };
            }
        }
        "this item".to_owned()
    }

    /// The carried-type part of a `check` (decision 192), after `conform`
    /// passed: a list's element type and a generic type's arguments.
    pub(super) fn check_carried(
        &self,
        v: &Value,
        want: &Ty,
        reason: CheckReason,
        env: &mut Env,
        named: Option<&str>,
    ) -> Result<(), Fail> {
        if !carries(want) {
            return Ok(());
        }
        let got = self.types.of_value(v);
        let mut deferred = Vec::new();
        let mut binds = Binds::new();
        let mut fits = self
            .fit(want, &got, env, &mut deferred, &mut binds, 0)
            .is_ok();
        // What each field of a struct carries: where two differ in a size, the
        // struct's own type leaves it open.
        if let (true, Ty::Struct { dims, args, .. }, Value::Struct(a)) = (fits, want, v) {
            fits = self.nested_sizes(a, dims, args, env, &mut deferred).is_ok();
        }
        match fits {
            true => Ok(()),
            false => {
                let what = match (named, reason) {
                    (Some(what), _) => what,
                    (None, CheckReason::Field) => "this field's value",
                    (None, CheckReason::Return) => "the returned value",
                    _ => "this value",
                };
                Err(self.mismatch(Fail::new(""), what, want, &self.types.show(&got), env))
            }
        }
    }

    /// The sizes in the type `v` carries, matched to those of `want`, a
    /// member's declared type, with the struct's or layer's one binding
    /// `env`: the text of the carried type if they don't fit. The items
    /// aren't walked, so this costs the same at any length (decision 253).
    pub(super) fn carried_sizes(
        &self,
        v: &Value,
        want: &Ty,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Option<String> {
        if let (Ty::Struct { dims, args, .. }, Value::Struct(a)) = (want, v) {
            if self.nested_sizes(a, dims, args, env, deferred).is_err() {
                return Some(self.types.show(&self.types.of_value(v)));
            }
        }
        if !carries(want) {
            return None;
        }
        let got = self.types.of_value(v);
        self.fit(want, &got, env, deferred, &mut Binds::new(), 0)
            .err()
            .map(|_| self.types.show(&got))
    }

    /// The sizes a struct held by a member has by what its own fields
    /// carry, matched to `dims`, the sizes the member's type gives it:
    /// `conform` reads them from its tensors alone. Depth is the type's,
    /// not the data's: a struct can't hold itself but through a list, map
    /// or enum, which this doesn't enter.
    fn nested_sizes(
        &self,
        a: &Agg,
        dims: &[Dim],
        args: &[Ty],
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
    ) -> Result<(), Fail> {
        let Some(layout) = self.m.struct_of(a.def) else {
            return Ok(());
        };
        if layout.dims.is_empty() && args.is_empty() {
            return Ok(());
        }
        let (mut inner, mut inner_deferred) = (env.of_elements(), Vec::new());
        let fields = layout.fields.iter().zip(a.fields.iter());
        let fit = fields.map(|(f, val)| {
            let ty = subst_params(&f.ty, &layout.type_params, args);
            self.conform(val.clone(), &ty, &mut inner, &mut inner_deferred)?;
            let sizes = self.carried_sizes(val, &ty, &mut inner, &mut inner_deferred);
            sizes.map_or(Ok(()), |_| Err(Fail::new("")))
        });
        let fit = fit.collect::<Result<(), Fail>>();
        env.dtypes = std::mem::take(&mut inner.dtypes);
        fit?;
        for (d, want) in layout.dims.iter().zip(dims) {
            if let Some(&size) = inner.dims.get(d) {
                self.dim(want, size, env, deferred)?;
            }
        }
        Ok(())
    }

    /// The sizes struct `a` has, matched to `dims`, those its type gives it:
    /// for the soundness mode, which must not bind anything of its caller's.
    pub(super) fn struct_sizes(
        &self,
        a: &Agg,
        dims: &[Dim],
        args: &[Ty],
        env: &mut Env,
    ) -> Result<(), Fail> {
        self.nested_sizes(a, dims, args, env, &mut Vec::new())
    }

    /// What `f`'s type parameters stand for in this call, by its arguments:
    /// their kinds, element types and ranks. Sizes that differ are `_`.
    #[inline(never)]
    pub(super) fn bound_params(&self, f: &efe_ir::Function, fr: &Frame) -> Vec<Option<Rc<RtTy>>> {
        let mut binds = vec![None; f.type_params.len()];
        for p in &f.params {
            if let (true, Some(Some(v))) = (names_param(&p.ty), fr.values.get(p.value.0 as usize)) {
                let got = self.types.of_value(v);
                // `check.call` refused arguments that clash.
                let _ = self
                    .types
                    .bind_params(&p.ty, &got, &f.type_params, &mut binds, LOOSE);
            }
        }
        binds
    }

    /// `v`, checked by `op` against a type that names a type parameter of the
    /// function: held to what the parameter stands for in this call, an
    /// untyped number converted to it. A size isn't compared: what the caller
    /// is promised is compared with the call's result (decision 272). The
    /// first value of a parameter no argument binds says what it is.
    #[inline(never)]
    pub(super) fn check_params(
        &self,
        fr: &mut Frame,
        op: &Op,
        v: Value,
        reason: CheckReason,
    ) -> Result<Value, Fail> {
        if !names_param(&op.ty) {
            return Ok(v);
        }
        let params = &self.m.function(fr.func).type_params;
        let v = if holds_weak(&v) {
            let bound: Vec<Rc<RtTy>> = fr
                .params
                .iter()
                .map(|b| b.clone().unwrap_or_else(|| self.types.unknown()))
                .collect();
            let target = self.types.target(&op.ty, params, &bound);
            self.convert(v, &target, Spot::Whole).map_err(|e| Fail {
                message: format!(
                    "{} can't become `{}`: {}",
                    self.checked_name(fr.func, op.result, reason),
                    self.types.show(&target),
                    e.message
                ),
                hint: e.hint,
            })?
        } else {
            v
        };
        let got = self.types.of_value(&v);
        self.types
            .bind_params(&op.ty, &got, params, &mut fr.params, LOOSE)
            .map_err(|k| {
                let bound = fr.params[k]
                    .as_ref()
                    .map_or_else(|| "_".to_owned(), |b| self.types.show(b));
                let mut want = String::new();
                write_ty(&mut want, &op.ty, &ModuleNames(self.m));
                Fail::new(format!(
                    "{} should be `{want}` (with {} = {bound}), but it is `{}`",
                    self.checked_name(fr.func, op.result, reason),
                    self.m.def_name(params[k]),
                    self.types.show(&got)
                ))
            })?;
        Ok(v)
    }

    /// `check.call @f(…)` (decision 195): the arguments checked by
    /// [`Interp::check_args`]. They are borrowed, so a value moved into
    /// the call is still held once.
    #[inline(never)]
    pub(super) fn check_call_op(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        func: FuncId,
        args: &[ValueId],
    ) -> R<Value> {
        let at = op.span;
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            let Some(Some(v)) = fr.values.get(a.0 as usize) else {
                return Err(self.internal(&format!("value %{} is used before it has one", a.0), at));
            };
            vals.push(v);
        }
        self.check_args(func, &vals).map_err(|e| self.fail(e, at))?;
        Ok(Value::Unit)
    }

    /// Every argument of a call of `func` against its parameter's type,
    /// with one binding of `func`'s type variables, the typed arguments
    /// seeding it; then the bounds of what they bound. For `check.call`,
    /// and for a method found by name, which no op could check before.
    pub(super) fn check_args(&self, func: FuncId, vals: &[&Value]) -> Result<(), Fail> {
        let f = self.m.function(func);
        let mut env = Env::default();
        let mut deferred = Vec::new();
        let mut binds = Binds::new();
        // An untyped argument is held to what a typed one after it says too.
        if !f.vars.is_empty() && vals.iter().any(|v| holds_weak(v)) {
            for (p, v) in f.params.iter().zip(vals) {
                self.typed_elements(&p.ty, v, &mut env);
            }
        }
        for (k, (p, v)) in f.params.iter().zip(vals).enumerate() {
            let got = self.types.of_value(v);
            match self.fit(&p.ty, &got, &mut env, &mut deferred, &mut binds, k) {
                Ok(()) => {}
                Err(Misfit::Type) => {
                    return Err(self.mismatch(
                        Fail::new(""),
                        &format!("argument `{}` of `{}`", p.name, f.name),
                        &p.ty,
                        &self.types.show(&got),
                        &env,
                    ));
                }
                Err(Misfit::Var {
                    param,
                    first,
                    src,
                    second,
                }) => {
                    return Err(Fail::new(format!(
                        "`{}`'s `{}` is `{}` from its {} argument but `{}` from its {}",
                        f.name,
                        self.m.def_name(param),
                        self.types.show(&first),
                        ordinal(src),
                        self.types.show(&second),
                        ordinal(k)
                    )));
                }
            }
        }
        for (p, bound) in &f.bounds {
            if !bound.on_types() {
                self.element_bound(f, *p, *bound, vals)?;
                continue;
            }
            let Some((t, src)) = binds.get(p) else {
                continue;
            };
            if !t.satisfies(*bound) {
                return Err(Fail::new(format!(
                    "`{}`'s `{}` is `{}` from its {} argument, which isn't `{}`",
                    f.name,
                    self.m.def_name(*p),
                    self.types.show(t),
                    ordinal(*src),
                    bound.as_str()
                ))
                .hint(bound_hint(*bound)));
            }
        }
        Ok(())
    }

    /// Struct `v`, just built or written, whose fields must agree on what each
    /// type parameter is, as an enum's do (decision 193): a different kind,
    /// element type or rank is an error, and an untyped number takes the type
    /// the other fields fixed. Sizes may differ. Before, a list of `S[i64]`
    /// could hold one whose second field was a text.
    #[inline(never)]
    pub(super) fn fields_agree(&self, v: Value) -> Result<Value, Fail> {
        let Value::Struct(mut a) = v else {
            return Ok(v);
        };
        let Some(layout) = self
            .m
            .struct_of(a.def)
            .filter(|l| !l.type_params.is_empty())
        else {
            return Ok(Value::Struct(a));
        };
        let params = &layout.type_params;
        let args = self.types.struct_args(&a, layout).map_err(|c| {
            let earlier = layout.fields[..c.field]
                .iter()
                .find(|f| super::names_type(&f.ty, params[c.param]))
                .map_or("?", |f| f.name.as_str());
            Fail::new(format!(
                "`{}`'s `{}` is `{}` from field `{earlier}` but `{}` from field `{}`",
                self.m.def_name(a.def),
                self.m.def_name(params[c.param]),
                c.bound
                    .as_ref()
                    .map_or_else(|| "_".to_owned(), |b| self.types.show(b)),
                self.types.show(&c.got),
                layout.fields[c.field].name
            ))
        })?;
        if args.iter().any(|t| t.flags & HAS_DT != 0) && a.fields.iter().any(holds_weak) {
            for (f, val) in layout
                .fields
                .iter()
                .zip(Rc::make_mut(&mut a).fields.iter_mut())
            {
                if holds_weak(val) {
                    let t = self.types.target(&f.ty, params, &args);
                    let old = std::mem::replace(val, Value::Unit);
                    *val = self.convert(old, &t, Spot::Field(f.name.as_str()))?;
                }
            }
        }
        Ok(Value::Struct(a))
    }

    /// The type arguments `v`, a struct or an enum, carries against the
    /// `where` clause of its declaration (decision 263). A parameter nothing
    /// in `v` says holds: `Option.None` of a key.
    #[inline(never)]
    pub(super) fn check_bounds(&self, v: &Value) -> Result<(), Fail> {
        let (def, params, bounds) = match v {
            Value::Struct(a) => match self.m.struct_of(a.def) {
                Some(s) => (a.def, &s.type_params, &s.bounds),
                None => return Ok(()),
            },
            Value::Enum(e) => match self.m.enum_of(e.def) {
                Some(l) => (e.def, &l.type_params, &l.bounds),
                None => return Ok(()),
            },
            _ => return Ok(()),
        };
        let got = self.types.of_value(v);
        let (RtKind::Struct(_, args, _) | RtKind::Enum(_, args)) = &got.kind else {
            return Ok(());
        };
        for (p, bound) in bounds {
            let arg = params.iter().position(|x| x == p).and_then(|i| args.get(i));
            if let Some(t) = arg.filter(|t| !t.satisfies(*bound)) {
                return Err(Fail::new(format!(
                    "`{}`'s `{}` is `{}`, which isn't `{}`",
                    self.m.def_name(def),
                    self.m.def_name(*p),
                    self.types.show(t),
                    bound.as_str()
                ))
                .hint(bound_hint(*bound)));
            }
        }
        Ok(())
    }

    /// Every argument that gives element-type variable `var` of `f` its type,
    /// held to `var`'s bound. An untyped integer can become a float, and an
    /// untyped float can't become an integer.
    #[inline(never)]
    fn element_bound(
        &self,
        f: &efe_ir::Function,
        var: DefId,
        bound: BoundKind,
        vals: &[&Value],
    ) -> Result<(), Fail> {
        for (k, (p, v)) in f.params.iter().zip(vals).enumerate() {
            let mut wrong = None;
            self.elements_of(&p.ty, v, |named, dt| {
                let float = |e| matches!(e, ElemType::Num(d) if crate::value::is_float(d));
                let holds = match (bound, dt) {
                    (BoundKind::Float, RtDt::Known(e)) => float(e),
                    (BoundKind::Float, _) => true,
                    (BoundKind::Int, RtDt::Known(e)) => e != ElemType::Bool && !float(e),
                    (BoundKind::Int, _) => dt == RtDt::WeakInt,
                    _ => dt != RtDt::Known(ElemType::Bool),
                };
                if named == var && !holds {
                    wrong = Some(dt);
                }
            });
            if let Some(dt) = wrong {
                let shown = match dt {
                    RtDt::Known(e) => e.as_str(),
                    RtDt::WeakInt => "{integer}",
                    RtDt::WeakFloat => "{float}",
                };
                return Err(Fail::new(format!(
                    "`{}`'s `{}` is `{shown}` from its {} argument, which isn't `{}`",
                    f.name,
                    self.m.def_name(var),
                    ordinal(k),
                    bound.as_str()
                )));
            }
        }
        Ok(())
    }

    /// Argument `param` of a call of `callee` converted to `target`; the error
    /// of one that can't be names both.
    pub(super) fn settle_arg(
        &self,
        arg: Value,
        target: &Rc<RtTy>,
        param: &str,
        callee: &str,
    ) -> Result<Value, Fail> {
        self.convert(arg, target, Spot::Whole).map_err(|e| Fail {
            message: format!(
                "argument `{param}` of `{callee}` can't become `{}`: {}",
                self.types.show(target),
                e.message
            ),
            hint: e.hint,
        })
    }

    /// Each element type that `v` has where `ty` names an element-type variable.
    fn elements_of(&self, ty: &Ty, v: &Value, mut found: impl FnMut(DefId, RtDt)) {
        match (ty, v) {
            (Ty::Tensor(want), Value::Tensor(t)) => {
                if let Dt::Param(var) = want.dtype {
                    found(var, Types::tensor_dt(t));
                }
            }
            _ if carries(ty) && names_element(ty) => {
                named_elements(ty, &self.types.of_value(v), found);
            }
            _ => {}
        }
    }

    /// Binds in `env` the element-type variables of `ty` that `v`, of a type of its own,
    /// gives one. The first to do so decides.
    fn typed_elements(&self, ty: &Ty, v: &Value, env: &mut Env) {
        self.elements_of(ty, v, |var, dt| {
            if let RtDt::Known(e) = dt {
                env.dtypes.entry(var).or_insert(e);
            }
        });
    }

    /// Binds in `env` each element-type variable of `f` that `args` give a type.
    ///
    /// The first argument with a type of its own decides. Where there is none, the
    /// weak ones decide together, so that their order doesn't matter (decision 314):
    /// `f32` if one is a float, or `f64` if a finite value is beyond `f32`. Of
    /// integers alone, `f32` where the bound asks for a float, as in typed code, and
    /// else `i64`, or `u64` if one is above `i64`.
    ///
    /// It only decides. A number that the type can't hold, such as a negative one
    /// beside one above `i64`, is an error where the argument is converted.
    #[inline(never)]
    fn settle_elements(&self, f: &efe_ir::Function, args: &[Value], env: &mut Env) {
        let named = || f.params.iter().map(|p| &p.ty).zip(args);
        for (ty, a) in named() {
            self.typed_elements(ty, a, env);
        }
        let mut votes: Vec<(DefId, Vote)> = Vec::new();
        for (ty, a) in named() {
            let mut open = false;
            self.elements_of(ty, a, |var, dt| {
                if !env.dtypes.contains_key(&var) {
                    vote_of(&mut votes, var).float |= dt == RtDt::WeakFloat;
                    open = true;
                }
            });
            // Which numbers are too large: a tensor says it itself, and of anything
            // else, what is in it or moved out of it.
            match (ty, a) {
                _ if !open => {}
                (Ty::Tensor(want), Value::Tensor(t)) => {
                    let Dt::Param(var) = want.dtype else {
                        continue;
                    };
                    let vote = vote_of(&mut votes, var);
                    vote.above_f32 |= t.is_float() && t.needs_f64();
                    vote.above_i64 |= t.weak_int_type() == Some(Dtype::U64);
                }
                _ => {
                    for l in self.types.leaves(a).iter() {
                        let Some(var) = l.meets(ty) else { continue };
                        if let Some((_, vote)) = votes.iter_mut().find(|(v, _)| *v == var) {
                            let above = |d| l.refuses(ElemType::Num(d));
                            vote.above_f32 |= l.number.is_float() && above(Dtype::F32);
                            vote.above_i64 |= l.number.is_int() && above(Dtype::I64);
                        }
                    }
                }
            }
        }
        for (var, vote) in votes {
            let e = vote.decide(f.bounds.contains(&(var, BoundKind::Float)));
            env.dtypes.insert(var, ElemType::Num(e));
        }
    }

    /// The arguments of a call of `f` with their weak numbers converted to the
    /// type the call settles on (decision 268): what the other arguments bind
    /// `f`'s type and element-type variables to, whichever comes first. Where
    /// only weak ones could say, they settle an element-type variable together
    /// ([`Interp::settle_elements`]), and those of a type variable stay as they are.
    #[inline(never)]
    pub(super) fn settle_args(
        &self,
        f: &efe_ir::Function,
        args: Vec<Value>,
        env: &mut Env,
    ) -> Result<Vec<Value>, Fail> {
        self.settle_elements(f, &args, env);
        if f.type_params.is_empty() && env.dtypes.is_empty() {
            return Ok(args);
        }
        let (mut binds, mut deferred) = (Binds::new(), Vec::new());
        let mut own = Env::default();
        // Only a type variable needs to know what every argument carries.
        let generic = !f.type_params.is_empty();
        for (k, (p, a)) in f.params.iter().zip(&args).enumerate().filter(|_| generic) {
            // What doesn't fit is reported where the argument is checked.
            let got = self.types.of_value(a);
            let _ = self.fit(&p.ty, &got, &mut own, &mut deferred, &mut binds, k);
        }
        let bound: Vec<Rc<RtTy>> = f
            .type_params
            .iter()
            .map(|p| {
                binds
                    .get(p)
                    .map_or_else(|| self.types.unknown(), |(t, _)| Rc::clone(t))
            })
            .collect();
        f.params
            .iter()
            .zip(args)
            .map(|(p, a)| {
                if !holds_weak(&a) {
                    return Ok(a);
                }
                let stands = Stands {
                    params: &f.type_params,
                    args: &bound,
                    dtypes: Some(&env.dtypes),
                };
                let target = self.types.target_in(&p.ty, stands);
                self.settle_arg(a, &target, &p.name, &f.name)
            })
            .collect()
    }
}

/// True if an enum with the fields `vals`, declared as `declared`, has the type
/// `t`: each field is a tensor or a struct declared as a type parameter, with
/// the element type and the sizes `t` has for it. False says nothing.
fn same_sizes(
    types: &Types<'_>,
    t: &RtTy,
    params: &[DefId],
    declared: &[FieldLayout],
    vals: &[Value],
) -> bool {
    let RtKind::Enum(_, args) = &t.kind else {
        return false;
    };
    !vals.is_empty()
        && declared.iter().zip(vals).all(|(f, v)| {
            let Ty::Param(p) = &f.ty else {
                return false;
            };
            let arg = params.iter().position(|q| q == p).and_then(|i| args.get(i));
            let x = match (v, arg.map(|a| &a.kind)) {
                (Value::Tensor(x), _) => x,
                (Value::Struct(_), Some(RtKind::Struct(_, args, sizes))) => {
                    // The fast path of `add` says it without a node.
                    return args.is_empty()
                        && !sizes.contains(&None)
                        && arg.is_some_and(|a| matches!(types.add(a, v), Ok(None)));
                }
                _ => return false,
            };
            let Some(RtKind::Tensor {
                dt: RtDt::Known(e),
                dims: Some(dims),
            }) = arg.map(|a| &a.kind)
            else {
                return false;
            };
            !x.weak
                && x.dtype() == *e
                && dims.len() == x.rank()
                && dims.iter().zip(x.shape()).all(|(d, n)| *d == Some(*n))
        })
}

/// The hint for a list that can't hold an item.
const ONE_KIND: &str = "a list's items have one kind, element type and rank; only their sizes may \
                        differ (decision 193)";

/// What a bound asks.
fn bound_hint(bound: BoundKind) -> &'static str {
    match bound {
        BoundKind::Key => {
            "a `key` is compared with `==` and has no float inside, so a value stored under it \
             can be found again (decision 163)"
        }
        _ => {
            "`==` compares numbers, `bool`, `str`, and enums, structs and lists of them (decision 149)"
        }
    }
}

// ----- Converting weak numbers (decision 197) -----

/// Where a converted number sits, for its error.
#[derive(Clone, Copy)]
pub(super) enum Spot<'m> {
    /// The value itself: the conversion's own message stands.
    Whole,
    /// Item `i` of a list.
    Item(usize),
    /// A field of a record.
    Field(&'m str),
    /// The key of a map's entry `i`, in insertion order.
    Key(usize),
    /// The value of a map's entry `i`.
    Value(usize),
}

impl std::fmt::Display for Spot<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Spot::Whole => write!(f, "the value"),
            Spot::Item(i) => write!(f, "item {i}"),
            Spot::Field(n) => write!(f, "field `{n}`"),
            Spot::Key(i) => write!(f, "the key of entry {i}"),
            Spot::Value(i) => write!(f, "the value of entry {i}"),
        }
    }
}

/// One step of a conversion: a value to convert, or a list, enum or struct
/// to rebuild from the last `n` values converted.
enum Job<'m> {
    Go(Value, Rc<RtTy>, Spot<'m>),
    List {
        /// The shared original, to keep the copy in, and the copy's key.
        cache: Option<(Rc<ListVal>, usize)>,
        /// What it carries then.
        elem: Rc<RtTy>,
        n: usize,
    },
    Enum {
        def: DefId,
        variant: u32,
        ty: Option<Rc<RtTy>>,
        n: usize,
    },
    Struct {
        def: DefId,
        n: usize,
    },
    /// A map from its last `2 n` values, keys and values alternating.
    Map {
        cache: Option<(Rc<crate::map::MapVal>, usize)>,
        key: Rc<RtTy>,
        val: Rc<RtTy>,
        n: usize,
    },
}

impl<'m> Interp<'m, '_> {
    /// `v` with its weak numbers converted to what `target` knows of them
    /// (decision 197), without recursion: a work list of values to convert
    /// and of records to rebuild. A list or an enum held only here
    /// converts in place; a shared list keeps its converted copy for this
    /// target. A number its target can't hold is an error naming its
    /// place and value.
    pub(super) fn convert(
        &self,
        v: Value,
        target: &Rc<RtTy>,
        spot: Spot<'m>,
    ) -> Result<Value, Fail> {
        let mut todo: Vec<Job<'m>> = vec![Job::Go(v, Rc::clone(target), spot)];
        let mut done: Vec<Value> = Vec::new();
        let mut settled = Settled::default();
        while let Some(job) = todo.pop() {
            match job {
                Job::Go(v, target, spot) => {
                    self.convert_one(v, target, spot, &mut todo, &mut done, &mut settled)?
                }
                Job::List { cache, elem, n } => {
                    let items = done.split_off(done.len() - n);
                    let mut has = self.types.unknown();
                    for it in &items {
                        // A clash: an item the target couldn't take, in a
                        // value nothing checked first. The caller reports
                        // the mismatch.
                        if let Some(j) = self.types.add(&has, it).map_err(|Clash| Fail::new(""))? {
                            has = j;
                        }
                    }
                    let list = Rc::new(ListVal::new(items, elem));
                    if let Some((orig, key)) = cache {
                        *orig.converted.borrow_mut() = Some((key, Rc::clone(&list)));
                    }
                    done.push(Value::List(list));
                }
                Job::Enum {
                    def,
                    variant,
                    ty,
                    n,
                } => {
                    let mut fields = done.split_off(done.len() - n);
                    // Only for a clash, as for a list.
                    self.enum_carried(def, variant, &Site::Dynamic, LOOSE, &mut fields)?;
                    done.push(Value::Enum(Rc::new(crate::value::EnumVal {
                        def,
                        variant,
                        fields: fields.into(),
                        ty,
                    })));
                }
                Job::Struct { def, n } => {
                    let fields = done.split_off(done.len() - n);
                    done.push(Value::Struct(Rc::new(crate::value::Agg {
                        def,
                        fields: fields.into(),
                    })));
                }
                Job::Map { cache, key, val, n } => {
                    let flat = done.split_off(done.len() - 2 * n);
                    let mut map =
                        crate::map::MapVal::new(self.types.unknown(), self.types.unknown());
                    let mut it = flat.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        if let Some(j) = self
                            .types
                            .add(&map.key, &k)
                            .map_err(|Clash| Fail::new(""))?
                        {
                            map.key = j;
                        }
                        if let Some(j) = self
                            .types
                            .add(&map.val, &v)
                            .map_err(|Clash| Fail::new(""))?
                        {
                            map.val = j;
                        }
                        map.insert(k, v)?;
                    }
                    (map.key, map.val) = (key, val);
                    let map = Rc::new(map);
                    if let Some((orig, key)) = cache {
                        *orig.converted.borrow_mut() = Some((key, Rc::clone(&map)));
                    }
                    done.push(Value::Map(map));
                }
            }
        }
        Ok(done.pop().unwrap_or(Value::Unit))
    }

    fn convert_one(
        &self,
        v: Value,
        target: Rc<RtTy>,
        spot: Spot<'m>,
        todo: &mut Vec<Job<'m>>,
        done: &mut Vec<Value>,
        settled: &mut Settled,
    ) -> Result<(), Fail> {
        if target.flags & HAS_DT == 0 || !holds_weak(&v) {
            done.push(v);
            return Ok(());
        }
        match (v, &target.kind) {
            // It moved out: the error it would give, and the type it would have
            // (decision 292).
            (Value::Moved(was), _) => {
                self.left_fits(&was.lefts(), &target, spot)?;
                let ty = was.ty().map(|t| self.types.settle(t, &target, settled));
                done.push(Value::Moved(match ty {
                    Some(t) => Was::new(t, was.lefts()),
                    None => was,
                }));
            }
            // Only a type of its kind: a weak integer any number type, a weak
            // float a float type. Anything else stays, for the check after.
            (
                Value::Tensor(t),
                RtKind::Tensor {
                    dt: RtDt::Known(e), ..
                },
            ) if dt_fits(crate::carried::Types::tensor_dt(&t), *e) => {
                done.push(Value::Tensor(self.adopt_at(&t, *e, spot)?));
            }
            (Value::List(l), RtKind::List(elem)) => {
                let key = (elem.flags & SHARED != 0).then_some(Rc::as_ptr(elem) as usize);
                if let Some(k) = key {
                    if let Some((kk, copy)) = &*l.converted.borrow() {
                        if *kk == k {
                            done.push(Value::List(Rc::clone(copy)));
                            return Ok(());
                        }
                    }
                }
                let now = self.types.settle(&l.elem, elem, settled);
                let (items, cache) = match Rc::try_unwrap(l) {
                    Ok(mut owned) => (std::mem::take(&mut owned.items).into_values(), None),
                    Err(shared) => {
                        let items = shared.items.clone().into_values();
                        (items, key.map(|k| (shared, k)))
                    }
                };
                todo.push(Job::List {
                    cache,
                    elem: now,
                    n: items.len(),
                });
                for (i, it) in items.into_iter().enumerate().rev() {
                    todo.push(Job::Go(it, Rc::clone(elem), Spot::Item(i)));
                }
            }
            (Value::Enum(e), RtKind::Enum(d, args)) if e.def == *d => {
                let Some(layout) = self.m.enum_of(e.def) else {
                    done.push(Value::Enum(e));
                    return Ok(());
                };
                let ty =
                    e.ty.as_ref()
                        .map(|t| self.types.settle(t, &target, settled));
                let (variant, fields) = match Rc::try_unwrap(e) {
                    Ok(mut owned) => (owned.variant, std::mem::take(&mut owned.fields)),
                    Err(shared) => (shared.variant, shared.fields.clone()),
                };
                let declared = layout
                    .variants
                    .get(variant as usize)
                    .map(|v| v.fields.as_slice())
                    .unwrap_or_default();
                todo.push(Job::Enum {
                    def: *d,
                    variant,
                    ty,
                    n: fields.len(),
                });
                for (f, val) in declared.iter().zip(fields.into_vec()).rev() {
                    let t = self.types.target(&f.ty, &layout.type_params, args);
                    todo.push(Job::Go(val, t, Spot::Field(f.name.as_str())));
                }
            }
            (Value::Map(m), RtKind::Map(kt, vt)) => {
                // Keyed by both targets' shared nodes: one copy per map
                // type it meets (decision 204, as a list's).
                let key = (kt.flags & vt.flags & SHARED != 0).then_some(
                    (Rc::as_ptr(kt) as usize) ^ (Rc::as_ptr(vt) as usize).rotate_left(17),
                );
                if let Some(k) = key {
                    if let Some((kk, copy)) = &*m.converted.borrow() {
                        if *kk == k {
                            done.push(Value::Map(Rc::clone(copy)));
                            return Ok(());
                        }
                    }
                }
                let now = (
                    self.types.settle(&m.key, kt, settled),
                    self.types.settle(&m.val, vt, settled),
                );
                let (entries, cache): (Vec<(Value, Value)>, _) = match Rc::try_unwrap(m) {
                    Ok(mut owned) => (
                        std::mem::take(&mut owned.entries)
                            .into_iter()
                            .flatten()
                            .collect(),
                        None,
                    ),
                    Err(shared) => {
                        let e = shared.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
                        (e, key.map(|k| (shared, k)))
                    }
                };
                todo.push(Job::Map {
                    cache,
                    key: now.0,
                    val: now.1,
                    n: entries.len(),
                });
                for (i, (a, b)) in entries.into_iter().enumerate().rev() {
                    todo.push(Job::Go(b, Rc::clone(vt), Spot::Value(i)));
                    todo.push(Job::Go(a, Rc::clone(kt), Spot::Key(i)));
                }
            }
            (Value::Struct(a), RtKind::Struct(d, args, _)) if a.def == *d && !args.is_empty() => {
                let Some(layout) = self.m.struct_of(a.def) else {
                    done.push(Value::Struct(a));
                    return Ok(());
                };
                let fields = match Rc::try_unwrap(a) {
                    Ok(owned) => owned.fields,
                    Err(shared) => shared.fields.clone(),
                };
                todo.push(Job::Struct {
                    def: *d,
                    n: fields.len(),
                });
                for (f, val) in layout.fields.iter().zip(fields.into_vec()).rev() {
                    let t = self.types.target(&f.ty, &layout.type_params, args);
                    todo.push(Job::Go(val, t, Spot::Field(f.name.as_str())));
                }
            }
            (v, _) => done.push(v),
        }
        Ok(())
    }

    /// The error of converting to `target` a value that moved out and left
    /// `left`: that of the first number that doesn't fit.
    #[inline(never)]
    pub(super) fn left_fits(
        &self,
        left: &[Left],
        target: &Rc<RtTy>,
        spot: Spot<'m>,
    ) -> Result<(), Fail> {
        for l in left {
            let mut ty = Rc::clone(target);
            for part in l.route() {
                let next = match (part, &ty.kind) {
                    _ if ty.flags & HAS_DT == 0 => None,
                    (Part::Item, RtKind::List(t))
                    | (Part::Key, RtKind::Map(t, _))
                    | (Part::Value, RtKind::Map(_, t)) => Some(t),
                    (Part::Arg(k), RtKind::Struct(_, args, _) | RtKind::Enum(_, args)) => {
                        args.get(k)
                    }
                    _ => None,
                };
                ty = next.map_or_else(|| self.types.unknown(), Rc::clone);
            }
            let RtKind::Tensor {
                dt: RtDt::Known(e), ..
            } = ty.kind
            else {
                continue;
            };
            if dt_fits(crate::carried::Types::tensor_dt(&l.number), e) && l.refuses(e) {
                let field = |fields: &'m [FieldLayout], k: usize| {
                    fields.get(k).map_or(spot, |f| Spot::Field(f.name.as_str()))
                };
                let spot = match l.place {
                    Place::Whole => spot,
                    Place::Item(i) => Spot::Item(i),
                    Place::Key(i) => Spot::Key(i),
                    Place::Value(i) => Spot::Value(i),
                    Place::Field(d, None, k) => {
                        self.m.struct_of(d).map_or(spot, |s| field(&s.fields, k))
                    }
                    Place::Field(d, Some(v), k) => {
                        let of = self.m.enum_of(d).and_then(|e| e.variants.get(v as usize));
                        of.map_or(spot, |v| field(&v.fields, k))
                    }
                };
                self.adopt_at(&l.number, e, spot)?;
            }
        }
        Ok(())
    }

    /// A weak number converted to `e`; where it sits in a list or a record,
    /// a failure names the place and the value (decision 197).
    fn adopt_at(
        &self,
        t: &crate::value::Tensor,
        e: ElemType,
        spot: Spot<'m>,
    ) -> Result<crate::value::Tensor, Fail> {
        crate::value::adopt(t, e).map_err(|err| {
            let (
                Spot::Item(_) | Spot::Field(_) | Spot::Key(_) | Spot::Value(_),
                ElemType::Num(d),
                true,
            ) = (spot, e, t.shape().is_empty() && !t.idiv)
            else {
                return err;
            };
            let shown = if t.is_float() {
                crate::format::float_text(t.f64_at(0))
            } else {
                t.i128_at(0).to_string()
            };
            if crate::value::is_float(d) {
                Fail::new(format!(
                    "{spot} is {shown}, and `{}`'s largest finite value is {}",
                    d.as_str(),
                    crate::value::largest_finite(d)
                ))
            } else {
                let (lo, hi) = crate::value::int_range(d);
                Fail::new(format!(
                    "{spot} is {shown}, and `{}` holds only {lo} to {hi}",
                    d.as_str()
                ))
            }
        })
    }
}

/// True if a conversion gave `new` for `old`: another value, or a weak
/// number that took a type.
pub(super) fn differs(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Tensor(a), Value::Tensor(b)) => a.weak != b.weak || a.dtype() != b.dtype(),
        (Value::List(a), Value::List(b)) => !Rc::ptr_eq(a, b),
        (Value::Enum(a), Value::Enum(b)) => !Rc::ptr_eq(a, b),
        (Value::Struct(a), Value::Struct(b)) => !Rc::ptr_eq(a, b),
        (Value::Map(a), Value::Map(b)) => !Rc::ptr_eq(a, b),
        // Nothing in these converts.
        (Value::Str(_) | Value::Unit | Value::Range(..) | Value::Layer(_) | Value::Moved(_), _) => {
            false
        }
        // A conversion keeps the kind of value.
        _ => true,
    }
}

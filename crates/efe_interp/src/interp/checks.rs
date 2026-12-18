//! The run-time checks of carried types (Stage G3b2, decisions 181 and
//! 192–195): what a list or a generic enum carries when it is built or
//! changed, and the checks where a value of a type not fully known
//! statically meets a typed parameter, `let`, field or return.

use std::collections::HashMap;
use std::rc::Rc;

use efe_check::dim::Poly;
use efe_check::ty::{Dt, Rest, Ty};
use efe_ir::{CheckReason, FuncId, Op, ValueId};
use efe_parser::{BoundKind, ElemType};
use efe_resolve::DefId;

use super::{Env, Frame, Interp, R};
use crate::carried::{Clash, RtDt, RtKind, RtTy};
use crate::error::Fail;
use crate::value::{ListVal, Value};

/// The deepest a check walks a wanted type (a static type of the program,
/// within the parser's nesting limit) before it stops checking.
const MAX_DEPTH: usize = 256;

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
/// arguments, or a type variable. A tensor, `str` or a non-generic record
/// is checked by `conform` alone.
pub(crate) fn carries(want: &Ty) -> bool {
    match want {
        Ty::List { .. } | Ty::Param(_) => true,
        Ty::Enum { args, .. } | Ty::Struct { args, .. } => !args.is_empty(),
        _ => false,
    }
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

impl Interp<'_, '_> {
    // ----- What a value carries when it is built -----

    /// The element type a new list carries: its site's static type when
    /// that is closed (interned, so lists of one type share it), else what
    /// its items have, joined. Items of a different kind, element type or
    /// rank are an error (decision 193).
    pub(super) fn new_list(
        &self,
        static_ty: Option<&Ty>,
        items: Vec<Value>,
    ) -> Result<Value, Fail> {
        if let Some(Ty::List { args }) = static_ty {
            if let Some(elem) = args.first().and_then(|a| self.types.closed(a)) {
                return Ok(Value::List(Rc::new(ListVal::new(items, elem))));
            }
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
        Ok(Value::List(Rc::new(ListVal::new(items, elem))))
    }

    /// The carried element type after `item` joins `list`, or `None` if it
    /// already holds it; a clash is an error naming `what` did it (`push`,
    /// `xs[i] = …`), formatted only then.
    pub(super) fn list_add(
        &self,
        list: &ListVal,
        item: &Value,
        what: &str,
    ) -> Result<Option<Rc<RtTy>>, Fail> {
        self.types.add(&list.elem, item).map_err(|Clash| {
            let got = self.types.of_value(item);
            Fail::new(format!(
                "`{what}` can't put a `{}` in a `list[{}]`",
                self.types.show(&got),
                self.types.show(&list.elem)
            ))
            .hint(ONE_KIND)
        })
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
    /// variable to clashing types are an error. `None` for an enum without
    /// type parameters.
    pub(super) fn enum_carried(
        &self,
        def: DefId,
        variant: u32,
        static_ty: &Ty,
        fields: &[Value],
    ) -> Result<Option<Rc<RtTy>>, Fail> {
        let Some(layout) = self.m.enum_of(def) else {
            return Ok(None);
        };
        if layout.type_params.is_empty() {
            return Ok(None);
        }
        if let Some(closed) = self.types.closed(static_ty) {
            return Ok(Some(closed));
        }
        let params = &layout.type_params;
        let mut binds: Vec<Option<Rc<RtTy>>> = vec![None; params.len()];
        let mut from: Vec<Option<usize>> = vec![None; params.len()];
        if let Ty::Enum { args, .. } = static_ty {
            for (b, a) in binds.iter_mut().zip(args) {
                *b = self.types.closed(a);
            }
        }
        let names = layout.variants.get(variant as usize);
        let declared = names.map(|v| v.fields.as_slice()).unwrap_or_default();
        for (i, (f, val)) in declared.iter().zip(fields).enumerate() {
            let got = self.types.of_value(val);
            let before: Vec<bool> = binds.iter().map(Option::is_some).collect();
            if let Err(k) = self.types.bind_params(&f.ty, &got, params, &mut binds, 0) {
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
            for (k, was) in before.into_iter().enumerate() {
                if !was && binds[k].is_some() {
                    from[k] = Some(i);
                }
            }
        }
        // A bound is held at a typed call (decision 181), as a struct's is,
        // not where the value is built.
        let args: Box<[Rc<RtTy>]> = binds
            .into_iter()
            .map(|b| b.unwrap_or_else(|| self.types.unknown()))
            .collect();
        Ok(Some(self.types.node(RtKind::Enum(def, args))))
    }

    // ----- Checking a value against a type -----

    /// `got` checked against `want`: kinds, element types, ranks and known
    /// sizes, binding in `env` the sizes and element types not bound yet,
    /// and in `binds` the type variables. An unknown part passes, and a
    /// size widened to `_` is left to the item reads (decision 193).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fit(
        &self,
        want: &Ty,
        got: &Rc<RtTy>,
        env: &mut Env,
        deferred: &mut Vec<(Poly, i64)>,
        binds: &mut Binds,
        src: usize,
        depth: usize,
    ) -> Result<(), Misfit> {
        if depth > MAX_DEPTH || matches!(got.kind, RtKind::Unknown) {
            return Ok(());
        }
        match want {
            Ty::Unknown | Ty::Error | Ty::Never | Ty::Hole(_) => Ok(()),
            Ty::Param(p) => match binds.get(p) {
                None => {
                    binds.insert(*p, (Rc::clone(got), src));
                    Ok(())
                }
                Some((old, from)) => match self.types.join(old, got) {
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
                    Dt::Param(d) => {
                        if let RtDt::Known(e) = dt {
                            match env.dtypes.get(&d) {
                                Some(bound) if bound != e => return Err(Misfit::Type),
                                Some(_) => {}
                                None => {
                                    env.dtypes.insert(d, *e);
                                }
                            }
                        }
                    }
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
            Ty::Enum { def, args } | Ty::Struct { def, args, .. } => {
                let (RtKind::Enum(d, got_args) | RtKind::Struct(d, got_args)) = &got.kind else {
                    return Err(Misfit::Type);
                };
                let same_kind = matches!(
                    (want, &got.kind),
                    (Ty::Enum { .. }, RtKind::Enum(..)) | (Ty::Struct { .. }, RtKind::Struct(..))
                );
                if d != def || !same_kind {
                    return Err(Misfit::Type);
                }
                for (a, g) in args.iter().zip(got_args.iter()) {
                    self.fit(a, g, env, deferred, binds, src, depth + 1)?;
                }
                Ok(())
            }
            Ty::List { args } => {
                let RtKind::List(elem) = &got.kind else {
                    return Err(Misfit::Type);
                };
                match args.first() {
                    Some(a) => self.fit(a, elem, env, deferred, binds, src, depth + 1),
                    None => Ok(()),
                }
            }
        }
    }

    /// The carried-type part of a `check` (decision 192), after `conform`
    /// passed: a list's element type and a generic type's arguments.
    pub(super) fn check_carried(
        &self,
        v: &Value,
        want: &Ty,
        reason: CheckReason,
        env: &mut Env,
    ) -> Result<(), Fail> {
        if !carries(want) {
            return Ok(());
        }
        let got = self.types.of_value(v);
        let mut deferred = Vec::new();
        let mut binds = Binds::new();
        match self.fit(want, &got, env, &mut deferred, &mut binds, 0, 0) {
            Ok(()) => Ok(()),
            Err(_) => {
                let what = match reason {
                    CheckReason::Field => "this field's value",
                    CheckReason::Return => "the returned value",
                    _ => "this value",
                };
                Err(self.mismatch(Fail::new(""), what, want, &self.types.show(&got), env))
            }
        }
    }

    /// `check.call @f(…)` (decision 195): every argument against its
    /// parameter's type, with one binding of `f`'s type variables, the
    /// typed arguments seeding it; then the bounds of what they bound.
    /// Arguments are borrowed, so a value moved into the call stays moved.
    #[inline(never)]
    pub(super) fn check_call_op(
        &mut self,
        fr: &mut Frame,
        op: &Op,
        func: FuncId,
        args: &[ValueId],
    ) -> R<Value> {
        let at = op.span;
        let f = self.m.function(func);
        let mut env = Env::default();
        let mut deferred = Vec::new();
        let mut binds = Binds::new();
        for (k, (p, a)) in f.params.iter().zip(args).enumerate() {
            let Some(Some(v)) = fr.values.get(a.0 as usize) else {
                return Err(self.internal(&format!("value %{} is used before it has one", a.0), at));
            };
            let got = self.types.of_value(v);
            match self.fit(&p.ty, &got, &mut env, &mut deferred, &mut binds, k, 0) {
                Ok(()) => {}
                Err(Misfit::Type) => {
                    let fail = self.mismatch(
                        Fail::new(""),
                        &format!("argument `{}` of `{}`", p.name, f.name),
                        &p.ty,
                        &self.types.show(&got),
                        &env,
                    );
                    return Err(self.fail(fail, at));
                }
                Err(Misfit::Var {
                    param,
                    first,
                    src,
                    second,
                }) => {
                    let fail = Fail::new(format!(
                        "`{}`'s `{}` is `{}` from its {} argument but `{}` from its {}",
                        f.name,
                        self.m.def_name(param),
                        self.types.show(&first),
                        ordinal(src),
                        self.types.show(&second),
                        ordinal(k)
                    ));
                    return Err(self.fail(fail, at));
                }
            }
        }
        for (p, bound) in &f.bounds {
            let Some((t, src)) = binds.get(p) else {
                continue;
            };
            if !t.satisfies(*bound) {
                let fail = Fail::new(format!(
                    "`{}`'s `{}` is `{}` from its {} argument, which isn't `{}`",
                    f.name,
                    self.m.def_name(*p),
                    self.types.show(t),
                    ordinal(*src),
                    bound.as_str()
                ))
                .hint(bound_hint(*bound));
                return Err(self.fail(fail, at));
            }
        }
        Ok(Value::Unit)
    }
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

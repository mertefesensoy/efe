//! Types the lowering builds itself: written annotations, layer and struct
//! members seen from outside, and the few fixed types of synthesized ops.
//!
//! The checker gives every expression its type; these cover what is not an
//! expression (a `let`'s annotation, a parameter, a member) and the values
//! the lowering adds (a member read while expanding `model - lr * g`).

use efe_check::dim::{Atom, Dim, Poly};
use efe_check::ty::{Dt, Rest, Shape, TensorTy, Ty};
use efe_parser::{Dim as AstDim, DimKind, DimOp, Elem, ElemType, Type, TypeArg, TypeKind};
use efe_resolve::{DefId, DefKind, ResolveOutput};

/// `()`.
#[must_use]
pub(crate) fn unit() -> Ty {
    Ty::Unit
}

/// A scalar of element type `e`.
#[must_use]
pub(crate) fn scalar(e: &str) -> Ty {
    Ty::scalar(ElemType::from_name(e).map_or(Dt::Unknown, Dt::Known))
}

/// The type a written annotation stands for, as the checker reads it: dtype
/// and rank variables, sizes as polynomials over names, and type variables
/// and arguments (Stage G3a). `params` gives each struct's or enum's number
/// of dimensions and of type parameters, so a plain `Batch` has unknown
/// ones, and `Name[…]`'s arguments are read by their places.
pub(crate) fn annotation(
    ty: &Type<'_>,
    res: &ResolveOutput<'_>,
    params: &dyn Fn(DefId) -> (usize, usize),
) -> Ty {
    let def_at = |span: efe_parser::Span| res.use_at(span).map(|u| u.def);
    match &ty.kind {
        TypeKind::Qualified(qualified) => annotation(&qualified.ty, res, params),
        TypeKind::Named(_) => def_at(ty.span).map_or(Ty::Unknown, |def| {
            named(def, Vec::new(), Vec::new(), res, params)
        }),
        TypeKind::Applied { name, args } => def_at(name.span).map_or(Ty::Unknown, |def| {
            let (n_dims, _) = params(def);
            let mut dims = Vec::new();
            let mut types = Vec::new();
            for (i, arg) in args.iter().enumerate() {
                match arg {
                    TypeArg::Dim(d) if i < n_dims => dims.push(dim(d, res)),
                    TypeArg::Type(_) if i < n_dims => dims.push(Dim::Unknown),
                    TypeArg::Type(t) => types.push(annotation(t, res, params)),
                    TypeArg::Dim(d) => types.push(match &d.kind {
                        DimKind::Named(_) => def_at(d.span).map_or(Ty::Unknown, |td| {
                            named(td, Vec::new(), Vec::new(), res, params)
                        }),
                        _ => Ty::Unknown,
                    }),
                }
            }
            named(def, dims, types, res, params)
        }),
        TypeKind::Tensor {
            elem,
            elem_span,
            dims,
        } => {
            let dtype = match elem {
                Elem::Known(e) => Dt::Known(*e),
                Elem::Var(_) => match def_at(*elem_span) {
                    Some(def) if matches!(res.def(def).kind, DefKind::DtypeVar { .. }) => {
                        Dt::Param(def)
                    }
                    _ => Dt::Unknown,
                },
                Elem::Any => Dt::Unknown,
            };
            let shape = match dims {
                None => Shape::unknown(),
                Some(dims) => shape(dims, res),
            };
            Ty::tensor(dtype, shape)
        }
        TypeKind::Error => Ty::Unknown,
    }
}

fn named(
    def: DefId,
    dims: Vec<Dim>,
    args: Vec<Ty>,
    res: &ResolveOutput<'_>,
    params: &dyn Fn(DefId) -> (usize, usize),
) -> Ty {
    let d = res.def(def);
    // `list[T]` (Stage G3b): its one type argument, whatever the table of
    // declared parameters says of a built-in.
    if matches!(d.kind, DefKind::BuiltinType) && d.name == "list" {
        return Ty::list(args.into_iter().next().unwrap_or(Ty::Unknown));
    }
    // `map[K, V]` (Stage G3c), likewise.
    if matches!(d.kind, DefKind::BuiltinType) && d.name == "map" {
        let mut a = args.into_iter();
        return Ty::map(
            a.next().unwrap_or(Ty::Unknown),
            a.next().unwrap_or(Ty::Unknown),
        );
    }
    let (n_dims, n_types) = params(def);
    let args = if args.len() == n_types {
        args
    } else {
        vec![Ty::Unknown; n_types]
    };
    match d.kind {
        DefKind::BuiltinType if d.name == "str" => Ty::Str,
        DefKind::BuiltinType => {
            Ty::scalar(ElemType::from_name(d.name).map_or(Dt::Unknown, Dt::Known))
        }
        DefKind::DtypeVar { .. } => Ty::scalar(Dt::Param(def)),
        DefKind::TypeVar { .. } => Ty::Param(def),
        DefKind::Struct => {
            let dims = if dims.len() == n_dims {
                dims
            } else {
                vec![Dim::Unknown; n_dims]
            };
            Ty::Struct { def, dims, args }
        }
        DefKind::Layer => Ty::Layer { def, own: false },
        DefKind::Enum => Ty::Enum { def, args },
        _ => Ty::Unknown,
    }
}

/// `ty` with each type parameter in `params` replaced by the argument at
/// its place (a value's type arguments); with none given, unknown.
#[must_use]
pub(crate) fn subst_params(ty: &Ty, params: &[DefId], args: &[Ty]) -> Ty {
    match ty {
        Ty::Param(p) => match params.iter().position(|q| q == p) {
            Some(i) => args.get(i).cloned().unwrap_or(Ty::Unknown),
            None => ty.clone(),
        },
        Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => {
            ty.map_type_args(|a| subst_params(a, params, args))
        }
        other => other.clone(),
    }
}

fn shape(dims: &[AstDim<'_>], res: &ResolveOutput<'_>) -> Shape {
    let mut shape = Shape::default();
    for d in dims {
        if let DimKind::Rest(name) = &d.kind {
            let rest = name
                .and_then(|n| res.use_at(n.span))
                .map(|u| u.def)
                .filter(|&def| matches!(res.def(def).kind, DefKind::RankVar { .. }))
                .map_or(Rest::Unknown, Rest::Param);
            shape.rest = Some(rest);
        } else {
            let size = dim(d, res);
            if shape.rest.is_some() {
                shape.suffix.push(size);
            } else {
                shape.prefix.push(size);
            }
        }
    }
    shape
}

/// A written size, with a work list: a dimension tree may be about 1024
/// levels deep.
pub(crate) fn dim(d: &AstDim<'_>, res: &ResolveOutput<'_>) -> Dim {
    let mut work: Vec<(&AstDim<'_>, bool)> = vec![(d, false)];
    let mut values: Vec<Option<Poly>> = Vec::new();
    while let Some((node, done)) = work.pop() {
        match &node.kind {
            DimKind::Binary { op, lhs, rhs } => {
                if done {
                    let r = values.pop().flatten();
                    let l = values.pop().flatten();
                    let v = match (l, r) {
                        (Some(l), Some(r)) => match op {
                            DimOp::Add => l.add(&r).ok(),
                            DimOp::Sub => l.sub(&r).ok(),
                            DimOp::Mul => l.mul(&r).ok(),
                        },
                        _ => None,
                    };
                    values.push(v);
                } else {
                    work.push((node, true));
                    work.push((rhs, false));
                    work.push((lhs, false));
                }
            }
            DimKind::Named(_) => {
                let v = res
                    .use_at(node.span)
                    .map(|u| u.def)
                    .filter(|&def| {
                        matches!(res.def(def).kind, DefKind::DimVar { .. } | DefKind::Const)
                    })
                    .map(|def| Poly::atom(Atom::Name(def)));
                values.push(v);
            }
            DimKind::Fixed(digits) => {
                let v = efe_lexer::int_value(digits)
                    .and_then(|v| i64::try_from(v).ok())
                    .map(Poly::constant);
                values.push(v);
            }
            DimKind::Unknown | DimKind::Rest(_) => values.push(None),
        }
    }
    values.pop().flatten().map_or(Dim::Unknown, Dim::Known)
}

/// `ty` with every size that mentions one of `vars` made unknown: a layer's
/// member seen from outside the layer, whose sizes are its own.
pub(crate) fn forget(ty: &Ty, vars: &[DefId]) -> Ty {
    map_dims(ty, &mut |d| match d {
        Dim::Known(p)
            if p.atoms()
                .any(|a| matches!(a, Atom::Name(v) if vars.contains(&v))) =>
        {
            Dim::Unknown
        }
        other => other.clone(),
    })
}

/// `ty` with every part that names nothing in the function being lowered made
/// unknown (decision 252): a size, rank or element type the checker inferred
/// for one call and left open, and a variable `declared` doesn't know, a
/// callee's that reached an argument's type. An open type argument and an
/// open element type stay for the verifier to reject: the checker reports
/// or defaults every one.
pub(crate) fn settle(ty: &Ty, declared: &dyn Fn(DefId) -> bool) -> Ty {
    let size = |d: &Dim| match d {
        Dim::Known(p) if !sizes_declared(p, declared) => Dim::Unknown,
        other => other.clone(),
    };
    match ty {
        Ty::Tensor(t) => {
            let dtype = match t.dtype {
                Dt::Param(p) if !declared(p) => Dt::Unknown,
                other => other,
            };
            let rest = t.shape.rest.map(|r| match r {
                Rest::Fresh(_) => Rest::Unknown,
                Rest::Param(p) if !declared(p) => Rest::Unknown,
                other => other,
            });
            Ty::from_tensor(TensorTy {
                dtype,
                shape: Shape {
                    prefix: t.shape.prefix.iter().map(size).collect(),
                    rest,
                    suffix: t.shape.suffix.iter().map(size).collect(),
                },
                value: t.value.clone().filter(|p| sizes_declared(p, declared)),
            })
        }
        Ty::Param(p) if !declared(*p) => Ty::Unknown,
        Ty::Struct { def, dims, args } => Ty::Struct {
            def: *def,
            dims: dims.iter().map(size).collect(),
            args: args.iter().map(|a| settle(a, declared)).collect(),
        },
        Ty::Enum { .. } | Ty::List { .. } | Ty::Map { .. } => {
            ty.map_type_args(|a| settle(a, declared))
        }
        other => other.clone(),
    }
}

/// True if every size `p` mentions is one `declared` knows.
fn sizes_declared(p: &Poly, declared: &dyn Fn(DefId) -> bool) -> bool {
    p.atoms().all(|a| matches!(a, Atom::Name(d) if declared(d)))
}

/// The first part of `ty` that names nothing `declared` knows, or that only
/// the checker's inference uses, as a message says it; `None` in a type a
/// reader of the text can resolve. The verifier's rule (decision 252).
pub(crate) fn unresolved(ty: &Ty, declared: &dyn Fn(DefId) -> bool) -> Option<&'static str> {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        let sizes: Vec<&Dim> = match t {
            Ty::Hole(_) => return Some("an open type argument"),
            Ty::Error => return Some("the error type"),
            Ty::Param(p) if !declared(*p) => return Some("a type variable not declared here"),
            Ty::Tensor(t) => {
                match t.dtype {
                    Dt::Var(_) => return Some("an open element type"),
                    Dt::Param(p) if !declared(p) => {
                        return Some("an element-type variable not declared here");
                    }
                    _ => {}
                }
                match t.shape.rest {
                    Some(Rest::Fresh(_)) => return Some("an open rank"),
                    Some(Rest::Param(p)) if !declared(p) => {
                        return Some("a rank variable not declared here");
                    }
                    _ => {}
                }
                t.shape.prefix.iter().chain(&t.shape.suffix).collect()
            }
            Ty::Struct { dims, args, .. } => {
                work.extend(args);
                dims.iter().collect()
            }
            Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => {
                work.extend(args);
                Vec::new()
            }
            _ => Vec::new(),
        };
        for a in sizes
            .into_iter()
            .filter_map(Dim::poly)
            .flat_map(Poly::atoms)
        {
            match a {
                Atom::Fresh(_) => return Some("an open size"),
                Atom::Name(d) if !declared(d) => return Some("a size not declared here"),
                Atom::Name(_) => {}
            }
        }
    }
    None
}

/// `ty` with a struct's dimensions `vars` replaced by `dims` (unknown when
/// `dims` is shorter): a field of a value of type `Batch[B, T]`.
pub(crate) fn instantiate(ty: &Ty, vars: &[DefId], dims: &[Dim]) -> Ty {
    map_dims(ty, &mut |d| {
        let Dim::Known(p) = d else {
            return Dim::Unknown;
        };
        if !p
            .atoms()
            .any(|a| matches!(a, Atom::Name(v) if vars.contains(&v)))
        {
            return d.clone();
        }
        let mut unknown = false;
        let replaced = p.substitute(&mut |atom| {
            let Atom::Name(v) = atom else { return None };
            let i = vars.iter().position(|x| *x == v)?;
            match dims.get(i) {
                Some(Dim::Known(q)) => Some(q.clone()),
                _ => {
                    unknown = true;
                    None
                }
            }
        });
        match replaced {
            Ok(q) if !unknown => Dim::Known(q),
            _ => Dim::Unknown,
        }
    })
}

/// `ty` with `f` applied to every size in it.
fn map_dims(ty: &Ty, f: &mut dyn FnMut(&Dim) -> Dim) -> Ty {
    match ty {
        Ty::Tensor(t) => {
            let shape = Shape {
                prefix: t.shape.prefix.iter().map(&mut *f).collect(),
                rest: t.shape.rest,
                suffix: t.shape.suffix.iter().map(&mut *f).collect(),
            };
            Ty::from_tensor(TensorTy {
                dtype: t.dtype,
                shape,
                value: None,
            })
        }
        Ty::Struct { def, dims, args } => Ty::Struct {
            def: *def,
            dims: dims.iter().map(&mut *f).collect(),
            args: args.iter().map(|a| map_dims(a, &mut *f)).collect(),
        },
        Ty::Enum { .. } | Ty::List { .. } | Ty::Map { .. } => {
            ty.map_type_args(|a| map_dims(a, &mut *f))
        }
        other => other.clone(),
    }
}

/// True for an element type the program learns only when it runs: unknown
/// (`_`), or weak (`{integer}`, `{float}`), which takes what it meets.
pub(crate) fn weak_or_unknown(dt: Dt) -> bool {
    matches!(dt, Dt::Unknown | Dt::Weak(_))
}

/// True for `{integer}`, or a tensor of it.
pub(crate) fn weak_int(ty: &Ty) -> bool {
    matches!(ty, Ty::Tensor(t) if t.dtype == Dt::Weak(efe_check::ty::WeakKind::Int))
}

/// True for `{float}`: a number no context typed, of float kind.
pub(crate) fn weak_float(ty: &Ty) -> bool {
    matches!(ty, Ty::Tensor(t) if t.dtype == Dt::Weak(efe_check::ty::WeakKind::Float))
}

/// True if `value`'s type leaves unknown something `want` knows, so a value
/// of it must be checked against `want` when the program runs: an element
/// type, a rank, a size, or the whole type.
pub(crate) fn needs_check(value: &Ty, want: &Ty) -> bool {
    match (value, want) {
        (_, Ty::Unknown | Ty::Error) => false,
        (Ty::Unknown | Ty::Error, _) => true,
        (Ty::Tensor(v), Ty::Tensor(w)) => {
            let dtype = weak_or_unknown(v.dtype) && !weak_or_unknown(w.dtype);
            dtype || shape_less_known(&v.shape, &w.shape)
        }
        (
            Ty::Struct {
                dims: v, args: a, ..
            },
            Ty::Struct {
                dims: w, args: b, ..
            },
        ) => {
            v.iter()
                .zip(w)
                .any(|(x, y)| *x == Dim::Unknown && *y != Dim::Unknown)
                || a.iter().zip(b).any(|(x, y)| needs_check(x, y))
        }
        // Into type arguments (Stage G3b2): `list[_]` meeting `list[i64]`
        // checks what the list carries.
        (Ty::List { args: a }, Ty::List { args: b })
        | (Ty::Map { args: a }, Ty::Map { args: b }) => {
            a.iter().zip(b).any(|(x, y)| needs_check(x, y))
        }
        (Ty::Enum { def: d, args: a }, Ty::Enum { def: e, args: b }) if d == e => {
            a.iter().zip(b).any(|(x, y)| needs_check(x, y))
        }
        _ => false,
    }
}

/// True if a value of type `got` gives an element type to one of the variables
/// `bounded` that `want` names, and its type doesn't say which.
pub(crate) fn meets_bound(got: &Ty, want: &Ty, bounded: &[DefId]) -> bool {
    let Ty::Tensor(w) = want else {
        // Inside a list or a generic type, what it carries is checked anyway.
        return false;
    };
    matches!(w.dtype, Dt::Param(d) if bounded.contains(&d))
        && match got {
            Ty::Tensor(g) => weak_or_unknown(g.dtype),
            _ => got.is_gradual(),
        }
}

/// True if `ty` leaves open an element type, a rank or a whole type somewhere:
/// more than sizes.
pub(crate) fn open_kind(ty: &Ty) -> bool {
    match ty {
        Ty::Unknown | Ty::Error => true,
        Ty::Tensor(t) => t.dtype == Dt::Unknown || t.shape.rest == Some(Rest::Unknown),
        Ty::Struct { args, .. } | Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => {
            args.iter().any(open_kind)
        }
        _ => false,
    }
}

/// Each type variable `want` names, with the part of `got` at its place.
pub(crate) fn bind_params(want: &Ty, got: &Ty, found: &mut impl FnMut(DefId, &Ty)) {
    match (want, got) {
        (Ty::Param(p), _) => found(*p, got),
        (Ty::List { args: a }, Ty::List { args: b })
        | (Ty::Map { args: a }, Ty::Map { args: b })
        | (Ty::Enum { args: a, .. }, Ty::Enum { args: b, .. })
        | (Ty::Struct { args: a, .. }, Ty::Struct { args: b, .. }) => {
            for (x, y) in a.iter().zip(b) {
                bind_params(x, y, found);
            }
        }
        _ => {}
    }
}

/// Adds the type variables `ty` names to `out`.
pub(crate) fn params_in(ty: &Ty, out: &mut Vec<DefId>) {
    bind_params(ty, ty, &mut |p, _| out.push(p));
}

/// `ty`, a call's static type, with a part unknown where the declared result
/// type `ret` names a type variable no parameter does.
pub(crate) fn without_free(ret: &Ty, ty: &Ty, met: &[DefId]) -> Ty {
    match (ret, ty) {
        (Ty::Param(p), _) if !met.contains(p) => Ty::Unknown,
        (Ty::List { args: a } | Ty::Map { args: a }, Ty::List { .. } | Ty::Map { .. })
        | (Ty::Enum { args: a, .. }, Ty::Enum { .. })
        | (Ty::Struct { args: a, .. }, Ty::Struct { .. }) => {
            let mut at = 0;
            ty.map_type_args(|t| {
                at += 1;
                a.get(at - 1)
                    .map_or_else(|| t.clone(), |r| without_free(r, t, met))
            })
        }
        _ => ty.clone(),
    }
}

/// True if a value of type `want` carries something a run-time check of a
/// value of unknown type compares (Stage G3b2, decision 192): a list's
/// element type, a generic type's arguments, or a type variable. A tensor,
/// `str` or a non-generic record is checked by the boundary it already has.
pub(crate) fn carries(want: &Ty) -> bool {
    let known = |t: &Ty| !matches!(t, Ty::Unknown | Ty::Error | Ty::Hole(_));
    match want {
        Ty::Param(_) => true,
        Ty::List { args } | Ty::Map { args } | Ty::Enum { args, .. } | Ty::Struct { args, .. } => {
            args.iter().any(known)
        }
        _ => false,
    }
}

fn shape_less_known(v: &Shape, w: &Shape) -> bool {
    if v.rest == Some(Rest::Unknown) {
        // An unknown rank: anything `want` knows about it is new.
        return w.rest != Some(Rest::Unknown) || !w.prefix.is_empty() || !w.suffix.is_empty();
    }
    let pairs = v
        .prefix
        .iter()
        .zip(&w.prefix)
        .chain(v.suffix.iter().zip(&w.suffix));
    pairs
        .into_iter()
        .any(|(a, b)| *a == Dim::Unknown && *b != Dim::Unknown)
}

/// True if a value of type `got` may stand where `want` is expected, as far
/// as the verifier can tell without the checker's size arithmetic: the same
/// kind of type, and the same element type and rank where both are known.
/// Unknown types, `never` and errors fit anything.
#[must_use]
pub(crate) fn fits(got: &Ty, want: &Ty) -> bool {
    match (got, want) {
        (g, w) if g.is_gradual() || w.is_gradual() => true,
        // A type variable may be any type: one function serves them all
        // (Stage G3a). The checker has checked each use.
        (Ty::Param(_) | Ty::Hole(_), _) | (_, Ty::Param(_) | Ty::Hole(_)) => true,
        (Ty::Never, _) => true,
        (Ty::Tensor(g), Ty::Tensor(w)) => {
            let dtype = match (g.dtype, w.dtype) {
                (Dt::Known(a), Dt::Known(b)) => a == b,
                _ => true,
            };
            let rank = match (g.shape.dims(), w.shape.dims()) {
                (Some(a), Some(b)) => a.len() == b.len(),
                _ => true,
            };
            dtype && rank
        }
        (Ty::Struct { def: a, .. }, Ty::Struct { def: b, .. })
        | (Ty::Layer { def: a, .. }, Ty::Layer { def: b, .. })
        | (Ty::Enum { def: a, .. }, Ty::Enum { def: b, .. }) => a == b,
        (Ty::List { .. }, Ty::List { .. }) | (Ty::Map { .. }, Ty::Map { .. }) => true,
        (Ty::Str, Ty::Str) | (Ty::Unit, Ty::Unit) | (Ty::Range, Ty::Range) => true,
        _ => false,
    }
}

/// What is known statically about a value's rank, for `&&` and `||`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RankClass {
    /// Rank 0.
    Scalar,
    /// Rank 1 or more.
    Tensor,
    /// Not known until the program runs.
    Unknown,
}

/// What `ty` says about the rank of its values.
#[must_use]
pub(crate) fn rank_class(ty: &Ty) -> RankClass {
    match ty {
        Ty::Tensor(t) if t.shape.is_scalar() => RankClass::Scalar,
        Ty::Tensor(t) if !t.shape.prefix.is_empty() || !t.shape.suffix.is_empty() => {
            RankClass::Tensor
        }
        _ => RankClass::Unknown,
    }
}

/// `ty` with its element type replaced by `e` (same shape).
#[must_use]
pub(crate) fn with_dtype(ty: &Ty, e: &str) -> Ty {
    match ty {
        Ty::Tensor(t) => Ty::tensor(
            ElemType::from_name(e).map_or(Dt::Unknown, Dt::Known),
            t.shape.clone(),
        ),
        other => other.clone(),
    }
}

/// True if any part of `ty` is an already-reported error: a clean module
/// has none.
#[must_use]
pub(crate) fn has_error(ty: &Ty) -> bool {
    matches!(ty, Ty::Error)
}

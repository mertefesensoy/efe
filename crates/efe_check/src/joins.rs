//! What the branches of an `if` or the arms of a `match` give together
//! (decision 262).
//!
//! The value may come from any branch, so its type is what every branch
//! guarantees: a part one of them leaves unknown is unknown, whichever comes
//! first. A later annotation then checks it when the program runs.
//!
//! Where the value meets an expected type directly, as in `let m: i64 = if c
//! { u } else { 1.5 };`, each branch is held to it while checking (decision
//! 269): [`Checker::note_branches`] keeps their types under the span of the
//! whole, and [`Checker::branch_misfit`] looks at them again.

use efe_parser::{Expr, ExprKind, Span};

use crate::checker::Checker;
use crate::dim::{Atom, Dim};
use crate::ty::{Dt, Rest, Shape, TensorTy, Ty};

impl<'a> Checker<'a, '_> {
    /// The type both `a` and `b` have: every part they agree on, and unknown
    /// for the rest. They fit each other.
    pub(crate) fn guaranteed(&mut self, a: &Ty, b: &Ty) -> Ty {
        let (a, b) = (self.resolve_holes(a.clone()), self.resolve_holes(b.clone()));
        match (&a, &b) {
            (Ty::Never, _) => b,
            (_, Ty::Never) => a,
            (Ty::Unknown | Ty::Error, other) | (other, Ty::Unknown | Ty::Error) => {
                // Nothing else will say what the other's holes are.
                self.holes_unknown(other);
                Ty::Unknown
            }
            (Ty::Tensor(x), Ty::Tensor(y)) => {
                let (l, r) = (self.infer.resolve(x.dtype), self.infer.resolve(y.dtype));
                let dtype = if l == r { l } else { Dt::Unknown };
                Ty::from_tensor(TensorTy {
                    dtype,
                    shape: self.guaranteed_shape(&x.shape, &y.shape),
                    value: x.value.clone().filter(|v| y.value.as_ref() == Some(v)),
                })
            }
            (
                Ty::Struct { def, dims, args },
                Ty::Struct {
                    dims: d2, args: a2, ..
                },
            ) => Ty::Struct {
                def: *def,
                dims: dims
                    .iter()
                    .zip(d2)
                    .map(|(x, y)| self.guaranteed_size(x, y))
                    .collect(),
                args: self.guaranteed_args(args, a2),
            },
            (Ty::Enum { def, args }, Ty::Enum { args: a2, .. }) => Ty::Enum {
                def: *def,
                args: self.guaranteed_args(args, a2),
            },
            (Ty::List { args }, Ty::List { args: a2 }) => Ty::List {
                args: self.guaranteed_args(args, a2),
            },
            (Ty::Map { args }, Ty::Map { args: a2 }) => Ty::Map {
                args: self.guaranteed_args(args, a2),
            },
            (Ty::Layer { def, own }, Ty::Layer { own: o2, .. }) => Ty::Layer {
                def: *def,
                own: *own && *o2,
            },
            _ => a,
        }
    }

    /// Notes each element type of the parameter `want` that only untyped
    /// literals have typed so far and the argument `got` leaves unknown: the
    /// call takes `got`'s when it runs, so nothing the literals say holds for
    /// the result (decision 268).
    pub(crate) fn loosen_beside(&mut self, want: &Ty, got: &Ty) {
        let want = self.resolve_holes(want.clone());
        let got = self.resolve_holes(got.clone());
        match (&want, &got) {
            (Ty::Tensor(w), Ty::Tensor(g)) if self.infer.resolve(g.dtype) == Dt::Unknown => {
                self.infer.loosen(w.dtype);
            }
            (Ty::Tensor(w), Ty::Unknown | Ty::Error) => self.infer.loosen(w.dtype),
            (
                Ty::List { args }
                | Ty::Map { args }
                | Ty::Enum { args, .. }
                | Ty::Struct { args, .. },
                Ty::List { args: a2 }
                | Ty::Map { args: a2 }
                | Ty::Enum { args: a2, .. }
                | Ty::Struct { args: a2, .. },
            ) => {
                for (w, g) in args.iter().zip(a2) {
                    self.loosen_beside(w, g);
                }
            }
            _ => {}
        }
    }

    /// Type arguments, pairwise. Left out on one side (`Option` alone), they
    /// are unknown there.
    fn guaranteed_args(&mut self, a: &[Ty], b: &[Ty]) -> Vec<Ty> {
        let n = a.len().max(b.len());
        (0..n)
            .map(|i| match (a.get(i), b.get(i)) {
                (Some(x), Some(y)) => self.guaranteed(x, y),
                (Some(x), None) | (None, Some(x)) => self.guaranteed(x, &Ty::Unknown),
                (None, None) => Ty::Unknown,
            })
            .collect()
    }

    fn guaranteed_size(&self, a: &Dim, b: &Dim) -> Dim {
        match (a, b) {
            (Dim::Known(_), Dim::Known(_)) if self.dim_eq(a, b) => a.clone(),
            _ => Dim::Unknown,
        }
    }

    fn guaranteed_shape(&self, a: &Shape, b: &Shape) -> Shape {
        let sizes = |x: &[Dim], y: &[Dim]| -> Vec<Dim> {
            x.iter()
                .zip(y)
                .map(|(x, y)| self.guaranteed_size(x, y))
                .collect()
        };
        if a.rest == b.rest && a.prefix.len() == b.prefix.len() && a.suffix.len() == b.suffix.len()
        {
            return Shape {
                prefix: sizes(&a.prefix, &b.prefix),
                rest: a.rest,
                suffix: sizes(&a.suffix, &b.suffix),
            };
        }
        // Ranks that may differ: the sizes at each end that both have, no
        // more of them than the lower rank.
        let least = |s: &Shape| s.prefix.len() + s.suffix.len();
        let least = least(a).min(least(b));
        let prefix = sizes(&a.prefix, &b.prefix);
        let (ta, tb) = (a.known_tail(), b.known_tail());
        let n = ta.len().min(tb.len()).min(least - prefix.len());
        Shape {
            suffix: sizes(&ta[ta.len() - n..], &tb[tb.len() - n..]),
            prefix,
            rest: Some(Rest::Unknown),
        }
    }

    /// Keeps the types of the branches of the `if` or `match` at `whole`, each
    /// with its value's span, for [`Checker::branch_misfit`]. A branch that is an
    /// `if` or a `match` itself gives its own.
    #[inline(never)]
    pub(crate) fn note_branches(&mut self, whole: Span, branches: &[(Option<Span>, Ty)]) {
        // Branches that all have a known scalar type leave nothing to look at
        // again.
        let plain = |t: &Ty| {
            matches!(t, Ty::Tensor(t)
                if t.shape.is_scalar() && matches!(t.dtype, Dt::Known(_)))
        };
        if branches.iter().all(|(_, t)| plain(t)) {
            return;
        }
        let mut all = Vec::with_capacity(branches.len());
        for (span, ty) in branches {
            match span.and_then(|s| self.joined.get(&(s.start, s.end))) {
                Some(inner) => all.extend(inner.iter().cloned()),
                None => all.push(ty.clone()),
            }
        }
        self.joined.insert((whole.start, whole.end), all);
    }

    /// Lets the branches under `inner`, the value of the block or the
    /// parentheses at `outer`, be found there too.
    pub(crate) fn same_branches(&mut self, outer: Span, inner: &Expr<'a>) {
        let mut inner = inner;
        while let ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let Some(b) = self.joined.get(&(inner.span.start, inner.span.end)) {
            let b = b.clone();
            self.joined.insert((outer.start, outer.end), b);
        }
    }

    /// The first branch of the `if` or `match` at `at`, if it is one, whose
    /// type doesn't fit `expected`.
    pub(crate) fn branch_misfit(&mut self, at: Span, expected: &Ty) -> Option<Ty> {
        let branches = self.joined.get(&(at.start, at.end))?.clone();
        branches.into_iter().find(|b| !self.fits(b, expected))
    }

    /// True if nothing in `ty` is still being inferred, so that comparing with
    /// it settles nothing.
    pub(crate) fn is_settled(&mut self, ty: &Ty) -> bool {
        let fresh = |d: &Dim| {
            d.poly()
                .is_some_and(|p| p.atoms().any(|a| matches!(a, Atom::Fresh(_))))
        };
        match self.resolve_holes(ty.clone()) {
            Ty::Hole(_) => false,
            Ty::Tensor(t) => {
                !matches!(self.infer.resolve(t.dtype), Dt::Var(_))
                    && !matches!(t.shape.rest, Some(Rest::Fresh(_)))
                    && !t.shape.prefix.iter().chain(&t.shape.suffix).any(fresh)
            }
            Ty::Struct { dims, args, .. } => {
                !dims.iter().any(fresh) && args.iter().all(|a| self.is_settled(a))
            }
            Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => {
                args.iter().all(|a| self.is_settled(a))
            }
            _ => true,
        }
    }
}

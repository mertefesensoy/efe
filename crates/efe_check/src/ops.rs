//! Binary operators: element types, broadcasting, and matrix multiplication.
//!
//! # Element types (decision 22)
//!
//! - Two tensors, or two scalars, must have the same element type. An
//!   unsuffixed literal adapts: it is an inference variable that unifies with
//!   the other side.
//! - A scalar with a tensor adapts to the tensor's element type within its
//!   kind: a float scalar to a float tensor, an integer to an integer one.
//!   Integers and floats never mix.
//! - Arithmetic and ordering need numbers; `&&` and `||` need `bool`s.
//!
//! # Shapes (decision 23)
//!
//! A scalar combines with anything. Otherwise the lower-rank operand must
//! equal the other's last dimensions exactly: `[B, T, H] + [H]`. There is no
//! stretching of size-1 dimensions.
//!
//! # `*` and `.*` (decision 28)
//!
//! `*` needs a scalar on at least one side; tensor times tensor is `.*`
//! (elementwise) or `@` (matrix multiplication).
//!
//! # `@`
//!
//! As in NumPy: `[…, n, k] @ […, k, m]` is `[…, n, m]`, with the leading
//! (batch) dimensions combined by the broadcasting rule; a rank-1 left side
//! drops its `n`, a rank-1 right side drops its `m`.

use efe_parser::{BinaryOp, ElemType, Expr, ExprKind, Span};

use crate::checker::Checker;
use crate::dim::{Dim, Poly};
use crate::error::CheckErrorKind;
use crate::infer::Kind;
use crate::ty::{Dt, Shape, TensorTy, Ty, dim_text, is_float, is_int, shape_text};

impl<'a> Checker<'a, '_> {
    /// `lhs op rhs`, given both sides' types.
    pub(crate) fn binary(
        &mut self,
        op: BinaryOp,
        l: Ty,
        r: Ty,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        let (lt, rt) = match (l, r) {
            (Ty::Error, _) | (_, Ty::Error) => return Ty::Error,
            (Ty::Tensor(a), Ty::Tensor(b)) => (a, b),
            (Ty::Unknown | Ty::Never, Ty::Tensor(_) | Ty::Unknown | Ty::Never)
            | (Ty::Tensor(_), Ty::Unknown | Ty::Never) => return Ty::Unknown,
            (a, b) => {
                let (bad, at) = if matches!(a, Ty::Tensor(_) | Ty::Unknown | Ty::Never) {
                    (b, rhs.span)
                } else {
                    (a, lhs.span)
                };
                let shown = self.show(&bad);
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("`{}` doesn't apply to `{shown}`", op.as_str()),
                    None,
                    None,
                );
                return Ty::Error;
            }
        };
        match op {
            BinaryOp::And | BinaryOp::Or => self.logical(op, &lt, &rt, span, lhs, rhs),
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Gt
            | BinaryOp::Le
            | BinaryOp::Ge => self.comparison(op, &lt, &rt, span, lhs, rhs),
            BinaryOp::MatMul => self.matmul(&lt, &rt, span, lhs, rhs),
            BinaryOp::Pipe => Ty::Unknown,
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Rem
            | BinaryOp::ElemMul
            | BinaryOp::Pow => self.arithmetic(op, &lt, &rt, span, lhs, rhs),
        }
    }

    fn arithmetic(
        &mut self,
        op: BinaryOp,
        lt: &TensorTy,
        rt: &TensorTy,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        for (t, e, other) in [(lt, lhs, rt), (rt, rhs, lt)] {
            if matches!(self.infer.resolve(t.dtype), Dt::Known(ElemType::Bool)) {
                // Convert to the other side's type when it is a known number.
                let target = match self.infer.resolve(other.dtype) {
                    Dt::Known(x) if x != ElemType::Bool => x.as_str(),
                    _ => "f32",
                };
                self.error(
                    CheckErrorKind::WrongOperand,
                    e.span,
                    format!("`{}` doesn't apply to `bool`", op.as_str()),
                    None,
                    Some(format!(
                        "convert it first, as in `{target}({})`",
                        self.text(e.span)
                    )),
                );
                return Ty::Error;
            }
        }
        if op == BinaryOp::Mul && has_rank(&lt.shape) && has_rank(&rt.shape) {
            let names = self.namer();
            let label = format!(
                "{} * {}",
                shape_text(&lt.shape, &names),
                shape_text(&rt.shape, &names)
            );
            self.error(
                CheckErrorKind::NeedsScalar,
                span,
                "`*` needs a scalar on one side".to_owned(),
                Some(label),
                Some(
                    "use `.*` for elementwise multiplication, or `@` for matrix multiplication"
                        .to_owned(),
                ),
            );
            return Ty::Error;
        }
        // Element types first, so a literal meeting `E` names the exact bound
        // it needs (`x * 0.5`: `float`); then the operator's own need, for
        // `x + x`.
        let Some(dtype) = self.combine(op, lt, rt, lhs, rhs) else {
            return Ty::Error;
        };
        let what = format!("`{}`", op.as_str());
        for (t, e) in [(lt, lhs), (rt, rhs)] {
            if self.lacks_kind(t.dtype, Kind::Number, &what, e.span) {
                return Ty::Error;
            }
        }
        let Some(shape) = self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some((lhs, rhs)))
        else {
            return Ty::Error;
        };
        // A size computed from sizes keeps its value: `T - 1`.
        let value = match (op, &lt.value, &rt.value) {
            (BinaryOp::Add, Some(a), Some(b)) => a.add(b).ok(),
            (BinaryOp::Sub, Some(a), Some(b)) => a.sub(b).ok(),
            (BinaryOp::Mul, Some(a), Some(b)) => a.mul(b).ok(),
            _ => None,
        };
        let value = if shape.is_scalar() { value } else { None };
        Ty::from_tensor(TensorTy {
            dtype,
            shape,
            value,
        })
    }

    fn comparison(
        &mut self,
        op: BinaryOp,
        lt: &TensorTy,
        rt: &TensorTy,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        let ordering = !matches!(op, BinaryOp::Eq | BinaryOp::Ne);
        if ordering {
            for (t, e) in [(lt, lhs), (rt, rhs)] {
                if matches!(self.infer.resolve(t.dtype), Dt::Known(ElemType::Bool)) {
                    self.error(
                        CheckErrorKind::WrongOperand,
                        e.span,
                        format!("`{}` doesn't apply to `bool`", op.as_str()),
                        None,
                        None,
                    );
                    return Ty::Error;
                }
            }
        }
        if self.combine(op, lt, rt, lhs, rhs).is_none() {
            return Ty::Error;
        }
        if ordering {
            let what = format!("`{}`", op.as_str());
            for (t, e) in [(lt, lhs), (rt, rhs)] {
                if self.lacks_kind(t.dtype, Kind::Number, &what, e.span) {
                    return Ty::Error;
                }
            }
        }
        match self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some((lhs, rhs))) {
            Some(shape) => Ty::tensor(Dt::Known(ElemType::Bool), shape),
            None => Ty::Error,
        }
    }

    fn logical(
        &mut self,
        op: BinaryOp,
        lt: &TensorTy,
        rt: &TensorTy,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        for (t, e) in [(lt, lhs), (rt, rhs)] {
            let dt = self.infer.resolve(t.dtype);
            let not_bool = match dt {
                Dt::Known(e) => e != ElemType::Bool,
                Dt::Var(_) => matches!(
                    self.infer.kind(dt),
                    Some(Kind::Number | Kind::Int | Kind::Float)
                ),
                // No bound makes `E` a `bool`.
                Dt::Param(_) => true,
                Dt::Unknown => false,
            };
            if not_bool {
                let shown = self.show_dt(dt);
                self.error(
                    CheckErrorKind::WrongOperand,
                    e.span,
                    format!("`{}` needs `bool` operands, not `{shown}`", op.as_str()),
                    None,
                    None,
                );
                return Ty::Error;
            }
        }
        match self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some((lhs, rhs))) {
            Some(shape) => Ty::tensor(Dt::Known(ElemType::Bool), shape),
            None => Ty::Error,
        }
    }

    /// The element type of `lhs op rhs`, or `None` after reporting why there
    /// is none.
    fn combine(
        &mut self,
        op: BinaryOp,
        lt: &TensorTy,
        rt: &TensorTy,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Option<Dt> {
        let (ls, rs) = (lt.shape.is_scalar(), rt.shape.is_scalar());
        let (l, r) = (self.infer.resolve(lt.dtype), self.infer.resolve(rt.dtype));
        // A typed scalar with a tensor adapts within its kind.
        if ls != rs {
            let (s, t) = if ls { (l, r) } else { (r, l) };
            if let (Dt::Known(a), Dt::Known(b)) = (s, t) {
                if same_kind(a, b) {
                    return Some(t);
                }
                self.dtype_error(op, l, r, lhs, rhs);
                return None;
            }
        }
        match self.infer.unify(l, r) {
            Ok(dt) => Some(dt),
            Err(_) => {
                self.dtype_error(op, l, r, lhs, rhs);
                None
            }
        }
    }

    fn dtype_error(&mut self, op: BinaryOp, l: Dt, r: Dt, lhs: &Expr<'a>, rhs: &Expr<'a>) {
        let (ls, rs) = (self.show_dt(l), self.show_dt(r));
        let l_int = self.int_like(l);
        let r_int = self.int_like(r);
        let l_float = self.float_like(l);
        let r_float = self.float_like(r);
        // A literal meeting the function's own `E`: the bound is missing.
        // Mixing an integer with a float: convert the integer side.
        let hint = if let Some(h) = self.bound_hint(l, r) {
            h
        } else if l_int && r_float {
            let target = known_float(r).unwrap_or("f32");
            format!("convert the integer: `{target}({})`", self.arg_text(lhs))
        } else if r_int && l_float {
            let target = known_float(l).unwrap_or("f32");
            format!("convert the integer: `{target}({})`", self.arg_text(rhs))
        } else {
            match l {
                Dt::Known(e) => format!(
                    "convert one side, as in `{}({})`",
                    e.as_str(),
                    self.arg_text(rhs)
                ),
                _ => "convert one side with a call to its dtype, as in `f32(x)`".to_owned(),
            }
        };
        let span = efe_parser::Span::new(lhs.span.start, rhs.span.end);
        self.error(
            CheckErrorKind::DtypeMismatch,
            span,
            format!(
                "`{}` needs one element type on both sides, but these are `{ls}` and `{rs}`",
                op.as_str()
            ),
            None,
            Some(hint),
        );
    }

    /// When a mismatch `x ≠ y` comes from a size of 1 on one side, the call
    /// that stretches it: `expand(a, B, T, D)`, to the other side's shape, if
    /// that shape is fully known and at least as long.
    fn expand_hint(
        &self,
        a: &Shape,
        b: &Shape,
        x: &Dim,
        y: &Dim,
        sides: Option<(&Expr<'a>, &Expr<'a>)>,
    ) -> Option<String> {
        let (le, re) = sides?;
        let is_one = |d: &Dim| d.poly().and_then(Poly::as_constant) == Some(1);
        let (short, expr, target) = if is_one(x) {
            (a, le, b)
        } else if is_one(y) {
            (b, re, a)
        } else {
            return None;
        };
        let dims = target.dims()?;
        if dims.len() < short.dims()?.len() {
            return None;
        }
        let names = self.namer();
        let dims: Vec<String> = dims.iter().map(|d| dim_text(d, &names)).collect();
        Some(format!(
            "a size of 1 doesn't stretch by itself; stretch it explicitly: `expand({}, {})`",
            self.arg_text(expr),
            dims.join(", ")
        ))
    }

    /// A hint for an element type that couldn't become the function's own
    /// dtype variable `E` (one side `E`, the other an open variable): the
    /// bound `E` would need, as in "add `where E: float`".
    pub(crate) fn bound_hint(&mut self, a: Dt, b: Dt) -> Option<String> {
        for (p, v) in [(a, b), (b, a)] {
            let (Dt::Param(def), Dt::Var(_)) = (self.infer.resolve(p), self.infer.resolve(v))
            else {
                continue;
            };
            let Some(declared) = self.res.defs.get(def.0 as usize) else {
                continue;
            };
            let Some(bound) = self.infer.kind(v).and_then(Kind::bound_name) else {
                continue;
            };
            let name = declared.name;
            return Some(format!(
                "bound it in the signature: `where {name}: {bound}`"
            ));
        }
        None
    }

    /// The source of `e` as a call's argument: without its own parentheses, so
    /// a hint reads `f32(step + 1)`, not `f32((step + 1))`.
    fn arg_text(&self, e: &Expr<'a>) -> &'a str {
        match &e.kind {
            ExprKind::Paren(inner) => self.text(inner.span),
            _ => self.text(e.span),
        }
    }

    fn int_like(&mut self, dt: Dt) -> bool {
        match self.infer.resolve(dt) {
            Dt::Known(e) => is_int(e),
            Dt::Var(_) => matches!(self.infer.kind(dt), Some(Kind::Number | Kind::Int)),
            _ => false,
        }
    }

    fn float_like(&mut self, dt: Dt) -> bool {
        match self.infer.resolve(dt) {
            Dt::Known(e) => is_float(e),
            Dt::Var(_) => self.infer.kind(dt) == Some(Kind::Float),
            _ => false,
        }
    }

    /// The shape of an elementwise `a op b`, or `None` after reporting a
    /// mismatch with the shapes as a label. With the operands' expressions
    /// (`sides`), a mismatch caused by a size of 1 suggests `expand`.
    pub(crate) fn broadcast(
        &mut self,
        op: &str,
        a: &Shape,
        b: &Shape,
        span: Span,
        sides: Option<(&Expr<'a>, &Expr<'a>)>,
    ) -> Option<Shape> {
        if a.is_scalar() {
            return Some(b.clone());
        }
        if b.is_scalar() {
            return Some(a.clone());
        }
        let (ta, tb) = (a.known_tail(), b.known_tail());
        for (x, y) in ta.iter().rev().zip(tb.iter().rev()) {
            if !self.dim_eq(x, y) {
                let names = self.namer();
                let label = format!(
                    "{} {op} {}: {} ≠ {}",
                    shape_text(a, &names),
                    shape_text(b, &names),
                    dim_text(x, &names),
                    dim_text(y, &names)
                );
                let hint = self.expand_hint(a, b, x, y, sides).unwrap_or_else(|| {
                    "a lower-rank tensor must equal the other's last dimensions exactly".to_owned()
                });
                self.error(
                    CheckErrorKind::ShapeMismatch,
                    span,
                    format!("the shapes of `{op}` don't match"),
                    Some(label),
                    Some(hint),
                );
                return None;
            }
        }
        Some(match (a.rest, b.rest) {
            (None, None) => {
                let (long, short) = if a.prefix.len() >= b.prefix.len() {
                    (a, b)
                } else {
                    (b, a)
                };
                let skip = long.prefix.len() - short.prefix.len();
                let mut dims = long.prefix.clone();
                for (d, s) in dims[skip..].iter_mut().zip(&short.prefix) {
                    if *d == Dim::Unknown {
                        *d = s.clone();
                    }
                }
                Shape::known(dims)
            }
            (Some(_), None) => a.clone(),
            (None, Some(_)) => b.clone(),
            (Some(x), Some(y)) if x == y => a.clone(),
            _ => Shape::unknown(),
        })
    }

    fn matmul(
        &mut self,
        lt: &TensorTy,
        rt: &TensorTy,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        for (t, e) in [(lt, lhs), (rt, rhs)] {
            if t.shape.is_scalar() {
                self.error(
                    CheckErrorKind::MatmulMismatch,
                    e.span,
                    "`@` needs tensors, not a scalar".to_owned(),
                    None,
                    Some("use `*` to scale by a scalar".to_owned()),
                );
                return Ty::Error;
            }
            if matches!(self.infer.resolve(t.dtype), Dt::Known(ElemType::Bool)) {
                self.error(
                    CheckErrorKind::WrongOperand,
                    e.span,
                    "`@` doesn't apply to `bool`".to_owned(),
                    None,
                    None,
                );
                return Ty::Error;
            }
            if self.lacks_kind(t.dtype, Kind::Number, "`@`", e.span) {
                return Ty::Error;
            }
        }
        let dtype = match self.infer.unify(lt.dtype, rt.dtype) {
            Ok(dt) => dt,
            Err(_) => {
                self.dtype_error(BinaryOp::MatMul, lt.dtype, rt.dtype, lhs, rhs);
                return Ty::Error;
            }
        };
        let (a, b) = (&lt.shape, &rt.shape);
        let (ta, tb) = (a.known_tail(), b.known_tail());
        let b_rank1 = b.rest.is_none() && tb.len() == 1;
        // The inner sizes: the last of the left, and the second to last of the
        // right (its only one when it has rank 1).
        let k_a = ta.last();
        let k_b = if b_rank1 {
            tb.first()
        } else {
            tb.len().checked_sub(2).and_then(|i| tb.get(i))
        };
        if let (Some(ka), Some(kb)) = (k_a, k_b) {
            if !self.dim_eq(ka, kb) {
                let names = self.namer();
                let label = format!(
                    "{} @ {}: {} ≠ {}",
                    shape_text(a, &names),
                    shape_text(b, &names),
                    dim_text(ka, &names),
                    dim_text(kb, &names)
                );
                // When the right side's last size is the one that fits, the
                // right side is most likely transposed.
                let transposed = tb.len() >= 2 && tb.last().is_some_and(|m| self.dim_eq(ka, m));
                let hint = transposed.then(|| {
                    format!(
                        "did you mean `{} @ {}.T`?",
                        self.text(lhs.span),
                        postfix_text(self.text(rhs.span), rhs)
                    )
                });
                self.error(
                    CheckErrorKind::MatmulMismatch,
                    span,
                    "matmul inner dimensions don't match".to_owned(),
                    Some(label),
                    hint,
                );
                return Ty::Error;
            }
        }
        let shape = match (a.dims(), b.dims()) {
            (Some(ad), Some(bd)) => {
                let (ra, rb) = (ad.len(), bd.len());
                match (ra, rb) {
                    (1, 1) => Shape::known(Vec::new()),
                    (1, _) => {
                        let mut dims = bd[..rb - 2].to_vec();
                        dims.push(bd[rb - 1].clone());
                        Shape::known(dims)
                    }
                    (_, 1) => Shape::known(ad[..ra - 1].to_vec()),
                    _ => {
                        let batch = self.broadcast(
                            "@",
                            &Shape::known(ad[..ra - 2].to_vec()),
                            &Shape::known(bd[..rb - 2].to_vec()),
                            span,
                            None,
                        );
                        let Some(mut batch) = batch else {
                            return Ty::Error;
                        };
                        batch.prefix.push(ad[ra - 2].clone());
                        batch.prefix.push(bd[rb - 1].clone());
                        batch
                    }
                }
            }
            _ => {
                // A rank not fully known: keep what is known at the end.
                let mut suffix = Vec::new();
                if ta.len() >= 2 {
                    suffix.push(ta[ta.len() - 2].clone());
                }
                if tb.len() >= 2 {
                    suffix.push(tb[tb.len() - 1].clone());
                }
                if ta.len() >= 2 && tb.len() >= 2 {
                    Shape {
                        prefix: Vec::new(),
                        rest: Some(crate::ty::Rest::Unknown),
                        suffix,
                    }
                } else {
                    Shape::unknown()
                }
            }
        };
        Ty::tensor(dtype, shape)
    }
}

/// True if the rank is known and not 0.
fn has_rank(shape: &Shape) -> bool {
    shape.rest.is_none() && !shape.prefix.is_empty()
}

/// True if two element types are of one kind: both floats, both integers, or
/// both `bool`.
pub(crate) fn same_kind(a: ElemType, b: ElemType) -> bool {
    (is_float(a) && is_float(b)) || (is_int(a) && is_int(b)) || (a == b)
}

/// The name of a known float type.
fn known_float(dt: Dt) -> Option<&'static str> {
    match dt {
        Dt::Known(e) if is_float(e) => Some(e.as_str()),
        _ => None,
    }
}

/// The source of `e` ready for a `.T` after it: in parentheses unless it
/// already binds tighter than `.`.
fn postfix_text(text: &str, e: &Expr<'_>) -> String {
    match e.kind {
        ExprKind::Name(_)
        | ExprKind::Field { .. }
        | ExprKind::Call { .. }
        | ExprKind::Index { .. }
        | ExprKind::Paren(_) => text.to_owned(),
        _ => format!("({text})"),
    }
}

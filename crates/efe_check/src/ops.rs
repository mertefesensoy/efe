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

use std::borrow::Cow;

use efe_parser::{BinaryOp, ElemType, Expr, ExprKind, Lit, Span, UnaryOp};

use crate::checker::Checker;
use crate::dim::{Dim, Poly};
use crate::error::CheckErrorKind;
use crate::infer::Kind;
use crate::ty::{Dt, Rest, Shape, TensorTy, Ty, dim_text, is_float, is_int, shape_text};

/// A broadcast's operands, for the `expand` hint: each side's source text,
/// and the dimensions that follow the broadcast ones on that side (a matmul's
/// matrix dimensions; none for an elementwise operator).
#[derive(Clone, Copy)]
pub(crate) struct Sides<'s> {
    pub(crate) texts: (&'s str, &'s str),
    pub(crate) tails: (&'s [Dim], &'s [Dim]),
}

impl<'s> Sides<'s> {
    /// The operands of an elementwise operation.
    pub(crate) fn elementwise(a: &'s str, b: &'s str) -> Self {
        Self {
            texts: (a, b),
            tails: (&[], &[]),
        }
    }
}

impl<'a> Checker<'a, '_> {
    /// A size for a mismatch label: its text, and when its constants have
    /// values that decide it, the value too: `4 * D (= 2048)`.
    pub(crate) fn dim_shown(&self, d: &Dim) -> String {
        let text = dim_text(d, &self.namer());
        let Some(p) = d.poly() else {
            return text;
        };
        if p.as_constant().is_some() {
            return text;
        }
        match self.fold(p) {
            Some(n) => format!("{text} (= {n})"),
            None => text,
        }
    }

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
        // The right side may have settled the left one, as in `x + f(x)`.
        let (l, r) = (self.resolve_holes(l), self.resolve_holes(r));
        let (l, r) = if matches!(l, Ty::Hole(_)) || matches!(r, Ty::Hole(_)) {
            match self.open_operand(op, l, r, span, lhs, rhs) {
                Ok(settled) => settled,
                Err(ty) => return ty,
            }
        } else {
            (l, r)
        };
        let (lt, rt) = match (l, r) {
            (Ty::Error, _) | (_, Ty::Error) => return Ty::Error,
            (Ty::Tensor(a), Ty::Tensor(b)) => (a, b),
            // A known side that is no `bool` is wrong whatever the other is.
            (Ty::Unknown | Ty::Never, Ty::Tensor(t))
                if matches!(op, BinaryOp::And | BinaryOp::Or) =>
            {
                if self.not_bool(op, &t, rhs) {
                    return Ty::Error;
                }
                return Ty::Unknown;
            }
            (Ty::Tensor(t), Ty::Unknown | Ty::Never)
                if matches!(op, BinaryOp::And | BinaryOp::Or) =>
            {
                if self.not_bool(op, &t, lhs) {
                    return Ty::Error;
                }
                return Ty::Unknown;
            }
            (Ty::Unknown | Ty::Never, Ty::Tensor(_) | Ty::Unknown | Ty::Never)
            | (Ty::Tensor(_), Ty::Unknown | Ty::Never) => return Ty::Unknown,
            (a, b) if matches!(a, Ty::Param(_)) || matches!(b, Ty::Param(_)) => {
                return self.compare_params(op, &a, &b, lhs, rhs);
            }
            // Lists compare by elements (decision 183) and join only with
            // `concat` (decision 184).
            // Maps compare by pairs (decision 202) and don't join.
            (a, b) if matches!(a, Ty::Map { .. }) || matches!(b, Ty::Map { .. }) => {
                if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                    let sym = op.as_str();
                    self.error(
                        CheckErrorKind::WrongOperand,
                        span,
                        format!(
                            "`{sym}` doesn't apply to maps: they compare with `==` and `!=` only"
                        ),
                        None,
                        None,
                    );
                    return Ty::Error;
                }
                return self.compare_records(op, &a, &b, lhs, rhs);
            }
            (a, b) if matches!(a, Ty::List { .. }) || matches!(b, Ty::List { .. }) => {
                if op == BinaryOp::Add {
                    self.error(
                        CheckErrorKind::WrongOperand,
                        span,
                        "`+` doesn't join lists: it is arithmetic".to_owned(),
                        None,
                        Some(format!(
                            "join them with `concat({}, {})`",
                            self.text(lhs.span),
                            self.text(rhs.span)
                        )),
                    );
                    return Ty::Error;
                }
                return self.compare_records(op, &a, &b, lhs, rhs);
            }
            (a, b)
                if matches!(a, Ty::Enum { .. } | Ty::Struct { .. })
                    || matches!(b, Ty::Enum { .. } | Ty::Struct { .. }) =>
            {
                return self.compare_records(op, &a, &b, lhs, rhs);
            }
            (a, b) if matches!(a, Ty::Layer { .. }) || matches!(b, Ty::Layer { .. }) => {
                let ty = self.layer_arithmetic(op, &a, &b, span, lhs, rhs);
                if let Ty::Layer { def, .. } = ty {
                    self.layers_made.push((span, def));
                }
                return ty;
            }
            (a, b) if matches!(a, Ty::Str) || matches!(b, Ty::Str) => {
                return self.text_op(op, &a, &b, lhs, rhs);
            }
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
            BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::Shl
            | BinaryOp::Shr => self.bitwise(op, &lt, &rt, span, lhs, rhs),
        }
    }

    /// An operator with a side whose type is still open. `==` and `!=` settle it
    /// from the other side (decision 171), and give both types back. Any other
    /// operator passes no context, so it is an error (decision 347).
    #[inline(never)]
    fn open_operand(
        &mut self,
        op: BinaryOp,
        l: Ty,
        r: Ty,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Result<(Ty, Ty), Ty> {
        match (&l, &r) {
            (Ty::Error, _) | (_, Ty::Error) => return Err(Ty::Error),
            // One side never gives a value, so the operator never runs.
            (Ty::Never, _) | (_, Ty::Never) => return Err(Ty::Unknown),
            _ => {}
        }
        let both = matches!((&l, &r), (Ty::Hole(_), Ty::Hole(_)));
        if matches!(op, BinaryOp::Eq | BinaryOp::Ne) && !both && self.fits(&l, &r) {
            return Ok((self.resolve_holes(l), self.resolve_holes(r)));
        }
        let (open, of, other) = if matches!(l, Ty::Hole(_)) {
            (&l, lhs, &r)
        } else {
            (&r, rhs, &l)
        };
        let what = format!("`{}`", op.as_str());
        self.unsettled(open, &what, of.span, span, Some(other));
        Err(Ty::Error)
    }

    /// `& | ^ << >>` (decisions 107 and 117; decision 120, D3): integers
    /// only, elementwise, shapes broadcasting as for `+`. `& | ^` need one
    /// element type on both sides, as arithmetic does. A shift's count may
    /// be any integer type, and the result has the left side's type; a
    /// count known here is checked against that type's width once
    /// inference is done (`shift_counts`).
    #[inline(never)]
    fn bitwise(
        &mut self,
        op: BinaryOp,
        lt: &TensorTy,
        rt: &TensorTy,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        for (t, e) in [(lt, lhs), (rt, rhs)] {
            if !self.integer_operand(op, t.dtype, e, lhs, rhs) {
                return Ty::Error;
            }
        }
        let shift = matches!(op, BinaryOp::Shl | BinaryOp::Shr);
        let dtype = if shift {
            lt.dtype
        } else {
            match self.combine(op, lt, rt, lhs, rhs) {
                Some(dt) => dt,
                None => return Ty::Error,
            }
        };
        let (left, right) = (self.arg_text(lhs), self.arg_text(rhs));
        let sides = Sides::elementwise(&left, &right);
        let Some(shape) = self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some(sides))
        else {
            return Ty::Error;
        };
        let count = rt.value.as_ref().and_then(|p| self.fold(p));
        if shift {
            if let Some(n) = count.map(i128::from).or_else(|| literal_count(rhs)) {
                self.shifts.push((lhs.span, rhs.span, n));
            }
        }
        // A value computed from known integers keeps its value, as `T - 1`
        // does, but only where it is the value the program computes: `<<`
        // depends on the width, which an untyped left side doesn't have yet
        // (it may become an `i4`), except in an untyped constant, which runs
        // as an `i64`.
        let left = lt.value.as_ref().and_then(|p| self.fold(p));
        let width = match self.infer.resolve(lt.dtype) {
            Dt::Known(ElemType::Num(d)) => {
                crate::bits::width(d).map(|w| (w, crate::bits::is_signed(d)))
            }
            Dt::Var(_) if self.untyped_init => Some((64, true)),
            _ => None,
        };
        let value = match (left, count) {
            (Some(a), Some(b)) if shape.is_scalar() => {
                fold_bits(op, a, b, width).map(Poly::constant)
            }
            _ => None,
        };
        Ty::from_tensor(TensorTy {
            dtype,
            shape,
            value,
        })
    }

    /// Reports an operand of a bit operator that isn't an integer, with a
    /// hint for the likely intent (`&&` for `&` on `bool`, `**` for `^` on
    /// floats); true if it is one, or may be. An untyped number becomes an
    /// integer here.
    fn integer_operand(
        &mut self,
        op: BinaryOp,
        dt: Dt,
        e: &Expr<'a>,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> bool {
        let sym = op.as_str();
        let dt = self.infer.resolve(dt);
        let hint = match dt {
            Dt::Known(ElemType::Bool) => match op {
                BinaryOp::BitAnd => Some("for logic on `bool`, use `&&`".to_owned()),
                BinaryOp::BitOr => Some("for logic on `bool`, use `||`".to_owned()),
                BinaryOp::BitXor => Some("for exclusive or on `bool`, use `!=`".to_owned()),
                _ => None,
            },
            _ if self.float_like(dt) => (op == BinaryOp::BitXor)
                .then(|| crate::bits::caret_hint(&self.arg_text(lhs), &self.arg_text(rhs))),
            Dt::Param(_) => {
                return !self.lacks_kind(dt, Kind::Int, &format!("`{sym}`"), e.span);
            }
            Dt::Var(_) => {
                // An untyped number (`1 << n`) is an integer here.
                let int = self.infer.fresh(Kind::Int);
                return self.infer.unify(dt, int).is_ok();
            }
            _ => return true,
        };
        let shown = self.show_dt(dt);
        self.error(
            CheckErrorKind::WrongOperand,
            e.span,
            format!("`{sym}` works on integers, not `{shown}`"),
            None,
            hint,
        );
        false
    }

    /// An operator with a `str` on at least one side (decisions 105–106,
    /// 113): `+` joins two strings into a `str`; `== != < <= > >=` compare
    /// them, byte by byte, into a scalar `bool`. A side whose type isn't
    /// known statically is taken to be a `str` (the interpreter checks it).
    /// Nothing else applies, and a `str` never meets a number: text is not
    /// converted implicitly.
    #[inline(never)]
    fn text_op(&mut self, op: BinaryOp, l: &Ty, r: &Ty, lhs: &Expr<'a>, rhs: &Expr<'a>) -> Ty {
        let fits = |t: &Ty| matches!(t, Ty::Str | Ty::Unknown | Ty::Never);
        let joins = op == BinaryOp::Add;
        let compares = matches!(
            op,
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge
        );
        if op == BinaryOp::Pipe {
            // As for tensors: a pipe is typed as the call it stands for.
            return Ty::Unknown;
        }
        if !joins && !compares {
            let at = if matches!(l, Ty::Str) {
                lhs.span
            } else {
                rhs.span
            };
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`{}` doesn't apply to `str`", op.as_str()),
                None,
                None,
            );
            return Ty::Error;
        }
        if fits(l) && fits(r) {
            return if joins {
                Ty::Str
            } else {
                Ty::scalar(Dt::Known(ElemType::Bool))
            };
        }
        let (other, at) = if fits(l) {
            (r, rhs.span)
        } else {
            (l, lhs.span)
        };
        let shown = self.show(other);
        let message = if joins {
            format!("`+` joins two `str` values, not `str` and `{shown}`")
        } else {
            format!(
                "`{}` compares two `str` values, not `str` and `{shown}`",
                op.as_str()
            )
        };
        self.error(CheckErrorKind::WrongOperand, at, message, None, None);
        Ty::Error
    }

    /// Arithmetic with a layer, member by member: `+` and `-` between two
    /// layers of one type, `*` by a float scalar on either side, `/` by one on
    /// the right. The result is a new layer of that type (a gradient is one:
    /// `model - lr * g`). Nothing else applies to a layer.
    #[inline(never)]
    fn layer_arithmetic(
        &mut self,
        op: BinaryOp,
        l: &Ty,
        r: &Ty,
        span: Span,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        let def_of = |t: &Ty| match t {
            Ty::Layer { def, .. } => Some(*def),
            _ => None,
        };
        let gradual = |t: &Ty| matches!(t, Ty::Unknown | Ty::Never);
        let (ld, rd) = (def_of(l), def_of(r));
        let sym = op.as_str();
        let layer = |def| Ty::Layer { def, own: false };
        match (op, ld, rd) {
            (BinaryOp::Add | BinaryOp::Sub, Some(a), Some(b)) if a == b => layer(a),
            (BinaryOp::Add | BinaryOp::Sub, Some(_), Some(_)) => {
                let (x, y) = (self.show(l), self.show(r));
                self.error(
                    CheckErrorKind::WrongOperand,
                    span,
                    format!("`{sym}` needs two layers of one type, but these are `{x}` and `{y}`"),
                    None,
                    None,
                );
                Ty::Error
            }
            (BinaryOp::Add | BinaryOp::Sub, Some(a), None) if gradual(r) => layer(a),
            (BinaryOp::Add | BinaryOp::Sub, None, Some(a)) if gradual(l) => layer(a),
            (BinaryOp::Add | BinaryOp::Sub, Some(_), None)
            | (BinaryOp::Add | BinaryOp::Sub, None, Some(_)) => {
                let (other, at, kind) = if ld.is_some() {
                    (r, rhs.span, l)
                } else {
                    (l, lhs.span, r)
                };
                let (o, k) = (self.show(other), self.show(kind));
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("`{sym}` takes a layer only with another `{k}`, not `{o}`"),
                    None,
                    Some("to scale a layer, multiply it: `lr * g`".to_owned()),
                );
                Ty::Error
            }
            (BinaryOp::Mul, Some(_), Some(_)) => {
                self.error(
                    CheckErrorKind::NeedsScalar,
                    span,
                    "`*` needs a scalar on one side".to_owned(),
                    None,
                    Some("a layer scales by a float, as in `lr * g`".to_owned()),
                );
                Ty::Error
            }
            (BinaryOp::Mul, Some(a), None) => {
                if self.layer_factor(r, rhs.span) {
                    layer(a)
                } else {
                    Ty::Error
                }
            }
            (BinaryOp::Mul, None, Some(a)) => {
                if self.layer_factor(l, lhs.span) {
                    layer(a)
                } else {
                    Ty::Error
                }
            }
            (BinaryOp::Div, Some(a), None) => {
                if self.layer_factor(r, rhs.span) {
                    layer(a)
                } else {
                    Ty::Error
                }
            }
            _ => {
                let at = if ld.is_some() { lhs.span } else { rhs.span };
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("`{sym}` doesn't apply to a layer"),
                    None,
                    Some(
                        "a layer takes `+` and `-` with one of its type, and `*` and `/` by a float"
                            .to_owned(),
                    ),
                );
                Ty::Error
            }
        }
    }

    /// Checks what scales a layer: a float scalar. A literal adapts, and so
    /// does a typed scalar to each member's float type. False after an error.
    fn layer_factor(&mut self, t: &Ty, at: Span) -> bool {
        let tt = match t {
            Ty::Unknown | Ty::Never => return true,
            Ty::Error => return false,
            Ty::Tensor(tt) if tt.shape.dims().is_none_or(<[Dim]>::is_empty) => tt,
            other => {
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("a layer scales by a float scalar, not `{shown}`"),
                    None,
                    None,
                );
                return false;
            }
        };
        let fits = match self.infer.resolve(tt.dtype) {
            Dt::Known(e) => is_float(e),
            Dt::Var(_) => {
                let float = self.infer.fresh(Kind::Float);
                self.infer.unify(float, tt.dtype).is_ok()
            }
            Dt::Param(_) => return !self.lacks_kind(tt.dtype, Kind::Float, "scaling a layer", at),
            Dt::Unknown | Dt::Weak(_) => true,
        };
        if !fits {
            let shown = self.show_dt(tt.dtype);
            self.error(
                CheckErrorKind::DtypeMismatch,
                at,
                format!("a layer scales by a float, not `{shown}`"),
                None,
                Some(format!("convert it: `f32({})`", self.text(at))),
            );
        }
        fits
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
        let (left, right) = (self.arg_text(lhs), self.arg_text(rhs));
        let sides = Sides::elementwise(&left, &right);
        let Some(shape) = self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some(sides))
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
        let (left, right) = (self.arg_text(lhs), self.arg_text(rhs));
        let sides = Sides::elementwise(&left, &right);
        match self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some(sides)) {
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
            if self.not_bool(op, t, e) {
                return Ty::Error;
            }
        }
        // The left side decides (decision 74): a scalar short-circuits, so the
        // right side must be a scalar too, and the result's type never depends
        // on the left side's value. A right side of unknown rank is checked
        // when the program runs.
        if lt.shape.is_scalar() && rt.shape.rest.is_none() && !rt.shape.prefix.is_empty() {
            self.scalar_then_tensor(op, &rt.shape, lhs, rhs);
            return Ty::Error;
        }
        // So beside a scalar the whole is one, whatever rank the right side
        // leaves open: any other stops the program.
        if lt.shape.is_scalar() {
            return Ty::scalar(Dt::Known(ElemType::Bool));
        }
        let (left, right) = (self.arg_text(lhs), self.arg_text(rhs));
        let sides = Sides::elementwise(&left, &right);
        // A left side that may be a scalar may short-circuit, and then the
        // right side's sizes say nothing about the whole.
        let maybe_scalar =
            lt.shape.rest.is_some() && lt.shape.prefix.is_empty() && lt.shape.suffix.is_empty();
        match self.broadcast(op.as_str(), &lt.shape, &rt.shape, span, Some(sides)) {
            Some(_) if maybe_scalar => Ty::tensor(Dt::Known(ElemType::Bool), Shape::unknown()),
            Some(shape) => Ty::tensor(Dt::Known(ElemType::Bool), shape),
            None => Ty::Error,
        }
    }

    /// Reports an operand of `&&` or `||` whose element type can't be `bool`;
    /// true if it did.
    fn not_bool(&mut self, op: BinaryOp, t: &TensorTy, e: &Expr<'a>) -> bool {
        let dt = self.infer.resolve(t.dtype);
        let not_bool = match dt {
            Dt::Known(e) => e != ElemType::Bool,
            Dt::Var(_) => matches!(
                self.infer.kind(dt),
                Some(Kind::Number | Kind::Int | Kind::Float)
            ),
            // No bound makes `E` a `bool`.
            Dt::Param(_) => true,
            Dt::Unknown | Dt::Weak(_) => false,
        };
        if not_bool {
            let shown = self.show_dt(dt);
            let hint = self.fill_hint(e.span, Dt::Known(ElemType::Bool));
            self.error(
                CheckErrorKind::WrongOperand,
                e.span,
                format!("`{}` needs `bool` operands, not `{shown}`", op.as_str()),
                None,
                hint,
            );
        }
        not_bool
    }

    /// `c && m` with a scalar `c` and a tensor `m`: the scalar short-circuits,
    /// so the tensor can't be its right side. The hint swaps the sides (the
    /// tensor on the left is elementwise), or stretches the scalar when every
    /// size is known.
    #[inline(never)]
    fn scalar_then_tensor(&mut self, op: BinaryOp, right: &Shape, lhs: &Expr<'a>, rhs: &Expr<'a>) {
        let (l, r) = (self.text(lhs.span), self.text(rhs.span));
        let o = op.as_str();
        let mut hint = format!("put the tensor on the left: `{r} {o} {l}`");
        let dims = right.dims().unwrap_or(&[]);
        if dims.iter().all(|d| *d != Dim::Unknown) {
            let names = self.namer();
            let sizes: Vec<String> = dims.iter().map(|d| dim_text(d, &names)).collect();
            hint.push_str(&format!(
                ", or expand the scalar: `expand({}, {}) {o} {r}`",
                self.arg_text(lhs),
                sizes.join(", ")
            ));
        }
        let shown = shape_text(right, &self.namer());
        self.error(
            CheckErrorKind::WrongOperand,
            rhs.span,
            format!(
                "`{o}` with a scalar on the left short-circuits, so its right side must be a scalar `bool` too, but this is a `bool` tensor of shape {shown}"
            ),
            None,
            Some(hint),
        );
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
            Ok(dt) => Some(certain_dt(&lt.shape, l, &rt.shape, r, dt)),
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
        let fill = match self.fill_hint(lhs.span, r) {
            Some(h) => Some(h),
            None => self.fill_hint(rhs.span, l),
        };
        let hint = if let Some(h) = self.bound_hint(l, r) {
            h
        } else if let Some(h) = fill {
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
    /// that stretches it: `expand(a, B, T, D)`, to the other side's shape (and
    /// the stretched side's own trailing dimensions, for a matmul), if every
    /// size in it is known and it is at least as long.
    fn expand_hint(
        &self,
        a: &Shape,
        b: &Shape,
        x: &Dim,
        y: &Dim,
        sides: Option<Sides<'_>>,
    ) -> Option<String> {
        let sides = sides?;
        let is_one = |d: &Dim| d.poly().and_then(Poly::as_constant) == Some(1);
        let (short, text, target, tail) = if is_one(x) {
            (a, sides.texts.0, b, sides.tails.0)
        } else if is_one(y) {
            (b, sides.texts.1, a, sides.tails.1)
        } else {
            return None;
        };
        let dims = target.dims()?;
        if dims.len() < short.dims()?.len() {
            return None;
        }
        // `_` is not a value: suggest the call only with every size known.
        if dims.iter().chain(tail).any(|d| *d == Dim::Unknown) {
            return None;
        }
        let names = self.namer();
        let dims: Vec<String> = dims
            .iter()
            .chain(tail)
            .map(|d| dim_text(d, &names))
            .collect();
        Some(format!(
            "a size of 1 doesn't stretch by itself; stretch it explicitly: `expand({text}, {})`",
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
    fn arg_text(&self, e: &Expr<'a>) -> Cow<'a, str> {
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

    pub(crate) fn float_like(&mut self, dt: Dt) -> bool {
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
        sides: Option<Sides<'_>>,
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
                    self.dim_shown(x),
                    self.dim_shown(y)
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
            _ => open_broadcast(a, b),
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
        let (l, r) = (self.infer.resolve(lt.dtype), self.infer.resolve(rt.dtype));
        let dtype = match self.infer.unify(l, r) {
            Ok(dt) => certain_dt(&lt.shape, l, &rt.shape, r, dt),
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
                    self.dim_shown(ka),
                    self.dim_shown(kb)
                );
                // When the right side's last size is the one that fits, the
                // right side is most likely transposed.
                let transposed = tb.len() >= 2 && tb.last().is_some_and(|m| self.dim_eq(ka, m));
                let hint = transposed.then(|| {
                    format!(
                        "did you mean `{} @ {}.T`?",
                        self.text(lhs.span),
                        postfix_text(&self.text(rhs.span), rhs)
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
                        // The batch dimensions broadcast; each side keeps its
                        // own matrix dimensions, which an `expand` must too.
                        let (left, right) = (self.arg_text(lhs), self.arg_text(rhs));
                        let sides = Sides {
                            texts: (&left, &right),
                            tails: (&ad[ra - 2..], &bd[rb - 2..]),
                        };
                        let batch = self.broadcast(
                            "@",
                            &Shape::known(ad[..ra - 2].to_vec()),
                            &Shape::known(bd[..rb - 2].to_vec()),
                            span,
                            Some(sides),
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
                        rest: Some(Rest::Unknown),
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

/// The element type of an operator's result, where `joined` is what its
/// sides' types `l` and `r` join to. Beside an unknown one, the other is
/// certain only if the program would stop otherwise: two tensors, or two
/// scalars, must have one type, and a scalar adapts to a tensor. So a known
/// type holds if its side is surely a tensor or the unknown side a scalar, and
/// a literal's, which adapts, never does.
pub(crate) fn certain_dt(a: &Shape, l: Dt, b: &Shape, r: Dt, joined: Dt) -> Dt {
    let tensor = |s: &Shape| !s.prefix.is_empty() || !s.suffix.is_empty();
    let holds = |known: &Shape, dt: Dt, unknown: &Shape| {
        !matches!(dt, Dt::Var(_)) && (tensor(known) || unknown.is_scalar())
    };
    match (l, r) {
        (Dt::Unknown, Dt::Unknown) => Dt::Unknown,
        (Dt::Unknown, dt) if !holds(b, dt, a) => Dt::Unknown,
        (dt, Dt::Unknown) if !holds(a, dt, b) => Dt::Unknown,
        _ => joined,
    }
}

/// The shape of a broadcast of `a` and `b`, one of them at least of an open
/// rank. The last sizes agree, so every one known on either side holds. The
/// rest of a side holds only if that side is certain to be the longer one:
/// `[3, ..]` with `[2, 3]` may be `[3]` with `[2, 3]`, which is `[2, 3]`.
fn open_broadcast(a: &Shape, b: &Shape) -> Shape {
    let least = |s: &Shape| s.prefix.len() + s.suffix.len();
    // A side of the same open part as the other differs by its known sizes.
    let same = a.rest == b.rest && a.rest != Some(Rest::Unknown);
    let long = if (same || b.rest.is_none()) && least(a) >= least(b) {
        Some((a, b))
    } else if (same || a.rest.is_none()) && least(b) >= least(a) {
        Some((b, a))
    } else {
        None
    };
    if let Some((long, short)) = long {
        let mut out = long.clone();
        for (d, s) in out
            .suffix
            .iter_mut()
            .rev()
            .zip(short.known_tail().iter().rev())
        {
            if *d == Dim::Unknown {
                *d = s.clone();
            }
        }
        return out;
    }
    let (ta, tb) = (a.known_tail(), b.known_tail());
    let (long, short) = if ta.len() >= tb.len() {
        (ta, tb)
    } else {
        (tb, ta)
    };
    let mut suffix = long.to_vec();
    for (d, s) in suffix.iter_mut().rev().zip(short.iter().rev()) {
        if *d == Dim::Unknown {
            *d = s.clone();
        }
    }
    Shape {
        prefix: Vec::new(),
        rest: Some(Rest::Unknown),
        suffix,
    }
}

/// The value of an integer literal, with any parentheses and minus signs around it, if an
/// integer type holds it. Values known while checking are `i64`s, so this is how a shift
/// count from 2^63 on is known.
fn literal_count(e: &Expr<'_>) -> Option<i128> {
    let mut e = e;
    let mut negative = false;
    loop {
        match &e.kind {
            ExprKind::Paren(inner) => e = inner,
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => {
                negative = !negative;
                e = operand;
            }
            ExprKind::Lit(Lit::Int { digits, .. }) => {
                let v = i128::try_from(efe_lexer::int_value(digits)?).ok()?;
                let v = if negative { -v } else { v };
                return (i128::from(i64::MIN)..=i128::from(u64::MAX))
                    .contains(&v)
                    .then_some(v);
            }
            _ => return None,
        }
    }
}

/// True if the rank is known and not 0.
/// `a op b` on two known integers, as the program computes it. `& | ^` and
/// `>>` give the same value in every type that holds `a` and `b`; `<<`
/// keeps the low bits of its type's `width` (bits, signed), so it folds
/// only when that width is known (decision 117: bits pushed out are
/// discarded).
fn fold_bits(op: BinaryOp, a: i64, b: i64, width: Option<(u32, bool)>) -> Option<i64> {
    match op {
        BinaryOp::BitAnd => Some(a & b),
        BinaryOp::BitOr => Some(a | b),
        BinaryOp::BitXor => Some(a ^ b),
        BinaryOp::Shr => u32::try_from(b).ok().filter(|&n| n < 64).map(|n| a >> n),
        BinaryOp::Shl => {
            let (bits, signed) = width?;
            let n = u32::try_from(b).ok().filter(|&n| n < bits)?;
            let raw = (i128::from(a) << n) & ((1_i128 << bits) - 1);
            let v = if signed && raw >> (bits - 1) & 1 == 1 {
                raw - (1_i128 << bits)
            } else {
                raw
            };
            i64::try_from(v).ok()
        }
        _ => None,
    }
}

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

//! The rules of `to_bits`, `wrapping_add`, `wrapping_sub` and
//! `wrapping_mul` (decisions 285 to 287).
//!
//! They aren't signatures in the prelude because the first one's result type
//! depends on its argument's, and because none of them gives a number without
//! a type a default: the width decides the answer. `200 + 100` is 44 as a
//! `u8` and 300 as an `i64`. So a call whose numbers all lack a type is an
//! error here, before anything around it could give them one, and the
//! interpreter reports the same in untyped code.
//!
//! `<type>_from_bits` needs no rule: its name fixes both types, so it is an
//! ordinary signature.

use efe_parser::{ElemType, Ident, Span};

use crate::bits::{UNTYPED_BITS, bits_type, no_bits, untyped_wrapping};
use crate::checker::Checker;
use crate::error::CheckErrorKind;
use crate::infer::Kind;
use crate::ops::{Sides, certain_dt, same_kind};
use crate::ty::{Dt, TensorTy, Ty};

type Named<'a> = [(Ident<'a>, Ty, Span)];

impl<'a> Checker<'a, '_> {
    /// True if nothing has fixed the element type of a number: a literal, or
    /// what is computed from literals alone. False for a tensor literal that
    /// also has an item of unknown type, whose type is unknown.
    fn untyped_number(&mut self, dt: Dt) -> bool {
        matches!(self.infer.resolve(dt), Dt::Var(_)) && !self.infer.is_loose(dt)
    }

    /// `to_bits(x)`: `x`'s shape, with the unsigned integer type of its
    /// element type's width. Unknown where the element type is a variable or
    /// unknown.
    #[inline(never)]
    pub(crate) fn bits_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &Named<'a>,
        span: Span,
    ) -> Ty {
        let takes = "one number or tensor";
        if !self.rule_args(
            "to_bits",
            positional,
            named,
            1..=1,
            &[],
            takes,
            "to_bits(x)",
            span,
        ) {
            return Ty::Error;
        }
        let at = positional[0].1;
        let arg = (self.resolve_holes(positional[0].0.clone()), at);
        let t = match self.tensor_arg("to_bits", &arg) {
            Ok(t) => t,
            Err(ty) => return ty,
        };
        let dt = self.infer.resolve(t.dtype);
        let dtype = match dt {
            Dt::Known(e) => {
                let bits = match e {
                    ElemType::Num(d) => bits_type(d),
                    ElemType::Bool => None,
                };
                let Some(u) = bits else {
                    let hint = match e {
                        ElemType::Bool => "convert it first, as in `u8(x)`",
                        ElemType::Num(_) => "convert it first, as in `i8(x)`",
                    };
                    self.error(
                        CheckErrorKind::WrongOperand,
                        at,
                        no_bits(e.as_str()),
                        None,
                        Some(hint.to_owned()),
                    );
                    return Ty::Error;
                };
                Dt::Known(ElemType::Num(u))
            }
            Dt::Param(_) if self.lacks_kind(dt, Kind::Number, "`to_bits`", at) => {
                return Ty::Error;
            }
            Dt::Var(_) if self.untyped_number(dt) => {
                let typed = if self.float_like(dt) {
                    "1.5_f32"
                } else {
                    "5_i64"
                };
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    UNTYPED_BITS.to_owned(),
                    None,
                    Some(format!("write the type, as in `{typed}`")),
                );
                return Ty::Error;
            }
            _ => Dt::Unknown,
        };
        Ty::tensor(dtype, t.shape)
    }

    /// `wrapping_add(a, b)` and its like: integers of one type, broadcast as
    /// for `+`. A number without a type takes the other side's.
    #[inline(never)]
    pub(crate) fn wrapping_rule(
        &mut self,
        name: &str,
        positional: &[(Ty, Span)],
        named: &Named<'a>,
        span: Span,
    ) -> Ty {
        let example = format!("{name}(x, y)");
        if !self.rule_args(
            name,
            positional,
            named,
            2..=2,
            &[],
            "two integers or integer tensors",
            &example,
            span,
        ) {
            return Ty::Error;
        }
        let mut sides: Vec<Result<TensorTy, Ty>> = Vec::with_capacity(2);
        for (ty, at) in positional {
            let arg = (self.resolve_holes(ty.clone()), *at);
            let side = self.tensor_arg(name, &arg);
            if let Ok(t) = &side {
                if !self.wraps(name, t.dtype, *at) {
                    return Ty::Error;
                }
            }
            sides.push(side);
        }
        let (a, b) = match (&sides[0], &sides[1]) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(Ty::Error), _) | (_, Err(Ty::Error)) => return Ty::Error,
            _ => return Ty::Unknown,
        };
        let (l, r) = (self.infer.resolve(a.dtype), self.infer.resolve(b.dtype));
        let dtype = if matches!((l, r), (Dt::Var(_), Dt::Var(_))) {
            if self.untyped_number(l) && self.untyped_number(r) {
                self.error(
                    CheckErrorKind::WrongOperand,
                    span,
                    untyped_wrapping(name),
                    None,
                    Some("write the type of one, as in `5_u64`".to_owned()),
                );
                return Ty::Error;
            }
            Dt::Unknown
        } else {
            // A typed scalar with a tensor adapts within its kind, as for `+`.
            let adapted = match (a.shape.is_scalar(), b.shape.is_scalar(), l, r) {
                (true, false, Dt::Known(x), Dt::Known(y)) if same_kind(x, y) => Some(r),
                (false, true, Dt::Known(x), Dt::Known(y)) if same_kind(x, y) => Some(l),
                _ => None,
            };
            match adapted.map_or_else(|| self.infer.unify(l, r).ok(), Some) {
                Some(dt) => certain_dt(&a.shape, l, &b.shape, r, dt),
                None => {
                    let (x, y) = (self.show_dt(l), self.show_dt(r));
                    self.error(
                        CheckErrorKind::DtypeMismatch,
                        span,
                        format!(
                            "`{name}` needs one element type for both, but these are `{x}` and `{y}`"
                        ),
                        None,
                        Some("convert one with a call to its dtype, as in `u64(x)`".to_owned()),
                    );
                    return Ty::Error;
                }
            }
        };
        let (left, right) = (self.text(positional[0].1), self.text(positional[1].1));
        let texts = Sides::elementwise(&left, &right);
        match self.broadcast(name, &a.shape, &b.shape, span, Some(texts)) {
            Some(shape) => Ty::tensor(dtype, shape),
            None => Ty::Error,
        }
    }

    /// True if `dt` is an integer type, or may be; reports it otherwise. A
    /// number without a type becomes an integer here.
    fn wraps(&mut self, name: &str, dt: Dt, at: Span) -> bool {
        let dt = self.infer.resolve(dt);
        let bad = match dt {
            Dt::Known(ElemType::Bool) => true,
            Dt::Param(_) => {
                return !self.lacks_kind(dt, Kind::Int, &format!("`{name}`"), at);
            }
            _ => self.float_like(dt),
        };
        if bad {
            let shown = self.show_dt(dt);
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`{name}` works on integers, not `{shown}`"),
                None,
                None,
            );
            return false;
        }
        if matches!(dt, Dt::Var(_)) {
            let int = self.infer.fresh(Kind::Int);
            return self.infer.unify(dt, int).is_ok();
        }
        true
    }
}

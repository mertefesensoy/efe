//! A constant's value while compiling (decision 137): the value an untyped
//! constant or an adaptive local will have when the program runs, so a typed
//! use that can't hold it is reported while compiling, as `x + 300` with a
//! `u8` `x` is.
//!
//! The evaluation mirrors the interpreter's weak arithmetic exactly, or gives
//! up: an integer is exact in `i128` and must end in `i64`'s or `u64`'s range,
//! stored as an `i64` when it fits one and as a `u64` otherwise, which decides
//! what `!` and `<<` do to it; a float is an `f64`. Anything the run would
//! report (an overflow, a division by zero, a negative power, a shift count
//! out of range), a call, or a name without a known value gives up, and the
//! run checks the value instead, where it happens.

use efe_parser::{BinaryOp as B, Expr, ExprKind as E, Lit, UnaryOp as U};

/// A constant's value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ConstVal {
    /// A weak integer, within `i64::MIN..=u64::MAX`.
    Int(i128),
    /// A weak float.
    Float(f64),
}

/// The value of `e`, if the evaluation is certain; `name` gives the value of
/// a name (another constant), if it has one. Operands are evaluated left
/// first, with a work list rather than recursion, as an operator chain may
/// be 1,024 deep (decision 159).
pub(crate) fn eval(e: &Expr<'_>, name: &dyn Fn(&Expr<'_>) -> Option<ConstVal>) -> Option<ConstVal> {
    // A node is met twice: first to push its operands (`false`), then, once
    // their values are on `values`, to apply its operator (`true`).
    let mut tasks: Vec<(&Expr<'_>, bool)> = vec![(e, false)];
    let mut values: Vec<ConstVal> = Vec::new();
    while let Some((node, apply)) = tasks.pop() {
        if apply {
            let v = match &node.kind {
                E::Unary { op, .. } => unary(*op, values.pop()?)?,
                E::Binary { op, .. } => {
                    let b = values.pop()?;
                    let a = values.pop()?;
                    binary(*op, a, b)?
                }
                _ => return None,
            };
            values.push(v);
            continue;
        }
        match &node.kind {
            E::Lit(Lit::Int {
                digits,
                suffix: None,
            }) => values.push(int(i128::try_from(efe_lexer::int_value(digits)?).ok()?)?),
            E::Lit(Lit::Float {
                digits,
                suffix: None,
            }) => values.push(ConstVal::Float(digits.replace('_', "").parse().ok()?)),
            E::Paren(inner) => tasks.push((inner, false)),
            E::Name(_) | E::Field { .. } => values.push(name(node)?),
            E::Unary { operand, .. } => {
                tasks.push((node, true));
                tasks.push((operand, false));
            }
            E::Binary { lhs, rhs, .. } => {
                tasks.push((node, true));
                tasks.push((rhs, false));
                tasks.push((lhs, false));
            }
            _ => return None,
        }
    }
    values.pop()
}

/// A prefix operator on a known value.
fn unary(op: U, v: ConstVal) -> Option<ConstVal> {
    match (op, v) {
        (U::Neg, ConstVal::Int(x)) => int(x.checked_neg()?),
        (U::Neg, ConstVal::Float(x)) => Some(ConstVal::Float(-x)),
        (U::Not, ConstVal::Int(x)) => {
            let (bits, signed) = storage(x);
            int(if signed {
                !x
            } else {
                x ^ ((1_i128 << bits) - 1)
            })
        }
        _ => None,
    }
}

/// A binary operator on two known values.
fn binary(op: B, a: ConstVal, b: ConstVal) -> Option<ConstVal> {
    match (a, b) {
        (ConstVal::Int(x), ConstVal::Int(y)) => int_op(op, x, y),
        (ConstVal::Int(_), ConstVal::Float(_)) | (ConstVal::Float(_), ConstVal::Int(_)) => {
            float_op(op, as_f64(a), as_f64(b))
        }
        (ConstVal::Float(x), ConstVal::Float(y)) => float_op(op, x, y),
    }
}

/// `x` as a weak integer, if it is one: within `i64`'s or `u64`'s range.
fn int(x: i128) -> Option<ConstVal> {
    (i128::from(i64::MIN)..=i128::from(u64::MAX))
        .contains(&x)
        .then_some(ConstVal::Int(x))
}

/// How the run stores a weak integer: an `i64` if it fits, else a `u64`;
/// its width and whether it is signed.
fn storage(x: i128) -> (u32, bool) {
    (64, i64::try_from(x).is_ok())
}

#[allow(clippy::cast_precision_loss)]
fn as_f64(v: ConstVal) -> f64 {
    match v {
        ConstVal::Int(x) => x as f64,
        ConstVal::Float(x) => x,
    }
}

fn int_op(op: B, x: i128, y: i128) -> Option<ConstVal> {
    let r = match op {
        B::Add => x.checked_add(y)?,
        B::Sub => x.checked_sub(y)?,
        B::Mul => x.checked_mul(y)?,
        B::Div => x.checked_div(y)?,
        B::Rem => x.checked_rem(y)?,
        B::Pow => crate::bits::int_pow(x, y)?,
        B::BitAnd => x & y,
        B::BitOr => x | y,
        B::BitXor => x ^ y,
        B::Shl | B::Shr => {
            let (bits, signed) = storage(x);
            let c = u32::try_from(y).ok().filter(|c| *c < bits)?;
            if op == B::Shr {
                x >> c
            } else {
                // The low `bits` bits of the shifted value, read back in
                // the storage type, as the run does.
                #[allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
                let raw = (((x as u128) << c) & ((1_u128 << bits) - 1)) as i128;
                if signed && raw >> (bits - 1) & 1 == 1 {
                    raw - (1_i128 << bits)
                } else {
                    raw
                }
            }
        }
        _ => return None,
    };
    int(r)
}

fn float_op(op: B, x: f64, y: f64) -> Option<ConstVal> {
    let r = match op {
        B::Add => x + y,
        B::Sub => x - y,
        B::Mul => x * y,
        B::Div => x / y,
        B::Rem => x % y,
        B::Pow => crate::math::pow64(x, y),
        _ => return None,
    };
    Some(ConstVal::Float(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value that the run will have. The platform's `powf` gives it for most of these, not for all.
    #[test]
    fn a_constant_power_has_the_bits_of_the_run() {
        for i in 1..20_000_u32 {
            let (x, y) = (f64::from(i) * 0.000_37, f64::from(i % 613) * 0.1 - 30.0);
            let Some(ConstVal::Float(got)) = float_op(B::Pow, x, y) else {
                panic!("{x} ** {y} has no value");
            };
            let want = crate::math::pow64(x, y);
            assert_eq!(got.to_bits(), want.to_bits(), "{x} ** {y}");
        }
    }
}

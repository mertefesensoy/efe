//! Evaluates scalar integer initializers for use in patterns. Each node
//! uses the dtype selected when the initializer was checked. Evaluation
//! failures are reported only when a pattern needs the value.

use std::collections::HashMap;

use efe_parser::{BinaryOp as B, Dtype, ElemType, Expr, ExprKind as E, Lit, UnaryOp as U};

use crate::bits::{is_signed, shift_error, width};
use crate::checker::{Checker, int_range};
use crate::infer::Kind;
use crate::patterns::Known;
use crate::ty::{Dt, Ty};

#[derive(Clone, Copy)]
struct Integer {
    value: i128,
    storage: Dtype,
}

type Folded = Result<Integer, String>;

impl Checker<'_, '_> {
    pub(crate) fn fold_typed_int(
        &mut self,
        mut expr: &Expr<'_>,
        first_type: usize,
    ) -> Option<Result<i128, String>> {
        while let E::Paren(inner) = &expr.kind {
            expr = inner;
        }
        if !matches!(
            expr.kind,
            E::Lit(Lit::Int { .. })
                | E::Name(_)
                | E::Field { .. }
                | E::Unary { .. }
                | E::Binary { .. }
        ) {
            return None;
        }
        let mut dtypes = HashMap::new();
        for (span, ty) in &self.types[first_type..] {
            let Ty::Tensor(t) = ty else { continue };
            if !t.shape.is_scalar() {
                continue;
            }
            let dt = match self.infer.resolve(t.dtype) {
                Dt::Known(ElemType::Num(d)) if width(d).is_some() => Some(d),
                open if matches!(self.infer.kind(open), Some(Kind::Int | Kind::Number)) => None,
                _ => continue,
            };
            dtypes.entry((span.start, span.end)).or_insert(dt);
        }

        // Visit operands in source order without recursing on operator chains.
        let mut work = vec![(expr, false)];
        let mut values: Vec<Folded> = Vec::new();
        while let Some((node, apply)) = work.pop() {
            let fixed = *dtypes.get(&(node.span.start, node.span.end))?;
            if apply {
                let result = match &node.kind {
                    E::Unary { op, .. } => values.pop()?.and_then(|v| unary(*op, v, fixed)),
                    E::Binary { op, .. } => {
                        let rhs = values.pop()?;
                        let lhs = values.pop()?;
                        match (lhs, rhs) {
                            (Ok(a), Ok(b)) => binary(*op, a, b, fixed)?,
                            (Err(e), _) | (_, Err(e)) => Err(e),
                        }
                    }
                    _ => unreachable!("only operators are revisited"),
                };
                values.push(result);
                continue;
            }

            match &node.kind {
                E::Lit(Lit::Int { digits, .. }) => values.push(Ok(literal(digits, false, fixed)?)),
                E::Name(_) | E::Field { .. } => {
                    let known = self.known.get(&self.value_def(node)?)?;
                    values.push(match known {
                        Known::Int(value) => Ok(integer(*value, fixed)?),
                        Known::FailedInt(message) => Err(message.clone()),
                        _ => return None,
                    });
                }
                E::Paren(inner) => work.push((inner, false)),
                E::Unary { op, operand } => match (op, &operand.kind) {
                    // A directly negated literal is lowered as one literal.
                    (U::Neg, E::Lit(Lit::Int { digits, .. })) => {
                        values.push(Ok(literal(digits, true, fixed)?));
                    }
                    _ => {
                        work.push((node, true));
                        work.push((operand, false));
                    }
                },
                E::Binary { op, lhs, rhs } if integer_operator(*op) => {
                    work.push((node, true));
                    work.push((rhs, false));
                    work.push((lhs, false));
                }
                _ => return None,
            }
        }
        Some(values.pop()?.map(|v| v.value))
    }
}

fn integer_operator(op: B) -> bool {
    matches!(
        op,
        B::Add
            | B::Sub
            | B::Mul
            | B::ElemMul
            | B::Div
            | B::Rem
            | B::Pow
            | B::BitAnd
            | B::BitOr
            | B::BitXor
            | B::Shl
            | B::Shr
    )
}

fn literal(digits: &str, negative: bool, fixed: Option<Dtype>) -> Option<Integer> {
    let value = i128::try_from(efe_lexer::int_value(digits)?).ok()?;
    integer(if negative { -value } else { value }, fixed)
}

/// `value` as `fixed`. Without a type, the value alone decides between `i64` and `u64`
/// (decision 313), whatever type its operands had.
fn integer(value: i128, fixed: Option<Dtype>) -> Option<Integer> {
    let storage = fixed.unwrap_or_else(|| {
        if i64::try_from(value).is_ok() {
            Dtype::I64
        } else {
            Dtype::U64
        }
    });
    let (lo, hi) = int_range(storage);
    (lo..=hi)
        .contains(&value)
        .then_some(Integer { value, storage })
}

fn unary(op: U, operand: Integer, fixed: Option<Dtype>) -> Folded {
    let Integer { value, storage } = operand;
    let dtype = fixed.unwrap_or(storage);
    let (symbol, result) = match op {
        U::Neg => ("-", -value),
        U::Not if is_signed(dtype) => ("!", !value),
        U::Not => ("!", value ^ ((1_i128 << width(dtype).unwrap_or(64)) - 1)),
    };
    integer(result, fixed)
        .ok_or_else(|| format!("`{symbol}({value})` overflows `{}`", range_text(fixed)))
}

/// What an overflow names: the type, or both that an untyped integer can be.
fn range_text(fixed: Option<Dtype>) -> &'static str {
    fixed.map_or("the weak integer range", Dtype::as_str)
}

fn binary(op: B, lhs: Integer, rhs: Integer, fixed: Option<Dtype>) -> Option<Folded> {
    let (a, b) = (lhs.value, rhs.value);
    let symbol = op.as_str();
    if matches!(op, B::Shl | B::Shr) {
        let dtype = fixed.unwrap_or(lhs.storage);
        let bits = width(dtype)?;
        if let Some(error) = shift_error(b, dtype.as_str(), bits) {
            return Some(Err(format!(
                "`{a} {symbol} {b}` has an invalid count ({error})"
            )));
        }
        let count = u32::try_from(b).ok()?;
        let value = if op == B::Shr {
            a >> count
        } else {
            // Keep only the low bits and read them back in the left dtype.
            let raw = (a << count) & ((1_i128 << bits) - 1);
            if is_signed(dtype) && raw >> (bits - 1) == 1 {
                raw - (1_i128 << bits)
            } else {
                raw
            }
        };
        return Some(Ok(integer(value, fixed)?));
    }

    let value = match op {
        B::Add => a.checked_add(b),
        B::Sub => a.checked_sub(b),
        B::Mul | B::ElemMul => a.checked_mul(b),
        B::Div | B::Rem if b == 0 => {
            let what = if op == B::Div {
                "divides"
            } else {
                "takes a remainder"
            };
            return Some(Err(format!("`{a} {symbol} {b}` {what} by zero")));
        }
        B::Div => a.checked_div(b),
        B::Rem => a.checked_rem(b),
        B::Pow if b < 0 => {
            return Some(Err(format!(
                "`{a} ** {b}` raises an integer to a negative power"
            )));
        }
        B::Pow => crate::bits::int_pow(a, b),
        B::BitAnd => Some(a & b),
        B::BitOr => Some(a | b),
        B::BitXor => Some(a ^ b),
        _ => return None,
    };
    Some(
        value
            .and_then(|v| integer(v, fixed))
            .ok_or_else(|| format!("`{a} {symbol} {b}` overflows `{}`", range_text(fixed))),
    )
}

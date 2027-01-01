//! Operators: elementwise arithmetic, comparisons and logic, prefix `-` and
//! `!`, and matrix multiplication.
//!
//! # Shapes (decision 23)
//!
//! Two shapes combine when they are equal, when one is a scalar, or when the
//! lower-rank one equals the other's last dimensions exactly (`[B, T, H]`
//! with `[H]`). Nothing stretches a size of 1. The result has the larger
//! shape; the smaller operand repeats, so its element for result element
//! `i` is `i mod len`.
//!
//! # Element types (decision 22, C4)
//!
//! Both sides must have one element type. A typed scalar meeting a tensor of
//! its kind (float or integer) takes the tensor's type; a weak value takes
//! the other side's type (a weak integer may become a float, a weak float
//! never an integer). Integers and floats never mix otherwise.
//!
//! # Arithmetic (C12, decision 67)
//!
//! Floats compute in `f32` (`f64` for `f64`) and round to their type once;
//! a power of floats is [`efe_check::math`]'s, the same bits on every system;
//! integers compute in `i128` and must fit their type, or the op fails with
//! an overflow. `/` and `%` truncate; dividing an integer by zero, or raising
//! it to a negative power, fails (C16).

use efe_check::math;
use efe_ir::{BinOp, UnOp};
use efe_parser::{Dtype, ElemType};

use crate::error::Fail;
use crate::value::{Data, Tensor, is_float, shape_text, tensor_type_text, with_tensor_elements};

/// The shape of `a op b` under the trailing-dimensions rule.
pub fn broadcast(symbol: &str, a: &[usize], b: &[usize]) -> Result<Vec<usize>, Fail> {
    if a == b || b.is_empty() {
        return Ok(a.to_vec());
    }
    if a.is_empty() {
        return Ok(b.to_vec());
    }
    if a.len() > b.len() && a.ends_with(b) {
        return Ok(a.to_vec());
    }
    if b.len() > a.len() && b.ends_with(a) {
        return Ok(b.to_vec());
    }
    Err(Fail::new(format!(
        "shapes of `{symbol}` don't match: {} {symbol} {}",
        shape_text(a),
        shape_text(b)
    )))
}

/// The element type `a op b` computes in, and whether the result is weak.
pub fn common_dtype(symbol: &str, a: &Tensor, b: &Tensor) -> Result<(ElemType, bool), Fail> {
    let (da, db) = (a.dtype(), b.dtype());
    let kind = |t: &Tensor| (t.is_float(), t.is_int());
    if a.weak && b.weak {
        let float = a.is_float() || b.is_float();
        if float && ((a.idiv && a.is_int()) || (b.idiv && b.is_int())) {
            return Err(crate::value::idiv_as_float("a float"));
        }
        let dt = if da == ElemType::Bool && db == ElemType::Bool {
            ElemType::Bool
        } else if float {
            ElemType::Num(Dtype::F64)
        } else {
            ElemType::Num(Dtype::I64)
        };
        return Ok((dt, true));
    }
    if da == db {
        return Ok((da, false));
    }
    // A weak side takes the other's type: a weak integer any number, a weak
    // float only a float.
    for (w, other) in [(a, b), (b, a)] {
        if w.weak {
            let ok = if w.is_float() {
                other.is_float()
            } else {
                other.is_float() || other.is_int()
            };
            if ok {
                return Ok((other.dtype(), false));
            }
        }
    }
    // A typed scalar with a tensor of its kind takes the tensor's type.
    for (s, other) in [(a, b), (b, a)] {
        if s.shape().is_empty()
            && !other.shape().is_empty()
            && kind(s) == kind(other)
            && da != ElemType::Bool
            && db != ElemType::Bool
        {
            return Ok((other.dtype(), false));
        }
    }
    Err(Fail::new(format!(
        "`{symbol}` needs one element type on both sides, but these are `{}` and `{}`",
        tensor_type_text(a),
        tensor_type_text(b)
    )))
}

/// `t` as element type `dt` when it is weak and the result isn't: a weak
/// value takes the other side's type (C4) before the op, exactly as the
/// checker would have typed the literal, so `u == 0.1` with a `bf16` `u`
/// compares with the `bf16` 0.1, untyped or not.
pub fn settle(
    t: &Tensor,
    dt: ElemType,
    weak_result: bool,
) -> Result<std::borrow::Cow<'_, Tensor>, Fail> {
    if t.weak && !weak_result && t.dtype() != dt && dt != ElemType::Bool {
        Ok(std::borrow::Cow::Owned(crate::value::adopt(t, dt)?))
    } else {
        Ok(std::borrow::Cow::Borrowed(t))
    }
}

/// `a op b`, elementwise (every operator but `@`).
pub fn binary(op: BinOp, a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    if op == BinOp::MatMul {
        return matmul(a, b);
    }
    if matches!(op, BinOp::Shl | BinOp::Shr) {
        return shift(op, a, b);
    }
    let symbol = op.symbol();
    let shape = broadcast(symbol, a.shape(), b.shape())?;
    let bits = a.bits || b.bits || matches!(op, BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor);
    let idiv = a.idiv || b.idiv || op == BinOp::Div;
    let (dt, weak) = common_dtype(symbol, a, b)?;
    let (a, b) = (settle(a, dt, weak)?, settle(b, dt, weak)?);
    let (a, b) = (a.as_ref(), b.as_ref());
    let n: usize = shape.iter().product();
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let data = match op {
        BinOp::And | BinOp::Or => {
            if dt != ElemType::Bool {
                return Err(Fail::new(format!(
                    "`{symbol}` needs `bool` operands, not `{}`",
                    dt.as_str()
                )));
            }
            let and = op == BinOp::And;
            Data::Bool(with_tensor_elements!(left = a.bool_at, right = b.bool_at; {
                (0..n)
                    .map(|i| {
                        let (x, y) = (left(i % la), right(i % lb));
                        if and { x && y } else { x || y }
                    })
                    .collect()
            }))
        }
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
            compare(op, dt, a, b, n)?
        }
        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor if !is_integer(dt) => {
            let bad = if is_integer(a.dtype()) { b } else { a };
            return Err(not_integer(symbol, bad));
        }
        _ => match dt {
            ElemType::Bool => {
                return Err(Fail::new(format!("`{symbol}` needs numbers, not `bool`")));
            }
            ElemType::Num(Dtype::F64) => {
                let (x, y) = (a.values_f64(), b.values_f64());
                let v: Vec<f64> = (0..n).map(|i| float_op(op, x[i % la], y[i % lb])).collect();
                Data::F64(v)
            }
            ElemType::Num(d) if is_float(d) => {
                let (x, y) = (a.values_f32(), b.values_f32());
                let v: Vec<f32> = (0..n)
                    .map(|i| float_op32(op, x[i % la], y[i % lb]))
                    .collect();
                Data::from_f32(d, v)
            }
            ElemType::Num(d) => {
                let mut v = Vec::with_capacity(n);
                with_tensor_elements!(left = a.i128_at, right = b.i128_at; {
                    for i in 0..n {
                        v.push(int_op(op, left(i % la), right(i % lb), d)?);
                    }
                });
                int_data(symbol, d, weak, &v)?
            }
        },
    };
    let mut t = Tensor::new(shape, data);
    // A comparison or a logic op gives a plain `bool`: a `bool` is never weak.
    t.weak = weak && t.dtype() != ElemType::Bool;
    t.bits = t.weak && bits;
    t.idiv = t.weak && idiv && t.is_int();
    Ok(t)
}

/// The integers `v` that `symbol` gives, stored as `d`. A `weak` result comes from weak
/// integers alone, and only its numbers decide what it is stored as: `i64`, or `u64` if one
/// is above `i64`'s range (decision 313).
///
/// # Errors
///
/// A number that the type can't hold, or weak numbers that neither type holds together.
#[inline]
pub(crate) fn int_data(symbol: &str, d: Dtype, weak: bool, v: &[i128]) -> Result<Data, Fail> {
    fit_ints(d, weak, v).map_err(|unfit| unfit.fail(symbol, |x| x.to_string()))
}

/// Why no type holds the integers that an operator gives.
enum Unfit {
    /// The first that this type can't hold.
    One(i128, Dtype),
    /// A negative one and one above `i64`, both untyped.
    Both(i128, i128),
}

impl Unfit {
    /// The error, with a number written as `shown` says.
    #[cold]
    #[inline(never)]
    fn fail(&self, symbol: &str, shown: impl Fn(i128) -> String) -> Fail {
        match *self {
            Unfit::One(bad, d) => {
                let (lo, hi) = crate::value::int_range(d);
                Fail::new(format!(
                    "`{symbol}` overflows `{}`: {} is outside {lo} to {hi}",
                    d.as_str(),
                    shown(bad)
                ))
                .hint(wider_hint(Some(bad), d))
            }
            Unfit::Both(low, high) => Fail::new(format!(
                "`{symbol}` gives {} and {}, and no integer type holds both",
                shown(low),
                shown(high)
            ))
            .hint("compute in a float, as in `f64(x)`, if rounding is acceptable"),
        }
    }
}

/// [`int_data`], with the reason in place of the error.
#[inline]
fn fit_ints(d: Dtype, weak: bool, v: &[i128]) -> Result<Data, Unfit> {
    let d = if weak { Dtype::I64 } else { d };
    match Data::from_i128(d, v) {
        Ok(data) => Ok(data),
        Err(bad) if weak => above_i64(bad, v),
        Err(bad) => Err(Unfit::One(bad, d)),
    }
}

/// [`fit_ints`] of weak integers of which `bad` is the first that no `i64` holds.
#[cold]
#[inline(never)]
fn above_i64(bad: i128, v: &[i128]) -> Result<Data, Unfit> {
    match v.iter().find(|x| **x < 0) {
        None => Data::from_i128(Dtype::U64, v).map_err(|bad| Unfit::One(bad, Dtype::U64)),
        Some(low) if bad > 0 && i64::try_from(*low).is_ok() => Err(Unfit::Both(*low, bad)),
        Some(_) => Err(Unfit::One(bad, Dtype::I64)),
    }
}

fn compare(op: BinOp, dt: ElemType, a: &Tensor, b: &Tensor, n: usize) -> Result<Data, Fail> {
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let test = |o: std::cmp::Ordering| match op {
        BinOp::Eq => o.is_eq(),
        BinOp::Ne => o.is_ne(),
        BinOp::Lt => o.is_lt(),
        BinOp::Gt => o.is_gt(),
        BinOp::Le => o.is_le(),
        _ => o.is_ge(),
    };
    let v: Vec<bool> = match dt {
        ElemType::Bool => {
            if !matches!(op, BinOp::Eq | BinOp::Ne) {
                return Err(Fail::new(format!(
                    "`{}` needs numbers, not `bool`",
                    op.symbol()
                )));
            }
            with_tensor_elements!(left = a.bool_at, right = b.bool_at; {
                (0..n).map(|i| test(left(i % la).cmp(&right(i % lb)))).collect()
            })
        }
        ElemType::Num(d) if is_float(d) => {
            with_tensor_elements!(left = a.f64_at, right = b.f64_at; {
                (0..n)
                    .map(|i| {
                        // NaN compares unequal and unordered.
                        match left(i % la).partial_cmp(&right(i % lb)) {
                            Some(o) => test(o),
                            None => op == BinOp::Ne,
                        }
                    })
                    .collect()
            })
        }
        ElemType::Num(_) => with_tensor_elements!(left = a.i128_at, right = b.i128_at; {
            (0..n).map(|i| test(left(i % la).cmp(&right(i % lb)))).collect()
        }),
    };
    Ok(Data::Bool(v))
}

fn float_op(op: BinOp, x: f64, y: f64) -> f64 {
    match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
        BinOp::Rem => x % y,
        BinOp::Pow => math::pow64(x, y),
        _ => f64::NAN,
    }
}

fn float_op32(op: BinOp, x: f32, y: f32) -> f32 {
    match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
        BinOp::Rem => x % y,
        BinOp::Pow => math::pow32(x, y),
        _ => f32::NAN,
    }
}

fn int_op(op: BinOp, x: i128, y: i128, d: Dtype) -> Result<i128, Fail> {
    let symbol = op.symbol();
    let r = match op {
        BinOp::Add => x.checked_add(y),
        BinOp::Sub => x.checked_sub(y),
        BinOp::Mul => x.checked_mul(y),
        BinOp::Div | BinOp::Rem => {
            if y == 0 {
                let what = if op == BinOp::Div {
                    "division"
                } else {
                    "remainder"
                };
                return Err(Fail::new(format!("integer {what} by zero: {x} {symbol} 0")));
            }
            if op == BinOp::Div {
                x.checked_div(y)
            } else {
                x.checked_rem(y)
            }
        }
        // Within the type's range on both sides, so within it after:
        // two's complement `& | ^` of sign-extended values stays in range.
        BinOp::BitAnd => Some(x & y),
        BinOp::BitOr => Some(x | y),
        BinOp::BitXor => Some(x ^ y),
        BinOp::Pow => {
            if y < 0 {
                return Err(Fail::new(format!(
                    "an integer can't be raised to a negative power: {x} ** {y}"
                ))
                .hint("convert to a float first, as in `f32(x) ** -1.0`"));
            }
            efe_check::bits::int_pow(x, y)
        }
        _ => None,
    };
    r.ok_or_else(|| overflow_expr(symbol, x, y, d))
}

fn overflow_expr(symbol: &str, x: i128, y: i128, d: Dtype) -> Fail {
    let (lo, hi) = crate::value::int_range(d);
    Fail::new(format!(
        "`{x} {symbol} {y}` overflows `{}`, which holds {lo} to {hi}",
        d.as_str()
    ))
    .hint(wider_hint(None, d))
}

/// What to convert to before an operation that overflowed `d`: a wider integer
/// type that holds the result, or, past every integer type (`u64` is the
/// widest), a float. `None` is a result that 128 bits don't hold, so no
/// integer type does.
fn wider_hint(value: Option<i128>, d: Dtype) -> String {
    let fits = |t: Dtype| {
        let (lo, hi) = crate::value::int_range(t);
        value.is_some_and(|v| (lo..=hi).contains(&v))
    };
    let narrow = efe_check::bits::width(d).is_some_and(|w| w < 64);
    let to = if narrow && fits(Dtype::I64) {
        return "convert to a wider type first, as in `i64(x)`".to_owned();
    } else if d != Dtype::U64 && fits(Dtype::U64) {
        "u64"
    } else if d != Dtype::I64 && fits(Dtype::I64) {
        "i64"
    } else {
        return "no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable".to_owned();
    };
    format!("convert first to a type that holds it, as in `{to}(x)`")
}

/// The error for a result of `symbol` that doesn't fit `d`.
pub fn overflow(symbol: &str, value: i128, d: Dtype) -> Fail {
    Unfit::One(value, d).fail(symbol, |x| x.to_string())
}

/// `-x` or `!x`: `!` is logical not on a `bool` and bitwise not on an
/// integer (decision 107), within the type's width. A weak integer has the
/// type its value gives it ([`Tensor::weak_int_type`]).
pub fn unary(op: UnOp, x: &Tensor) -> Result<Tensor, Fail> {
    let n = x.len();
    let data = match (op, x.dtype()) {
        (UnOp::Not, ElemType::Bool) => Data::Bool(with_tensor_elements!(read = x.bool_at; {
            (0..n).map(|i| !read(i)).collect()
        })),
        (UnOp::Not, ElemType::Num(d)) if !is_float(d) => {
            let d = x.weak_int_type().unwrap_or(d);
            let bits = efe_check::bits::width(d).unwrap_or(64);
            let signed = crate::value::int_range(d).0 < 0;
            let v: Vec<i128> = with_tensor_elements!(read = x.i128_at; {
                (0..n)
                    .map(|i| {
                        let x = read(i);
                        if signed { !x } else { x ^ ((1_i128 << bits) - 1) }
                    })
                    .collect()
            });
            int_data("!", d, x.weak, &v)?
        }
        (UnOp::Not, _) => {
            return Err(Fail::new(format!(
                "`!` needs a `bool` or an integer, not `{}`",
                elem_text(x)
            )));
        }
        (UnOp::Neg, ElemType::Bool) => return Err(Fail::new("`-` needs a number, not `bool`")),
        (UnOp::Neg, ElemType::Num(Dtype::F64)) => {
            Data::F64(x.values_f64().iter().map(|v| -v).collect())
        }
        (UnOp::Neg, ElemType::Num(d)) if is_float(d) => {
            Data::from_f32(d, x.values_f32().iter().map(|v| -v).collect())
        }
        (UnOp::Neg, ElemType::Num(d)) => {
            let v: Vec<i128> = with_tensor_elements!(read = x.i128_at; {
                (0..n).map(|i| -read(i)).collect()
            });
            int_data("-", d, x.weak, &v)?
        }
    };
    let mut t = Tensor::new(x.shape().to_vec(), data);
    t.weak = x.weak;
    t.bits = t.weak && (x.bits || op == UnOp::Not);
    t.idiv = t.weak && x.idiv;
    Ok(t)
}

/// True for an integer element type.
pub fn is_integer(dt: ElemType) -> bool {
    matches!(dt, ElemType::Num(d) if !is_float(d))
}

/// The error for a bit operator on something other than integers, as the
/// checker words it, naming the element type (`{float}` for a weak one).
pub fn not_integer(symbol: &str, t: &Tensor) -> Fail {
    Fail::new(format!(
        "`{symbol}` works on integers, not `{}`",
        elem_text(t)
    ))
}

/// A tensor's element type as messages name it: `f32`, or `{float}` and
/// `{integer}` for a weak value, as `tensor_type_text` writes it.
fn elem_text(t: &Tensor) -> String {
    if t.weak && t.dtype() != ElemType::Bool {
        if t.is_float() { "{float}" } else { "{integer}" }.to_owned()
    } else {
        t.dtype().as_str().to_owned()
    }
}

/// `a << b` or `a >> b` (decisions 107 and 117), elementwise with
/// broadcasting. The result has `a`'s type (weak if `a` is, which then counts
/// as the type its value gives it, [`Tensor::weak_int_type`]); the count may
/// be any integer type. Each count must lie in `0..width` of `a`'s type
/// (`efe_check::bits`). `<<` keeps the low `width` bits of the shifted value
/// and reads them back in the type, so bits pushed out are discarded and a
/// signed result may change sign (`1_i8 << 7` is -128); `>>` copies the sign
/// bit in on a signed type (arithmetic shift).
pub fn shift(op: BinOp, a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    let symbol = op.symbol();
    let shape = broadcast(symbol, a.shape(), b.shape())?;
    for t in [a, b] {
        if !is_integer(t.dtype()) {
            return Err(not_integer(symbol, t));
        }
    }
    let ElemType::Num(d) = a.dtype() else {
        return Err(not_integer(symbol, a));
    };
    let d = a.weak_int_type().unwrap_or(d);
    let bits = efe_check::bits::width(d).unwrap_or(64);
    let signed = crate::value::int_range(d).0 < 0;
    let mask: u128 = (1_u128 << bits) - 1;
    let n: usize = shape.iter().product();
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let mut v = Vec::with_capacity(n);
    with_tensor_elements!(left = a.i128_at, right = b.i128_at; {
        for i in 0..n {
            let x = left(i % la);
            let count = right(i % lb);
            if let Some(message) = efe_check::bits::shift_error(count, d.as_str(), bits) {
                return Err(Fail::new(message));
            }
            // In range: 0 <= count < bits <= 64.
            let c = u32::try_from(count).unwrap_or(0);
            v.push(if op == BinOp::Shl {
                // Two's complement bits, shifted, cut to the width.
                #[allow(clippy::cast_sign_loss)]
                let raw = ((x as u128) << c) & mask;
                #[allow(clippy::cast_possible_wrap)]
                let raw = raw as i128;
                if signed && raw >> (bits - 1) & 1 == 1 {
                    raw - (1_i128 << bits)
                } else {
                    raw
                }
            } else {
                x >> c
            });
        }
    });
    let data = int_data(symbol, d, a.weak, &v)?;
    let mut t = Tensor::new(shape, data);
    t.weak = a.weak;
    t.bits = t.weak;
    t.idiv = t.weak && a.idiv;
    Ok(t)
}

/// `a @ b`, as in NumPy: `[…, n, k] @ […, k, m]` is `[…, n, m]`; a rank-1 left
/// side drops its `n`, a rank-1 right side its `m`; the leading (batch)
/// dimensions combine by the trailing-dimensions rule. Accumulates in `f32`
/// (`f64` for `f64`, `i128` for integers) in i-k-j order (decision 61).
pub fn matmul(a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    let (a_shape, b_shape) = (a.shape(), b.shape());
    if a_shape.is_empty() || b_shape.is_empty() {
        return Err(Fail::new(format!(
            "`@` needs tensors of rank 1 or more, not {} @ {}",
            shape_text(a_shape),
            shape_text(b_shape)
        )));
    }
    let (dt, weak) = common_dtype("@", a, b)?;
    if dt == ElemType::Bool {
        return Err(Fail::new("`@` needs numbers, not `bool`"));
    }
    let (a, b) = (settle(a, dt, weak)?, settle(b, dt, weak)?);
    let (a, b) = (a.as_ref(), b.as_ref());
    let (a_rank, b_rank) = (a_shape.len(), b_shape.len());
    let a_vec = a_rank == 1;
    let b_vec = b_rank == 1;
    let (n, k) = if a_vec {
        (1, a_shape[0])
    } else {
        (a_shape[a_rank - 2], a_shape[a_rank - 1])
    };
    let (k2, m) = if b_vec {
        (b_shape[0], 1)
    } else {
        (b_shape[b_rank - 2], b_shape[b_rank - 1])
    };
    if k != k2 {
        return Err(Fail::new(format!(
            "matmul inner dimensions don't match: {} @ {}: {k} ≠ {k2}",
            shape_text(a_shape),
            shape_text(b_shape)
        )));
    }
    let a_batch = if a_vec {
        &[][..]
    } else {
        &a_shape[..a_rank - 2]
    };
    let b_batch = if b_vec {
        &[][..]
    } else {
        &b_shape[..b_rank - 2]
    };
    let batch = broadcast("@", a_batch, b_batch).map_err(|_| {
        Fail::new(format!(
            "the batch dimensions of `@` don't match: {} @ {}",
            shape_text(a_shape),
            shape_text(b_shape)
        ))
    })?;
    let mut out_shape = batch.clone();
    if !a_vec {
        out_shape.push(n);
    }
    if !b_vec {
        out_shape.push(m);
    }
    // The result's size can be far past either operand's (`[N, 1] @ [1, M]`).
    let total = crate::value::element_count(&out_shape)?;
    let count: usize = batch.iter().product();
    let a_count = a_batch.iter().product::<usize>().max(1);
    let b_count = b_batch.iter().product::<usize>().max(1);
    let (sa, sb, so) = (n * k, k * m, n * m);
    let data = match dt {
        ElemType::Num(Dtype::F64) => {
            let (x, y) = (a.values_f64(), b.values_f64());
            let mut out: Vec<f64> = crate::value::try_vec(total, 0.0f64, &out_shape)?;
            for bi in 0..count {
                let (ao, bo, oo) = ((bi % a_count) * sa, (bi % b_count) * sb, bi * so);
                matmul_float(
                    &x[ao..ao + sa],
                    &y[bo..bo + sb],
                    &mut out[oo..oo + so],
                    k,
                    m,
                );
            }
            Data::F64(out)
        }
        ElemType::Num(d) if is_float(d) => {
            let (x, y) = (a.values_f32(), b.values_f32());
            let mut out: Vec<f32> = crate::value::try_vec(total, 0.0f32, &out_shape)?;
            for bi in 0..count {
                let (ao, bo, oo) = ((bi % a_count) * sa, (bi % b_count) * sb, bi * so);
                matmul_float(
                    &x[ao..ao + sa],
                    &y[bo..bo + sb],
                    &mut out[oo..oo + so],
                    k,
                    m,
                );
            }
            Data::from_f32(d, out)
        }
        ElemType::Num(d) => {
            let a = a.array_data().expect("non-scalar left matrix");
            let b = b.array_data().expect("non-scalar right matrix");
            let to = Products {
                shape: &out_shape,
                batches: (count, a_count, b_count),
                sizes: (n, k, m),
                d,
                weak,
            };
            match (a, b) {
                (Data::I4(x), Data::I4(y)) | (Data::I8(x), Data::I8(y)) => to.integers(x, y)?,
                (Data::I16(x), Data::I16(y)) => to.integers(x, y)?,
                (Data::I32(x), Data::I32(y)) => to.integers(x, y)?,
                (Data::I64(x), Data::I64(y)) => to.integers(x, y)?,
                (Data::U8(x), Data::U8(y)) => to.integers(x, y)?,
                (Data::U16(x), Data::U16(y)) => to.integers(x, y)?,
                (Data::U32(x), Data::U32(y)) => to.integers(x, y)?,
                (Data::U64(x), Data::U64(y)) => to.integers(x, y)?,
                // Untyped integers, each side stored as its own numbers need.
                (Data::I64(x), Data::U64(y)) => to.integers(x, y)?,
                (Data::U64(x), Data::I64(y)) => to.integers(x, y)?,
                _ => return Err(Fail::new("internal error: `@` of two element types")),
            }
        }
        ElemType::Bool => return Err(Fail::new("`@` needs numbers, not `bool`")),
    };
    // Two weak sides give a weak result, as any other operator's do.
    Ok(Tensor::new(out_shape, data).with_weak(weak))
}

/// An integer `@`: what [`matmul`] found of the shapes, and the type of its result.
struct Products<'a> {
    /// The result's shape.
    shape: &'a [usize],
    /// How many matrices the result, the left and the right side have.
    batches: (usize, usize, usize),
    /// The rows of the left side, the inner size, and the columns of the right side.
    sizes: (usize, usize, usize),
    d: Dtype,
    weak: bool,
}

impl Products<'_> {
    /// The result, computed exactly: only it has to fit, and not the sums on the way.
    ///
    /// In 128 bits if no sum can leave them, going by the largest number of each side. That
    /// is so for every type below 64 bits, and for all but large numbers of the others.
    /// The rest, in [`Wide`], is slower and rare.
    fn integers<T, U>(&self, x: &[T], y: &[U]) -> Result<Data, Fail>
    where
        T: Copy + Into<i128>,
        U: Copy + Into<i128>,
    {
        // The largest product is below 2^128, so this doesn't wrap.
        let most = match size_of::<T>() {
            8 => largest(x) * largest(y),
            _ => 1 << 64,
        };
        let most = most.checked_mul(self.sizes.1 as u128);
        if most.is_some_and(|most| most <= i128::MAX.unsigned_abs()) {
            return int_data("@", self.d, self.weak, &self.sums::<T, U, i128>(x, y)?);
        }
        self.exactly(&self.sums::<T, U, Wide>(x, y)?)
    }

    /// The sum of each element of the result.
    fn sums<T, U, S>(&self, x: &[T], y: &[U]) -> Result<Vec<S>, Fail>
    where
        T: Copy + Into<i128>,
        U: Copy + Into<i128>,
        S: Sum,
    {
        let ((count, a_count, b_count), (n, k, m)) = (self.batches, self.sizes);
        let total = crate::value::element_count(self.shape)?;
        let mut out: Vec<S> = crate::value::try_vec(total, S::default(), self.shape)?;
        let (sa, sb, so) = (n * k, k * m, n * m);
        for bi in 0..count {
            let (ao, bo, oo) = ((bi % a_count) * sa, (bi % b_count) * sb, bi * so);
            matmul_int(
                &x[ao..ao + sa],
                &y[bo..bo + sb],
                &mut out[oo..oo + so],
                k,
                m,
            );
        }
        Ok(out)
    }

    /// `sums` as the result's type. The error is the one that [`int_data`] gives, with the
    /// number in full where 128 bits don't hold it.
    #[cold]
    #[inline(never)]
    fn exactly(&self, sums: &[Wide]) -> Result<Data, Fail> {
        let near: Vec<i128> = sums.iter().map(Wide::nearest).collect();
        fit_ints(self.d, self.weak, &near).map_err(|unfit| {
            // The first that isn't held has the first place of its nearest number.
            let place = |x: i128| near.iter().position(|n| *n == x);
            unfit.fail("@", |x| {
                place(x).map_or(x.to_string(), |i| sums[i].to_string())
            })
        })
    }
}

/// The largest absolute value in `v`, or 0.
fn largest<T: Copy + Into<i128>>(v: &[T]) -> u128 {
    v.iter()
        .fold(0, |most, &n| most.max(n.into().unsigned_abs()))
}

/// A sum of products of two integers.
trait Sum: Copy + Default {
    /// Adds `x * y`.
    fn add(&mut self, x: i128, y: i128);
}

/// Where no sum leaves 128 bits.
impl Sum for i128 {
    #[inline(always)]
    fn add(&mut self, x: i128, y: i128) {
        *self += x * y;
    }
}

/// An integer of 192 bits, `high * 2^128 + low`. It holds every sum: a product of two
/// 64-bit integers is below 2^128, and there are fewer than 2^63 of them.
#[derive(Clone, Copy, Default)]
struct Wide {
    high: i64,
    low: u128,
}

impl Sum for Wide {
    fn add(&mut self, x: i128, y: i128) {
        let term = x.unsigned_abs() * y.unsigned_abs();
        let (low, over) = match (x < 0) == (y < 0) {
            true => self.low.overflowing_add(term),
            false => self.low.overflowing_sub(term),
        };
        self.low = low;
        if over {
            self.high += if (x < 0) == (y < 0) { 1 } else { -1 };
        }
    }
}

impl Wide {
    /// The number, or the end of `i128` that is nearest to it.
    fn nearest(&self) -> i128 {
        match (self.high, i128::try_from(self.low)) {
            (0, Ok(n)) => n,
            // Two's complement: the top bit of `low` is the sign.
            (-1, Err(_)) => self.low as i128,
            (0.., _) => i128::MAX,
            _ => i128::MIN,
        }
    }
}

/// In decimal.
impl std::fmt::Display for Wide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const TEN_19: u128 = 10_000_000_000_000_000_000;
        let negative = self.high < 0;
        let (high, low) = match negative {
            true => {
                let (low, none) = (!self.low).overflowing_add(1);
                ((!self.high).unsigned_abs() + u64::from(none), low)
            }
            false => (self.high.unsigned_abs(), self.low),
        };
        // Limbs of 64 bits, the highest first, divided by 10^19 until nothing is left.
        let mut limbs = [high, (low >> 64) as u64, low as u64];
        let mut parts = Vec::new();
        while limbs != [0; 3] {
            let mut rest = 0;
            for limb in &mut limbs {
                let n = rest << 64 | u128::from(*limb);
                *limb = (n / TEN_19) as u64;
                rest = n % TEN_19;
            }
            parts.push(rest);
        }
        let first = parts.pop().unwrap_or(0);
        write!(f, "{}{first}", if negative { "-" } else { "" })?;
        parts.iter().rev().try_for_each(|p| write!(f, "{p:019}"))
    }
}

/// [`matmul_float`] for integers, in the same order.
#[inline(never)]
fn matmul_int<T, U, S>(left: &[T], right: &[U], out: &mut [S], inner: usize, columns: usize)
where
    T: Copy + Into<i128>,
    U: Copy + Into<i128>,
    S: Sum,
{
    if inner == 0 || columns == 0 {
        return;
    }
    for (left_row, out_row) in left.chunks_exact(inner).zip(out.chunks_exact_mut(columns)) {
        for (&a, right_row) in left_row.iter().zip(right.chunks_exact(columns)) {
            for (result, &b) in out_row.iter_mut().zip(right_row) {
                result.add(a.into(), b.into());
            }
        }
    }
}

// Give the floating-point kernel only one batch of plain slices. Inlining
// it into the dispatch can put batch remainder and row addressing back in
// the vector loop. Keep the accumulation order for each output element.
#[inline(never)]
fn matmul_float<T>(left: &[T], right: &[T], out: &mut [T], inner: usize, columns: usize)
where
    T: Copy + std::ops::Mul<Output = T> + std::ops::AddAssign,
{
    if inner == 0 || columns == 0 {
        return;
    }
    for (left_row, out_row) in left.chunks_exact(inner).zip(out.chunks_exact_mut(columns)) {
        for (&a, right_row) in left_row.iter().zip(right.chunks_exact(columns)) {
            for (result, &b) in out_row.iter_mut().zip(right_row) {
                *result += a * b;
            }
        }
    }
}

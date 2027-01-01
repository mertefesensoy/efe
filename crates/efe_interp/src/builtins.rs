//! The built-in functions, matching their checked signatures and the
//! documented rules (docs/reference.md, "Built-ins").
//!
//! Floats compute in `f32` (`f64` for `f64`) and round to their type; an
//! `axis:` counts from the end when negative. `print` and `grad` are ops of
//! their own, and `norm` of a layer was expanded when the program was
//! lowered.
//!
//! - `exp`, `log`, `sin`, `cos` and `tanh`, here and in what is built on them,
//!   are [`efe_check::math`]'s and not the platform's, so every system gives the
//!   same bits.
//! - `gelu` is the tanh approximation (C17), as in GPT-2 and PyTorch's
//!   `approximate="tanh"`: `0.5 x (1 + tanh(sqrt(2/π) (x + 0.044715 x³)))`.
//!   `std` has no `erf`.
//! - `softmax` subtracts each slice's maximum before `exp`, so large logits
//!   don't overflow; `cross_entropy` uses the same log-sum-exp.
//! - `max`, `min`, `maximum` and `minimum` give NaN when a NaN takes part.
//! - `randint(low, high, n)` draws from `low..high` with [`Rng::below`],
//!   unbiased and integer-only, so a seed gives the same draws everywhere.
//! - `sample(logits, temperature: t)` draws one index per row from
//!   `softmax(logits / t)` with one `f64` uniform per row (see [`sample`]).
//! - `load_bytes` and `print_text`'s decoding live in [`crate::text`];
//!   `print_text` itself writes to the output, so the interpreter runs it.

use efe_check::math;
use efe_ir::{Builtin, BuiltinOpt};
use efe_parser::{Dtype, ElemType};

use crate::bits;
use crate::error::Fail;
use crate::ops;
use crate::rng::Rng;
use crate::value::{
    Data, Tensor, Value, element_count, int_range, is_float, shape_text, tensor_type_text,
    try_vec_with_capacity, with_tensor_elements,
};

/// What a built-in call needs from the interpreter.
pub struct Call<'v> {
    /// The built-in.
    pub func: Builtin,
    /// Its arguments, in parameter order.
    pub args: &'v [Value],
    /// Its named options.
    pub options: &'v [(BuiltinOpt, Value)],
    /// The element type its result has, when the op's type says (`zeros`,
    /// `normal`); `None` for a weak result.
    pub dtype: Option<ElemType>,
}

/// Runs a built-in.
pub fn call(c: &Call<'_>, rng: &mut Rng) -> Result<Value, Fail> {
    let name = c.func.name();
    let t = |i: usize| tensor(c.args, i, name);
    // The text built-ins (decisions 108, 109, 119).
    match c.func {
        Builtin::Bytes => {
            let s = text_arg(c.args, name)?;
            let n = s.len();
            return Ok(Value::Tensor(Tensor::new(
                vec![n],
                Data::U8(s.as_bytes().to_vec()),
            )));
        }
        Builtin::FromUtf8 | Builtin::FromUtf8Lossy => {
            let bytes = byte_row(c.args, name)?;
            let text = if c.func == Builtin::FromUtf8Lossy {
                crate::text::decode(&bytes)
            } else {
                utf8(bytes)?
            };
            return Ok(Value::Str(std::rc::Rc::new(text)));
        }
        Builtin::Parse => {
            let s = text_arg(c.args, name)?;
            let to = c
                .dtype
                .ok_or_else(|| Fail::new("internal error: `parse` without its type"))?;
            return crate::parse::parse(&s, to).map(Value::Tensor);
        }
        _ => {}
    }
    let out = match c.func {
        Builtin::Exp => map_float(t(0)?, name, math::exp32, math::exp64)?,
        Builtin::Log => map_float(t(0)?, name, math::log32, math::log64)?,
        Builtin::Sqrt => map_float(t(0)?, name, f32::sqrt, f64::sqrt)?,
        Builtin::Sin => map_float(t(0)?, name, math::sin32, math::sin64)?,
        Builtin::Cos => map_float(t(0)?, name, math::cos32, math::cos64)?,
        Builtin::Tanh => map_float(t(0)?, name, math::tanh32, math::tanh64)?,
        Builtin::Relu => map_float(
            t(0)?,
            name,
            |x| if x < 0.0 { 0.0 } else { x },
            |x| {
                if x < 0.0 { 0.0 } else { x }
            },
        )?,
        Builtin::Gelu => map_float(t(0)?, name, gelu32, gelu64)?,
        Builtin::Sigmoid => map_float(
            t(0)?,
            name,
            |x| 1.0 / (1.0 + math::exp32(-x)),
            |x| 1.0 / (1.0 + math::exp64(-x)),
        )?,
        Builtin::Abs => abs(t(0)?)?,
        Builtin::Round => round_like(t(0)?, name, f32::round_ties_even, f64::round_ties_even)?,
        Builtin::Floor => round_like(t(0)?, name, f32::floor, f64::floor)?,
        Builtin::Ceil => round_like(t(0)?, name, f32::ceil, f64::ceil)?,
        Builtin::Softmax => softmax(t(0)?, axis(c.options, t(0)?.rank(), name)?)?,
        Builtin::Sum | Builtin::Mean | Builtin::Max | Builtin::Min | Builtin::Norm => {
            reduce(c.func, t(0)?, axis(c.options, t(0)?.rank(), name)?)?
        }
        Builtin::ZerosLike | Builtin::OnesLike => {
            let x = t(0)?;
            let one = c.func == Builtin::OnesLike;
            let mut out = Tensor::new(x.shape().to_vec(), Data::filled(x.dtype(), x.len(), one));
            out.weak = x.weak;
            out
        }
        Builtin::Finite => {
            let x = t(0)?;
            if !x.is_float() {
                return Err(Fail::new(format!(
                    "`{name}` needs a float element type, but this is `{}`",
                    x.dtype().as_str()
                ))
                .hint("convert, as in `f32(x)`"));
            }
            let v = with_tensor_elements!(read = x.f64_at; {
                (0..x.len()).map(|i| read(i).is_finite()).collect()
            });
            Tensor::new(x.shape().to_vec(), Data::Bool(v))
        }
        Builtin::CrossEntropy => cross_entropy(t(0)?, t(1)?)?,
        Builtin::Embed => embed(t(0)?, t(1)?)?,
        Builtin::Unembed => {
            let table = transpose(t(1)?, None)?;
            ops::matmul(t(0)?, &table)?
        }
        Builtin::Parameters => {
            return Err(Fail::new(
                "`parameters` isn't supported: a layer's gradient has the layer's own type",
            )
            .hint("take the gradient with respect to the layer, as in `grad(loss, wrt: model)`"));
        }
        Builtin::Len => {
            // A list's number of items (Stage G3b).
            if let Some(Value::List(l)) = c.args.first() {
                return Ok(Value::Tensor(Tensor::i64(
                    i64::try_from(l.items.len()).unwrap_or(i64::MAX),
                )));
            }
            // A map's number of entries (Stage G3c).
            if let Some(Value::Map(m)) = c.args.first() {
                return Ok(Value::Tensor(Tensor::i64(
                    i64::try_from(m.len()).unwrap_or(i64::MAX),
                )));
            }
            // A `str`'s length in bytes (decision 105).
            if let Some(Value::Str(s)) = c.args.first() {
                return Ok(Value::Tensor(Tensor::i64(
                    i64::try_from(s.len()).unwrap_or(i64::MAX),
                )));
            }
            let x = t(0)?;
            if x.shape().is_empty() {
                return Err(Fail::new(
                    "`len` needs a tensor of rank 1 or more, not a scalar",
                ));
            }
            let a = axis(c.options, x.rank(), name)?.unwrap_or(0);
            Tensor::i64(i64::try_from(x.shape()[a]).unwrap_or(i64::MAX))
        }
        Builtin::Transpose => {
            let x = t(0)?;
            transpose(x, transpose_axes(c.args, x.rank())?)?
        }
        Builtin::Reshape => {
            let x = t(0)?;
            let shape = sizes(&c.args[1..], name)?;
            let n = element_count(&shape)?;
            if n != x.len() {
                return Err(Fail::new(format!(
                    "`reshape` can't make {} elements into {}: {} has {} elements",
                    x.len(),
                    shape_text(&shape),
                    shape_text(x.shape()),
                    x.len()
                )));
            }
            x.reshape(shape)
        }
        Builtin::Zeros | Builtin::Ones => {
            let shape = sizes(c.args, name)?;
            let n = element_count(&shape)?;
            let (dtype, weak) = float_result(c.dtype);
            let data = Data::try_filled(dtype, n, c.func == Builtin::Ones, &shape)?;
            let mut out = Tensor::new(shape, data);
            out.weak = weak;
            out
        }
        Builtin::Normal | Builtin::Uniform => random(c, rng)?,
        Builtin::Expand => expand(t(0)?, &sizes(&c.args[1..], name)?)?,
        Builtin::Maximum | Builtin::Minimum => extremum(c.func, t(0)?, t(1)?)?,
        Builtin::ToBits => bits::to_bits(t(0)?)?,
        Builtin::FromBits => {
            let to = c
                .dtype
                .ok_or_else(|| Fail::new("internal error: `from_bits` without its type"))?;
            bits::from_bits(t(0)?, to)?
        }
        Builtin::WrappingAdd | Builtin::WrappingSub | Builtin::WrappingMul => {
            bits::wrapping(c.func, t(0)?, t(1)?)?
        }
        Builtin::Argmax => argmax(t(0)?, axis(c.options, t(0)?.rank(), name)?)?,
        Builtin::LoadIdx => match c.args.first() {
            Some(Value::Str(path)) => crate::idx::load(path)?,
            _ => return Err(Fail::new("`load_idx` takes its path as a string")),
        },
        Builtin::LoadBytes => match c.args.first() {
            Some(Value::Str(path)) => crate::text::load_bytes(path)?,
            _ => return Err(Fail::new("`load_bytes` takes its path as a string")),
        },
        Builtin::Randint => randint(c.args, rng)?,
        Builtin::Sample => sample(t(0)?, temperature(c.options)?, rng)?,
        Builtin::PrintText => {
            return Err(Fail::new(
                "internal error: `print_text` writes output and runs as an op of its own",
            ));
        }
        Builtin::Format => {
            return Err(Fail::new(
                "internal error: `format` names structs, so the interpreter runs it",
            ));
        }
        Builtin::ReadText | Builtin::ReadBytes | Builtin::WriteText | Builtin::WriteBytes => {
            return Err(Fail::new(
                "internal error: a file operation reached the tensor path",
            ));
        }
        Builtin::Bytes | Builtin::FromUtf8 | Builtin::FromUtf8Lossy | Builtin::Parse => {
            return Err(Fail::new(
                "internal error: a text built-in reached the tensor path",
            ));
        }
        Builtin::Push
        | Builtin::Pop
        | Builtin::Insert
        | Builtin::Remove
        | Builtin::Last
        | Builtin::Concat
        | Builtin::Chars
        | Builtin::Get
        | Builtin::Has
        | Builtin::Keys
        | Builtin::Values => {
            return Err(Fail::new(
                "internal error: a list or map built-in reached the tensor path",
            ));
        }
    };
    Ok(Value::Tensor(out))
}

// ----- Arguments -----

fn tensor<'v>(args: &'v [Value], i: usize, name: &str) -> Result<&'v Tensor, Fail> {
    match args.get(i) {
        Some(Value::Tensor(t)) => Ok(t),
        _ => Err(Fail::new(format!("`{name}` needs a tensor here"))),
    }
}

/// An integer scalar argument.
pub fn int(v: &Value, name: &str) -> Result<i128, Fail> {
    match v {
        Value::Tensor(t) => t.as_int().ok_or_else(|| {
            Fail::new(format!(
                "`{name}` needs an integer here, not `{}`",
                tensor_type_text(t)
            ))
        }),
        _ => Err(Fail::new(format!("`{name}` needs an integer here"))),
    }
}

/// Sizes, as `zeros(B, T)` and `reshape(x, 4, 6)` take them.
fn sizes(args: &[Value], name: &str) -> Result<Vec<usize>, Fail> {
    if args.len() > efe_parser::MAX_RANK {
        return Err(rank_limit(args.len()));
    }
    args.iter()
        .map(|a| {
            let n = int(a, name)?;
            usize::try_from(n).map_err(|_| Fail::new(format!("`{name}` got the negative size {n}")))
        })
        .collect()
}

/// A dimension `axis` counts from the end when negative.
fn position(axis: i128, rank: usize, name: &str) -> Result<usize, Fail> {
    let r = i128::try_from(rank).unwrap_or(i128::MAX);
    let a = if axis < 0 { axis + r } else { axis };
    if (0..r).contains(&a) {
        Ok(usize::try_from(a).unwrap_or(0))
    } else {
        Err(Fail::new(format!(
            "axis {axis} is out of range for `{name}` of a tensor of rank {rank}"
        )))
    }
}

/// The `axis:` of a call, resolved against `rank` (for the tape).
pub(crate) fn axis_of(
    options: &[(BuiltinOpt, Value)],
    rank: usize,
    name: &str,
) -> Result<Option<usize>, Fail> {
    axis(options, rank, name)
}

/// `transpose(x, a, b)`'s axes, or `None` for the last two.
pub(crate) fn transpose_axes(args: &[Value], rank: usize) -> Result<Option<(usize, usize)>, Fail> {
    let name = "transpose";
    if args.len() >= 3 {
        let a = position(int(&args[1], name)?, rank, name)?;
        let b = position(int(&args[2], name)?, rank, name)?;
        Ok(Some((a, b)))
    } else {
        Ok(None)
    }
}

fn axis(options: &[(BuiltinOpt, Value)], rank: usize, name: &str) -> Result<Option<usize>, Fail> {
    match options.iter().find(|(o, _)| *o == BuiltinOpt::Axis) {
        Some((_, v)) => Ok(Some(position(int(v, name)?, rank, name)?)),
        None => Ok(None),
    }
}

fn option(
    options: &[(BuiltinOpt, Value)],
    which: BuiltinOpt,
    default: f64,
    name: &str,
) -> Result<f64, Fail> {
    match options.iter().find(|(o, _)| *o == which) {
        Some((_, Value::Tensor(t))) => t
            .as_f64()
            .ok_or_else(|| Fail::new(format!("`{name}`'s `{}:` must be a number", which.name()))),
        Some(_) => Err(Fail::new(format!(
            "`{name}`'s `{}:` must be a number",
            which.name()
        ))),
        None => Ok(default),
    }
}

// ----- Random draws -----

/// `randint(low, high, n)`: `n` integers drawn from `low..high`, as an `i64`
/// tensor (decision 92).
fn randint(args: &[Value], rng: &mut Rng) -> Result<Tensor, Fail> {
    let name = "randint";
    let (Some(low), Some(high), Some(n)) = (args.first(), args.get(1), args.get(2)) else {
        return Err(Fail::new(
            "`randint` takes a low bound, a high bound and a count",
        ));
    };
    let (low, high) = (int(low, name)?, int(high, name)?);
    if low >= high {
        return Err(Fail::new(format!(
            "`randint` draws from `low..high`, and `{low}..{high}` is empty"
        ))
        .hint("the high bound is excluded: `randint(0, 10, n)` draws 0 to 9"));
    }
    // Every draw is below `high`, so `high` may be one past `i64::MAX`.
    if low < i128::from(i64::MIN) || high > i128::from(i64::MAX) + 1 {
        return Err(Fail::new(format!(
            "`randint` gives `i64` values, and `{low}..{high}` reaches past `i64`'s range"
        )));
    }
    let shape = sizes(std::slice::from_ref(n), name)?;
    let count = element_count(&shape)?;
    // At most 2^64 values. A span that fits a `u64` is drawn with `below`;
    // the whole range, `i64::MIN..2^63`, is exactly 2^64 values, one per
    // 64-bit draw.
    let span = u64::try_from(high - low).ok();
    let mut out: Vec<i64> = try_vec_with_capacity(count, &shape)?;
    for _ in 0..count {
        let x = match span {
            Some(s) => rng.below(s),
            None => rng.next_u64(),
        };
        let v = low + i128::from(x);
        out.push(i64::try_from(v).unwrap_or(i64::MAX));
    }
    Ok(Tensor::new(shape, Data::I64(out)))
}

/// `sample`'s `temperature:` (1 by default): finite and above 0.
fn temperature(options: &[(BuiltinOpt, Value)]) -> Result<f64, Fail> {
    let t = option(options, BuiltinOpt::Temperature, 1.0, "sample")?;
    if t.is_finite() && t > 0.0 {
        Ok(t)
    } else {
        Err(Fail::new(format!(
            "`sample`'s `temperature:` must be finite and above 0, not {t}"
        ))
        .hint("for the most likely index, use `argmax`"))
    }
}

/// `sample(logits, temperature: t)` (decision 93): for each row of the last
/// dimension, in row-major order, one index `i` drawn with probability
/// `softmax(logits / t)ᵢ`, as an `i64` tensor of the other dimensions.
///
/// Per row, in `f64`: `m` is the largest finite logit and the weights are
/// `wᵢ = exp((xᵢ − m) / t)` (0 for `-inf`), so the largest is 1 and none
/// overflows. One uniform `u` in `[0, 1)` gives the target `u · Σw`; the
/// result is the first `i` whose running sum passes it, or the last index
/// with a weight if rounding leaves none. NaN and `+inf` are errors, and so
/// is a row with no finite logit.
pub fn sample(x: &Tensor, t: f64, rng: &mut Rng) -> Result<Tensor, Fail> {
    let Some((&v, rows_shape)) = x.shape().split_last() else {
        return Err(Fail::new(
            "`sample` needs logits with at least one dimension, not a scalar",
        ));
    };
    if !x.is_float() {
        return Err(Fail::new(format!(
            "`sample` needs float logits, not `{}`",
            tensor_type_text(x)
        )));
    }
    let rows = element_count(rows_shape)?;
    let mut out: Vec<i64> = try_vec_with_capacity(rows, rows_shape)?;
    let mut weights = Vec::with_capacity(v);
    let logits = x.array_data().expect("non-scalar logits");
    for r in 0..rows {
        let row = (0..v).map(|j| logits.f64_at(r * v + j));
        let mut m = f64::NEG_INFINITY;
        for (j, l) in row.clone().enumerate() {
            if l.is_nan() || l == f64::INFINITY {
                return Err(Fail::new(format!(
                    "`sample` can't draw from a logit of {l} (row {r}, index {j})"
                ))
                .hint("logits must be finite, or `-inf` for an index that can't be drawn"));
            }
            m = m.max(l);
        }
        if m == f64::NEG_INFINITY {
            return Err(Fail::new(format!(
                "`sample` needs a finite logit in every row, and row {r} has none"
            )));
        }
        weights.clear();
        weights.extend(row.map(|l| math::exp64((l - m) / t)));
        let total: f64 = weights.iter().sum();
        let target = rng.unit(true) * total;
        let mut acc = 0.0;
        let mut pick = weights.iter().rposition(|&w| w > 0.0).unwrap_or(0);
        for (j, w) in weights.iter().enumerate() {
            acc += w;
            if target < acc {
                pick = j;
                break;
            }
        }
        out.push(i64::try_from(pick).unwrap_or(i64::MAX));
    }
    Ok(Tensor::new(rows_shape.to_vec(), Data::I64(out)))
}

/// The element type of a float result: the op's, or a weak `f64` (C4).
fn float_result(dtype: Option<ElemType>) -> (ElemType, bool) {
    match dtype {
        Some(d) => (d, false),
        None => (ElemType::Num(Dtype::F64), true),
    }
}

// ----- Elementwise -----

fn map_float(
    x: &Tensor,
    name: &str,
    f32fn: impl Fn(f32) -> f32,
    f64fn: impl Fn(f64) -> f64,
) -> Result<Tensor, Fail> {
    let data = match x.dtype() {
        ElemType::Num(Dtype::F64) => Data::F64(x.values_f64().iter().map(|v| f64fn(*v)).collect()),
        ElemType::Num(d) if is_float(d) => {
            Data::from_f32(d, x.values_f32().iter().map(|v| f32fn(*v)).collect())
        }
        other => {
            return Err(Fail::new(format!(
                "`{name}` needs a float element type, but this is `{}`",
                other.as_str()
            ))
            .hint("convert, as in `f32(x)`"));
        }
    };
    let mut t = Tensor::new(x.shape().to_vec(), data);
    t.weak = x.weak;
    Ok(t)
}

/// Inlined, as `tanh32` in it is: see `efe_check::math`.
#[inline(always)]
fn gelu32(x: f32) -> f32 {
    let c = (2.0 / std::f32::consts::PI).sqrt();
    0.5 * x * (1.0 + math::tanh32(c * (x + 0.044_715 * x * x * x)))
}

#[inline(always)]
fn gelu64(x: f64) -> f64 {
    let c = (2.0 / std::f64::consts::PI).sqrt();
    0.5 * x * (1.0 + math::tanh64(c * (x + 0.044_715 * x * x * x)))
}

fn abs(x: &Tensor) -> Result<Tensor, Fail> {
    match x.dtype() {
        ElemType::Num(d) if !is_float(d) => {
            let v: Vec<i128> = with_tensor_elements!(read = x.i128_at; {
                (0..x.len()).map(|i| read(i).abs()).collect()
            });
            let data = ops::int_data("abs", d, x.weak, &v)?;
            let mut t = Tensor::new(x.shape().to_vec(), data);
            t.weak = x.weak;
            Ok(t)
        }
        _ => map_float(x, "abs", f32::abs, f64::abs),
    }
}

/// `round`, `floor`, `ceil`: integers are already whole.
fn round_like(
    x: &Tensor,
    name: &str,
    f32fn: fn(f32) -> f32,
    f64fn: fn(f64) -> f64,
) -> Result<Tensor, Fail> {
    if x.is_int() {
        return Ok(x.clone());
    }
    map_float(x, name, f32fn, f64fn)
}

/// What `maximum` and `minimum` compare of a float operand, for a result of type `dt`:
/// the number in the `f32` or `f64` that `dt` computes in, as `+` converts it (decision
/// 304). The gradient decides ties on the same numbers.
pub(crate) fn compared_as(dt: ElemType) -> fn(f64) -> f64 {
    if dt == ElemType::Num(Dtype::F64) {
        |x| x
    } else {
        |x| f64::from(x as f32)
    }
}

fn extremum(func: Builtin, a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    let name = func.name();
    let shape = ops::broadcast(name, a.shape(), b.shape())?;
    let (dt, weak) = ops::common_dtype(name, a, b)?;
    let (a, b) = (ops::settle(a, dt, weak)?, ops::settle(b, dt, weak)?);
    let (a, b) = (a.as_ref(), b.as_ref());
    let max = func == Builtin::Maximum;
    let n: usize = shape.iter().product();
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let pick = |x: f64, y: f64| {
        if x.is_nan() || y.is_nan() {
            return f64::NAN;
        }
        // The first of two equal numbers, which `0.0` and `-0.0` are (decision 302).
        let first = if max { x >= y } else { x <= y };
        if first { x } else { y }
    };
    let data = match dt {
        ElemType::Num(d) if is_float(d) => {
            let of = compared_as(dt);
            let v: Vec<f64> = with_tensor_elements!(left = a.f64_at, right = b.f64_at; {
                (0..n)
                    .map(|i| pick(of(left(i % la)), of(right(i % lb))))
                    .collect()
            });
            Data::from_f64(d, v)
        }
        ElemType::Num(d) => {
            let v: Vec<i128> = with_tensor_elements!(left = a.i128_at, right = b.i128_at; {
                (0..n)
                    .map(|i| {
                        let (x, y) = (left(i % la), right(i % lb));
                        if max { x.max(y) } else { x.min(y) }
                    })
                    .collect()
            });
            // Only the result must fit.
            ops::int_data(name, d, weak, &v)?
        }
        ElemType::Bool => return Err(Fail::new(format!("`{name}` needs numbers, not `bool`"))),
    };
    let mut t = Tensor::new(shape, data);
    t.weak = weak;
    Ok(t)
}

// ----- Reductions -----

/// The shape split around `axis`: (outer, size, inner), and the shape
/// without it. With no axis, everything is one slice.
fn split(shape: &[usize], axis: Option<usize>) -> (usize, usize, usize, Vec<usize>) {
    match axis {
        None => (1, shape.iter().product(), 1, Vec::new()),
        Some(a) => {
            let outer = shape[..a].iter().product();
            let inner = shape[a + 1..].iter().product();
            let mut rest = shape.to_vec();
            rest.remove(a);
            (outer, shape[a], inner, rest)
        }
    }
}

fn reduce(func: Builtin, x: &Tensor, axis: Option<usize>) -> Result<Tensor, Fail> {
    let name = func.name();
    let (outer, n, inner, shape) = split(x.shape(), axis);
    if n == 0 && matches!(func, Builtin::Max | Builtin::Min) {
        return Err(Fail::new(format!(
            "`{name}` of an empty tensor has no value"
        )));
    }
    let at = |o: usize, k: usize, i: usize| o * n * inner + k * inner + i;
    let data = match x.dtype() {
        ElemType::Bool => return Err(Fail::new(format!("`{name}` needs numbers, not `bool`"))),
        ElemType::Num(d) if is_float(d) => {
            let wide = d == Dtype::F64;
            let vals = x.values_f64();
            // Over an empty axis the result can be far larger than `x`.
            let mut out: Vec<f64> = try_vec_with_capacity(element_count(&shape)?, &shape)?;
            for o in 0..outer {
                for i in 0..inner {
                    let r = if wide {
                        fold(func, n, |k| vals[at(o, k, i)])
                    } else {
                        f64::from(fold32(func, n, |k| vals[at(o, k, i)] as f32))
                    };
                    out.push(r);
                }
            }
            Data::from_f64(d, out)
        }
        ElemType::Num(d) => {
            if matches!(func, Builtin::Mean | Builtin::Norm) {
                return Err(Fail::new(format!(
                    "`{name}` needs a float element type, but this is `{}`",
                    d.as_str()
                ))
                .hint("convert, as in `f32(x)`"));
            }
            let mut out: Vec<i128> = try_vec_with_capacity(element_count(&shape)?, &shape)?;
            with_tensor_elements!(read = x.i128_at; {
                for o in 0..outer {
                    for i in 0..inner {
                        let vals = (0..n).map(|k| read(at(o, k, i)));
                        let r = match func {
                            // An `i128` can't overflow on any real tensor; the
                            // result is then checked into its type.
                            Builtin::Sum => vals.fold(0i128, i128::saturating_add),
                            Builtin::Max => vals.max().unwrap_or(0),
                            _ => vals.min().unwrap_or(0),
                        };
                        out.push(r);
                    }
                }
            });
            ops::int_data(name, d, x.weak, &out)?
        }
    };
    let mut t = Tensor::new(shape, data);
    t.weak = x.weak;
    Ok(t)
}

/// The first of `n` numbers, at least one, that no other is `better` than, or `nan` if
/// one is a NaN. `0.0` and `-0.0` are equal, so the first of them stays (decision 302).
/// The standard library's `max` and `min` may give either, and do so by platform.
fn first_best<T: Copy + PartialOrd>(
    n: usize,
    nan: T,
    get: impl Fn(usize) -> T,
    better: impl Fn(T, T) -> bool,
) -> T {
    let mut best = get(0);
    for k in 0..n {
        let x = get(k);
        if x.partial_cmp(&x).is_none() {
            return nan;
        }
        if better(x, best) {
            best = x;
        }
    }
    best
}

/// The sum of `n` numbers, from the first to the last, and `0.0` if there are none
/// (decision 301). It starts from the first number, so a sum of nothing but `-0.0` is
/// `-0.0`. The standard library's `sum` of nothing is `-0.0`.
fn total<T>(n: usize, get: impl Fn(usize) -> T) -> T
where
    T: Copy + Default + std::ops::Add<Output = T>,
{
    if n == 0 {
        return T::default();
    }
    (1..n).fold(get(0), |sum, k| sum + get(k))
}

fn fold(func: Builtin, n: usize, get: impl Fn(usize) -> f64) -> f64 {
    match func {
        Builtin::Sum => total(n, get),
        Builtin::Mean => total(n, get) / n as f64,
        Builtin::Norm => total(n, |k| get(k) * get(k)).sqrt(),
        Builtin::Max => first_best(n, f64::NAN, get, |x, best| x > best),
        _ => first_best(n, f64::NAN, get, |x, best| x < best),
    }
}

fn fold32(func: Builtin, n: usize, get: impl Fn(usize) -> f32) -> f32 {
    match func {
        Builtin::Sum => total(n, get),
        Builtin::Mean => total(n, get) / n as f32,
        Builtin::Norm => total(n, |k| get(k) * get(k)).sqrt(),
        Builtin::Max => first_best(n, f32::NAN, get, |x, best| x > best),
        _ => first_best(n, f32::NAN, get, |x, best| x < best),
    }
}

/// `softmax` over `axis` (the last by default): `exp(x - max) / sum`.
fn softmax(x: &Tensor, axis: Option<usize>) -> Result<Tensor, Fail> {
    if x.shape().is_empty() {
        return Err(Fail::new("`softmax` needs a tensor of rank 1 or more"));
    }
    let a = axis.unwrap_or(x.rank() - 1);
    let (outer, n, inner, _) = split(x.shape(), Some(a));
    let at = |o: usize, k: usize, i: usize| o * n * inner + k * inner + i;
    let d = match x.dtype() {
        ElemType::Num(d) if is_float(d) => d,
        other => {
            return Err(Fail::new(format!(
                "`softmax` needs a float element type, but this is `{}`",
                other.as_str()
            )));
        }
    };
    let data = if d == Dtype::F64 {
        let v = x.values_f64();
        let mut out = vec![0.0f64; v.len()];
        for o in 0..outer {
            for i in 0..inner {
                let m = (0..n)
                    .map(|k| v[at(o, k, i)])
                    .fold(f64::NEG_INFINITY, f64::max);
                for k in 0..n {
                    out[at(o, k, i)] = math::exp64(v[at(o, k, i)] - m);
                }
                let s: f64 = (0..n).map(|k| out[at(o, k, i)]).sum();
                for k in 0..n {
                    out[at(o, k, i)] /= s;
                }
            }
        }
        Data::F64(out)
    } else {
        let v = x.values_f32();
        let mut out = vec![0.0f32; v.len()];
        for o in 0..outer {
            for i in 0..inner {
                let m = (0..n)
                    .map(|k| v[at(o, k, i)])
                    .fold(f32::NEG_INFINITY, f32::max);
                for k in 0..n {
                    out[at(o, k, i)] = math::exp32(v[at(o, k, i)] - m);
                }
                let s: f32 = (0..n).map(|k| out[at(o, k, i)]).sum();
                for k in 0..n {
                    out[at(o, k, i)] /= s;
                }
            }
        }
        Data::from_f32(d, out)
    };
    let mut t = Tensor::new(x.shape().to_vec(), data);
    t.weak = x.weak;
    Ok(t)
}

/// The mean over positions of `logsumexp(row) - row[target]`: logits
/// `[..S, C]` (a float type), targets `[..S]` (an integer type, each in
/// `0..C`). An `f32` whatever the logits' type.
fn cross_entropy(logits: &Tensor, targets: &Tensor) -> Result<Tensor, Fail> {
    let d = match logits.dtype() {
        ElemType::Num(d) if is_float(d) => d,
        other => {
            return Err(Fail::new(format!(
                "`cross_entropy` needs float logits, but these are `{}`",
                other.as_str()
            )));
        }
    };
    if !targets.is_int() {
        return Err(Fail::new(format!(
            "`cross_entropy` needs integer targets, but these are `{}`",
            tensor_type_text(targets)
        )));
    }
    let r = logits.rank();
    if r == 0 || logits.shape()[..r - 1] != targets.shape()[..] {
        return Err(Fail::new(format!(
            "the shapes of `cross_entropy` don't match: logits {} and targets {}",
            shape_text(logits.shape()),
            shape_text(targets.shape())
        ))
        .hint("the logits have one more dimension than the targets: the classes"));
    }
    let c = logits.shape()[r - 1];
    let positions = targets.len();
    if positions == 0 || c == 0 {
        return Err(Fail::new(
            "`cross_entropy` of no positions or no classes has no value",
        ));
    }
    let mut ts = Vec::with_capacity(positions);
    with_tensor_elements!(read = targets.i128_at; {
        for p in 0..positions {
            let t = read(p);
            let Some(t) = usize::try_from(t).ok().filter(|t| *t < c) else {
                return Err(Fail::new(format!(
                    "target {t} is out of range for {c} classes (at position {p})"
                )));
            };
            ts.push(t);
        }
    });
    let v = logits.values_f64();
    let loss = if d == Dtype::F64 {
        cross_entropy_f64(&v, &ts, c) as f32
    } else {
        let mut total32 = 0.0f32;
        for (p, &t) in ts.iter().enumerate() {
            let row32: Vec<f32> = v[p * c..(p + 1) * c].iter().map(|x| *x as f32).collect();
            let m = row32.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let lse = m + math::log32(row32.iter().map(|x| math::exp32(x - m)).sum());
            total32 += lse - row32[t];
        }
        total32 / positions as f32
    };
    Ok(Tensor::scalar(Data::F32(vec![loss])))
}

/// `logsumexp(row) - row[t]`, in `f64`.
fn row_loss(row: &[f64], t: usize) -> f64 {
    let m = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    m + math::log64(row.iter().map(|x| math::exp64(x - m)).sum()) - row[t]
}

/// `cross_entropy` of `f64` logits (`P` rows of `c`) before its result is
/// rounded to `f32`: what the gradient checks differentiate (C22).
pub(crate) fn cross_entropy_f64(logits: &[f64], targets: &[usize], c: usize) -> f64 {
    let p = targets.len();
    let total: f64 = (0..p)
        .map(|q| row_loss(&logits[q * c..(q + 1) * c], targets[q]))
        .sum();
    total / p as f64
}

/// The gradient of `cross_entropy` with respect to its logits, times `g`:
/// `g (softmax(row) - onehot(target)) / P` for each row.
pub(crate) fn cross_entropy_grad(logits: &[f64], targets: &[usize], c: usize, g: f64) -> Vec<f64> {
    let p = targets.len();
    let mut out = vec![0.0; logits.len()];
    for q in 0..p {
        let row = &logits[q * c..(q + 1) * c];
        let m = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let e: Vec<f64> = row.iter().map(|x| math::exp64(x - m)).collect();
        let s: f64 = e.iter().sum();
        for k in 0..c {
            let onehot = if k == targets[q] { 1.0 } else { 0.0 };
            out[q * c + k] = g * (e[k] / s - onehot) / p as f64;
        }
    }
    out
}

/// `argmax(x)`: the flat index of the largest element; with `axis`, the
/// index along it for each position of the others. The first of ties wins,
/// and a NaN beats every number (the first NaN wins), as in `max` (C18).
fn argmax(x: &Tensor, axis: Option<usize>) -> Result<Tensor, Fail> {
    let (outer, n, inner, shape) = split(x.shape(), axis);
    if n == 0 {
        return Err(Fail::new("`argmax` of an empty tensor has no value"));
    }
    if x.dtype() == ElemType::Bool {
        return Err(Fail::new("`argmax` needs numbers, not `bool`"));
    }
    let out = if x.is_float() {
        with_tensor_elements!(read = x.f64_at; {
            argmax_indices(outer, n, inner, read, |value, best| {
                !best.is_nan() && (value.is_nan() || value > best)
            })
        })
    } else {
        with_tensor_elements!(read = x.i128_at; {
            argmax_indices(outer, n, inner, read, |value, best| value > best)
        })
    };
    Ok(Tensor::new(shape, Data::I64(out)))
}

fn argmax_indices<T: Copy>(
    outer: usize,
    n: usize,
    inner: usize,
    read: impl Fn(usize) -> T,
    better: impl Fn(T, T) -> bool,
) -> Vec<i64> {
    let mut out = Vec::with_capacity(outer * inner);
    for o in 0..outer {
        for i in 0..inner {
            let at = |k: usize| o * n * inner + k * inner + i;
            let mut best_index = 0;
            let mut best = read(at(0));
            for k in 1..n {
                let value = read(at(k));
                if better(value, best) {
                    best_index = k;
                    best = value;
                }
            }
            out.push(i64::try_from(best_index).unwrap_or(i64::MAX));
        }
    }
    out
}

/// Row `tokens[…]` of `table` for each token: `[..S, D]`.
fn embed(table: &Tensor, tokens: &Tensor) -> Result<Tensor, Fail> {
    if table.rank() != 2 {
        return Err(Fail::new(format!(
            "`embed` needs a table of rank 2, not {}",
            shape_text(table.shape())
        )));
    }
    if !tokens.is_int() {
        return Err(Fail::new(format!(
            "`embed` needs integer tokens, not `{}`",
            tensor_type_text(tokens)
        )));
    }
    if tokens.rank() + 1 > efe_parser::MAX_RANK {
        return Err(rank_limit(tokens.rank() + 1));
    }
    let (rows, d) = (table.shape()[0], table.shape()[1]);
    let mut starts = Vec::with_capacity(tokens.len());
    with_tensor_elements!(read = tokens.i128_at; {
        for p in 0..tokens.len() {
            let t = read(p);
            match usize::try_from(t).ok().filter(|t| *t < rows) {
                Some(t) => starts.push(t * d),
                None => {
                    return Err(Fail::new(format!(
                        "token {t} is out of range for an embedding table of {rows} rows"
                    )));
                }
            }
        }
    });
    let mut shape = tokens.shape().to_vec();
    shape.push(d);
    element_count(&shape)?;
    let data = table.data().try_gather_blocks(&starts, d, &shape)?;
    Ok(Tensor::new(shape, data))
}

/// `x` with dimensions `axes` (the last two by default) swapped.
fn transpose(x: &Tensor, axes: Option<(usize, usize)>) -> Result<Tensor, Fail> {
    let (indices, shape) = transpose_indices(x.shape(), axes)?;
    let mut t = Tensor::new(shape, x.data().gather(&indices));
    t.weak = x.weak;
    Ok(t)
}

/// For each position of `transpose`'s result, the source position, and the
/// result's shape. The tape scatters back through the same list.
pub(crate) fn transpose_indices(
    shape: &[usize],
    axes: Option<(usize, usize)>,
) -> Result<(Vec<usize>, Vec<usize>), Fail> {
    let r = shape.len();
    let (a, b) = match axes {
        Some(ab) => ab,
        None if r >= 2 => (r - 2, r - 1),
        None => {
            return Err(Fail::new(format!(
                "`transpose` needs a tensor of rank 2 or more, not {}",
                shape_text(shape)
            )));
        }
    };
    let mut out = shape.to_vec();
    out.swap(a, b);
    let mut strides = vec![1usize; r];
    for d in (0..r.saturating_sub(1)).rev() {
        strides[d] = strides[d + 1] * shape[d + 1];
    }
    let mut perm_strides = strides.clone();
    perm_strides.swap(a, b);
    let n: usize = shape.iter().product();
    let mut indices = Vec::with_capacity(n);
    let mut idx = vec![0usize; r];
    for _ in 0..n {
        indices.push(idx.iter().zip(&perm_strides).map(|(i, s)| i * s).sum());
        for d in (0..r).rev() {
            idx[d] += 1;
            if idx[d] < out[d] {
                break;
            }
            idx[d] = 0;
        }
    }
    Ok((indices, out))
}

/// `x` stretched to `target`: dimensions line up from the right, and only a
/// size of 1 stretches; leading dimensions may be added.
fn expand(x: &Tensor, target: &[usize]) -> Result<Tensor, Fail> {
    let indices = expand_indices(x.shape(), target)?;
    let mut t = Tensor::new(target.to_vec(), x.data().try_gather(&indices, target)?);
    t.weak = x.weak;
    Ok(t)
}

/// For each position of `expand`'s result, the source position. The tape
/// scatters back through the same list, adding where a size of 1 stretched.
pub(crate) fn expand_indices(shape: &[usize], target: &[usize]) -> Result<Vec<usize>, Fail> {
    let (r, rt) = (shape.len(), target.len());
    let bad = || {
        Fail::new(format!(
            "`expand` can't stretch {} to {}: only a size of 1 stretches",
            shape_text(shape),
            shape_text(target)
        ))
    };
    if r > rt {
        return Err(bad());
    }
    let offset = rt - r;
    for (d, &s) in shape.iter().enumerate() {
        if s != target[offset + d] && s != 1 {
            return Err(bad());
        }
    }
    let mut src_strides = vec![0usize; rt];
    let mut stride = 1usize;
    for d in (0..r).rev() {
        src_strides[offset + d] = if shape[d] == 1 { 0 } else { stride };
        stride *= shape[d];
    }
    let n = element_count(target)?;
    let mut indices: Vec<usize> = try_vec_with_capacity(n, target)?;
    let mut idx = vec![0usize; rt];
    for _ in 0..n {
        indices.push(idx.iter().zip(&src_strides).map(|(i, s)| i * s).sum());
        for d in (0..rt).rev() {
            idx[d] += 1;
            if idx[d] < target[d] {
                break;
            }
            idx[d] = 0;
        }
    }
    Ok(indices)
}

/// `normal(sizes…, mean:, std:)` and `uniform(sizes…, low:, high:)`.
fn random(c: &Call<'_>, rng: &mut Rng) -> Result<Tensor, Fail> {
    let name = c.func.name();
    let shape = sizes(c.args, name)?;
    let n = element_count(&shape)?;
    let (dtype, weak) = float_result(c.dtype);
    let ElemType::Num(d) = dtype else {
        return Err(Fail::new(format!("`{name}` makes floats, not `bool`")));
    };
    if !is_float(d) {
        let (lo, hi) = int_range(d);
        return Err(Fail::new(format!(
            "`{name}` makes floats, not `{}` ({lo} to {hi})",
            d.as_str()
        )));
    }
    let wide = d == Dtype::F64 && !weak;
    // The size comes from the program, so running out of memory is an error.
    let mut v: Vec<f64> = try_vec_with_capacity(n, &shape)?;
    if c.func == Builtin::Normal {
        let mean = option(c.options, BuiltinOpt::Mean, 0.0, name)?;
        let std = option(c.options, BuiltinOpt::Std, 1.0, name)?;
        v.extend((0..n).map(|_| {
            let z = mean + std * rng.normal(wide);
            if wide { z } else { f64::from(z as f32) }
        }));
    } else {
        let low = option(c.options, BuiltinOpt::Low, 0.0, name)?;
        let high = option(c.options, BuiltinOpt::High, 1.0, name)?;
        v.extend((0..n).map(|_| {
            let u = low + (high - low) * rng.unit(wide);
            if wide { u } else { f64::from(u as f32) }
        }));
    }
    let mut t = Tensor::new(shape, Data::from_f64(d, v));
    t.weak = weak;
    Ok(t)
}

/// The `str` argument of a text built-in.
fn text_arg(args: &[Value], name: &str) -> Result<std::rc::Rc<String>, Fail> {
    match args.first() {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(other) => Err(Fail::new(format!(
            "`{name}` takes a `str`, not `{}`",
            crate::value::type_text(other, &|_| "a struct".to_owned())
        ))),
        None => Err(Fail::new(format!(
            "internal error: `{name}` without its argument"
        ))),
    }
}

/// The bytes of a `u8` row, for `from_utf8` and `from_utf8_lossy`.
fn byte_row(args: &[Value], name: &str) -> Result<Vec<u8>, Fail> {
    let t = tensor(args, 0, name)?;
    match (&*t.data(), t.rank()) {
        (Data::U8(v), 1) => Ok(v.clone()),
        _ => Err(Fail::new(format!(
            "`{name}` takes a `tensor[u8; _]`, not `{}`",
            tensor_type_text(t)
        ))),
    }
}

/// `bytes` as text, if they are valid UTF-8 (decision 109); otherwise an
/// error naming the offset of the first bad byte.
fn utf8(bytes: Vec<u8>) -> Result<String, Fail> {
    String::from_utf8(bytes).map_err(|e| {
        let at = e.utf8_error().valid_up_to();
        let byte = e.as_bytes().get(at).copied().unwrap_or(0);
        let what = match e.utf8_error().error_len() {
            Some(_) => "doesn't start or continue a character there",
            None => "starts a character the bytes end before finishing",
        };
        Fail::new(format!(
            "the bytes aren't valid UTF-8: byte {at} (0x{byte:02X}) {what}"
        ))
        .hint("`from_utf8_lossy(b)` replaces each bad part with U+FFFD")
    })
}

/// A tensor that would have `n` dimensions, past the limit (decision 194).
pub(crate) fn rank_limit(n: usize) -> Fail {
    Fail::new(format!(
        "a tensor has at most {} dimensions, and this one would have {n}",
        efe_parser::MAX_RANK
    ))
}

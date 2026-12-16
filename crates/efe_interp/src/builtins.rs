//! The built-in functions, matching their checked signatures and the
//! documented rules (README, "Built-ins").
//!
//! Floats compute in `f32` (`f64` for `f64`) and round to their type; an
//! `axis:` counts from the end when negative. `print` and `grad` are ops of
//! their own, and `norm` of a layer was expanded when the program was
//! lowered.
//!
//! - `gelu` is the tanh approximation (C17), as in GPT-2 and PyTorch's
//!   `approximate="tanh"`: `0.5 x (1 + tanh(sqrt(2/π) (x + 0.044715 x³)))`.
//!   `std` has no `erf`.
//! - `softmax` subtracts each slice's maximum before `exp`, so large logits
//!   don't overflow; `cross_entropy` uses the same log-sum-exp.
//! - `max`, `min`, `maximum` and `minimum` give NaN when a NaN takes part.

use efe_ir::{Builtin, BuiltinOpt};
use efe_parser::{Dtype, ElemType};

use crate::error::Fail;
use crate::ops;
use crate::rng::Rng;
use crate::value::{
    Data, Tensor, Value, element_count, int_range, is_float, shape_text, tensor_type_text,
    try_vec_with_capacity,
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
    let out = match c.func {
        Builtin::Exp => map_float(t(0)?, name, f32::exp, f64::exp)?,
        Builtin::Log => map_float(t(0)?, name, f32::ln, f64::ln)?,
        Builtin::Sqrt => map_float(t(0)?, name, f32::sqrt, f64::sqrt)?,
        Builtin::Sin => map_float(t(0)?, name, f32::sin, f64::sin)?,
        Builtin::Cos => map_float(t(0)?, name, f32::cos, f64::cos)?,
        Builtin::Tanh => map_float(t(0)?, name, f32::tanh, f64::tanh)?,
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
            |x| 1.0 / (1.0 + (-x).exp()),
            |x| 1.0 / (1.0 + (-x).exp()),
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
            let mut out = Tensor::new(x.shape.clone(), Data::filled(x.dtype(), x.len(), one));
            out.weak = x.weak;
            out
        }
        Builtin::Finite => {
            let x = t(0)?;
            let v = (0..x.len())
                .map(|i| !x.is_float() || x.data.f64_at(i).is_finite())
                .collect();
            Tensor::new(x.shape.clone(), Data::Bool(v))
        }
        Builtin::CrossEntropy => cross_entropy(t(0)?, t(1)?)?,
        Builtin::Embed => embed(t(0)?, t(1)?)?,
        Builtin::Unembed => {
            let table = transpose(t(1)?, None)?;
            ops::matmul(t(0)?, &table)?
        }
        Builtin::Batch => {
            return Err(Fail::new(
                "`batch` has no data source yet: it stands in for training data in the sample programs",
            ));
        }
        Builtin::Parameters => {
            return Err(Fail::new(
                "`parameters` isn't supported: a layer's gradient has the layer's own type",
            )
            .hint("take the gradient with respect to the layer, as in `grad(loss, wrt: model)`"));
        }
        Builtin::Len => {
            let x = t(0)?;
            if x.shape.is_empty() {
                return Err(Fail::new(
                    "`len` needs a tensor of rank 1 or more, not a scalar",
                ));
            }
            let a = axis(c.options, x.rank(), name)?.unwrap_or(0);
            Tensor::i64(i64::try_from(x.shape[a]).unwrap_or(i64::MAX))
        }
        Builtin::Transpose => {
            let x = t(0)?;
            let axes = if c.args.len() >= 3 {
                let a = position(int(&c.args[1], name)?, x.rank(), name)?;
                let b = position(int(&c.args[2], name)?, x.rank(), name)?;
                Some((a, b))
            } else {
                None
            };
            transpose(x, axes)?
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
                    shape_text(&x.shape),
                    x.len()
                )));
            }
            Tensor {
                shape,
                data: x.data.clone(),
                weak: x.weak,
            }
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
    f32fn: fn(f32) -> f32,
    f64fn: fn(f64) -> f64,
) -> Result<Tensor, Fail> {
    let data = match x.dtype() {
        ElemType::Num(Dtype::F64) => Data::F64(x.data.as_f64().iter().map(|v| f64fn(*v)).collect()),
        ElemType::Num(d) if is_float(d) => {
            Data::from_f32(d, x.data.as_f32().iter().map(|v| f32fn(*v)).collect())
        }
        other => {
            return Err(Fail::new(format!(
                "`{name}` needs a float element type, but this is `{}`",
                other.as_str()
            ))
            .hint("convert, as in `f32(x)`"));
        }
    };
    let mut t = Tensor::new(x.shape.clone(), data);
    t.weak = x.weak;
    Ok(t)
}

fn gelu32(x: f32) -> f32 {
    let c = (2.0 / std::f32::consts::PI).sqrt();
    0.5 * x * (1.0 + (c * (x + 0.044_715 * x * x * x)).tanh())
}

fn gelu64(x: f64) -> f64 {
    let c = (2.0 / std::f64::consts::PI).sqrt();
    0.5 * x * (1.0 + (c * (x + 0.044_715 * x * x * x)).tanh())
}

fn abs(x: &Tensor) -> Result<Tensor, Fail> {
    match x.dtype() {
        ElemType::Num(d) if !is_float(d) => {
            let v: Vec<i128> = (0..x.len()).map(|i| x.data.i128_at(i).abs()).collect();
            let data = Data::from_i128(d, &v).map_err(|bad| ops::overflow("abs", bad, d))?;
            let mut t = Tensor::new(x.shape.clone(), data);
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

fn extremum(func: Builtin, a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    let name = func.name();
    let shape = ops::broadcast(name, &a.shape, &b.shape)?;
    let (dt, weak) = ops::common_dtype(name, a, b)?;
    let (a, b) = (ops::settle(a, dt, weak)?, ops::settle(b, dt, weak)?);
    let (a, b) = (a.as_ref(), b.as_ref());
    let max = func == Builtin::Maximum;
    let n: usize = shape.iter().product();
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let pick = |x: f64, y: f64| {
        if x.is_nan() || y.is_nan() {
            f64::NAN
        } else if (x >= y) == max {
            x
        } else {
            y
        }
    };
    let data = match dt {
        ElemType::Num(d) if is_float(d) => {
            let v: Vec<f64> = (0..n)
                .map(|i| pick(a.data.f64_at(i % la), b.data.f64_at(i % lb)))
                .collect();
            Data::from_f64(d, v)
        }
        ElemType::Num(d) => {
            let v: Vec<i128> = (0..n)
                .map(|i| {
                    let (x, y) = (a.data.i128_at(i % la), b.data.i128_at(i % lb));
                    if max { x.max(y) } else { x.min(y) }
                })
                .collect();
            Data::from_i128(d, &v).map_err(|bad| ops::overflow(name, bad, d))?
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
    let (outer, n, inner, shape) = split(&x.shape, axis);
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
            let vals = x.data.as_f64();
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
            for o in 0..outer {
                for i in 0..inner {
                    let vals = (0..n).map(|k| x.data.i128_at(at(o, k, i)));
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
            Data::from_i128(d, &out).map_err(|bad| ops::overflow(name, bad, d))?
        }
    };
    let mut t = Tensor::new(shape, data);
    t.weak = x.weak;
    Ok(t)
}

fn fold(func: Builtin, n: usize, get: impl Fn(usize) -> f64) -> f64 {
    match func {
        Builtin::Sum => (0..n).map(&get).sum(),
        Builtin::Mean => (0..n).map(&get).sum::<f64>() / n as f64,
        Builtin::Norm => (0..n).map(|k| get(k) * get(k)).sum::<f64>().sqrt(),
        Builtin::Max => (0..n).map(&get).fold(f64::NEG_INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.max(b)
            }
        }),
        _ => (0..n).map(&get).fold(f64::INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.min(b)
            }
        }),
    }
}

fn fold32(func: Builtin, n: usize, get: impl Fn(usize) -> f32) -> f32 {
    match func {
        Builtin::Sum => (0..n).map(&get).sum(),
        Builtin::Mean => (0..n).map(&get).sum::<f32>() / n as f32,
        Builtin::Norm => (0..n).map(|k| get(k) * get(k)).sum::<f32>().sqrt(),
        Builtin::Max => (0..n).map(&get).fold(f32::NEG_INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f32::NAN
            } else {
                a.max(b)
            }
        }),
        _ => (0..n).map(&get).fold(f32::INFINITY, |a, b| {
            if a.is_nan() || b.is_nan() {
                f32::NAN
            } else {
                a.min(b)
            }
        }),
    }
}

/// `softmax` over `axis` (the last by default): `exp(x - max) / sum`.
fn softmax(x: &Tensor, axis: Option<usize>) -> Result<Tensor, Fail> {
    if x.shape.is_empty() {
        return Err(Fail::new("`softmax` needs a tensor of rank 1 or more"));
    }
    let a = axis.unwrap_or(x.rank() - 1);
    let (outer, n, inner, _) = split(&x.shape, Some(a));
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
        let v = x.data.as_f64();
        let mut out = vec![0.0f64; v.len()];
        for o in 0..outer {
            for i in 0..inner {
                let m = (0..n)
                    .map(|k| v[at(o, k, i)])
                    .fold(f64::NEG_INFINITY, f64::max);
                let s: f64 = (0..n).map(|k| (v[at(o, k, i)] - m).exp()).sum();
                for k in 0..n {
                    out[at(o, k, i)] = (v[at(o, k, i)] - m).exp() / s;
                }
            }
        }
        Data::F64(out)
    } else {
        let v = x.data.as_f32();
        let mut out = vec![0.0f32; v.len()];
        for o in 0..outer {
            for i in 0..inner {
                let m = (0..n)
                    .map(|k| v[at(o, k, i)])
                    .fold(f32::NEG_INFINITY, f32::max);
                let s: f32 = (0..n).map(|k| (v[at(o, k, i)] - m).exp()).sum();
                for k in 0..n {
                    out[at(o, k, i)] = (v[at(o, k, i)] - m).exp() / s;
                }
            }
        }
        Data::from_f32(d, out)
    };
    let mut t = Tensor::new(x.shape.clone(), data);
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
    if r == 0 || logits.shape[..r - 1] != targets.shape[..] {
        return Err(Fail::new(format!(
            "the shapes of `cross_entropy` don't match: logits {} and targets {}",
            shape_text(&logits.shape),
            shape_text(&targets.shape)
        ))
        .hint("the logits have one more dimension than the targets: the classes"));
    }
    let c = logits.shape[r - 1];
    let positions = targets.len();
    if positions == 0 || c == 0 {
        return Err(Fail::new(
            "`cross_entropy` of no positions or no classes has no value",
        ));
    }
    let v = logits.data.as_f64();
    let mut total = 0.0f64;
    let mut total32 = 0.0f32;
    for p in 0..positions {
        let t = targets.data.i128_at(p);
        let Some(t) = usize::try_from(t).ok().filter(|t| *t < c) else {
            return Err(Fail::new(format!(
                "target {t} is out of range for {c} classes (at position {p})"
            )));
        };
        let row = &v[p * c..(p + 1) * c];
        if d == Dtype::F64 {
            let m = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let lse = m + row.iter().map(|x| (x - m).exp()).sum::<f64>().ln();
            total += lse - row[t];
        } else {
            let row32: Vec<f32> = row.iter().map(|x| *x as f32).collect();
            let m = row32.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let lse = m + row32.iter().map(|x| (x - m).exp()).sum::<f32>().ln();
            total32 += lse - row32[t];
        }
    }
    let loss = if d == Dtype::F64 {
        (total / positions as f64) as f32
    } else {
        total32 / positions as f32
    };
    Ok(Tensor::scalar(Data::F32(vec![loss])))
}

/// Row `tokens[…]` of `table` for each token: `[..S, D]`.
fn embed(table: &Tensor, tokens: &Tensor) -> Result<Tensor, Fail> {
    if table.rank() != 2 {
        return Err(Fail::new(format!(
            "`embed` needs a table of rank 2, not {}",
            shape_text(&table.shape)
        )));
    }
    if !tokens.is_int() {
        return Err(Fail::new(format!(
            "`embed` needs integer tokens, not `{}`",
            tensor_type_text(tokens)
        )));
    }
    let (rows, d) = (table.shape[0], table.shape[1]);
    let mut starts = Vec::with_capacity(tokens.len());
    for p in 0..tokens.len() {
        let t = tokens.data.i128_at(p);
        match usize::try_from(t).ok().filter(|t| *t < rows) {
            Some(t) => starts.push(t * d),
            None => {
                return Err(Fail::new(format!(
                    "token {t} is out of range for an embedding table of {rows} rows"
                )));
            }
        }
    }
    let mut shape = tokens.shape.clone();
    shape.push(d);
    element_count(&shape)?;
    let data = table.data.try_gather_blocks(&starts, d, &shape)?;
    Ok(Tensor::new(shape, data))
}

/// `x` with dimensions `axes` (the last two by default) swapped.
fn transpose(x: &Tensor, axes: Option<(usize, usize)>) -> Result<Tensor, Fail> {
    let r = x.rank();
    let (a, b) = match axes {
        Some(ab) => ab,
        None if r >= 2 => (r - 2, r - 1),
        None => {
            return Err(Fail::new(format!(
                "`transpose` needs a tensor of rank 2 or more, not {}",
                shape_text(&x.shape)
            )));
        }
    };
    let mut shape = x.shape.clone();
    shape.swap(a, b);
    let mut strides = vec![1usize; r];
    for d in (0..r.saturating_sub(1)).rev() {
        strides[d] = strides[d + 1] * x.shape[d + 1];
    }
    let mut perm_strides = strides.clone();
    perm_strides.swap(a, b);
    // For each position of the result, the source position.
    let n = x.len();
    let mut indices = Vec::with_capacity(n);
    let mut idx = vec![0usize; r];
    for _ in 0..n {
        indices.push(idx.iter().zip(&perm_strides).map(|(i, s)| i * s).sum());
        for d in (0..r).rev() {
            idx[d] += 1;
            if idx[d] < shape[d] {
                break;
            }
            idx[d] = 0;
        }
    }
    let mut t = Tensor::new(shape, x.data.gather(&indices));
    t.weak = x.weak;
    Ok(t)
}

/// `x` stretched to `target`: dimensions line up from the right, and only a
/// size of 1 stretches; leading dimensions may be added.
fn expand(x: &Tensor, target: &[usize]) -> Result<Tensor, Fail> {
    let (r, rt) = (x.rank(), target.len());
    let bad = || {
        Fail::new(format!(
            "`expand` can't stretch {} to {}: only a size of 1 stretches",
            shape_text(&x.shape),
            shape_text(target)
        ))
    };
    if r > rt {
        return Err(bad());
    }
    let offset = rt - r;
    for (d, &s) in x.shape.iter().enumerate() {
        if s != target[offset + d] && s != 1 {
            return Err(bad());
        }
    }
    let mut src_strides = vec![0usize; rt];
    let mut stride = 1usize;
    for d in (0..r).rev() {
        src_strides[offset + d] = if x.shape[d] == 1 { 0 } else { stride };
        stride *= x.shape[d];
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
    let mut t = Tensor::new(target.to_vec(), x.data.try_gather(&indices, target)?);
    t.weak = x.weak;
    Ok(t)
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

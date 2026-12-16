//! How `print` shows values (decision 70).
//!
//! - Arguments are separated by one space; a named argument prints as
//!   `name: value`; strings print without quotes; the line ends with `\n`.
//! - **Numbers.** An integer in decimal; a `bool` as `true` or `false`. A
//!   float as the shortest text that reads back to the same value in its own
//!   type: an `f32` or `f64` as Rust writes it (`0.1`, `1.0`, `1e-7`); a
//!   `bf16`, `f16` or FP8 value with the fewest significant digits that
//!   round back to it (a `bf16` 0.1, stored as 0.10009765625, prints `0.1`).
//!   NaN prints `NaN`, infinities `inf` and `-inf`.
//! - **Tensors** print as nested brackets, `[[1.0, 2.0], [3.0, 4.0]]`. Past
//!   1,000 elements every dimension longer than 6 shows its first and last 3
//!   entries around `...`, and the rows of a matrix (or deeper) go on lines
//!   of their own, as NumPy prints them.
//! - A weak value prints in the type it would take alone (`i64`, `f32`); a
//!   struct or layer as `Name(field: value, …)`; a range as `a..b`.

use efe_ir::Module;

use crate::round::{self, BF16, F8E4M3, F8E5M2, F16, Fmt};
use crate::value::{Data, Tensor, Value};

/// Past this many elements, a tensor is summarized.
const THRESHOLD: usize = 1000;
/// Entries shown at each end of a summarized dimension.
const EDGE: usize = 3;

/// One `print` line, without the final newline.
#[must_use]
pub fn print_line(items: &[(Option<&str>, &Value)], m: &Module) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|(label, v)| match label {
            Some(l) => format!("{l}: {}", value_text(v, m)),
            None => value_text(v, m),
        })
        .collect();
    parts.join(" ")
}

/// The text of one value.
#[must_use]
pub fn value_text(v: &Value, m: &Module) -> String {
    match v {
        Value::Tensor(t) => tensor_text(&t.settled()),
        Value::Str(s) => s.to_string(),
        Value::Struct(a) | Value::Layer(a) => {
            let names: Vec<String> = m
                .struct_of(a.def)
                .map(|s| s.fields.iter().map(|f| f.name.clone()).collect())
                .or_else(|| {
                    m.layer_of(a.def)
                        .map(|l| l.members.iter().map(|f| f.name.clone()).collect())
                })
                .unwrap_or_default();
            let fields: Vec<String> = a
                .fields
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let n = names.get(i).map_or("?", String::as_str);
                    format!("{n}: {}", value_text(f, m))
                })
                .collect();
            format!("{}({})", m.def_name(a.def), fields.join(", "))
        }
        Value::Range(a, b) => format!(
            "{}..{}",
            a.map(|x| x.to_string()).unwrap_or_default(),
            b.map(|x| x.to_string()).unwrap_or_default()
        ),
        Value::Unit => "()".to_owned(),
    }
}

/// The text of a tensor or scalar.
#[must_use]
pub fn tensor_text(t: &Tensor) -> String {
    if t.shape.is_empty() {
        return elem_text(&t.data, 0);
    }
    let mut strides = vec![1usize; t.shape.len()];
    for d in (0..t.shape.len().saturating_sub(1)).rev() {
        strides[d] = strides[d + 1] * t.shape[d + 1];
    }
    let mut out = String::new();
    let summarize = t.len() > THRESHOLD;
    write_dim(&mut out, t, &strides, 0, 0, summarize);
    out
}

fn write_dim(
    out: &mut String,
    t: &Tensor,
    strides: &[usize],
    dim: usize,
    offset: usize,
    summarize: bool,
) {
    let n = t.shape[dim];
    let last = dim + 1 == t.shape.len();
    let picks: Vec<Option<usize>> = if summarize && n > 2 * EDGE {
        (0..EDGE)
            .map(Some)
            .chain(std::iter::once(None))
            .chain((n - EDGE..n).map(Some))
            .collect()
    } else {
        (0..n).map(Some).collect()
    };
    let sep = if summarize && !last {
        format!(",\n{}", " ".repeat(dim + 1))
    } else {
        ", ".to_owned()
    };
    out.push('[');
    for (k, pick) in picks.iter().enumerate() {
        if k > 0 {
            out.push_str(&sep);
        }
        match pick {
            None => out.push_str("..."),
            Some(i) if last => out.push_str(&elem_text(&t.data, offset + i)),
            Some(i) => write_dim(
                out,
                t,
                strides,
                dim + 1,
                offset + i * strides[dim],
                summarize,
            ),
        }
    }
    out.push(']');
}

/// The text of element `i`.
#[must_use]
pub fn elem_text(d: &Data, i: usize) -> String {
    match d {
        Data::Bool(v) => v[i].to_string(),
        Data::F32(v) => special(f64::from(v[i])).unwrap_or_else(|| format!("{:?}", v[i])),
        Data::F64(v) => float_text(v[i]),
        Data::F16(v) => narrow_text(v[i], F16),
        Data::Bf16(v) => narrow_text(v[i], BF16),
        Data::F8E4M3(v) => narrow_text(u16::from(v[i]), F8E4M3),
        Data::F8E5M2(v) => narrow_text(u16::from(v[i]), F8E5M2),
        other => other.i128_at(i).to_string(),
    }
}

/// An `f64`'s shortest round-trip text, as in messages.
#[must_use]
pub fn float_text(x: f64) -> String {
    special(x).unwrap_or_else(|| format!("{x:?}"))
}

fn special(x: f64) -> Option<String> {
    if x.is_nan() {
        Some("NaN".to_owned())
    } else if x.is_infinite() {
        Some(if x > 0.0 { "inf" } else { "-inf" }.to_owned())
    } else {
        None
    }
}

/// The shortest decimal that rounds back to `code` in `fmt`.
fn narrow_text(code: u16, fmt: Fmt) -> String {
    let v = round::decode(code, fmt);
    if let Some(s) = special(v) {
        return s;
    }
    for digits in 1..=17 {
        let s = format!("{:.*e}", digits - 1, v);
        if let Ok(back) = s.parse::<f64>() {
            if round::encode(back, fmt) == code {
                // A decimal of so few digits is the shortest text of its own
                // `f64`, which Rust writes plainly.
                return format!("{back:?}");
            }
        }
    }
    format!("{v:?}")
}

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

use efe_check::fmt::{Kind, Radix};
use efe_parser::{Dtype, ElemType};

use crate::error::Fail;
use crate::round::{self, BF16, F8E4M3, F8E5M2, F16, Fmt};
use crate::value::{Data, Tensor, Value};

/// Past this many elements, a tensor is summarized.
const THRESHOLD: usize = 1000;
/// Entries shown at each end of a summarized dimension.
const EDGE: usize = 3;

/// One `print` line, without the final newline.
///
/// # Errors
///
/// A part that moved out: see [`value_text`].
pub fn print_line(items: &[(Option<&str>, &Value)], m: &Module) -> Result<String, Fail> {
    let mut parts = Vec::with_capacity(items.len());
    for (label, v) in items {
        let text = value_text(v, m)?;
        parts.push(match label {
            Some(l) => format!("{l}: {text}"),
            None => text,
        });
    }
    Ok(parts.join(" "))
}

/// The text of one value. Structs print as they are built, `P(x: 1, y:
/// 2)`, and enums as theirs, `Shape.Circle(r: 2.0)` or `Shape.Empty`
/// (Stage G2). A `str` inside one prints quoted and escaped, as a literal
/// is written (`Q(s: "x, y")`, decision 182); a `str` on its own prints
/// raw. With a work list, not recursion: a list of any length prints in
/// constant stack (decision 145).
///
/// # Errors
///
/// A part that moved out has no text: an internal error, before anything is
/// written ([`Fail::moved`]).
pub fn value_text(v: &Value, m: &Module) -> Result<String, Fail> {
    value_text_at(v, m, false)
}

/// A value as it prints inside a record or a list: a `str` quoted and
/// escaped (decision 182), as an error names a map's key.
///
/// # Errors
///
/// As [`value_text`].
pub fn nested_text(v: &Value, m: &Module) -> Result<String, Fail> {
    value_text_at(v, m, true)
}

/// The rest of a list of packed numbers, after its `[`.
fn push_numbers(out: &mut String, numbers: &[impl std::fmt::Display]) {
    use std::fmt::Write;
    for (i, n) in numbers.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{n}");
    }
    out.push(']');
}

fn value_text_at(v: &Value, m: &Module, nested: bool) -> Result<String, Fail> {
    /// A piece still to write: a value, or text.
    enum Piece<'v> {
        /// A value, and whether it sits inside another.
        Value(&'v Value, bool),
        Text(String),
    }
    let mut out = String::new();
    let mut work = vec![Piece::Value(v, nested)];
    while let Some(piece) = work.pop() {
        let (v, inside) = match piece {
            Piece::Text(t) => {
                out.push_str(&t);
                continue;
            }
            Piece::Value(v, inside) => (v, inside),
        };
        let (head, names, fields): (String, Vec<String>, &[Value]) = match v {
            Value::Tensor(t) => {
                out.push_str(&tensor_text(&t.settled()));
                continue;
            }
            Value::Str(s) if inside => {
                out.push('"');
                out.push_str(&efe_lexer::escape(s));
                out.push('"');
                continue;
            }
            Value::Str(s) => {
                out.push_str(s);
                continue;
            }
            Value::Range(bounds) => {
                let (a, b) = (bounds.start, bounds.end);
                out.push_str(&format!(
                    "{}..{}",
                    a.map(|x| x.to_string()).unwrap_or_default(),
                    b.map(|x| x.to_string()).unwrap_or_default()
                ));
                continue;
            }
            Value::Unit => {
                out.push_str("()");
                continue;
            }
            // Refilled before any read, or the move analysis is wrong.
            Value::Moved(_) => return Err(Fail::moved()),
            // `[1, 2]`, `["a", "b"]`: items as inside a record (decision
            // 182), so a text item prints quoted.
            Value::List(l) => {
                use crate::value::list::Items;
                out.push('[');
                let items = match &l.items {
                    Items::Values(values) => values,
                    Items::I64(numbers) => {
                        push_numbers(&mut out, numbers);
                        continue;
                    }
                    Items::U8(numbers) => {
                        push_numbers(&mut out, numbers);
                        continue;
                    }
                };
                work.push(Piece::Text("]".to_owned()));
                for (i, item) in items.iter().enumerate().rev() {
                    work.push(Piece::Value(item, true));
                    if i > 0 {
                        work.push(Piece::Text(", ".to_owned()));
                    }
                }
                continue;
            }
            // `["a": 1, "b": 2]` in insertion order, `[:]` when empty, text
            // quoted as inside a record (decision 202).
            Value::Map(map) => {
                if map.is_empty() {
                    out.push_str("[:]");
                    continue;
                }
                out.push('[');
                work.push(Piece::Text("]".to_owned()));
                let entries: Vec<(&Value, &Value)> = map.iter().collect();
                for (i, (k, v)) in entries.into_iter().enumerate().rev() {
                    work.push(Piece::Value(v, true));
                    work.push(Piece::Text(": ".to_owned()));
                    work.push(Piece::Value(k, true));
                    if i > 0 {
                        work.push(Piece::Text(", ".to_owned()));
                    }
                }
                continue;
            }
            Value::Struct(a) | Value::Layer(a) => {
                let names = m
                    .struct_of(a.def)
                    .map(|s| s.fields.iter().map(|f| f.name.clone()).collect())
                    .or_else(|| {
                        m.layer_of(a.def)
                            .map(|l| l.members.iter().map(|f| f.name.clone()).collect())
                    })
                    .unwrap_or_default();
                (m.def_name(a.def).to_owned(), names, &a.fields)
            }
            Value::Enum(e) => {
                let layout = m.enum_of(e.def);
                let variant = layout.and_then(|l| l.variants.get(e.variant as usize));
                let head = format!(
                    "{}.{}",
                    m.def_name(e.def),
                    variant.map_or("?", |v| v.name.as_str())
                );
                if e.fields.is_empty() {
                    out.push_str(&head);
                    continue;
                }
                let names = variant
                    .map(|v| v.fields.iter().map(|f| f.name.clone()).collect())
                    .unwrap_or_default();
                (head, names, &e.fields)
            }
        };
        out.push_str(&head);
        out.push('(');
        work.push(Piece::Text(")".to_owned()));
        for (i, f) in fields.iter().enumerate().rev() {
            work.push(Piece::Value(f, true));
            let n = names.get(i).map_or("?", String::as_str);
            let sep = if i == 0 { "" } else { ", " };
            work.push(Piece::Text(format!("{sep}{n}: ")));
        }
    }
    Ok(out)
}

/// The text of a tensor or scalar.
#[must_use]
pub fn tensor_text(t: &Tensor) -> String {
    if t.shape().is_empty() {
        return elem_text(&t.data(), 0);
    }
    let mut strides = vec![1usize; t.shape().len()];
    for d in (0..t.shape().len().saturating_sub(1)).rev() {
        strides[d] = strides[d + 1] * t.shape()[d + 1];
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
    let n = t.shape()[dim];
    let last = dim + 1 == t.shape().len();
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
            Some(i) if last => out.push_str(&elem_text(&t.data(), offset + i)),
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

// ----- Text from values: `str(x)` and interpolation (decisions 108, 112) -----

/// `str(x)`: the text `print` shows for one value (a number, a `bool`, a
/// `str` itself, and since Stage G3a an enum or a struct), so the two always
/// agree (decisions 108 and 177).
///
/// # Errors
///
/// A tensor of rank 1 or more, a layer or a range: `str` formats one value.
/// A `u8` row gets the hint to decode it with `from_utf8` (decision 109).
pub fn str_of(v: &Value, m: &Module) -> Result<String, Fail> {
    match v {
        // One routine for `print`, `str` and `f"{v}"`, so they always agree
        // (decision 175).
        Value::Str(_) | Value::Enum(_) | Value::Struct(_) | Value::List(_) | Value::Map(_) => {
            value_text(v, m)
        }
        Value::Tensor(t) if t.shape().is_empty() => value_text(v, m),
        other => {
            let shown = crate::value::type_text(other, &|d| m.def_name(d).to_owned());
            let fail = Fail::new(format!("`str` formats one value, not `{shown}`"));
            Err(match other {
                Value::Tensor(t) if t.rank() == 1 && t.dtype() == ElemType::Num(Dtype::U8) => {
                    fail.hint("decode bytes with `from_utf8(b)`")
                }
                _ => fail,
            })
        }
    }
}

/// One interpolated value, `{v}` or `{v:spec}` (decisions 112 and 123).
/// With no spec, `print`'s text of any value. With one, which the checker
/// has read and checked when it could, a scalar or a `str`: a float to
/// `.precision` digits, an integer in a radix (two's complement within its
/// type's width when negative, as in Rust), then padded to the width.
///
/// # Errors
///
/// A spec that can't be read, or that doesn't fit the value (only when the
/// value's type wasn't known while checking).
pub fn interpolate(v: &Value, spec: &str, m: &Module) -> Result<String, Fail> {
    if spec.is_empty() {
        return value_text(v, m);
    }
    let s = efe_check::fmt::parse(spec).map_err(Fail::new)?;
    let (kind, body) = match v {
        Value::Str(text) => (Kind::Text, text.to_string()),
        Value::Tensor(t) if t.shape().is_empty() => {
            let t = t.settled();
            match t.dtype() {
                ElemType::Bool => (Kind::Bool, elem_text(&t.data(), 0)),
                ElemType::Num(d) if crate::value::is_float(d) => {
                    let x = t.f64_at(0);
                    let body = match (s.precision, special(x)) {
                        (_, Some(text)) => text,
                        (Some(p), None) => format!("{x:.p$}"),
                        (None, None) => elem_text(&t.data(), 0),
                    };
                    (Kind::Float, body)
                }
                ElemType::Num(d) => (Kind::Int, int_text(t.i128_at(0), d, s.radix)),
            }
        }
        other => {
            let shown = crate::value::type_text(other, &|d| m.def_name(d).to_owned());
            return Err(Fail::new(format!(
                "a format spec applies to one value or a `str`, not `{shown}`"
            )));
        }
    };
    s.check(kind).map_err(Fail::new)?;
    Ok(s.pad(&body, matches!(kind, Kind::Int | Kind::Float)))
}

/// An integer in a radix: a negative one as its two's complement within
/// `d`'s width, as Rust writes `{:x}` of an `i8` -1 as `ff`.
fn int_text(v: i128, d: Dtype, radix: Option<Radix>) -> String {
    let Some(radix) = radix else {
        return v.to_string();
    };
    let bits = efe_check::bits::width(d).unwrap_or(64);
    #[allow(clippy::cast_sign_loss)]
    let u = (v as u128) & ((1_u128 << bits) - 1);
    match radix {
        Radix::Hex => format!("{u:x}"),
        Radix::UpperHex => format!("{u:X}"),
        Radix::Binary => format!("{u:b}"),
        Radix::Octal => format!("{u:o}"),
    }
}

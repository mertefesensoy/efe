//! `to_bits`, `<type>_from_bits` and the wrapping operations (decisions 285
//! to 288).
//!
//! # Bits
//!
//! A number's bits are read from its storage and never through another float
//! type: a conversion to `f64` and back makes a signalling NaN quiet, and
//! [`crate::round::decode`] keeps no NaN payload at all. So the sign of
//! `-0.0`, the infinities and every NaN pattern come out, and go back in,
//! exactly.
//!
//! # Wrapping
//!
//! The exact result modulo `2^w`, read back in the type of width `w`: two's
//! complement for a signed type. Both operands must first *be* values of that
//! type. A number of another type, a literal or a typed scalar beside a
//! tensor, is converted and must fit, so `wrapping_add(x, 300)` with a `u8`
//! `x` is an error and never 44. `+` needs no such rule: its result is
//! checked.

use efe_check::bits::{UNTYPED_BITS, bits_type, is_signed, no_bits, untyped_wrapping, width};
use efe_ir::Builtin;
use efe_parser::{Dtype, ElemType};

use crate::error::Fail;
use crate::ops;
use crate::value::{Data, Flags, Tensor, adopt, convert, tensor_type_text, with_tensor_elements};

/// The bits of each element of `x`, in the unsigned integer type of its
/// width. An unsigned `x` is its own bits.
pub fn to_bits(x: &Tensor) -> Result<Tensor, Fail> {
    let refused = |ty: &str, to: &str| {
        Err(Fail::new(no_bits(ty)).hint(format!("convert it first, as in `{to}(x)`")))
    };
    let d = match x.dtype() {
        ElemType::Bool => return refused("bool", "u8"),
        ElemType::Num(d) => d,
    };
    if x.weak {
        let typed = if x.is_float() { "1.5_f32" } else { "5_i64" };
        return Err(Fail::new(UNTYPED_BITS).hint(format!("write the type, as in `{typed}`")));
    }
    if bits_type(d).is_none() {
        return refused(d.as_str(), "i8");
    }
    let f = Flags::default();
    // A scalar without a shape or a mark: no vector.
    match x {
        Tensor::F32(v, _) => return Ok(Tensor::U32(v.to_bits(), f)),
        Tensor::F64(v, _) => return Ok(Tensor::U64(v.to_bits(), f)),
        Tensor::I64(v, _) => return Ok(Tensor::U64(u64::from_ne_bytes(v.to_ne_bytes()), f)),
        _ => {}
    }
    let data = match &*x.data() {
        Data::F16(v) | Data::Bf16(v) | Data::U16(v) => Data::U16(v.clone()),
        Data::F8E4M3(v) | Data::F8E5M2(v) | Data::U8(v) => Data::U8(v.clone()),
        Data::F32(v) => Data::U32(v.iter().map(|x| x.to_bits()).collect()),
        Data::F64(v) => Data::U64(v.iter().map(|x| x.to_bits()).collect()),
        Data::I8(v) => Data::U8(each(v, |x| u8::from_ne_bytes(x.to_ne_bytes()))),
        Data::I16(v) => Data::U16(each(v, |x| u16::from_ne_bytes(x.to_ne_bytes()))),
        Data::I32(v) => Data::U32(each(v, |x| u32::from_ne_bytes(x.to_ne_bytes()))),
        Data::I64(v) => Data::U64(each(v, |x| u64::from_ne_bytes(x.to_ne_bytes()))),
        Data::U32(v) => Data::U32(v.clone()),
        Data::U64(v) => Data::U64(v.clone()),
        Data::Bool(_) | Data::I4(_) => return Err(Fail::new("internal: `to_bits` of no bits")),
    };
    Ok(Tensor::new(x.shape().to_vec(), data))
}

fn each<A: Copy, B>(v: &[A], f: impl Fn(A) -> B) -> Vec<B> {
    v.iter().map(|x| f(*x)).collect()
}

/// `<to>_from_bits(x)`: each element's bits as a `to`. `x` holds unsigned
/// integers of `to`'s width; an untyped integer becomes one, and must fit.
pub fn from_bits(x: &Tensor, to: ElemType) -> Result<Tensor, Fail> {
    let (d, want) = match to {
        ElemType::Num(d) if bits_type(d).is_some_and(|u| u != d) => {
            (d, ElemType::Num(bits_type(d).unwrap_or(d)))
        }
        _ => return Err(Fail::new("internal error: `from_bits` without its type")),
    };
    let taken;
    let x = if x.weak && x.is_int() {
        taken = adopt(x, want)?;
        &taken
    } else {
        x
    };
    if x.dtype() != want {
        return Err(Fail::new(format!(
            "`{}_from_bits` needs a `{}`, not `{}`",
            d.as_str(),
            want.as_str(),
            tensor_type_text(x)
        )));
    }
    let f = Flags::default();
    match (x, d) {
        (Tensor::U32(v, _), Dtype::F32) => return Ok(Tensor::F32(f32::from_bits(*v), f)),
        (Tensor::U64(v, _), Dtype::F64) => return Ok(Tensor::F64(f64::from_bits(*v), f)),
        (Tensor::U64(v, _), Dtype::I64) => {
            return Ok(Tensor::I64(i64::from_ne_bytes(v.to_ne_bytes()), f));
        }
        _ => {}
    }
    let data = match (&*x.data(), d) {
        (Data::U16(v), Dtype::F16) => Data::F16(v.clone()),
        (Data::U16(v), Dtype::Bf16) => Data::Bf16(v.clone()),
        (Data::U8(v), Dtype::F8E4M3) => Data::F8E4M3(v.clone()),
        (Data::U8(v), Dtype::F8E5M2) => Data::F8E5M2(v.clone()),
        (Data::U32(v), Dtype::F32) => Data::F32(each(v, f32::from_bits)),
        (Data::U64(v), Dtype::F64) => Data::F64(each(v, f64::from_bits)),
        (Data::U8(v), Dtype::I8) => Data::I8(each(v, |x| i8::from_ne_bytes(x.to_ne_bytes()))),
        (Data::U16(v), Dtype::I16) => Data::I16(each(v, |x| i16::from_ne_bytes(x.to_ne_bytes()))),
        (Data::U32(v), Dtype::I32) => Data::I32(each(v, |x| i32::from_ne_bytes(x.to_ne_bytes()))),
        (Data::U64(v), Dtype::I64) => Data::I64(each(v, |x| i64::from_ne_bytes(x.to_ne_bytes()))),
        _ => return Err(Fail::new("internal error: `from_bits` of another width")),
    };
    Ok(Tensor::new(x.shape().to_vec(), data))
}

/// `a + b`, `a - b` or `a * b` on integers, modulo `2^width`.
pub fn wrapping(func: Builtin, a: &Tensor, b: &Tensor) -> Result<Tensor, Fail> {
    let f = Flags::default();
    // What a hash or a generator runs in its loop.
    if let (Tensor::U64(x, p), Tensor::U64(y, q)) = (a, b) {
        if !p.weak && !q.weak {
            return Ok(Tensor::U64(
                match func {
                    Builtin::WrappingAdd => x.wrapping_add(*y),
                    Builtin::WrappingSub => x.wrapping_sub(*y),
                    _ => x.wrapping_mul(*y),
                },
                f,
            ));
        }
    }
    let name = func.name();
    let shape = ops::broadcast(name, a.shape(), b.shape())?;
    for t in [a, b] {
        if !ops::is_integer(t.dtype()) {
            return Err(ops::not_integer(name, t));
        }
    }
    if a.weak && b.weak {
        return Err(Fail::new(untyped_wrapping(name)).hint("write the type of one, as in `5_u64`"));
    }
    let (dt, _) = ops::common_dtype(name, a, b)?;
    let ElemType::Num(d) = dt else {
        return Err(Fail::new("internal error: a wrapping operation on `bool`"));
    };
    let (ta, tb);
    let a = if a.dtype() == dt {
        a
    } else {
        ta = convert(a, dt)?;
        &ta
    };
    let b = if b.dtype() == dt {
        b
    } else {
        tb = convert(b, dt)?;
        &tb
    };
    let n: usize = shape.iter().product();
    let (la, lb) = (a.len().max(1), b.len().max(1));
    let v: Vec<i128> = with_tensor_elements!(left = a.i128_at, right = b.i128_at; {
        (0..n)
            .map(|i| {
                let (x, y) = (left(i % la), right(i % lb));
                // Modulo 2^128, which every width here divides.
                let r = match func {
                    Builtin::WrappingAdd => x.wrapping_add(y),
                    Builtin::WrappingSub => x.wrapping_sub(y),
                    _ => x.wrapping_mul(y),
                };
                wrap(r, d)
            })
            .collect()
    });
    let data = Data::from_i128(d, &v).map_err(|bad| ops::overflow(name, bad, d))?;
    Ok(Tensor::new(shape, data))
}

/// The low bits of `x`, as many as `d` has, read back as a `d`.
fn wrap(x: i128, d: Dtype) -> i128 {
    let w = width(d).unwrap_or(64);
    let low = x & ((1_i128 << w) - 1);
    if is_signed(d) && low >> (w - 1) == 1 {
        low - (1_i128 << w)
    } else {
        low
    }
}

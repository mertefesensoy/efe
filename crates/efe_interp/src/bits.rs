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

#[cfg(test)]
mod tests {
    use super::*;

    const FLOATS: [Dtype; 6] = [
        Dtype::F16,
        Dtype::Bf16,
        Dtype::F32,
        Dtype::F64,
        Dtype::F8E4M3,
        Dtype::F8E5M2,
    ];

    fn unsigned(d: Dtype, v: &[i128]) -> Data {
        Data::from_i128(bits_type(d).expect("has bits"), v).expect("in range")
    }

    /// The stored patterns of a float tensor, read from its `Data` alone.
    fn stored(d: &Data) -> Vec<u64> {
        match d {
            Data::F16(v) | Data::Bf16(v) => each(v, u64::from),
            Data::F8E4M3(v) | Data::F8E5M2(v) => each(v, u64::from),
            Data::F32(v) => each(v, |x| u64::from(x.to_bits())),
            Data::F64(v) => each(v, f64::to_bits),
            _ => panic!("not a float"),
        }
    }

    /// `from_bits` stores the pattern it was given, and `to_bits` reads the
    /// stored one: each direction alone, as a scalar and in a tensor.
    #[test]
    fn each_direction_keeps_the_stored_pattern() {
        for d in FLOATS {
            let patterns: Vec<u64> = match bits_type(d) {
                Some(Dtype::U8) => (0..=0xFF).collect(),
                Some(Dtype::U16) => (0..=0xFFFF).collect(),
                Some(Dtype::U32) => vec![0, 1, 0x8000_0000, 0x7F80_0001, 0xFFC1_2345, 0x3F80_0000],
                _ => vec![0, 1, 1 << 63, 0x7FF0_0000_0000_0001, 0xFFF8_0000_0001_2345],
            };
            let wide: Vec<i128> = each(&patterns, i128::from);
            let bits = Tensor::new(vec![wide.len()], unsigned(d, &wide));
            let floats = from_bits(&bits, ElemType::Num(d)).expect("floats");
            assert_eq!(floats.dtype(), ElemType::Num(d));
            assert_eq!(stored(&floats.data()), patterns, "{}", d.as_str());
            assert_eq!(to_bits(&floats).expect("bits"), bits, "{}", d.as_str());
            for (p, w) in patterns.iter().zip(&wide) {
                let one = Tensor::scalar(unsigned(d, &[*w]));
                let x = from_bits(&one, ElemType::Num(d)).expect("a float");
                assert_eq!(stored(&x.data()), [*p], "{}", d.as_str());
                assert_eq!(to_bits(&x).expect("bits"), one, "{}", d.as_str());
            }
        }
    }

    const FUNCS: [Builtin; 3] = [
        Builtin::WrappingAdd,
        Builtin::WrappingSub,
        Builtin::WrappingMul,
    ];

    /// Every pair of values of a narrow type, each operation: as scalars, and
    /// as a `[n, n]` tensor with an `[n]` one. `want` gives the answer.
    fn every_pair(d: Dtype, values: &[i128], want: impl Fn(Builtin, i128, i128) -> i128) {
        let n = values.len();
        let row = Tensor::new(vec![n], Data::from_i128(d, values).expect("in range"));
        let mut lefts = Vec::with_capacity(n * n);
        for &x in values {
            lefts.extend(std::iter::repeat_n(x, n));
        }
        let left = Tensor::new(vec![n, n], Data::from_i128(d, &lefts).expect("in range"));
        for f in FUNCS {
            let all = wrapping(f, &left, &row).expect("wraps");
            assert_eq!((all.shape(), all.dtype()), (&[n, n][..], ElemType::Num(d)));
            for (i, &x) in values.iter().enumerate() {
                for (j, &y) in values.iter().enumerate() {
                    let w = want(f, x, y);
                    assert_eq!(all.i128_at(i * n + j), w, "{} {x} {y}", f.name());
                    let (a, b) = (Tensor::integer(d, x), Tensor::integer(d, y));
                    let one = wrapping(f, &a.expect("fits"), &b.expect("fits")).expect("wraps");
                    assert_eq!(
                        one,
                        Tensor::integer(d, w).expect("fits"),
                        "{} {x} {y}",
                        f.name()
                    );
                }
            }
        }
    }

    macro_rules! rust_wraps {
        ($t:ty) => {
            |f: Builtin, x: i128, y: i128| {
                let (x, y) = (
                    <$t>::try_from(x).expect("fits"),
                    <$t>::try_from(y).expect("fits"),
                );
                i128::from(match f {
                    Builtin::WrappingAdd => x.wrapping_add(y),
                    Builtin::WrappingSub => x.wrapping_sub(y),
                    _ => x.wrapping_mul(y),
                })
            }
        };
    }

    #[test]
    fn wrapping_is_exhaustive_for_i4_i8_and_u8() {
        // Modulo 16, with the representative in -8..8 found by search.
        every_pair(Dtype::I4, &(-8..8).collect::<Vec<_>>(), |f, x, y| {
            let exact = match f {
                Builtin::WrappingAdd => x + y,
                Builtin::WrappingSub => x - y,
                _ => x * y,
            };
            (-8..8)
                .find(|r| (exact - r) % 16 == 0)
                .expect("one residue")
        });
        every_pair(Dtype::I8, &(-128..128).collect::<Vec<_>>(), rust_wraps!(i8));
        every_pair(Dtype::U8, &(0..256).collect::<Vec<_>>(), rust_wraps!(u8));
    }

    /// The wider types against Rust: the edges and random values, all pairs.
    #[test]
    fn wrapping_matches_rust_for_the_wider_types() {
        let mut state = 0x5EED_2026_1223_u64;
        let mut values = |lo: i128, hi: i128| {
            let mut v = vec![lo, lo + 1, 0, 1, 2, 3, hi / 2, hi / 2 + 1, hi - 1, hi];
            for i in 0..50 {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                // Every magnitude, not only large ones.
                let raw = i128::from(state ^ (state >> 31)) >> (i % 40);
                v.push(lo + raw.rem_euclid(hi - lo + 1));
            }
            v
        };
        macro_rules! check {
            ($($d:ident $t:ty),+) => {$(
                every_pair(
                    Dtype::$d,
                    &values(i128::from(<$t>::MIN), i128::from(<$t>::MAX)),
                    rust_wraps!($t),
                );
            )+};
        }
        check!(I16 i16, I32 i32, I64 i64, U16 u16, U32 u32, U64 u64);
    }
}

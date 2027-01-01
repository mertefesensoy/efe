//! Runtime values: tensors with bit-exact storage, structs, layers, strings,
//! ranges and `()`.
//!
//! - **Storage** ([`Data`]) has one variant per element type, so a `u8`
//!   image takes a byte per pixel and a `bf16` tensor two bytes per element
//!   (decision 59, C13).
//! - **Tensors** share their storage through an `Rc`; a write copies it only
//!   when it is shared (copy-on-write, C10).
//! - **Weak values** (C4) carry a flag: a literal or size no context typed.
//!   A weak integer is stored as `i64`, a weak float as `f64`, so it loses
//!   nothing before it meets the type it takes.

use std::cell::RefCell;
use std::rc::Rc;

use efe_parser::{Dtype, ElemType};
use efe_resolve::DefId;

use crate::carried::RtTy;
use crate::error::Fail;
use crate::misfits::Cache;
use crate::round::{self, BF16, F8E4M3, F8E5M2, F16};

/// A tensor's elements, one variant per element type.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)] // each variant holds the element type of its name
pub enum Data {
    Bool(Vec<bool>),
    I4(Vec<i8>),
    I8(Vec<i8>),
    I16(Vec<i16>),
    I32(Vec<i32>),
    I64(Vec<i64>),
    U8(Vec<u8>),
    U16(Vec<u16>),
    U32(Vec<u32>),
    U64(Vec<u64>),
    /// `f16` bit patterns.
    F16(Vec<u16>),
    /// `bf16` bit patterns.
    Bf16(Vec<u16>),
    F32(Vec<f32>),
    F64(Vec<f64>),
    /// `f8e4m3` bit patterns.
    F8E4M3(Vec<u8>),
    /// `f8e5m2` bit patterns.
    F8E5M2(Vec<u8>),
}

/// Applies `$body` to the vector inside any variant of a [`Data`].
macro_rules! each {
    ($data:expr, $v:ident => $body:expr) => {
        match $data {
            Data::Bool($v) => $body,
            Data::I4($v) => $body,
            Data::I8($v) => $body,
            Data::I16($v) => $body,
            Data::I32($v) => $body,
            Data::I64($v) => $body,
            Data::U8($v) => $body,
            Data::U16($v) => $body,
            Data::U32($v) => $body,
            Data::U64($v) => $body,
            Data::F16($v) => $body,
            Data::Bf16($v) => $body,
            Data::F32($v) => $body,
            Data::F64($v) => $body,
            Data::F8E4M3($v) => $body,
            Data::F8E5M2($v) => $body,
        }
    };
}

/// Builds the same variant as `$like` from `$body`, which sees the vector as
/// `$v` (and must give a vector of the same element type).
macro_rules! map_same {
    ($data:expr, $v:ident => $body:expr) => {
        match $data {
            Data::Bool($v) => Data::Bool($body),
            Data::I4($v) => Data::I4($body),
            Data::I8($v) => Data::I8($body),
            Data::I16($v) => Data::I16($body),
            Data::I32($v) => Data::I32($body),
            Data::I64($v) => Data::I64($body),
            Data::U8($v) => Data::U8($body),
            Data::U16($v) => Data::U16($body),
            Data::U32($v) => Data::U32($body),
            Data::U64($v) => Data::U64($body),
            Data::F16($v) => Data::F16($body),
            Data::Bf16($v) => Data::Bf16($body),
            Data::F32($v) => Data::F32($body),
            Data::F64($v) => Data::F64($body),
            Data::F8E4M3($v) => Data::F8E4M3($body),
            Data::F8E5M2($v) => Data::F8E5M2($body),
        }
    };
}

impl Data {
    /// The number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        each!(self, v => v.len())
    }

    /// The element type.
    #[must_use]
    pub fn dtype(&self) -> ElemType {
        let d = match self {
            Self::Bool(_) => return ElemType::Bool,
            Self::I4(_) => Dtype::I4,
            Self::I8(_) => Dtype::I8,
            Self::I16(_) => Dtype::I16,
            Self::I32(_) => Dtype::I32,
            Self::I64(_) => Dtype::I64,
            Self::U8(_) => Dtype::U8,
            Self::U16(_) => Dtype::U16,
            Self::U32(_) => Dtype::U32,
            Self::U64(_) => Dtype::U64,
            Self::F16(_) => Dtype::F16,
            Self::Bf16(_) => Dtype::Bf16,
            Self::F32(_) => Dtype::F32,
            Self::F64(_) => Dtype::F64,
            Self::F8E4M3(_) => Dtype::F8E4M3,
            Self::F8E5M2(_) => Dtype::F8E5M2,
        };
        ElemType::Num(d)
    }

    /// Element `i` as an `f64`: exact for every float type and for integers
    /// up to 2^53; a `bool` is 0 or 1.
    #[must_use]
    pub fn f64_at(&self, i: usize) -> f64 {
        match self {
            Self::Bool(v) => f64::from(u8::from(v[i])),
            Self::I4(v) | Self::I8(v) => f64::from(v[i]),
            Self::I16(v) => f64::from(v[i]),
            Self::I32(v) => f64::from(v[i]),
            Self::I64(v) => v[i] as f64,
            Self::U8(v) => f64::from(v[i]),
            Self::U16(v) => f64::from(v[i]),
            Self::U32(v) => f64::from(v[i]),
            Self::U64(v) => v[i] as f64,
            Self::F16(v) => round::decode(v[i], F16),
            Self::Bf16(v) => f64::from(round::bf16_to_f32(v[i])),
            Self::F32(v) => f64::from(v[i]),
            Self::F64(v) => v[i],
            Self::F8E4M3(v) => round::decode(u16::from(v[i]), F8E4M3),
            Self::F8E5M2(v) => round::decode(u16::from(v[i]), F8E5M2),
        }
    }

    /// Element `i` of an integer or `bool` tensor, exactly.
    #[must_use]
    pub fn i128_at(&self, i: usize) -> i128 {
        match self {
            Self::Bool(v) => i128::from(v[i]),
            Self::I4(v) | Self::I8(v) => i128::from(v[i]),
            Self::I16(v) => i128::from(v[i]),
            Self::I32(v) => i128::from(v[i]),
            Self::I64(v) => i128::from(v[i]),
            Self::U8(v) => i128::from(v[i]),
            Self::U16(v) => i128::from(v[i]),
            Self::U32(v) => i128::from(v[i]),
            Self::U64(v) => i128::from(v[i]),
            // Floats are never read this way; truncate if they are.
            other => other.f64_at(i) as i128,
        }
    }

    /// Element `i` of a `bool` tensor (a number is true when nonzero).
    #[must_use]
    pub fn bool_at(&self, i: usize) -> bool {
        match self {
            Self::Bool(v) => v[i],
            other => other.f64_at(i) != 0.0,
        }
    }

    /// Every element as an `f32` (the compute type of every float type but
    /// `f64`): borrowed for `f32`, decoded otherwise.
    #[must_use]
    pub fn as_f32(&self) -> std::borrow::Cow<'_, [f32]> {
        match self {
            Self::F32(v) => std::borrow::Cow::Borrowed(v),
            Self::Bf16(v) => v.iter().map(|b| round::bf16_to_f32(*b)).collect(),
            other => (0..other.len()).map(|i| other.f64_at(i) as f32).collect(),
        }
    }

    /// Every element as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> std::borrow::Cow<'_, [f64]> {
        match self {
            Self::F64(v) => std::borrow::Cow::Borrowed(v),
            other => (0..other.len()).map(|i| other.f64_at(i)).collect(),
        }
    }

    /// Floats of the `f32` compute type, stored as `dtype` (a float type):
    /// rounded to it (decision 59).
    #[must_use]
    pub fn from_f32(dtype: Dtype, v: Vec<f32>) -> Self {
        match dtype {
            Dtype::F32 => Self::F32(v),
            Dtype::F64 => Self::F64(v.into_iter().map(f64::from).collect()),
            Dtype::Bf16 => Self::Bf16(v.into_iter().map(round::f32_to_bf16).collect()),
            other => Self::from_f64(other, v.into_iter().map(f64::from).collect()),
        }
    }

    /// Floats computed in `f64`, stored as `dtype` (a float type).
    #[must_use]
    pub fn from_f64(dtype: Dtype, v: Vec<f64>) -> Self {
        let narrow = |f| -> Vec<u16> { v.iter().map(|x| round::encode(*x, f)).collect() };
        match dtype {
            Dtype::F64 => Self::F64(v),
            Dtype::F32 => Self::F32(v.iter().map(|x| *x as f32).collect()),
            Dtype::Bf16 => Self::Bf16(narrow(BF16)),
            Dtype::F16 => Self::F16(narrow(F16)),
            Dtype::F8E4M3 => Self::F8E4M3(narrow(F8E4M3).into_iter().map(low_byte).collect()),
            Dtype::F8E5M2 => Self::F8E5M2(narrow(F8E5M2).into_iter().map(low_byte).collect()),
            // Integers are never built from floats this way.
            _ => Self::F64(v),
        }
    }

    /// Integers computed in `i128`, stored as `dtype` (an integer type);
    /// `Err` with the first value out of its range (decision 67).
    pub fn from_i128(dtype: Dtype, v: &[i128]) -> Result<Self, i128> {
        fn fit<T: TryFrom<i128>>(v: &[i128]) -> Result<Vec<T>, i128> {
            // A fallible iterator can grow a one-element Vec to four
            // slots. A scalar kept in a collection never uses that room.
            if let [x] = v {
                return Ok(vec![T::try_from(*x).map_err(|_| *x)?]);
            }
            v.iter().map(|x| T::try_from(*x).map_err(|_| *x)).collect()
        }
        Ok(match dtype {
            Dtype::I4 => {
                if let Some(bad) = v
                    .iter()
                    .find(|x| !(round::I4_MIN..=round::I4_MAX).contains(*x))
                {
                    return Err(*bad);
                }
                Self::I4(fit(v)?)
            }
            Dtype::I8 => Self::I8(fit(v)?),
            Dtype::I16 => Self::I16(fit(v)?),
            Dtype::I32 => Self::I32(fit(v)?),
            Dtype::I64 => Self::I64(fit(v)?),
            Dtype::U8 => Self::U8(fit(v)?),
            Dtype::U16 => Self::U16(fit(v)?),
            Dtype::U32 => Self::U32(fit(v)?),
            Dtype::U64 => Self::U64(fit(v)?),
            _ => Self::I64(fit(v)?),
        })
    }

    /// `n` copies of zero (`false`) or one (`true`) in `dtype`.
    #[must_use]
    pub fn filled(dtype: ElemType, n: usize, one: bool) -> Self {
        match dtype {
            ElemType::Bool => Self::Bool(vec![one; n]),
            ElemType::Num(d) if is_float(d) => {
                Self::from_f64(d, vec![if one { 1.0 } else { 0.0 }; n])
            }
            ElemType::Num(d) => {
                Self::from_i128(d, &vec![i128::from(one); n]).unwrap_or(Self::I64(vec![0; n]))
            }
        }
    }

    /// The bytes its elements take.
    #[must_use]
    pub fn byte_len(&self) -> usize {
        let (n, size) = match self {
            Self::Bool(v) => (v.len(), 1),
            Self::I4(v) | Self::I8(v) => (v.len(), 1),
            Self::U8(v) | Self::F8E4M3(v) | Self::F8E5M2(v) => (v.len(), 1),
            Self::I16(v) => (v.len(), 2),
            Self::U16(v) | Self::F16(v) | Self::Bf16(v) => (v.len(), 2),
            Self::I32(v) => (v.len(), 4),
            Self::U32(v) => (v.len(), 4),
            Self::F32(v) => (v.len(), 4),
            Self::I64(v) => (v.len(), 8),
            Self::U64(v) => (v.len(), 8),
            Self::F64(v) => (v.len(), 8),
        };
        n * size
    }

    /// The elements at `indices`, in that order.
    #[must_use]
    pub fn gather(&self, indices: &[usize]) -> Self {
        map_same!(self, v => indices.iter().map(|&i| v[i]).collect())
    }

    /// [`Self::gather`] where the result's size comes from the program, so
    /// memory may run out: an error then, not an abort.
    pub fn try_gather(&self, indices: &[usize], shape: &[usize]) -> Result<Self, Fail> {
        Ok(map_same!(self, v => {
            let mut out = try_vec_with_capacity(indices.len(), shape)?;
            out.extend(indices.iter().map(|&i| v[i]));
            out
        }))
    }

    /// [`Self::gather_blocks`], failing when memory runs out.
    pub fn try_gather_blocks(
        &self,
        starts: &[usize],
        block: usize,
        shape: &[usize],
    ) -> Result<Self, Fail> {
        let n = starts
            .len()
            .checked_mul(block)
            .ok_or_else(|| too_many(shape))?;
        Ok(map_same!(self, v => {
            let mut out = try_vec_with_capacity(n, shape)?;
            for &s in starts {
                out.extend_from_slice(&v[s..s + block]);
            }
            out
        }))
    }

    /// `n` copies of zero (or one) in `dtype`, failing when memory runs out
    /// (`zeros` and `ones` take their size from the program).
    pub fn try_filled(dtype: ElemType, n: usize, one: bool, shape: &[usize]) -> Result<Self, Fail> {
        let f = if one { 1.0 } else { 0.0 };
        Ok(match dtype {
            ElemType::Bool => Self::Bool(try_vec(n, one, shape)?),
            ElemType::Num(d) => match d {
                Dtype::I4 => Self::I4(try_vec(n, i8::from(one), shape)?),
                Dtype::I8 => Self::I8(try_vec(n, i8::from(one), shape)?),
                Dtype::I16 => Self::I16(try_vec(n, i16::from(one), shape)?),
                Dtype::I32 => Self::I32(try_vec(n, i32::from(one), shape)?),
                Dtype::I64 => Self::I64(try_vec(n, i64::from(one), shape)?),
                Dtype::U8 => Self::U8(try_vec(n, u8::from(one), shape)?),
                Dtype::U16 => Self::U16(try_vec(n, u16::from(one), shape)?),
                Dtype::U32 => Self::U32(try_vec(n, u32::from(one), shape)?),
                Dtype::U64 => Self::U64(try_vec(n, u64::from(one), shape)?),
                Dtype::F16 => Self::F16(try_vec(n, round::encode(f, F16), shape)?),
                Dtype::Bf16 => Self::Bf16(try_vec(n, round::encode(f, BF16), shape)?),
                Dtype::F32 => Self::F32(try_vec(n, if one { 1.0f32 } else { 0.0 }, shape)?),
                Dtype::F64 => Self::F64(try_vec(n, f, shape)?),
                Dtype::F8E4M3 => {
                    Self::F8E4M3(try_vec(n, low_byte(round::encode(f, F8E4M3)), shape)?)
                }
                Dtype::F8E5M2 => {
                    Self::F8E5M2(try_vec(n, low_byte(round::encode(f, F8E5M2)), shape)?)
                }
            },
        })
    }

    /// The blocks of `block` elements starting at each of `starts`, one
    /// after another.
    #[must_use]
    pub fn gather_blocks(&self, starts: &[usize], block: usize) -> Self {
        map_same!(self, v => {
            let mut out = Vec::with_capacity(starts.len() * block);
            for &s in starts {
                out.extend_from_slice(&v[s..s + block]);
            }
            out
        })
    }

    /// Writes into the blocks of `block` elements starting at each of
    /// `starts` the elements of `src` (same type), in order; `src` repeats
    /// every `src_len` elements (a scalar, or the selection's last
    /// dimensions).
    pub fn scatter_blocks(&mut self, starts: &[usize], block: usize, src: &Self, src_len: usize) {
        macro_rules! go {
            ($($var:ident),*) => {
                match (self, src) {
                    $( (Self::$var(d), Self::$var(s)) => {
                        let mut k = 0usize;
                        for &st in starts {
                            for slot in &mut d[st..st + block] {
                                *slot = s[k % src_len];
                                k += 1;
                            }
                        }
                    } )*
                    _ => {}
                }
            };
        }
        go!(
            Bool, I4, I8, I16, I32, I64, U8, U16, U32, U64, F16, Bf16, F32, F64, F8E4M3, F8E5M2
        );
    }
}

/// Whether float type `d` holds `x` without rounding it past its range: NaN
/// always; an infinity where the type has one (`f8e4m3` has none); a finite
/// value when rounding it to nearest, ties to even, stays finite (the
/// checker's rule for literals, decision 79).
#[must_use]
pub fn float_holds(x: f64, d: Dtype) -> bool {
    match d {
        Dtype::F32 => !(x.is_finite() && (x as f32).is_infinite()),
        Dtype::F16 => !round::overflows(x, F16),
        Dtype::Bf16 => !round::overflows(x, BF16),
        Dtype::F8E5M2 => !round::overflows(x, F8E5M2),
        Dtype::F8E4M3 => !x.is_infinite() && !round::overflows(x, F8E4M3),
        _ => true,
    }
}

/// The largest finite value of float type `d`, as messages write it (the
/// checker's wording).
#[must_use]
pub fn largest_finite(d: Dtype) -> &'static str {
    match d {
        Dtype::F16 => "65504",
        Dtype::Bf16 => "3.3895314e38",
        Dtype::F32 => "3.4028235e38",
        Dtype::F64 => "1.7976931348623157e308",
        Dtype::F8E5M2 => "57344",
        Dtype::F8E4M3 => "448",
        _ => "?",
    }
}

/// `t` as element type `dt` because the type is the one `t` meets: a weak
/// value takes it (C4); anything else is converted as by [`convert`].
///
/// A weak value that a float type can't hold is an error, not rounded to
/// infinity or saturated (decision 85): untyped code learns a literal's
/// type only when it runs, and gets the rule typed code gets at compile time
/// (decision 79). Explicit conversions (`f16(x)`) use [`convert`] and round
/// (decision 69).
pub fn adopt(t: &Tensor, dt: ElemType) -> Result<Tensor, Fail> {
    if let (true, ElemType::Num(d)) = (t.weak && t.idiv && t.is_int(), dt) {
        if is_float(d) {
            return Err(idiv_as_float(Some(d)));
        }
    }
    if let (true, ElemType::Num(d)) = (t.weak, dt) {
        if is_float(d) {
            with_tensor_elements!(read = t.f64_at; {
                for i in 0..t.len() {
                    let x = read(i);
                    if !float_holds(x, d) {
                        let shown = if t.is_float() {
                            crate::format::float_text(x)
                        } else {
                            t.i128_at(i).to_string()
                        };
                        return Err(Fail::new(format!(
                            "can't convert {shown} to `{}`, whose largest finite value is {}",
                            d.as_str(),
                            largest_finite(d)
                        )));
                    }
                }
            });
        }
    }
    keep_mark(t, convert(t, dt)?)
}

/// The error for a weak integer computed with `/` meeting a float type
/// `ty`, or a float without a type: `x * q` with `let q = 7 / 2;` in untyped code, where typed code
/// refuses it while compiling (decision 133's fix). Without a type it says so
/// in words, because there is no name to write, and the hint takes `f64`.
/// `runtime/fail.efe` has the same texts for native programs.
pub fn idiv_as_float(ty: Option<Dtype>) -> Fail {
    let float = ty.map_or("a float".to_owned(), |ty| format!("`{}`", ty.as_str()));
    let ty = ty.unwrap_or(Dtype::F64).as_str();
    Fail::new(format!(
        "an integer computed with `/` can't become {float}: integer division rounds toward zero"
    ))
    .hint(format!(
        "write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `{ty}(…)`"
    ))
}

/// `out`, a float `t` taking another float type implicitly, with `t`'s
/// place on the tape: the value is the same one, so the gradient passes
/// through it unchanged. Without this, a weak leaf (an untyped parameter
/// given a literal) would drop off the tape where it meets a type.
fn keep_mark(t: &Tensor, mut out: Tensor) -> Result<Tensor, Fail> {
    if t.is_float() && out.is_float() {
        out.set_mark(t.mark());
    }
    Ok(out)
}

/// The number of elements of `shape`, or an error when its sizes multiply
/// past a `usize` (`zeros(4294967296, 4294967296)`).
///
/// The product of the *nonzero* sizes must fit too, even when a size is 0
/// and the tensor is empty (`zeros(0, 4294967296, 4294967296)`). Every
/// tensor is made through this check, so for any live tensor the product of
/// any of its sizes fits a `usize`: strides, block lengths and a reduction's
/// result count can then be multiplied without overflow.
///
/// Each size alone must fit an `i64`, which `len` gives, so that of an empty tensor too
/// (decision 300).
pub fn element_count(shape: &[usize]) -> Result<usize, Fail> {
    if shape.iter().any(|&d| i64::try_from(d).is_err()) {
        return Err(Fail::new(format!(
            "a dimension of a tensor is at most {}, so none has the shape {}",
            i64::MAX,
            shape_text(shape)
        )));
    }
    let nonzero = shape
        .iter()
        .filter(|&&d| d != 0)
        .try_fold(1usize, |a, &d| a.checked_mul(d))
        .ok_or_else(|| too_many(shape))?;
    Ok(if shape.contains(&0) { 0 } else { nonzero })
}

fn too_many(shape: &[usize]) -> Fail {
    Fail::new(format!(
        "the sizes of a tensor of shape {} multiply past what this machine can count",
        shape_text(shape)
    ))
}

fn no_memory(shape: &[usize]) -> Fail {
    Fail::new(format!(
        "there isn't enough memory for a tensor of shape {}",
        shape_text(shape)
    ))
}

/// An empty vector with room for `n` elements, or an error when memory runs
/// out.
pub fn try_vec_with_capacity<T>(n: usize, shape: &[usize]) -> Result<Vec<T>, Fail> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| no_memory(shape))?;
    Ok(v)
}

/// `n` copies of `value`, or an error when memory runs out.
pub fn try_vec<T: Clone>(n: usize, value: T, shape: &[usize]) -> Result<Vec<T>, Fail> {
    let mut v = try_vec_with_capacity(n, shape)?;
    v.resize(n, value);
    Ok(v)
}

fn low_byte(x: u16) -> u8 {
    u8::try_from(x & 0xFF).unwrap_or(0)
}

/// True for a float dtype.
#[must_use]
pub fn is_float(d: Dtype) -> bool {
    matches!(
        d,
        Dtype::F16 | Dtype::Bf16 | Dtype::F32 | Dtype::F64 | Dtype::F8E4M3 | Dtype::F8E5M2
    )
}

/// The smallest and largest value of an integer dtype.
#[must_use]
pub fn int_range(d: Dtype) -> (i128, i128) {
    match d {
        Dtype::I4 => (round::I4_MIN, round::I4_MAX),
        Dtype::I8 => (i8::MIN.into(), i8::MAX.into()),
        Dtype::I16 => (i16::MIN.into(), i16::MAX.into()),
        Dtype::I32 => (i32::MIN.into(), i32::MAX.into()),
        Dtype::I64 => (i64::MIN.into(), i64::MAX.into()),
        Dtype::U8 => (0, u8::MAX.into()),
        Dtype::U16 => (0, u16::MAX.into()),
        Dtype::U32 => (0, u32::MAX.into()),
        Dtype::U64 => (0, u64::MAX.into()),
        _ => (i128::MIN, i128::MAX),
    }
}

pub(crate) mod list;
use list::Items;
mod fields;
pub use fields::Fields;
mod tensor;
pub(crate) use tensor::with_tensor_elements;
pub use tensor::{Flags, Tensor};

impl Tensor {
    /// The number of dimensions.
    #[must_use]
    pub fn rank(&self) -> usize {
        self.shape().len()
    }

    /// True for a float element type.
    #[must_use]
    pub fn is_float(&self) -> bool {
        matches!(self.dtype(), ElemType::Num(d) if is_float(d))
    }

    /// True for an integer element type.
    #[must_use]
    pub fn is_int(&self) -> bool {
        matches!(self.dtype(), ElemType::Num(d) if !is_float(d))
    }

    /// The type a weak integer or a tensor of them has, by its numbers alone (decision 313):
    /// `i64` if that holds them all, and `u64` if not. `None` for anything else.
    ///
    /// The *stored* type doesn't say it. A slice of a `u64` tensor or a write into one can
    /// leave numbers that an `i64` holds. An `i64` is always right.
    #[must_use]
    #[inline]
    pub fn weak_int_type(&self) -> Option<Dtype> {
        if !self.weak || !self.is_int() {
            return None;
        }
        let small = self.dtype() == ElemType::Num(Dtype::I64) || self.fits_i64();
        Some(if small { Dtype::I64 } else { Dtype::U64 })
    }

    /// True if an `i64` holds each integer of a tensor of another type.
    #[cold]
    #[inline(never)]
    fn fits_i64(&self) -> bool {
        with_tensor_elements!(read = self.i128_at; {
            (0..self.len()).all(|i| {
                crate::work::compared();
                i64::try_from(read(i)).is_ok()
            })
        })
    }

    /// True if a finite element is beyond the finite range of an `f32`: it would round to
    /// an infinity. Lost digits don't count, and neither do infinities and NaN.
    #[must_use]
    pub fn needs_f64(&self) -> bool {
        with_tensor_elements!(read = self.f64_at; {
            (0..self.len()).any(|i| !float_holds(read(i), Dtype::F32))
        })
    }

    /// The value of an integer scalar, if it is one.
    #[must_use]
    pub fn as_int(&self) -> Option<i128> {
        (self.shape().is_empty() && self.is_int()).then(|| self.i128_at(0))
    }

    /// The value of a numeric scalar as an `f64`, if it is one.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        (self.shape().is_empty() && self.dtype() != ElemType::Bool).then(|| self.f64_at(0))
    }

    /// The value of a `bool` scalar, if it is one.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        (self.shape().is_empty() && self.dtype() == ElemType::Bool).then(|| self.bool_at(0))
    }

    /// The type a weak value takes when nothing else decides: `i64` or `f32`, or `u64` or
    /// `f64` for what those don't hold. The result is never weak.
    #[must_use]
    pub fn settled(&self) -> Self {
        if !self.weak || self.dtype() == ElemType::Bool {
            return self.clone();
        }
        // A float is an `f32`, or an `f64` when `f32` can't hold it, as a
        // weak integer is an `i64`, or a `u64` above that (choice 24).
        let to = match self.weak_int_type() {
            Some(d) => d,
            None if self.needs_f64() => Dtype::F64,
            None => Dtype::F32,
        };
        convert(self, ElemType::Num(to))
            .and_then(|out| keep_mark(self, out))
            .unwrap_or_else(|_| self.clone())
    }
}

/// A struct or layer value: its declaration and its fields (or params and
/// buffers) in declared order.
#[derive(Debug, Clone, PartialEq)]
pub struct Agg {
    /// The struct or layer.
    pub def: DefId,
    /// One value per field or member.
    pub fields: Fields,
}

/// An enum value (Stage G2): its enum, its variant's index in the layout,
/// and that variant's fields in declared order.
///
/// Dropped without recursion: a long chain (`List.Cons(head: …, tail: …)`)
/// frees one link at a time, through structs as well as enums, so a list of
/// any length is freed in constant stack (decision 145). Compared the same
/// way ([`same_values`]).
#[derive(Debug, Clone)]
pub struct EnumVal {
    /// The enum.
    pub def: DefId,
    /// The variant's index.
    pub variant: u32,
    /// One value per field of the variant.
    pub fields: Fields,
    /// A generic enum's carried type, its type arguments (Stage G3b2,
    /// decision 193); `None` for an enum without type parameters, which
    /// decision 145 checks by its declaration. A thin pointer.
    pub(crate) ty: Option<Rc<RtTy>>,
}

#[cfg(all(test, target_pointer_width = "64"))]
#[test]
fn two_field_enum_node_fits_in_64_bytes() {
    use std::alloc::Layout;

    // Rc stores two reference counts before its payload. Include padding
    // to catch both a larger payload and a higher alignment requirement.
    let (node, _) = Layout::new::<[usize; 2]>()
        .extend(Layout::new::<EnumVal>())
        .unwrap();
    assert_eq!(node.pad_to_align().size(), 64);
}

impl Drop for EnumVal {
    fn drop(&mut self) {
        let mut work = Vec::new();
        self.fields.drain_into(&mut work);
        drop_values(work);
    }
}

/// Drops `work` and everything only it holds, without recursion: a chain of
/// enums, structs and lists of any depth (decisions 145 and 183) is taken
/// apart one value at a time.
pub(crate) fn drop_values(mut work: Vec<Value>) {
    while let Some(v) = work.pop() {
        match v {
            Value::Enum(rc) => {
                if let Ok(mut inner) = Rc::try_unwrap(rc) {
                    inner.fields.drain_into(&mut work);
                }
            }
            Value::Struct(rc) | Value::Layer(rc) => {
                if let Ok(mut inner) = Rc::try_unwrap(rc) {
                    inner.fields.drain_into(&mut work);
                }
            }
            Value::List(rc) => {
                if let Ok(mut inner) = Rc::try_unwrap(rc) {
                    if let Items::Values(mut v) = std::mem::take(&mut inner.items) {
                        work.append(&mut v);
                    }
                }
            }
            Value::Map(rc) => {
                if let Ok(mut inner) = Rc::try_unwrap(rc) {
                    for (k, v) in std::mem::take(&mut inner.entries).into_iter().flatten() {
                        work.push(k);
                        work.push(v);
                    }
                }
            }
            _ => {}
        }
    }
}

/// [`drop_values`], for a map's own drop.
pub(crate) fn drop_all(work: Vec<Value>) {
    drop_values(work);
}

/// A list (Stage G3b): its items in order, and the element type it
/// carries (Stage G3b2, decision 193), so a typed boundary checks it at the
/// same cost at any size. Shared through an `Rc` until written: a change to
/// a list held once writes in place (decision 162). Dropped and compared
/// without recursion, so a list nested 1,000,000 deep is fine (decision
/// 183).
#[derive(Debug, Default)]
pub struct ListVal {
    /// The items.
    pub(crate) items: Items,
    /// The element type it carries: unknown until something fixes it.
    pub(crate) elem: Rc<RtTy>,
    /// A list carrying weak numbers keeps its copy converted for the last
    /// target type it met (keyed by that type's shared node), so a typed
    /// function called on it in a loop converts it once (decision 197).
    /// Dropped when the list changes.
    pub(crate) converted: RefCell<Option<(usize, Rc<ListVal>)>>,
    /// The untyped numbers in it that not every type can hold, once a check
    /// may need them (decision 292). Kept up to date by the methods below.
    pub(crate) misfits: Cache,
}

impl ListVal {
    /// A list of `items` carrying `elem`.
    #[must_use]
    pub(crate) fn new(items: Vec<Value>, elem: Rc<RtTy>) -> Self {
        let mut items = Items::Values(items);
        items.pack(&elem);
        Self::with_items(items, elem)
    }

    pub(crate) fn with_items(items: Items, elem: Rc<RtTy>) -> Self {
        Self {
            items,
            elem,
            converted: RefCell::new(None),
            misfits: Cache::default(),
        }
    }

    pub(crate) fn push(&mut self, v: Value) {
        if let Some(of) = self.misfits.known() {
            of.put(self.items.len());
        }
        self.items.push(v);
    }

    pub(crate) fn pop(&mut self) {
        self.items.pop();
        if let Some(of) = self.misfits.known() {
            of.clear(self.items.len());
        }
    }

    pub(crate) fn insert(&mut self, i: usize, v: Value) {
        if let Some(of) = self.misfits.known() {
            of.shift(i, true);
            of.put(i);
        }
        self.items.insert(i, v);
    }

    pub(crate) fn remove(&mut self, i: usize) {
        self.items.remove(i);
        if let Some(of) = self.misfits.known() {
            of.clear(i);
            of.shift(i, false);
        }
    }

    pub(crate) fn set(&mut self, i: usize, v: Value) {
        if let Some(of) = self.misfits.known() {
            of.put(i);
        }
        self.items.set(i, v);
    }

    pub(crate) fn append(&mut self, more: Items) {
        if self.misfits.known().is_some() {
            for v in more.into_values() {
                self.push(v);
            }
        } else {
            self.items.append(more);
        }
    }

    /// Moves item `i` out, leaving `was`.
    pub(crate) fn take(&mut self, i: usize, was: Was) -> Value {
        if let Some(of) = self.misfits.known() {
            of.put(i);
        }
        self.items.take(i, was)
    }

    /// Drops the index: its items are about to change type.
    pub(crate) fn forget_misfits(&mut self) {
        self.misfits.take();
    }

    /// Drops the converted copy: the list is about to change.
    pub(crate) fn changed(&mut self) {
        self.converted.get_mut().take();
    }
}

/// A copy, about to change (`Rc::make_mut`): without the converted copy.
impl Clone for ListVal {
    fn clone(&self) -> Self {
        Self::with_items(self.items.clone(), Rc::clone(&self.elem))
    }
}

impl Drop for ListVal {
    fn drop(&mut self) {
        if let Items::Values(v) = std::mem::take(&mut self.items) {
            drop_values(v);
        }
    }
}

/// By items, as [`same_values`] and a program's `==` compare: the carried
/// element type is bookkeeping, and two lists of the same items may carry
/// types of different precision (one widened to `_`).
impl PartialEq for ListVal {
    fn eq(&self, other: &Self) -> bool {
        let mut work = Vec::new();
        list_values_equal(self, other, &mut work)
            && work.into_iter().all(|(a, b)| same_values(a, b))
    }
}

fn list_values_equal<'a>(
    p: &'a ListVal,
    q: &'a ListVal,
    work: &mut Vec<(&'a Value, &'a Value)>,
) -> bool {
    if p.items.len() != q.items.len() {
        return false;
    }
    match (&p.items, &q.items) {
        (Items::Values(p), Items::Values(q)) => {
            work.extend(p.iter().zip(q));
            true
        }
        (Items::I64(p), Items::I64(q)) => p == q,
        (Items::U8(p), Items::U8(q)) => p == q,
        // Stored in two ways, so one side holds only numbers.
        (p, q) => p.iter().zip(q.iter()).all(|(x, y)| x == y),
    }
}

impl PartialEq for EnumVal {
    fn eq(&self, other: &Self) -> bool {
        self.def == other.def
            && self.variant == other.variant
            && self.fields.len() == other.fields.len()
            && self
                .fields
                .iter()
                .zip(other.fields.iter())
                .all(|(a, b)| same_values(a, b))
    }
}

/// Structural equality of two values, as Rust's `==` on [`Value`] would be,
/// without recursion: aggregates are taken apart with a work list, so a
/// chain of any length compares in constant stack. For the interpreter's
/// own bookkeeping and tests; a program's `==` is `Interp::records_equal`.
#[must_use]
pub fn same_values(a: &Value, b: &Value) -> bool {
    let mut work: Vec<(&Value, &Value)> = vec![(a, b)];
    while let Some((x, y)) = work.pop() {
        match (x, y) {
            (Value::Enum(p), Value::Enum(q)) => {
                if p.def != q.def || p.variant != q.variant || p.fields.len() != q.fields.len() {
                    return false;
                }
                work.extend(p.fields.iter().zip(q.fields.iter()));
            }
            (Value::Struct(p), Value::Struct(q)) | (Value::Layer(p), Value::Layer(q)) => {
                if p.def != q.def || p.fields.len() != q.fields.len() {
                    return false;
                }
                work.extend(p.fields.iter().zip(q.fields.iter()));
            }
            (Value::Tensor(p), Value::Tensor(q)) => {
                if p != q {
                    return false;
                }
            }
            (Value::Str(p), Value::Str(q)) => {
                if p != q {
                    return false;
                }
            }
            (Value::List(p), Value::List(q)) => {
                if !list_values_equal(p, q, &mut work) {
                    return false;
                }
            }
            // The same keys with equal values, in any order (decision 202).
            (Value::Map(p), Value::Map(q)) => {
                if p.len() != q.len() {
                    return false;
                }
                for (k, v) in p.iter() {
                    match q.get(k) {
                        Some(w) => work.push((v, w)),
                        None => return false,
                    }
                }
            }
            (Value::Range(a1), Value::Range(a2)) => {
                if a1 != a2 {
                    return false;
                }
            }
            (Value::Unit, Value::Unit) | (Value::Moved(_), Value::Moved(_)) => {}
            _ => return false,
        }
    }
    true
}

/// A range's bounds: exact, for a `u64` past the largest `i64` too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RangeVal {
    pub start: Option<i128>,
    pub end: Option<i128>,
    /// The integer types of the bounds, of which a loop variable of unknown type
    /// takes one (decision 297). `None` for a bound that is missing or weak.
    pub types: [Option<Dtype>; 2],
}

/// A runtime value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A tensor or a scalar.
    Tensor(Tensor),
    /// A `str`: valid UTF-8 (decision 105). Shared until written: an
    /// append with one owner writes in place, as `x[i] = v` does for a
    /// tensor (decision 106).
    Str(Rc<String>),
    /// A struct.
    Struct(Rc<Agg>),
    /// A layer.
    Layer(Rc<Agg>),
    /// An enum value (Stage G2).
    Enum(Rc<EnumVal>),
    /// A list (Stage G3b).
    List(Rc<ListVal>),
    /// A map (Stage G3c).
    Map(Rc<crate::map::MapVal>),
    /// A range: `a..b`, either end missing.
    Range(Rc<RangeVal>),
    /// `()`.
    Unit,
    /// A part whose value moved out (C10, decision 122): nothing reads it
    /// before an assignment refills it, and reading one is an internal error.
    /// Where a check of the whole may still look at the part, it keeps the
    /// type the value had, sizes included (decision 292), so the check sees
    /// what it would have seen without the move.
    Moved(Was),
}

pub use crate::misfits::Was;

impl Value {
    /// The tensor, if this is one.
    #[must_use]
    pub fn tensor(&self) -> Option<&Tensor> {
        match self {
            Self::Tensor(t) => Some(t),
            _ => None,
        }
    }
}

/// The text of a value's type, as in messages: `tensor[f32; 3, 5]`, `f32`,
/// `str`. Struct and layer names come from `name`.
pub fn type_text(v: &Value, name: &dyn Fn(DefId) -> String) -> String {
    match v {
        Value::Tensor(t) => tensor_type_text(t),
        Value::Str(_) => "str".to_owned(),
        Value::Struct(a) | Value::Layer(a) => name(a.def),
        Value::Enum(e) => name(e.def),
        Value::List(_) => "list".to_owned(),
        Value::Map(_) => "map".to_owned(),
        Value::Range(..) => "range".to_owned(),
        Value::Unit => "()".to_owned(),
        // No op gets one as an operand (`Interp::get`), and `==` stops at one.
        Value::Moved(_) => "a value that moved".to_owned(),
    }
}

/// `tensor[f32; 3, 5]`, or `f32` for a scalar; a weak value shows the kind
/// it adapts within (`{integer}`, `{float}`).
#[must_use]
pub fn tensor_type_text(t: &Tensor) -> String {
    let dt = if t.weak && t.dtype() != ElemType::Bool {
        if t.is_float() {
            "{float}".to_owned()
        } else {
            "{integer}".to_owned()
        }
    } else {
        t.dtype().as_str().to_owned()
    };
    if t.shape().is_empty() {
        dt
    } else {
        let dims: Vec<String> = t.shape().iter().map(ToString::to_string).collect();
        format!("tensor[{dt}; {}]", dims.join(", "))
    }
}

/// `[3, 5]`: a shape as in messages.
#[must_use]
pub fn shape_text(shape: &[usize]) -> String {
    let dims: Vec<String> = shape.iter().map(ToString::to_string).collect();
    format!("[{}]", dims.join(", "))
}

/// `t` converted to element type `to`, keeping its shape: `f32(x)`.
///
/// - Between float types: rounded to nearest, ties to even; overflow gives
///   ±inf (`f8e4m3` saturates at ±448), decision 69.
/// - Float to integer: toward zero; NaN or a value out of the target's range
///   is an error (decision 68).
/// - Integer to integer: out of range is an error.
/// - Integer to float: rounded once to nearest, ties to even; overflow as between
///   floats.
/// - To `bool`: nonzero is true. From `bool`: 0 or 1.
pub fn convert(t: &Tensor, to: ElemType) -> Result<Tensor, Fail> {
    let from = t.dtype();
    if from == to {
        let mut out = t.clone();
        *out = Default::default();
        out.set_mark(None);
        return Ok(out);
    }
    let n = t.len();
    let data = match to {
        ElemType::Bool => Data::Bool(with_tensor_elements!(read = t.bool_at; {
            (0..n).map(read).collect()
        })),
        ElemType::Num(d) if is_float(d) => {
            if t.is_float() || from == ElemType::Bool {
                match d {
                    Dtype::F32 => Data::F32(t.values_f32().into_owned()),
                    _ => Data::from_f64(d, t.values_f64().into_owned()),
                }
            } else {
                // Integers: each rounded once to the target.
                let v: Vec<i128> = with_tensor_elements!(read = t.i128_at; {
                    (0..n).map(read).collect()
                });
                match d {
                    Dtype::F32 => Data::F32(v.iter().map(|x| *x as f32).collect()),
                    Dtype::F64 => Data::F64(v.iter().map(|x| *x as f64).collect()),
                    // These are rounded from an `f64`, which must not round first.
                    _ => Data::from_f64(d, v.iter().map(|x| round::int_to_odd(*x)).collect()),
                }
            }
        }
        ElemType::Num(d) => {
            let v: Vec<i128> = if t.is_float() {
                let (lo, hi) = int_range(d);
                let mut out = Vec::with_capacity(n);
                with_tensor_elements!(read = t.f64_at; {
                    for i in 0..n {
                        let x = read(i);
                        if x.is_nan() {
                            return Err(Fail::new(format!("can't convert NaN to `{}`", d.as_str())));
                        }
                        let tr = x.trunc();
                        if tr < lo as f64 || tr > hi as f64 {
                            return Err(Fail::new(format!(
                                "can't convert {} to `{}`, which holds {lo} to {hi}",
                                crate::format::float_text(x),
                                d.as_str()
                            )));
                        }
                        out.push(tr as i128);
                    }
                });
                out
            } else {
                with_tensor_elements!(read = t.i128_at; { (0..n).map(read).collect() })
            };
            Data::from_i128(d, &v).map_err(|bad| {
                let (lo, hi) = int_range(d);
                let fail = Fail::new(format!(
                    "can't convert {bad} to `{}`, which holds {lo} to {hi}",
                    d.as_str()
                ));
                if t.bits {
                    // Decision 125: typed code computes `!0x0F` as the
                    // type it meets; untyped code as an `i64`.
                    fail.hint(format!(
                        "an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!{}(0x0F)`",
                        d.as_str()
                    ))
                } else {
                    fail
                }
            })?
        }
    };
    Ok(Tensor::new(t.shape().to_vec(), data))
}

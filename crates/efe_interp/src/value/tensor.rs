//! Ordinary scalars live in the value itself. A shape or a tape mark
//! requires a shared descriptor. Reshapes can share just the element buffer.
use std::borrow::Cow;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use efe_parser::{Dtype, ElemType};

use super::{Data, F8E4M3, F8E5M2, F16, int_range, round};
use crate::misfits::{Cache, Misfits};
use crate::tape::Mark;

// Select each tensor's representation outside the supplied loop. An array
// reader goes directly to Data, and a scalar reader repeats the converted
// value. Both are ordinary closures, so a loop has neither a Tensor match
// nor an indirect call at each element.
macro_rules! with_tensor_elements {
    ($read:ident = $tensor:ident.$at:ident $(, $next:ident = $other:ident.$other_at:ident)*; $body:block) => {{
        match $tensor.array_data() {
            Some(data) => {
                let $read = |index| data.$at(index);
                $crate::value::with_tensor_elements!($($next = $other.$other_at),*; $body)
            }
            None => {
                let scalar = $tensor.$at(0);
                let $read = |_: usize| scalar;
                $crate::value::with_tensor_elements!($($next = $other.$other_at),*; $body)
            }
        }
    }};
    (; $body:block) => { $body };
}

pub(crate) use with_tensor_elements;

/// Literal provenance survives moves and binding, even on an inline scalar.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Flags {
    pub weak: bool,
    /// A weak integer computed by a bit operation.
    pub bits: bool,
    /// A weak integer computed by truncating division.
    pub idiv: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Array {
    shape: Vec<usize>,
    data: Rc<Data>,
    mark: Option<Mark>,
    /// Of untyped numbers, once a check may need them.
    misfits: Cache,
}

// Preserve each dtype's actual bits, including low-precision floats. Only
// materialize a single-element vector for APIs requiring a contiguous Data.
macro_rules! scalar_storage {
    ($($variant:ident($ty:ty) => $dtype:expr),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq)]
        pub enum Tensor {
            $($variant($ty, Flags),)+
            Array(Rc<Array>, Flags),
        }

        impl Deref for Tensor {
            type Target = Flags;
            fn deref(&self) -> &Flags {
                match self {
                    $(Self::$variant(_, f) => f,)+
                    Self::Array(_, f) => f,
                }
            }
        }
        impl DerefMut for Tensor {
            fn deref_mut(&mut self) -> &mut Flags {
                match self {
                    $(Self::$variant(_, f) => f,)+
                    Self::Array(_, f) => f,
                }
            }
        }

        impl Tensor {
            fn inline(data: &Data, flags: Flags) -> Self {
                match data {
                    $(Data::$variant(v) => Self::$variant(v[0], flags),)+
                }
            }

            pub fn dtype(&self) -> ElemType {
                match self {
                    $(Self::$variant(..) => $dtype,)+
                    Self::Array(a, _) => a.data.dtype(),
                }
            }

            pub fn data(&self) -> Cow<'_, Data> {
                match self {
                    $(Self::$variant(v, _) => Cow::Owned(Data::$variant(vec![*v])),)+
                    Self::Array(a, _) => Cow::Borrowed(&a.data),
                }
            }
        }
    };
}

scalar_storage! {
    Bool(bool) => ElemType::Bool,
    I4(i8) => ElemType::Num(Dtype::I4),
    I8(i8) => ElemType::Num(Dtype::I8),
    I16(i16) => ElemType::Num(Dtype::I16),
    I32(i32) => ElemType::Num(Dtype::I32),
    I64(i64) => ElemType::Num(Dtype::I64),
    U8(u8) => ElemType::Num(Dtype::U8),
    U16(u16) => ElemType::Num(Dtype::U16),
    U32(u32) => ElemType::Num(Dtype::U32),
    U64(u64) => ElemType::Num(Dtype::U64),
    F16(u16) => ElemType::Num(Dtype::F16),
    Bf16(u16) => ElemType::Num(Dtype::Bf16),
    F32(f32) => ElemType::Num(Dtype::F32),
    F64(f64) => ElemType::Num(Dtype::F64),
    F8E4M3(u8) => ElemType::Num(Dtype::F8E4M3),
    F8E5M2(u8) => ElemType::Num(Dtype::F8E5M2),
}

impl Tensor {
    pub fn new(shape: Vec<usize>, data: Data) -> Self {
        if shape.is_empty() && data.len() == 1 {
            return Self::inline(&data, Flags::default());
        }
        Self::Array(
            Rc::new(Array {
                shape,
                data: Rc::new(data),
                mark: None,
                misfits: Cache::default(),
            }),
            Flags::default(),
        )
    }

    pub fn scalar(data: Data) -> Self {
        Self::new(Vec::new(), data)
    }

    pub fn i64(n: i64) -> Self {
        Self::I64(n, Flags::default())
    }

    pub fn bool(b: bool) -> Self {
        Self::Bool(b, Flags::default())
    }

    pub fn integer(d: Dtype, x: i128) -> Result<Self, i128> {
        let (lo, hi) = int_range(d);
        if !(lo..=hi).contains(&x) {
            return Err(x);
        }
        let f = Flags::default();
        Ok(match d {
            Dtype::I4 => Self::I4(x as i8, f),
            Dtype::I8 => Self::I8(x as i8, f),
            Dtype::I16 => Self::I16(x as i16, f),
            Dtype::I32 => Self::I32(x as i32, f),
            Dtype::I64 => Self::I64(x as i64, f),
            Dtype::U8 => Self::U8(x as u8, f),
            Dtype::U16 => Self::U16(x as u16, f),
            Dtype::U32 => Self::U32(x as u32, f),
            Dtype::U64 => Self::U64(x as u64, f),
            _ => return Err(x),
        })
    }

    pub fn shape(&self) -> &[usize] {
        match self {
            Self::Array(a, _) => &a.shape,
            _ => &[],
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Array(a, _) => a.data.len(),
            _ => 1,
        }
    }

    pub fn with_weak(mut self, weak: bool) -> Self {
        self.weak = weak;
        self
    }

    pub fn mark(&self) -> Option<Mark> {
        match self {
            Self::Array(a, _) => a.mark,
            _ => None,
        }
    }

    pub fn set_mark(&mut self, mark: Option<Mark>) {
        if self.mark() == mark {
            return;
        }
        if let Self::Array(a, flags) = self {
            if mark.is_none() && a.shape.is_empty() && a.data.len() == 1 {
                *self = Self::inline(&a.data, *flags);
            } else {
                Rc::make_mut(a).mark = mark;
            }
        } else {
            *self = Self::Array(
                Rc::new(Array {
                    shape: Vec::new(),
                    data: Rc::new(self.data().into_owned()),
                    mark,
                    misfits: Cache::default(),
                }),
                **self,
            );
        }
    }

    /// A tape's index assignment needs the original shape and mark but
    /// must not retain the element buffer, which would force a copy.
    pub fn metadata(&self) -> Self {
        Self::Array(
            Rc::new(Array {
                shape: self.shape().to_vec(),
                data: Rc::new(Data::Bool(Vec::new())),
                mark: self.mark(),
                misfits: Cache::default(),
            }),
            **self,
        )
    }

    pub fn reshape(&self, shape: Vec<usize>) -> Self {
        if shape.is_empty() {
            return match self {
                Self::Array(a, f) => Self::inline(&a.data, *f),
                _ => self.clone(),
            };
        }
        let data = match self {
            Self::Array(a, _) => Rc::clone(&a.data),
            _ => Rc::new(self.data().into_owned()),
        };
        Self::Array(
            Rc::new(Array {
                shape,
                data,
                mark: None,
                misfits: Cache::default(),
            }),
            **self,
        )
    }

    pub fn shared_data(&self) -> Option<&Rc<Data>> {
        match self {
            Self::Array(a, _) => Some(&a.data),
            _ => None,
        }
    }

    pub fn data_mut(&mut self, copied: &mut bool) -> &mut Data {
        let Self::Array(a, _) = self else {
            unreachable!("indexed scalar")
        };
        let a = Rc::make_mut(a);
        a.misfits.take();
        *copied = Rc::strong_count(&a.data) > 1;
        Rc::make_mut(&mut a.data)
    }

    /// The index of the untyped numbers in an array, `None` for a scalar.
    pub(crate) fn misfits(&self) -> Option<&Misfits> {
        match self {
            Self::Array(a, _) if !a.shape.is_empty() => {
                Some(a.misfits.get(|| Misfits::of_tensor(self)))
            }
            _ => None,
        }
    }

    /// The array's index, taken out while its elements change.
    pub(crate) fn take_misfits(&mut self) -> Cache {
        match self {
            Self::Array(a, _) => Rc::get_mut(a).map(|a| a.misfits.take()).unwrap_or_default(),
            _ => Cache::default(),
        }
    }

    /// Puts back what [`Self::take_misfits`] took, with the elements of
    /// the blocks written read again.
    pub(crate) fn put_misfits(&mut self, mut kept: Cache, starts: &[usize], block: usize) {
        let Some(of) = kept.known() else { return };
        for &s in starts {
            of.elements(self, s..s + block);
        }
        if let Self::Array(a, _) = self {
            if let Some(a) = Rc::get_mut(a) {
                a.misfits = kept;
            }
        }
    }

    pub(crate) fn array_data(&self) -> Option<&Data> {
        match self {
            Self::Array(a, _) => Some(&a.data),
            _ => None,
        }
    }

    pub fn i128_at(&self, i: usize) -> i128 {
        match self {
            Self::Array(a, _) => a.data.i128_at(i),
            Self::Bool(x, _) => i128::from(*x),
            Self::I4(x, _) | Self::I8(x, _) => i128::from(*x),
            Self::I16(x, _) => i128::from(*x),
            Self::I32(x, _) => i128::from(*x),
            Self::I64(x, _) => i128::from(*x),
            Self::U8(x, _) => i128::from(*x),
            Self::U16(x, _) => i128::from(*x),
            Self::U32(x, _) => i128::from(*x),
            Self::U64(x, _) => i128::from(*x),
            _ => self.f64_at(i) as i128,
        }
    }

    pub fn f64_at(&self, i: usize) -> f64 {
        match self {
            Self::Array(a, _) => a.data.f64_at(i),
            Self::F64(x, _) => *x,
            Self::F32(x, _) => f64::from(*x),
            Self::F16(x, _) => round::decode(*x, F16),
            Self::Bf16(x, _) => f64::from(round::bf16_to_f32(*x)),
            Self::F8E4M3(x, _) => round::decode(u16::from(*x), F8E4M3),
            Self::F8E5M2(x, _) => round::decode(u16::from(*x), F8E5M2),
            _ => self.i128_at(i) as f64,
        }
    }

    pub fn bool_at(&self, i: usize) -> bool {
        match self {
            Self::Array(a, _) => a.data.bool_at(i),
            _ => self.f64_at(i) != 0.0,
        }
    }

    pub fn values_f32(&self) -> Cow<'_, [f32]> {
        match self {
            Self::Array(a, _) => a.data.as_f32(),
            Self::F32(x, _) => Cow::Borrowed(std::slice::from_ref(x)),
            _ => Cow::Owned(vec![self.f64_at(0) as f32]),
        }
    }

    pub fn values_f64(&self) -> Cow<'_, [f64]> {
        match self {
            Self::Array(a, _) => a.data.as_f64(),
            Self::F64(x, _) => Cow::Borrowed(std::slice::from_ref(x)),
            _ => Cow::Owned(vec![self.f64_at(0)]),
        }
    }
}

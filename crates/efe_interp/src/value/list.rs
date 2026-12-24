//! A settled list of i64s holds raw integers. Any value with additional
//! state, including a weak integer, uses the general representation.

use std::ops::Range;
use std::rc::Rc;

use efe_parser::{Dtype, ElemType};

use super::{Tensor, Value, Was};
use crate::carried::{RtDt, RtKind, RtTy};

#[derive(Debug, Clone)]
pub(crate) enum Items {
    Values(Vec<Value>),
    I64(Vec<i64>),
}

impl Default for Items {
    fn default() -> Self {
        Self::Values(Vec::new())
    }
}

fn plain_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Tensor(Tensor::I64(n, flags)) if *flags == Default::default() => Some(*n),
        _ => None,
    }
}

pub(crate) fn integer(n: i64) -> Value {
    Value::Tensor(Tensor::i64(n))
}

impl Items {
    pub(crate) fn pack(&mut self, ty: &RtTy) {
        if !matches!(&ty.kind, RtKind::Tensor {
            dt: RtDt::Known(ElemType::Num(Dtype::I64)), dims: Some(dims),
        } if dims.is_empty())
        {
            return;
        }
        if let Self::Values(values) = self {
            if let Some(ints) = values.iter().map(plain_i64).collect::<Option<Vec<_>>>() {
                *self = Self::I64(ints);
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Values(v) => v.len(),
            Self::I64(v) => v.len(),
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<Value> {
        match self {
            Self::Values(v) => v.get(index).cloned(),
            Self::I64(v) => v.get(index).copied().map(integer),
        }
    }

    /// Item `index` where items are kept as values.
    pub(crate) fn value(&self, index: usize) -> Option<&Value> {
        match self {
            Self::Values(v) => v.get(index),
            Self::I64(_) => None,
        }
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Self {
        match self {
            Self::Values(v) => Self::Values(v[range].to_vec()),
            Self::I64(v) => Self::I64(v[range].to_vec()),
        }
    }

    pub(crate) fn values_mut(&mut self) -> &mut Vec<Value> {
        if let Self::I64(v) = self {
            *self = Self::Values(v.iter().copied().map(integer).collect());
        }
        let Self::Values(v) = self else {
            unreachable!()
        };
        v
    }

    pub(crate) fn into_values(self) -> Vec<Value> {
        match self {
            Self::Values(v) => v,
            Self::I64(v) => v.into_iter().map(integer).collect(),
        }
    }

    pub(crate) fn push(&mut self, value: Value) {
        if let (Self::I64(v), Some(n)) = (&mut *self, plain_i64(&value)) {
            v.push(n);
        } else {
            self.values_mut().push(value);
        }
    }

    pub(crate) fn pop(&mut self) {
        match self {
            Self::Values(v) => {
                v.pop();
            }
            Self::I64(v) => {
                v.pop();
            }
        }
    }

    pub(crate) fn insert(&mut self, index: usize, value: Value) {
        if let (Self::I64(v), Some(n)) = (&mut *self, plain_i64(&value)) {
            v.insert(index, n);
        } else {
            self.values_mut().insert(index, value);
        }
    }

    pub(crate) fn remove(&mut self, index: usize) {
        match self {
            Self::Values(v) => {
                v.remove(index);
            }
            Self::I64(v) => {
                v.remove(index);
            }
        }
    }

    pub(crate) fn set(&mut self, index: usize, value: Value) {
        if let (Self::I64(v), Some(n)) = (&mut *self, plain_i64(&value)) {
            v[index] = n;
        } else {
            self.values_mut()[index] = value;
        }
    }

    pub(crate) fn take(&mut self, index: usize, was: Was) -> Value {
        match self {
            Self::I64(v) => integer(v[index]),
            Self::Values(v) => std::mem::replace(&mut v[index], Value::Moved(was)),
        }
    }

    pub(crate) fn append(&mut self, other: Self) {
        match (&mut *self, other) {
            (Self::I64(a), Self::I64(mut b)) => a.append(&mut b),
            (a, Self::Values(b)) => {
                for value in b {
                    a.push(value);
                }
            }
            (Self::Values(a), Self::I64(b)) => a.extend(b.into_iter().map(integer)),
        }
    }
}

/// Shared vectors clone only when moving out of a shared list.
pub(crate) fn take_items(list: Rc<super::ListVal>) -> Items {
    match Rc::try_unwrap(list) {
        Ok(mut list) => std::mem::take(&mut list.items),
        Err(shared) => shared.items.clone(),
    }
}

//! A settled list of `i64`s or `u8`s holds raw integers (decisions 169 and
//! 223). Any value with additional state, including a weak integer, uses the
//! general representation.

use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

use efe_parser::{Dtype, ElemType};

use super::tensor::Flags;
use super::{Tensor, Value, Was};
use crate::carried::{RtDt, RtKind, RtTy};

/// An integer type whose lists are packed.
trait Packed: Copy {
    /// The number `value` is, if it is a settled scalar of exactly this type:
    /// one with nothing that the number alone would lose.
    fn of(value: &Value) -> Option<Self>;

    fn value(self) -> Value;
}

/// The packed types, by the name of their scalars' [`Tensor`] variant.
macro_rules! packed {
    ($($name:ident($ty:ty)),+) => {
        #[derive(Debug, Clone)]
        pub(crate) enum Items {
            Values(Vec<Value>),
            $($name(Vec<$ty>),)+
        }

        $(impl Packed for $ty {
            fn of(value: &Value) -> Option<Self> {
                match value {
                    Value::Tensor(Tensor::$name(n, flags)) if *flags == Flags::default() => {
                        Some(*n)
                    }
                    _ => None,
                }
            }

            fn value(self) -> Value {
                Value::Tensor(Tensor::$name(self, Flags::default()))
            }
        }

        impl From<Vec<$ty>> for Items {
            fn from(numbers: Vec<$ty>) -> Self {
                Self::$name(numbers)
            }
        })+

        /// `values` packed as numbers of type `d`, if that loses nothing.
        fn pack_as(d: Dtype, values: &[Value]) -> Option<Items> {
            match d {
                $(Dtype::$name => numbers::<$ty>(values).map(Items::$name),)+
                _ => None,
            }
        }
    };
}

packed!(I64(i64), U8(u8));

/// `match` on [`Items`] with one arm for the packed types, each of which has a
/// `Vec` of its numbers.
macro_rules! on_items {
    ($items:expr, $values:ident => $kept:expr, $numbers:ident => $raw:expr $(,)?) => {
        match $items {
            Items::Values($values) => $kept,
            Items::I64($numbers) => $raw,
            Items::U8($numbers) => $raw,
        }
    };
}

impl Default for Items {
    fn default() -> Self {
        Self::Values(Vec::new())
    }
}

/// Every value's number, in just the memory they take.
fn numbers<T: Packed>(values: &[Value]) -> Option<Vec<T>> {
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        out.push(T::of(value)?);
    }
    Some(out)
}

impl Items {
    /// Packs the items of a list that carries `ty`, if they aren't packed and can be.
    pub(crate) fn pack(&mut self, ty: &RtTy) {
        let Self::Values(values) = self else {
            return;
        };
        if let RtKind::Tensor {
            dt: RtDt::Known(ElemType::Num(d)),
            dims: Some(dims),
        } = &ty.kind
        {
            if let Some(packed) = dims.is_empty().then(|| pack_as(*d, values)).flatten() {
                *self = packed;
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        on_items!(self, v => v.len(), v => v.len())
    }

    pub(crate) fn get(&self, index: usize) -> Option<Value> {
        on_items!(self, v => v.get(index).cloned(), v => v.get(index).map(|n| n.value()))
    }

    /// The items in order: borrowed where they are kept as values, else made
    /// from their numbers.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Cow<'_, Value>> {
        (0..self.len())
            .map(move |i| on_items!(self, v => Cow::Borrowed(&v[i]), v => Cow::Owned(v[i].value())))
    }

    /// Item `index` where items are kept as values.
    pub(crate) fn value(&self, index: usize) -> Option<&Value> {
        on_items!(self, v => v.get(index), _v => None)
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Self {
        on_items!(self, v => Self::Values(v[range].to_vec()), v => v[range].to_vec().into())
    }

    pub(crate) fn values_mut(&mut self) -> &mut Vec<Value> {
        if !matches!(self, Self::Values(_)) {
            *self = Self::Values(std::mem::take(self).into_values());
        }
        let Self::Values(v) = self else {
            unreachable!()
        };
        v
    }

    pub(crate) fn into_values(self) -> Vec<Value> {
        on_items!(self, v => v, v => v.into_iter().map(Packed::value).collect())
    }

    pub(crate) fn push(&mut self, value: Value) {
        on_items!(self, v => return v.push(value), v => {
            if let Some(n) = Packed::of(&value) {
                return v.push(n);
            }
        });
        self.values_mut().push(value);
    }

    pub(crate) fn pop(&mut self) {
        on_items!(self, v => { v.pop(); }, v => { v.pop(); });
    }

    pub(crate) fn insert(&mut self, index: usize, value: Value) {
        on_items!(self, v => return v.insert(index, value), v => {
            if let Some(n) = Packed::of(&value) {
                return v.insert(index, n);
            }
        });
        self.values_mut().insert(index, value);
    }

    pub(crate) fn remove(&mut self, index: usize) {
        on_items!(self, v => { v.remove(index); }, v => { v.remove(index); });
    }

    pub(crate) fn set(&mut self, index: usize, value: Value) {
        on_items!(self, v => { v[index] = value; return; }, v => {
            if let Some(n) = Packed::of(&value) {
                v[index] = n;
                return;
            }
        });
        self.values_mut()[index] = value;
    }

    /// Item `index`, moved out: `Moved` stays in its place. A packed number is copied.
    pub(crate) fn take(&mut self, index: usize, was: Was) -> Value {
        on_items!(
            self,
            v => std::mem::replace(&mut v[index], Value::Moved(was)),
            v => v[index].value(),
        )
    }

    pub(crate) fn append(&mut self, other: Self) {
        match (&mut *self, other) {
            (Self::I64(a), Self::I64(mut b)) => a.append(&mut b),
            (Self::U8(a), Self::U8(mut b)) => a.append(&mut b),
            (_, other) => {
                for value in other.into_values() {
                    self.push(value);
                }
            }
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

#[cfg(test)]
mod tests {
    use super::super::{ListVal, same_values};
    use super::*;
    use crate::map::{hash, key_eq};

    /// The types whose lists are packed.
    const PACKED: [Dtype; 2] = [Dtype::I64, Dtype::U8];

    fn scalar(d: Dtype) -> Rc<RtTy> {
        Rc::new(RtTy {
            kind: RtKind::Tensor {
                dt: RtDt::Known(ElemType::Num(d)),
                dims: Some(Box::new([])),
            },
            flags: 0,
        })
    }

    fn number(d: Dtype, n: i128) -> Value {
        Value::Tensor(Tensor::integer(d, n).expect("it fits"))
    }

    fn numbers(d: Dtype, of: &[i128]) -> Vec<Value> {
        of.iter().map(|&n| number(d, n)).collect()
    }

    fn weak(n: i64) -> Value {
        Value::Tensor(Tensor::i64(n).with_weak(true))
    }

    fn packed(d: Dtype, of: &[i128]) -> Items {
        let mut items = Items::Values(numbers(d, of));
        items.pack(&scalar(d));
        assert!(is_packed(&items), "{d:?}");
        items
    }

    fn is_packed(items: &Items) -> bool {
        !matches!(items, Items::Values(_))
    }

    fn list(d: Dtype, items: &Items) -> Value {
        Value::List(Rc::new(ListVal::with_items(items.clone(), scalar(d))))
    }

    /// Asserts that nothing tells `a`, stored in any way, from `b`, whose items
    /// are values.
    fn alike(d: Dtype, a: &Items, b: &Items, m: &efe_ir::Module) {
        let (x, y) = (list(d, a), list(d, b));
        assert_eq!(a.len(), b.len());
        for i in 0..=a.len() {
            assert_eq!(a.get(i), b.get(i), "item {i}");
        }
        assert!(a.iter().eq(b.iter()));
        assert!(same_values(&x, &y) && same_values(&y, &x));
        assert!(key_eq(&x, &y) && key_eq(&y, &x));
        assert_eq!(hash(&x), hash(&y));
        let text = |v| crate::format::value_text(v, m);
        assert_eq!(text(&x), text(&y));
    }

    struct R(u64);
    impl R {
        fn n(&mut self, k: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % k as u64) as usize
        }
    }

    /// Random changes to a packed list and to the same list kept as values.
    /// They stay alike, and numbers of its own type never unpack it.
    #[test]
    fn a_packed_list_changes_as_one_of_values_does() {
        let m = efe_ir::lower_source("fn main() {}").expect("lowers");
        let mut r = R(0x5851_F42D_4C95_7F2D);
        for d in PACKED {
            let (least, most) = super::super::int_range(d);
            let edges = [least, most, 0, 1, 7, 100];
            let (mut a, mut b) = (packed(d, &[]), Items::default());
            for step in 0..4_000 {
                let (n, len) = (edges[r.n(6)], a.len());
                let v = number(d, n);
                match r.n(9) {
                    0 | 1 => {
                        a.push(v.clone());
                        b.push(v);
                    }
                    2 => {
                        let i = r.n(len + 1);
                        a.insert(i, v.clone());
                        b.insert(i, v);
                    }
                    3 if len > 0 => {
                        a.pop();
                        b.pop();
                    }
                    4 if len > 0 => {
                        let i = r.n(len);
                        a.remove(i);
                        b.remove(i);
                    }
                    5 if len > 0 => {
                        let i = r.n(len);
                        a.set(i, v.clone());
                        b.set(i, v);
                    }
                    6 if len > 0 => {
                        let i = r.n(len);
                        let out = a.take(i, Was::default());
                        assert_eq!(out, b.take(i, Was::default()));
                        // A number that is taken stays, so no gap can show.
                        assert_eq!(a.get(i), Some(out));
                        a.set(i, v.clone());
                        b.set(i, v);
                    }
                    7 => {
                        let more = [n, 1, most];
                        // Either way of storing joins either.
                        a.append(match r.n(2) {
                            0 => packed(d, &more),
                            _ => Items::Values(numbers(d, &more)),
                        });
                        b.append(match r.n(2) {
                            0 => packed(d, &more),
                            _ => Items::Values(numbers(d, &more)),
                        });
                    }
                    8 if len > 12 => {
                        let i = r.n(len);
                        let j = i + r.n(len - i + 1);
                        a = a.slice(i..j);
                        b = b.slice(i..j);
                    }
                    _ => {}
                }
                assert!(is_packed(&a) && !is_packed(&b), "{d:?}, step {step}");
                alike(d, &a, &b, &m);
            }
            assert_eq!(a.clone().into_values(), b.clone().into_values());
            // Anything else goes in too, and the list is one of values from then on.
            a.push(weak(3));
            b.push(weak(3));
            assert!(!is_packed(&a));
            alike(d, &a, &b, &m);
        }
    }

    /// Only settled numbers of the list's own type are packed.
    #[test]
    fn a_list_is_packed_only_where_nothing_is_lost() {
        for d in PACKED {
            let mut mixed = numbers(d, &[1, 2]);
            for other in [weak(3), Value::Moved(Was::default()), number(Dtype::I32, 3)] {
                mixed.push(other);
                let mut items = Items::Values(mixed.clone());
                items.pack(&scalar(d));
                assert!(!is_packed(&items), "{d:?} with {:?}", mixed.last());
                mixed.pop();
            }
            for ty in [
                RtTy::default(),
                RtTy {
                    kind: RtKind::Str,
                    flags: 0,
                },
            ] {
                let mut items = Items::Values(mixed.clone());
                items.pack(&ty);
                assert!(!is_packed(&items), "{d:?}");
            }
        }
    }

    /// A packed list equals just the lists that it would equal with its items as
    /// values, on either side.
    #[test]
    fn a_packed_list_equals_what_one_of_values_does() {
        for d in PACKED {
            let own = [1, 100, 7];
            let (a, b) = (packed(d, &own), Items::Values(numbers(d, &own)));
            let (x, y) = (list(d, &a), list(d, &b));
            let mut others = Vec::new();
            for of in [&own[..], &[1, 100, 8], &[2, 100, 7], &[1, 100], &[]] {
                for e in [Dtype::I64, Dtype::I32, Dtype::U8, Dtype::I8] {
                    let values = Items::Values(numbers(e, of));
                    let mut stored = values.clone();
                    stored.pack(&scalar(e));
                    others.extend([list(e, &values), list(e, &stored)]);
                }
                let values = of.iter().map(|&n| weak(n as i64)).collect();
                others.push(list(d, &Items::Values(values)));
            }
            let mut equal = [0, 0];
            for o in &others {
                for (k, eq) in [same_values, key_eq].into_iter().enumerate() {
                    assert_eq!(eq(&x, o), eq(&y, o), "{d:?}: {o:?}");
                    assert_eq!(eq(o, &x), eq(o, &y), "{d:?}: {o:?}");
                    equal[k] += usize::from(eq(&x, o));
                }
            }
            // By type. A key of numbers without a type yet is equal too (decision 305).
            assert_eq!(equal, [2, 3], "{d:?}");
            // Nor does it matter for items of another kind.
            let ones =
                || Value::Tensor(Tensor::new(vec![2], super::super::Data::F32(vec![1.0; 2])));
            let float = |x| Value::Tensor(Tensor::scalar(super::super::Data::F32(vec![x])));
            for items in [
                vec![float(1.0), float(100.0), float(7.0)],
                vec![float(1.5), float(100.0), float(8.0)],
                vec![ones(), ones(), ones()],
                vec![Value::Tensor(Tensor::bool(true)); 3],
                vec![Value::Str(Rc::new("1".to_owned())); 3],
                vec![list(d, &a); 3],
            ] {
                let o = Value::List(Rc::new(ListVal::new(items, Rc::new(RtTy::default()))));
                for eq in [same_values, key_eq] {
                    assert_eq!(eq(&x, &o), eq(&y, &o), "{o:?}");
                    assert_eq!(eq(&o, &x), eq(&o, &y), "{o:?}");
                }
            }
        }
    }
}

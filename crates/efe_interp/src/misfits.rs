//! Which untyped numbers in a value can't become which number types, so a
//! check can tell after the value has moved out (decision 292).
//!
//! An untyped number takes the type it meets, and 300 meeting `u8` is an
//! error naming the first number that doesn't fit and its place. Where such a
//! value moves out of a struct, list or map that a later write still checks,
//! the place keeps the error each type would give ([`Left`]).
//!
//! Finding them means reading every number, and a loop would do that in every
//! pass. So a list, map or tensor that was asked once keeps an index of its
//! misfits ([`Misfits`]): a change notes its place in logarithmic time, and the
//! next question reads only the places noted. One that was never asked has none.
//! An enum never changes, so what was found in one is remembered ([`Memo`]).
//!
//! Numbers count as one class if they meet the same part of a type and don't
//! fit the same types. In a struct or enum that part is a type parameter, so an
//! enum that holds itself has as few classes as one that doesn't.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use efe_check::ty::{Dt, Ty};
use efe_ir::FieldLayout;
use efe_parser::{Dtype, ElemType};
use efe_resolve::DefId;

use crate::carried::{RtTy, Types, WEAK};
use crate::value::{Data, EnumVal, Tensor, Value, float_holds, int_range, is_float};

/// A set of number types, one bit each, in the order of [`TYPES`].
type Kinds = u16;

const TYPES: [Dtype; 15] = [
    Dtype::I4,
    Dtype::I8,
    Dtype::I16,
    Dtype::I32,
    Dtype::I64,
    Dtype::U8,
    Dtype::U16,
    Dtype::U32,
    Dtype::U64,
    Dtype::F16,
    Dtype::Bf16,
    Dtype::F32,
    Dtype::F64,
    Dtype::F8E4M3,
    Dtype::F8E5M2,
];

/// One step from a value's type to a part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The items of a list.
    Item,
    /// The keys of a map.
    Key,
    /// The values of a map.
    Value,
    /// What the type parameter at this place of a struct or enum stands for.
    Arg(usize),
}

/// The parts of a type on the way to a number, the outermost first. A value adds one
/// step in front of the way inside it and shares the rest, so that a value nested `n`
/// levels deep keeps `n` steps in all. A copy at each level would take `n * n / 2`.
#[derive(Debug, Clone, Default)]
struct Route(Option<Rc<Step>>);

#[derive(Debug)]
struct Step {
    part: Part,
    rest: Route,
    /// How many steps there are from here on.
    len: usize,
}

impl Route {
    /// `part`, and then `self`.
    fn under(&self, part: Part) -> Self {
        Self(Some(Rc::new(Step {
            part,
            rest: self.clone(),
            len: self.len() + 1,
        })))
    }

    fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |s| s.len)
    }

    /// The first step, and the rest.
    fn split(&self) -> Option<(Part, &Self)> {
        self.0.as_deref().map(|s| (s.part, &s.rest))
    }

    fn steps(&self) -> impl Iterator<Item = Part> + '_ {
        let mut route = self;
        std::iter::from_fn(move || {
            let (part, rest) = route.split()?;
            route = rest;
            Some(part)
        })
    }
}

/// Without recursion, and only as far as the two don't share their steps.
impl PartialEq for Route {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let (mut a, mut b) = (self, other);
        while let (Some(x), Some(y)) = (&a.0, &b.0) {
            if Rc::ptr_eq(x, y) {
                return true;
            }
            if x.part != y.part {
                return false;
            }
            (a, b) = (&x.rest, &y.rest);
        }
        true
    }
}

/// Without recursion: the steps that nothing else shares go one after the other.
impl Drop for Route {
    fn drop(&mut self) {
        let mut next = self.0.take();
        while let Some(mut step) = next.and_then(|s| Rc::try_unwrap(s).ok()) {
            next = step.rest.0.take();
        }
    }
}

/// The numbers of a value that meet one part of its type and don't fit the
/// same types.
#[derive(Debug, Clone, PartialEq)]
struct Class {
    route: Route,
    kinds: Kinds,
}

/// Where an error says a number is: the last step to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// It is the value.
    Whole,
    /// An item of a list, by its index.
    Item(usize),
    /// The key of a map's entry.
    Key(usize),
    /// The value of a map's entry.
    Value(usize),
    /// Field `.2` of a struct, or of variant `.1` of an enum.
    Field(DefId, Option<u32>, usize),
}

/// The first number of a class in a value.
#[derive(Debug, Clone)]
pub(crate) struct Left {
    class: Class,
    /// The number, in a tensor of one element if it is in a tensor.
    pub(crate) number: Tensor,
    pub(crate) place: Place,
}

impl Left {
    /// The part of the value's type it meets.
    pub(crate) fn route(&self) -> impl Iterator<Item = Part> + '_ {
        self.class.route.steps()
    }

    /// The element-type variable that it meets in a value of type `ty`, if it does.
    pub(crate) fn meets(&self, ty: &Ty) -> Option<DefId> {
        let mut ty = ty;
        for part in self.route() {
            ty = match (part, ty) {
                (Part::Item, Ty::List { args }) | (Part::Key, Ty::Map { args }) => args.first()?,
                (Part::Value, Ty::Map { args }) => args.get(1)?,
                (Part::Arg(k), Ty::Struct { args, .. } | Ty::Enum { args, .. }) => args.get(k)?,
                _ => return None,
            };
        }
        match ty {
            Ty::Tensor(t) => match t.dtype {
                Dt::Param(var) => Some(var),
                _ => None,
            },
            _ => None,
        }
    }

    /// True if it can't become `e`.
    pub(crate) fn refuses(&self, e: ElemType) -> bool {
        holds(self.class.kinds, e)
    }
}

/// The first number of each class, in the order a conversion meets them.
pub(crate) type Lefts = Rc<Vec<Left>>;

/// The types the untyped number at `i` of `t` can't become, though its kind
/// could: a float never becomes an integer, which its type says already.
fn kinds_at(t: &Tensor, i: usize) -> Kinds {
    crate::work::compared();
    let float = t.is_float();
    let (int, real) = if float {
        (0, t.f64_at(i))
    } else {
        let n = t.i128_at(i);
        (n, n as f64)
    };
    let mut kinds = 0;
    for (k, d) in TYPES.into_iter().enumerate() {
        let fits = if is_float(d) {
            float_holds(real, d)
        } else if float {
            continue;
        } else {
            let (lo, hi) = int_range(d);
            (lo..=hi).contains(&int)
        };
        if !fits {
            kinds |= 1 << k;
        }
    }
    kinds
}

/// Every float type: what an integer computed with `/` can't become.
fn floats() -> Kinds {
    (0..TYPES.len())
        .filter(|&k| is_float(TYPES[k]))
        .fold(0, |f, k| f | 1 << k)
}

/// True if `kinds` holds `e`.
fn holds(kinds: Kinds, e: ElemType) -> bool {
    let ElemType::Num(d) = e else { return false };
    TYPES
        .iter()
        .position(|x| *x == d)
        .is_some_and(|k| kinds & 1 << k != 0)
}

/// An index of the misfits of a list, a map or a tensor: for each class, where
/// its numbers are. A list's item or a tensor's element is its index. Entry `e`
/// of a map is `2 e` for its key and `2 e + 1` for its value, holes counted.
#[derive(Debug, Default)]
pub(crate) struct Misfits {
    classes: Vec<(Class, Places)>,
    /// Places written since the last question.
    unread: Places,
    /// Of a map: how many entries are holes before each.
    holes: Holes,
    /// The last answer, until something changes.
    left: Option<Lefts>,
}

impl Misfits {
    /// Of a list or tensor with `n` places.
    fn all(n: usize) -> Self {
        Self {
            unread: Places::all(n),
            ..Self::default()
        }
    }

    /// Of a map's entries, holes included.
    fn of_entries(entries: &[Option<(Value, Value)>]) -> Self {
        let mut all = Self::all(2 * entries.len());
        for (e, entry) in entries.iter().enumerate() {
            all.holes.push();
            if entry.is_none() {
                all.entry(Some(e));
            }
        }
        all
    }

    /// Something else is at `at` now.
    pub(crate) fn put(&mut self, at: usize) {
        self.clear(at);
        self.unread.insert(at);
    }

    /// Nothing is at `at` now.
    pub(crate) fn clear(&mut self, at: usize) {
        self.left = None;
        self.unread.remove(at);
        for (_, places) in &mut self.classes {
            places.remove(at);
        }
    }

    /// What was at `from` or after it has moved by one place, up or down.
    pub(crate) fn shift(&mut self, from: usize, up: bool) {
        self.left = None;
        let sets = self.classes.iter_mut().map(|(_, places)| places);
        for places in sets.chain([&mut self.unread]) {
            places.shift(from, up);
        }
    }

    /// An entry was added to the map, or removed at `hole`.
    pub(crate) fn entry(&mut self, hole: Option<usize>) {
        match hole {
            Some(e) => {
                self.clear(2 * e);
                self.clear(2 * e + 1);
                self.holes.add(e);
            }
            None => {
                let e = self.holes.0.len();
                self.holes.push();
                self.put(2 * e);
                self.put(2 * e + 1);
            }
        }
    }

    fn add(&mut self, class: Class, at: usize) {
        match self.classes.iter_mut().find(|(c, _)| *c == class) {
            Some((_, places)) => {
                places.insert(at);
            }
            None => {
                let mut places = Places::default();
                places.insert(at);
                self.classes.push((class, places));
            }
        }
    }

    /// The first place of each class that has one.
    fn firsts(&self) -> impl Iterator<Item = (&Class, usize)> {
        self.classes
            .iter()
            .filter_map(|(c, places)| Some((c, places.first()?)))
    }

    /// What a list or map leaves. `inside` finds it in what is at a place, `part`
    /// is the part of the type that meets, and `place` what an error calls it.
    fn answer(
        &mut self,
        inside: impl Fn(usize) -> Lefts,
        part: impl Fn(usize) -> Part,
        place: impl Fn(usize, &Holes) -> Place,
    ) -> Lefts {
        if let Some(left) = &self.left {
            return Rc::clone(left);
        }
        for at in std::mem::take(&mut self.unread).iter() {
            for l in inside(at).iter() {
                let route = l.class.route.under(part(at));
                let kinds = l.class.kinds;
                self.add(Class { route, kinds }, at);
            }
        }
        let mut out: Vec<(usize, usize, Left)> = Vec::new();
        for (class, at) in self.firsts() {
            let of = inside(at);
            let Some((_, rest)) = class.route.split() else {
                continue;
            };
            let same = |l: &Left| l.class.kinds == class.kinds && l.class.route == *rest;
            if let Some(j) = of.iter().position(same) {
                let left = Left {
                    class: class.clone(),
                    number: of[j].number.clone(),
                    place: match of[j].place {
                        Place::Whole => place(at, &self.holes),
                        deeper => deeper,
                    },
                };
                out.push((at, j, left));
            }
        }
        out.sort_by_key(|(at, j, _)| (*at, *j));
        let left = Rc::new(out.into_iter().map(|(_, _, l)| l).collect());
        self.left = Some(Rc::clone(&left));
        left
    }

    /// The first element of each class of the tensor `t`, in order.
    fn elements(&mut self, t: &Tensor) -> Vec<(usize, Kinds)> {
        for i in std::mem::take(&mut self.unread).iter() {
            let kinds = kinds_at(t, i);
            if kinds != 0 {
                let route = Route::default();
                self.add(Class { route, kinds }, i);
            }
        }
        let mut firsts: Vec<_> = self.firsts().map(|(c, i)| (i, c.kinds)).collect();
        firsts.sort_unstable();
        firsts
    }
}

/// Where a list, map or tensor keeps its index once asked. No part of its
/// value: a copy starts without one, and all are equal.
#[derive(Debug, Default)]
pub(crate) struct Cache(RefCell<Option<Box<Misfits>>>);

impl Cache {
    /// The index to update, if there is one.
    pub(crate) fn known(&mut self) -> Option<&mut Misfits> {
        self.0.get_mut().as_deref_mut()
    }

    pub(crate) fn take(&mut self) -> Self {
        std::mem::take(self)
    }

    /// The places to read before the next answer, or `None` if there is one.
    fn unread(&self, find: impl FnOnce() -> Misfits) -> Option<Vec<usize>> {
        let mut index = self.0.borrow_mut();
        let of = index.get_or_insert_with(|| Box::new(find()));
        of.left.is_none().then(|| of.unread.iter().collect())
    }

    fn with<T>(&self, find: impl FnOnce() -> Misfits, f: impl FnOnce(&mut Misfits) -> T) -> T {
        f(self.0.borrow_mut().get_or_insert_with(|| Box::new(find())))
    }
}

impl Clone for Cache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Cache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// What was found in enum values, by address. A weak reference keeps the
/// address from naming another value; those of dropped values go once they are
/// half of all.
#[derive(Debug, Default)]
pub(crate) struct Memo {
    found: HashMap<*const EnumVal, (Weak<EnumVal>, Lefts)>,
    limit: usize,
}

impl Memo {
    fn get(&self, e: &Rc<EnumVal>) -> Option<Lefts> {
        self.found.get(&Rc::as_ptr(e)).map(|(_, l)| Rc::clone(l))
    }

    fn set(&mut self, e: &Rc<EnumVal>, left: Lefts) {
        if self.found.len() >= self.limit {
            self.found.retain(|_, (e, _)| e.strong_count() > 0);
            self.limit = (2 * self.found.len()).max(256);
        }
        self.found.insert(Rc::as_ptr(e), (Rc::downgrade(e), left));
    }
}

/// A sorted set of places in a list, in blocks that each add an offset to what
/// they hold. An item added or removed before others moves them all by one, which
/// changes one block and the offsets of those after it: far less than the list
/// itself moves.
#[derive(Debug, Default)]
struct Places(Vec<(i64, Vec<i64>)>);

/// The most places in a block.
const BLOCK: usize = 512;

impl Places {
    /// The places before `n`.
    fn all(n: usize) -> Self {
        let n = signed(n);
        let block = |from: i64| (from, (0..(n - from).min(signed(BLOCK))).collect());
        Self((0..n).step_by(BLOCK).map(block).collect())
    }

    /// The first block that ends at `at` or after it.
    fn block(&self, at: i64) -> usize {
        self.0
            .partition_point(|(by, of)| of.last().is_none_or(|last| last + by < at))
    }

    fn insert(&mut self, at: usize) {
        let at = signed(at);
        // After the last block's places: into that block.
        let b = self.block(at).min(self.0.len().saturating_sub(1));
        let Some((by, of)) = self.0.get_mut(b) else {
            self.0.push((at, vec![0]));
            return;
        };
        if let Err(i) = of.binary_search(&(at - *by)) {
            of.insert(i, at - *by);
        }
        if of.len() > BLOCK {
            let half = (*by, of.split_off(BLOCK / 2));
            self.0.insert(b + 1, half);
        }
    }

    fn remove(&mut self, at: usize) {
        let at = signed(at);
        let b = self.block(at);
        let Some((by, of)) = self.0.get_mut(b) else {
            return;
        };
        if let Ok(i) = of.binary_search(&(at - *by)) {
            of.remove(i);
        }
        if of.is_empty() {
            self.0.remove(b);
        }
    }

    /// Those from `from` on move by one place, up or down.
    fn shift(&mut self, from: usize, up: bool) {
        let from = signed(from);
        let step = if up { 1 } else { -1 };
        let b = self.block(from);
        let mut later = self.0.iter_mut().skip(b);
        if let Some((by, of)) = later.next() {
            let i = of.partition_point(|at| at + *by < from);
            of[i..].iter_mut().for_each(|at| *at += step);
        }
        later.for_each(|(by, _)| *by += step);
    }

    fn first(&self) -> Option<usize> {
        self.iter().next()
    }

    fn iter(&self) -> impl Iterator<Item = usize> {
        let place = |at: i64| usize::try_from(at).unwrap_or(0);
        let blocks = self.0.iter();
        blocks.flat_map(move |(by, of)| of.iter().map(move |at| place(at + by)))
    }
}

/// A place as a number that an offset may take below zero.
fn signed(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// How many removed entries come before each entry of a map: a Fenwick tree
/// over the entries, so a removal, a new entry and a question each take
/// logarithmic time.
#[derive(Debug, Clone, Default)]
struct Holes(Vec<u32>);

impl Holes {
    fn push(&mut self) {
        // Node `i`, from 1, holds the sum over the `i & -i` entries ending there.
        let i = self.0.len() + 1;
        let (mut sum, mut j) = (0, i - 1);
        while j > i - (i & i.wrapping_neg()) {
            sum += self.0[j - 1];
            j -= j & j.wrapping_neg();
        }
        self.0.push(sum);
    }

    fn add(&mut self, e: usize) {
        let mut i = e + 1;
        while i <= self.0.len() {
            self.0[i - 1] += 1;
            i += i & i.wrapping_neg();
        }
    }

    fn before(&self, e: usize) -> usize {
        let (mut sum, mut i) = (0, e);
        while i > 0 {
            sum += self.0[i - 1] as usize;
            i -= i & i.wrapping_neg();
        }
        sum
    }
}

/// True if `v` holds an untyped number.
pub(crate) fn holds_weak(v: &Value) -> bool {
    let weak = |t: &RtTy| t.flags & WEAK != 0;
    match v {
        Value::Tensor(t) => t.weak,
        Value::List(l) => weak(&l.elem),
        Value::Map(m) => weak(&m.key) || weak(&m.val),
        Value::Enum(e) => e.ty.as_deref().is_some_and(weak),
        Value::Struct(a) => a.fields.iter().any(holds_weak),
        // By the type it left.
        Value::Moved(was) => was.ty().is_some_and(|t| weak(t)),
        _ => false,
    }
}

/// True if a number of the untyped tensor `t` can't become `e`. Asks the index that `t`
/// keeps, so that asking again after a write reads only what was written.
pub(crate) fn refused(t: &Tensor, e: ElemType) -> bool {
    match t.misfits() {
        Some(cache) => cache
            .with(|| Misfits::all(t.len()), |of| of.elements(t))
            .iter()
            .any(|(_, kinds)| holds(*kinds, e)),
        None => holds(kinds_at(t, 0), e),
    }
}

/// Element `i` of `t` as a tensor of one element, untyped as `t` is.
fn one_element(t: &Tensor, i: usize) -> Tensor {
    let data: Data = t.data().gather(&[i]);
    let mut out = Tensor::new(vec![1], data);
    *out = **t;
    out
}

impl Types<'_> {
    /// What `v` leaves when it moves out of a place a check still looks at.
    pub(crate) fn leaves(&self, v: &Value) -> Lefts {
        if !holds_weak(v) {
            return Rc::clone(&self.nothing);
        }
        // What holds others comes after them, so that `found` never goes deep:
        // a value may be nested without limit.
        let mut todo = vec![(v, false)];
        while let Some((v, ready)) = todo.pop() {
            if !holds_weak(v) {
                continue;
            }
            if ready {
                self.found(v);
                continue;
            }
            match v {
                Value::Struct(a) => todo.extend(a.fields.iter().map(|f| (f, false))),
                Value::Enum(e) if self.memo.borrow().get(e).is_none() => {
                    todo.push((v, true));
                    todo.extend(e.fields.iter().map(|f| (f, false)));
                }
                Value::List(l) => {
                    if let Some(unread) = l.misfits.unread(|| Misfits::all(l.items.len())) {
                        todo.push((v, true));
                        let items = unread.into_iter().filter_map(|i| l.items.value(i));
                        todo.extend(items.filter(|v| nests(v)).map(|v| (v, false)));
                    }
                }
                Value::Map(m) => {
                    if let Some(unread) = m.misfits.unread(|| Misfits::of_entries(&m.entries)) {
                        todo.push((v, true));
                        let items = unread.into_iter().filter_map(|at| m.at(at));
                        todo.extend(items.filter(|v| nests(v)).map(|v| (v, false)));
                    }
                }
                _ => {}
            }
        }
        self.found(v)
    }

    fn found(&self, v: &Value) -> Lefts {
        if !holds_weak(v) {
            return Rc::clone(&self.nothing);
        }
        let shared = |left: Vec<Left>| match left.is_empty() {
            true => Rc::clone(&self.nothing),
            false => Rc::new(left),
        };
        let within =
            |v: Option<&Value>| v.map_or_else(|| Rc::clone(&self.nothing), |v| self.found(v));
        match v {
            Value::Tensor(t) => shared(in_tensor(t)),
            Value::List(l) => l.misfits.with(
                || Misfits::all(l.items.len()),
                |of| {
                    of.answer(
                        |i| within(l.items.value(i)),
                        |_| Part::Item,
                        |i, _| Place::Item(i),
                    )
                },
            ),
            Value::Map(m) => m.misfits.with(
                || Misfits::of_entries(&m.entries),
                |of| {
                    of.answer(
                        |at| within(m.at(at)),
                        |at| [Part::Key, Part::Value][at % 2],
                        |at, holes| {
                            let e = at / 2 - holes.before(at / 2);
                            [Place::Key(e), Place::Value(e)][at % 2]
                        },
                    )
                },
            ),
            Value::Struct(a) => {
                let of = self.module().struct_of(a.def);
                let (fields, params) = of.map_or((&[][..], &[][..]), |s| {
                    (s.fields.as_slice(), s.type_params.as_slice())
                });
                let place = |k| Place::Field(a.def, None, k);
                shared(self.in_fields(a.fields.iter(), fields, params, place))
            }
            Value::Enum(e) => {
                if let Some(left) = self.memo.borrow().get(e) {
                    return left;
                }
                let of = self.module().enum_of(e.def);
                let of = of.and_then(|d| Some((d, d.variants.get(e.variant as usize)?)));
                let (fields, params) = of.map_or((&[][..], &[][..]), |(d, v)| {
                    (v.fields.as_slice(), d.type_params.as_slice())
                });
                let place = |k| Place::Field(e.def, Some(e.variant), k);
                let left = shared(self.in_fields(e.fields.iter(), fields, params, place));
                self.memo.borrow_mut().set(e, Rc::clone(&left));
                left
            }
            Value::Moved(was) => was.lefts(),
            _ => Rc::clone(&self.nothing),
        }
    }

    /// What a struct's or a variant's `values` leave together.
    fn in_fields<'v>(
        &self,
        values: impl Iterator<Item = &'v Value>,
        fields: &[FieldLayout],
        params: &[DefId],
        place: impl Fn(usize) -> Place,
    ) -> Vec<Left> {
        let mut out: Vec<Left> = Vec::new();
        for (k, (v, f)) in values.zip(fields).enumerate() {
            for l in self.found(v).iter() {
                let Some(route) = through(&f.ty, params, &l.class.route) else {
                    continue;
                };
                let kinds = l.class.kinds;
                let class = Class { route, kinds };
                if out.iter().all(|o| o.class != class) {
                    out.push(Left {
                        class,
                        number: l.number.clone(),
                        place: match l.place {
                            Place::Whole => place(k),
                            deeper => deeper,
                        },
                    });
                }
            }
        }
        out
    }
}

/// True if `v` may hold other values.
fn nests(v: &Value) -> bool {
    matches!(
        v,
        Value::Struct(_) | Value::Enum(_) | Value::List(_) | Value::Map(_)
    )
}

/// The part of a struct or enum that `route` in a field declared `ty` meets:
/// one of its type parameters, and what is left of the route in that. `None`
/// where the declaration gives the numbers no type to take.
fn through(ty: &Ty, params: &[DefId], route: &Route) -> Option<Route> {
    let mut ty = ty;
    let mut route = route;
    loop {
        if let Ty::Param(p) = ty {
            let arg = params.iter().position(|q| q == p)?;
            return Some(route.under(Part::Arg(arg)));
        }
        let (part, rest) = route.split()?;
        ty = match (part, ty) {
            (Part::Item, Ty::List { args }) | (Part::Key, Ty::Map { args }) => args.first()?,
            (Part::Value, Ty::Map { args }) => args.get(1)?,
            (Part::Arg(k), Ty::Struct { args, .. } | Ty::Enum { args, .. }) => args.get(k)?,
            _ => return None,
        };
        route = rest;
    }
}

/// What a tensor or a number leaves.
fn in_tensor(t: &Tensor) -> Vec<Left> {
    let mut out: Vec<Left> = Vec::new();
    let mut add = |kinds: Kinds, number: Tensor| {
        if kinds != 0 && out.iter().all(|l| l.class.kinds != kinds) {
            let route = Route::default();
            out.push(Left {
                class: Class { route, kinds },
                number,
                place: Place::Whole,
            });
        }
    };
    let array = t.misfits();
    // An integer computed with `/`: any element says so.
    if t.idiv {
        let one = match array {
            Some(_) if t.len() > 0 => one_element(t, 0),
            _ => t.clone(),
        };
        add(floats(), one);
    }
    match array {
        Some(cache) => {
            for (i, kinds) in cache.with(|| Misfits::all(t.len()), |of| of.elements(t)) {
                add(kinds, one_element(t, i));
            }
        }
        None => add(kinds_at(t, 0), t.clone()),
    }
    out
}

/// What a moved value left, its type and its misfits, shared.
#[derive(Debug, Clone, Default)]
pub struct Was(Option<Rc<(Rc<RtTy>, Lefts)>>);

impl Was {
    /// A value of type `ty` whose misfits are `left`.
    pub(crate) fn new(ty: Rc<RtTy>, left: Lefts) -> Self {
        Self(Some(Rc::new((ty, left))))
    }

    /// Its type, where a check may still ask.
    pub(crate) fn ty(&self) -> Option<&Rc<RtTy>> {
        self.0.as_deref().map(|(t, _)| t)
    }

    /// Its misfits.
    pub(crate) fn lefts(&self) -> Lefts {
        self.0
            .as_deref()
            .map_or_else(Lefts::default, |(_, l)| Rc::clone(l))
    }
}

/// No part of a value's identity: all are equal.
impl PartialEq for Was {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carried::{RtDt, RtKind};
    use crate::map::MapVal;
    use crate::value::ListVal;

    struct R(u64);

    impl R {
        fn n(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 >> 16).unwrap() % n
        }

        /// Mostly small, so that the first misfit is often far in, or gone.
        fn number(&mut self) -> Value {
            let all = [1, 2, 3, 0, 5, 6, 7, 1, 300, -1, 70_000, 1 << 40];
            Value::Tensor(Tensor::i64(all[self.n(all.len())]).with_weak(true))
        }
    }

    fn weak(kind: impl Fn(Rc<RtTy>) -> RtKind) -> Rc<RtTy> {
        let n = Rc::new(RtTy {
            kind: RtKind::Tensor {
                dt: RtDt::WeakInt,
                dims: Some(Box::new([])),
            },
            flags: WEAK,
        });
        Rc::new(RtTy {
            kind: kind(n),
            flags: WEAK,
        })
    }

    fn list(items: Vec<Value>) -> ListVal {
        let RtKind::List(elem) = &weak(RtKind::List).kind else {
            unreachable!()
        };
        ListVal::new(items, Rc::clone(elem))
    }

    /// What `v` leaves, as text: the numbers, their places and their types.
    fn left(types: &Types<'_>, v: &Value) -> String {
        format!("{:?}", types.leaves(v))
    }

    fn module(src: &str) -> efe_ir::Module {
        efe_ir::lower_source(src).unwrap_or_else(|| panic!("must check clean:\n{src}"))
    }

    /// Ways of a million steps are compared and dropped on a small stack, and one step more
    /// shares the rest.
    #[test]
    fn a_long_way_takes_no_stack_and_is_shared() {
        let way = |last: Part| {
            let first = Route::default().under(last);
            (1..1_000_000).fold(first, |r, _| r.under(Part::Item))
        };
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || {
                let (a, b, other) = (way(Part::Key), way(Part::Key), way(Part::Value));
                assert!(a == b && a != other);
                let (c, d) = (a.under(Part::Item), a.under(Part::Item));
                assert!(c == d && c != a);
                let rest = |r: &Route| Rc::as_ptr(r.split().unwrap().1.0.as_ref().unwrap());
                assert_eq!(rest(&c), rest(&d));
                assert_eq!(c.steps().count(), 1_000_001);
                drop((b, other, a, c));
                assert_eq!(d.steps().last(), Some(Part::Key));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A chain 100,000 deep on a stack that recursion through it would use up.
    #[test]
    fn a_deep_value_takes_no_stack() {
        let search = || {
            let m = module(
                "enum Chain[type T] { More(v: T, next: Chain[T]), End }
                 fn main() { print(Chain.More(v: 1, next: Chain.End)); }",
            );
            let types = Types::new(&m);
            let def = m.enums[0].def;
            let number = |n| Value::Tensor(Tensor::i64(n).with_weak(true));
            let RtKind::List(weak_int) = &weak(RtKind::List).kind else {
                unreachable!()
            };
            let ty = types.node(RtKind::Enum(def, Box::new([Rc::clone(weak_int)])));
            let link = |variant, fields: Vec<Value>| {
                let ty = Some(Rc::clone(&ty));
                let fields = fields.into();
                Value::Enum(Rc::new(EnumVal {
                    def,
                    variant,
                    fields,
                    ty,
                }))
            };
            let mut v = link(0, vec![number(300), link(1, Vec::new())]);
            for _ in 0..100_000 {
                v = link(0, vec![number(1), v]);
            }
            let left = types.leaves(&v);
            assert!(left.iter().any(|l| l.number.as_int() == Some(300)));
            assert!(left.iter().all(|l| l.route().eq([Part::Arg(0)])));
        };
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(search)
            .expect("spawn")
            .join()
            .expect("found without recursion");
    }

    /// Places in blocks against a set that moves each of them.
    #[test]
    fn places_match_a_plain_set() {
        let mut r = R(0x5EED_2026_1226);
        for start in [0, 1, 511, 512, 513, 5_000] {
            let mut set: std::collections::BTreeSet<usize> = (0..start).collect();
            let mut places = Places::all(start);
            for step in 0..6_000 {
                let at = r.n(start + 800);
                match r.n(6) {
                    0 | 1 => {
                        set.insert(at);
                        places.insert(at);
                    }
                    2 | 3 => {
                        set.remove(&at);
                        places.remove(at);
                    }
                    // As a list does: a removed item's place is cleared first.
                    4 => {
                        set.remove(&at);
                        places.remove(at);
                        set = set
                            .iter()
                            .map(|&i| if i > at { i - 1 } else { i })
                            .collect();
                        places.shift(at, false);
                    }
                    _ => {
                        set = set
                            .iter()
                            .map(|&i| if i >= at { i + 1 } else { i })
                            .collect();
                        places.shift(at, true);
                    }
                }
                assert_eq!(places.first(), set.first().copied(), "step {step}");
                if step % 50 == 0 {
                    assert!(places.iter().eq(set.iter().copied()), "step {step}");
                }
            }
        }
    }

    /// After any changes the index says what one made afresh says.
    #[test]
    fn a_list_keeps_its_index_right() {
        let m = module("fn main() {}");
        let types = Types::new(&m);
        let mut r = R(0x5EED_2026_1223);
        for nested in [false, true] {
            let mut l = list(Vec::new());
            if nested {
                l.elem = weak(RtKind::List);
            }
            let item = |r: &mut R| {
                if nested {
                    Value::List(Rc::new(list((0..r.n(3)).map(|_| r.number()).collect())))
                } else {
                    r.number()
                }
            };
            for step in 0..4_000 {
                let n = l.items.len();
                let x = item(&mut r);
                match r.n(8) {
                    0 | 1 => l.push(x),
                    2 if n > 0 => l.pop(),
                    3 => {
                        let i = r.n(n + 1);
                        l.insert(i, x);
                    }
                    4 if n > 0 => {
                        let i = r.n(n);
                        l.remove(i);
                    }
                    5 | 6 if n > 0 => {
                        let i = r.n(n);
                        l.set(i, x);
                    }
                    7 if n > 0 => {
                        let i = r.n(n);
                        let old = l.items.get(i).unwrap();
                        let was = Was::new(Rc::clone(&l.elem), types.leaves(&old));
                        let out = l.take(i, was);
                        let more = list(vec![out, x]);
                        l.set(i, more.items.get(0).unwrap());
                        l.append(more.items.slice(1..2));
                    }
                    _ => {}
                }
                let fresh = l.clone();
                let (kept, fresh) = (Value::List(Rc::new(l)), Value::List(Rc::new(fresh)));
                assert_eq!(left(&types, &kept), left(&types, &fresh), "step {step}");
                let Value::List(back) = kept else {
                    unreachable!()
                };
                l = Rc::try_unwrap(back).unwrap();
            }
        }
    }

    #[test]
    fn a_map_keeps_its_index_right() {
        let m = module("fn main() {}");
        let types = Types::new(&m);
        let mut r = R(0x5EED_2026_1224);
        let RtKind::Map(key, val) = &weak(|n| RtKind::Map(Rc::clone(&n), n)).kind else {
            unreachable!()
        };
        let mut m = MapVal::new(Rc::clone(key), Rc::clone(val));
        for step in 0..6_000 {
            let k = r.n(40) as i128 * 13 - 20;
            let k = Value::Tensor(Tensor::i64(k as i64).with_weak(true));
            match r.n(5) {
                0..=2 => {
                    let x = r.number();
                    m.insert(k, x).expect("a whole key");
                }
                3 => {
                    m.remove(&k);
                }
                _ => {
                    if let Some(old) = m.get(&k).cloned() {
                        let out = m.take(&k, Was::new(Rc::clone(val), types.leaves(&old)));
                        assert_eq!(out, Some(old));
                    }
                }
            }
            let fresh = m.clone();
            let (kept, fresh) = (Value::Map(Rc::new(m)), Value::Map(Rc::new(fresh)));
            assert_eq!(left(&types, &kept), left(&types, &fresh), "step {step}");
            let Value::Map(back) = kept else {
                unreachable!()
            };
            m = Rc::try_unwrap(back).unwrap();
        }
    }

    #[test]
    fn a_tensor_keeps_its_index_right() {
        let m = module("fn main() {}");
        let types = Types::new(&m);
        let mut r = R(0x5EED_2026_1225);
        let mut t = Tensor::new(vec![4, 5], Data::I64(vec![1; 20])).with_weak(true);
        for step in 0..2_000 {
            let i = Value::Tensor(Tensor::i64(r.n(4) as i64));
            let j = Value::Tensor(Tensor::i64(r.n(5) as i64));
            let at = if r.n(3) == 0 { vec![i] } else { vec![i, j] };
            let Value::Tensor(x) = r.number() else {
                unreachable!()
            };
            t = crate::index::index_set(t, &at, &x, &mut false).unwrap();
            let fresh = Tensor::new(vec![4, 5], t.data().into_owned()).with_weak(true);
            assert_eq!(
                left(&types, &Value::Tensor(t.clone())),
                left(&types, &Value::Tensor(fresh)),
                "step {step}"
            );
            // What a write asks (decision 313) is what an operator reads.
            for d in [Dtype::I64, Dtype::U64] {
                let e = ElemType::Num(d);
                let read = (0..20).any(|i| holds(kinds_at(&t, i), e));
                assert_eq!(refused(&t, e), read, "step {step}: {d:?}");
            }
        }
    }

    /// A number's types are those a conversion refuses.
    #[test]
    fn kinds_are_what_a_conversion_refuses() {
        let ints = [
            0,
            7,
            8,
            -8,
            -9,
            127,
            128,
            -128,
            255,
            256,
            448,
            65_504,
            70_000,
            -1,
            i64::MAX,
        ];
        let floats = [
            0.0,
            -0.0,
            448.0,
            1e3,
            65_504.0,
            65_519.9,
            65_520.0,
            1e39,
            1e300,
            f64::NAN,
            f64::INFINITY,
        ];
        let all = ints
            .map(Tensor::i64)
            .into_iter()
            .chain(floats.map(|x| Tensor::scalar(Data::F64(vec![x]))))
            .chain([Tensor::scalar(Data::U64(vec![u64::MAX]))]);
        for t in all {
            let t = t.with_weak(true);
            for d in TYPES {
                if t.is_float() && !is_float(d) {
                    continue;
                }
                let refused = crate::value::adopt(&t, ElemType::Num(d)).is_err();
                assert_eq!(
                    holds(kinds_at(&t, 0), ElemType::Num(d)),
                    refused,
                    "{t:?} as {d:?}"
                );
            }
        }
    }
}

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
//! misfits ([`Misfits`]), which a change updates in logarithmic time. One that
//! was never asked has none and pays nothing.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use efe_parser::{Dtype, ElemType};

use crate::carried::{RtTy, WEAK};
use crate::value::{Data, Tensor, Value, float_holds, int_range, is_float};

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

/// The most enum values looked into at once. An enum may hold itself, so a
/// value of one has no bound; what is deeper is kept whole.
const MAX_ENUMS: u32 = 64;

/// One step from a value to a number in it. It says which part of a type the
/// number meets, and not which item it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// An item of a list.
    Item,
    /// A key of a map.
    Key,
    /// A value of a map.
    Value,
    /// A field of a struct.
    Field(usize),
    /// A field of a variant of an enum.
    Of(u32, usize),
}

/// The numbers of a value that meet one part of its type and don't fit the
/// same types.
#[derive(Debug, Clone, PartialEq)]
struct Class {
    route: Vec<Part>,
    kinds: Kinds,
}

impl Class {
    fn under(part: Part, inner: &Self) -> Self {
        let mut route = Vec::with_capacity(inner.route.len() + 1);
        route.push(part);
        route.extend(&inner.route);
        Self {
            route,
            kinds: inner.kinds,
        }
    }
}

/// What a value that moved out left for a later check: the first number of
/// each class, in the order a conversion meets them.
#[derive(Debug, Clone)]
pub(crate) struct Left {
    /// The parts from the value to `what`.
    pub(crate) route: Vec<Part>,
    /// For each part, which one it is: an item's index, twice an entry's index
    /// for a key and one more for a value, a field's. Then the element, for a
    /// tensor. In the order of a conversion.
    pub(crate) at: Vec<usize>,
    pub(crate) what: What,
}

#[derive(Debug, Clone)]
pub(crate) enum What {
    /// An untyped number, a tensor of one element if it is in a tensor, and
    /// the types it can't become.
    Number(Tensor, Kinds),
    /// A part with no index, kept whole.
    Whole(Value),
}

/// The types the untyped number at `i` of `t` can't become, though its kind
/// could: a float never becomes an integer, which its type says already.
fn kinds_at(t: &Tensor, i: usize) -> Kinds {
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
pub(crate) fn holds(kinds: Kinds, e: ElemType) -> bool {
    let ElemType::Num(d) = e else { return false };
    TYPES
        .iter()
        .position(|x| *x == d)
        .is_some_and(|k| kinds & 1 << k != 0)
}

/// An index of the misfits of a list, a map or a tensor: for each class, where
/// its numbers are. A list's item or a tensor's element is its index. Entry `e`
/// of a map is `2 e` for its key and `2 e + 1` for its value, holes counted.
#[derive(Debug, Clone, Default)]
pub(crate) struct Misfits {
    classes: Vec<(Class, BTreeSet<usize>)>,
    /// Something in it can't be indexed, so it is kept whole.
    opaque: bool,
    /// Of a map: how many entries are holes before each.
    holes: Holes,
}

impl Misfits {
    fn add(&mut self, class: Class, at: usize) {
        match self.classes.iter_mut().find(|(c, _)| *c == class) {
            Some((_, places)) => {
                places.insert(at);
            }
            None => self.classes.push((class, BTreeSet::from([at]))),
        }
    }

    /// `v` is now the `part` at `at`, where nothing was.
    pub(crate) fn put(&mut self, part: Part, at: usize, v: &Value) {
        match classes(v, &mut MAX_ENUMS.clone()) {
            Some(found) => {
                for c in &found {
                    self.add(Class::under(part, c), at);
                }
            }
            None => self.opaque = true,
        }
    }

    /// Nothing is at `at` now.
    pub(crate) fn clear(&mut self, at: usize) {
        for (_, places) in &mut self.classes {
            places.remove(&at);
        }
    }

    /// What was at `from` or after it has moved by one place, up or down.
    pub(crate) fn shift(&mut self, from: usize, up: bool) {
        for (_, places) in &mut self.classes {
            let moved = places.split_off(&from);
            places.extend(moved.into_iter().map(|i| if up { i + 1 } else { i - 1 }));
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
            None => self.holes.push(),
        }
    }

    /// The elements of `t` at `places` were written.
    pub(crate) fn elements(&mut self, t: &Tensor, places: std::ops::Range<usize>) {
        for i in places {
            self.clear(i);
            let kinds = kinds_at(t, i);
            if kinds != 0 {
                let route = Vec::new();
                self.add(Class { route, kinds }, i);
            }
        }
    }

    /// Of an untyped tensor.
    pub(crate) fn of_tensor(t: &Tensor) -> Self {
        let mut all = Self::default();
        all.elements(t, 0..t.len());
        all
    }

    /// Of a list's items.
    pub(crate) fn of_items<'v>(items: impl Iterator<Item = &'v Value>) -> Self {
        let mut all = Self::default();
        for (i, v) in items.enumerate() {
            all.put(Part::Item, i, v);
            if all.opaque {
                break;
            }
        }
        all
    }

    /// Of a map's entries, holes included.
    pub(crate) fn of_entries(entries: &[Option<(Value, Value)>]) -> Self {
        let mut all = Self::default();
        for (e, entry) in entries.iter().enumerate() {
            all.entry(None);
            match entry {
                Some((k, v)) => {
                    all.put(Part::Key, 2 * e, k);
                    all.put(Part::Value, 2 * e + 1, v);
                }
                None => all.holes.add(e),
            }
            if all.opaque {
                break;
            }
        }
        all
    }

    fn found(&self) -> impl Iterator<Item = (&Class, usize)> {
        self.classes
            .iter()
            .filter_map(|(c, places)| Some((c, *places.first()?)))
    }

    fn first(&self, route: &[Part], kinds: Kinds) -> Option<usize> {
        self.found()
            .find(|(c, _)| c.kinds == kinds && c.route == route)
            .map(|(_, at)| at)
    }
}

/// Where a list, map or tensor keeps its index once asked. No part of its
/// value: a copy starts without one, and all are equal.
#[derive(Debug, Default)]
pub(crate) struct Cache(OnceCell<Box<Misfits>>);

impl Cache {
    pub(crate) fn get(&self, find: impl FnOnce() -> Misfits) -> &Misfits {
        self.0.get_or_init(|| Box::new(find()))
    }

    /// The index to update, if there is one.
    pub(crate) fn known(&mut self) -> Option<&mut Misfits> {
        self.0.get_mut().map(|b| &mut **b)
    }

    pub(crate) fn take(&mut self) -> Self {
        Self(std::mem::take(&mut self.0))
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

/// The classes of the numbers in `v`, or `None` if part of it has no index.
/// `enums` is how many more enum values it may look into.
fn classes(v: &Value, enums: &mut u32) -> Option<Vec<Class>> {
    if !holds_weak(v) {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    let inside = |of: &Misfits| {
        let all = of.found().map(|(c, _)| c.clone()).collect();
        (!of.opaque).then_some(all)
    };
    let mut fields = |fields: &[Value], part: &dyn Fn(usize) -> Part, enums: &mut u32| {
        for (k, f) in fields.iter().enumerate() {
            for c in classes(f, enums)? {
                let c = Class::under(part(k), &c);
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        Some(())
    };
    match v {
        Value::Tensor(t) => {
            let mut all: Vec<Class> = match t.misfits() {
                Some(of) => inside(of)?,
                None => vec![Class {
                    route: Vec::new(),
                    kinds: kinds_at(t, 0),
                }],
            };
            if t.idiv {
                all.push(Class {
                    route: Vec::new(),
                    kinds: floats(),
                });
            }
            all.retain(|c| c.kinds != 0);
            return Some(all);
        }
        Value::List(l) => return inside(l.misfits()),
        Value::Map(m) => return inside(m.misfits()),
        Value::Struct(a) => fields(&a.fields, &Part::Field, enums)?,
        Value::Enum(e) => {
            *enums = enums.checked_sub(1)?;
            fields(&e.fields, &|k| Part::Of(e.variant, k), enums)?;
        }
        Value::Moved(was) => {
            for l in was.left() {
                let What::Number(_, kinds) = l.what else {
                    return None;
                };
                let route = l.route.clone();
                out.push(Class { route, kinds });
            }
        }
        _ => {}
    }
    Some(out)
}

/// The first number of class `route`, `kinds` in `v`, and where it is.
fn first(v: &Value, route: &[Part], kinds: Kinds, at: &mut Vec<usize>) -> Option<Tensor> {
    let next = |i: usize, at: &mut Vec<usize>, item: &Value| {
        at.push(i);
        first(item, route.get(1..)?, kinds, at)
    };
    match (v, route.first()) {
        (Value::Tensor(t), None) => {
            let Some(of) = t.misfits() else {
                return Some(t.clone());
            };
            // An integer computed with `/`: any element says so, or none.
            if t.idiv && t.len() == 0 {
                return Some(t.clone());
            }
            let i = of.first(route, kinds).or(t.idiv.then_some(0))?;
            at.push(i);
            Some(one_element(t, i))
        }
        (Value::List(l), Some(Part::Item)) => {
            let i = l.misfits().first(route, kinds)?;
            next(i, at, &l.items.get(i)?)
        }
        (Value::Map(m), Some(Part::Key | Part::Value)) => {
            let i = m.misfits().first(route, kinds)?;
            let (k, val) = m.entries.get(i / 2)?.as_ref()?;
            let shown = i - 2 * m.misfits().holes.before(i / 2);
            next(shown, at, if i % 2 == 0 { k } else { val })
        }
        (Value::Struct(a), Some(Part::Field(k))) => next(*k, at, a.fields.get(*k)?),
        (Value::Enum(e), Some(Part::Of(variant, k))) if e.variant == *variant => {
            next(*k, at, e.fields.get(*k)?)
        }
        (Value::Moved(was), _) => was.left().iter().find_map(|l| match &l.what {
            What::Number(n, x) if *x == kinds && l.route == route => {
                at.extend(&l.at);
                Some(n.clone())
            }
            _ => None,
        }),
        _ => None,
    }
}

/// Element `i` of `t` as a tensor of one element, untyped as `t` is.
fn one_element(t: &Tensor, i: usize) -> Tensor {
    let data: Data = t.data().gather(&[i]);
    let mut out = Tensor::new(vec![1], data);
    *out = **t;
    out
}

/// What `v` leaves when it moves out of a place a check still looks at.
pub(crate) fn leaves(v: &Value) -> Vec<Left> {
    let mut out = Vec::new();
    leave_in(
        v,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut MAX_ENUMS.clone(),
        &mut out,
    );
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

fn leave_in(
    v: &Value,
    route: &mut Vec<Part>,
    at: &mut Vec<usize>,
    enums: &mut u32,
    out: &mut Vec<Left>,
) {
    if !holds_weak(v) {
        return;
    }
    let parts: Option<(&[Value], Option<u32>)> = match v {
        Value::Struct(a) => Some((&a.fields, None)),
        Value::Enum(e) if *enums > 0 => {
            *enums -= 1;
            Some((&e.fields, Some(e.variant)))
        }
        _ => None,
    };
    if let Some((fields, variant)) = parts {
        for (k, f) in fields.iter().enumerate() {
            route.push(variant.map_or(Part::Field(k), |v| Part::Of(v, k)));
            at.push(k);
            leave_in(f, route, at, enums, out);
            route.pop();
            at.pop();
        }
        return;
    }
    let whole = |what: Value| Left {
        route: route.clone(),
        at: at.clone(),
        what: What::Whole(what),
    };
    if matches!(v, Value::Enum(_)) {
        out.push(whole(v.clone()));
        return;
    }
    let Some(found) = classes(v, &mut MAX_ENUMS.clone()) else {
        out.push(whole(v.clone()));
        return;
    };
    for c in found {
        let mut place = at.clone();
        if let Some(n) = first(v, &c.route, c.kinds, &mut place) {
            let mut route = route.clone();
            route.extend(&c.route);
            out.push(Left {
                route,
                at: place,
                what: What::Number(n, c.kinds),
            });
        }
    }
}

/// What a moved value left, its type and its misfits, shared.
#[derive(Debug, Clone, Default)]
pub struct Was(Option<Rc<(Rc<RtTy>, Vec<Left>)>>);

impl Was {
    /// A value of type `ty` whose misfits are `left`.
    pub(crate) fn new(ty: Rc<RtTy>, left: Vec<Left>) -> Self {
        Self(Some(Rc::new((ty, left))))
    }

    /// Its type, where a check may still ask.
    pub(crate) fn ty(&self) -> Option<&Rc<RtTy>> {
        self.0.as_deref().map(|(t, _)| t)
    }

    /// Its misfits.
    pub(crate) fn left(&self) -> &[Left] {
        self.0.as_deref().map_or(&[], |(_, l)| l)
    }
}

/// No part of a value's identity: all are equal.
impl PartialEq for Was {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

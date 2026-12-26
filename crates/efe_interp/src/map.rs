//! Maps (Stage G3c, decisions 163, 164, 200–207).
//!
//! - **Order.** Entries are kept in insertion order: a replaced key keeps
//!   its place, and a key removed and inserted again goes to the end. A
//!   removed entry leaves a hole; holes are compacted away once they
//!   outnumber the live entries, so every operation is amortized constant.
//! - **Lookup.** An open-addressing table of entry indices, its capacity a
//!   power of two at least twice the entries it indexes, probed linearly
//!   from the key's hash.
//! - **Hash.** FNV-1a, 64 bits, over a fixed encoding of the key (decision
//!   207), never `HashMap`'s random seed, so runs and timings reproduce and
//!   a backend can match the layout:
//!   - an integer: the byte `1`, then its value as 16 little-endian bytes
//!     (two's complement, `i128`); `bool`: the byte `2`, then `0` or `1`;
//!   - a `str`: the byte `3`, its length in bytes as 8 little-endian bytes,
//!     then its bytes;
//!   - an enum: the byte `4`, its variant's position in its declaration as
//!     4 little-endian bytes, then its fields in order;
//!   - a struct: the byte `5`, then its fields;
//!   - a list: the byte `6`, its length as 8 bytes, then its items.
//!
//!   A float is never part of a key (decision 163), and a map isn't a key.
//!   Every key of one map has one type, so no declaration is named: a
//!   backend reads everything it hashes from the value and the IR's text.
//! - **No recursion.** Hashing, comparing and dropping use work lists, so a
//!   key or a map nested a million deep costs no stack.

use std::cell::RefCell;
use std::rc::Rc;

use efe_parser::ElemType;

use crate::carried::RtTy;
use crate::error::Fail;
use crate::misfits::{Cache, Was};
use crate::value::{Tensor, Value, list::Items};

/// FNV-1a's offset basis and prime, 64 bits.
const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// A table slot: empty, a removed entry's, or an entry's index plus 2.
const EMPTY: u32 = 0;
const GONE: u32 = 1;

/// A map: its entries in insertion order, removed ones as holes, the table
/// that finds them, and the key and value types it carries (decision 204).
#[derive(Debug)]
pub struct MapVal {
    /// The entries, in insertion order; `None` where one was removed.
    pub(crate) entries: Vec<Option<(Value, Value)>>,
    /// Slots of entry indices (see [`EMPTY`], [`GONE`]); its length is a
    /// power of two, or zero for a map that never held an entry.
    table: Vec<u32>,
    /// The live entries.
    len: usize,
    /// The key type it carries.
    pub(crate) key: Rc<RtTy>,
    /// The value type it carries.
    pub(crate) val: Rc<RtTy>,
    /// Its copy converted for the last target type it met (decision 204, as
    /// a list's under decision 197), dropped when it changes.
    pub(crate) converted: RefCell<Option<(usize, Rc<MapVal>)>>,
    /// The untyped numbers in it that not every type can hold, as a list's.
    pub(crate) misfits: Cache,
}

impl MapVal {
    /// An empty map carrying `key` and `val`.
    #[must_use]
    pub(crate) fn new(key: Rc<RtTy>, val: Rc<RtTy>) -> Self {
        Self {
            entries: Vec::new(),
            table: Vec::new(),
            len: 0,
            key,
            val,
            converted: RefCell::new(None),
            misfits: Cache::default(),
        }
    }

    /// The key of entry `at / 2`, or its value if `at` is odd.
    pub(crate) fn at(&self, at: usize) -> Option<&Value> {
        let (key, val) = self.entries.get(at / 2)?.as_ref()?;
        Some(if at % 2 == 0 { key } else { val })
    }

    /// The number of live entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// True for a map with no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The live entries, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&Value, &Value)> {
        self.entries.iter().flatten().map(|(k, v)| {
            crate::work::walked();
            (k, v)
        })
    }

    /// Drops the converted copy: the map is about to change.
    pub(crate) fn changed(&mut self) {
        self.converted.get_mut().take();
    }

    /// The index of `key`'s entry, if it has one.
    #[must_use]
    pub(crate) fn find(&self, key: &Value) -> Option<usize> {
        if self.table.is_empty() {
            return None;
        }
        let mask = self.table.len() - 1;
        let mut slot = slot_of(hash(key), mask);
        loop {
            match self.table[slot] {
                EMPTY => return None,
                GONE => {}
                at => {
                    let e = (at - 2) as usize;
                    if let Some((k, _)) = &self.entries[e] {
                        if key_eq(k, key) {
                            return Some(e);
                        }
                    }
                }
            }
            slot = (slot + 1) & mask;
        }
    }

    /// `key`'s value, if it has one.
    #[must_use]
    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.find(key)
            .and_then(|e| self.entries[e].as_ref())
            .map(|(_, v)| v)
    }

    /// Moves `key`'s value out, leaving `was`.
    pub(crate) fn take(&mut self, key: &Value, was: Was) -> Option<Value> {
        let e = self.find(key)?;
        self.put(e, Value::Moved(was))
    }

    /// Entry `e`'s value replaced by `val`.
    fn put(&mut self, e: usize, val: Value) -> Option<Value> {
        if let Some(of) = self.misfits.known() {
            of.put(2 * e + 1);
        }
        let (_, v) = self.entries[e].as_mut()?;
        Some(std::mem::replace(v, val))
    }

    /// Sets `key` to `val`: a key already there keeps its place; a new one
    /// goes at the end (decision 163).
    ///
    /// Fails, with the map as it was, if a part of `key` moved out: such a key equals none,
    /// so the map would get the same key twice ([`Fail::moved`]). Only a new key can have
    /// lost a part, since [`key_eq`] never finds one that did.
    pub(crate) fn insert(&mut self, key: Value, val: Value) -> Result<(), Fail> {
        if let Some(e) = self.find(&key) {
            self.put(e, val);
            return Ok(());
        }
        let (h, moved) = hash_and_moved(&key);
        if moved {
            return Err(Fail::moved());
        }
        if (self.entries.len() + 1) * 2 > self.table.len() {
            self.rebuild((self.len + 1) * 2);
        }
        let e = self.entries.len();
        if let Some(of) = self.misfits.known() {
            of.entry(None);
        }
        self.entries.push(Some((key, val)));
        self.len += 1;
        self.place(h, e);
        Ok(())
    }

    /// Removes `key`; false if it wasn't there.
    pub(crate) fn remove(&mut self, key: &Value) -> bool {
        let Some(e) = self.find(key) else {
            return false;
        };
        let mask = self.table.len() - 1;
        let mut slot = slot_of(hash(key), mask);
        while self.table[slot] as usize != e + 2 {
            slot = (slot + 1) & mask;
        }
        self.table[slot] = GONE;
        let old = self.entries[e].take();
        self.len -= 1;
        if let Some(of) = self.misfits.known() {
            of.entry(Some(e));
        }
        // Holes past the live entries: compact, keeping the order.
        if self.entries.len() - self.len > self.len.max(8) {
            self.rebuild(self.len * 2);
        }
        // Dropped after the table is consistent: a value a million deep
        // goes through the work list.
        drop(old);
        true
    }

    /// The table rebuilt for at least `room` entries, the holes dropped.
    fn rebuild(&mut self, room: usize) {
        // The entries move up into the holes. Found again when asked, at the
        // cost of this.
        if self.entries.len() > self.len {
            self.misfits.take();
        }
        self.entries.retain(Option::is_some);
        let cap = (room.max(4) * 2).next_power_of_two();
        self.table = vec![EMPTY; cap];
        for e in 0..self.entries.len() {
            let h = match &self.entries[e] {
                Some((k, _)) => hash(k),
                None => continue,
            };
            self.place(h, e);
        }
    }

    /// Puts entry `e`, of hash `h`, in the first free slot of its probe.
    fn place(&mut self, h: u64, e: usize) {
        let mask = self.table.len() - 1;
        let mut slot = slot_of(h, mask);
        while self.table[slot] > GONE {
            slot = (slot + 1) & mask;
        }
        self.table[slot] = u32::try_from(e + 2).unwrap_or(u32::MAX);
    }
}

/// A copy, about to change: without the converted copy.
impl Clone for MapVal {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            table: self.table.clone(),
            len: self.len,
            key: Rc::clone(&self.key),
            val: Rc::clone(&self.val),
            converted: RefCell::new(None),
            misfits: Cache::default(),
        }
    }
}

impl Default for MapVal {
    fn default() -> Self {
        Self::new(Rc::new(RtTy::default()), Rc::new(RtTy::default()))
    }
}

/// Taken apart one value at a time (see `value::drop_values`).
impl Drop for MapVal {
    fn drop(&mut self) {
        let mut work: Vec<Value> = Vec::new();
        for (k, v) in std::mem::take(&mut self.entries).into_iter().flatten() {
            work.push(k);
            work.push(v);
        }
        crate::value::drop_all(work);
    }
}

/// Equal when both hold the same keys with equal values, in any order
/// (decision 202), as [`crate::value::same_values`] compares the values.
impl PartialEq for MapVal {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self.iter().all(|(k, v)| {
                other
                    .get(k)
                    .is_some_and(|w| crate::value::same_values(v, w))
            })
    }
}

fn slot_of(h: u64, mask: usize) -> usize {
    // The low bits; FNV-1a mixes its last byte into them.
    (h as usize) & mask
}

/// FNV-1a over the key's encoding (see the module docs).
#[must_use]
pub fn hash(key: &Value) -> u64 {
    hash_and_moved(key).0
}

/// [`hash`], and true if the walk met a part that moved out, as [`holds_moved`] says.
fn hash_and_moved(key: &Value) -> (u64, bool) {
    let mut moved = false;
    let mut h = FNV_BASIS;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(FNV_PRIME);
        }
    };
    let mut work: Vec<&Value> = vec![key];
    while let Some(v) = work.pop() {
        match v {
            // Never a key, but a lookup in untyped code can ask for one.
            Value::Tensor(t) if t.len() == 0 => feed(&[9]),
            Value::Tensor(t) if t.dtype() == ElemType::Bool => {
                feed(&[2, u8::from(t.i128_at(0) != 0)]);
            }
            Value::Tensor(t) => {
                feed(&[1]);
                feed(&t.i128_at(0).to_le_bytes());
            }
            Value::Str(s) => {
                feed(&[3]);
                feed(&(s.len() as u64).to_le_bytes());
                feed(s.as_bytes());
            }
            Value::Enum(e) => {
                feed(&[4]);
                feed(&e.variant.to_le_bytes());
                work.extend(e.fields.iter().rev());
            }
            Value::Struct(a) => {
                feed(&[5]);
                work.extend(a.fields.iter().rev());
            }
            Value::List(l) => {
                feed(&[6]);
                feed(&(l.items.len() as u64).to_le_bytes());
                match &l.items {
                    Items::Values(v) => work.extend(v.iter().rev()),
                    Items::I64(v) => {
                        for &n in v {
                            feed(&[1]);
                            feed(&i128::from(n).to_le_bytes());
                        }
                    }
                    Items::U8(v) => {
                        for &n in v {
                            feed(&[1]);
                            feed(&i128::from(n).to_le_bytes());
                        }
                    }
                }
            }
            Value::Moved(_) => {
                moved = true;
                feed(&[9]);
            }
            _ => feed(&[9]),
        }
    }
    (h, moved)
}

/// True if a part of `key` moved out, which only a wrong move analysis can cause
/// ([`crate::error::Fail::moved`]). A walk like [`hash`]'s.
#[must_use]
pub fn holds_moved(key: &Value) -> bool {
    let mut work: Vec<&Value> = vec![key];
    while let Some(v) = work.pop() {
        match v {
            Value::Moved(_) => return true,
            Value::Enum(e) => work.extend(e.fields.iter()),
            Value::Struct(a) => work.extend(a.fields.iter()),
            Value::List(l) => {
                // Packed numbers are all there.
                if let Items::Values(v) = &l.items {
                    work.extend(v);
                }
            }
            _ => {}
        }
    }
    false
}

/// Two numbers in a key equal: scalars of one type and one value. An integer without a type
/// yet equals the same integer of any type. A float is never in a key (decision 163).
fn number_eq(p: &Tensor, q: &Tensor) -> bool {
    let typed = p.dtype() == q.dtype()
        || ((p.weak || q.weak) && p.dtype() != ElemType::Bool && q.dtype() != ElemType::Bool);
    typed
        && !p.is_float()
        && !q.is_float()
        && p.shape().is_empty()
        && q.shape().is_empty()
        && p.i128_at(0) == q.i128_at(0)
}

/// Two keys equal: by type and value, whatever their element types' weak marks (decision
/// 305). Two empty lists are equal, and two variants without a value, whatever they carry.
#[must_use]
pub fn key_eq(a: &Value, b: &Value) -> bool {
    let mut work: Vec<(&Value, &Value)> = vec![(a, b)];
    while let Some((x, y)) = work.pop() {
        match (x, y) {
            (Value::Tensor(p), Value::Tensor(q)) => {
                if !number_eq(p, q) {
                    return false;
                }
            }
            (Value::Str(p), Value::Str(q)) => {
                if p != q {
                    return false;
                }
            }
            (Value::Enum(p), Value::Enum(q)) => {
                if p.def != q.def || p.variant != q.variant || p.fields.len() != q.fields.len() {
                    return false;
                }
                work.extend(p.fields.iter().zip(q.fields.iter()));
            }
            (Value::Struct(p), Value::Struct(q)) => {
                if p.def != q.def || p.fields.len() != q.fields.len() {
                    return false;
                }
                work.extend(p.fields.iter().zip(q.fields.iter()));
            }
            (Value::List(p), Value::List(q)) => {
                if p.items.len() != q.items.len() {
                    return false;
                }
                match (&p.items, &q.items) {
                    (Items::Values(p), Items::Values(q)) => work.extend(p.iter().zip(q)),
                    (Items::I64(p), Items::I64(q)) => {
                        if p != q {
                            return false;
                        }
                    }
                    (Items::I64(nums), Items::Values(vals))
                    | (Items::Values(vals), Items::I64(nums)) => {
                        if !nums.iter().zip(vals).all(|(&n, v)| {
                            v.tensor().is_some_and(|t| number_eq(t, &Tensor::i64(n)))
                        }) {
                            return false;
                        }
                    }
                    (Items::U8(p), Items::U8(q)) => {
                        if p != q {
                            return false;
                        }
                    }
                    // Bytes against another form: as two numbers compare above.
                    (p, q) => {
                        if !p.iter().zip(q.iter()).all(|(x, y)| key_eq(&x, &y)) {
                            return false;
                        }
                    }
                }
            }
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Agg, EnumVal, ListVal};
    use efe_resolve::DefId;

    fn int(n: i64) -> Value {
        Value::Tensor(Tensor::i64(n))
    }

    fn text(s: &str) -> Value {
        Value::Str(Rc::new(s.to_owned()))
    }

    fn point(x: i64, y: i64) -> Value {
        Value::Struct(Rc::new(Agg {
            def: DefId(0),
            fields: vec![int(x), int(y)].into(),
        }))
    }

    fn shape(variant: u32, fields: Vec<Value>) -> Value {
        Value::Enum(Rc::new(EnumVal {
            def: DefId(1),
            variant,
            fields: fields.into(),
            ty: None,
        }))
    }

    fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(ListVal::new(items, Rc::new(RtTy::default()))))
    }

    /// `tests/efe/hash.efe` is [`hash`] in Efe, built on `wrapping_mul` and
    /// `to_bits` (decision 284): the same hash for every kind of key.
    #[test]
    fn the_efe_version_gives_the_same_hash() {
        let mut state = 0x5EED_2026_1223_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            state ^ (state >> 29)
        };
        let mut ints = vec![0, 1, -1, 255, 256, -256, i64::MAX, i64::MIN];
        ints.extend((0..200).map(|i| i64::from_ne_bytes(next().to_ne_bytes()) >> (i % 64)));
        let words = [
            "",
            "a",
            "key",
            "Şensoy",
            "🦀 and 漢字",
            "line\\nbreak",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ];
        let mut cases: Vec<(String, Value)> = Vec::new();
        for &n in &ints {
            cases.push((format!("hash_i64(basis(), {n})"), int(n)));
            let u = u64::from_ne_bytes(n.to_ne_bytes());
            let v = Tensor::integer(efe_parser::Dtype::U64, i128::from(u)).expect("a u64");
            cases.push((format!("hash_u64(basis(), {u})"), Value::Tensor(v)));
        }
        for b in [false, true] {
            cases.push((
                format!("hash_bool(basis(), {b})"),
                Value::Tensor(Tensor::bool(b)),
            ));
        }
        for (i, w) in words.iter().enumerate() {
            let (x, y) = (ints[i * 5], ints[i * 7 + 1]);
            // In the source, the escape is an escape.
            let value = w.replace("\\n", "\n");
            cases.push((format!("hash_str(basis(), \"{w}\")"), text(&value)));
            cases.push((
                format!("hash_point(basis(), Point(x: {x}, y: {y}))"),
                point(x, y),
            ));
            cases.push((
                format!(
                    "hash_shape(basis(), Shape.Named(name: \"{w}\", at: Point(x: {x}, y: {y})))"
                ),
                shape(2, vec![text(&value), point(x, y)]),
            ));
            cases.push((
                format!("hash_shape(basis(), Shape.Circle(r: {x}))"),
                shape(1, vec![int(x)]),
            ));
            cases.push((
                format!("hash_ints(basis(), [{x}, {y}, -7])"),
                list(vec![int(x), int(y), int(-7)]),
            ));
            cases.push((
                format!("hash_strs(basis(), [\"{w}\", \"z\"])"),
                list(vec![text(&value), text("z")]),
            ));
        }
        cases.push((
            "hash_shape(basis(), Shape.Empty)".to_owned(),
            shape(0, Vec::new()),
        ));
        cases.push(("hash_ints(basis(), [])".to_owned(), list(Vec::new())));
        let calls: String = cases
            .iter()
            .map(|(c, _)| format!("    print({c});\n"))
            .collect();
        let got = crate::testing::run_with(include_str!("../tests/efe/hash.efe"), &calls);
        assert_eq!(got.lines().count(), cases.len());
        for (line, (call, key)) in got.lines().zip(&cases) {
            assert_eq!(line, hash(key).to_string(), "{call}");
        }
    }
}

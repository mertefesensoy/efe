//! Which values of a function move instead of being shared (C10, decisions
//! 106 and 122).
//!
//! Values are shared until written: a tensor's storage, a `str`'s bytes and a
//! struct's fields are reference-counted, and a write to one that something
//! else also holds copies it first. Writing in place therefore needs the
//! writer to hold the only reference, which this analysis arranges by moving
//! a value on its last use instead of sharing it:
//!
//! - **A value read once moves into its reader** ([`OWN`]): a call's argument
//!   into the callee's parameter, a parameter into what reads it, the left
//!   side of a `str` `+`, the base of `x[i] = v`, a field's struct. Not into a
//!   loop that its definition is outside of, where the read repeats.
//! - **The last read of a slot takes its value** ([`LAST_READ`]): a
//!   `local.get` after which the slot is written, or the function returns,
//!   before any other read. A backward liveness pass over the regions finds
//!   them.
//! - **A field about to be replaced moves out of its struct** ([`FIELD_OUT`]
//!   and [`TAKE_BASE`]): `s.w[i] = v` and `s.a.out = …` read the field from the
//!   struct value, then write the struct back with the field replaced.
//! - **A field about to be replaced moves out of the slot's struct**
//!   ([`PLACE_OUT`]): in `st.out = st.out + p` the right side reads `st.out`
//!   while `st` stays in its slot. When the next access to `st.out` is the
//!   assignment that replaces it, the read moves it out.
//!
//! A moved slot is empty and a moved field holds [`Value::Moved`]; reading
//! either is an internal error, so a wrong analysis fails loudly instead of
//! computing with a stand-in. Moving never changes what a program computes,
//! only whether a write copies: [`crate::Options::moves`] turns it off, and a
//! test runs programs both ways.
//!
//! [`Value::Moved`]: crate::value::Value::Moved

use std::collections::HashMap;

use efe_ir::{Function, Op, OpKind, Region, SlotId, ValueId};

/// The value moves into its one reader instead of being copied.
pub(crate) const OWN: u8 = 1;
/// A `local.get`: the slot's last read before it is written, so it takes the
/// slot's value and leaves the slot empty.
pub(crate) const LAST_READ: u8 = 2;
/// A `field`: moves the field out of its struct, which a later `field_set` of
/// the same field (marked [`TAKE_BASE`]) fills again.
pub(crate) const FIELD_OUT: u8 = 4;
/// A `field_set`: takes its struct, the last use of a value whose field a
/// [`FIELD_OUT`] read moved out.
pub(crate) const TAKE_BASE: u8 = 8;
/// A `field` ending a read of a slot's field path: moves the field out of the
/// struct in the slot, which an assignment fills again (see [`Moves::place`]).
pub(crate) const PLACE_OUT: u8 = 16;

/// A field path inside a slot's value: field positions, outermost first.
type Path = Vec<usize>;

/// What the analysis found for one function: flags per value.
pub(crate) struct Moves {
    flags: Vec<u8>,
    places: HashMap<ValueId, (SlotId, Path)>,
}

impl Moves {
    /// Nothing moves: every read shares (`Options::moves` off).
    pub(crate) fn none() -> Self {
        Self {
            flags: Vec::new(),
            places: HashMap::new(),
        }
    }

    /// True if `flag` is set for `v`.
    #[inline]
    pub(crate) fn has(&self, v: ValueId, flag: u8) -> bool {
        self.flags.get(v.0 as usize).is_some_and(|f| f & flag != 0)
    }

    /// For a [`PLACE_OUT`] read: the slot and the field path it moves out.
    pub(crate) fn place(&self, v: ValueId) -> Option<&(SlotId, Path)> {
        self.places.get(&v)
    }
}

/// The moves of `f`.
pub(crate) fn analyze(f: &Function) -> Moves {
    let n = f.values.len();
    let mut a = Analysis {
        slots: f.slots.len(),
        def: vec![None; n],
        depth: vec![0; n],
        users: vec![Vec::new(); n],
        flags: vec![0; n],
        places: HashMap::new(),
    };
    a.index(&f.body, 0);
    a.own();
    let none = vec![false; a.slots];
    a.live(&f.body, &none, true);
    a.fields(&f.body);
    a.places_in(&f.body);
    Moves {
        flags: a.flags,
        places: a.places,
    }
}

struct Analysis<'f> {
    slots: usize,
    /// The op defining each value (`None` for a parameter or a loop variable).
    def: Vec<Option<&'f Op>>,
    /// How many loops enclose each value's definition.
    depth: Vec<u32>,
    /// The ops reading each value, with how many loops enclose them.
    users: Vec<Vec<(&'f Op, u32)>>,
    flags: Vec<u8>,
    places: HashMap<ValueId, (SlotId, Path)>,
}

impl<'f> Analysis<'f> {
    fn users(&self, v: ValueId) -> &[(&'f Op, u32)] {
        self.users.get(v.0 as usize).map_or(&[], Vec::as_slice)
    }

    fn def(&self, v: ValueId) -> Option<&'f Op> {
        self.def.get(v.0 as usize).copied().flatten()
    }

    fn set(&mut self, v: ValueId, flag: u8) {
        if let Some(f) = self.flags.get_mut(v.0 as usize) {
            *f |= flag;
        }
    }

    /// Records each value's definition, readers and loop depth.
    fn index(&mut self, r: &'f Region, depth: u32) {
        for op in &r.ops {
            let i = op.result.0 as usize;
            if i < self.def.len() {
                self.def[i] = Some(op);
                self.depth[i] = depth;
            }
            for v in op.kind.operands() {
                if let Some(u) = self.users.get_mut(v.0 as usize) {
                    u.push((op, depth));
                }
            }
            match &op.kind {
                OpKind::For { var, body, .. } => {
                    if let Some(d) = self.depth.get_mut(var.0 as usize) {
                        *d = depth + 1;
                    }
                    self.index(body, depth + 1);
                }
                OpKind::While { cond, body } => {
                    self.index(cond, depth + 1);
                    self.index(body, depth + 1);
                }
                kind => {
                    for inner in kind.regions() {
                        self.index(inner, depth);
                    }
                }
            }
        }
    }

    /// [`OWN`]: one reader, which reads it once, at its definition's loop
    /// depth (so the read happens at most once per definition).
    fn own(&mut self) {
        for v in 0..self.users.len() {
            let [(op, d)] = self.users[v][..] else {
                continue;
            };
            let id = ValueId(u32::try_from(v).unwrap_or(u32::MAX));
            let once = op.kind.operands().iter().filter(|x| **x == id).count() == 1;
            if once && d == self.depth[v] {
                self.flags[v] |= OWN;
            }
        }
    }

    /// The slots live at the start of `r`, given those live where it ends
    /// (`exit`, for a region ending in `yield` or `condition`), marking each
    /// `local.get` that is its slot's last read when `mark` is set.
    ///
    /// Liveness is a gen/kill problem (`local.get` generates, `local.set`
    /// kills) and the regions nest without `break` or `continue`, so a loop's
    /// fixed point has a closed form: the head of a `for` is what is live
    /// after it, plus what its body needs given that (one pass); a `while`
    /// takes one more pass for its condition. Each loop is marked in a last
    /// pass with the exact exits, so deep nesting costs passes linear in the
    /// depth, never exponential.
    fn live(&mut self, r: &'f Region, exit: &[bool], mark: bool) -> Vec<bool> {
        let mut live = exit.to_vec();
        for op in r.ops.iter().rev() {
            match &op.kind {
                OpKind::Yield(_) | OpKind::Condition(_) => live = exit.to_vec(),
                OpKind::Return(_) | OpKind::Unreachable => live = vec![false; self.slots],
                OpKind::LocalSet(s, _) => {
                    if let Some(l) = live.get_mut(s.0 as usize) {
                        *l = false;
                    }
                }
                OpKind::LocalGet(s) => {
                    if let Some(l) = live.get_mut(s.0 as usize) {
                        if mark && !*l {
                            self.set(op.result, LAST_READ);
                        }
                        *l = true;
                    }
                }
                OpKind::If {
                    then_region,
                    else_region,
                    ..
                } => {
                    let a = self.live(then_region, &live, mark);
                    let b = self.live(else_region, &live, mark);
                    live = union(&a, &b);
                }
                OpKind::LogicThen { rhs, .. } => {
                    let a = self.live(rhs, &live, mark);
                    live = union(&live, &a);
                }
                OpKind::For { body, .. } => {
                    let after = live;
                    let entry = self.live(body, &after, false);
                    let head = union(&after, &entry);
                    if mark {
                        self.live(body, &head, true);
                    }
                    live = head;
                }
                OpKind::While { cond, body } => {
                    let after = live;
                    let first = self.live(cond, &after, false);
                    let entry = self.live(body, &first, false);
                    let head = self.live(cond, &union(&after, &entry), false);
                    if mark {
                        let entry = self.live(body, &head, true);
                        self.live(cond, &union(&after, &entry), true);
                    }
                    live = head;
                }
                _ => {}
            }
        }
        live
    }

    /// [`FIELD_OUT`] and [`TAKE_BASE`]: a `field` of a struct value whose only
    /// other reader, later in the same region, replaces that field.
    fn fields(&mut self, r: &'f Region) {
        for (k, op) in r.ops.iter().enumerate() {
            if let OpKind::Field {
                base,
                index: Some(i),
                ..
            } = &op.kind
            {
                let depth = self.depth.get(base.0 as usize).copied();
                let users = self.users(*base);
                let set = match users {
                    [(a, da), (b, db)] if Some(*da) == depth && Some(*db) == depth => {
                        let other = if std::ptr::eq(*a, op) { *b } else { *a };
                        match &other.kind {
                            OpKind::FieldSet {
                                base: b2,
                                index: Some(i2),
                                value,
                                ..
                            } if b2 == base && i2 == i && value != base => {
                                let later = r.ops[k + 1..].iter().any(|o| std::ptr::eq(o, other));
                                later.then_some(other.result)
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(set) = set {
                    self.set(op.result, FIELD_OUT);
                    self.set(set, TAKE_BASE);
                }
            }
            for inner in op.kind.regions() {
                self.fields(inner);
            }
        }
    }

    /// [`PLACE_OUT`]: a read of a slot's field path, `local.get` then `field`s,
    /// not the slot's last read, after which the next access to that path in
    /// the region is an assignment replacing it.
    fn places_in(&mut self, r: &'f Region) {
        for (k, op) in r.ops.iter().enumerate() {
            if let OpKind::LocalGet(s) = op.kind {
                if !self.flags_of(op.result, LAST_READ) {
                    if let Some((end, path)) = self.chain(&r.ops, k) {
                        if self.replaced_first(&r.ops, end + 1, s, &path) {
                            let f = r.ops[end].result;
                            self.set(f, PLACE_OUT);
                            self.places.insert(f, (s, path));
                        }
                    }
                }
            }
            for inner in op.kind.regions() {
                self.places_in(inner);
            }
        }
    }

    fn flags_of(&self, v: ValueId, flag: u8) -> bool {
        self.flags.get(v.0 as usize).is_some_and(|f| f & flag != 0)
    }

    /// The read starting at `ops[k]`, a `local.get`, if it is followed right
    /// away by `field`s, each reading the one before as its only reader: the
    /// last one's position and the path read.
    fn chain(&self, ops: &'f [Op], k: usize) -> Option<(usize, Path)> {
        let mut cur = ops.get(k)?.result;
        let mut path = Vec::new();
        let mut j = k + 1;
        while let Some(op) = ops.get(j) {
            let OpKind::Field {
                base,
                index: Some(i),
                ..
            } = &op.kind
            else {
                break;
            };
            let only = matches!(self.users(cur), [(u, _)] if std::ptr::eq(*u, op));
            if *base != cur || !only {
                break;
            }
            path.push(*i as usize);
            cur = op.result;
            j += 1;
        }
        (!path.is_empty()).then(|| (j - 1, path))
    }

    /// True if, from `ops[from]` on, slot `s`'s `path` is replaced by an
    /// assignment before anything reads it: other paths of `s` may be read,
    /// and nested regions must not touch `s`.
    fn replaced_first(&self, ops: &'f [Op], from: usize, s: SlotId, path: &[usize]) -> bool {
        let mut j = from;
        while let Some(op) = ops.get(j) {
            match &op.kind {
                OpKind::LocalGet(s2) if *s2 == s => {
                    if let Some((end, q)) = self.chain(ops, j) {
                        if !overlaps(&q, path) {
                            j = end + 1;
                            continue;
                        }
                    }
                    let mut seen = Vec::new();
                    self.observed(op.result, &[], s, &mut HashMap::new(), &mut seen);
                    if seen.iter().any(|q| overlaps(q, path)) {
                        return false;
                    }
                }
                OpKind::LocalSet(s2, v) if *s2 == s => {
                    let mut written = Vec::new();
                    self.replaced(*v, &[], s, &mut written);
                    return written.iter().any(|w| path.starts_with(w));
                }
                kind if kind.is_terminator() => return false,
                kind => {
                    if kind.regions().iter().any(|r| touches(r, s)) {
                        return false;
                    }
                }
            }
            j += 1;
        }
        false
    }

    /// The paths of slot `s` that the value `v` (the slot's value at `at`)
    /// lets its readers observe. A field read observes its path; replacing a
    /// field and writing the struct back to `s` observes nothing of it; any
    /// other reader observes all of `at`. Approximate in the safe direction.
    fn observed(
        &self,
        v: ValueId,
        at: &[usize],
        s: SlotId,
        paths: &mut HashMap<ValueId, Path>,
        out: &mut Vec<Path>,
    ) {
        paths.insert(v, at.to_vec());
        for (u, _) in self.users(v) {
            match &u.kind {
                OpKind::Field {
                    base,
                    index: Some(i),
                    ..
                } if *base == v => {
                    self.observed(u.result, &extend(at, *i), s, paths, out);
                }
                OpKind::FieldSet {
                    base,
                    index: Some(i),
                    value,
                    ..
                } if *base == v && *value != v => {
                    // The other fields go on in the new struct; this one
                    // comes from `value`.
                    let mut sub = Vec::new();
                    self.observed(u.result, at, s, paths, &mut sub);
                    let field = extend(at, *i);
                    out.extend(sub.into_iter().filter(|q| !q.starts_with(&field)));
                }
                OpKind::FieldSet {
                    base,
                    index: Some(i),
                    value,
                    ..
                } if *value == v && *base != v => match paths.get(base) {
                    Some(bp) if extend(bp, *i) == at => {
                        let bp = bp.clone();
                        let mut sub = Vec::new();
                        self.observed(u.result, &bp, s, paths, &mut sub);
                        for q in sub {
                            if q.starts_with(at) {
                                out.push(q);
                            } else if at.starts_with(&q) {
                                out.push(at.to_vec());
                            }
                        }
                    }
                    _ => out.push(at.to_vec()),
                },
                OpKind::LocalSet(s2, x) if *s2 == s && *x == v && at.is_empty() => {}
                _ => out.push(at.to_vec()),
            }
        }
    }

    /// The paths of slot `s` that writing `v` to it replaces: none where `v`
    /// is the slot's old value at `at`, the replaced fields where it is that
    /// value with fields replaced, all of `at` otherwise.
    fn replaced(&self, v: ValueId, at: &[usize], s: SlotId, out: &mut Vec<Path>) {
        if self.is_old(v, at, s) {
            return;
        }
        match self.def(v).map(|op| &op.kind) {
            Some(OpKind::FieldSet {
                base,
                index: Some(i),
                value,
                ..
            }) => {
                self.replaced(*base, at, s, out);
                self.replaced(*value, &extend(at, *i), s, out);
            }
            _ => out.push(at.to_vec()),
        }
    }

    /// True if `v` is slot `s`'s value at path `at`, read and unchanged.
    fn is_old(&self, v: ValueId, at: &[usize], s: SlotId) -> bool {
        match self.def(v).map(|op| &op.kind) {
            Some(OpKind::LocalGet(s2)) => *s2 == s && at.is_empty(),
            Some(OpKind::Field {
                base,
                index: Some(i),
                ..
            }) => match at.split_last() {
                Some((last, rest)) => *last == *i as usize && self.is_old(*base, rest, s),
                None => false,
            },
            _ => false,
        }
    }
}

fn union(a: &[bool], b: &[bool]) -> Vec<bool> {
    a.iter().zip(b).map(|(x, y)| *x || *y).collect()
}

fn extend(at: &[usize], i: u32) -> Path {
    let mut p = at.to_vec();
    p.push(i as usize);
    p
}

/// True if one path holds the other: reading either reads part of both.
fn overlaps(a: &[usize], b: &[usize]) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// True if `r`, or a region inside it, reads or writes slot `s`.
fn touches(r: &Region, s: SlotId) -> bool {
    r.ops.iter().any(|op| {
        matches!(&op.kind, OpKind::LocalGet(x) | OpKind::LocalSet(x, _) if *x == s)
            || op.kind.regions().iter().any(|inner| touches(inner, s))
    })
}

//! Which values of a function move instead of being shared (C10, decisions
//! 106, 122 and 135).
//!
//! Values are shared until written: a tensor's storage, a `str`'s bytes and a
//! struct's fields are reference-counted, and a write to one that something
//! else also holds copies it first. Writing in place therefore needs the
//! writer to hold the only reference, which this analysis arranges by moving
//! a value, or a struct's field, on its last use instead of sharing it.
//!
//! One backward liveness pass finds every last use. Its facts are *places*: a
//! variable's slot or an SSA value, and a field path inside it (`$st.out`,
//! `%st.inner.s`; the empty path is the whole). After each op, a place is
//! live if something may still read it, along any path through the regions,
//! the next pass of a loop included.
//!
//! - **A value's last use takes it** ([`Moves::takes`]): a call's argument
//!   moves into the callee's parameter, a parameter into what reads it, the
//!   left side of a `str` `+`, the base of `x[i] = v`.
//! - **A variable's last read takes its value** ([`LAST_READ`]): a
//!   `local.get` after which nothing reads the slot before it is written, or
//!   the function returns.
//! - **A field read that is its path's last use moves the field out**: out of
//!   a struct value ([`FIELD_OUT`]: `st.out` and `st.n` of a parameter `st`
//!   read once each, or `s.w` before `s.w[i] = v` replaces it), or out of the
//!   struct in a variable ([`PLACE_OUT`]: `st.out = st.out + p`, also when the
//!   read is in a branch, `st.out = if c { st.out + p } else { q }`).
//!
//! A moved slot is empty and a moved field holds [`Value::Moved`]; reading
//! either is an internal error, so a wrong analysis fails loudly instead of
//! computing with a stand-in. Moving never changes what a program computes,
//! only whether a write copies: [`crate::Options::moves`] turns it off, and
//! tests (the owner's fuzzer among them) run programs both ways.
//!
//! [`Value::Moved`]: crate::value::Value::Moved

use std::collections::HashMap;

use efe_check::ty::Ty;
use efe_ir::{Function, Module, Op, OpKind, Region, SlotId, ValueId};

/// A `local.get`: the slot's last read before it is written, so it takes the
/// slot's value and leaves the slot empty.
pub(crate) const LAST_READ: u8 = 2;
/// A `field` of a struct value: its path's last use, so it moves the field
/// out of the struct, which nothing reads whole again.
pub(crate) const FIELD_OUT: u8 = 4;
/// A `field` ending a read of a slot's field path: that path's last use, so
/// it moves the field out of the struct in the slot (see [`Moves::place`]).
pub(crate) const PLACE_OUT: u8 = 16;

/// A field path: field positions, outermost first; empty for the whole.
type Path = Vec<usize>;

/// What holds a place: a variable's slot or an SSA value.
///
/// Two questions differ: whether a slot or value is still *held* (some
/// later op reads it at all, even only to write it back with a field
/// replaced, which observes none of its paths), and which of its paths are
/// still *observed*. Taking a whole slot or value needs the first to be no;
/// moving a field out needs only the second, for that field's path.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Root {
    /// The paths of a slot later readers observe.
    Slot(u32),
    /// That a slot is read again before it is written (no paths).
    Held(u32),
    /// A value: present as a key while it is held, with the paths observed.
    Value(u32),
}

/// The live places: for each root, the paths something may still read. A
/// value or `Held` slot is held while its key is present, paths or not.
type Live = HashMap<Root, Vec<Path>>;

/// What the analysis found for one function.
pub(crate) struct Moves {
    flags: Vec<u8>,
    /// For each op (by its result), the values whose last use it is.
    takes: Vec<Vec<ValueId>>,
    places: HashMap<ValueId, (SlotId, Path)>,
}

impl Moves {
    /// Nothing moves: every read shares (`Options::moves` off).
    pub(crate) fn none() -> Self {
        Self {
            flags: Vec::new(),
            takes: Vec::new(),
            places: HashMap::new(),
        }
    }

    /// True if `flag` is set for `v`.
    #[inline]
    pub(crate) fn has(&self, v: ValueId, flag: u8) -> bool {
        self.flags.get(v.0 as usize).is_some_and(|f| f & flag != 0)
    }

    /// True if op `at` (its result) is the last use of `v`, so it takes `v`.
    #[inline]
    pub(crate) fn takes(&self, at: ValueId, v: ValueId) -> bool {
        self.takes
            .get(at.0 as usize)
            .is_some_and(|vs| vs.contains(&v))
    }

    /// For a [`PLACE_OUT`] read: the slot and the field path it moves out.
    pub(crate) fn place(&self, v: ValueId) -> Option<&(SlotId, Path)> {
        self.places.get(&v)
    }
}

/// The moves of `f`, a function of `m`.
pub(crate) fn analyze(f: &Function, m: &Module) -> Moves {
    let n = f.values.len();
    let mut a = Analysis {
        f,
        m,
        def: vec![None; n],
        users: vec![Vec::new(); n],
        flags: vec![0; n],
        takes: vec![Vec::new(); n],
        places: HashMap::new(),
    };
    a.index(&f.body);
    a.live(&f.body, &Live::new(), true);
    Moves {
        flags: a.flags,
        takes: a.takes,
        places: a.places,
    }
}

struct Analysis<'f> {
    f: &'f Function,
    m: &'f Module,
    /// The op defining each value (`None` for a parameter or a loop variable).
    def: Vec<Option<&'f Op>>,
    /// The ops reading each value.
    users: Vec<Vec<&'f Op>>,
    flags: Vec<u8>,
    takes: Vec<Vec<ValueId>>,
    places: HashMap<ValueId, (SlotId, Path)>,
}

/// How one op uses one of its operands, for liveness.
enum Read {
    /// The whole value.
    Whole,
    /// One field path of it.
    Path(Path),
    /// Every field but one (a `field_set`'s struct), or the whole if the
    /// struct's layout isn't known.
    AllBut(usize),
}

impl<'f> Analysis<'f> {
    fn users(&self, v: ValueId) -> &[&'f Op] {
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

    /// Records each value's definition and readers.
    fn index(&mut self, r: &'f Region) {
        for op in &r.ops {
            if let Some(d) = self.def.get_mut(op.result.0 as usize) {
                *d = Some(op);
            }
            for v in op.kind.operands() {
                if let Some(u) = self.users.get_mut(v.0 as usize) {
                    u.push(op);
                }
            }
            for inner in op.kind.regions() {
                self.index(inner);
            }
        }
    }

    /// The places live at the start of `r`, given those live where it ends
    /// (`exit`, for a region ending in `yield` or `condition`), marking each
    /// last use when `mark` is set.
    ///
    /// Liveness is a gen/kill problem per place (a read generates, a write or
    /// a definition kills), and the regions nest without `break` or
    /// `continue`, so a loop's fixed point has a closed form: the head of a
    /// `for` is what is live after it plus what its body needs given that
    /// (one pass); a `while` takes one more pass for its condition. Each loop
    /// is marked in a last pass with the exact exits, so deep nesting costs
    /// passes linear in the depth, never exponential (record section 4).
    fn live(&mut self, r: &'f Region, exit: &Live, mark: bool) -> Live {
        let chains = self.chains(&r.ops);
        let linked: std::collections::HashSet<usize> = chains
            .iter()
            .flat_map(|(start, (end, _))| start + 1..=*end)
            .collect();
        let mut live = exit.clone();
        for (k, op) in r.ops.iter().enumerate().rev() {
            match &op.kind {
                OpKind::Yield(v) | OpKind::Return(v) => {
                    live = if matches!(op.kind, OpKind::Yield(_)) {
                        exit.clone()
                    } else {
                        Live::new()
                    };
                    if let Some(v) = v {
                        self.read(op, *v, Read::Whole, &mut live, mark);
                    }
                }
                OpKind::Condition(v) => {
                    live = exit.clone();
                    self.read(op, *v, Read::Whole, &mut live, mark);
                }
                OpKind::Unreachable => live = Live::new(),
                OpKind::If {
                    cond,
                    then_region,
                    else_region,
                } => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let a = self.live(then_region, &live, mark);
                    let b = self.live(else_region, &live, mark);
                    live = union(&a, &b);
                    self.read(op, *cond, Read::Whole, &mut live, mark);
                }
                OpKind::Match { value, arms } => {
                    // As an `if` with one region per arm; each arm's binds
                    // are defined at its start.
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let mut entry = Live::new();
                    for arm in arms {
                        let mut a = self.live(&arm.body, &live, mark);
                        for (_, b) in &arm.binds {
                            kill(&mut a, Root::Value(b.0), &[]);
                        }
                        entry = union(&entry, &a);
                    }
                    live = entry;
                    self.read(op, *value, Read::Whole, &mut live, mark);
                }
                OpKind::LogicThen { lhs, rhs, .. } => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let a = self.live(rhs, &live, mark);
                    live = union(&live, &a);
                    self.read(op, *lhs, Read::Whole, &mut live, mark);
                }
                OpKind::For { range, var, body } => {
                    let after = live;
                    let mut entry = self.live(body, &after, false);
                    kill(&mut entry, Root::Value(var.0), &[]);
                    let head = union(&after, &entry);
                    if mark {
                        self.live(body, &head, true);
                    }
                    live = head;
                    self.read(op, *range, Read::Whole, &mut live, mark);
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
                OpKind::LocalSet(s, v) => {
                    live.remove(&Root::Held(s.0));
                    let mut written = Vec::new();
                    self.replaced(*v, &[], *s, &mut written);
                    for w in &written {
                        self.kill_written(&mut live, *s, w);
                    }
                    self.read(op, *v, Read::Whole, &mut live, mark);
                }
                OpKind::LocalGet(s) => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let slot = Root::Slot(s.0);
                    let dead = !live.contains_key(&Root::Held(s.0));
                    if mark && dead {
                        self.set(op.result, LAST_READ);
                    }
                    live.entry(Root::Held(s.0)).or_default();
                    match chains.get(&k) {
                        Some((end, path)) => {
                            if mark && !dead && !overlaps_live(&live, slot, path) {
                                let f = r.ops[*end].result;
                                self.set(f, PLACE_OUT);
                                self.places.insert(f, (*s, path.clone()));
                            }
                            mark_live(&mut live, slot, path.clone());
                        }
                        None => {
                            let mut seen = Vec::new();
                            self.observed(op.result, &[], *s, &mut HashMap::new(), &mut seen);
                            for q in seen {
                                mark_live(&mut live, slot, q);
                            }
                        }
                    }
                }
                // A field read inside a slot's chain reads the slot, which
                // its `local.get` accounts for; each link takes the one
                // before, its only reader.
                OpKind::Field { base, .. } if linked.contains(&k) => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    self.read(op, *base, Read::Whole, &mut live, mark);
                }
                OpKind::Field {
                    base,
                    index: Some(i),
                    ..
                } => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let path = vec![*i as usize];
                    let dead = !live.contains_key(&Root::Value(base.0));
                    if mark && !dead && !overlaps_live(&live, Root::Value(base.0), &path) {
                        self.set(op.result, FIELD_OUT);
                    }
                    self.read(op, *base, Read::Path(path), &mut live, mark);
                }
                OpKind::FieldSet {
                    base,
                    index: Some(i),
                    value,
                    ..
                } => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    self.read(op, *base, Read::AllBut(*i as usize), &mut live, mark);
                    self.read(op, *value, Read::Whole, &mut live, mark);
                }
                kind => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    for v in kind.operands() {
                        self.read(op, v, Read::Whole, &mut live, mark);
                    }
                }
            }
        }
        live
    }

    /// `op` reads `v` as `how`: if nothing reads `v` after `op` (and `op`
    /// names it once), `op` takes it; then the read makes its places live.
    fn read(&mut self, op: &'f Op, v: ValueId, how: Read, live: &mut Live, mark: bool) {
        let root = Root::Value(v.0);
        if mark && !live.contains_key(&root) {
            let once = op.kind.operands().iter().filter(|x| **x == v).count() == 1;
            if once {
                if let Some(t) = self.takes.get_mut(op.result.0 as usize) {
                    t.push(v);
                }
            }
        }
        // Held until this op, whatever it observes.
        live.entry(root).or_default();
        match how {
            Read::Whole => mark_live(live, root, Vec::new()),
            Read::Path(p) => mark_live(live, root, p),
            Read::AllBut(i) => match self.field_count(v) {
                Some(n) => {
                    for j in (0..n).filter(|j| *j != i) {
                        mark_live(live, root, vec![j]);
                    }
                }
                None => mark_live(live, root, Vec::new()),
            },
        }
    }

    /// How many fields the struct or layer value `v` has, if its type says.
    fn field_count(&self, v: ValueId) -> Option<usize> {
        self.fields(self.f.values.get(v.0 as usize)?)
            .map(|f| f.len())
    }

    /// The types of a struct's fields or a layer's members.
    fn fields(&self, ty: &Ty) -> Option<Vec<&'f Ty>> {
        match ty {
            Ty::Struct { def, .. } => self
                .m
                .struct_of(*def)
                .map(|s| s.fields.iter().map(|f| &f.ty).collect()),
            Ty::Layer { def, .. } => self
                .m
                .layer_of(*def)
                .map(|l| l.members.iter().map(|m| &m.ty).collect()),
            _ => None,
        }
    }

    /// Writing slot `s`'s path `w` (an assignment replacing it): the live
    /// paths under `w` end, and a live path holding `w` (all of `st`, read
    /// after `st.out = …`) now observes everything in it but `w`, which is
    /// the new value. Where a layout isn't known, the holding path stays.
    fn kill_written(&self, live: &mut Live, s: SlotId, w: &[usize]) {
        let root = Root::Slot(s.0);
        let Some(paths) = live.get(&root).cloned() else {
            return;
        };
        let mut out: Vec<Path> = Vec::new();
        for p in paths {
            if p.starts_with(w) {
                continue;
            }
            let rest = if w.starts_with(&p) {
                self.all_but(s, &p, w)
            } else {
                None
            };
            for q in rest.unwrap_or_else(|| vec![p]) {
                if !out.contains(&q) {
                    out.push(q);
                }
            }
        }
        if out.is_empty() {
            live.remove(&root);
        } else {
            live.insert(root, out);
        }
    }

    /// The paths that make up slot `s`'s path `p` but for `w` inside it: at
    /// each level from `p` down to `w`, the other fields.
    fn all_but(&self, s: SlotId, p: &[usize], w: &[usize]) -> Option<Vec<Path>> {
        let mut ty: &'f Ty = &self.f.slots.get(s.0 as usize)?.ty;
        for i in p {
            ty = *self.fields(ty)?.get(*i)?;
        }
        let mut out = Vec::new();
        for d in p.len()..w.len() {
            let fields = self.fields(ty)?;
            for j in (0..fields.len()).filter(|j| *j != w[d]) {
                let mut q = w[..d].to_vec();
                q.push(j);
                out.push(q);
            }
            ty = *fields.get(w[d])?;
        }
        Some(out)
    }

    /// The slot reads in `ops` that are `local.get` followed right away by
    /// `field`s, each read only by the next: start → (last position, path).
    fn chains(&self, ops: &'f [Op]) -> HashMap<usize, (usize, Path)> {
        let mut found = HashMap::new();
        for (k, op) in ops.iter().enumerate() {
            if !matches!(op.kind, OpKind::LocalGet(_)) {
                continue;
            }
            let mut cur = op.result;
            let mut path = Vec::new();
            let mut j = k + 1;
            while let Some(next) = ops.get(j) {
                let OpKind::Field {
                    base,
                    index: Some(i),
                    ..
                } = &next.kind
                else {
                    break;
                };
                let only = matches!(self.users(cur), [u] if std::ptr::eq(*u, next));
                if *base != cur || !only {
                    break;
                }
                path.push(*i as usize);
                cur = next.result;
                j += 1;
            }
            if !path.is_empty() {
                found.insert(k, (j - 1, path));
            }
        }
        found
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
        for u in self.users(v) {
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

fn mark_live(live: &mut Live, root: Root, path: Path) {
    let paths = live.entry(root).or_default();
    if !paths.contains(&path) {
        paths.push(path);
    }
}

/// Removes the places of `root` under `at` (all of them for the empty path).
fn kill(live: &mut Live, root: Root, at: &[usize]) {
    if let Some(paths) = live.get_mut(&root) {
        paths.retain(|p| !p.starts_with(at));
        if paths.is_empty() {
            live.remove(&root);
        }
    }
}

/// True if a live place of `root` overlaps `path`: one holds the other.
fn overlaps_live(live: &Live, root: Root, path: &[usize]) -> bool {
    live.get(&root)
        .is_some_and(|ps| ps.iter().any(|p| overlaps(p, path)))
}

fn union(a: &Live, b: &Live) -> Live {
    let mut out = a.clone();
    for (root, paths) in b {
        out.entry(*root).or_default();
        for p in paths {
            mark_live(&mut out, *root, p.clone());
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use std::fmt::Write;
    use std::time::Instant;

    /// One function of `n` statements: field writes and reads, appends,
    /// branches and loops nested up to four deep, over a struct variable.
    fn large(n: usize) -> String {
        let mut s = String::from(
            "struct In {\n    s: str;\n}\n\nstruct St {\n    out: str;\n    n: i64;\n    inner: In;\n}\n\nfn emit(out: str, p: str) -> str {\n    out + p\n}\n\nfn main() {\n    let mut st = St(out: \"\", n: 0, inner: In(s: \"\"));\n    let mut a = \"a\";\n",
        );
        let mut depth = 0;
        let mut seed: u64 = 0x0EFE_0001;
        for i in 0..n {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let pad = "    ".repeat(depth + 1);
            match seed % 10 {
                0 if depth < 4 => {
                    writeln!(s, "{pad}if len(a) % 2 == 0 {{").unwrap();
                    depth += 1;
                }
                1 if depth < 4 => {
                    writeln!(s, "{pad}for i{i} in 0..2 {{").unwrap();
                    depth += 1;
                }
                2 if depth > 0 => {
                    depth -= 1;
                    writeln!(s, "{}}}", "    ".repeat(depth + 1)).unwrap();
                }
                3 => writeln!(s, "{pad}st.out = st.out + a;").unwrap(),
                4 => writeln!(s, "{pad}st.inner.s = emit(st.inner.s, \"x\");").unwrap(),
                5 => writeln!(s, "{pad}a = a + st.out;").unwrap(),
                6 => writeln!(s, "{pad}st.n = st.n + len(st.inner.s);").unwrap(),
                7 => writeln!(
                    s,
                    "{pad}st.out = if st.n % 2 == 0 {{ st.out + \"p\" }} else {{ a }};"
                )
                .unwrap(),
                8 => writeln!(s, "{pad}st.inner = In(s: st.inner.s + \"y\");").unwrap(),
                _ => writeln!(s, "{pad}a = emit(a, \"z\");").unwrap(),
            }
        }
        while depth > 0 {
            depth -= 1;
            writeln!(s, "{}}}", "    ".repeat(depth + 1)).unwrap();
        }
        s.push_str("    print(len(st.out), st.n, len(a));\n}\n");
        s
    }

    #[test]
    fn the_pass_is_fast_on_a_large_function() {
        let src = large(4_000);
        let module = efe_ir::lower_source(&src).expect("the generated program lowers");
        let ops: usize = module.functions.iter().map(|f| f.values.len()).sum();
        let start = Instant::now();
        for f in &module.functions {
            let _ = super::analyze(f, &module);
        }
        let took = start.elapsed();
        eprintln!(
            "{} lines, {ops} values: the move analysis took {took:?}",
            src.lines().count()
        );
        assert!(took.as_secs_f64() < 10.0, "{took:?}");
    }
}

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
//! - **So does a list item read that is its path's last use** (Stage G3b,
//!   decision 190): `xs[i] = push(xs[i], v)` moves the item out of the list
//!   in `xs`, as a field moves out of a struct. A path step is a field or an
//!   index ([`Step`]); an index names its item by a [`Key`] that is the same
//!   at the read and the write: a constant, an SSA value, a `let mut`
//!   variable not written between them, or a fixed-width scalar integer
//!   operation with the same operands, including uses of adaptive locals and
//!   globals. An index step ends a list or map path. Two index steps may
//!   name the same item unless both are different constants. A read is checked
//!   against every step it may overlap, while a write removes only the path
//!   it names exactly. A key that a loop computes names another item in the
//!   next pass, so a path through it is there one through any item, less those
//!   the pass before writes ([`Step::Except`]).
//!
//! A moved slot is empty and a moved field holds [`Value::Moved`]; reading
//! either is an internal error, so a wrong analysis fails loudly instead of
//! computing with a stand-in. A write to one field may check others, which reads
//! their types and not their values ([`CHECKED`], decision 292). Moving never changes what a program computes,
//! only whether a write copies: [`crate::Options::moves`] turns it off, and
//! tests (the owner's fuzzer among them) run programs both ways.
//!
//! [`Value::Moved`]: crate::value::Value::Moved

use std::collections::HashMap;

use efe_check::dim::Dim;
use efe_check::ty::{Dt, Ty, WeakKind, is_int};
use efe_ir::{BinOp, Function, GlobalId, Module, Op, OpKind, Region, SlotId, UnOp, ValueId};
use efe_parser::ElemType;
use efe_resolve::DefId;

use crate::carried::names_param;
use crate::interp::names_size;

/// A `local.get`: the slot's last read before it is written, so it takes the
/// slot's value and leaves the slot empty.
pub(crate) const LAST_READ: u8 = 2;
/// A `field` of a struct value: its path's last use, so it moves the field
/// out of the struct, which nothing reads whole again.
pub(crate) const FIELD_OUT: u8 = 4;
/// A `field` ending a read of a slot's field path: that path's last use, so
/// it moves the field out of the struct in the slot (see [`Moves::place`]).
pub(crate) const PLACE_OUT: u8 = 16;
/// Of a [`PLACE_OUT`] read: before the place is refilled, a write to another
/// field may check the struct whole, this part included (decision 292).
pub(crate) const CHECKED: u8 = 32;

#[cfg(test)]
thread_local! {
    /// Brings F19 back in this crate's unit tests, so that a program can hand the
    /// interpreter a part that moved out, and the tests see what becomes of it.
    pub(crate) static FORGET_PUT_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A path inside a value: its steps, outermost first; empty for the whole.
pub(crate) type Path = Vec<Step>;

/// One step of a path (decision 190).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Step {
    /// A struct's field or a layer's member, by its position.
    Field(usize),
    /// A list's item, by a key that is the same wherever this path is read
    /// or written.
    Index(Key),
    /// Any item but those these keys name. Only in a live path: the items a
    /// write to one of them converts, or one that another pass of a loop reads,
    /// less those written before.
    Except(Vec<Key>),
    /// Ends the path of a part that an op needs to be there, whatever is in it:
    /// `g.l[0] = 5` needs the list in `g.l` though nothing reads it after, and
    /// so does a read whose result nothing uses. The part can't move out before
    /// that op, and what is inside it can. Only in a live path.
    Shell,
}

/// What names an item the same at a read and at a write (decision 190).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Key {
    /// A constant index.
    Const(i128),
    /// An SSA value: a loop variable, an immutable `let`, a parameter.
    Value(u32),
    /// A `let mut` variable's slot, at one version: no write to it between
    /// two reads of the same version.
    Slot(u32, u32),
    /// A text constant, a map's key (Stage G3c): the same text names the
    /// same key wherever it is written; the number stands for the text.
    Text(u32),
    /// A fixed-width scalar integer expression, interned by operation, type,
    /// and ordered operands.
    Computed(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum IntegerExpr {
    Global {
        global: GlobalId,
        dtype: Dt,
    },
    Adapt {
        dtype: ElemType,
        operand: (Dt, Key),
    },
    Neg {
        dtype: ElemType,
        operand: (Dt, Key),
    },
    Binary {
        op: BinOp,
        dtype: ElemType,
        lhs: (Dt, Key),
        rhs: (Dt, Key),
    },
}

impl IntegerExpr {
    /// The keys of its operands.
    fn keys(&self) -> Vec<Key> {
        match self {
            Self::Global { .. } => Vec::new(),
            Self::Adapt { operand, .. } | Self::Neg { operand, .. } => vec![operand.1],
            Self::Binary { lhs, rhs, .. } => vec![lhs.1, rhs.1],
        }
    }
}

impl Step {
    /// True if this step and `other` may name the same field or item.
    fn may_alias(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Field(a), Self::Field(b)) => a == b,
            (Self::Index(Key::Const(a)), Self::Index(Key::Const(b))) => a == b,
            (Self::Index(Key::Text(a)), Self::Index(Key::Text(b))) => a == b,
            (Self::Index(Key::Const(_)), Self::Index(Key::Text(_)))
            | (Self::Index(Key::Text(_)), Self::Index(Key::Const(_))) => false,
            (Self::Index(_), Self::Index(_)) => true,
            // One key names one item wherever both are read.
            (Self::Index(k), Self::Except(but)) | (Self::Except(but), Self::Index(k)) => {
                !but.contains(k)
            }
            (Self::Except(_), Self::Except(_)) => true,
            _ => false,
        }
    }
}

/// What holds a place: a variable's slot or an SSA value.
///
/// Two questions differ: whether a slot or value is still *held* (some
/// later op reads it at all, even only to write it back with a field
/// replaced, which observes none of its other paths), and which of its paths are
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
    let (mut found, checks) = pass(f, m, false);
    // What moves out only while the checks of field writes don't count as
    // reads is what such a check still looks at.
    if checks {
        let (strict, _) = pass(f, m, true);
        for v in found.places.keys() {
            if !strict.has(*v, PLACE_OUT) {
                if let Some(flags) = found.flags.get_mut(v.0 as usize) {
                    *flags |= CHECKED;
                }
            }
        }
    }
    found
}

/// One pass over `f`, with the checks a field write makes of the other fields
/// counted as reads if `strict`; and whether `f` has such a write.
fn pass(f: &Function, m: &Module, strict: bool) -> (Moves, bool) {
    let n = f.values.len();
    let mut a = Analysis {
        f,
        m,
        def: vec![None; n],
        versions: HashMap::new(),
        computed_keys: HashMap::new(),
        computed: Vec::new(),
        loops: HashMap::new(),
        born: vec![0; n],
        slots_born: vec![0],
        loop_count: 0,
        users: vec![Vec::new(); n],
        flags: vec![0; n],
        takes: vec![Vec::new(); n],
        places: HashMap::new(),
        texts: std::cell::RefCell::new(HashMap::new()),
        strict,
        checks: false,
    };
    a.index(&f.body);
    a.version(&f.body, 0, &mut HashMap::new(), &mut HashMap::new());
    a.live(&f.body, &Live::new(), true);
    let found = Moves {
        flags: a.flags,
        takes: a.takes,
        places: a.places,
    };
    (found, a.checks)
}

struct Analysis<'f> {
    f: &'f Function,
    m: &'f Module,
    /// The version of each `local.get`'s slot (decision 190): two reads of
    /// one slot at one version read the same value.
    versions: HashMap<u32, u32>,
    /// The identity of each supported scalar integer operation or constant use.
    computed_keys: HashMap<ValueId, u32>,
    /// The keys each [`Key::Computed`] is computed from.
    computed: Vec<Vec<Key>>,
    /// Each loop's number and the last number of a loop inside it, by its
    /// result. The function's body is 0.
    loops: HashMap<ValueId, (u32, u32)>,
    /// The innermost loop defining each value.
    born: Vec<u32>,
    /// The innermost loop each slot version starts in, by version.
    slots_born: Vec<u32>,
    loop_count: u32,
    /// The op defining each value (`None` for a parameter or a loop variable).
    def: Vec<Option<&'f Op>>,
    /// The ops reading each value.
    users: Vec<Vec<&'f Op>>,
    flags: Vec<u8>,
    takes: Vec<Vec<ValueId>>,
    places: HashMap<ValueId, (SlotId, Path)>,
    /// The number of each text constant used as a key (`Key::Text`).
    texts: std::cell::RefCell<HashMap<String, u32>>,
    /// Counts the checks of a field write as reads ([`Self::looked_at`]).
    strict: bool,
    /// Some field write checks another field.
    checks: bool,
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

    /// Gives each `local.get` its slot's version, in program order: a write
    /// to the slot, and a region or loop that may write it, starts a new
    /// one. A loop's body starts with new versions for the slots it writes,
    /// since a pass may follow another. At an integer operation, its operands
    /// already have their identities, including their slot versions at the read.
    /// `inside` is the loop `r` is in, 0 for none.
    fn version(
        &mut self,
        r: &'f Region,
        inside: u32,
        cur: &mut HashMap<u32, u32>,
        expressions: &mut HashMap<IntegerExpr, u32>,
    ) {
        for op in &r.ops {
            self.bear(op.result, inside);
            match &op.kind {
                OpKind::LocalGet(s) => {
                    let v = *cur.entry(s.0).or_insert(0);
                    self.versions.insert(op.result.0, v);
                }
                OpKind::LocalSet(s, _) => {
                    let new = self.new_version(inside);
                    cur.insert(s.0, new);
                }
                OpKind::Unary(..)
                | OpKind::Binary(..)
                | OpKind::Adapt(_)
                | OpKind::GlobalGet(_) => {
                    if let Some(expr) = self.integer_expr(op) {
                        let next =
                            u32::try_from(expressions.len()).expect("one identity per value");
                        let id = *expressions.entry(expr).or_insert(next);
                        if id == next {
                            self.computed.push(expr.keys());
                        }
                        self.computed_keys.insert(op.result, id);
                    }
                }
                _ => {}
            }
            let regions = op.kind.regions();
            if regions.is_empty() {
                continue;
            }
            let mut written = Vec::new();
            for inner in &regions {
                slots_written(inner, &mut written);
            }
            let mut within = inside;
            if matches!(op.kind, OpKind::For { .. } | OpKind::While { .. }) {
                self.loop_count += 1;
                within = self.loop_count;
                for s in &written {
                    let new = self.new_version(within);
                    cur.insert(*s, new);
                }
            }
            match &op.kind {
                OpKind::For { var, .. } => self.bear(*var, within),
                OpKind::Match { arms, .. } => {
                    for (_, b) in arms.iter().flat_map(|a| &a.binds) {
                        self.bear(*b, within);
                    }
                }
                _ => {}
            }
            for inner in regions {
                let mut c = cur.clone();
                self.version(inner, within, &mut c, expressions);
            }
            if within != inside {
                self.loops.insert(op.result, (within, self.loop_count));
            }
            for s in &written {
                let new = self.new_version(inside);
                cur.insert(*s, new);
            }
        }
    }

    /// `v` is defined in loop `inside`.
    fn bear(&mut self, v: ValueId, inside: u32) {
        if let Some(b) = self.born.get_mut(v.0 as usize) {
            *b = inside;
        }
    }

    /// A slot version that starts in loop `inside`.
    fn new_version(&mut self, inside: u32) -> u32 {
        self.slots_born.push(inside);
        u32::try_from(self.slots_born.len() - 1).expect("one version per write")
    }

    /// True if `key` may name another item in another pass of the loops
    /// numbered `first` to `last`: something in them computes it.
    fn varies(&self, key: Key, (first, last): (u32, u32)) -> bool {
        let inside = |l: Option<&u32>| l.is_none_or(|l| (first..=last).contains(l));
        let (mut work, mut seen) = (vec![key], std::collections::HashSet::new());
        while let Some(k) = work.pop() {
            match k {
                Key::Const(_) | Key::Text(_) => {}
                Key::Value(v) => {
                    if inside(self.born.get(v as usize)) {
                        return true;
                    }
                }
                Key::Slot(_, version) => {
                    if inside(self.slots_born.get(version as usize)) {
                        return true;
                    }
                }
                Key::Computed(id) => {
                    if seen.insert(id) {
                        work.extend(self.computed.get(id as usize).into_iter().flatten());
                    }
                }
            }
        }
        false
    }

    /// The places live at the start of a pass of loop `op`, as the pass before
    /// it sees them. A key the loop computes names another item there, so a
    /// path through it is one through any item: `xs[i] = v` doesn't replace
    /// what the next pass reads as `xs[i]`.
    fn another_pass(&self, op: &Op, live: &Live) -> Live {
        let Some(&loops) = self.loops.get(&op.result) else {
            return live.clone();
        };
        let mut out = Live::new();
        for (root, paths) in live {
            out.entry(*root).or_default();
            for p in paths {
                let there = |s: &Step| match s {
                    Step::Index(k) if self.varies(*k, loops) => Step::Except(Vec::new()),
                    Step::Except(but) => Step::Except(
                        but.iter()
                            .copied()
                            .filter(|k| !self.varies(*k, loops))
                            .collect(),
                    ),
                    s => s.clone(),
                };
                mark_live(&mut out, *root, p.iter().map(there).collect());
            }
        }
        out
    }

    fn scalar_integer(&self, v: ValueId) -> Option<Dt> {
        match self.f.values.get(v.0 as usize) {
            Some(Ty::Tensor(t)) if t.shape.is_scalar() => match t.dtype {
                Dt::Known(dtype) if is_int(dtype) => Some(t.dtype),
                Dt::Weak(WeakKind::Int) => Some(t.dtype),
                _ => None,
            },
            _ => None,
        }
    }

    fn integer_expr(&self, op: &Op) -> Option<IntegerExpr> {
        let dtype = self.scalar_integer(op.result)?;
        // An untyped global can be read at several dtypes in one function.
        if let OpKind::GlobalGet(global) = op.kind {
            return Some(IntegerExpr::Global { global, dtype });
        }
        let Dt::Known(dtype) = dtype else {
            return None;
        };
        // Shifts may take a count of another integer type or a weak literal.
        // A literal's Key carries only its value, so record operand types too.
        let operand = |v| Some((self.scalar_integer(v)?, self.key(v)));
        match op.kind {
            OpKind::Adapt(v) => Some(IntegerExpr::Adapt {
                dtype,
                operand: operand(v)?,
            }),
            OpKind::Unary(UnOp::Neg, v) => Some(IntegerExpr::Neg {
                dtype,
                operand: operand(v)?,
            }),
            OpKind::Binary(
                op @ (BinOp::Add
                | BinOp::Sub
                | BinOp::Mul
                | BinOp::Div
                | BinOp::Rem
                | BinOp::BitAnd
                | BinOp::BitOr
                | BinOp::BitXor
                | BinOp::Shl
                | BinOp::Shr),
                lhs,
                rhs,
            ) => Some(IntegerExpr::Binary {
                op,
                dtype,
                lhs: operand(lhs)?,
                rhs: operand(rhs)?,
            }),
            _ => None,
        }
    }

    /// The key of the index value `v`, if it names the same item wherever
    /// it is read.
    fn key(&self, v: ValueId) -> Key {
        match self.def(v).map(|op| &op.kind) {
            Some(OpKind::Const(efe_ir::Const::Int(n))) => Key::Const(*n),
            Some(OpKind::Const(efe_ir::Const::Str(s))) => {
                let mut texts = self.texts.borrow_mut();
                let next = u32::try_from(texts.len()).unwrap_or(u32::MAX);
                Key::Text(*texts.entry(s.clone()).or_insert(next))
            }
            Some(OpKind::LocalGet(s)) => {
                Key::Slot(s.0, self.versions.get(&v.0).copied().unwrap_or(0))
            }
            _ => self
                .computed_keys
                .get(&v)
                .map_or(Key::Value(v.0), |&id| Key::Computed(id)),
        }
    }

    /// True if `v` is a list or a map, whose items or values an index path
    /// may name.
    fn is_list(&self, v: ValueId) -> bool {
        matches!(
            self.f.values.get(v.0 as usize),
            Some(Ty::List { .. } | Ty::Map { .. })
        )
    }

    /// True if `func` is the prelude's `get_or`, which a path reads as
    /// `m[k]` (decision 201).
    fn is_get_or(&self, func: efe_ir::FuncId) -> bool {
        let f = self.m.function(func);
        f.prelude && f.name == "get_or"
    }

    /// The step an op reading `base` takes into it: a field, or one index
    /// of a list.
    fn step(&self, op: &Op, base: ValueId) -> Option<Step> {
        match &op.kind {
            OpKind::Field {
                base: b,
                index: Some(i),
                ..
            } if *b == base => Some(Step::Field(*i as usize)),
            OpKind::Index { base: b, indices } if *b == base && self.is_list(base) => {
                match indices.as_slice() {
                    [k] if !matches!(self.f.values.get(k.0 as usize), Some(Ty::Range)) => {
                        Some(Step::Index(self.key(*k)))
                    }
                    _ => None,
                }
            }
            // `get_or(m, k, d)` reads `m[k]` (decision 201).
            OpKind::Call { func, args }
                if args.len() == 3
                    && args[0] == base
                    && self.is_get_or(*func)
                    && self.is_list(base) =>
            {
                Some(Step::Index(self.key(args[1])))
            }
            _ => None,
        }
    }

    /// Records each value's definition and readers.
    fn index(&mut self, r: &'f Region) {
        for op in &r.ops {
            if let Some(d) = self.def.get_mut(op.result.0 as usize) {
                *d = Some(op);
            }
            match op.kind {
                OpKind::FieldSet { base, .. } => {
                    self.checks = self.checks || !self.looked_at(base).is_empty();
                }
                OpKind::IndexSet { base, .. } => {
                    self.checks = self.checks || self.converts_items(base);
                }
                _ => {}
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
        let (chains, linked) = self.chains(&r.ops);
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
                    let head = union(&after, &self.another_pass(op, &entry));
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
                    let again = union(&after, &self.another_pass(op, &entry));
                    let head = self.live(cond, &again, false);
                    if mark {
                        let head = self.another_pass(op, &head);
                        let entry = self.live(body, &head, true);
                        let again = union(&after, &self.another_pass(op, &entry));
                        self.live(cond, &again, true);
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
                            // An item may also move when the next write to
                            // the slot refills exactly it before anything
                            // reads the slot (decision 190): a later read of
                            // an item it may alias then reads the new one.
                            let free = !overlaps_live(&live, slot, path)
                                || (matches!(path.last(), Some(Step::Index(_)))
                                    && self.refilled_next(&r.ops, *end, *s, path));
                            // The item moves where its path ends. A read
                            // in between, as `s.i` in `s.xs[s.i]`, may have
                            // taken the slot or this very item by then.
                            if mark
                                && !dead
                                && free
                                && !self.taken_between(&r.ops, &chains, (k, *end), *s, path)
                            {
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
                // A field or item read inside a slot's chain reads the slot,
                // which its `local.get` accounts for; each link takes the
                // one before, its only reader.
                OpKind::Field { base, .. } if linked.contains(&k) => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    self.read(op, *base, Read::Whole, &mut live, mark);
                }
                OpKind::Index { base, indices } if linked.contains(&k) => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    self.read(op, *base, Read::Whole, &mut live, mark);
                    for i in indices {
                        self.read(op, *i, Read::Whole, &mut live, mark);
                    }
                }
                OpKind::Field {
                    base,
                    index: Some(i),
                    ..
                } => {
                    kill(&mut live, Root::Value(op.result.0), &[]);
                    let path = vec![Step::Field(*i as usize)];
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
                        mark_live(live, root, vec![Step::Field(j)]);
                    }
                }
                None => mark_live(live, root, Vec::new()),
            },
        }
    }

    /// The fields of the struct or layer `v` that a write to one of its fields
    /// may check: those declared with its sizes, where its type leaves one
    /// open, or with its type parameters. More than the write's own check
    /// reads is safe here.
    fn looked_at(&self, v: ValueId) -> Vec<usize> {
        let ty = self.f.values.get(v.0 as usize);
        let (dims, open): (&[DefId], bool) = match ty {
            Some(Ty::Struct { def, dims, .. }) => match self.m.struct_of(*def) {
                Some(s) => (&s.dims, dims.contains(&Dim::Unknown)),
                None => return Vec::new(),
            },
            Some(Ty::Layer { def, .. }) => match self.m.layer_of(*def) {
                Some(l) => (&l.dims, true),
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        let fields = ty.and_then(|t| self.fields(t)).unwrap_or_default();
        (0..fields.len())
            .filter(|&i| {
                names_param(fields[i]) || (open && dims.iter().any(|d| names_size(fields[i], *d)))
            })
            .collect()
    }

    /// True if a write to an item of the list or map `v` may convert what it
    /// holds: untyped numbers, which take the type the new one has.
    fn converts_items(&self, v: ValueId) -> bool {
        match self.f.values.get(v.0 as usize) {
            Some(Ty::List { args } | Ty::Map { args }) => args.iter().any(may_be_untyped),
            _ => false,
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
    fn kill_written(&self, live: &mut Live, s: SlotId, w: &[Step]) {
        let root = Root::Slot(s.0);
        let Some(paths) = live.get(&root).cloned() else {
            return;
        };
        let mut out: Vec<Path> = Vec::new();
        for p in paths {
            if p.starts_with(w) {
                continue;
            }
            // Any item but some: now but this one too.
            if let Some((Step::Index(k), before)) = w.split_last() {
                if let (true, Some(Step::Except(but))) =
                    (p.starts_with(before), p.get(before.len()))
                {
                    let mut but = but.clone();
                    if !but.contains(k) {
                        but.push(*k);
                    }
                    let mut q = p.clone();
                    q[before.len()] = Step::Except(but);
                    add_path(&mut out, q);
                    continue;
                }
            }
            let rest = if w.starts_with(&p) {
                self.all_but(s, &p, w)
            } else {
                None
            };
            for q in rest.unwrap_or_else(|| vec![p]) {
                add_path(&mut out, q);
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
    /// A list's items can't be listed, so a path through an index gives
    /// `None`, and the holding path stays.
    fn all_but(&self, s: SlotId, p: &[Step], w: &[Step]) -> Option<Vec<Path>> {
        let field = |step: &Step| match step {
            Step::Field(i) => Some(*i),
            Step::Index(_) | Step::Except(_) | Step::Shell => None,
        };
        let mut ty: &'f Ty = &self.f.slots.get(s.0 as usize)?.ty;
        for step in p {
            ty = *self.fields(ty)?.get(field(step)?)?;
        }
        let mut out = Vec::new();
        for d in p.len()..w.len() {
            let fields = self.fields(ty)?;
            let wd = field(&w[d])?;
            for j in (0..fields.len()).filter(|j| *j != wd) {
                let mut q = w[..d].to_vec();
                q.push(Step::Field(j));
                out.push(q);
            }
            ty = *fields.get(wd)?;
        }
        Some(out)
    }

    /// True if a `local.get` of slot `s` between positions `from` and `end` in
    /// `ops`, whose flags are set already, takes the whole slot, or starts a
    /// chain that moves an item out of it that `path` may name. The read that
    /// starts at `from` then goes through its own copy of the slot instead. No
    /// op between the links of a chain holds a region ([`Self::chains`]).
    fn taken_between(
        &self,
        ops: &'f [Op],
        chains: &HashMap<usize, (usize, Path)>,
        (from, end): (usize, usize),
        s: SlotId,
        path: &Path,
    ) -> bool {
        let has =
            |v: ValueId, flag: u8| self.flags.get(v.0 as usize).is_some_and(|f| f & flag != 0);
        (from + 1..end).any(|j| {
            matches!(ops[j].kind, OpKind::LocalGet(s2) if s2 == s)
                && (has(ops[j].result, LAST_READ)
                    || chains
                        .get(&j)
                        .is_some_and(|(e, p)| has(ops[*e].result, PLACE_OUT) && overlaps(p, path)))
        })
    }

    /// True if, after position `end` in `ops`, the next op touching slot `s`
    /// is a write that replaces exactly `path` (the item read), with nothing
    /// between reading the slot but that write's own base, and no region
    /// between. Values read from the slot before are safe: a write to a
    /// list one of them shares copies it first.
    fn refilled_next(&self, ops: &'f [Op], end: usize, s: SlotId, path: &Path) -> bool {
        for op in ops.iter().skip(end + 1) {
            match &op.kind {
                OpKind::LocalSet(s2, v) if *s2 == s => {
                    let mut written = Vec::new();
                    self.replaced(*v, &[], s, &mut written);
                    return written.iter().any(|w| w == path);
                }
                OpKind::LocalGet(s2) if *s2 == s => {
                    let mut seen = Vec::new();
                    self.observed(op.result, &[], s, &mut HashMap::new(), &mut seen);
                    let needed = |q: &Path| {
                        !matches!(q.last(), Some(Step::Shell | Step::Except(_)))
                            || overlaps(q, path)
                    };
                    if seen.iter().any(needed) {
                        return false;
                    }
                }
                kind if !kind.regions().is_empty() => return false,
                _ => {}
            }
        }
        false
    }

    /// The slot reads in `ops` that are `local.get` followed by `field`s and
    /// at most one final `index`, each read only by the next: start → (last
    /// position, path), and every link's position. Between two links may
    /// come ops that neither write the slot nor hold regions, such as an
    /// index's own computation (`const 0` before `index %6[%7]`).
    fn chains(
        &self,
        ops: &'f [Op],
    ) -> (
        HashMap<usize, (usize, Path)>,
        std::collections::HashSet<usize>,
    ) {
        let mut found = HashMap::new();
        let mut linked = std::collections::HashSet::new();
        for (k, op) in ops.iter().enumerate() {
            let OpKind::LocalGet(slot) = op.kind else {
                continue;
            };
            let mut cur = op.result;
            let mut path = Vec::new();
            let mut links = Vec::new();
            let mut j = k + 1;
            'chain: loop {
                // The next link: the only reader of `cur`, later here, past
                // ops that leave the slot alone.
                let next = loop {
                    let Some(next) = ops.get(j) else {
                        break 'chain;
                    };
                    if next.kind.operands().contains(&cur) {
                        break next;
                    }
                    let writes = matches!(next.kind, OpKind::LocalSet(s2, _) if s2 == slot);
                    if writes || !next.kind.regions().is_empty() {
                        break 'chain;
                    }
                    j += 1;
                };
                let Some(step) = self.step(next, cur) else {
                    break;
                };
                let only = matches!(self.users(cur), [u] if std::ptr::eq(*u, next));
                if !only {
                    break;
                }
                let ends = matches!(step, Step::Index(_));
                path.push(step);
                links.push(j);
                cur = next.result;
                j += 1;
                // An index ends a chain (decision 190).
                if ends {
                    break;
                }
            }
            if let Some(&end) = links.last() {
                found.insert(k, (end, path));
                linked.extend(links);
            }
        }
        (found, linked)
    }

    /// The paths of slot `s` that the value `v` (the slot's value at `at`)
    /// lets its readers observe. A field read observes its path; replacing a
    /// field and writing the struct back to `s` observes nothing of it; any
    /// other reader observes all of `at`, and so does writing back what was
    /// read as it is ([`Self::put_back`]). Approximate in the safe direction.
    fn observed(
        &self,
        v: ValueId,
        at: &[Step],
        s: SlotId,
        paths: &mut HashMap<ValueId, Path>,
        out: &mut Vec<Path>,
    ) {
        paths.insert(v, at.to_vec());
        for u in self.users(v) {
            if let (Some(step), true) = (self.step(u, v), at.len() < MAX_PATH) {
                // A field, or an index of a list ending the path.
                if !at.iter().any(|x| matches!(x, Step::Index(_))) {
                    // The part has to be there for this op, whatever is read of
                    // it: `s.l[0] = v`, or a read nothing uses.
                    let part = extend(at, step);
                    out.push(extend(&part, Step::Shell));
                    self.observed(u.result, &part, s, paths, out);
                    continue;
                }
            }
            match &u.kind {
                kind @ (OpKind::FieldSet { base, value, .. }
                | OpKind::IndexSet { base, value, .. })
                    if *base == v && *value != v && self.set_step(kind, v).is_some() =>
                {
                    // The other fields or items go on in the new value;
                    // this one comes from `value`.
                    let step = self.set_step(kind, v).unwrap_or(Step::Field(usize::MAX));
                    let mut sub = Vec::new();
                    self.observed(u.result, at, s, paths, &mut sub);
                    let field = extend(at, step.clone());
                    out.extend(sub.into_iter().filter(|q| !q.starts_with(&field)));
                    // The old item too: it converts with the others first.
                    if self.strict && self.converts_items(v) {
                        out.push(extend(at, Step::Except(Vec::new())));
                    }
                    if self.strict && matches!(kind, OpKind::FieldSet { .. }) {
                        out.extend(
                            self.looked_at(v)
                                .into_iter()
                                .map(|j| extend(at, Step::Field(j)))
                                .filter(|q| *q != field),
                        );
                    }
                }
                kind @ (OpKind::FieldSet { base, value, .. }
                | OpKind::IndexSet { base, value, .. })
                    if *value == v && *base != v && self.set_step(kind, *base).is_some() =>
                {
                    // The value written is checked with the other fields or items.
                    let checked = match kind {
                        OpKind::FieldSet { .. } => !self.looked_at(*base).is_empty(),
                        _ => self.converts_items(*base),
                    };
                    if self.strict && checked {
                        out.push(at.to_vec());
                    }
                    match paths.get(base) {
                        Some(bp)
                            if extend(
                                bp,
                                self.set_step(kind, *base)
                                    .unwrap_or(Step::Field(usize::MAX)),
                            ) == at =>
                        {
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
                    }
                }
                OpKind::LocalSet(s2, x)
                    if *s2 == s && *x == v && at.is_empty() && !self.put_back(v) => {}
                _ => out.push(at.to_vec()),
            }
        }
    }

    /// True if writing `v` to the slot it was read from puts an older value back:
    /// `v` is the `local.get` itself, as in `let k = p; p.a = x; p = k`, and the slot
    /// may have been written in between. The variable then has every part that `k`
    /// has, so none may move out before the copy is made (F19).
    ///
    /// With a part replaced, `v` is a `field_set` or an `index_set`, and the slot still
    /// holds what that op's base read: lowering an assignment computes the value first,
    /// then the indices, and reads the variable last.
    fn put_back(&self, v: ValueId) -> bool {
        #[cfg(test)]
        if FORGET_PUT_BACK.get() {
            return false;
        }
        matches!(self.def(v).map(|op| &op.kind), Some(OpKind::LocalGet(_)))
    }

    /// The paths of slot `s` that writing `v` to it replaces: none where `v`
    /// is the slot's old value at `at`, the replaced fields where it is that
    /// value with fields replaced, all of `at` otherwise.
    fn replaced(&self, v: ValueId, at: &[Step], s: SlotId, out: &mut Vec<Path>) {
        if self.is_old(v, at, s) {
            return;
        }
        let op = self.def(v);
        match op.map(|op| &op.kind) {
            Some(
                kind
                @ (OpKind::FieldSet { base, value, .. } | OpKind::IndexSet { base, value, .. }),
            ) => match self.set_step(kind, *base) {
                Some(step) => {
                    self.replaced(*base, at, s, out);
                    self.replaced(*value, &extend(at, step), s, out);
                }
                None => out.push(at.to_vec()),
            },
            _ => out.push(at.to_vec()),
        }
    }

    /// The step a `field_set` or `index_set` of `base` replaces: a field,
    /// or one index of a list (decision 190).
    fn set_step(&self, kind: &OpKind, base: ValueId) -> Option<Step> {
        match kind {
            OpKind::FieldSet {
                base: b,
                index: Some(i),
                ..
            } if *b == base => Some(Step::Field(*i as usize)),
            OpKind::IndexSet {
                base: b, indices, ..
            } if *b == base && self.is_list(base) => match indices.as_slice() {
                [k] => Some(Step::Index(self.key(*k))),
                _ => None,
            },
            _ => None,
        }
    }

    /// True if `v` is slot `s`'s value at path `at`, read and unchanged.
    fn is_old(&self, v: ValueId, at: &[Step], s: SlotId) -> bool {
        let Some(op) = self.def(v) else {
            return false;
        };
        match &op.kind {
            OpKind::LocalGet(s2) => *s2 == s && at.is_empty(),
            OpKind::Field { base, .. } | OpKind::Index { base, .. } => match at.split_last() {
                Some((last, rest)) => {
                    self.step(op, *base).as_ref() == Some(last) && self.is_old(*base, rest, s)
                }
                None => false,
            },
            OpKind::Call { func, args } if args.len() == 3 && self.is_get_or(*func) => {
                match at.split_last() {
                    Some((last, rest)) => {
                        self.step(op, args[0]).as_ref() == Some(last)
                            && self.is_old(args[0], rest, s)
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }
}

fn mark_live(live: &mut Live, root: Root, path: Path) {
    add_path(live.entry(root).or_default(), path);
}

/// Adds `path` to `paths`. Two paths through any item but some join into one,
/// which leaves out what both do, so a function with many branches keeps few.
fn add_path(paths: &mut Vec<Path>, path: Path) {
    let same = |a: &Step, b: &Step| a == b || matches!((a, b), (Step::Except(_), Step::Except(_)));
    let known = paths
        .iter_mut()
        .find(|p| p.len() == path.len() && p.iter().zip(&path).all(|(a, b)| same(a, b)));
    let Some(known) = known else {
        paths.push(path);
        return;
    };
    for (a, b) in known.iter_mut().zip(&path) {
        if let (Step::Except(a), Step::Except(b)) = (a, b) {
            a.retain(|k| b.contains(k));
        }
    }
}

/// True if a value of static type `ty` may hold an untyped number.
fn may_be_untyped(ty: &Ty) -> bool {
    match ty {
        Ty::Unknown | Ty::Error | Ty::Never | Ty::Param(_) | Ty::Hole(_) => true,
        Ty::Tensor(t) => !matches!(t.dtype, Dt::Known(_)),
        Ty::Struct { args, .. } | Ty::Enum { args, .. } | Ty::List { args } | Ty::Map { args } => {
            args.iter().any(may_be_untyped)
        }
        Ty::Str | Ty::Unit | Ty::Range | Ty::Layer { .. } => false,
    }
}

/// Removes the places of `root` under `at` (all of them for the empty path):
/// only those it names exactly, since a write replaces only its own path.
fn kill(live: &mut Live, root: Root, at: &[Step]) {
    if let Some(paths) = live.get_mut(&root) {
        paths.retain(|p| !p.starts_with(at));
        if paths.is_empty() {
            live.remove(&root);
        }
    }
}

/// True if a live place of `root` overlaps `path`: one holds the other.
fn overlaps_live(live: &Live, root: Root, path: &[Step]) -> bool {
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

fn extend(at: &[Step], step: Step) -> Path {
    let mut p = at.to_vec();
    p.push(step);
    p
}

/// The longest path the analysis follows; deeper reads observe the whole.
const MAX_PATH: usize = 64;

/// True if one path may hold the other: reading either may read part of
/// both. Index steps may alias unless both are different constants.
fn overlaps(a: &[Step], b: &[Step]) -> bool {
    let may_prefix = |short: &[Step], long: &[Step]| {
        short.len() <= long.len() && short.iter().zip(long).all(|(x, y)| x.may_alias(y))
    };
    may_prefix(a, b) || may_prefix(b, a)
}

/// Every slot `r` writes, at any depth.
fn slots_written(r: &Region, out: &mut Vec<u32>) {
    for op in &r.ops {
        if let OpKind::LocalSet(s, _) = &op.kind {
            if !out.contains(&s.0) {
                out.push(s.0);
            }
        }
        for inner in op.kind.regions() {
            slots_written(inner, out);
        }
    }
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

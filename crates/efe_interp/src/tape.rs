//! The tape that `grad` walks backward (decisions 56 and 66).
//!
//! - **Scope.** A tape belongs to one call of a function whose IR is marked
//!   `tape` (it contains a `grad`), entered while no tape records. When the
//!   call starts, every float tensor reachable from its parameters becomes a
//!   leaf ([`Tape::leaf`]); a buffer's leaf is marked as one. While the call
//!   runs, callees included, each float op with an input on the tape records
//!   a node ([`Tape::push`]). When the call returns, the tape is dropped and
//!   the result's tensors are detached.
//! - **Marks.** A tracked tensor carries a [`Mark`]: the tape's generation
//!   and its node. A mark of another generation is stale and ignored, so a
//!   tensor from an earlier tape is never mistaken for a node of this one.
//! - **The table.** [`rule`] decides, with no catch-all, what each op
//!   records: a backward rule, or nothing (a zero gradient, or a result
//!   that isn't a float). [`builtin_class`] is the same decision for the
//!   built-ins, which the gradient checks use to prove they cover every
//!   differentiable one.
//! - **Saved tensors** share their storage (`Rc`) with the values they came
//!   from, so the tape counts as an owner for in-place writes (C10): writing
//!   into a tensor the tape saved copies it first. Their total size is
//!   capped ([`Tape::push`]).
//! - **Backward.** [`Tape::backward`] walks the nodes from the loss down,
//!   only through those that lead to a target, accumulating each node's
//!   adjoint in `f64` (record section 4). Each gradient is rounded to its
//!   tensor's type once, by the caller.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use efe_check::math;
use efe_ir::{BinOp, Builtin, BuiltinOpt, UnOp};
use efe_parser::{Dtype, ElemType};

use crate::builtins;
use crate::error::Fail;
use crate::index;
use crate::ops;
use crate::value::{Agg, Data, Tensor, Value, with_tensor_elements};

/// A tracked tensor's place: the tape's generation and the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// The generation of the tape.
    pub tape: u32,
    /// The node on it.
    pub node: u32,
}

/// What an op is, for recording.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Op<'a> {
    Unary(UnOp),
    Binary(BinOp),
    /// An explicit conversion.
    Convert,
    /// An array literal of tensors.
    Stack,
    /// `x[…]`, with the index values.
    Index(&'a [Value]),
    /// `x[…] = v`, with the index values.
    IndexSet(&'a [Value]),
    /// A built-in, with its arguments and options.
    Builtin(Builtin, &'a [Value], &'a [(BuiltinOpt, Value)]),
}

/// How a built-in relates to gradients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// It has a backward rule.
    Differentiable,
    /// Its float result doesn't depend smoothly on its input: the gradient
    /// through it is zero, so its result isn't tracked.
    Zero,
    /// Its result isn't a float (`argmax`, `finite`, `len`, `sample`, the
    /// text built-ins), or isn't a value at all (`print_text`).
    NotFloat,
    /// It takes no tensor to differentiate (`zeros`, `normal`, `randint`,
    /// `load_idx`, `load_bytes`, `parse_*`).
    NoInput,
    /// It can't take a value on the tape: a runtime error (decision 288).
    /// `f32_from_bits(to_bits(x))` is `x` again, so a silent zero gradient
    /// would be wrong with no sign of it.
    Refused,
}

/// The class of each built-in. No catch-all: a new built-in must be
/// classified here, and a differentiable one must get a rule and a gradient
/// check (`tests/gradcheck.rs` fails otherwise).
#[must_use]
pub(crate) const fn builtin_class(b: Builtin) -> Class {
    match b {
        Builtin::Abs
        | Builtin::Exp
        | Builtin::Log
        | Builtin::Sqrt
        | Builtin::Sin
        | Builtin::Cos
        | Builtin::Tanh
        | Builtin::Relu
        | Builtin::Gelu
        | Builtin::Sigmoid
        | Builtin::Softmax
        | Builtin::Sum
        | Builtin::Mean
        | Builtin::Max
        | Builtin::Min
        | Builtin::Norm
        | Builtin::CrossEntropy
        | Builtin::Embed
        | Builtin::Unembed
        | Builtin::Transpose
        | Builtin::Reshape
        | Builtin::Expand
        | Builtin::Maximum
        | Builtin::Minimum => Class::Differentiable,
        Builtin::Round
        | Builtin::Floor
        | Builtin::Ceil
        | Builtin::ZerosLike
        | Builtin::OnesLike => Class::Zero,
        Builtin::Argmax
        | Builtin::Finite
        | Builtin::Len
        | Builtin::Sample
        | Builtin::PrintText
        | Builtin::Bytes
        | Builtin::FromUtf8
        | Builtin::FromUtf8Lossy
        | Builtin::Push
        | Builtin::Pop
        | Builtin::Insert
        | Builtin::Remove
        | Builtin::Last
        | Builtin::Concat
        | Builtin::Chars
        | Builtin::Get
        | Builtin::Has
        | Builtin::Keys
        | Builtin::Values
        | Builtin::Format => Class::NotFloat,
        Builtin::Zeros
        | Builtin::Ones
        | Builtin::Normal
        | Builtin::Uniform
        | Builtin::Parameters
        | Builtin::LoadIdx
        | Builtin::LoadBytes
        | Builtin::ReadText
        | Builtin::ReadBytes
        | Builtin::WriteText
        | Builtin::WriteBytes
        | Builtin::Randint
        // A float read from text depends on no tensor.
        | Builtin::Parse
        // Its input is an integer.
        | Builtin::FromBits => Class::NoInput,
        Builtin::WrappingAdd | Builtin::WrappingSub | Builtin::WrappingMul => Class::NotFloat,
        Builtin::ToBits => Class::Refused,
    }
}

/// A node's backward rule, with what it saved. Parents are in the node;
/// "a" and "b" are the first and second.
#[derive(Debug)]
pub(crate) enum Rule {
    /// A parameter's tensor; `buffer` for a layer's buffer.
    Leaf {
        buffer: bool,
    },
    Add,
    Sub,
    Neg,
    Mul(Tensor, Tensor),
    Div(Tensor, Tensor),
    /// `a ** b`, and its result.
    Pow(Tensor, Tensor, Tensor),
    /// `a % b` (truncating).
    Rem(Tensor, Tensor),
    MatMul(Tensor, Tensor),
    /// An elementwise built-in with what its derivative reads: the input
    /// for `log`, `sin`, `cos`, `relu`, `gelu`, `abs`; the result for
    /// `exp`, `sqrt`, `tanh`, `sigmoid`.
    Map(Builtin, Tensor),
    /// `softmax` over `axis`, with its result.
    Softmax(Tensor, usize),
    /// `sum`, `mean`, `max`, `min` or `norm`, over `axis` or everything,
    /// with the input and the result.
    Reduce(Builtin, Tensor, Tensor, Option<usize>),
    /// The same elements in another shape (`reshape`), or another type (an
    /// explicit conversion between floats).
    Same,
    /// `out[k] = x[idx[k]]` (`transpose`, `expand`).
    Gather(Vec<usize>),
    /// `out` is the blocks of `x` at `starts`, each `block` long (`x[…]`).
    Index {
        starts: Vec<usize>,
        block: usize,
    },
    /// `x` with the blocks at `starts` replaced by `v`, repeated: parents
    /// `x` and `v`.
    IndexSet {
        starts: Vec<usize>,
        block: usize,
        value_len: usize,
    },
    /// An array literal: each parent is `item_len` elements of the result.
    Stack {
        item_len: usize,
    },
    /// `embed(table, tokens)`: row `starts[p] / d` of the table for each
    /// position.
    Embed {
        starts: Vec<usize>,
        d: usize,
    },
    /// `unembed(h, table)` = `h @ transpose(table)`.
    Unembed(Tensor, Tensor),
    /// `cross_entropy(logits, targets)`.
    CrossEntropy(Tensor, Tensor),
    /// `maximum` (`true`) or `minimum` (`false`) of `a` and `b`.
    Extremum(bool, Tensor, Tensor),
}

impl Rule {
    /// The tensors it saved.
    fn saved(&self) -> Vec<&Tensor> {
        match self {
            Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Rem(a, b)
            | Self::MatMul(a, b)
            | Self::Unembed(a, b)
            | Self::CrossEntropy(a, b)
            | Self::Extremum(_, a, b) => vec![a, b],
            Self::Pow(a, b, c) => vec![a, b, c],
            Self::Map(_, x) | Self::Softmax(x, _) => vec![x],
            Self::Reduce(_, x, y, _) => vec![x, y],
            Self::Leaf { .. }
            | Self::Add
            | Self::Sub
            | Self::Neg
            | Self::Same
            | Self::Gather(_)
            | Self::Index { .. }
            | Self::IndexSet { .. }
            | Self::Stack { .. }
            | Self::Embed { .. } => Vec::new(),
        }
    }

    /// The bytes of its own index lists.
    fn own_bytes(&self) -> usize {
        let words = match self {
            Self::Gather(v) => v.len(),
            Self::Index { starts, .. }
            | Self::IndexSet { starts, .. }
            | Self::Embed { starts, .. } => starts.len(),
            _ => 0,
        };
        words * std::mem::size_of::<usize>()
    }
}

struct Node {
    rule: Rule,
    parents: Vec<Option<u32>>,
    shape: Vec<usize>,
    len: usize,
}

/// The tape of one call.
pub(crate) struct Tape {
    generation: u32,
    nodes: Vec<Node>,
    /// The storage already counted, by address (held alive by the tape).
    counted: HashSet<usize>,
    bytes: usize,
    budget: usize,
    /// The function whose call owns the tape, for messages.
    pub(crate) owner: String,
    /// The owner's call depth: a `grad` at another depth is nested.
    pub(crate) depth: usize,
}

impl Tape {
    pub(crate) fn new(generation: u32, budget: usize, owner: String, depth: usize) -> Self {
        Self {
            generation,
            nodes: Vec::new(),
            counted: HashSet::new(),
            bytes: 0,
            budget,
            owner,
            depth,
        }
    }

    /// The node of `t` on this tape, if it is tracked here.
    pub(crate) fn node_of(&self, t: &Tensor) -> Option<u32> {
        t.mark()
            .filter(|m| m.tape == self.generation)
            .map(|m| m.node)
    }

    /// Whether node `n` is a buffer's leaf.
    pub(crate) fn is_buffer(&self, n: u32) -> bool {
        matches!(
            self.nodes.get(n as usize).map(|n| &n.rule),
            Some(Rule::Leaf { buffer: true })
        )
    }

    /// Makes `t` a leaf (a float tensor of a parameter).
    pub(crate) fn leaf(&mut self, t: &mut Tensor, buffer: bool) {
        self.bytes = self.bytes.saturating_add(node_bytes(t.rank(), 0));
        let id = self.node_id();
        self.nodes.push(Node {
            rule: Rule::Leaf { buffer },
            parents: Vec::new(),
            shape: t.shape().to_vec(),
            len: t.len(),
        });
        t.set_mark(Some(Mark {
            tape: self.generation,
            node: id,
        }));
    }

    fn node_id(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    /// Records `rule` as the node of `out`, whose inputs are `parents`.
    /// Fails when the saved tensors would pass the budget.
    pub(crate) fn push(
        &mut self,
        rule: Rule,
        parents: Vec<Option<u32>>,
        out: &mut Tensor,
    ) -> Result<(), Fail> {
        // Every node costs its own bookkeeping, so a long chain of ops that
        // save nothing (`y = y + x` in a loop) is capped too.
        let mut bytes = rule.own_bytes() + node_bytes(out.rank(), parents.len());
        for t in rule.saved() {
            if let Some(data) = t.shared_data() {
                if self.counted.insert(Rc::as_ptr(data) as usize) {
                    bytes += data.byte_len();
                }
            }
        }
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > self.budget {
            return Err(Fail::new(format!(
                "the tape of `grad` in `{}` holds more than {}: its nodes and the tensors they save",
                self.owner,
                bytes_text(self.budget)
            ))
            .hint(format!(
                "a tape lasts for one call of `{}`: take each step's gradient in a call of \
                 its own, as `train_step` does, so each tape is dropped when the call returns",
                self.owner
            )));
        }
        let id = self.node_id();
        self.nodes.push(Node {
            rule,
            parents,
            shape: out.shape().to_vec(),
            len: out.len(),
        });
        out.set_mark(Some(Mark {
            tape: self.generation,
            node: id,
        }));
        Ok(())
    }

    /// The adjoint of every node in `targets`, given that `loss` (a scalar)
    /// has adjoint 1: `d loss / d target`. A target the loss doesn't depend
    /// on is absent.
    pub(crate) fn backward(
        &self,
        loss: u32,
        targets: &HashSet<u32>,
    ) -> Result<HashMap<u32, Vec<f64>>, Fail> {
        let top = loss as usize;
        // Which nodes lead to a target: only their adjoints are needed.
        let mut needed = vec![false; top + 1];
        for (i, n) in self.nodes.iter().enumerate().take(top + 1) {
            needed[i] = targets.contains(&(i as u32))
                || n.parents.iter().flatten().any(|p| needed[*p as usize]);
        }
        let mut found = HashMap::new();
        if !needed[top] {
            return Ok(found);
        }
        let mut adj: Vec<Option<Vec<f64>>> = (0..=top).map(|_| None).collect();
        adj[top] = Some(vec![1.0; self.nodes[top].len]);
        for i in (0..=top).rev() {
            if !needed[i] {
                continue;
            }
            let Some(g) = adj[i].take() else {
                continue;
            };
            let node = &self.nodes[i];
            self.propagate(node, &g, &mut adj, &needed)?;
            if targets.contains(&(i as u32)) {
                found.insert(i as u32, g);
            }
        }
        Ok(found)
    }

    /// Adds node's contribution to each needed parent's adjoint.
    #[allow(clippy::too_many_lines)]
    fn propagate(
        &self,
        node: &Node,
        g: &[f64],
        adj: &mut [Option<Vec<f64>>],
        needed: &[bool],
    ) -> Result<(), Fail> {
        let parent = |k: usize| -> Option<usize> {
            node.parents
                .get(k)
                .copied()
                .flatten()
                .map(|p| p as usize)
                .filter(|p| needed[*p])
        };
        let len_of = |p: usize| self.nodes[p].len;
        let n = node.len;
        match &node.rule {
            Rule::Leaf { .. } => {}
            Rule::Add | Rule::Sub => {
                if let Some(p) = parent(0) {
                    let (pl, d) = (len_of(p), acc(adj, p, len_of(p)));
                    for (i, gi) in g.iter().enumerate() {
                        d[i % pl] += gi;
                    }
                }
                if let Some(p) = parent(1) {
                    let sign = if matches!(node.rule, Rule::Sub) {
                        -1.0
                    } else {
                        1.0
                    };
                    let (pl, d) = (len_of(p), acc(adj, p, len_of(p)));
                    for (i, gi) in g.iter().enumerate() {
                        d[i % pl] += sign * gi;
                    }
                }
            }
            Rule::Neg => {
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, n);
                    for (di, gi) in d.iter_mut().zip(g) {
                        *di -= gi;
                    }
                }
            }
            Rule::Mul(a, b) | Rule::Div(a, b) | Rule::Rem(a, b) => {
                let (x, y) = (a.values_f64(), b.values_f64());
                let (la, lb) = (x.len().max(1), y.len().max(1));
                let rule = &node.rule;
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        let yb = y[i % lb];
                        d[i % la] += match rule {
                            Rule::Mul(..) => gi * yb,
                            Rule::Div(..) => gi / yb,
                            _ => *gi,
                        };
                    }
                }
                if let Some(p) = parent(1) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        let (xa, yb) = (x[i % la], y[i % lb]);
                        d[i % lb] += match rule {
                            Rule::Mul(..) => gi * xa,
                            Rule::Div(..) => -gi * xa / (yb * yb),
                            // fmod: a - trunc(a / b) * b.
                            _ => -gi * (xa / yb).trunc(),
                        };
                    }
                }
            }
            Rule::Pow(a, b, out) => {
                let (x, y, z) = (a.values_f64(), b.values_f64(), out.values_f64());
                let (la, lb) = (x.len().max(1), y.len().max(1));
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        let (xa, yb) = (x[i % la], y[i % lb]);
                        d[i % la] += gi * yb * math::pow64(xa, yb - 1.0);
                    }
                }
                // Only when the exponent is on the tape: `ln a` is NaN for
                // a negative base, which a constant exponent never reads.
                if let Some(p) = parent(1) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        let (xa, yb) = (x[i % la], y[i % lb]);
                        // 0 ** b is 0 for b > 0 whatever b is: no slope.
                        let slope = if xa == 0.0 && yb >= 0.0 {
                            0.0
                        } else {
                            z[i] * math::log64(xa)
                        };
                        d[i % lb] += gi * slope;
                    }
                }
            }
            Rule::MatMul(a, b) => matmul_back(a, b, g, parent(0), parent(1), adj, &self.nodes),
            Rule::Map(f, saved) => {
                if let Some(p) = parent(0) {
                    let s = saved.values_f64();
                    let d = acc(adj, p, n);
                    for i in 0..n {
                        d[i] += g[i] * map_slope(*f, s[i]);
                    }
                }
            }
            Rule::Softmax(y, axis) => {
                if let Some(p) = parent(0) {
                    let y = y.values_f64();
                    let (outer, k, inner) = split3(&node.shape, Some(*axis));
                    let d = acc(adj, p, n);
                    for o in 0..outer {
                        for i in 0..inner {
                            let at = |j: usize| o * k * inner + j * inner + i;
                            let dot: f64 = (0..k).map(|j| g[at(j)] * y[at(j)]).sum();
                            for j in 0..k {
                                d[at(j)] += y[at(j)] * (g[at(j)] - dot);
                            }
                        }
                    }
                }
            }
            Rule::Reduce(f, x, out, axis) => {
                if let Some(p) = parent(0) {
                    let shape = &self.nodes[p].shape;
                    let xs = x.values_f64();
                    let ys = out.values_f64();
                    let (outer, k, inner) = split3(shape, *axis);
                    let d = acc(adj, p, len_of(p));
                    for o in 0..outer {
                        for i in 0..inner {
                            let at = |j: usize| o * k * inner + j * inner + i;
                            let r = o * inner + i;
                            let (gr, yr) = (g[r], ys[r]);
                            match f {
                                Builtin::Sum => (0..k).for_each(|j| d[at(j)] += gr),
                                Builtin::Mean => (0..k).for_each(|j| d[at(j)] += gr / k as f64),
                                Builtin::Norm => {
                                    if yr != 0.0 {
                                        (0..k).for_each(|j| d[at(j)] += gr * xs[at(j)] / yr);
                                    }
                                }
                                // C18: the first of ties (or of NaNs) takes it.
                                _ => {
                                    let first = (0..k).find(|&j| {
                                        let v = xs[at(j)];
                                        v == yr || (yr.is_nan() && v.is_nan())
                                    });
                                    if let Some(j) = first {
                                        d[at(j)] += gr;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Rule::Same => {
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, n);
                    for (di, gi) in d.iter_mut().zip(g) {
                        *di += gi;
                    }
                }
            }
            Rule::Gather(idx) => {
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for (k, gi) in g.iter().enumerate() {
                        d[idx[k]] += gi;
                    }
                }
            }
            Rule::Index { starts, block } => {
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for (j, &st) in starts.iter().enumerate() {
                        for t in 0..*block {
                            d[st + t] += g[j * block + t];
                        }
                    }
                }
            }
            Rule::IndexSet {
                starts,
                block,
                value_len,
            } => {
                if let Some(p) = parent(0) {
                    // Where the value was written, the base no longer
                    // reaches the result.
                    let d = acc(adj, p, n);
                    let mut keep = g.to_vec();
                    for &st in starts {
                        keep[st..st + block].fill(0.0);
                    }
                    for (di, ki) in d.iter_mut().zip(keep) {
                        *di += ki;
                    }
                }
                if let Some(p) = parent(1) {
                    let d = acc(adj, p, len_of(p));
                    let mut q = 0usize;
                    for &st in starts {
                        for t in 0..*block {
                            d[q % value_len] += g[st + t];
                            q += 1;
                        }
                    }
                }
            }
            Rule::Stack { item_len } => {
                for k in 0..node.parents.len() {
                    if let Some(p) = parent(k) {
                        let d = acc(adj, p, *item_len);
                        for t in 0..*item_len {
                            d[t] += g[k * item_len + t];
                        }
                    }
                }
            }
            Rule::Embed { starts, d: width } => {
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    // Repeated tokens add up.
                    for (q, &st) in starts.iter().enumerate() {
                        for t in 0..*width {
                            d[st + t] += g[q * width + t];
                        }
                    }
                }
            }
            Rule::Unembed(h, table) => {
                let (hs, ts) = (h.values_f64(), table.values_f64());
                let width = *table.shape().last().unwrap_or(&1);
                let vocab = table.shape().first().copied().unwrap_or(0);
                let positions = hs.len().checked_div(width).unwrap_or(0);
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for q in 0..positions {
                        for v in 0..vocab {
                            let gv = g[q * vocab + v];
                            for t in 0..width {
                                d[q * width + t] += gv * ts[v * width + t];
                            }
                        }
                    }
                }
                if let Some(p) = parent(1) {
                    let d = acc(adj, p, len_of(p));
                    for q in 0..positions {
                        for v in 0..vocab {
                            let gv = g[q * vocab + v];
                            for t in 0..width {
                                d[v * width + t] += gv * hs[q * width + t];
                            }
                        }
                    }
                }
            }
            Rule::CrossEntropy(logits, targets) => {
                if let Some(p) = parent(0) {
                    let c = *logits.shape().last().unwrap_or(&1);
                    let t: Vec<usize> = with_tensor_elements!(read = targets.i128_at; {
                        (0..targets.len())
                            .map(|q| usize::try_from(read(q)).unwrap_or(0))
                            .collect()
                    });
                    let grad = builtins::cross_entropy_grad(&logits.values_f64(), &t, c, g[0]);
                    let d = acc(adj, p, len_of(p));
                    for (di, gi) in d.iter_mut().zip(grad) {
                        *di += gi;
                    }
                }
            }
            Rule::Extremum(max, a, b) => {
                let (dt, weak) = ops::common_dtype("maximum", a, b)?;
                let (a, b) = (ops::settle(a, dt, weak)?, ops::settle(b, dt, weak)?);
                let (x, y) = (a.values_f64(), b.values_f64());
                let (la, lb) = (x.len().max(1), y.len().max(1));
                // As they were compared (decision 304).
                let of = builtins::compared_as(dt);
                // C18: the larger (smaller) side takes it; ties split it.
                let share = |i: usize| -> (f64, f64) {
                    let (xa, yb) = (of(x[i % la]), of(y[i % lb]));
                    if xa.is_nan() {
                        (1.0, 0.0)
                    } else if yb.is_nan() {
                        (0.0, 1.0)
                    } else if xa == yb {
                        (0.5, 0.5)
                    } else if (xa > yb) == *max {
                        (1.0, 0.0)
                    } else {
                        (0.0, 1.0)
                    }
                };
                if let Some(p) = parent(0) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        d[i % la] += gi * share(i).0;
                    }
                }
                if let Some(p) = parent(1) {
                    let d = acc(adj, p, len_of(p));
                    for (i, gi) in g.iter().enumerate() {
                        d[i % lb] += gi * share(i).1;
                    }
                }
            }
        }
        Ok(())
    }
}

/// What one node costs the tape: the node, its shape and its parents.
fn node_bytes(rank: usize, parents: usize) -> usize {
    std::mem::size_of::<Node>() + (rank + parents) * std::mem::size_of::<usize>()
}

/// The adjoint of node `p`, created as zeros of `len` elements.
fn acc(adj: &mut [Option<Vec<f64>>], p: usize, len: usize) -> &mut Vec<f64> {
    adj[p].get_or_insert_with(|| vec![0.0; len])
}

/// The derivative of an elementwise built-in at the value it saved (the
/// input, or the result: see [`Rule::Map`]).
fn map_slope(f: Builtin, s: f64) -> f64 {
    match f {
        Builtin::Exp => s,
        Builtin::Log => 1.0 / s,
        Builtin::Sqrt => 0.5 / s,
        Builtin::Sin => math::cos64(s),
        Builtin::Cos => -math::sin64(s),
        Builtin::Tanh => 1.0 - s * s,
        Builtin::Sigmoid => s * (1.0 - s),
        // C18: 0 at 0.
        Builtin::Relu if s > 0.0 => 1.0,
        Builtin::Relu => 0.0,
        Builtin::Abs => {
            if s > 0.0 {
                1.0
            } else if s < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        Builtin::Gelu => gelu_slope(s),
        _ => 0.0,
    }
}

/// The derivative of the tanh approximation of GELU (C17):
/// `0.5 (1 + t) + 0.5 x (1 - t²) √(2/π) (1 + 3 · 0.044715 x²)` with
/// `t = tanh(√(2/π) (x + 0.044715 x³))`.
pub(crate) fn gelu_slope(x: f64) -> f64 {
    let c = (2.0 / std::f64::consts::PI).sqrt();
    let t = math::tanh64(c * (x + 0.044_715 * x * x * x));
    0.5 * (1.0 + t) + 0.5 * x * (1.0 - t * t) * c * (1.0 + 3.0 * 0.044_715 * x * x)
}

/// `(outer, size, inner)` of `shape` around `axis`; everything when `None`.
fn split3(shape: &[usize], axis: Option<usize>) -> (usize, usize, usize) {
    match axis {
        None => (1, shape.iter().product(), 1),
        Some(a) => (
            shape[..a].iter().product(),
            shape[a],
            shape[a + 1..].iter().product(),
        ),
    }
}

/// The backward pass of `a @ b` (NumPy's rules, as `ops::matmul`): for each
/// batch, `da += g @ bᵀ` and `db += aᵀ @ g`, summed into the operands'
/// own batches where they were broadcast.
#[allow(clippy::too_many_arguments)]
fn matmul_back(
    a: &Tensor,
    b: &Tensor,
    g: &[f64],
    pa: Option<usize>,
    pb: Option<usize>,
    adj: &mut [Option<Vec<f64>>],
    nodes: &[Node],
) {
    let (x, y) = (a.values_f64(), b.values_f64());
    let a_vec = a.rank() == 1;
    let b_vec = b.rank() == 1;
    let (n, k) = if a_vec {
        (1, a.shape()[0])
    } else {
        (a.shape()[a.rank() - 2], a.shape()[a.rank() - 1])
    };
    let m = if b_vec { 1 } else { b.shape()[b.rank() - 1] };
    let a_count: usize = if a_vec {
        1
    } else {
        a.shape()[..a.rank() - 2].iter().product::<usize>().max(1)
    };
    let b_count: usize = if b_vec {
        1
    } else {
        b.shape()[..b.rank() - 2].iter().product::<usize>().max(1)
    };
    let (sa, sb, so) = (n * k, k * m, n * m);
    let count = g.len().checked_div(so).unwrap_or(0);
    if let Some(p) = pa {
        let d = acc(adj, p, nodes[p].len);
        for bi in 0..count {
            let (gb, yb) = (&g[bi * so..], &y[(bi % b_count) * sb..]);
            let da = &mut d[(bi % a_count) * sa..];
            for i in 0..n {
                for p in 0..k {
                    let row_g = &gb[i * m..(i + 1) * m];
                    let row_b = &yb[p * m..(p + 1) * m];
                    da[i * k + p] += row_g.iter().zip(row_b).map(|(u, v)| u * v).sum::<f64>();
                }
            }
        }
    }
    if let Some(p) = pb {
        let d = acc(adj, p, nodes[p].len);
        for bi in 0..count {
            let (gb, xa) = (&g[bi * so..], &x[(bi % a_count) * sa..]);
            let db = &mut d[(bi % b_count) * sb..];
            for i in 0..n {
                let row_g = &gb[i * m..(i + 1) * m];
                for p in 0..k {
                    let av = xa[i * k + p];
                    if av == 0.0 {
                        continue;
                    }
                    for (dv, gv) in db[p * m..(p + 1) * m].iter_mut().zip(row_g) {
                        *dv += av * gv;
                    }
                }
            }
        }
    }
}

/// The rule an op records, if any: `None` when its result isn't a float
/// tensor, or its gradient is zero. `inputs` are the op's tensor operands in
/// order; `out` its result. Every op is classified, with no catch-all.
pub(crate) fn rule(op: Op<'_>, inputs: &[&Tensor], out: &Tensor) -> Result<Option<Rule>, Fail> {
    if let Op::Builtin(b, ..) = op {
        if builtin_class(b) == Class::Refused {
            return Err(refused(b));
        }
    }
    if !out.is_float() {
        return Ok(None);
    }
    let x = |i: usize| inputs.get(i).map(|t| (*t).clone()).ok_or_else(missing);
    Ok(match op {
        Op::Unary(UnOp::Neg) => Some(Rule::Neg),
        Op::Unary(UnOp::Not) => None,
        Op::Binary(b) => match b {
            BinOp::Add => Some(Rule::Add),
            BinOp::Sub => Some(Rule::Sub),
            BinOp::Mul => Some(Rule::Mul(x(0)?, x(1)?)),
            BinOp::Div => Some(Rule::Div(x(0)?, x(1)?)),
            BinOp::Rem => Some(Rule::Rem(x(0)?, x(1)?)),
            BinOp::Pow => Some(Rule::Pow(x(0)?, x(1)?, out.clone())),
            BinOp::MatMul => Some(Rule::MatMul(x(0)?, x(1)?)),
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::Le
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Shl
            | BinOp::Shr => None,
        },
        // Only float to float reaches here: an integer result returned above.
        Op::Convert => Some(Rule::Same),
        Op::Stack => Some(Rule::Stack {
            item_len: inputs.first().map_or(0, |t| t.len()),
        }),
        Op::Index(indices) => {
            let (starts, block, _) = index::select(x(0)?.shape(), indices)?;
            Some(Rule::Index { starts, block })
        }
        Op::IndexSet(indices) => {
            let (starts, block, _) = index::select(x(0)?.shape(), indices)?;
            Some(Rule::IndexSet {
                starts,
                block,
                value_len: x(1)?.len().max(1),
            })
        }
        Op::Builtin(b, args, options) => match builtin_class(b) {
            Class::Zero | Class::NotFloat | Class::NoInput | Class::Refused => None,
            Class::Differentiable => Some(builtin_rule(b, args, options, inputs, out)?),
        },
    })
}

/// The error for a built-in of [`Class::Refused`] on a tracked value.
fn refused(b: Builtin) -> Fail {
    let name = b.name();
    Fail::new(format!(
        "`{name}` can't take a value that `grad` follows: no gradient passes through its bits"
    ))
    .hint(format!(
        "a function that calls `grad` follows every float it is given and what it computes from them, so call `{name}` in its caller and pass the bits in, or on the value it returns"
    ))
}

fn missing() -> Fail {
    Fail::new("internal: an op's operand is missing on the tape")
}

fn builtin_rule(
    b: Builtin,
    args: &[Value],
    options: &[(BuiltinOpt, Value)],
    inputs: &[&Tensor],
    out: &Tensor,
) -> Result<Rule, Fail> {
    let x = |i: usize| inputs.get(i).map(|t| (*t).clone()).ok_or_else(missing);
    let x0 = x(0)?;
    let axis = builtins::axis_of(options, x0.rank(), b.name())?;
    Ok(match b {
        Builtin::Exp | Builtin::Sqrt | Builtin::Tanh | Builtin::Sigmoid => {
            Rule::Map(b, out.clone())
        }
        Builtin::Log
        | Builtin::Sin
        | Builtin::Cos
        | Builtin::Relu
        | Builtin::Gelu
        | Builtin::Abs => Rule::Map(b, x0),
        Builtin::Softmax => {
            let a = axis.unwrap_or(x0.rank().saturating_sub(1));
            Rule::Softmax(out.clone(), a)
        }
        Builtin::Sum | Builtin::Mean | Builtin::Max | Builtin::Min | Builtin::Norm => {
            Rule::Reduce(b, x0, out.clone(), axis)
        }
        Builtin::CrossEntropy => Rule::CrossEntropy(x0, x(1)?),
        Builtin::Embed => {
            let tokens = x(1)?;
            let d = x0.shape().get(1).copied().unwrap_or(0);
            let starts = with_tensor_elements!(read = tokens.i128_at; {
                (0..tokens.len())
                    .map(|q| usize::try_from(read(q)).unwrap_or(0) * d)
                    .collect()
            });
            Rule::Embed { starts, d }
        }
        Builtin::Unembed => Rule::Unembed(x0, x(1)?),
        Builtin::Transpose => {
            let axes = builtins::transpose_axes(args, x0.rank())?;
            Rule::Gather(builtins::transpose_indices(x0.shape(), axes)?.0)
        }
        Builtin::Expand => Rule::Gather(builtins::expand_indices(x0.shape(), out.shape())?),
        Builtin::Reshape => Rule::Same,
        Builtin::Maximum => Rule::Extremum(true, x0, x(1)?),
        Builtin::Minimum => Rule::Extremum(false, x0, x(1)?),
        _ => {
            return Err(Fail::new(format!(
                "internal: `{}` is classified differentiable but has no rule",
                b.name()
            )));
        }
    })
}

/// A size in whole MiB or GiB, or KiB.
fn bytes_text(n: usize) -> String {
    const KIB: usize = 1024;
    const MIB: usize = KIB * 1024;
    const GIB: usize = MIB * 1024;
    if n >= GIB && n % GIB == 0 {
        format!("{} GiB", n / GIB)
    } else if n >= MIB && n % MIB == 0 {
        format!("{} MiB", n / MIB)
    } else {
        format!("{} KiB", n / KIB)
    }
}

/// A gradient as a tensor of `dtype` and `shape`: the adjoint rounded once,
/// or zeros when the loss doesn't depend on it.
pub(crate) fn gradient(adjoint: Option<Vec<f64>>, shape: &[usize], dtype: Dtype) -> Tensor {
    let n: usize = shape.iter().product();
    let v = adjoint.unwrap_or_else(|| vec![0.0; n]);
    Tensor::new(shape.to_vec(), Data::from_f64(dtype, v))
}

/// The float element type of `t`, if it has one.
pub(crate) fn float_dtype(t: &Tensor) -> Option<Dtype> {
    match t.dtype() {
        ElemType::Num(d) if crate::value::is_float(d) => Some(d),
        _ => None,
    }
}

/// `v` with every mark removed: a value leaving the call that owned the
/// tape is no longer on it.
pub(crate) fn detach(v: Value) -> Value {
    match v {
        Value::Tensor(mut t) => {
            t.set_mark(None);
            Value::Tensor(t)
        }
        Value::Struct(a) => Value::Struct(detach_fields(a)),
        Value::Layer(a) => Value::Layer(detach_fields(a)),
        other => other,
    }
}

fn detach_fields(mut a: Rc<Agg>) -> Rc<Agg> {
    if a.fields.iter().any(has_mark) {
        let agg = Rc::make_mut(&mut a);
        for field in agg.fields.iter_mut() {
            let v = std::mem::replace(field, Value::Unit);
            *field = detach(v);
        }
    }
    a
}

fn has_mark(v: &Value) -> bool {
    match v {
        Value::Tensor(t) => t.mark().is_some(),
        Value::Struct(a) | Value::Layer(a) => a.fields.iter().any(has_mark),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `docs/ir/efe-ir-1.md`, "Bits and wrapping", names the built-ins whose
    /// float result isn't followed though an operand is. A new one belongs in
    /// that list too.
    #[test]
    fn the_specification_lists_the_zero_gradients() {
        let named = |class: Class| -> Vec<&str> {
            Builtin::ALL
                .iter()
                .filter(|b| builtin_class(**b) == class)
                .map(|b| b.name())
                .collect()
        };
        let mut zero = named(Class::Zero);
        zero.sort_unstable();
        assert_eq!(zero, ["ceil", "floor", "ones_like", "round", "zeros_like"]);
        assert_eq!(named(Class::Refused), ["to_bits"]);
        let mut none = named(Class::NoInput);
        none.sort_unstable();
        // Of these, only `normal` and `uniform` can have a followed operand.
        assert_eq!(
            none,
            [
                "from_bits",
                "load_bytes",
                "load_idx",
                "normal",
                "ones",
                "parameters",
                "parse",
                "randint",
                "read_bytes",
                "read_text",
                "uniform",
                "write_bytes",
                "write_text",
                "zeros"
            ]
        );
    }
}

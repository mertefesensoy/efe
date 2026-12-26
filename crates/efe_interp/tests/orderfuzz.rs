//! Random programs whose constants, functions, layers and modules come in random
//! order (decisions 293 to 296). Constants need each other through functions,
//! methods, methods found by name, initializers and sizes, also in branches that
//! never run.
//!
//! Each program is built from a model, which gives the answer in its own way: a
//! transitive closure says whether a constant needs itself, and an evaluator
//! computes each constant when it is first read, so no order matters. A program
//! with a cycle must get only cycle errors, each with a path that the model has;
//! any other must verify and print what the model computes, or stop with the
//! runtime error of a size that doesn't fit. With two neighbouring globals swapped,
//! the verifier must object exactly when one needs the other. A second order of the same
//! declarations must do the same.
//!
//! Every second program also has constants whose values the checker must know: as the
//! size in a parameter, a return type, a struct, a layer, a method, an enum or an inner
//! `let`, or as a pattern. What uses them has the right length only if the value is known by then,
//! wherever it stands.
//!
//! `EFE_ORDERFUZZ` sets the count (400 by default), `EFE_ORDERFUZZ_SEED` the seed.
//! `EFE_ORDERFUZZ_SHOW` prints the first programs, and `EFE_SOUND` runs them in the
//! soundness mode too. `EFE_IR_DUMP` names a folder for the IR of each, swapped
//! globals included: `….early.ir` where the verifier objects.

mod common;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use efe_check::CheckErrorKind;
use efe_interp::{Options, Stop};
use efe_ir::Module;
use efe_resolve::Sources;

use common::swapped::neighbours_swapped;

struct R(u64);
impl R {
    fn n(&mut self, k: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % k as u64) as usize
    }
    fn one_in(&mut self, k: usize) -> bool {
        self.n(k) == 0
    }
}

const METHODS: [&str; 2] = ["m0", "m1"];

/// How a layer value is written.
#[derive(Clone)]
enum Made {
    New(usize),
    /// A sum of two new ones.
    Sum(usize),
    /// Taken out of a list, a map or a struct.
    Item(usize, usize),
    /// Out of a constant that holds one.
    Held(usize),
    /// `dbl_L(hide(1))`: arithmetic on a layer that doesn't exist. Never run.
    Never(usize),
}

/// An `i64`.
#[derive(Clone)]
enum E {
    Lit(i64),
    Const(usize),
    /// Reads a constant of type `()`, then is 1.
    Unit(usize),
    /// A function with its `n`: 0 to 2, or one less than the caller's.
    Call(usize, N),
    /// A method, and whether it is found by name.
    Method(Made, usize, N, bool),
    /// 1, if a tensor of `len` fits the size.
    Size(usize, i64),
    /// 1, or the size, if the checker knows the size by then.
    Typed(Typed),
    /// `if false { e } else { 1 }`.
    Dead(Box<E>),
    Add(Box<E>, Box<E>),
}

/// A use of a constant that the checker must know.
#[derive(Clone, Copy)]
enum Typed {
    /// Through a declaration with the size.
    Shape(usize),
    /// `{ let t: tensor[f32; K] = […]; len(t) }`.
    Let(usize),
    /// `match v { K => 1, _ => 0 }`.
    Pattern(usize, i64),
}

/// Where a declaration has the size.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Param,
    Return,
    Struct,
    Layer,
    Method,
    Enum,
}

const PLACES: [Place; 6] = [
    Place::Param,
    Place::Return,
    Place::Struct,
    Place::Layer,
    Place::Method,
    Place::Enum,
];

/// The ways to need such a constant, as `Seen` counts them.
const WAYS: [&str; 9] = [
    "parameter",
    "return",
    "struct",
    "layer",
    "method",
    "enum",
    "let",
    "pattern",
    "other module",
];

struct Shape {
    known: usize,
    place: Place,
}

/// How a constant that the checker must know is written.
enum How {
    Lit,
    /// `1 + K`, one more than another.
    More(usize),
    /// `len(f([…]))`, as long as another says, through a declaration.
    Len(usize),
    /// `{ TN(…).tm(); 2 }`: a number after a call that needs no size, of a method that
    /// has the name of those that do.
    Ask,
}

struct Known {
    module: usize,
    value: i64,
    how: How,
}

#[derive(Clone, Copy)]
enum N {
    Is(i64),
    Less,
}

enum Value {
    Int(E),
    Unit(E),
    /// A layer, held directly (0), in a list, a map or a struct.
    Layer(Made, usize),
}

struct Const {
    module: usize,
    value: Value,
    typed: bool,
}

/// `if n > 0 { deep } else { leaf }`.
struct Body {
    deep: E,
    leaf: E,
}

struct Layer {
    module: usize,
    init: E,
    methods: Vec<Option<Body>>,
}

/// A function whose result has the constant as a size: directly, or through the
/// field of a struct.
struct Size {
    module: usize,
    constant: usize,
    in_struct: bool,
}

#[derive(Default)]
struct Program {
    modules: usize,
    consts: Vec<Const>,
    fns: Vec<(usize, Body)>,
    layers: Vec<Layer>,
    sizes: Vec<Size>,
    knowns: Vec<Known>,
    shapes: Vec<Shape>,
}

/// Where an expression stands.
#[derive(Clone, Copy)]
struct At {
    module: usize,
    /// Inside a function or method, which has an `n`.
    has_n: bool,
    /// Constants from here on are read less often, so not all programs have cycles.
    below: usize,
}

struct Gen<'r> {
    r: &'r mut R,
    p: Program,
    ints: Vec<usize>,
    units: Vec<usize>,
    held: Vec<(usize, usize)>,
    fn_modules: Vec<usize>,
    /// Each layer's module and which methods it has.
    layer_shapes: Vec<(usize, Vec<bool>)>,
    const_modules: Vec<usize>,
}

impl Gen<'_> {
    fn seen<T: Copy>(&mut self, all: &[T], ok: impl Fn(T) -> bool) -> Option<T> {
        let some: Vec<T> = all.iter().copied().filter(|&x| ok(x)).collect();
        (!some.is_empty()).then(|| some[self.r.n(some.len())])
    }

    fn constant(&mut self, at: At) -> Option<usize> {
        let modules = self.const_modules.clone();
        let ints = self.ints.clone();
        let any = self.r.one_in(12);
        self.seen(&ints, |c| modules[c] <= at.module && (any || c < at.below))
    }

    fn leaf(&mut self, at: At) -> E {
        match self.r.n(4) {
            0 => E::Lit(self.r.n(5) as i64),
            1 => {
                let (units, modules) = (self.units.clone(), self.const_modules.clone());
                match self.seen(&units, |c| modules[c] <= at.module && c < at.below) {
                    Some(c) => E::Unit(c),
                    None => E::Lit(1),
                }
            }
            _ => self.constant(at).map_or(E::Lit(2), E::Const),
        }
    }

    fn layer(&mut self, at: At, method: usize) -> Option<usize> {
        let shapes = self.layer_shapes.clone();
        let all: Vec<usize> = (0..shapes.len()).collect();
        self.seen(&all, |l| shapes[l].0 <= at.module && shapes[l].1[method])
    }

    fn made(&mut self, at: At, method: usize) -> Option<Made> {
        if self.r.one_in(4) {
            let (held, modules) = (self.held.clone(), self.const_modules.clone());
            let shapes = self.layer_shapes.clone();
            if let Some((c, _)) = self.seen(&held, |(c, l)| {
                modules[c] <= at.module && c < at.below && shapes[l].1[method]
            }) {
                return Some(Made::Held(c));
            }
        }
        let l = self.layer(at, method)?;
        Some(match self.r.n(5) {
            0 => Made::Sum(l),
            1 => Made::Item(l, 1 + self.r.n(3)),
            _ => Made::New(l),
        })
    }

    fn less(&mut self, at: At) -> N {
        if at.has_n && !self.r.one_in(6) {
            N::Less
        } else if at.has_n {
            N::Is(0)
        } else {
            N::Is(self.r.n(3) as i64)
        }
    }

    fn expr(&mut self, at: At, depth: usize) -> E {
        if depth == 0 {
            return self.leaf(at);
        }
        match self.r.n(10) {
            0 | 1 => {
                let modules = self.fn_modules.clone();
                let all: Vec<usize> = (0..modules.len()).collect();
                match self.seen(&all, |f| modules[f] <= at.module) {
                    Some(f) => E::Call(f, self.less(at)),
                    None => self.leaf(at),
                }
            }
            2 | 3 => {
                let method = self.r.n(METHODS.len());
                match self.made(at, method) {
                    Some(made) => E::Method(made, method, self.less(at), !self.r.one_in(3)),
                    None => self.leaf(at),
                }
            }
            4 => {
                let sizes: Vec<(usize, usize, usize)> = (self.p.sizes.iter().enumerate())
                    .map(|(i, s)| (i, s.module, s.constant))
                    .collect();
                match self.seen(&sizes, |(_, m, c)| m <= at.module && c < at.below) {
                    Some((s, ..)) => {
                        let e = E::Size(s, 1 + self.r.n(3) as i64);
                        if self.r.one_in(6) {
                            e
                        } else {
                            E::Dead(Box::new(e))
                        }
                    }
                    None => self.leaf(at),
                }
            }
            5 => {
                if self.r.one_in(3) {
                    let method = self.r.n(METHODS.len());
                    if let Some(l) = self.layer(at, method) {
                        let n = N::Is(0);
                        return E::Dead(Box::new(E::Method(Made::Never(l), method, n, true)));
                    }
                }
                let e = self.expr(at, depth - 1);
                E::Dead(Box::new(e))
            }
            6 | 7 => {
                let (a, b) = (self.expr(at, depth - 1), self.expr(at, depth - 1));
                E::Add(Box::new(a), Box::new(b))
            }
            _ => self.leaf(at),
        }
    }

    fn body(&mut self, module: usize, below: usize) -> Body {
        let at = At {
            module,
            has_n: true,
            below,
        };
        Body {
            deep: self.expr(at, 2),
            leaf: self.leaf(at),
        }
    }
}

fn generate(r: &mut R) -> Program {
    let modules = 1 + r.n(3);
    let count = 3 + r.n(7);
    let kinds: Vec<usize> = (0..count).map(|_| r.n(8)).collect();
    let mut const_modules: Vec<usize> = (0..count).map(|_| r.n(modules)).collect();
    // Mostly rising, as reads go down.
    const_modules.sort_unstable();
    let fn_modules: Vec<usize> = (0..2 + r.n(4)).map(|_| r.n(modules)).collect();
    let layer_shapes: Vec<(usize, Vec<bool>)> = (0..1 + r.n(3))
        .map(|_| (r.n(modules), vec![true, !r.one_in(3)]))
        .collect();
    let pick =
        |k: &dyn Fn(usize) -> bool| -> Vec<usize> { (0..count).filter(|&c| k(kinds[c])).collect() };
    let (ints, units, layered) = (
        pick(&|k| k > 2),
        pick(&|k| k == 0),
        pick(&|k| k == 1 || k == 2),
    );
    let mut g = Gen {
        r,
        p: Program {
            modules,
            ..Program::default()
        },
        ints,
        units,
        held: Vec::new(),
        fn_modules,
        layer_shapes,
        const_modules,
    };
    // The layer each constant of that kind holds, before any body refers to it.
    let mut holds: HashMap<usize, (Made, usize, usize)> = HashMap::new();
    for c in layered {
        let at = At {
            module: g.const_modules[c],
            has_n: false,
            below: c,
        };
        if let Some(l) = g.layer(at, 0) {
            let made = if g.r.one_in(4) {
                Made::Sum(l)
            } else {
                Made::New(l)
            };
            holds.insert(c, (made, l, g.r.n(4)));
            g.held.push((c, l));
        }
    }
    for _ in 0..g.r.n(3) {
        let ints = g.ints.clone();
        if let Some(constant) = g.seen(&ints, |_| true) {
            let in_struct = g.r.one_in(2);
            let module = g.const_modules[constant];
            g.p.sizes.push(Size {
                module,
                constant,
                in_struct,
            });
        }
    }
    for (c, &kind) in kinds.iter().enumerate() {
        let at = At {
            module: g.const_modules[c],
            has_n: false,
            below: c,
        };
        let value = match (kind, holds.remove(&c)) {
            (_, Some((made, _, form))) => Value::Layer(made, form),
            (0, _) => Value::Unit(g.expr(at, 2)),
            (1 | 2, _) => Value::Unit(E::Lit(0)),
            _ => Value::Int(g.expr(at, 2)),
        };
        g.p.consts.push(Const {
            module: at.module,
            value,
            typed: g.r.one_in(2),
        });
    }
    for f in 0..g.fn_modules.len() {
        let below = g.r.n(count + 1);
        let module = g.fn_modules[f];
        let body = g.body(module, below);
        g.p.fns.push((module, body));
    }
    for (module, has) in g.layer_shapes.clone() {
        let below = g.r.n(count + 1);
        let at = At {
            module,
            has_n: false,
            below,
        };
        // At most one call, of the branch without calls: building ends.
        let init = match g.expr(at, 1) {
            E::Call(f, _) => E::Call(f, N::Is(0)),
            E::Dead(e) => E::Dead(e),
            E::Method(..) | E::Size(..) => g.leaf(at),
            e => e,
        };
        let methods = has
            .iter()
            .map(|&has| {
                let below = g.r.n(count + 1);
                has.then(|| g.body(module, below))
            })
            .collect();
        g.p.layers.push(Layer {
            module,
            init,
            methods,
        });
    }
    g.p
}

/// Adds constants that the checker must know, and uses of them, to `p`.
fn add_known(p: &mut Program, r: &mut R) {
    let count = 1 + r.n(4);
    let mut modules: Vec<usize> = (0..count).map(|_| r.n(p.modules)).collect();
    modules.sort_unstable();
    for (i, &module) in modules.iter().enumerate() {
        // Rarely itself or a later one, which may close a cycle.
        let reach = if r.one_in(12) { count } else { i };
        let others: Vec<usize> = (0..reach).filter(|&k| modules[k] <= module).collect();
        let how = if r.one_in(4) {
            How::Ask
        } else if others.is_empty() || r.one_in(3) {
            How::Lit
        } else {
            let k = others[r.n(others.len())];
            if r.one_in(2) {
                How::More(k)
            } else {
                How::Len(k)
            }
        };
        p.knowns.push(Known {
            module,
            value: 1 + r.n(3) as i64,
            how,
        });
        // What `How::Len` goes through, and more.
        p.shapes.push(Shape {
            known: i,
            place: Place::Struct,
        });
        for _ in 0..1 + r.n(3) {
            p.shapes.push(Shape {
                known: i,
                place: PLACES[r.n(PLACES.len())],
            });
        }
    }
    // The values, where there is no cycle.
    for _ in 0..count {
        for i in 0..count {
            p.knowns[i].value = match p.knowns[i].how {
                How::Lit | How::Ask => p.knowns[i].value,
                How::More(k) => (p.knowns[k].value + 1).min(99),
                How::Len(k) => p.knowns[k].value,
            };
        }
    }
    let typed = |p: &Program, module: usize, r: &mut R| -> Option<E> {
        let here: Vec<usize> = (0..count).filter(|&k| modules[k] == module).collect();
        let shapes: Vec<usize> = (0..p.shapes.len())
            .filter(|&s| modules[p.shapes[s].known] <= module)
            .collect();
        Some(E::Typed(if !here.is_empty() && r.one_in(3) {
            let k = here[r.n(here.len())];
            // A pattern takes no constant that says `len(…)` or `{ … }`, in any order.
            let mut plain = k;
            for _ in 0..count {
                if let How::More(j) = p.knowns[plain].how {
                    plain = j;
                }
            }
            if r.one_in(2) || !matches!(p.knowns[plain].how, How::Lit) {
                Typed::Let(k)
            } else {
                Typed::Pattern(k, p.knowns[k].value + i64::from(r.one_in(3)))
            }
        } else {
            Typed::Shape(*shapes.get(r.n(shapes.len().max(1)))?)
        }))
    };
    let add = |e: &mut E, t: Option<E>| {
        if let Some(t) = t {
            let old = std::mem::replace(e, E::Lit(0));
            *e = E::Add(Box::new(old), Box::new(t));
        }
    };
    for c in 0..p.consts.len() {
        if r.one_in(3) {
            continue;
        }
        let t = typed(p, p.consts[c].module, r);
        if let Value::Int(e) | Value::Unit(e) = &mut p.consts[c].value {
            add(e, t);
        }
    }
    for f in 0..p.fns.len() {
        if r.one_in(3) {
            let t = typed(p, p.fns[f].0, r);
            add(&mut p.fns[f].1.leaf, t);
        }
    }
}

// ----- As text -----

const MODULES: [&str; 3] = ["a", "b", ""];

impl Program {
    /// `name`, declared in module `of`, as code in module `at` writes it.
    fn name(&self, of: usize, at: usize, name: &str) -> String {
        if of == at {
            name.to_owned()
        } else {
            format!("{}.{name}", MODULES[of])
        }
    }

    /// `name` as an error writes it: without a module in the entry file.
    fn shown(&self, of: usize, name: &str) -> String {
        if of + 1 == self.modules {
            name.to_owned()
        } else {
            format!("{}.{name}", MODULES[of])
        }
    }

    fn made(&self, m: &Made, at: usize, out: &mut String) {
        let new = |l: usize| {
            let l = self.name(self.layers[l].module, at, &format!("L{l}"));
            format!("{l}(w: [1.0])")
        };
        match *m {
            Made::New(l) => out.push_str(&new(l)),
            Made::Sum(l) => write!(out, "({} + {})", new(l), new(l)).unwrap(),
            Made::Item(l, form) => {
                let (open, close) = [
                    ("", ""),
                    ("[", "][0]"),
                    ("[7: ", "][7]"),
                    ("Box(v: ", ").v"),
                ][form];
                write!(out, "{open}{}{close}", new(l)).unwrap();
            }
            Made::Held(c) => {
                let held = &self.consts[c];
                out.push_str(&self.name(held.module, at, &format!("C{c}")));
                if let Value::Layer(_, form) = held.value {
                    out.push_str(["", "[0]", "[7]", ".v"][form]);
                }
            }
            Made::Never(l) => {
                let f = self.name(self.layers[l].module, at, &format!("dbl{l}"));
                write!(out, "{f}(hide(1))").unwrap();
            }
        }
    }

    fn expr(&self, e: &E, at: usize, out: &mut String) {
        let n = |n: &N| match n {
            N::Is(k) => k.to_string(),
            N::Less => "n - 1".to_owned(),
        };
        match e {
            E::Lit(k) => write!(out, "{k}").unwrap(),
            E::Const(c) => out.push_str(&self.name(self.consts[*c].module, at, &format!("C{c}"))),
            E::Unit(c) => {
                let c = self.name(self.consts[*c].module, at, &format!("C{c}"));
                write!(out, "one({c})").unwrap();
            }
            E::Call(f, k) => {
                let f = self.name(self.fns[*f].0, at, &format!("f{f}"));
                write!(out, "{f}({})", n(k)).unwrap();
            }
            E::Method(made, m, k, by_name) => {
                let m = METHODS[*m];
                if *by_name {
                    write!(out, "ask_{m}(").unwrap();
                    self.made(made, at, out);
                    write!(out, ", {})", n(k)).unwrap();
                } else {
                    self.made(made, at, out);
                    write!(out, ".{m}({})", n(k)).unwrap();
                }
            }
            E::Size(s, len) => {
                let s = self.name(self.sizes[*s].module, at, &format!("sz{s}"));
                write!(out, "{s}(ones({len}))").unwrap();
            }
            E::Typed(t) => {
                let some = |k: usize| self.some(self.knowns[k].value);
                match *t {
                    Typed::Shape(s) => {
                        let (use_it, _) = self.shape(s, at);
                        out.push_str(&use_it);
                    }
                    Typed::Let(k) => {
                        write!(out, "{{ let t: tensor[f32; K{k}] = {}; len(t) }}", some(k)).unwrap()
                    }
                    Typed::Pattern(k, v) => {
                        write!(out, "(match {v} {{ K{k} => 1, _ => 0 }})").unwrap()
                    }
                }
            }
            E::Dead(e) => {
                out.push_str("(if false { ");
                self.expr(e, at, out);
                out.push_str(" } else { 1 })");
            }
            E::Add(a, b) => {
                out.push('(');
                self.expr(a, at, out);
                out.push_str(" + ");
                self.expr(b, at, out);
                out.push(')');
            }
        }
    }

    /// `n` ones, written out.
    fn some(&self, n: i64) -> String {
        format!("[{}]", vec!["1.0"; n as usize].join(", "))
    }

    /// A use of the declaration `s` in module `at`, and the declaration.
    fn shape(&self, s: usize, at: usize) -> (String, String) {
        let Shape { known, place } = self.shapes[s];
        let k = &self.knowns[known];
        let some = self.some(k.value);
        let ty = format!("tensor[f32; K{known}]");
        let name = |n: &str| self.name(k.module, at, &format!("{n}{s}"));
        match place {
            Place::Param => (
                format!("{}({some})", name("tp")),
                format!("pub fn tp{s}(x: {ty}) -> i64 {{ 1 }}"),
            ),
            Place::Return => (
                format!("len({}() + {some})", name("tr")),
                format!("pub fn tr{s}() -> {ty} {{ ones(K{known}) }}"),
            ),
            Place::Struct => (
                format!("len({}(x: {some}).x)", name("TS")),
                format!("pub struct TS{s} {{ x: {ty}; }}"),
            ),
            Place::Layer => (
                format!("len({}(w: {some}).w)", name("TL")),
                format!("pub layer TL{s} {{ param w: {ty}; }}"),
            ),
            Place::Method => (
                format!("{}(w: [1.0]).tm({some})", name("TM")),
                format!(
                    "pub layer TM{s} {{ param w: tensor[f32; 1]; fn tm(self, x: {ty}) -> i64 {{ 1 }} }}"
                ),
            ),
            Place::Enum => (
                format!("one({}.V(x: {some}))", name("TE")),
                format!("pub enum TE{s} {{ V(x: {ty}), W(l: list[TE{s}]) }}"),
            ),
        }
    }

    fn body(&self, b: &Body, at: usize, out: &mut String) {
        out.push_str("{ if n > 0 { ");
        self.expr(&b.deep, at, out);
        out.push_str(" } else { ");
        self.expr(&b.leaf, at, out);
        out.push_str(" } }");
    }

    /// Each module's text, its declarations in a random order.
    fn text(&self, r: &mut R) -> Sources {
        let mut items: Vec<Vec<String>> = vec![Vec::new(); self.modules];
        for (i, c) in self.consts.iter().enumerate() {
            let mut t = String::new();
            match &c.value {
                Value::Int(e) => {
                    let ty = if c.typed { ": i64" } else { "" };
                    write!(t, "pub let C{i}{ty} = ").unwrap();
                    self.expr(e, c.module, &mut t);
                }
                Value::Unit(e) => {
                    write!(t, "pub let C{i} = drop(").unwrap();
                    self.expr(e, c.module, &mut t);
                    t.push(')');
                }
                Value::Layer(made, form) => {
                    let (open, close) =
                        [("", ""), ("[", "]"), ("[7: ", "]"), ("Box(v: ", ")")][*form];
                    write!(t, "pub let C{i} = {open}").unwrap();
                    self.made(made, c.module, &mut t);
                    t.push_str(close);
                }
            }
            t.push(';');
            items[c.module].push(t);
        }
        for (i, (module, body)) in self.fns.iter().enumerate() {
            let mut t = format!("pub fn f{i}(n: i64) -> i64 ");
            self.body(body, *module, &mut t);
            items[*module].push(t);
        }
        for (i, l) in self.layers.iter().enumerate() {
            let mut t = format!("pub layer L{i} {{ param w: tensor[f32; 1]; buffer b: i64 = ");
            self.expr(&l.init, l.module, &mut t);
            t.push(';');
            for (name, body) in METHODS.iter().zip(&l.methods) {
                if let Some(body) = body {
                    write!(t, " fn {name}(self, n: i64) -> i64 ").unwrap();
                    self.body(body, l.module, &mut t);
                }
            }
            t.push_str(" }");
            items[l.module].push(t);
            items[l.module].push(format!("pub fn dbl{i}(l: L{i}) -> L{i} {{ l + l }}"));
        }
        for (i, s) in self.sizes.iter().enumerate() {
            let c = s.constant;
            if s.in_struct {
                items[s.module].push(format!("struct S{i} {{ x: tensor[f32; C{c}]; }}"));
                items[s.module].push(format!(
                    "pub fn sz{i}(x) -> i64 {{ let s = S{i}(x: x); 1 }}"
                ));
            } else {
                items[s.module].push(format!("fn give{i}(x) -> tensor[f32; C{c}] {{ x }}"));
                items[s.module].push(format!(
                    "pub fn sz{i}(x) -> i64 {{ let s = give{i}(x); 1 }}"
                ));
            }
        }
        for (i, k) in self.knowns.iter().enumerate() {
            let value = match k.how {
                How::Lit => k.value.to_string(),
                How::More(j) => {
                    let j = self.name(self.knowns[j].module, k.module, &format!("K{j}"));
                    format!("1 + {j}")
                }
                How::Len(j) => self.shape(self.struct_of(j), k.module).0,
                How::Ask => format!("{{ TN(w: [1.0]).tm(); {} }}", k.value),
            };
            items[k.module].push(format!("pub let K{i} = {value};"));
        }
        for (i, s) in self.shapes.iter().enumerate() {
            let module = self.knowns[s.known].module;
            items[module].push(self.shape(i, module).1);
        }
        let mut sources = Sources::default();
        for (m, mut items) in items.into_iter().enumerate() {
            for helper in [
                "fn hide(x) -> _ { x }",
                "fn drop(n: i64) {}",
                "fn one(u) -> i64 { 1 }",
                "pub struct Box[type T] { v: T; }",
                "fn ask_m0(u, n: i64) -> i64 { u.m0(n) }",
                "fn ask_m1(u, n: i64) -> i64 { u.m1(n) }",
            ] {
                items.push(helper.to_owned());
            }
            if !self.knowns.is_empty() {
                let asked = "layer TN { param w: tensor[f32; 1]; fn tm(self) -> i64 { 1 } }";
                items.push(asked.to_owned());
            }
            let entry = m + 1 == self.modules;
            if entry {
                let mut t = String::from("fn main() {");
                for (i, c) in self.consts.iter().enumerate() {
                    if matches!(c.value, Value::Int(_)) {
                        let c = self.name(c.module, m, &format!("C{i}"));
                        write!(t, " print({c});").unwrap();
                    }
                }
                for (i, (module, _)) in self.fns.iter().enumerate() {
                    let f = self.name(*module, m, &format!("f{i}"));
                    write!(t, " print({f}(2));").unwrap();
                }
                t.push_str(" }");
                items.push(t);
            }
            for i in (1..items.len()).rev() {
                items.swap(i, r.n(i + 1));
            }
            let mut text = String::new();
            for other in &MODULES[..m] {
                writeln!(text, "import {other};").unwrap();
            }
            text.push_str(&items.join("\n"));
            text.push('\n');
            let name = (!entry).then(|| MODULES[m].to_owned());
            let path = name
                .as_ref()
                .map_or("t.efe".to_owned(), |n| format!("{n}.efe"));
            sources.push(name, path, &text);
        }
        sources
    }
}

// ----- What it needs -----

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Node {
    Const(usize),
    Fn(usize),
    Method(usize, usize),
    /// Building the layer.
    Init(usize),
    /// A value of the layer exists.
    Exists(usize),
    Named(usize),
    /// The function, and the declaration with the size.
    Size(usize),
    Sized(usize),
    Dbl(usize),
    /// A constant that the checker must know, and a declaration with it as a size.
    Known(usize),
    Shape(usize),
}

impl Program {
    /// The struct with this size.
    fn struct_of(&self, known: usize) -> usize {
        let is = |s: &Shape| s.known == known && s.place == Place::Struct;
        self.shapes.iter().position(is).expect("each has one")
    }

    /// The ways in which `e`, in module `at`, needs constants that the checker must know.
    fn ways(&self, e: &E, at: usize, seen: &mut [usize; 9]) {
        match e {
            E::Typed(Typed::Shape(s)) => {
                let shape = &self.shapes[*s];
                let place = PLACES.iter().position(|&p| p == shape.place);
                seen[place.expect("one of them")] += 1;
                seen[8] += usize::from(self.knowns[shape.known].module != at);
            }
            E::Typed(Typed::Let(_)) => seen[6] += 1,
            E::Typed(Typed::Pattern(..)) => seen[7] += 1,
            E::Add(a, b) => {
                self.ways(a, at, seen);
                self.ways(b, at, seen);
            }
            _ => {}
        }
    }

    fn made_needs(&self, m: &Made, out: &mut Vec<Node>) {
        out.push(match *m {
            Made::New(l) | Made::Sum(l) | Made::Item(l, _) => Node::Init(l),
            Made::Held(c) => Node::Const(c),
            Made::Never(l) => Node::Dbl(l),
        });
    }

    fn layer_of(&self, m: &Made) -> usize {
        match *m {
            Made::New(l) | Made::Sum(l) | Made::Item(l, _) | Made::Never(l) => l,
            Made::Held(c) => match &self.consts[c].value {
                Value::Layer(m, _) => self.layer_of(m),
                _ => unreachable!("not a layer"),
            },
        }
    }

    fn expr_needs(&self, e: &E, out: &mut Vec<Node>) {
        match e {
            E::Lit(_) => {}
            E::Const(c) | E::Unit(c) => out.push(Node::Const(*c)),
            E::Call(f, _) => out.push(Node::Fn(*f)),
            E::Method(made, m, _, by_name) => {
                self.made_needs(made, out);
                out.push(if *by_name {
                    Node::Named(*m)
                } else {
                    Node::Method(self.layer_of(made), *m)
                });
            }
            E::Size(s, _) => out.push(Node::Size(*s)),
            E::Typed(Typed::Shape(s)) => out.push(Node::Shape(*s)),
            E::Typed(Typed::Let(k) | Typed::Pattern(k, _)) => out.push(Node::Known(*k)),
            E::Dead(e) => self.expr_needs(e, out),
            E::Add(a, b) => {
                self.expr_needs(a, out);
                self.expr_needs(b, out);
            }
        }
    }

    /// What each node leads to, but for the methods found by name.
    fn needs(&self) -> HashMap<Node, Vec<Node>> {
        let mut all = HashMap::new();
        let body = |b: &Body| {
            let mut out = Vec::new();
            self.expr_needs(&b.deep, &mut out);
            self.expr_needs(&b.leaf, &mut out);
            out
        };
        for (i, c) in self.consts.iter().enumerate() {
            let mut out = Vec::new();
            match &c.value {
                Value::Int(e) | Value::Unit(e) => self.expr_needs(e, &mut out),
                Value::Layer(m, _) => self.made_needs(m, &mut out),
            }
            all.insert(Node::Const(i), out);
        }
        for (i, (_, b)) in self.fns.iter().enumerate() {
            all.insert(Node::Fn(i), body(b));
        }
        for (i, l) in self.layers.iter().enumerate() {
            let mut out = vec![Node::Exists(i)];
            self.expr_needs(&l.init, &mut out);
            all.insert(Node::Init(i), out);
            all.insert(Node::Dbl(i), vec![Node::Exists(i)]);
            for (m, b) in l.methods.iter().enumerate() {
                if let Some(b) = b {
                    all.insert(Node::Method(i, m), body(b));
                }
            }
        }
        for (i, s) in self.sizes.iter().enumerate() {
            all.insert(Node::Size(i), vec![Node::Sized(i)]);
            all.insert(Node::Sized(i), vec![Node::Const(s.constant)]);
        }
        for (i, k) in self.knowns.iter().enumerate() {
            let to = match k.how {
                How::Lit | How::Ask => vec![],
                How::More(j) => vec![Node::Known(j)],
                How::Len(j) => vec![Node::Shape(self.struct_of(j))],
            };
            all.insert(Node::Known(i), to);
        }
        for (i, s) in self.shapes.iter().enumerate() {
            all.insert(Node::Shape(i), vec![Node::Known(s.known)]);
        }
        // By name: the plainest way, from the start each time until it settles.
        loop {
            let mut met: HashSet<Node> = HashSet::new();
            for c in 0..self.consts.len() {
                met.extend(reached(&all, Node::Const(c)));
            }
            let mut found = false;
            for (l, layer) in self.layers.iter().enumerate() {
                if !met.contains(&Node::Exists(l)) {
                    continue;
                }
                for (m, b) in layer.methods.iter().enumerate() {
                    let named = all.entry(Node::Named(m)).or_default();
                    if b.is_some() && !named.contains(&Node::Method(l, m)) {
                        named.push(Node::Method(l, m));
                        found = true;
                    }
                }
            }
            if !found {
                return all;
            }
        }
    }

    /// A node as a path shows it; nothing for those it leaves out.
    fn label(&self, n: Node) -> Option<String> {
        Some(match n {
            Node::Const(c) => self.shown(self.consts[c].module, &format!("C{c}")),
            Node::Fn(f) => self.shown(self.fns[f].0, &format!("f{f}")),
            Node::Method(l, m) => {
                self.shown(self.layers[l].module, &format!("L{l}.{}", METHODS[m]))
            }
            Node::Init(l) => self.shown(self.layers[l].module, &format!("L{l}")),
            Node::Known(k) => self.shown(self.knowns[k].module, &format!("K{k}")),
            _ => return None,
        })
    }
}

/// All that `from` leads to, itself only if on a cycle.
fn reached(needs: &HashMap<Node, Vec<Node>>, from: Node) -> HashSet<Node> {
    let mut met = HashSet::new();
    let mut work = vec![from];
    while let Some(n) = work.pop() {
        for &t in needs.get(&n).into_iter().flatten() {
            if met.insert(t) {
                work.push(t);
            }
        }
    }
    met
}

// ----- What it computes -----

/// Computes each constant when it is first read.
struct Eval<'p> {
    p: &'p Program,
    known: HashMap<usize, i64>,
    steps: usize,
}

/// Why the model gives no value.
enum No {
    /// A tensor doesn't have the size its type says: a runtime error.
    Misfit,
    /// Too much work, or a number too big: not worth running.
    Long,
}

impl Eval<'_> {
    fn constant(&mut self, c: usize) -> Result<i64, No> {
        if let Some(&v) = self.known.get(&c) {
            return Ok(v);
        }
        let v = match &self.p.consts[c].value {
            Value::Int(e) => self.expr(e, 0)?,
            Value::Unit(e) => {
                self.expr(e, 0)?;
                1
            }
            Value::Layer(m, _) => {
                self.made(m)?;
                1
            }
        };
        self.known.insert(c, v);
        Ok(v)
    }

    fn made(&mut self, m: &Made) -> Result<(), No> {
        match *m {
            Made::Held(c) => self.constant(c).map(|_| ()),
            Made::New(l) | Made::Sum(l) | Made::Item(l, _) => {
                self.expr(&self.p.layers[l].init, 0).map(|_| ())
            }
            Made::Never(_) => unreachable!("never run"),
        }
    }

    fn body(&mut self, b: &Body, n: i64) -> Result<i64, No> {
        self.expr(if n > 0 { &b.deep } else { &b.leaf }, n)
    }

    fn expr(&mut self, e: &E, n: i64) -> Result<i64, No> {
        self.steps += 1;
        if self.steps > 20_000 {
            return Err(No::Long);
        }
        let given = |k: &N| match k {
            N::Is(k) => *k,
            N::Less => n - 1,
        };
        let p = self.p;
        Ok(match e {
            E::Lit(k) => *k,
            E::Const(c) => self.constant(*c)?,
            E::Unit(c) => {
                self.constant(*c)?;
                1
            }
            E::Call(f, k) => self.body(&p.fns[*f].1, given(k))?,
            E::Method(made, m, k, _) => {
                self.made(made)?;
                let body = p.layers[p.layer_of(made)].methods[*m].as_ref();
                self.body(body.expect("a layer with this method"), given(k))?
            }
            E::Size(s, len) => {
                if self.constant(p.sizes[*s].constant)? != *len {
                    return Err(No::Misfit);
                }
                1
            }
            E::Typed(Typed::Shape(s)) => {
                let shape = &p.shapes[*s];
                match shape.place {
                    Place::Param | Place::Method | Place::Enum => 1,
                    Place::Return | Place::Struct | Place::Layer => p.knowns[shape.known].value,
                }
            }
            E::Typed(Typed::Let(k)) => p.knowns[*k].value,
            E::Typed(Typed::Pattern(k, v)) => i64::from(p.knowns[*k].value == *v),
            E::Dead(_) => 1,
            E::Add(a, b) => {
                let sum = self.expr(a, n)? + self.expr(b, n)?;
                if sum > 1_000_000_000 {
                    return Err(No::Long);
                }
                sum
            }
        })
    }
}

impl Program {
    fn output(&self) -> Result<String, No> {
        let mut eval = Eval {
            p: self,
            known: HashMap::new(),
            steps: 0,
        };
        // All of them, also those `main` doesn't print.
        for c in 0..self.consts.len() {
            eval.constant(c)?;
        }
        let mut out = String::new();
        for (i, c) in self.consts.iter().enumerate() {
            if matches!(c.value, Value::Int(_)) {
                writeln!(out, "{}", eval.constant(i)?).unwrap();
            }
        }
        for (_, b) in &self.fns {
            writeln!(out, "{}", eval.body(b, 2)?).unwrap();
        }
        Ok(out)
    }
}

// ----- Compared -----

#[derive(Default, Debug)]
struct Seen {
    ran: usize,
    misfits: usize,
    cycles: usize,
    by_name: usize,
    several_modules: usize,
    skipped: usize,
    /// How often a constant needs one that the checker must know, in each of [`WAYS`],
    /// in the programs that ran; and the programs where such a one is on a cycle.
    typed: [usize; 9],
    typed_cycles: usize,
    /// Neighbouring globals swapped, where the verifier must and mustn't object.
    swaps: [usize; 2],
}

/// The verifier objects to two neighbouring globals the other way round exactly
/// when the second needs the first.
fn swap_neighbours(
    p: &Program,
    needs: &HashMap<Node, Vec<Node>>,
    module: &Module,
    sources: &Sources,
    seen: &mut Seen,
) -> Result<(), String> {
    let node = |name: &str| -> Node {
        let name = name.rsplit('.').next().unwrap_or(name);
        let number = name[1..].parse().expect("a constant's number");
        if name.starts_with('K') {
            Node::Known(number)
        } else {
            Node::Const(number)
        }
    };
    for i in 1..p.consts.len() + p.knowns.len() {
        let (a, b) = (&module.globals[i - 1].name, &module.globals[i].name);
        let needed = reached(needs, node(b)).contains(&node(a));
        let m = neighbours_swapped(module, i - 1);
        let broken = efe_ir::verify(&m);
        // What the checker knows is often written out in the code, and then it isn't read.
        let written_out = needed && matches!(node(a), Node::Known(_));
        if broken.is_empty() == needed && !written_out {
            return Err(format!(
                "`{b}` before `{a}`: needed {needed}, but the verifier says {broken:?}"
            ));
        }
        common::keep_text(
            || efe_ir::print_sources(&m, sources),
            if needed { ".early" } else { "" },
        );
        seen.swaps[usize::from(!needed)] += 1;
    }
    Ok(())
}

/// True if an error may come from a constant `K0`, `K1`, … that has no value.
fn lacks_a_value(message: &str) -> bool {
    let after = |p: &str| {
        let at = message.split(p).nth(1);
        at.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    after("tensor[f32; K")
        || after("`K") && message.contains("known while compiling")
        || message == "the shapes of `+` don't match"
}

fn compare(p: &Program, sources: &Sources, seen: &mut Seen) -> Result<(), String> {
    let needs = p.needs();
    let parsed = sources.parse();
    if !parsed.diagnostics.is_empty() {
        return Err(format!("doesn't parse: {:?}", parsed.diagnostics));
    }
    let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, sources, None);
    if resolved.has_errors() {
        return Err(format!("doesn't resolve: {:?}", resolved.diagnostics));
    }
    let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, sources);
    let cyclic: Vec<usize> = (0..p.consts.len())
        .filter(|&c| reached(&needs, Node::Const(c)).contains(&Node::Const(c)))
        .collect();
    // A constant on a cycle has no value, so what needs the value is an error too.
    let known = |k: usize| reached(&needs, Node::Known(k)).contains(&Node::Known(k));
    let unknown = (0..p.knowns.len()).any(known);
    let other = |e: &&efe_check::CheckError| {
        e.kind != CheckErrorKind::ConstCycle && !(unknown && lacks_a_value(&e.message))
    };
    if let Some(e) = checked.diagnostics.iter().find(other) {
        return Err(format!("another error: {}", e.message));
    }
    if unknown {
        seen.typed_cycles += 1;
        let is = |e: &efe_check::CheckError| e.kind == CheckErrorKind::ConstCycle;
        if !checked.diagnostics.iter().any(is) {
            return Err("no cycle found through a size".to_owned());
        }
    }
    let cycles: Vec<_> = (checked.diagnostics.iter())
        .filter(|e| e.kind == CheckErrorKind::ConstCycle)
        .collect();
    if (cyclic.is_empty() && !unknown) != checked.diagnostics.is_empty() {
        return Err(format!(
            "the model's cycles are {cyclic:?}, the checker's {:?}",
            checked.diagnostics
        ));
    }
    if !cycles.is_empty() {
        seen.cycles += 1;
        let mut by_label: HashMap<String, Vec<Node>> = HashMap::new();
        for &n in needs.keys() {
            if let Some(l) = p.label(n) {
                by_label.entry(l).or_default().push(n);
            }
        }
        for e in cycles {
            let path = e.message.split_once("itself: ").map_or("", |x| x.1);
            let steps: Vec<&str> = path.split(" → ").map(|s| s.trim_matches('`')).collect();
            if steps.len() < 2 || steps[0] != steps[steps.len() - 1] {
                return Err(format!("not a way back: {}", e.message));
            }
            // Each step leads to the next, through what a path leaves out at most.
            for w in steps.windows(2) {
                let ok = by_label.get(w[0]).into_iter().flatten().any(|&n| {
                    let mut work = vec![n];
                    let mut met = HashSet::new();
                    while let Some(n) = work.pop() {
                        for &t in needs.get(&n).into_iter().flatten() {
                            match p.label(t) {
                                Some(l) if l == w[1] => return true,
                                None if met.insert(t) => work.push(t),
                                _ => {}
                            }
                        }
                    }
                    false
                });
                // A size's function and struct have names of their own.
                let size = |s: &str| {
                    let s = s.rsplit('.').next().unwrap_or(s);
                    ["sz", "give", "S", "dbl", "ask_", "TS"]
                        .iter()
                        .any(|x| s.starts_with(x))
                };
                if !ok && !size(w[0]) && !size(w[1]) {
                    return Err(format!(
                        "`{}` doesn't lead to `{}`: {}",
                        w[0], w[1], e.message
                    ));
                }
            }
            seen.by_name += usize::from(e.hint.as_ref().is_some_and(|h| h.contains("annotate")));
        }
        return Ok(());
    }
    let module =
        efe_ir::lower_sources(sources, &parsed.file, &resolved, &checked).ok_or("doesn't lower")?;
    let broken = efe_ir::verify(&module);
    if !broken.is_empty() {
        return Err(format!("the verifier: {}", broken[0]));
    }
    common::keep_text(|| efe_ir::print_sources(&module, sources), "");
    swap_neighbours(p, &needs, &module, sources, seen)?;
    let want = match p.output() {
        Err(No::Long) => {
            seen.skipped += 1;
            return Ok(());
        }
        want => want.ok(),
    };
    common::sound(&module, sources.text(), &Options::default());
    let mut out = Vec::new();
    let got = efe_interp::run(&module, &mut out, &Options::default());
    seen.several_modules += usize::from(p.modules > 1);
    match (want, got) {
        (Some(want), Ok(_)) => {
            seen.ran += 1;
            let got = String::from_utf8_lossy(&out);
            if got == want {
                for c in &p.consts {
                    if let Value::Int(e) | Value::Unit(e) = &c.value {
                        p.ways(e, c.module, &mut seen.typed);
                    }
                }
                Ok(())
            } else {
                Err(format!("printed {got:?}, not {want:?}"))
            }
        }
        (None, Err(Stop::Error(e))) if e.message.contains("should be `tensor[f32; ") => {
            seen.misfits += 1;
            Ok(())
        }
        (want, Err(Stop::Error(e))) => Err(format!("wanted {want:?}, stopped: {}", e.message)),
        (None, Ok(_)) => Err("ran, but a size doesn't fit".to_owned()),
        (_, Err(_)) => Err("stopped otherwise".to_owned()),
    }
}

/// `SplitMix64`'s step, so near seeds give unlike programs.
fn mixed(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn setting(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok())
}

#[test]
fn constants_functions_and_modules_in_any_order() {
    let count = setting("EFE_ORDERFUZZ").unwrap_or(400);
    let seed = setting("EFE_ORDERFUZZ_SEED").unwrap_or(20_261_224);
    let show = std::env::var_os("EFE_ORDERFUZZ_SHOW").is_some();
    let run = move || {
        let mut seen = Seen::default();
        let mut failed = Vec::new();
        for i in 0..count {
            let mut r = R(mixed(mixed(seed).wrapping_add(i)).max(1));
            let mut p = generate(&mut r);
            // The others stay as they were before there were such constants.
            if i % 2 == 1 {
                add_known(&mut p, &mut R(mixed(r.0).max(1)));
            }
            for order in 0..2 {
                let sources = p.text(&mut r);
                if show && i < 5 && order == 0 {
                    println!("--- {i}\n{}", sources.text());
                }
                if let Err(e) = compare(&p, &sources, &mut seen) {
                    failed.push(format!(
                        "program {i}, order {order}: {e}\n{}",
                        sources.text()
                    ));
                    break;
                }
            }
        }
        println!("orderfuzz: {count} programs (seed {seed}), {seen:?}");
        println!("  known while compiling, by way: {WAYS:?}");
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for f in &failed {
            let what = f.split_once(": ").map_or("", |x| x.1);
            // Alike but for the names and places.
            let plain = what
                .chars()
                .filter(|c| !c.is_ascii_digit() && !"`, ".contains(*c));
            *kinds.entry(plain.take(24).collect()).or_default() += 1;
        }
        for (what, n) in kinds {
            println!("  {n} x {what}");
        }
        (seen, failed)
    };
    let (seen, failed) = std::thread::Builder::new()
        .stack_size(efe_interp::STACK_SIZE)
        .spawn(run)
        .expect("spawn the interpreter's thread")
        .join()
        .expect("the fuzzer finished");
    assert!(
        failed.is_empty(),
        "{} programs failed; the first:\n{}",
        failed.len(),
        failed[0]
    );
    // It reaches what it is for.
    if count >= 400 {
        let few = count as usize / 20;
        assert!(
            seen.ran > few && seen.cycles > few && seen.several_modules > few,
            "{seen:?}"
        );
        assert!(seen.by_name > 0 && seen.misfits > 0, "{seen:?}");
        assert!(
            seen.typed.iter().all(|&n| n > 0) && seen.typed_cycles > 0,
            "{WAYS:?}: {seen:?}"
        );
    }
}

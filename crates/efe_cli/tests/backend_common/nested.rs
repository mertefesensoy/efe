//! Random programs with `match`, `for`, `while` and `if` inside each other, for what the tables of
//! `flow.rs` and `blocks.rs` don't have: overlapping patterns at random numbers, calls and `return`
//! at any depth, and recursions that open about 5,000 blocks through random kinds of block. The
//! interpreter says what has to come. The same seed gives the same program on every system.
//!
//! A program has [`CASES`] cases. The first [`FLOWS`] call the functions `f0` and so on with random
//! arguments, and may end in any error. The others are [`RECURSIONS`] recursions, each with one block
//! less than 5,000, with exactly 5,000 and with one more.

use std::fmt::Write;

use super::random::Dice;
use super::whole::{TYPES, Type};

pub const FLOWS: usize = 12;
pub const RECURSIONS: usize = 4;
pub const CASES: usize = FLOWS + 3 * RECURSIONS;

/// Without `bool`.
const WHOLE: usize = 9;

/// How often the body of a function may be passed in one call, with all calls in it.
const MOST: u64 = 3000;

/// Whether every number of `from..to` is in one of the ranges.
pub fn has_all(ranges: &[(i128, i128)], from: i128, to: i128) -> bool {
    let mut next = from;
    while next < to {
        match ranges.iter().find(|r| r.0 <= next && next < r.1) {
            Some(r) => next = r.1,
            None => return false,
        }
    }
    true
}

/// A number of the type: at a limit, small, or any.
pub fn number(dice: &mut Dice, t: Type) -> i128 {
    let any = i128::from(dice.next());
    let near = any % 4;
    let n = match dice.below(6) {
        0 => t.low + near,
        1 => t.high - near,
        2 => t.low + (t.high - t.low) / 2 + near - 1,
        3 => t.low + any % (t.high - t.low + 1),
        _ => any % 9 - 2,
    };
    n.clamp(t.low, t.high)
}

/// Up to three patterns, near each other and near `at`, so many overlap. The checker wants each
/// of them to take a number that is not in `taken` yet. Without `open`, each has two bounds or is
/// one number.
pub fn patterns(
    dice: &mut Dice,
    t: Type,
    at: i128,
    taken: &mut Vec<(i128, i128)>,
    open: bool,
) -> String {
    let mut all = Vec::new();
    for _ in 0..1 + dice.below(3) {
        let from = if dice.percent(70) {
            let n = at + i128::from(dice.below(7)) - 3;
            n.clamp(t.low, t.high)
        } else {
            number(dice, t)
        };
        let to = from + 1 + i128::from(dice.below(6));
        let (text, from, to) = match dice.below(6) {
            0 if open && from > t.low => (format!("..{from}"), t.low, from),
            1 if open => (format!("{from}.."), from, t.high + 1),
            2 | 3 if to <= t.high => (format!("{from}..{to}"), from, to),
            _ => (from.to_string(), from, from + 1),
        };
        if !has_all(taken, from, to) {
            taken.push((from, to));
            all.push(text);
        }
    }
    all.join(" | ")
}

struct Function {
    params: Vec<Type>,
    cost: u64,
}

struct Writer {
    dice: Dice,
    out: String,
    /// The functions that are finished. Only those are called, so nothing here is a recursion.
    done: Vec<Function>,
    /// Names that can be read here, with their types.
    names: Vec<(String, Type)>,
    /// The number of the next name.
    next: usize,
    /// How often this place is passed in one call of the function, and what the function costs so far.
    times: u64,
    cost: u64,
}

impl Writer {
    fn name(&mut self, start: &str) -> String {
        self.next += 1;
        // With a `_`, because `i64` is a type.
        format!("{start}_{}", self.next)
    }

    fn literal(&mut self, t: Type) -> String {
        let n = number(&mut self.dice, t);
        format!("{n}_{}", t.name)
    }

    /// A name of the type if there is one, or a number.
    fn value(&mut self, t: Type) -> String {
        let names: Vec<_> = self.names.iter().filter(|n| n.1 == t).collect();
        if names.is_empty() || self.dice.percent(15) {
            return self.literal(t);
        }
        let k = self.dice.below(names.len() as u64) as usize;
        names[k].0.clone()
    }

    fn any(&mut self) -> (String, Type) {
        let k = self.dice.below(self.names.len() as u64) as usize;
        self.names[k].clone()
    }

    /// Any value as an `i64`, without an error.
    fn as_i64(&mut self) -> String {
        let (name, t) = self.any();
        match t.name {
            "i64" => name,
            "u64" => format!("i64({name} % 1009)"),
            _ => format!("i64({name})"),
        }
    }

    fn condition(&mut self) -> String {
        let (name, t) = self.any();
        let op = self.dice.pick(&["<", "<=", ">", ">=", "==", "!="]);
        let first = format!("{name} {op} {}", self.value(t));
        match self.dice.below(6) {
            0 => format!("{first} && {}", self.condition()),
            1 => format!("{first} || {}", self.condition()),
            _ => first,
        }
    }

    /// A `match`, with `arm` for what stands behind each `=>`. An arm of `arm` ends in a comma,
    /// because after a block a pattern `..5` would go on with it.
    fn cases(&mut self, arm: &mut dyn FnMut(&mut Self)) {
        let (name, t) = self.any();
        // Of small numbers, so that the patterns often take one, or of any.
        let (value, at) = if self.dice.percent(60) {
            (format!("{name} % 7"), i128::from(self.dice.below(7)))
        } else {
            (name, number(&mut self.dice, t))
        };
        let _ = write!(self.out, "match {value} {{ ");
        let mut taken = Vec::new();
        for _ in 0..1 + self.dice.below(4) {
            let patterns = patterns(&mut self.dice, t, at, &mut taken, true);
            if !patterns.is_empty() {
                let _ = write!(self.out, "{patterns} => ");
                arm(self);
            }
        }
        if !has_all(&taken, t.low, t.high + 1) {
            self.out += "_ => ";
            arm(self);
        }
        self.out += "}";
    }

    /// The bounds of a loop, the type of its variable if the bounds stand in the `for` itself, and
    /// the most steps that it has. Without a type, the bounds need a `let`, and the variable is an
    /// `i64`. Some bounds don't fit it, and some give no step.
    fn range(&mut self) -> (String, Option<Type>, u64) {
        let a = TYPES[self.dice.below(WHOLE as u64) as usize];
        let b = if self.dice.percent(40) {
            a
        } else {
            TYPES[self.dice.below(WHOLE as u64) as usize]
        };
        let both = |lo: i128, hi: i128| format!("{lo}_{}..{hi}_{}", a.name, b.name);
        let same = (a == b).then_some(a);
        match self.dice.below(12) {
            // From one value to another, each made small.
            0..=4 => {
                let (from, to) = (self.value(a), self.value(b));
                (format!("{from} % 4..{to} % 5"), same, 8)
            }
            // Up to the last number of a type.
            5 | 6 => {
                let end = a.high.min(b.high);
                (both(end - i128::from(self.dice.below(4)), end), same, 3)
            }
            7 => {
                let start = a.low.max(b.low);
                (both(start, start + 2), same, 2)
            }
            8 => (format!("0..{}", 1 + self.dice.below(4)), Some(TYPES[6]), 4),
            9 => (format!("..{} % 5", self.value(b)), Some(b), 4),
            10 => (both(a.high, b.low), same, 1),
            // A number that no `i64` holds.
            _ if self.dice.percent(70) => {
                let start = (1_i128 << 63) - i128::from(self.dice.below(3));
                (format!("{start}_u64..{}_u64", start + 2), None, 2)
            }
            _ => (format!("{}..3", self.dice.below(4)), Some(TYPES[6]), 3),
        }
    }

    fn call(&mut self) {
        let k = self.dice.below(self.done.len().max(1) as u64) as usize;
        let Some(f) = self.done.get(k) else { return };
        let cost = f.cost * self.times;
        if self.cost + cost > MOST {
            return;
        }
        self.cost += cost;
        let params = f.params.clone();
        let args: Vec<String> = params.iter().map(|&t| self.value(t)).collect();
        let _ = writeln!(self.out, "s = wrapping_add(s, f{k}({}));", args.join(", "));
    }

    /// Statements in a block of their own, which is passed at most `times` times as often.
    fn block(&mut self, depth: u64, times: u64) {
        let (names, before) = (self.names.len(), self.times);
        self.times *= times;
        self.out += "{\n";
        for _ in 0..1 + self.dice.below(3) {
            self.statement(depth + 1);
        }
        self.out += "}";
        self.times = before;
        self.names.truncate(names);
    }

    fn statement(&mut self, depth: u64) {
        self.cost += self.times;
        let nested = depth < 5 && self.times < 200;
        let kind = self.dice.below(if nested { 20 } else { 9 });
        match kind {
            0..=2 => {
                let v = self.as_i64();
                let _ = writeln!(self.out, "s = wrapping_add(wrapping_mul(s, 31), {v});");
            }
            3 if self.times <= 32 => {
                let (a, b) = (self.any().0, self.any().0);
                let _ = writeln!(self.out, "print({a}, {b}, s);");
            }
            4 | 5 => {
                // A `match` that gives a value.
                let t = TYPES[self.dice.below(WHOLE as u64) as usize];
                let name = self.name("v");
                let _ = write!(self.out, "let {name}: {} = ", t.name);
                self.cases(&mut |w| {
                    if w.dice.percent(8) {
                        let v = w.as_i64();
                        let _ = write!(w.out, "{{ return wrapping_add(s, {v}); }}, ");
                    } else {
                        let v = w.value(t);
                        let _ = write!(w.out, "{v}, ");
                    }
                });
                self.out += ";\n";
                self.names.push((name, t));
            }
            // Arithmetic that may overflow.
            6 => {
                let (a, t) = self.any();
                let b = self.value(t);
                let (name, op) = (
                    self.name("v"),
                    self.dice.pick(&["+", "+", "-", "-", "%", "/"]),
                );
                let few = if op == "+" || op == "-" { " % 7" } else { "" };
                let _ = writeln!(self.out, "let {name} = {a} / 2 {op} {b}{few};");
                self.names.push((name, t));
            }
            7 | 8 => self.call(),
            9..=11 => {
                let c = self.condition();
                let _ = write!(self.out, "if {c} ");
                self.block(depth, 1);
                if self.dice.percent(50) {
                    self.out += " else ";
                    self.block(depth, 1);
                }
                self.out += "\n";
            }
            12..=14 => {
                self.cases(&mut |w| {
                    w.block(depth, 1);
                    w.out += ", ";
                });
                self.out += "\n";
            }
            15..=17 => {
                let (mut range, mut of, steps) = self.range();
                if of.is_none() || self.dice.percent(30) {
                    let name = self.name("r");
                    let _ = writeln!(self.out, "let {name} = {range};");
                    (range, of) = (name, None);
                }
                let item = self.name("i");
                let _ = write!(self.out, "for {item} in {range} ");
                self.names.push((item, of.unwrap_or(TYPES[6])));
                self.block(depth, steps);
                self.names.pop();
                self.out += "\n";
            }
            18 => {
                let name = self.name("w");
                let steps = 1 + self.dice.below(3);
                let more = self.condition();
                let _ = write!(
                    self.out,
                    "let mut {name} = 0_i64;\nwhile {name} < {steps} && ({more}) {{\n{name} = {name} + 1;\n"
                );
                self.block(depth + 1, steps);
                self.out += "\n}\n";
            }
            19 => {
                let (c, v) = (self.condition(), self.as_i64());
                let _ = writeln!(self.out, "if {c} {{ return wrapping_sub({v}, s); }}");
            }
            _ => {}
        }
    }

    fn function(&mut self) {
        let k = self.done.len();
        let count = 2 + self.dice.below(3);
        let params: Vec<Type> = (0..count)
            .map(|_| TYPES[self.dice.below(WHOLE as u64) as usize])
            .collect();
        self.names = params
            .iter()
            .enumerate()
            .map(|(i, &t)| (format!("a{i}"), t))
            .collect();
        (self.times, self.cost) = (1, 1);
        let list: Vec<String> = self
            .names
            .iter()
            .map(|(n, t)| format!("{n}: {}", t.name))
            .collect();
        let _ = writeln!(
            self.out,
            "fn f{k}({}) -> i64 {{\nlet mut s = 1_i64;",
            list.join(", ")
        );
        for _ in 0..5 + self.dice.below(4) {
            self.statement(0);
        }
        self.out += "s\n}\n";
        self.done.push(Function {
            params,
            cost: self.cost,
        });
    }

    /// The functions `rK_0` and `rK_1`, which call each other, each at least 6 blocks inside itself.
    /// The blocks are of random kinds, and each passes the call exactly once. `n` counts the calls
    /// down. Gives how deep the two calls are.
    fn recursion(&mut self, k: usize) -> [i64; 2] {
        [0, 1].map(|which| {
            let call = format!("r{k}_{}(n - 1, k, u)", 1 - which);
            let _ = write!(
                self.out,
                "fn r{k}_{which}(n: i64, k: i64, u: u64) -> i64 {{\nlet mut s = n;\nif n <= 0 {{ down(k); return 1; }}\n"
            );
            let depth = 6 + self.dice.below(14) as i64;
            let mut open = 0;
            // The ends of the open blocks, the innermost first.
            let mut ends = String::new();
            while open < depth {
                if self.dice.percent(20) {
                    self.out += "s = wrapping_add(s, leaf(n));\n";
                }
                // The call may stand in the last block itself, as a value or in a condition.
                if open + 1 == depth && self.dice.percent(60) {
                    let text = match self.dice.below(4) {
                        0 => format!("if n > 0 && {call} > 0 {{ s = s + 1; }}\n"),
                        1 => format!("if n < 0 || {call} > 0 {{ s = s + 1; }}\n"),
                        2 => format!("s = s + match n {{ 0 => 1, _ => {call} % 1000 }};\n"),
                        _ => format!("while {call} < 0 {{ s = s + 1; }}\n"),
                    };
                    self.out += &text;
                    self.out += &ends;
                    self.out += "s\n}\n";
                    return depth;
                }
                let name = self.name("i");
                let kind = self.dice.below(8);
                let (start, end) = match kind {
                    0 => ("if n > 0 {\n".to_owned(), "}\n"),
                    1 => ("if n < 0 { s = 0; } else {\n".to_owned(), "}\n"),
                    2 => ("match n { -5..0 | ..1 => { s = 2; } _ => {\n".to_owned(), "} }\n"),
                    3 => ("match u { 0 | 0..9 => {\n".to_owned(), "} 5.. => { s = 3; } }\n"),
                    4 => (format!("for {name} in 0..1_i64 {{\n"), "}\n"),
                    5 => (format!("for {name} in u..1 {{\n"), "}\n"),
                    6 => (
                        format!("let mut {name} = 0_i64;\nwhile {name} < 1 {{\n{name} = {name} + 1;\n"),
                        "}\n",
                    ),
                    // The call comes in the last of three steps, two blocks further in.
                    _ => (
                        format!("for {name} in u..3 {{\ns = s + leaf(i64({name}));\nif {name} == 2 {{\n"),
                        "} }\n",
                    ),
                };
                self.out += &start;
                open += if kind == 7 { 2 } else { 1 };
                let behind = if self.dice.percent(25) { "s = wrapping_add(s, leaf(s % 5));\n" } else { "" };
                ends = format!("{behind}{end}{ends}");
            }
            let _ = write!(self.out, "s = s + {call} % 1000;\n{ends}s\n}}\n");
            open
        })
    }
}

/// The functions that each program has in front of the others.
const FIRST: &str = "fn down(k: i64) { if k > 0 { down(k - 1); } }\n\
    fn leaf(n: i64) -> i64 { match n { 1 => 2, _ => if n > 3 { 1 } else { 0 } } }\n";

fn writer(dice: Dice) -> Writer {
    Writer {
        dice,
        out: FIRST.to_owned(),
        done: Vec::new(),
        names: Vec::new(),
        next: 0,
        times: 1,
        cost: 0,
    }
}

/// The calls of recursion `k` with 4,999 to 5,001 open blocks, if `main` makes them one block deep. `deep` is
/// what `recursion` gave.
fn openings(k: usize, deep: [i64; 2]) -> [String; 3] {
    // `r` calls itself until up to 100 blocks are left, and `down` opens those.
    let (mut n, mut open) = (0, 0);
    while open + deep[n % 2] < 4950 {
        open += deep[n % 2];
        n += 1;
    }
    // The block of `main`, that of the last `r`, and that of the last `down`.
    [0, 1, 2].map(|more| format!("r{k}_0({n}, {}, 0)", 4999 + more - 3 - open))
}

/// One recursion for a program of `random.rs`, and its calls as `openings` has them. The names of its functions
/// have a `_`, or are `down` and `leaf`.
pub fn recursion(seed: u64) -> (String, [String; 3]) {
    let mut w = writer(Dice(seed));
    let deep = w.recursion(0);
    (w.out, openings(0, deep))
}

/// The program of a seed, without the function `which`.
pub fn source(seed: u64) -> String {
    let mut w = writer(Dice(seed));
    for _ in 0..8 {
        w.function();
    }
    let mut main = "fn main() {\nlet c = which();\n".to_owned();
    for case in 0..FLOWS {
        // The last functions call the most.
        let k = w.done.len() - 1 - case % 6;
        w.names.clear();
        let params = w.done[k].params.clone();
        let args: Vec<String> = params.iter().map(|&t| w.literal(t)).collect();
        let _ = writeln!(
            main,
            "if c == {case} {{ print(f{k}({})); }}",
            args.join(", ")
        );
    }
    for k in 0..RECURSIONS {
        let deep = w.recursion(k);
        for (more, call) in openings(k, deep).iter().enumerate() {
            let case = FLOWS + 3 * k + more;
            let _ = writeln!(main, "if c == {case} {{ print({call}); }}");
        }
    }
    format!("{}{main}print(\"end\");\n}}\n", w.out)
}

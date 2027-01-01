//! Random programs with texts that are shared, changed, given on, returned early and dropped: for the counts
//! of section 6 of `backend.md`. The interpreter says what has to come. The same seed gives the same program on
//! every system.
//!
//! A program has [`CASES`] cases, each with a function of its own. In a program with an even seed every text is
//! ASCII and every offset is inside, so each of its cases runs to the end, where no object may be left. In one
//! with an odd seed an offset may be wrong, and the case then ends in an error.
//!
//! **The first [`FORMS`] cases of every program are not left to chance.** Each is a form that a random function has
//! too seldom, or never: a variable that changes inside an expression that has read it already, a `return` inside an
//! operand while other texts of the expression are made, and a recursion. Only the texts in them are random, and
//! `main` calls each so often that every place in it is reached. These cases always run to the end.

use std::fmt::Write;

use super::random::Dice;

pub const CASES: usize = 11;

/// The cases with a form of their own, and how often each is called: with the numbers from 0 on.
pub const FORMS: usize = 3;
const CALLS: [u64; FORMS] = [6, 11, 12];

/// How often an op may run in one call, with all the calls in it.
const MOST: u64 = 1500;

const WORDS: [&str; 8] = [
    "",
    "a",
    "b",
    "ab",
    "abc",
    "ba",
    "hello, world",
    "0123456789",
];
const LETTERS: [&str; 3] = ["é", "🦊", "añb"];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Number,
}

struct Writer {
    dice: Dice,
    wrong: bool,
    out: String,
    /// The parameters of the functions that are finished, and what a call costs. Only those are called, so
    /// nothing but the third form is a recursion.
    done: Vec<(Vec<Kind>, u64)>,
    /// What can be read here, and whether it can change.
    names: Vec<(String, Kind, bool)>,
    next: usize,
    times: u64,
    cost: u64,
}

impl Writer {
    fn name(&mut self, start: &str) -> String {
        self.next += 1;
        format!("{start}_{}", self.next)
    }

    fn known(&mut self, kind: Kind, changes: bool) -> Option<String> {
        let all: Vec<&String> = self
            .names
            .iter()
            .filter(|n| n.1 == kind && (n.2 || !changes))
            .map(|n| &n.0)
            .collect();
        (!all.is_empty()).then(|| all[self.dice.below(all.len() as u64) as usize].clone())
    }

    fn constant(&mut self) -> String {
        let word = if self.wrong && self.dice.percent(25) {
            self.dice.pick(&LETTERS)
        } else {
            self.dice.pick(&WORDS)
        };
        format!("\"{word}\"")
    }

    /// A number from 0 on.
    fn number(&mut self) -> String {
        match self.dice.below(4) {
            0 => format!("{}_i64", self.dice.below(6)),
            1 => {
                let s = self.text(0);
                format!("len({s})")
            }
            _ => self.known(Kind::Number, false).expect("a parameter"),
        }
    }

    fn condition(&mut self) -> String {
        let first = match self.dice.below(4) {
            0 => format!("{} < {}", self.number(), self.number()),
            1 => format!("len({}) > {}", self.text(1), self.number()),
            _ => {
                let op = self.dice.pick(&["==", "!=", "<", "<=", ">", ">="]);
                format!("{} {op} {}", self.text(1), self.text(0))
            }
        };
        match self.dice.below(6) {
            0 => format!("({first}) && ({})", self.condition()),
            1 => format!("({first}) || ({})", self.condition()),
            _ => first,
        }
    }

    /// A text, with up to `depth` more inside it.
    fn text(&mut self, depth: usize) -> String {
        if depth == 0 || self.dice.percent(20) {
            return if self.dice.percent(20) {
                self.constant()
            } else {
                self.known(Kind::Text, false).expect("a parameter")
            };
        }
        match self.dice.below(10) {
            0..=3 => format!("({} + {})", self.text(depth - 1), self.text(depth - 1)),
            4 | 5 => self.slice(),
            6 | 7 => self.call(depth),
            8 => {
                let test = self.condition();
                let (a, b) = (self.text(depth - 1), self.text(depth - 1));
                format!("(if {test} {{ {a} }} else {{ {b} }})")
            }
            _ => {
                let of = self.text(depth - 1);
                let (a, b, c) = (
                    self.text(depth - 1),
                    self.text(depth - 1),
                    self.text(depth - 1),
                );
                format!("(match {of} {{ \"\" | \"ab\" => {a}, \"a\" => {b}, _ => {c} }})")
            }
        }
    }

    fn slice(&mut self) -> String {
        let s = self.known(Kind::Text, false).expect("a parameter");
        let n = self.number();
        let at = if self.wrong && self.dice.percent(10) {
            n
        } else {
            format!("{n} % (len({s}) + 1)")
        };
        match self.dice.below(3) {
            0 => format!("{s}[{at}..]"),
            1 => format!("{s}[..{at}]"),
            _ => format!("{s}[{at}..len({s})]"),
        }
    }

    fn call(&mut self, depth: usize) -> String {
        let times = self.times;
        let all: Vec<usize> = (0..self.done.len())
            .filter(|&f| times * self.done[f].1 < MOST)
            .collect();
        if all.is_empty() {
            return format!("cut({})", self.text(depth - 1));
        }
        let f = all[self.dice.below(all.len() as u64) as usize];
        self.cost += times * self.done[f].1;
        let args: Vec<String> = (self.done[f].0.clone().into_iter())
            .map(|kind| match kind {
                Kind::Text => self.text(depth - 1),
                Kind::Number => self.number(),
            })
            .collect();
        format!("f{f}({})", args.join(", "))
    }

    fn block(&mut self, indent: usize, depth: usize) {
        let known = self.names.len();
        for _ in 0..1 + self.dice.below(3) {
            self.statement(indent, depth);
        }
        self.names.truncate(known);
    }

    fn statement(&mut self, indent: usize, depth: usize) {
        self.cost += self.times;
        let pad = "    ".repeat(indent);
        match self.dice.below(if depth == 0 { 6 } else { 11 }) {
            0 | 1 => {
                let value = self.text(2);
                let name = self.name("s");
                let changes = self.dice.percent(60);
                let word = if changes { "let mut" } else { "let" };
                writeln!(self.out, "{pad}{word} {name} = cut({value});").unwrap();
                self.names.push((name, Kind::Text, changes));
            }
            2 | 3 => {
                let value = self.text(2);
                if let Some(name) = self.known(Kind::Text, true) {
                    // Without `cut`, a move of the variable into its own new value stands out.
                    let grows = self.times == 1 && self.dice.percent(50);
                    let value = if grows {
                        value
                    } else {
                        format!("cut({value})")
                    };
                    writeln!(self.out, "{pad}{name} = {value};").unwrap();
                }
            }
            4 => {
                let (a, n) = (self.text(1), self.number());
                writeln!(self.out, "{pad}print({a}, {n});").unwrap();
            }
            5 => {
                // Nobody reads it.
                let value = self.text(2);
                writeln!(self.out, "{pad}{value};").unwrap();
            }
            6 | 7 => {
                let test = self.condition();
                writeln!(self.out, "{pad}if {test} {{").unwrap();
                self.block(indent + 1, depth - 1);
                if self.dice.percent(25) {
                    let value = self.text(1);
                    writeln!(self.out, "{pad}    return cut({value});").unwrap();
                }
                if self.dice.percent(60) {
                    writeln!(self.out, "{pad}}} else {{").unwrap();
                    self.block(indent + 1, depth - 1);
                }
                writeln!(self.out, "{pad}}}").unwrap();
            }
            8 => {
                let of = self.text(1);
                writeln!(self.out, "{pad}match {of} {{").unwrap();
                for pattern in ["\"ab\" | \"b\"", "\"\"", "_"] {
                    writeln!(self.out, "{pad}    {pattern} => {{").unwrap();
                    self.block(indent + 2, depth - 1);
                    writeln!(self.out, "{pad}    }}").unwrap();
                }
                writeln!(self.out, "{pad}}}").unwrap();
            }
            9 => {
                let (n, item) = (self.number(), self.name("i"));
                writeln!(self.out, "{pad}for {item} in 0_i64..{n} % 4 {{").unwrap();
                self.looped(indent, depth, item);
                writeln!(self.out, "{pad}}}").unwrap();
            }
            _ => {
                let i = self.name("i");
                let test = self.condition();
                writeln!(self.out, "{pad}let mut {i} = 0_i64;").unwrap();
                writeln!(self.out, "{pad}while {i} < 3 && ({test}) {{").unwrap();
                writeln!(self.out, "{pad}    {i} = {i} + 1;").unwrap();
                self.looped(indent, depth, i);
                writeln!(self.out, "{pad}}}").unwrap();
            }
        }
    }

    fn looped(&mut self, indent: usize, depth: usize, item: String) {
        let known = self.names.len();
        self.times *= 3;
        self.names.push((item, Kind::Number, false));
        self.block(indent + 1, depth - 1);
        self.names.truncate(known);
        self.times /= 3;
    }

    /// The start of a form: two texts and a number, and in `s` a text that somebody counts.
    fn form(&mut self, f: usize, times: u64) {
        let start = [("START", Kind::Text), ("MADE", Kind::Text)];
        let params = [("a", Kind::Text), ("b", Kind::Text), ("n", Kind::Number)];
        self.names = (start.iter().chain(&params))
            .map(|&(name, kind)| (name.to_owned(), kind, false))
            .collect();
        (self.times, self.cost) = (times, 40 * times);
        writeln!(self.out, "\nfn f{f}(a: str, b: str, n: i64) -> str {{").unwrap();
    }

    fn formed(&mut self, f: usize, end: &str) {
        writeln!(self.out, "    {end}\n}}").unwrap();
        let kinds = vec![Kind::Text, Kind::Text, Kind::Number];
        self.done.push((kinds, self.cost));
        assert_eq!(f + 1, self.done.len());
    }

    /// A variable that changes in the middle of an expression that has read it: in an operand of `+`, an argument, a
    /// comparison, a `match`, the bounds of a slice, and all of that also in a loop inside or around it.
    fn changes_inside(&mut self, f: usize) {
        self.form(f, 1);
        let first = self.text(1);
        writeln!(self.out, "    let mut s = cut(a + {first});").unwrap();
        self.names.push(("s".to_owned(), Kind::Text, false));
        // Every second call changes it, in each of the places.
        let change = |w: &mut Self, test: &str| {
            let (more, other) = (w.text(1), w.text(1));
            format!("(if {test} {{ s = cut(s + {more}); s }} else {{ {other} }})")
        };
        let even = "n % 2 == 0";
        for _ in 0..2 {
            let side = change(self, even);
            writeln!(self.out, "    print(s + {side}, s);").unwrap();
            let (side, last) = (change(self, even), self.text(1));
            writeln!(self.out, "    print(three(s, {side}, {last}), s);").unwrap();
            let (side, op) = (change(self, even), self.dice.pick(&["==", "!=", "<", ">="]));
            writeln!(self.out, "    print(s {op} {side}, s);").unwrap();
            // The matched text is in `s` too, and each arm puts another one there.
            let (one, two) = (self.text(1), self.text(1));
            writeln!(
                self.out,
                "    print(s + (match s {{ \"ab\" | \"\" => {{ s = cut({one} + s); s }}, _ => {{ s = cut(s + {two}); s }} }}), s);"
            )
            .unwrap();
            let more = self.text(1);
            writeln!(self.out, "    let size = len(s);").unwrap();
            writeln!(
                self.out,
                "    print(s[(if {even} {{ s = cut(s + {more}); size / 2 }} else {{ 0 }})..size], s);"
            )
            .unwrap();
            let more = self.text(1);
            writeln!(
                self.out,
                "    print(s + (if {even} {{ for i in 0..3 {{ s = cut(s + {more}); }} s }} else {{ s }}), s);"
            )
            .unwrap();
        }
        self.times = 3;
        writeln!(self.out, "    for i in 0..3 {{").unwrap();
        let side = change(self, "i == n % 3");
        writeln!(self.out, "        s = cut(s + {side} + s);\n    }}").unwrap();
        writeln!(self.out, "    let mut i = 0;\n    while i < 3 {{").unwrap();
        let side = change(self, "i == n % 3");
        writeln!(
            self.out,
            "        s = cut(three(s, {side}, s));\n        i = i + 1;\n    }}"
        )
        .unwrap();
        self.formed(f, "s");
    }

    /// A `return` inside an argument or an operand, while other texts of that expression are made already. The
    /// number says which of them returns, and with the last numbers none does.
    fn returns_inside(&mut self, f: usize) {
        self.form(f, 1);
        let first = self.text(1);
        writeln!(self.out, "    let mut s = cut(a + {first});").unwrap();
        self.names.push(("s".to_owned(), Kind::Text, false));
        for k in 0..9 {
            let (one, two) = (self.text(1), self.text(1));
            // With `+`, so that this is a text that only the expression holds.
            let made = format!("({one} + {two})");
            let (given, other) = (self.text(1), self.text(1));
            let test = format!("if n == {k}");
            let leaves = format!("{test} {{ return cut({given}); }}");
            let side = format!("({leaves} else {{ {other} }})");
            let line = match k {
                0 => format!("s = cut(three({made}, {side}, b));"),
                1 => format!("s = cut({made} + {side});"),
                2 => format!("print({made} < {side});"),
                3 => format!("print({made} == {side}, s);"),
                4 => format!(
                    "s = cut({made} + (if n >= 0 {{ for i in 0..3 {{ if i == 1 {{ {leaves} }} }} {other} }} else {{ b }}));"
                ),
                5 => format!(
                    "s = cut(three({made}, a, (if n >= 0 {{ let mut i = 0; while i < 3 {{ i = i + 1; if i == 2 {{ {leaves} }} }} {other} }} else {{ b }})));"
                ),
                6 => {
                    let of = self.text(1);
                    format!(
                        "s = cut({made} + (match {of} {{ \"\" | \"ab\" => {side}, _ => {{ {leaves} s }} }}));"
                    )
                }
                7 => format!("s = cut(three({made}, a, three(s + b, s, {side})));"),
                _ => format!(
                    "for i in 0..2 {{ s = cut({made} + (if i == 1 {{ {leaves} {other} }} else {{ s }})); }}"
                ),
            };
            writeln!(self.out, "    {line}").unwrap();
        }
        self.formed(f, "s");
    }

    /// A recursion that makes its text on the way down, on the way up, and on both, with a `return` in the middle.
    fn recursion(&mut self, f: usize) {
        self.form(f, 30);
        // Another function may call this one with any number.
        writeln!(self.out, "    if n > 11 {{ return f{f}(a, b, n % 12); }}").unwrap();
        let (end, first) = (self.text(1), self.text(1));
        writeln!(self.out, "    if n <= 0 {{ return cut({end}); }}").unwrap();
        writeln!(self.out, "    let s = cut(a + {first});").unwrap();
        self.names.push(("s".to_owned(), Kind::Text, false));
        let (one, two, three) = (self.text(1), self.text(1), self.text(1));
        let (middle, other) = (self.text(1), self.text(1));
        writeln!(
            self.out,
            "    match n % 4 {{
        0 => f{f}(cut(s + {one}), b, n - 1),
        1 => cut(a + f{f}(a, {two}, n - 1) + s),
        2 => cut(f{f}(cut(s + {three}), s, n - 1) + a + s),
        _ => {{
            let r = f{f}(s, a, n - 1);
            if n == 3 {{ return cut(r + {middle}); }}
            cut(three(r, if n == 7 {{ return cut(r + s); }} else {{ {other} }}, f{f}(r, s, n - 2)))
        }}"
        )
        .unwrap();
        self.formed(f, "}");
    }

    fn function(&mut self, f: usize) {
        self.names = vec![
            ("START".to_owned(), Kind::Text, false),
            ("MADE".to_owned(), Kind::Text, false),
        ];
        let mut kinds = vec![Kind::Text, Kind::Number];
        for _ in 0..self.dice.below(3) {
            kinds.push(if self.dice.percent(70) {
                Kind::Text
            } else {
                Kind::Number
            });
        }
        let mut params = Vec::new();
        for &kind in &kinds {
            let (start, ty) = match kind {
                Kind::Text => ("p", "str"),
                Kind::Number => ("n", "i64"),
            };
            let name = self.name(start);
            params.push(format!("{name}: {ty}"));
            self.names.push((name, kind, false));
        }
        (self.times, self.cost) = (1, 1);
        writeln!(self.out, "\nfn f{f}({}) -> str {{", params.join(", ")).unwrap();
        for _ in 0..3 + self.dice.below(4) {
            self.statement(1, 2);
        }
        let value = self.text(2);
        writeln!(self.out, "    cut({value})\n}}").unwrap();
        self.done.push((kinds, self.cost));
    }
}

/// The program of a seed, but for `fn which`.
pub fn source(seed: u64) -> String {
    let mut w = Writer {
        dice: Dice(seed),
        wrong: false,
        out: "let START = \"start\";\nlet MADE = START + \"ed\";\n\n\
              fn cut(s: str) -> str { if len(s) > 60 { s[..40] } else { s } }\n\
              fn three(a: str, b: str, c: str) -> str { a + b + c }\n"
            .to_owned(),
        done: Vec::new(),
        names: Vec::new(),
        next: 0,
        times: 1,
        cost: 0,
    };
    w.changes_inside(0);
    w.returns_inside(1);
    w.recursion(2);
    w.wrong = seed % 2 == 1;
    for f in FORMS..CASES {
        w.function(f);
    }
    w.out += "\nfn main() {\n    match which() {\n";
    // Each offset in the forms has to be inside.
    w.wrong = false;
    for (f, calls) in CALLS.iter().enumerate() {
        let (a, b) = (w.constant(), w.constant());
        writeln!(
            w.out,
            "        {f} => {{ for n in 0..{calls} {{ print(f{f}(cut({a} + MADE), {b}, n)); }} }}"
        )
        .unwrap();
    }
    w.wrong = seed % 2 == 1;
    for f in FORMS..CASES {
        let args: Vec<String> = (w.done[f].0.clone().into_iter())
            .map(|kind| match kind {
                Kind::Text if w.dice.percent(50) => format!("cut({} + MADE)", w.constant()),
                Kind::Text => w.constant(),
                Kind::Number => w.dice.below(9).to_string(),
            })
            .collect();
        let pattern = if f + 1 == CASES {
            "_".to_owned()
        } else {
            f.to_string()
        };
        writeln!(
            w.out,
            "        {pattern} => print(f{f}({})),",
            args.join(", ")
        )
        .unwrap();
    }
    w.out += "    }\n    print(MADE);\n}\n";
    w.out
}

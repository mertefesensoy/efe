//! Random programs with texts that are shared, changed, given on, returned early and dropped: for the counts
//! of section 6 of `backend.md`. The interpreter says what has to come. The same seed gives the same program on
//! every system.
//!
//! A program has [`CASES`] cases, each with a function of its own. In a program with an even seed every text is
//! ASCII and every offset is inside, so each of its cases runs to the end, where no object may be left. In one
//! with an odd seed an offset may be wrong, and the case then ends in an error.

use std::fmt::Write;

use super::random::Dice;

pub const CASES: usize = 8;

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
    /// nothing here is a recursion.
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
        wrong: seed % 2 == 1,
        out: "let START = \"start\";\nlet MADE = START + \"ed\";\n\n\
              fn cut(s: str) -> str { if len(s) > 60 { s[..40] } else { s } }\n"
            .to_owned(),
        done: Vec::new(),
        names: Vec::new(),
        next: 0,
        times: 1,
        cost: 0,
    };
    for f in 0..CASES {
        w.function(f);
    }
    w.out += "\nfn main() {\n    match which() {\n";
    for f in 0..CASES {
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

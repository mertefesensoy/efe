//! Programs for numbers without a type, made from tables like those of `whole.rs`: Rust says in 128
//! bits what has to come, and the interpreter says it too.
//!
//! A `match` over the number of an edge gives such a number, so only the running program knows it.
//! The checker folds what it can see, and would refuse a constant that has no result.

use std::fmt::Write;

use super::flow::{STEPS, refused};
use super::random::Dice;
use super::whole::{Cases, Stop, TYPES, Type, main, not_converted, off};

const HALF: i128 = 1 << 63;
/// The numbers without a type, as a type of their own.
const WEAK: Type = Type {
    name: "weak",
    low: -HALF,
    high: 2 * HALF - 1,
};

/// `match i { … }` with every one of `edges`. In a `let` its number would get a type.
fn choice(i: &str, edges: &[i128]) -> String {
    let (last, first) = edges.split_last().expect("an edge");
    let mut out = format!("match {i} {{ ");
    for (i, v) in first.iter().enumerate() {
        let _ = write!(out, "{i} => {v}, ");
    }
    out + &format!("_ => {last} }}")
}

/// Each number at the limits of a type, and beside them, into each type.
pub fn conversions() -> Cases {
    let mut out = Cases::new("weak_conversions");
    let mut all = vec![-2, -1, 0, 1, 2];
    for t in TYPES {
        for limit in [t.low, t.high] {
            all.extend([limit - 1, limit, limit + 1]);
        }
        // Numbers whose low bits are one of the type.
        all.extend([(1 << 32) + t.low, (1 << 32) + 5]);
    }
    let edges = WEAK.of(&all);
    let a = choice("i", &edges);
    out.source += "fn to(k: i64, i: i64) {\n    print(";
    out.source += &format!("{a});\n");
    let mut each = String::new();
    for (k, t) in TYPES.iter().enumerate() {
        let name = t.name;
        let _ = writeln!(
            out.source,
            "    if k == {k} {{ print(\"{name}\", {name}({a})); }}"
        );
        let fits = |v: i128| name == "bool" || t.has(v);
        // The edges are in order, so those that fit are a range of them.
        let from = edges.iter().position(|&v| fits(v)).expect("an edge");
        let to = edges.iter().rposition(|&v| fits(v)).expect("an edge") + 1;
        let _ = writeln!(each, "        for i in {from}..{to} {{ to({k}, i); }}");
        for (i, &v) in edges.iter().enumerate() {
            if fits(v) {
                let got = if name == "bool" {
                    i128::from(v != 0)
                } else {
                    v
                };
                let _ = writeln!(out.fits, "{v}\n{name} {}", t.text(got));
            } else {
                out.stops.push(Stop {
                    case: 100 * i + 10 + k,
                    group: name.to_owned(),
                    off: off(*t, v),
                    why: not_converted(v, *t),
                });
            }
        }
    }
    out.source += "}\n";
    out.source += &main(&each, "    to(n % 10, n / 100);\n");
    out
}

const I64: Type = TYPES[6];
const U64: Type = TYPES[8];
const NO_TYPE: &str = "no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable";

/// What an op gives: a number, or an error as the first line, a `|` and the hint.
type Outcome = Result<i128, String>;

/// `r` as a result of `op`. An error names `i64` below 0, and else `u64`.
fn fitting(op: &str, r: i128) -> Outcome {
    if WEAK.has(r) {
        return Ok(r);
    }
    let t = if r < 0 { I64 } else { U64 };
    let (name, low, high) = (t.name, t.low, t.high);
    Err(format!(
        "`{op}` overflows `{name}`: {r} is outside {low} to {high}|{NO_TYPE}"
    ))
}

/// The same if 128 bits hold `r`. Without it the error shows the sides, and names `i64`.
fn wide(op: &str, a: i128, b: i128, r: Option<i128>) -> Outcome {
    let (low, high) = (I64.low, I64.high);
    r.map_or_else(
        || {
            Err(format!(
                "`{a} {op} {b}` overflows `i64`, which holds {low} to {high}|{NO_TYPE}"
            ))
        },
        |r| fitting(op, r),
    )
}

fn power(a: i128, b: i128) -> Outcome {
    if b < 0 {
        return Err(format!(
            "an integer can't be raised to a negative power: {a} ** {b}|convert to a float first, as in `f32(x) ** -1.0`"
        ));
    }
    let exact = match a {
        0 | 1 => Some(if b == 0 { 1 } else { a }),
        -1 => Some(if b % 2 == 0 { 1 } else { -1 }),
        _ => u32::try_from(b).ok().and_then(|n| a.checked_pow(n)),
    };
    wide("**", a, b, exact)
}

/// A shift in the type of the left side: `i64` if that holds it, and else `u64`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn shift(left: bool, a: i128, b: i128) -> Outcome {
    if b < 0 {
        return Err(format!("a shift count can't be negative: {b}|"));
    }
    let signed = I64.has(a);
    if b > 63 {
        let name = if signed { "i64" } else { "u64" };
        return Err(format!(
            "shift count {b} is out of range for `{name}`, which has 64 bits: it must be 0 to 63|"
        ));
    }
    Ok(match (left, signed) {
        (true, true) => i128::from((a as i64) << b),
        (true, false) => i128::from((a as u64) << b),
        (false, _) => a >> b,
    })
}

const OPS: [&str; 13] = [
    "+", "-", "*", "/", "%", "**", "&", "|", "^", "<<", ">>", "neg", "abs",
];

fn outcome(op: &str, a: i128, b: i128) -> Outcome {
    match op {
        "+" => fitting(op, a + b),
        "-" => fitting(op, a - b),
        "*" => wide(op, a, b, a.checked_mul(b)),
        "/" | "%" if b == 0 => {
            let what = if op == "/" { "division" } else { "remainder" };
            Err(format!("integer {what} by zero: {a} {op} 0|"))
        }
        "/" => fitting(op, a / b),
        "%" => fitting(op, a % b),
        "**" => power(a, b),
        "&" => fitting(op, a & b),
        "|" => fitting(op, a | b),
        "^" => fitting(op, a ^ b),
        "<<" => shift(true, a, b),
        ">>" => shift(false, a, b),
        "neg" => fitting("-", -a),
        _ => Ok(a.abs()),
    }
}

/// Every op on every pair of numbers at the limits of `i64` and `u64`, and of some between.
pub fn arithmetic() -> Cases {
    let mut out = Cases::new("weak_arithmetic");
    let edges = WEAK.of(&[
        -HALF,
        -HALF + 1,
        -(1 << 32),
        // Its square is above 2^63, and so is that of the opposite.
        -3_037_000_500,
        -3,
        -2,
        -1,
        0,
        1,
        2,
        3,
        10,
        62,
        63,
        64,
        127,
        1 << 32,
        (1 << 32) - 1,
        3_037_000_500,
        HALF - 1,
        HALF,
        HALF + 1,
        2 * HALF - 2,
        2 * HALF - 1,
    ]);
    // The arms are globals, since the checker would fold constants. In a `let` they would get a type, so
    // each op has both numbers in itself.
    let arms = |i: &str| {
        let arms: Vec<String> = (0..edges.len()).map(|k| format!("{k} => E{k}")).collect();
        format!("(match {i} {{ {}, _ => E0 }})", arms.join(", "))
    };
    let (left, right) = (arms("i"), arms("j"));
    out.source += &globals(&edges);
    let _ = write!(
        out.source,
        "fn op(k: i64, i: i64, j: i64) {{\n    print({left}, {right});\n"
    );
    let mut stops = Vec::new();
    for (k, op) in OPS.iter().enumerate() {
        let code = match *op {
            "neg" => format!("-{left}"),
            "abs" => format!("abs({left})"),
            _ => format!("{left} {op} {right}"),
        };
        let _ = writeln!(out.source, "    if k == {k} {{ print(\"{op}\", {code}); }}");
        for (i, &a) in edges.iter().enumerate() {
            for (j, &b) in edges.iter().enumerate() {
                match outcome(op, a, b) {
                    Ok(r) => {
                        let _ = writeln!(out.fits, "{a} {b}\n{op} {r}");
                    }
                    Err(why) => {
                        let case = k * 10000 + i * 100 + j;
                        stops.push(case.to_string());
                        let start: String =
                            why.chars().take(20).filter(|c| c.is_alphabetic()).collect();
                        let which = if why.contains("`u64`:") || why.contains("for `u64`") {
                            "u64"
                        } else {
                            ""
                        };
                        out.stops.push(Stop {
                            case: case + 1,
                            group: format!("{op} {start} {which}"),
                            off: a.checked_add(b).expect("two small numbers"),
                            why,
                        });
                    }
                }
            }
        }
    }
    let compared: Vec<String> = ["==", "!=", "<", ">", "<=", ">="]
        .iter()
        .map(|op| format!("{left} {op} {right}"))
        .collect();
    let _ = writeln!(
        out.source,
        "    if k == 13 {{ print({}, !{left}); }}\n}}",
        compared.join(", ")
    );
    for &a in &edges {
        for &b in &edges {
            let not = if I64.has(a) { !a } else { U64.high - a };
            let _ = writeln!(
                out.fits,
                "{a} {b}\n{} {} {} {} {} {} {not}",
                a == b,
                a != b,
                a < b,
                a > b,
                a <= b,
                a >= b
            );
        }
    }
    let _ = writeln!(
        out.source,
        "fn fits(n: i64) -> bool {{ match n {{ {} => false, _ => true }} }}",
        stops.join(" | ")
    );
    let count = edges.len();
    out.source += &main(
        &format!(
            "        for k in 0..14 {{ for i in 0..{count} {{ for j in 0..{count} {{\n            if fits(k * 10000 + i * 100 + j) {{ op(k, i, j); }}\n        }} }} }}\n"
        ),
        "    let m = n - 1;\n    op(m / 10000, m / 100 % 100, m % 100);\n",
    );
    out
}

/// `let E0 = if yes(1) { … } else { 1 };` and so on, for numbers that only the running program knows.
fn globals(numbers: &[i128]) -> String {
    let mut out = "fn yes(n: i64) -> bool { n > 0 }\n".to_owned();
    for (k, v) in numbers.iter().enumerate() {
        let _ = writeln!(out, "let E{k} = if yes(1) {{ {v} }} else {{ 1 }};");
    }
    out
}

/// `match` on every edge and the numbers beside each pattern, and `for` over ranges with one or two bounds
/// without a type. The other one is of each of `types`.
pub fn flow(types: &[Type]) -> Cases {
    let mut out = Cases::new("weak_flow");
    let mut all = String::new();
    // Three numbers that cut all of them into quarters. The last quarter starts above 2^63 - 1.
    let [a, b, c] = [1, 2, 3].map(|k| WEAK.low + (WEAK.high - WEAK.low) / 4 * k);
    let arms = [
        vec![(WEAK.low, WEAK.low + 1), (a, a + 1)],
        vec![(WEAK.low, a - 1)],
        vec![(-1, 0), (0, 3)],
        vec![(HALF, HALF + 1), (WEAK.high, WEAK.high + 1)],
        vec![(HALF - 1, HALF + 2)],
        vec![(c, WEAK.high + 1), (b, b + 5)],
    ];
    let mut numbers = vec![5];
    for &(from, to) in arms.iter().flatten() {
        numbers.extend([from - 1, from, from + 1, to - 1, to, to + 1]);
    }
    let edges = WEAK.of(&numbers);
    out.source += &globals(&edges);
    out.source += "fn arm(i: i64) -> i64 { match (match i { ";
    for k in 0..edges.len() {
        let _ = write!(out.source, "{k} => E{k}, ");
    }
    out.source += "_ => E0 }) { ";
    for (k, arm) in arms.iter().enumerate() {
        let texts: Vec<String> = arm
            .iter()
            .map(|&(from, to)| {
                if to == from + 1 {
                    from.to_string()
                } else if from == WEAK.low {
                    format!("..{to}")
                } else if to > WEAK.high {
                    format!("{from}..")
                } else {
                    format!("{from}..{to}")
                }
            })
            .collect();
        let _ = write!(out.source, "{} => {k}, ", texts.join(" | "));
    }
    out.source += "_ => 9 } }\n";
    let _ = writeln!(
        all,
        "        for i in 0..{} {{ print(arm(i)); }}",
        edges.len()
    );
    for &x in &edges {
        let arm = arms
            .iter()
            .position(|arm| arm.iter().any(|p| p.0 <= x && x < p.1));
        let _ = writeln!(out.fits, "{}", arm.unwrap_or(9));
    }

    // The bounds of loops: those that are near a limit of `i64`, which the variable is, or of the other type.
    let place = |v: i128| edges.iter().position(|&e| e == v).map(|k| format!("E{k}"));
    let mut loops: Vec<(String, i128, i128, String, String, String)> = Vec::new();
    for &from in &edges {
        for &to in &edges {
            let near = to - from;
            if (-1..=3).contains(&near) || [WEAK.low, WEAK.high].contains(&to) {
                let names = (place(from).expect("an edge"), place(to).expect("an edge"));
                loops.push((String::new(), from, to, names.0, names.1, String::new()));
            }
        }
    }
    for &t in types {
        for &e in &edges {
            let name = place(e).expect("an edge");
            for other in t.of(&[e - 1, e, e + 1, e + 2, 0, t.low, t.high]) {
                let of = format!("x: {}", t.name);
                loops.push((
                    of.clone(),
                    e,
                    other,
                    name.clone(),
                    "x".into(),
                    other.to_string(),
                ));
                loops.push((of, other, e, "x".into(), name.clone(), other.to_string()));
            }
        }
    }
    let mut one = String::new();
    // One function for each pair of bounds as they are written.
    let mut functions: Vec<String> = Vec::new();
    for (n, (of, from, to, low, high, x)) in loops.into_iter().enumerate() {
        let function = format!(
            "({of}) {{ let r = {low}..{high}; print(r); let mut n = 0_i64; for i in r {{ print(i); n = n + 1; if n == {STEPS} {{ return; }} }} }}"
        );
        let k = functions
            .iter()
            .position(|f| *f == function)
            .unwrap_or_else(|| {
                functions.push(function);
                functions.len() - 1
            });
        let call = format!("over_{k}({x});");
        if let Some((which, v, why)) = refused(I64, from, to) {
            let case = n + 1;
            let _ = writeln!(one, "    if n == {case} {{ {call} }}");
            out.stops.push(Stop {
                case,
                group: format!("{of} {which} {}", low == "x"),
                off: off(I64, v),
                why,
            });
        } else {
            let _ = writeln!(all, "        {call}");
            let _ = writeln!(out.fits, "{from}..{to}");
            for i in (from..to).take(STEPS) {
                let _ = writeln!(out.fits, "{i}");
            }
        }
    }
    for (k, function) in functions.iter().enumerate() {
        let _ = writeln!(out.source, "fn over_{k}{function}");
    }
    out.source += &main(&all, &one);
    out
}

// ----- Random programs -----

/// How many cases a random program has. In each one a global and a function may fail.
pub const RANDOM_CASES: usize = 16;

/// Writes random expressions without a type. **No op has two constants,** since the checker would compute
/// it, and refuse one that has no result. What an expression gives isn't known here.
struct Writer {
    dice: Dice,
    /// How many of the globals `G0` and so on may be read.
    globals: usize,
}

impl Writer {
    fn global(&mut self) -> String {
        format!("G{}", self.dice.below(self.globals as u64))
    }

    /// A number near a limit, or a small one.
    fn number(&mut self) -> i128 {
        let near = i128::from(self.dice.below(4));
        let shift = self.dice.below(65);
        let n = match self.dice.below(8) {
            0 => WEAK.low + near,
            1 => WEAK.high - near,
            2 => HALF + near - 2,
            3 => (1 << shift) + near - 2,
            4 => near - (1 << shift),
            _ => i128::from(self.dice.below(40)) - 12,
        };
        n.clamp(WEAK.low, WEAK.high)
    }

    fn condition(&mut self, depth: u64) -> String {
        let op = self.dice.pick(&["==", "!=", "<", ">", "<=", ">="]);
        let left = self.expression(depth);
        let right = self.right(depth);
        format!("{left} {op} {right}")
    }

    /// A right side: also a constant.
    fn right(&mut self, depth: u64) -> String {
        if self.dice.percent(25) {
            let n = self.number();
            return if n < 0 {
                format!("({n})")
            } else {
                n.to_string()
            };
        }
        self.expression(depth)
    }

    fn expression(&mut self, depth: u64) -> String {
        if depth == 0 || self.dice.percent(12) {
            return self.global();
        }
        let depth = depth - 1;
        let left = self.expression(depth);
        match self.dice.below(20) {
            0..=6 => {
                let op = self.dice.pick(&["+", "-", "*", "&", "|", "^"]);
                let right = self.right(depth);
                format!("({left} {op} {right})")
            }
            7..=9 => {
                let op = self.dice.pick(&["/", "%"]);
                let right = self.expression(depth);
                let odd = if self.dice.percent(70) { " | 1" } else { "" };
                format!("({left} {op} ({right}{odd}))")
            }
            10 | 11 => {
                // Mostly a power that fits, and a count that is one.
                let right = self.expression(depth);
                if self.dice.percent(80) {
                    format!("(({left} % 50) ** (abs({right}) % 9))")
                } else {
                    format!("({left} ** {right})")
                }
            }
            12..=14 => {
                let op = self.dice.pick(&["<<", ">>"]);
                let right = self.expression(depth);
                if self.dice.percent(85) {
                    format!("({left} {op} (abs({right}) % 64))")
                } else {
                    format!("({left} {op} {right})")
                }
            }
            15 => format!("(-{left})"),
            16 => format!("(!{left})"),
            17 => format!("abs({left})"),
            18 => {
                let (c, right) = (self.condition(depth), self.expression(depth));
                format!("(if {c} {{ {left} }} else {{ {right} }})")
            }
            _ => {
                let value = self.expression(depth);
                let at = self.number().min(WEAK.high - 9);
                let (one, other) = (self.expression(depth), self.expression(depth));
                format!(
                    "(match {value} {{ {at} => {left}, {}..{} => {one}, _ => {other} }})",
                    at + 1,
                    at + 9
                )
            }
        }
    }

    /// The statements of one case.
    fn statements(&mut self, out: &mut String) {
        for _ in 0..2 + self.dice.below(3) {
            let t = TYPES[self.dice.below(10) as usize].name;
            let e = self.expression(3);
            let _ = match self.dice.below(8) {
                0..=2 => {
                    let other = self.expression(2);
                    writeln!(out, "    print({e}, {other});")
                }
                3 => writeln!(out, "    print({t}({e}));"),
                4 => {
                    // Beside `x`, a constant inside of `e` would have to fit its type.
                    let op = self.dice.pick(&["+", "-", "*", "/", "==", "<<", ">>"]);
                    let right = if op.len() == 2 && op != "==" {
                        e
                    } else {
                        self.global()
                    };
                    writeln!(out, "    print(x {op} {right});")
                }
                5 => {
                    let c = self.condition(2);
                    writeln!(
                        out,
                        "    if {c} {{ print(\"yes\"); }} else {{ print({e}); }}"
                    )
                }
                6 => {
                    let g = self.global();
                    writeln!(
                        out,
                        "    print({g} {} x);",
                        self.dice.pick(&["..", "<<", ">>"])
                    )
                }
                _ => {
                    let (a, b) = (self.global(), self.global());
                    let (from, to) = match self.dice.below(4) {
                        0 => (a.clone(), format!("{a} + 2")),
                        1 => (format!("{a} % 4"), format!("{b} % 7")),
                        2 => (a, "x".to_owned()),
                        _ => (a, b),
                    };
                    writeln!(
                        out,
                        "    let r = {from}..{to};\n    print(r);\n    let mut n = 0_i64;\n    for i in r {{ print(i); n = n + 1; if n == 3 {{ return; }} }}"
                    )
                }
            };
        }
    }
}

/// The program of a seed, without the function `which`.
pub fn source(seed: u64) -> String {
    let mut w = Writer {
        dice: Dice(seed),
        globals: 0,
    };
    let mut out = "fn yes(n: i64) -> bool { n > 0 }\n".to_owned();
    for k in 0..6 {
        let n = w.number();
        let _ = writeln!(out, "let G{k} = if yes(1) {{ {n} }} else {{ 1 }};");
    }
    w.globals = 6;
    // Each of these gets a number of an expression in one case, and else one that it had.
    for k in 6..14 {
        let (e, g) = (w.expression(3), w.global());
        let _ = writeln!(
            out,
            "let G{k} = if which() % 8 == {} {{ {e} }} else {{ {g} }};",
            k - 6
        );
        w.globals = k + 1;
    }
    let mut main =
        "fn main() {\n    let c = which();\n    print(G6, G7, G8, G9, G10, G11, G12, G13);\n"
            .to_owned();
    for case in 0..RANDOM_CASES {
        let t = TYPES[w.dice.below(9) as usize];
        let _ = writeln!(out, "fn f{case}(x: {}) {{", t.name);
        w.statements(&mut out);
        out += "}\n";
        let x = w.dice.pick(&["1", "3", "7"]);
        let _ = writeln!(main, "    if c == {case} {{ f{case}({x}); }}");
    }
    out + &main + "    print(\"end\");\n}\n"
}

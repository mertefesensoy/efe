//! Programs for numbers without a type, made from tables like those of `whole.rs`: Rust says in 128
//! bits what has to come, and the interpreter says it too.
//!
//! A `match` over the number of an edge gives such a number, so only the running program knows it.
//! The checker folds what it can see, and would refuse a constant that has no result.

use std::fmt::Write;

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
    for (k, v) in edges.iter().enumerate() {
        let _ = writeln!(out.source, "let E{k} = if yes(1) {{ {v} }} else {{ 1 }};");
    }
    let _ = write!(
        out.source,
        "fn yes(n: i64) -> bool {{ n > 0 }}\nfn op(k: i64, i: i64, j: i64) {{\n    print({left}, {right});\n"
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

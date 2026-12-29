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

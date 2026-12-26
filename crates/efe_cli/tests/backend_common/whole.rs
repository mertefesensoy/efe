//! Programs for the whole types of increment 2, made from tables, with what they have to print.
//! Rust computes that in 128 bits, so a mistake that the backend and the interpreter shared
//! would show too.
//!
//! Each program has cases, like `numbers.efe`: case 0 prints every result that fits, and any
//! other case stops with an error.

use std::fmt::Write;

/// A type: its name, its smallest number and its largest one.
#[derive(Clone, Copy, PartialEq)]
pub struct Type {
    pub name: &'static str,
    pub low: i128,
    pub high: i128,
}

const fn signed(name: &'static str, bits: u32) -> Type {
    let half = 1 << (bits - 1);
    Type {
        name,
        low: -half,
        high: half - 1,
    }
}

const fn unsigned(name: &'static str, bits: u32) -> Type {
    Type {
        name,
        low: 0,
        high: (1 << bits) - 1,
    }
}

/// The nine whole types, and `bool` last.
pub const TYPES: [Type; 10] = [
    signed("i4", 4),
    signed("i8", 8),
    signed("i16", 16),
    signed("i32", 32),
    unsigned("u16", 16),
    unsigned("u32", 32),
    signed("i64", 64),
    unsigned("u8", 8),
    unsigned("u64", 64),
    unsigned("bool", 1),
];
/// How many of them increment 1 doesn't have. They come first.
pub const NEW: usize = 6;

impl Type {
    pub fn has(self, v: i128) -> bool {
        self.low <= v && v <= self.high
    }

    pub fn is_signed(self) -> bool {
        self.low < 0
    }

    /// The number as a program writes and prints it.
    pub fn text(self, v: i128) -> String {
        if self.name == "bool" {
            (v == 1).to_string()
        } else {
            v.to_string()
        }
    }

    /// Those of `numbers` that are in the type, in order and each once.
    fn of(self, numbers: &[i128]) -> Vec<i128> {
        let mut out: Vec<i128> = numbers.iter().copied().filter(|&v| self.has(v)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The numbers that ops are tried on: every one of `i4`, and for the others both limits, the
    /// numbers around 0, and those whose squares are on both sides of a limit.
    pub fn edges(self) -> Vec<i128> {
        if self.name == "i4" {
            return (self.low..=self.high).collect();
        }
        let root = self.high.isqrt();
        self.of(&[
            self.low,
            self.low + 1,
            -root - 1,
            -root,
            -2,
            -1,
            0,
            1,
            2,
            7,
            root,
            root + 1,
            self.high - 1,
            self.high,
        ])
    }

    /// The numbers that are converted: the limits of every type and the numbers beside them, and
    /// some whose low bits are a number of a smaller type, with and without a sign.
    pub fn converted(self) -> Vec<i128> {
        let mut all = vec![-2, -1, 0, 1, 2];
        for t in TYPES {
            for limit in [t.low, t.high] {
                all.extend([limit - 1, limit, limit + 1]);
            }
            all.extend([(1 << 64) + t.low, (1 << 32) + t.low, (1 << 32) + 5]);
        }
        self.of(&all)
    }
}

/// A case that stops.
pub struct Stop {
    pub case: usize,
    /// The op and the types. A group has every stop of one check.
    pub group: String,
    /// How far the number is outside of its type, below 0 if it is too small, or 0 if there is none.
    pub off: i128,
    /// The first line of the error, a `|`, and the hint, if it has one.
    pub why: String,
}

/// A program with cases.
pub struct Cases {
    /// `which`, which gives the case, isn't in it.
    pub source: String,
    /// What case 0 prints.
    pub fits: String,
    pub stops: Vec<Stop>,
}

impl Cases {
    fn new() -> Self {
        Self {
            source: String::new(),
            fits: String::new(),
            stops: Vec::new(),
        }
    }

    /// Of each group, the stops closest to the type on both sides, and the farthest ones.
    pub fn few(&self) -> Vec<&Stop> {
        let mut out: Vec<&Stop> = Vec::new();
        let mut left: Vec<&Stop> = self.stops.iter().collect();
        while let Some(first) = left.first() {
            let group = first.group.clone();
            let (mut here, others): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|s| s.group == group);
            here.sort_by_key(|s| s.off);
            let middle = here.partition_point(|s| s.off < 0);
            let mut some = vec![0, here.len() - 1, middle.min(here.len() - 1)];
            some.push(middle.saturating_sub(1));
            some.sort_unstable();
            some.dedup();
            out.extend(some.into_iter().map(|i| here[i]));
            left = others;
        }
        out
    }
}

/// How far `v` is outside of `t`.
fn off(t: Type, v: i128) -> i128 {
    if v < t.low { v - t.low } else { v - t.high }
}

/// `fn edge_T`, which gives an edge by its number.
fn edge(t: Type, edges: &[i128]) -> String {
    edge_called(&format!("edge_{}", t.name), t, edges)
}

fn edge_called(name: &str, t: Type, edges: &[i128]) -> String {
    let mut out = format!("fn {name}(n: i64) -> {} {{\n", t.name);
    let (last, first) = edges.split_last().expect("an edge");
    for (i, v) in first.iter().enumerate() {
        let _ = writeln!(out, "    if n == {i} {{ return {}; }}", t.text(*v));
    }
    let _ = writeln!(out, "    {}\n}}", t.text(*last));
    out
}

/// `a op b` in 128 bits, for `+ - * / %`, or `None` for a division by 0.
fn exact(op: &str, a: i128, b: i128) -> Option<i128> {
    match op {
        "+" => Some(a + b),
        "-" => Some(a - b),
        "*" => Some(a * b),
        "/" => a.checked_div(b),
        _ => a.checked_rem(b),
    }
}

/// Which type holds a number that `t` doesn't, as the hint of an overflow says.
pub fn hint(t: Type, v: i128) -> &'static str {
    let [wide, unsigned] = [TYPES[6], TYPES[8]];
    if wide.has(v) && t.high < wide.high {
        "convert to a wider type first, as in `i64(x)`"
    } else if wide.has(v) {
        "convert first to a type that holds it, as in `i64(x)`"
    } else if unsigned.has(v) {
        "convert first to a type that holds it, as in `u64(x)`"
    } else {
        "no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable"
    }
}

/// The two lines that say that `v` isn't a number of `t`, with `|` between them.
fn outside(op: &str, t: Type, v: i128) -> String {
    let (name, low, high) = (t.name, t.low, t.high);
    format!(
        "`{op}` overflows `{name}`: {v} is outside {low} to {high}|{}",
        hint(t, v)
    )
}

const ARITHMETIC: [&str; 5] = ["+", "-", "*", "/", "%"];

/// The ops of increment 1 on the new types: every pair of edges.
pub fn arithmetic() -> Cases {
    let mut out = Cases::new();
    let mut all = String::new();
    let mut one = String::new();
    for (k, t) in TYPES[..NEW].iter().copied().enumerate() {
        let edges = t.edges();
        out.source += &edge(t, &edges);
        let wide = if t.is_signed() { "i64" } else { "u64" };
        out.source += &"
fn fits_T(op: i64, a: T, b: T) -> bool {
    if op == 2 { return WIDE(a) * WIDE(b) <= HIGH && WIDE(a) * WIDE(b) >= LOW; }
    if op == 4 { return b != 0; }
    if op == 3 && b == 0 { return false; }
    let x = i64(a);
    let y = i64(b);
    let r = if op == 0 { x + y } else if op == 1 { x - y } else { x / y };
    r >= LOW && r <= HIGH
}

fn op_T(op: i64, a: T, b: T) {
    if op == 0 { print(\"T\", a, \"+\", b, a + b); }
    if op == 1 { print(\"T\", a, \"-\", b, a - b); }
    if op == 2 { print(\"T\", a, \"*\", b, a * b); }
    if op == 3 { print(\"T\", a, \"/\", b, a / b); }
    if op == 4 { print(\"T\", a, \"%\", b, a % b); }
    if op == 5 { print(\"T -\", a, -a); }
}

fn all_T() {
    let mut i = 0_i64;
    while i < COUNT {
        let a = edge_T(i);
        let mut j = 0_i64;
        while j < COUNT {
            let b = edge_T(j);
            let mut op = 0_i64;
            while op < 5 {
                if fits_T(op, a, b) { op_T(op, a, b); }
                op = op + 1;
            }
            print(\"T\", a == b, a != b, a < b, a > b, a <= b, a >= b);
            j = j + 1;
        }
        if NEGATIVE { op_T(5, a, a); }
        print(\"T !\", a, !a);
        i = i + 1;
    }
}

"
        .replace(
            "NEGATIVE",
            if t.is_signed() { "a != LOW" } else { "a == 0" },
        )
        .replace("WIDE", wide)
        .replace("HIGH", &t.high.to_string())
        .replace("LOW", &t.low.to_string())
        .replace("COUNT", &edges.len().to_string())
        .replace('T', t.name);
        let _ = writeln!(all, "        all_{}();", t.name);
        let _ = writeln!(
            one,
            "    if n % 10 == {} {{ op_{name}(n / 10 % 10, edge_{name}(n / 10000), edge_{name}(n / 100 % 100)); }}",
            k + 1,
            name = t.name
        );

        for (i, &a) in edges.iter().enumerate() {
            for (j, &b) in edges.iter().enumerate() {
                for (n, op) in ARITHMETIC.into_iter().enumerate() {
                    let case = i * 10000 + j * 100 + n * 10 + k + 1;
                    match exact(op, a, b) {
                        Some(r) if t.has(r) => {
                            let _ = writeln!(out.fits, "{} {a} {op} {b} {r}", t.name);
                        }
                        Some(r) => out.stops.push(Stop {
                            case,
                            group: format!("a {op} b {}", t.name),
                            off: off(t, r),
                            why: outside(op, t, r),
                        }),
                        None => {
                            let what = if op == "/" { "division" } else { "remainder" };
                            out.stops.push(Stop {
                                case,
                                group: format!("{op} 0 {}", t.name),
                                off: 0,
                                why: format!("integer {what} by zero: {a} {op} 0|"),
                            });
                        }
                    }
                }
                let _ = writeln!(
                    out.fits,
                    "{} {} {} {} {} {} {}",
                    t.name,
                    a == b,
                    a != b,
                    a < b,
                    a > b,
                    a <= b,
                    a >= b
                );
            }
            if t.has(-a) {
                let _ = writeln!(out.fits, "{} - {a} {}", t.name, -a);
            } else {
                out.stops.push(Stop {
                    case: i * 10000 + 50 + k + 1,
                    group: format!("- {}", t.name),
                    off: off(t, -a),
                    why: outside("-", t, -a),
                });
            }
            let other = if t.is_signed() { -1 - a } else { t.high - a };
            let _ = writeln!(out.fits, "{} ! {a} {other}", t.name);
        }
    }
    out.source += &main(&all, &one);
    out
}

/// Every type into every type, `bool` too.
pub fn conversions() -> Cases {
    let mut out = Cases::new();
    let mut all = String::new();
    let mut one = String::new();
    for (k, from) in TYPES.into_iter().enumerate() {
        let name = from.name;
        let edges = from.converted();
        out.source += &edge(from, &edges);
        let mut each = String::new();
        let _ = writeln!(out.source, "fn to_{name}(k: i64, a: {name}) {{");
        for (n, to) in TYPES.into_iter().enumerate() {
            let _ = writeln!(
                out.source,
                "    if k == {n} {{ print(\"{name} {}\", a, {}(a)); }}",
                to.name, to.name
            );
            let mut fits = Vec::new();
            if to.name != "bool" && from.low < to.low {
                fits.push(format!("a >= {}", to.low));
            }
            if to.name != "bool" && from.high > to.high {
                fits.push(format!("a <= {}", to.high));
            }
            if fits.is_empty() {
                fits.push("true".to_owned());
            }
            let _ = writeln!(
                each,
                "        if {} {{ to_{name}({n}, a); }}",
                fits.join(" && ")
            );
        }
        let _ = write!(
            out.source,
            "}}\nfn all_{name}() {{\n    let mut i = 0_i64;\n    while i < {} {{\n        let a = edge_{name}(i);\n{each}        i = i + 1;\n    }}\n}}\n",
            edges.len()
        );
        let _ = writeln!(all, "        all_{name}();");
        let _ = writeln!(
            one,
            "    if n / 10 % 10 == {k} {{ to_{name}(n % 10, edge_{name}(n / 100 - 1)); }}"
        );
        for (i, &a) in edges.iter().enumerate() {
            for (n, to) in TYPES.into_iter().enumerate() {
                let got = if to.name == "bool" {
                    i128::from(a != 0)
                } else {
                    a
                };
                if to.has(got) {
                    let _ = writeln!(
                        out.fits,
                        "{name} {} {} {}",
                        to.name,
                        from.text(a),
                        to.text(got)
                    );
                } else {
                    out.stops.push(Stop {
                        case: i * 100 + 100 + k * 10 + n,
                        group: format!("{name} {}", to.name),
                        off: off(to, a),
                        why: not_converted(a, to),
                    });
                }
            }
        }
    }
    out.source += &main(&all, &one);
    out
}

fn not_converted(v: i128, to: Type) -> String {
    format!(
        "can't convert {v} to `{}`, which holds {} to {}|",
        to.name, to.low, to.high
    )
}

/// Constants without a type in a conversion. The limits of each type print. Each constant beside
/// them stands behind a `print` in a branch of its own, so a case runs one of them and none of the
/// others. One more stands in a function that nothing calls.
pub fn untyped() -> Cases {
    let mut out = Cases::new();
    out.source += "fn never() { print(i8(300)); }\n";
    let mut all = String::new();
    let mut one = String::new();
    for t in TYPES {
        for v in t.of(&[t.low, t.high, 0, 5]) {
            if t.name != "bool" {
                let _ = writeln!(all, "        print({}({v}));", t.name);
                let _ = writeln!(out.fits, "{v}");
            }
        }
        let middle = 1 << 63;
        let mut beside = vec![t.low - 1, t.high + 1, middle - 1, middle, 2 * middle - 1];
        beside.sort_unstable();
        beside.dedup();
        for v in beside {
            // The checker takes no number beyond these two types.
            if t.name != "bool" && !t.has(v) && (TYPES[6].has(v) || TYPES[8].has(v)) {
                let case = out.stops.len() + 1;
                let _ = writeln!(
                    one,
                    "    if n == {case} {{ print(\"before\"); print({}({v})); }}",
                    t.name
                );
                out.stops.push(Stop {
                    case,
                    group: t.name.to_owned(),
                    off: off(t, v),
                    why: not_converted(v, t),
                });
            }
        }
    }
    all += "        print(bool(300), bool(0), bool(-1), bool(18446744073709551615));\n";
    out.fits += "true false true true\n";
    out.source += &main(&all, &one);
    out
}

impl Type {
    /// How many bits it has.
    fn width(self) -> u32 {
        (self.high - self.low + 1).ilog2()
    }

    /// The low bits of `v`, read as a number of this type.
    fn wrapped(self, v: i128) -> i128 {
        (v - self.low).rem_euclid(self.high - self.low + 1) + self.low
    }

    /// The type with the same width and the other sign, or `None` for `i4`.
    fn other(self) -> Option<Type> {
        TYPES
            .into_iter()
            .find(|t| t.width() == self.width() && t.low != self.low)
    }
}

/// `&`, `|`, `^`, the shifts, `abs`, `wrapping_…` and the bits of a number, on all nine types.
/// Each type is shifted by counts of three types, so that each type is a count for three others,
/// and by constants without a type.
pub fn bits() -> Cases {
    let mut out = Cases::new();
    let mut all = String::new();
    let mut one = String::new();
    for (k, t) in TYPES[..9].iter().copied().enumerate() {
        let name = t.name;
        let edges = t.edges();
        let width = t.width();
        let last = width - 1;
        out.source += &edge(t, &edges);
        let to = match (t.other(), t.is_signed()) {
            (None, _) => String::new(),
            (_, false) => ", to_bits(a)".to_owned(),
            (_, true) => format!(", to_bits(a), {name}_from_bits(to_bits(a))"),
        };
        let abs = if t.is_signed() { "a != LOW" } else { "true" };
        out.source += &format!(
            "
fn two_T(a: T, b: T) {{
    print(\"T\", a & b, a | b, a ^ b, wrapping_add(a, b), wrapping_sub(a, b), wrapping_mul(a, b));
}}
fn abs_T(a: T) {{ print(\"T abs\", a, abs(a)); }}
fn one_T(a: T) {{
    print(\"T\", a, a << 0, a << 1, a << {last}, a >> 0, a >> 1, a >> {last}, a & 5, 6 | a, a ^ 7{to});
}}
fn all_T() {{
    let mut i = 0_i64;
    while i < {count} {{
        let a = edge_T(i);
        let mut j = 0_i64;
        while j < {count} {{
            two_T(a, edge_T(j));
            j = j + 1;
        }}
        if {abs} {{ abs_T(a); }}
        one_T(a);
        i = i + 1;
    }}
}}
",
            count = edges.len()
        )
        .replace("LOW", &t.low.to_string())
        .replace('T', name);
        let _ = writeln!(all, "        all_{name}();");

        for &a in &edges {
            for &b in &edges {
                let _ = writeln!(
                    out.fits,
                    "{name} {} {} {} {} {} {}",
                    a & b,
                    a | b,
                    a ^ b,
                    t.wrapped(a + b),
                    t.wrapped(a - b),
                    t.wrapped(a.wrapping_mul(b))
                );
            }
            if t.has(a.abs()) {
                let _ = writeln!(out.fits, "{name} abs {a} {}", a.abs());
            }
            let _ = write!(
                out.fits,
                "{name} {a} {a} {} {} {a} {} {} {} {} {}",
                t.wrapped(a << 1),
                t.wrapped(a << last),
                a >> 1,
                a >> last,
                a & 5,
                6 | a,
                a ^ 7
            );
            if let Some(other) = t.other() {
                let shown = if t.is_signed() { other.wrapped(a) } else { a };
                let _ = write!(out.fits, " {shown}");
                if t.is_signed() {
                    let _ = write!(out.fits, " {a}");
                }
            }
            out.fits.push('\n');
        }
        if t.is_signed() {
            let case = 1_000_000 + k;
            let _ = writeln!(one, "    if n == {case} {{ abs_{name}(edge_{name}(0)); }}");
            out.stops.push(Stop {
                case,
                group: format!("abs {name}"),
                off: 1,
                why: outside("abs", t, -t.low),
            });
        }
    }

    // The shifts by a count that isn't a constant.
    for (k, t) in TYPES[..9].iter().copied().enumerate() {
        for (n, step) in [0, 4, 6].into_iter().enumerate() {
            let by = TYPES[(k + step) % 9];
            let width = i128::from(t.width());
            let name = format!("{}_{}", t.name, by.name);
            let edges = t.edges();
            // Three counts that fit, and then the ones that don't. An `i4` counts to 7 at most.
            let mut counts = by.of(&[0, 1, (width - 1).min(by.high)]);
            let fits = counts.len();
            counts.extend(by.of(&[-1, width, width.max(by.high)]));
            out.source += &edge_called(&format!("count_{name}"), by, &counts);
            let _ = writeln!(
                out.source,
                "fn left_{name}(a: {0}, n: {1}) {{ print(\"{0} << {1}\", a, n, a << n); }}\nfn right_{name}(a: {0}, n: {1}) {{ print(\"{0} >> {1}\", a, n, a >> n); }}",
                t.name, by.name
            );
            let _ = writeln!(
                all,
                "        i = 0;\n        while i < {} {{\n            j = 0;\n            while j < {fits} {{\n                left_{name}(edge_{}(i), count_{name}(j));\n                right_{name}(edge_{}(i), count_{name}(j));\n                j = j + 1;\n            }}\n            i = i + 1;\n        }}",
                edges.len(),
                t.name,
                t.name
            );
            for &a in &edges {
                for &c in &counts[..fits] {
                    let _ = writeln!(
                        out.fits,
                        "{0} << {1} {a} {c} {2}\n{0} >> {1} {a} {c} {3}",
                        t.name,
                        by.name,
                        t.wrapped(a << c),
                        a >> c
                    );
                }
            }
            for (d, &count) in counts.iter().enumerate().skip(fits) {
                // One of the two shifts each. They share the code of the check.
                let left = (k + n + d) % 2 == 0;
                let case = 1000 + k * 100 + n * 10 + d;
                let _ = writeln!(
                    one,
                    "    if n == {case} {{ {}_{name}(edge_{}(1), count_{name}({})); }}",
                    if left { "left" } else { "right" },
                    t.name,
                    d
                );
                let why = if count < 0 {
                    format!("a shift count can't be negative: {count}|")
                } else {
                    format!(
                        "shift count {count} is out of range for `{}`, which has {width} bits: it must be 0 to {}|",
                        t.name,
                        width - 1
                    )
                };
                out.stops.push(Stop {
                    case,
                    group: name.clone(),
                    off: count,
                    why,
                });
            }
        }
    }
    let all = format!("        let mut i = 0_i64;\n        let mut j = 0_i64;\n{all}");
    out.source += &main(&all, &one);
    out
}

/// `all` is what case 0 does, and `one` what the others do.
fn main(all: &str, one: &str) -> String {
    format!(
        "fn main() {{\n    let n = which();\n    if n == 0 {{\n{all}        return;\n    }}\n    print(\"case\", n);\n{one}}}\n"
    )
}

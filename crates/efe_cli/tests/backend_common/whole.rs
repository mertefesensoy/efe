//! Programs for the whole types of increment 2, made from tables, with what they have to print.
//! Rust computes that in 128 bits, so a mistake that the backend and the interpreter shared
//! would show too.
//!
//! Each is a module of one program, and has cases, like `numbers.efe`: case 0 prints every result
//! that fits, and any other case stops with an error.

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
/// Those that a debug build runs with all their edges. For the others see `beside`.
pub const FEW: [Type; 6] = [TYPES[0], TYPES[3], TYPES[5], TYPES[6], TYPES[7], TYPES[8]];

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
    pub fn of(self, numbers: &[i128]) -> Vec<i128> {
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

    /// The numbers that are converted: the limits of each of `types` and the numbers beside them,
    /// and some whose low bits are a number of a smaller type, with and without a sign.
    fn converted(self, types: &[Type]) -> Vec<i128> {
        let mut all = vec![-2, -1, 0, 1, 2];
        for t in types {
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

/// A module with cases.
pub struct Cases {
    pub name: &'static str,
    /// `run`, which takes the number of the case, is the only function for others.
    pub source: String,
    /// What case 0 prints.
    pub fits: String,
    pub stops: Vec<Stop>,
}

impl Cases {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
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
pub fn off(t: Type, v: i128) -> i128 {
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

/// The ops of increment 1 on the types that it doesn't have: every pair of edges.
pub fn arithmetic(types: &[Type]) -> Cases {
    let mut out = Cases::new("arithmetic");
    let mut all = String::new();
    let mut one = String::new();
    let new = types
        .iter()
        .copied()
        .filter(|t| !["i64", "u8", "u64"].contains(&t.name));
    for (k, t) in new.enumerate() {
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
pub fn conversions(types: &[Type]) -> Cases {
    let types: Vec<Type> = types.iter().copied().chain([TYPES[9]]).collect();
    let mut out = Cases::new("conversions");
    let mut all = String::new();
    let mut one = String::new();
    for (k, &from) in types.iter().enumerate() {
        let name = from.name;
        let edges = from.converted(&types);
        out.source += &edge(from, &edges);
        let mut each = String::new();
        let _ = writeln!(out.source, "fn to_{name}(k: i64, a: {name}) {{");
        for (n, &to) in types.iter().enumerate() {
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
            for (n, &to) in types.iter().enumerate() {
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

pub fn not_converted(v: i128, to: Type) -> String {
    format!(
        "can't convert {v} to `{}`, which holds {} to {}|",
        to.name, to.low, to.high
    )
}

/// Constants without a type in a conversion. The limits of each type print. Each constant beside
/// them stands behind a `print` in a branch of its own, so a case runs one of them and none of the
/// others. Case 0 also has some in a branch that never runs, in a loop of no rounds, and in a
/// function that nothing calls.
///
/// Two shift counts that no `i64` holds are here too, in a variable. So are a `bool` made from another
/// number than 1, and a long constant as an operand.
pub fn untyped() -> Cases {
    let mut out = Cases::new("untyped");
    out.source += "
fn never() { print(i8(300)); }
fn no_branch(yes: bool) {
    print(\"before\");
    if yes { print(i8(300)); print(u8(-1)); }
    print(\"after\");
}
fn no_rounds(rounds: i64) {
    let mut i = 0_i64;
    while i < rounds {
        print(i32(3000000000));
        print(u32(-1));
        i = i + 1;
    }
    print(i);
}
fn truth(x: i64) {
    let b = bool(x);
    print(b, b == true, i64(b), !b);
}
fn long(a: i64) {
    print(wrapping_add(a, 5000000000), wrapping_sub(a, 5000000000), wrapping_mul(a, 5000000000));
}
fn one_i64() -> i64 { 1 }
fn one_u64() -> u64 { 1 }
fn large(most: bool) -> u64 {
    if most { return 18446744073709551615; }
    9223372036854775808
}
";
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
                    group: format!("{} {v}", t.name),
                    off: off(t, v),
                    why: not_converted(v, t),
                });
            }
        }
    }
    all += "        no_branch(false);\n        no_rounds(0);\n";
    out.fits += "before\nafter\n0\n";
    for t in [TYPES[6], TYPES[8]] {
        for op in ["<<", ">>"] {
            for (most, count) in [(false, 1 << 63), (true, TYPES[8].high)] {
                let case = out.stops.len() + 1;
                let _ = writeln!(
                    one,
                    "    if n == {case} {{ print(\"before\"); print(one_{}() {op} large({most})); }}",
                    t.name
                );
                out.stops.push(Stop {
                    case,
                    group: format!("{} {op} {count}", t.name),
                    off: count,
                    why: bad_count(t, count),
                });
            }
        }
    }
    all += "        print(bool(300), bool(0), bool(-1), bool(18446744073709551615));\n";
    out.fits += "true false true true\n";
    // `print` shows any word but 0 as `true`, so a `bool` that keeps its number shows only in an op.
    all += "        print(bool(300) == true, i64(bool(300)), !bool(300));\n        truth(300);\n        truth(0);\n";
    out.fits += "true 1 false\ntrue true 1 false\nfalse false 0 true\n";
    // A constant that no instruction takes goes through a register.
    all += "        long(3);\n";
    out.fits += "5000000003 -4999999997 15000000000\n";
    out.source += &main(&all, &one);
    out
}

impl Type {
    /// How many bits it has.
    pub fn width(self) -> u32 {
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

fn bad_count(t: Type, count: i128) -> String {
    if count < 0 {
        return format!("a shift count can't be negative: {count}|");
    }
    let width = t.width();
    format!(
        "shift count {count} is out of range for `{}`, which has {width} bits: it must be 0 to {}|",
        t.name,
        width - 1
    )
}

/// `&`, `|`, `^`, the shifts, `abs`, `wrapping_…` and the bits of a number, on all nine types.
/// Each type is shifted by counts of up to three types, so that each type is a count for as many
/// others, and by constants without a type.
pub fn bits(types: &[Type]) -> Cases {
    let mut out = Cases::new("bits");
    let mut all = String::new();
    let mut one = String::new();
    for (k, t) in types.iter().copied().enumerate() {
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
    for (k, t) in types.iter().copied().enumerate() {
        let steps: &[usize] = if types.len() < 9 { &[1] } else { &[0, 4, 6] };
        for (n, step) in steps.iter().enumerate() {
            let by = types[(k + step) % types.len()];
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
                out.stops.push(Stop {
                    case,
                    group: name.clone(),
                    off: count,
                    why: bad_count(t, count),
                });
            }
        }
    }
    let all = format!("        let mut i = 0_i64;\n        let mut j = 0_i64;\n{all}");
    out.source += &main(&all, &one);
    out
}

/// The largest number whose power `n` is at most `limit`.
fn root(limit: i128, n: u32) -> i128 {
    let (mut low, mut high) = (0, 1 << 64);
    while high - low > 1 {
        let middle: i128 = (low + high) / 2;
        if middle.checked_pow(n).is_some_and(|p| p <= limit) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// `a ** n` for an `n` that isn't below 0, or `None` if 128 bits with a sign don't hold it.
pub fn power(a: i128, n: i128) -> Option<i128> {
    match a {
        0 => Some(i128::from(n == 0)),
        1 => Some(1),
        -1 => Some(if n % 2 == 0 { 1 } else { -1 }),
        _ => a.checked_pow(u32::try_from(n).ok()?),
    }
}

impl Type {
    /// The bases of the powers: the edges, and those whose power `n` is on both sides of the type's
    /// limit, of 2^64 and of 2^127, for each `n` of `of`.
    pub fn bases(self, of: &[u32]) -> Vec<i128> {
        let mut all = self.edges();
        all.extend([-10, -3, 3, 10]);
        for limit in [self.high, (1 << 64) - 1, i128::MAX] {
            for &n in of {
                let r = root(limit, n);
                all.extend([-r - 1, -r, r, r + 1]);
            }
        }
        self.of(&all)
    }

    pub fn exponents(self) -> Vec<i128> {
        if self.name == "i4" {
            return self.edges();
        }
        let width = i128::from(self.width());
        self.of(&[
            self.low,
            -1,
            0,
            1,
            2,
            3,
            width - 1,
            width,
            62,
            63,
            64,
            126,
            127,
            128,
            1 << 32,
            self.high,
        ])
    }
}

/// `**`, with exponents up to the largest of the type.
pub fn powers(types: &[Type]) -> Cases {
    let mut out = Cases::new("powers");
    let mut all = String::new();
    let mut one = String::new();
    for (k, t) in types.iter().copied().enumerate() {
        let name = t.name;
        // The edges have the square roots of the type's own limit.
        let bases = t.bases(if types.len() < 9 { &[3] } else { &[2, 3] });
        let exponents = t.exponents();
        let first = exponents.partition_point(|&n| n < 0);
        out.source += &edge(t, &bases);
        out.source += &edge_called(&format!("exponent_{name}"), t, &exponents);
        let _ = writeln!(
            out.source,
            "fn pow_{name}(a: {name}, n: {name}) {{ print(\"{name}\", a, \"**\", n, a ** n); }}"
        );
        let _ = writeln!(
            one,
            "    if n % 10 == {} {{ pow_{name}(edge_{name}(n / 1000), exponent_{name}(n / 10 % 100)); }}",
            k + 1
        );
        // A larger exponent never gives a smaller number, so those that fit come first.
        let mut ends = Vec::new();
        for (i, &a) in bases.iter().enumerate() {
            let mut end = first;
            for (j, &n) in exponents.iter().enumerate() {
                let case = i * 1000 + j * 10 + k + 1;
                let mut stop = |group: &str, off: i128, why: String| {
                    out.stops.push(Stop {
                        case,
                        group: format!("{group} {name}"),
                        off,
                        why,
                    });
                };
                if n < 0 {
                    // A base of 1 has no exception, though the power would be 1.
                    stop(
                        if a == 1 {
                            "negative, of 1,"
                        } else {
                            "negative"
                        },
                        n,
                        format!(
                            "an integer can't be raised to a negative power: {a} ** {n}|convert to a float first, as in `f32(x) ** -1.0`"
                        ),
                    );
                    continue;
                }
                match power(a, n) {
                    Some(r) if t.has(r) => {
                        assert_eq!(end, j, "{name} {a} ** {n}");
                        end = j + 1;
                        let _ = writeln!(out.fits, "{name} {a} ** {n} {r}");
                    }
                    Some(r) => {
                        stop("outside", off(t, r), outside("**", t, r));
                    }
                    None => {
                        // 128 bits hold -2^127, but not 2^127.
                        let first = power(-a, n) == Some(i128::MIN);
                        stop(
                            if first { "2^127" } else { "past" },
                            if a < 0 { -n } else { n },
                            format!(
                                "`{a} ** {n}` overflows `{name}`, which holds {} to {}|{}",
                                t.low,
                                t.high,
                                hint(t, i128::MAX)
                            ),
                        );
                    }
                }
            }
            ends.push(end as i128);
        }
        out.source += &edge_called(&format!("end_{name}"), TYPES[6], &ends);
        let _ = write!(
            out.source,
            "fn all_{name}() {{\n    let mut i = 0_i64;\n    while i < {} {{\n        let mut j = {first}_i64;\n        while j < end_{name}(i) {{\n            pow_{name}(edge_{name}(i), exponent_{name}(j));\n            j = j + 1;\n        }}\n        i = i + 1;\n    }}\n}}\n",
            bases.len()
        );
        let _ = writeln!(all, "        all_{name}();");
    }
    out.source += &main(&all, &one);
    out
}

/// The types that aren't in `types`: what their limits are and how many bits they have, with a
/// value on each side of each limit. The code for them comes from the same functions as for the
/// others, but with other numbers and registers.
pub fn beside(types: &[Type]) -> Cases {
    let mut out = Cases::new("beside");
    let mut all = String::new();
    let mut one = String::new();
    let rest = TYPES[..9].iter().copied().filter(|t| !types.contains(t));
    for (k, t) in rest.enumerate() {
        let Type { name, low, high } = t;
        let width = i128::from(t.width());
        let last = width - 1;
        // The exponent that takes 2 just past the largest number.
        let past = if t.is_signed() { last } else { width };
        // `to_bits` gives the type without a sign.
        let plain = if t.is_signed() { t.other() } else { None }.unwrap_or(t);
        let (back, low_back, high_back) = if t.is_signed() {
            let call = format!(", {name}_from_bits(to_bits(low)), {name}_from_bits(to_bits(high))");
            (call, format!(" {low}"), format!(" {high}"))
        } else {
            Default::default()
        };
        let _ = writeln!(
            out.source,
            "fn one_{name}() -> {name} {{ 1 }}
fn low_{name}() -> {name} {{ {low} }}
fn high_{name}() -> {name} {{ {high} }}
fn wide_{name}(up: bool, by: i64) -> i64 {{ if up {{ {high} + by }} else {{ {low} - by }} }}
fn all_{name}() {{
    let one = one_{name}();
    let low = low_{name}();
    let high = high_{name}();
    print(\"{name}\", low, high, wrapping_add(high, one), wrapping_sub(low, one), wrapping_mul(high, high));
    print(!low, !high, one << {last}, high << 1, low >> {last}, to_bits(low), to_bits(high), low < high);
    print({name}(wide_{name}(true, 0)), {name}(wide_{name}(false, 0)), {name}(u64({high})), (one + one) ** ({past} - one));
    print(low ** one, high ** one, low % 7, high % 7{back});
}}"
        );
        let _ = writeln!(all, "        all_{name}();");
        let _ = writeln!(
            out.fits,
            "{name} {low} {high} {low} {high} {}\n{} {} {} {} {} {} {} true\n{high} {low} {high} {}\n{low} {high} {} {}{low_back}{high_back}",
            t.wrapped(high * high),
            t.wrapped(-1 - low),
            t.wrapped(-1 - high),
            t.wrapped(1 << last),
            t.wrapped(high << 1),
            low >> last,
            plain.wrapped(low),
            plain.wrapped(high),
            1 << (past - 1),
            low % 7,
            high % 7,
        );
        let (above, below) = (high + 1, low - 1);
        let mut stops = vec![
            ("high + one".to_owned(), outside("+", t, above)),
            ("low - one".to_owned(), outside("-", t, below)),
            ("high * (one + one)".to_owned(), outside("*", t, high * 2)),
            (
                "high / (one - one)".to_owned(),
                format!("integer division by zero: {high} / 0|"),
            ),
            (
                "high % (one - one)".to_owned(),
                format!("integer remainder by zero: {high} % 0|"),
            ),
            (
                format!("{name}(wide_{name}(true, 1))"),
                not_converted(above, t),
            ),
            (
                format!("{name}(wide_{name}(false, 1))"),
                not_converted(below, t),
            ),
            (
                format!("{name}(u64(wide_{name}(true, 1)))"),
                not_converted(above, t),
            ),
            (
                format!("one << wide_{name}(true, {})", width - high),
                bad_count(t, width),
            ),
            (
                format!("one >> wide_{name}(true, {})", width - high),
                bad_count(t, width),
            ),
            (
                format!("(one + one) ** {past}"),
                outside("**", t, 1 << past),
            ),
        ];
        if t.is_signed() {
            stops.extend([
                ("-low".to_owned(), outside("-", t, -low)),
                ("low / -one".to_owned(), outside("/", t, -low)),
                ("abs(low)".to_owned(), outside("abs", t, -low)),
                (
                    format!("(-one - one) ** {}", width + 1),
                    outside("**", t, -(1 << (width + 1))),
                ),
            ]);
        } else {
            stops.push(("-one".to_owned(), outside("-", t, -1)));
        }
        let _ = writeln!(
            one,
            "    if n / 100 == {} {{ stop_{name}(n % 100, one_{name}(), low_{name}(), high_{name}()); }}",
            k + 1
        );
        let _ = writeln!(
            out.source,
            "fn stop_{name}(n: i64, one: {name}, low: {name}, high: {name}) {{"
        );
        for (n, (code, why)) in stops.into_iter().enumerate() {
            let _ = writeln!(out.source, "    if n == {n} {{ print({code}); }}");
            out.stops.push(Stop {
                case: (k + 1) * 100 + n,
                group: format!("{name} {n}"),
                off: 0,
                why,
            });
        }
        out.source += "}\n";
    }
    out.source += &main(&all, &one);
    out
}

/// `all` is what case 0 does, and `one` what any other does.
pub fn main(all: &str, one: &str) -> String {
    format!(
        "pub fn run(n: i64) {{\n    if n == 0 {{\n{all}        return;\n    }}\n    print(\"case\", n);\n{one}}}\n"
    )
}

//! Programs for `f32`, `f64` and floats without a type, with what they have to print. Rust computes
//! that, so a mistake that the backend and the interpreter shared would show too.
//!
//! Each float is shown as its bits, which say more than its text (`float_text.rs` prints that). A line starts with the
//! type of the floats in it. A NaN may have any bits, so [`plain`] makes all NaNs of a line one word
//! before two outputs are compared. The programs don't do that themselves: a `!=` that is wrong for a
//! NaN could then hide itself.

use std::fmt::Write;

/// A program, and what it prints.
pub struct Table {
    pub source: String,
    pub want: String,
}

/// `text` with every NaN as the word `NaN`.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let is_nan = |w: &str| match line.split(' ').next() {
            Some("f32") => w.parse().is_ok_and(|b| f32::from_bits(b).is_nan()),
            Some("f64") => w.parse().is_ok_and(|b| f64::from_bits(b).is_nan()),
            _ => false,
        };
        let words: Vec<&str> = line
            .split(' ')
            .map(|w| if is_nan(w) { "NaN" } else { w })
            .collect();
        out += &words.join(" ");
        out.push('\n');
    }
    out
}

/// The bits of the numbers that every op is tried on, each with both signs.
const F64: [u64; 25] = [
    0,
    1,                     // the smallest number
    0x000f_ffff_ffff_ffff, // below the least normal one
    0x0010_0000_0000_0000,
    0x0010_0000_0000_0001,
    0x3690_0000_0000_0000, // 2^-150, halfway between 0 and the smallest `f32`
    0x3690_0000_0000_0001,
    0x380f_ffff_c000_0000, // the largest `f32` below the normal ones
    0x3fdf_ffff_ffff_ffff,
    0x3fe0_0000_0000_0000, // 0.5
    0x3fe0_0000_0000_0001,
    0x3ff0_0000_0000_0000, // 1.0
    0x3ff8_0000_0000_0000, // 1.5
    0x4004_0000_0000_0000, // 2.5
    0x400c_0000_0000_0000, // 3.5
    0x432f_ffff_ffff_ffff, // 2^52 - 0.5
    0x4330_0000_0000_0000,
    0x4330_0000_0000_0001,
    0x47ef_ffff_e000_0000, // the largest `f32`
    0x47ef_ffff_efff_ffff, // below halfway from there to 2^128
    0x47ef_ffff_f000_0000,
    0x7fef_ffff_ffff_ffff, // the largest number
    0x7ff0_0000_0000_0000, // infinity
    0x7ff0_0000_0000_0001, // a NaN that signals
    0x7ff8_0000_0000_0000,
];
const F32: [u32; 21] = [
    0,
    1,
    0x007f_ffff,
    0x0080_0000,
    0x0080_0001,
    0x3eff_ffff,
    0x3f00_0000,
    0x3f00_0001,
    0x3f80_0000,
    0x3fc0_0000,
    0x4020_0000,
    0x4060_0000,
    0x4aff_ffff, // 2^23 - 0.5
    0x4b00_0000,
    0x4b00_0001,
    0x4b7f_ffff,
    0x7f7f_ffff,
    0x7f80_0000,
    0x7f80_0001,
    0x7fc0_0000,
    0x3eaa_aaab, // 1/3
];

const COMPARED: [(&str, &str); 6] = [
    ("lt", "<"),
    ("le", "<="),
    ("gt", ">"),
    ("ge", ">="),
    ("eq", "=="),
    ("ne", "!="),
];

/// The code for one float type, and what it prints. The type and the bits differ, and nothing else.
macro_rules! table {
    ($name:ident, $t:ident, $u:ident, $values:expr) => {
        fn $name(all: &mut String, want: &mut String) {
            let t = stringify!($t);
            let u = stringify!($u);
            let top: $u = 1 << ($u::BITS - 1);
            let values: Vec<$u> = $values.iter().flat_map(|&v| [v, v | top]).collect();
            write!(all, "\nfn value_{t}(k: i64) -> {t} {{\n    let bits: {u} = match k {{\n").unwrap();
            for (k, v) in values.iter().enumerate() {
                writeln!(all, "        {k} => {v},").unwrap();
            }
            write!(all, "        _ => 0,\n    }};\n    {t}_from_bits(bits)\n}}\n").unwrap();
            for (name, op) in COMPARED {
                writeln!(all, "fn while_{name}_{t}(a: {t}, b: {t}) -> i64 {{\n    while a {op} b {{ return 1; }}\n    0\n}}").unwrap();
            }
            let compares = |form: &dyn Fn(&str, &str) -> String| {
                COMPARED.iter().map(|(name, op)| form(name, op)).collect::<Vec<_>>().join(", ")
            };
            let plain = compares(&|_, op| format!("a {op} b"));
            let ifs = compares(&|_, op| format!("if a {op} b {{ 1 }} else {{ 0 }}"));
            let whiles = compares(&|name, _| format!("while_{name}_{t}(a, b)"));
            write!(
                all,
                "fn two_{t}(i: i64, j: i64) {{
    let a = value_{t}(i);
    let b = value_{t}(j);
    print(\"{t} two\", i, j, to_bits(a + b), to_bits(a - b), to_bits(a * b), to_bits(a / b), to_bits(a % b), {plain}, {ifs}, {whiles});
}}
fn one_{t}(i: i64) {{
    let a = value_{t}(i);
    print(\"{t} one\", i, to_bits(-a), to_bits(abs(a)), to_bits(sqrt(a)), to_bits(round(a)), to_bits(floor(a)), to_bits(ceil(a)), bool(a), !bool(a));
    print(\"{t} constants\", i, to_bits(a + 1.5), to_bits(1.5 - a), to_bits(a * 1.0), to_bits(1 / a), to_bits(a / 2), to_bits(a % 1.0), to_bits(7.5 % a), to_bits(a + a), a == 0.0, 1.5 < a, a >= -0.0);
    print(\"f32 from\", i, to_bits(f32(a)));
    print(\"f64 from\", i, to_bits(f64(a)));
}}
fn all_{t}() {{
    for i in 0..{n} {{
        one_{t}(i);
        for j in 0..{n} {{ two_{t}(i, j); }}
    }}
}}
",
                n = values.len()
            )
            .unwrap();
            for (i, &x) in values.iter().enumerate() {
                let a = $t::from_bits(x);
                let bits = |v: &[$t]| v.iter().map(|v| v.to_bits().to_string()).collect::<Vec<_>>().join(" ");
                #[allow(clippy::cmp_owned, clippy::neg_multiply)]
                {
                    writeln!(want, "{t} one {i} {} {} {}", bits(&[-a, a.abs(), a.sqrt(), a.round_ties_even(), a.floor(), a.ceil()]), a != 0.0, a == 0.0).unwrap();
                    writeln!(
                        want,
                        "{t} constants {i} {} {} {} {}",
                        bits(&[a + 1.5, 1.5 - a, a * 1.0, 1.0 / a, a / 2.0, a % 1.0, 7.5 % a, a + a]),
                        a == 0.0,
                        1.5 < a,
                        a >= -0.0
                    )
                    .unwrap();
                    writeln!(want, "f32 from {i} {}", (a as f32).to_bits()).unwrap();
                    writeln!(want, "f64 from {i} {}", (a as f64).to_bits()).unwrap();
                }
                for (j, &y) in values.iter().enumerate() {
                    let b = $t::from_bits(y);
                    let compared = [a < b, a <= b, a > b, a >= b, a == b, a != b];
                    let numbers = compared.map(|c| u8::from(c).to_string()).join(" ");
                    writeln!(
                        want,
                        "{t} two {i} {j} {} {} {numbers} {numbers}",
                        bits(&[a + b, a - b, a * b, a / b, a % b]),
                        compared.map(|c| c.to_string()).join(" ")
                    )
                    .unwrap();
                }
            }
        }
    };
}
table!(table_f64, f64, u64, F64);
table!(table_f32, f32, u32, F32);

/// Every op on every pair of [`F64`] and of [`F32`], and each comparison also in an `if` and a `while`.
pub fn ops() -> Table {
    let (mut source, mut want) = (String::new(), String::new());
    table_f64(&mut source, &mut want);
    table_f32(&mut source, &mut want);
    source += "\nfn main() {\n    all_f64();\n    all_f32();\n}\n";
    Table { source, want }
}

fn next(mut s: u64) -> u64 {
    s ^= s << 13;
    s ^= s >> 7;
    s ^ (s << 17)
}

/// Ops on random bits, on numbers near 1 to 2^60, on the least numbers, and on halves. The program makes
/// the same numbers as Rust.
pub fn random_bits(seed: u64, rounds: usize) -> Table {
    let source = format!(
        "fn next(s: u64) -> u64 {{
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}}
fn wide(a: f64, b: f64) {{
    print(\"f64\", to_bits(round(a)), to_bits(floor(a)), to_bits(ceil(a)), to_bits(a % b), to_bits(a + b), to_bits(a * b), to_bits(a / b), to_bits(sqrt(a)), a < b);
    print(\"f32\", to_bits(f32(a)));
}}
fn small(a: f32, b: f32) {{
    print(\"f32\", to_bits(round(a)), to_bits(floor(a)), to_bits(ceil(a)), to_bits(a % b), to_bits(a + b), to_bits(a * b), to_bits(a / b), to_bits(sqrt(a)), a < b);
    print(\"f64\", to_bits(f64(a)));
}}
fn both(a: f64, b: f64) {{
    wide(a, b);
    small(f32(a), f32(b));
}}
fn whole(a: u64) {{
    let b = i64(a >> 1) - 4611686018427387904;
    print(\"f32\", to_bits(f32(a)), to_bits(f32(b)));
    print(\"f64\", to_bits(f64(a)), to_bits(f64(b)));
}}
fn main() {{
    let mut s: u64 = {seed};
    for i in 0..{rounds} {{
        s = next(s);
        let a = s;
        s = next(s);
        let b = s;
        wide(f64_from_bits(a), f64_from_bits(b));
        small(f32_from_bits(u32(a >> 32)), f32_from_bits(u32(b >> 32)));
        let x = a & 0x800FFFFFFFFFFFFF | (0x3F0 + b % 60) << 52;
        both(f64_from_bits(x), f64_from_bits(x ^ b & 0x03FFFFFFFFFFFFFF));
        wide(f64_from_bits(a % 0x0100000000000000), f64_from_bits(b % 0x0080000000000000));
        both(f64(i64(a % 2000001) - 1000000) / 2.0, f64(b % 1000) / 8.0);
        whole(a >> b % 64);
    }}
}}
"
    );
    let mut want = String::new();
    let small = |want: &mut String, a: f32, b: f32| {
        let all = [
            a.round_ties_even(),
            a.floor(),
            a.ceil(),
            a % b,
            a + b,
            a * b,
            a / b,
            a.sqrt(),
        ];
        writeln!(
            want,
            "f32 {} {}",
            all.map(|v| v.to_bits().to_string()).join(" "),
            a < b
        )
        .unwrap();
        writeln!(want, "f64 {}", f64::from(a).to_bits()).unwrap();
    };
    let wide = |want: &mut String, a: f64, b: f64| {
        let all = [
            a.round_ties_even(),
            a.floor(),
            a.ceil(),
            a % b,
            a + b,
            a * b,
            a / b,
            a.sqrt(),
        ];
        writeln!(
            want,
            "f64 {} {}",
            all.map(|v| v.to_bits().to_string()).join(" "),
            a < b
        )
        .unwrap();
        writeln!(want, "f32 {}", (a as f32).to_bits()).unwrap();
    };
    let mut s = seed;
    for _ in 0..rounds {
        s = next(s);
        let a = s;
        s = next(s);
        let b = s;
        wide(&mut want, f64::from_bits(a), f64::from_bits(b));
        small(
            &mut want,
            f32::from_bits((a >> 32) as u32),
            f32::from_bits((b >> 32) as u32),
        );
        let x = a & 0x800f_ffff_ffff_ffff | (0x3f0 + b % 60) << 52;
        let (p, q) = (
            f64::from_bits(x),
            f64::from_bits(x ^ b & 0x03ff_ffff_ffff_ffff),
        );
        wide(&mut want, p, q);
        small(&mut want, p as f32, q as f32);
        wide(
            &mut want,
            f64::from_bits(a % (1 << 56)),
            f64::from_bits(b % (1 << 55)),
        );
        let (p, q) = (
            ((a % 2_000_001) as i64 - 1_000_000) as f64 / 2.0,
            (b % 1000) as f64 / 8.0,
        );
        wide(&mut want, p, q);
        small(&mut want, p as f32, q as f32);
        let n = a >> (b % 64);
        let m = (n >> 1) as i64 - (1 << 62);
        writeln!(
            want,
            "f32 {} {}",
            (n as f32).to_bits(),
            (m as f32).to_bits()
        )
        .unwrap();
        writeln!(
            want,
            "f64 {} {}",
            (n as f64).to_bits(),
            (m as f64).to_bits()
        )
        .unwrap();
    }
    Table { source, want }
}

/// Whole numbers beside those that a float can't hold any more: 2^24, 2^53, 2^63 and 2^64. Some lie
/// halfway between two floats, or one beside that.
fn whole_numbers() -> Vec<i128> {
    let mut out = vec![0, 1, 7, 9_007_199_791_611_905];
    for (power, step) in [
        (24, 2),
        (25, 4),
        (53, 2),
        (54, 4),
        (63, 2048),
        (63, 1 << 40),
    ] {
        let at = 1_i128 << power;
        for by in [0, 1, step / 2, step] {
            out.extend([
                at + by - 1,
                at + by,
                at + by + 1,
                at - by / 2,
                at - by / 2 - 1,
            ]);
        }
    }
    let most = 1_i128 << 64;
    out.extend([1, 1024, 1025, 1 << 39, (1 << 39) + 1].map(|by| most - by));
    let below: Vec<i128> = out.iter().map(|v| -v).collect();
    out.extend(below);
    out.sort_unstable();
    out.dedup();
    out
}

/// Whole numbers of every type and without one as floats, each rounded once.
pub fn from_whole() -> Table {
    let mut source = String::from(
        "fn yes() -> bool { true }\nfn half(a: f32) -> u32 { to_bits(a) }\nfn wide(a: f64) -> u64 { to_bits(a) }\n",
    );
    let (mut main, mut want, mut globals) = (String::new(), String::new(), String::new());
    let types: [(&str, i128, i128); 9] = [
        ("i4", -8, 7),
        ("i8", -128, 127),
        ("i16", -32768, 32767),
        ("i32", -(1 << 31), (1 << 31) - 1),
        ("i64", -(1 << 63), (1 << 63) - 1),
        ("u8", 0, 255),
        ("u16", 0, 65535),
        ("u32", 0, (1 << 32) - 1),
        ("u64", 0, (1 << 64) - 1),
    ];
    // Each number is in an `i64` or a `u64`, which Rust rounds once.
    let bits = |v: i128| match u64::try_from(v) {
        Ok(v) => ((v as f32).to_bits(), (v as f64).to_bits()),
        Err(_) => ((v as i64 as f32).to_bits(), (v as i64 as f64).to_bits()),
    };
    let numbers = whole_numbers();
    for (ty, low, high) in types {
        writeln!(
            source,
            "fn from_{ty}(v: {ty}) {{ print(\"{ty}\", v, to_bits(f32(v)), to_bits(f64(v))); }}"
        )
        .unwrap();
        for v in numbers.iter().copied().chain([low, high]) {
            if low <= v && v <= high {
                let (a, b) = bits(v);
                writeln!(main, "    from_{ty}({v});").unwrap();
                writeln!(want, "{ty} {v} {a} {b}").unwrap();
            }
        }
    }
    source += "fn from_bool(v: bool) { print(\"bool\", v, to_bits(f32(v)), to_bits(f64(v))); }\n";
    main += "    from_bool(false);\n    from_bool(true);\n";
    writeln!(
        want,
        "bool false 0 0\nbool true {} {}",
        1_f32.to_bits(),
        1_f64.to_bits()
    )
    .unwrap();
    for (k, &v) in numbers.iter().enumerate() {
        if !(-(1 << 63)..1 << 64).contains(&v) {
            continue;
        }
        // Known only while the program runs, and as a constant.
        writeln!(globals, "let G{k} = if yes() {{ {v} }} else {{ 1 }};").unwrap();
        let (a, b) = bits(v);
        for x in [format!("G{k}"), format!("n{k}")] {
            if x.starts_with('n') {
                writeln!(main, "    let {x} = {v};").unwrap();
            }
            writeln!(main, "    print({k}, half({x}), wide({x}), half(f32({x})), wide(f64({x})), wide({x} * 1.0), {x} >= 0.5);").unwrap();
            writeln!(want, "{k} {a} {b} {a} {b} {b} {}", v > 0).unwrap();
        }
    }
    // Only `convert` takes a number that `/` has made.
    globals += "let D = if yes() { 7 / 2 } else { 1 };\n";
    main += "    print(\"D\", half(f32(D)), wide(f64(D)), half(f32(round(D))));\n";
    writeln!(
        want,
        "D {} {} {}",
        3_f32.to_bits(),
        3_f64.to_bits(),
        3_f32.to_bits()
    )
    .unwrap();
    write!(source, "{globals}\nfn main() {{\n{main}}}\n").unwrap();
    Table { source, want }
}

/// Constants as a program writes them: beside a point halfway between two numbers (the table in section
/// 10 of `backend.md`), at the limits, and written as whole numbers.
const WRITTEN: [&str; 22] = [
    "1.000000059604644775390625000001",
    "1.000000178813934326171874999999",
    "1.00000000000000011102230246251565404236316680908203125001",
    "1.00000000000000033306690738754696212708950042724609374999",
    "0.0",
    "-0.0",
    "0.1",
    "-1.5",
    "1e-45",
    "1e-46",
    "7.0e-46",
    "1.1754943508222875e-38",
    "4.9e-324",
    "1e-400",
    "3.4028235e38",
    "3.4028235677973366e38",
    "1.7976931348623157e308",
    "2.5e-3",
    "16777217",
    "9007199254740993",
    "18446744073709551615",
    "-3",
];

/// Each constant where an `f32` and an `f64` are wanted, and without a type. There it is an `f64` first, and
/// that becomes the `f32` (decision 370).
pub fn constants() -> Table {
    let mut source = String::from(
        "fn half(x: f32) -> f32 { x / 2.0 }\nfn same(x: f32) -> u32 { to_bits(x) }\nfn wide(x: f64) -> u64 { to_bits(x) }\n",
    );
    let (mut globals, mut main, mut want) = (String::new(), String::new(), String::new());
    for (k, digits) in WRITTEN.iter().enumerate() {
        let as_f64: f64 = digits.parse().unwrap();
        let as_f32: f32 = digits.parse().unwrap();
        let is_whole = !digits.contains(['.', 'e']);
        writeln!(globals, "let A{k}: f64 = {digits};\nlet B{k} = {digits};").unwrap();
        writeln!(
            main,
            "    print({k}, wide({digits}), wide(A{k}), wide(B{k}), wide(f64({digits})));"
        )
        .unwrap();
        writeln!(want, "{k} {0} {0} {0} {0}", as_f64.to_bits()).unwrap();
        if as_f32.is_finite() && (as_f64 as f32).is_finite() {
            // A whole number without a type is one until it becomes the `f32`.
            let twice = if is_whole { as_f32 } else { as_f64 as f32 };
            writeln!(globals, "let C{k}: f32 = {digits};").unwrap();
            writeln!(main, "    let n{k} = {digits};\n    print({k}, same({digits}), same(C{k}), same(n{k}), same(f32(n{k})), same(f32(B{k})));").unwrap();
            writeln!(
                want,
                "{k} {0} {0} {1} {1} {1}",
                as_f32.to_bits(),
                twice.to_bits()
            )
            .unwrap();
        }
    }
    // The owner's example.
    main += "    let d = 1.000000059604644775390625000001;\n    print(to_bits(half(d)));\n    print(to_bits(half(1.000000059604644775390625000001)));\n";
    want += "1056964608\n1056964609\n";
    // The least numbers aren't replaced by 0.
    main += "    let least = f32_from_bits(1);\n    print(to_bits(least * 1.0), to_bits(least + least), to_bits(f32_from_bits(0x00800000) / 2.0));\n";
    want += "1 2 4194304\n";
    main += "    let tiny = f64_from_bits(1);\n    print(to_bits(tiny * 1.0), to_bits(tiny + tiny), to_bits(f64_from_bits(0x0010000000000000) / 2.0));\n";
    want += "1 2 2251799813685248\n";
    write!(source, "{globals}\nfn main() {{\n{main}}}\n").unwrap();
    Table { source, want }
}

/// Every op on floats without a type, from globals that only the running program knows, and beside a
/// constant.
pub fn untyped() -> Table {
    let values = [
        ("0.0", 0.0),
        ("-0.0", -0.0),
        ("1.5", 1.5_f64),
        ("-2.5", -2.5),
        ("1e300", 1e300),
        ("0.1", 0.1),
        ("1.0 / 0.0", f64::INFINITY),
        ("0.0 / 0.0", f64::NAN),
        ("5e-324", 5e-324),
    ];
    let mut source =
        String::from("fn yes() -> bool { true }\nfn wide(x: f64) -> u64 { to_bits(x) }\n");
    let (mut main, mut want) = (String::new(), String::new());
    for (k, (digits, _)) in values.iter().enumerate() {
        writeln!(source, "let G{k} = if yes() {{ {digits} }} else {{ 1.0 }};").unwrap();
    }
    for (i, &(_, a)) in values.iter().enumerate() {
        let x = format!("G{i}");
        writeln!(source, "let N{i} = -{x};\nlet S{i} = sqrt({x}) + 0.25;").unwrap();
        writeln!(main, "    print(\"f64\", wide(N{i}), wide(S{i}), wide(f64(abs({x}))), wide(f64(round({x}))), wide(f64(floor({x}))), wide(f64(ceil({x}))), wide({x} - 1.5), wide(2.0 / {x}), bool({x}), {x} < 1.0);").unwrap();
        let all = [
            -a,
            a.sqrt() + 0.25,
            a.abs(),
            a.round_ties_even(),
            a.floor(),
            a.ceil(),
            a - 1.5,
            2.0 / a,
        ];
        writeln!(
            want,
            "f64 {} {} {}",
            all.map(|v| v.to_bits().to_string()).join(" "),
            a != 0.0,
            a < 1.0
        )
        .unwrap();
        writeln!(main, "    print(\"f32\", to_bits(f32({x})));").unwrap();
        writeln!(want, "f32 {}", (a as f32).to_bits()).unwrap();
        for (j, &(_, b)) in values.iter().enumerate() {
            let y = format!("G{j}");
            // `f64(…)` around the op leaves the op itself without a type.
            writeln!(main, "    print(\"f64\", wide(f64({x} + {y})), wide(f64({x} - {y})), wide(f64({x} * {y})), wide(f64({x} / {y})), wide(f64({x} % {y})), {x} < {y}, {x} <= {y}, {x} > {y}, {x} >= {y}, {x} == {y}, {x} != {y});").unwrap();
            let all = [a + b, a - b, a * b, a / b, a % b].map(|v| v.to_bits().to_string());
            let compared = [a < b, a <= b, a > b, a >= b, a == b, a != b];
            writeln!(
                want,
                "f64 {} {}",
                all.join(" "),
                compared.map(|c| c.to_string()).join(" ")
            )
            .unwrap();
        }
    }
    write!(source, "\nfn main() {{\n{main}}}\n").unwrap();
    Table { source, want }
}

// ----- A whole number made by `/` -----

/// The places where one would become a float, each with the words for that float. The first line of the
/// program is `which`, and case `k` runs into place `k - 1`.
pub const DIVIDED: [(&str, &str); 8] = [
    ("print(half(I));", "f32"),
    ("print(wide(I));", "f64"),
    ("print(wide(I * 1.5));", "f64"),
    ("print(I > 1.5);", "a float"),
    ("print(half(-I));", "f32"),
    ("print(half(round(I) + 1));", "f32"),
    ("print(wide(LARGE));", "f64"),
    ("print(bool(I + 0.5));", "a float"),
];

/// Also two global constants that fail in their own initializers, cases 9 and 10.
pub fn divided(which: &str) -> String {
    let mut out = format!(
        "{which}fn half(a: f32) -> u32 {{ to_bits(a) }}
fn wide(a: f64) -> u64 {{ to_bits(a) }}
let I = if which() < 100 {{ 7 / 2 }} else {{ 2 }};
let LARGE = if which() < 100 {{ 18446744073709551615 / 1 }} else {{ 2 }};
let F = if which() == 9 {{ I }} else {{ 2.5 }};
let R = if which() == 10 {{ sqrt(I) }} else {{ 0.5 }};
fn main() {{
    print(to_bits(f64(F + R)), half(f32(I)));
"
    );
    for (k, (code, _)) in DIVIDED.iter().enumerate() {
        writeln!(out, "    if which() == {} {{ {code} }}", k + 1).unwrap();
    }
    out + "}\n"
}

// ----- Random programs -----

/// A program of random functions on floats and whole numbers. Only the interpreter says what it prints.
pub fn source(seed: u64) -> String {
    let mut g = Maker(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut out = String::from("fn yes() -> bool { true }\n");
    let mut main = String::new();
    writeln!(
        out,
        "let W = if yes() {{ {} }} else {{ 1.5 }};\nlet V = W * 0.75;",
        g.number()
    )
    .unwrap();
    for f in 0..14 {
        let ty = ["f32", "f64"][g.below(2)];
        let first = g.make(ty, 3, f);
        let then = g.make(ty, 3, f);
        let cond = g.truth(2, f);
        let (a, b) = (g.make(ty, 2, f), g.make(ty, 2, f));
        writeln!(
            out,
            "fn f{f}(a: f32, b: f64, c: i64, d: {ty}) -> {ty} {{
    let mut x: {ty} = {first};
    for i in 0..{} {{
        x = if {cond} {{ x + {a} }} else {{ {b} }};
        if x != x {{ return d; }}
    }}
    x * {then}
}}",
            1 + g.below(4)
        )
        .unwrap();
        for _ in 0..4 {
            writeln!(
                main,
                "    print(\"{ty}\", {f}, to_bits(f{f}({}, {}, {}, {})));",
                g.number(),
                g.number(),
                g.below(9) as i64 - 4,
                g.number()
            )
            .unwrap();
        }
    }
    write!(out, "\nfn main() {{\n{main}}}\n").unwrap();
    out
}

struct Maker(u64);

impl Maker {
    fn below(&mut self, n: usize) -> usize {
        self.0 = next(self.0);
        (self.0 >> 11) as usize % n
    }

    /// A constant that both types hold.
    fn number(&mut self) -> &'static str {
        const ALL: [&str; 14] = [
            "0.0",
            "-0.0",
            "1.0",
            "-1.5",
            "0.1",
            "2.5",
            "1e-40",
            "3e38",
            "-7.25",
            "16777217.0",
            "1e-3",
            "123456.789",
            "3",
            "-2",
        ];
        ALL[self.below(ALL.len())]
    }

    /// An expression of the type `ty` in function `f`, which may call those before it.
    fn make(&mut self, ty: &str, depth: usize, f: usize) -> String {
        if depth == 0 {
            return match self.below(5) {
                0 => format!("{ty}(a)"),
                1 => format!("{ty}(b)"),
                2 => "d".replace('d', if ty == "f32" { "a" } else { "b" }),
                3 => format!("{ty}(c)"),
                _ => format!("{ty}({})", self.number()),
            };
        }
        let sub = |g: &mut Self| g.make(ty, depth - 1, f);
        match self.below(12) {
            0..=5 => {
                let (l, r) = (sub(self), sub(self));
                let op = ["+", "-", "*", "/", "%", "+"][self.below(6)];
                format!("({l} {op} {r})")
            }
            6 => format!("(-{})", sub(self)),
            7 => {
                let name = ["abs", "sqrt", "round", "floor", "ceil"][self.below(5)];
                format!("{name}({})", sub(self))
            }
            8 => {
                let (l, r) = (sub(self), sub(self));
                format!("(if {} {{ {l} }} else {{ {r} }})", self.truth(depth - 1, f))
            }
            9 => {
                let other = if ty == "f32" { "f64" } else { "f32" };
                format!("{ty}({})", self.make(other, depth - 1, f))
            }
            10 => format!(
                "{ty}({})",
                ["W", "V", "(W + 1.5)", "(V * W)"][self.below(4)]
            ),
            _ => {
                let (l, r) = (sub(self), self.number());
                format!("({l} + {r})")
            }
        }
    }

    fn truth(&mut self, depth: usize, f: usize) -> String {
        let ty = ["f32", "f64"][self.below(2)];
        let (l, r) = (
            self.make(ty, depth.min(1), f),
            self.make(ty, depth.min(1), f),
        );
        let op = COMPARED[self.below(6)].1;
        if self.below(4) == 0 {
            format!("!({l} {op} {r})")
        } else {
            format!("{l} {op} {r}")
        }
    }
}

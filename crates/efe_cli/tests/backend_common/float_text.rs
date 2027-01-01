//! Programs that print floats, and that make other numbers of them, with what has to come. Rust
//! computes that, so a mistake that the backend and the interpreter shared would show too.
//!
//! Unlike in `floats.rs`, each float is shown by `print`, and every NaN has the same text.

use std::fmt::Write;

use super::floats::Table;
use super::whole::{Cases, Stop, TYPES, Type, main, off};

/// What `print` shows for an `f64`. Rust's own text has the same rules.
fn wide(x: f64) -> String {
    format!("{x:?}")
}

fn slim(x: f32) -> String {
    format!("{x:?}")
}

/// What it shows for a float without a type: an `f32`, or an `f64` if an `f32` would be an
/// infinity.
fn untyped(x: f64) -> String {
    if (x as f32).is_infinite() && x.is_finite() {
        wide(x)
    } else {
        slim(x as f32)
    }
}

/// The functions that print one number of each type by its bits, and the same one with the other
/// sign.
const BY_BITS: &str = "\
fn wide(b: u64) { print(f64_from_bits(b), f64_from_bits(b ^ 0x8000000000000000)); }
fn slim(b: u32) { print(f32_from_bits(b), f32_from_bits(b ^ 0x80000000)); }
";

fn add_wide(want: &mut String, b: u64) {
    let (x, y) = (f64::from_bits(b), f64::from_bits(b ^ (1 << 63)));
    writeln!(want, "{} {}", wide(x), wide(y)).unwrap();
}

fn add_slim(want: &mut String, b: u32) {
    let (x, y) = (f32::from_bits(b), f32::from_bits(b ^ (1 << 31)));
    writeln!(want, "{} {}", slim(x), slim(y)).unwrap();
}

/// Every power of 2 of both types, and the numbers beside each. The last one is an infinity, and
/// the number before that is the largest.
pub fn powers() -> Table {
    let source = format!(
        "{BY_BITS}
fn wides(b: u64) {{ wide(b - 1); wide(b); wide(b + 1); }}
fn slims(b: u32) {{ slim(b - 1); slim(b); slim(b + 1); }}
fn main() {{
    for k in 0..52 {{ wides(1_u64 << k); }}
    for e in 1..2048 {{ wides(u64(e) << 52); }}
    for k in 0..23 {{ slims(1_u32 << k); }}
    for e in 1..256 {{ slims(u32(e) << 23); }}
}}
"
    );
    let mut want = String::new();
    for b in (0..52).map(|k| 1 << k).chain((1..2048).map(|e| e << 52)) {
        for b in [b - 1, b, b + 1] {
            add_wide(&mut want, b);
        }
    }
    for b in (0..23).map(|k| 1 << k).chain((1..256).map(|e| e << 23)) {
        for b in [b - 1, b, b + 1] {
            add_slim(&mut want, b);
        }
    }
    Table { source, want }
}

/// Numbers that are hard to print: with many digits or few, near a tie, or the last of their kind.
const HARD: [&str; 16] = [
    "0.1",
    "0.3",
    "1e23",
    "9.5367431640625e-7",
    "9007199254740992.0",
    "123456789.125",
    "1.1754943508222875e-38",
    "1.1754942e-38",
    "1.4e-45",
    "2.2250738585072014e-308",
    "2.225073858507201e-308",
    "4.9406564584124654e-324",
    "3.4028234663852886e38",
    "1.7976931348623157e308",
    "33554432.0",
    "8589934592.0",
];

/// The limits between plain digits and an exponent, each power of ten near them, and [`HARD`]. Each
/// is printed without a type as it is, and with the two numbers on both sides in both types.
pub fn limits() -> Table {
    let mut all: Vec<String> = (-8..=20).map(|e| format!("1e{e}")).collect();
    all.extend(HARD.map(str::to_owned));
    let mut source = format!("{BY_BITS}fn yes() -> bool {{ true }}\n");
    let (mut body, mut want) = (String::new(), String::new());
    for (k, digits) in all.iter().enumerate() {
        let x: f64 = digits.parse().unwrap();
        writeln!(
            source,
            "let G{k} = if yes() {{ {digits} }} else {{ 1.5 }};\nlet N{k} = if yes() {{ -{digits} }} else {{ 1.5 }};"
        )
        .unwrap();
        writeln!(body, "    print(G{k}, N{k}, {digits}, -{digits});").unwrap();
        let (a, b) = (untyped(x), untyped(-x));
        writeln!(want, "{a} {b} {a} {b}").unwrap();
        for by in -2_i32..=2 {
            let b = x.to_bits().wrapping_add_signed(by.into());
            writeln!(body, "    wide({b});").unwrap();
            add_wide(&mut want, b);
            let b = (x as f32).to_bits().wrapping_add_signed(by);
            writeln!(body, "    slim({b});").unwrap();
            add_slim(&mut want, b);
        }
    }
    write!(source, "\nfn main() {{\n{body}}}\n").unwrap();
    Table { source, want }
}

/// How many floats one round of [`random`] prints.
pub const A_ROUND: usize = 8;

/// Floats of both types: random bits, numbers from 1 to 2^60, numbers with three digits behind the
/// point, and whole ones. The program makes the same numbers as Rust.
pub fn random(seed: u64, rounds: usize) -> Table {
    let source = format!(
        "fn next(s: u64) -> u64 {{
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}}
fn both(x: f64) {{ print(x, f32(x)); }}
fn main() {{
    let mut s: u64 = {seed};
    for i in 0..{rounds} {{
        s = next(s);
        print(f64_from_bits(s), f32_from_bits(u32(s >> 32)));
        both(f64_from_bits((s & 0x800FFFFFFFFFFFFF) | ((0x3FF + s % 60) << 52)));
        both(f64(i64(s % 2000000001) - 1000000000) / 1000.0);
        both(f64(s >> (s % 64)));
    }}
}}
"
    );
    let mut want = String::new();
    let mut s = seed;
    for _ in 0..rounds {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let first = (f64::from_bits(s), f32::from_bits((s >> 32) as u32));
        writeln!(want, "{} {}", wide(first.0), slim(first.1)).unwrap();
        for x in [
            f64::from_bits((s & 0x800f_ffff_ffff_ffff) | ((0x3ff + s % 60) << 52)),
            ((s % 2_000_000_001) as i64 - 1_000_000_000) as f64 / 1000.0,
            (s >> (s % 64)) as f64,
        ] {
            writeln!(want, "{} {}", wide(x), slim(x as f32)).unwrap();
        }
    }
    Table { source, want }
}

// ----- Conversions -----

/// The floats at the limits of each whole type, and beside them, in order. Also some around 0, the
/// largest ones, both infinities and a NaN, which is the last.
fn edges() -> Vec<f64> {
    let mut some = vec![
        0.0,
        0.5,
        1.0,
        1.5,
        2.5,
        5e-324,
        9_007_199_254_740_992.0,
        4_503_599_627_370_497.5,
        1e300,
        f64::MAX,
        f64::INFINITY,
    ];
    for t in &TYPES[..9] {
        for limit in [t.low, t.high] {
            some.extend([-1.0, -0.5, 0.0, 0.5, 1.0].map(|by| limit as f64 + by));
        }
    }
    let mut all = Vec::new();
    for x in some {
        for by in -1..=1 {
            let near = f64::from_bits(x.to_bits().wrapping_add_signed(by));
            all.extend([near, -near]);
        }
    }
    in_order(all)
}

/// Each number once, and one NaN behind them.
fn in_order(mut all: Vec<f64>) -> Vec<f64> {
    all.retain(|x| !x.is_nan());
    all.sort_by(f64::total_cmp);
    all.dedup_by_key(|x| x.to_bits());
    all.push(f64::NAN);
    all
}

/// Why `x` can't become a `t`, as `Stop` has it, or `None` if it can.
fn refused(x: f64, t: Type) -> Option<String> {
    let Type { name, low, high } = t;
    if x.is_nan() {
        return Some(format!("can't convert NaN to `{name}`|"));
    }
    let whole = x.trunc();
    if t.has(whole as i128) {
        return None;
    }
    // The limits are compared as `f64`s, and the largest `i64` and `u64` are no `f64`s. So 2^63 and
    // 2^64 pass that step. The next one has whole numbers, and shows one.
    let shown = if whole == high as f64 {
        (whole as i128).to_string()
    } else {
        wide(x)
    };
    Some(format!(
        "can't convert {shown} to `{name}`, which holds {low} to {high}|"
    ))
}

/// Every edge of both types into every whole type.
pub fn conversions() -> Cases {
    let mut out = Cases::new("float_conversions");
    let doubles = edges();
    let mut singles = Vec::new();
    for x in &doubles {
        let bits = (*x as f32).to_bits();
        singles
            .extend([-1, 0, 1].map(|by| f64::from(f32::from_bits(bits.wrapping_add_signed(by)))));
    }
    let singles = in_order(singles);
    let most = doubles.len().max(singles.len());
    let (mut all, mut one) = (String::new(), String::new());
    writeln!(one, "    let k = (n - 1) % {most};").unwrap();
    writeln!(one, "    let t = (n - 1) / {most};").unwrap();
    for (s, (from, bits, values)) in [("f64", "u64", &doubles), ("f32", "u32", &singles)]
        .into_iter()
        .enumerate()
    {
        write!(
            out.source,
            "fn value_{from}(k: i64) -> {from} {{\n    let bits: {bits} = match k {{\n"
        )
        .unwrap();
        for (k, &x) in values.iter().enumerate() {
            let b = if from == "f64" {
                x.to_bits()
            } else {
                (x as f32).to_bits().into()
            };
            writeln!(out.source, "        {k} => {b},").unwrap();
        }
        write!(
            out.source,
            "        _ => 0,\n    }};\n    {from}_from_bits(bits)\n}}\nfn of_{from}(t: i64, k: i64) {{\n    let x = value_{from}(k);\n"
        )
        .unwrap();
        for (t, &ty) in TYPES[..9].iter().enumerate() {
            let name = ty.name;
            writeln!(
                out.source,
                "    if t == {t} {{ print(\"{from}\", k, {name}(x)); }}"
            )
            .unwrap();
            // They are in order, so those that fit are a range of them.
            let fits = |x: &f64| refused(*x, ty).is_none();
            let first = values.iter().position(fits).expect("one that fits");
            let end = values.iter().rposition(fits).expect("one that fits") + 1;
            writeln!(
                all,
                "        for k in {first}..{end} {{ of_{from}({t}, k); }}"
            )
            .unwrap();
            for (k, &x) in values.iter().enumerate() {
                let Some(why) = refused(x, ty) else {
                    writeln!(out.fits, "{from} {k} {}", x.trunc() as i128).unwrap();
                    continue;
                };
                assert!(!(first..end).contains(&k), "{x} as {name}");
                let off = off(ty, x.trunc() as i128);
                // The stops of one group are a few of their kind. Just past the largest `i64` and
                // `u64` each number is a group, since the first of them has another text.
                let group = if x.is_nan() {
                    format!("{from} {name} NaN")
                } else if ty.high >= i64::MAX.into() && (1..=1 << 41).contains(&off) {
                    format!("{from} {name} {k}")
                } else {
                    format!("{from} {name}")
                };
                out.stops.push(Stop {
                    case: (s * 9 + t) * most + k + 1,
                    group,
                    off,
                    why,
                });
            }
        }
        out.source += "}\n";
        writeln!(one, "    if t / 9 == {s} {{ of_{from}(t % 9, k); }}").unwrap();
    }
    out.source += &main(&all, &one);
    out
}

/// Floats without a type that an `f32` holds, as a program writes them.
const HELD: [&str; 11] = [
    "0.0",
    "-0.0",
    "1.5",
    "0.1",
    "-2.5",
    "1e-46",
    "3.4028235e38",
    // The last one below the middle between the largest `f32` and 2^128.
    "3.4028235677973362e38",
    "1.0 / 0.0",
    "-1.0 / 0.0",
    "0.0 / 0.0",
];
/// Some that are too large for it. The first is the middle, which rounds up.
const TOO_LARGE: [&str; 6] = [
    "3.4028235677973366e38",
    "-3.4028235677973366e38",
    "3.402823567797337e38",
    "1e39",
    "-1e300",
    "1.7976931348623157e308",
];

/// The value of an entry of the two lists.
fn value(written: &str) -> f64 {
    let one = |s: &str| s.parse::<f64>().unwrap();
    written
        .split_once(" / ")
        .map_or_else(|| one(written), |(a, b)| one(a) / one(b))
}

/// Each place where a float without a type becomes an `f32`, with `X` for the number.
const MEETS: [&str; 5] = [
    "print(same(X));",
    "print(X + 0.0_f32);",
    "let v: f32 = X; print(v);",
    "let w = X * 1.0; print(same(w), w);",
    "let w = X * 1.0; print(w * 1.0_f32);",
];

/// Floats without a type and the whole types they become.
const WHOLE: [(&str, Type); 21] = [
    ("2.5", TYPES[0]),
    ("-8.9", TYPES[0]),
    ("8.0", TYPES[0]),
    ("-0.9", TYPES[7]),
    ("-1.0", TYPES[7]),
    ("300.5", TYPES[7]),
    ("65535.9", TYPES[4]),
    ("-128.9", TYPES[1]),
    ("128.0", TYPES[1]),
    ("32767.5", TYPES[2]),
    ("-32769.0", TYPES[2]),
    ("4294967295.9", TYPES[5]),
    ("4294967296.0", TYPES[5]),
    ("1e300", TYPES[3]),
    ("9223372036854774784.0", TYPES[6]),
    ("9223372036854775808.0", TYPES[6]),
    ("-9223372036854775808.0", TYPES[6]),
    ("9223372036854775808.0", TYPES[8]),
    ("18446744073709549568.0", TYPES[8]),
    ("18446744073709551616.0", TYPES[8]),
    ("0.0 / 0.0", TYPES[8]),
];

/// Floats without a type: where they meet an `f32`, with `f32(…)` around them, and as whole numbers.
pub fn adapted() -> Cases {
    let mut out = Cases::new("float_adapted");
    out.source = "fn yes() -> bool { true }\nfn same(a: f32) -> f32 { a }\n".to_owned();
    let (mut all, mut one) = (String::new(), String::new());
    // The code of each case that stops, and why.
    let mut stops: Vec<(String, String)> = Vec::new();
    for (k, written) in HELD.iter().chain(&TOO_LARGE).enumerate() {
        let x = value(written);
        writeln!(
            out.source,
            "let G{k} = if yes() {{ {written} }} else {{ 1.0 }};"
        )
        .unwrap();
        // With `f32(…)` a number that is too large becomes an infinity.
        writeln!(all, "        print(G{k}, f32(G{k}), f64(G{k}));").unwrap();
        writeln!(out.fits, "{} {} {}", untyped(x), slim(x as f32), wide(x)).unwrap();
        for (m, place) in MEETS.iter().enumerate() {
            let code = place.replace('X', &format!("G{k}"));
            if k >= HELD.len() {
                let why = format!(
                    "can't convert {} to `f32`, whose largest finite value is 3.4028235e38|",
                    wide(x)
                );
                stops.push((code, why));
                continue;
            }
            writeln!(all, "        if yes() {{ {code} }}").unwrap();
            // Only `-0.0 + 0.0` is another number than before.
            let shown = slim(if m == 1 { x as f32 + 0.0 } else { x as f32 });
            if m == 3 {
                writeln!(out.fits, "{shown} {}", untyped(x)).unwrap();
            } else {
                writeln!(out.fits, "{shown}").unwrap();
            }
        }
    }
    for (k, (written, t)) in WHOLE.into_iter().enumerate() {
        let (name, x) = (t.name, value(written));
        writeln!(
            out.source,
            "let H{k} = if yes() {{ {written} }} else {{ 1.0 }};"
        )
        .unwrap();
        if let Some(why) = refused(x, t) {
            stops.push((format!("print({name}(H{k}));"), why));
        } else {
            writeln!(all, "        print({name}(H{k}), {name}({written}));").unwrap();
            writeln!(out.fits, "{0} {0}", x.trunc() as i128).unwrap();
        }
    }
    for (i, (code, why)) in stops.into_iter().enumerate() {
        let case = i + 1;
        writeln!(one, "    if n == {case} {{ {code} }}").unwrap();
        out.stops.push(Stop {
            case,
            group: case.to_string(),
            off: 0,
            why,
        });
    }
    out.source += &main(&all, &one);
    out
}

//! The text of floats in native programs: what `rt.print` and `rt.fail` write for the bits of a float, against
//! what the interpreter prints for the same number.
//!
//! **No float is printed by the program itself.** Its runtime has a change: `print` of a `u64` takes it as the
//! bits of a float. So these tests say what the runtime does, whatever the backend covers.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::process::Command;

use backend_common::native::{Cases, WHICH, build, folder, interpreter, output, show, write};
use backend_common::random::seeds;
use backend_common::{compile_tool, compile_with, program, raw, runtime, stops};

/// The runtime with these bodies for `print` of a `u64` and of an `i64`.
fn changed(uint: &str, int: &str) -> String {
    runtime(&|path, text| {
        if path != "print.efe" {
            return text;
        }
        let mut text = format!("import fail;\n{text}");
        for (head, old, new) in [
            ("uint(v: u64) {", "    output.number(v);\n}", uint),
            (
                "int(v: i64) {",
                "    if v < 0 {\n        output.byte(45);\n    }\n    output.number(wide.size(v));\n}",
                int,
            ),
        ] {
            let old = format!("\npub fn {head}\n{old}\n");
            assert_eq!(text.matches(&old).count(), 1, "{old}");
            text = text.replace(&old, &format!("\npub fn {head}\n{new}\n}}\n"));
        }
        text
    })
}

/// How a program shows the bits `b` as a float of a type: natively, and in the interpreter.
///
/// The interpreter has no way from bits to a float without a type. So `w` says there what one prints as, and
/// `UNTYPED` has some real ones.
const NATIVE: &str = "\
fn d(b: u64) { print(b); }
fn s(b: u64) { print((b % 4294967296) | 0xFFFFFFFF00000000); }
fn w(b: u64) { print(i64_from_bits(b)); }
";
const INTERPRETER: &str = "\
fn d(b: u64) { print(f64_from_bits(b)); }
fn s(b: u64) { print(f32_from_bits(u32(b % 4294967296))); }
fn w(b: u64) {
    let x = f64_from_bits(b);
    let y = f32(x);
    if x - x == 0.0 && y - y != 0.0 { print(x); } else { print(y); }
}
";

/// The runtime for `NATIVE`. Only a NaN has an `f64` with all of its upper 32 bits set.
fn by_bits() -> String {
    changed(
        "    if v / 4294967296 == 4294967295 { f32(v % 4294967296); } else { f64(v); }",
        "    weak(19, if v < 0 { 18446744073709551615 - u64(-1 - v) } else { u64(v) });",
    )
}

/// Runs a program natively, with `NATIVE` in front of it, and in the interpreter with the other functions.
/// `main` is the body of `main`, and the constants come after it. Both have to print the same. Gives back
/// the lines.
#[track_caller]
fn same_text(test: &str, before: &str, main: &str, constants: &[(&str, f64)]) -> Vec<String> {
    let source = |head: &str, last: &dyn Fn(&(&str, f64)) -> String| {
        let last: String = constants.iter().map(last).collect();
        program(&format!("{head}{before}\nfn main() {{\n{main}{last}}}\n"))
    };
    let native = source(NATIVE, &|c| format!("    w({});\n", c.1.to_bits()));
    let want = source(INTERPRETER, &|c| format!("    print({});\n", c.0));
    let folder = folder(test);
    write(&folder, &want);
    let want = output(&mut interpreter(&folder, &want));
    assert_eq!(want.status.code(), Some(0), "{}", show(&want));
    let got = compile_with(&by_bits(), &raw(), &[native]).remove(0);
    let native = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
    let [want, got] = [&want, &native].map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    for (n, (got, want)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "{test}, line {}", n + 1);
    }
    assert!(native.stderr.is_empty(), "{test}: {}", show(&native));
    assert_eq!(native.status.code(), Some(0), "{test}");
    assert_eq!(got.len(), want.len(), "{test}");
    got.lines().map(str::to_owned).collect()
}

/// A number with its neighbours and its opposite.
const NEAR: &str = "
fn near_d(b: u64) { d(b - 1); d(b); d(b + 1); d(b | 0x8000000000000000); }
fn near_s(b: u64) { s(b - 1); s(b); s(b + 1); s(b | 0x80000000); }
fn near_w(b: u64) { w(b - 1); w(b); w(b + 1); w(b | 0x8000000000000000); }
";

/// Every power of 2 of both types, with its neighbours: below one the floats are twice as dense. Also every
/// exponent with one more bit, which gives many decimals that end, and so ties.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn digits_of_powers_of_two() {
    let main = "    let mut i: u64 = 0;
    while i < 52 { near_d(1_u64 << i); near_w(1_u64 << i); i = i + 1; }
    i = 1;
    while i < 2048 {
        near_d(i << 52);
        near_w(i << 52);
        d((i << 52) | (1_u64 << (i % 52)));
        i = i + 1;
    }
    i = 0;
    while i < 23 { near_s(1_u64 << i); i = i + 1; }
    i = 1;
    while i < 256 {
        near_s(i << 23);
        let mut k: u64 = 0;
        while k < 23 { s((i << 23) | (1_u64 << k)); k = k + 1; }
        i = i + 1;
    }
";
    let lines = same_text("digits_of_powers_of_two", NEAR, main, &[]);
    assert_eq!(lines.len(), 52 * 8 + 2047 * 9 + 23 * 4 + 255 * (4 + 23));
    // The smallest and the largest of both types, an infinity and a NaN are among them.
    for text in [
        "5e-324",
        "1.7976931348623157e308",
        "1e-45",
        "3.4028235e38",
        "-inf",
        "NaN",
        "0.0",
    ] {
        assert!(lines.iter().any(|l| l == text), "{text}");
    }
}

/// `f64`s whose text depends on one rule, by their bits.
const SPECIAL_F64: [u64; 24] = [
    1 << 63,               // -0.0
    0xfff8_0000_0000_0000, // a NaN with a sign
    0x7ff0_0000_0000_0001, // one that signals
    // Two texts are equally near, and the upper one is taken.
    4_494_592_428_115_755_008, // 2^-25
    4_832_362_400_168_542_209, // 2^50 + 0.25
    4_835_888_363_076_113_947,
    4_836_849_398_886_449_327,
    4_836_308_224_212_960_327,
    4_832_937_739_404_308_695,
    4_831_791_572_648_300_198,
    // A shorter text lies just at the end of what reads back. It counts for an even number,
    4_852_296_224_631_184_698,
    4_857_847_198_419_694_604,
    4_865_943_263_191_581_246,
    4_857_025_239_878_123_264,
    4_856_662_382_117_573_644,
    // and not for an odd one.
    4_856_739_560_147_023_775,
    4_853_654_008_150_216_469,
    4_851_780_838_677_352_769,
    4_853_720_599_614_185_273,
    4_857_937_216_511_618_999,
    // Around 2^63 and 2^64, where errors show floats.
    0x43df_ffff_ffff_ffff,
    0x43e0_0000_0000_0001,
    0x43ef_ffff_ffff_ffff,
    0x43f0_0000_0000_0001,
];

/// The same for `f32`.
const SPECIAL_F32: [u32; 20] = [
    1 << 31,
    0xffc0_0000,
    0x7f80_0001,
    // Ties.
    0x3980_0000, // 2^-12
    1_244_066_589,
    1_244_322_421,
    1_248_777_517,
    1_244_418_065,
    1_244_655_695,
    // An end that counts,
    1_280_366_580,
    1_359_376_200,
    1_282_654_476,
    1_312_901_952,
    1_312_413_228,
    // and one that doesn't.
    1_286_570_289,
    1_312_308_403,
    1_298_534_587,
    1_284_500_833,
    1_286_711_179,
    0x7f7f_ffff,
];

/// Floats without a type, as the interpreter has them.
const UNTYPED: [(&str, f64); 15] = [
    ("0.1 + 0.2", 0.1 + 0.2),
    ("1.0 / 3.0", 1.0 / 3.0),
    ("16777217.0", 16777217.0),
    ("16777219.0", 16777219.0),
    ("3.4028235677973362e38", 3.4028235677973362e38),
    ("3.4028235677973366e38", 3.4028235677973366e38),
    ("-3.4028235677973366e38", -3.4028235677973366e38),
    ("1e39", 1e39),
    ("1e300", 1e300),
    ("1e-45", 1e-45),
    ("1e-46", 1e-46),
    ("-1e-46", -1e-46),
    ("7.006492321624085e-46", 7.006492321624085e-46), // 2^-150, half of the smallest `f32`
    ("7.006492321624087e-46", 7.006492321624087e-46),
    ("1.1754943157898259e-38", 1.1754943157898259e-38), // halfway to the smallest normal one
];

/// Every power of 10 of both types with its neighbours, so also 1e-4 and 1e16, where the form of the text
/// changes, and the numbers that have a rule of their own.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn digits_of_powers_of_ten() {
    let mut main = String::new();
    let mut count = 0;
    for p in -323..=308 {
        let x: f64 = format!("1e{p}").parse().expect("a number");
        writeln!(main, "    near_d({});", x.to_bits()).unwrap();
        count += 4;
        if (-45..=38).contains(&p) {
            let single: f32 = format!("1e{p}").parse().expect("a number");
            writeln!(main, "    near_s({});", single.to_bits()).unwrap();
            writeln!(main, "    near_w({});", x.to_bits()).unwrap();
            count += 8;
        }
    }
    for bits in SPECIAL_F64 {
        writeln!(main, "    d({bits});\n    w({bits});").unwrap();
    }
    for bits in SPECIAL_F32 {
        writeln!(main, "    s({bits});").unwrap();
    }
    main += "    d(0);\n    s(0);\n    w(0);\n";
    count += 2 * SPECIAL_F64.len() + SPECIAL_F32.len() + 3 + UNTYPED.len();
    let lines = same_text("digits_of_powers_of_ten", NEAR, &main, &UNTYPED);
    assert_eq!(lines.len(), count);
    for text in [
        "0.0001",
        "9.999999999999999e-5",
        "9999999999999998.0",
        "1e16",
        "1e23",
        "2.9802322387695313e-8",
        "0.00024414063",
        "-0.0",
    ] {
        assert!(lines.iter().any(|l| l == text), "{text}");
    }
}

/// Random numbers: any bits, sizes from 2^-20 to 2^60, and quotients of small numbers, which are short.
///
/// `EFE_SEEDS=100..140 EFE_DIGITS=50000 cargo test --release -p efe_cli --test backend_run_digits random`
/// runs others, and more of each.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn digits_of_random_floats() {
    let rounds: usize = match std::env::var("EFE_DIGITS") {
        Ok(n) => n.parse().expect("a number"),
        Err(_) => 3000,
    };
    let next =
        "fn next(s: u64) -> u64 { let a = s ^ (s << 13); let b = a ^ (a >> 7); b ^ (b << 17) }";
    for seed in seeds() {
        let first = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let main = format!(
            "    let mut x: u64 = {first};
    let mut i = 0_i64;
    while i < {rounds} {{
        x = next(x);
        d(x);
        s(x >> 32);
        w(x);
        x = next(x);
        let size = 1003 + (x >> 52) % 80;
        d((x % 0x10000000000000) | (size << 52));
        s((x % 0x800000) | ((size - 896) << 23));
        w((x % 0x10000000000000) | (((x >> 52) % 300 + 860) << 52));
        x = next(x);
        d(to_bits(f64(x % 1000000) / 1000.0));
        s(u64(to_bits(f32(x % 10000) / 100.0)));
        i = i + 1;
    }}
"
        );
        let test = format!("digits_of_random_floats{seed}");
        assert_eq!(same_text(&test, next, &main, &[]).len(), 8 * rounds);
    }
}

/// The whole types, with their codes and limits.
const WHOLE: [(&str, u64, i128, i128); 9] = [
    ("i4", 2, -8, 7),
    ("i8", 3, i8::MIN as i128, i8::MAX as i128),
    ("i16", 4, i16::MIN as i128, i16::MAX as i128),
    ("i32", 5, i32::MIN as i128, i32::MAX as i128),
    ("i64", 6, i64::MIN as i128, i64::MAX as i128),
    ("u8", 7, 0, u8::MAX as i128),
    ("u16", 8, 0, u16::MAX as i128),
    ("u32", 9, 0, u32::MAX as i128),
    ("u64", 10, 0, u64::MAX as i128),
];

/// Floats without a type that are too large for a float type, with its code.
const TOO_LARGE: [(&str, u64, &str); 11] = [
    ("f32", 13, "1e300"),
    ("f32", 13, "-1e39"),
    ("f32", 13, "3.4028235677973366e38"),
    ("f32", 13, "1.7976931348623157e308"),
    ("f16", 11, "65520.0"),
    ("f16", 11, "-1e5"),
    ("bf16", 12, "3.4e38"),
    ("bf16", 12, "1e300"),
    ("f8e4m3", 15, "500.0"),
    ("f8e5m2", 16, "70000.5"),
    ("f8e5m2", 16, "-1e16"),
];

/// A float that doesn't fit a type: the message, which is the interpreter's, and no hint. Exactly 2^63 and 2^64
/// are shown as whole numbers for `i64` and `u64`, and the floats beside them aren't.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn errors_show_floats() {
    // The code of the type, the bits, and a program that fails in the interpreter.
    let mut cases: Vec<(u64, u64, String)> = Vec::new();
    for (name, code, low, high) in WHOLE {
        let above = ((high + 1) as f64).to_bits();
        // Beside -2^63 the floats are 2048 apart.
        let below = if name == "i64" { low - 2048 } else { low - 1 };
        for bits in [
            f64::NAN.to_bits(),
            f64::NAN.to_bits() | 1 << 63,
            f64::INFINITY.to_bits(),
            f64::NEG_INFINITY.to_bits(),
            1e300_f64.to_bits(),
            (-1.5e20_f64).to_bits(),
            above,
            above + 1,
            (below as f64).to_bits(),
        ] {
            let src = format!(
                "fn f(x: f64) {{ print({name}(x)); }}\nfn main() {{ f(f64_from_bits({bits})); }}\n"
            );
            cases.push((code, bits, src));
        }
    }
    for (name, code, text) in TOO_LARGE {
        let x: f64 = text.parse().expect("a number");
        let src = format!(
            "fn c(x: i64) -> bool {{ x == 1 }}\nlet G = if c(1) {{ {text} }} else {{ 1.5 }};\n\
             fn main() {{ let x: {name} = 1.5; print(x * G); }}\n"
        );
        cases.push((code, x.to_bits(), src));
    }

    let arms = |pick: &dyn Fn(&(u64, u64, String)) -> u64| -> String {
        let arm = |(k, c)| format!("        {k} => {},\n", pick(c));
        cases.iter().enumerate().map(arm).collect()
    };
    let src = format!(
        "fn code(k: i64) -> i64 {{\n    match k {{\n{}        _ => 0,\n    }}\n}}\n\
         fn bits(k: i64) -> u64 {{\n    match k {{\n{}        _ => 0,\n    }}\n}}\n\
         fn main() {{ print(code(which()), bits(which())); }}\n",
        arms(&|c| c.0),
        arms(&|c| c.1),
    );
    // The first number of the `print` is kept at +64, where the digits of a float come later.
    let runtime = changed(
        "    let to = raw.load64(raw.state() + 64);
    if to < 11 { fail.convert_float(v, to); } else { fail.adapt_float(v, to); }",
        "    raw.store64(raw.state() + 64, u64(v));",
    );
    let source = |which: &str| program(&format!("{src}{which}"));
    let got = compile_with(&runtime, &raw(), &[source(WHICH)]).remove(0);
    let native = Cases::of("errors_show_floats", &got, &source);
    let mut messages = Vec::new();
    for (k, (_, _, src)) in cases.iter().enumerate() {
        let want = stops(&compile_tool(src), &[]);
        let ran = output(&mut native.native(k));
        assert_eq!(ran.status.code(), Some(3), "{src}{}", show(&ran));
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        let first = said.lines().next().unwrap_or("");
        assert_eq!(first, format!("runtime error: {want}"), "{src}");
        assert!(!said.contains("= help"), "{said}");
        messages.push(want);
    }
    for part in [
        "can't convert NaN to `i4`",
        "can't convert 9223372036854775808 to `i64`, which holds -9223372036854775808 to 9223372036854775807",
        "can't convert 9.223372036854778e18 to `i64`, which",
        "can't convert -9.223372036854778e18 to `i64`, which",
        "can't convert 18446744073709551616 to `u64`, which holds 0 to 18446744073709551615",
        "can't convert 1.8446744073709556e19 to `u64`, which",
        "can't convert 2147483648.0 to `i32`, which",
        "can't convert -inf to `u8`, which",
        "can't convert 1e300 to `f32`, whose largest finite value is 3.4028235e38",
    ] {
        let found = messages.iter().any(|m| m.contains(part));
        assert!(found, "{part}: {messages:#?}");
    }
}

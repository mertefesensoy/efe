//! The `f64` functions. 2^64 arguments can't be checked, so their error is measured: at the
//! reference points, and in sweeps against the integers of `exact64.rs`.
//!
//! Longer sweeps run by hand, in a release build. Each item is a function, the first and the last
//! argument, and how many blocks of 2^20 between them, evenly spread over the patterns:
//!
//! ```text
//! EFE_MATH_SWEEP=exp:0.001:700:64,sin:1:1e300:64 \
//!     cargo test --release -p efe_cli --test runtime_math a_sweep -- --nocapture
//! ```
//!
//! `exp:0.001:700:64:0-15` is the first quarter of the first item: the blocks 0 to 15 of the 64. So a long
//! sweep can stop and go on. `EFE_MATH_THREADS` is the number of threads, 4 unless it is set.

use std::fmt::Write as _;
use std::sync::LazyLock;

use efe_ir::Module;

use super::exact64::{self, Exact, INFINITY, NAN, error};
use super::{
    STEP, blocks, compile, decode, hex, imports, in_parallel, on_a_large_stack, run, sections,
};

struct Function {
    name: &'static str,
    module: &'static str,
    exact: fn(u64) -> Exact,
    /// The largest error it may have, in steps between `f64`s. The record derives it.
    bound: f64,
    /// Ranges that the short sweep covers closely, besides one over all patterns.
    ranges: &'static [(f64, f64)],
    /// Argument and result, as bits. By C's Annex F, and by hand: no script made them.
    special: &'static [(u64, u64)],
}

const ONE: u64 = 0x3FF0_0000_0000_0000;
const SIGN: u64 = 1 << 63;
const LARGEST: u64 = INFINITY - 1;

/// NaNs with and without a payload and a sign, quiet and signalling.
const NANS: [u64; 6] = [
    NAN,
    NAN | SIGN,
    INFINITY + 1,
    (INFINITY + 1) | SIGN,
    u64::MAX,
    0x7FF8_0000_DEAD_BEEF,
];

const FUNCTIONS: &[Function] = &[
    Function {
        name: "exp",
        module: "exp64",
        exact: exact64::exp,
        bound: 0.55,
        // The last range has results below the normal ones.
        ranges: &[(0.001, 709.7), (-0.001, -708.3), (-708.3, -745.2)],
        special: &[
            (0, ONE),
            (SIGN, ONE),
            (1, ONE),
            (SIGN | 1, ONE),
            (INFINITY, INFINITY),
            (SIGN | INFINITY, 0),
            (LARGEST, INFINITY),
            (SIGN | LARGEST, 0),
        ],
    },
    Function {
        name: "log",
        module: "log64",
        exact: exact64::log,
        bound: 0.55,
        // The last range is below the normal numbers.
        ranges: &[(0.5, 2.0), (0.98, 0.999), (1.001, 1.02), (5e-324, 2.2e-308)],
        special: &[
            (0, SIGN | INFINITY),
            (SIGN, SIGN | INFINITY),
            (ONE, 0),
            (INFINITY, INFINITY),
            (SIGN | INFINITY, NAN),
            (SIGN | ONE, NAN),
            (SIGN | 1, NAN),
            (SIGN | LARGEST, NAN),
        ],
    },
    Function {
        name: "sin",
        module: "sincos64",
        exact: exact64::sin,
        bound: 0.55,
        ranges: &[(0.001, 1000.0)],
        special: &[
            (0, 0),
            (SIGN, SIGN),
            (1, 1),
            (SIGN | 1, SIGN | 1),
            (INFINITY, NAN),
            (SIGN | INFINITY, NAN),
        ],
    },
    Function {
        name: "cos",
        module: "sincos64",
        exact: exact64::cos,
        bound: 0.55,
        ranges: &[(0.001, 1000.0)],
        special: &[
            (0, ONE),
            (SIGN, ONE),
            (1, ONE),
            (SIGN | 1, ONE),
            (INFINITY, NAN),
            (SIGN | INFINITY, NAN),
        ],
    },
    Function {
        name: "tanh",
        module: "tanh64",
        exact: exact64::tanh,
        bound: 0.65,
        ranges: &[(0.001, 20.0), (0.05, 0.4)],
        special: &[
            (0, 0),
            (SIGN, SIGN),
            (1, 1),
            (SIGN | 1, SIGN | 1),
            (INFINITY, ONE),
            (SIGN | INFINITY, SIGN | ONE),
            (LARGEST, ONE),
            (SIGN | LARGEST, SIGN | ONE),
        ],
    },
];

/// The imports of an entry, and the body of its `call`, which picks a function by name.
fn dispatch() -> (String, String) {
    let body = FUNCTIONS.iter().fold(String::new(), |mut out, f| {
        let (n, module) = (f.name, f.module);
        let _ = writeln!(
            out,
            "    if name == \"{n}\" {{ return {module}_module.{n}64(x); }}"
        );
        out
    });
    (imports(), body + "    x")
}

/// `<function> <bits>…` prints the bits of each result, one on a line.
static SCALAR: LazyLock<Module> = LazyLock::new(|| {
    let (imports, body) = dispatch();
    let entry = format!(
        "{imports}
fn call(name: str, x: f64) -> f64 {{
{body}
}}
fn main(args: list[str]) {{
    for i in 1..len(args) {{
        print(to_bits(call(args[0], f64_from_bits(parse_u64(args[i])))));
    }}
}}
"
    );
    compile(false, &entry)
});

/// `<function> list <bits>…` or `<function> sweep <first> <stride> <count>` prints the results of
/// these arguments, or of the patterns `first + i * stride`. Each is ten characters.
static WIDE: LazyLock<Module> = LazyLock::new(|| {
    let (imports, body) = dispatch();
    let entry = format!(
        "{imports}
fn call(name: str, x: tensor[f64; _]) -> tensor[f64; _] {{
{body}
}}
fn show(bits: tensor[u64; _]) {{
    let n = len(bits);
    let shifts = [0_u64, 7, 14, 21, 28, 35, 42, 49, 56, 63];
    let groups = (expand(reshape(bits, n, 1), n, 10) >> shifts) & 0x7F;
    print(from_utf8(reshape(u8(groups), 10 * n)));
}}
fn main(args: list[str]) {{
    if args[1] == \"list\" {{
        let mut bits = u64(zeros(len(args) - 2));
        for i in 2..len(args) {{ bits[i - 2] = parse_u64(args[i]); }}
        show(to_bits(call(args[0], f64_from_bits(bits))));
    }} else {{
        let first = parse_u64(args[2]);
        let stride = parse_u64(args[3]);
        let mut offsets = u64(zeros({STEP}));
        for i in 0..{STEP} {{ offsets[i] = wrapping_mul(u64(i), stride); }}
        for i in 0..parse_i64(args[4]) / {STEP} {{
            let start = wrapping_add(first, wrapping_mul(u64(i * {STEP}), stride));
            show(to_bits(call(args[0], f64_from_bits(wrapping_add(offsets, start)))));
        }}
    }}
}}
"
    );
    compile(true, &entry)
});

fn wide_list(name: &str, codes: &[u64]) -> Vec<u64> {
    let mut args = [name, "list"].map(str::to_owned).to_vec();
    args.extend(codes.iter().map(u64::to_string));
    let got = decode(&on_a_large_stack(|| run(&WIDE, &args)), codes.len(), 10);
    assert_eq!(got.len(), codes.len());
    got
}

fn scalars(name: &str, codes: &[u64]) -> Vec<u64> {
    let mut args = vec![name.to_owned()];
    args.extend(codes.iter().map(u64::to_string));
    let out = on_a_large_stack(|| run(&SCALAR, &args));
    let out = String::from_utf8(out).expect("numbers");
    out.lines().map(|l| l.parse().expect("a number")).collect()
}

/// A line of `[f64]`: the argument, the nearest result, and the exact one less that, in
/// steps between `f64`s.
struct Point {
    x: u64,
    y: u64,
    rest: f64,
}

fn points(name: &str) -> Vec<Point> {
    sections(name)["f64"]
        .iter()
        .map(|line| {
            let part: Vec<&str> = line.split(' ').collect();
            Point {
                x: hex(part[0]),
                y: hex(part[1]),
                rest: part[2].parse::<f64>().expect("a number") / 65536.0,
            }
        })
        .collect()
}

/// A finite `f64`'s place among all of them, in order.
fn place(bits: u64) -> i64 {
    let size = i64::try_from(bits & !SIGN).expect("63 bits");
    if bits & SIGN == 0 { size } else { -size }
}

#[test]
fn f64_results_are_within_their_bound() {
    for f in FUNCTIONS {
        let points = points(f.name);
        let codes: Vec<u64> = points.iter().map(|p| p.x).collect();
        let (mut worst, mut off) = ((0.0, 0), 0);
        for (p, got) in points.iter().zip(wide_list(f.name, &codes)) {
            #[allow(clippy::cast_precision_loss)]
            let error = ((place(got) - place(p.y)) as f64 - p.rest).abs();
            if error > worst.0 {
                worst = (error, p.x);
            }
            off += usize::from(got != p.y);
            assert!(
                error <= f.bound,
                "{}({:016x}) is {got:016x}, {error:.3} ulp from the exact value",
                f.name,
                p.x
            );
        }
        println!(
            "{}: {} points, {off} not the nearest, the largest error is {:.4} ulp at {:016x}",
            f.name,
            points.len(),
            worst.0,
            worst.1
        );
        assert!(points.len() >= 900 && worst.0 > 0.49);
    }
}

/// The special values, with every bit of a NaN.
#[test]
fn special_values_of_f64() {
    for f in FUNCTIONS {
        let mut cases = f.special.to_vec();
        cases.extend(NANS.map(|x| (x, NAN)));
        let codes: Vec<u64> = cases.iter().map(|c| c.0).collect();
        for got in [wide_list(f.name, &codes), scalars(f.name, &codes)] {
            assert_eq!(got.len(), cases.len());
            for ((x, want), got) in cases.iter().zip(got) {
                assert!(
                    got == *want,
                    "{}({x:016x}): {got:016x}, not {want:016x}",
                    f.name
                );
            }
        }
        for (x, want) in cases {
            assert!(error(want, (f.exact)(x)) < 0.5, "{}({x:016x})", f.name);
        }
    }
}

#[test]
fn the_scalar_form_of_f64_gives_the_same() {
    for f in FUNCTIONS {
        let codes: Vec<u64> = points(f.name).iter().map(|p| p.x).collect();
        assert_eq!(
            scalars(f.name, &codes),
            wide_list(f.name, &codes),
            "{}",
            f.name
        );
    }
}

/// The size of ln x for some x, in units of 2^(e - 120), rounded down: by `exact.log` with 300 bits. The
/// distances to the bounds are far smaller than what the reference files show. The first two lie 7.9
/// and 9.05 units above `low`, the most in 66,001 arguments.
const LOGARITHMS: &[(u64, i32, u128)] = &[
    (
        0x3FF3_ECA4_B397_FEDA,
        -4,
        0x382_7B38_9E61_1842_9AAE_8603_93CB_CC6B,
    ),
    (
        0x3FF0_7E82_8CFF_E1E6,
        -7,
        0x3E4_C3BD_21A0_B45D_3A28_2F91_4B86_8791,
    ),
    (
        0x3FE8_0000_0000_0000,
        -2,
        0x126_9621_134D_B927_83BE_B767_6C0A_A9C2,
    ),
    (
        0x3FF0_0000_0000_0001,
        -53,
        0x1FF_FFFF_FFFF_FFF0_0000_0000_0000_AAAA,
    ),
    (
        0x0000_0000_0000_0001,
        4,
        0x2E87_0A88_DAE3_86C7_2B4F_D477_3C09_14EE,
    ),
    (
        0x7FEF_FFFF_FFFF_FFFF,
        4,
        0x2C5C_85FD_F473_DE6A_7278_ECE6_00FC_BBAB,
    ),
];

#[test]
fn the_bounds_of_a_logarithm_hold() {
    for (x, unit, size) in LOGARITHMS {
        let Exact::Near { low, above, e, .. } = exact64::log(*x) else {
            panic!("ln {x:016x} is a number");
        };
        assert_eq!(e, *unit, "{x:016x}");
        assert!(low <= *size && *size < low + above, "{x:016x}: {low:x}");
    }
}

/// The integers of `exact64.rs` against the reference files, which Python made: both give the
/// same distance between the nearest `f64` and the exact result.
#[test]
fn the_integer_bounds_agree_with_the_reference() {
    for f in FUNCTIONS {
        for p in points(f.name) {
            let error = error(p.y, (f.exact)(p.x));
            assert!(
                (error - p.rest.abs()).abs() < 1e-3,
                "{}({:016x}): {error}, not {}",
                f.name,
                p.x,
                p.rest
            );
        }
    }
}

/// The largest errors among `count` arguments, and how many results aren't the nearest.
struct Swept {
    worst: Vec<(f64, u64)>,
    off: usize,
}

/// The results at the patterns `first + i * stride`. `count` is a multiple of [`STEP`]. Call it on a
/// large stack.
fn results(f: &Function, first: u64, stride: u64, count: usize) -> Vec<u64> {
    let mut args = [f.name, "sweep"].map(str::to_owned).to_vec();
    args.extend([first.to_string(), stride.to_string(), count.to_string()]);
    let got = decode(&run(&WIDE, &args), STEP, 10);
    assert_eq!(got.len(), count);
    got
}

/// Results for `the_same_bits_on_every_system`: of each function over all patterns, over its
/// ranges, and of the scalar form.
pub fn some_results() -> Vec<u64> {
    let mut out = Vec::new();
    for f in FUNCTIONS {
        let mut sweeps = vec![(12345, u64::MAX / STEP as u64)];
        sweeps.extend(f.ranges.iter().map(|(first, last)| {
            let (first, last) = (first.to_bits(), last.to_bits());
            (first, (last - first) / STEP as u64)
        }));
        for (first, stride) in sweeps {
            out.extend(on_a_large_stack(|| results(f, first, stride, STEP)));
        }
        let codes: Vec<u64> = (0..256).map(|i| i * (u64::MAX / 256)).collect();
        out.extend(scalars(f.name, &codes));
    }
    out
}

/// Compares the results at the patterns `first + i * stride` with the integers. `count` is a
/// multiple of [`STEP`]. Call it on a large stack.
fn sweep(f: &Function, first: u64, stride: u64, count: usize) -> Swept {
    let got = results(f, first, stride, count);
    let (mut x, mut worst, mut off) = (first, Vec::new(), 0);
    for y in got {
        let error = error(y, (f.exact)(x));
        assert!(
            error <= f.bound,
            "{}({x:016x}) is {y:016x}, {error:.3} ulp from the exact value",
            f.name
        );
        off += usize::from(error > 0.5);
        worst.push((error, x));
        if worst.len() >= 4096 {
            keep_worst(&mut worst);
        }
        x = x.wrapping_add(stride);
    }
    keep_worst(&mut worst);
    Swept { worst, off }
}

fn keep_worst(errors: &mut Vec<(f64, u64)>) {
    errors.sort_by(|a, b| b.0.total_cmp(&a.0));
    errors.truncate(8);
}

#[test]
fn a_sweep_over_f64() {
    let Ok(items) = std::env::var("EFE_MATH_SWEEP") else {
        // Every size and sign, and then each range.
        for f in FUNCTIONS {
            let n = 4 * STEP;
            let mut sweeps = vec![(12345, u64::MAX / n as u64)];
            sweeps.extend(f.ranges.iter().map(|(first, last)| {
                let (first, last) = (first.to_bits(), last.to_bits());
                (first, (last - first) / n as u64)
            }));
            let errors: Vec<String> = sweeps
                .iter()
                .map(|(first, stride)| on_a_large_stack(|| sweep(f, *first, *stride, n)))
                .map(|swept| format!("{:.4}", swept.worst[0].0))
                .collect();
            println!(
                "{}: the largest errors are {} ulp",
                f.name,
                errors.join(", ")
            );
        }
        return;
    };
    for item in items.split(',').filter(|i| !i.starts_with("pow")) {
        let part: Vec<&str> = item.split(':').collect();
        let f = FUNCTIONS.iter().find(|f| f.name == part[0]);
        let f = f.unwrap_or_else(|| panic!("no function `{}`", part[0]));
        let bits = |s: &str| s.parse::<f64>().expect("a number").to_bits();
        let (first, last) = (bits(part[1]), bits(part[2]));
        let (all, from, n) = blocks(&part[3..].join(":"));
        let block = 1 << 20;
        // Below 0 the patterns grow with the size too.
        let stride = ((last - first) / (all as u64 * block)).max(1);
        let swept = in_parallel(n, |i| {
            sweep(
                f,
                first + (from + i) as u64 * block * stride,
                stride,
                1 << 20,
            )
        });
        let off: usize = swept.iter().map(|s| s.off).sum();
        let mut worst: Vec<(f64, u64)> = swept.into_iter().flat_map(|s| s.worst).collect();
        keep_worst(&mut worst);
        println!(
            "{item}: {} arguments, {off} not the nearest, the largest errors:",
            n << 20
        );
        for (error, x) in &worst {
            println!("    {error:.5} ulp at 0x{x:016X}, {:e}", f64::from_bits(*x));
        }
    }
}

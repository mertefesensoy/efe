//! The math functions of the runtime, `runtime/math/`, written in Efe
//! (docs/implementations/2026-12-24-runtime-math.md).
//!
//! Each function is one chain of scalar operations. Run one argument at a time, the
//! interpreter needs about 0.15 ms in a debug build, so most tests run a *wide* form: the
//! same source with each scalar type of a signature turned into a tensor. One test checks
//! that both forms agree.
//!
//! **NaN.** The IR text lets an operation give any NaN. So where an `f32` result is compared
//! with a reference, any NaN counts as any other (`same`). The functions themselves always
//! return one pattern for each type, which `one_nan_for_each_type` checks bit by bit, and
//! the comparisons of the narrow types do too.
//!
//! All 2^32 arguments of `f32` run only by hand, in a release build:
//!
//! ```text
//! EFE_MATH_ALL=exp EFE_MATH_LOG=exp.log \
//!     cargo test --release -p efe_cli --test runtime_math every_f32 -- --nocapture
//! ```
//!
//! - `EFE_MATH_ALL` is `all`, or names functions with commas between them. A part is 2^20
//!   arguments, by their bits, and `sin:920-2039` asks for these parts of `sin` only;
//! - `EFE_MATH_LOG` is a file that gets a line for each finished part. Parts it already lists
//!   are skipped, so repeat the command until none is left;
//! - `EFE_MATH_MINUTES` is when a run stops taking new parts, 5 unless it is set;
//! - `EFE_MATH_THREADS` is the number of threads, 4 unless it is set.

#[path = "runtime_math/double.rs"]
mod double;
#[path = "runtime_math/exact.rs"]
mod exact;
#[path = "runtime_math/exact64.rs"]
mod exact64;
#[path = "runtime_math/power.rs"]
mod power;
#[path = "runtime_math/power64.rs"]
mod power64;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use efe_interp::Options;
use efe_ir::{BinOp, Builtin, Module, OpKind, Region};

/// The modules of `runtime/math`, each after the ones it imports.
const FILES: &[&str] = &[
    "tables", "parts", "exp", "log", "sincos", "tanh", "parts64", "exp64", "log64", "sincos64",
    "tanh64", "pow32", "pow64",
];

/// A function, its results by integers alone, and what it gives for special arguments.
struct Function {
    name: &'static str,
    module: &'static str,
    exact: fn(u32) -> exact::Verdict,
    /// The hash of the code ([`code`]) that gave the nearest `f32` for all 2^32 arguments.
    checked: Option<u64>,
    /// Argument and result, as bits. By C's Annex F, and by hand: no script made them.
    special: &'static [(u32, u32)],
}

const FUNCTIONS: &[Function] = &[
    Function {
        name: "exp",
        module: "exp",
        exact: exact::exp,
        checked: Some(0xB64B_216F_6F55_D24D),
        special: &[
            (0x0000_0000, 0x3F80_0000), // 0: 1
            (0x8000_0000, 0x3F80_0000), // -0: 1
            (0x0000_0001, 0x3F80_0000), // the smallest subnormals: 1
            (0x8000_0001, 0x3F80_0000),
            (0x7F80_0000, 0x7F80_0000), // infinity: infinity
            (0xFF80_0000, 0x0000_0000), // -infinity: 0
            (0x7F7F_FFFF, 0x7F80_0000), // the largest: infinity
            (0xFF7F_FFFF, 0x0000_0000), // the lowest: 0
            (0x7FC0_0000, exact::NAN),
            (0xFFC0_0000, exact::NAN),
            (0x7F80_0001, exact::NAN),
            (0xFFFF_FFFF, exact::NAN),
        ],
    },
    Function {
        name: "log",
        module: "log",
        exact: exact::log,
        checked: Some(0x4929_DB3D_4D7A_B5F6),
        special: &[
            (0x0000_0000, 0xFF80_0000), // 0: -infinity
            (0x8000_0000, 0xFF80_0000), // -0: -infinity
            (0x3F80_0000, 0x0000_0000), // 1: 0, not -0
            (0x7F80_0000, 0x7F80_0000), // infinity: infinity
            (0xFF80_0000, exact::NAN),  // -infinity
            (0xBF80_0000, exact::NAN),  // -1
            (0x8000_0001, exact::NAN),  // the largest number below 0
            (0xFF7F_FFFF, exact::NAN),  // the lowest
            (0x7FC0_0000, exact::NAN),
            (0xFFC0_0000, exact::NAN),
            (0x7F80_0001, exact::NAN),
            (0xFFFF_FFFF, exact::NAN),
        ],
    },
    Function {
        name: "sin",
        module: "sincos",
        exact: exact::sin,
        checked: Some(0x6F39_6FE2_5134_37FB),
        special: &[
            (0x0000_0000, 0x0000_0000), // 0: 0
            (0x8000_0000, 0x8000_0000), // -0: -0
            (0x0000_0001, 0x0000_0001), // the smallest subnormals: themselves
            (0x8000_0001, 0x8000_0001),
            (0x7F80_0000, exact::NAN), // the infinities
            (0xFF80_0000, exact::NAN),
            (0x7FC0_0000, exact::NAN),
            (0xFFC0_0000, exact::NAN),
            (0x7F80_0001, exact::NAN),
            (0xFFFF_FFFF, exact::NAN),
        ],
    },
    Function {
        name: "cos",
        module: "sincos",
        exact: exact::cos,
        checked: Some(0x6F39_6FE2_5134_37FB),
        special: &[
            (0x0000_0000, 0x3F80_0000), // 0: 1
            (0x8000_0000, 0x3F80_0000), // -0: 1
            (0x0000_0001, 0x3F80_0000), // the smallest subnormals: 1
            (0x8000_0001, 0x3F80_0000),
            (0x7F80_0000, exact::NAN), // the infinities
            (0xFF80_0000, exact::NAN),
            (0x7FC0_0000, exact::NAN),
            (0xFFC0_0000, exact::NAN),
            (0x7F80_0001, exact::NAN),
            (0xFFFF_FFFF, exact::NAN),
        ],
    },
    Function {
        name: "tanh",
        module: "tanh",
        exact: exact::tanh,
        checked: Some(0x5150_C941_56C9_03F3),
        special: &[
            (0x0000_0000, 0x0000_0000), // 0: 0
            (0x8000_0000, 0x8000_0000), // -0: -0
            (0x0000_0001, 0x0000_0001), // the smallest subnormals: themselves
            (0x8000_0001, 0x8000_0001),
            (0x7F80_0000, 0x3F80_0000), // infinity: 1
            (0xFF80_0000, 0xBF80_0000), // -infinity: -1
            (0x7F7F_FFFF, 0x3F80_0000), // the largest: 1
            (0xFF7F_FFFF, 0xBF80_0000), // the lowest: -1
            (0x7FC0_0000, exact::NAN),
            (0xFFC0_0000, exact::NAN),
            (0x7F80_0001, exact::NAN),
            (0xFFFF_FFFF, exact::NAN),
        ],
    },
];

/// The narrow types: their unsigned type, and the bits of infinity and of the one NaN that
/// the functions return.
const NARROW: [(&str, &str, u32, u32); 4] = [
    ("f16", "u16", 0x7C00, 0x7E00),
    ("bf16", "u16", 0x7F80, 0x7FC0),
    ("f8e4m3", "u8", 0x7E, 0x7F), // no infinity: 448
    ("f8e5m2", "u8", 0x7C, 0x7E),
];

/// The folder with `runtime/math`. `EFE_MATH_ROOT` names another one, so that a planted fault
/// can be tried in a copy.
fn root() -> PathBuf {
    std::env::var_os("EFE_MATH_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    )
}

fn read(path: &str) -> String {
    let path = root().join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

// ----- Compiling -----

/// The source of a module with the scalar types of its signatures as tensors of rank 1.
/// What the operations do to each element is what they do to a scalar.
fn widen(source: &str) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let mut line = line.to_owned();
        if line.starts_with("fn ") || line.starts_with("pub fn ") {
            for t in ["f32", "f64", "u32", "u64", "bool"] {
                for (from, to) in [
                    (format!(": {t},"), format!(": tensor[{t}; _],")),
                    (format!(": {t})"), format!(": tensor[{t}; _])")),
                    (format!("-> {t} {{"), format!("-> tensor[{t}; _] {{")),
                ] {
                    line = line.replace(&from, &to);
                }
            }
        }
        // Every element has the same `quarter`: it says which function is meant.
        out += &line.replace("quarter: tensor[u64; _]", "quarter: u64");
        out.push('\n');
    }
    out
}

/// The body of `parts.at`, and one that reads a table with a tensor of indices.
const AT: &str = "\n    table[i]\n";
const WIDE_AT: &str = "\n    sum(embed(reshape(table, len(table), 1), i), axis: -1)\n";

fn compile(wide: bool, entry: &str) -> Module {
    let mut sources = efe_resolve::Sources::default();
    for name in FILES {
        let mut text = read(&format!("runtime/math/{name}.efe"));
        if wide && *name != "tables" {
            text = widen(&text);
        }
        if wide && *name == "parts" {
            assert_eq!(text.matches(AT).count(), 1, "`parts.at` changed");
            text = text.replace(AT, WIDE_AT);
        }
        sources.push(
            Some(format!("math.{name}")),
            format!("math/{name}.efe"),
            &text,
        );
    }
    sources.push(None, "entry.efe".to_owned(), entry);
    let parsed = sources.parse();
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, &sources, None);
    assert!(!resolved.has_errors(), "{:#?}", resolved.diagnostics);
    let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, &sources);
    assert!(!checked.has_errors(), "{:#?}", checked.diagnostics);
    let module =
        efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked).expect("it lowers");
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}");
    module
}

/// The imports of an entry: every module of functions.
fn imports() -> String {
    FILES[2..].iter().fold(String::new(), |mut out, name| {
        let _ = writeln!(out, "import math.{name} as {name}_module;");
        out
    })
}

/// The imports of an entry, and the body of its `call`, which picks a function by name.
fn dispatch() -> (String, String) {
    let (imports, mut body) = (imports(), String::new());
    for f in FUNCTIONS {
        let (n, module) = (f.name, f.module);
        let _ = writeln!(
            body,
            "    if name == \"{n}\" {{ return {module}_module.{n}32(x); }}"
        );
    }
    (imports, body + "    x")
}

/// `<function> <bits>…` prints the bits of each result, one on a line.
static SCALAR: LazyLock<Module> = LazyLock::new(|| {
    let (imports, body) = dispatch();
    let entry = format!(
        "{imports}
fn call(name: str, x: f32) -> f32 {{
{body}
}}
fn main(args: list[str]) {{
    for i in 1..len(args) {{
        print(to_bits(call(args[0], f32_from_bits(parse_u32(args[i])))));
    }}
}}
"
    );
    compile(false, &entry)
});

/// `<function> <type> list <bits>…` or `<function> <type> range <first> <count>` prints the
/// results of these arguments of the type, or of `count` patterns from `first` on. Each is
/// five characters: 7 bits each, the low ones first.
static WIDE: LazyLock<Module> = LazyLock::new(|| {
    let (imports, body) = dispatch();
    let mut narrow = String::new();
    for (t, u, ..) in NARROW {
        let _ = writeln!(
            narrow,
            "    if t == \"{t}\" {{ return u32(to_bits({t}(call(name, f32({t}_from_bits({u}(bits))))))); }}"
        );
    }
    let entry = format!(
        "{imports}
fn call(name: str, x: tensor[f32; _]) -> tensor[f32; _] {{
{body}
}}
// A narrow type computes in `f32` and rounds the result once more.
fn results(name: str, t: str, bits: tensor[u32; _]) -> tensor[u32; _] {{
{narrow}    to_bits(call(name, f32_from_bits(bits)))
}}
fn show(bits: tensor[u32; _]) {{
    let n = len(bits);
    let groups = (expand(reshape(bits, n, 1), n, 5) >> [0_u32, 7, 14, 21, 28]) & 0x7F;
    print(from_utf8(reshape(u8(groups), 5 * n)));
}}
fn main(args: list[str]) {{
    if args[2] == \"list\" {{
        let mut bits = u32(zeros(len(args) - 3));
        for i in 3..len(args) {{ bits[i - 3] = parse_u32(args[i]); }}
        show(results(args[0], args[1], bits));
    }} else {{
        let first = parse_u32(args[3]);
        let count = parse_i64(args[4]);
        // Small steps, which stay in the processor's cache.
        let step = if count < {STEP} {{ count }} else {{ {STEP} }};
        let mut offsets = u32(zeros(step));
        for i in 0..step {{ offsets[i] = u32(i); }}
        for i in 0..count / step {{
            show(results(args[0], args[1], first + u32(i * step) + offsets));
        }}
    }}
}}
"
    );
    compile(true, &entry)
});

/// `<function> <type> <first> <stride> <count>` prints the bits of the results of `count` patterns of a
/// narrow type, `stride` apart, one on a line. This is what a backend has to do for one number.
static NARROW_SCALAR: LazyLock<Module> = LazyLock::new(|| {
    let (imports, body) = dispatch();
    let results = NARROW.iter().fold(String::new(), |mut out, (t, u, ..)| {
        let _ = writeln!(
            out,
            "    if t == \"{t}\" {{ return u32(to_bits({t}(call(name, f32({t}_from_bits({u}(bits))))))); }}"
        );
        out
    });
    let entry = format!(
        "{imports}
fn call(name: str, x: f32) -> f32 {{
{body}
}}
fn result(name: str, t: str, bits: u32) -> u32 {{
{results}    bits
}}
fn main(args: list[str]) {{
    let first = parse_u32(args[2]);
    let stride = parse_u32(args[3]);
    for i in 0..parse_i64(args[4]) {{
        print(result(args[0], args[1], first + u32(i) * stride));
    }}
}}
"
    );
    compile(false, &entry)
});

/// How many results of a range the wide program computes and prints at once.
const STEP: usize = 4096;

// ----- Running -----

/// Runs `f` on a thread as large as `efe run`'s.
fn on_a_large_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn a thread")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// The results of `work` for 0 to n - 1, in any order, from `EFE_MATH_THREADS` large threads.
fn in_parallel<T: Send>(n: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::env::var("EFE_MATH_THREADS").map_or(4, |n| n.parse().expect("a number"));
    let next = AtomicUsize::new(0);
    let some = || {
        let next = || Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < n);
        std::iter::from_fn(next).map(&work).collect::<Vec<T>>()
    };
    std::thread::scope(|scope| {
        let start = |_| scope.spawn(|| on_a_large_stack(some));
        let threads: Vec<_> = (0..threads).map(start).collect();
        let all = threads.into_iter().map(|t| t.join().expect("no failure"));
        all.flatten().collect()
    })
}

/// The blocks of 2^20 that an item of `EFE_MATH_SWEEP` asks for: how many the whole sweep has, the
/// first one, and how many to do now. `64` is all of 64, and `64:16-31` the second quarter of them.
fn blocks(item: &str) -> (usize, usize, usize) {
    let number = |s: &str| s.parse::<usize>().expect("a number of blocks");
    let Some((all, range)) = item.split_once(':') else {
        return (number(item), 0, number(item));
    };
    let (first, last) = range.split_once('-').expect("a range as 16-31");
    let (all, first, last) = (number(all), number(first), number(last));
    assert!(first <= last && last < all, "the last block is {}", all - 1);
    (all, first, last - first + 1)
}

fn run(program: &Module, args: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    efe_interp::run_with_args(program, args, &mut out, &Options::default())
        .unwrap_or_else(|stop| panic!("the program stopped: {stop:?}"));
    out
}

/// The results a wide program printed, `per_line` on each line but a shorter last one. Each
/// is `width` characters: 7 bits each, the low ones first.
fn decode(out: &[u8], per_line: usize, width: usize) -> Vec<u64> {
    // Any byte of a result may be `\n`, so the lines are found by their length.
    out.chunks(width * per_line + 1)
        .flat_map(|line| {
            let (end, results) = line.split_last().expect("a chunk isn't empty");
            assert!(
                *end == b'\n' && results.len() % width == 0,
                "a line ends early"
            );
            results
                .chunks_exact(width)
                .map(|g| g.iter().rev().fold(0, |v, b| v << 7 | u64::from(*b)))
        })
        .collect()
}

fn low32(v: u64) -> u32 {
    u32::try_from(v).expect("32 bits")
}

fn wide_list(name: &str, t: &str, codes: &[u32]) -> Vec<u32> {
    let mut args = [name, t, "list"].map(str::to_owned).to_vec();
    args.extend(codes.iter().map(u32::to_string));
    let got = decode(&on_a_large_stack(|| run(&WIDE, &args)), codes.len(), 5);
    assert_eq!(got.len(), codes.len());
    got.into_iter().map(low32).collect()
}

/// `count` is below [`STEP`] or a multiple of it. Call it on a large stack.
fn wide_range(name: &str, t: &str, first: u32, count: usize) -> Vec<u32> {
    let args = [name, t, "range", &first.to_string(), &count.to_string()].map(str::to_owned);
    let got = decode(&run(&WIDE, &args), count.min(STEP), 5);
    assert_eq!(got.len(), count);
    got.into_iter().map(low32).collect()
}

fn scalars(name: &str, codes: &[u32]) -> Vec<u32> {
    let mut args = vec![name.to_owned()];
    args.extend(codes.iter().map(u32::to_string));
    let out = on_a_large_stack(|| run(&SCALAR, &args));
    let out = String::from_utf8(out).expect("numbers");
    out.lines().map(|l| l.parse().expect("a number")).collect()
}

// ----- Comparing -----

/// Whether two `f32`s are the same bits, or both a NaN.
fn same(a: u32, b: u32) -> bool {
    a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
}

/// A result of a narrow type with every NaN as the one that the references hold.
fn one_nan(t: &str, bits: u32) -> u32 {
    let (_, u, infinity, nan) = NARROW
        .into_iter()
        .find(|n| n.0 == t)
        .expect("a narrow type");
    let size = if u == "u8" { 0x7F } else { 0x7FFF };
    if bits & size > infinity { nan } else { bits }
}

/// How many bits the exponent and the mantissa of a narrow type have.
fn widths(t: &str) -> (i32, i32) {
    match t {
        "f16" => (5, 10),
        "bf16" => (8, 7),
        "f8e4m3" => (4, 3),
        "f8e5m2" => (5, 2),
        _ => panic!("no narrow type `{t}`"),
    }
}

/// An `f32` rounded to a narrow type, by shifts alone: to nearest, ties to even. What is too large
/// becomes infinity, or in `f8e4m3` 448.
fn narrowed(t: &str, bits: u32) -> u32 {
    let (.., infinity, nan) = NARROW.into_iter().find(|n| n.0 == t).expect("a type");
    let (e, m) = widths(t);
    let (sign, size) = (bits >> 31 << (e + m), bits & 0x7FFF_FFFF);
    if size > 0x7F80_0000 {
        return nan;
    }
    if size == 0x7F80_0000 {
        return sign | infinity;
    }
    // The size is n 2^last, and a step there in the narrow type is 2^step.
    let field = (size >> 23).max(1);
    let n = u64::from(size - ((field - 1) << 23));
    let last = field as i32 - 150;
    let lowest = 2 - (1 << (e - 1)) - m;
    let step = (64 - n.leading_zeros() as i32 + last - m - 1).max(lowest);
    let drop = step - last;
    let q = if drop <= 0 {
        n << -drop
    } else if drop > 40 {
        0
    } else {
        (n + (1 << (drop - 1)) - 1 + (n >> drop & 1)) >> drop
    };
    // A mantissa with all bits in use adds 1 to the exponent field itself.
    let code = (((step - lowest) as u32) << m) + low32(q);
    sign | code.min(infinity)
}

/// FNV-1a, 64 bits.
fn fnv1a(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// A finite `f32`'s place among all of them, in order.
fn place(bits: u32) -> i64 {
    let size = i64::from(bits & 0x7FFF_FFFF);
    if bits >> 31 == 1 { -size } else { size }
}

// ----- The reference files -----

/// The lines of each section of a reference file.
fn sections(name: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut section = None;
    for line in read(&format!("runtime/math/reference/{name}.txt")).lines() {
        if let Some(t) = line.strip_prefix('[') {
            section = Some(t.trim_end_matches(']').to_owned());
        } else if !line.is_empty() && !line.starts_with('#') {
            let t = section.clone().expect("a line before the first section");
            out.entry(t).or_default().push(line.to_owned());
        }
    }
    out
}

fn hex(s: &str) -> u64 {
    u64::from_str_radix(s, 16).unwrap_or_else(|_| panic!("`{s}` isn't hex"))
}

fn hex32(s: &str) -> u32 {
    low32(hex(s))
}

/// A line of `[f32]`: the argument, the nearest result, and the exact one less that, in
/// steps between `f32`s.
struct Point {
    x: u32,
    y: u32,
    rest: f64,
}

fn points(name: &str) -> Vec<Point> {
    sections(name)["f32"]
        .iter()
        .map(|line| {
            let part: Vec<&str> = line.split(' ').collect();
            Point {
                x: hex32(part[0]),
                y: hex32(part[1]),
                rest: part[2].parse::<f64>().expect("a number") / 65536.0,
            }
        })
        .collect()
}

// ----- Tests -----

#[test]
fn f32_results_are_the_nearest() {
    for f in FUNCTIONS {
        let points = points(f.name);
        let codes: Vec<u32> = points.iter().map(|p| p.x).collect();
        let mut worst = (0.0, 0);
        for (p, got) in points.iter().zip(wide_list(f.name, "f32", &codes)) {
            // How far the result is from the exact value, in steps between `f32`s.
            #[allow(clippy::cast_precision_loss)]
            let error = ((place(got) - place(p.y)) as f64 - p.rest).abs();
            if error > worst.0 {
                worst = (error, p.x);
            }
            assert!(
                got == p.y,
                "{}({:08x}) is {got:08x}, {error:.3} ulp from the exact value, not {:08x}",
                f.name,
                p.x,
                p.y
            );
        }
        println!(
            "{}: {} points, the largest error is {:.4} ulp at {:08x}",
            f.name,
            points.len(),
            worst.0,
            worst.1
        );
        assert!(points.len() >= 900 && worst.0 > 0.49 && worst.0 <= 0.5);
    }
}

#[test]
fn special_values() {
    for f in FUNCTIONS {
        let codes: Vec<u32> = f.special.iter().map(|s| s.0).collect();
        for got in [wide_list(f.name, "f32", &codes), scalars(f.name, &codes)] {
            assert_eq!(got.len(), codes.len());
            for ((x, want), got) in f.special.iter().zip(got) {
                assert!(
                    same(got, *want),
                    "{}({x:08x}): {got:08x}, not {want:08x}",
                    f.name
                );
            }
        }
    }
}

/// Bit by bit: x86 and ARM make different NaNs, and the later comparison of two platforms
/// needs one.
#[test]
fn one_nan_for_each_type() {
    for f in FUNCTIONS {
        let mut codes = vec![0x7F80_0001, 0x7FBF_FFFF, 0x7FC0_0000, 0x7FFF_FFFF];
        codes.extend(codes.clone().iter().map(|c| c | 1 << 31));
        // Arguments outside the domain.
        codes.extend(f.special.iter().filter(|s| s.1 == exact::NAN).map(|s| s.0));
        for got in [wide_list(f.name, "f32", &codes), scalars(f.name, &codes)] {
            assert_eq!(got, vec![exact::NAN; codes.len()], "{}", f.name);
        }
        for (t, u, infinity, nan) in NARROW {
            let sign = if u == "u8" { 0x80 } else { 0x8000 };
            let codes: Vec<u32> = (infinity + 1..sign).flat_map(|c| [c, c | sign]).collect();
            let got = wide_list(f.name, t, &codes);
            assert_eq!(got, vec![nan; codes.len()], "{} of {t}", f.name);
        }
    }
}

/// `parts.round32` on sums that are the middle between two `f32`s, or a tiny step beside it.
/// Rounded to an `f64` first, such a sum is the middle itself, and the step is lost.
#[test]
fn a_sum_is_rounded_once() {
    let entry = "import math.parts as parts;
fn main(args: list[str]) {
    for i in 0..len(args) / 2 {
        let high = f64_from_bits(parse_u64(args[2 * i]));
        let low = f64_from_bits(parse_u64(args[2 * i + 1]));
        print(to_bits(parts.round32(high, low)));
    }
}
";
    let two = exact64::two;
    // A middle; the `f32`s below and above it, as bits; and whether the lower one is even.
    let middles = [
        (1.0 + two(-24), 0x3F80_0000, 0x3F80_0001, true),
        (1.0 + 3.0 * two(-24), 0x3F80_0001, 0x3F80_0002, false),
        (2.0 - two(-24), 0x3FFF_FFFF, 0x4000_0000, false),
        (two(-150), 0x0000_0000, 0x0000_0001, true),
        (3.0 * two(-150), 0x0000_0001, 0x0000_0002, false),
        (two(-126) - two(-150), 0x007F_FFFF, 0x0080_0000, false),
        (two(128) - two(103), 0x7F7F_FFFF, 0x7F80_0000, false),
    ];
    let mut cases = vec![(0.0, 0.0, 0), (1.0, two(-90), 0x3F80_0000)];
    for (middle, below, above, even) in middles {
        for (sign, s) in [(1.0, 0), (-1.0, 1 << 31)] {
            let (m, step) = (sign * middle, sign * middle * two(-70));
            cases.push((m, 0.0, s | if even { below } else { above }));
            cases.push((m, step, s | above));
            cases.push((m, -step, s | below));
            // One `f64` beside the middle, and a quarter of a step back towards it.
            let beside = |bits: u64| sign * f64::from_bits(bits);
            let (down, up) = (beside(middle.to_bits() - 1), beside(middle.to_bits() + 1));
            cases.push((down, m * two(-56), s | below));
            cases.push((up, -m * two(-56), s | above));
        }
    }
    let args: Vec<String> = cases
        .iter()
        .flat_map(|(high, low, _)| [high, low].map(|v| v.to_bits().to_string()))
        .collect();
    let program = compile(false, entry);
    let out = String::from_utf8(on_a_large_stack(|| run(&program, &args))).expect("numbers");
    let got: Vec<u32> = out.lines().map(|l| l.parse().expect("a number")).collect();
    assert_eq!(got.len(), cases.len());
    for ((high, low, want), got) in cases.iter().zip(got) {
        assert!(
            got == *want,
            "{high:e} + {low:e}: {got:08x}, not {want:08x}"
        );
    }
}

/// Here the bits of a NaN count too, also of one that isn't in the argument, as in the log of -1.
#[test]
fn every_narrow_pattern() {
    for f in FUNCTIONS {
        let reference = sections(f.name);
        for t in ["f8e4m3", "f8e5m2"] {
            let got = on_a_large_stack(|| wide_range(f.name, t, 0, 256));
            let want: Vec<u32> = reference[t]
                .iter()
                .flat_map(|l| l.split(' '))
                .map(hex32)
                .collect();
            assert_eq!(want.len(), 256);
            for (x, (got, want)) in got.iter().zip(&want).enumerate() {
                assert_eq!(*got, one_nan(t, *got), "a NaN of {} of {t}", f.name);
                assert!(
                    got == want,
                    "{} of the {t} {x:02x} is {got:02x}, not {want:02x}",
                    f.name
                );
            }
        }
        for t in ["f16", "bf16"] {
            let got = on_a_large_stack(|| wide_range(f.name, t, 0, 1 << 16));
            assert_eq!(reference[t].len(), 256);
            for got in &got {
                assert_eq!(*got, one_nan(t, *got), "a NaN of {} of {t}", f.name);
            }
            for (n, (block, want)) in got.chunks(256).zip(&reference[t]).enumerate() {
                let bytes = block.iter().flat_map(|v| {
                    let v = u16::try_from(*v).expect("16 bits");
                    v.to_le_bytes()
                });
                assert!(
                    fnv1a(bytes) == hex(want),
                    "{} of the {t} patterns {n:02x}00 to {n:02x}ff has a wrong result: {block:04x?}",
                    f.name
                );
            }
        }
    }
}

#[test]
fn the_scalar_form_gives_the_same() {
    for f in FUNCTIONS {
        let codes: Vec<u32> = points(f.name).iter().map(|p| p.x).collect();
        assert_eq!(
            scalars(f.name, &codes),
            wide_list(f.name, "f32", &codes),
            "{}",
            f.name
        );
    }
}

/// Every 8-bit pattern, and every 61st of the 16-bit ones.
#[test]
fn the_scalar_form_gives_the_same_for_narrow_types() {
    for f in FUNCTIONS {
        for (t, u, ..) in NARROW {
            let (all, stride) = if u == "u8" {
                (1 << 8, 1)
            } else {
                (1 << 16, 61)
            };
            let count = all / stride;
            let args = [f.name, t, "0", &stride.to_string(), &count.to_string()].map(str::to_owned);
            let out = on_a_large_stack(|| run(&NARROW_SCALAR, &args));
            let out = String::from_utf8(out).expect("numbers");
            let got: Vec<u32> = out.lines().map(|l| l.parse().expect("a number")).collect();
            let wide = on_a_large_stack(|| wide_range(f.name, t, 0, all));
            let wide: Vec<u32> = wide.into_iter().step_by(stride).take(count).collect();
            assert_eq!(got, wide, "{} of {t}", f.name);
        }
    }
}

/// `narrowed` against the interpreter's own conversion, which the wide programs use: at every
/// value of the type, at the middle to the next one, and one `f32` on each side of both.
#[test]
fn an_f32_is_rounded_to_a_narrow_type_by_shifts() {
    let mut entry = "fn result(t: str, x: f32) -> u32 {\n".to_owned();
    for (t, ..) in NARROW {
        let _ = writeln!(
            entry,
            "    if t == \"{t}\" {{ return u32(to_bits({t}(x))); }}"
        );
    }
    entry += "    0
}
fn main(args: list[str]) {
    for i in 1..len(args) { print(result(args[0], f32_from_bits(parse_u32(args[i])))); }
}
";
    let program = compile(false, &entry);
    for (t, _, infinity, _) in NARROW {
        let (_, digits) = widths(t);
        // Steps of half the distance between two values, over all exponents of `f32`.
        let half = 1_u32 << (22 - digits);
        let stride = if infinity > 0xFF { 37 } else { 1 };
        let mut codes = vec![0, 1, 0x7F7F_FFFF, 0x7F80_0000, 0x7FC0_0000];
        for i in (1..0x7F80_0000 / half).step_by(stride) {
            codes.extend([i * half - 1, i * half, i * half + 1]);
        }
        codes.extend(codes.clone().iter().map(|c| c | 1 << 31));
        let mut args = vec![t.to_owned()];
        args.extend(codes.iter().map(u32::to_string));
        let out = String::from_utf8(on_a_large_stack(|| run(&program, &args))).expect("numbers");
        let got: Vec<u32> = out.lines().map(|l| l.parse().expect("a number")).collect();
        assert_eq!(got.len(), codes.len());
        for (x, got) in codes.iter().zip(got) {
            let want = narrowed(t, *x);
            assert!(
                one_nan(t, got) == want,
                "{x:08x} is {got:x} in {t}, not {want:x}"
            );
        }
    }
}

/// What the results of a function depend on: its module, the shared parts, and the tables
/// that its module names. Without comments and empty lines.
fn code(f: &Function) -> String {
    let lines = |name: &str| -> String {
        read(&format!("runtime/math/{name}.efe"))
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    let module = lines(f.module);
    let tables = lines("tables");
    let named = |table: &str| {
        let name = table.split(':').next().expect("a name");
        module
            .match_indices(&format!("tables.{name}"))
            .any(|(at, found)| {
                let after = module[at + found.len()..].chars().next();
                !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
    };
    let used: Vec<&str> = tables.split("pub let ").filter(|t| named(t)).collect();
    module + &lines("parts") + &used.concat()
}

/// The tests here can't notice every change: a table entry that is off by 2^-37 makes one
/// result in many thousands wrong. Only the check of all arguments can, so this test asks
/// for it whenever the code isn't the one that passed it.
///
/// The hash covers the Efe code only. What else the check rested on can change without this test
/// noticing: the interpreter, [`widen`], and the integers of `exact.rs`. The other tests here cover
/// those at the arguments that they try.
#[test]
fn the_code_is_the_one_that_was_checked() {
    for f in FUNCTIONS {
        let hash = fnv1a(code(f).bytes());
        println!("{}: {hash:016x}", f.name);
        if let Some(checked) = f.checked {
            assert!(
                hash == checked,
                "the code of `{}` has changed. Check it for all arguments (see the top of \
                 this file), and then put 0x{hash:016X} into `checked`",
                f.name
            );
        }
    }
}

/// The hash of `the_same_bits_on_every_system`.
const SAME_BITS: u64 = 0x6250_9123_FB01_3F6F;

/// One number for the bits of many results: all functions in `f32`, `f64` and the narrow types, and
/// powers, NaNs included, in the wide and the scalar form. Every system has to give this number, so CI
/// shows with it that the results don't depend on the processor or the platform's library.
///
/// The arguments are fixed ranges and not the reference points, which may grow. The number changes
/// only when a result does. For `f64` that is no error by itself, since a result there may be up to its
/// bound away from the exact one: put the new number in, and say in the record why it changed.
#[test]
fn the_same_bits_on_every_system() {
    let mut single: Vec<u32> = Vec::new();
    for f in FUNCTIONS {
        for first in [
            0x0000_0000, // from 0
            0x3D7F_F800, // around 1/16
            0x3F7F_F800, // around 1
            0x4100_0000, // from 8
            0x5000_0000, // large
            0x7F7F_F800, // the largest, infinity and NaNs
            0xBF80_0000, // from -1
            0xC2CF_F000, // near -104
        ] {
            single.extend(on_a_large_stack(|| wide_range(f.name, "f32", first, STEP)));
        }
        let codes: Vec<u32> = (0..256).map(|i| i * (u32::MAX / 256)).collect();
        single.extend(scalars(f.name, &codes));
        for (t, u, ..) in NARROW {
            let (first, count) = if u == "u8" { (0, 256) } else { (0x3800, STEP) };
            single.extend(on_a_large_stack(|| wide_range(f.name, t, first, count)));
        }
    }
    let all = [
        (
            "f32 and narrower",
            single.into_iter().map(u64::from).collect(),
        ),
        ("f64", double::some_results()),
        ("powers of f32", power::some_results()),
        ("powers of f64", power64::some_results()),
    ];
    let hash = |v: &[u64]| fnv1a(v.iter().flat_map(|v| v.to_le_bytes()));
    let parts: Vec<u64> = all.iter().map(|(_, v)| hash(v)).collect();
    let mut each = String::new();
    for ((name, results), part) in all.iter().zip(&parts) {
        let _ = writeln!(each, "{name}: {} results, {part:016x}", results.len());
    }
    let whole = hash(&parts);
    println!("{each}together: {whole:016x}");
    assert!(
        whole == SAME_BITS,
        "the bits of some results changed, or this system gives other ones: \
         0x{whole:016X}, not 0x{SAME_BITS:016X}\n{each}"
    );
}

/// Nothing in the functions may depend on the platform or hide a rounding: no other math
/// function, no reduction, no branch.
#[test]
fn only_operations_that_round_alike_everywhere() {
    fn walk(name: &str, region: &Region, seen: &mut usize) {
        use BinOp as B;
        for op in &region.ops {
            *seen += 1;
            let fine = match &op.kind {
                OpKind::Const(_)
                | OpKind::GlobalGet(_)
                | OpKind::Unary(..)
                | OpKind::Convert(_)
                | OpKind::Adapt(_)
                | OpKind::Array(_)
                | OpKind::Call { .. }
                | OpKind::Return(_) => true,
                OpKind::Index { .. } => name == "math.parts.at",
                OpKind::Binary(b, ..) => matches!(
                    b,
                    B::Add
                        | B::Sub
                        | B::Mul
                        | B::Div
                        | B::BitAnd
                        | B::BitOr
                        | B::BitXor
                        | B::Shl
                        | B::Shr
                        | B::Eq
                        | B::Ne
                        | B::Lt
                        | B::Gt
                        | B::Le
                        | B::Ge
                ),
                OpKind::Builtin { func, .. } => matches!(
                    func,
                    Builtin::ToBits
                        | Builtin::FromBits
                        | Builtin::WrappingAdd
                        | Builtin::WrappingSub
                        | Builtin::WrappingMul
                        | Builtin::Sqrt
                ),
                _ => false,
            };
            assert!(fine, "`{name}` does something else: {:?}", op.kind);
        }
    }
    // Every program has all modules.
    let (mut functions, mut ops) = (0, 0);
    for f in &SCALAR.functions {
        if f.name.starts_with("math.") {
            functions += 1;
            walk(&f.name, &f.body, &mut ops);
        }
    }
    println!("{functions} functions with {ops} operations");
    assert!(functions > 50 && ops > 1500);
}

/// The integers of `exact.rs` against the reference files, which Python made.
#[test]
fn the_integer_check_agrees_with_the_reference() {
    for f in FUNCTIONS {
        for p in points(f.name) {
            assert_eq!((f.exact)(p.x).bits, Some(p.y), "{}({:08x})", f.name, p.x);
        }
        for (x, y) in f.special {
            assert_eq!((f.exact)(*x).bits, Some(*y), "{}({x:08x})", f.name);
        }
    }
}

// ----- All arguments of `f32` -----

/// 2^32 arguments are 4,096 parts of 2^20.
const PARTS: usize = 4096;
const PART: usize = 1 << 20;

/// Compares `count` results from `first` on with the integers. Gives a hash of the results
/// and the hard cases.
fn compare(f: &Function, first: u32, count: usize) -> (u64, Vec<u32>) {
    let got = wide_range(f.name, "f32", first, count);
    let mut hard = Vec::new();
    for (x, got) in (first..=u32::MAX).zip(&got) {
        let want = (f.exact)(x);
        let bits = want.bits.unwrap_or_else(|| {
            panic!("{}({x:08x}) is too near to a middle for `exact.rs`", f.name)
        });
        assert!(
            same(*got, bits),
            "{}({x:08x}) is {got:08x}, not {bits:08x}",
            f.name
        );
        if want.hard {
            hard.push(x);
        }
    }
    (fnv1a(got.iter().flat_map(|v| v.to_le_bytes())), hard)
}

/// The finished parts of each function: the hash of the results and the hard cases.
type Done = BTreeMap<(String, usize), (u64, Vec<u32>)>;

/// The parts that `EFE_MATH_ALL` asks for, in its order: `all`, or functions with commas
/// between them, each with a range of parts if not all are meant, as in `sin:920-2039`.
fn wanted(which: &str) -> Vec<(&'static Function, usize)> {
    if which == "all" {
        let every = |f| (0..PARTS).map(move |p| (f, p));
        return FUNCTIONS.iter().flat_map(every).collect();
    }
    let mut out = Vec::new();
    for item in which.split(',') {
        let (name, range) = item.split_once(':').unwrap_or((item, "0-4095"));
        let f = FUNCTIONS.iter().find(|f| f.name == name);
        let f = f.unwrap_or_else(|| panic!("no function `{name}`"));
        let (first, last) = range.split_once('-').expect("a range as 920-2039");
        let part = |s: &str| s.parse::<usize>().expect("the number of a part");
        assert!(part(last) < PARTS, "the last part is {}", PARTS - 1);
        out.extend((part(first)..=part(last)).map(|p| (f, p)));
    }
    out
}

/// Reads a log, where a line is `exp 0123 <hash> <hard cases>…`.
fn finished(log: &str) -> Done {
    log.lines()
        .map(|line| {
            let part: Vec<&str> = line.split(' ').collect();
            let hard = part[3..].iter().map(|s| hex32(s)).collect();
            let number = part[1].parse().expect("a part's number");
            ((part[0].to_owned(), number), (hex(part[2]), hard))
        })
        .collect()
}

#[test]
fn every_f32() {
    let Ok(which) = std::env::var("EFE_MATH_ALL") else {
        // A few short ranges, so that `cargo test` runs this code too.
        for f in FUNCTIONS {
            for first in [
                0,
                0x3D7F_F000,
                0x3F7F_F000,
                0x42B1_7000,
                0x5000_0000,
                0xBF80_0000,
                0xC2CF_F000,
            ] {
                on_a_large_stack(|| compare(f, first, 2 * STEP));
            }
        }
        return;
    };
    let number = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |n| n.parse().expect("a number"))
    };
    let threads = number("EFE_MATH_THREADS", 4);
    let stop = Instant::now() + Duration::from_secs(60 * number("EFE_MATH_MINUTES", 5));
    let path = std::env::var("EFE_MATH_LOG").expect("EFE_MATH_LOG names a file");
    let log = std::fs::read_to_string(&path).unwrap_or_default();
    let file = Mutex::new(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .expect("open the log"),
    );
    let done = finished(&log);
    let todo: Vec<(&Function, usize)> = wanted(&which)
        .into_iter()
        .filter(|(f, p)| !done.contains_key(&(f.name.to_owned(), *p)))
        .collect();
    let (done, next) = (Mutex::new(done), AtomicUsize::new(0));
    let work = || {
        while Instant::now() < stop {
            let Some((f, p)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) else {
                break;
            };
            let first = u32::try_from(p * PART).expect("below 2^32");
            let (hash, hard) = compare(f, first, PART);
            let mut line = format!("{} {p:04} {hash:016x}", f.name);
            for x in &hard {
                let _ = write!(line, " {x:08x}");
            }
            line.push('\n');
            let mut file = file.lock().unwrap();
            file.write_all(line.as_bytes()).expect("write the log");
            let part = (f.name.to_owned(), *p);
            done.lock().unwrap().insert(part, (hash, hard));
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(efe_interp::STACK_SIZE)
                .spawn_scoped(scope, work)
                .expect("spawn a thread");
        }
    });
    let done = done.into_inner().unwrap();
    let left = todo
        .iter()
        .filter(|(f, p)| !done.contains_key(&(f.name.to_owned(), *p)));
    println!("{} of the wanted parts are left", left.count());
    for f in FUNCTIONS {
        let parts: Vec<&(u64, Vec<u32>)> = done
            .iter()
            .filter(|((name, _), _)| name == f.name)
            .map(|(_, part)| part)
            .collect();
        println!("{}: {} of {PARTS} parts are right", f.name, parts.len());
        if parts.len() == PARTS {
            let hash = fnv1a(parts.iter().flat_map(|(h, _)| h.to_le_bytes()));
            let hard: Vec<String> = parts
                .iter()
                .flat_map(|(_, h)| h)
                .map(|x| format!("0x{x:08X}"))
                .collect();
            println!("the hash of their hashes is {hash:016x}");
            println!("the hash of the code is {:016x}", fnv1a(code(f).bytes()));
            println!("{} hard cases: {}", hard.len(), hard.join(", "));
        }
    }
}

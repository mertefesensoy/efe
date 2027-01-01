//! The interpreter computes `exp`, `log`, `sin`, `cos`, `tanh` and `**` on floats with a Rust port of
//! `runtime/math/` (`efe_check::math`). Native programs will use the Efe files themselves, so both
//! have to give the same bits. Here one program runs both and compares them.
//!
//! - **The functions themselves:** every pattern of the narrow types, and random and special
//!   arguments of `f32` and `f64`.
//! - **What is built on them** (`softmax`, `gelu`, `sigmoid`, `cross_entropy`, `normal`, `sample` and the
//!   gradients): written again in Efe, in the steps of `docs/self-hosting/backend.md`, section 10.
//! - **Every system gives the same bits:** one hash of many results, compared with a constant.
//! - **Nothing calls the platform's math library:** a search of the sources. On most arguments
//!   such a call gives the same number, so a comparison alone could miss one.
//!
//! Most programs use the *wide* form of the Efe files, where each scalar of a signature is a tensor,
//! because it is about 50 times faster. `runtime_math.rs` in `efe_cli` compares it with the scalar form.
//!
//! All 2^32 arguments of `f32` take a few minutes in a release build:
//!
//! ```text
//! cargo test --release -p efe_interp --test own_math -- --ignored
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use efe_check::math;
use efe_interp::Options;
use efe_ir::Module;

/// The modules of `runtime/math`, each after the ones it imports.
const FILES: [&str; 13] = [
    "tables", "parts", "exp", "log", "sincos", "tanh", "parts64", "exp64", "log64", "sincos64",
    "tanh64", "pow32", "pow64",
];

/// Each function, and the module that has it for `f32`. The one for `f64` has `64` at its end.
const FUNCTIONS: [(&str, &str); 5] = [
    ("exp", "exp"),
    ("log", "log"),
    ("sin", "sincos"),
    ("cos", "sincos"),
    ("tanh", "tanh"),
];

/// How many random arguments a program compares at once, and how often.
const N: usize = 4096;
const ROUNDS: usize = if cfg!(debug_assertions) { 2 } else { 16 };

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let path = root().join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// The source of a module with the scalar types of its signatures as tensors of rank 1. The
/// operations do to each element what they do to a scalar.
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

/// A program of the Efe files and `entry`, which finds each as `<name>_module`.
fn compile(wide: bool, entry: &str) -> Module {
    let mut sources = efe_resolve::Sources::default();
    let mut imports = "import floats as floats_module;\n".to_owned();
    for name in FILES {
        let mut text = read(&format!("runtime/math/{name}.efe"));
        if wide && name != "tables" {
            text = widen(&text);
        }
        if wide && name == "parts" {
            // The one line that reads a table, for a tensor of indices.
            let at = "\n    table[i]\n";
            assert_eq!(text.matches(at).count(), 1, "`parts.at` changed");
            text = text.replace(
                at,
                "\n    sum(embed(reshape(table, len(table), 1), i), axis: -1)\n",
            );
        }
        sources.push(
            Some(format!("math.{name}")),
            format!("math/{name}.efe"),
            &text,
        );
        let _ = writeln!(imports, "import math.{name} as {name}_module;");
    }
    let floats = read("runtime/floats.efe");
    sources.push(Some("floats".to_owned()), "floats.efe".to_owned(), &floats);
    sources.push(None, "entry.efe".to_owned(), &(imports + entry));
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

/// What `module` prints for these arguments and this seed, on a thread as large as `efe run`'s.
fn run(module: &Module, args: &[&str], seed: u64) -> String {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let options = Options {
        seed,
        ..Options::default()
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                let end = efe_interp::run_with_args(module, &args, &mut out, &options);
                let end = end.unwrap_or_else(|e| panic!("{args:?} stopped: {e:?}"));
                assert_eq!(end.error, None);
                String::from_utf8(out).expect("text")
            })
            .expect("spawn a thread")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// Reads what `check` printed: fails if anything differed, and gives how many results each name
/// compared.
fn compared(out: &str) -> BTreeMap<String, usize> {
    assert!(!out.contains("DIFFERENT"), "{out}");
    let mut counts = BTreeMap::new();
    for line in out.lines() {
        let (name, n) = line.rsplit_once(' ').expect("a name and a number");
        *counts.entry(name.to_owned()).or_default() += n.parse::<usize>().expect("a number");
    }
    counts
}

/// What every program here has: random numbers from a counter, and the comparison.
const TOOLS: &str = "
fn counted(n: i64) -> tensor[u64; _] {
    let mut out = u64(zeros(n));
    for i in 0..n { out[i] = u64(i); }
    out
}
// Each number of a counter, mixed by SplitMix64's steps.
fn random(n: i64, round: i64) -> tensor[u64; _] {
    let c = wrapping_mul(counted(n) + u64(round * n + 1), 0x9E3779B97F4A7C15);
    let a = wrapping_mul(c ^ (c >> 30), 0xBF58476D1CE4E5B9);
    let b = wrapping_mul(a ^ (a >> 27), 0x94D049BB133111EB);
    b ^ (b >> 31)
}
// The same as numbers from `low` to `high`.
fn between(bits: tensor[u64; _], low: f64, high: f64) -> tensor[f64; _] {
    low + (high - low) * (f64(bits >> 11) * f64_from_bits(0x3CA0000000000000))
}
fn check(what: str, x: tensor[u64; _], got: tensor[u64; _], want: tensor[u64; _]) {
    let wrong = i64(got != want);
    if sum(wrong) > 0 {
        let k = argmax(wrong);
        print(\"DIFFERENT\", what, \"times\", sum(wrong), \"first at\", x[k], \"gives\", got[k], \"and not\", want[k]);
    } else {
        print(what, len(x));
    }
}
";

/// The type's name, the unsigned type of its bits, and the type it computes in.
const TYPES: [(&str, &str, &str); 6] = [
    ("f32", "u32", "32"),
    ("f64", "u64", "64"),
    ("f16", "u16", "32"),
    ("bf16", "u16", "32"),
    ("f8e4m3", "u8", "32"),
    ("f8e5m2", "u8", "32"),
];

/// `<name>_<type>(x)` for each function and type, and `pow_<type>(x, y)`: compares the built-in with
/// the Efe file.
fn comparisons() -> String {
    let mut out = String::new();
    for (t, _, w) in TYPES {
        let end = if w == "64" { "64" } else { "" };
        for (f, module) in FUNCTIONS {
            let _ = writeln!(
                out,
                "fn {f}_{t}(x: tensor[{t}; _]) {{
    check(\"{f} {t}\", u64(to_bits(x)), u64(to_bits({f}(x))), u64(to_bits({t}({module}{end}_module.{f}{w}(f{w}(x))))));
}}"
            );
        }
        let _ = writeln!(
            out,
            "fn pow_{t}(x: tensor[{t}; _], y: tensor[{t}; _]) {{
    check(\"pow {t}\", u64(to_bits(x)), u64(to_bits(x ** y)), u64(to_bits({t}(pow{w}_module.pow{w}(f{w}(x), f{w}(y))))));
}}"
        );
    }
    out
}

/// Zeros, ones, the ends of the range, halves and whole numbers, infinities and NaNs, as `f64`s.
const SPECIAL: &str = "0x0, 0x1, 0x000FFFFFFFFFFFFF, 0x0010000000000000, 0x36A0000000000000, 0x3800000000000000, \
    0x3FE0000000000000, 0x3FEFFFFFFFFFFFFF, 0x3FF0000000000000, 0x3FF0000000000001, 0x3FF8000000000000, \
    0x4000000000000000, 0x4008000000000000, 0x4050000000000000, 0x4056000000000000, 0x4059000000000000, \
    0x4070000000000000, 0x4086200000000000, 0x4087500000000000, 0x4170000000000000, 0x4340000000000000, \
    0x43F0000000000000, 0x47EFFFFFE0000000, 0x7506AC5B262CA1FF, 0x7FEFFFFFFFFFFFFF, 0x7FF0000000000000, \
    0x7FF0000000000001, 0x7FF8000000000000";

#[test]
fn the_functions_give_the_bits_of_the_efe_files() {
    let mut body = String::new();
    for (t, u, _) in TYPES {
        // Every pattern, or random ones.
        let bits = match u {
            "u8" | "u16" => format!("{u}(counted({}))", if u == "u8" { 1 << 8 } else { 1 << 16 }),
            "u32" => format!("{u}(random({N}, i) >> 32)"),
            _ => format!("random({N}, i)"),
        };
        let wide = matches!(t, "f32" | "f64");
        if wide {
            let _ = writeln!(body, "    for i in 0..{ROUNDS} {{");
        } else {
            body += "    {\n";
        }
        let _ = writeln!(body, "        let x = {t}_from_bits({bits});");
        for (f, _) in FUNCTIONS {
            let _ = writeln!(body, "        {f}_{t}(x);");
        }
        if wide {
            // Most patterns are far too large or too small for an interesting result.
            for (f, low, high) in [
                ("exp", -110.0, 95.0),
                ("exp", -1.0, 1.0),
                ("log", 0.0, 10.0),
                ("log", 0.99, 1.01),
                ("sin", -100.0, 100.0),
                ("sin", -1e9, 1e9),
                ("cos", -100.0, 100.0),
                ("cos", -1e9, 1e9),
                ("tanh", -6.0, 6.0),
                ("tanh", -0.3, 0.3),
            ] {
                let _ = writeln!(
                    body,
                    "        {f}_{t}({t}(between(random({N}, i), {low:?}, {high:?})));"
                );
            }
            if t == "f64" {
                body += "        exp_f64(between(random(4096, i), -750.0, 712.0));\n";
            }
            for (x, y) in [
                ("0.0, 2.0", "-60.0, 60.0"),
                ("0.0, 100.0", "-4.0, 4.0"),
                ("0.99, 1.01", "-7000.0, 7000.0"),
            ] {
                let _ = writeln!(
                    body,
                    "        pow_{t}({t}(between(random({N}, i), {x})), {t}(between(random({N}, i + 1000), {y})));"
                );
            }
            let _ = writeln!(
                body,
                "        pow_{t}({t}(round(between(random({N}, i), -99.0, 99.0))), {t}(round(between(random({N}, i + 1000), -9.0, 9.0))));"
            );
        }
        body += "    }\n";
        // Each special number, with both signs, and every pair of them.
        let _ = writeln!(
            body,
            "    {{
        let x = {t}(special());
        let n = len(x);"
        );
        for (f, _) in FUNCTIONS {
            let _ = writeln!(body, "        {f}_{t}(x);");
        }
        let _ = writeln!(
            body,
            "        pow_{t}(reshape(expand(reshape(x, n, 1), n, n), n * n), reshape(expand(x, n, n), n * n));
    }}"
        );
        // Every pair of an 8-bit type, and random ones of 16 bits.
        if u == "u8" {
            let _ = writeln!(
                body,
                "    {{
        let n = counted(65536);
        pow_{t}({t}_from_bits(u8(n >> 8)), {t}_from_bits(u8(n & 255)));
    }}"
            );
        } else if u == "u16" {
            let _ = writeln!(
                body,
                "    for i in 0..{ROUNDS} {{
        let r = random({N}, i);
        pow_{t}({t}_from_bits(u16(r >> 48)), {t}_from_bits(u16((r >> 32) & 0xFFFF)));
    }}"
            );
        }
    }
    let entry = format!(
        "{TOOLS}{}
fn special() -> tensor[f64; _] {{
    let sizes: tensor[u64; 28] = [{SPECIAL}];
    reshape(f64_from_bits([sizes, sizes | 0x8000000000000000]), 56)
}}
fn main(args: list[str]) {{
{body}}}
",
        comparisons()
    );
    let counts = compared(&run(&compile(true, &entry), &[], 0));
    // Six types, and six functions of each.
    assert_eq!(counts.len(), 36, "{counts:?}");
    for (name, n) in counts {
        let least = if name.contains("f8") { 256 } else { ROUNDS * N };
        assert!(n >= least, "{name}: {n}");
    }
}

/// Powers that random arguments rarely reach: results at both ends of the range, bases next to 1 with
/// very large exponents, and the exponents where odd and even end.
#[test]
fn powers_at_the_ends_give_the_bits_of_the_efe_files() {
    let mut body = String::new();
    for (t, results, near_one, odd) in [
        (
            "f64",
            [(-746.0, -707.0), (708.5, 710.5)],
            "f64_from_bits((0x3FF0000000000000 - 32) + (random(N, i) & 63))",
            "f64_from_bits(0x4330000000000000 | (random(N, i + 1) >> 12))",
        ),
        (
            "f32",
            [(-104.5, -87.0), (88.0, 89.5)],
            "f32_from_bits(u32((0x3F800000 - 32) + (random(N, i) & 63)))",
            "f32_from_bits(u32(0x4B000000 | (random(N, i + 1) >> 41)))",
        ),
    ] {
        for (low, high) in results {
            let _ = writeln!(
                body,
                "        {{
            let x = between(random(N, i), 1.5, 1000.0);
            let y = between(random(N, i + 1000), {low:?}, {high:?}) / log(x);
            pow_{t}({t}(x), {t}(y));
            pow_{t}({t}(1.0 / x), {t}(-y));
        }}"
            );
        }
        let large = if t == "f64" {
            "1e13, 1e20"
        } else {
            "1e6, 1e11"
        };
        let _ = writeln!(
            body,
            "        pow_{t}({near_one}, {t}(between(random(N, i + 2), {large})));
        pow_{t}(-{near_one}, {odd});
        pow_{t}(-{near_one}, -{odd});"
        );
    }
    let entry = format!(
        "{TOOLS}{}fn main(args: list[str]) {{\n    for i in 0..{ROUNDS} {{\n{}    }}\n}}\n",
        comparisons(),
        body.replace("random(N,", &format!("random({N},"))
    );
    let counts = compared(&run(&compile(true, &entry), &[], 0));
    assert_eq!(counts.len(), 2, "{counts:?}");
    assert!(counts.values().all(|n| *n == 7 * ROUNDS * N), "{counts:?}");
}

/// The files as they are, one number at a time. This is what a native program runs.
#[test]
fn the_scalar_form_gives_the_same_bits() {
    let (mut calls, mut count) = (String::new(), 0);
    for (t, _, w) in &TYPES[..2] {
        let end = if *w == "64" { "64" } else { "" };
        for (f, module) in FUNCTIONS {
            let _ = writeln!(
                calls,
                "        one(\"{f} {t}\", u64(to_bits({f}({t}(x)))), u64(to_bits({module}{end}_module.{f}{w}({t}(x)))));"
            );
            count += 1;
        }
        let _ = writeln!(
            calls,
            "        one(\"pow {t}\", u64(to_bits({t}(x) ** {t}(y))), u64(to_bits(pow{w}_module.pow{w}({t}(x), {t}(y)))));"
        );
        count += 1;
    }
    let n = if cfg!(debug_assertions) { 64 } else { 1024 };
    let entry = format!(
        "{TOOLS}
fn one(what: str, got: u64, want: u64) {{
    if got != want {{ print(\"DIFFERENT\", what, got, want); }} else {{ print(what, 1); }}
}}
fn main(args: list[str]) {{
    let xs = between(random({n}, 1), -3.0, 9.0);
    let ys = between(random({n}, 2), -5.0, 5.0);
    for i in 0..{n} {{
        let x = xs[i];
        let y = if i % 2 == 0 {{ ys[i] }} else {{ round(ys[i]) }};
{calls}    }}
}}
"
    );
    let counts = compared(&run(&compile(false, &entry), &[], 0));
    assert_eq!(counts.len(), count);
    assert!(counts.values().all(|c| *c == n), "{counts:?}");
}

/// The steps of `backend.md`, section 10, and of the gradients in `tape.rs`, for `f32` or `f64`.
fn steps(w: &str) -> String {
    let end = if w == "64" { "64" } else { "" };
    let c = if w == "64" {
        "0x3FE9884533D43651"
    } else {
        "0x3F4C4229"
    };
    format!(
        "
fn exp_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ exp{end}_module.exp{w}(x) }}
fn log_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ log{end}_module.log{w}(x) }}
fn tanh_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ tanh{end}_module.tanh{w}(x) }}
fn sigmoid_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ 1.0 / (1.0 + exp_{w}(-x)) }}
fn gelu_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{
    let q = ((0.044715 * x) .* x) .* x;
    (0.5 * x) .* (1.0 + tanh_{w}(f{w}_from_bits({c}) * (x + q)))
}}
fn softmax_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{
    let e = exp_{w}(x - max(x));
    e / sum(e)
}}
fn softmax_rows_{w}(x: tensor[f{w}; _, _]) -> tensor[f{w}; _, _] {{
    let mut out = x;
    for r in 0..len(x) {{ out[r] = softmax_{w}(x[r]); }}
    out
}}
// log(sum(exp(x))) - x[t] for one row
fn loss_{w}(x: tensor[f{w}; _], t: i64) -> f{w} {{
    let m = max(x);
    let s = log_{w}(reshape(sum(exp_{w}(x - m)), 1));
    (m + s[0]) - x[t]
}}
fn mean_loss_{w}(x: tensor[f{w}; _, _], t: tensor[i64; _]) -> f32 {{
    let mut total = loss_{w}(x[0], t[0]);
    for r in 1..len(x) {{ total = total + loss_{w}(x[r], t[r]); }}
    f32(total / f{w}(len(x)))
}}
// The slopes are computed in f64 and added to 0.0.
fn slope_{w}(d: tensor[f64; _]) -> tensor[u64; _] {{ u64(to_bits(f{w}(0.0 + d))) }}
fn gelu_slope_{w}(v: tensor[f{w}; _]) -> tensor[f64; _] {{
    let x = f64(v);
    let c = f64_from_bits(0x3FE9884533D43651);
    let t = tanh_64(c * (x + ((0.044715 * x) .* x) .* x));
    let first = 0.5 * (1.0 + t);
    let second = (((0.5 * x) .* (1.0 - t .* t)) * c) .* (1.0 + ((3.0 * 0.044715) * x) .* x);
    first + second
}}
fn loss_slope_{w}(v: tensor[f{w}; _, _], t: tensor[i64; _]) -> tensor[f64; _] {{
    let mut out = f64(v);
    for r in 0..len(v) {{
        let x = f64(v[r]);
        let e = exp_64(x - max(x));
        let mut hot = zeros_like(x);
        hot[t[r]] = 1.0;
        out[r] = (e / sum(e) - hot) / f64(len(v));
    }}
    reshape(out, len(v) * len(v, axis: 1))
}}
fn grad_exp_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(exp(x)), wrt: x) }}
fn grad_sin_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(sin(x)), wrt: x) }}
fn grad_cos_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(cos(x)), wrt: x) }}
fn grad_tanh_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(tanh(x)), wrt: x) }}
fn grad_gelu_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(gelu(x)), wrt: x) }}
fn grad_sigmoid_{w}(x: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(sigmoid(x)), wrt: x) }}
fn grad_base_{w}(x: tensor[f{w}; _], y: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(x ** y), wrt: x) }}
fn grad_power_{w}(x: tensor[f{w}; _], y: tensor[f{w}; _]) -> tensor[f{w}; _] {{ grad(sum(x ** y), wrt: y) }}
fn grad_loss_{w}(x: tensor[f{w}; _, _], t: tensor[i64; _]) -> tensor[f{w}; _, _] {{ grad(cross_entropy(x, t), wrt: x) }}
fn all_{w}(round: i64) {{
    let n = {N};
    let bits = random(n, round);
    let x = f{w}(between(bits, -8.0, 8.0));
    let b = u64(to_bits(x));
    check(\"sigmoid {w}\", b, u64(to_bits(sigmoid(x))), u64(to_bits(sigmoid_{w}(x))));
    check(\"gelu {w}\", b, u64(to_bits(gelu(x))), u64(to_bits(gelu_{w}(x))));
    let rows = reshape(x, 256, 16);
    let want = u64(to_bits(reshape(softmax_rows_{w}(rows), n)));
    check(\"softmax {w}\", b, u64(to_bits(reshape(softmax(rows), n))), want);
    check(\"softmax of columns {w}\", b, u64(to_bits(reshape(softmax(rows.T, axis: 0).T, n))), want);
    let t = i64(random(256, round + 1000) >> 60);
    let mut got = u64(zeros(257));
    let mut steps = u64(zeros(257));
    for r in 0..256 {{
        got[r] = u64(to_bits(cross_entropy(rows[r..r + 1], t[r..r + 1])));
        steps[r] = u64(to_bits(mean_loss_{w}(rows[r..r + 1], t[r..r + 1])));
    }}
    got[256] = u64(to_bits(cross_entropy(rows, t)));
    steps[256] = u64(to_bits(mean_loss_{w}(rows, t)));
    check(\"cross_entropy {w}\", got, got, steps);
    let wide = f64(x);
    check(\"slope of exp {w}\", b, u64(to_bits(grad_exp_{w}(x))), slope_{w}(f64(exp_{w}(x))));
    check(\"slope of sin {w}\", b, u64(to_bits(grad_sin_{w}(x))), slope_{w}(sincos64_module.cos64(wide)));
    check(\"slope of cos {w}\", b, u64(to_bits(grad_cos_{w}(x))), slope_{w}(-sincos64_module.sin64(wide)));
    let th = f64(tanh_{w}(x));
    check(\"slope of tanh {w}\", b, u64(to_bits(grad_tanh_{w}(x))), slope_{w}(1.0 - th .* th));
    let si = f64(sigmoid_{w}(x));
    check(\"slope of sigmoid {w}\", b, u64(to_bits(grad_sigmoid_{w}(x))), slope_{w}(si .* (1.0 - si)));
    check(\"slope of gelu {w}\", b, u64(to_bits(grad_gelu_{w}(x))), slope_{w}(gelu_slope_{w}(x)));
    let p = f{w}(between(bits, 0.01, 9.0));
    let y = f{w}(between(random(n, round + 2000), -4.0, 4.0));
    let base = f64(y) .* pow64_module.pow64(f64(p), f64(y) - 1.0);
    check(\"slope of a base {w}\", u64(to_bits(p)), u64(to_bits(grad_base_{w}(p, y))), slope_{w}(base));
    let power = f64(pow{w}_module.pow{w}(p, y)) .* log64_module.log64(f64(p));
    check(\"slope of a power {w}\", u64(to_bits(p)), u64(to_bits(grad_power_{w}(p, y))), slope_{w}(power));
    check(\"slope of cross_entropy {w}\", b, u64(to_bits(reshape(grad_loss_{w}(rows, t), n))), slope_{w}(loss_slope_{w}(rows, t)));
}}
"
    )
}

#[test]
fn what_is_built_on_the_functions_gives_the_bits_of_its_steps() {
    let entry = format!(
        "{TOOLS}{}{}
fn main(args: list[str]) {{
    for i in 0..{ROUNDS} {{
        all_32(i);
        all_64(i);
    }}
}}
",
        steps("32"),
        steps("64")
    );
    let counts = compared(&run(&compile(true, &entry), &[], 0));
    assert_eq!(counts.len(), 28, "{counts:?}");
    for (name, n) in counts {
        let each = if name.starts_with("cross") { 257 } else { N };
        assert_eq!(n, ROUNDS * each, "{name}");
    }
}

/// `normal` and `sample` take their numbers from one stream. So a second run with the same seed draws
/// the same ones with `uniform` and goes through the steps by itself.
#[test]
fn random_draws_give_the_bits_of_their_steps() {
    let mut entry = format!("{TOOLS}{}{}", steps("32"), steps("64"));
    for w in ["32", "64"] {
        let _ = writeln!(
            entry,
            "fn draws_{w}(steps: bool) {{
    for i in 0..4 {{
        if steps {{
            let u: tensor[f{w}; 512] = uniform(512);
            let pairs = f64(reshape(u, 256, 2)).T;
            let r = sqrt(-2.0 * log64_module.log64(1.0 - pairs[0]));
            let angle = (2.0 * 3.141592653589793) * pairs[1];
            let both = [r .* sincos64_module.cos64(angle), r .* sincos64_module.sin64(angle)];
            print(to_bits(f{w}(reshape(both.T, 512))));
        }} else {{
            let z: tensor[f{w}; 512] = normal(512);
            print(to_bits(z));
        }}
    }}
}}"
        );
    }
    entry += "fn picks(steps: bool) {
    let rows = reshape(between(random(4096, 7), -6.0, 6.0), 256, 16);
    if !steps {
        print(sample(rows, temperature: 0.8));
        return;
    }
    let u: tensor[f64; 256] = uniform(256);
    let mut out = i64(zeros(256));
    for r in 0..256 {
        let w = exp_64((rows[r] - max(rows[r])) / 0.8);
        let target = u[r] * sum(w);
        let mut reached = 0.0_f64;
        let mut found = false;
        for k in 0..16 {
            reached = reached + w[k];
            if !found && target < reached { out[r] = k; found = true; }
        }
    }
    print(out);
}
fn main(args: list[str]) {
    let steps = args[1] == \"steps\";
    if args[0] == \"32\" { draws_32(steps); }
    if args[0] == \"64\" { draws_64(steps); }
    if args[0] == \"sample\" { picks(steps); }
}
";
    let module = compile(true, &entry);
    for seed in 0..4 {
        for what in ["32", "64", "sample"] {
            let got = run(&module, &[what, "built-in"], seed);
            assert!(got.len() > 500, "{got}");
            assert!(
                got == run(&module, &[what, "steps"], seed),
                "`{what}` with seed {seed} differs from its steps"
            );
        }
    }
}

/// A float without a type is an `f64`, and the checker computes a constant power as the run does.
#[test]
fn numbers_without_a_type_compute_in_f64() {
    let (mut body, mut want) = (String::new(), String::new());
    for i in 1..200_u32 {
        let (x, y) = (f64::from(i) * 0.037, f64::from(i % 17) * 0.31 - 2.0);
        for (f, result) in [
            (format!("exp({x:?})"), math::exp64(x)),
            (format!("log({x:?})"), math::log64(x)),
            (format!("sin({x:?})"), math::sin64(x)),
            (format!("cos({x:?})"), math::cos64(x)),
            (format!("tanh({x:?})"), math::tanh64(x)),
            (format!("{x:?} ** ({y:?})"), math::pow64(x, y)),
        ] {
            let _ = writeln!(body, "    print(to_bits(f64({f})));");
            let _ = writeln!(want, "{}", result.to_bits());
        }
    }
    let entry = format!("fn main(args: list[str]) {{\n{body}}}\n");
    assert_eq!(run(&compile(false, &entry), &[], 0), want);
}

/// `%`, `round`, `floor` and `ceil` may still call the platform. Each has exactly one right result,
/// which the Efe code of the runtime finds with whole numbers.
#[test]
fn remainders_and_rounding_are_exact() {
    let n = if cfg!(debug_assertions) { 200 } else { 4000 };
    let mut calls = String::new();
    for t in ["f32", "f64"] {
        for (name, built_in, steps) in [
            (
                "rem",
                format!("{t}(x) % {t}(y)"),
                "rem(f64(f(x)), f64(f(y)))",
            ),
            ("round", format!("round({t}(x))"), "near(f64(f(x)))"),
            ("floor", format!("floor({t}(x))"), "down(f64(f(x)))"),
            ("ceil", format!("ceil({t}(x))"), "up(f64(f(x)))"),
        ] {
            let steps = steps.replace("(f(", &format!("({t}("));
            let _ = writeln!(
                calls,
                "        one(\"{name} {t}\", f64({built_in}), floats_module.{steps});"
            );
        }
    }
    let entry = format!(
        "{TOOLS}
fn one(what: str, got: f64, want: f64) {{
    let both = got != got && want != want;
    if !both && to_bits(got) != to_bits(want) {{ print(\"DIFFERENT\", what, got, want); }} else {{ print(what, 1); }}
}}
fn main(args: list[str]) {{
    let near = between(random({n}, 1), -50.0, 50.0);
    let divisors = between(random({n}, 2), -9.0, 9.0);
    let any = f32_from_bits(u32(random({n}, 3) >> 32));
    let other = f32_from_bits(u32(random({n}, 4) >> 32));
    for i in 0..{n} {{
        let all = i % 2 == 0;
        let x = if all {{ f64(any[i]) }} else {{ near[i] }};
        let y = if all {{ f64(other[i]) }} else {{ divisors[i] }};
{calls}    }}
}}
"
    );
    let counts = compared(&run(&compile(false, &entry), &[], 0));
    assert_eq!(counts.len(), 8);
    assert!(counts.values().all(|c| *c == n), "{counts:?}");
}

/// FNV-1a, 64 bits.
fn fnv1a(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// The hash of `every_system_prints_the_same`.
const SAME_TEXT: u64 = 0xB539_3BA3_062B_D736;

/// Programs print the same text on every system. The number changes only when a result does, and then
/// the record of that change says why.
#[test]
fn every_system_prints_the_same() {
    let mut body = String::new();
    for t in ["f32", "f64", "f16", "bf16"] {
        let _ = writeln!(
            body,
            "    {{
        let x = {t}(between(random(512, 1), -6.0, 6.0));
        let y = {t}(between(random(512, 2), 0.1, 6.0));
        print(exp(x), log(y), sin(x), cos(x), tanh(x), y ** x, x % y);
        print(sigmoid(x), gelu(x), softmax(reshape(x, 32, 16)), cross_entropy(reshape(x, 32, 16), i64(random(32, 3) >> 60)));
        print(slopes_{t}(x, y));
        let z: tensor[{t}; 512] = normal(512, std: 0.02);
        print(z);
    }}"
        );
    }
    let slopes: String = ["f32", "f64", "f16", "bf16"]
        .iter()
        .map(|t| {
            format!(
                "fn slopes_{t}(x: tensor[{t}; _], y: tensor[{t}; _]) -> tensor[{t}; _] {{
    grad(sum(tanh(sin(x) + gelu(x)) .* (y ** x)) + sum(cos(x) .* log(y)) + sum(sigmoid(x) .* exp(x)), wrt: x)
}}\n"
            )
        })
        .collect();
    let entry = format!(
        "{TOOLS}{slopes}fn main(args: list[str]) {{
{body}    print(sample(reshape(between(random(4096, 7), -6.0, 6.0), 256, 16), temperature: 0.8));
    print(4117.0_f32 ** 2.0, exp(1.0), 2.0 ** 0.5);
}}
"
    );
    let out = run(&compile(true, &entry), &[], 0);
    assert!(out.len() > 100_000);
    let hash = fnv1a(out.bytes());
    assert!(
        hash == SAME_TEXT,
        "some results changed, or this system gives other ones: 0x{hash:016X}\n{}",
        out.lines().last().unwrap_or_default()
    );
}

/// The sources of every crate, without their unit tests.
#[test]
fn nothing_calls_the_platforms_math_library() {
    const CALLS: [&str; 27] = [
        "exp", "exp2", "exp_m1", "ln", "ln_1p", "log", "log2", "log10", "sin", "cos", "tan",
        "sin_cos", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "powf", "powi", "cbrt",
        "hypot", "mul_add", "asinh", "acosh", "atanh",
    ];
    let crates = std::fs::read_dir(root().join("crates")).expect("read the crates");
    let mut folders: Vec<PathBuf> = crates
        .map(|c| c.expect("a crate").path().join("src"))
        .filter(|src| src.is_dir())
        .collect();
    assert!(folders.len() >= 7, "{folders:?}");
    let (mut files, mut found) = (0, String::new());
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("read a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).expect("read a source");
            let text = text.replace("\r\n", "\n");
            let code = text
                .split("#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or_default();
            for (n, line) in code.lines().enumerate() {
                let line = line.split("//").next().unwrap_or_default();
                for call in CALLS {
                    let method = line.contains(&format!(".{call}("));
                    // `f64::exp`, and `<f64>::exp` too. `math::exp64` goes on with a digit.
                    let named = line
                        .split(&format!("::{call}"))
                        .skip(1)
                        .any(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
                    if method || named {
                        let _ = writeln!(found, "{}:{}: {line}", path.display(), n + 1);
                    }
                }
            }
        }
    }
    assert!(files > 40, "only {files} files");
    assert!(
        found.is_empty(),
        "these call the platform's library:\n{found}"
    );
}

/// The results for all 2^32 arguments, compared with one number: the hash of the hashes of 4,096
/// parts that the Efe functions gave, where every result was checked with whole numbers
/// (docs/implementations/2026-12-24-runtime-math.md, section 6).
#[test]
#[ignore = "every `f32`, a few minutes in a release build"]
fn every_f32_gives_the_bits_of_the_efe_files() {
    type Function = (&'static str, fn(f32) -> f32, u64);
    const ALL: [Function; 5] = [
        ("exp", math::exp32, 0x9F1D_7F9E_61F4_6E98),
        ("log", math::log32, 0x15FD_E52C_22E3_918C),
        ("tanh", math::tanh32, 0x18B6_301B_44A8_43F2),
        ("sin", math::sin32, 0xDD3F_6E21_18C9_DC7D),
        ("cos", math::cos32, 0xBED9_D62C_F330_45E5),
    ];
    const THREADS: u32 = 4;
    for (name, f, want) in ALL {
        let mut parts: Vec<(u32, u64)> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..THREADS)
                .map(|first| {
                    scope.spawn(move || {
                        let part = |p: u32| {
                            let bits = (0..1_u32 << 20).map(|i| f(f32::from_bits((p << 20) | i)));
                            (p, fnv1a(bits.flat_map(|y| y.to_bits().to_le_bytes())))
                        };
                        let mine = (first..4096).step_by(THREADS as usize);
                        mine.map(part).collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().expect("a thread"))
                .collect()
        });
        parts.sort_unstable();
        let hash = fnv1a(parts.iter().flat_map(|(_, h)| h.to_le_bytes()));
        println!("{name}: {hash:016x}");
        assert!(hash == want, "{name}: {hash:016x}, not {want:016x}");
    }
}

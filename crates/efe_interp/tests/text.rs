//! Stage 4's built-ins when a program runs (decisions 90–93): `load_bytes`
//! (bytes, the annotation check, file errors), `print_text` (lossy UTF-8),
//! `randint` (exact draws, which are the same on every system) and `sample`
//! (exact only where the distribution leaves no choice; frequencies
//! otherwise, since `exp` may differ in the last bit between systems).
//! Files are written by the test in the temporary directory and named by
//! absolute paths with forward slashes.

mod common;

use common::{error, main, main_error, outcome, run};
use efe_interp::Options;

/// A file in the temporary directory holding `bytes`, removed on drop.
struct File(std::path::PathBuf);

impl File {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("efe-text-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("write a test file");
        Self(path)
    }

    /// The path as a string literal can hold it.
    fn path(&self) -> String {
        self.0.to_str().expect("UTF-8 path").replace('\\', "/")
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ----- load_bytes -----

#[test]
fn load_bytes_reads_every_byte_value_exactly() {
    let all: Vec<u8> = (0..=255).collect();
    let f = File::new("all.bin", &all);
    let src = format!(
        "fn main() {{\n    let x: tensor[u8; 256] = load_bytes(\"{}\");\n    print(len(x), x[0], x[127], x[255], sum(i64(x)));\n}}\n",
        f.path()
    );
    assert_eq!(run(&src), "256 0 127 255 32640\n");
    // An empty file is an empty tensor.
    let e = File::new("empty.bin", b"");
    let src = format!(
        "fn main() {{\n    let x = load_bytes(\"{}\");\n    print(len(x), x);\n}}\n",
        e.path()
    );
    assert_eq!(run(&src), "0 []\n");
}

#[test]
fn a_size_annotation_is_checked_when_the_file_is_read() {
    let f = File::new("abc.txt", b"abc");
    let src = format!(
        "fn main() {{\n    let x: tensor[u8; 4] = load_bytes(\"{}\");\n}}\n",
        f.path()
    );
    let e = error(&src);
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines[0],
        "runtime error: the data `load_bytes` read should be `tensor[u8; 4]`, but it is `tensor[u8; 3]`"
    );
    assert_eq!(lines[1], " --> t.efe:2:5");
    assert_eq!(
        *lines.last().expect("a hint"),
        "  = help: a file's length is known only when it is read: annotate `tensor[u8; _]` to take any length"
    );
}

#[test]
fn load_bytes_reports_a_missing_file_and_a_directory() {
    let missing = std::env::temp_dir()
        .join(format!("efe-text-{}-nothing-here.txt", std::process::id()))
        .to_str()
        .expect("UTF-8 path")
        .replace('\\', "/");
    let e = error(&format!(
        "fn main() {{\n    let x = load_bytes(\"{missing}\");\n}}\n"
    ));
    assert!(
        e.starts_with(&format!(
            "runtime error: `load_bytes` can't find `{missing}`"
        )),
        "{e}"
    );
    assert!(
        e.contains("= help: a path is relative to the directory `efe run` runs in; the README shows how to download Tiny Shakespeare into `data/`"),
        "{e}"
    );
    let dir = std::env::temp_dir()
        .to_str()
        .expect("UTF-8 path")
        .replace('\\', "/");
    let e = error(&format!(
        "fn main() {{\n    let x = load_bytes(\"{dir}\");\n}}\n"
    ));
    assert!(
        e.starts_with(&format!(
            "runtime error: `load_bytes` can't read `{dir}`: it is a directory"
        )),
        "{e}"
    );
}

// ----- print_text -----

#[test]
fn print_text_writes_utf8_and_replaces_each_bad_sequence() {
    let f = File::new("mixed.txt", b"caf\xC3\xA9 \xFF ok \xE2\x82!");
    let src = format!(
        "fn main() {{\n    let x = load_bytes(\"{}\");\n    print_text(x);\n    print_text(x[0..3]);\n    print_text(x[0]);\n    print_text(x[6]);\n}}\n",
        f.path()
    );
    assert_eq!(run(&src), "café \u{FFFD} ok \u{FFFD}!\ncaf\nc\n\u{FFFD}\n");
    // A weak integer takes `u8`, an untyped array too.
    assert_eq!(main("print_text(65);"), "A\n");
    assert_eq!(main("print_text([79, 75]);"), "OK\n");
    assert_eq!(main("print_text(u8([72, 105]));"), "Hi\n");
}

#[test]
fn print_text_checks_untyped_values_when_it_runs() {
    let src =
        |arg: &str| format!("fn show(x) {{ print_text(x); }}\nfn main() {{ show({arg}); }}\n");
    let first = |e: String| e.lines().next().unwrap_or("").to_owned();
    assert_eq!(
        first(error(&src("i32([1, 2])"))),
        "runtime error: `print_text` prints bytes, a `u8` tensor, not `tensor[i32; 2]`"
    );
    assert_eq!(
        first(error(&src("u8(zeros(2, 2))"))),
        "runtime error: `print_text` prints a scalar or a row of bytes, not `tensor[u8; 2, 2]`"
    );
    assert_eq!(
        first(error(&src("300"))),
        "runtime error: can't convert 300 to `u8`, which holds 0 to 255"
    );
    assert_eq!(
        first(error(&src("\"text\""))),
        "runtime error: `print_text` prints a `u8` tensor of bytes"
    );
}

// ----- randint -----

#[test]
fn randint_draws_the_same_integers_on_every_system() {
    // An independent Python reference of the generator gives these draws
    // for seed 0 (record, section 6).
    assert_eq!(
        main("print(randint(0, 10, 12));\nprint(randint(-3, 3, 8));"),
        "[6, 7, 1, 4, 7, 9, 4, 5, 8, 9, 1, 0]\n[-3, 0, -1, -2, 1, -2, 0, -3]\n"
    );
    // The whole `i64` range (`high` one below `i64::MAX`: excluded).
    let seeded = |src: &str, seed: u64| {
        let options = Options {
            seed,
            ..Options::default()
        };
        outcome(&format!("fn main() {{\n{src}\n}}\n"), &options)
            .map(|(out, _)| out)
            .expect("runs")
    };
    assert_eq!(
        seeded(
            "print(randint(-9_223_372_036_854_775_808, 9_223_372_036_854_775_807, 3));",
            2
        ),
        "[-7338500085415096234, 4160059705436001673, -5829863886033063420]\n"
    );
    // The whole range, `i64::MIN..2^63`, is 2^64 values: one per 64-bit
    // draw, so `i64::MAX` can come out too. The bounds reach the call
    // untyped, since `2^63` is no `i64` literal.
    let whole = "let a = f(-9_223_372_036_854_775_808, 9_223_372_036_854_775_808);\nprint(a);\n}\nfn f(lo, hi) -> tensor[i64; _] { randint(lo, hi, 4)";
    assert_eq!(
        seeded(whole, 3),
        "[3516655840686148800, 2593261852873483502, -5197141895990870703, 626481432380783594]\n"
    );
    // The top of the range is reachable.
    assert_eq!(
        seeded(
            "print(randint(9_223_372_036_854_775_806, 9_223_372_036_854_775_807 + 0, 1));\nlet a = f(9_223_372_036_854_775_806, 9_223_372_036_854_775_808);\nprint(a);\n}\nfn f(lo, hi) -> tensor[i64; _] { randint(lo, hi, 5)",
            4
        ),
        "[9223372036854775806]\n[9223372036854775807, 9223372036854775806, 9223372036854775807, 9223372036854775806, 9223372036854775807]\n"
    );
    // One seed gives one stream; another seed another.
    let a = seeded("print(randint(0, 1000, 6));", 5);
    assert_eq!(a, seeded("print(randint(0, 1000, 6));", 5));
    assert_ne!(a, seeded("print(randint(0, 1000, 6));", 6));
    // A span of one always gives `low`; a count of 0 gives nothing.
    assert_eq!(
        main("print(randint(4, 5, 3), randint(0, 9, 0));"),
        "[4, 4, 4] []\n"
    );
}

#[test]
fn randint_reports_an_empty_range_a_range_past_i64_and_a_negative_count() {
    let call = |args: &str| {
        main_error(&format!(
            "let a = f({args});\n}}\nfn f(lo, hi, n) -> tensor[i64; _] {{ randint(lo, hi, n)"
        ))
    };
    assert_eq!(
        call("5, 5, 3"),
        "`randint` draws from `low..high`, and `5..5` is empty"
    );
    assert_eq!(
        call("0, 18_446_744_073_709_551_615, 3"),
        "`randint` gives `i64` values, and `0..18446744073709551615` reaches past `i64`'s range"
    );
    assert_eq!(call("0, 5, -1"), "`randint` got the negative size -1");
    // A count past any address space: refused, not a crash (8 PiB of
    // `i64`, beyond what even an overcommitting system maps).
    assert_eq!(
        call("0, 5, 1_125_899_906_842_624"),
        "there isn't enough memory for a tensor of shape [1125899906842624]"
    );
    assert_eq!(
        call("0.5, 5, 1"),
        "`randint` needs an integer here, not `{float}`"
    );
}

// ----- sample -----

#[test]
fn sample_has_no_choice_when_one_logit_is_finite_or_the_temperature_is_tiny() {
    assert_eq!(
        main(
            "let ninf = -1.0 / 0.0;\nprint(sample([ninf, 2.0, ninf]), sample([[5.0, ninf], [ninf, -9.0]]));"
        ),
        "1 [0, 1]\n"
    );
    // A tiny temperature makes the largest logit certain: the others'
    // weights underflow to 0.
    assert_eq!(
        main("print(sample([1.0, 3.0, 2.9, 0.5], temperature: 1e-6));"),
        "1\n"
    );
    // Any float type, `bf16` included.
    assert_eq!(main("print(sample(bf16([0.0, 40.0, 0.0])));"), "1\n");
}

/// The share of each index among `n` draws from `logits`.
fn shares(logits: &str, temperature: &str, n: usize) -> Vec<f64> {
    let out = main(&format!(
        "let rows = f32(zeros({n}, 4)) + {logits};\nlet picks = sample(rows, temperature: {temperature});\nfor k in 0..4 {{\n    print(sum(i64(picks == k)));\n}}"
    ));
    out.lines()
        .map(|l| l.parse::<f64>().expect("a count") / n as f64)
        .collect()
}

#[test]
fn sample_draws_in_proportion_to_the_softmax() {
    // Logits ln(1..4): probabilities 0.1, 0.2, 0.3, 0.4. With 20,000 draws
    // each share's standard deviation is at most 0.0035, so 0.02 is more
    // than five of them.
    let logits = "log([1.0, 2.0, 3.0, 4.0])";
    for (got, want) in shares(logits, "1.0", 20_000)
        .iter()
        .zip([0.1, 0.2, 0.3, 0.4])
    {
        assert!((got - want).abs() < 0.02, "{got} vs {want}");
    }
    // Temperature 2 takes square roots of the odds: √1..√4, normalized.
    let roots = [1.0f64, 2f64.sqrt(), 3f64.sqrt(), 2.0];
    let total: f64 = roots.iter().sum();
    for (got, r) in shares(logits, "2.0", 20_000).iter().zip(roots) {
        assert!((got - r / total).abs() < 0.02, "{got} vs {}", r / total);
    }
}

#[test]
fn sample_reports_bad_logits_and_temperatures() {
    let call = |logits: &str, temperature: &str| {
        main_error(&format!(
            "let a = f({logits}, {temperature});\n}}\nfn f(x, t) -> tensor[i64; _] {{ sample(x, temperature: t)"
        ))
    };
    assert_eq!(
        call("[0.0, 0.0 / 0.0]", "1.0"),
        "`sample` can't draw from a logit of NaN (row 0, index 1)"
    );
    assert_eq!(
        call("[[0.0, 1.0], [1.0 / 0.0, 0.0]]", "1.0"),
        "`sample` can't draw from a logit of inf (row 1, index 0)"
    );
    assert_eq!(
        call("[[0.0, 1.0], [-1.0 / 0.0, -1.0 / 0.0]]", "1.0"),
        "`sample` needs a finite logit in every row, and row 1 has none"
    );
    for t in ["0.0", "-1.0", "1.0 / 0.0"] {
        let shown = if t == "1.0 / 0.0" {
            "inf"
        } else {
            t.trim_end_matches(".0")
        };
        assert_eq!(
            call("[0.0, 1.0]", t),
            format!("`sample`'s `temperature:` must be finite and above 0, not {shown}")
        );
    }
    assert_eq!(
        call("[0.0, 1.0]", "[1.0, 2.0]"),
        "`sample`'s `temperature:` must be a number"
    );
    assert_eq!(
        call("1.0", "1.0"),
        "`sample` needs logits with at least one dimension, not a scalar"
    );
    assert_eq!(
        call("[1, 2]", "1.0"),
        "`sample` needs float logits, not `tensor[{integer}; 2]`"
    );
}

//! The CI text test (decision 91): the shipped `examples/tiny_transformer.efe`
//! trains on a small generated text and writes it back, under the debug
//! `efe` binary, as a user would run it.
//!
//! - **The program** is the sample itself, with its config block (from
//!   `// ----- Config: begin` to `// ----- Config: end -----`) replaced in one
//!   substitution by [`CONFIG`]: a 16-wide model, a 16-byte context, 150
//!   steps, and the generated file as the corpus. The test fails if the
//!   markers are missing, repeated or out of order.
//! - **The text** is [`PHRASE`], `Efe runs!` and a line break, 400 times. Its
//!   ten bytes are all different, so each byte decides the next: a model
//!   that learned it predicts every byte, and its unigram entropy is
//!   `ln 10 ≈ 2.303` nats.
//! - **Each seed must** exit 0, bring the training and held-out losses
//!   (the program's fixed windows) to at most [`MAX_LOSS`], and write a sample
//!   that holds the phrase at least [`MIN_PHRASES`] times.
//!
//! Measured headroom (Windows, rustc 1.95.0, seeds 0 to 199; rerun with
//! `EFE_TEXT_SEEDS=200 cargo test -p efe_cli --test text -- --nocapture`,
//! which prints a line per seed): see [`MAX_LOSS`] and [`MIN_PHRASES`]. The
//! test runs seeds 0 to 4, as concurrent processes. `exp` and `ln` may differ
//! in the last bit between systems, so it asserts thresholds only, never
//! exact losses or text.

use std::process::{Command, Output};

/// The line the generated text repeats.
const PHRASE: &str = "Efe runs!\n";

/// How many times the text repeats it: 4,000 bytes.
const REPEATS: usize = 400;

/// The start and end markers of the sample's config block.
const BEGIN: &str = "// ----- Config: begin";
const END: &str = "// ----- Config: end -----";

/// The settings that replace the sample's config block; `PATH` becomes the
/// generated file.
const CONFIG: &str = r#"// ----- Config: begin (the CI test's settings) -----
let T: i64 = 16;
let D: i64 = 16;
let BATCH: i64 = 8;
let STEPS: i64 = 150;
let WARMUP = 50;
let BASE_LR = 0.3_f32;
let MOMENTUM = 0.9;
let SAMPLE_LEN: i64 = 60;
let TEMPERATURE: f32 = 0.5;
let QUICK = false;

fn corpus() -> tensor[u8; _] {
    load_bytes("PATH")
}

// ----- Config: end -----"#;

/// The most the final training or held-out loss may be, in nats: a
/// hundredth of the text's unigram entropy. Over seeds 0 to 199 the worst
/// was seed 49, 0.0003 training and 0.0005 held-out loss (46× under this);
/// the median was under 0.00005. Before the sample's early stop waited for
/// a 100-step mean, a lucky batch could stop training half done: seeds 30,
/// 136 and 199 ended at 0.05 to 0.09, which this limit catches.
const MAX_LOSS: f64 = 0.023;

/// The fewest times the 60-byte sample must hold the whole phrase. The
/// prompt ends 6 bytes into a line, so the sample finishes that line and
/// then has room for 5 whole phrases; every one of seeds 0 to 199 wrote all
/// 5.
const MIN_PHRASES: usize = 3;

/// A file in the temporary directory, removed on drop.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("efe-text-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).expect("write a test file");
        Self(path)
    }

    /// The path, with forward slashes, as a string literal holds it.
    fn literal(&self) -> String {
        self.0.to_str().expect("UTF-8 path").replace('\\', "/")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The shipped sample with its config block replaced by [`CONFIG`].
fn program(corpus: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/tiny_transformer.efe");
    let sample = std::fs::read_to_string(path)
        .expect("read examples/tiny_transformer.efe")
        .replace("\r\n", "\n");
    assert_eq!(
        sample.matches(BEGIN).count(),
        1,
        "the sample needs one `{BEGIN}` marker"
    );
    assert_eq!(
        sample.matches(END).count(),
        1,
        "the sample needs one `{END}` marker"
    );
    let begin = sample.find(BEGIN).expect("counted");
    let end = sample.find(END).expect("counted") + END.len();
    assert!(begin < end, "the config block's markers are out of order");
    format!(
        "{}{}{}",
        &sample[..begin],
        CONFIG.replace("PATH", corpus),
        &sample[end..]
    )
}

/// The number after `label` in `out`.
fn number_after(out: &str, label: &str) -> f64 {
    let at = out
        .find(label)
        .unwrap_or_else(|| panic!("no `{label}` in:\n{out}"))
        + label.len();
    out[at..]
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no number after `{label}` in:\n{out}"))
}

/// What one seed's run showed.
struct Run {
    seed: u64,
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Run {
    fn from(seed: u64, out: Output) -> Self {
        Self {
            seed,
            status: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// The generated text: everything after the `sample:` line.
    fn sample(&self) -> &str {
        self.stdout
            .find("sample: ")
            .and_then(|at| self.stdout[at..].find('\n').map(|nl| at + nl + 1))
            .map_or("", |start| &self.stdout[start..])
    }
}

#[test]
fn the_sample_learns_a_repeated_phrase_and_writes_it() {
    let text = Scratch::new("phrase.txt", PHRASE.repeat(REPEATS).as_bytes());
    let file = Scratch::new("tiny.efe", program(&text.literal()).as_bytes());
    let seeds: u64 = std::env::var("EFE_TEXT_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    // Ten processes at a time: each seed is its own `efe run`.
    let mut runs = Vec::new();
    for chunk in (0..seeds).collect::<Vec<_>>().chunks(10) {
        let children: Vec<_> = chunk
            .iter()
            .map(|&seed| {
                let child = Command::new(env!("CARGO_BIN_EXE_efe"))
                    .args(["run", &file.literal(), "--seed", &seed.to_string()])
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("start efe");
                (seed, child)
            })
            .collect();
        for (seed, child) in children {
            runs.push(Run::from(
                seed,
                child.wait_with_output().expect("wait for efe"),
            ));
        }
    }
    let entropy = (PHRASE.len() as f64).ln();
    for r in &runs {
        assert_eq!(
            r.status,
            Some(0),
            "seed {}:\n{}{}",
            r.seed,
            r.stdout,
            r.stderr
        );
        let measured = number_after(&r.stdout, "unigram entropy (nats) train:");
        assert!(
            (measured - entropy).abs() < 1e-9,
            "seed {}: entropy {measured}, not ln 10",
            r.seed
        );
        println!(
            "seed {:3}: first {:.3}, train {:.1e}, held-out {:.1e}, phrases {}",
            r.seed,
            number_after(&r.stdout, "step 0 loss:"),
            number_after(&r.stdout, "train_loss:"),
            number_after(&r.stdout, "held_out_loss:"),
            r.sample().matches(PHRASE).count()
        );
    }
    for r in &runs {
        let train = number_after(&r.stdout, "train_loss:");
        let held = number_after(&r.stdout, "held_out_loss:");
        assert!(
            train <= MAX_LOSS && held <= MAX_LOSS,
            "seed {}: losses {train} and {held}, above {MAX_LOSS}\n{}",
            r.seed,
            r.stdout
        );
        let phrases = r.sample().matches(PHRASE).count();
        assert!(
            phrases >= MIN_PHRASES,
            "seed {}: the sample holds the phrase {phrases} times, under {MIN_PHRASES}\n{}",
            r.seed,
            r.stdout
        );
    }
}

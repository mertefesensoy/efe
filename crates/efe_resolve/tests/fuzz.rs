//! A deterministic, std-only fuzz test: the resolver never panics, never hangs,
//! and keeps its invariants on any tree the parser returns, including trees
//! full of `Error` nodes from parse recovery.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

use common::check_invariants;
use efe_parser::parse;
use efe_resolve::resolve;

/// Knuth's MMIX LCG, as in the lexer's and parser's fuzz tests.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}

/// Snippets that stress resolution: scopes, `self`, members, dimensions,
/// duplicates, built-ins, and the usual syntax.
const POOL: &[&str] = &[
    "fn f(",
    "where E: float",
    " = normal(4, std: 0.1)",
    "_T",
    "where N: int, ",
    "E: number",
    "fn g(self, ",
    "layer L {",
    "struct S {",
    "enum E { A(x: f32), B(e: E), C }",
    // Stage G3a.
    "fn h[type T](x: T) -> Option[T] {",
    "[type T]",
    "Option.Some(v: ",
    "Option.None",
    "Result.Err(e: ",
    "where T: key",
    "E[E[T]]",
    "id[i64](",
    // Stage G3b.
    "let xs: list[i64] = [",
    "push(xs, ",
    "contains(xs, ",
    "for x in [",
    // Stage G3c.
    "let m: map[str, i64] = [",
    "[:]",
    "get_or(m, ",
    "map[i64]",
    "E.A(x: ",
    "E.C",
    "E.Q",
    "match x { E.A(x) => x, E.B(e: y) => ",
    "_ => ",
    "D..",
    "| 5 =>",
    "n =>",
    "}",
    "let ",
    "let mut ",
    "param ",
    "buffer ",
    "self",
    "self.",
    "x",
    "y",
    "W_q",
    "Wq",
    "B",
    "D",
    "tensor[E; ..S]",
    "tensor[_; ..]",
    "tensor[f16; 4 * D, (B + 1) * T]",
    "struct Batch[B, T] {",
    "Batch[B, T]",
    "Batch[_]",
    "fn relu(x: tensor[E; ..S]) -> tensor[E; ..S];",
    "f32(",
    "|> f32",
    "E(",
    "zeros(B, T)",
    "let B = ",
    "_",
    "relu",
    "softmax",
    "f32",
    "Config",
    "L",
    "S",
    "f",
    "g",
    "tensor[f32; ",
    "tensor[f32]",
    "for i in ",
    "while ",
    "if ",
    "else ",
    "return ",
    "grad(",
    "wrt: ",
    "d: ",
    ":",
    ";",
    ",",
    "=",
    "+",
    "@",
    "|>",
    "&",
    "|",
    "^",
    "<<",
    ">>",
    "0x1F",
    "..",
    ".",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "0",
    "1.5",
    "\"s\"",
    "\n",
    " ",
];

fn check(src: &str) {
    let parsed = parse(src);
    let out = resolve(src, &parsed.file);
    check_invariants(src, &parsed.file, &out);
}

fn run_with_watchdog(name: &str, cases: impl FnOnce(&mut dyn FnMut(usize, &str)) + Send + 'static) {
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let mut failure: Option<String> = None;
            let mut run = |case: usize, src: &str| {
                if failure.is_none() && catch_unwind(AssertUnwindSafe(|| check(src))).is_err() {
                    failure = Some(format!("case {case} failed on input {src:?}"));
                }
            };
            cases(&mut run);
            let _ = done_tx.send(failure);
        })
        .expect("spawn the fuzz worker");
    match done_rx.recv_timeout(Duration::from_secs(300)) {
        Ok(None) => worker.join().expect("worker finished"),
        Ok(Some(failure)) => panic!("{failure}"),
        Err(_) => panic!("{name} did not finish in time: the resolver may loop forever"),
    }
}

#[test]
fn fuzz_snippet_soup() {
    run_with_watchdog("snippet soup", |run| {
        let mut rng = Lcg(0x5EED_EFE0_2E50_0001);
        let mut src = String::new();
        for case in 0..10_000 {
            src.clear();
            for _ in 0..rng.below(80) {
                src.push_str(POOL[rng.below(POOL.len())]);
                if rng.below(3) != 0 {
                    src.push(' ');
                }
            }
            run(case, &src);
        }
    });
}

#[test]
fn fuzz_mutated_sample() {
    const SAMPLE: &str = include_str!("../../../examples/tiny_transformer.efe");
    run_with_watchdog("mutated sample", |run| {
        let mut rng = Lcg(0xD15E_A5ED_2E50_0007);
        for case in 0..2_000 {
            let mut src = SAMPLE.to_owned();
            for _ in 0..1 + rng.below(4) {
                let at = rng.below(src.len() + 1);
                let at = (0..=at)
                    .rev()
                    .find(|&i| src.is_char_boundary(i))
                    .unwrap_or(0);
                if rng.below(2) == 0 {
                    let end = (at + 1 + rng.below(12)..=src.len())
                        .find(|&i| src.is_char_boundary(i))
                        .unwrap_or(src.len());
                    src.replace_range(at..end, "");
                } else {
                    src.insert_str(at, POOL[rng.below(POOL.len())]);
                }
            }
            run(case, &src);
        }
    });
}

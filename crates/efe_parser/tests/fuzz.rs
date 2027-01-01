//! A deterministic, std-only fuzz test.
//!
//! A linear congruential generator builds many random sources, and each must
//! parse without panicking, terminate, and satisfy every invariant in
//! `common::check_invariants` (span nesting and bounds, sorted diagnostics,
//! correct positions, lexing errors passed through exactly). It isn't guided by
//! the code that an input reaches; it is a cheap, reproducible net for panics, hangs and
//! invariant breaks in combinations nobody thought to write by hand. The folder
//! `fuzz/` has the guided one, with the same rules for the syntax.
//!
//! Termination is checked with a watchdog: the cases run on a worker thread, and
//! the test fails if that thread does not finish in time.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

use common::check_invariants;
use common::syntax::tokens_agree;
use efe_parser::{parse, parse_tokens};

/// Knuth's MMIX LCG, as in the lexer's fuzz test: `state = state *
/// 6364136223846793005 + 1442695040888963407 (mod 2^64)`, full period 2^64,
/// outputs from the high bits.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    /// Uniform-ish in `0..n` (modulo bias is irrelevant here).
    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}

/// Token snippets: keywords, contextual keywords, names, numbers, strings,
/// operators, delimiters, doc and plain comments, line breaks, a few whole
/// constructs that hit specific error paths, and characters the lexer rejects.
const POOL: &[&str] = &[
    "fn",
    "where",
    "param W: tensor[f32; 4] = ",
    "= normal(4, std: 0.1);",
    "where E: float",
    "E: int,",
    "number",
    "let",
    "mut",
    "tensor",
    "grad",
    "layer",
    "if",
    "else",
    "for",
    "while",
    "return",
    "true",
    "false",
    "struct",
    "enum",
    "match",
    "=>",
    "Shape.Rect(w, h: _, ..)",
    "match s { _ => ",
    "0x30..0x3A | -1 =>",
    "..0x80",
    "\"fn\" | KW",
    "enum E { A(x: f32), B }",
    // Stage G3a.
    "[type T]",
    "type",
    "Option[Option[",
    "where K: key",
    "struct B[N, type T] where T: eq {",
    "fn first[type T](l: List[T]) -> T",
    "E[E[T]]",
    // Stage G3b.
    "list[",
    "[]",
    "xs[1..]",
    "for x in xs {",
    // Stage G3c.
    "map[str, ",
    "[:]",
    "[\"a\": ",
    "[k: v, ",
    "m[k] = ",
    "param",
    "buffer",
    "in",
    "wrt",
    "_",
    "x",
    "W₁",
    "θ",
    "Config",
    "f32",
    "bf16",
    "bool",
    "B",
    "0",
    "512",
    "1.5",
    "3e-4_f32",
    "8_i4",
    "\"s\"",
    "\"bad\\q\"",
    "\"open",
    "+",
    "-",
    "*",
    "/",
    "%",
    "@",
    "=",
    "==",
    "!=",
    "<",
    ">",
    "<=",
    ">=",
    "->",
    "..",
    "**",
    "|>",
    ".*",
    "!",
    "&&",
    "||",
    "|",
    "&",
    "^",
    "<<",
    ">>",
    "0x1F",
    "f\"a{x}b\"",
    "f\"{x:.3}\"",
    "f\"{",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    ";",
    ".",
    "/// doc\n",
    "// note\n",
    "\n",
    "\n    ",
    "\r\n",
    "x.0",
    "x.0.1",
    "Config { d: 1 }",
    "tensor[f16; B, D]",
    "tensor[f16; 4 * D]",
    "tensor[E; ..S]",
    "tensor[_; ..]",
    "tensor[F32; B]",
    "tensor[f16; (B + 1) * T]",
    "tensor[f16; ..S, ..R]",
    "tensor[f16; D / 2]",
    "tensor[f16; _ * 2]",
    "Batch[B, T]",
    "struct Batch[B, T] {",
    "fn relu(x: tensor[E; ..S]) -> tensor[E; ..S];",
    "(D * (",
    "grad(L, wrt: θ)",
    "a < b < c",
    "a..b..c",
    "f(k: 1, x)",
    "$",
    "²",
];

/// Parses `src`, checks the invariants, and checks that `parse_tokens` on the
/// lexer's tokens agrees with `parse`.
fn check(src: &str) {
    let out = parse(src);
    check_invariants(src, &out);
    tokens_agree(src, &out);
}

/// Runs `cases` on a worker thread; fails if any case panics, or if the whole
/// run does not finish within `limit` (a hang).
fn run_with_watchdog(
    name: &str,
    limit: Duration,
    cases: impl FnOnce(&mut dyn FnMut(usize, &str)) + Send + 'static,
) {
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let mut failure: Option<String> = None;
            let mut run = |case: usize, src: &str| {
                if failure.is_some() {
                    return;
                }
                let result = catch_unwind(AssertUnwindSafe(|| check(src)));
                if result.is_err() {
                    failure = Some(format!("case {case} failed on input {src:?}"));
                }
            };
            cases(&mut run);
            let _ = done_tx.send(failure);
        })
        .expect("spawn the fuzz worker");
    match done_rx.recv_timeout(limit) {
        Ok(None) => worker.join().expect("worker finished"),
        Ok(Some(failure)) => panic!("{failure}"),
        Err(_) => panic!("{name} did not finish within {limit:?}: the parser may loop forever"),
    }
}

#[test]
fn fuzz_token_soup() {
    run_with_watchdog("token soup", Duration::from_secs(300), |run| {
        const CASES: usize = 20_000;
        let mut rng = Lcg(0x5EED_EFE0_9A25_0001);
        let mut src = String::new();
        for case in 0..CASES {
            src.clear();
            let pieces = rng.below(64);
            for _ in 0..pieces {
                src.push_str(POOL[rng.below(POOL.len())]);
                if rng.below(4) != 0 {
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
    run_with_watchdog("mutated sample", Duration::from_secs(300), |run| {
        const CASES: usize = 2_000;
        let boundaries: Vec<usize> = SAMPLE
            .char_indices()
            .map(|(i, _)| i)
            .chain([SAMPLE.len()])
            .collect();
        let mut rng = Lcg(0xD15E_A5ED_0000_0007);
        for case in 0..CASES {
            let mut src = SAMPLE.to_owned();
            for _ in 0..1 + rng.below(4) {
                // Positions are drawn on the original's char boundaries and
                // snapped to the current text, which only shrinks or grows by
                // whole fragments.
                let at = boundaries[rng.below(boundaries.len())].min(src.len());
                let at = (0..=at)
                    .rev()
                    .find(|&i| src.is_char_boundary(i))
                    .unwrap_or(0);
                if rng.below(2) == 0 {
                    let len = 1 + rng.below(12);
                    let end = (at + len..=src.len())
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

/// What the guided fuzzing found once, in `fuzz/found`, never breaks a rule again.
#[test]
fn everything_the_fuzzer_found_keeps_the_rules() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fuzz/found");
    let mut files = 0;
    for entry in std::fs::read_dir(folder).expect("fuzz/found") {
        let path = entry.expect("an entry").path();
        let src = std::fs::read_to_string(&path).expect("a text");
        println!("{}", path.display());
        check(&src);
        files += 1;
    }
    assert!(files > 0, "fuzz/found is empty");
}

#[test]
fn parse_tokens_survives_any_token_slice() {
    let a = "fn f(x) { x + 1 }\nlet y = [1, 2];\n";
    let b = "θ";
    let tokens = efe_lexer::lex(a).tokens;
    // Tokens from another source, truncated slices without `Eof`, and nothing.
    for end in 0..=tokens.len() {
        let slice = &tokens[..end];
        let _ = parse_tokens(a, slice);
        let _ = parse_tokens(b, slice);
        let _ = parse_tokens("", slice);
    }
    let mut reversed = tokens.clone();
    reversed.reverse();
    let _ = parse_tokens(a, &reversed);
    let _ = parse_tokens(a, &reversed[1..]); // reversed, without the leading Eof
}

#[test]
fn lcg_is_deterministic() {
    let mut a = Lcg(1);
    let mut b = Lcg(1);
    for _ in 0..100 {
        assert_eq!(a.next(), b.next());
    }
}

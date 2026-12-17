//! A deterministic, std-only fuzz test.
//!
//! A linear congruential generator builds many random inputs, and each must lex
//! without panicking and satisfy every invariant in `common::check_invariants`.
//! This is not coverage-guided fuzzing; it is a cheap, reproducible net for
//! panics and invariant breaks in combinations nobody thought to write by hand.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use common::check_invariants;
use efe_lexer::lex;

/// Knuth's MMIX LCG: `state = state * 6364136223846793005 + 1442695040888963407
/// (mod 2^64)`. It has full period 2^64; the high bits are the well-mixed ones,
/// so outputs take bits 33..64.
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

/// Fragments that probe token boundaries: operator prefixes, number pieces,
/// suffixes, comment markers, quotes and escapes, line endings, Unicode letters and
/// math symbols, superscripts and subscripts, and invalid whitespace.
const POOL: &[&str] = &[
    "a", "z", "x", "T", "_", "θ", "γ", "∇", "∂", "₁", "ᵢ", "²", "ⁿ", "ᵀ", "₊", "é", "e\u{301}",
    "s\u{327}", "\u{307}", "\u{202E}", "\u{AD}", "0", "1", "9", "e", "E", "_f32", "_bf16",
    "_f8e4m3", "_x", "_", "+", "-", "*", "/", "%", "@", "=", "!", "<", ">", ".", "|", "&", "(",
    ")", "{", "}", "[", "]", ",", ":", ";", "\"", "\\", "\\n", "\\q", "n", "q", " ", " ", "  ",
    "\t", "\n", "\r", "\r\n", "//", "///", "////", "\u{A0}", "\u{2003}", "\u{FEFF}", "\u{200B}",
    "$", "#", "'", "`", "🦀", "\u{0}", "fn", "let", "grad", "tensor", "layers", "1e-4", "0..10",
    "1.*x", "t.T", ".5", "||>", "|>", "&&", "**", ".*", "->", "!=", "^", "<<", ">>", "0x", "0b",
    "0o", "0X", "F", "_u8", "\\u{", "}", "f\"", "{x}", "{{", "}}", ":.3", "{",
];

fn run_case(case: usize, src: &str) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let out = lex(src);
        check_invariants(src, &out);
    }));
    if result.is_err() {
        panic!("case {case} failed on input {src:?}");
    }
}

#[test]
fn fuzz_fragment_soup() {
    const CASES: usize = 20_000;
    let mut rng = Lcg(0x5EED_EFE0_1E7E_0001);
    let mut src = String::new();
    for case in 0..CASES {
        src.clear();
        if rng.below(16) == 0 {
            src.push('\u{FEFF}'); // sometimes start with a BOM
        }
        let pieces = rng.below(48);
        for _ in 0..pieces {
            src.push_str(POOL[rng.below(POOL.len())]);
        }
        run_case(case, &src);
    }
}

#[test]
fn fuzz_random_code_points() {
    const CASES: usize = 5_000;
    let mut rng = Lcg(0xC0DE_D00D_0000_0042);
    let mut src = String::new();
    for case in 0..CASES {
        src.clear();
        let len = rng.below(40);
        for _ in 0..len {
            // Mostly ASCII (where the token chars are), some BMP, some astral.
            let cp = match rng.below(10) {
                0..=5 => rng.below(0x80) as u32,
                6..=8 => rng.below(0x1_0000) as u32,
                _ => rng.below(0x11_0000) as u32,
            };
            // Surrogates are not chars; skip them.
            if let Some(c) = char::from_u32(cp) {
                src.push(c);
            }
        }
        run_case(case, &src);
    }
}

#[test]
fn lcg_is_deterministic() {
    let mut a = Lcg(1);
    let mut b = Lcg(1);
    for _ in 0..100 {
        assert_eq!(a.next(), b.next());
    }
}

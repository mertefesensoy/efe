//! A deterministic, std-only fuzz test: the checker never panics, never hangs,
//! and keeps its invariants: on trees full of `Error` nodes and unresolved
//! names, and on well-formed expressions that mix types at random. Every
//! input that checks clean is also lowered to the IR and verified (through
//! `common::check_invariants`), so lowering never panics on them either.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

use common::check_invariants;
use efe_check::check;
use efe_parser::parse;
use efe_resolve::resolve;

/// Knuth's MMIX LCG, as in the other fuzz tests.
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

/// Snippets that stress checking: types, shapes, calls, operators.
const POOL: &[&str] = &[
    "fn f(x: tensor[f32; B, D]) -> tensor[f32; B, D] {",
    "fn g(a: f32, b: i64) -> f32 {",
    "struct S[B] { x: tensor[f16; B]; }",
    "enum E { A(v: f32), B(e: E, n: i64), C }",
    // Stage G3a.
    "fn h[type T](x: T, y: Option[T]) -> T where T: eq {",
    "enum L[type T] { C(h: T, t: L[T]), N }",
    "enum Nest[type T] { M(n: Nest[Option[T]]), E }",
    "struct Q[B, type T] where T: key { x: tensor[f32; B]; t: T; }",
    "let o: Option[i64] = Option.None;",
    "Option.None",
    "Option.Some(v: ",
    "Result.Ok(v: 1)",
    "h(Option.Some(v: x), ",
    "f\"{x}\"",
    // Stage G3b.
    "let xs: list[i64] = [1, 2];",
    "let ws = [\"a\", \"b\"];",
    "xs = push(xs, 3);",
    "push(xs, 3);",
    "[]",
    "for w in ws { print(w); }",
    "xs[0] = xs[1] + len(xs);",
    "index_of(ws, \"a\")",
    "reverse(xs) == xs",
    "xs + xs",
    // Stage G3c.
    "let m = [\"a\": 1, \"b\": 2];",
    "let e: map[str, i64] = [:];",
    "m[\"c\"] = get_or(m, \"c\", 0) + 1;",
    "print(m[\"a\"], keys(m), values(m), has(m, \"z\"), get(m, \"a\"));",
    "m = remove(m, \"a\");",
    "for k in m { }",
    "[1.5: 2]",
    "[\"a\": 1, \"a\": 2]",
    "m == e",
    "E.A(v: ",
    "E.C",
    "match x { E.A(v) => v, E.B(n, ..) => ",
    "_ => 0.0 }",
    "x == E.C",
    "match b { 0..10 | 20 => 1, ..0 => 2, K => 3, _ => 0 }",
    "match b { true => 1, false => 0, _ => 2 }",
    "\"a\" | \"b\" =>",
    "struct T { t: T; }",
    "layer L { param W: tensor[f32; 4, 4]; fn forward(self, x: tensor[f32; 4]) -> tensor[f32; 4] { x @ self.W } }",
    "let D = 512;",
    "let K: i64 = 3;",
    "let ",
    "let mut ",
    "x",
    "a",
    "b",
    "D",
    "K",
    "f(x)",
    "g(1.0, 2)",
    "S(x: ",
    "f32(",
    "|> f",
    "x.T",
    "x[0]",
    "x[1..]",
    "[1.0, 2.0]",
    "tensor[f32; 4 * D]",
    "tensor[bf16; _, D]",
    "if a < 1.0 {",
    "} else {",
    "for i in 0..3 {",
    "return ",
    "grad(",
    "wrt: ",
    "where E: float",
    "layer M { param W: tensor[f32; 4] = normal(4, std: 0.1); param l: L; buffer k: tensor[bool; 4]; }",
    "layer A { param a: A; }",
    "M(l: ",
    "L()",
    "grad(x, wrt: ",
    " - 0.5 * ",
    "norm(",
    "fn h(x: tensor[E; N]) -> tensor[E; N] where E: number { x * 2 }",
    "sum(x, axis: -1)",
    "transpose(x, 0, 1)",
    "expand(",
    "parameters(",
    "relu(",
    "+",
    "-",
    "*",
    ".*",
    "/",
    "@",
    "**",
    "==",
    "&&",
    "!",
    "=",
    ";",
    ",",
    ":",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "0",
    "2",
    "0.5",
    "1_000",
    "true",
    "\"s\"",
    "\n",
    " ",
];

fn run_check(src: &str) {
    let parsed = parse(src);
    let resolved = resolve(src, &parsed.file);
    let out = check(src, &parsed.file, &resolved);
    check_invariants(src, &parsed.file, &resolved, &out);
}

fn run_with_watchdog(name: &str, cases: impl FnOnce(&mut dyn FnMut(usize, &str)) + Send + 'static) {
    let (done_tx, done_rx) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name(name.to_owned())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let mut failure: Option<String> = None;
            let mut run = |case: usize, src: &str| {
                if failure.is_none() && catch_unwind(AssertUnwindSafe(|| run_check(src))).is_err() {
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
        Err(_) => panic!("{name} did not finish in time: the checker may loop forever"),
    }
}

#[test]
fn fuzz_snippet_soup() {
    run_with_watchdog("snippet soup", |run| {
        let mut rng = Lcg(0x5EED_EFE0_2B00_0001);
        let mut src = String::new();
        for case in 0..8_000 {
            src.clear();
            for _ in 0..rng.below(60) {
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
        let mut rng = Lcg(0xD15E_A5ED_2B00_0007);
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

/// Operands of every kind the checker distinguishes.
const OPERANDS: &[&str] = &[
    "a",
    "b",
    "s",
    "n",
    "m",
    "c",
    "2",
    "0.5",
    "true",
    "B",
    "D",
    "a.T",
    "a[0]",
    "b[1..]",
    "[1.0, 2.0]",
    "f32(n)",
    "i64(s)",
    "id(a)",
    "id(b)",
    "cfg",
    "cfg.w",
    "(a |> id)",
    "relu(a)",
    "exp(n)",
    "sum(a, axis: 1)",
    "softmax(a, axis: -1)",
    "mean(m)",
    "len(a)",
    "len(a, axis: 5)",
    "transpose(a, 0, 1)",
    "reshape(a, B * D)",
    "zeros(B, D)",
    "expand(b, B, D)",
    "maximum(a, b)",
    "maximum(m, 1)",
    "norm(c)",
    "finite(a)",
    "half(a)",
    "half(m)",
    "l",
    "-l",
    "Lw()",
    "norm(l)",
    "grad(s, wrt: l)",
    "k",
    "t",
    "!k",
    "0xF0",
    "0b101",
    "t >> k",
    "f\"{a} {n:>4}\"",
    "str(n)",
    "parse_i64(str(k))",
    "to_bits(a)",
    "to_bits(n)",
    "f32_from_bits(to_bits(a))",
    "wrapping_mul(t, 3)",
    "wrapping_add(k, n)",
    "wrapping_sub(1, 2)",
];

const OPS: &[&str] = &[
    "+", "-", "*", ".*", "/", "%", "**", "@", "==", "<", "&&", "||", "&", "|", "^", "<<", ">>",
];

/// Random well-formed expressions over typed operands: every one parses and
/// resolves, and most are type errors. The checker must handle each one.
#[test]
fn fuzz_typed_expressions() {
    run_with_watchdog("typed expressions", |run| {
        let mut rng = Lcg(0x7E57_EFE0_2B00_0003);
        let header = "struct Cfg[D] { w: tensor[f32; D, D]; }\nfn id(x: tensor[f32; ..S]) -> tensor[f32; ..S] { x }\nfn half(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float { x * 0.5 }\nlayer Lw { param W: tensor[f32; 4] = zeros(4); }\nfn f(a: tensor[f32; B, D], b: tensor[f32; D], s: f32, n: i64, m: tensor[bool; B, D], c: tensor[f16; B, D], cfg: Cfg[D], l: Lw, k: u8, t: tensor[i32; B, D]) -> f32 {\n    let e = ";
        let mut src = String::new();
        // How many cases reach the checker (they parse and resolve), and how
        // many of those are type errors: the generator must do both, or it
        // tests nothing.
        let (mut reached, mut rejected) = (0, 0);
        for case in 0..6_000 {
            src.clear();
            src.push_str(header);
            let terms = 1 + rng.below(6);
            let mut open = 0;
            for t in 0..terms {
                if t > 0 {
                    src.push(' ');
                    src.push_str(OPS[rng.below(OPS.len())]);
                    src.push(' ');
                }
                if rng.below(4) == 0 {
                    src.push('(');
                    open += 1;
                }
                if rng.below(6) == 0 {
                    src.push('-');
                }
                src.push_str(OPERANDS[rng.below(OPERANDS.len())]);
                if open > 0 && rng.below(3) == 0 {
                    src.push(')');
                    open -= 1;
                }
            }
            for _ in 0..open {
                src.push(')');
            }
            src.push_str(";\n    s\n}\n");
            let parsed = parse(&src);
            let resolved = resolve(&src, &parsed.file);
            if parsed.diagnostics.is_empty() && resolved.diagnostics.is_empty() {
                reached += 1;
                if check(&src, &parsed.file, &resolved).has_errors() {
                    rejected += 1;
                }
            }
            run(case, &src);
        }
        assert!(
            reached > 5_000,
            "only {reached} of 6000 cases reached the checker"
        );
        assert!(
            rejected > reached / 4 && rejected < reached,
            "{rejected} of {reached} were type errors"
        );
        // The ones that check clean are also lowered to the IR and verified
        // (`common::lowers`, decision 75): about 1,200 of them.
        assert!(
            reached - rejected > 1_000,
            "only {} cases checked clean, so few reached lowering",
            reached - rejected
        );
    });
}

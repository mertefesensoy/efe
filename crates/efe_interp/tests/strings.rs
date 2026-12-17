//! Stage G1a: `str` when the program runs (decisions 105, 106, 113, 114):
//! joining, comparing, bytes and slices by byte offset, the boundary
//! errors with their rendered spans, and appends that stay in place.

mod common;

use std::time::{Duration, Instant};

use common::{error, main, outcome, run};
use efe_interp::Options;

#[test]
fn join_compare_index_slice_and_len() {
    let out = main(
        "    let s = \"Şensoy\";\n    let t = s + \", Efe\";\n    print(t, len(s), len(t), s[0], s[1], s[2], s[..2], s[2..], s[7..], len(s[7..]));\n    print(\"abc\" < \"abd\", \"ab\" < \"abc\", \"b\" > \"abc\", \"Z\" < \"a\", \"abc\" == \"abc\", \"abc\" != \"abd\", \"\" <= \"\");",
    );
    assert_eq!(
        out,
        "Şensoy, Efe 7 12 197 158 101 Ş ensoy  0\ntrue true true true true true true\n"
    );
}

#[test]
fn comparison_is_code_point_order_not_a_dictionary() {
    // Byte order is code-point order: `ı` (U+0131) and `İ` (U+0130) sort
    // after every ASCII letter, and `İ` before `ı`, unlike a Turkish
    // dictionary (decision 114).
    let out = main("    print(\"z\" < \"ı\", \"İ\" < \"ı\", \"ı\" < \"i\", \"Ş\" < \"Ü\");");
    assert_eq!(out, "true true false false\n");
}

/// Text the checker can't see: a function's result is read only at runtime.
const RUNTIME_TEXT: &str = "fn name() -> str {\n    \"Şensoy\"\n}\n\n";

#[test]
fn a_slice_inside_a_character_is_a_runtime_error_with_its_span() {
    let src = format!("{RUNTIME_TEXT}fn main() {{\n    let s = name();\n    let t = s[1..];\n}}\n");
    assert_eq!(
        error(&src),
        "runtime error: byte offset 1 is inside the character `Ş` (bytes 0..2)\n --> t.efe:7:13\n  |\n7 |     let t = s[1..];\n  |             ^^^^^^\n  = help: slice at a character boundary: 0 or 2\n"
    );
}

#[test]
fn every_offset_error_at_runtime() {
    let cases = [
        (
            "s[3..1]",
            "the slice starts at byte 3, after its end, byte 1",
        ),
        (
            "s[..8]",
            "byte offset 8 is out of range: the `str` has 7 bytes",
        ),
        ("s[i..]", "a byte offset can't be negative: -1"),
        (
            "s[7]",
            "byte offset 7 is out of range: the `str` has 7 bytes",
        ),
        ("s[i]", "a byte offset can't be negative: -1"),
        (
            "s[0..1]",
            "byte offset 1 is inside the character `Ş` (bytes 0..2)",
        ),
    ];
    for (expr, message) in cases {
        let src = format!(
            "{RUNTIME_TEXT}fn main() {{\n    let s = name();\n    let i = -1;\n    let t = {expr};\n}}\n"
        );
        let e = error(&src);
        assert_eq!(
            e.lines().next(),
            Some(format!("runtime error: {message}").as_str()),
            "{expr}"
        );
    }
    // A byte inside a character can be read: only slices need boundaries.
    let src = format!("{RUNTIME_TEXT}fn main() {{\n    print(name()[1]);\n}}\n");
    assert_eq!(run(&src), "158\n");
}

#[test]
fn str_has_value_semantics() {
    // `t` shares `s`'s text; appending to `t` copies it first, and `s`
    // keeps its value (decision 106, as C10 for tensors).
    let src = "fn main() {\n    let s = \"ab\";\n    let mut t = s;\n    t = t + \"c\";\n    t = t + \"d\";\n    print(s, t);\n}\n";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "ab abcd\n");
    // One copy for the first append; the second appends to the copy.
    assert_eq!(stats.copies, 1);
}

#[test]
fn a_chain_copies_its_first_text_once() {
    let src = "fn f(s: str) -> str {\n    s + \"-\" + s + \"!\"\n}\n\nfn main() {\n    let s = \"ab\";\n    print(f(s), s);\n}\n";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "ab-ab! ab\n");
    assert_eq!(stats.copies, 1);
}

#[test]
fn appending_a_text_to_itself_and_through_a_block() {
    // `s = s + s` reads `s` twice: the second read shares it, so it is
    // copied, not emptied.
    let out =
        main("    let mut s = \"ab\";\n    s = s + s;\n    s = s + s + \"!\";\n    print(s);");
    assert_eq!(out, "abababab!\n");
    // A part that assigns `s` keeps the plain order: `s` is read first.
    let out = main("    let mut s = \"old\";\n    s = s + { s = \"z\"; \"y\" };\n    print(s);");
    assert_eq!(out, "oldy\n");
    let out = main(
        "    let mut s = \"a\";\n    let c = true;\n    s = s + if c { \"b\" } else { \"c\" } + \"d\";\n    print(s);",
    );
    assert_eq!(out, "abd\n");
}

/// `n` appends of `piece` each, in a loop, as output is built.
fn appends(n: usize, piece: &str) -> String {
    format!(
        "fn build(n: i64) -> str {{\n    let mut out = \"\";\n    for i in 0..n {{\n        out = out + \"{piece}\";\n    }}\n    out\n}}\n\nfn main() {{\n    print(len(build({n})));\n}}\n"
    )
}

#[test]
fn appends_in_a_loop_never_copy() {
    // Decision 106: 100,000 appends, each in place. With a copy per append
    // this would move about 5 GB; the count proves there is none.
    let (out, stats) = outcome(&appends(100_000, "x"), &Options::default()).expect("runs");
    assert_eq!(out, "100000\n");
    assert_eq!(stats.copies, 0);
    // Several parts per append, from a struct field and a slice, too.
    let src = "struct P {\n    name: str;\n}\n\nfn main() {\n    let p = P(name: \"Şensoy\");\n    let mut out = \"\";\n    for i in 0..1000 {\n        out = out + p.name[2..] + \",\";\n    }\n    print(len(out), out[0..12]);\n}\n";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "6000 ensoy,ensoy,\n");
    assert_eq!(stats.copies, 0);
}

#[test]
fn appends_take_linear_time() {
    // The time grows with the count, not its square: four times the
    // appends take about four times as long. With a copy per append, the
    // copying (n²/2 pieces of 256 bytes: 0.2 TB moved for 40,000) would
    // dominate and take about sixteen times as long. The best of three
    // runs of each size, against a generous bound, keeps a busy machine
    // from failing it.
    let piece = "0123456789abcdef".repeat(16);
    let time = |n: usize| -> Duration {
        let src = appends(n, &piece);
        (0..3)
            .map(|_| {
                let start = Instant::now();
                let (out, _) = outcome(&src, &Options::default()).expect("runs");
                let took = start.elapsed();
                assert_eq!(out, format!("{}\n", n * 256));
                took
            })
            .min()
            .unwrap_or_default()
    };
    let small = time(10_000);
    let large = time(40_000);
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-9);
    assert!(
        ratio < 8.0,
        "40,000 appends took {large:?}, 10,000 took {small:?}: {ratio:.1}x, not linear"
    );
}

#[test]
fn a_str_buffer_rides_along_through_grad() {
    let src = "layer L {\n    param W: tensor[f32; 2] = ones(2);\n    buffer name: str = \"Şensoy\";\n\n    fn forward(self, x: tensor[f32; 2]) -> f32 {\n        sum(self.W .* x)\n    }\n}\n\nfn step(model: L) -> L {\n    let g = grad(model.forward(ones(2)), wrt: model);\n    model - 0.5 * g\n}\n\nfn main() {\n    let m = step(L());\n    print(m.W, m.name);\n}\n";
    assert_eq!(run(src), "[0.5, 0.5] Şensoy\n");
}

#[test]
fn gradual_code_names_both_types_when_text_meets_a_number() {
    // The left side is taken out of its frame slot for the append; the
    // message still names it.
    let src = "fn f(u) -> str {\n    u[0] + \"a\"\n}\n\nfn main() {\n    print(f([1, 2]));\n}\n";
    let e = error(src);
    assert_eq!(
        e.lines().next(),
        Some("runtime error: `+` needs two `str` values, not `{integer}` and `str`")
    );
    let src = "fn f(u) -> bool {\n    \"a\" < u\n}\n\nfn main() {\n    print(f(1.5));\n}\n";
    assert_eq!(
        error(src).lines().next(),
        Some("runtime error: `<` needs two `str` values, not `str` and `{float}`")
    );
}

#[test]
fn text_inside_a_function_that_takes_grad() {
    // `str` ops never reach the tape, whose recording runs in this call.
    let src = "fn g(x: tensor[f32; 2], s: str, t: str) -> f32 {\n    let joined = s + t;\n    let gr = grad(sum(x .* x), wrt: x);\n    print(len(s), joined, s[0], s == t, s[1..], len(joined));\n    sum(gr)\n}\n\nfn main() {\n    print(g([1.0, 2.0], \"ab\", \"cd\"));\n}\n";
    assert_eq!(run(src), "2 abcd 97 false b 4\n6.0\n");
}

#[test]
fn a_str_buffer_rides_through_layer_arithmetic_and_norm() {
    let src = "layer L {\n    param W: tensor[f32; 2] = ones(2);\n    buffer name: str = \"Şensoy\";\n\n    fn forward(self, x: tensor[f32; 2]) -> f32 {\n        sum(self.W .* x)\n    }\n}\n\nfn step(model: L) -> L {\n    let g = grad(model.forward(ones(2)), wrt: model);\n    let n = norm(g);\n    let a = -g;\n    let b = g / 2.0;\n    let c = g + g;\n    print(n, a.name, b.name, c.name, c.W);\n    model - n * b\n}\n\nfn main() {\n    print(step(L()).name);\n}\n";
    assert_eq!(
        run(src),
        "1.4142135 Şensoy Şensoy Şensoy [2.0, 2.0]\nŞensoy\n"
    );
}

#[test]
fn a_thousand_part_append_runs() {
    let src = format!(
        "fn main() {{\n    let t = \"ab\";\n    let mut s = \"\";\n    s = s{};\n    print(len(s));\n}}\n",
        " + t".repeat(1000)
    );
    let (out, stats) = outcome(&src, &Options::default()).expect("runs");
    assert_eq!(out, "2000\n");
    assert_eq!(stats.copies, 0);
}

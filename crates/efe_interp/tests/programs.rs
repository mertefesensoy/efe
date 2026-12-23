//! Whole programs: what they print, determinism, in-place writes, calls.

mod common;

use common::{main, outcome, run};
use efe_interp::Options;

#[test]
fn constants_layers_structs_and_methods() {
    let src = "\
let D: i64 = 2;
let SCALE = 0.5;
let A = B * 2;
let B = 3;

struct Pair { x: tensor[f32; D]; n: i64; }

layer Lin {
    param W: tensor[f32; D, D] = [[1.0, 2.0], [3.0, 4.0]];
    param b: tensor[f32; D] = ones(D);
    buffer seen: tensor[i64; 1] = [0];
    fn forward(self, x: tensor[f32; N, D]) -> tensor[f32; N, D] { x @ self.W + self.b }
}

fn main() {
    let l = Lin();
    let y = l.forward([[1.0, 0.0], [0.0, 1.0]]);
    let p = Pair(x: [SCALE, A * SCALE], n: A + B);
    print(y, p, l.seen);
    let g = l * 2.0 - l;
    print(g.W, g.b, norm(g));
}
";
    assert_eq!(
        run(src),
        // norm(g) = sqrt(1 + 4 + 9 + 16 + 1 + 1) = sqrt(32), correctly
        // rounded to f32 everywhere.
        "[[2.0, 3.0], [4.0, 5.0]] Pair(x: [0.5, 3.0], n: 9) [0]\n[[1.0, 2.0], [3.0, 4.0]] [1.0, 1.0] 5.656854\n"
    );
}

#[test]
fn control_flow_loops_and_early_returns() {
    let src = "\
fn first_over(xs: tensor[i64; _], limit: i64) -> i64 {
    for i in 0..len(xs) {
        if xs[i] > limit {
            return i;
        }
    }
    -1
}

fn collatz(n: i64) -> i64 {
    let mut k = n;
    let mut steps = 0;
    while k != 1 {
        k = if k % 2 == 0 { k / 2 } else { 3 * k + 1 };
        steps = steps + 1;
    }
    steps
}

fn main() {
    let xs: tensor[i64; 4] = [1, 5, 2, 9];
    print(first_over(xs, 4), first_over(xs, 10), collatz(27));
}
";
    assert_eq!(run(src), "1 -1 111\n");
}

#[test]
fn short_circuits_skip_the_right_side() {
    // The index would be out of range if `&&` evaluated its right side.
    let src = "\
fn safe(xs: tensor[i64; 2], i: i64) -> bool {
    i < 2 && xs[i] > 0
}

fn main() {
    let xs: tensor[i64; 2] = [1, -1];
    print(safe(xs, 0), safe(xs, 1), safe(xs, 5));
}
";
    assert_eq!(run(src), "true false false\n");
}

#[test]
fn generic_functions_bind_their_types_at_each_call() {
    let src = "\
fn halve(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float {
    x * 0.5 + E(1)
}

fn main() {
    print(halve([2.0, 4.0]), halve(bf16([[1.0]])), halve(f64(3.0)));
}
";
    assert_eq!(run(src), "[2.0, 3.0] [[1.5]] 2.5\n");
}

#[test]
fn sizes_are_bound_at_each_call_and_checked() {
    let src = "\
fn rows(x: tensor[f32; B, D], y: tensor[f32; D]) -> i64 {
    B * 10 + D
}

fn main() {
    print(rows(zeros(3, 2), zeros(2)), rows(zeros(1, 5), zeros(5)));
}
";
    assert_eq!(run(src), "32 15\n");
}

#[test]
fn weak_literals_take_the_type_they_meet() {
    let src = "\
fn scale(u) {
    print(u * 2);
}

fn main() {
    scale(bf16([1.5]));
    scale(i8([3]));
    scale(2.5_f64);
    scale(7);
}
";
    // The last is weak itself (nothing typed it), so it prints as an i64.
    assert_eq!(run(src), "[3.0]\n[6]\n5.0\n14\n");
}

#[test]
fn the_same_seed_gives_the_same_numbers() {
    let src = "fn main() {\n    print(normal(3, std: 1.0), uniform(2, low: -1.0, high: 1.0));\n}\n";
    let at = |seed| {
        outcome(
            src,
            &Options {
                seed,
                ..Options::default()
            },
        )
        .map(|(o, _)| o)
    };
    let (a, b, c) = (at(0), at(0), at(1));
    assert_eq!(a, b);
    assert_ne!(a, c);
    // Two draws in one run differ, and continue the stream.
    let twice = "fn main() {\n    print(uniform(2));\n    print(uniform(2));\n}\n";
    let out = run(twice);
    let lines: Vec<&str> = out.lines().collect();
    assert_ne!(lines[0], lines[1]);
}

#[test]
fn uniform_is_exact_and_in_range() {
    // Uniform draws are integer arithmetic only, so their text is the same
    // on every platform for a seed.
    let out = run(
        "fn main() {\n    let u = uniform(1000);\n    print(min(u) >= 0.0, max(u) < 1.0, mean(u) > 0.45, mean(u) < 0.55);\n}\n",
    );
    assert_eq!(out, "true true true true\n");
}

#[test]
fn an_assignment_in_a_loop_writes_in_place() {
    // C10: one owner, no copy.
    let src = "\
fn mask(n: i64) -> tensor[f32; _, _] {
    let mut m = zeros(64, 64);
    for i in 0..64 {
        for j in i + 1..64 {
            m[i, j] = -1.0;
        }
    }
    m
}

fn main() {
    print(sum(mask(64)));
}
";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "-2016.0\n");
    assert_eq!(stats.copies, 0);
}

#[test]
fn a_shared_tensor_is_copied_before_a_write() {
    // C10: `a` shares `b`'s storage; writing `a` copies it, and `b` keeps
    // its value.
    let src = "\
fn main() {
    let b = [1, 2, 3];
    let mut a = b;
    a[0] = 9;
    a[1] = 8;
    print(a, b);
}
";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "[9, 8, 3] [1, 2, 3]\n");
    // One copy for the first write; the second writes the copy in place.
    assert_eq!(stats.copies, 1);
}

#[test]
fn structs_and_layers_are_values() {
    let src = "\
struct P { x: tensor[i64; 2]; }

fn main() {
    let p = P(x: [1, 2]);
    let mut q = p;
    q.x[0] = 5;
    print(p, q);
}
";
    assert_eq!(run(src), "P(x: [1, 2]) P(x: [5, 2])\n");
}

#[test]
fn printing_follows_decision_70() {
    assert_eq!(
        main("print(\"loss\", 2.302585_f32, \"a\\tb\", step: 100, ok: true);"),
        "loss 2.302585 a\tb step: 100 ok: true\n"
    );
    // Past 1,000 elements, the first and last 3 of each dimension.
    let out = main("print(zeros(2000));");
    assert_eq!(out, "[0.0, 0.0, 0.0, ..., 0.0, 0.0, 0.0]\n");
    let out = main("print(zeros(8, 200));");
    assert!(
        out.starts_with("[[0.0, 0.0, 0.0, ..., 0.0, 0.0, 0.0],\n [0.0, 0.0, 0.0"),
        "{out}"
    );
    assert!(out.contains(" ...,\n"), "{out}");
}

#[test]
fn gradual_method_calls_fields_and_short_circuits_run() {
    let src = "\
struct P { x: f32; }

layer L {
    param W: tensor[f32; 2] = ones(2);
    fn scale(self, x: f32, k: f32) -> tensor[f32; 2] { self.W * x * k }
}

fn noisy(c: bool) -> bool {
    print(\"evaluated\");
    c
}

fn go(u, p, m, c: bool) {
    print(u.scale(2.0, k: 3.0), u.scale(k: 1.0, x: 0.5), p.x, m.T);
    print(c && noisy(true));
}

fn either(u, c: bool) {
    print(u && noisy(c));
    print(u || noisy(c));
}

fn main() {
    go(L(), P(x: 2.5), [[1.0, 2.0]], false);
    either(false, true);
    either(true, false);
    either([true, false], true);
}
";
    assert_eq!(
        run(src),
        "\
[6.0, 6.0] [0.5, 0.5] 2.5 [[1.0], [2.0]]
false
false
evaluated
true
evaluated
false
true
evaluated
[true, false]
evaluated
[true, true]
"
    );
}

#[test]
fn untyped_and_typed_code_agree() {
    // A weak literal takes the other side's type before the op (C4), so
    // the untyped `f` prints what the typed `g` prints.
    let src = "\
fn f(u) {
    print(u == 0.1, u * 0.1, maximum(u, 0.3), u > 0.1);
}

fn g(u: tensor[bf16; 1]) {
    print(u == 0.1, u * 0.1, maximum(u, 0.3), u > 0.1);
}

fn main() {
    f(bf16([0.1]));
    g(bf16([0.1]));
}
";
    let out = run(src);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], lines[1]);
    assert_eq!(lines[0], "[true] [0.01] [0.3] [false]");
    // A weak integer past i64 is a u64 until it meets a type; weak integers
    // computed together are stored the same way.
    let big = "fn f(u) {\n    print(u + 18_446_744_073_709_551_000);\n}\nfn main() {\n    f(u64(615));\n    f(-1);\n}\n";
    assert_eq!(run(big), "18446744073709551615\n18446744073709550999\n");
    // A comparison gives a plain `bool`, even between weak values; so does
    // an untyped `bool` constant.
    let cmp = "let FLAG = 3 > 2;\nfn f(u) {\n    print(u > 3, u == 5.0, [u > 3, false], FLAG && u < 9);\n}\nfn main() {\n    f(5);\n}\n";
    assert_eq!(run(cmp), "true true [true, false] true\n");
    // A weak float takes a narrower float type when it fits, rounding to
    // nearest (ties to even): 464 is `f8e4m3`'s 448 and 65519 is `f16`'s
    // 65504 (decision 85; past those it is an error, in `errors.rs`). An
    // explicit conversion still rounds past the range (decision 69). Alone,
    // a weak float too large for `f32` is an `f64`.
    let fits = "\
let BIG = 1e39;
fn f(u) {
    print(u * 464.0, u * 0.1);
}
fn g(u) {
    print(u * 65519.0);
}
fn h(u) {
    print(u, u * 1e10, BIG, f16(u));
}
fn main() {
    f(f8e4m3(1.0));
    g(f16(1.0));
    h(1e39);
}
";
    assert_eq!(run(fits), "450.0 0.1\n65500.0\n1e39 1e49 1e39 inf\n");
}

/// Decisions 246 and 257: a literal of a narrow type and `parse_<type>` round
/// the exact decimal once. Most of these lie within a hair of a midpoint,
/// where going through `f64` first lands on the midpoint and ties to even.
#[test]
fn literals_and_parsed_text_round_once_to_the_narrow_types() {
    for (ty, text, want) in [
        ("bf16", "1.003906250000000000000000000001", "1.0078125"),
        ("f16", "1.00048828125000000000000000000001", "1.0009765625"),
        ("f8e4m3", "1.0625000000000000000000000001", "1.125"),
        ("f8e5m2", "1.12500000000000000000000000001", "1.25"),
        // At the midpoint: to even. Just below the next one: down.
        ("bf16", "1.00390625", "1.0"),
        ("bf16", "1.01171874999999999999999999999", "1.0078125"),
        // Subnormals: just past half the smallest, and exactly half.
        ("f8e4m3", "0.00097656250000000000000000001", "0.001953125"),
        ("f8e4m3", "0.0009765625", "0.0"),
        (
            "f16",
            "2.98023223876953125000000000001e-8",
            "0.000000059604644775390625",
        ),
        ("f16", "2.98023223876953125e-8", "0.0"),
        // The largest finite value, from just below its midpoint.
        ("f16", "65519.99999999999999999999999", "65504.0"),
        ("f8e5m2", "61439.99999999999999999999999", "57344.0"),
    ] {
        for sign in ["", "-"] {
            // Compared as `f64`s, which hold every one of these exactly: the
            // annotation, a dtype variable's literal and the text agree.
            let src = format!(
                "fn as_e(x: tensor[E; 1]) -> tensor[E; 1] where E: float {{\n    x * 0.0 + [{sign}{text}]\n}}\n\nfn main() {{\n    let a: {ty} = {sign}{text};\n    let b = parse_{ty}(\"{sign}{text}\");\n    let one: tensor[{ty}; 1] = [1.0];\n    let c = as_e(one)[0];\n    let want: f64 = {sign}{want};\n    print(f64(a) == want, f64(b) == want, f64(c) == want);\n}}\n"
            );
            assert_eq!(run(&src), "true true true\n", "{ty} {sign}{text}");
        }
    }
    // `parse_f32` judged its range through `f64`, and refused this text.
    let text = "340282356779733661637539395458142568447.9";
    let src = format!(
        "fn main() {{\n    let a: f32 = {text};\n    print(a, parse_f32(\"{text}\"));\n}}\n"
    );
    assert_eq!(run(&src), "3.4028235e38 3.4028235e38\n");
    // Zero keeps its sign, from a literal, from text and from underflow.
    for ty in ["f64", "f32", "bf16", "f16", "f8e4m3", "f8e5m2"] {
        let src = format!(
            "fn main() {{\n    let a: {ty} = -0.0;\n    let b: {ty} = -1e-999999999999;\n    print(a, b, parse_{ty}(\"-0.0\"), parse_{ty}(\"-1e-1000000000\"), parse_{ty}(\"0\"));\n}}\n"
        );
        assert_eq!(run(&src), "-0.0 -0.0 -0.0 -0.0 0.0\n", "{ty}");
    }
}

/// A whole number where a float is wanted is a float, written out, in a
/// variable, or a size or a length (decision 267). The text said `{float}`
/// and the program divided integers.
#[test]
fn a_whole_number_where_a_float_is_wanted_is_one() {
    let head = "let G = 9;\nlayer L { param w: tensor[f32; N]; buffer v: f32 = 1 / sqrt(N); }\nfn root(x: tensor[f32; N]) -> f32 { let r = 1 / sqrt(N); r }\n";
    let print = |body: &str| run(&format!("{head}fn main() {{ {body} }}\n"));
    for (body, want) in [
        ("print(sqrt(1 / 4));", "0.5"),
        ("let a = 9; print(sqrt(a), a);", "3.0 9"),
        ("print(sqrt(G));", "3.0"),
        (
            "let a = 9; let b = a + 7; print(sqrt(b), sqrt(a / 4));",
            "4.0 1.5",
        ),
        ("print(mean([1, 2]), sqrt(len(ones(4))));", "1.5 2.0"),
        ("print(2 / 4 + 0.5, 1.0 * 1 / 2);", "1.0 0.5"),
        ("print(root(ones(4)), L(w: ones(4)).v);", "0.5 0.5"),
        (
            "print(if true { 1 } else { 0.5 }, maximum(1, 0.5));",
            "1.0 1.0",
        ),
        // What an annotation gives, and gave before.
        ("let x: f32 = sqrt(1 / 4); print(x);", "0.5"),
        // Integers where nothing wants a float.
        ("print(1 / 4, 7 / 2);", "0 3"),
        ("let a = 7; print(a / 2);", "3"),
    ] {
        assert_eq!(print(body), format!("{want}\n"), "{body}");
    }
}

/// `@` of two untyped tensors is untyped, as every other operator's result
/// is, so it still takes the type it meets.
#[test]
fn matmul_of_weak_tensors_stays_weak() {
    let src = "fn any(x) -> _ { x }
fn go(u, v) {
    let p = u @ v;
    print(p * 1.5, p + any(1_u8), p @ any([[2.5]]));
}
fn main() { go([[1, 2]], [[3], [4]]); }
";
    assert_eq!(run(src), "[[16.5]] [[12]] [[27.5]]\n");
}

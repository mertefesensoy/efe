//! The tape (decisions 56 and 66): what `grad` gives for layers, member
//! paths and unused inputs; nested `grad`; the size cap; in-place writes
//! after a recorded op (C10); the checks left to runtime for untyped code.
//! The gradients' values are checked against finite differences in
//! `src/gradcheck.rs`; these check the tape's behavior.

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

const LIN: &str = "\
layer Lin {
    param W: tensor[f32; 2, 2] = [[1.0, 2.0], [3.0, 4.0]];
    param b: tensor[f32; 2] = [0.5, -0.5];
    buffer seen: tensor[f32; 1] = [7.0];
    fn forward(self, x: tensor[f32; N, 2]) -> tensor[f32; N, 2] { x @ self.W + self.b }
}

layer Two {
    param first: Lin;
    param scale: tensor[f32; 2] = [1.0, 2.0];
    fn forward(self, x: tensor[f32; N, 2]) -> tensor[f32; N, 2] { self.first.forward(x) .* self.scale }
}
";

#[test]
fn a_layer_s_gradient_has_its_type_with_zero_buffers() {
    // loss = sum(y .* y) for y = x W + b: dW = xᵀ (2y), db = Σ rows of 2y.
    let src = format!(
        "{LIN}
fn step(m: Lin, x: tensor[f32; 3, 2]) -> Lin {{
    let y = m.forward(x);
    grad(sum(y .* y), wrt: m)
}}

fn main() {{
    let x: tensor[f32; 3, 2] = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    print(step(Lin(), x));
}}
"
    );
    assert_eq!(
        run(&src),
        "Lin(W: [[12.0, 14.0], [16.0, 18.0]], b: [19.0, 21.0], seen: [0.0])\n"
    );
}

#[test]
fn member_paths_nested_layers_and_unused_inputs() {
    let src = format!(
        "{LIN}
fn of_w(m: Two, x: tensor[f32; 3, 2]) -> tensor[f32; 2, 2] {{
    grad(sum(m.forward(x)), wrt: m.first.W)
}}

fn of_all(m: Two, x: tensor[f32; 3, 2]) -> Two {{
    grad(sum(m.forward(x)), wrt: m)
}}

fn unused(m: Lin, x: tensor[f32; 3, 2]) -> tensor[f32; 3, 2] {{
    grad(sum(m.W), wrt: x)
}}

fn main() {{
    let x: tensor[f32; 3, 2] = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let m = Two(first: Lin());
    print(of_w(m, x));
    print(of_all(m, x));
    print(unused(Lin(), x));
}}
"
    );
    // d sum((x W + b) .* s) / dW[i, j] = (Σ rows of x)[i] · s[j] = 2 · s[j];
    // db = 3 s; ds = Σ rows of (x W + b) = [4.5 + 1, 6 - 1.5 + ...].
    assert_eq!(
        run(&src),
        "\
[[2.0, 4.0], [2.0, 4.0]]
Two(first: Lin(W: [[2.0, 4.0], [2.0, 4.0]], b: [3.0, 6.0], seen: [0.0]), scale: [9.5, 10.5])
[[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]
"
    );
}

#[test]
fn two_grads_in_one_call_and_a_fresh_tape_per_call() {
    let src = "\
fn both(x: tensor[f64; 2], y: tensor[f64; 2]) -> tensor[f64; 2] {
    let l = sum(x .* x .* y);
    grad(l, wrt: x) + grad(l, wrt: y)
}

fn main() {
    let mut x: tensor[f64; 2] = [1.0, 2.0];
    for i in 0..3 {
        x = both(x, [3.0, 0.5]);
        print(x);
    }
}
";
    // grad x = 2 x y, grad y = x²: [6 + 1, 2 + 4] = [7, 6]; then [42 + 49, 6 + 36]…
    assert_eq!(run(src), "[7.0, 6.0]\n[91.0, 42.0]\n[8827.0, 1806.0]\n");
}

#[test]
fn nested_grad_is_an_error_where_it_runs() {
    let src = "\
fn inner(x: tensor[f32; 2], deep: bool) -> tensor[f32; 2] {
    if deep {
        grad(sum(x .* x), wrt: x)
    } else {
        x
    }
}

fn outer(x: tensor[f32; 2], deep: bool) -> tensor[f32; 2] {
    grad(sum(inner(x, deep) .* x), wrt: x)
}

fn main() {
    print(outer([1.0, 2.0], false));
    print(outer([1.0, 2.0], true));
}
";
    // A tape function called while a tape records adds to it; only its
    // `grad` running is the error.
    let e = error(src);
    assert_eq!(
        e,
        "\
runtime error: nested `grad` isn't supported: `inner` takes a gradient while the tape of `outer` is recording
 --> t.efe:3:9
  |
3 |         grad(sum(x .* x), wrt: x)
  |         ^^^^^^^^^^^^^^^^^^^^^^^^^
  = help: take the gradients one after the other, each in a call of its own
  = note: called from t.efe:10:14
  = note: called from t.efe:15:11
"
    );
    let first = src.replace("    print(outer([1.0, 2.0], true));\n", "");
    assert_eq!(run(&first), "[2.0, 4.0]\n");
}

#[test]
fn the_tape_s_size_is_capped() {
    let src = "\
fn big(x: tensor[f32; 1000]) -> tensor[f32; 1000] {
    let mut y = x;
    for i in 0..10 {
        y = y .* x;
    }
    grad(sum(y), wrt: x)
}

fn main() {
    print(sum(big(ones(1000) * 1.0)));
}
";
    let small = Options {
        tape_budget: 16 * 1024,
        ..Options::default()
    };
    let e = outcome(src, &small).expect_err("16 KiB is too small for this tape");
    assert!(
        e.starts_with(
            "runtime error: the tape of `grad` in `big` holds more than 16 KiB: its nodes and the tensors they save\n"
        ),
        "{e}"
    );
    assert!(
        e.contains("  = help: a tape lasts for one call of `big`: take each step's gradient in a call of its own, as `train_step` does, so each tape is dropped when the call returns\n"),
        "{e}"
    );
    // The default budget holds it: y = x¹¹, so the gradient is 11 x¹⁰.
    assert_eq!(run(src), "11000.0\n");
}

#[test]
fn an_index_assignment_after_a_recorded_op_copies() {
    // C10 with the tape: `y` was saved by `y .* y`, so writing into it must
    // copy, and the gradient uses the value before the write.
    let src = "\
fn g(x: tensor[f64; 3]) -> tensor[f64; 3] {
    let mut y = x * 2.0;
    let l = sum(y .* y);
    y[0] = 100.0;
    print(y);
    grad(l, wrt: x)
}

fn main() {
    print(g([1.0, 2.0, 3.0]));
}
";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    // d sum((2x)²) / dx = 8x.
    assert_eq!(out, "[100.0, 4.0, 6.0]\n[8.0, 16.0, 24.0]\n");
    assert_eq!(stats.copies, 1);
}

#[test]
fn untyped_wrt_is_checked_when_it_runs() {
    // The checker can't see through an untyped parameter: a buffer, an
    // integer tensor and a struct are rejected at runtime.
    let src = format!(
        "{LIN}
struct S {{ v: f32; }}

fn of(u, l: f32) {{
    print(grad(l, wrt: u.seen));
}}

fn ints(u, l: f32) {{
    print(grad(l, wrt: u));
}}

fn main() {{
    of(Lin(), 1.0);
}}
"
    );
    let e = error(&src);
    assert!(
        e.starts_with("runtime error: `grad` isn't taken with respect to a buffer\n"),
        "{e}"
    );
    assert!(
        e.contains("  = help: buffers aren't trained; make it a param\n"),
        "{e}"
    );
    let e = error(&src.replace("of(Lin(), 1.0);", "ints(i64([1, 2]), 1.0);"));
    assert!(
        e.starts_with("runtime error: `grad` is taken with respect to a float tensor or a layer, not `tensor[i64; 2]`\n"),
        "{e}"
    );
    let e = error(&src.replace("of(Lin(), 1.0);", "ints(S(v: 1.0), 1.0);"));
    assert!(
        e.starts_with(
            "runtime error: `grad` is taken with respect to a float tensor or a layer, not `S`\n"
        ),
        "{e}"
    );
}

#[test]
fn gradients_take_their_tensor_s_type() {
    let src = "\
fn g(x: tensor[bf16; 3], y: tensor[f64; 3]) -> f64 {
    let gx = grad(sum(f32(x) .* f32(x)) * 0.1, wrt: x);
    print(gx);
    sum(f64(gx)) + sum(grad(sum(y .* y), wrt: y))
}

fn main() {
    print(g(bf16([1.0, 2.0, 3.0]), [0.5, 0.25, 0.125]));
}
";
    // 0.2 x, rounded once to bf16 (0.2001953125, 0.400390625, 0.6015625,
    // printed in shortest form), plus Σ 2y = 1.75.
    assert_eq!(run(src), "[0.2, 0.4, 0.6]\n2.9521484375\n");
}

#[test]
fn ops_that_save_nothing_still_count_against_the_cap() {
    // `y + x` saves no tensor, but each node costs its bookkeeping: a long
    // chain of them is capped too.
    let src = "\
fn chain(x: tensor[f32; 2]) -> tensor[f32; 2] {
    let mut y = x;
    for i in 0..100000 {
        y = y + x;
    }
    grad(sum(y), wrt: x)
}

fn main() {
    print(chain([1.0, 2.0]));
}
";
    let small = Options {
        tape_budget: 16 * 1024,
        ..Options::default()
    };
    let e = outcome(src, &small).expect_err("100,000 nodes don't fit 16 KiB");
    assert!(
        e.starts_with("runtime error: the tape of `grad` in `chain` holds more than 16 KiB"),
        "{e}"
    );
}

#[test]
fn untyped_and_typed_parameters_give_the_same_gradient() {
    // A literal given to an untyped parameter is a weak leaf; it keeps its
    // place on the tape where it takes a type (a typed call, an annotation).
    let src = "\
fn sq(x: tensor[f32; 2]) -> f32 {
    sum(x .* x)
}

fn untyped(w) {
    print(grad(sq(w), wrt: w));
}

fn annotated(w) {
    let y: tensor[f32; 2] = w .* w;
    print(grad(sum(y), wrt: w));
}

fn typed(w: tensor[f32; 2]) {
    print(grad(sq(w), wrt: w));
}

fn main() {
    untyped([1.0, 2.0]);
    annotated([1.0, 2.0]);
    typed([1.0, 2.0]);
}
";
    assert_eq!(run(src), "[2.0, 4.0]\n[2.0, 4.0]\n[2.0, 4.0]\n");
}

#[test]
fn ties_and_kinks_follow_c18() {
    let src = "\
fn of_max(x: tensor[f64; 4]) -> tensor[f64; 4] {
    grad(max(x), wrt: x)
}

fn of_maximum(a: tensor[f64; 3], b: tensor[f64; 3]) -> tensor[f64; 3] {
    grad(sum(maximum(a, b)), wrt: a)
}

fn of_kinks(x: tensor[f64; 3]) -> tensor[f64; 3] {
    grad(sum(relu(x)) + sum(abs(x)), wrt: x)
}

fn of_round(x: tensor[f64; 3]) -> tensor[f64; 3] {
    grad(sum(round(x) .* x), wrt: x)
}

fn main() {
    print(of_max([1.0, 3.0, 3.0, 2.0]));
    print(of_maximum([1.0, 2.0, 3.0], [1.0, 5.0, 0.0]));
    print(of_kinks([-1.0, 0.0, 2.0]));
    print(of_round([0.4, 1.6, 2.5]));
}
";
    // max: the first of ties; maximum: ½ each on a tie; relu and abs: 0 at
    // 0; round: no gradient through it, only through the other factor.
    assert_eq!(
        run(src),
        "[0.0, 1.0, 0.0, 0.0]\n[0.5, 0.0, 1.0]\n[-1.0, 0.0, 2.0]\n[0.0, 2.0, 2.0]\n"
    );
}

#[test]
fn self_and_struct_paths_at_runtime() {
    let src = format!(
        "{LIN}
struct Data {{ model: Lin; x: tensor[f32; 3, 2]; }}

layer Wrap {{
    param inner: Lin;
    fn of_w(self, x: tensor[f32; 3, 2]) -> tensor[f32; 2, 2] {{
        grad(sum(self.inner.forward(x)), wrt: self.inner.W)
    }}
    fn of_self(self, x: tensor[f32; 3, 2]) -> Wrap {{
        grad(sum(self.inner.forward(x)), wrt: self)
    }}
}}

fn of_data(d: Data) -> Lin {{
    grad(sum(d.model.forward(d.x)), wrt: d.model)
}}

fn main() {{
    let x: tensor[f32; 3, 2] = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    let w = Wrap(inner: Lin());
    print(w.of_w(x));
    print(w.of_self(x));
    print(of_data(Data(model: Lin(), x: x)));
}}
"
    );
    // d sum(x W + b) / dW = column sums of x, for each output; db = 3.
    assert_eq!(
        run(&src),
        "\
[[2.0, 2.0], [2.0, 2.0]]
Wrap(inner: Lin(W: [[2.0, 2.0], [2.0, 2.0]], b: [3.0, 3.0], seen: [0.0]))
Lin(W: [[2.0, 2.0], [2.0, 2.0]], b: [3.0, 3.0], seen: [0.0])
"
    );
}

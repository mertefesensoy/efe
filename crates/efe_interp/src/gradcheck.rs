//! Gradient checks (decision 66, C22): every differentiable op's gradient
//! against central finite differences, in `f64`.
//!
//! Each case is a program. `f(inputs)` is `sum(sin(out))` for the op's
//! result `out` (the `sin` makes the gradient flowing into the op uneven, so
//! a rule that ignores it fails). The program prints `grad(f(…), wrt: x)`
//! for each input `x`, then `f` at `x ± h` for every element of every input.
//! The check is `‖analytic − numeric‖₂ / max(‖analytic‖₂, ‖numeric‖₂) <
//! 1e-6`, with `h = 1e-6` (record section 4). Running through programs
//! tests the recording as well as the backward rules.
//!
//! `cross_entropy` returns an `f32`, too coarse for differences, so its
//! kernel is checked directly in `f64`, and the program's gradient must
//! equal the kernel's.
//!
//! [`every_differentiable_op_is_checked`] fails when an op the recording
//! table calls differentiable has no case here.

use efe_ir::{BinOp, Builtin};

use crate::tape::{Class, builtin_class};
use crate::{Options, run};

/// What a case covers, for the completeness test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Covers {
    Builtin(Builtin),
    Binary(BinOp),
    Neg,
    Convert,
    Stack,
    Index,
    IndexSet,
    /// `x.T`.
    FieldT,
    /// A program, not one op: loops, `if`s, a value used twice.
    Program,
}

/// How an input's values are drawn.
#[derive(Debug, Clone, Copy)]
enum Draw {
    /// ±[0.3, 1.7]: away from 0, where `relu` and `abs` bend.
    Signed,
    /// [0.3, 1.7]: for `log`, `sqrt`, a divisor, a base.
    Positive,
}

struct Input {
    name: &'static str,
    shape: &'static [usize],
    draw: Draw,
    /// Whether its gradient is checked (an index tensor isn't an input).
    check: bool,
}

const fn x(name: &'static str, shape: &'static [usize]) -> Input {
    Input {
        name,
        shape,
        draw: Draw::Signed,
        check: true,
    }
}

const fn pos(name: &'static str, shape: &'static [usize]) -> Input {
    Input {
        name,
        shape,
        draw: Draw::Positive,
        check: true,
    }
}

struct Case {
    covers: Covers,
    inputs: &'static [Input],
    /// Statements before the result (may be empty).
    body: &'static str,
    /// The op's result.
    out: &'static str,
}

const A23: &[usize] = &[2, 3];

const CASES: &[Case] = &[
    // ----- Arithmetic, with broadcasting -----
    Case {
        covers: Covers::Binary(BinOp::Add),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "a + b",
    },
    Case {
        covers: Covers::Binary(BinOp::Sub),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "b - a",
    },
    Case {
        covers: Covers::Binary(BinOp::Mul),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "a .* b",
    },
    Case {
        covers: Covers::Binary(BinOp::Div),
        inputs: &[x("a", A23), pos("b", &[3])],
        body: "",
        out: "a / b",
    },
    Case {
        covers: Covers::Binary(BinOp::Pow),
        inputs: &[pos("a", A23), x("b", &[3])],
        body: "",
        out: "a ** b",
    },
    Case {
        covers: Covers::Binary(BinOp::Pow),
        inputs: &[x("a", A23)],
        body: "",
        out: "a ** 3.0",
    },
    Case {
        covers: Covers::Binary(BinOp::Rem),
        inputs: &[pos("a", A23), pos("b", &[3])],
        body: "",
        out: "(a * 4.0) % b",
    },
    Case {
        covers: Covers::Neg,
        inputs: &[x("a", A23)],
        body: "",
        out: "-a",
    },
    // ----- `@`: every rank and batch case -----
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", A23), x("b", &[3, 4])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", &[3]), x("b", &[3, 4])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", &[3]), x("b", &[3])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", &[2, 2, 3]), x("b", &[3, 4])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", A23), x("b", &[2, 3, 4])],
        body: "",
        out: "a @ b",
    },
    Case {
        covers: Covers::Binary(BinOp::MatMul),
        inputs: &[x("a", &[2, 2, 3]), x("b", &[2, 3, 4])],
        body: "",
        out: "a @ b",
    },
    // ----- Elementwise built-ins -----
    Case {
        covers: Covers::Builtin(Builtin::Abs),
        inputs: &[x("a", A23)],
        body: "",
        out: "abs(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Exp),
        inputs: &[x("a", A23)],
        body: "",
        out: "exp(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Log),
        inputs: &[pos("a", A23)],
        body: "",
        out: "log(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Sqrt),
        inputs: &[pos("a", A23)],
        body: "",
        out: "sqrt(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Sin),
        inputs: &[x("a", A23)],
        body: "",
        out: "sin(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Cos),
        inputs: &[x("a", A23)],
        body: "",
        out: "cos(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Tanh),
        inputs: &[x("a", A23)],
        body: "",
        out: "tanh(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Relu),
        inputs: &[x("a", A23)],
        body: "",
        out: "relu(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Gelu),
        inputs: &[x("a", A23)],
        body: "",
        out: "gelu(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Sigmoid),
        inputs: &[x("a", A23)],
        body: "",
        out: "sigmoid(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Softmax),
        inputs: &[x("a", A23)],
        body: "",
        out: "softmax(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Softmax),
        inputs: &[x("a", A23)],
        body: "",
        out: "softmax(a, axis: 0)",
    },
    // ----- Reductions, whole and along an axis -----
    Case {
        covers: Covers::Builtin(Builtin::Sum),
        inputs: &[x("a", A23)],
        body: "",
        out: "sum(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Sum),
        inputs: &[x("a", A23)],
        body: "",
        out: "sum(a, axis: 1)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Mean),
        inputs: &[x("a", A23)],
        body: "",
        out: "mean(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Mean),
        inputs: &[x("a", A23)],
        body: "",
        out: "mean(a, axis: 0)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Max),
        inputs: &[x("a", A23)],
        body: "",
        out: "max(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Max),
        inputs: &[x("a", A23)],
        body: "",
        out: "max(a, axis: 1)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Min),
        inputs: &[x("a", A23)],
        body: "",
        out: "min(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Min),
        inputs: &[x("a", A23)],
        body: "",
        out: "min(a, axis: 0)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Norm),
        inputs: &[x("a", A23)],
        body: "",
        out: "norm(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Norm),
        inputs: &[x("a", A23)],
        body: "",
        out: "norm(a, axis: 1)",
    },
    // ----- Shapes -----
    Case {
        covers: Covers::Builtin(Builtin::Reshape),
        inputs: &[x("a", A23)],
        body: "",
        out: "reshape(a, 3, 2) @ a",
    },
    Case {
        covers: Covers::Builtin(Builtin::Transpose),
        inputs: &[x("a", &[2, 3, 4])],
        body: "",
        out: "transpose(a) .* transpose(a)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Transpose),
        inputs: &[x("a", &[2, 3, 4])],
        body: "",
        out: "transpose(a, 0, 2)",
    },
    Case {
        covers: Covers::FieldT,
        inputs: &[x("a", A23)],
        body: "",
        out: "a.T @ a",
    },
    Case {
        covers: Covers::Builtin(Builtin::Expand),
        inputs: &[x("a", &[3])],
        body: "",
        out: "expand(a, 2, 3)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Expand),
        inputs: &[x("a", &[2, 1])],
        body: "",
        out: "expand(a, 4, 2, 3)",
    },
    Case {
        covers: Covers::Convert,
        inputs: &[x("a", A23)],
        body: "",
        out: "f64(a) .* a",
    },
    // ----- Indexing -----
    Case {
        covers: Covers::Index,
        inputs: &[x("a", &[3, 4])],
        body: "",
        out: "a[1]",
    },
    Case {
        covers: Covers::Index,
        inputs: &[x("a", &[3, 4])],
        body: "",
        out: "a[0..2, 1]",
    },
    Case {
        covers: Covers::Index,
        inputs: &[x("a", &[3, 4])],
        body: "",
        out: "a[.., 1..3] .* a[.., 2..4]",
    },
    Case {
        covers: Covers::IndexSet,
        inputs: &[x("a", &[3, 4]), x("b", &[4])],
        body: "let mut c = a;\n    c[1] = b;",
        out: "c .* a",
    },
    Case {
        covers: Covers::IndexSet,
        inputs: &[x("a", &[3, 4]), x("b", &[4])],
        body: "let mut c = a;\n    c[0..2] = expand(b, 2, 4);",
        out: "c",
    },
    Case {
        covers: Covers::Stack,
        inputs: &[x("a", &[3]), x("b", &[3])],
        body: "",
        out: "[a, b, a]",
    },
    // ----- Model built-ins -----
    Case {
        covers: Covers::Builtin(Builtin::Embed),
        inputs: &[x("t", &[5, 3])],
        body: "",
        out: "embed(t, [0, 2, 2, 4])",
    },
    Case {
        covers: Covers::Builtin(Builtin::Unembed),
        inputs: &[x("h", A23), x("t", &[4, 3])],
        body: "",
        out: "unembed(h, t)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Maximum),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "maximum(a, b)",
    },
    Case {
        covers: Covers::Builtin(Builtin::Minimum),
        inputs: &[x("a", A23), x("b", &[3])],
        body: "",
        out: "minimum(b, a)",
    },
    // The program-level check of `cross_entropy` is in its own test.
    // ----- Programs: a value used twice, loops and `if`s -----
    Case {
        covers: Covers::Program,
        inputs: &[x("a", A23)],
        body: "",
        out: "a .* a .* a",
    },
    Case {
        covers: Covers::Program,
        inputs: &[x("a", &[3]), x("b", &[3])],
        body: "let mut acc = a;\n    for i in 0..4 {\n        if i % 2 == 0 {\n            acc = acc .* b;\n        } else {\n            acc = tanh(acc + a);\n        }\n    }",
        out: "acc",
    },
    Case {
        covers: Covers::Program,
        inputs: &[x("a", &[3])],
        body: "let mut acc = a;\n    let mut k = 0;\n    while k < 3 {\n        acc = sin(acc) .* a;\n        k = k + 1;\n    }",
        out: "acc",
    },
    // The tiny transformer's forward pass in small (Stage 4): tied
    // embeddings, positions broadcast over the batch, a mask sliced to the
    // context and broadcast too, `transpose` over a batch dimension,
    // `softmax`, a residual, then `unembed` with the same table.
    Case {
        covers: Covers::Program,
        inputs: &[
            x("t", &[5, 3]),
            x("pos", &[4, 3]),
            x("wq", &[3, 3]),
            x("wk", &[3, 3]),
            x("wv", &[3, 3]),
        ],
        body: "let mut mask = f64(zeros(6, 6));\n    for i in 0..6 {\n        for j in i + 1..6 {\n            mask[i, j] = -1e9;\n        }\n    }\n    let tokens = [[0, 2, 1, 4], [3, 3, 0, 1]];\n    let h = embed(t, tokens) + pos;\n    let n = len(h, axis: 1);\n    let s = (h @ wq) @ transpose(h @ wk, -2, -1) / 3.0 ** 0.5 + mask[..n, ..n];\n    let y = h + softmax(s) @ (h @ wv);",
        out: "unembed(y, t)",
    },
];

/// A deterministic draw in [0, 1) (a 64-bit LCG).
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn dims(shape: &[usize]) -> String {
    shape
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A nested array literal of `values` in `shape`.
fn literal(values: &[f64], shape: &[usize]) -> String {
    if shape.len() == 1 {
        let items: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
        return format!("[{}]", items.join(", "));
    }
    let step = values.len() / shape[0];
    let rows: Vec<String> = values
        .chunks(step)
        .map(|c| literal(c, &shape[1..]))
        .collect();
    format!("[{}]", rows.join(", "))
}

/// The program of `case` at `values` (one list per input).
fn program(case: &Case, values: &[Vec<f64>]) -> String {
    let params: Vec<String> = case
        .inputs
        .iter()
        .map(|i| format!("{}: tensor[f64; {}]", i.name, dims(i.shape)))
        .collect();
    let params = params.join(", ");
    let names: Vec<&str> = case.inputs.iter().map(|i| i.name).collect();
    let args = names.join(", ");
    let mut src = format!(
        "fn f({params}) -> f64 {{\n    {}\n    sum(sin({}))\n}}\n\n",
        case.body, case.out
    );
    for (j, i) in case.inputs.iter().enumerate() {
        src.push_str(&format!(
            "fn g{j}({params}) -> tensor[f64; {}] {{\n    grad(f({args}), wrt: {})\n}}\n\n",
            dims(i.shape),
            i.name
        ));
    }
    src.push_str("fn main() {\n");
    for (i, v) in case.inputs.iter().zip(values) {
        src.push_str(&format!(
            "    let {}: tensor[f64; {}] = {};\n",
            i.name,
            dims(i.shape),
            literal(v, i.shape)
        ));
    }
    for (j, i) in case.inputs.iter().enumerate() {
        let n: usize = i.shape.iter().product();
        if i.check {
            src.push_str(&format!("    print(reshape(g{j}({args}), {n}));\n"));
        }
    }
    for i in case.inputs.iter().filter(|i| i.check) {
        let n: usize = i.shape.iter().product();
        let moved = |sign: &str| {
            let call: Vec<String> = names
                .iter()
                .map(|m| {
                    if *m == i.name {
                        format!("reshape(p, {})", dims(i.shape))
                    } else {
                        (*m).to_owned()
                    }
                })
                .collect();
            format!(
                "        let mut p = reshape({}, {n});\n        p[k] = p[k] {sign} 0.000001;\n        let v{} = f({});\n",
                i.name,
                if sign == "+" { "p" } else { "m" },
                call.join(", ")
            )
        };
        src.push_str(&format!(
            "    for k in 0..{n} {{\n{}{}        print(vp, vm);\n    }}\n",
            moved("+"),
            moved("-")
        ));
    }
    src.push_str("}\n");
    src
}

/// Runs `src`, which must check clean, and returns every number it printed.
fn numbers(src: &str) -> Vec<f64> {
    let module = efe_ir::lower_source(src)
        .unwrap_or_else(|| panic!("the gradient check's program must check clean:\n{src}"));
    let mut out = Vec::new();
    if let Err(e) = run(&module, &mut out, &Options::default()) {
        panic!("the gradient check's program failed: {e:?}\n{src}");
    }
    String::from_utf8(out)
        .expect("UTF-8")
        .split(|c: char| c == '[' || c == ']' || c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<f64>()
                .unwrap_or_else(|_| panic!("not a number: {s}"))
        })
        .collect()
}

/// `‖a − n‖ / max(‖a‖, ‖n‖)`, or the absolute difference when both are 0.
fn relative_error(a: &[f64], n: &[f64]) -> f64 {
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let diff: Vec<f64> = a.iter().zip(n).map(|(x, y)| x - y).collect();
    let scale = norm(a).max(norm(n));
    if scale == 0.0 {
        norm(&diff)
    } else {
        norm(&diff) / scale
    }
}

const H: f64 = 1e-6;
const TOLERANCE: f64 = 1e-6;

fn check(case: &Case, seed: u64) {
    let mut draws = Draws(seed);
    let values: Vec<Vec<f64>> = case
        .inputs
        .iter()
        .map(|i| {
            let n: usize = i.shape.iter().product();
            (0..n)
                .map(|_| {
                    let m = 0.3 + 1.4 * draws.next();
                    match i.draw {
                        Draw::Positive => m,
                        Draw::Signed if draws.next() < 0.5 => -m,
                        Draw::Signed => m,
                    }
                })
                .collect()
        })
        .collect();
    let src = program(case, &values);
    let got = numbers(&src);
    let checked: Vec<usize> = case
        .inputs
        .iter()
        .filter(|i| i.check)
        .map(|i| i.shape.iter().product())
        .collect();
    let total: usize = checked.iter().sum();
    assert_eq!(
        got.len(),
        3 * total,
        "unexpected output for `{}`:\n{src}",
        case.out
    );
    let (analytic, rest) = got.split_at(total);
    let numeric: Vec<f64> = rest.chunks(2).map(|c| (c[0] - c[1]) / (2.0 * H)).collect();
    let mut at = 0;
    for (i, n) in case.inputs.iter().filter(|i| i.check).zip(&checked) {
        let (a, m) = (&analytic[at..at + n], &numeric[at..at + n]);
        let e = relative_error(a, m);
        assert!(
            e < TOLERANCE,
            "`{}` with respect to `{}`: relative error {e:e}\nanalytic {a:?}\nnumeric  {m:?}",
            case.out,
            i.name
        );
        at += n;
    }
}

#[test]
fn every_op_matches_finite_differences() {
    for (k, case) in CASES.iter().enumerate() {
        check(case, 0x5EED + k as u64);
    }
}

#[test]
fn every_differentiable_op_is_checked() {
    let covered = |c: Covers| CASES.iter().any(|k| k.covers == c);
    for b in Builtin::ALL {
        let class = builtin_class(b);
        if class == Class::Differentiable && b != Builtin::CrossEntropy {
            assert!(
                covered(Covers::Builtin(b)),
                "`{}` has no gradient check",
                b.name()
            );
        }
    }
    for op in [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Rem,
        BinOp::Pow,
        BinOp::MatMul,
    ] {
        assert!(
            covered(Covers::Binary(op)),
            "`{}` has no gradient check",
            op.symbol()
        );
    }
    for c in [
        Covers::Neg,
        Covers::Convert,
        Covers::Stack,
        Covers::Index,
        Covers::IndexSet,
        Covers::FieldT,
    ] {
        assert!(covered(c), "{c:?} has no gradient check");
    }
}

/// `cross_entropy`: its `f64` kernel against finite differences, then the
/// program's gradient against the kernel's.
#[test]
fn cross_entropy_matches_finite_differences_and_its_kernel() {
    let (positions, classes) = (3, 4);
    let mut draws = Draws(0xCE);
    let logits: Vec<f64> = (0..positions * classes)
        .map(|_| 3.0 * draws.next() - 1.5)
        .collect();
    let targets = [1usize, 0, 3];
    let analytic = crate::builtins::cross_entropy_grad(&logits, &targets, classes, 1.0);
    let numeric: Vec<f64> = (0..logits.len())
        .map(|i| {
            let mut p = logits.clone();
            p[i] += H;
            let mut m = logits.clone();
            m[i] -= H;
            (crate::builtins::cross_entropy_f64(&p, &targets, classes)
                - crate::builtins::cross_entropy_f64(&m, &targets, classes))
                / (2.0 * H)
        })
        .collect();
    let e = relative_error(&analytic, &numeric);
    assert!(e < TOLERANCE, "cross_entropy: relative error {e:e}");
    // Through a program: the gradient doesn't pass through the loss's f32
    // rounding, so it equals the kernel's.
    let src = format!(
        "fn g(x: tensor[f64; 3, 4]) -> tensor[f64; 3, 4] {{\n    grad(cross_entropy(x, [1, 0, 3]), wrt: x)\n}}\n\nfn main() {{\n    let x: tensor[f64; 3, 4] = {};\n    print(reshape(g(x), 12));\n}}\n",
        literal(&logits, &[3, 4])
    );
    let got = numbers(&src);
    assert!(
        relative_error(&got, &analytic) < 1e-15,
        "{got:?}\n{analytic:?}"
    );
}

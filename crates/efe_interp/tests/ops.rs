//! Every op and built-in against hand-computed values. Inputs are chosen so
//! the exact results are known (`exp(0)`, `sqrt(4)`), so the expected text
//! doesn't depend on how the math functions compute. `own_math.rs` tests those.

mod common;

use common::{main, main_error};

// ----- Arithmetic and broadcasting -----

#[test]
fn elementwise_arithmetic_broadcasts_over_trailing_dimensions() {
    assert_eq!(
        main(
            "let a = [[1.0, 2.0], [3.0, 4.0]];\nlet b = [10.0, 20.0];\nprint(a + b, a - b, a .* b, a / b);"
        ),
        "[[11.0, 22.0], [13.0, 24.0]] [[-9.0, -18.0], [-7.0, -16.0]] [[10.0, 40.0], [30.0, 80.0]] [[0.1, 0.1], [0.3, 0.2]]\n"
    );
    // A scalar combines with anything.
    assert_eq!(
        main("print([1.0, 2.0] * 3.0, 2.0 ** [1.0, 3.0], -[1.0, -2.0]);"),
        "[3.0, 6.0] [2.0, 8.0] [-1.0, 2.0]\n"
    );
    assert_eq!(main("print(7.5 % 2.0, -7.5 % 2.0);"), "1.5 -1.5\n");
}

#[test]
fn integers_truncate_and_are_exact() {
    assert_eq!(
        main("print(7 / 2, -7 / 2, 7 % 3, -7 % 3, 2 ** 10, 3 ** 0, [1, 2, 3] * 2);"),
        "3 -3 1 -1 1024 1 [2, 4, 6]\n"
    );
    // i64's extremes are exact; u64 above i64 too.
    assert_eq!(
        main(
            "let a: i64 = 9_223_372_036_854_775_807;\nlet b: u64 = 18_446_744_073_709_551_615;\nprint(a, b, a - 1);"
        ),
        "9223372036854775807 18446744073709551615 9223372036854775806\n"
    );
}

#[test]
fn comparisons_and_logic() {
    assert_eq!(
        main("let a = [1.0, 2.0, 3.0];\nprint(a < 2.0, a == 2.0, a != 2.0, a >= [2.0, 2.0, 2.0]);"),
        "[true, false, false] [false, true, false] [true, false, true] [false, true, true]\n"
    );
    assert_eq!(
        main(
            "let m = [true, false];\nprint(m && [true, true], m || [false, false], !m, true && false, false || true);"
        ),
        "[true, false] [true, false] [false, true] false true\n"
    );
}

#[test]
fn matmul_follows_numpy() {
    let src = "let a = [[1.0, 2.0], [3.0, 4.0]];\nlet b = [[5.0, 6.0], [7.0, 8.0]];\nlet v = [1.0, 1.0];\nprint(a @ b, a @ v, v @ a, v @ v);";
    assert_eq!(
        main(src),
        "[[19.0, 22.0], [43.0, 50.0]] [3.0, 7.0] [4.0, 6.0] 2.0\n"
    );
    // Batch dimensions: [2, 1, 2] @ [2, 1] is [2, 1, 1]; the right side repeats.
    let src = "let a = [[[1.0, 2.0]], [[3.0, 4.0]]];\nlet b = [[1.0], [1.0]];\nprint(a @ b);";
    assert_eq!(main(src), "[[[3.0]], [[7.0]]]\n");
    assert_eq!(
        main(
            "let a = f32([[[1.0, 2.0]], [[3.0, 4.0]]]);\nlet b = f32([[[1.0], [2.0]], [[3.0], [4.0]]]);\nprint(a @ b);"
        ),
        "[[[5.0]], [[25.0]]]\n"
    );
    assert_eq!(
        main("print(f32(zeros(2, 0)) @ f32(zeros(0, 1)));"),
        "[[0.0], [0.0]]\n"
    );
    // Integers multiply exactly.
    assert_eq!(main("print([[1, 2]] @ [[3], [4]]);"), "[[11]]\n");
}

// ----- Element types -----

#[test]
fn narrow_floats_compute_in_f32_and_round_once() {
    // 0.1 in bf16 is 0.10009765625; printed as the shortest text that reads
    // back to it.
    assert_eq!(
        main("let h = bf16(0.1);\nprint(h, f32(h));"),
        "0.1 0.100097656\n"
    );
    // 1 + 2^-8 isn't a bf16 (7 mantissa bits): it ties to even, 1.
    assert_eq!(main("print(bf16(1.0) + bf16(0.00390625));"), "1.0\n");
    // f16: 1/3, and the largest finite value, 65504, whose shortest text
    // that reads back to it is 65500.0 (as NumPy prints it).
    assert_eq!(
        main("print(f16(1.0) / f16(3.0), f16(65504.0), f32(f16(65504.0)));"),
        "0.3333 65500.0 65504.0\n"
    );
    // Overflow follows decision 69: inf, or 448 for f8e4m3.
    assert_eq!(
        main("print(f16(1e6), f8e5m2(1e9), f8e4m3(1e9), f8e4m3(-1e9));"),
        "inf inf 450.0 -450.0\n"
    );
    assert_eq!(main("print(f32(f8e4m3(1e9)), f8e4m3(1.0));"), "448.0 1.0\n");
    // A subnormal f16 survives a round trip; half of the smallest ties to 0.
    assert_eq!(
        main("print(f32(f16(0.000000059604645)), f32(f16(0.0000000298)));"),
        "5.9604645e-8 0.0\n"
    );
}

#[test]
fn a_scalar_adapts_to_a_tensor_of_its_kind() {
    // An f32 scalar times a bf16 tensor is bf16.
    assert_eq!(
        main("let g = bf16([1.0, 2.0]);\nlet lr: f32 = 0.5;\nprint(g * lr);"),
        "[0.5, 1.0]\n"
    );
    // An i64 scalar with an i8 tensor is i8, and must fit it.
    assert_eq!(
        main("let x: tensor[i8; 2] = [1, 2];\nlet k: i64 = 3;\nprint(x * k);"),
        "[3, 6]\n"
    );
}

#[test]
fn conversions_round_truncate_and_check() {
    assert_eq!(
        main(
            "print(i32(2.9), i32(-2.9), u8(255.0), f32(3), bool([0.0, 2.0]), i64([true, false]), i4(-8), i4(7));"
        ),
        "2 -2 255 3.0 [false, true] [1, 0] -8 7\n"
    );
}

// ----- Built-ins -----

#[test]
fn elementwise_math_at_exact_points() {
    assert_eq!(
        main(
            "let z = [0.0, 0.0];\nprint(exp(z), log([1.0]), sqrt([4.0, 9.0]), sin(z), cos(z), tanh(z));"
        ),
        "[1.0, 1.0] [0.0] [2.0, 3.0] [0.0, 0.0] [1.0, 1.0] [0.0, 0.0]\n"
    );
    assert_eq!(
        main(
            "print(relu([-1.0, 0.0, 2.0]), sigmoid([0.0]), gelu([0.0]), abs([-3.0, 2.0]), abs([-3, 2]));"
        ),
        "[0.0, 0.0, 2.0] [0.5] [0.0] [3.0, 2.0] [3, 2]\n"
    );
    // `round` ties to even; integers are already whole.
    assert_eq!(
        main(
            "print(round([0.5, 1.5, 2.5, -0.5, -1.7]), floor([-1.5, 1.5]), ceil([-1.5, 1.5]), round([3, 4]));"
        ),
        "[0.0, 2.0, 2.0, -0.0, -2.0] [-2.0, 1.0] [-1.0, 2.0] [3, 4]\n"
    );
    assert_eq!(
        main("print(finite([1.0, 1.0 / 0.0, 0.0 / 0.0]));"),
        "[true, false, false]\n"
    );
}

#[test]
fn gelu_is_the_tanh_approximation() {
    // gelu(x) = 0.5 x (1 + tanh(sqrt(2/π)(x + 0.044715 x³))), in f64 here
    // to compare with the formula itself.
    let out = main("print(gelu(f64([1.0, -1.0, 2.0])));");
    let got: Vec<f64> = out
        .trim()
        .trim_matches(|c| c == '[' || c == ']')
        .split(", ")
        .map(|s| s.parse().expect("a number"))
        .collect();
    for (x, g) in [1.0f64, -1.0, 2.0].iter().zip(got) {
        let want = 0.5
            * x
            * (1.0 + ((2.0 / std::f64::consts::PI).sqrt() * (x + 0.044_715 * x * x * x)).tanh());
        assert!((g - want).abs() < 1e-15, "{x}: {g} vs {want}");
    }
}

#[test]
fn reductions_whole_and_along_an_axis() {
    let a = "let a = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];";
    assert_eq!(
        main(&format!("{a}\nprint(sum(a), mean(a), max(a), min(a));")),
        "21.0 3.5 6.0 1.0\n"
    );
    assert_eq!(
        main(&format!(
            "{a}\nprint(sum(a, axis: 0), sum(a, axis: 1), max(a, axis: -1), mean(a, axis: 0));"
        )),
        "[5.0, 7.0, 9.0] [6.0, 15.0] [3.0, 6.0] [2.5, 3.5, 4.5]\n"
    );
    assert_eq!(
        main("print(norm([3.0, 4.0]), sum([1, 2, 3]), max([1, 9, 3]));"),
        "5.0 6 9\n"
    );
}

#[test]
fn softmax_and_cross_entropy() {
    // Equal logits: uniform.
    assert_eq!(
        main("print(softmax([0.0, 0.0, 0.0, 0.0]));"),
        "[0.25, 0.25, 0.25, 0.25]\n"
    );
    // Large logits don't overflow (the max is subtracted).
    assert_eq!(main("print(softmax([1000.0, 1000.0]));"), "[0.5, 0.5]\n");
    // Along axis 0.
    assert_eq!(
        main("print(softmax([[0.0, 5.0], [0.0, 5.0]], axis: 0));"),
        "[[0.5, 0.5], [0.5, 0.5]]\n"
    );
    // cross_entropy of equal logits over 4 classes is ln 4 at every position.
    let out = main(
        "let l = zeros(3, 4);\nlet t: tensor[i64; 3] = [0, 1, 3];\nprint(cross_entropy(l, t));",
    );
    let v: f32 = out.trim().parse().expect("a number");
    assert!((v - 4f32.ln()).abs() < 1e-6, "{v}");
}

#[test]
fn shapes_built_ins() {
    let m = "let m = [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];";
    assert_eq!(
        main(&format!(
            "{m}\nprint(transpose(m), m.T, reshape(m, 3, 2), len(m), len(m, axis: 1));"
        )),
        "[[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]] [[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]] [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]] 2 3\n"
    );
    assert_eq!(
        main("let x = [[[1, 2]], [[3, 4]]];\nprint(transpose(x, 0, 2));"),
        "[[[1, 3]], [[2, 4]]]\n"
    );
    assert_eq!(
        main("print(expand([1.0, 2.0], 2, 2), expand([[1.0], [2.0]], 2, 3));"),
        "[[1.0, 2.0], [1.0, 2.0]] [[1.0, 1.0, 1.0], [2.0, 2.0, 2.0]]\n"
    );
    assert_eq!(
        main("print(zeros(2), ones(2, 1), zeros_like([1, 2]), ones_like([1.0]));"),
        "[0.0, 0.0] [[1.0], [1.0]] [0, 0] [1.0]\n"
    );
    assert_eq!(
        main("print(maximum([1.0, 5.0], 3.0), minimum([1, 5], [4, 2]));"),
        "[3.0, 5.0] [1, 2]\n"
    );
}

#[test]
fn embed_and_unembed() {
    let t = "let table = [[0.0, 1.0], [2.0, 3.0], [4.0, 5.0]];\nlet tokens: tensor[i32; 2, 2] = [[2, 0], [1, 1]];";
    assert_eq!(
        main(&format!("{t}\nprint(embed(table, tokens));")),
        "[[[4.0, 5.0], [0.0, 1.0]], [[2.0, 3.0], [2.0, 3.0]]]\n"
    );
    // unembed(h, table) is h @ table.T.
    assert_eq!(
        main(&format!("{t}\nprint(unembed([[1.0, 1.0]], table));")),
        "[[1.0, 5.0, 9.0]]\n"
    );
}

#[test]
fn indexing_and_slicing() {
    let m = "let m = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];";
    assert_eq!(
        main(&format!(
            "{m}\nprint(m[1], m[1, 2], m[..2], m[.., 1], m[1.., ..2], m[0..0]);"
        )),
        "[4, 5, 6] 6 [[1, 2, 3], [4, 5, 6]] [2, 5, 8] [[4, 5], [7, 8]] []\n"
    );
}

#[test]
fn assignment_writes_through_places() {
    assert_eq!(
        main(
            "let mut m = zeros(2, 2);\nm[0, 1] = 5.0;\nm[1] = [7.0, 8.0];\nm[.., 0] = [1.0, 1.0];\nprint(m);"
        ),
        "[[1.0, 5.0], [1.0, 8.0]]\n"
    );
}

// ----- Errors from ops -----

#[test]
fn op_errors_name_what_went_wrong() {
    assert_eq!(
        main_error("let a: u8 = 200;\nprint(a + a);"),
        "`+` overflows `u8`: 400 is outside 0 to 255"
    );
    assert_eq!(
        main_error("let a: i64 = 1;\nlet z: i64 = 0;\nprint(a / z);"),
        "integer division by zero: 1 / 0"
    );
    assert_eq!(
        main_error("let a: i64 = 2;\nlet e: i64 = -1;\nprint(a ** e);"),
        "an integer can't be raised to a negative power: 2 ** -1"
    );
    assert_eq!(
        main_error("print(u8(-1));"),
        "can't convert -1 to `u8`, which holds 0 to 255"
    );
    assert_eq!(
        main_error("print(i32(0.0 / 0.0));"),
        "can't convert NaN to `i32`"
    );
    assert_eq!(
        main_error("print(i8(300.0));"),
        "can't convert 300.0 to `i8`, which holds -128 to 127"
    );
    assert_eq!(
        main_error("print(i4(8));"),
        "can't convert 8 to `i4`, which holds -8 to 7"
    );
    assert_eq!(
        main_error("let m = [1, 2];\nlet i: i64 = 2;\nprint(m[i]);"),
        "index 2 is out of range for dimension 0 of size 2"
    );
    // Sizes the checker can't see: through an untyped parameter.
    let gradual = |body: &str, arg: &str| {
        let e = common::error(&format!(
            "fn f(x) {{\n    {body};\n}}\nfn main() {{\n    f({arg});\n}}\n"
        ));
        e.lines()
            .next()
            .unwrap_or("")
            .trim_start_matches("runtime error: ")
            .to_owned()
    };
    assert_eq!(
        gradual("print(x[1..3])", "[1, 2]"),
        "slice 1..3 is out of range for dimension 0 of size 2"
    );
    assert_eq!(
        gradual("print(reshape(x, 2, 2))", "[1, 2, 3]"),
        "`reshape` can't make 3 elements into [2, 2]: [3] has 3 elements"
    );
    assert_eq!(
        gradual("print(expand(x, 3, 3))", "[1.0, 2.0]"),
        "`expand` can't stretch [2] to [3, 3]: only a size of 1 stretches"
    );
    assert_eq!(
        gradual("print(x + [1.0, 2.0])", "[1.0, 2.0, 3.0]"),
        "shapes of `+` don't match: [3] + [2]"
    );
    assert_eq!(
        gradual("print(x @ [[1.0, 2.0]])", "[[1.0, 2.0]]"),
        "matmul inner dimensions don't match: [1, 2] @ [1, 2]: 2 ≠ 1"
    );
    // A typed integer tensor meets a weak float literal: floats never
    // become integers. (An array of literals passed untyped is weak itself,
    // so `[1, 2]` would adapt.)
    assert_eq!(
        gradual("print(x + 1.0)", "i64([1, 2])"),
        "`+` needs one element type on both sides, but these are `tensor[i64; 2]` and `{float}`"
    );
    assert_eq!(
        main_error("let t: tensor[i64; 1] = [5];\nprint(cross_entropy(zeros(1, 3), t));"),
        "target 5 is out of range for 3 classes (at position 0)"
    );
    assert_eq!(
        main_error("let t: tensor[i64; 1] = [3];\nprint(embed(zeros(3, 2), t));"),
        "token 3 is out of range for an embedding table of 3 rows"
    );
    assert_eq!(
        main_error("print(max(zeros(0)));"),
        "`max` of an empty tensor has no value"
    );
}

#[test]
fn argmax_picks_the_first_of_ties_and_of_nans() {
    assert_eq!(main("print(argmax([3.0, 7.0, 7.0, 1.0]));"), "1\n");
    assert_eq!(main("print(argmax(i64([[1, 9], [9, 2]])));"), "1\n");
    assert_eq!(
        main(
            "print(argmax([[1.0, 5.0, 5.0], [4.0, 0.0, 4.0]], axis: 1), argmax([[1.0, 5.0], [4.0, 5.0]], axis: 0));"
        ),
        "[1, 0] [1, 0]\n"
    );
    // A NaN beats every number, as in `max`; the first NaN wins.
    assert_eq!(
        main("let n = 0.0 / 0.0;\nprint(argmax([1.0, n, 3.0, n]));"),
        "1\n"
    );
    assert_eq!(
        main_error("print(argmax(f32(zeros(0))));"),
        "`argmax` of an empty tensor has no value"
    );
}

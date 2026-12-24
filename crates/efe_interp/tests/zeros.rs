//! Which zero an operation gives: a sum of nothing is `0.0` (decision 301).

mod common;

use common::run;

/// The number types that are floats, with their bits for `-0.0`.
const FLOATS: [(&str, u64); 6] = [
    ("f64", 1 << 63),
    ("f32", 1 << 31),
    ("bf16", 1 << 15),
    ("f16", 1 << 15),
    ("f8e5m2", 1 << 7),
    ("f8e4m3", 1 << 7),
];

/// `sum` and `norm` of nothing are `0.0`, with an axis too, and a sum of nothing but
/// `-0.0` keeps its sign.
#[test]
fn a_sum_of_nothing_is_zero() {
    for (t, minus) in FLOATS {
        let src = format!(
            "fn hide(x) -> _ {{ x }}
fn main() {{
    let none = {t}(zeros(0));
    let wide = {t}(zeros(2, 0));
    let tall = {t}(zeros(0, 3));
    print(to_bits(sum(none)), to_bits(norm(none)), to_bits(sum(hide(wide))));
    print(to_bits(sum(wide, axis: 1)), to_bits(norm(wide, axis: 1)), to_bits(sum(tall, axis: 0)));
    let m = {t}([-0.0]);
    let two = {t}([[-0.0, -0.0], [-0.0, 0.0]]);
    print(to_bits(sum(m)), to_bits(sum(two, axis: 1)), to_bits(norm(m)));
    print(finite(mean(none)), sum(two .* {t}(2.0)) == {t}(0.0));
}}
"
        );
        let want = format!("0 0 0\n[0, 0] [0, 0] [0, 0, 0]\n{minus} [{minus}, 0] 0\nfalse true\n");
        assert_eq!(run(&src), want, "{t}");
    }
    assert_eq!(
        common::main("print(sum(i64(zeros(0))), sum(i64(zeros(2, 0)), axis: 1), sum(zeros(0)));"),
        "0 [0, 0] 0.0\n"
    );
}

/// The norm of a layer is made of sums, so that of an empty parameter is `0.0`.
#[test]
fn the_norm_of_an_empty_layer_is_zero() {
    let src = "\
layer Empty { param w: tensor[f32; 0]; }
layer Fixed { buffer w: tensor[f32; 1]; }
fn main() { print(norm(Empty(w: zeros(0))), norm(Fixed(w: ones(1)))); }
";
    assert_eq!(run(src), "0.0 0.0\n");
}

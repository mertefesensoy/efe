//! Which zero an operation gives: a sum of nothing is `0.0` (decision 301), and the
//! maximum and minimum of equal numbers is the first of them (decision 302). Both
//! depended on the standard library, and the second on the platform.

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

/// The first of the largest numbers (`max`) or smallest, or NaN if there is one.
fn first(items: &[f64], max: bool) -> f64 {
    if items.iter().any(|x| x.is_nan()) {
        return f64::NAN;
    }
    let beats = |x: f64, y: f64| if max { x > y } else { x < y };
    let best = |x: &&f64| !items.iter().any(|y| beats(*y, **x));
    *items.iter().find(best).expect("an item")
}

/// How the programs print a number: its bits, or `NaN`.
fn shown(x: f64, single: bool) -> String {
    if x.is_nan() {
        "NaN".to_owned()
    } else if single {
        (x as f32).to_bits().to_string()
    } else {
        x.to_bits().to_string()
    }
}

fn written(items: &[f64]) -> String {
    let one = |x: &f64| match *x {
        x if x.is_nan() => "nan".to_owned(),
        x if x == f64::INFINITY => "inf".to_owned(),
        x if x == f64::NEG_INFINITY => "-inf".to_owned(),
        x => format!("{x:?}"),
    };
    format!("[{}]", items.iter().map(one).collect::<Vec<_>>().join(", "))
}

/// `max`, `min`, `maximum` and `minimum` against `first`, bit by bit: zeros of both
/// signs in every order, up to 40 items, alone and with an axis, in `f32` and `f64`.
#[test]
fn the_first_of_equal_numbers() {
    let mut state = 0x5EED_2026_1224_u64;
    let mut next = |n: usize| {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 33) as usize % n
    };
    // Both orders of two zeros, then longer rows: only zeros, and mixtures.
    let mut rows = vec![vec![0.0, -0.0], vec![-0.0, 0.0]];
    for n in [3, 7, 8, 9, 15, 16, 17, 31, 32, 33, 40] {
        for zero in [0.0, -0.0] {
            let mut row = vec![-zero; n];
            row[0] = zero;
            rows.push(row.clone());
            row.reverse();
            rows.push(row);
        }
        for kinds in [2, 4, 6, 7] {
            let of = [
                0.0,
                -0.0,
                1.0,
                -1.0,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NAN,
            ];
            rows.push((0..n).map(|_| of[next(kinds)]).collect());
            // All of one sign, so that the zeros are the extreme ones.
            let up = [0.0, -0.0, 2.0];
            let row: Vec<f64> = (0..n).map(|_| up[next(3)]).collect();
            rows.push(row.iter().map(|x| -x).collect());
            rows.push(row);
        }
    }
    for (t, single) in [("f32", true), ("f64", false)] {
        let mut src = format!(
            "fn show(x: {t}) {{ if x == x {{ print(to_bits(x)); }} else {{ print(\"NaN\"); }} }}
fn all(x: tensor[{t}; _]) {{ for i in 0..len(x) {{ show(x[i]); }} }}
fn main() {{
    let inf = {t}(1.0 / 0.0);
    let nan = {t}(0.0 / 0.0);
"
        );
        let mut want = Vec::new();
        for row in &rows {
            let turned: Vec<f64> = row.iter().rev().copied().collect();
            src.push_str(&format!(
                "    {{ let a: tensor[{t}; _] = {}; let b: tensor[{t}; _] = {};
    show(max(a)); show(min(a)); show(max(b)); show(min(b));
    all(max([a, b], axis: 1)); all(min([a, b], axis: 1));
    all(max([a, b], axis: 0)); all(min([a, b], axis: 0));
    all(maximum(a, b)); all(minimum(a, b)); }}
",
                written(row),
                written(&turned)
            ));
            let ends = |r: &[f64]| [first(r, true), first(r, false)];
            let ([a, b], [c, d]) = (ends(row), ends(&turned));
            want.extend([a, b, c, d, a, c, b, d]);
            let pairs = || row.iter().zip(&turned).map(|(x, y)| [*x, *y]);
            for _ in ["with an axis", "of two tensors"] {
                want.extend(pairs().map(|p| first(&p, true)));
                want.extend(pairs().map(|p| first(&p, false)));
            }
        }
        src.push_str("}\n");
        let got = run(&src);
        let want: Vec<String> = want.into_iter().map(|x| shown(x, single)).collect();
        assert_eq!(got.lines().count(), want.len());
        for (i, (g, w)) in got.lines().zip(&want).enumerate() {
            assert_eq!(g, w, "{t}, number {i}");
        }
    }
}

/// `maximum` and `minimum` convert their operands as `+` does, and then compare
/// (decision 304).
#[test]
fn operands_are_converted_before_they_are_compared() {
    let with = |body: &str| {
        run(&format!(
            "fn hide(x) -> _ {{ x }}\nfn mx(a, b) -> _ {{ maximum(a, b) }}\n\
             fn mn(a, b) -> _ {{ minimum(a, b) }}\nfn main() {{ {body} }}\n"
        ))
    };
    // The scalar is a tie in `f16` once it is an `f32`, and above it in `f64`.
    let tie = "let s = 1.0004882812509095_f64; let t = f16([1.0]); ";
    assert_eq!(
        with(&format!(
            "{tie} print(to_bits(maximum(t, s)), to_bits(maximum(s, t)), \
             to_bits(minimum(f16([2.0]), s)), to_bits(f16([0.0]) + s));"
        )),
        "[15360] [15360] [15360] [15360]\n"
    );
    // The scalar becomes `0.0`, equal to the `-0.0` before it.
    assert_eq!(
        with(
            "let m = f32([-0.0]); print(to_bits(maximum(m, 1e-59_f64)), \
             to_bits(maximum(1e-59_f64, m)), to_bits(minimum(m, 1e-59_f64)));"
        ),
        "[2147483648] [0] [2147483648]\n"
    );
    // `f64` isn't narrowed, and an `f32` scalar beside it is exact.
    assert_eq!(
        with(
            "print(maximum(f64([1.0]), 1.0000000000000002_f64), \
             maximum(f64([0.1]), 0.1_f32) == f64([0.1_f32]));"
        ),
        "[1.0000000000000002] [true]\n"
    );
    // Integers: only the result must fit.
    assert_eq!(
        with(
            "print(mn(u8([200]), 300_i64), mx(u8([200]), -1_i64), mn(i4([7]), 9_u64)); \
             print(mx(9223372036854775808, 1), mn(9223372036854775808, 1));"
        ),
        "[200] [200] [7]\n9223372036854775808 1\n"
    );
    for (body, says) in [
        ("print(mx(u8([200]), 300_i64));", "`maximum` overflows `u8`"),
        ("print(mn(u8([200]), -1_i64));", "`minimum` overflows `u8`"),
        ("print(mx(u8([200]), 300));", "can't convert 300 to `u8`"),
    ] {
        let src = format!(
            "fn mx(a, b) -> _ {{ maximum(a, b) }}\nfn mn(a, b) -> _ {{ minimum(a, b) }}\n\
             fn main() {{ {body} }}\n"
        );
        let e = common::error(&src);
        assert!(e.contains(says), "{e}");
    }
}

/// The gradient sees the tie that the comparison saw, and splits it.
#[test]
fn a_tie_after_the_conversion_splits_the_gradient() {
    let src = "\
fn of(x: tensor[f32; 2], s: f64) -> tensor[f32; 2] { grad(sum(maximum(x, s)), wrt: x) }
fn untyped(x: tensor[f32; 2], s) -> tensor[f32; 2] { grad(sum(minimum(x, s)), wrt: x) }
fn main() {
    print(of([0.1, 5.0], 0.1_f64));
    print(untyped([0.1, 5.0], 0.1));
    print(of([1.0, 5.0], 2.0_f64));
}
";
    assert_eq!(run(src), "[0.5, 1.0]\n[0.5, 0.0]\n[0.0, 1.0]\n");
}

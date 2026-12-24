//! An integer becomes the nearest value of a float type, rounded once with ties to
//! even (decision 299), by every route a program has. The expected value is worked
//! out here in whole numbers, from the distances to its two neighbours.

mod common;

use std::cmp::Ordering;
use std::fmt::Write;

use common::run;

/// A float type: its bits of precision, and its largest finite value if that is
/// below 2^64.
const FLOATS: [(&str, u32, Option<i128>); 6] = [
    ("f64", 53, None),
    ("f32", 24, None),
    ("bf16", 8, None),
    ("f16", 11, Some(65504)),
    ("f8e5m2", 3, Some(57344)),
    ("f8e4m3", 4, Some(448)),
];

const SEED: u64 = 0x5EED_2026_1224;

/// SplitMix64.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The nearest value to `x` that has `precision` bits.
fn nearest(x: i128, precision: u32) -> i128 {
    let m = x.abs();
    // The distance between the two neighbours of `m`.
    let mut gap = 1_i128;
    while m >= gap << precision {
        gap *= 2;
    }
    let below = m / gap * gap;
    let above = below + gap;
    let r = match (m - below).cmp(&(above - m)) {
        Ordering::Less => below,
        Ordering::Greater => above,
        // The one whose last bit is 0.
        Ordering::Equal if (below / gap) % 2 == 0 => below,
        Ordering::Equal => above,
    };
    if x < 0 { -r } else { r }
}

/// What `x` becomes, as the `f64` that has the same value.
#[allow(clippy::cast_precision_loss)] // `nearest` leaves at most 53 bits
fn expected(x: i128, float: (&str, u32, Option<i128>)) -> f64 {
    let r = nearest(x, float.1);
    match float.2 {
        Some(largest) if r.abs() > largest => {
            let end = if float.0 == "f8e4m3" {
                448.0
            } else {
                f64::INFINITY
            };
            if x < 0 { -end } else { end }
        }
        _ => r as f64,
    }
}

/// Integers up to 2^64 of every length: the values of `precision` bits, the ones
/// halfway between two, and those one beside them.
fn integers(precision: u32, state: &mut u64) -> Vec<i128> {
    let mut out: Vec<i128> = (0..=20).collect();
    for extra in 0..=64 - precision {
        let gap = 1_i128 << extra;
        let least = 1_i128 << (precision - 1);
        let drawn = i128::from(next(state) % (1 << (precision - 1)));
        let other = i128::from(next(state)) % gap;
        for q in [
            least,
            least + 1,
            least + drawn,
            2 * least - 2,
            2 * least - 1,
        ] {
            for rest in [0, 1, gap / 2 - 1, gap / 2, gap / 2 + 1, gap - 1, other] {
                if (0..gap).contains(&rest) {
                    out.push(q * gap + rest);
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[test]
fn every_route_rounds_once() {
    let mut state = SEED;
    let mut compared = 0;
    for float in FLOATS {
        let f = float.0;
        // One conversion of a scalar and one of a tensor, typed and untyped, and an
        // untyped literal that meets the type in arithmetic, a list, a struct, a
        // parameter and a constant.
        let decl = format!(
            r"
struct Box {{ v: {f}; }}
fn show(x: {f}) {{ print(to_bits(f64(x))); }}
fn scalar(x) {{ show({f}(x)); }}
fn typed(x: tensor[E; N]) where E: int {{ let y = {f}(x); for i in 0..N {{ show(y[i]); show({f}(x[i])); }} }}
fn meets(x) -> _ {{ 1.0_{f} * x }}
fn listed(x) -> list[{f}] {{ let l: list[_] = [x]; l }}
fn boxed(x) -> Box {{ Box(v: x) }}
"
        );
        for (int, least, most) in [
            ("u64", 0, i128::from(u64::MAX)),
            ("i64", i128::from(i64::MIN), i128::from(i64::MAX)),
        ] {
            let mut xs = integers(float.1, &mut state);
            if least < 0 {
                xs.extend(xs.clone().iter().map(|x| -x));
            }
            xs.retain(|x| (least..=most).contains(x));
            for part in xs.chunks(400) {
                let list: Vec<String> = part.iter().map(ToString::to_string).collect();
                let mut body = format!(
                    "    let xs: tensor[{int}; _] = [{}];\n    typed(xs);\n",
                    list.join(", ")
                );
                let mut want = String::new();
                for &x in part {
                    let bits = expected(x, float).to_bits();
                    writeln!(want, "{bits}\n{bits}").expect("write to a string");
                }
                for &x in part {
                    let bits = expected(x, float).to_bits();
                    writeln!(body, "    scalar({int}({x}));").expect("write to a string");
                    writeln!(want, "{bits}").expect("write to a string");
                    compared += 3;
                    // An untyped number that a type can't hold is an error (decision 85).
                    let fits = float.2.is_none_or(|l| nearest(x, float.1).abs() <= l);
                    if fits {
                        writeln!(
                            body,
                            "    show(meets({x})); show(listed({x})[0]); show(boxed({x}).v); show({x});"
                        )
                        .expect("write to a string");
                        for _ in 0..4 {
                            writeln!(want, "{bits}").expect("write to a string");
                        }
                        compared += 4;
                    }
                }
                let got = run(&format!("{decl}\nfn main() {{\n{body}}}"));
                if got != want {
                    let k = got.lines().zip(want.lines()).position(|(g, w)| g != w);
                    panic!("{f} from {int}: line {k:?} of {part:?}");
                }
            }
        }
    }
    println!("{compared} conversions");
    assert!(compared > 50_000, "{compared}");
}

/// The values that were wrong before.
#[test]
fn a_bf16_isn_t_rounded_twice() {
    assert_eq!(
        run(
            "fn main() { for x in [2549037389091700735, 4629700416936869889] { print(f32(bf16(x))); } print(f32(2549037389091700735_bf16), f32(4629700416936869889_bf16)); }"
        ),
        "2.5400302e18\n4.647715e18\n2.5400302e18 4.647715e18\n"
    );
}

//! `x ** y` in `f64`: the reference pairs, the special cases, and sweeps against the integers of
//! `exact64.rs`. `EFE_MATH_SWEEP=pow64:64` sweeps over 64 blocks of 2^20 pairs in each rectangle, and
//! `pow64_near:64` in those where the error is largest.

use std::sync::LazyLock;

use efe_ir::Module;

use super::exact64::{self, INFINITY, NAN, error};
use super::power::{by_annex_f, is_odd};
use super::{
    STEP, blocks, compile, decode, hex, imports, in_parallel, on_a_large_stack, run, sections,
};

/// The largest error a result may have in most places, in steps between `f64`s. It is less than the 0.68
/// that `pow64` promises, so that a loss of precision shows.
const BOUND: f64 = 0.58;
/// The same where `beside_a_table_step` holds. The largest error found there is 0.5905, in 471 million
/// random pairs. With a series that ends at r^9 / 9 it was 0.6414.
const BOUND_BESIDE: f64 = 0.595;
const SIGN: u64 = 1 << 63;

/// `<bits of x> <bits of y> …` prints the bits of each result, one on a line.
static SCALAR: LazyLock<Module> = LazyLock::new(|| {
    let entry = format!(
        "{}
fn main(args: list[str]) {{
    for i in 0..len(args) / 2 {{
        let x = f64_from_bits(parse_u64(args[2 * i]));
        let y = f64_from_bits(parse_u64(args[2 * i + 1]));
        print(to_bits(pow64_module.pow64(x, y)));
    }}
}}
",
        imports()
    );
    compile(false, &entry)
});

/// `list <bits of x> <bits of y> …` prints the results of these pairs, and
/// `sweep <x> <mask> <stride> <y> <mask> <stride> <first> <count>` those of the pairs
/// `x + (i * stride & mask)`, for i from `first` on, and the same for y. Each is ten characters.
static WIDE: LazyLock<Module> = LazyLock::new(|| {
    let entry = format!(
        "{}
fn show(x: tensor[u64; _], y: tensor[u64; _]) {{
    let bits = to_bits(pow64_module.pow64(f64_from_bits(x), f64_from_bits(y)));
    let n = len(bits);
    let shifts = [0_u64, 7, 14, 21, 28, 35, 42, 49, 56, 63];
    let groups = (expand(reshape(bits, n, 1), n, 10) >> shifts) & 0x7F;
    print(from_utf8(reshape(u8(groups), 10 * n)));
}}
fn main(args: list[str]) {{
    if args[0] == \"list\" {{
        let n = (len(args) - 1) / 2;
        let mut x = u64(zeros(n));
        let mut y = u64(zeros(n));
        for i in 0..n {{
            x[i] = parse_u64(args[2 * i + 1]);
            y[i] = parse_u64(args[2 * i + 2]);
        }}
        show(x, y);
    }} else {{
        let mut offsets = u64(zeros({STEP}));
        for i in 0..{STEP} {{ offsets[i] = u64(i); }}
        for i in 0..parse_i64(args[8]) / {STEP} {{
            let n = offsets + (parse_u64(args[7]) + u64(i * {STEP}));
            let x = parse_u64(args[1]) + (wrapping_mul(n, parse_u64(args[3])) & parse_u64(args[2]));
            let y = parse_u64(args[4]) + (wrapping_mul(n, parse_u64(args[6])) & parse_u64(args[5]));
            show(x, y);
        }}
    }}
}}
",
        imports()
    );
    compile(true, &entry)
});

fn wide(pairs: &[(u64, u64)]) -> Vec<u64> {
    let mut args = vec!["list".to_owned()];
    args.extend(
        pairs
            .iter()
            .flat_map(|(x, y)| [x.to_string(), y.to_string()]),
    );
    let got = decode(&on_a_large_stack(|| run(&WIDE, &args)), pairs.len(), 10);
    assert_eq!(got.len(), pairs.len());
    got
}

fn scalar(pairs: &[(u64, u64)]) -> Vec<u64> {
    let args: Vec<String> = pairs
        .iter()
        .flat_map(|(x, y)| [x.to_string(), y.to_string()])
        .collect();
    let out = String::from_utf8(on_a_large_stack(|| run(&SCALAR, &args))).expect("numbers");
    out.lines().map(|l| l.parse().expect("a number")).collect()
}

/// A pair, for a message.
fn pair((x, y): (u64, u64)) -> String {
    format!("{:e} ** {:e}", f64::from_bits(x), f64::from_bits(y))
}

/// The error of `got` for a pair with a result that needs arithmetic, its sign included.
fn error_of((x, y): (u64, u64), got: u64) -> f64 {
    let (x, y) = (f64::from_bits(x), f64::from_bits(y));
    let sign = if x < 0.0 && is_odd(y) { SIGN } else { 0 };
    error(got ^ sign, exact64::pow(x, y))
}

/// Where `pow64` is least precise: x near 1.0078, where the table of `ln` goes from c = 1 to the next
/// entry, and a result near the ends of the range. On both sides r is as large as it gets, up to 1/128 in size,
/// and ln x is no larger. So the roundings of r^3/3 weigh most there.
fn beside_a_table_step((x, y): (u64, u64)) -> bool {
    let (x, y) = (f64::from_bits(x), f64::from_bits(y));
    (1.0075..1.0081).contains(&x) && (80_000.0..100_000.0).contains(&y.abs())
}

/// The largest error that a result may have.
fn bound(p: (u64, u64)) -> f64 {
    if beside_a_table_step(p) {
        BOUND_BESIDE
    } else {
        BOUND
    }
}

/// The reference pairs beside the table step. At ten of them the error was above `BOUND_BESIDE` while the
/// series ended at r^9 / 9, so this test fails if its last term is lost.
#[test]
fn powers_beside_a_table_step() {
    let pairs: Vec<(u64, u64)> = sections("pow")["f64"]
        .iter()
        .map(|line| (hex(&line[..16]), hex(&line[17..33])))
        .filter(|p| beside_a_table_step(*p))
        .collect();
    assert!(pairs.len() >= 16);
    let got = wide(&pairs);
    let far: Vec<String> = pairs
        .iter()
        .zip(&got)
        .map(|(p, got)| (pair(*p), error_of(*p, *got)))
        .filter(|(_, error)| *error > BOUND_BESIDE)
        .map(|(p, error)| format!("{p}: {error:.4}"))
        .collect();
    assert!(far.is_empty(), "{} are too far off: {far:#?}", far.len());
    // The pair that missed the former promise of 0.62, by an error of 0.6414. Now it has the nearest result.
    let known = (0x3FF0_200B_14D2_7778, 0x40F5_FF54_566C_D8E3);
    let place = pairs.iter().position(|p| *p == known);
    assert_eq!(got[place.expect("a reference pair")], 0x7F3E_F9AD_DCB4_76E7);
}

#[test]
fn powers_of_f64_at_the_reference_pairs() {
    let lines: Vec<((u64, u64), u64, f64)> = sections("pow")["f64"]
        .iter()
        .map(|line| {
            let part: Vec<&str> = line.split(' ').collect();
            let rest = part[3].parse::<f64>().expect("a number") / 65536.0;
            ((hex(part[0]), hex(part[1])), hex(part[2]), rest)
        })
        .collect();
    let pairs: Vec<(u64, u64)> = lines.iter().map(|l| l.0).collect();
    let got = wide(&pairs);
    assert_eq!(got, scalar(&pairs), "the two forms differ");
    let (mut worst, mut off, mut exact) = ((0.0, (0, 0)), 0, 0);
    for ((p, want, rest), got) in lines.into_iter().zip(got) {
        // The integers of Rust agree with Python's.
        let same = error_of(p, want);
        assert!((same - rest.abs()).abs() < 1e-4, "{}: {same}", pair(p));
        // `rest` is exact minus nearest, for the value and not for its size. The patterns are
        // subtracted as integers: as `f64`s they would lose their last bits.
        let size = |v: u64| i64::try_from(v & !SIGN).expect("63 bits");
        #[allow(clippy::cast_precision_loss)]
        let steps = (size(got) - size(want)) as f64;
        let error = (steps - if want & SIGN == 0 { rest } else { -rest }).abs();
        assert!(
            error <= bound(p) && got & SIGN == want & SIGN && (rest != 0.0 || got == want),
            "{} is {got:016x}, not {want:016x}",
            pair(p)
        );
        exact += usize::from(rest == 0.0);
        off += usize::from(got != want);
        if error > worst.0 {
            worst = (error, p);
        }
    }
    println!(
        "{} pairs, {exact} exact, {off} not the nearest, the largest error is {:.4}, {}",
        pairs.len(),
        worst.0,
        pair(worst.1)
    );
    // The largest error found is among the pairs beside the table step.
    assert!(pairs.len() > 1000 && exact > 150 && worst.0 > 0.59);
}

#[test]
fn special_powers_of_f64() {
    let mut values = vec![
        0.0,
        1.0,
        0.5,
        2.0,
        3.0,
        1.5,
        f64::INFINITY,
        f64::MAX,
        f64::from_bits(1),
        1.0 - f64::EPSILON / 2.0,     // the last below 1
        4_503_599_627_370_495.5,      // the largest that isn't whole
        9_007_199_254_740_991.0,      // the largest odd number
        9_007_199_254_740_992.0,      // the first from which all are even
        18_446_744_073_709_551_616.0, // 2^64, which stands for infinity in the code
        f64::from_bits(NAN),
        f64::from_bits(INFINITY + 1),
    ];
    values.extend(values.clone().iter().map(|v| -v));
    let bits: Vec<u64> = values.iter().map(|v| v.to_bits()).collect();
    let pairs: Vec<(u64, u64)> = bits
        .iter()
        .flat_map(|x| bits.iter().map(|y| (*x, *y)))
        .collect();
    let mut special = 0;
    for got in [wide(&pairs), scalar(&pairs)] {
        assert_eq!(got.len(), pairs.len());
        for (p, got) in pairs.iter().zip(got) {
            if let Some(want) = by_annex_f(f64::from_bits(p.0), f64::from_bits(p.1)) {
                special += 1;
                let want = if want.is_nan() { NAN } else { want.to_bits() };
                assert!(got == want, "{} is {got:016x}, not {want:016x}", pair(*p));
            } else {
                let error = error_of(*p, got);
                assert!(error <= BOUND, "{}: {error}", pair(*p));
            }
        }
    }
    println!("{} pairs, {special} special results", pairs.len());
    assert!(special > 1000);
}

/// Pairs spread evenly over a rectangle of patterns: where it starts and how large it is, for x and y.
const RECTANGLES: &[(u64, u32, u64, u32)] = &[
    (0x3FE0 << 48, 53, 0x3FE0 << 48, 55), // x from 1/2 to 2, y from 1/2 to 128
    (0x3FE0 << 48, 53, 0x4050 << 48, 54), // the same x, y from 64 to 1024
    (0x3FE0 << 48, 53, 0xC050 << 48, 54), // the same with y below 0
    (0x3FEF << 48, 49, 0x40A0 << 48, 53), // x from 0.97 to 1.06, y from 2^11 to 2^13
    (0x0010 << 48, 62, 0x3FB0 << 48, 54), // x up to 4, y from 1/16 to 1
    (0, 52, 0x3FE0 << 48, 52),            // x below the normal range, y from 1/2 to 1
    (0x3FD0 << 48, 52, 0x4080 << 48, 52), // half of the results below the normal range
];
/// Where the error is largest, for both signs of y: x from 1.00757 to 1.00806, and y from 83,968 to
/// 92,160 in size, so y ln x from 633 to 740. They are swept apart, against `BOUND_BESIDE`.
const NEAR: &[(u64, u32, u64, u32)] = &[
    (0x3FF0_1F00 << 32, 41, 0x40F4_8000 << 32, 49),
    (0x3FF0_1F00 << 32, 41, 0xC0F4_8000 << 32, 49),
];

const X_STRIDE: u64 = 0x9E37_79B9_7F4A_7C15;
const Y_STRIDE: u64 = 0xBF58_476D_1CE4_E5B9;

fn mask(bits: u32) -> u64 {
    (1 << bits) - 1
}

/// The results in a rectangle. Call it on a large stack.
fn results(rectangle: (u64, u32, u64, u32), first: u64, count: usize) -> Vec<u64> {
    let (x0, x_bits, y0, y_bits) = rectangle;
    let mut args = vec!["sweep".to_owned()];
    args.extend([x0, mask(x_bits), X_STRIDE, y0, mask(y_bits), Y_STRIDE].map(|v| v.to_string()));
    args.extend([first.to_string(), count.to_string()]);
    let got = decode(&run(&WIDE, &args), STEP, 10);
    assert_eq!(got.len(), count);
    got
}

/// Results for `the_same_bits_on_every_system`.
pub fn some_results() -> Vec<u64> {
    let mut out = Vec::new();
    for r in RECTANGLES {
        out.extend(on_a_large_stack(|| results(*r, 0, STEP)));
    }
    let pairs: Vec<(u64, u64)> = (0..256_u64)
        .map(|i| (i.wrapping_mul(X_STRIDE), i.wrapping_mul(Y_STRIDE)))
        .collect();
    out.extend(scalar(&pairs));
    out
}

/// The largest error in a sweep, its pair, and how many results aren't the nearest. Call it on a
/// large stack.
fn sweep(rectangle: (u64, u32, u64, u32), first: u64, count: usize) -> (f64, (u64, u64), usize) {
    let (x0, x_bits, y0, y_bits) = rectangle;
    let start =
        |v: u64, bits: u32, stride: u64| move |n: u64| v + (n.wrapping_mul(stride) & mask(bits));
    let (x, y) = (start(x0, x_bits, X_STRIDE), start(y0, y_bits, Y_STRIDE));
    let got = results(rectangle, first, count);
    let (mut worst, mut off) = ((0.0, (0, 0)), 0);
    for (n, got) in (first..).zip(got) {
        let p = (x(n), y(n));
        if p.0 == 0 {
            continue;
        }
        let error = error_of(p, got);
        assert!(error <= bound(p), "{}: {error}", pair(p));
        off += usize::from(error > 0.5);
        if error > worst.0 {
            worst = (error, p);
        }
    }
    (worst.0, worst.1, off)
}

#[test]
fn a_sweep_over_powers_of_f64() {
    let items = std::env::var("EFE_MATH_SWEEP").unwrap_or_default();
    let long = |name| items.split(',').find_map(|i| i.strip_prefix(name));
    let (usual, near) = (long("pow64:").map(blocks), long("pow64_near:").map(blocks));
    let all = RECTANGLES.iter().map(|r| (r, usual));
    for (r, long) in all.chain(NEAR.iter().map(|r| (r, near))) {
        let (worst, p, off) = if let Some((_, first, n)) = long {
            let all = in_parallel(n, |i| sweep(*r, ((first + i) as u64) << 20, 1 << 20));
            let off = all.iter().map(|s| s.2).sum();
            let worst = all.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
            let worst = worst.expect("a block");
            (worst.0, worst.1, off)
        } else {
            on_a_large_stack(|| sweep(*r, 0, 2 * STEP))
        };
        println!(
            "{r:x?}: {off} not the nearest, the largest error is {worst:.5}, {}",
            pair(p)
        );
        assert!(worst > 0.49);
    }
}

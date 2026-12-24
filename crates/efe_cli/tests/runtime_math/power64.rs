//! `x ** y` in `f64`: the reference pairs, the special cases, and sweeps against the integers of
//! `exact64.rs`. `EFE_MATH_SWEEP=pow64:64` sweeps over 64 million pairs in each rectangle.

use std::sync::LazyLock;

use efe_ir::Module;

use super::exact64::{self, INFINITY, NAN, error};
use super::power::{by_annex_f, is_odd};
use super::{STEP, compile, decode, hex, imports, in_parallel, on_a_large_stack, run, sections};

/// The largest error a result may have here, in steps between `f64`s. The record derives 0.62, and
/// 0.57 is the most that was measured. Look into anything above that.
const BOUND: f64 = 0.58;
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
        let bound = error_of(p, want);
        assert!((bound - rest.abs()).abs() < 1e-4, "{}: {bound}", pair(p));
        // `rest` is exact minus nearest, for the value and not for its size.
        #[allow(clippy::cast_precision_loss)]
        let steps = (got & !SIGN) as f64 - (want & !SIGN) as f64;
        let error = (steps - if want & SIGN == 0 { rest } else { -rest }).abs();
        assert!(
            error <= BOUND && got & SIGN == want & SIGN && (rest != 0.0 || got == want),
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
    assert!(pairs.len() > 1000 && exact > 150 && worst.0 > 0.49);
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

/// The largest error in a sweep, its pair, and how many results aren't the nearest. Call it on a
/// large stack.
fn sweep(rectangle: (u64, u32, u64, u32), first: u64, count: usize) -> (f64, (u64, u64), usize) {
    let (x0, x_bits, y0, y_bits) = rectangle;
    let (x_stride, y_stride) = (0x9E37_79B9_7F4A_7C15_u64, 0xBF58_476D_1CE4_E5B9_u64);
    let mask = |bits: u32| (1_u64 << bits) - 1;
    let start =
        |v: u64, bits: u32, stride: u64| move |n: u64| v + (n.wrapping_mul(stride) & mask(bits));
    let (x, y) = (start(x0, x_bits, x_stride), start(y0, y_bits, y_stride));
    let mut all = vec!["sweep".to_owned()];
    all.extend([x0, mask(x_bits), x_stride, y0, mask(y_bits), y_stride].map(|v| v.to_string()));
    all.extend([first.to_string(), count.to_string()]);
    let got = decode(&run(&WIDE, &all), STEP, 10);
    assert_eq!(got.len(), count);
    let (mut worst, mut off) = ((0.0, (0, 0)), 0);
    for (n, got) in (first..).zip(got) {
        let p = (x(n), y(n));
        if p.0 == 0 {
            continue;
        }
        let error = error_of(p, got);
        assert!(error <= BOUND, "{}: {error}", pair(p));
        off += usize::from(error > 0.5);
        if error > worst.0 {
            worst = (error, p);
        }
    }
    (worst.0, worst.1, off)
}

#[test]
fn a_sweep_over_powers_of_f64() {
    let long = std::env::var("EFE_MATH_SWEEP").ok();
    let long = long
        .as_ref()
        .and_then(|items| items.split(',').find_map(|i| i.strip_prefix("pow64:")));
    for r in RECTANGLES {
        let (worst, p, off) = if let Some(millions) = long {
            let blocks = millions.parse::<usize>().expect("millions");
            let all = in_parallel(blocks, |i| sweep(*r, (i as u64) << 20, 1 << 20));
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

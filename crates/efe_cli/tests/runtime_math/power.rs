//! `x ** y` in `f32`. There are 2^64 pairs, so what the owner asked for is checked piece by piece:
//! every exact tie, the special cases of C's Annex F, every pair of the 8-bit types, the reference
//! pairs, and sweeps against the integers of `exact64.rs`. `EFE_MATH_SWEEP=pow:64` sweeps over 64
//! million pairs in each rectangle, as in `double.rs`.

use std::fmt::Write as _;
use std::sync::LazyLock;

use efe_ir::Module;

use super::exact64::{self, error32};
use super::{
    NARROW, STEP, compile, decode, fnv1a, hex, hex32, imports, in_parallel, low32,
    on_a_large_stack, one_nan, run, sections,
};

/// The largest error the owner accepted for a result that isn't exact, in steps between `f32`s.
const BOUND: f64 = 0.500_000_1;
const NAN: u32 = super::exact::NAN;

/// `<bits of x> <bits of y> …` prints the bits of each result, one on a line.
pub static SCALAR: LazyLock<Module> = LazyLock::new(|| {
    let entry = format!(
        "{}
fn main(args: list[str]) {{
    for i in 0..len(args) / 2 {{
        let x = f32_from_bits(parse_u32(args[2 * i]));
        let y = f32_from_bits(parse_u32(args[2 * i + 1]));
        print(to_bits(pow32_module.pow32(x, y)));
    }}
}}
",
        imports()
    );
    compile(false, &entry)
});

/// - `list <type> <bits of x> <bits of y> …` prints the results of these pairs of the type;
/// - `grid <type>` those of all pairs of an 8-bit type, y first;
/// - `sweep <x> <mask> <stride> <y> <mask> <stride> <first> <count>` those of the pairs
///   `x + (i * stride & mask)` of `f32`, for i from `first` on, and the same for y.
///
/// Each result is five characters.
static WIDE: LazyLock<Module> = LazyLock::new(|| {
    let narrow = NARROW.iter().fold(String::new(), |mut out, (t, u, ..)| {
        let _ = writeln!(
            out,
            "    if t == \"{t}\" {{ return u32(to_bits({t}(pow32_module.pow32(f32({t}_from_bits({u}(x))), f32({t}_from_bits({u}(y))))))); }}"
        );
        out
    });
    let entry = format!(
        "{}
// A narrow type computes in `f32` and rounds the result once more.
fn show(t: str, x: tensor[u32; _], y: tensor[u32; _]) {{
    let bits = results(t, x, y);
    let n = len(bits);
    let groups = (expand(reshape(bits, n, 1), n, 5) >> [0_u32, 7, 14, 21, 28]) & 0x7F;
    print(from_utf8(reshape(u8(groups), 5 * n)));
}}
fn results(t: str, x: tensor[u32; _], y: tensor[u32; _]) -> tensor[u32; _] {{
{narrow}    to_bits(pow32_module.pow32(f32_from_bits(x), f32_from_bits(y)))
}}
fn counted(n: i64) -> tensor[u32; _] {{
    let mut out = u32(zeros(n));
    for i in 0..n {{ out[i] = u32(i); }}
    out
}}
fn main(args: list[str]) {{
    if args[0] == \"list\" {{
        let n = (len(args) - 2) / 2;
        let mut x = u32(zeros(n));
        let mut y = u32(zeros(n));
        for i in 0..n {{
            x[i] = parse_u32(args[2 * i + 2]);
            y[i] = parse_u32(args[2 * i + 3]);
        }}
        show(args[1], x, y);
    }} else if args[0] == \"grid\" {{
        let all = counted(65536);
        show(args[1], all >> 8, all & 255);
    }} else {{
        let offsets = counted({STEP});
        for i in 0..parse_i64(args[8]) / {STEP} {{
            let n = offsets + (parse_u32(args[7]) + u32(i * {STEP}));
            let x = parse_u32(args[1]) + (wrapping_mul(n, parse_u32(args[3])) & parse_u32(args[2]));
            let y = parse_u32(args[4]) + (wrapping_mul(n, parse_u32(args[6])) & parse_u32(args[5]));
            show(\"f32\", x, y);
        }}
    }}
}}
",
        imports()
    );
    compile(true, &entry)
});

fn wide(t: &str, pairs: &[(u32, u32)]) -> Vec<u32> {
    let mut args = ["list", t].map(str::to_owned).to_vec();
    args.extend(
        pairs
            .iter()
            .flat_map(|(x, y)| [x.to_string(), y.to_string()]),
    );
    let got = decode(&on_a_large_stack(|| run(&WIDE, &args)), pairs.len(), 5);
    assert_eq!(got.len(), pairs.len());
    got.into_iter().map(low32).collect()
}

fn scalar(pairs: &[(u32, u32)]) -> Vec<u32> {
    let args: Vec<String> = pairs
        .iter()
        .flat_map(|(x, y)| [x.to_string(), y.to_string()])
        .collect();
    let out = String::from_utf8(on_a_large_stack(|| run(&SCALAR, &args))).expect("numbers");
    out.lines().map(|l| l.parse().expect("a number")).collect()
}

/// A pair, for a message.
fn pair(x: u32, y: u32) -> String {
    format!("{:e} ** {:e}", f32::from_bits(x), f32::from_bits(y))
}

/// Pairs of a section, with the result and what else the line has.
fn lines(t: &str) -> Vec<((u32, u32), u32, Option<f64>)> {
    sections("pow")[t]
        .iter()
        .map(|line| {
            let part: Vec<&str> = line.split(' ').collect();
            let rest = part
                .get(3)
                .map(|r| r.parse::<f64>().expect("a number") / 65536.0);
            ((hex32(part[0]), hex32(part[1])), hex32(part[2]), rest)
        })
        .collect()
}

fn exact_power(x: u32, y: u32) -> exact64::Exact {
    let [x, y] = [x, y].map(|v| f64::from(f32::from_bits(v)));
    exact64::pow(x, y)
}

fn place(bits: u32) -> f64 {
    let size = f64::from(bits & 0x7FFF_FFFF);
    if bits >> 31 == 0 { size } else { -size }
}

#[test]
fn powers_at_the_reference_pairs() {
    let lines = lines("f32");
    let pairs: Vec<(u32, u32)> = lines.iter().map(|l| l.0).collect();
    let (mut worst, mut off) = (0.0_f64, 0);
    let got = wide("f32", &pairs);
    assert_eq!(got, scalar(&pairs), "the two forms differ");
    for ((p, want, rest), got) in lines.iter().zip(got) {
        let rest = rest.expect("a distance");
        // The integers of Rust agree with Python's.
        let size = want & 0x7FFF_FFFF;
        let bound = error32(size, exact_power(p.0, p.1));
        assert!(
            (bound - rest.abs()).abs() < 1e-4,
            "{}: {bound}",
            pair(p.0, p.1)
        );
        // An exact result has to be exact, and a tie even.
        let error = (place(got) - place(*want) - rest).abs();
        let decided = rest == 0.0 || rest.abs() == 0.5;
        assert!(
            got == *want || (!decided && error <= BOUND),
            "{} is {got:08x}, not {want:08x}",
            pair(p.0, p.1)
        );
        worst = worst.max(error);
        off += usize::from(got != *want);
    }
    println!(
        "{} pairs, {off} not the nearest, the largest error is {worst:.7}",
        pairs.len()
    );
    assert!(pairs.len() > 1000 && worst > 0.49);
    for t in ["f16", "bf16"] {
        let lines = self::lines(t);
        let pairs: Vec<(u32, u32)> = lines.iter().map(|l| l.0).collect();
        assert_eq!(pairs.len(), 400);
        for ((p, want, _), got) in lines.iter().zip(wide(t, &pairs)) {
            let got = one_nan(t, got);
            assert!(
                got == *want,
                "{t} {:04x} ** {:04x} is {got:04x}, not {want:04x}",
                p.0,
                p.1
            );
        }
    }
}

#[test]
fn powers_of_every_pair_of_8_bits() {
    for t in ["f8e4m3", "f8e5m2"] {
        let args = ["grid", t].map(str::to_owned);
        let got = decode(&on_a_large_stack(|| run(&WIDE, &args)), 1 << 16, 5);
        let want = &sections("pow")[t];
        assert!(got.len() == 1 << 16 && want.len() == 256);
        for (x, (row, want)) in got.chunks(256).zip(want).enumerate() {
            let row = row.iter().map(|v| one_nan(t, low32(*v)));
            let row: Vec<u8> = row.map(|v| u8::try_from(v).expect("8 bits")).collect();
            assert!(
                fnv1a(row.iter().copied()) == hex(want),
                "a {t} power of {x:02x} is wrong: {row:02x?}"
            );
        }
    }
}

/// The results that need no arithmetic, by C's Annex F and by hand. For `f32` too.
pub fn by_annex_f(x: f64, y: f64) -> Option<f64> {
    if y == 0.0 || x == 1.0 {
        return Some(1.0);
    }
    if x.is_nan() || y.is_nan() {
        return Some(f64::NAN);
    }
    if y.is_infinite() {
        return Some(match x.abs() {
            1.0 => 1.0,
            size if (size < 1.0) == (y < 0.0) => f64::INFINITY,
            _ => 0.0,
        });
    }
    let (whole, odd) = (is_whole(y), is_odd(y));
    if x == 0.0 || x.is_infinite() {
        let size = if (x == 0.0) == (y < 0.0) {
            f64::INFINITY
        } else {
            0.0
        };
        let negative = odd && x.is_sign_negative();
        return Some(if negative { -size } else { size });
    }
    (x < 0.0 && !whole).then_some(f64::NAN)
}

/// Every float from 2^53 on is whole and even.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn is_whole(y: f64) -> bool {
    y.abs() >= 9_007_199_254_740_992.0 || y as i64 as f64 == y
}

#[allow(clippy::cast_possible_truncation)]
pub fn is_odd(y: f64) -> bool {
    y.abs() < 9_007_199_254_740_992.0 && is_whole(y) && y as i64 % 2 != 0
}

#[test]
fn special_powers() {
    let mut values = vec![
        0.0,
        1.0,
        0.5,
        2.0,
        3.0,
        1.5,
        f32::INFINITY,
        f32::MAX,
        f32::from_bits(1),
        f32::from_bits(0x3F7F_FFFF), // the last below 1
        8_388_607.5,                 // the largest that isn't whole
        16_777_215.0,                // the largest odd number
        16_777_216.0,
        f32::from_bits(0x7FC0_0000),
        f32::from_bits(0x7F80_0001),
    ];
    values.extend(values.clone().iter().map(|v| -v));
    let bits: Vec<u32> = values.iter().map(|v| v.to_bits()).collect();
    let pairs: Vec<(u32, u32)> = bits
        .iter()
        .flat_map(|x| bits.iter().map(|y| (*x, *y)))
        .collect();
    let mut special = 0;
    for got in [wide("f32", &pairs), scalar(&pairs)] {
        assert_eq!(got.len(), pairs.len());
        for ((x, y), got) in pairs.iter().zip(got) {
            let (a, b) = (f32::from_bits(*x), f32::from_bits(*y));
            if let Some(want) = by_annex_f(f64::from(a), f64::from(b)) {
                #[allow(clippy::cast_possible_truncation)]
                let want = if want.is_nan() {
                    NAN
                } else {
                    (want as f32).to_bits()
                };
                special += 1;
                assert!(got == want, "{} is {got:08x}, not {want:08x}", pair(*x, *y));
            } else {
                // x isn't below 0 here unless y is whole.
                let odd = is_odd(f64::from(b));
                assert_eq!(got >> 31 == 1, a < 0.0 && odd, "{}", pair(*x, *y));
                let error = error32(got & 0x7FFF_FFFF, exact64::pow(f64::from(a), f64::from(b)));
                assert!(error <= BOUND, "{}: {error}", pair(*x, *y));
            }
        }
    }
    println!("{} pairs, {special} special results", pairs.len());
    assert!(special > 1000);
}

/// The size of `n 2^e` as an `f32`, for an odd n of at most 25 bits, by shifts alone: ties go to
/// even.
fn rounded(n: u64, e: i32) -> u32 {
    let top = 64 - n.leading_zeros() as i32 + e; // the size is below 2^top
    let last = (top - 24).max(-149);
    let drop = last - e;
    let m = if drop <= 0 {
        n << -drop
    } else {
        assert_eq!(drop, 1, "not a tie");
        let m = n >> 1;
        m + (m & 1)
    };
    // A mantissa with 24 bits adds 1 to the exponent field itself.
    low32(((last + 149) as u64) << 23) + low32(m)
}

/// Every pair whose exact result is the middle between two `f32`s. Of the powers of 2 that x can have
/// as a factor, only the smallest, 1 and the largest.
///
/// x^y with y = n / 2^k needs x = b^(2^k) times a power of 2, with b odd, and gives b^n times one. In
/// the normal range a middle has 25 bits, so n > 1 and b < 2^12.5. Below it the last bit
/// has to be 2^-150.
#[test]
fn every_tie_goes_to_even() {
    let (mut pairs, mut want) = (Vec::new(), Vec::new());
    let mut add = |b: u64, k: u32, a: i32, n: u32| {
        // x = (b 2^a)^(2^k), y = n / 2^k
        let (root, result) = (b.pow(1 << k), b.pow(n));
        #[allow(clippy::cast_precision_loss)]
        let x = root as f64 * 2.0_f64.powi(a << k);
        #[allow(clippy::cast_possible_truncation)]
        let x = x as f32;
        let y = n as f32 / (1 << k) as f32;
        for (x, sign) in [(x, 0), (-x, n << 31)] {
            if x > 0.0 || k == 0 {
                pairs.push((x.to_bits(), y.to_bits()));
                want.push(sign | rounded(result, a * n as i32));
            }
        }
    };
    let mut kinds = [0; 2];
    for b in (3..5794_u64).step_by(2) {
        for k in 0..4 {
            let small = |v: Option<u64>, bits: u32| v.is_some_and(|v| v < 1 << bits);
            if !small(b.checked_pow(1 << k), 24) {
                continue;
            }
            for n in (1..=150_u32).filter(|n| k == 0 || n % 2 == 1) {
                let Some(result) = b.checked_pow(n).filter(|r| *r < 1 << 25) else {
                    break;
                };
                if result >= 1 << 24 {
                    kinds[0] += 1;
                    // x and the result are normal numbers from the smallest a to the largest one.
                    // At the ends y ln x is large, and so is its error.
                    let times = n as i32;
                    let digits = 64 - b.pow(1 << k).leading_zeros() as i32;
                    let smallest = (-126 >> k).max((-126 - 24) / times);
                    let largest = ((128 - digits) >> k).min((128 - 25) / times);
                    for a in [smallest, 0, largest] {
                        add(b, k, a, n);
                    }
                } else if n > 1 && 150 % n == 0 {
                    // b^n 2^-150, which lies below the normal range
                    let a = -150 / n as i32;
                    let digits = 64 - b.pow(1 << k).leading_zeros() as i32;
                    if (a << k) + digits > -126 && digits <= 24 {
                        kinds[1] += 1;
                        add(b, k, a, n);
                    }
                }
            }
        }
    }
    println!("{} pairs, from {kinds:?} of each kind", pairs.len());
    assert!(kinds[0] > 800 && kinds[1] > 2000);
    for ((p, want), got) in pairs.iter().zip(&want).zip(wide("f32", &pairs)) {
        assert!(
            got == *want,
            "{} is {got:08x}, not {want:08x}",
            pair(p.0, p.1)
        );
    }
}

/// Pairs spread evenly over a rectangle of patterns: where it starts and how large it is, for x and y.
const RECTANGLES: &[(u32, u32, u32, u32)] = &[
    (0x3F00_0000, 24, 0x3F00_0000, 26), // x from 1/2 to 2, y from 1/2 to 128
    (0x3F00_0000, 24, 0xBF00_0000, 26), // the same with y below 0
    (0x0080_0000, 30, 0x3C80_0000, 25), // x up to 4, y from 1/64 to 1
    (0x3F70_0000, 21, 0x4300_0000, 25), // x from 0.94 to 1.25, y from 128 to 2048
    (0x0000_0000, 23, 0x3F00_0000, 23), // x below the normal range, y from 1/2 to 1
];

/// The largest error in a sweep, its pair, and how many results aren't the nearest. Call it on a
/// large stack.
fn sweep(rectangle: (u32, u32, u32, u32), first: u32, count: usize) -> (f64, (u32, u32), usize) {
    let (x0, x_bits, y0, y_bits) = rectangle;
    // Odd strides reach every pattern, and these two are far from a simple ratio.
    let (x_stride, y_stride) = (0x9E37_79B1_u32, 0x85EB_CA77_u32);
    let mask = |bits: u32| (1_u32 << bits) - 1;
    let start =
        |v: u32, bits: u32, stride: u32| move |n: u32| v + (n.wrapping_mul(stride) & mask(bits));
    let (x, y) = (start(x0, x_bits, x_stride), start(y0, y_bits, y_stride));
    let args = [x0, mask(x_bits), x_stride, y0, mask(y_bits), y_stride].map(|v| v.to_string());
    let mut all = vec!["sweep".to_owned()];
    all.extend(args);
    all.extend([first.to_string(), count.to_string()]);
    let got = decode(&run(&WIDE, &all), STEP, 5);
    assert_eq!(got.len(), count);
    let (mut worst, mut off) = ((0.0, (0, 0)), 0);
    for (i, got) in got.into_iter().enumerate() {
        let n = first + u32::try_from(i).expect("a short sweep");
        let p = (x(n), y(n));
        let (a, b) = (f32::from_bits(p.0), f32::from_bits(p.1));
        if a == 0.0 {
            continue;
        }
        let error = error32(low32(got), exact64::pow(f64::from(a), f64::from(b)));
        assert!(error <= BOUND, "{}: {error}", pair(p.0, p.1));
        off += usize::from(error > 0.5);
        if error > worst.0 {
            worst = (error, p);
        }
    }
    (worst.0, worst.1, off)
}

#[test]
fn a_sweep_over_powers() {
    let long = std::env::var("EFE_MATH_SWEEP").ok();
    let long = long
        .as_ref()
        .and_then(|items| items.split(',').find_map(|i| i.strip_prefix("pow:")));
    for r in RECTANGLES {
        let (worst, p, off) = if let Some(millions) = long {
            let blocks = millions.parse::<usize>().expect("millions");
            let all = in_parallel(blocks, |i| sweep(*r, low32(i as u64) << 20, 1 << 20));
            let off = all.iter().map(|s| s.2).sum();
            let worst = all
                .into_iter()
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .expect("a block");
            (worst.0, worst.1, off)
        } else {
            on_a_large_stack(|| sweep(*r, 0, 4 * STEP))
        };
        println!(
            "{r:x?}: {off} not the nearest, the largest error is {worst:.7}, {}",
            pair(p.0, p.1)
        );
        assert!(worst > 0.49);
    }
}

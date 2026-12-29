//! Bounds around exact results for `f64` arguments, from integers alone, and the error of a
//! computed result. As in `exact.rs`, a unit is 2^-120 and every step rounds down.

use super::exact::{FACTORIALS, HALF_PI, LN2, ODDS, ONE, mul, series};

/// The one NaN that the functions return, as bits.
pub const NAN: u64 = 0x7FF8_0000_0000_0000;
pub const INFINITY: u64 = 0x7FF0_0000_0000_0000;
const SIGN: u64 = 1 << 63;
/// The bits of 2^-40. Below it a first term is enough.
const TINY: u64 = (1023 - 40) << 52;

/// What is known about an exact result.
#[derive(Debug, Clone, Copy)]
pub enum Exact {
    /// It is this number, as bits, or rounds to it from very far away.
    Is(u64),
    /// Its size is from `low` to `low + above` units, times 2^`e`.
    Near {
        negative: bool,
        low: u128,
        above: u128,
        e: i32,
    },
}

/// What a type's floats look like: the bits of a mantissa, the exponents of the smallest number
/// and of the first power of 2 that is too large.
struct Format {
    digits: i32,
    smallest: i32,
    end: i32,
}

/// 2^e, by its bits: what `powi` gives may differ from one system to another.
pub fn two(e: i32) -> f64 {
    assert!((-1022..=1023).contains(&e), "2^{e} isn't a normal `f64`");
    f64::from_bits(((e + 1023) as u64) << 52)
}

/// How far `got` is from the exact result, in steps between `f64`s there. At most: the width of
/// the bounds is added.
pub fn error(got: u64, exact: Exact) -> f64 {
    let format = Format {
        digits: 53,
        smallest: -1074,
        end: 1024,
    };
    error_in(&format, got, exact)
}

/// The same for an `f32` and in steps between `f32`s. `Exact::Is` holds an `f64` here too.
pub fn error32(got: u32, exact: Exact) -> f64 {
    let format = Format {
        digits: 24,
        smallest: -149,
        end: 128,
    };
    error_in(&format, f64::from(f32::from_bits(got)).to_bits(), exact)
}

fn error_in(format: &Format, got: u64, exact: Exact) -> f64 {
    let (negative, low, above, e) = match exact {
        Exact::Is(bits) => {
            let same =
                got == bits || (f64::from_bits(got).is_nan() && f64::from_bits(bits).is_nan());
            return if same { 0.0 } else { f64::INFINITY };
        }
        Exact::Near {
            negative,
            low,
            above,
            e,
        } => (negative, low, above, e),
    };
    let size = got & !SIGN;
    if size > INFINITY || (got & SIGN != 0) != negative || low == 0 {
        return f64::INFINITY;
    }
    // The exponents of a unit, of the exact result's last bit, and of `got`'s.
    let unit = e - 120;
    let top = 128 - low.leading_zeros() as i32 + unit;
    if top > format.end {
        return if size == INFINITY { 0.0 } else { f64::INFINITY };
    }
    let step = (top - format.digits).max(format.smallest) - unit;
    let (m, last) = if size == INFINITY {
        (1, format.end) // it stands for the first power of 2 beyond the range
    } else {
        parts(size)
    };
    let shift = last - unit;
    let value = match shift {
        _ if m == 0 => 0,
        0.. if shift < m.leading_zeros() as i32 => m << shift,
        -127..0 => m >> -shift,
        _ => return f64::INFINITY,
    };
    let off = value.abs_diff(low) + above;
    #[allow(clippy::cast_precision_loss)]
    let off = off as f64;
    // `step` can be above 1023: e^-746 has a unit of 2^-1197, and an `f32` a last bit of 2^-149.
    let half = step / 2;
    off / two(half) / two(step - half)
}

/// The size of the `f32` nearest to an exact result. A middle between the bounds counts as the
/// exact result, and the even neighbour is taken: the bounds are 2^-79 of the result apart or less.
pub fn nearest32(exact: Exact) -> u32 {
    let (low, above, e) = match exact {
        #[allow(clippy::cast_possible_truncation)]
        Exact::Is(bits) => return (f64::from_bits(bits) as f32).to_bits(),
        Exact::Near { low, above, e, .. } => (low, above, e),
    };
    let unit = e - 120;
    let top = 128 - low.leading_zeros() as i32 + unit;
    let step = (top - 24).max(-149);
    if top > 128 {
        return 0x7F80_0000;
    }
    let drop = step - unit;
    if drop > 126 {
        return 0; // `low` is below 2^122, so this is far below half of the smallest `f32`
    }
    let (q, rest, half) = (low >> drop, low & ((1 << drop) - 1), 1 << (drop - 1));
    let up = if rest > half {
        1
    } else if rest + above < half {
        0
    } else {
        q & 1
    };
    // A mantissa with 24 bits adds 1 to the exponent field itself.
    (((step + 149) as u32) << 23) + (q + up) as u32
}

/// The size of a finite `f64` as (mantissa, exponent): `m * 2^e`.
fn parts(bits: u64) -> (u128, i32) {
    let (e, m) = ((bits >> 52 & 0x7FF) as i32, bits & 0xF_FFFF_FFFF_FFFF);
    if e == 0 {
        (u128::from(m), -1074)
    } else {
        (u128::from(m | 1 << 52), e - 1075)
    }
}

/// The size of `bits` in units, as (v, e) with v from 2^119 to 2^120: it is v 2^(e - 120).
fn large(bits: u64) -> (u128, i32) {
    let (m, e) = parts(bits);
    let shift = m.leading_zeros() - 8;
    (m << shift, e + 120 - shift as i32)
}

/// e^x for x = m 2^e, or for minus that, as (v, k): the result is from v to v + 2^12 units,
/// times 2^k. x is below 750.
///
/// As `power` in `exact.rs`. x itself can be too large for units in 128 bits, but r isn't. So the
/// subtraction is done modulo 2^128. In units, r can be low by up to k + 1 <= 1078, plus 1 for a
/// bit of x below a unit. So s = r / 64 is low by up to 18, and with the series 26. Six squarings
/// make that less than 64 * 2 * (26 + 1) < 2^12.
fn power(m: u128, e: i32, negative: bool) -> (u128, i32) {
    let shift = e + 120;
    let size = match shift {
        0..128 => m << shift,
        -127..0 => m >> -shift,
        _ => 0, // below a unit
    };
    #[allow(clippy::cast_precision_loss)]
    let about = m as f64 * two(e.max(-200)) / std::f64::consts::LN_2;
    #[allow(clippy::cast_possible_truncation)]
    let mut k = about as i32;
    let multiple = |k: i32| LN2.wrapping_mul(u128::from(k.unsigned_abs()));
    // The estimate of k can be off by one where r is next to 0 or ln 2.
    let mut r = size.wrapping_sub(multiple(k));
    if r > u128::MAX / 2 {
        k -= 1;
        r = r.wrapping_add(LN2);
    } else if r >= LN2 {
        k += 1;
        r -= LN2;
    }
    if negative {
        r = LN2 - r;
        k = -k - 1;
        r = r.saturating_sub(1);
    } else {
        r = r.saturating_sub(k as u128);
    }
    let mut v = series(&FACTORIALS[..18], r >> 6);
    for _ in 0..6 {
        v = mul(v, v);
    }
    (v, k)
}

/// e^x.
pub fn exp(bits: u64) -> Exact {
    let x = f64::from_bits(bits);
    if x.is_nan() {
        return Exact::Is(NAN);
    }
    // e^710 > 2^1024 and e^-746 < 2^-1075, half of the smallest f64.
    if x >= 710.0 {
        return Exact::Is(INFINITY);
    }
    if x <= -746.0 {
        return Exact::Is(0);
    }
    let (m, e) = parts(bits & !SIGN);
    let (low, e) = power(m, e, x < 0.0);
    Exact::Near {
        negative: false,
        low,
        above: 1 << 12,
        e,
    }
}

/// ln x, as `log` in `exact.rs`: k ln 2 + ln m, where m = a / b is from 0.707 to 1.415.
///
/// The size of ln m is 2 `long` S. Here z = |m - 1| / (m + 1), at most 0.172, has its first bit at
/// the top: `long` is z in units of its own scale, and is up to 2 `ONE`. S is 1 + z^2/3 + z^4/5 + …,
/// at most 1.0101. How far below the exact value each can be, in units:
///
/// - z itself up to 1.25, a quarter of it from `long`, and so z^2 up to 2 * 0.172 * 1.25 + 1 < 1.5;
/// - S up to 1 for its first product, 0.36 * 1.5 for the 1.5 in z^2, and under 0.1 for the rest:
///   under 1.7. Its first coefficient is exact;
/// - `long` up to 1. Times S it is low by up to 2 * 1.7 + 1.0101 + 1 < 5.5, and twice that is 11.
///
/// So for k = 0 the size is low by under 11 units of the scale of `long`. k ln 2 can be too large for 128 bits, so where k
/// isn't 0 the unit is 2^-116. There 11 units of `long` are under 1, each of the two parts is low by 1 more, and
/// k ln 2 by up to |k| for `LN2`.
pub fn log(bits: u64) -> Exact {
    if bits & !SIGN == 0 {
        return Exact::Is(SIGN | INFINITY);
    }
    if bits > INFINITY {
        return Exact::Is(NAN);
    }
    if bits == INFINITY {
        return Exact::Is(INFINITY);
    }
    let (m, e) = parts(bits);
    let shift = m.leading_zeros() - 75;
    let a = m << shift;
    let (b, k) = if a < 0x16_A09E_667F_3BCD {
        (1 << 52, e - shift as i32 + 52)
    } else {
        (1 << 53, e - shift as i32 + 53)
    };
    if a == b && k == 0 {
        return Exact::Is(0);
    }
    // The difference keeps its first bit at the top, so that a tiny logarithm is as precise.
    let (difference, down) = (a.abs_diff(b), a + b);
    let zeros = (difference | 1).leading_zeros(); // it is 0 for a power of 2
    let up = difference << zeros;
    let long = ((up / down) << 46) + ((up % down) << 46) / down;
    let z = long >> (zeros - 74);
    let long = 2 * mul(long, series(&ODDS, mul(z, z)));
    if k == 0 {
        return Exact::Near {
            negative: a < b,
            low: long,
            above: 11,
            e: 74 - zeros as i32,
        };
    }
    let size = long >> (zeros - 74);
    let turns = u128::from(k.unsigned_abs());
    let whole = turns * (LN2 >> 4);
    let low = if (k > 0) == (a >= b) {
        whole + (size >> 4)
    } else {
        whole - (size >> 4) - 2
    };
    Exact::Near {
        negative: k < 0,
        low,
        above: turns + 4,
        e: 4,
    }
}

/// The bits of 1 / (2 pi) after the point, 64 in each word, below 128 zeros.
const TURN: [u64; 23] = [
    0,
    0,
    0x28BE_60DB_9391_054A,
    0x7F09_D5F4_7D4D_3770,
    0x36D8_A566_4F10_E410,
    0x7F94_58EA_F7AE_F158,
    0x6DC9_1B8E_9093_74B8,
    0x0192_4BBA_8274_6487,
    0x3F87_7AC7_2C4A_69CF,
    0xBA20_8D7D_4BAE_D121,
    0x3A67_1C09_AD17_DF90,
    0x4E64_758E_60D4_CE7D,
    0x2721_17E2_EF7E_4A0E,
    0xC7FE_25FF_F781_6603,
    0xFBCB_C462_D682_9B47,
    0xDB4D_9FB3_C9F2_C26D,
    0xD3D1_8FD9_A797_FA8B,
    0x5D49_EEB1_FAF9_7C5E,
    0xCF41_CE7D_E294_A4BA,
    0x9AFE_D7EC_47E3_5742,
    0x1580_CC11_BF1E_DAEA,
    0xFC33_EF08_26BD_0D87,
    0x6A78_E458_57B9_86C2,
];

/// The sine of a size for `quarter` 0, and its cosine for 1. The size is from 2^-40 on and
/// finite.
///
/// As `wave` in `exact.rs`, with 256 bits of 1 / (2 pi). F, what is left of the quarter, is
/// 1 - F where that is smaller, and is kept as a number of 128 bits times 2^-zeros. So a tiny F
/// is as precise as any other. In units, t = F pi/2 is low by under 6 before the shift.
fn wave(bits: u64, quarter: u64) -> Exact {
    let (m, e) = parts(bits);
    let from = usize::try_from(e + 128).expect("not below 2^-40");
    let (j, k) = (from / 64, from % 64);
    let mut product = [0_u64; 4];
    let mut carry = 0;
    for i in (0..4).rev() {
        let two = u128::from(TURN[j + i]) << 64 | u128::from(TURN[j + i + 1]);
        let sum = m * (two << k >> 64) + carry;
        product[i] = sum as u64;
        carry = sum >> 64;
    }
    let pair = |i: usize| u128::from(product[i]) << 64 | u128::from(product[i + 1]);
    let quarter = (product[0] >> 62) + quarter;
    let (mut high, mut low) = (pair(0) << 2 | u128::from(product[2] >> 62), pair(2) << 2);
    let mirrored = high >> 127 == 1;
    if mirrored {
        low = (!low).wrapping_add(1);
        high = (!high).wrapping_add(u128::from(low == 0));
    }
    let zeros = high.leading_zeros();
    assert!((1..100).contains(&zeros), "an angle too near to pi/2 k");
    let f = high << zeros | low >> (128 - zeros);
    let long = mul(f >> 8, HALF_PI);
    let t = long >> zeros;
    let z = mul(t, t);
    let odd = usize::from((quarter & 1 == 1) == mirrored);
    let sum = (0..16)
        .rev()
        .fold(0, |sum, n| FACTORIALS[2 * n + odd] - mul(z, sum));
    let (v, e) = if odd == 1 {
        (mul(long, sum), -(zeros as i32))
    } else {
        (sum, 0)
    };
    // Off by under 6 + 1.58 * 13 + 1 < 40 either way.
    Exact::Near {
        negative: quarter & 2 == 2,
        low: v - 40,
        above: 80,
        e,
    }
}

/// `exact` for a positive argument, with the sign of `bits`: for sin and tanh.
fn with_sign(exact: Exact, bits: u64) -> Exact {
    match exact {
        Exact::Is(v) => Exact::Is(v ^ bits & SIGN),
        Exact::Near {
            negative,
            low,
            above,
            e,
        } => Exact::Near {
            negative: negative ^ (bits & SIGN != 0),
            low,
            above,
            e,
        },
    }
}

/// A size below 2^-40, less up to 2^-80 of it.
fn nearly(size: u64) -> Exact {
    let (v, e) = large(size);
    let less = (v >> 80) + 1;
    Exact::Near {
        negative: false,
        low: v - less,
        above: less,
        e,
    }
}

/// sin x.
pub fn sin(bits: u64) -> Exact {
    let size = bits & !SIGN;
    let exact = match size {
        INFINITY.. => return Exact::Is(NAN),
        0 => Exact::Is(0),
        1..TINY => nearly(size), // x - x^3/6
        _ => wave(size, 0),
    };
    with_sign(exact, bits)
}

/// cos x.
pub fn cos(bits: u64) -> Exact {
    let size = bits & !SIGN;
    match size {
        INFINITY.. => Exact::Is(NAN),
        0 => Exact::Is(1.0_f64.to_bits()),
        1..TINY => Exact::Near {
            negative: false,
            low: ONE - (1 << 39), // 1 - x^2/2
            above: 1 << 39,
            e: 0,
        },
        _ => wave(size, 1),
    }
}

/// tanh x = (E - 1) / (E + 1), with E = e^(2 |x|), as in `exact.rs`.
pub fn tanh(bits: u64) -> Exact {
    let size = bits & !SIGN;
    let exact = match f64::from_bits(size) {
        x if x.is_nan() => return Exact::Is(NAN),
        0.0 => Exact::Is(0),
        _ if size < TINY => nearly(size), // x - x^3/3
        // 1 - tanh 40 < 2 e^-80 < 2^-114
        x if x >= 40.0 => Exact::Near {
            negative: false,
            low: ONE - (1 << 6),
            above: 1 << 6,
            e: 0,
        },
        _ => {
            let (m, e) = parts(size);
            let (v, k) = power(m, e + 1, false);
            let one = ONE >> k;
            let (mut rest, below) = (v - one, v + one);
            let mut q = 0;
            for _ in 0..120 {
                rest <<= 1;
                q <<= 1;
                if rest >= below {
                    rest -= below;
                    q |= 1;
                }
            }
            Exact::Near {
                negative: false,
                low: q,
                above: 1 << 12,
                e: 0,
            }
        }
    };
    with_sign(exact, bits)
}

/// The size of x^y for two finite numbers that aren't 0, for `f32` too.
///
/// ln |x| is low by at most 2^-98 of itself: by `log` it is under 2^-103, 1,078 units of 2^114 or
/// more for k = 1,074, and 11 units of 2^119 or more for k = 0. Its product with the 53 bits of
/// y is cut to a multiple of 2^64 units, which it has 2^40 of or more. So y ln |x|, which is
/// at most 750, is off by less than 2^-88 or 2^-30 units of 2^-120. The result is then off by less than
/// 2^-86 of itself, 2^35 units.
pub fn pow(x: f64, y: f64) -> Exact {
    let Exact::Near {
        negative, low, e, ..
    } = log(x.abs().to_bits())
    else {
        return Exact::Is(1.0_f64.to_bits()); // ln 1 = 0
    };
    let (m, last) = parts(y.abs().to_bits());
    let zeros = m.leading_zeros() - 75;
    let (m, last) = (m << zeros, last - zeros as i32);
    let m = m * (low >> 64) + ((m * (low & u128::from(u64::MAX))) >> 64);
    let last = last + e - 120 + 64;
    #[allow(clippy::cast_precision_loss)]
    let size = m as f64 * two(last.clamp(-1000, 900));
    let negative = negative != (y < 0.0);
    // e^710 > 2^1024 and e^-746 < 2^-1075, half of the smallest f64.
    if size > if negative { 746.0 } else { 710.0 } {
        return Exact::Is(if negative { 0 } else { INFINITY });
    }
    let (v, e) = power(m, last, negative);
    Exact::Near {
        negative: false,
        low: v - (1 << 40),
        above: 1 << 41,
        e,
    }
}

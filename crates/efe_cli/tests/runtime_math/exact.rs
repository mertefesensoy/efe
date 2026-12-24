//! Correctly rounded `f32` results from integers alone, fast enough for all 2^32
//! arguments. It shares only the digits of ln 2 and pi with the Efe functions, and little with
//! `runtime/math/reference/exact.py`, which decides what this leaves open.
//!
//! A number is a multiple of one *unit*, 2^-120, in a `u128`. Every step rounds down, so a
//! result is a lower bound. Each function adds how far below the exact value it can be,
//! which gives an upper bound. If both round to the same `f32`, it is the right one.

/// 1, in units of 2^-120.
pub const ONE: u128 = 1 << 120;

/// ln 2, rounded down: the exact value is less than one unit above it.
pub const LN2: u128 = 0xB1_7217_F7D1_CF79_ABC9_E3B3_9803_F2F6;

/// The one NaN that the functions return, as bits.
pub const NAN: u32 = 0x7FC0_0000;
const INFINITY: u32 = 0x7F80_0000;
const SIGN: u32 = 1 << 31;

/// What the integers say about one argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    /// The bits of the correctly rounded result, or `None` where the two bounds round
    /// apart.
    pub bits: Option<u32>,
    /// The exact result is within 2^-25 of a step of the middle between two `f32`s, which
    /// happens for about one argument in 2^24: a hard case.
    pub hard: bool,
}

impl Verdict {
    /// The same on the negative of the exact result, if `negative`.
    fn signed(self, negative: bool) -> Self {
        Verdict {
            bits: self.bits.map(|b| b ^ if negative { SIGN } else { 0 }),
            ..self
        }
    }
}

const fn sure(bits: u32) -> Verdict {
    Verdict {
        bits: Some(bits),
        hard: false,
    }
}

const UNDECIDED: Verdict = Verdict {
    bits: None,
    hard: true,
};

/// `a * b`, rounded down. The product must be below 2^128 units.
pub fn mul(a: u128, b: u128) -> u128 {
    const LOW: u128 = u64::MAX as u128;
    let (a1, a0, b1, b0) = (a >> 64, a & LOW, b >> 64, b & LOW);
    let (ll, lh, hl, hh) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    let mid = (ll >> 64) + (lh & LOW) + (hl & LOW);
    let high = hh + (lh >> 64) + (hl >> 64) + (mid >> 64);
    let low = (mid << 64) | (ll & LOW);
    debug_assert!(high >> 120 == 0);
    (high << 8) | (low >> 120)
}

/// `v` units times 2^`e`, for `v > 0`: the `f32` nearest to it, ties to even, and
/// whether it is within 2^-25 of a step of the middle between two.
fn round(v: u128, e: i32) -> (u32, bool) {
    let size = 128 - v.leading_zeros() as i32;
    let scale = e - 120;
    // The exponent of the last bit kept, no lower than the smallest subnormal's.
    let last = (size + scale - 24).max(-149);
    let drop = u32::try_from(last - scale).expect("more bits than an f32");
    if drop > 127 {
        return (0, false);
    }
    let (q, rest) = (v >> drop, v & ((1 << drop) - 1));
    let half = 1_u128 << (drop - 1);
    let up = u128::from(rest > half || (rest == half && q & 1 == 1));
    let code = (u128::from((last + 149).unsigned_abs()) << 23) + q + up;
    let code = u32::try_from(code).map_or(INFINITY, |c| c.min(INFINITY));
    (code, rest.abs_diff(half) < half >> 24)
}

/// The verdict on a value from `low` to `low + above` units, times 2^`e`.
fn between(low: u128, above: u128, e: i32) -> Verdict {
    if low == 0 {
        return UNDECIDED;
    }
    let ((a, near_a), (b, near_b)) = (round(low, e), round(low + above, e));
    Verdict {
        bits: (a == b).then_some(a),
        hard: near_a || near_b,
    }
}

/// The size of a finite `f32` as (mantissa, exponent): `m * 2^e`.
fn parts(bits: u32) -> (u32, i32) {
    let (e, m) = ((bits >> 23 & 0xFF) as i32, bits & 0x7F_FFFF);
    if e == 0 {
        (m, -149)
    } else {
        (m | 1 << 23, e - 150)
    }
}

/// 1, 1/1!, 1/2! and so on, rounded down.
pub const FACTORIALS: [u128; 32] = {
    let mut t = [ONE; 32];
    let (mut n, mut f) = (1, 1_u128);
    while n < 32 {
        f *= n as u128;
        t[n] = ONE / f;
        n += 1;
    }
    t
};

/// 1, 1/3, 1/5 and so on, rounded down.
pub const ODDS: [u128; 25] = {
    let mut t = [ONE; 25];
    let mut n = 1;
    while n < 25 {
        t[n] = ONE / (2 * n as u128 + 1);
        n += 1;
    }
    t
};

/// `c[0] + c[1] x + c[2] x^2 + …`, for `x` below 1.
pub fn series(c: &[u128], x: u128) -> u128 {
    c.iter().rev().fold(0, |sum, c| c + mul(sum, x))
}

/// e^x for x = `size` units, or for minus that, as (v, k): the result is from v to v + 2^11
/// units, times 2^k. `size` is up to 104 times `ONE`.
///
/// For x >= 0 it is 2^k e^r with r = x - k ln 2, and for x < 0 it is 2^-k e^r with
/// r = k ln 2 - |x|, where r is from 0 to ln 2. Then e^r = (e^s)^64 with s = r / 64.
///
/// How far below the exact value each step can be, in units: r up to k <= 151, because of
/// `LN2`, so s up to 151/64 + 1 < 4. The series loses up to 1 for each coefficient, 1 for
/// each product, and under 1 for what follows its 18 terms, since s < 0.011. All but the
/// last coefficient and product are multiplied by s again, so with the 4 it is under 8.
/// A squaring doubles that, times the value, and loses 1 more: six of them turn 8 into
/// less than 64 e^r (8 + 1) <= 1152.
fn power(size: u128, negative: bool) -> Option<(u128, i32)> {
    let whole = size / LN2;
    let k = i32::try_from(whole).expect("at most 150");
    let (r, k) = if negative {
        ((whole + 1) * LN2 - size, -k - 1)
    } else {
        // `LN2` is low, so this r is up to k units high: take them off.
        ((size - whole * LN2).checked_sub(whole)?, k)
    };
    let mut v = series(&FACTORIALS[..18], r >> 6);
    for _ in 0..6 {
        v = mul(v, v);
    }
    Some((v, k))
}

/// e^x.
pub fn exp(bits: u32) -> Verdict {
    let x = f32::from_bits(bits);
    if x.is_nan() {
        return sure(NAN);
    }
    // e^89 > 2^128 and e^-104 < 2^-150, half of the smallest f32.
    if x >= 89.0 {
        return sure(INFINITY);
    }
    if x <= -104.0 {
        return sure(0);
    }
    let (m, e) = parts(bits);
    // Up to 2^-26 in size the result is 1: the middles next to it are 2^-25 below and
    // 2^-24 above.
    if e + 24 <= -26 {
        return sure(1.0_f32.to_bits());
    }
    let Some((v, k)) = power(u128::from(m) << (120 + e), x < 0.0) else {
        return UNDECIDED;
    };
    between(v, 1 << 11, k)
}

/// ln x = k ln 2 + ln m, with x = 2^k m and m from 0.707 to 1.415. With z = |m - 1| / (m + 1),
/// which is at most 0.172, ln m is 2 (z + z^3/3 + z^5/5 + …), or minus that for m < 1.
///
/// How far below the exact value each step can be, in units: z up to 1 and z^2 up to 2. The
/// series in z^2 < 0.03 loses 1 for its first coefficient, 1 for its first product, under
/// 0.2 for the others and for the 2 in z^2, and far under 1 for what follows its 25 terms:
/// under 3, and its value is below 1.02. So z times it loses under 0.172 * 3 + 1.02 + 1 < 3, and
/// twice that is under 6. `LN2` adds up to |k| <= 150.
pub fn log(bits: u32) -> Verdict {
    if bits & !SIGN == 0 {
        return sure(SIGN | INFINITY);
    }
    if bits > INFINITY {
        return sure(NAN);
    }
    if bits == INFINITY {
        return sure(INFINITY);
    }
    // x = a / b * 2^k, with b a power of 2 and a / b = m
    let (m, e) = parts(bits);
    let shift = m.leading_zeros() - 8;
    let a = m << shift;
    let (b, k) = if a < 11_863_283 {
        (1 << 23, e - shift as i32 + 23)
    } else {
        (1 << 24, e - shift as i32 + 24)
    };
    if a == b && k == 0 {
        return sure(0);
    }
    // z, rounded down, in two steps because 24 + 120 bits don't fit.
    let (up, down) = (u128::from(a.abs_diff(b)) << 100, u128::from(a + b));
    let z = ((up / down) << 20) + ((up % down) << 20) / down;
    let size = 2 * mul(z, series(&ODDS, mul(z, z)));
    let turns = u128::from(k.unsigned_abs());
    let whole = turns * LN2;
    // The sign, and a lower bound of the size. The upper bound is `turns + 6` more.
    let positive = k > 0 || (k == 0 && a > b);
    let low = if k == 0 {
        size
    } else if (k > 0) == (a >= b) {
        whole + size
    } else {
        // Opposite signs, and `whole` is the larger one. `size` may lack 6, so the difference
        // may be 6 too high.
        whole - size - 6
    };
    between(low, turns + 6, 0).signed(!positive)
}

/// pi / 2, rounded down.
pub const HALF_PI: u128 = 0x0192_1FB5_4442_D184_6989_8CC5_1701_B839;

/// The bits of 1 / (2 pi) after the point, 64 in each word, below 64 zeros.
const TURN: [u64; 6] = [
    0,
    0x28BE_60DB_9391_054A,
    0x7F09_D5F4_7D4D_3770,
    0x36D8_A566_4F10_E410,
    0x7F94_58EA_F7AE_F158,
    0x6DC9_1B8E_9093_74B8,
];

/// The sine of |x| for `quarter` 0, and its cosine for 1. |x| is from 2^-12 on and finite.
///
/// |x| / (2 pi) = m 2^e / (2 pi). Of the 192 bits of 1 / (2 pi) that matter, m times them
/// gives the fraction of the turn, too low by less than m 2^-192. Its first two bits are the
/// quarter, and F, the next ones, is what is left of it, too low by up to 1 unit.
///
/// If F is above a half, 1 - F replaces it, and sine and cosine change places. So the angle
/// t = F pi/2 is at most pi/4. In units it may be low by 2 * 1.58 for F and by 2 for the
/// product, so by under 6, and z = t^2 < 0.617 by under 6 * 1.58 + 1 < 11.
///
/// Both series are c0 - z (c1 - z (c2 - …)). A step is off by up to 1 for the coefficient and
/// 1 for the product, either way, and passes 0.617 of the error on: under 2 / 0.383 < 6. The
/// error of z counts at most half: under 6. The terms from z^16 on are below 1 unit. So the
/// cosine is off by under 13 units, and the sine, t times such a series, by under 13 + 6 + 1.
fn wave(bits: u32, quarter: u64) -> Verdict {
    let (m, e) = parts(bits & !SIGN);
    let from = usize::try_from(e + 64).expect("not below 2^-12");
    let (j, k) = (from / 64, from % 64);
    let word = |i: usize| {
        let two = u128::from(TURN[i]) << 64 | u128::from(TURN[i + 1]);
        two << k >> 64
    };
    // m times three words, without what is 2^192 or more
    let m = u128::from(m);
    let low = m * word(j + 2);
    let middle = m * word(j + 1) + (low >> 64);
    let high = (m * word(j) + (middle >> 64)) as u64;
    let quarter = (high >> 62) + quarter;
    let turn = u128::from(high) << 64 | (middle & u128::from(u64::MAX));
    let f = turn << 2 >> 8;
    let mirrored = f > ONE / 2;
    let t = mul(if mirrored { ONE - f - 2 } else { f }, HALF_PI);
    let z = mul(t, t);
    let odd = usize::from((quarter & 1 == 1) == mirrored);
    let sum = (0..16)
        .rev()
        .fold(0, |sum, n| FACTORIALS[2 * n + odd] - mul(z, sum));
    let v = if odd == 1 { mul(t, sum) } else { sum };
    let Some(low) = v.checked_sub(32) else {
        return UNDECIDED;
    };
    between(low, 64, 0).signed(quarter & 2 == 2)
}

/// sin x.
pub fn sin(bits: u32) -> Verdict {
    let size = bits & !SIGN;
    if size >= INFINITY {
        return sure(NAN);
    }
    // Below 2^-12 it is x: x^2 / 6 is under 2^-26, and the middles next to x are at least
    // 2^-25 of it away.
    if size < 0x3980_0000 {
        return sure(bits);
    }
    wave(size, 0).signed(bits & SIGN != 0)
}

/// cos x.
pub fn cos(bits: u32) -> Verdict {
    let size = bits & !SIGN;
    if size >= INFINITY {
        return sure(NAN);
    }
    // Below 2^-12 it is 1: x^2 / 2 is under 2^-25, where the middle below 1 is.
    if size < 0x3980_0000 {
        return sure(1.0_f32.to_bits());
    }
    wave(size, 1)
}

/// tanh x = (E - 1) / (E + 1), with E = e^(2 |x|).
///
/// E is from v to v + 2^11 units, times 2^k. The quotient grows with E, and its slope is
/// 2 / (E + 1)^2 <= 1/2, so v gives a lower bound that is too low by up to 2^10 + 1 units.
/// Both sides are divided by 2^k, and 2^-k has a finite form in units.
pub fn tanh(bits: u32) -> Verdict {
    let size = bits & !SIGN;
    let negative = bits & SIGN != 0;
    if size > INFINITY {
        return sure(NAN);
    }
    // Below 2^-12 it is x: x^2 / 3 is under 2^-25.
    if size < 0x3980_0000 {
        return sure(bits);
    }
    // From 10 on it is 1: 1 - tanh 10 < 2 e^-20 < 2^-25.
    if size >= 10.0_f32.to_bits() {
        return sure(1.0_f32.to_bits()).signed(negative);
    }
    let (m, e) = parts(size);
    let Some((v, k)) = power(u128::from(m) << (121 + e), false) else {
        return UNDECIDED;
    };
    let one = ONE >> k;
    // (v - one) / (v + one), bit by bit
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
    between(q, 1 << 11, 0).signed(negative)
}

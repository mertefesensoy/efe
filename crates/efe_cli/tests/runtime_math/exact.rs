//! Correctly rounded `f32` results from integers alone, fast enough for all 2^32
//! arguments. It shares nothing with the Efe functions, and little with
//! `runtime/math/reference/exact.py`, which decides what this leaves open.
//!
//! A number is a multiple of one *unit*, 2^-120, in a `u128`. Every step rounds down, so a
//! result is a lower bound. Each function adds how far below the exact value it can be,
//! which gives an upper bound. If both round to the same `f32`, it is the right one.

/// 1, in units of 2^-120.
const ONE: u128 = 1 << 120;

/// ln 2, rounded down: the exact value is less than one unit above it.
const LN2: u128 = 0xB1_7217_F7D1_CF79_ABC9_E3B3_9803_F2F6;

/// The one NaN that the functions return, as bits.
pub const NAN: u32 = 0x7FC0_0000;
const INFINITY: u32 = 0x7F80_0000;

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
fn mul(a: u128, b: u128) -> u128 {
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
const FACTORIALS: [u128; 18] = {
    let mut t = [ONE; 18];
    let (mut n, mut f) = (1, 1_u128);
    while n < 18 {
        f *= n as u128;
        t[n] = ONE / f;
        n += 1;
    }
    t
};

/// 1, 1/3, 1/5 and so on, rounded down.
const ODDS: [u128; 25] = {
    let mut t = [ONE; 25];
    let mut n = 1;
    while n < 25 {
        t[n] = ONE / (2 * n as u128 + 1);
        n += 1;
    }
    t
};

/// `c[0] + c[1] x + c[2] x^2 + …`, for `x` below 1.
fn series(c: &[u128], x: u128) -> u128 {
    c.iter().rev().fold(0, |sum, c| c + mul(sum, x))
}

/// e^x.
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
    let size = u128::from(m) << (120 + e);
    let whole = size / LN2;
    let k = i32::try_from(whole).expect("at most 150");
    let (r, k) = if x < 0.0 {
        ((whole + 1) * LN2 - size, -k - 1)
    } else {
        // `LN2` is low, so this r is up to k units high: take them off.
        let Some(r) = (size - whole * LN2).checked_sub(whole) else {
            return UNDECIDED;
        };
        (r, k)
    };
    let mut v = series(&FACTORIALS, r >> 6);
    for _ in 0..6 {
        v = mul(v, v);
    }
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
    const SIGN: u32 = 1 << 31;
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
    let v = between(low, turns + 6, 0);
    Verdict {
        bits: v.bits.map(|b| if positive { b } else { b | SIGN }),
        hard: v.hard,
    }
}

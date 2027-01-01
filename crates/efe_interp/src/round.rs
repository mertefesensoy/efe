//! Rounding to the narrow float types, with `std` only (decision 59).
//!
//! `bf16`, `f16`, `f8e5m2` and `f8e4m3` are stored as their bit patterns.
//! [`encode`] rounds an `f64` to one of them to nearest, ties to even;
//! [`decode`] gives a pattern's exact value back. Every value of these types
//! is exactly an `f32` (and an `f64`), so decoding never rounds.
//!
//! # The formats
//!
//! A pattern is a sign bit, `e` exponent bits and `m` mantissa bits. With
//! exponent field `E` and mantissa field `M`:
//!
//! - `E = 0`: a subnormal, `M · 2^(1 - bias - m)` (zero when `M = 0`);
//! - otherwise a normal, `(1 + M / 2^m) · 2^(E - bias)`.
//!
//! | Type | `e` | `m` | bias | Largest finite | Special values |
//! |------|----:|----:|-----:|---------------:|----------------|
//! | `bf16` | 8 | 7 | 127 | ≈ 3.3895314e38 | IEEE: `E` all ones is ±inf (`M = 0`) or NaN |
//! | `f16` | 5 | 10 | 15 | 65504 | IEEE |
//! | `f8e5m2` | 5 | 2 | 15 | 57344 | IEEE |
//! | `f8e4m3` | 4 | 3 | 7 | 448 | OCP "fn": no infinity; only `S.1111.111` is NaN |
//!
//! # Rounding
//!
//! The `f64`'s significand (53 bits, the implicit one included) is shifted
//! right until `m` bits remain after the leading one (more for a subnormal
//! result). The dropped bits decide: above half round up, below round down,
//! exactly half round to the even result. A carry may raise the exponent; a
//! result past the largest finite value is ±inf (decision 69), except for
//! `f8e4m3`, which has no infinity and saturates to ±448. Infinity becomes
//! ±inf, or ±448 in `f8e4m3`; NaN stays NaN (a quiet NaN, sign kept).

use efe_check::math::two;

/// A narrow float format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fmt {
    /// Exponent bits.
    pub ebits: u32,
    /// Mantissa bits.
    pub mbits: u32,
    /// Exponent bias.
    pub bias: i32,
    /// True for IEEE special values (inf and NaN at the top exponent); false
    /// for OCP `f8e4m3`, whose only special value is NaN.
    pub ieee: bool,
}

/// `bf16`.
pub const BF16: Fmt = Fmt {
    ebits: 8,
    mbits: 7,
    bias: 127,
    ieee: true,
};

/// `f16` (IEEE 754 binary16).
pub const F16: Fmt = Fmt {
    ebits: 5,
    mbits: 10,
    bias: 15,
    ieee: true,
};

/// `f8e5m2` (OCP 8-bit, IEEE-like).
pub const F8E5M2: Fmt = Fmt {
    ebits: 5,
    mbits: 2,
    bias: 15,
    ieee: true,
};

/// `f8e4m3` (OCP 8-bit "fn": no infinity).
pub const F8E4M3: Fmt = Fmt {
    ebits: 4,
    mbits: 3,
    bias: 7,
    ieee: false,
};

impl Fmt {
    fn emask(self) -> u64 {
        (1u64 << self.ebits) - 1
    }

    fn mmask(self) -> u64 {
        (1u64 << self.mbits) - 1
    }

    /// The pattern of the largest finite value, without sign.
    #[must_use]
    pub fn max_code(self) -> u16 {
        let code = if self.ieee {
            ((self.emask() - 1) << self.mbits) | self.mmask()
        } else {
            (self.emask() << self.mbits) | (self.mmask() - 1)
        };
        u16::try_from(code).unwrap_or(u16::MAX)
    }

    /// The pattern of positive infinity (or, without one, the largest finite
    /// value: saturation).
    fn inf_code(self) -> u16 {
        if self.ieee {
            u16::try_from(self.emask() << self.mbits).unwrap_or(u16::MAX)
        } else {
            self.max_code()
        }
    }

    /// The pattern of a quiet NaN, without sign.
    fn nan_code(self) -> u16 {
        let code = if self.ieee {
            (self.emask() << self.mbits) | (1 << (self.mbits - 1))
        } else {
            (self.emask() << self.mbits) | self.mmask()
        };
        u16::try_from(code).unwrap_or(u16::MAX)
    }

    fn sign_bit(self) -> u16 {
        1 << (self.ebits + self.mbits)
    }
}

/// `x` rounded to `fmt`, to nearest with ties to even, as a bit pattern.
#[must_use]
pub fn encode(x: f64, fmt: Fmt) -> u16 {
    let bits = x.to_bits();
    let sign = if bits >> 63 == 1 { fmt.sign_bit() } else { 0 };
    if x.is_nan() {
        return sign | fmt.nan_code();
    }
    if x.is_infinite() {
        return sign | fmt.inf_code();
    }
    let code = magnitude_code(bits, fmt);
    if code > u64::from(fmt.max_code()) {
        return sign | fmt.inf_code();
    }
    sign | u16::try_from(code).unwrap_or(u16::MAX)
}

/// `x` as an `f64` that [`encode`] rounds as it would round `x` itself: exact, or cut
/// toward zero with its last bit set where that drops something ("round to odd").
///
/// Rounding `x` to the nearest `f64` first can land exactly between two values of the
/// narrow type and lose which side `x` was on. The set bit keeps that, since an `f64`
/// has far more than two bits below any of those types' last one.
#[must_use]
pub fn int_to_odd(x: i128) -> f64 {
    let m = x.unsigned_abs();
    let drop = (128 - m.leading_zeros()).saturating_sub(53);
    let kept = m >> drop;
    let sticky = u128::from(kept << drop != m);
    let f = ((kept | sticky) << drop) as f64;
    if x < 0 { -f } else { f }
}

/// Whether rounding finite `x` to `fmt` (to nearest, ties to even) passes
/// its largest finite value: where [`encode`] gives infinity, or saturates
/// for `f8e4m3`. False for NaN and the infinities.
#[must_use]
pub fn overflows(x: f64, fmt: Fmt) -> bool {
    x.is_finite() && magnitude_code(x.to_bits(), fmt) > u64::from(fmt.max_code())
}

/// The code of finite `|x|` (its `f64` bits) rounded to `fmt`, before any
/// overflow check: past [`Fmt::max_code`] means it overflows.
fn magnitude_code(bits: u64, fmt: Fmt) -> u64 {
    let exp = i32::try_from((bits >> 52) & 0x7FF).unwrap_or(0);
    // An `f64` subnormal is far below every target's smallest subnormal.
    if exp == 0 {
        return 0;
    }
    let full = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    // The target's biased exponent, were the result normal.
    let e = exp - 1023 + fmt.bias;
    let keep = 52 - fmt.mbits;
    let drop = if e >= 1 {
        keep
    } else {
        keep + u32::try_from(1 - e).unwrap_or(u32::MAX)
    };
    if drop > 53 {
        return 0;
    }
    let q = full >> drop;
    let rem = full & ((1u64 << drop) - 1);
    let half = 1u64 << (drop - 1);
    let q = if rem > half || (rem == half && q & 1 == 1) {
        q + 1
    } else {
        q
    };
    // A normal result keeps its implicit one at bit `m`: the code is
    // `(e - 1) << m` plus `q`, so a carry into bit `m + 1` raises the
    // exponent. A subnormal's code is `q` itself, and `q = 2^m` is the
    // smallest normal.
    if e >= 1 {
        (u64::try_from(e - 1).unwrap_or(0) << fmt.mbits) + q
    } else {
        q
    }
}

/// The exact value of pattern `code` in `fmt`.
#[must_use]
pub fn decode(code: u16, fmt: Fmt) -> f64 {
    let code = u64::from(code);
    let negative = code >> (fmt.ebits + fmt.mbits) & 1 == 1;
    let e = (code >> fmt.mbits) & fmt.emask();
    let m = code & fmt.mmask();
    let magnitude = if fmt.ieee && e == fmt.emask() {
        if m == 0 { f64::INFINITY } else { f64::NAN }
    } else if !fmt.ieee && e == fmt.emask() && m == fmt.mmask() {
        f64::NAN
    } else if e == 0 {
        // Exact: `m` has few bits, and the power is in range.
        m as f64 * two(1 - fmt.bias - i32::try_from(fmt.mbits).unwrap_or(0))
    } else {
        let frac = 1.0 + m as f64 / two(i32::try_from(fmt.mbits).unwrap_or(0));
        frac * two(i32::try_from(e).unwrap_or(0) - fmt.bias)
    };
    if negative { -magnitude } else { magnitude }
}

/// `bf16` bits to `f32`, exactly: the upper half of an `f32`'s bits.
#[must_use]
pub fn bf16_to_f32(b: u16) -> f32 {
    f32::from_bits(u32::from(b) << 16)
}

/// `f32` to `bf16` bits, to nearest with ties to even. The same as
/// [`encode`] with [`BF16`], faster: `bf16` is the upper half of an `f32`.
#[must_use]
pub fn f32_to_bf16(x: f32) -> u16 {
    let bits = x.to_bits();
    if x.is_nan() {
        // Quiet NaN, sign kept.
        return u16::try_from(bits >> 16).unwrap_or(0) | 0x0040;
    }
    let lsb = (bits >> 16) & 1;
    let rounded = bits.wrapping_add(0x7FFF + lsb);
    u16::try_from(rounded >> 16).unwrap_or(0)
}

/// The range of `i4`: -8 to 7.
pub const I4_MIN: i128 = -8;
/// The largest `i4`.
pub const I4_MAX: i128 = 7;

#[cfg(test)]
mod tests {

    #[test]
    fn overflow_follows_round_to_nearest_even() {
        // The checker's thresholds (decision 79): f16 65504 + 16 is a tie
        // with an odd last bit, so it rounds up and overflows.
        assert!(!overflows(65_519.0, F16));
        assert!(overflows(65_520.0, F16));
        // f8e4m3: 464 ties between 448 (even) and 480 (NaN's pattern).
        assert!(!overflows(464.0, F8E4M3));
        assert!(overflows(464.000_1, F8E4M3));
        assert!(!overflows(61_439.0, F8E5M2));
        assert!(overflows(61_440.0, F8E5M2));
        let bf16_tie = (2.0 - 2f64.powi(-8)) * 2f64.powi(127);
        assert!(overflows(bf16_tie, BF16));
        assert!(!overflows(f64::from(f32::MAX) / 2.0, BF16));
        // Not finite: never "overflows" (the caller decides about infinity).
        assert!(!overflows(f64::INFINITY, F16));
        assert!(!overflows(f64::NAN, F8E4M3));
        // Negative values mirror positive ones.
        assert!(overflows(-65_520.0, F16));
        // For the IEEE formats, `overflows` is exactly where `encode` gives
        // infinity, on both sides of each threshold.
        for (x, fmt) in [
            (65_519.0, F16),
            (65_520.0, F16),
            (61_439.0, F8E5M2),
            (61_440.0, F8E5M2),
            (bf16_tie, BF16),
            (bf16_tie * (1.0 - 2f64.powi(-20)), BF16),
        ] {
            assert_eq!(overflows(x, fmt), encode(x, fmt) == fmt.inf_code(), "{x}");
        }
    }
    use super::*;

    fn bits(x: f64, f: Fmt) -> u16 {
        encode(x, f)
    }

    #[test]
    fn exact_values_round_trip() {
        for f in [BF16, F16, F8E5M2, F8E4M3] {
            for code in 0..(1u32 << (1 + f.ebits + f.mbits)) {
                let code = u16::try_from(code).expect("16 bits at most");
                let v = decode(code, f);
                if v.is_nan() {
                    assert!(decode(encode(v, f), f).is_nan());
                    continue;
                }
                assert_eq!(encode(v, f), code, "{f:?} {code:#x} = {v}");
            }
        }
    }

    #[test]
    fn f16_patterns() {
        assert_eq!(bits(1.0, F16), 0x3C00);
        assert_eq!(bits(-2.0, F16), 0xC000);
        assert_eq!(bits(65504.0, F16), 0x7BFF);
        assert_eq!(bits(0.1, F16), 0x2E66);
        // Ties: 1 + 2^-11 is halfway between 1 and 1 + 2^-10; even is 1.
        assert_eq!(bits(1.0 + 2f64.powi(-11), F16), 0x3C00);
        // 1 + 3·2^-11 is halfway between 1 + 2^-10 (odd) and 1 + 2^-9: up.
        assert_eq!(bits(1.0 + 3.0 * 2f64.powi(-11), F16), 0x3C02);
        // Overflow: 65519 rounds down to the largest, 65520 (a tie, odd
        // largest) up to infinity.
        assert_eq!(bits(65519.0, F16), 0x7BFF);
        assert_eq!(bits(65520.0, F16), 0x7C00);
        assert_eq!(bits(-1e9, F16), 0xFC00);
        assert_eq!(bits(f64::INFINITY, F16), 0x7C00);
        // Subnormals: the smallest is 2^-24; half of it ties to zero (even),
        // a little more rounds up to it.
        assert_eq!(bits(2f64.powi(-24), F16), 0x0001);
        assert_eq!(bits(2f64.powi(-25), F16), 0x0000);
        assert_eq!(bits(2f64.powi(-25) * 1.5, F16), 0x0001);
        assert_eq!(bits(-2f64.powi(-14), F16), 0x8400);
        // The largest subnormal rounds up into the smallest normal.
        assert_eq!(bits(2f64.powi(-14) - 2f64.powi(-26), F16), 0x0400);
        // NaN stays NaN, quiet; zero keeps its sign.
        assert!(decode(bits(f64::NAN, F16), F16).is_nan());
        assert_eq!(bits(-0.0, F16), 0x8000);
    }

    #[test]
    fn bf16_patterns() {
        assert_eq!(bits(1.0, BF16), 0x3F80);
        assert_eq!(bits(0.1, BF16), 0x3DCD);
        assert_eq!(decode(0x3DCD, BF16), 0.10009765625);
        assert_eq!(bits(3.3895313892515355e38, BF16), 0x7F7F);
        assert_eq!(bits(3.4e38, BF16), 0x7F80);
        // The fast `f32` path agrees with the general one everywhere a
        // sample reaches.
        for x in [
            0.0f32,
            1.0,
            -1.5,
            0.1,
            3.4e38,
            1e-40,
            f32::MAX,
            // 1 + 2^-8 (a tie, to even) and 1 + 3·2^-8 (a tie, up).
            1.0 + 1.0 / 256.0,
            1.0 + 3.0 / 256.0,
        ] {
            assert_eq!(f32_to_bf16(x), encode(f64::from(x), BF16), "{x}");
            assert_eq!(
                f64::from(bf16_to_f32(f32_to_bf16(x))),
                decode(f32_to_bf16(x), BF16)
            );
        }
        assert!(bf16_to_f32(f32_to_bf16(f32::NAN)).is_nan());
    }

    #[test]
    fn f8e4m3_patterns() {
        assert_eq!(bits(1.0, F8E4M3), 0x38);
        assert_eq!(bits(448.0, F8E4M3), 0x7E);
        assert_eq!(bits(-448.0, F8E4M3), 0xFE);
        // 464 is halfway between 448 (mantissa 110, even) and 480: down.
        assert_eq!(bits(464.0, F8E4M3), 0x7E);
        // Past it, and infinity, saturate to 448 (decision 69).
        assert_eq!(bits(465.0, F8E4M3), 0x7E);
        assert_eq!(bits(1e9, F8E4M3), 0x7E);
        assert_eq!(bits(f64::NEG_INFINITY, F8E4M3), 0xFE);
        // NaN is S.1111.111.
        assert_eq!(bits(f64::NAN, F8E4M3), 0x7F);
        // The smallest subnormal is 2^-9.
        assert_eq!(bits(2f64.powi(-9), F8E4M3), 0x01);
        assert_eq!(bits(2f64.powi(-10), F8E4M3), 0x00);
        assert_eq!(decode(0x01, F8E4M3), 2f64.powi(-9));
    }

    #[test]
    fn f8e5m2_patterns() {
        assert_eq!(bits(1.0, F8E5M2), 0x3C);
        assert_eq!(bits(57344.0, F8E5M2), 0x7B);
        // 61440 is halfway between 57344 (odd) and 65536: infinity.
        assert_eq!(bits(61440.0, F8E5M2), 0x7C);
        assert_eq!(bits(60000.0, F8E5M2), 0x7B);
        assert_eq!(bits(f64::NAN, F8E5M2) & 0x7F, 0x7E);
        assert_eq!(bits(2f64.powi(-16), F8E5M2), 0x01);
        // f8e5m2 is the upper byte of f16 for the values it holds.
        for code in 0u16..0x7C {
            assert_eq!(bits(decode(code, F8E5M2), F16) >> 8, code);
        }
    }
}

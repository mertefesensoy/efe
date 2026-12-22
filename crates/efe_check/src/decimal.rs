//! Decimal text to a float of any type, rounded once (decisions 246 and
//! 257): the exact value of the text, to nearest with ties to even, in
//! integers only. The checker decides with it whether a literal is in range,
//! and the interpreter reads literals and `parse_<type>`'s text with it, so
//! the two always agree.
//!
//! # How
//!
//! The text is a sign and `D × 10^q`, with `D` an integer.
//!
//! 1. **Digits.** Zeros before the first nonzero digit and after the last are
//!    left out. Of the rest, as many are kept as the type can need (see
//!    `Format::max_digits`); of those after them, only whether one is
//!    nonzero.
//! 2. **Size.** A value far past the type's largest, or far below its
//!    smallest, is decided from the decimal exponent alone. The exponent
//!    saturates while it is read. So the work after reading the text has a
//!    fixed bound, whatever the text.
//! 3. **Quotient.** The first 64 bits of the value, and whether anything
//!    nonzero follows: by a division in `u128` when `D` and `10^|q|` each
//!    fit in 64 bits, and by long division of big integers otherwise.
//! 4. **Rounding.** One step for both, `Format::round`.

use efe_parser::Dtype;

/// What a decimal rounds to in a float type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounded {
    /// A finite value: its bit pattern, sign included.
    Bits(u64),
    /// Past the type's largest finite value.
    TooLarge,
}

/// The decimal `text` rounded once to float type `d`. `None` when `text`
/// isn't `[+-] digit+ ["." digit+] [("e" | "E") [+-] digit+]`, or `d` isn't
/// a float type.
#[must_use]
pub fn round(text: &str, d: Dtype) -> Option<Rounded> {
    let format = Format::of(d)?;
    let decimal = Decimal::read(text, format.max_digits())?;
    let quotient = match decimal.size(format) {
        Size::Zero => return Some(format.finish(decimal.negative, 0)),
        Size::TooLarge => return Some(Rounded::TooLarge),
        Size::Near => decimal.short().unwrap_or_else(|| decimal.long()),
    };
    Some(format.finish(decimal.negative, format.round(quotient)))
}

/// A binary float format: a sign, an exponent and a mantissa.
#[derive(Debug, Clone, Copy)]
struct Format {
    /// Mantissa bits, without the implicit one.
    mantissa: u32,
    /// The exponent's bias. The smallest normal exponent is `1 - bias`.
    bias: i32,
    /// The bit pattern of the largest finite value.
    largest: u64,
    /// The sign's bit.
    sign: u32,
}

impl Format {
    fn of(d: Dtype) -> Option<Self> {
        let (mantissa, bias, largest, sign) = match d {
            Dtype::F64 => (52, 1023, 0x7FEF_FFFF_FFFF_FFFF, 63),
            Dtype::F32 => (23, 127, 0x7F7F_FFFF, 31),
            Dtype::Bf16 => (7, 127, 0x7F7F, 15),
            Dtype::F16 => (10, 15, 0x7BFF, 15),
            Dtype::F8E5M2 => (2, 15, 0x7B, 7),
            // No infinity: `S.1111.111` alone is NaN.
            Dtype::F8E4M3 => (3, 7, 0x7E, 7),
            _ => return None,
        };
        Some(Self {
            mantissa,
            bias,
            largest,
            sign,
        })
    }

    /// The exponent of half the smallest subnormal: every value of the
    /// format, and every midpoint of two, is a multiple of `2^lowest`.
    fn lowest(self) -> i32 {
        -self.bias - self.mantissa as i32
    }

    /// At least as many significant digits as any value of the format, or
    /// any midpoint of two, has. Such a number is `K × 2^-t` with
    /// `t = -lowest` and `K < 2^(mantissa + 2)` when it has a fraction, so
    /// `K × 5^t` as an integer, and `5 < 10^0.7`; or it is an integer below
    /// `2^(bias + 2)`.
    fn max_digits(self) -> usize {
        let t = self.lowest().unsigned_abs();
        let fraction = 7 * t / 10 + self.mantissa.div_ceil(3) + 2;
        let whole = self.bias.unsigned_abs().div_ceil(3) + 2;
        fraction.max(whole) as usize
    }

    /// The code of `q` rounded to nearest, ties to even, without its sign;
    /// past [`Format::largest`] when it overflows.
    fn round(self, q: Quotient) -> u64 {
        let least = 1 - self.bias;
        let exponent = q.exponent.max(least);
        // The format keeps `mantissa + 1` of the 64 bits, and one fewer for
        // each power of two below the smallest normal.
        let below = (exponent - q.exponent).unsigned_abs();
        let drop = 63 - self.mantissa + below;
        if drop > 64 {
            // Below half the smallest subnormal.
            return 0;
        }
        let bits = u128::from(q.bits);
        let kept = bits >> drop;
        let rest = bits & ((1 << drop) - 1);
        let half = 1 << (drop - 1);
        let up = rest > half || (rest == half && (q.more || kept & 1 == 1));
        // The implicit one of a normal value adds one to the exponent, and so
        // does a carry; a subnormal has neither.
        let field = u128::from((exponent - least).unsigned_abs());
        let code = (field << self.mantissa) + kept + u128::from(up);
        u64::try_from(code).unwrap_or(u64::MAX)
    }

    /// The pattern of a rounded magnitude with its sign.
    fn finish(self, negative: bool, code: u64) -> Rounded {
        if code > self.largest {
            return Rounded::TooLarge;
        }
        Rounded::Bits(code | (u64::from(negative) << self.sign))
    }
}

/// The start of a positive value: `bits × 2^(exponent - 63)`, with the top
/// bit set, and something below the last bit when `more`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quotient {
    bits: u64,
    /// The exponent of the top bit.
    exponent: i32,
    more: bool,
}

/// Where a decimal lies, from its exponent alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Size {
    /// Zero, or below half the smallest subnormal.
    Zero,
    TooLarge,
    /// Neither is certain.
    Near,
}

/// A decimal as read: `±digits × 10^power`, and more below the last digit
/// when `more`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decimal {
    negative: bool,
    /// The first [`SHORT`] significant digits kept, as a number: neither the
    /// first nor the last digit kept is a zero. 0 for zero.
    head: u64,
    /// The digits kept after those, `0` to `9`.
    tail: Vec<u8>,
    /// How many are kept in all.
    count: usize,
    power: i64,
    more: bool,
}

/// Past any exponent that a text's own digits could make up for: it would
/// need as many zeros.
const FAR: i64 = 1_000_000_000_000_000_000;

/// The digits that always fit in 64 bits, and the largest power of ten that
/// does.
const SHORT: usize = 19;

/// 10^0 to 10^[`SHORT`].
const TENS: [u64; SHORT + 1] = {
    let mut tens = [1; SHORT + 1];
    let mut i = 1;
    while i < tens.len() {
        tens[i] = tens[i - 1] * 10;
        i += 1;
    }
    tens
};

impl Decimal {
    /// Reads `text`, keeping at most `max` significant digits. Time is linear
    /// in the text, memory in `max`.
    fn read(text: &str, max: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let (negative, mut rest) = match bytes {
            [b'-', rest @ ..] => (true, rest),
            [b'+', rest @ ..] => (false, rest),
            _ => (false, bytes),
        };
        let mut out = Self {
            negative,
            head: 0,
            tail: Vec::new(),
            count: 0,
            power: 0,
            more: false,
        };
        // Zeros read since the last digit kept: digits of the number only if
        // a nonzero one follows.
        let mut zeros = 0;
        let whole = out.digits(rest, max, &mut zeros)?;
        rest = &rest[whole..];
        if let [b'.', after @ ..] = rest {
            let fraction = out.digits(after, max, &mut zeros)?;
            rest = &after[fraction..];
            out.power -= to_i64(fraction);
        }
        if let [b'e' | b'E', after @ ..] = rest {
            let (down, digits) = match after {
                [b'-', digits @ ..] => (true, digits),
                [b'+', digits @ ..] => (false, digits),
                _ => (false, after),
            };
            if digits.is_empty() {
                return None;
            }
            let mut exponent = 0;
            for b in digits {
                if !b.is_ascii_digit() {
                    return None;
                }
                if exponent < FAR / 10 {
                    exponent = exponent * 10 + i64::from(b - b'0');
                }
            }
            out.power += if down { -exponent } else { exponent };
            rest = &[];
        }
        rest.is_empty().then_some(out)
    }

    /// Takes the digits `text` starts with, and gives how many there are;
    /// `None` without one. `power` grows by one for each digit after the
    /// first nonzero one that isn't kept.
    fn digits(&mut self, text: &[u8], max: usize, zeros: &mut usize) -> Option<usize> {
        let mut n = 0;
        while let Some(b @ b'0'..=b'9') = text.get(n) {
            n += 1;
            let digit = b - b'0';
            if digit == 0 {
                if self.count > 0 {
                    *zeros += 1;
                    self.power += 1;
                }
                continue;
            }
            // The zeros before it are digits after all, as far as they fit.
            let fit = (*zeros).min(max - self.count);
            for _ in 0..fit {
                self.keep(0);
            }
            self.power -= to_i64(fit);
            if self.count < max && fit == *zeros {
                self.keep(digit);
            } else {
                self.more = true;
                self.power += 1;
            }
            *zeros = 0;
        }
        (n > 0).then_some(n)
    }

    fn keep(&mut self, digit: u8) {
        if self.count < SHORT {
            self.head = self.head * 10 + u64::from(digit);
        } else {
            self.tail.push(digit);
        }
        self.count += 1;
    }

    /// Where the value lies, from the place of its first digit: it is in
    /// `[10^(place - 1), 10^place)`.
    fn size(&self, format: Format) -> Size {
        if self.count == 0 {
            return Size::Zero;
        }
        let place = to_i64(self.count) + self.power;
        // 10 > 2^3. The largest finite value and the midpoint above it are
        // below 2^(bias + 2) in every format (`f8e4m3`'s 464 is above
        // 2^(bias + 1)).
        if place > 0 && 3 * (place - 1) >= i64::from(format.bias) + 2 {
            Size::TooLarge
        } else if place <= 0 && 3 * place <= i64::from(format.lowest()) {
            Size::Zero
        } else {
            Size::Near
        }
    }

    /// The quotient by one division in `u128`, when the digits and the power
    /// of ten each fit in 64 bits. The value isn't zero.
    fn short(&self) -> Option<Quotient> {
        if self.count > SHORT {
            return None;
        }
        let ten = u128::from(*TENS.get(usize::try_from(self.power.unsigned_abs()).ok()?)?);
        let digits = u128::from(self.head);
        let (value, unit, more) = if self.power >= 0 {
            (digits * ten, 0, false)
        } else {
            // With the top bit at 127, dividing by less than 2^64 leaves at
            // least 64 bits.
            let shift = digits.leading_zeros();
            let shifted = digits << shift;
            (shifted / ten, -(shift as i32), shifted % ten != 0)
        };
        let shift = value.leading_zeros();
        let value = value << shift;
        Some(Quotient {
            bits: (value >> 64) as u64,
            exponent: 127 - shift as i32 + unit,
            more: more || self.more || value as u64 != 0,
        })
    }

    /// The quotient by long division, for a value [`Decimal::size`] found
    /// near: its power of ten is then bounded.
    fn long(&self) -> Quotient {
        let mut value = Big::from(self.head);
        for chunk in self.tail.chunks(9) {
            let number = chunk.iter().fold(0, |n, d| n * 10 + u32::from(*d));
            value.scale(10u32.pow(chunk.len() as u32), number);
        }
        let mut unit = Big::from(1);
        let up = usize::try_from(self.power).unwrap_or(0);
        let down = usize::try_from(-self.power).unwrap_or(0);
        value.tens(up);
        unit.tens(down);
        // `value / unit` is between 2^(shift - 1) and 2^(shift + 1): bring it
        // between 1/2 and 2, then to at least 1.
        let shift = value.bits() as i32 - unit.bits() as i32;
        if shift >= 0 {
            unit.shift(shift.unsigned_abs());
        } else {
            value.shift(shift.unsigned_abs());
        }
        let mut exponent = shift;
        if value.less(&unit) {
            value.shift(1);
            exponent -= 1;
        }
        let mut bits = 0;
        for _ in 0..64 {
            bits <<= 1;
            if !value.less(&unit) {
                value.subtract(&unit);
                bits |= 1;
            }
            value.shift(1);
        }
        Quotient {
            bits,
            exponent,
            more: self.more || value.bits() > 0,
        }
    }
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// A natural number of any size: 32 bits per limb, the lowest first, and no
/// zero limb at the top.
#[derive(Debug, Clone)]
struct Big(Vec<u32>);

impl Big {
    fn from(n: u64) -> Self {
        let mut out = Self(vec![n as u32, (n >> 32) as u32]);
        out.trim();
        out
    }

    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }

    /// `self * by + add`.
    fn scale(&mut self, by: u32, add: u32) {
        let mut carry = u64::from(add);
        for limb in &mut self.0 {
            let n = u64::from(*limb) * u64::from(by) + carry;
            *limb = n as u32;
            carry = n >> 32;
        }
        if carry > 0 {
            self.0.push(carry as u32);
        }
    }

    /// `self * 10^n`.
    fn tens(&mut self, n: usize) {
        for _ in 0..n / 9 {
            self.scale(1_000_000_000, 0);
        }
        self.scale(10u32.pow((n % 9) as u32), 0);
    }

    /// The bits up to the highest one set.
    fn bits(&self) -> u32 {
        self.0
            .last()
            .map_or(0, |top| self.0.len() as u32 * 32 - top.leading_zeros())
    }

    /// `self * 2^n`.
    fn shift(&mut self, n: u32) {
        let bits = n % 32;
        if bits > 0 {
            let mut carry = 0;
            for limb in &mut self.0 {
                let wide = u64::from(*limb) << bits | carry;
                *limb = wide as u32;
                carry = wide >> 32;
            }
            if carry > 0 {
                self.0.push(carry as u32);
            }
        }
        let limbs = (n / 32) as usize;
        if limbs > 0 && !self.0.is_empty() {
            self.0.splice(0..0, std::iter::repeat_n(0, limbs));
        }
    }

    fn less(&self, other: &Self) -> bool {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.iter().rev().cmp(other.0.iter().rev()))
            .is_lt()
    }

    /// `self - other`, which must not be larger.
    fn subtract(&mut self, other: &Self) {
        let mut borrow = false;
        for (i, limb) in self.0.iter_mut().enumerate() {
            let by = other.0.get(i).copied().unwrap_or(0);
            let (n, a) = limb.overflowing_sub(by);
            let (n, b) = n.overflowing_sub(u32::from(borrow));
            *limb = n;
            borrow = a || b;
        }
        self.trim();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOATS: [Dtype; 6] = [
        Dtype::F64,
        Dtype::F32,
        Dtype::Bf16,
        Dtype::F16,
        Dtype::F8E5M2,
        Dtype::F8E4M3,
    ];
    const NARROW: [Dtype; 4] = [Dtype::Bf16, Dtype::F16, Dtype::F8E5M2, Dtype::F8E4M3];

    /// Rounds `text` by both paths where the short one applies, which must
    /// agree on every bit, and by [`round`].
    fn both(text: &str, d: Dtype) -> Rounded {
        let format = Format::of(d).expect("a float type");
        let decimal = Decimal::read(text, format.max_digits()).expect("a decimal");
        if decimal.size(format) == Size::Near {
            let long = decimal.long();
            assert!(long.bits >> 63 == 1, "{text}: {long:?}");
            if let Some(short) = decimal.short() {
                assert_eq!(short, long, "{text} as {d:?}");
            }
        }
        round(text, d).expect("a decimal of a float type")
    }

    /// [`both`] against Rust's own parse, for `f32` and `f64`.
    fn as_rust(text: &str) {
        let x: f64 = text.parse().expect("Rust reads it");
        let want = if x.is_infinite() {
            Rounded::TooLarge
        } else {
            Rounded::Bits(x.to_bits())
        };
        assert_eq!(both(text, Dtype::F64), want, "{text} as f64");
        let x: f32 = text.parse().expect("Rust reads it");
        let want = if x.is_infinite() {
            Rounded::TooLarge
        } else {
            Rounded::Bits(u64::from(x.to_bits()))
        };
        assert_eq!(both(text, Dtype::F32), want, "{text} as f32");
    }

    /// The value `k × 2^e` as decimal digits and a power of ten, exactly.
    fn exact(k: u64, e: i32) -> (String, i32) {
        // `2^e` for `e < 0` is `5^-e × 10^e`. Digits from the lowest up.
        let mut digits: Vec<u8> = k.to_string().bytes().rev().map(|b| b - b'0').collect();
        for _ in 0..e.unsigned_abs() {
            let by = if e < 0 { 5 } else { 2 };
            let mut carry = 0;
            for d in &mut digits {
                let n = *d * by + carry;
                *d = n % 10;
                carry = n / 10;
            }
            if carry > 0 {
                digits.push(carry);
            }
        }
        let text = digits.iter().rev().map(|d| char::from(b'0' + d)).collect();
        (text, e.min(0))
    }

    /// The text of `digits × 10^power`, and texts just below and above it.
    fn around((digits, power): (String, i32)) -> [String; 3] {
        let trimmed = digits.trim_end_matches('0');
        let power = power + i32::try_from(digits.len() - trimmed.len()).expect("short");
        let (first, last) = trimmed.split_at(trimmed.len() - 1);
        let last = last.as_bytes()[0] - b'0';
        [
            format!("{first}{}{}e{}", last - 1, "9".repeat(40), power - 40),
            format!("{trimmed}e{power}"),
            format!("{trimmed}{}1e{}", "0".repeat(40), power - 41),
        ]
    }

    /// The value of a code as `k × 2^e`, and the code after it whatever that
    /// pattern means, which gives the midpoint above the largest value.
    fn parts(code: u64, format: Format) -> (u64, i32) {
        let field = i32::try_from(code >> format.mantissa).expect("small");
        let fraction = code & ((1 << format.mantissa) - 1);
        let implicit = u64::from(field > 0) << format.mantissa;
        (fraction | implicit, format.lowest() + field.max(1))
    }

    /// The midpoint between a code's value and the next one up.
    fn midpoint(code: u64, format: Format) -> (String, i32) {
        let (k, e) = parts(code, format);
        exact(2 * k + 1, e - 1)
    }

    #[test]
    fn every_value_and_midpoint_of_the_narrow_types() {
        for d in NARROW {
            let format = Format::of(d).expect("a float type");
            for code in 0..=format.largest {
                let (k, e) = parts(code, format);
                let (digits, power) = exact(k, e);
                let text = format!("{digits}e{power}");
                assert_eq!(both(&text, d), Rounded::Bits(code), "{d:?} {text}");
                // Up is past the largest finite value for the last one.
                let up = if code == format.largest {
                    Rounded::TooLarge
                } else {
                    Rounded::Bits(code + 1)
                };
                let even = if code & 1 == 0 {
                    Rounded::Bits(code)
                } else {
                    up
                };
                let [below, at, above] = around(midpoint(code, format));
                assert_eq!(both(&below, d), Rounded::Bits(code), "{d:?} {below}");
                assert_eq!(both(&at, d), even, "{d:?} {at}");
                assert_eq!(both(&above, d), up, "{d:?} {above}");
                // The same on the other side of zero.
                let sign = 1 << format.sign;
                let mirrored = match even {
                    Rounded::Bits(b) => Rounded::Bits(b | sign),
                    Rounded::TooLarge => Rounded::TooLarge,
                };
                assert_eq!(both(&format!("-{at}"), d), mirrored, "{d:?} -{at}");
            }
        }
    }

    #[test]
    fn the_edges_of_each_type_are_where_they_should_be() {
        // Largest finite value, and what the midpoint above it does.
        for (d, largest, midpoint, ties_to) in [
            (Dtype::F16, "65504", "65520", None),
            (Dtype::F8E5M2, "57344", "61440", None),
            // 448's last bit is 0: the tie comes back to it.
            (Dtype::F8E4M3, "448", "464", Some(0x7E)),
            (
                Dtype::Bf16,
                "338953138925153547590470800371487866880",
                "339617752923046005526922703901628039168",
                None,
            ),
            (
                Dtype::F32,
                "340282346638528859811704183484516925440",
                "340282356779733661637539395458142568448",
                None,
            ),
        ] {
            let format = Format::of(d).expect("a float type");
            assert_eq!(both(largest, d), Rounded::Bits(format.largest), "{d:?}");
            let tie = ties_to.map_or(Rounded::TooLarge, Rounded::Bits);
            assert_eq!(both(midpoint, d), tie, "{d:?}");
            assert_eq!(both(&format!("{midpoint}.{}1", "0".repeat(60)), d), {
                Rounded::TooLarge
            });
            let below: u128 = midpoint.parse::<u128>().expect("fits") - 1;
            let below = format!("{below}.{}", "9".repeat(60));
            assert_eq!(both(&below, d), Rounded::Bits(format.largest), "{d:?}");
        }
        // The overflow point of `f32` and `f64`, against Rust's parse too.
        for d in [Dtype::F32, Dtype::F64] {
            let format = Format::of(d).expect("a float type");
            let [below, at, above] = around(midpoint(format.largest, format));
            for text in [&below, &at, &above] {
                as_rust(text);
            }
            assert_eq!(both(&below, d), Rounded::Bits(format.largest), "{d:?}");
            assert_eq!(both(&at, d), Rounded::TooLarge, "{d:?}");
            assert_eq!(both(&above, d), Rounded::TooLarge, "{d:?}");
        }
        // The smallest subnormal: half of it ties to zero, more gives it.
        for d in FLOATS {
            let format = Format::of(d).expect("a float type");
            let [below, at, above] = around(midpoint(0, format));
            assert_eq!(both(&below, d), Rounded::Bits(0), "{d:?}");
            assert_eq!(both(&at, d), Rounded::Bits(0), "{d:?}");
            assert_eq!(both(&above, d), Rounded::Bits(1), "{d:?}");
        }
    }

    /// Where the short path stops: 19 digits and a power of ten of 19 are
    /// the last it takes, and both paths agree up to there.
    #[test]
    fn the_short_path_stops_where_64_bits_do() {
        let max = Format::of(Dtype::F64).expect("a float type").max_digits();
        let read = |text: &str| Decimal::read(text, max).expect("a decimal");
        for (text, short) in [
            ("9999999999999999999e19", true),
            ("9999999999999999999e20", false),
            ("9999999999999999999e-19", true),
            ("9999999999999999999e-20", false),
            ("1e19", true),
            ("1e20", false),
            ("1e-19", true),
            ("1e-20", false),
            ("1000000000000000001e-19", true),
            ("1000000000000000001e-20", false),
            // 19 digits, then 20.
            ("1234567890123456789", true),
            ("12345678901234567891", false),
            ("0.1234567890123456789", true),
            ("0.12345678901234567891", false),
            // Zeros at either end aren't digits.
            ("0001234567890123456789000", true),
            ("0.0012345678901234567", true),
        ] {
            assert_eq!(read(text).short().is_some(), short, "{text}");
            as_rust(text);
            for d in NARROW {
                both(text, d);
            }
        }
        // Every count of digits and every power about the boundary.
        for digits in ["1000000000000000000001", "9999999999999999999999"] {
            for n in 1..=digits.len() {
                for power in -24..=24 {
                    let text = format!("{}e{power}", &digits[..n]);
                    as_rust(&text);
                    let decimal = read(&text);
                    let fits = decimal.count <= 19 && decimal.power.abs() <= 19;
                    assert_eq!(decimal.short().is_some(), fits, "{text}");
                }
            }
        }
    }

    #[test]
    fn outside_text_has_bounded_work() {
        let million = 1_000_000;
        let zero = Rounded::Bits(0);
        for d in FLOATS {
            let format = Format::of(d).expect("a float type");
            for (text, want) in [
                ("1e1000000000".to_owned(), Rounded::TooLarge),
                ("1e-1000000000".to_owned(), zero),
                ("0e1000000000".to_owned(), zero),
                ("0e-1000000000".to_owned(), zero),
                ("0.000e99999999999999999999999999".to_owned(), zero),
                ("1e99999999999999999999999999".to_owned(), Rounded::TooLarge),
                ("1e-99999999999999999999999999".to_owned(), zero),
                // A million digits.
                ("7".repeat(million), Rounded::TooLarge),
                (format!("0.{}7", "0".repeat(million)), zero),
                // Zeros at the front, the back and in between don't count
                // as digits, and an exponent can make up for them.
                (
                    format!("{}1", "0".repeat(million)),
                    round("1", d).expect("one"),
                ),
                (
                    format!("1.{}", "0".repeat(million)),
                    round("1", d).expect("one"),
                ),
                (
                    format!("1{}e-{million}", "0".repeat(million)),
                    round("1", d).expect("one"),
                ),
                (
                    format!("0.{}1e{}", "0".repeat(million), million + 1),
                    round("1", d).expect("one"),
                ),
                (
                    format!("0.{}", "3".repeat(million)),
                    round(&format!("0.{}", "3".repeat(1_000)), d).expect("a third"),
                ),
            ] {
                let shown = &text[..text.len().min(40)];
                assert_eq!(both(&text, d), want, "{shown} as {d:?}");
                let decimal = Decimal::read(&text, format.max_digits()).expect("a decimal");
                assert!(decimal.count <= format.max_digits(), "{shown}");
            }
        }
        // `f64` can need 768 digits, and no type keeps more than a few over.
        assert_eq!(
            FLOATS.map(|d| Format::of(d).expect("a float type").max_digits()),
            [772, 115, 98, 23, 14, 10]
        );
    }

    /// A tie, decided a million digits later.
    #[test]
    fn a_distant_digit_decides_a_tie() {
        for d in FLOATS {
            let format = Format::of(d).expect("a float type");
            let one = match round("1", d) {
                Some(Rounded::Bits(b)) => b,
                other => panic!("{other:?}"),
            };
            // Between 1 and the next value, and 1 is even.
            let (digits, power) = midpoint(one, format);
            let places = usize::try_from(-power).expect("a fraction");
            let (whole, fraction) = digits.split_at(digits.len() - places);
            let far = "0".repeat(1_000_000);
            let tie = format!("{whole}.{fraction}");
            assert_eq!(both(&tie, d), Rounded::Bits(one), "{d:?}");
            assert_eq!(both(&format!("{tie}{far}"), d), Rounded::Bits(one), "{d:?}");
            assert_eq!(
                both(&format!("{tie}{far}1"), d),
                Rounded::Bits(one + 1),
                "{d:?}"
            );
        }
        // The longest midpoint there is: 768 digits, for `f64`.
        let format = Format::of(Dtype::F64).expect("a float type");
        let (digits, power) = midpoint((1 << 53) - 1, format);
        assert_eq!(digits.trim_end_matches('0').len(), 768);
        for text in around((digits, power)) {
            as_rust(&text);
        }
    }

    #[test]
    fn zero_keeps_its_sign() {
        for d in FLOATS {
            let sign = 1 << Format::of(d).expect("a float type").sign;
            for text in ["-0", "-0.0", "-0e1000000000", "-1e-1000000000"] {
                assert_eq!(both(text, d), Rounded::Bits(sign), "{text} as {d:?}");
                assert_eq!(both(&text[1..], d), Rounded::Bits(0), "{text} as {d:?}");
            }
            assert_eq!(both("+0.0", d), Rounded::Bits(0));
        }
    }

    #[test]
    fn only_decimals_of_float_types_are_read() {
        for text in [
            "", "-", "+", ".", "1.", ".5", "1e", "1e+", "1e-", "e5", "1.e5", "+-1", "--1", " 1",
            "1 ", "1_000", "0x1", "1.5.2", "1e5.0", "1e5e5", "inf", "NaN", "١",
        ] {
            assert_eq!(round(text, Dtype::F64), None, "{text:?}");
        }
        assert_eq!(round("1", Dtype::I64), None);
        assert_eq!(round("1", Dtype::I4), None);
        for text in ["1", "+1", "1.0", "1e0", "10E-1", "0.1e+1", "01"] {
            as_rust(text);
        }
    }

    /// Random decimals against Rust's parse: `EFE_DECIMALS` of them, from
    /// `EFE_DECIMALS_SEED`.
    #[test]
    fn random_decimals_round_as_rust_parses_them() {
        let var = |name: &str, default: u64| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let count = var("EFE_DECIMALS", 20_000);
        let seed = var("EFE_DECIMALS_SEED", 246);
        // SplitMix64.
        let mut state = seed;
        let mut next = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let max = Format::of(Dtype::F64).expect("a float type").max_digits();
        let mut short = 0;
        for i in 0..count {
            let text = match i % 6 {
                // Digits and an exponent: short ones, then up to 800 digits.
                0..=2 => {
                    let most = if i % 6 == 2 { 800 } else { 25 };
                    let n = 1 + next() % most;
                    let mut digits: String = (0..n)
                        .map(|_| char::from(b'0' + (next() % 10) as u8))
                        .collect();
                    let point = (next() % n) as usize;
                    if point > 0 {
                        digits.insert(point, '.');
                    }
                    let range = if i % 6 == 0 { 25 } else { 340 };
                    let power = (next() % (2 * range + 1)) as i64 - range as i64;
                    format!("{digits}e{power}")
                }
                // The shortest text of a random `f64`, and of an `f32`.
                3 => {
                    let x = f64::from_bits(next() >> 1);
                    if !x.is_finite() {
                        continue;
                    }
                    format!("{x:e}")
                }
                4 => {
                    let x = f32::from_bits((next() >> 33) as u32);
                    if !x.is_finite() {
                        continue;
                    }
                    format!("{x:e}")
                }
                // A midpoint of either type, or a text just beside one.
                _ => {
                    let (d, code) = if next() % 2 == 0 {
                        (Dtype::F64, next() >> 1)
                    } else {
                        (Dtype::F32, next() >> 33)
                    };
                    let format = Format::of(d).expect("a float type");
                    if code > format.largest {
                        continue;
                    }
                    let texts = around(midpoint(code, format));
                    texts[(next() % 3) as usize].clone()
                }
            };
            let sign = if next() % 2 == 0 { "" } else { "-" };
            let text = format!("{sign}{text}");
            as_rust(&text);
            for d in NARROW {
                both(&text, d);
            }
            let decimal = Decimal::read(&text, max).expect("a decimal");
            short += u64::from(decimal.count > 0 && decimal.short().is_some());
        }
        eprintln!("{count} decimals (seed {seed}): {short} on the short path, all as Rust's parse");
        assert!(short * 10 > count, "only {short} took the short path");
    }
}

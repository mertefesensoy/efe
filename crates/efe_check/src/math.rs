//! `exp`, `log`, `sin`, `cos`, `tanh` and `**` on floats, which the interpreter and the checker's
//! constants share.
//!
//! This is `runtime/math/` in Rust: the same operations in the same order, so both give the same
//! bits for every argument. Native programs use the Efe files. What the steps are for, why they are
//! precise enough and which checks they passed is written there and in
//! `docs/implementations/2026-12-24-runtime-math.md`. **Whoever changes one side changes the other.**
//! `crates/efe_interp/tests/own_math.rs` compares them.
//!
//! No function here calls the platform's math library, whose last bits depend on the system. Each
//! is a chain of `+ - * /`, conversions, comparisons and operations on bits. Each of these rounds by
//! itself, the same way on every processor, so a product and a sum are never fused.
//!
//! - In `f32` the first five give the nearest `f32` for every argument, and a power is at most
//!   0.5000001 ulp from the exact value. In `f64` the bounds are 0.55 ulp, 0.65 for `tanh` and 0.68
//!   for a power. An exact power is exact.
//! - A narrow type computes in `f32`, and the caller rounds the result once more.
//! - A NaN is always the same one: `0x7FC00000`, or `0x7FF8000000000000`.
//! - The functions that training calls most are always inlined. As a call, `exp32` took 30 ns on
//!   x86-64, and inlined 6 to 10: a conversion from `f32` writes only half of its register, so each
//!   call waited for the one before.

#[rustfmt::skip] // Four numbers on a line, as in the Efe file.
mod tables;

use tables as t;

// ----- What the functions share: parts.efe and parts64.efe -----

/// 1.5 * 2^52. A sum with it is rounded to a whole number, whose bits are the last ones of the sum.
const WHOLE: f64 = 6_755_399_441_055_744.0;
/// 2^54, which brings every number below the normal range into it.
const UP54: f64 = 18_014_398_509_481_984.0;

const SIGN32: u32 = 0x8000_0000;
const SIGN64: u64 = 0x8000_0000_0000_0000;
const INFINITY32: u32 = 0x7F80_0000;
const INFINITY64: u64 = 0x7FF0_0000_0000_0000;

/// All 64 bits set where `c` holds, and none elsewhere.
#[inline]
fn mask(c: bool) -> u64 {
    0_u64.wrapping_sub(u64::from(c))
}

/// The same with 32 bits.
#[inline]
fn mask32(c: bool) -> u32 {
    0_u32.wrapping_sub(u32::from(c))
}

/// Entry `i` of a table.
#[inline]
fn at(table: &[u64], i: u64) -> u64 {
    table[i as usize]
}

/// Entry `i` of a table that holds the bits of `f64`s.
#[inline]
fn float_at(table: &[u64], i: u64) -> f64 {
    f64::from_bits(at(table, i))
}

/// `high + low`, rounded once to an `f32`. `|low|` is at most `|high|`. The sum is first rounded to
/// an `f64` whose last bit is set where it isn't exact.
#[inline]
fn round32(high: f64, low: f64) -> f32 {
    let sum = high + low;
    let lost = (high - sum) + low;
    let bits = sum.to_bits();
    let step = u64::from(lost != 0.0) & !bits & 1;
    let inwards = step & u64::from((lost < 0.0) != (sum < 0.0));
    f64::from_bits(bits.wrapping_add(step).wrapping_sub(inwards << 1)) as f32
}

/// `y`, or the one NaN of `f32` where `c` holds.
#[inline]
fn nan32(c: bool, y: f32) -> f32 {
    let m = mask32(c);
    f32::from_bits((y.to_bits() & !m) | (0x7FC0_0000 & m))
}

/// `y`, or the one NaN of `f64` where `c` holds.
#[inline]
fn nan64(c: bool, y: f64) -> f64 {
    let m = mask(c);
    f64::from_bits((y.to_bits() & !m) | (0x7FF8_0000_0000_0000 & m))
}

/// The first 26 bits of a number, so that the product of two such numbers is exact.
#[inline]
fn head(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xFFFF_FFFF_F800_0000)
}

/// `a` where all bits of `m` are set, and `b` where none is.
#[inline]
fn pick(m: u64, a: f64, b: f64) -> f64 {
    f64::from_bits((a.to_bits() & m) | (b.to_bits() & !m))
}

/// The upper 64 bits of a product of 128.
#[inline]
fn high_product(x: u64, y: u64) -> u64 {
    ((u128::from(x) * u128::from(y)) >> 64) as u64
}

/// 2^n, exactly, for `n` from -1022 to 1023. The platform's `powi` may call its `pow`.
#[must_use]
#[inline]
pub const fn two(n: i32) -> f64 {
    f64::from_bits(((n + 1023) as u64) << 52)
}

// ----- exp -----

/// e to the power `x`, the nearest `f32`: `exp32` of `exp.efe`.
#[must_use]
#[inline(always)]
pub fn exp32(x: f32) -> f32 {
    let above = mask(x >= -104.0);
    let below = mask(x <= 89.0);
    let inside = f64::from(x).to_bits() & above & below;
    let edge = ((-104.0_f64).to_bits() & !above) | (89.0_f64.to_bits() & above & !below);
    let d = f64::from_bits(inside | edge);
    let sum = d * t::EXP_SCALE + WHOLE;
    let n = sum.to_bits();
    let whole = sum - WHOLE;
    let r = (d - whole * t::EXP_STEP_HI) - whole * t::EXP_STEP_LO;
    let i = n & 31;
    let power = f64::from_bits(at(&t::EXP_POWER, i).wrapping_add((n >> 5) << 52));
    let low = power * (r + (float_at(&t::EXP_REST, i) + exp_tail(r)));
    nan32(x.is_nan(), round32(power, low))
}

/// e^r - 1 - r, up to r^7 / 7!.
#[inline]
fn exp_tail(r: f64) -> f64 {
    let s = r * r;
    let first = 0.5 + r * t::FACT3;
    let second = t::FACT4 + r * t::FACT5;
    let third = t::FACT6 + r * t::FACT7;
    s * (first + s * (second + s * third))
}

/// e to the power `x`, less than 0.55 ulp from the exact value: `exp64` of `exp64.efe`.
#[must_use]
#[inline(always)]
pub fn exp64(x: f64) -> f64 {
    let above = mask(x >= -746.0);
    let below = mask(x <= 710.0);
    let edge = ((-746.0_f64).to_bits() & !above) | (710.0_f64.to_bits() & above & !below);
    let d = f64::from_bits((x.to_bits() & above & below) | edge);
    let sum = d * t::EXP_SCALE + WHOLE;
    let n = sum.to_bits();
    let whole = sum - WHOLE;
    let r = (d - whole * t::EXP64_STEP_HI) - whole * t::EXP64_STEP_LO;
    let i = n & 31;
    let k = twos(n);
    let power = float_at(&t::EXP_POWER, i);
    let low = power * (r + (float_at(&t::EXP_REST, i) + exp_tail(r)));
    let y = power + low;
    let lost = (power - y) + low;
    nan64(x.is_nan(), scaled(y, lost, k))
}

/// The power of 2 in `n`, the bits of a sum with [`WHOLE`] that counts steps of 1/32.
#[inline]
fn twos(n: u64) -> i64 {
    (n.wrapping_sub(0x4338_0000_0000_0000) as i64) >> 5
}

/// 2^k (y + lost), rounded once. Below the normal range, adding `least` rounds y to a multiple of
/// the result's last bit. 2^k comes in two factors, of which only the second can leave the range.
#[inline]
fn scaled(y: f64, lost: f64, k: i64) -> f64 {
    let least = f64::from_bits((((1 - k) as u64) & mask(k <= 0)) << 52);
    let raised = least + y;
    let coarse = (raised + (((least - raised) + y) + lost)) - least;
    let z = pick(mask(y < least), coarse, y);
    let half = k >> 1;
    let up = f64::from_bits(((half + 1023) as u64) << 52);
    let on = f64::from_bits((((k - half) + 1023) as u64) << 52);
    (z * up) * on
}

// ----- log -----

/// The natural logarithm of `x`, the nearest `f32`: `log32` of `log.efe`. 0 and -0 give -infinity,
/// and a number below 0 the NaN.
#[must_use]
#[inline]
pub fn log32(x: f32) -> f32 {
    let b = x.to_bits();
    let usual = mask(b.wrapping_sub(1) < 0x7F7F_FFFF);
    let w = (f64::from(x).to_bits() & usual) | (1.0_f64.to_bits() & !usual);
    let (i, k, z) = split(w);
    let r = f64::from_bits(z) * float_at(&t::LOG_INVERSE, i) - 1.0;
    let base = k * t::LN2_HI + float_at(&t::LOG_HI, i);
    let high = base + r;
    let lost = (base - high) + r;
    let rest = k * t::LN2_LO + float_at(&t::LOG_LO, i);
    let y = round32(high, lost + (rest + log_tail(r)));
    let zero = mask32(x == 0.0);
    let infinite = mask32(b == INFINITY32);
    let ends = (y.to_bits() & !(zero | infinite)) | (0xFF80_0000 & zero) | (INFINITY32 & infinite);
    nan32(x.is_nan() || x < 0.0, f32::from_bits(ends))
}

/// The bits `w` of a normal number as 2^k z with z from 0.691 to 1.383: the entry of the tables for
/// z, k, and the bits of z.
#[inline]
fn split(w: u64) -> (u64, f64, u64) {
    let t = w.wrapping_sub(0x3FE6_2000_0000_0000);
    let i = (t >> 46) & 63;
    let k = ((t as i64) >> 52) as f64;
    (i, k, w.wrapping_sub(t & 0xFFF0_0000_0000_0000))
}

/// ln(1 + r) - r, up to r^9 / 9.
#[inline]
fn log_tail(r: f64) -> f64 {
    let s = r * r;
    let first = r * t::PART3 - 0.5;
    let second = r * t::PART5 - 0.25;
    let third = r * t::PART7 - t::PART6;
    let fourth = r * t::PART9 - 0.125;
    s * (first + s * (second + s * (third + s * fourth)))
}

/// `x` = 2^k z and z c = 1 + r + r_rest, with c of entry i, for a finite `x` above 0 and 1 for
/// any other.
struct Parts {
    i: u64,
    k: f64,
    r: f64,
    r_rest: f64,
}

/// The first steps of `log64` and `pow64`, for the bits of a number that isn't below 0.
#[inline]
fn parts64(b: u64) -> Parts {
    let usual = mask(b.wrapping_sub(1) < 0x7FEF_FFFF_FFFF_FFFF);
    let a = (b & usual) | (1.0_f64.to_bits() & !usual);
    // A number below the normal range times 2^54 is in it.
    let tiny = mask(a < 0x0010_0000_0000_0000);
    let w = ((f64::from_bits(a) * UP54).to_bits() & tiny) | (a & !tiny);
    let (i, k, z) = split(w);
    let k = k - f64::from_bits(54.0_f64.to_bits() & tiny);
    let c = float_at(&t::LOG_INVERSE, i);
    let z0 = f64::from_bits(z & 0xFFFF_FFFF_FFE0_0000);
    let r0 = z0 * c - 1.0;
    let r1 = (f64::from_bits(z) - z0) * c;
    let r = r0 + r1;
    let r_rest = (r0 - r) + r1;
    Parts { i, k, r, r_rest }
}

/// The natural logarithm of `x`, less than 0.55 ulp from the exact value: `log64` of `log64.efe`.
/// 0 and -0 give -infinity, and a number below 0 the NaN.
#[must_use]
#[inline]
pub fn log64(x: f64) -> f64 {
    let b = x.to_bits();
    let Parts { i, k, r, r_rest } = parts64(b);
    let base = k * t::LN2_HI + float_at(&t::LOG_HI, i);
    let high = base + r;
    let lost = (base - high) + r;
    let rest = k * t::LN2_LO + float_at(&t::LOG_LO, i);
    let y = high + (lost + (rest + (r_rest + log_tail(r))));
    let zero = mask(x == 0.0);
    let infinite = mask(b == INFINITY64);
    let ends = (0xFFF0_0000_0000_0000 & zero) | (INFINITY64 & infinite);
    let all = (y.to_bits() & !(zero | infinite)) | ends;
    nan64(x.is_nan() || x < 0.0, f64::from_bits(all))
}

// ----- sin and cos -----

/// The three or four words from `table` that hold the bits of 1 / (2 pi) from the one with number
/// `from` on, moved so that this bit is the first of the first word.
#[inline]
fn turn_bits<const N: usize>(table: &[u64], from: u64) -> [u64; N] {
    let (j, k) = (from >> 6, from & 63);
    std::array::from_fn(|n| {
        let j = j + n as u64;
        (at(table, j) << k) | ((at(table, j + 1) >> 1) >> (63 - k))
    })
}

/// Which of the 64 points of the turn is nearest to `turn`, and what is left from there.
#[inline]
fn nearest_point(turn: u64) -> (u64, i64) {
    let near = turn.wrapping_add(0x0200_0000_0000_0000) >> 58;
    (near, turn.wrapping_sub(near << 58) as i64)
}

/// v + v_rest, in units of 2^-64 of a turn, in radians: a product that is exact, and the rest.
#[inline]
fn times_tau(v: f64, v_rest: f64) -> (f64, f64) {
    let v_head = head(v);
    let first = v_head * t::TAU_HI;
    (first, v_head * t::TAU_LO + ((v - v_head) + v_rest) * t::TAU)
}

/// sin(a + r0 + r1) for point `i` of the turn, a, as a sum of two.
#[inline]
fn sine_near(i: u64, r0: f64, r1: f64) -> (f64, f64) {
    let r = r0 + r1;
    let sin0 = float_at(&t::SIN_HI, i & 63);
    let sin1 = float_at(&t::SIN_LO, i & 63);
    let cos0 = float_at(&t::SIN_HI, (i + 16) & 63);
    let cos1 = float_at(&t::SIN_LO, (i + 16) & 63);
    // cos r - 1 up to r^8 / 8!, and sin r - r up to r^9 / 9!
    let z = r * r;
    let bend = z * (z * (t::FACT4 + z * (z * t::FACT8 - t::FACT6)) - 0.5);
    let fall = (r * z) * (z * (t::FACT5 + z * (z * t::FACT9 - t::FACT7)) - t::FACT3);
    let step = cos0 * r0;
    let high = sin0 + step;
    let lost = (sin0 - high) + step;
    let curve = (sin0 + sin1) * bend + (cos0 + cos1) * fall;
    (high, lost + ((cos0 * r1 + cos1 * r) + (sin1 + curve)))
}

/// The sine of `size` plus `quarter` 64ths of a turn: `turned` of `sincos.efe`. `size` has no sign,
/// and `quarter` is 0, or 16 for a cosine.
#[inline]
fn turned32(size: f32, quarter: u64) -> f32 {
    let b = u64::from(size.to_bits());
    let small = mask(size < 0.03125);
    let e = ((b >> 23) & !small) | (122 & small);
    let m = (b & 0x7F_FFFF) | 0x80_0000;
    let [w0, w1] = turn_bits(&t::TURN, e - 86);
    let last = m * (w1 & 0xFFFF_FFFF);
    let middle = m * (w1 >> 32) + (last >> 32);
    let turn = m.wrapping_mul(w0).wrapping_add(middle >> 32);
    let more = middle & 0xFFFF_FFFF;
    let (near, left) = nearest_point(turn);
    let v0 = (left >> 32) as f64 * 4_294_967_296.0;
    let v1 = (left & 0xFFFF_FFFF) as f64;
    let v = v0 + v1;
    let v_rest = ((v0 - v) + v1) + more as f64 * t::UNIT32;
    let (first, second) = times_tau(v, v_rest);
    let whole = head(first + second);
    let r0 = f64::from_bits((whole.to_bits() & !small) | (f64::from(size).to_bits() & small));
    let r1 = f64::from_bits(((first - whole) + second).to_bits() & !small);
    let (high, low) = sine_near((near & !small) + quarter, r0, r1);
    round32(high, low)
}

/// The sine of `x`, an angle in radians of any size, the nearest `f32`: `sin32` of `sincos.efe`. An
/// infinity gives the NaN.
#[must_use]
#[inline]
pub fn sin32(x: f32) -> f32 {
    let b = x.to_bits();
    let size = b & !SIGN32;
    let y = turned32(f32::from_bits(size), 0).to_bits() ^ (b & SIGN32);
    nan32(size >= INFINITY32, f32::from_bits(y))
}

/// The cosine of `x`, as [`sin32`].
#[must_use]
#[inline]
pub fn cos32(x: f32) -> f32 {
    let size = x.to_bits() & !SIGN32;
    nan32(size >= INFINITY32, turned32(f32::from_bits(size), 16))
}

/// As [`turned32`], less than 0.55 ulp from the exact value: `turned` of `sincos64.efe`.
#[inline]
fn turned64(size: f64, quarter: u64) -> f64 {
    let b = size.to_bits();
    let small = mask(size < 0.03125);
    let e = ((b >> 52) & !small) | (1018 & small);
    let m = (b & 0xF_FFFF_FFFF_FFFF) | 0x10_0000_0000_0000;
    let [w0, w1, w2] = turn_bits(&t::TURN64, e - 1011);
    let product = m.wrapping_mul(w1);
    let more = product.wrapping_add(high_product(m, w2));
    let carry = u64::from(more < product);
    let turn = m
        .wrapping_mul(w0)
        .wrapping_add(high_product(m, w1))
        .wrapping_add(carry);
    let (near, left) = nearest_point(turn);
    let v0 = (left >> 32) as f64 * 4_294_967_296.0;
    let v1 = (left & 0xFFFF_FFFF) as f64;
    let v2 = (more >> 32) as f64 * t::UNIT32;
    let v3 = (more & 0xFFFF_FFFF) as f64 * t::UNIT64;
    let sum1 = v0 + v1;
    let sum2 = sum1 + v2;
    let v = sum2 + v3;
    let v_rest = ((v0 - sum1) + v1) + (((sum1 - sum2) + v2) + ((sum2 - v) + v3));
    let (first, second) = times_tau(v, v_rest);
    let whole = head(first + second);
    let size_head = head(size);
    let r0 = pick(small, size_head, whole);
    let r1 = pick(small, size - size_head, (first - whole) + second);
    let (high, low) = sine_near((near & !small) + quarter, r0, r1);
    high + low
}

/// The sine of `x`, an angle in radians of any size: `sin64` of `sincos64.efe`. An infinity gives
/// the NaN.
#[must_use]
#[inline]
pub fn sin64(x: f64) -> f64 {
    let b = x.to_bits();
    let size = b & !SIGN64;
    let y = turned64(f64::from_bits(size), 0).to_bits() ^ (b & SIGN64);
    nan64(size >= INFINITY64, f64::from_bits(y))
}

/// The cosine of `x`, as [`sin64`].
#[must_use]
#[inline]
pub fn cos64(x: f64) -> f64 {
    let size = x.to_bits() & !SIGN64;
    nan64(size >= INFINITY64, turned64(f64::from_bits(size), 16))
}

// ----- tanh -----

/// e^d = p + g for a `d` from 0 to 40: p is a power of 2 with a multiple of 1/32 as its exponent.
#[inline]
fn power_and_rest(d: f64) -> (f64, f64) {
    let sum = d * t::EXP_SCALE + WHOLE;
    let n = sum.to_bits();
    let count = sum - WHOLE;
    let r = (d - count * t::EXP_STEP_HI) - count * t::EXP_STEP_LO;
    let i = n & 31;
    let p = f64::from_bits(at(&t::EXP_POWER, i).wrapping_add((n >> 5) << 52));
    (p, p * (r + (float_at(&t::EXP_REST, i) + exp_tail(r))))
}

/// The hyperbolic tangent of `x`, the nearest `f32`: `tanh32` of `tanh.efe`.
#[must_use]
#[inline(always)]
pub fn tanh32(x: f32) -> f32 {
    let b = x.to_bits();
    let size = f64::from(f32::from_bits(b & !SIGN32));
    let within = mask(size <= 10.0);
    let s = f64::from_bits((size.to_bits() & within) | (10.0_f64.to_bits() & !within));
    // tanh s - s, up to s^13
    let z = s * s;
    let end = t::TANH9 + z * (z * t::TANH13 - t::TANH11);
    let series = (s * z) * (z * (t::TANH5 + z * (z * end - t::TANH7)) - t::PART3);
    let (p, g) = power_and_rest(s + s);
    // (p - 1) / (p + 1): its first 26 bits, `q`, and what is left over of p - 1, exactly.
    let above = p + 1.0;
    let above_rest = 1.0 - (above - p);
    let above_head = head(above);
    let below = p - 1.0;
    let q = head(below / above);
    let left = (below - q * above_head) - q * ((above - above_head) + above_rest);
    let more = (left + (g + g) / (above + g)) / above;
    let small = mask(s < 0.0625);
    let result = round32(pick(small, s, q), pick(small, series, more));
    nan32(x.is_nan(), f32::from_bits(result.to_bits() ^ (b & SIGN32)))
}

/// The hyperbolic tangent of `x`, less than 0.65 ulp from the exact value: `tanh64` of
/// `tanh64.efe`.
#[must_use]
#[inline(always)]
pub fn tanh64(x: f64) -> f64 {
    let b = x.to_bits();
    let size = b & !SIGN64;
    let within = mask(f64::from_bits(size) <= 20.0);
    let s = f64::from_bits((size & within) | (20.0_f64.to_bits() & !within));
    // tanh s - s, up to s^23
    let z = s * s;
    let u1 = t::TANH21 - z * t::TANH23;
    let u2 = t::TANH17 + z * (z * u1 - t::TANH19);
    let u3 = t::TANH13 + z * (z * u2 - t::TANH15);
    let u4 = t::TANH9 + z * (z * u3 - t::TANH11);
    let u5 = t::TANH5 + z * (z * u4 - t::TANH7);
    let series = (s * z) * (z * u5 - t::PART3);
    let (p, g) = power_and_rest(s + s);
    // As in `tanh32`. The sums with 1 are rounded, and the two rests are what they lose.
    let above = p + 1.0;
    let above_rest = 1.0 - (above - p);
    let above_head = head(above);
    let below = p - 1.0;
    let below_rest = (p - below) - 1.0;
    let q = head(below / above);
    let left = (below - q * above_head) - q * ((above - above_head) + above_rest);
    let more = ((left + below_rest) + (g + g) / (above + g)) / above;
    let small = mask(s < 0.25);
    let result = (pick(small, s, q) + pick(small, series, more)).to_bits();
    nan64(x.is_nan(), f64::from_bits(result ^ (b & SIGN64)))
}

// ----- ** -----

/// `x` to the power `y`, at most 0.5000001 ulp from the exact value: `pow32` of `pow32.efe`. An exact
/// result is exact, and the middle between two `f32`s goes to the even one.
///
/// Anything to the power 0 and 1 to any power are 1, also with a NaN. A negative number to a power
/// that isn't whole and any other NaN give the NaN.
#[must_use]
#[inline]
pub fn pow32(x: f32, y: f32) -> f32 {
    let b = x.to_bits() & !SIGN32;
    let e = y.to_bits() & !SIGN32;
    // ln |x| = high + low. Zeros, infinities and NaNs compute with 1.
    let usual = mask(b.wrapping_sub(1) < 0x7F7F_FFFF);
    let w = (f64::from(f32::from_bits(b)).to_bits() & usual) | (1.0_f64.to_bits() & !usual);
    let (i, k, z) = split(w);
    let r = f64::from_bits(z) * float_at(&t::LOG_INVERSE, i) - 1.0;
    let sum = (k * t::LN2_HI + float_at(&t::LOG_HI, i)) + r;
    let low = (k * t::LN2_LO + float_at(&t::LOG_LO, i)) + log_tail(r);
    // 2^200 stands for infinity in the logarithms of 0 and infinity, and in y. A NaN in y becomes 0.
    let zero = mask(b == 0);
    let infinite = mask(b == INFINITY32);
    let ends = (0xCC70_0000_0000_0000 & zero) | (0x4C70_0000_0000_0000 & infinite);
    let high = f64::from_bits(sum.to_bits() | ends);
    let finite = mask(e < INFINITY32);
    let endless = mask(e == INFINITY32);
    let large = 0x4C70_0000_0000_0000 & endless;
    let sign = f64::from(y).to_bits() & SIGN64 & endless;
    let m = f64::from_bits((f64::from(y).to_bits() & finite) | large | sign);
    // y ln |x| = p + q
    let high0 = head(high);
    let p0 = m * high0;
    let p1 = m * ((high - high0) + low);
    let p = p0 + p1;
    let q = (p0 - p) + p1;
    // e^(p + q). Below -104 the result is 0 and above 89 infinity.
    let above = mask(p >= -104.0);
    let below = mask(p <= 89.0);
    let inside = above & below;
    let edge = ((-104.0_f64).to_bits() & !above) | (89.0_f64.to_bits() & !below);
    let d = f64::from_bits((p.to_bits() & inside) | edge);
    let near = d * t::EXP_SCALE + WHOLE;
    let n = near.to_bits();
    let whole = near - WHOLE;
    let u = (d - whole * t::EXP_STEP_HI) - whole * t::EXP_STEP_LO;
    let j = n & 31;
    let power = f64::from_bits(at(&t::EXP_POWER, j).wrapping_add((n >> 5) << 52));
    let q0 = f64::from_bits(q.to_bits() & inside);
    let small = float_at(&t::EXP_REST, j) + q0;
    let size = power + power * (u + (small + exp_tail(u + q0)));
    // To 48 bits first, so that exact results and middles come out exactly.
    let rounded = f64::from_bits(size.to_bits().wrapping_add(16) & 0xFFFF_FFFF_FFFF_FFE0) as f32;
    // Is y whole, and odd? From 2^24 on every f32 is even.
    let few = f64::from(f32::from_bits(e & mask32(e < 0x4B80_0000)));
    let count = few + WHOLE;
    let fraction = mask32(count - WHOLE != few);
    let odd = (count.to_bits() & 1) as u32 & !fraction;
    let minus = x.to_bits() & (odd << 31);
    let below0 = mask32(x < 0.0) & mask32(b < INFINITY32);
    let unknown = (mask32(x.is_nan()) & mask32(e != 0))
        | (mask32(y.is_nan()) & mask32(x.to_bits() != 0x3F80_0000));
    nan32(
        (unknown | (below0 & fraction)) != 0,
        f32::from_bits(rounded.to_bits() | minus),
    )
}

/// `x` to the power `y`, less than 0.68 ulp from the exact value: `pow64` of `pow64.efe`. The
/// special cases are those of [`pow32`].
#[must_use]
#[inline]
pub fn pow64(x: f64, y: f64) -> f64 {
    let b = x.to_bits() & !SIGN64;
    let e = y.to_bits() & !SIGN64;
    let Parts { i, k, r, r_rest } = parts64(b);
    // r^2 / 2 = half + half_rest, where `half` is exact
    let r_head = head(r);
    let half = 0.5 * r_head * r_head;
    let half_rest = 0.5 * (r - r_head) * (r + r_head) + r * r_rest;
    // ln(1 + r) - r + r^2 / 2, up to r^10 / 10
    let s = r * r;
    let first = t::PART3 - r * 0.25;
    let second = t::PART5 - r * t::PART6;
    let third = t::PART7 - r * 0.125;
    let tail = (s * r) * (first + s * (second + s * (third + s * (t::PART9 - r * 0.1))));
    // ln |x| = high + low
    let base = k * t::LN2_HI + float_at(&t::LOG_HI, i);
    let sum = base + r;
    let sum_lost = (base - sum) + r;
    let near = sum - half;
    let near_lost = (sum - near) - half;
    let rest = k * t::LN2_LO + float_at(&t::LOG_LO, i);
    let low = (sum_lost + near_lost) + (rest + ((r_rest - half_rest) + tail));
    // 2^64 stands for infinity in the logarithms of 0 and infinity, and for any y from there on.
    let zero = mask(b == 0);
    let infinite = mask(b == INFINITY64);
    let ends = (0xC3F0_0000_0000_0000 & zero) | (0x43F0_0000_0000_0000 & infinite);
    let high = f64::from_bits(near.to_bits() | ends);
    let large = mask(e >= 0x43F0_0000_0000_0000) | ((zero | infinite) & mask(e != 0));
    let m = f64::from_bits((e & !large) | (0x43F0_0000_0000_0000 & large) | (y.to_bits() ^ e));
    // y ln |x| = p + q
    let m0 = head(m);
    let high0 = head(high);
    let p0 = m0 * high0;
    let p1 = (m0 * (high - high0) + (m - m0) * high) + m * low;
    let p = p0 + p1;
    let q = (p0 - p) + p1;
    // e^(p + q). Below -746 the result is 0 and above 710 infinity.
    let above = mask(p >= -746.0);
    let below = mask(p <= 710.0);
    let inside = above & below;
    let edge = ((-746.0_f64).to_bits() & !above) | (710.0_f64.to_bits() & !below);
    let d = f64::from_bits((p.to_bits() & inside) | edge);
    let steps = d * t::EXP_SCALE + WHOLE;
    let n = steps.to_bits();
    let whole = steps - WHOLE;
    let u = (d - whole * t::EXP64_STEP_HI) - whole * t::EXP64_STEP_LO;
    let j = n & 31;
    let power = float_at(&t::EXP_POWER, j);
    let q0 = f64::from_bits(q.to_bits() & inside);
    let small = float_at(&t::EXP_REST, j) + q0;
    let change = power * (u + (small + exp_tail(u + q0)));
    let size = power + change;
    let lost = (power - size) + change;
    let result = scaled(size, lost, twos(n));
    // Is y whole, and odd? From 2^53 on every f64 is even.
    let few = f64::from_bits(e & mask(e < 0x4340_0000_0000_0000));
    let count = few as u64;
    let fraction = mask(count as f64 != few);
    let minus = x.to_bits() & (((count & 1) & !fraction) << 63);
    let below0 = mask(x < 0.0) & mask(b < INFINITY64);
    let unknown = (mask(x.is_nan()) & mask(e != 0))
        | (mask(y.is_nan()) & mask(x.to_bits() != 1.0_f64.to_bits()));
    nan64(
        (unknown | (below0 & fraction)) != 0,
        f64::from_bits(result.to_bits() | minus),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    /// Each name that `text` declares with `start`, and the bits of its numbers, in order.
    fn numbers(text: &str, start: &str) -> BTreeMap<String, Vec<u64>> {
        text.split(start)
            .skip(1)
            .map(|item| {
                let (name, rest) = item.split_once(':').expect("a name and a type");
                let value = rest.split(';').find(|s| s.contains("0x")).expect("numbers");
                let bits = value.split("0x").skip(1).map(|n| {
                    let digits: String = n
                        .chars()
                        .take_while(|c| c.is_ascii_hexdigit() || *c == '_')
                        .filter(|c| *c != '_')
                        .collect();
                    assert_eq!(digits.len(), 16, "{name}");
                    u64::from_str_radix(&digits, 16).expect("hex")
                });
                (name.to_owned(), bits.collect())
            })
            .collect()
    }

    #[test]
    fn the_tables_are_those_of_the_efe_files() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../runtime/math/tables.efe");
        let efe = std::fs::read_to_string(path).expect("read tables.efe");
        let want = numbers(&efe, "pub let ");
        let rust = include_str!("math/tables.rs");
        let mut got = numbers(rust, "pub const ");
        got.extend(numbers(rust, "pub static "));
        assert_eq!(got, want);
        assert!(want.len() > 40 && want.values().map(Vec::len).sum::<usize>() > 400);
    }

    #[test]
    fn two_is_a_power_of_2() {
        let mut x = 1.0;
        for n in 0..=1023 {
            assert_eq!(super::two(n).to_bits(), f64::to_bits(x));
            x *= 2.0;
        }
        let mut x = 1.0;
        for n in 0..=1022 {
            assert_eq!(super::two(-n).to_bits(), f64::to_bits(x));
            x /= 2.0;
        }
    }
}

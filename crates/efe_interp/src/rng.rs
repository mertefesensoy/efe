//! The random number generator behind `normal`, `uniform`, `randint` and
//! `sample` (decisions 60, 92 and 93, C14, C15).
//!
//! - **Generator:** xoshiro256** (Blackman and Vigna), 256 bits of state.
//! - **Seeding:** the four state words are four outputs of SplitMix64 started
//!   at the seed (`efe run --seed N`, default 0), as the xoshiro authors
//!   recommend. A state of all zeros can't come out of it.
//! - **`uniform` in `[0, 1)`:** the top 24 bits of a draw times 2^-24 for an
//!   `f32` (53 bits times 2^-53 for an `f64`), so every value is exact and
//!   evenly spaced. `uniform(low:, high:)` is `low + (high - low) · u`.
//! - **`normal`:** Box–Muller. Two uniforms `u1`, `u2` give
//!   `r = sqrt(-2 ln(1 - u1))`, then `z0 = r cos(2π u2)` and
//!   `z1 = r sin(2π u2)`; `1 - u1` is in `(0, 1]`, so the logarithm is
//!   finite. Both values are used, in order: `z1` is kept for the next draw
//!   of the same precision. The arithmetic is in `f64`; an `f32` draw uses
//!   24-bit uniforms and is rounded to `f32`.
//!
//! - **`randint` in `[0, s)`:** Lemire's multiply-and-reject method on one
//!   64-bit draw `x`: the 128-bit product `m = x · s` gives the result
//!   `⌊m / 2^64⌋`. Its low half `l = m mod 2^64` decides acceptance: a draw
//!   whose `l` is below `t = (2^64 − s) mod s` is rejected and redrawn,
//!   which removes exactly the `2^64 mod s` draws that would make some
//!   results more likely than others. The result is unbiased, and uses
//!   integers only.
//! - **`sample`** uses one `f64` uniform (53 bits) per row.
//!
//! Each built-in takes its draws from the same stream in program order, so a
//! seed fixes every draw of a run. The integer part is exactly reproducible
//! everywhere, and so is every `randint` draw. `ln`, `cos` and `sin`
//! come from the platform's math library, which may differ in the last bit
//! between systems; one system always gives the same numbers for a seed.

/// SplitMix64: one step.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The generator.
#[derive(Debug, Clone)]
pub struct Rng {
    s: [u64; 4],
    /// The second value of the last Box–Muller pair, if not used yet, and
    /// whether it was drawn for an `f64`.
    spare: Option<(f64, bool)>,
}

impl Rng {
    /// A generator seeded with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut sm = seed;
        let s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        Self { s, spare: None }
    }

    /// The next 64 random bits (xoshiro256**).
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// A uniform value in `[0, 1)`: 53 bits for `f64`, 24 for `f32`.
    pub fn unit(&mut self, f64_precision: bool) -> f64 {
        let x = self.next_u64();
        if f64_precision {
            (x >> 11) as f64 * 2f64.powi(-53)
        } else {
            (x >> 40) as f64 * 2f64.powi(-24)
        }
    }

    /// A value in `[0, s)`, every one equally likely (Lemire's method; see
    /// the module docs). `s` must be at least 1.
    pub fn below(&mut self, s: u64) -> u64 {
        let s = s.max(1);
        let mut m = u128::from(self.next_u64()) * u128::from(s);
        if (m as u64) < s {
            let t = s.wrapping_neg() % s;
            while (m as u64) < t {
                m = u128::from(self.next_u64()) * u128::from(s);
            }
        }
        (m >> 64) as u64
    }

    /// A standard normal value (Box–Muller), for an `f64` or not.
    pub fn normal(&mut self, f64_precision: bool) -> f64 {
        if let Some((z, p)) = self.spare.take() {
            if p == f64_precision {
                return z;
            }
        }
        let u1 = self.unit(f64_precision);
        let u2 = self.unit(f64_precision);
        let r = (-2.0 * (1.0 - u1).ln()).sqrt();
        let angle = 2.0 * std::f64::consts::PI * u2;
        let (z0, z1) = (r * angle.cos(), r * angle.sin());
        self.spare = Some((z1, f64_precision));
        z0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_and_xoshiro_match_their_reference_outputs() {
        // SplitMix64 from 0: the reference sequence.
        let mut s = 0u64;
        assert_eq!(splitmix64(&mut s), 0xE220_A839_7B1D_CDAF);
        assert_eq!(splitmix64(&mut s), 0x6E78_9E6A_A1B9_65F4);
        // xoshiro256** from state [1, 2, 3, 4]: the reference's first
        // outputs.
        let mut r = Rng {
            s: [1, 2, 3, 4],
            spare: None,
        };
        assert_eq!(r.next_u64(), 11_520);
        assert_eq!(r.next_u64(), 0);
        assert_eq!(r.next_u64(), 1_509_978_240);
        assert_eq!(r.next_u64(), 1_215_971_899_390_074_240);
    }

    /// `tests/efe/rng.efe` is this module in Efe, built on the wrapping
    /// operations (decision 284): the same draws for many seeds and spans.
    #[test]
    fn the_efe_version_gives_the_same_draws() {
        const N: usize = 25;
        let mut seeds = vec![0, 1, 7, u64::MAX, 1 << 63, 0x0123_4567_89AB_CDEF];
        let mut state = 0x5EED_2026_1223;
        seeds.extend((0..34).map(|_| splitmix64(&mut state)));
        // Spans that never, rarely and often reject a draw.
        let spans = [1, 6, 1_000_000, (1 << 32) + 1, (1 << 63) + 1, u64::MAX];
        let mut calls = String::new();
        let mut want = String::new();
        for (i, seed) in seeds.into_iter().enumerate() {
            let span = spans[i % spans.len()];
            calls += &format!("    stream({seed}, {N}, {span});\n");
            let mut r = Rng::new(seed);
            for _ in 0..N {
                want += &format!("{}\n", r.next_u64());
            }
            for _ in 0..N {
                want += &format!("{}\n", r.below(span));
            }
            for _ in 0..N {
                want += &format!("{}\n", r.unit(true).to_bits());
            }
        }
        let got = crate::testing::run_with(include_str!("../tests/efe/rng.efe"), &calls);
        assert_eq!(got, want);
    }

    #[test]
    fn a_seed_fixes_the_stream() {
        let (mut a, mut b, mut c) = (Rng::new(7), Rng::new(7), Rng::new(8));
        let xa: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let xb: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        let xc: Vec<u64> = (0..8).map(|_| c.next_u64()).collect();
        assert_eq!(xa, xb);
        assert_ne!(xa, xc);
    }

    #[test]
    fn uniforms_are_in_range_and_normals_are_standard() {
        let mut r = Rng::new(0);
        let n = 20_000;
        let mut sum = 0.0;
        for _ in 0..n {
            let u = r.unit(false);
            assert!((0.0..1.0).contains(&u));
            assert_eq!(u, f64::from(u as f32), "an f32 uniform is exact");
            sum += u;
        }
        assert!((sum / f64::from(n) - 0.5).abs() < 0.01);
        let (mut s1, mut s2) = (0.0, 0.0);
        for _ in 0..n {
            let z = r.normal(true);
            s1 += z;
            s2 += z * z;
        }
        let mean = s1 / f64::from(n);
        let var = s2 / f64::from(n) - mean * mean;
        assert!(mean.abs() < 0.03, "{mean}");
        assert!((var - 1.0).abs() < 0.05, "{var}");
    }

    #[test]
    fn below_matches_an_independent_reference() {
        // A separate Python implementation of SplitMix64 seeding,
        // xoshiro256** and Lemire's method (record 2026-12-17-stage-4-text,
        // section 6) gives these draws. They use integers only, so they are
        // the same on every system.
        let mut r = Rng::new(7);
        let got: Vec<u64> = (0..5).map(|_| r.below(1_000_000)).collect();
        assert_eq!(got, [700_576, 278_751, 839_627, 981_097, 990_860]);
        // A span just past 2^63 rejects about half of all draws, so this
        // also runs the rejection loop.
        let mut r = Rng::new(1);
        let got: Vec<u64> = (0..4).map(|_| r.below((1 << 63) + 1)).collect();
        assert_eq!(
            got,
            [
                4_800_180_567_299_270_261,
                5_295_190_459_760_845_450,
                3_609_369_285_294_772_691,
                3_515_805_966_490_203_214
            ]
        );
    }

    #[test]
    fn below_is_in_range_and_even() {
        let mut r = Rng::new(11);
        assert_eq!(r.below(1), 0);
        let n = 60_000;
        let mut counts = [0u32; 6];
        for _ in 0..n {
            let x = r.below(6);
            counts[usize::try_from(x).expect("small")] += 1;
        }
        // Pearson's χ² with 5 degrees of freedom: 20.5 is its 0.999 quantile.
        let expected = f64::from(n) / 6.0;
        let chi2: f64 = counts
            .iter()
            .map(|&c| (f64::from(c) - expected).powi(2) / expected)
            .sum();
        assert!(chi2 < 20.5, "{counts:?}: χ² = {chi2}");
    }

    #[test]
    fn box_muller_uses_both_values_of_a_pair() {
        let mut a = Rng::new(3);
        let first = a.normal(false);
        let second = a.normal(false);
        // The same two uniforms, by hand.
        let mut b = Rng::new(3);
        let (u1, u2) = (b.unit(false), b.unit(false));
        let r = (-2.0 * (1.0 - u1).ln()).sqrt();
        let angle = 2.0 * std::f64::consts::PI * u2;
        assert_eq!(first, r * angle.cos());
        assert_eq!(second, r * angle.sin());
    }
}

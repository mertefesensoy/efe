//! Sizes: polynomials with integer coefficients over named sizes.
//!
//! A tensor dimension is a [`Dim`]: either unknown (`_`, matching anything), or
//! a [`Poly`] such as `B`, `512`, `4 * D` or `B * T - 1`. Polynomials are kept
//! in a normal form, so two sizes written differently but equal as
//! polynomials compare equal: `B * T` is `T * B`, and `D + D` is `2 * D`.
//!
//! # Normal form
//!
//! A polynomial is a sum of terms `c · a₁ · a₂ · … · aₖ`: a nonzero integer
//! coefficient `c` times a monomial, a sorted multiset of [`Atom`]s. The terms
//! are sorted by monomial, at most one per monomial, and none has coefficient
//! 0. The zero polynomial has no terms. Two polynomials are equal exactly when
//! their term lists are equal.
//!
//! # Bounds
//!
//! Coefficients are `i64`, and every operation is checked: an overflow is
//! [`DimError::Overflow`]. A product of sums can grow quickly (`(A + B) * (A +
//! B) * …` doubles its terms each time), so a result with more than
//! [`MAX_TERMS`] terms is [`DimError::TooComplex`]. Either way the caller
//! reports one error and treats the size as unknown.

use std::fmt::Write as _;

use efe_resolve::DefId;

/// The most terms a size may have.
pub const MAX_TERMS: usize = 64;

/// A named size inside a polynomial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Atom {
    /// A declared size: a dimension variable or a constant, by its declaration.
    /// Inside its own function a dimension variable is one fixed, unknown
    /// size; a constant compares by its value.
    Name(DefId),
    /// A callee's size being inferred at one call, numbered per call.
    Fresh(u32),
}

/// Why an operation on sizes failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimError {
    /// A coefficient left the `i64` range.
    Overflow,
    /// The result would have more than [`MAX_TERMS`] terms.
    TooComplex,
}

/// A monomial: a sorted multiset of atoms. Empty for the constant term.
type Mono = Vec<Atom>;

/// A polynomial in normal form (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub struct Poly {
    terms: Vec<(Mono, i64)>,
}

/// What a size comes to while a program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeValue {
    /// It names a size that nothing has bound yet, so it says nothing.
    Unknown,
    /// This, which no dimension has if it is negative.
    Is(i64),
    /// It leaves `i64`, so no dimension has it.
    TooLarge,
}

/// A term as it is printed.
struct Term {
    /// `B * T`.
    names: String,
    atoms: Vec<Atom>,
    c: i64,
}

/// One dimension of a tensor: a size, or unknown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Dim {
    /// A known size.
    Known(Poly),
    /// `_`: any size. Gradual: it matches every size.
    Unknown,
}

impl Dim {
    /// The size `n`.
    #[must_use]
    pub fn constant(n: i64) -> Self {
        Self::Known(Poly::constant(n))
    }

    /// The size named by `atom`.
    #[must_use]
    pub fn atom(atom: Atom) -> Self {
        Self::Known(Poly::atom(atom))
    }

    /// The polynomial, if known.
    #[must_use]
    pub fn poly(&self) -> Option<&Poly> {
        match self {
            Self::Known(p) => Some(p),
            Self::Unknown => None,
        }
    }
}

impl Poly {
    /// The constant polynomial `n`.
    #[must_use]
    pub fn constant(n: i64) -> Self {
        if n == 0 {
            Self::default()
        } else {
            Self {
                terms: vec![(Vec::new(), n)],
            }
        }
    }

    /// The polynomial `1 · atom`.
    #[must_use]
    pub fn atom(atom: Atom) -> Self {
        Self {
            terms: vec![(vec![atom], 1)],
        }
    }

    /// The value, if the polynomial has no atoms.
    #[must_use]
    pub fn as_constant(&self) -> Option<i64> {
        match self.terms.as_slice() {
            [] => Some(0),
            [(mono, c)] if mono.is_empty() => Some(*c),
            _ => None,
        }
    }

    /// The size with each atom's value from `value`, which gives `None` for one that
    /// isn't known yet. It is computed as it is printed, from left to right, products
    /// before sums, and past `i64` at any step it is [`SizeValue::TooLarge`]
    /// (decision 300).
    pub fn value(
        &self,
        value: &mut impl FnMut(Atom) -> Option<i128>,
        name: &impl Fn(Atom) -> String,
    ) -> SizeValue {
        // No step can be larger than the sum of all magnitudes. If that fits, as it
        // nearly always does, the order doesn't matter.
        let (mut sum, mut most) = (0_i128, 0_i128);
        let mut fits = true;
        for (mono, c) in &self.terms {
            let (mut term, mut size) = (i128::from(*c), i128::from(c.unsigned_abs()));
            for &atom in mono {
                let Some(x) = value(atom) else {
                    return SizeValue::Unknown;
                };
                fits &= i64::try_from(x).is_ok();
                term = term.saturating_mul(x);
                size = size.saturating_mul(x.saturating_abs().max(1));
            }
            sum = sum.saturating_add(term);
            most = most.saturating_add(size);
        }
        if !fits {
            return SizeValue::TooLarge;
        }
        if most <= i128::from(i64::MAX) {
            return i64::try_from(sum).map_or(SizeValue::TooLarge, SizeValue::Is);
        }
        let mut step = || -> Option<i64> {
            let mut sum = 0_i64;
            for t in self.printed(name) {
                let mut term = i64::try_from(t.c.unsigned_abs()).ok()?;
                for atom in t.atoms {
                    term = term.checked_mul(i64::try_from(value(atom)?).ok()?)?;
                }
                sum = if t.c < 0 {
                    sum.checked_sub(term)?
                } else {
                    sum.checked_add(term)?
                };
            }
            Some(sum)
        };
        step().map_or(SizeValue::TooLarge, SizeValue::Is)
    }

    /// The atom, if the polynomial is exactly `1 · atom`: a plain name.
    #[must_use]
    pub fn as_atom(&self) -> Option<Atom> {
        match self.terms.as_slice() {
            [(mono, 1)] if mono.len() == 1 => Some(mono[0]),
            _ => None,
        }
    }

    /// Every atom that occurs, in order, with repeats.
    pub fn atoms(&self) -> impl Iterator<Item = Atom> + '_ {
        self.terms.iter().flat_map(|(mono, _)| mono.iter().copied())
    }

    /// `self + other`.
    ///
    /// # Errors
    ///
    /// [`DimError`] on overflow or too many terms.
    pub fn add(&self, other: &Self) -> Result<Self, DimError> {
        let mut terms: Vec<(Mono, i64)> = Vec::with_capacity(self.terms.len() + other.terms.len());
        let (mut i, mut j) = (0, 0);
        while i < self.terms.len() || j < other.terms.len() {
            let take_left = j == other.terms.len()
                || (i < self.terms.len() && self.terms[i].0 < other.terms[j].0);
            let take_right = i == self.terms.len()
                || (j < other.terms.len() && other.terms[j].0 < self.terms[i].0);
            if take_left {
                terms.push(self.terms[i].clone());
                i += 1;
            } else if take_right {
                terms.push(other.terms[j].clone());
                j += 1;
            } else {
                let c = self.terms[i]
                    .1
                    .checked_add(other.terms[j].1)
                    .ok_or(DimError::Overflow)?;
                if c != 0 {
                    terms.push((self.terms[i].0.clone(), c));
                }
                i += 1;
                j += 1;
            }
        }
        check_terms(Self { terms })
    }

    /// `-self`.
    ///
    /// # Errors
    ///
    /// [`DimError::Overflow`] for `i64::MIN`.
    pub fn neg(&self) -> Result<Self, DimError> {
        let terms = self
            .terms
            .iter()
            .map(|(m, c)| c.checked_neg().map(|c| (m.clone(), c)))
            .collect::<Option<Vec<_>>>()
            .ok_or(DimError::Overflow)?;
        Ok(Self { terms })
    }

    /// `self - other`.
    ///
    /// # Errors
    ///
    /// [`DimError`] on overflow or too many terms.
    pub fn sub(&self, other: &Self) -> Result<Self, DimError> {
        self.add(&other.neg()?)
    }

    /// `self * other`.
    ///
    /// # Errors
    ///
    /// [`DimError`] on overflow or too many terms.
    pub fn mul(&self, other: &Self) -> Result<Self, DimError> {
        if self.terms.len().saturating_mul(other.terms.len()) > MAX_TERMS * MAX_TERMS {
            return Err(DimError::TooComplex);
        }
        let mut sum = Self::default();
        for (ma, ca) in &self.terms {
            let mut row = Vec::with_capacity(other.terms.len());
            for (mb, cb) in &other.terms {
                let c = ca.checked_mul(*cb).ok_or(DimError::Overflow)?;
                let mut mono: Mono = ma.iter().chain(mb.iter()).copied().collect();
                mono.sort_unstable();
                row.push((mono, c));
            }
            // A row's monomials may repeat (`A * (A + A)` can't, since the
            // other side is normal, but sort and merge to be safe).
            row.sort_by(|a, b| a.0.cmp(&b.0));
            let mut merged: Vec<(Mono, i64)> = Vec::with_capacity(row.len());
            for (mono, c) in row {
                match merged.last_mut() {
                    Some(last) if last.0 == mono => {
                        last.1 = last.1.checked_add(c).ok_or(DimError::Overflow)?;
                    }
                    _ => merged.push((mono, c)),
                }
            }
            merged.retain(|(_, c)| *c != 0);
            sum = sum.add(&Self { terms: merged })?;
        }
        Ok(sum)
    }

    /// Replaces atoms: `f(atom)` gives the polynomial to put in its place, or
    /// `None` to keep the atom.
    ///
    /// # Errors
    ///
    /// [`DimError`] on overflow or too many terms.
    pub fn substitute(&self, f: &mut impl FnMut(Atom) -> Option<Self>) -> Result<Self, DimError> {
        let mut sum = Self::default();
        for (mono, c) in &self.terms {
            let mut term = Self::constant(*c);
            for &atom in mono {
                let factor = f(atom).unwrap_or_else(|| Self::atom(atom));
                term = term.mul(&factor)?;
            }
            sum = sum.add(&term)?;
        }
        Ok(sum)
    }

    /// The terms in the order they are printed in.
    fn printed(&self, name: &impl Fn(Atom) -> String) -> Vec<Term> {
        let mut terms: Vec<Term> = self
            .terms
            .iter()
            .map(|(mono, c)| {
                let mut named: Vec<(String, Atom)> = mono.iter().map(|&a| (name(a), a)).collect();
                named.sort();
                let (names, atoms): (Vec<String>, Vec<Atom>) = named.into_iter().unzip();
                Term {
                    names: names.join(" * "),
                    atoms,
                    c: *c,
                }
            })
            .collect();
        terms.sort_by(|a, b| {
            (b.atoms.len().cmp(&a.atoms.len())).then_with(|| a.names.cmp(&b.names))
        });
        terms
    }

    /// Writes the polynomial: `4 * D`, `B * T - 1`, `-D`, `0`. Atoms are named
    /// by `name`; within a term they are sorted by name, and terms of higher
    /// degree come first, so the text is deterministic.
    pub fn write(&self, out: &mut String, name: &impl Fn(Atom) -> String) {
        if self.terms.is_empty() {
            out.push('0');
            return;
        }
        for (i, Term { names, atoms, c }) in self.printed(name).iter().enumerate() {
            let negative = *c < 0;
            let magnitude = c.unsigned_abs();
            if i == 0 {
                if negative {
                    out.push('-');
                }
            } else {
                out.push_str(if negative { " - " } else { " + " });
            }
            if atoms.is_empty() {
                let _ = write!(out, "{magnitude}");
            } else if magnitude == 1 {
                out.push_str(names);
            } else {
                let _ = write!(out, "{magnitude} * {names}");
            }
        }
    }
}

/// Fails if `p` has too many terms.
fn check_terms(p: Poly) -> Result<Poly, DimError> {
    if p.terms.len() > MAX_TERMS {
        Err(DimError::TooComplex)
    } else {
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(n: u32) -> Poly {
        Poly::atom(Atom::Name(DefId(n)))
    }

    fn text(p: &Poly) -> String {
        let mut out = String::new();
        p.write(&mut out, &|atom| match atom {
            Atom::Name(DefId(n)) => ["B", "T", "D", "V"][n as usize].to_owned(),
            Atom::Fresh(n) => format!("?{n}"),
        });
        out
    }

    #[test]
    fn normal_form_makes_equal_sizes_equal() {
        let bt = a(0).mul(&a(1)).unwrap();
        let tb = a(1).mul(&a(0)).unwrap();
        assert_eq!(bt, tb);
        let dd = a(2).add(&a(2)).unwrap();
        assert_eq!(dd, Poly::constant(2).mul(&a(2)).unwrap());
        assert_eq!(a(2).sub(&a(2)).unwrap(), Poly::constant(0));
        assert_eq!(a(2).sub(&a(2)).unwrap().as_constant(), Some(0));
    }

    #[test]
    fn writing() {
        assert_eq!(text(&Poly::constant(4).mul(&a(2)).unwrap()), "4 * D");
        let bt1 = a(0).mul(&a(1)).unwrap().sub(&Poly::constant(1)).unwrap();
        assert_eq!(text(&bt1), "B * T - 1");
        assert_eq!(text(&a(2).neg().unwrap()), "-D");
        assert_eq!(text(&Poly::constant(0)), "0");
        assert_eq!(text(&a(1).sub(&Poly::constant(1)).unwrap()), "T - 1");
    }

    #[test]
    fn substitution_folds_constants() {
        // 4 * D with D = 512 is 2048.
        let p = Poly::constant(4).mul(&a(2)).unwrap();
        let folded = p
            .substitute(&mut |atom| (atom == Atom::Name(DefId(2))).then(|| Poly::constant(512)))
            .unwrap();
        assert_eq!(folded.as_constant(), Some(2048));
    }

    #[test]
    fn overflow_and_blowup_are_errors() {
        let big = Poly::constant(i64::MAX);
        assert_eq!(big.add(&Poly::constant(1)), Err(DimError::Overflow));
        assert_eq!(Poly::constant(i64::MIN).neg(), Err(DimError::Overflow));
        // (B + T) ^ 7 has 8 terms; with four atoms the terms grow fast.
        let sum = a(0)
            .add(&a(1))
            .unwrap()
            .add(&a(2))
            .unwrap()
            .add(&a(3))
            .unwrap();
        let mut p = sum.clone();
        let mut failed = false;
        for _ in 0..20 {
            match p.mul(&sum) {
                Ok(next) => p = next,
                Err(e) => {
                    assert_eq!(e, DimError::TooComplex);
                    failed = true;
                    break;
                }
            }
        }
        assert!(failed, "the product never became too complex");
    }

    #[test]
    fn plain_names_and_constants() {
        assert_eq!(a(3).as_atom(), Some(Atom::Name(DefId(3))));
        assert_eq!(Poly::constant(2).mul(&a(3)).unwrap().as_atom(), None);
        assert_eq!(Poly::constant(7).as_constant(), Some(7));
        assert_eq!(a(0).as_constant(), None);
    }

    /// `text` in `i64`, one step after another, as section 6 of the IR's specification
    /// says; `None` if a step overflows.
    fn compute(text: &str, value: &[i64; 4]) -> Option<i64> {
        let (mut sum, mut negative) = (0_i64, text.starts_with('-'));
        for (i, word) in text
            .trim_start_matches('-')
            .split_inclusive([' '])
            .collect::<String>()
            .replace(" * ", "*")
            .split(' ')
            .enumerate()
        {
            if i % 2 == 1 {
                negative = word == "-";
                continue;
            }
            let mut term = None::<i64>;
            for f in word.split('*') {
                let x = match f {
                    "B" => value[0],
                    "T" => value[1],
                    "D" => value[2],
                    "V" => value[3],
                    n => n.parse().ok()?,
                };
                term = Some(term.map_or(Some(x), |t| t.checked_mul(x))?);
            }
            let term = term?;
            sum = if negative {
                sum.checked_sub(term)?
            } else {
                sum.checked_add(term)?
            };
        }
        Some(sum)
    }

    #[test]
    fn a_size_is_computed_as_it_is_printed() {
        let mut state = 0x5EED_2026_1224_u64;
        let mut next = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).expect("31 bits") % n
        };
        let large = [
            0,
            1,
            2,
            3,
            5,
            -1,
            -7,
            1 << 20,
            1 << 31,
            1 << 32,
            1 << 40,
            1 << 62,
            i64::MAX - 1,
            i64::MAX,
            i64::MIN,
        ];
        let (mut fine, mut too_large) = (0, 0);
        for _ in 0..40_000 {
            let mut p = Poly::default();
            for _ in 0..=next(4) {
                let mut term = Poly::constant([1, 1, -1, 2, -3, 7, 1 << 33][next(7)]);
                for _ in 0..next(4) {
                    term = term
                        .mul(&a(u32::try_from(next(4)).expect("small")))
                        .expect("small");
                }
                p = p.add(&term).expect("small");
            }
            let value: [i64; 4] = std::array::from_fn(|_| large[next(large.len())]);
            let name = |atom| match atom {
                Atom::Name(DefId(n)) => ["B", "T", "D", "V"][n as usize].to_owned(),
                Atom::Fresh(_) => "_".to_owned(),
            };
            let got = p.value(
                &mut |atom| match atom {
                    Atom::Name(DefId(n)) => Some(value[n as usize].into()),
                    Atom::Fresh(_) => None,
                },
                &name,
            );
            let want = compute(&text(&p), &value);
            assert_eq!(
                got,
                want.map_or(SizeValue::TooLarge, SizeValue::Is),
                "{} {value:?}",
                text(&p)
            );
            if want.is_some() {
                fine += 1
            } else {
                too_large += 1
            }
        }
        assert!(fine > 5_000 && too_large > 5_000, "{fine} {too_large}");
        // One that isn't bound says nothing, whatever the others are.
        let p = a(0).mul(&a(1)).expect("small").add(&a(2)).expect("small");
        let got = p.value(
            &mut |atom| (atom != Atom::Name(DefId(2))).then_some(1 << 40),
            &|_| String::new(),
        );
        assert_eq!(got, SizeValue::Unknown);
    }
}

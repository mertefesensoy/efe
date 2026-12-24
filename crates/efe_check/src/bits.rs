//! The rules of the bit operators (decisions 107 and 117) that the checker
//! and the interpreter share, with their messages, so a shift count is
//! judged the same way at compile time and when the program runs.
//!
//! The principle: **arithmetic operators are checked, bit operators work on
//! bits.** `<<` discards the bits it pushes out, and `>>` on a signed
//! integer copies the sign bit in (arithmetic shift), as in Rust. Only the
//! count is checked: it must lie in `0..width`.

use efe_parser::Dtype;

/// The width in bits of an integer dtype (`i4` is 4); `None` for a float.
#[must_use]
pub fn width(d: Dtype) -> Option<u32> {
    Some(match d {
        Dtype::I4 => 4,
        Dtype::I8 | Dtype::U8 => 8,
        Dtype::I16 | Dtype::U16 => 16,
        Dtype::I32 | Dtype::U32 => 32,
        Dtype::I64 | Dtype::U64 => 64,
        _ => return None,
    })
}

/// The unsigned integer type that holds the bits of a `d` (decisions 285 and
/// 286): the one of its width, which for an unsigned type is itself. `None`
/// for `i4`, since there is no 4-bit unsigned type.
#[must_use]
pub fn bits_type(d: Dtype) -> Option<Dtype> {
    Some(match d {
        Dtype::I4 => return None,
        Dtype::F8E4M3 | Dtype::F8E5M2 | Dtype::I8 | Dtype::U8 => Dtype::U8,
        Dtype::F16 | Dtype::Bf16 | Dtype::I16 | Dtype::U16 => Dtype::U16,
        Dtype::F32 | Dtype::I32 | Dtype::U32 => Dtype::U32,
        Dtype::F64 | Dtype::I64 | Dtype::U64 => Dtype::U64,
    })
}

/// Why `to_bits` doesn't take a `ty` (`i4` or `bool`).
#[must_use]
pub fn no_bits(ty: &str) -> String {
    format!("`to_bits` doesn't apply to `{ty}`: no unsigned integer type has its width")
}

/// The error for `to_bits` of a number whose type nothing fixes (decision
/// 287).
pub const UNTYPED_BITS: &str =
    "`to_bits` needs a number with a type, since the type decides the bits";

/// The error for `name`, a wrapping operation, between two numbers whose
/// type nothing fixes (decision 287).
#[must_use]
pub fn untyped_wrapping(name: &str) -> String {
    format!("`{name}` needs a type on one side at least, since the type decides where it wraps")
}

/// True for the five signed integer dtypes (`i4` to `i64`).
#[must_use]
pub fn is_signed(d: Dtype) -> bool {
    matches!(
        d,
        Dtype::I4 | Dtype::I8 | Dtype::I16 | Dtype::I32 | Dtype::I64
    )
}

/// What is wrong with shifting a value of type `ty` (named as in messages,
/// `u8`) and width `bits` by `count`, if anything.
#[must_use]
pub fn shift_error(count: i128, ty: &str, bits: u32) -> Option<String> {
    if count < 0 {
        return Some(format!("a shift count can't be negative: {count}"));
    }
    if count >= i128::from(bits) {
        return Some(format!(
            "shift count {count} is out of range for `{ty}`, which has {bits} bits: it must be 0 to {}",
            bits - 1
        ));
    }
    None
}

/// The hint for `x ^ y` on floats: `^` is exclusive or, not a power.
#[must_use]
pub fn caret_hint(lhs: &str, rhs: &str) -> String {
    format!("`^` is exclusive or; for a power, write `{lhs} ** {rhs}`")
}

/// `x ** y` for `y >= 0`, or `None` if no `i128` holds it.
#[must_use]
pub fn int_pow(x: i128, y: i128) -> Option<i128> {
    match u32::try_from(y) {
        Ok(y) => x.checked_pow(y),
        // The powers of 0, 1 and -1 repeat, so any exponent is fine.
        Err(_) if y > 0 && (-1..=1).contains(&x) => Some(if y % 2 == 0 { x * x } else { x }),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{shift_error, width};
    use efe_parser::Dtype;

    #[test]
    fn every_integer_has_a_width_and_floats_have_none() {
        for d in Dtype::ALL {
            assert_eq!(width(d).is_some(), !d.is_float(), "{}", d.as_str());
        }
        assert_eq!(width(Dtype::I4), Some(4));
        assert_eq!(width(Dtype::U64), Some(64));
    }

    #[test]
    fn counts_from_zero_to_width_minus_one() {
        assert_eq!(shift_error(0, "u8", 8), None);
        assert_eq!(shift_error(7, "u8", 8), None);
        assert_eq!(
            shift_error(8, "u8", 8).as_deref(),
            Some("shift count 8 is out of range for `u8`, which has 8 bits: it must be 0 to 7")
        );
        assert_eq!(
            shift_error(-1, "i4", 4).as_deref(),
            Some("a shift count can't be negative: -1")
        );
        assert_eq!(shift_error(3, "i4", 4), None);
        assert!(shift_error(4, "i4", 4).is_some());
    }
}

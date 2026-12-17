//! The value of an integer literal's digits.

/// The value of an [`Int`](crate::TokenKind::Int) token's digits: decimal
/// (`1_000`), hex (`0x3F`), octal (`0o17`) or binary (`0b1010`), `_`
/// separators ignored. `None` if the value doesn't fit a `u128` (nothing in
/// Efe holds one that large) or if `digits` isn't such a literal.
///
/// Every stage that needs a literal's value reads it here, so a radix
/// literal means the same thing to the checker, the IR and the interpreter.
/// A leading zero alone is decimal: `017` is 17 (decision 116).
///
/// ```
/// use efe_lexer::int_value;
///
/// assert_eq!(int_value("1_000"), Some(1000));
/// assert_eq!(int_value("0xFF"), Some(255));
/// assert_eq!(int_value("0b1010_1010"), Some(170));
/// assert_eq!(int_value("0o17"), Some(15));
/// assert_eq!(int_value("017"), Some(17));
/// assert_eq!(int_value("0x"), None);
/// ```
#[must_use]
pub fn int_value(digits: &str) -> Option<u128> {
    let (base, body) = match digits.get(..2) {
        Some("0x") => (16, digits.get(2..)?),
        Some("0o") => (8, digits.get(2..)?),
        Some("0b") => (2, digits.get(2..)?),
        _ => (10, digits),
    };
    let clean: String = body.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() || !clean.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    u128::from_str_radix(&clean, base).ok()
}

#[cfg(test)]
mod tests {
    use super::int_value;

    #[test]
    fn every_base_and_the_largest_values() {
        assert_eq!(int_value("0"), Some(0));
        assert_eq!(int_value("0x0"), Some(0));
        assert_eq!(int_value("0xdead_BEEF"), Some(0xDEAD_BEEF));
        assert_eq!(
            int_value("0xFFFF_FFFF_FFFF_FFFF"),
            Some(u128::from(u64::MAX))
        );
        assert_eq!(int_value("0b1"), Some(1));
        assert_eq!(int_value("0o777"), Some(511));
        assert_eq!(int_value(&format!("0x{}", "F".repeat(32))), Some(u128::MAX));
        assert_eq!(int_value(&format!("0x1{}", "0".repeat(32))), None);
        assert_eq!(int_value("340282366920938463463374607431768211456"), None);
    }

    #[test]
    fn rejects_what_isnt_an_integer_literal() {
        for bad in [
            "", "0b", "0b2", "0o8", "0xg", "1.5", "1e3", "-1", "0X1F", "x",
        ] {
            assert_eq!(int_value(bad), None, "{bad}");
        }
    }
}

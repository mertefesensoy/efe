//! Escape processing for string literal payloads.

use std::borrow::Cow;

/// Processes the escapes in a string literal's raw payload (the text between the
/// quotes, as held by [`TokenKind::Str`](crate::TokenKind::Str)).
///
/// | escape | becomes        |
/// |--------|----------------|
/// | `\n`   | line feed      |
/// | `\t`   | tab            |
/// | `\r`   | carriage return|
/// | `\0`   | NUL            |
/// | `\\`   | `\`            |
/// | `\"`   | `"`            |
///
/// Returns `Cow::Borrowed(raw)` when `raw` has no backslash, so the common case
/// allocates nothing. The lexer only produces `Str` tokens whose escapes are all
/// valid; given anything else, `unescape` keeps an invalid escape such as `\q` or a
/// trailing `\` verbatim rather than failing. Never panics.
#[must_use]
pub fn unescape(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\\') {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::unescape;
    use std::borrow::Cow;

    #[test]
    fn borrows_without_backslash() {
        assert!(matches!(
            unescape("plain θ text"),
            Cow::Borrowed("plain θ text")
        ));
        assert!(matches!(unescape(""), Cow::Borrowed("")));
    }

    #[test]
    fn processes_every_escape() {
        let out = unescape(r#"a\nb\tc\rd\0e\\f\"g"#);
        assert!(matches!(out, Cow::Owned(_)));
        assert_eq!(out, "a\nb\tc\rd\0e\\f\"g");
    }

    #[test]
    fn keeps_invalid_escapes_verbatim() {
        assert_eq!(unescape(r"\q"), r"\q");
        assert_eq!(unescape(r"end\"), r"end\");
        assert_eq!(unescape(r"\θ"), r"\θ");
    }
}

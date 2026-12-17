//! Escape processing for string literal payloads, and its inverse.

use std::borrow::Cow;

use crate::chars::is_invisible;

/// Processes the escapes in a string literal's raw payload (the text between the
/// quotes, as held by [`TokenKind::Str`](crate::TokenKind::Str)).
///
/// | escape     | becomes                              |
/// |------------|--------------------------------------|
/// | `\n`       | line feed                            |
/// | `\t`       | tab                                  |
/// | `\r`       | carriage return                      |
/// | `\0`       | NUL                                  |
/// | `\\`       | `\`                                  |
/// | `\"`       | `"`                                  |
/// | `\u{1F600}`| the character with that code point   |
///
/// Returns `Cow::Borrowed(raw)` when `raw` has no backslash, so the common case
/// allocates nothing. The lexer only produces `Str` tokens whose escapes are all
/// valid; given anything else, `unescape` keeps an invalid escape such as `\q`,
/// `\u{D800}` or a trailing `\` verbatim rather than failing. Never panics.
#[must_use]
pub fn unescape(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\\') {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        out.push_str(rest.get(..at).unwrap_or(""));
        let after = rest.get(at + 1..).unwrap_or("");
        let mut chars = after.chars();
        let (text, used): (Option<char>, usize) = match chars.next() {
            Some('n') => (Some('\n'), 1),
            Some('t') => (Some('\t'), 1),
            Some('r') => (Some('\r'), 1),
            Some('0') => (Some('\0'), 1),
            Some('\\') => (Some('\\'), 1),
            Some('"') => (Some('"'), 1),
            Some('u') => match unicode_escape(after.get(1..).unwrap_or("")) {
                Some((c, len)) => (Some(c), 1 + len),
                None => (None, 0),
            },
            _ => (None, 0),
        };
        match text {
            Some(c) => {
                out.push(c);
                rest = after.get(used..).unwrap_or("");
            }
            None => {
                // Not an escape: keep the backslash, and go on after it.
                out.push('\\');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The character a `\u{…}` escape names and the bytes it takes after the
/// `\u`, given the text after the `\u`; `None` unless it is `{`, one to six
/// hex digits naming a Unicode scalar value, and `}`.
fn unicode_escape(after_u: &str) -> Option<(char, usize)> {
    let inner = after_u.strip_prefix('{')?;
    let close = inner.find('}')?;
    let hex = inner.get(..close)?;
    if hex.is_empty() || hex.len() > 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
    Some((c, close + 2))
}

/// Writes `text` as a string literal's payload: the inverse of [`unescape`].
///
/// `"` and `\` are escaped, and so are line feed, tab, carriage return and
/// NUL (`\n \t \r \0`). Every other control or invisible character (the
/// lexer's own fixed table: C0 and C1 controls, zero-width and bidi controls,
/// the BOM, variation selectors, …) becomes `\u{…}` in lowercase hex, so it
/// can be seen; everything else is written as itself. The result depends on
/// nothing but `text`, never on the Rust version's Unicode tables, which is
/// why `efe ir` uses it for string constants instead of Rust's `{:?}`.
///
/// For every `text`: `unescape(&escape(text)) == text`, and `"` followed by
/// `escape(text)` and `"` lexes as one [`Str`](crate::TokenKind::Str) token.
/// Returns `Cow::Borrowed(text)` when nothing needs escaping.
///
/// ```
/// use efe_lexer::{escape, unescape};
///
/// let text = "tab\there \"quoted\" \u{200B}";
/// assert_eq!(escape(text), r#"tab\there \"quoted\" \u{200b}"#);
/// assert_eq!(unescape(&escape(text)), text);
/// ```
#[must_use]
pub fn escape(text: &str) -> Cow<'_, str> {
    if !text.chars().any(needs_escape) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            c if is_invisible(c) => {
                out.push_str("\\u{");
                out.push_str(&format!("{:x}", u32::from(c)));
                out.push('}');
            }
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn needs_escape(c: char) -> bool {
    matches!(c, '"' | '\\') || is_invisible(c)
}

#[cfg(test)]
mod tests {
    use super::{escape, unescape};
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
        let out = unescape(r#"a\nb\tc\rd\0e\\f\"g\u{15E}h\u{1F600}"#);
        assert!(matches!(out, Cow::Owned(_)));
        assert_eq!(out, "a\nb\tc\rd\0e\\f\"gŞh😀");
    }

    #[test]
    fn keeps_invalid_escapes_verbatim() {
        assert_eq!(unescape(r"\q"), r"\q");
        assert_eq!(unescape(r"end\"), r"end\");
        assert_eq!(unescape(r"\θ"), r"\θ");
        assert_eq!(unescape(r"\u{D800}"), r"\u{D800}");
        assert_eq!(unescape(r"\u{110000}"), r"\u{110000}");
        assert_eq!(unescape(r"\u{}"), r"\u{}");
        assert_eq!(unescape(r"\u{0000041}"), r"\u{0000041}");
        assert_eq!(unescape(r"\u{41"), r"\u{41");
        assert_eq!(unescape(r"\u41"), r"\u41");
        assert_eq!(unescape(r"\\u{41}"), r"\u{41}");
    }

    #[test]
    fn escape_borrows_when_nothing_needs_it() {
        assert!(matches!(escape("Şensoy θ {x}"), Cow::Borrowed(_)));
    }

    #[test]
    fn escape_shows_invisible_characters() {
        assert_eq!(
            escape("\u{7}\u{7f}\u{85}\u{202e}\u{feff}"),
            r"\u{7}\u{7f}\u{85}\u{202e}\u{feff}"
        );
        assert_eq!(escape("a\"b\\c\n\t\r\0"), r#"a\"b\\c\n\t\r\0"#);
    }
}

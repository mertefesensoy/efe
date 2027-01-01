//! Hidden characters in a visible form, for everything an error shows from outside: source lines,
//! names, texts, arguments and file names.
//!
//! **The danger:** a terminal obeys a control character, so a line of a stranger's file could change
//! colours, or hide and fake what stands on the screen. And a character that turns the direction of
//! text makes a line look different from what it does. So an error shows both as `\u{…}`.
//!
//! [`is_hidden`] is the one place that decides which characters these are. Native programs have the
//! same rule in `runtime/report.efe`.

use std::borrow::Cow;

/// Whether an error shows `c` as `\u{…}`: control characters, and the invisible ones that change the
/// direction of text.
const fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1F}'
            | '\u{7F}'..='\u{9F}'
            | '\u{61C}'
            | '\u{200E}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `text` with each control character, and each invisible one that changes the direction of text, as
/// `\u{…}` in lowercase hex.
///
/// Whoever prints a name, a path or an argument in an error sends it through here. The result is one
/// line, because a line end counts as a control character. A `\` stays as it is, so a second pass
/// changes nothing. Returns `Cow::Borrowed(text)` when there is nothing to show.
///
/// This is for people to read, and can't be turned back: a text that really has the letters `\u{1b}`
/// looks the same. [`escape`](crate::escape) writes a literal.
///
/// ```
/// use efe_lexer::visible;
///
/// assert_eq!(visible("a\u{1b}[31mb"), r"a\u{1b}[31mb");
/// assert_eq!(visible("θ = 1"), "θ = 1");
/// ```
#[must_use]
pub fn visible(text: &str) -> Cow<'_, str> {
    shown(text, is_hidden)
}

/// The same for a source line, in which a tab stays: the line of carets has one in the same place.
pub(crate) fn visible_line(line: &str) -> Cow<'_, str> {
    shown(line, hidden_in_line)
}

/// How many characters `c` takes in a [`visible_line`].
pub(crate) fn width(c: char) -> usize {
    if hidden_in_line(c) {
        c.escape_unicode().len()
    } else {
        1
    }
}

const fn hidden_in_line(c: char) -> bool {
    is_hidden(c) && c != '\t'
}

fn shown(text: &str, hidden: fn(char) -> bool) -> Cow<'_, str> {
    if !text.chars().any(hidden) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if hidden(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::{visible, visible_line, width};
    use std::borrow::Cow;

    /// The ranges, written down a second time.
    const HIDDEN: [(u32, u32); 6] = [
        (0x00, 0x1F),
        (0x7F, 0x9F),
        (0x61C, 0x61C),
        (0x200E, 0x200F),
        (0x202A, 0x202E),
        (0x2066, 0x2069),
    ];

    #[test]
    fn exactly_these_characters_are_shown_by_their_number() {
        for c in '\0'..=char::MAX {
            let n = u32::from(c);
            let hidden = HIDDEN.iter().any(|&(low, high)| (low..=high).contains(&n));
            let itself = c.to_string();
            let number = format!("\\u{{{n:x}}}");
            let want = if hidden { &number } else { &itself };
            assert_eq!(visible(&itself), *want, "U+{n:04X}");
            let want = if c == '\t' { &itself } else { want };
            assert_eq!(visible_line(&itself), *want, "U+{n:04X}");
            assert_eq!(width(c), want.chars().count(), "U+{n:04X}");
        }
    }

    #[test]
    fn the_rest_of_the_text_stays() {
        assert_eq!(visible("ä\u{202e}\\\"\u{7}🦀"), r#"ä\u{202e}\"\u{7}🦀"#);
        // A space without width, and the mark of a byte order, don't change the direction.
        let plain = "θ \u{200b}\u{feff} \\u{1b}";
        assert!(matches!(visible(plain), Cow::Borrowed(t) if t == plain));
        let once = visible("\u{1b}[2J").into_owned();
        assert_eq!(visible(&once), once);
    }
}

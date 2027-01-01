//! A piece of the source in the words of an error.

use std::borrow::Cow;

use crate::chars::{is_line_break, is_whitespace};

/// How many characters a piece that went over several lines may have on one line.
const LONGEST: usize = 60;

/// `code`, a piece of the source, on one line, for a message or a hint that quotes it: as in
/// ``keep it: `xs = push(xs, 1)` ``.
///
/// Without this, [`visible`](crate::visible) would show a line end as `\u{a}`, though nobody has hidden
/// anything there. A hidden character inside the piece stays, so that it still becomes visible.
///
/// - A line end and the space around it become one space, and none behind `(` and `[` or in front of
///   `)`, `]` and `.`.
/// - A tab becomes a space. In a text it stays, and the error shows the `\u{9}` that Efe also reads.
/// - A piece over several lines gives `…` if it has a comment, which would swallow the rest, or if it is
///   longer than 60 characters on one line.
///
/// A piece on one line without a tab is borrowed as it is, however long.
///
/// ```
/// use efe_lexer::one_line;
///
/// assert_eq!(one_line("ones(4,\n        3)"), "ones(4, 3)");
/// assert_eq!(one_line("ones(4, // rows\n 3)"), "…");
/// ```
#[must_use]
pub fn one_line(code: &str) -> Cow<'_, str> {
    if !code.contains(|c| is_line_break(c) || c == '\t') {
        return Cow::Borrowed(code);
    }
    let several = code.contains(is_line_break);
    let mut out = String::with_capacity(code.len());
    let mut in_text = false;
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if is_line_break(c) {
            // A text ends with its line.
            in_text = false;
            out.truncate(out.trim_end_matches(is_whitespace).len());
            while chars.next_if(|&c| is_whitespace(c)).is_some() {}
            let open = out.is_empty() || out.ends_with(['(', '[']);
            let close = chars.peek().is_none_or(|&c| matches!(c, ')' | ']' | '.'));
            if !open && !close {
                out.push(' ');
            }
        } else if in_text {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next_if(|&c| !is_line_break(c)));
            }
            in_text = c != '"';
        } else if c == '/' && chars.peek() == Some(&'/') {
            return Cow::Borrowed("…");
        } else {
            in_text = c == '"';
            out.push(if c == '\t' { ' ' } else { c });
        }
    }
    if several && out.chars().count() > LONGEST {
        return Cow::Borrowed("…");
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::one_line;
    use std::borrow::Cow;

    #[test]
    fn a_piece_on_one_line_stays() {
        let long = "x + ".repeat(100);
        for code in [
            "",
            "a @ b",
            "f(\"// \\\" \u{202e}\u{1b}\")",
            "a  +  b",
            &long,
        ] {
            assert!(matches!(one_line(code), Cow::Borrowed(c) if c == code));
        }
    }

    #[test]
    fn line_ends_and_tabs_become_spaces() {
        for end in ["\n", "\r\n", "\r", " \t\n\n\t  "] {
            for (code, want) in [
                ("push(a,|\t\"y\")", "push(a, \"y\")"),
                ("[|    \"x\",|    \"y\"|]", "[\"x\", \"y\"]"),
                ("(true &&|   false)", "(true && false)"),
                ("x|    .T", "x.T"),
                ("if a {|  b|} else {|  c|}", "if a { b } else { c }"),
                ("a|", "a"),
                ("f(\"http://x\",|  1)", "f(\"http://x\", 1)"),
                ("f(\"\\\"//\",|  1)", "f(\"\\\"//\", 1)"),
            ] {
                assert_eq!(one_line(&code.replace('|', end)), want, "{code} {end:?}");
            }
        }
        assert_eq!(one_line("a\t+\tb"), "a + b");
    }

    /// The line end goes, and what somebody may have hidden stays for the visible form.
    #[test]
    fn hidden_characters_stay() {
        assert_eq!(
            one_line("f(\"\u{1b}\t\u{202e}\",\n\u{9b}1)"),
            "f(\"\u{1b}\t\u{202e}\", \u{9b}1)"
        );
    }

    #[test]
    fn comments_and_long_pieces_are_left_out() {
        assert_eq!(one_line("f(1, // one\n  2)"), "…");
        assert_eq!(one_line("f(\"\\\\\", // one\n  2)"), "…");
        let with = |n: usize| format!("f({},\n1)", "1".repeat(n));
        assert_eq!(one_line(&with(54)).chars().count(), 60);
        assert_eq!(one_line(&with(55)), "…");
        // On one line from the start, it stays whole.
        let long = format!("f({},\t1)", "1".repeat(100));
        assert_eq!(one_line(&long), long.replace('\t', " "));
    }
}

//! The parts of an `f"…"` string (decisions 110 and 112), shared by the
//! lexer, which checks them, and the parser, which builds them.

use std::borrow::Cow;

/// One part of an `f"…"` string's raw text, as byte offsets into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FStrPart {
    /// Text, escapes and `{{`/`}}` unprocessed ([`unescape_fstr`] does it).
    Text {
        /// Where it starts.
        start: usize,
        /// Where it ends.
        end: usize,
    },
    /// A `{…}` hole: the expression, and the spec after its `:` if any.
    Hole {
        /// Where the expression starts, just after the `{`.
        start: usize,
        /// Where the expression ends, at the `:` or the `}`.
        end: usize,
        /// The spec's start and end, after the `:` and before the `}`.
        spec: Option<(usize, usize)>,
    },
}

/// The parts of `raw`, the text of an [`FStr`](crate::TokenKind::FStr)
/// token, in order, as the lexer read them: escapes (`\u{…}` included) are
/// text, `{{` and `}}` are text, and each other `{` opens a hole that its
/// `}` closes, counting `(`, `[` and `{` inside; the first `:` outside
/// those starts the spec. Never panics; on text the lexer would reject, the
/// parts are a best guess.
#[must_use]
pub fn fstr_parts(raw: &str) -> Vec<FStrPart> {
    let bytes = raw.as_bytes();
    let mut parts = Vec::new();
    let mut i = 0;
    let mut text_start = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                // `\u{…}`'s braces are the escape's, not a hole.
                if bytes.get(i + 1) == Some(&b'u') && bytes.get(i + 2) == Some(&b'{') {
                    let close = raw[i..].find('}').map_or(bytes.len(), |k| i + k + 1);
                    i = close;
                } else {
                    i += 2;
                }
            }
            b'{' | b'}' if bytes.get(i + 1) == Some(&bytes[i]) => i += 2,
            b'{' => {
                if text_start < i {
                    parts.push(FStrPart::Text {
                        start: text_start,
                        end: i,
                    });
                }
                let start = i + 1;
                let mut depth = 0u32;
                let mut k = start;
                let mut end = None;
                while k < bytes.len() {
                    match bytes[k] {
                        b'}' if depth == 0 || end.is_some() => break,
                        _ if end.is_some() => {}
                        b':' if depth == 0 => end = Some(k),
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    k += 1;
                }
                let spec = end.map(|e| (e + 1, k));
                parts.push(FStrPart::Hole {
                    start,
                    end: end.unwrap_or(k),
                    spec,
                });
                i = k + 1;
                text_start = i;
            }
            _ => i += 1,
        }
    }
    let i = i.min(bytes.len());
    if text_start < i {
        parts.push(FStrPart::Text {
            start: text_start,
            end: i,
        });
    }
    parts
}

/// The text of an `f"…"` string's [`FStrPart::Text`] part: its escapes
/// processed as [`unescape`](crate::unescape) does, and `{{`, `}}` as one
/// brace. Borrows when there is nothing to process.
#[must_use]
pub fn unescape_fstr(raw: &str) -> Cow<'_, str> {
    if !raw.contains(['\\', '{', '}']) {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find(['\\', '{', '}']) {
        let (before, at) = rest.split_at(i);
        let processed = crate::unescape(before);
        out.push_str(&processed);
        if let Some(tail) = at.strip_prefix("{{") {
            out.push('{');
            rest = tail;
        } else if let Some(tail) = at.strip_prefix("}}") {
            out.push('}');
            rest = tail;
        } else if at.starts_with('\\') {
            // One escape: the shortest prefix `unescape` turns into one char.
            let len = escape_len(at);
            out.push_str(&crate::unescape(&at[..len]));
            rest = &at[len..];
        } else {
            // A lone brace, which the lexer rejects: kept as it is.
            out.push_str(&at[..1]);
            rest = &at[1..];
        }
    }
    out.push_str(&crate::unescape(rest));
    Cow::Owned(out)
}

/// The length of the escape at the start of `s` (which starts with `\`).
fn escape_len(s: &str) -> usize {
    let mut chars = s.char_indices().skip(1);
    match chars.next() {
        Some((_, 'u')) if s[2..].starts_with('{') => s.find('}').map_or(s.len(), |k| k + 1),
        Some((k, c)) => k + c.len_utf8(),
        None => s.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::{FStrPart, fstr_parts, unescape_fstr};

    fn shown(raw: &str) -> Vec<String> {
        fstr_parts(raw)
            .into_iter()
            .map(|p| match p {
                FStrPart::Text { start, end } => format!("text {}", &raw[start..end]),
                FStrPart::Hole { start, end, spec } => match spec {
                    Some((a, b)) => format!("hole {} spec {}", &raw[start..end], &raw[a..b]),
                    None => format!("hole {}", &raw[start..end]),
                },
            })
            .collect()
    }

    #[test]
    fn splits_text_holes_and_specs() {
        assert_eq!(
            shown("step {i} loss {l:.3}"),
            ["text step ", "hole i", "text  loss ", "hole l spec .3",]
        );
        assert_eq!(
            shown("{mean(softmax(x, axis: 1)):.3}"),
            ["hole mean(softmax(x, axis: 1)) spec .3",]
        );
        assert_eq!(
            shown("{{x}} {if c { a } else { b }}"),
            ["text {{x}} ", "hole if c { a } else { b }",]
        );
        assert_eq!(
            shown("\\u{7B}{x:>5}\\u{7D}"),
            ["text \\u{7B}", "hole x spec >5", "text \\u{7D}"]
        );
        assert_eq!(shown(""), Vec::<String>::new());
        assert_eq!(shown("{a}{b}"), ["hole a", "hole b"]);
    }

    #[test]
    fn unescapes_text_with_braces() {
        assert_eq!(unescape_fstr("a{{b}}c"), "a{b}c");
        assert_eq!(unescape_fstr("tab\\t{{\\u{7D}}}"), "tab\t{}}");
        assert_eq!(unescape_fstr("\\\\{{"), "\\{");
        assert_eq!(unescape_fstr("plain"), "plain");
        assert_eq!(unescape_fstr("Ş\\n"), "Ş\n");
    }
}

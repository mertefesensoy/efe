//! The rules for byte offsets into a `str` (decisions 105 and 113), and
//! their messages. The checker reports them when the text and the offsets
//! are known at compile time; the interpreter reports the same messages when
//! the program runs, so the two always agree.
//!
//! A `str` is valid UTF-8, indexed by byte offsets:
//!
//! - `s[i]` reads one byte: `0 <= i < len(s)`. Any byte can be read, even
//!   one inside a multi-byte character.
//! - `s[a..b]` is the text between two offsets: `0 <= a <= b <= len(s)`,
//!   and both must lie on character boundaries, so the slice is valid UTF-8
//!   too. `len(s)` itself is a boundary.

/// What is wrong with reading byte `i` of `text`, if anything.
#[must_use]
pub fn byte_error(text: &str, i: i128) -> Option<String> {
    let len = text.len();
    if i < 0 {
        return Some(format!("a byte offset can't be negative: {i}"));
    }
    if usize::try_from(i).map_or(true, |i| i >= len) {
        return Some(out_of_range(i, len));
    }
    None
}

/// What is wrong with the slice `text[lo..hi]`, if anything, with a hint.
/// An offset that is `None` isn't known (at compile time) and isn't
/// checked.
#[must_use]
pub fn slice_error(
    text: &str,
    lo: Option<i128>,
    hi: Option<i128>,
) -> Option<(String, Option<String>)> {
    let len = text.len();
    for x in [lo, hi].into_iter().flatten() {
        if x < 0 {
            return Some((format!("a byte offset can't be negative: {x}"), None));
        }
        if usize::try_from(x).map_or(true, |x| x > len) {
            return Some((out_of_range(x, len), None));
        }
    }
    if let (Some(lo), Some(hi)) = (lo, hi) {
        if lo > hi {
            return Some((
                format!("the slice starts at byte {lo}, after its end, byte {hi}"),
                None,
            ));
        }
    }
    for x in [lo, hi].into_iter().flatten() {
        let Ok(x) = usize::try_from(x) else {
            continue;
        };
        if !text.is_char_boundary(x) {
            let (start, c) = containing(text, x);
            let end = start + c.len_utf8();
            return Some((
                format!(
                    "byte offset {x} is inside the character `{}` (bytes {start}..{end})",
                    efe_lexer::escape(c.encode_utf8(&mut [0; 4]))
                ),
                Some(format!("slice at a character boundary: {start} or {end}")),
            ));
        }
    }
    None
}

fn out_of_range(x: i128, len: usize) -> String {
    let s = if len == 1 { "" } else { "s" };
    format!("byte offset {x} is out of range: the `str` has {len} byte{s}")
}

/// The character `x` (not a boundary, so `0 < x < len`) falls inside, and
/// where it starts.
fn containing(text: &str, x: usize) -> (usize, char) {
    let mut start = x;
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    let c = text
        .get(start..)
        .and_then(|rest| rest.chars().next())
        .unwrap_or('\u{FFFD}');
    (start, c)
}

#[cfg(test)]
mod tests {
    use super::{byte_error, slice_error};

    #[test]
    fn bytes_anywhere_in_range() {
        let s = "Şensoy"; // Ş is two bytes: 0..2
        assert_eq!(s.len(), 7);
        for i in 0..7 {
            assert_eq!(byte_error(s, i), None);
        }
        assert_eq!(
            byte_error(s, 7).as_deref(),
            Some("byte offset 7 is out of range: the `str` has 7 bytes")
        );
        assert_eq!(
            byte_error(s, -1).as_deref(),
            Some("a byte offset can't be negative: -1")
        );
        assert!(byte_error("", 0).is_some());
    }

    #[test]
    fn slices_need_boundaries() {
        let s = "Şensoy";
        assert_eq!(slice_error(s, Some(0), Some(2)), None);
        assert_eq!(slice_error(s, Some(2), Some(7)), None);
        assert_eq!(slice_error(s, Some(7), Some(7)), None);
        assert_eq!(slice_error(s, None, None), None);
        let (m, h) = slice_error(s, Some(1), Some(7)).unwrap();
        assert_eq!(m, "byte offset 1 is inside the character `Ş` (bytes 0..2)");
        assert_eq!(h.as_deref(), Some("slice at a character boundary: 0 or 2"));
        let (m, _) = slice_error(s, Some(3), Some(2)).unwrap();
        assert_eq!(m, "the slice starts at byte 3, after its end, byte 2");
        let (m, _) = slice_error(s, Some(0), Some(8)).unwrap();
        assert_eq!(m, "byte offset 8 is out of range: the `str` has 7 bytes");
        let (m, _) = slice_error("a😀", Some(0), Some(3)).unwrap();
        assert_eq!(m, "byte offset 3 is inside the character `😀` (bytes 1..5)");
        let (m, _) = slice_error("x\u{200B}", Some(2), None).unwrap();
        assert!(m.contains("`\\u{200b}`"), "{m}");
    }
}

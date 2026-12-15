//! Byte spans into the source text.

use std::ops::{Index, Range};

/// A half-open range of byte offsets `start..end` into the source text.
///
/// # Invariants
///
/// Every span the lexer produces satisfies `start <= end <= src.len()`, and both
/// ends fall on UTF-8 char boundaries. So for the source a span came from,
/// `&src[span]` never panics and always yields whole characters.
///
/// Offsets are bytes, not chars: `θ` is two bytes wide. Human-facing positions
/// (`line`, `col` on [`Token`](crate::Token)) count chars instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    /// Byte offset of the first byte in the span.
    pub start: usize,
    /// Byte offset one past the last byte in the span.
    pub end: usize,
}

impl Span {
    /// Creates the span `start..end`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Length in bytes. A malformed span with `end < start` has length 0.
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// True if the span covers no bytes (only the `Eof` token's span does).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// True if `other` lies entirely inside `self`.
    #[must_use]
    pub const fn contains(self, other: Span) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    /// The span as a `Range<usize>`, for slicing APIs that want one.
    #[must_use]
    pub const fn range(self) -> Range<usize> {
        self.start..self.end
    }
}

impl From<Span> for Range<usize> {
    fn from(span: Span) -> Self {
        span.range()
    }
}

/// Lets a span index a string slice directly: `&src[token.span]` with `src: &str`.
///
/// Panics exactly when `&src[span.start..span.end]` would: if the span is out of
/// bounds or not on char boundaries. Spans from [`lex`](crate::lex) never are,
/// for the source they came from.
///
/// This works on `str` only. A `String` has a blanket `Index` impl over the sealed
/// `SliceIndex` trait, which a `Span` cannot join, so write `&text.as_str()[span]`
/// or `&text[span.range()]` for an owned `String`.
impl Index<Span> for str {
    type Output = str;

    fn index(&self, span: Span) -> &str {
        &self[span.start..span.end]
    }
}

#[cfg(test)]
mod tests {
    use super::Span;

    #[test]
    fn indexes_str_by_byte_offsets() {
        let src = "let θ = 1";
        let theta = Span::new(4, 6);
        assert_eq!(&src[theta], "θ");
        assert_eq!(theta.len(), 2);
        assert!(!theta.is_empty());
    }

    #[test]
    fn contains_and_empty() {
        let outer = Span::new(2, 10);
        assert!(outer.contains(Span::new(2, 10)));
        assert!(outer.contains(Span::new(4, 5)));
        assert!(!outer.contains(Span::new(1, 5)));
        assert!(!outer.contains(Span::new(9, 11)));
        assert!(Span::new(3, 3).is_empty());
        assert_eq!(Span::new(5, 3).len(), 0, "malformed spans saturate to 0");
    }

    #[test]
    fn converts_to_range() {
        let r: std::ops::Range<usize> = Span::new(1, 4).into();
        assert_eq!(r, 1..4);
    }
}

//! Line and column of a byte offset, counted the way the lexer counts.

/// The start offset of every line, for turning a span into `line:col`.
///
/// Line breaks are `\n`, `\r\n` (once) and a lone `\r`; a byte order mark at
/// offset 0 takes no column; every other char takes one column. These are the
/// lexer's rules, so positions agree with the tokens'.
pub struct LineIndex<'a> {
    src: &'a str,
    /// Byte offset where each line starts; `starts[0] == 0`.
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    /// Indexes the line starts of `src`.
    #[must_use]
    pub fn new(src: &'a str) -> Self {
        let mut starts = vec![0];
        let bytes = src.as_bytes();
        for (i, &b) in bytes.iter().enumerate() {
            let ends_line = b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n'));
            if ends_line {
                starts.push(i + 1);
            }
        }
        Self { src, starts }
    }

    /// 1-based line and char column of `offset`. Never panics: an offset past the
    /// end or inside a char is clamped.
    #[must_use]
    pub fn position(&self, offset: usize) -> (u32, u32) {
        let offset = offset.min(self.src.len());
        let line = self.starts.partition_point(|&start| start <= offset);
        let line_start = self
            .starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let mut text = self.src.get(line_start..).unwrap_or("");
        if line_start == 0 {
            text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        }
        let skipped = self.src.len().saturating_sub(line_start) - text.len();
        let width = offset.saturating_sub(line_start + skipped);
        let col = text.char_indices().take_while(|&(i, _)| i < width).count();
        (
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(col + 1).unwrap_or(u32::MAX),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::LineIndex;

    #[test]
    fn positions_follow_the_lexer_rules() {
        let src = "a\r\nb\rc θx\n";
        let lines = LineIndex::new(src);
        assert_eq!(lines.position(0), (1, 1));
        assert_eq!(lines.position(3), (2, 1));
        assert_eq!(lines.position(5), (3, 1));
        assert_eq!(lines.position(7), (3, 3));
        assert_eq!(lines.position(9), (3, 4), "θ is one column");
        assert_eq!(lines.position(src.len()), (4, 1));
        assert_eq!(LineIndex::new("\u{FEFF}x").position(3), (1, 1));
        assert_eq!(LineIndex::new("").position(9), (1, 1));
    }

    #[test]
    fn agrees_with_the_lexer_on_every_token() {
        let src = "let θ = 1;\r\nfn f(x) {\r  x\n}\n";
        let lines = LineIndex::new(src);
        for tok in efe_lexer::lex(src).tokens {
            assert_eq!(
                lines.position(tok.span.start),
                (tok.line, tok.col),
                "{tok:?}"
            );
        }
    }
}

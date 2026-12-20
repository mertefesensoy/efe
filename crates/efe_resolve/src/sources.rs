//! Stable source identities for a loaded module graph.

use efe_parser::{File, ParseOutput, Span};

use crate::LineIndex;

/// A source file's index in a dependency-ordered bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceId(pub usize);

/// A file's identity and range in the source bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Dotted module name. The entry file has no qualifier.
    pub module: Option<String>,
    /// Path to display in diagnostics.
    pub path: String,
    /// File bytes in the source bundle, excluding its separator.
    pub span: Span,
}

/// File texts in dependency order, with disjoint byte ranges.
///
/// Existing spans and span-keyed tables use these offsets throughout the
/// front end and interpreter. `location` converts them to a file and a
/// file-relative span for diagnostics or IR printing.
#[derive(Debug, Default)]
pub struct Sources {
    text: String,
    files: Vec<SourceFile>,
}

/// File-local line and column indexes for a source bundle.
pub struct SourceLines<'a> {
    sources: &'a Sources,
    files: Vec<LineIndex<'a>>,
}

impl SourceLines<'_> {
    /// One-based position of a byte offset relative to a file.
    #[must_use]
    pub fn position(&self, id: SourceId, offset: usize) -> (u32, u32) {
        self.files[id.0].position(offset)
    }

    /// One-based position of a span's start in its own file.
    #[must_use]
    pub fn start(&self, span: Span) -> Option<(u32, u32)> {
        let (id, local) = self.sources.location(span)?;
        Some(self.position(id, local.start))
    }
}

impl Sources {
    /// Adds a source after its dependencies.
    pub fn push(&mut self, module: Option<String>, path: String, text: &str) -> SourceId {
        if !self.files.is_empty() {
            self.text.push('\n');
        }
        let start = self.text.len();
        self.text.push_str(text);
        let id = SourceId(self.files.len());
        self.files.push(SourceFile {
            module,
            path,
            span: Span::new(start, self.text.len()),
        });
        id
    }

    /// The combined source used by the front end.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Files in dependency order, indexed by `SourceId`.
    #[must_use]
    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    /// The owner of a span, with its file-relative range.
    #[must_use]
    pub fn location(&self, span: Span) -> Option<(SourceId, Span)> {
        let index = self
            .files
            .partition_point(|file| file.span.start <= span.start)
            .checked_sub(1)?;
        let file = &self.files[index];
        if span.end > file.span.end || span.end < span.start {
            return None;
        }
        Some((
            SourceId(index),
            Span::new(span.start - file.span.start, span.end - file.span.start),
        ))
    }

    /// The file owning a byte offset, including its end-of-file offset.
    #[must_use]
    pub fn file_at(&self, offset: usize) -> Option<SourceId> {
        self.location(Span::new(offset, offset)).map(|(id, _)| id)
    }

    /// The text of one file.
    #[must_use]
    pub fn file_text(&self, id: SourceId) -> &str {
        &self.text[self.files[id.0].span.range()]
    }

    /// Indexes each file separately, including its newline and BOM rules.
    #[must_use]
    pub fn lines(&self) -> SourceLines<'_> {
        SourceLines {
            sources: self,
            files: self
                .files
                .iter()
                .map(|file| LineIndex::new(&self.text[file.span.range()]))
                .collect(),
        }
    }

    /// Parses each file separately so a malformed token cannot cross a file
    /// boundary, then joins their items and imports in dependency order.
    #[must_use]
    pub fn parse(&self) -> ParseOutput<'_> {
        self.parse_with_suffix(&self.text)
    }

    /// Parses the same graph with extra generated source appended after it.
    /// The prefix of `text` must be this bundle's unchanged text.
    #[must_use]
    pub fn parse_with_suffix<'a>(&self, text: &'a str) -> ParseOutput<'a> {
        let mut file = File {
            imports: Vec::new(),
            items: Vec::new(),
            public_items: Vec::new(),
            span: Span::new(0, text.len()),
        };
        let mut diagnostics = Vec::new();
        let suffix = Span::new(self.text.len(), text.len());
        let ranges = self
            .files
            .iter()
            .map(|file| file.span)
            .chain((suffix.start < suffix.end).then_some(suffix));
        for range in ranges {
            let parsed = efe_parser::parse_region(text, range).expect("source range in bundle");
            file.imports.extend(parsed.file.imports);
            file.items.extend(parsed.file.items);
            file.public_items.extend(parsed.file.public_items);
            diagnostics.extend(parsed.diagnostics);
        }
        ParseOutput { file, diagnostics }
    }
}

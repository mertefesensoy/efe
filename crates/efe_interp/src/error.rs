//! Runtime errors, and how they render.

use std::fmt;

use efe_lexer::visible;
use efe_parser::Span;
use efe_resolve::LineIndex;

/// What went wrong inside an op, before the interpreter knows where: the op
/// adds its span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail {
    /// The message.
    pub message: String,
    /// A suggestion, if there is one.
    pub hint: Option<String>,
}

impl Fail {
    /// A failure with `message` and no hint.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
        }
    }

    /// A part of a value was needed after it moved out: a fault of the move
    /// analysis, never of the program. Whatever would show or compare the part
    /// stops with this, so no output and no result can come from it (F19).
    #[cold]
    pub(crate) fn moved() -> Self {
        Self::new("internal error in the interpreter: a value read after it was moved")
    }

    /// The same failure with a hint.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// A runtime error: what happened, where, and through which calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    /// The message, as in `` shapes of `+` don't match: [64, 128] + [100] ``.
    pub message: String,
    /// The source of the op that failed.
    pub span: Span,
    /// A suggestion, if there is one.
    pub hint: Option<String>,
    /// The call sites of the functions active when it failed, innermost
    /// first.
    pub calls: Vec<Span>,
    /// Where the prelude's functions the program uses lie in its source
    /// (decision 187): a span in one renders against `std/prelude.efe`.
    pub prelude: Vec<efe_ir::PreludeSegment>,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "runtime error at {}..{}: {}",
            self.span.start, self.span.end, self.message
        )
    }
}

impl std::error::Error for RuntimeError {}

/// Why a run stopped before `main` returned.
#[derive(Debug)]
pub enum Stop {
    /// A runtime error.
    Error(Box<RuntimeError>),
    /// Standard output was closed (`| head`): the program ends quietly
    /// (decision 82).
    OutputClosed,
    /// Writing standard output failed for another reason.
    Output(std::io::Error),
}

/// The most call sites a report lists; the rest are counted.
const MAX_NOTES: usize = 10;

/// The prelude's path, as an error inside one of its functions names it.
const PRELUDE_PATH: &str = "std/prelude.efe";

/// Renders `err` in the caret format of the other diagnostics, headed
/// `runtime error:`, with `path` in the location line and one
/// `note: called from path:line:col` per active call, innermost first.
///
/// ```text
/// runtime error: shapes of `+` don't match: [2, 3] + [4]
///  --> model.efe:2:5
///   |
/// 2 |     a + b
///   |     ^^^^^
///   = note: called from model.efe:6:13
/// ```
#[must_use]
pub fn render(src: &str, path: &str, err: &RuntimeError) -> String {
    render_error(src, path, err, None)
}

/// Renders an error from a source graph, including the file of every call.
#[must_use]
pub fn render_sources(sources: &efe_resolve::Sources, path: &str, err: &RuntimeError) -> String {
    render_error(sources.text(), path, err, Some(sources))
}

fn render_error(
    src: &str,
    path: &str,
    err: &RuntimeError,
    sources: Option<&efe_resolve::Sources>,
) -> String {
    let (call_path, call_lines) = (path, LineIndex::new(src));
    // An error inside one of the prelude's functions points into the
    // prelude's own text, compiled into the toolchain (decision 187), so it
    // renders from any directory.
    let in_prelude = |s: Span| -> Option<Span> {
        let a = efe_ir::PreludeSegment::map(&err.prelude, s.start)?;
        let b = efe_ir::PreludeSegment::map(&err.prelude, s.end)?;
        Some(Span::new(a, b))
    };
    let prelude_src = efe_resolve::library::SOURCE;
    let locate = |span| {
        sources.and_then(|sources| {
            sources.location(span).map(|(id, local)| {
                (
                    sources.file_text(id),
                    sources.files()[id.0].path.as_str(),
                    local,
                )
            })
        })
    };
    let (src, path, span) = match in_prelude(err.span) {
        Some(s) => (prelude_src, PRELUDE_PATH, s),
        None => locate(err.span).unwrap_or((src, path, err.span)),
    };
    let lines = LineIndex::new(src);
    let user_lines = LineIndex::new(prelude_src);
    let (line, col) = lines.position(span.start);
    let path = visible(path);
    let report = efe_lexer::render_report(src, span, line, col, &err.message, err.hint.as_deref());
    let mut out = String::with_capacity(report.len() + 64);
    for (i, l) in report.split_inclusive('\n').enumerate() {
        match i {
            0 => {
                out.push_str("runtime ");
                out.push_str(l);
            }
            1 => match l.split_once("--> ") {
                Some((gutter, _)) if gutter.trim().is_empty() => {
                    out.push_str(gutter);
                    out.push_str(&format!("--> {path}:{line}:{col}\n"));
                }
                _ => out.push_str(l),
            },
            _ => out.push_str(l),
        }
    }
    let gutter = " ".repeat(line.to_string().len() + 1);
    for (i, call) in err.calls.iter().enumerate() {
        if i == MAX_NOTES {
            let more = err.calls.len() - MAX_NOTES;
            let s = if more == 1 { "" } else { "s" };
            out.push_str(&format!("{gutter}= note: and {more} more call{s}\n"));
            break;
        }
        let (file, (l, c)) = match in_prelude(*call) {
            Some(s) => (PRELUDE_PATH, user_lines.position(s.start)),
            None => match locate(*call) {
                Some((text, path, local)) => (path, LineIndex::new(text).position(local.start)),
                None => (call_path, call_lines.position(call.start)),
            },
        };
        out.push_str(&format!(
            "{gutter}= note: called from {}:{l}:{c}\n",
            visible(file)
        ));
    }
    out
}

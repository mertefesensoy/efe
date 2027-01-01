//! The parser: recursive descent over the token slice, with a Pratt loop for
//! binary operators (see `exprs.rs`).
//!
//! This module holds the machinery every grammar rule shares: the token cursor,
//! doc-comment bookkeeping, diagnostics, delimited lists, recovery, and the depth
//! limits. The grammar rules live in `items.rs`, `stmts.rs`, `exprs.rs` and
//! `types.rs`.
//!
//! # Progress guarantee
//!
//! [`Parser::bump`] is the only way the cursor moves, and it never moves past the
//! end. Every loop in the parser either consumes at least one token per pass or
//! exits; where a pass might not (a failed rule that consumed nothing), the loop
//! checks `pos` and consumes one token itself. Recovery helpers skip forward
//! only. So parsing takes O(tokens) passes and always terminates.
//!
//! # Panic freedom
//!
//! Tokens are read with `get` (falling back to the `Eof` token), source text with
//! `str::get`, and counters saturate. [`parse_tokens`](crate::parse_tokens)
//! accepts any token slice: one without `Eof`, an empty one, or tokens whose spans
//! do not fit the source.
//!
//! # Depth limits
//!
//! Two counters keep every recursion bounded, in the parser and in anything that
//! later walks the tree:
//!
//! - `depth` counts the nesting constructs the parser is inside: brackets,
//!   blocks, `if`, prefix operators and the right side of `**`. Entering one
//!   more than [`MAX_NESTING`] is a `NestingTooDeep` error. This bounds the
//!   parser's own call stack.
//! - Chains such as `a + b + c` and `x.a.b` are built in a loop, not by
//!   recursion, so they grow the tree without growing `depth`. Each chain tracks
//!   its own height, measured with the `peak` watermark (see
//!   [`Parser::measure_begin`]), and `depth + height` above [`MAX_EXPR_DEPTH`] is an
//!   `ExpressionTooDeep` error. This bounds the depth of the tree.

mod exprs;
mod items;
mod stmts;
mod types;

use std::borrow::Cow;
use std::collections::HashSet;

use efe_lexer::{Span, Token, TokenKind};

use crate::ast::{Expr, ExprKind, File, Ident};
use crate::error::{Found, ParseError, ParseErrorKind};

/// How deep brackets, blocks, `if` expressions and prefix operators may nest.
/// One level more is a [`NestingTooDeep`](ParseErrorKind::NestingTooDeep) error.
/// A function body counts as one level.
pub const MAX_NESTING: u32 = 256;

/// How deep an expression tree may be, counting each nesting construct and each
/// operator of a chain (`a + b + c` is three levels deep) as one level. One level
/// more is an [`ExpressionTooDeep`](ParseErrorKind::ExpressionTooDeep) error.
pub const MAX_EXPR_DEPTH: u32 = 1024;

const NESTING_HINT: &str = "brackets, blocks and prefix operators may nest at most 256 levels; move inner parts into `let` bindings or functions";
const EXPR_DEPTH_HINT: &str = "an expression may be at most 1024 levels deep, counting each operator of a chain; split it with `let` bindings";

/// Which kind of delimited list is being parsed. It decides which tokens end the
/// list early because they cannot belong inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListCtx {
    /// Call arguments, index lists, array literals.
    Expr,
    /// A function's parameter list.
    Params,
    /// A tensor shape.
    Dims,
}

/// The parser state.
///
/// Contract: [`Parser::new`] then [`Parser::run`] once. `run` returns the file and
/// every parse error, in the order found (the caller sorts them).
pub(crate) struct Parser<'a, 't> {
    src: &'a str,
    toks: &'t [Token<'a>],
    /// Index of the first `Eof` token, or `toks.len()`. Nothing at or after it is
    /// ever read.
    end: usize,
    /// The token returned once the cursor reaches `end`.
    eof: Token<'a>,
    /// Index of the current token. Never a doc comment, and never past `end`.
    pos: usize,
    /// The doc comments right before the current token are `toks[docs_from..pos]`.
    /// A rule that accepts doc comments takes them; any still pending when the
    /// current token is consumed are stray.
    docs_from: usize,
    /// Where this parser begins: 0 for a file, and inside the source for a hole of an `f"…"`.
    from: usize,
    /// The last consumed token.
    prev: Option<Token<'a>>,
    errors: Vec<ParseError>,
    /// Start offsets that already have a parse error, so one position never gets
    /// two (a later rule re-examining a token that an earlier rule reported).
    reported: HashSet<usize>,
    /// Nesting constructs currently entered; at most [`MAX_NESTING`].
    depth: u32,
    /// The deepest `depth` at which a node was built since the innermost
    /// [`Parser::measure`] began.
    peak: u32,
    /// True inside an `if`, `while` or `for` header, where `{` starts the body:
    /// there `x {` is never read as a struct literal and `..` never takes `{` as
    /// its end. Reset inside brackets and blocks.
    no_struct: bool,
    /// Opening delimiters currently open, innermost last.
    open: Vec<TokenKind<'a>>,
    /// State of the call whose arguments are being parsed.
    args: ArgState,
    /// The operator loop's levels (see [`Parser::parse_bin`]). Each `parse_bin`
    /// call uses only the entries above the length it started with, and leaves
    /// the stack as it found it.
    levels: Vec<exprs::Level<'a>>,
}

/// State shared by the arguments of one call: whether a named argument was seen,
/// and whether a positional argument after it was already reported.
#[derive(Debug, Clone, Copy, Default)]
struct ArgState {
    seen_named: bool,
    reported: bool,
}

impl<'a, 't> Parser<'a, 't> {
    /// Creates a parser over `toks`, which should be the tokens of `src`.
    pub(crate) fn new(src: &'a str, toks: &'t [Token<'a>]) -> Self {
        let end = toks
            .iter()
            .position(|t| t.kind == TokenKind::Eof)
            .unwrap_or(toks.len());
        let eof = toks
            .get(end)
            .copied()
            .unwrap_or_else(|| synthesized_eof(src, toks.last()));
        let mut parser = Self {
            src,
            toks,
            end,
            eof,
            pos: 0,
            docs_from: 0,
            from: 0,
            prev: None,
            errors: Vec::new(),
            reported: HashSet::new(),
            depth: 0,
            peak: 0,
            no_struct: false,
            open: Vec::new(),
            args: ArgState::default(),
            levels: Vec::new(),
        };
        parser.skip_doc_tokens();
        parser
    }

    /// Parses the whole file. Never panics.
    pub(crate) fn run(mut self) -> (File<'a>, Vec<ParseError>) {
        let file = self.parse_file();
        (file, self.errors)
    }

    // ----- Cursor -----

    /// The current token, or `Eof` at the end.
    fn cur(&self) -> Token<'a> {
        if self.pos < self.end {
            self.toks.get(self.pos).copied().unwrap_or(self.eof)
        } else {
            self.eof
        }
    }

    fn kind(&self) -> TokenKind<'a> {
        self.cur().kind
    }

    fn at(&self, kind: TokenKind<'a>) -> bool {
        self.kind() == kind
    }

    /// True if the current token is the identifier `word` (a contextual keyword).
    fn at_word(&self, word: &str) -> bool {
        matches!(self.kind(), TokenKind::Ident(name) if name == word)
    }

    fn at_eof(&self) -> bool {
        self.pos >= self.end
    }

    /// The token `n` places ahead, skipping doc comments: `nth(0)` is `cur()`.
    fn nth(&self, n: usize) -> Token<'a> {
        let mut left = n;
        let mut i = self.pos;
        while i < self.end {
            let Some(tok) = self.toks.get(i) else { break };
            if !is_doc(tok) {
                if left == 0 {
                    return *tok;
                }
                left -= 1;
            }
            i += 1;
        }
        self.eof
    }

    /// Consumes the current token and returns it. At the end, returns `Eof`
    /// without moving. Doc comments still pending before the consumed token were
    /// not taken by any rule, so they are reported as stray first.
    fn bump(&mut self) -> Token<'a> {
        let tok = self.cur();
        if self.at_eof() {
            return tok;
        }
        self.flush_stray_docs();
        self.prev = Some(tok);
        self.pos += 1;
        self.skip_doc_tokens();
        tok
    }

    /// Consumes the current token if it is `kind`.
    fn eat(&mut self, kind: TokenKind<'a>) -> Option<Token<'a>> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            None
        }
    }

    /// Moves `pos` past doc comments, remembering where they began.
    fn skip_doc_tokens(&mut self) {
        self.docs_from = self.pos;
        while self.pos < self.end && self.toks.get(self.pos).is_some_and(is_doc) {
            self.pos += 1;
        }
    }

    /// End offset of the last consumed token, or where this parser began.
    fn prev_end(&self) -> usize {
        self.prev.map_or(self.from, |t| t.span.end)
    }

    /// The span from `start` to the end of the last consumed token.
    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.prev_end().max(start))
    }

    /// The empty span right after the last consumed token, with its line and
    /// column: where a missing `;` or closer belongs.
    fn after_prev(&self) -> (Span, u32, u32) {
        match self.prev {
            Some(tok) => {
                // Tokens never contain line breaks, so the end is on the same line.
                let width = self
                    .src
                    .get(tok.span.range())
                    .map_or(tok.span.len(), |text| text.chars().count());
                let col = tok
                    .col
                    .saturating_add(u32::try_from(width).unwrap_or(u32::MAX));
                (Span::new(tok.span.end, tok.span.end), tok.line, col)
            }
            None => {
                let start = self.cur().span.start;
                let tok = self.cur();
                (Span::new(start, start), tok.line, tok.col)
            }
        }
    }

    /// Line and column of a byte offset. Fast for token starts (a binary search
    /// over the tokens); otherwise counted from the source.
    fn position(&self, offset: usize) -> (u32, u32) {
        if offset == self.eof.span.start {
            return (self.eof.line, self.eof.col);
        }
        let toks = self.toks.get(..self.end).unwrap_or(&[]);
        match toks.binary_search_by_key(&offset, |t| t.span.start) {
            Ok(i) => toks
                .get(i)
                .map_or_else(|| position_of(self.src, offset), |t| (t.line, t.col)),
            Err(_) => position_of(self.src, offset),
        }
    }

    // ----- Doc comments -----

    /// Takes the doc comments right before the current token: their texts and
    /// the start offset of the first one.
    fn take_docs(&mut self) -> (Vec<&'a str>, Option<usize>) {
        let mut docs = Vec::new();
        let mut start = None;
        for tok in self.toks.get(self.docs_from..self.pos).unwrap_or(&[]) {
            if let TokenKind::DocComment(text) = tok.kind {
                start.get_or_insert(tok.span.start);
                docs.push(text);
            }
        }
        self.docs_from = self.pos;
        (docs, start)
    }

    /// Reports the pending doc comments, if any, as one stray-doc error.
    fn flush_stray_docs(&mut self) {
        let run = self.toks.get(self.docs_from..self.pos).unwrap_or(&[]);
        self.docs_from = self.pos;
        if let (Some(first), Some(last)) = (run.first().copied(), run.last().copied()) {
            self.push_error(
                ParseErrorKind::StrayDocComment,
                Span::new(first.span.start, last.span.end.max(first.span.start)),
                first.line,
                first.col,
                Some(Cow::Borrowed("use // for ordinary comments")),
            );
        }
    }

    // ----- Diagnostics -----

    /// Records an error, unless one was already recorded at the same position.
    fn push_error(
        &mut self,
        kind: ParseErrorKind,
        span: Span,
        line: u32,
        col: u32,
        hint: Option<Cow<'static, str>>,
    ) {
        if self.reported.insert(span.start) {
            self.errors.push(ParseError {
                kind,
                span,
                line,
                col,
                hint,
            });
        }
    }

    /// Records an error at `tok`, unless `tok` is a lexer `Error` token: the lexer
    /// already reported that spot, and a second diagnostic would only repeat it.
    fn error_at(&mut self, tok: Token<'a>, kind: ParseErrorKind, hint: Option<Cow<'static, str>>) {
        if tok.kind != TokenKind::Error {
            self.push_error(kind, tok.span, tok.line, tok.col, hint);
        }
    }

    /// Records an error covering `span`, positioned at its start.
    fn error_span(&mut self, span: Span, kind: ParseErrorKind, hint: Option<Cow<'static, str>>) {
        let (line, col) = self.position(span.start);
        self.push_error(kind, span, line, col, hint);
    }

    /// Reports "expected `what`, found …" at the current token.
    fn expected(&mut self, what: &'static str) {
        self.expected_hint(what, None);
    }

    /// Like [`Parser::expected`], with a hint.
    fn expected_hint(&mut self, what: &'static str, hint: Option<&'static str>) {
        let tok = self.cur();
        let kind = ParseErrorKind::Unexpected {
            expected: what,
            found: Found::of(tok.kind),
        };
        self.error_at(tok, kind, hint.map(Cow::Borrowed));
    }

    /// Consumes an identifier, or reports "expected `what`" and returns `None`.
    fn expect_ident(&mut self, what: &'static str) -> Option<Ident<'a>> {
        if let TokenKind::Ident(name) = self.kind() {
            let tok = self.bump();
            Some(Ident {
                name,
                span: tok.span,
            })
        } else {
            self.expected(what);
            None
        }
    }

    /// A zero-width `Error` expression at the end of the last consumed token, for
    /// "nothing usable here". Placing it there, not at the next token, keeps it
    /// inside its parent's span even when the next token is on a later line.
    fn missing_expr(&self) -> Expr<'a> {
        let at = self.prev_end();
        Expr {
            kind: ExprKind::Error,
            span: Span::new(at, at),
        }
    }

    // ----- Delimiters -----

    /// Consumes `;`, or reports it missing.
    ///
    /// - When the next token starts a new line, or closes the block, or the file
    ///   ends, the `;` was most likely forgotten at the end of the previous line:
    ///   the error points there, and parsing continues as if it were present.
    /// - Otherwise the error points at the unexpected token, and `recover` skips
    ///   ahead (normally to just after the next `;`).
    ///
    /// Returns the statement's end offset.
    fn expect_semi(&mut self, recover: fn(&mut Self)) -> usize {
        if let Some(semi) = self.eat(TokenKind::Semi) {
            return semi.span.end;
        }
        let tok = self.cur();
        let end = self.prev_end();
        if tok.preceded_by_newline || tok.kind == TokenKind::RBrace || self.at_eof() {
            let (span, line, col) = self.after_prev();
            self.push_error(ParseErrorKind::MissingSemi, span, line, col, None);
            return end;
        }
        let hint = match tok.kind {
            TokenKind::Eq => {
                Some("assignment is a statement: it cannot be chained or used as a value")
            }
            TokenKind::Comma => Some("statements and fields end with `;`"),
            _ => None,
        };
        self.expected_hint("`;`", hint);
        recover(self);
        end
    }

    /// True if `tok` cannot belong inside a list of kind `ctx`, so the list must
    /// have been left unclosed.
    fn is_list_stop(&self, ctx: ListCtx, tok: Token<'a>) -> bool {
        match tok.kind {
            TokenKind::Semi
            | TokenKind::Eof
            | TokenKind::Let
            | TokenKind::Return
            | TokenKind::Fn
            | TokenKind::Layer
            | TokenKind::For
            | TokenKind::While
            | TokenKind::Else => true,
            TokenKind::LBrace | TokenKind::Arrow | TokenKind::Eq => ctx != ListCtx::Expr,
            _ => false,
        }
    }

    /// Parses `elem (, elem)* [,]` up to `close`. The opener `open` has just been
    /// consumed. Returns the elements and the construct's end offset.
    ///
    /// - A token that cannot be in the list (see [`Parser::is_list_stop`]), a
    ///   closer of an enclosing construct, or the end of the file means `open`
    ///   was never closed: that is reported at `open`, and the list ends there.
    /// - A stray closer that nothing is waiting for (`f(a]`) is reported as
    ///   mismatched and taken as `close`.
    /// - Anything else unexpected between elements is reported once, then
    ///   skipped up to the next `,` or `close`.
    ///
    /// `elem` returns `None` after reporting its own error.
    fn parse_list<T>(
        &mut self,
        open: Token<'a>,
        close: TokenKind<'a>,
        ctx: ListCtx,
        expected: &'static str,
        mut elem: impl FnMut(&mut Self) -> Option<T>,
    ) -> (Vec<T>, usize) {
        // This function is on the recursion path of every bracket, so it keeps
        // its frame small: the error handling lives in `list_junk`.
        let saved = std::mem::replace(&mut self.no_struct, false);
        self.open.push(open.kind);
        let mut items = Vec::new();
        let end = loop {
            if self.at(close) {
                break self.bump().span.end;
            }
            if self.list_cannot_continue(ctx) {
                break self.missing_close(open, close);
            }
            if let Some(item) = elem(self) {
                items.push(item);
            }
            if self.eat(TokenKind::Comma).is_none()
                && !self.at(close)
                && !self.list_cannot_continue(ctx)
            {
                self.list_junk(ctx, expected);
            }
        };
        self.open.pop();
        self.no_struct = saved;
        (items, end)
    }

    /// True if the current token ends the list without closing it: the end of
    /// the file, a stop token for `ctx`, or a closer (ours is checked first).
    fn list_cannot_continue(&self, ctx: ListCtx) -> bool {
        let tok = self.cur();
        self.at_eof() || self.is_list_stop(ctx, tok) || is_closer(tok.kind)
    }

    /// Something unexpected between list elements: reported once, then skipped
    /// up to and including the next `,`, or up to the closer or a stop token.
    /// Always consumes at least one token, since the current one is none of
    /// those.
    #[inline(never)]
    fn list_junk(&mut self, ctx: ListCtx, expected: &'static str) {
        let tok = self.cur();
        let hint = match tok.kind {
            TokenKind::Colon if ctx == ListCtx::Expr => {
                Some("a named argument is a name followed by `:`, as in `f(x, key: v)`")
            }
            TokenKind::Eq if ctx == ListCtx::Expr => {
                Some("named arguments use `:`, as in `f(key: v)`")
            }
            _ => None,
        };
        self.expected_hint(expected, hint);
        let before = self.pos;
        self.skip_to(|p, t| t.kind == TokenKind::Comma || p.is_list_stop(ctx, t));
        if self.pos == before {
            self.bump(); // unreachable by the checks above; never loop without progress
        }
        self.eat(TokenKind::Comma);
    }

    /// Finishes a construct that expects `close` next, such as `( expr )`.
    /// Returns its end offset. Errors are handled as in [`Parser::parse_list`].
    #[inline(never)]
    fn expect_close(&mut self, open: Token<'a>, close: TokenKind<'a>, ctx: ListCtx) -> usize {
        if self.at(close) {
            return self.bump().span.end;
        }
        let tok = self.cur();
        if self.at_eof() || self.is_list_stop(ctx, tok) || is_closer(tok.kind) {
            return self.missing_close(open, close);
        }
        self.expected(closer_text(close));
        self.skip_to(|p, t| p.is_list_stop(ctx, t));
        if self.at(close) {
            self.bump().span.end
        } else {
            self.prev_end()
        }
    }

    /// Called when `close` was expected but the current token cannot continue the
    /// construct opened by `open`. Returns the construct's end offset.
    #[inline(never)]
    fn missing_close(&mut self, open: Token<'a>, close: TokenKind<'a>) -> usize {
        let found = self.cur();
        if is_closer(found.kind) && !self.open.iter().any(|k| pairs(*k, found.kind)) {
            // A closer nothing is waiting for: most likely a typo for ours.
            let (line, col) = (open.line, open.col);
            let hint = format!(
                "the `{}` it should close is at {line}:{col}",
                closer_text(open.kind).trim_matches('`')
            );
            self.error_at(
                found,
                ParseErrorKind::MismatchedDelimiter {
                    expected: closer_text(close).trim_matches('`'),
                    found: closer_text(found.kind).trim_matches('`'),
                },
                Some(Cow::Owned(hint)),
            );
            return self.bump().span.end;
        }
        let (line, col) = if found.kind == TokenKind::Eof || found.preceded_by_newline {
            let (_, line, col) = self.after_prev();
            (line, col)
        } else {
            (found.line, found.col)
        };
        let hint = format!(
            "add `{}` at {line}:{col}",
            closer_text(close).trim_matches('`')
        );
        self.push_error(
            ParseErrorKind::Unclosed {
                delim: closer_text(open.kind).trim_matches('`'),
            },
            open.span,
            open.line,
            open.col,
            Some(Cow::Owned(hint)),
        );
        self.prev_end()
    }

    // ----- Skipping and recovery -----

    /// Skips tokens, tracking bracket balance, until `stop` holds for a token at
    /// balance 0, or a closer appears at balance 0, or the file ends. The
    /// stopping token is not consumed.
    fn skip_to(&mut self, mut stop: impl FnMut(&Self, Token<'a>) -> bool) {
        let mut balance: u32 = 0;
        while !self.at_eof() {
            let tok = self.cur();
            if balance == 0 && (is_closer(tok.kind) || stop(self, tok)) {
                return;
            }
            if is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if is_closer(tok.kind) {
                balance -= 1;
            }
            self.bump();
        }
    }

    /// Skips a whole bracketed group: the current opener through its matching
    /// closer (or to the end of the file).
    fn skip_group(&mut self) {
        let mut balance: u32 = 0;
        while !self.at_eof() {
            let tok = self.bump();
            if is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if is_closer(tok.kind) {
                balance = balance.saturating_sub(1);
            }
            if balance == 0 {
                return;
            }
        }
    }

    /// Skips the rest of an expression after an error that makes it unusable:
    /// stops before `,`, `;`, an unmatched closer, a keyword that starts a
    /// statement or item, `{` in a header, or the end of the file.
    fn skip_expr_rest(&mut self) {
        self.skip_to(|p, t| {
            matches!(
                t.kind,
                TokenKind::Comma
                    | TokenKind::Semi
                    | TokenKind::Let
                    | TokenKind::Return
                    | TokenKind::Fn
                    | TokenKind::Layer
                    | TokenKind::For
                    | TokenKind::While
            ) || (p.no_struct && t.kind == TokenKind::LBrace)
        });
    }

    /// Statement recovery: skips to just after the next `;`, or stops before a
    /// `}`, tracking nesting so inner `;` and `}` do not count. Also stops before
    /// a `let`, `return`, `for` or `while` that begins a line, which is almost
    /// always the next statement.
    fn recover_stmt(&mut self) {
        let mut balance: u32 = 0;
        while !self.at_eof() {
            let tok = self.cur();
            if balance == 0 {
                match tok.kind {
                    TokenKind::Semi => {
                        self.bump();
                        return;
                    }
                    TokenKind::RBrace => return,
                    TokenKind::Let | TokenKind::Return | TokenKind::For | TokenKind::While
                        if tok.preceded_by_newline =>
                    {
                        return;
                    }
                    _ => {}
                }
            }
            if is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if is_closer(tok.kind) {
                balance = balance.saturating_sub(1);
            }
            self.bump();
        }
    }

    /// Item recovery: skips to the next `fn`, `layer`, `let` or `struct NAME` at
    /// bracket depth 0, tracking nesting so the body of a broken item is skipped
    /// whole. A stray closer at depth 0 is skipped too.
    fn recover_item(&mut self) {
        let mut balance: u32 = 0;
        while !self.at_eof() {
            if balance == 0 && self.at_item_start() {
                return;
            }
            let tok = self.bump();
            if is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if is_closer(tok.kind) {
                balance = balance.saturating_sub(1);
            }
        }
    }

    // ----- Depth limits -----

    /// Enters one nesting construct. Returns false, entering nothing, when that
    /// would exceed [`MAX_NESTING`]; the caller then reports it with
    /// [`Parser::too_deep`] and skips the construct.
    fn enter(&mut self) -> bool {
        if self.depth >= MAX_NESTING {
            return false;
        }
        self.depth += 1;
        self.touch();
        true
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn too_deep(&mut self, at: Token<'a>) {
        self.error_at(
            at,
            ParseErrorKind::NestingTooDeep,
            Some(Cow::Borrowed(NESTING_HINT)),
        );
    }

    /// Records that a node exists at the current depth.
    fn touch(&mut self) {
        self.peak = self.peak.max(self.depth);
    }

    /// Records that a subtree rooted at the current depth is `height` levels tall.
    fn touch_height(&mut self, height: u32) {
        let deepest = self.depth.saturating_add(height.saturating_sub(1));
        self.peak = self.peak.max(deepest);
    }

    /// Starts measuring the height of what is parsed next, at the current depth.
    /// Pass the returned value to [`Parser::measure_end`] at the same depth.
    ///
    /// Heights are measured in depth units: every nesting construct entered
    /// (`enter`) and every chain link (`touch_height`) counts one. A measured
    /// height is an upper bound on the subtree's height in those units.
    ///
    /// (A pair of calls rather than one function taking a closure, because the
    /// closure would add two stack frames to every nesting level.)
    fn measure_begin(&mut self) -> u32 {
        std::mem::replace(&mut self.peak, self.depth)
    }

    /// Ends a measurement: the height of what was built since `measure_begin`
    /// returned `outer` (1 for a single node at the current depth, plus one per
    /// level below it). Restores the enclosing measurement.
    fn measure_end(&mut self, outer: u32) -> u32 {
        let height = self.peak.saturating_sub(self.depth).saturating_add(1);
        self.peak = self.peak.max(outer);
        height
    }

    /// True if a chain rooted at the current depth with this height is too deep.
    fn chain_too_deep(&self, height: u32) -> bool {
        self.depth.saturating_add(height) > MAX_EXPR_DEPTH
    }

    /// Reports an over-deep chain at `at`, skips the rest of the expression, and
    /// returns an `Error` expression from `start`.
    #[inline(never)]
    fn chain_overflow(&mut self, at: Token<'a>, start: usize) -> Expr<'a> {
        self.error_at(
            at,
            ParseErrorKind::ExpressionTooDeep,
            Some(Cow::Borrowed(EXPR_DEPTH_HINT)),
        );
        self.skip_expr_rest();
        Expr {
            kind: ExprKind::Error,
            span: self.span_from(start),
        }
    }
}

fn is_doc(tok: &Token<'_>) -> bool {
    matches!(tok.kind, TokenKind::DocComment(_))
}

fn is_opener(kind: TokenKind<'_>) -> bool {
    matches!(
        kind,
        TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace
    )
}

fn is_closer(kind: TokenKind<'_>) -> bool {
    matches!(
        kind,
        TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace
    )
}

/// True if `closer` closes `opener`.
fn pairs(opener: TokenKind<'_>, closer: TokenKind<'_>) -> bool {
    matches!(
        (opener, closer),
        (TokenKind::LParen, TokenKind::RParen)
            | (TokenKind::LBracket, TokenKind::RBracket)
            | (TokenKind::LBrace, TokenKind::RBrace)
    )
}

/// The spelling of a delimiter in backticks, for messages: "`)`".
fn closer_text(kind: TokenKind<'_>) -> &'static str {
    match kind {
        TokenKind::LParen => "`(`",
        TokenKind::RParen => "`)`",
        TokenKind::LBracket => "`[`",
        TokenKind::RBracket => "`]`",
        TokenKind::LBrace => "`{`",
        TokenKind::RBrace => "`}`",
        _ => "`?`",
    }
}

/// Line and column of a byte offset, counted the way the lexer counts: `\n`, a
/// lone `\r` and `\r\n` (once) end lines, a BOM at offset 0 takes no column, and
/// every other char takes one column.
pub(super) fn position_of(src: &str, offset: usize) -> (u32, u32) {
    let (mut line, mut col) = (1u32, 1u32);
    let mut chars = src.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if i >= offset {
            break;
        }
        if i == 0 && c == '\u{FEFF}' {
            continue;
        }
        let ends_line =
            c == '\n' || (c == '\r' && chars.peek().map(|&(_, next)| next) != Some('\n'));
        if ends_line {
            line = line.saturating_add(1);
            col = 1;
        } else {
            col = col.saturating_add(1);
        }
    }
    (line, col)
}

/// An `Eof` token for a token slice that has none: at the end of `src`.
fn synthesized_eof<'a>(src: &str, last: Option<&Token<'a>>) -> Token<'a> {
    let (line, col) = position_of(src, src.len());
    let gap_start = last.map_or(0, |t| t.span.end);
    let preceded_by_newline = src
        .get(gap_start..)
        .is_some_and(|gap| gap.contains(['\n', '\r']));
    Token {
        kind: TokenKind::Eof,
        span: Span::new(src.len(), src.len()),
        line,
        col,
        preceded_by_newline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_of_counts_like_the_lexer() {
        let src = "a\r\nb\rc θ\n";
        assert_eq!(position_of(src, 0), (1, 1));
        assert_eq!(position_of(src, 3), (2, 1));
        assert_eq!(position_of(src, 5), (3, 1));
        assert_eq!(position_of(src, 7), (3, 3));
        assert_eq!(position_of(src, src.len()), (4, 1));
        assert_eq!(position_of("\u{FEFF}x", 3), (1, 1));
    }

    #[test]
    fn missing_eof_is_synthesized() {
        let src = "let x = 1;\n";
        let mut toks = efe_lexer::lex(src).tokens;
        toks.pop();
        let parser = Parser::new(src, &toks);
        assert_eq!(parser.eof.span, Span::new(src.len(), src.len()));
        assert_eq!((parser.eof.line, parser.eof.col), (2, 1));
        assert!(parser.eof.preceded_by_newline);
    }
}

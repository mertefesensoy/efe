//! Blocks and statements.
//!
//! ```text
//! block       = "{" stmt* [ expr ] "}"                // a final expr without ";" is the block's value
//! stmt        = "let" ["mut"] IDENT [ ":" type ] "=" expr ";"
//!             | place "=" expr ";"                    // assignment is a statement, not an expression
//!             | "return" [ expr ] ";"
//!             | block_like                            // no ";" needed after these
//!             | expr ";"
//! block_like  = if_expr | "for" IDENT "in" expr block | "while" expr block | block
//! if_expr     = "if" expr block [ "else" ( if_expr | block ) ]
//! ```
//!
//! An `if` or block at the start of a statement ends at its closing `}`, as in
//! Rust: `if c { a } else { b } - 1` is the `if` statement, then a new statement
//! starting with `-`. When such a statement is the last thing in the block it
//! becomes the block's value. A `;` right after a block-like statement is
//! accepted and ignored.
//!
//! Statement parsers push what they build straight into the block under
//! construction ([`BlockBuilder`]) rather than returning it, and build nodes in
//! out-of-line helpers: blocks nest, so these functions are on a recursion path
//! and their stack frames are kept small (see `exprs.rs`).

use std::borrow::Cow;

use efe_lexer::{Token, TokenKind};

use super::Parser;
use crate::ast::{Block, Expr, ExprKind, Ident, Stmt, StmtKind, Type};
use crate::error::ParseErrorKind;

/// The block being built.
#[derive(Default)]
struct BlockBuilder<'a> {
    stmts: Vec<Stmt<'a>>,
    tail: Option<Box<Expr<'a>>>,
    /// True if the last statement was an `if` or block without `;`, for the hint
    /// on `if c { a } else { b } * 2`.
    after_block_like: bool,
}

impl<'a> Parser<'a, '_> {
    /// `block`, with the cursor on `{`. `counts` says whether the block is a
    /// nesting level of its own; it is false for the blocks of an `if`, which
    /// counts as one level together with them.
    pub(super) fn parse_block(&mut self, counts: bool) -> Block<'a> {
        if counts && !self.enter() {
            return self.block_too_deep();
        }
        let open = self.bump();
        self.open.push(open.kind);
        let saved = std::mem::replace(&mut self.no_struct, false);
        let mut block = BlockBuilder::default();
        loop {
            if self.eat(TokenKind::RBrace).is_some() {
                break;
            }
            if self.at_eof() {
                self.missing_close(open, TokenKind::RBrace);
                break;
            }
            if matches!(self.kind(), TokenKind::RParen | TokenKind::RBracket) {
                if self.closer_ends_block(open) {
                    break;
                }
                continue;
            }
            let before = self.pos;
            self.parse_stmt(&mut block);
            // A tail is only taken right before `}`, so the next pass ends the loop.
            if self.pos == before && !self.at(TokenKind::RBrace) && !self.at_eof() {
                self.bump();
            }
        }
        self.no_struct = saved;
        self.open.pop();
        if counts {
            self.leave();
        }
        Block {
            stmts: block.stmts,
            tail: block.tail,
            span: self.span_from(open.span.start),
        }
    }

    /// A `)` or `]` at the start of a statement. If it closes an enclosing
    /// bracket, this block was never closed: reported, and true is returned.
    /// Otherwise it closes nothing: reported as unmatched and skipped.
    #[inline(never)]
    fn closer_ends_block(&mut self, open: Token<'a>) -> bool {
        let tok = self.cur();
        if self.open.iter().any(|k| super::pairs(*k, tok.kind)) {
            self.missing_close(open, TokenKind::RBrace);
            return true;
        }
        self.error_at(
            tok,
            ParseErrorKind::UnmatchedCloser {
                delim: super::closer_text(tok.kind).trim_matches('`'),
            },
            Some(Cow::Borrowed(
                "remove it, or add the opening bracket it closes",
            )),
        );
        self.bump();
        false
    }

    /// Too deep at a block: reported, skipped whole, and returned as a block
    /// holding one `Error` statement.
    #[inline(never)]
    fn block_too_deep(&mut self) -> Block<'a> {
        let open = self.cur();
        self.too_deep(open);
        self.skip_group();
        let span = self.span_from(open.span.start);
        Block {
            stmts: vec![Stmt {
                kind: StmtKind::Error,
                span,
            }],
            tail: None,
            span,
        }
    }

    /// One statement, or the block's tail expression, pushed into `block`.
    fn parse_stmt(&mut self, block: &mut BlockBuilder<'a>) {
        let after_block_like = std::mem::take(&mut block.after_block_like);
        match self.kind() {
            TokenKind::Semi => self.stray_semi(),
            TokenKind::Let => self.parse_let(block),
            TokenKind::Return => self.parse_return(block),
            TokenKind::For => self.parse_for(block),
            TokenKind::While => self.parse_while(block),
            TokenKind::If | TokenKind::LBrace | TokenKind::Match => self.parse_block_like(block),
            TokenKind::Else => self.stray_else(),
            TokenKind::Fn => self.nested_item(block, "fn"),
            TokenKind::Layer => self.nested_item(block, "layer"),
            TokenKind::Ident(word @ ("struct" | "enum"))
                if matches!(self.nth(1).kind, TokenKind::Ident(_))
                    && self.nth(2).kind == TokenKind::LBrace =>
            {
                let what = if word == "enum" { "enum" } else { "struct" };
                self.nested_item(block, what);
            }
            _ => self.parse_expr_stmt(block, after_block_like),
        }
    }

    #[inline(never)]
    fn stray_semi(&mut self) {
        let tok = self.cur();
        self.error_at(
            tok,
            ParseErrorKind::StraySemi,
            Some(Cow::Borrowed("remove it")),
        );
        self.bump();
    }

    #[inline(never)]
    fn stray_else(&mut self) {
        self.expected_hint(
            "a statement",
            Some("`else` must follow the `}` of an `if` block"),
        );
        self.bump();
        self.recover_stmt();
    }

    /// A `fn`, `layer` or `struct` declaration inside a block: reported, then
    /// skipped up to and including its body.
    #[inline(never)]
    fn nested_item(&mut self, block: &mut BlockBuilder<'a>, keyword: &'static str) {
        let start = self.cur();
        self.error_at(
            start,
            ParseErrorKind::NestedItem { keyword },
            Some(Cow::Borrowed(
                "move the declaration out of the block, to the top level",
            )),
        );
        self.skip_to(|_, t| matches!(t.kind, TokenKind::LBrace | TokenKind::Semi));
        if self.at(TokenKind::LBrace) {
            self.skip_group();
        } else {
            self.eat(TokenKind::Semi);
        }
        self.push_stmt(block, StmtKind::Error, start.span.start);
    }

    /// `"let" ["mut"] IDENT [ ":" type ] "=" expr ";"`
    fn parse_let(&mut self, block: &mut BlockBuilder<'a>) {
        let start = self.bump().span.start; // let
        let mutable = self.eat(TokenKind::Mut).is_some();
        let Some(name) = self.expect_ident("a name") else {
            return self.stmt_error(block, start);
        };
        let ty = self.parse_annotation();
        if self.eat(TokenKind::Eq).is_none() {
            self.expected_hint("`=`", Some("a `let` needs a value, as in `let x = 0;`"));
            return self.stmt_error(block, start);
        }
        let value = self.parse_expr();
        self.expect_semi(Self::recover_stmt);
        self.push_let(block, start, mutable, name, ty, value);
    }

    /// `[ ":" type ]`
    pub(super) fn parse_annotation(&mut self) -> Option<Type<'a>> {
        if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type())
        } else {
            None
        }
    }

    #[inline(never)]
    fn push_let(
        &mut self,
        block: &mut BlockBuilder<'a>,
        start: usize,
        mutable: bool,
        name: Ident<'a>,
        ty: Option<Type<'a>>,
        value: Expr<'a>,
    ) {
        let kind = StmtKind::Let {
            mutable,
            name,
            ty,
            value,
        };
        self.push_stmt(block, kind, start);
    }

    /// `"return" [ expr ] ";"`
    fn parse_return(&mut self, block: &mut BlockBuilder<'a>) {
        let start = self.bump().span.start; // return
        let value = if self.can_start_operand(self.cur()) || self.at(TokenKind::DotDot) {
            Some(self.parse_expr())
        } else {
            None
        };
        self.finish_return(block, start, value);
    }

    #[inline(never)]
    fn finish_return(
        &mut self,
        block: &mut BlockBuilder<'a>,
        start: usize,
        value: Option<Expr<'a>>,
    ) {
        self.expect_semi(Self::recover_stmt);
        self.push_stmt(block, StmtKind::Return(value), start);
    }

    /// `"for" IDENT "in" expr block`. `in` is a contextual keyword.
    fn parse_for(&mut self, block: &mut BlockBuilder<'a>) {
        let start = self.bump().span.start; // for
        let Some(var) = self.expect_ident("a loop variable") else {
            return self.stmt_error(block, start);
        };
        if !self.at_word("in") {
            self.expected_hint("`in`", Some("a `for` loop is `for x in xs { ... }`"));
            return self.stmt_error(block, start);
        }
        self.bump(); // in
        let iter = self.parse_header_expr();
        if !self.at(TokenKind::LBrace) {
            return self.loop_without_body(block, start);
        }
        let body = self.parse_block(true);
        self.finish_for(block, start, var, iter, body);
    }

    #[inline(never)]
    fn finish_for(
        &mut self,
        block: &mut BlockBuilder<'a>,
        start: usize,
        var: Ident<'a>,
        iter: Expr<'a>,
        body: Block<'a>,
    ) {
        self.eat(TokenKind::Semi);
        self.push_stmt(block, StmtKind::For { var, iter, body }, start);
    }

    /// `"while" expr block`
    fn parse_while(&mut self, block: &mut BlockBuilder<'a>) {
        let start = self.bump().span.start; // while
        let cond = self.parse_header_expr();
        if !self.at(TokenKind::LBrace) {
            return self.loop_without_body(block, start);
        }
        let body = self.parse_block(true);
        self.finish_while(block, start, cond, body);
    }

    #[inline(never)]
    fn finish_while(
        &mut self,
        block: &mut BlockBuilder<'a>,
        start: usize,
        cond: Expr<'a>,
        body: Block<'a>,
    ) {
        self.eat(TokenKind::Semi);
        self.push_stmt(block, StmtKind::While { cond, body }, start);
    }

    #[inline(never)]
    fn loop_without_body(&mut self, block: &mut BlockBuilder<'a>, start: usize) {
        self.expected_hint("`{`", Some("the loop body is a block: `{ ... }`"));
        self.stmt_error(block, start);
    }

    /// An `if` or block at the start of a statement. It ends at its `}`; a
    /// following `;` is accepted, and right before the block's `}` it becomes the
    /// block's value.
    fn parse_block_like(&mut self, block: &mut BlockBuilder<'a>) {
        let expr = match self.kind() {
            TokenKind::If => self.parse_if(),
            TokenKind::Match => self.parse_match(),
            _ => self.parse_block_expr(),
        };
        self.finish_block_like(block, expr);
    }

    #[inline(never)]
    fn finish_block_like(&mut self, block: &mut BlockBuilder<'a>, expr: Expr<'a>) {
        let start = expr.span.start;
        if self.eat(TokenKind::Semi).is_some() {
            self.push_stmt(block, StmtKind::Expr(expr), start);
        } else if self.at(TokenKind::RBrace) {
            block.tail = Some(Box::new(expr));
        } else {
            let span = expr.span;
            block.stmts.push(Stmt {
                kind: StmtKind::Expr(expr),
                span,
            });
            block.after_block_like = true;
        }
    }

    /// An expression statement, an assignment, or the block's tail.
    fn parse_expr_stmt(&mut self, block: &mut BlockBuilder<'a>, after_block_like: bool) {
        if after_block_like && self.infix_only(self.kind()) {
            self.hint_after_block_like();
        }
        let expr = self.parse_expr();
        if self.at(TokenKind::Eq) {
            self.parse_assign(block, expr);
        } else {
            self.finish_expr_stmt(block, expr);
        }
    }

    #[inline(never)]
    fn hint_after_block_like(&mut self) {
        self.expected_hint(
            "an expression",
            Some("an `if` or block at the start of a statement ends at its `}`; wrap it in parentheses to use its value"),
        );
    }

    /// `place = value ;`, with the cursor on `=`.
    fn parse_assign(&mut self, block: &mut BlockBuilder<'a>, target: Expr<'a>) {
        self.bump(); // =
        let value = self.parse_expr();
        self.finish_assign(block, target, value);
    }

    #[inline(never)]
    fn finish_assign(&mut self, block: &mut BlockBuilder<'a>, target: Expr<'a>, value: Expr<'a>) {
        let target = if is_place(&target) {
            target
        } else {
            if !matches!(target.kind, ExprKind::Error) {
                self.error_span(
                    target.span,
                    ParseErrorKind::InvalidAssignTarget,
                    Some(Cow::Borrowed(
                        "only a name, a field such as `x.w` or an index such as `x[i]` can be assigned to",
                    )),
                );
            }
            Expr {
                kind: ExprKind::Error,
                span: target.span,
            }
        };
        let start = target.span.start;
        self.expect_semi(Self::recover_stmt);
        self.push_stmt(block, StmtKind::Assign { target, value }, start);
    }

    #[inline(never)]
    fn finish_expr_stmt(&mut self, block: &mut BlockBuilder<'a>, expr: Expr<'a>) {
        if self.at(TokenKind::RBrace) {
            block.tail = Some(Box::new(expr));
            return;
        }
        let start = expr.span.start;
        self.expect_semi(Self::recover_stmt);
        self.push_stmt(block, StmtKind::Expr(expr), start);
    }

    /// Recovers from a failed statement and pushes it as an `Error` statement.
    #[inline(never)]
    fn stmt_error(&mut self, block: &mut BlockBuilder<'a>, start: usize) {
        self.recover_stmt();
        self.push_stmt(block, StmtKind::Error, start);
    }

    /// Pushes a statement spanning from `start` to the last consumed token.
    #[inline(never)]
    fn push_stmt(&mut self, block: &mut BlockBuilder<'a>, kind: StmtKind<'a>, start: usize) {
        let span = self.span_from(start);
        block.stmts.push(Stmt { kind, span });
    }
}

/// A place that can be assigned to: a name, a field access or an index.
fn is_place(expr: &Expr<'_>) -> bool {
    matches!(
        expr.kind,
        ExprKind::Name(_) | ExprKind::Field { .. } | ExprKind::Index { .. }
    )
}

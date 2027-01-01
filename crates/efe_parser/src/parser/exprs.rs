//! Expressions.
//!
//! Binary operators go through one Pratt loop ([`Parser::parse_bin`]). Each
//! operator has a left and a right binding power; a higher power binds tighter,
//! and a left-associative operator has `right = left + 1`.
//!
//! | Level | Operators | Power | Associativity |
//! |-------|-----------|-------|---------------|
//! | 1 | `\|\|` | 2, 3 | left |
//! | 2 | `&&` | 4, 5 | left |
//! | 3 | `== != < > <= >=` | 6, 7 | none: `a < b < c` is an error |
//! | 4 | `..` | 8, 9 | none; either side may be omitted |
//! | 5 | `\|>` | 10, 11 | left |
//! | 6 | `+ -` | 12, 13 | left |
//! | 7 | `* / % @ .*` | 14, 15 | left |
//! | 8 | prefix `- !` | | [`Parser::parse_prefix`] |
//! | 9 | `**` | | right, tighter than a prefix on its left ([`Parser::parse_power`]) |
//! | 10 | call, index, field | | postfix ([`Parser::parse_postfix`]) |
//!
//! Non-associativity is checked in the loop: a comparison (or range) folded
//! into a left side that this same loop just built from a comparison (or
//! range) is a chained-operator error. A parenthesized comparison is a `Paren`
//! node, so `(a < b) < c` is allowed.
//!
//! # Stack use
//!
//! Every nesting level of the source (a bracket, a block, a prefix operator)
//! costs one trip around a cycle of these functions, so their stack frames
//! decide how much stack the deepest allowed input needs. The functions on a
//! cycle therefore keep only what they must hold across the recursive call;
//! building nodes and reporting errors happen in small `#[inline(never)]`
//! helpers, so neither a debug build (which gives every temporary its own slot)
//! nor a release build (which would inline them) grows the cycle's frames.

use std::borrow::Cow;

use efe_lexer::{Span, Token, TokenKind};

use super::{ListCtx, Parser};
use crate::ast::{
    Arg, Arm, BinaryOp, Block, Expr, ExprKind, FieldPattern, Ident, IfExpr, InterpPart, Lit,
    MatchExpr, Pattern, PatternKind, UnaryOp,
};
use crate::error::{Found, ParseErrorKind};

/// Binding powers of the non-associative and pseudo levels.
const CMP: (u8, u8) = (6, 7);
const RANGE: (u8, u8) = (8, 9);
const ADD: (u8, u8) = (20, 21);

const GRAD_HINT: &str = "write `grad(expr, wrt: x)`";

/// What an infix token does in the operator loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Infix {
    Op(BinaryOp),
    Range,
    /// A lexer `Error` token between two operands, such as the `$` in
    /// `a $ b`. The lexer already reported it, so it is folded into a silent
    /// `Error` node instead of cascading into "expected `;`".
    Junk,
}

/// The infix role and binding powers of `tok`, if it has one.
fn infix(tok: Token<'_>) -> Option<(Infix, u8, u8)> {
    let op = match tok.kind {
        TokenKind::PipePipe => BinaryOp::Or,
        TokenKind::AmpAmp => BinaryOp::And,
        TokenKind::EqEq => BinaryOp::Eq,
        TokenKind::BangEq => BinaryOp::Ne,
        TokenKind::Lt => BinaryOp::Lt,
        TokenKind::Gt => BinaryOp::Gt,
        TokenKind::LtEq => BinaryOp::Le,
        TokenKind::GtEq => BinaryOp::Ge,
        TokenKind::PipeGt => BinaryOp::Pipe,
        TokenKind::Plus => BinaryOp::Add,
        TokenKind::Minus => BinaryOp::Sub,
        TokenKind::Star => BinaryOp::Mul,
        TokenKind::Slash => BinaryOp::Div,
        TokenKind::Percent => BinaryOp::Rem,
        TokenKind::At => BinaryOp::MatMul,
        TokenKind::DotStar => BinaryOp::ElemMul,
        TokenKind::Pipe => BinaryOp::BitOr,
        TokenKind::Caret => BinaryOp::BitXor,
        TokenKind::Amp => BinaryOp::BitAnd,
        TokenKind::LtLt => BinaryOp::Shl,
        TokenKind::GtGt => BinaryOp::Shr,
        TokenKind::DotDot => return Some((Infix::Range, RANGE.0, RANGE.1)),
        TokenKind::Error if !tok.preceded_by_newline => {
            return Some((Infix::Junk, ADD.0, ADD.1));
        }
        _ => return None,
    };
    let (left, right) = match op {
        BinaryOp::Or => (2, 3),
        BinaryOp::And => (4, 5),
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
            CMP
        }
        BinaryOp::Pipe => (10, 11),
        // Rust's order among the bit operators (decision 107), all above
        // `..` and `|>`, below `+ -` (decision 120, D2): `a & b |> f` is
        // `(a & b) |> f`, as `a + b |> f` is `(a + b) |> f`.
        BinaryOp::BitOr => (12, 13),
        BinaryOp::BitXor => (14, 15),
        BinaryOp::BitAnd => (16, 17),
        BinaryOp::Shl | BinaryOp::Shr => (18, 19),
        BinaryOp::Add | BinaryOp::Sub => ADD,
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem | BinaryOp::MatMul | BinaryOp::ElemMul => {
            (22, 23)
        }
        // `**` is handled by `parse_power`, never by the loop.
        BinaryOp::Pow => return None,
    };
    Some((Infix::Op(op), left, right))
}

/// The state of one precedence level of the operator loop: the left side built
/// so far and what is needed to detect chained non-associative operators.
pub(super) struct Chain<'a> {
    start: usize,
    lhs: Expr<'a>,
    /// The left side's height in depth units.
    height: u32,
    /// The comparison this loop last built: its operands' spans and operator,
    /// for detecting `a < b < c` and building the hint.
    last_cmp: Option<(Span, BinaryOp, Span)>,
    /// True if the left side is a range built by this loop (or a leading `..b`).
    last_range: bool,
    /// True once a chained-operator error has been reported for this loop.
    reported: bool,
}

/// One level of the operator loop: what a recursive Pratt parser keeps in a
/// stack frame. Levels live on the parser's `levels` stack instead, so a ladder
/// of operators of different precedences (`a || b && c == d..e |> f + g * h`)
/// costs no stack frames.
pub(super) struct Level<'a> {
    /// The level's state, with its left side.
    chain: Chain<'a>,
    /// The level's minimum binding power.
    min_bp: u8,
    /// The operator this level waits on while its right side (the level above
    /// it on the stack) is parsed.
    waiting: Option<(Infix, Token<'a>)>,
}

/// What [`Parser::bin_step`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Start a new level for an operator's right side, at this binding power.
    Descend(u8),
    /// One operator was folded; look at the next token.
    Continue,
    /// The expression is complete: its value is the level at the call's base.
    Done,
}

fn error_expr<'a>(span: Span) -> Expr<'a> {
    Expr {
        kind: ExprKind::Error,
        span,
    }
}

impl<'a> Parser<'a, '_> {
    // ----- Entry points and token classes -----

    /// An expression. (Inlined even in debug builds: it is on every recursion
    /// path, and a frame of its own would only add stack per nesting level.)
    #[inline(always)]
    pub(super) fn parse_expr(&mut self) -> Expr<'a> {
        self.parse_bin(0)
    }

    /// An expression in an `if`, `while` or `for` header, where `{` starts the
    /// body: `x {` is not a struct literal there, and `..` does not take `{` as
    /// its end.
    pub(super) fn parse_header_expr(&mut self) -> Expr<'a> {
        let saved = std::mem::replace(&mut self.no_struct, true);
        let expr = self.parse_expr();
        self.no_struct = saved;
        expr
    }

    /// True if `tok` can begin an operand (a prefix or primary expression).
    pub(super) fn can_start_operand(&self, tok: Token<'a>) -> bool {
        match tok.kind {
            TokenKind::Ident(_)
            | TokenKind::Int { .. }
            | TokenKind::Float { .. }
            | TokenKind::Str(_)
            | TokenKind::FStr(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::Minus
            | TokenKind::Bang
            | TokenKind::If
            | TokenKind::Match
            | TokenKind::Grad
            | TokenKind::Error => true,
            TokenKind::LBrace => !self.no_struct,
            _ => false,
        }
    }

    /// True if `kind` is an operator that can only stand between two operands.
    pub(super) fn infix_only(&self, kind: TokenKind<'a>) -> bool {
        matches!(
            kind,
            TokenKind::Plus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::Percent
                | TokenKind::At
                | TokenKind::DotStar
                | TokenKind::StarStar
                | TokenKind::PipeGt
                | TokenKind::AmpAmp
                | TokenKind::PipePipe
                | TokenKind::Amp
                | TokenKind::Pipe
                | TokenKind::Caret
                | TokenKind::LtLt
                | TokenKind::GtGt
                | TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Lt
                | TokenKind::Gt
                | TokenKind::LtEq
                | TokenKind::GtEq
        )
    }

    /// True if an expression cannot continue at `tok`: an operand that is
    /// missing here is reported without consuming `tok`.
    fn is_operand_stop(&self, tok: Token<'a>) -> bool {
        match tok.kind {
            TokenKind::Semi
            | TokenKind::Comma
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
            | TokenKind::Eof
            | TokenKind::Let
            | TokenKind::Return
            | TokenKind::Fn
            | TokenKind::Layer
            | TokenKind::For
            | TokenKind::While
            | TokenKind::Else => true,
            TokenKind::LBrace => self.no_struct,
            _ => false,
        }
    }

    // ----- Binary operators -----

    /// The operator-precedence parser: an operand, then every infix operator
    /// whose left binding power is at least `min_bp`, each with a right side
    /// parsed at its right binding power.
    ///
    /// This is a Pratt parser with its recursion on the binding power turned
    /// into a loop over an explicit stack of levels (`self.levels`). Each pass
    /// of [`Parser::bin_step`] does one of three things:
    ///
    /// - **Descend.** An operator with `left_bp >= level_min` is consumed, the
    ///   current level waits on it, and its right side starts a new level at
    ///   `right_bp`, where a recursive parser would call itself.
    /// - **Fold.** An operator with no right side here (`a..`) is folded into the
    ///   current level.
    /// - **Ascend.** An operator that binds too loosely for the current level, or
    ///   no operator at all, completes the level. Its result is folded into the
    ///   level waiting below it, and the same token is checked again there.
    ///
    /// The tree is exactly the recursive parser's. But every level lives on the
    /// heap, and this function's own frame holds only an index, so each nesting
    /// level of the source costs one small frame here, however many precedence
    /// levels it climbs through.
    ///
    /// Each level's height is tracked as it grows (`a + b + c` is three levels),
    /// and an expression that would be deeper than
    /// [`MAX_EXPR_DEPTH`](crate::MAX_EXPR_DEPTH) is cut off with an error.
    fn parse_bin(&mut self, min_bp: u8) -> Expr<'a> {
        let base = self.levels.len();
        // The height watermark before this expression, restored if it is cut off.
        let peak_before = self.peak;
        self.push_level(min_bp);
        loop {
            match self.bin_step(base, peak_before) {
                Step::Descend(right_bp) => self.push_level(right_bp),
                Step::Continue => {}
                Step::Done => break,
            }
        }
        self.finish_bin(base)
    }

    /// Starts a level: parses its first operand, measures it, and pushes it.
    fn push_level(&mut self, min_bp: u8) {
        let outer = self.measure_begin();
        let lhs = self.parse_operand(min_bp);
        let height = self.measure_end(outer);
        self.store_level(lhs, height, min_bp);
    }

    #[inline(never)]
    fn store_level(&mut self, lhs: Expr<'a>, height: u32, min_bp: u8) {
        self.levels.push(Level {
            chain: Chain {
                start: lhs.span.start,
                last_range: matches!(lhs.kind, ExprKind::Range { .. }),
                lhs,
                height,
                last_cmp: None,
                reported: false,
            },
            min_bp,
            waiting: None,
        });
    }

    /// One pass of the operator loop over the levels above `base` (see
    /// [`Parser::parse_bin`]). Never recurses: the caller does, on `Descend`.
    #[inline(never)]
    fn bin_step(&mut self, base: usize, peak_before: u32) -> Step {
        let Some(level_min) = self.levels.last().map(|l| l.min_bp) else {
            return Step::Done;
        };
        let op_tok = self.cur();
        let folded_into = match infix(op_tok) {
            Some((infix, left_bp, right_bp)) if left_bp >= level_min => {
                self.bump();
                if self.infix_has_rhs(infix) {
                    if let Some(level) = self.levels.last_mut() {
                        level.waiting = Some((infix, op_tok));
                    }
                    return Step::Descend(right_bp);
                }
                let Some(mut level) = self.levels.pop() else {
                    return Step::Done;
                };
                self.fold_infix(&mut level.chain, infix, op_tok, None);
                (level, op_tok)
            }
            _ => {
                if self.levels.len() <= base + 1 {
                    return Step::Done;
                }
                let (Some(done), Some(mut level)) = (self.levels.pop(), self.levels.pop()) else {
                    return Step::Done;
                };
                let Some((op, at)) = level.waiting.take() else {
                    // Unreachable: every level below the top waits on an operator.
                    self.levels.push(level);
                    return Step::Done;
                };
                let rhs = (done.chain.lhs, done.chain.height);
                self.fold_infix(&mut level.chain, op, at, Some(rhs));
                (level, at)
            }
        };
        let (level, at) = folded_into;
        let too_deep = self.chain_too_deep(level.chain.height);
        self.levels.push(level);
        if too_deep {
            self.bin_overflow(base, at, peak_before);
            return Step::Done;
        }
        Step::Continue
    }

    /// Pops the finished expression: the one level left above `base`.
    #[inline(never)]
    fn finish_bin(&mut self, base: usize) -> Expr<'a> {
        let level = if self.levels.len() > base {
            self.levels.pop()
        } else {
            None
        };
        self.levels.truncate(base);
        match level {
            Some(level) => {
                self.touch_height(level.chain.height);
                level.chain.lhs
            }
            None => self.missing_expr(),
        }
    }

    /// An expression grew deeper than the limit: reports it at `at`, skips the
    /// rest of the expression, and replaces all of this call's levels with one
    /// `Error` expression covering the whole of it.
    #[inline(never)]
    fn bin_overflow(&mut self, base: usize, at: Token<'a>, peak_before: u32) {
        let start = self
            .levels
            .get(base)
            .map_or_else(|| self.prev_end(), |l| l.chain.start);
        self.levels.truncate(base);
        let error = self.chain_overflow(at, start);
        // The discarded tree no longer counts toward the enclosing measurement,
        // or every enclosing level would report the same depth again.
        self.peak = peak_before.max(self.depth);
        self.store_level(error, 1, 0);
    }

    /// An operand of the Pratt loop: a prefix expression, or a range with no
    /// start (`..b`, `..`). Inlined for the same reason as `parse_expr`.
    #[inline(always)]
    fn parse_operand(&mut self, min_bp: u8) -> Expr<'a> {
        if self.at(TokenKind::DotDot) {
            self.parse_open_range(min_bp)
        } else {
            self.parse_prefix()
        }
    }

    /// Whether the operator just consumed has a right operand here. A range's
    /// end is optional (`a..`), and a lexer error token takes an operand only on
    /// its own line.
    fn infix_has_rhs(&self, infix: Infix) -> bool {
        let next = self.cur();
        match infix {
            Infix::Op(_) => true,
            Infix::Range => self.can_start_operand(next),
            Infix::Junk => self.can_start_operand(next) && !next.preceded_by_newline,
        }
    }

    /// Folds one operator and its right side into the chain's left side,
    /// reporting chained comparisons and ranges.
    #[inline(never)]
    fn fold_infix(
        &mut self,
        chain: &mut Chain<'a>,
        infix: Infix,
        op_tok: Token<'a>,
        rhs: Option<(Expr<'a>, u32)>,
    ) {
        let lhs = std::mem::replace(&mut chain.lhs, error_expr(Span::default()));
        let (rhs, rhs_height) = match rhs {
            Some((expr, height)) => (Some(expr), height),
            None => (None, 0),
        };
        chain.height = chain.height.max(rhs_height).saturating_add(1);
        let end = rhs.as_ref().map_or(op_tok.span.end, |e| e.span.end);
        let span = Span::new(chain.start, end.max(op_tok.span.end));
        let missing = || error_expr(Span::new(op_tok.span.end, op_tok.span.end));
        match infix {
            Infix::Op(op) if op.is_comparison() => {
                let rhs = rhs.unwrap_or_else(missing);
                if let Some((a, first, b)) = chain.last_cmp {
                    if !chain.reported {
                        chain.reported = true;
                        let hint = self.chained_comparison_hint(a, first, b, op, rhs.span);
                        self.error_at(
                            op_tok,
                            ParseErrorKind::ChainedComparison,
                            Some(Cow::Owned(hint)),
                        );
                    }
                    chain.lhs = error_expr(span);
                } else {
                    chain.last_cmp = Some((lhs.span, op, rhs.span));
                    chain.lhs = binary(op, lhs, rhs, span);
                }
                chain.last_range = false;
            }
            Infix::Op(op) => {
                chain.lhs = binary(op, lhs, rhs.unwrap_or_else(missing), span);
                chain.last_cmp = None;
                chain.last_range = false;
            }
            Infix::Range => {
                if chain.last_range {
                    if !chain.reported {
                        chain.reported = true;
                        self.error_at(
                            op_tok,
                            ParseErrorKind::ChainedRange,
                            Some(Cow::Borrowed("a range has one `..`, as in `start..end`")),
                        );
                    }
                    chain.lhs = error_expr(span);
                } else {
                    chain.lhs = Expr {
                        kind: ExprKind::Range {
                            start: Some(Box::new(lhs)),
                            end: rhs.map(Box::new),
                        },
                        span,
                    };
                }
                chain.last_cmp = None;
                chain.last_range = true;
            }
            Infix::Junk => {
                chain.lhs = error_expr(span);
                chain.last_cmp = None;
                chain.last_range = false;
            }
        }
    }

    /// The hint for `a < b < c`: `use a < b && b < c`, built from the source
    /// when the operands are short and on one line, or the generic form.
    fn chained_comparison_hint(
        &self,
        a: Span,
        first: BinaryOp,
        b: Span,
        second: BinaryOp,
        c: Span,
    ) -> String {
        let text = |span: Span| {
            self.src
                .get(span.range())
                .filter(|t| !t.is_empty() && t.len() <= 40 && !t.contains(['\n', '\r']))
        };
        match (text(a), text(b), text(c)) {
            (Some(a), Some(b), Some(c)) => format!(
                "use {a} {} {b} && {b} {} {c}",
                first.as_str(),
                second.as_str()
            ),
            _ => "use a < b && b < c".to_owned(),
        }
    }

    /// `..b` or `..`. Where only a tighter operand fits (`a + ..b`) it is an
    /// error, since a range binds looser than the operator before it.
    ///
    /// A leading `..` counts as a nesting level, like a prefix operator: its end
    /// is parsed at a lower binding power than the operator before it, so
    /// `a + ..a + ..a + …` would otherwise recurse without bound.
    fn parse_open_range(&mut self, min_bp: u8) -> Expr<'a> {
        if !self.enter() {
            return self.rest_too_deep(self.cur().span.start);
        }
        let dots = self.bump();
        let misplaced = min_bp > RANGE.0;
        if misplaced {
            self.misplaced_range(dots);
        }
        let end = if self.can_start_operand(self.cur()) {
            Some(self.parse_bin(RANGE.1))
        } else {
            None
        };
        self.leave();
        self.touch();
        let span = self.span_from(dots.span.start);
        if misplaced {
            return error_expr(span);
        }
        Expr {
            kind: ExprKind::Range {
                start: None,
                end: end.map(Box::new),
            },
            span,
        }
    }

    #[inline(never)]
    fn misplaced_range(&mut self, dots: Token<'a>) {
        self.error_at(
            dots,
            ParseErrorKind::Unexpected {
                expected: "an expression",
                found: Found::Token(".."),
            },
            Some(Cow::Borrowed(
                "a range binds looser than this operator; put it in parentheses, as in `a + (..b)`",
            )),
        );
    }

    // ----- Prefix, power, postfix -----

    /// `- operand` and `! operand`, or a power expression.
    fn parse_prefix(&mut self) -> Expr<'a> {
        let op = match self.kind() {
            TokenKind::Minus => UnaryOp::Neg,
            TokenKind::Bang => UnaryOp::Not,
            _ => return self.parse_power(),
        };
        if !self.enter() {
            return self.rest_too_deep(self.cur().span.start);
        }
        let start = self.bump().span.start;
        let operand = self.parse_prefix();
        self.leave();
        unary(op, start, operand)
    }

    /// `postfix [ "**" prefix ]`: right-associative, and the right side may carry
    /// a prefix operator, so `2 ** 3 ** 2` is `2 ** (3 ** 2)`, `2 ** -1` works, and
    /// `-x ** 2` is `-(x ** 2)` (the prefix is parsed first, by the caller).
    fn parse_power(&mut self) -> Expr<'a> {
        let outer = self.measure_begin();
        let base = self.parse_postfix();
        let base_height = self.measure_end(outer);
        if self.at(TokenKind::StarStar) {
            self.parse_power_rhs(base, base_height)
        } else {
            base
        }
    }

    /// The `** prefix` part, with the cursor on `**`.
    fn parse_power_rhs(&mut self, base: Expr<'a>, base_height: u32) -> Expr<'a> {
        if !self.enter() {
            return self.rest_too_deep(base.span.start);
        }
        let op_end = self.bump().span.end;
        let rhs = self.parse_prefix();
        self.leave();
        // The base now sits one level below the new node.
        self.touch_height(base_height.saturating_add(1));
        let span = Span::new(base.span.start, rhs.span.end.max(op_end));
        binary(BinaryOp::Pow, base, rhs, span)
    }

    /// A primary expression followed by calls, indexes and field accesses.
    fn parse_postfix(&mut self) -> Expr<'a> {
        let outer = self.measure_begin();
        let primary = self.parse_primary();
        let height = self.measure_end(outer);
        self.parse_suffixes(primary, height, outer)
    }

    /// The postfix loop. A call `(` or index `[` must be on the same line as what
    /// it applies to: at the start of a line it begins a new statement instead,
    /// so a forgotten `;` before it is reported where it belongs.
    fn parse_suffixes(
        &mut self,
        mut expr: Expr<'a>,
        mut height: u32,
        peak_before: u32,
    ) -> Expr<'a> {
        let start = expr.span.start;
        loop {
            let tok = self.cur();
            let outer = self.measure_begin();
            // The suffix helpers rewrite `expr` in place, so this frame (on the
            // recursion path of every call and index) holds no extra `Expr`s.
            match tok.kind {
                TokenKind::LParen if !tok.preceded_by_newline => self.call_suffix(&mut expr),
                TokenKind::LBracket if !tok.preceded_by_newline => self.index_suffix(&mut expr),
                TokenKind::Dot => self.field_suffix(&mut expr),
                _ => {
                    self.measure_end(outer);
                    break;
                }
            }
            let suffix_height = self.measure_end(outer);
            height = height.saturating_add(1).max(suffix_height);
            if self.chain_too_deep(height) {
                let error = self.chain_overflow(tok, start);
                // As in `bin_overflow`: the discarded chain no longer counts.
                self.peak = peak_before.max(self.depth);
                return error;
            }
        }
        self.touch_height(height);
        expr
    }

    /// `callee ( args )`, with the cursor on `(`: turns `expr` into the call.
    fn call_suffix(&mut self, expr: &mut Expr<'a>) {
        let (args, end) = self.parse_call_args();
        let callee = std::mem::replace(expr, error_expr(Span::default()));
        *expr = call_expr(callee, args, end);
    }

    /// `base [ indices ]`, with the cursor on `[`: turns `expr` into the index.
    fn index_suffix(&mut self, expr: &mut Expr<'a>) {
        let (indices, end) = self.parse_index_args();
        let base = std::mem::replace(expr, error_expr(Span::default()));
        *expr = index_expr(base, indices, end);
    }

    /// `base . name`, with the cursor on `.`: turns `expr` into the field access.
    #[inline(never)]
    fn field_suffix(&mut self, expr: &mut Expr<'a>) {
        let base = std::mem::replace(expr, error_expr(Span::default()));
        *expr = self.field_access(base);
    }

    /// The field access after `.`. `x.0` (and `x.0.1`, which the lexer gives as
    /// `.` then the float `0.1`) is an error, as is any field on a literal.
    fn field_access(&mut self, base: Expr<'a>) -> Expr<'a> {
        let dot = self.bump();
        let tok = self.cur();
        let start = base.span.start;
        if matches!(base.kind, ExprKind::Lit(_)) {
            if matches!(
                tok.kind,
                TokenKind::Ident(_) | TokenKind::Int { .. } | TokenKind::Float { .. }
            ) {
                self.bump();
            }
            let span = self.span_from(start);
            self.error_span(
                span,
                ParseErrorKind::FieldOnLiteral,
                Some(Cow::Borrowed(
                    "call a function on the value instead, as in `exp(1.0)`",
                )),
            );
            return error_expr(span);
        }
        match tok.kind {
            TokenKind::Ident(name) => {
                self.bump();
                Expr {
                    kind: ExprKind::Field {
                        base: Box::new(base),
                        name: Ident {
                            name,
                            span: tok.span,
                        },
                    },
                    span: Span::new(start, tok.span.end),
                }
            }
            TokenKind::Int { .. } | TokenKind::Float { .. } => {
                self.bump();
                let span = self.span_from(start);
                self.error_span(
                    span,
                    ParseErrorKind::NumericField,
                    Some(Cow::Borrowed(
                        "field names are identifiers; to index, write `x[0]`",
                    )),
                );
                error_expr(span)
            }
            TokenKind::Error => {
                self.bump();
                error_expr(self.span_from(start))
            }
            _ => {
                self.expected("a field name");
                error_expr(Span::new(start, dot.span.end))
            }
        }
    }

    /// `"(" [ arg ("," arg)* [","] ] ")"` with the cursor on `(`. A named argument
    /// is a name followed by `:`; a positional argument after a named one is an
    /// error (reported once per call), but the argument is kept.
    fn parse_call_args(&mut self) -> (Vec<Arg<'a>>, usize) {
        if !self.enter() {
            return self.group_too_deep_list();
        }
        let open = self.bump();
        // Per-call state lives on the parser, saved around nested calls, so the
        // list can take `parse_arg` directly instead of a closure (one frame less
        // per nesting level).
        let saved = std::mem::take(&mut self.args);
        let result = self.parse_list(
            open,
            TokenKind::RParen,
            ListCtx::Expr,
            "`,` or `)`",
            Self::parse_arg,
        );
        self.args = saved;
        self.leave();
        result
    }

    /// One call argument.
    fn parse_arg(&mut self) -> Option<Arg<'a>> {
        let name = self.arg_name();
        let value = self.parse_expr();
        Some(self.finish_arg(name, value))
    }

    /// Consumes `name :` if the current argument is named, returning the name.
    fn arg_name(&mut self) -> Option<Ident<'a>> {
        let tok = self.cur();
        let TokenKind::Ident(name) = tok.kind else {
            return None;
        };
        if self.nth(1).kind != TokenKind::Colon {
            return None;
        }
        self.bump(); // name
        self.bump(); // :
        Some(Ident {
            name,
            span: tok.span,
        })
    }

    #[inline(never)]
    fn finish_arg(&mut self, name: Option<Ident<'a>>, value: Expr<'a>) -> Arg<'a> {
        let span = match name {
            Some(name) => {
                self.args.seen_named = true;
                Span::new(name.span.start, value.span.end.max(name.span.end))
            }
            None => {
                if self.args.seen_named && !self.args.reported {
                    self.args.reported = true;
                    self.error_span(
                        value.span,
                        ParseErrorKind::PositionalAfterNamed,
                        Some(Cow::Borrowed(
                            "put positional arguments first, as in `f(x, key: v)`",
                        )),
                    );
                }
                value.span
            }
        };
        Arg { name, value, span }
    }

    /// `"[" expr ("," expr)* [","] "]"` after an expression, with the cursor on
    /// `[`. An empty index is reported here.
    fn parse_index_args(&mut self) -> (Vec<Expr<'a>>, usize) {
        if !self.enter() {
            return self.group_too_deep_list();
        }
        let open = self.bump();
        if self.at(TokenKind::RBracket) {
            self.expected_hint(
                "an index",
                Some("write the index inside the brackets, as in `x[0]` or `x[.., 1]`"),
            );
        }
        let result = self.parse_list(
            open,
            TokenKind::RBracket,
            ListCtx::Expr,
            "`,` or `]`",
            Self::parse_list_expr,
        );
        self.leave();
        result
    }

    /// A list element that is an expression.
    fn parse_list_expr(&mut self) -> Option<Expr<'a>> {
        Some(self.parse_expr())
    }

    // ----- Primary expressions -----

    /// Literals, names, `( expr )`, arrays, blocks, `if` and `grad`.
    fn parse_primary(&mut self) -> Expr<'a> {
        match self.kind() {
            TokenKind::LParen => self.parse_paren(),
            TokenKind::LBracket => self.parse_array(),
            TokenKind::LBrace => self.parse_block_expr(),
            TokenKind::If => self.parse_if(),
            TokenKind::Match => self.parse_match(),
            TokenKind::Grad => self.parse_grad(),
            TokenKind::FStr(raw) => self.parse_fstring(raw),
            TokenKind::Error => self.absorb_lex_error(),
            TokenKind::Ident(_) if self.struct_literal_ahead() => self.struct_literal(),
            _ => self.parse_leaf(),
        }
    }

    /// An `f"…"` string (decisions 110 and 112): its text and holes. Each
    /// hole's expression is lexed on its own (the lexer already checked it)
    /// and parsed by a parser of its own that starts at this depth, with the
    /// hole counted as one nesting level, as a parenthesis is: a hole can't
    /// hold another `f"…"` (no string can go inside one), so this recursion
    /// is at most one level of parsers deep.
    #[inline(never)]
    fn parse_fstring(&mut self, raw: &'a str) -> Expr<'a> {
        if !self.enter() {
            return self.group_too_deep();
        }
        let tok = self.bump();
        // The text starts after `f"`.
        let base = tok.span.start + 2;
        let mut parts = Vec::new();
        for part in efe_lexer::fstr_parts(raw) {
            match part {
                efe_lexer::FStrPart::Text { start, end } => parts.push(InterpPart::Text {
                    raw: raw.get(start..end).unwrap_or(""),
                    span: Span::new(base + start, base + end),
                }),
                efe_lexer::FStrPart::Hole { start, end, spec } => {
                    let expr = self.parse_hole(tok, raw, base, start, end);
                    let spec = spec
                        .map(|(a, b)| (raw.get(a..b).unwrap_or(""), Span::new(base + a, base + b)));
                    parts.push(InterpPart::Hole { expr, spec });
                }
            }
        }
        self.leave();
        Expr {
            kind: ExprKind::Interp(parts),
            span: tok.span,
        }
    }

    /// The expression of one hole, at `raw[start..end]`, parsed on its own
    /// tokens with spans and positions placed in the source.
    #[inline(never)]
    fn parse_hole(
        &mut self,
        tok: Token<'a>,
        raw: &'a str,
        base: usize,
        start: usize,
        end: usize,
    ) -> Expr<'a> {
        let text = raw.get(start..end).unwrap_or("");
        let col = tok.col
            + 2
            + u32::try_from(raw.get(..start).unwrap_or("").chars().count()).unwrap_or(0);
        let mut toks = efe_lexer::lex_part(text).tokens;
        for t in &mut toks {
            t.span = Span::new(t.span.start + base + start, t.span.end + base + start);
            t.col = col + t.col - 1;
            t.line = tok.line;
            t.preceded_by_newline = false;
        }
        let mut sub = Box::new(super::Parser::new(self.src, &toks));
        // A value that is missing right at the start belongs into the hole.
        sub.from = base + start;
        sub.depth = self.depth;
        sub.peak = self.depth;
        let expr = sub.parse_expr();
        if !sub.at_eof() {
            sub.expected_hint("`}` after the value", Some("a hole holds one expression"));
        }
        self.peak = self.peak.max(sub.peak);
        for e in std::mem::take(&mut sub.errors) {
            if self.reported.insert(e.span.start) {
                self.errors.push(e);
            }
        }
        expr
    }

    /// A name or a literal, or an unexpected token.
    #[inline(never)]
    fn parse_leaf(&mut self) -> Expr<'a> {
        let tok = self.cur();
        let kind = match tok.kind {
            TokenKind::Ident(name) => ExprKind::Name(name),
            TokenKind::Int { digits, suffix } => ExprKind::Lit(Lit::Int { digits, suffix }),
            TokenKind::Float { digits, suffix } => ExprKind::Lit(Lit::Float { digits, suffix }),
            TokenKind::Str(raw) => ExprKind::Lit(Lit::Str(raw)),
            TokenKind::True => ExprKind::Lit(Lit::Bool(true)),
            TokenKind::False => ExprKind::Lit(Lit::Bool(false)),
            _ => return self.unexpected_operand(),
        };
        self.bump();
        self.touch();
        Expr {
            kind,
            span: tok.span,
        }
    }

    /// A lexer `Error` token where an operand belongs. The lexer already reported
    /// it, so this adds no diagnostic. An operand glued right after it on the
    /// same line (`#x`) is absorbed too, so one bad character does not cascade
    /// into "expected `;`".
    fn absorb_lex_error(&mut self) -> Expr<'a> {
        let start = self.bump().span.start;
        while self.at(TokenKind::Error) && !self.cur().preceded_by_newline {
            self.bump();
        }
        let next = self.cur();
        if self.can_start_operand(next) && !next.preceded_by_newline {
            let _ = self.parse_prefix();
        }
        self.touch();
        error_expr(self.span_from(start))
    }

    /// A token that cannot start an operand. Reported once; a stray operator
    /// (or a run of them) is then skipped together with the operand after it,
    /// so `a = * b;` gives one error, not two.
    fn unexpected_operand(&mut self) -> Expr<'a> {
        let start = self.report_unexpected_operand();
        let Some(start) = start else {
            return self.missing_expr();
        };
        let next = self.cur();
        if self.can_start_operand(next) && !next.preceded_by_newline {
            let _ = self.parse_prefix();
        }
        self.touch();
        error_expr(self.span_from(start))
    }

    /// Reports the token that cannot start an operand. If it is a stop token
    /// (`;`, a closer, a statement keyword…) it is left in place and `None` is
    /// returned; otherwise it and any junk after it are skipped, and the start
    /// offset is returned.
    #[inline(never)]
    fn report_unexpected_operand(&mut self) -> Option<usize> {
        let tok = self.cur();
        let hint = match tok.kind {
            // `|x| x + 1` and `|| x` are closures, which Efe doesn't have.
            TokenKind::PipePipe | TokenKind::Pipe => Some("closures are not supported"),
            TokenKind::Amp | TokenKind::AmpAmp => {
                Some("there are no references: values are passed as they are")
            }
            TokenKind::Tensor => Some("`tensor` is a type and cannot be used as a value"),
            TokenKind::DotDot => Some("put the range in parentheses"),
            _ => None,
        };
        self.expected_hint("an expression", hint);
        if self.is_operand_stop(tok) {
            return None;
        }
        loop {
            let next = self.cur();
            if self.at_eof() || self.is_operand_stop(next) || self.can_start_operand(next) {
                break;
            }
            self.bump();
        }
        Some(tok.span.start)
    }

    /// True if the current name begins a struct literal: `Name {` on one line,
    /// followed by `}` or by `field:` / `field,` / `field }`. Never in an `if`,
    /// `while` or `for` header, where `x {` starts the body.
    fn struct_literal_ahead(&self) -> bool {
        if self.no_struct {
            return false;
        }
        let brace = self.nth(1);
        if brace.kind != TokenKind::LBrace || brace.preceded_by_newline {
            return false;
        }
        match self.nth(2).kind {
            TokenKind::RBrace => true,
            TokenKind::Ident(_) => matches!(
                self.nth(3).kind,
                TokenKind::Colon | TokenKind::Comma | TokenKind::RBrace
            ),
            _ => false,
        }
    }

    /// `Name { … }`: reported as one error covering the whole literal, with a
    /// hint showing the named-argument call that builds the same value.
    #[inline(never)]
    fn struct_literal(&mut self) -> Expr<'a> {
        // TODO(v2): struct literals (`Config { d: 512 }`). v1 builds structs and
        // layers only with named-argument calls, `Config(d: 512)`, which avoids the
        // `if x {` ambiguity: a block and a struct literal start the same way. v2
        // must choose a fix: Rust's rule (no struct literals in `if`/`while`/`for`
        // headers, which `no_struct` already tracks) or a different literal syntax.
        // This is where the literal would be parsed instead of skipped.
        let name = self.bump();
        let open = self.cur();
        self.skip_group();
        let close_start = match self.prev {
            Some(tok) if tok.kind == TokenKind::RBrace => tok.span.start,
            _ => self.prev_end(),
        };
        let inner = self
            .src
            .get(open.span.end..close_start)
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let name_text = self.src.get(name.span.range()).unwrap_or("Name");
        let hint = if inner.chars().count() <= 60 && !inner.contains("//") {
            format!("use {name_text}({inner})")
        } else {
            format!("use {name_text}(field: value, ...)")
        };
        let span = self.span_from(name.span.start);
        self.push_error(
            ParseErrorKind::StructLiteral,
            span,
            name.line,
            name.col,
            Some(Cow::Owned(hint)),
        );
        self.touch();
        error_expr(span)
    }

    /// `( expr )`. `()` and tuples `(a, b)` are errors.
    fn parse_paren(&mut self) -> Expr<'a> {
        if !self.enter() {
            return self.group_too_deep();
        }
        let open = self.bump();
        self.open.push(open.kind);
        let saved = std::mem::replace(&mut self.no_struct, false);
        let expr = if self.at(TokenKind::RParen) {
            self.empty_parens(open)
        } else {
            let inner = self.parse_expr();
            self.finish_paren(open, inner)
        };
        self.no_struct = saved;
        self.open.pop();
        self.leave();
        expr
    }

    #[inline(never)]
    fn empty_parens(&mut self, open: Token<'a>) -> Expr<'a> {
        let close = self.bump();
        self.error_at(
            close,
            ParseErrorKind::Unexpected {
                expected: "an expression",
                found: Found::Token(")"),
            },
            Some(Cow::Borrowed("there is no empty value `()` in v1")),
        );
        error_expr(Span::new(open.span.start, close.span.end))
    }

    /// After `( inner`: the closing `)`, or a tuple error.
    #[inline(never)]
    fn finish_paren(&mut self, open: Token<'a>, inner: Expr<'a>) -> Expr<'a> {
        if self.at(TokenKind::Comma) {
            self.skip_to(|p, t| p.is_list_stop(ListCtx::Expr, t));
            let end = match self.eat(TokenKind::RParen) {
                Some(close) => close.span.end,
                None => self.prev_end(),
            };
            let span = Span::new(open.span.start, end);
            self.error_span(
                span,
                ParseErrorKind::Tuple,
                Some(Cow::Borrowed(
                    "use an array such as `[a, b]`, or separate `let` bindings",
                )),
            );
            return error_expr(span);
        }
        let end = self.expect_close(open, TokenKind::RParen, ListCtx::Expr);
        Expr {
            span: Span::new(open.span.start, end.max(inner.span.end)),
            kind: ExprKind::Paren(Box::new(inner)),
        }
    }

    /// `[ a, b, c ]`, possibly empty, trailing comma allowed; or a map,
    /// `[ k: v, … ]` or `[:]` (Stage G3c, decision 200), which a look at the
    /// tokens decides first, so a list parses on its own path, as before.
    fn parse_array(&mut self) -> Expr<'a> {
        if !self.enter() {
            return self.group_too_deep();
        }
        let open = self.bump();
        if self.literal_is_map() {
            let e = self.parse_map(open);
            self.leave();
            return e;
        }
        let (items, end) = self.parse_list(
            open,
            TokenKind::RBracket,
            ListCtx::Expr,
            "`,` or `]`",
            Self::parse_list_expr,
        );
        self.leave();
        array_expr(open.span.start, items, end)
    }

    /// True if the `[…]` just opened is a map: a `:` at its own depth
    /// before its first `,` or its `]`. Tokens only, no recursion.
    fn literal_is_map(&self) -> bool {
        let mut depth = 0usize;
        for tok in self.toks.get(self.pos..self.end).unwrap_or_default() {
            match tok.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Colon if depth == 0 => return true,
                TokenKind::Comma if depth == 0 => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// The rest of a map literal after its `[`: `[:]`, or `k: v` entries.
    #[inline(never)]
    fn parse_map(&mut self, open: Token<'a>) -> Expr<'a> {
        if self.at(TokenKind::Colon) && self.nth(1).kind == TokenKind::RBracket {
            self.bump();
            let end = self.bump().span.end;
            return map_expr(open.span.start, Vec::new(), end);
        }
        // `parse_list`'s loop and recovery, written out: this frame is on
        // the recursion path of every nested map, so it calls `parse_expr`
        // from one place and holds no expression across it (keys and
        // values wait in two vectors).
        let saved = std::mem::replace(&mut self.no_struct, false);
        self.open.push(open.kind);
        let mut keys: Vec<Expr<'a>> = Vec::new();
        let mut values: Vec<Expr<'a>> = Vec::new();
        let end = loop {
            if keys.len() == values.len() {
                if self.at(TokenKind::RBracket) {
                    break self.bump().span.end;
                }
                if self.list_cannot_continue(ListCtx::Expr) {
                    break self.missing_close(open, TokenKind::RBracket);
                }
            }
            let e = self.parse_expr();
            if keys.len() == values.len() {
                keys.push(e);
                if self.map_colon(&mut values) {
                    continue;
                }
            } else {
                values.push(e);
            }
            if self.eat(TokenKind::Comma).is_none()
                && !self.at(TokenKind::RBracket)
                && !self.list_cannot_continue(ListCtx::Expr)
            {
                self.list_junk(ListCtx::Expr, "`,` or `]`");
            }
        };
        self.open.pop();
        self.no_struct = saved;
        map_expr(open.span.start, keys.into_iter().zip(values).collect(), end)
    }

    /// After a map entry's key: eats the `:` and returns true, so the value
    /// comes next; or reports the missing `:` and gives the entry an error
    /// value.
    #[inline(never)]
    fn map_colon(&mut self, values: &mut Vec<Expr<'a>>) -> bool {
        if self.eat(TokenKind::Colon).is_some() {
            return true;
        }
        self.expected_hint(
            "`:` and a value",
            Some("every entry of a map literal is `key: value`, as in `[\"a\": 1]`"),
        );
        // Right after the key, inside the map's span even when the next
        // token is past its end.
        let at = self.prev_end();
        values.push(error_expr(Span::new(at, at)));
        false
    }

    /// A block used as an expression, with the cursor on `{`.
    pub(super) fn parse_block_expr(&mut self) -> Expr<'a> {
        let block = self.parse_block(true);
        block_expr(block)
    }

    /// `"if" expr block [ "else" ( if_expr | block ) ]`, with the cursor on `if`.
    /// The `if` and its blocks count as one nesting level; an `else if` is
    /// another.
    pub(super) fn parse_if(&mut self) -> Expr<'a> {
        if !self.enter() {
            return self.rest_too_deep(self.cur().span.start);
        }
        let start = self.bump().span.start;
        let cond = self.parse_header_expr();
        let expr = if self.at(TokenKind::LBrace) {
            let then_block = self.parse_block(false);
            self.parse_else(start, cond, then_block)
        } else {
            self.if_without_block(start)
        };
        self.leave();
        expr
    }

    /// `"match" expr "{" ( pattern "=>" expr [","] )* "}"`, with the cursor on
    /// `match` (Stage G2). The `match` and its arms count as one nesting
    /// level, as an `if` does; an arm's value is a `,`-ended expression, or a
    /// block, after which the `,` may be left out.
    ///
    /// On the recursion path (through each arm's value), so this one frame
    /// holds only what lives across that call; a pattern is parsed, and an
    /// arm finished, in helpers that return before it (record section 4 of
    /// Stage G2a: a nested `match` costs no more stack than a nested `if`).
    pub(super) fn parse_match(&mut self) -> Expr<'a> {
        if !self.enter() {
            return self.rest_too_deep(self.cur().span.start);
        }
        let start = self.bump().span.start;
        let scrutinee = self.parse_header_expr();
        if !self.at(TokenKind::LBrace) {
            let e = self.match_without_arms(start);
            self.leave();
            return e;
        }
        let (open, saved) = self.open_arms();
        let mut arms: Vec<Arm<'a>> = Vec::new();
        // True once an arm was written, even one skipped after an error.
        let mut tried = false;
        let end = loop {
            let before = self.pos;
            match self.arm_head(open, !tried) {
                ArmHead::Done(end) => break end,
                ArmHead::Skip => tried = true,
                ArmHead::Arm(head) => {
                    tried = true;
                    if self.at(TokenKind::Return) {
                        self.statement_arm(None);
                    } else {
                        let body = self.parse_expr();
                        if self.at(TokenKind::Eq) {
                            self.statement_arm(Some(body.span.start));
                        } else {
                            self.finish_arm(&mut arms, head, body);
                        }
                    }
                }
            }
            if self.pos == before {
                self.bump();
            }
        };
        self.close_arms(saved);
        self.leave();
        match_expr(start, end, scrutinee, arms)
    }

    /// The `{` before the arms: the open bracket and the saved struct-literal
    /// flag (a struct literal is allowed again inside).
    #[inline(never)]
    fn open_arms(&mut self) -> (Token<'a>, bool) {
        let open = self.bump();
        self.open.push(open.kind);
        let saved = std::mem::replace(&mut self.no_struct, false);
        (open, saved)
    }

    #[inline(never)]
    fn close_arms(&mut self, saved: bool) {
        self.open.pop();
        self.no_struct = saved;
    }

    /// The next arm's `pattern =>`, the `}` that ends the arms, or an arm
    /// skipped after an error. A `match` has at least one arm (`first` is
    /// true while it has none).
    #[inline(never)]
    fn arm_head(&mut self, open: Token<'a>, first: bool) -> ArmHead<'a> {
        if self.at(TokenKind::RBrace) {
            if first {
                self.expected_hint(
                    "a `match` arm",
                    Some("a `match` has at least one arm, as in `_ => value`"),
                );
            }
            return ArmHead::Done(self.bump().span.end);
        }
        if self.at_eof() || matches!(self.kind(), TokenKind::RParen | TokenKind::RBracket) {
            return ArmHead::Done(self.missing_close(open, TokenKind::RBrace));
        }
        let start = self.cur().span.start;
        let Some(pattern) = self.parse_pattern() else {
            self.arm_junk();
            return ArmHead::Skip;
        };
        if self.eat(TokenKind::FatArrow).is_none() {
            let hint = if self.at(TokenKind::PipePipe) {
                "separate a pattern's alternatives with `|`"
            } else {
                "a `match` arm is `pattern => value`"
            };
            self.expected_hint("`=>`", Some(hint));
            self.arm_junk();
            return ArmHead::Skip;
        }
        ArmHead::Arm(Box::new((pattern, start)))
    }

    /// An arm whose value is parsed: kept, then the `,` after it, which a
    /// block value may leave out. The head stays boxed until here, so the
    /// pattern never sits in [`Self::parse_match`]'s frame, which is on the
    /// recursion path.
    #[inline(never)]
    #[allow(clippy::boxed_local)]
    fn finish_arm(
        &mut self,
        arms: &mut Vec<Arm<'a>>,
        head: Box<(Pattern<'a>, usize)>,
        body: Expr<'a>,
    ) {
        let (pattern, start) = *head;
        let block = matches!(body.kind, ExprKind::Block(_));
        arms.push(Arm {
            pattern,
            body,
            span: self.span_from(start),
        });
        if self.eat(TokenKind::Comma).is_none() && !block && !self.at(TokenKind::RBrace) {
            self.arm_junk();
        }
    }

    /// A statement where an arm's value goes: a `return`, or an assignment
    /// (starting at `start`, with the cursor on its `=`). An arm's value is
    /// an expression, so it is reported with the hint to put the statement in
    /// a block, quoting it (decision 151); the arm is skipped to the next
    /// `,`.
    #[inline(never)]
    fn statement_arm(&mut self, start: Option<usize>) {
        let tok = self.cur();
        let from = start.unwrap_or(tok.span.start);
        self.skip_to(|_, t| t.kind == TokenKind::Comma);
        let text = self.src.get(from..self.prev_end()).unwrap_or("").trim();
        let text = if text.is_empty() || text.contains('\n') || text.len() > 60 {
            "…"
        } else {
            text
        };
        let (expected, what) = if tok.kind == TokenKind::Return {
            ("an expression", "`return`")
        } else {
            ("`,` or `}`", "an assignment")
        };
        let kind = ParseErrorKind::Unexpected {
            expected,
            found: Found::of(tok.kind),
        };
        let hint = format!("{what} is a statement: put it in a block, as in `=> {{ {text}; }}`");
        self.error_at(tok, kind, Some(Cow::Owned(hint)));
        self.eat(TokenKind::Comma);
    }

    /// Something unexpected after an arm: reported once, then skipped to the
    /// next `,` (taken) or the `}`.
    #[inline(never)]
    fn arm_junk(&mut self) {
        if !matches!(self.kind(), TokenKind::Error) {
            self.expected_hint(
                "`,` or `}`",
                Some("separate the arms of a `match` with `,`"),
            );
        }
        self.skip_to(|_, t| t.kind == TokenKind::Comma);
        self.eat(TokenKind::Comma);
    }

    /// A pattern: one alternative, or several separated by `|` (Stage G2b,
    /// decision 143). Off the recursion path: nothing in a pattern nests.
    #[inline(never)]
    fn parse_pattern(&mut self) -> Option<Pattern<'a>> {
        let start = self.cur().span.start;
        let first = self.parse_alternative()?;
        if !self.at(TokenKind::Pipe) {
            return Some(first);
        }
        let mut alts = vec![first];
        while self.eat(TokenKind::Pipe).is_some() {
            alts.push(self.parse_alternative()?);
        }
        Some(Pattern {
            kind: PatternKind::Or(alts),
            span: self.span_from(start),
        })
    }

    /// One alternative: `_`; a variant `Enum.Variant`, its fields bound by
    /// name in parentheses (decisions 142 and 148); a literal; a constant's
    /// name (decision 154); or a half-open range of them (decision 146).
    fn parse_alternative(&mut self) -> Option<Pattern<'a>> {
        let tok = self.cur();
        match tok.kind {
            TokenKind::Ident("_") => {
                self.bump();
                Some(Pattern {
                    kind: PatternKind::Wild,
                    span: tok.span,
                })
            }
            TokenKind::Ident(_) if self.nth(1).kind == TokenKind::Dot => {
                let first = self.expect_ident("an enum or module name")?;
                self.bump(); // .
                let second = self.expect_ident("an enum or variant name")?;
                let (module, enum_name, variant) = if self.eat(TokenKind::Dot).is_some() {
                    (Some(first), second, self.expect_ident("a variant name")?)
                } else {
                    (None, first, second)
                };
                let (fields, rest) = if self.at(TokenKind::LParen) {
                    self.parse_field_patterns()
                } else {
                    (Vec::new(), false)
                };
                Some(Pattern {
                    kind: PatternKind::Variant {
                        module,
                        enum_name,
                        variant,
                        fields,
                        rest,
                    },
                    span: self.span_from(tok.span.start),
                })
            }
            TokenKind::DotDot => {
                self.bump();
                if !self.at_pattern_bound() {
                    self.expected_hint(
                        "a range's end",
                        Some("a range pattern names at least one bound; `_` matches everything"),
                    );
                    return None;
                }
                let end = self.parse_bound()?;
                Some(Pattern {
                    kind: PatternKind::Range {
                        start: None,
                        end: Some(Box::new(end)),
                    },
                    span: self.span_from(tok.span.start),
                })
            }
            _ if self.at_pattern_bound() => {
                let first = self.parse_bound()?;
                if self.eat(TokenKind::DotDot).is_none() {
                    return Some(first);
                }
                let end = if self.at_pattern_bound() {
                    Some(Box::new(self.parse_bound()?))
                } else {
                    None
                };
                Some(Pattern {
                    kind: PatternKind::Range {
                        start: Some(Box::new(first)),
                        end,
                    },
                    span: self.span_from(tok.span.start),
                })
            }
            TokenKind::Error => {
                self.bump();
                None
            }
            _ => {
                self.expected_hint(
                    "a pattern",
                    Some(
                        "a pattern is `_`, a variant as in `Shape.Circle(r)`, a literal, a constant, or a range as in `0x30..0x3A`",
                    ),
                );
                None
            }
        }
    }

    /// True if the cursor is on something a pattern's literal or name, or a
    /// range's bound, starts with.
    fn at_pattern_bound(&self) -> bool {
        match self.kind() {
            TokenKind::Ident(name) => name != "_",
            TokenKind::Int { .. }
            | TokenKind::Float { .. }
            | TokenKind::Str(_)
            | TokenKind::True
            | TokenKind::False => true,
            TokenKind::Minus => matches!(
                self.nth(1).kind,
                TokenKind::Int { .. } | TokenKind::Float { .. }
            ),
            _ => false,
        }
    }

    /// A literal, with a `-` before a number folded in, or a constant's name.
    fn parse_bound(&mut self) -> Option<Pattern<'a>> {
        let start = self.cur().span.start;
        let negative = self.eat(TokenKind::Minus).is_some();
        let tok = self.bump();
        let kind = match tok.kind {
            TokenKind::Int { digits, suffix } => PatternKind::Lit {
                lit: Lit::Int { digits, suffix },
                negative,
            },
            TokenKind::Float { digits, suffix } => PatternKind::Lit {
                lit: Lit::Float { digits, suffix },
                negative,
            },
            TokenKind::Str(raw) => PatternKind::Lit {
                lit: Lit::Str(raw),
                negative: false,
            },
            TokenKind::True | TokenKind::False => PatternKind::Lit {
                lit: Lit::Bool(tok.kind == TokenKind::True),
                negative: false,
            },
            TokenKind::Ident(name) => PatternKind::Name(Ident {
                name,
                span: tok.span,
            }),
            _ => return None,
        };
        Some(Pattern {
            kind,
            span: self.span_from(start),
        })
    }

    /// `( field ("," field)* [","] )` of a variant pattern, where a field is
    /// `name`, `name: binding` or `name: _`, and a last `..` stands for the
    /// rest.
    fn parse_field_patterns(&mut self) -> (Vec<FieldPattern<'a>>, bool) {
        let open = self.bump();
        let mut rest = false;
        let (items, _) = self.parse_list(
            open,
            TokenKind::RParen,
            ListCtx::Params,
            "`,` or `)`",
            |p: &mut Self| {
                let tok = p.cur();
                if tok.kind == TokenKind::DotDot {
                    p.bump();
                    return Some(None);
                }
                p.parse_field_pattern().map(Some)
            },
        );
        let mut fields = Vec::new();
        let mut after_rest = false;
        for item in items {
            match item {
                None => {
                    if rest {
                        after_rest = true;
                    }
                    rest = true;
                }
                Some(f) => {
                    if rest {
                        after_rest = true;
                    }
                    fields.push(f);
                }
            }
        }
        if after_rest {
            self.rest_not_last();
        }
        (fields, rest)
    }

    #[inline(never)]
    fn rest_not_last(&mut self) {
        self.expected_hint(
            "`..` last",
            Some("`..` stands for the fields not named, once, at the end"),
        );
    }

    /// `name`, `name: binding` or `name: _`.
    fn parse_field_pattern(&mut self) -> Option<FieldPattern<'a>> {
        let tok = self.cur();
        let TokenKind::Ident(_) = tok.kind else {
            if tok.kind == TokenKind::Error {
                self.bump();
            } else {
                self.expected_hint(
                    "a field",
                    Some("a variant pattern names its fields: `Shape.Rect(w, h: height, ..)`"),
                );
            }
            return None;
        };
        let field = self.expect_ident("a field name")?;
        let bind = if self.eat(TokenKind::Colon).is_some() {
            self.expect_ident("a name to bind, or `_`")?
        } else {
            field
        };
        Some(FieldPattern {
            field,
            bind,
            span: self.span_from(tok.span.start),
        })
    }

    #[inline(never)]
    fn match_without_arms(&mut self, start: usize) -> Expr<'a> {
        self.expected_hint(
            "`{`",
            Some("a `match` value is followed by its arms in braces: `match v { A => 1, _ => 0 }`"),
        );
        error_expr(self.span_from(start))
    }

    /// The optional `else` branch, and the finished `if`.
    fn parse_else(&mut self, start: usize, cond: Expr<'a>, then_block: Block<'a>) -> Expr<'a> {
        if self.eat(TokenKind::Else).is_none() {
            return if_expr(start, self.prev_end(), cond, then_block, None);
        }
        let else_branch = match self.kind() {
            TokenKind::If => self.parse_if(),
            TokenKind::LBrace => block_expr(self.parse_block(false)),
            _ => {
                self.expected("`{` or `if` after `else`");
                return error_expr(self.span_from(start));
            }
        };
        if_expr(start, self.prev_end(), cond, then_block, Some(else_branch))
    }

    #[inline(never)]
    fn if_without_block(&mut self, start: usize) -> Expr<'a> {
        self.expected_hint(
            "`{`",
            Some("an `if` condition is followed by a block: `if c { ... }`"),
        );
        error_expr(self.span_from(start))
    }

    /// `grad(expr, wrt: x)`: exactly one positional argument and one `wrt:`
    /// argument, nothing else.
    fn parse_grad(&mut self) -> Expr<'a> {
        let kw = self.bump();
        if !self.at(TokenKind::LParen) {
            return self.grad_without_parens(kw);
        }
        let (args, end) = self.parse_call_args();
        self.finish_grad(kw, args, end)
    }

    #[inline(never)]
    fn grad_without_parens(&mut self, kw: Token<'a>) -> Expr<'a> {
        let next = self.cur();
        // `grad L`: the operand meant for it is taken along. It counts as a
        // nesting level, or `grad grad grad … L` would recurse without bound.
        // The limit is checked before the error is reported, so that past it the
        // nesting error is what this position gets.
        let takes_operand = self.can_start_operand(next) && !next.preceded_by_newline;
        if takes_operand && !self.enter() {
            return self.rest_too_deep(kw.span.start);
        }
        self.expected_hint("`(` after `grad`", Some(GRAD_HINT));
        if takes_operand {
            let _ = self.parse_prefix();
            self.leave();
        }
        error_expr(self.span_from(kw.span.start))
    }

    #[inline(never)]
    fn finish_grad(&mut self, kw: Token<'a>, args: Vec<Arg<'a>>, end: usize) -> Expr<'a> {
        let span = Span::new(kw.span.start, end.max(kw.span.end));
        let positional = args.iter().filter(|a| a.name.is_none()).count();
        let wrt = args
            .iter()
            .filter(|a| a.name.is_some_and(|n| n.name == "wrt"))
            .count();
        let other_named = args.len() - positional - wrt;
        let problem = if positional != 1 {
            Some(ParseErrorKind::GradPositional)
        } else if other_named > 0 || wrt > 1 {
            Some(ParseErrorKind::GradExtraNamed)
        } else if wrt == 0 {
            Some(ParseErrorKind::GradMissingWrt)
        } else {
            None
        };
        if let Some(kind) = problem {
            self.push_error(kind, span, kw.line, kw.col, Some(Cow::Borrowed(GRAD_HINT)));
            return error_expr(span);
        }
        let mut of = None;
        let mut with_respect_to = None;
        for arg in args {
            if arg.name.is_none() {
                of = Some(arg.value);
            } else {
                with_respect_to = Some(arg.value);
            }
        }
        match (of, with_respect_to) {
            (Some(expr), Some(wrt)) => Expr {
                kind: ExprKind::Grad {
                    expr: Box::new(expr),
                    wrt: Box::new(wrt),
                },
                span,
            },
            _ => error_expr(span),
        }
    }

    // ----- Nesting-limit exits -----

    /// Too deep at a bracketed group: reported, the whole group skipped.
    #[inline(never)]
    fn group_too_deep(&mut self) -> Expr<'a> {
        let tok = self.cur();
        self.too_deep(tok);
        self.skip_group();
        error_expr(self.span_from(tok.span.start))
    }

    /// Like [`Parser::group_too_deep`], for an argument or index list.
    #[inline(never)]
    fn group_too_deep_list<T>(&mut self) -> (Vec<T>, usize) {
        let tok = self.cur();
        self.too_deep(tok);
        self.skip_group();
        (Vec::new(), self.prev_end())
    }

    /// Too deep at a prefix operator, `**` or `if`: reported, the rest of the
    /// expression skipped.
    #[inline(never)]
    fn rest_too_deep(&mut self, start: usize) -> Expr<'a> {
        let tok = self.cur();
        self.too_deep(tok);
        self.skip_expr_rest();
        error_expr(self.span_from(start))
    }
}

// ----- Node builders -----
//
// Kept out of line so the recursive functions above do not carry their
// temporaries in every frame.

#[inline(never)]
fn binary<'a>(op: BinaryOp, lhs: Expr<'a>, rhs: Expr<'a>, span: Span) -> Expr<'a> {
    Expr {
        kind: ExprKind::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        },
        span,
    }
}

#[inline(never)]
fn unary<'a>(op: UnaryOp, start: usize, operand: Expr<'a>) -> Expr<'a> {
    let span = Span::new(start, operand.span.end.max(start + 1));
    Expr {
        kind: ExprKind::Unary {
            op,
            operand: Box::new(operand),
        },
        span,
    }
}

#[inline(never)]
fn call_expr<'a>(callee: Expr<'a>, args: Vec<Arg<'a>>, end: usize) -> Expr<'a> {
    let span = Span::new(callee.span.start, end.max(callee.span.end));
    Expr {
        kind: ExprKind::Call {
            callee: Box::new(callee),
            args,
        },
        span,
    }
}

#[inline(never)]
fn index_expr<'a>(base: Expr<'a>, indices: Vec<Expr<'a>>, end: usize) -> Expr<'a> {
    let span = Span::new(base.span.start, end.max(base.span.end));
    if indices.is_empty() {
        return error_expr(span); // reported by parse_index_args
    }
    Expr {
        kind: ExprKind::Index {
            base: Box::new(base),
            indices,
        },
        span,
    }
}

#[inline(never)]
fn map_expr<'a>(start: usize, entries: Vec<(Expr<'a>, Expr<'a>)>, end: usize) -> Expr<'a> {
    Expr {
        kind: ExprKind::Map(entries),
        span: Span::new(start, end.max(start + 1)),
    }
}

#[inline(never)]
fn array_expr<'a>(start: usize, items: Vec<Expr<'a>>, end: usize) -> Expr<'a> {
    Expr {
        kind: ExprKind::Array(items),
        span: Span::new(start, end.max(start + 1)),
    }
}

#[inline(never)]
fn block_expr(block: Block<'_>) -> Expr<'_> {
    Expr {
        span: block.span,
        kind: ExprKind::Block(Box::new(block)),
    }
}

#[inline(never)]
fn match_expr<'a>(start: usize, end: usize, scrutinee: Expr<'a>, arms: Vec<Arm<'a>>) -> Expr<'a> {
    Expr {
        kind: ExprKind::Match(Box::new(MatchExpr { scrutinee, arms })),
        span: Span::new(start, end),
    }
}

#[inline(never)]
fn if_expr<'a>(
    start: usize,
    end: usize,
    cond: Expr<'a>,
    then_block: Block<'a>,
    else_branch: Option<Expr<'a>>,
) -> Expr<'a> {
    Expr {
        kind: ExprKind::If(Box::new(IfExpr {
            cond,
            then_block,
            else_branch,
        })),
        span: Span::new(start, end.max(start)),
    }
}

/// What [`Parser::arm_head`] found.
enum ArmHead<'a> {
    /// The `}` (or where it is missing): the arms' end.
    Done(usize),
    /// An arm's pattern and where the arm starts; its value comes next.
    Arm(Box<(Pattern<'a>, usize)>),
    /// An arm skipped after an error.
    Skip,
}

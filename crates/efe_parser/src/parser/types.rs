//! Types.
//!
//! ```text
//! type      = "tensor" "[" elem [ ";" shape ] "]"
//!           | IDENT "[" arg ("," arg)* [","] "]"   // Batch[B, T], Option[i64]
//! arg       = type | dim                            // a bare name is a dim (G3a)
//!           | IDENT                                 // f32, bool, struct or layer names
//! elem      = DTYPE                                 // a dtype or `bool`
//!           | UPPER_IDENT                           // a dtype variable, such as E
//!           | "_"                                   // any element type
//! shape     = item ("," item)* [","]                // at most one rest
//! item      = ".." [IDENT] | dim                    // ..S names the dims, .. does not
//! dim       = term (("+" | "-") term)*
//! term      = atom ("*" atom)*
//! atom      = IDENT | INT | "_" | "(" dim ")"       // `_` only on its own
//! DTYPE     = any name `Dtype::from_suffix` accepts, or `bool`
//! ```
//!
//! - `tensor[f16]` has a known element type and an unknown rank.
//! - In the element slot, a name whose first letter is uppercase is a dtype
//!   variable. A name that differs from a real dtype only in case (`F32`) is an
//!   error rather than a variable, and an unknown lowercase name is an unknown
//!   dtype, as before.
//! - A tensor type, or a struct's dimension list, with any error inside it
//!   becomes one `Error` type, so later stages never see a half-checked shape.
//!
//! # Depth
//!
//! Parentheses in a dimension count toward [`MAX_NESTING`](crate::MAX_NESTING)
//! like any bracket, and each operator of a chain such as `B + B + B` counts
//! one level toward [`MAX_EXPR_DEPTH`](crate::MAX_EXPR_DEPTH), as in
//! expressions. Chains are built in a loop; only parentheses recurse.

use std::borrow::Cow;

use efe_lexer::{Dtype, Span, TokenKind};

use super::{ListCtx, Parser};
use crate::ast::{
    Dim, DimKind, DimOp, Elem, ElemType, Ident, QualifiedType, Type, TypeArg, TypeKind,
};
use crate::error::ParseErrorKind;

/// The hint for an unknown element type: every valid spelling.
pub(crate) const DTYPE_LIST: &str =
    "valid element types: bool f16 bf16 f32 f64 f8e4m3 f8e5m2 i4 i8 i16 i32 i64 u8 u16 u32 u64";

const TENSOR_HINT: &str = "write the element type and the shape, as in `tensor[f32; B, D]`; `tensor[f32]` leaves the shape open";

const DIM_HINT: &str = "a dimension is a name such as `B`, an integer such as `512`, `_`, or `+ - *` over names and integers";

const DIM_OPERATOR_HINT: &str =
    "dimension arithmetic has `+`, `-` and `*`; for anything else, name the size, for example `H`";

const REST_HINT: &str = "`..S` or `..` stands for any number of dimensions, and one is enough";

impl<'a> Parser<'a, '_> {
    /// A type.
    pub(super) fn parse_type(&mut self) -> Type<'a> {
        let tok = self.cur();
        match tok.kind {
            TokenKind::Tensor => self.parse_tensor_type(),
            TokenKind::Ident(name) => {
                self.bump();
                let first = Ident {
                    name,
                    span: tok.span,
                };
                if self.eat(TokenKind::Dot).is_some() {
                    let Some(member) = self.expect_ident("a type name after `.`") else {
                        return Type {
                            kind: TypeKind::Error,
                            span: self.span_from(tok.span.start),
                        };
                    };
                    let ty = self.parse_named_type(member);
                    let span = Span::new(tok.span.start, ty.span.end);
                    if matches!(ty.kind, TypeKind::Error) {
                        return Type {
                            kind: TypeKind::Error,
                            span,
                        };
                    }
                    return Type {
                        kind: TypeKind::Qualified(Box::new(QualifiedType { module: first, ty })),
                        span,
                    };
                }
                self.parse_named_type(first)
            }
            TokenKind::Error => {
                self.bump();
                Type {
                    kind: TypeKind::Error,
                    span: tok.span,
                }
            }
            _ => {
                self.expected_hint(
                    "a type",
                    Some("a type is a name such as `f32`, or a tensor such as `tensor[f32; B, D]`"),
                );
                let stop = super::is_closer(tok.kind)
                    || matches!(
                        tok.kind,
                        TokenKind::Eq
                            | TokenKind::Semi
                            | TokenKind::Comma
                            | TokenKind::LBrace
                            | TokenKind::Arrow
                            | TokenKind::Eof
                    );
                let span = if stop {
                    let at = self.prev_end();
                    Span::new(at, at)
                } else {
                    self.bump().span
                };
                Type {
                    kind: TypeKind::Error,
                    span,
                }
            }
        }
    }

    fn parse_named_type(&mut self, name: Ident<'a>) -> Type<'a> {
        if self.at(TokenKind::LBracket) {
            self.parse_type_args(name)
        } else {
            Type {
                kind: TypeKind::Named(name.name),
                span: name.span,
            }
        }
    }

    /// `Name[dim, …]`, with the cursor on `[` after the name.
    fn parse_type_args(&mut self, name: Ident<'a>) -> Type<'a> {
        let open = self.bump();
        let mut bad = false;
        if self.at(TokenKind::RBracket) {
            self.expected_hint("a dimension", Some(DIM_HINT));
            bad = true;
        }
        let (args, end) = self.parse_list(
            open,
            TokenKind::RBracket,
            ListCtx::Dims,
            "`,` or `]`",
            |p| p.parse_type_arg(&mut bad),
        );
        let span = Span::new(name.span.start, end.max(name.span.end));
        if bad {
            return Type {
                kind: TypeKind::Error,
                span,
            };
        }
        Type {
            kind: TypeKind::Applied { name, args },
            span,
        }
    }

    /// One argument of `Name[…]` (Stage G3a): a type that can't be read as a
    /// size (`tensor[…]`, `Option[i64]`), or a dimension; a bare name is a
    /// dimension, which the declaration may take as a type. A nested type
    /// counts as one nesting level.
    fn parse_type_arg(&mut self, bad: &mut bool) -> Option<TypeArg<'a>> {
        let nested = self.at(TokenKind::Tensor)
            || (matches!(self.kind(), TokenKind::Ident(_))
                && matches!(self.nth(1).kind, TokenKind::LBracket | TokenKind::Dot));
        if !nested {
            return self.parse_dim_arg(bad).map(TypeArg::Dim);
        }
        if !self.enter() {
            let tok = self.cur();
            self.too_deep(tok);
            self.skip_to(|_, t| t.kind == TokenKind::Comma);
            *bad = true;
            return None;
        }
        let ty = self.parse_type();
        self.leave();
        if matches!(ty.kind, TypeKind::Error) {
            *bad = true;
        }
        Some(TypeArg::Type(ty))
    }

    /// One dimension argument of `Name[…]`: a dimension, never `..`.
    fn parse_dim_arg(&mut self, bad: &mut bool) -> Option<Dim<'a>> {
        if self.at(TokenKind::DotDot) {
            let tok = self.bump();
            if matches!(self.kind(), TokenKind::Ident(_)) {
                self.bump();
            }
            let span = self.span_from(tok.span.start);
            self.error_span(
                span,
                ParseErrorKind::RestOutsideShape,
                Some(Cow::Borrowed(
                    "a struct's dimensions are single sizes, such as `B` or `_`",
                )),
            );
            *bad = true;
            return None;
        }
        self.parse_dim(bad)
    }

    /// `"tensor" "[" elem [ ";" shape ] "]"`, with the cursor on `tensor`.
    fn parse_tensor_type(&mut self) -> Type<'a> {
        let kw = self.bump();
        if !self.at(TokenKind::LBracket) {
            self.expected_hint("`[` after `tensor`", Some(TENSOR_HINT));
            return Type {
                kind: TypeKind::Error,
                span: kw.span,
            };
        }
        let open = self.bump();
        let mut bad = false;

        // The element type.
        let elem_tok = self.cur();
        let elem = match elem_tok.kind {
            TokenKind::Ident(name) => {
                self.bump();
                self.elem_from_name(elem_tok, name)
            }
            TokenKind::Error => {
                self.bump();
                None
            }
            _ => {
                self.expected_hint("an element type such as `f32`", Some(DTYPE_LIST));
                None
            }
        };
        bad |= elem.is_none();

        // The shape, if any, and the closing `]`.
        let mut dims = None;
        let end = if self.eat(TokenKind::Semi).is_some() {
            if self.at(TokenKind::RBracket) {
                self.expected_hint("a dimension", Some(DIM_HINT));
                bad = true;
            }
            let mut rest: Option<Span> = None;
            let (list, end) = self.parse_list(
                open,
                TokenKind::RBracket,
                ListCtx::Dims,
                "`,` or `]`",
                |p| p.parse_shape_item(&mut bad, &mut rest),
            );
            dims = Some(list);
            end
        } else if self.at(TokenKind::RBracket) {
            self.bump().span.end
        } else if bad {
            // Already reported: skip quietly to the `]`.
            self.skip_to(|p, t| p.is_list_stop(ListCtx::Dims, t));
            match self.eat(TokenKind::RBracket) {
                Some(close) => close.span.end,
                None => self.prev_end(),
            }
        } else {
            let hint = (self.at(TokenKind::Comma)).then_some(
                "separate the element type from the shape with `;`, as in `tensor[f16; B, D]`",
            );
            self.expected_hint("`;` or `]`", hint);
            bad = true;
            self.skip_to(|p, t| p.is_list_stop(ListCtx::Dims, t));
            match self.eat(TokenKind::RBracket) {
                Some(close) => close.span.end,
                None => self.prev_end(),
            }
        };

        let span = Span::new(kw.span.start, end.max(kw.span.end));
        match elem {
            Some(elem) if !bad => Type {
                kind: TypeKind::Tensor {
                    elem,
                    elem_span: elem_tok.span,
                    dims,
                },
                span,
            },
            _ => Type {
                kind: TypeKind::Error,
                span,
            },
        }
    }

    /// The element type spelled `name` (the token `tok`, just consumed): a
    /// dtype, `_`, or a dtype variable. Reports and returns `None` otherwise.
    fn elem_from_name(&mut self, tok: efe_lexer::Token<'a>, name: &'a str) -> Option<Elem<'a>> {
        if let Some(elem) = ElemType::from_name(name) {
            return Some(Elem::Known(elem));
        }
        if name == "_" {
            return Some(Elem::Any);
        }
        if name == "str" {
            // Text is a type of its own, not an element type (decision 105).
            self.error_at(
                tok,
                ParseErrorKind::UnknownDtype,
                Some(Cow::Borrowed(
                    "`str` isn't an element type: text is a `str`, and its bytes a `tensor[u8; _]`",
                )),
            );
            return None;
        }
        if !name.chars().next().is_some_and(char::is_uppercase) {
            self.error_at(
                tok,
                ParseErrorKind::UnknownDtype,
                Some(Cow::Borrowed(DTYPE_LIST)),
            );
            return None;
        }
        // `F32` is almost certainly `f32`, not a variable that happens to look
        // like one.
        if let Some(real) = dtype_named_like(name) {
            self.error_at(
                tok,
                ParseErrorKind::UnknownDtype,
                Some(Cow::Owned(format!(
                    "did you mean `{real}`? Element types are lowercase; a capitalized name here would be a dtype variable"
                ))),
            );
            return None;
        }
        Some(Elem::Var(name))
    }

    /// One item of a tensor shape: `..S`, `..`, or a dimension. `rest` holds the
    /// shape's first rest, if one was seen.
    fn parse_shape_item(&mut self, bad: &mut bool, rest: &mut Option<Span>) -> Option<Dim<'a>> {
        if !self.at(TokenKind::DotDot) {
            return self.parse_dim(bad);
        }
        let dots = self.bump();
        let name = match self.kind() {
            TokenKind::Ident(name) if name != "_" => {
                let tok = self.bump();
                Some(Ident {
                    name,
                    span: tok.span,
                })
            }
            _ => None,
        };
        let span = self.span_from(dots.span.start);
        if rest.is_some() {
            self.error_span(
                span,
                ParseErrorKind::TwoRests,
                Some(Cow::Borrowed(REST_HINT)),
            );
            *bad = true;
            return None;
        }
        *rest = Some(span);
        Some(Dim {
            kind: DimKind::Rest(name),
            span,
        })
    }

    /// One dimension: a size expression over names and integers with `+`, `-`,
    /// `*` and parentheses. Sets `bad` on any error and returns `None` when
    /// nothing usable was parsed.
    ///
    /// It is parsed without recursion (a shunting-yard over two heap stacks:
    /// operands, and pending operators and open parentheses), as the
    /// expression parser handles its operators. Parentheses still count
    /// toward [`MAX_NESTING`](crate::MAX_NESTING), but cost no stack frames,
    /// and each operator counts one level toward
    /// [`MAX_EXPR_DEPTH`](crate::MAX_EXPR_DEPTH).
    pub(super) fn parse_dim(&mut self, bad: &mut bool) -> Option<Dim<'a>> {
        let mut stacks = DimStacks::default();
        let dim = self.dim_loop(&mut stacks, bad);
        if dim.is_none() {
            self.close_dim_parens(&mut stacks);
        }
        // Leave every parenthesis still open, whatever happened.
        for _ in 0..stacks.opened {
            self.leave();
            self.open.pop();
        }
        dim
    }

    /// `/`, `%` or `**` in a dimension: one clear error, then the rest of the
    /// dimension is skipped.
    #[inline(never)]
    fn unsupported_dim_operator(&mut self) {
        let tok = self.cur();
        self.error_at(
            tok,
            ParseErrorKind::DimOperator,
            Some(Cow::Borrowed(DIM_OPERATOR_HINT)),
        );
        self.skip_dim_rest();
    }

    /// The body of [`Parser::parse_dim`]: operands and operators until the
    /// dimension ends.
    fn dim_loop(&mut self, st: &mut DimStacks<'a>, bad: &mut bool) -> Option<Dim<'a>> {
        loop {
            // An operand: any number of `(`, then a name, an integer or `_`.
            while self.at(TokenKind::LParen) {
                let open = self.cur();
                if !self.enter() {
                    self.too_deep(open);
                    self.skip_dim_rest();
                    *bad = true;
                    return None;
                }
                self.bump();
                self.open.push(open.kind);
                st.opened += 1;
                st.ops.push(Pending::Open(open));
            }
            let atom = self.parse_dim_atom(bad)?;
            st.operands.push(Operand {
                outer: atom.span,
                height: 1,
                dim: atom,
            });

            // Any `)` that closes one of ours, innermost first.
            while self.at(TokenKind::RParen) && st.ops.iter().any(Pending::is_open) {
                while matches!(st.ops.last(), Some(Pending::Op(..))) {
                    self.reduce_dim(st, bad)?;
                }
                let Some(Pending::Open(open)) = st.ops.pop() else {
                    return None;
                };
                let close = self.bump();
                self.leave();
                self.open.pop();
                st.opened -= 1;
                // The parenthesized operand now spans its parentheses, for its
                // parent's span; its own span stays inside them.
                if let Some(top) = st.operands.last_mut() {
                    top.outer = Span::new(open.span.start, close.span.end);
                }
            }

            // An operator, or the end of the dimension. An unsupported operator
            // is reported here, inside any parentheses too, before an open `(`
            // could be taken for an unclosed one.
            let op = match self.kind() {
                TokenKind::Plus => DimOp::Add,
                TokenKind::Minus => DimOp::Sub,
                TokenKind::Star => DimOp::Mul,
                TokenKind::Slash | TokenKind::Percent | TokenKind::StarStar => {
                    self.unsupported_dim_operator();
                    *bad = true;
                    return None;
                }
                _ => break,
            };
            // Left-associative: first reduce every pending operator that binds
            // at least as tightly.
            while let Some(&Pending::Op(top, _)) = st.ops.last() {
                if precedence(top) < precedence(op) {
                    break;
                }
                self.reduce_dim(st, bad)?;
            }
            let tok = self.bump();
            st.ops.push(Pending::Op(op, tok));
        }

        // A `(` still open: reported once, at the innermost.
        if let Some(&Pending::Open(open)) = st.ops.iter().rev().find(|p| p.is_open()) {
            self.missing_close(open, TokenKind::RParen);
            *bad = true;
            return None;
        }
        while !st.ops.is_empty() {
            self.reduce_dim(st, bad)?;
        }
        let operand = st.operands.pop()?;
        Some(operand.dim)
    }

    /// After an error inside parentheses: skips to each open `(`'s `)` and
    /// consumes it, innermost first, so the closers don't cascade into errors
    /// of the enclosing list. Stops at the first `(` whose `)` is missing.
    #[inline(never)]
    fn close_dim_parens(&mut self, st: &mut DimStacks<'a>) {
        while st.opened > 0 {
            self.skip_dim_rest();
            if self.eat(TokenKind::RParen).is_none() {
                return;
            }
            self.leave();
            self.open.pop();
            st.opened -= 1;
        }
    }

    /// Pops the top operator and its two operands, and pushes `lhs op rhs`.
    #[inline(never)]
    fn reduce_dim(&mut self, st: &mut DimStacks<'a>, bad: &mut bool) -> Option<()> {
        let Some(Pending::Op(op, op_tok)) = st.ops.pop() else {
            return None;
        };
        let rhs = st.operands.pop()?;
        let lhs = st.operands.pop()?;
        let height = lhs.height.max(rhs.height).saturating_add(1);
        let outer = Span::new(lhs.outer.start, rhs.outer.end);
        let dim = self.dim_binary(op, op_tok, outer, lhs.dim, rhs.dim, height, bad)?;
        st.operands.push(Operand { dim, height, outer });
        Some(())
    }

    /// Builds `lhs op rhs`, checking the tree's depth and that neither operand
    /// is `_`. `span` runs from the first token of the left operand (a `(` when
    /// it is parenthesized) to the last of the right, so its source text is
    /// balanced: `(B + 1) * T`, not `B + 1) * T`.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn dim_binary(
        &mut self,
        op: DimOp,
        op_tok: efe_lexer::Token<'a>,
        span: Span,
        lhs: Dim<'a>,
        rhs: Dim<'a>,
        height: u32,
        bad: &mut bool,
    ) -> Option<Dim<'a>> {
        if self.chain_too_deep(height) {
            self.error_at(
                op_tok,
                ParseErrorKind::ExpressionTooDeep,
                Some(Cow::Borrowed(
                    "a dimension may be at most 1024 levels deep, counting each operator; name part of it",
                )),
            );
            self.skip_dim_rest();
            *bad = true;
            return None;
        }
        for operand in [&lhs, &rhs] {
            if operand.kind == DimKind::Unknown {
                self.error_span(
                    operand.span,
                    ParseErrorKind::UnknownInDimExpr,
                    Some(Cow::Borrowed(
                        "`_` stands for a whole unknown size; name the size to compute with it",
                    )),
                );
                *bad = true;
            }
        }
        Some(Dim {
            span,
            kind: DimKind::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
        })
    }

    /// A name, an integer or `_`. Parentheses are handled by the caller.
    fn parse_dim_atom(&mut self, bad: &mut bool) -> Option<Dim<'a>> {
        let tok = self.cur();
        let kind = match tok.kind {
            TokenKind::Ident("_") => DimKind::Unknown,
            TokenKind::Ident(name) => DimKind::Named(name),
            TokenKind::Int {
                digits,
                suffix: None,
            } => DimKind::Fixed(digits),
            _ => {
                self.bad_dim_atom(tok);
                *bad = true;
                return None;
            }
        };
        self.bump();
        Some(Dim {
            kind,
            span: tok.span,
        })
    }

    /// Reports a token that can't start a dimension, consuming it where that
    /// keeps recovery simple.
    #[inline(never)]
    fn bad_dim_atom(&mut self, tok: efe_lexer::Token<'a>) {
        match tok.kind {
            TokenKind::Int { .. } | TokenKind::Float { .. } => {
                self.error_at(
                    tok,
                    ParseErrorKind::InvalidDim,
                    Some(Cow::Borrowed(
                        "a dimension size is a plain integer, as in `512`, with no suffix or fraction",
                    )),
                );
                self.bump();
            }
            TokenKind::Minus => {
                self.error_at(
                    tok,
                    ParseErrorKind::DimOperator,
                    Some(Cow::Borrowed(
                        "a dimension can't be negative; subtract from a size instead, as in `T - 1`",
                    )),
                );
                self.skip_dim_rest();
            }
            TokenKind::Error => {
                self.bump();
            }
            _ => self.expected_hint("a dimension", Some(DIM_HINT)),
        }
    }

    /// Skips the rest of a dimension: up to the next `,` or the closer of the
    /// enclosing list, tracking brackets.
    fn skip_dim_rest(&mut self) {
        self.skip_to(|p, t| t.kind == TokenKind::Comma || p.is_list_stop(ListCtx::Dims, t));
    }
}

/// The two stacks of [`Parser::parse_dim`], and how many of its parentheses
/// are open (each one entered in `depth` and pushed on `open`).
#[derive(Default)]
struct DimStacks<'a> {
    operands: Vec<Operand<'a>>,
    ops: Vec<Pending<'a>>,
    opened: u32,
}

/// A dimension built so far, with its tree's height in depth units and the
/// span of its outermost parentheses (its own span if there are none).
struct Operand<'a> {
    dim: Dim<'a>,
    height: u32,
    outer: Span,
}

/// An operator waiting for its right operand, or an open parenthesis.
#[derive(Clone, Copy)]
enum Pending<'a> {
    Op(DimOp, efe_lexer::Token<'a>),
    Open(efe_lexer::Token<'a>),
}

impl Pending<'_> {
    fn is_open(&self) -> bool {
        matches!(self, Self::Open(_))
    }
}

/// How tightly an operator binds: `*` before `+` and `-`.
fn precedence(op: DimOp) -> u8 {
    match op {
        DimOp::Add | DimOp::Sub => 1,
        DimOp::Mul => 2,
    }
}

/// The real element type that `name` spells in another case (`F32` → `f32`,
/// `Bool` → `bool`), if any.
fn dtype_named_like(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if lower == "bool" {
        return Some("bool");
    }
    Dtype::ALL
        .iter()
        .map(|d| d.as_str())
        .find(|spelling| *spelling == lower)
}

#[cfg(test)]
mod tests {
    use efe_lexer::Dtype;

    use super::{DTYPE_LIST, dtype_named_like};

    #[test]
    fn dtype_list_names_every_element_type() {
        let mut names = vec!["bool"];
        names.extend(Dtype::ALL.iter().map(|d| d.as_str()));
        assert_eq!(
            DTYPE_LIST,
            format!("valid element types: {}", names.join(" "))
        );
    }

    #[test]
    fn capitalized_dtypes_are_recognized() {
        assert_eq!(dtype_named_like("F32"), Some("f32"));
        assert_eq!(dtype_named_like("BF16"), Some("bf16"));
        assert_eq!(dtype_named_like("Bool"), Some("bool"));
        assert_eq!(dtype_named_like("E"), None);
        assert_eq!(dtype_named_like("Elem"), None);
    }
}

//! Types.
//!
//! ```text
//! type   = "tensor" "[" DTYPE [ ";" dim ("," dim)* [","] ] "]"
//!        | IDENT                                 // f32, bool, struct or layer names
//! dim    = IDENT | INT | "_"                     // B, 512, unknown; `_` arrives as Ident("_")
//! DTYPE  = any name `Dtype::from_suffix` accepts, or `bool`
//! ```
//!
//! `tensor[f16]` has a known element type and an unknown rank. A tensor type with
//! any error inside it becomes one `Error` type, so later stages never see a
//! half-checked shape.

use std::borrow::Cow;

use efe_lexer::{Span, TokenKind};

use super::{ListCtx, Parser};
use crate::ast::{Dim, DimKind, ElemType, Type, TypeKind};
use crate::error::ParseErrorKind;

/// The hint for an unknown element type: every valid spelling.
pub(crate) const DTYPE_LIST: &str =
    "valid element types: bool f16 bf16 f32 f64 f8e4m3 f8e5m2 i4 i8 i16 i32 i64 u8 u16 u32 u64";

const TENSOR_HINT: &str = "write the element type and the shape, as in `tensor[f32; B, D]`; `tensor[f32]` leaves the shape open";

const DIM_HINT: &str = "a dimension is a name such as `B`, an integer such as `512`, or `_`";

impl<'a> Parser<'a, '_> {
    /// A type.
    pub(super) fn parse_type(&mut self) -> Type<'a> {
        let tok = self.cur();
        match tok.kind {
            TokenKind::Tensor => self.parse_tensor_type(),
            TokenKind::Ident(name) => {
                self.bump();
                Type {
                    kind: TypeKind::Named(name),
                    span: tok.span,
                }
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

    /// `"tensor" "[" DTYPE [ ";" dims ] "]"`, with the cursor on `tensor`.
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
                let elem = ElemType::from_name(name);
                if elem.is_none() {
                    self.error_at(
                        elem_tok,
                        ParseErrorKind::UnknownDtype,
                        Some(Cow::Borrowed(DTYPE_LIST)),
                    );
                }
                elem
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
            let (list, end) = self.parse_list(
                open,
                TokenKind::RBracket,
                ListCtx::Dims,
                "`,` or `]`",
                |p| p.parse_dim(&mut bad),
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

    /// `dim = IDENT | INT | "_"`. Sets `bad` on any error.
    fn parse_dim(&mut self, bad: &mut bool) -> Option<Dim<'a>> {
        let tok = self.cur();
        let kind = match tok.kind {
            TokenKind::Ident("_") => Some(DimKind::Unknown),
            TokenKind::Ident(name) => Some(DimKind::Named(name)),
            TokenKind::Int {
                digits,
                suffix: None,
            } => Some(DimKind::Fixed(digits)),
            TokenKind::Int { .. } | TokenKind::Float { .. } => {
                self.error_at(
                    tok,
                    ParseErrorKind::InvalidDim,
                    Some(Cow::Borrowed(
                        "a dimension size is a plain integer, as in `512`, with no suffix or fraction",
                    )),
                );
                None
            }
            TokenKind::Error => None,
            TokenKind::LParen | TokenKind::Minus => {
                // `(D + 1)` or `-D`: arithmetic, handled below.
                None
            }
            _ => {
                self.expected_hint("a dimension", Some(DIM_HINT));
                *bad = true;
                return None;
            }
        };
        if !matches!(tok.kind, TokenKind::LParen | TokenKind::Minus) {
            self.bump();
        }
        let arithmetic = matches!(tok.kind, TokenKind::LParen | TokenKind::Minus)
            || matches!(
                self.kind(),
                TokenKind::Plus
                    | TokenKind::Minus
                    | TokenKind::Star
                    | TokenKind::Slash
                    | TokenKind::Percent
                    | TokenKind::StarStar
                    | TokenKind::LParen
            );
        if arithmetic {
            // TODO(v2): dimension arithmetic (`tensor[f16; D, 4 * D]`). v1 allows
            // only a name, an integer or `_` per dimension; v2 should allow
            // `+ - * /` over names and integers here, which MLP hidden sizes need.
            // The open question is how far shape expressions go: constant folding
            // only, or symbolic dims that later stages must solve.
            self.skip_to(|p, t| t.kind == TokenKind::Comma || p.is_list_stop(ListCtx::Dims, t));
            let span = self.span_from(tok.span.start);
            self.push_error(
                ParseErrorKind::DimArithmetic,
                span,
                tok.line,
                tok.col,
                Some(Cow::Borrowed("use a named dim, for example H")),
            );
            *bad = true;
            return None;
        }
        match kind {
            Some(kind) => Some(Dim {
                kind,
                span: tok.span,
            }),
            None => {
                *bad = true;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use efe_lexer::Dtype;

    use super::DTYPE_LIST;

    #[test]
    fn dtype_list_names_every_element_type() {
        let mut names = vec!["bool"];
        names.extend(Dtype::ALL.iter().map(|d| d.as_str()));
        assert_eq!(
            DTYPE_LIST,
            format!("valid element types: {}", names.join(" "))
        );
    }
}

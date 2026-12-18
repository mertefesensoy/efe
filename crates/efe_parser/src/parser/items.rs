//! Items: the file, functions, layers, structs and top-level constants.
//!
//! ```text
//! file        = item* EOF
//! item        = DOC* ( fn_decl | layer_decl | struct_decl | enum_decl | const_decl )
//! fn_decl     = "fn" IDENT "(" [ fn_param ("," fn_param)* [","] ] ")" [ "->" type ] [ where_clause ] ( block | ";" )
//! fn_param    = IDENT [ ":" type ]
//! where_clause= "where" bound ("," bound)* [","]
//! bound       = IDENT ":" ( "float" | "int" | "number" )
//! layer_decl  = "layer" IDENT "{" layer_member* "}"
//! layer_member= DOC* ( ("param" | "buffer") IDENT ":" type [ "=" expr ] ";" | fn_decl )
//! struct_decl = "struct" IDENT [ "[" IDENT ("," IDENT)* [","] "]" ] "{" ( DOC* IDENT ":" type ";" )* "}"
//! enum_decl   = "enum" IDENT "{" [ variant ("," variant)* [","] ] "}"
//! variant     = DOC* IDENT [ "(" [ IDENT ":" type ("," IDENT ":" type)* [","] ] ")" ]
//! const_decl  = "let" IDENT [ ":" type ] "=" expr ";"
//! ```
//!
//! `struct`, `param`, `buffer` and `where` (and the bound names) are
//! identifiers to the lexer; they are keywords only at the positions above.

use std::borrow::Cow;

use efe_lexer::{Span, Token, TokenKind};

use super::{ListCtx, Parser};
use crate::ast::{
    Bound, BoundKind, ConstDecl, EnumDecl, Field, File, FnDecl, Ident, Item, ItemKind, LayerDecl,
    LayerMember, MemberKind, Param, StructDecl, Variant, VariantField,
};
use crate::error::ParseErrorKind;

impl<'a> Parser<'a, '_> {
    /// `file = item* EOF`. Every pass either parses an item or recovers past at
    /// least one token.
    pub(super) fn parse_file(&mut self) -> File<'a> {
        let mut items = Vec::new();
        while !self.at_eof() {
            let before = self.pos;
            let start = self.cur().span.start;
            if let Some(item) = self.parse_item() {
                items.push(item);
            } else {
                self.recover_item();
                items.push(Item {
                    docs: Vec::new(),
                    kind: ItemKind::Error,
                    span: self.span_from(start),
                });
            }
            if self.pos == before {
                self.bump();
            }
        }
        // Doc comments at the very end of the file document nothing.
        self.flush_stray_docs();
        File {
            items,
            span: Span::new(0, self.src.len()),
        }
    }

    /// True if the current token starts an item: `fn`, `layer`, `let`, or the
    /// contextual keyword `struct` or `enum` (decision 150) followed by a
    /// name.
    pub(super) fn at_item_start(&self) -> bool {
        match self.kind() {
            TokenKind::Fn | TokenKind::Layer | TokenKind::Let => true,
            TokenKind::Ident("struct" | "enum") => {
                matches!(self.nth(1).kind, TokenKind::Ident(_))
            }
            _ => false,
        }
    }

    /// One item with its doc comments, or `None` after reporting an error (the
    /// caller then recovers).
    fn parse_item(&mut self) -> Option<Item<'a>> {
        let tok = self.cur();
        let starts_item = self.at_item_start() || self.at_word("struct") || self.at_word("enum");
        if !starts_item {
            // Doc comments are not taken here, so if any precede this token they
            // are reported as stray when recovery consumes it.
            if tok.kind != TokenKind::Error {
                self.expected_hint(
                    "an item",
                    Some("items start with `fn`, `layer`, `struct`, `enum` or `let`"),
                );
            }
            return None;
        }
        let (docs, docs_start) = self.take_docs();
        let start = docs_start.unwrap_or(tok.span.start);
        let kind = match tok.kind {
            TokenKind::Fn => ItemKind::Fn(self.parse_fn()?),
            TokenKind::Layer => ItemKind::Layer(self.parse_layer()?),
            TokenKind::Let => ItemKind::Const(self.parse_const()?),
            TokenKind::Ident("enum") => ItemKind::Enum(self.parse_enum()?),
            _ => ItemKind::Struct(self.parse_struct()?),
        };
        Some(Item {
            docs,
            kind,
            span: self.span_from(start),
        })
    }

    /// `fn_decl`, with the cursor on `fn`.
    pub(super) fn parse_fn(&mut self) -> Option<FnDecl<'a>> {
        self.bump(); // fn
        let name = self.expect_ident("a function name")?;
        if !self.at(TokenKind::LParen) {
            self.expected_hint(
                "`(`",
                Some("a function needs a parameter list, as in `fn f(x: f32) { ... }`"),
            );
            return None;
        }
        let open = self.bump();
        let (params, _) = self.parse_list(
            open,
            TokenKind::RParen,
            ListCtx::Params,
            "`,` or `)`",
            Self::parse_param,
        );
        let ret = if self.eat(TokenKind::Arrow).is_some() {
            Some(self.parse_type())
        } else {
            None
        };
        // `where` is a contextual keyword: special only here.
        let bounds = if self.at_word("where") {
            self.parse_where()
        } else {
            Vec::new()
        };
        // A declaration without a body ends in `;`: the standard library
        // declares the built-ins this way. Name resolution decides where one
        // is allowed.
        if self.eat(TokenKind::Semi).is_some() {
            return Some(FnDecl {
                name,
                params,
                ret,
                bounds,
                body: None,
            });
        }
        if !self.at(TokenKind::LBrace) {
            self.expected_hint("`{`", Some("a function body is a block: `{ ... }`"));
            return None;
        }
        let body = self.parse_block(true);
        Some(FnDecl {
            name,
            params,
            ret,
            bounds,
            body: Some(body),
        })
    }

    /// `where_clause = "where" bound ("," bound)* [","]`, with the cursor on
    /// `where`; `bound = IDENT ":" ("float" | "int" | "number")`. Stops at the
    /// first token that can't continue the clause, and leaves the body's `{`
    /// or the `;` to the caller.
    fn parse_where(&mut self) -> Vec<Bound<'a>> {
        self.bump(); // where
        let mut bounds = Vec::new();
        loop {
            let Some(var) = self.expect_ident("an element-type variable, as in `where E: float`")
            else {
                self.skip_to_body();
                break;
            };
            if self.eat(TokenKind::Colon).is_none() {
                self.expected_hint("`:`", Some("a bound reads `E: float`"));
                self.skip_to_body();
                break;
            }
            let tok = self.cur();
            let kind = match tok.kind {
                TokenKind::Ident(name) => BoundKind::from_name(name),
                _ => None,
            };
            let Some(kind) = kind else {
                self.unknown_bound(tok);
                self.skip_to_body();
                break;
            };
            self.bump();
            bounds.push(Bound {
                var,
                kind,
                span: Span::new(var.span.start, tok.span.end),
            });
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
            // A trailing comma.
            if self.at(TokenKind::LBrace) || self.at(TokenKind::Semi) {
                break;
            }
        }
        bounds
    }

    /// After an error in a `where` clause: skips to the body's `{` or the `;`
    /// that ends a declaration, so the function itself survives. Stops at `}`,
    /// an item start or the end, without consuming them.
    fn skip_to_body(&mut self) {
        while !(self.at(TokenKind::LBrace)
            || self.at(TokenKind::Semi)
            || self.at(TokenKind::RBrace)
            || self.at_eof()
            || self.at_item_start())
        {
            self.bump();
        }
    }

    /// Reports a bound that isn't one of the three, and consumes it if it is a
    /// name.
    #[inline(never)]
    fn unknown_bound(&mut self, tok: Token<'a>) {
        let hint = "the bounds are `float`, `int` and `number`";
        if matches!(tok.kind, TokenKind::Ident(_)) {
            self.error_at(tok, ParseErrorKind::UnknownBound, Some(Cow::Borrowed(hint)));
            self.bump();
        } else {
            self.expected_hint("a bound", Some(hint));
        }
    }

    /// `fn_param = IDENT [ ":" type ]`
    fn parse_param(&mut self) -> Option<Param<'a>> {
        let tok = self.cur();
        let TokenKind::Ident(name) = tok.kind else {
            if tok.kind == TokenKind::Error {
                self.bump();
            } else {
                self.expected("a parameter name");
            }
            return None;
        };
        self.bump();
        let ty = if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type())
        } else {
            None
        };
        Some(Param {
            name: crate::ast::Ident {
                name,
                span: tok.span,
            },
            ty,
            span: self.span_from(tok.span.start),
        })
    }

    /// `layer_decl`, with the cursor on `layer`.
    fn parse_layer(&mut self) -> Option<LayerDecl<'a>> {
        self.bump(); // layer
        let name = self.expect_ident("a layer name")?;
        if !self.at(TokenKind::LBrace) {
            self.expected_hint(
                "`{`",
                Some("a layer's members go in braces: `layer L { ... }`"),
            );
            return None;
        }
        let open = self.bump();
        self.open.push(open.kind);
        let mut members = Vec::new();
        loop {
            if self.eat(TokenKind::RBrace).is_some() {
                break;
            }
            let tok = self.cur();
            if self.at_eof() || matches!(tok.kind, TokenKind::RParen | TokenKind::RBracket) {
                self.missing_close(open, TokenKind::RBrace);
                break;
            }
            let before = self.pos;
            if let Some(member) = self.parse_member() {
                members.push(member);
            } else {
                Self::recover_member(self);
            }
            if self.pos == before && !self.at(TokenKind::RBrace) && !self.at_eof() {
                self.bump();
            }
        }
        self.open.pop();
        Some(LayerDecl { name, members })
    }

    /// `layer_member`, or `None` after reporting an error.
    fn parse_member(&mut self) -> Option<LayerMember<'a>> {
        let tok = self.cur();
        let is_field = (self.at_word("param") || self.at_word("buffer"))
            && matches!(self.nth(1).kind, TokenKind::Ident(_));
        if !is_field && tok.kind != TokenKind::Fn {
            if tok.kind != TokenKind::Error {
                self.expected_hint(
                    "a layer member",
                    Some("layer members are `param name: type;`, `buffer name: type;` or `fn`"),
                );
            }
            return None;
        }
        let (docs, docs_start) = self.take_docs();
        let start = docs_start.unwrap_or(tok.span.start);
        let kind = if tok.kind == TokenKind::Fn {
            MemberKind::Fn(self.parse_fn()?)
        } else {
            self.bump(); // param or buffer
            let name = self.expect_ident("a field name")?;
            if self.eat(TokenKind::Colon).is_none() {
                self.expected_hint(
                    "`:`",
                    Some("a layer field has a type, as in `param W: tensor[f32; D, D];`"),
                );
                return None;
            }
            let ty = self.parse_type();
            // An initializer: the value the member starts with when the
            // layer is built.
            let init = if self.eat(TokenKind::Eq).is_some() {
                Some(self.parse_expr())
            } else {
                None
            };
            self.expect_semi(Self::recover_member);
            if tok.kind == TokenKind::Ident("param") {
                MemberKind::Param { name, ty, init }
            } else {
                MemberKind::Buffer { name, ty, init }
            }
        };
        Some(LayerMember {
            docs,
            kind,
            span: self.span_from(start),
        })
    }

    /// Member recovery: like statement recovery, but also stops before the next
    /// `fn`, or before a `param` or `buffer` that begins a line.
    fn recover_member(&mut self) {
        let mut balance: u32 = 0;
        while !self.at_eof() {
            let tok = self.cur();
            if balance == 0 {
                let next_member = tok.kind == TokenKind::Fn
                    || (tok.preceded_by_newline
                        && (self.at_word("param") || self.at_word("buffer")));
                match tok.kind {
                    TokenKind::Semi => {
                        self.bump();
                        return;
                    }
                    TokenKind::RBrace => return,
                    _ if next_member => return,
                    _ => {}
                }
            }
            if super::is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if super::is_closer(tok.kind) {
                balance = balance.saturating_sub(1);
            }
            self.bump();
        }
    }

    /// `struct_decl`, with the cursor on `struct`.
    fn parse_struct(&mut self) -> Option<StructDecl<'a>> {
        self.bump(); // struct
        let name = self.expect_ident("a struct name")?;
        let dims = if self.at(TokenKind::LBracket) {
            let open = self.bump();
            let (dims, _) = self.parse_list(
                open,
                TokenKind::RBracket,
                ListCtx::Dims,
                "`,` or `]`",
                Self::parse_struct_dim,
            );
            dims
        } else {
            Vec::new()
        };
        if !self.at(TokenKind::LBrace) {
            self.expected_hint(
                "`{`",
                Some("a struct's fields go in braces: `struct S { x: f32; }`"),
            );
            return None;
        }
        let open = self.bump();
        self.open.push(open.kind);
        let mut fields = Vec::new();
        loop {
            if self.eat(TokenKind::RBrace).is_some() {
                break;
            }
            let tok = self.cur();
            if self.at_eof() || matches!(tok.kind, TokenKind::RParen | TokenKind::RBracket) {
                self.missing_close(open, TokenKind::RBrace);
                break;
            }
            let before = self.pos;
            if let Some(field) = self.parse_field() {
                fields.push(field);
            } else {
                Self::recover_field(self);
            }
            if self.pos == before && !self.at(TokenKind::RBrace) && !self.at_eof() {
                self.bump();
            }
        }
        self.open.pop();
        Some(StructDecl { name, dims, fields })
    }

    /// `enum_decl`, with the cursor on `enum` (Stage G2).
    fn parse_enum(&mut self) -> Option<EnumDecl<'a>> {
        self.bump(); // enum
        let name = self.expect_ident("an enum name")?;
        if !self.at(TokenKind::LBrace) {
            self.expected_hint(
                "`{`",
                Some("an enum's variants go in braces: `enum Shape { Circle(r: f32), Empty }`"),
            );
            return None;
        }
        let open = self.bump();
        let (variants, _) = self.parse_list(
            open,
            TokenKind::RBrace,
            ListCtx::Params,
            "`,` or `}`",
            Self::parse_variant,
        );
        Some(EnumDecl { name, variants })
    }

    /// `DOC* IDENT [ "(" fields ")" ]`: one variant.
    fn parse_variant(&mut self) -> Option<Variant<'a>> {
        let tok = self.cur();
        if !matches!(tok.kind, TokenKind::Ident(_)) {
            if tok.kind == TokenKind::Error {
                self.bump();
            } else {
                self.expected_hint(
                    "a variant",
                    Some("a variant is a name, with its fields if it has any: `Circle(r: f32)`"),
                );
            }
            return None;
        }
        let (docs, docs_start) = self.take_docs();
        let start = docs_start.unwrap_or(tok.span.start);
        let name = self.expect_ident("a variant name")?;
        let fields = if self.at(TokenKind::LParen) {
            let open = self.bump();
            let (fields, _) = self.parse_list(
                open,
                TokenKind::RParen,
                ListCtx::Params,
                "`,` or `)`",
                Self::parse_variant_field,
            );
            fields
        } else {
            Vec::new()
        };
        Some(Variant {
            docs,
            name,
            fields,
            span: self.span_from(start),
        })
    }

    /// `IDENT ":" type`: one field of a variant.
    fn parse_variant_field(&mut self) -> Option<VariantField<'a>> {
        let tok = self.cur();
        let TokenKind::Ident(_) = tok.kind else {
            if tok.kind == TokenKind::Error {
                self.bump();
            } else {
                self.expected_hint("a field", Some("a variant's field is `name: type`"));
            }
            return None;
        };
        let name = self.expect_ident("a field name")?;
        if self.eat(TokenKind::Colon).is_none() {
            self.expected_hint("`:`", Some("a variant's field is `name: type`"));
            return None;
        }
        let ty = self.parse_type();
        Some(VariantField {
            name,
            ty,
            span: self.span_from(tok.span.start),
        })
    }

    /// One dimension parameter of `struct Name[B, T]`: a name, not `_`.
    fn parse_struct_dim(&mut self) -> Option<Ident<'a>> {
        let tok = self.cur();
        match tok.kind {
            TokenKind::Ident(name) if name != "_" => {
                self.bump();
                Some(Ident {
                    name,
                    span: tok.span,
                })
            }
            TokenKind::Error => {
                self.bump();
                None
            }
            _ => {
                self.expected_hint(
                    "a dimension name",
                    Some("a struct's dimensions are names, as in `struct Batch[B, T] { … }`"),
                );
                None
            }
        }
    }

    /// `DOC* IDENT ":" type ";"`, or `None` after reporting an error.
    fn parse_field(&mut self) -> Option<Field<'a>> {
        let tok = self.cur();
        if !matches!(tok.kind, TokenKind::Ident(_)) {
            if tok.kind != TokenKind::Error {
                self.expected_hint("a field", Some("a struct field is `name: type;`"));
            }
            return None;
        }
        let (docs, docs_start) = self.take_docs();
        let start = docs_start.unwrap_or(tok.span.start);
        let name = self.expect_ident("a field name")?;
        if self.eat(TokenKind::Colon).is_none() {
            self.expected_hint("`:`", Some("a struct field is `name: type;`"));
            return None;
        }
        let ty = self.parse_type();
        self.expect_semi(Self::recover_field);
        Some(Field {
            docs,
            name,
            ty,
            span: self.span_from(start),
        })
    }

    /// Field recovery: after the next `;`, or before `}`, or before a name that
    /// begins a line (most likely the next field).
    fn recover_field(&mut self) {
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
                    TokenKind::Ident(_) if tok.preceded_by_newline => return,
                    _ => {}
                }
            }
            if super::is_opener(tok.kind) {
                balance = balance.saturating_add(1);
            } else if super::is_closer(tok.kind) {
                balance = balance.saturating_sub(1);
            }
            self.bump();
        }
    }

    /// `const_decl`, with the cursor on `let`. `let mut` is reported and then
    /// parsed as an ordinary constant.
    fn parse_const(&mut self) -> Option<ConstDecl<'a>> {
        self.bump(); // let
        if let Some(mut_tok) = self.eat(TokenKind::Mut) {
            self.error_at(
                mut_tok,
                ParseErrorKind::TopLevelMut,
                Some(Cow::Borrowed(
                    "top-level constants are immutable; remove `mut`",
                )),
            );
        }
        let name = self.expect_ident("a constant name")?;
        let ty = if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type())
        } else {
            None
        };
        if self.eat(TokenKind::Eq).is_none() {
            self.expected_hint(
                "`=`",
                Some("a constant needs a value, as in `let D = 512;`"),
            );
            return None;
        }
        let value = self.parse_expr();
        self.expect_semi(Self::recover_stmt);
        Some(ConstDecl { name, ty, value })
    }
}

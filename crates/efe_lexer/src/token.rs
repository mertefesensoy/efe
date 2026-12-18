//! Tokens: what the lexer produces.

use std::fmt;

use crate::Span;

/// One lexed token.
///
/// `Token` is `Copy` and borrows from the source: identifier, literal and doc
/// comment payloads are `&'a str` slices of it, so lexing allocates nothing per token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    /// What kind of token this is, with its payload for literals.
    pub kind: TokenKind<'a>,
    /// Byte range of the whole token in the source, so `&src[span]` is its text.
    /// For a doc comment that includes the `///`; for a string, both quotes.
    pub span: Span,
    /// 1-based line of the token's first char.
    pub line: u32,
    /// 1-based column of the token's first char, counted in Unicode scalar values
    /// (`char`s), not bytes: `θ` is one column. A tab is one column.
    pub col: u32,
    /// True if at least one line break lies between the end of the previous token
    /// (or the start of the file) and this token. This includes the line break that
    /// ends a skipped `//` comment.
    pub preceded_by_newline: bool,
}

/// The kind of a [`Token`], carrying a zero-copy payload for literals.
///
/// Fixed-spelling kinds (keywords, operators, delimiters) are listed in order in
/// [`TokenKind::FIXED`]; their spelling is [`TokenKind::fixed_text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind<'a> {
    // ----- Keywords -----
    /// `fn`
    Fn,
    /// `let`
    Let,
    /// `mut`
    Mut,
    /// `tensor`
    Tensor,
    /// `grad`
    Grad,
    /// `layer`
    Layer,
    /// `if`
    If,
    /// `else`
    Else,
    /// `for`
    For,
    /// `while`
    While,
    /// `return`
    Return,
    /// `true`
    True,
    /// `false`
    False,
    /// `match`
    Match,

    // ----- Operators -----
    /// `+` addition
    Plus,
    /// `-` subtraction or negation (the lexer never produces negative literals)
    Minus,
    /// `*` multiplication
    Star,
    /// `/` division
    Slash,
    /// `%` remainder
    Percent,
    /// `@` matrix multiplication
    At,
    /// `=` assignment
    Eq,
    /// `==` equality
    EqEq,
    /// `!=` inequality
    BangEq,
    /// `<` less than
    Lt,
    /// `>` greater than
    Gt,
    /// `<=` less than or equal
    LtEq,
    /// `>=` greater than or equal
    GtEq,
    /// `->` return-type arrow
    Arrow,
    /// `=>` between a `match` arm's pattern and its value
    FatArrow,
    /// `..` range
    DotDot,
    /// `**` power
    StarStar,
    /// `|>` pipe a value through layers
    PipeGt,
    /// `.*` elementwise multiplication
    DotStar,
    /// `!` logical not on a `bool`, bitwise not on an integer
    Bang,
    /// `&&` logical and
    AmpAmp,
    /// `||` logical or
    PipePipe,
    /// `&` bitwise and
    Amp,
    /// `|` bitwise or
    Pipe,
    /// `^` bitwise exclusive or
    Caret,
    /// `<<` shift left
    LtLt,
    /// `>>` shift right (arithmetic on signed integers)
    GtGt,

    // ----- Delimiters -----
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `;`
    Semi,
    /// `.` member access
    Dot,

    // ----- Literals and other tokens -----
    /// An identifier that is not a keyword, such as `x`, `θ`, `∇loss` or `W₁`.
    Ident(&'a str),
    /// An integer literal.
    Int {
        /// The digits exactly as written, `_` separators and a radix prefix
        /// included (`1_000`, `0x3F`, `0b1010`, `0o17`). The lexer does not
        /// compute the value, so it never overflows; [`int_value`](crate::int_value)
        /// does.
        digits: &'a str,
        /// The dtype suffix, if any (`8_i4` has `Some(Dtype::I4)`).
        suffix: Option<Dtype>,
    },
    /// A float literal: `digits.digits`, with an optional exponent, or digits with
    /// an exponent (`1e-4`).
    Float {
        /// The literal exactly as written, without the suffix (`2.5e-3` for `2.5e-3_bf16`).
        digits: &'a str,
        /// The dtype suffix, if any.
        suffix: Option<Dtype>,
    },
    /// A string literal. The payload is the raw text between the quotes, with
    /// escapes not processed; [`unescape`](crate::unescape) processes them.
    Str(&'a str),
    /// An interpolated string, `f"step {i} loss {l:.3}"` (decisions 110 and
    /// 112). The payload is the raw text between the quotes;
    /// [`fstr_parts`](crate::fstr_parts) splits it into text and `{…}`
    /// holes, each hole an expression and an optional format spec.
    FStr(&'a str),
    /// A `///` doc comment. The payload is the text after the three slashes, up to
    /// the line break, leading space kept: `/// Hi` holds `" Hi"`.
    DocComment(&'a str),
    /// Source the lexer could not turn into a token. A [`LexError`](crate::LexError)
    /// lying inside this span says why.
    Error,
    /// End of input. Always the last token, with the empty span `len..len`.
    Eof,
}

impl TokenKind<'static> {
    /// Every fixed-spelling kind, in declaration order: 14 keywords, 27 operators,
    /// then 10 delimiters.
    pub const FIXED: [TokenKind<'static>; 51] = [
        Self::Fn,
        Self::Let,
        Self::Mut,
        Self::Tensor,
        Self::Grad,
        Self::Layer,
        Self::If,
        Self::Else,
        Self::For,
        Self::While,
        Self::Return,
        Self::True,
        Self::False,
        Self::Match,
        Self::Plus,
        Self::Minus,
        Self::Star,
        Self::Slash,
        Self::Percent,
        Self::At,
        Self::Eq,
        Self::EqEq,
        Self::BangEq,
        Self::Lt,
        Self::Gt,
        Self::LtEq,
        Self::GtEq,
        Self::Arrow,
        Self::FatArrow,
        Self::DotDot,
        Self::StarStar,
        Self::PipeGt,
        Self::DotStar,
        Self::Bang,
        Self::AmpAmp,
        Self::PipePipe,
        Self::Amp,
        Self::Pipe,
        Self::Caret,
        Self::LtLt,
        Self::GtGt,
        Self::LParen,
        Self::RParen,
        Self::LBrace,
        Self::RBrace,
        Self::LBracket,
        Self::RBracket,
        Self::Comma,
        Self::Colon,
        Self::Semi,
        Self::Dot,
    ];

    /// Looks up a keyword by its exact ASCII spelling: `keyword("fn") == Some(Fn)`.
    /// Returns `None` for anything else, including `layers` and `Fn`.
    #[must_use]
    pub fn keyword(text: &str) -> Option<Self> {
        Some(match text {
            "fn" => Self::Fn,
            "let" => Self::Let,
            "mut" => Self::Mut,
            "tensor" => Self::Tensor,
            "grad" => Self::Grad,
            "layer" => Self::Layer,
            "if" => Self::If,
            "else" => Self::Else,
            "for" => Self::For,
            "while" => Self::While,
            "return" => Self::Return,
            "true" => Self::True,
            "false" => Self::False,
            "match" => Self::Match,
            _ => return None,
        })
    }
}

impl TokenKind<'_> {
    /// The exact source spelling of a keyword, operator or delimiter, or `None` for
    /// literals, identifiers, doc comments, `Error` and `Eof`.
    #[must_use]
    pub const fn fixed_text(&self) -> Option<&'static str> {
        Some(match self {
            Self::Fn => "fn",
            Self::Let => "let",
            Self::Mut => "mut",
            Self::Tensor => "tensor",
            Self::Grad => "grad",
            Self::Layer => "layer",
            Self::If => "if",
            Self::Else => "else",
            Self::For => "for",
            Self::While => "while",
            Self::Return => "return",
            Self::True => "true",
            Self::False => "false",
            Self::Match => "match",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::At => "@",
            Self::Eq => "=",
            Self::EqEq => "==",
            Self::BangEq => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::LtEq => "<=",
            Self::GtEq => ">=",
            Self::Arrow => "->",
            Self::FatArrow => "=>",
            Self::DotDot => "..",
            Self::StarStar => "**",
            Self::PipeGt => "|>",
            Self::DotStar => ".*",
            Self::Bang => "!",
            Self::AmpAmp => "&&",
            Self::PipePipe => "||",
            Self::Amp => "&",
            Self::Pipe => "|",
            Self::Caret => "^",
            Self::LtLt => "<<",
            Self::GtGt => ">>",
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBrace => "{",
            Self::RBrace => "}",
            Self::LBracket => "[",
            Self::RBracket => "]",
            Self::Comma => ",",
            Self::Colon => ":",
            Self::Semi => ";",
            Self::Dot => ".",
            Self::Ident(_)
            | Self::Int { .. }
            | Self::Float { .. }
            | Self::Str(_)
            | Self::FStr(_)
            | Self::DocComment(_)
            | Self::Error
            | Self::Eof => return None,
        })
    }

    /// The variant's name, such as `"Ident"` or `"PipeGt"`, for debugging output.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Fn => "Fn",
            Self::Let => "Let",
            Self::Mut => "Mut",
            Self::Tensor => "Tensor",
            Self::Grad => "Grad",
            Self::Layer => "Layer",
            Self::If => "If",
            Self::Else => "Else",
            Self::For => "For",
            Self::While => "While",
            Self::Return => "Return",
            Self::True => "True",
            Self::False => "False",
            Self::Match => "Match",
            Self::Plus => "Plus",
            Self::Minus => "Minus",
            Self::Star => "Star",
            Self::Slash => "Slash",
            Self::Percent => "Percent",
            Self::At => "At",
            Self::Eq => "Eq",
            Self::EqEq => "EqEq",
            Self::BangEq => "BangEq",
            Self::Lt => "Lt",
            Self::Gt => "Gt",
            Self::LtEq => "LtEq",
            Self::GtEq => "GtEq",
            Self::Arrow => "Arrow",
            Self::FatArrow => "FatArrow",
            Self::DotDot => "DotDot",
            Self::StarStar => "StarStar",
            Self::PipeGt => "PipeGt",
            Self::DotStar => "DotStar",
            Self::Bang => "Bang",
            Self::AmpAmp => "AmpAmp",
            Self::PipePipe => "PipePipe",
            Self::Amp => "Amp",
            Self::Pipe => "Pipe",
            Self::Caret => "Caret",
            Self::LtLt => "LtLt",
            Self::GtGt => "GtGt",
            Self::LParen => "LParen",
            Self::RParen => "RParen",
            Self::LBrace => "LBrace",
            Self::RBrace => "RBrace",
            Self::LBracket => "LBracket",
            Self::RBracket => "RBracket",
            Self::Comma => "Comma",
            Self::Colon => "Colon",
            Self::Semi => "Semi",
            Self::Dot => "Dot",
            Self::Ident(_) => "Ident",
            Self::Int { .. } => "Int",
            Self::Float { .. } => "Float",
            Self::Str(_) => "Str",
            Self::FStr(_) => "FStr",
            Self::DocComment(_) => "DocComment",
            Self::Error => "Error",
            Self::Eof => "Eof",
        }
    }

    /// True for the 13 keywords.
    #[must_use]
    pub const fn is_keyword(&self) -> bool {
        matches!(
            self,
            Self::Fn
                | Self::Let
                | Self::Mut
                | Self::Tensor
                | Self::Grad
                | Self::Layer
                | Self::If
                | Self::Else
                | Self::For
                | Self::While
                | Self::Return
                | Self::True
                | Self::False
        )
    }
}

/// A numeric dtype suffix, written after a number with an underscore: `1e-4_f16`.
///
/// The lexer records the suffix but does not check that it fits the literal:
/// `3_f32` and `0.5_i8` are both accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dtype {
    /// `f16`: IEEE 754 half precision
    F16,
    /// `bf16`: bfloat16 (8-bit exponent, 7-bit mantissa)
    Bf16,
    /// `f32`: IEEE 754 single precision
    F32,
    /// `f64`: IEEE 754 double precision
    F64,
    /// `f8e4m3`: 8-bit float, 4-bit exponent, 3-bit mantissa
    F8E4M3,
    /// `f8e5m2`: 8-bit float, 5-bit exponent, 2-bit mantissa
    F8E5M2,
    /// `i4`: 4-bit signed integer
    I4,
    /// `i8`: 8-bit signed integer
    I8,
    /// `i16`: 16-bit signed integer
    I16,
    /// `i32`: 32-bit signed integer
    I32,
    /// `i64`: 64-bit signed integer
    I64,
    /// `u8`: 8-bit unsigned integer
    U8,
    /// `u16`: 16-bit unsigned integer
    U16,
    /// `u32`: 32-bit unsigned integer
    U32,
    /// `u64`: 64-bit unsigned integer
    U64,
}

impl Dtype {
    /// All 15 dtypes, in declaration order.
    pub const ALL: [Dtype; 15] = [
        Self::F16,
        Self::Bf16,
        Self::F32,
        Self::F64,
        Self::F8E4M3,
        Self::F8E5M2,
        Self::I4,
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
    ];

    /// The suffix spelling without the underscore, such as `"bf16"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::F16 => "f16",
            Self::Bf16 => "bf16",
            Self::F32 => "f32",
            Self::F64 => "f64",
            Self::F8E4M3 => "f8e4m3",
            Self::F8E5M2 => "f8e5m2",
            Self::I4 => "i4",
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
        }
    }

    /// True for the six float dtypes, false for the nine integer ones.
    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(
            self,
            Self::F16 | Self::Bf16 | Self::F32 | Self::F64 | Self::F8E4M3 | Self::F8E5M2
        )
    }

    /// Parses a suffix spelling without the underscore (`"f32"`); exact and
    /// case-sensitive, so `"F32"` is `None`.
    #[must_use]
    pub fn from_suffix(text: &str) -> Option<Self> {
        Some(match text {
            "f16" => Self::F16,
            "bf16" => Self::Bf16,
            "f32" => Self::F32,
            "f64" => Self::F64,
            "f8e4m3" => Self::F8E4M3,
            "f8e5m2" => Self::F8E5M2,
            "i4" => Self::I4,
            "i8" => Self::I8,
            "i16" => Self::I16,
            "i32" => Self::I32,
            "i64" => Self::I64,
            "u8" => Self::U8,
            "u16" => Self::U16,
            "u32" => Self::U32,
            "u64" => Self::U64,
            _ => return None,
        })
    }
}

impl fmt::Display for Dtype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_kinds_have_distinct_spellings() {
        let mut seen = std::collections::HashSet::new();
        for kind in TokenKind::FIXED {
            let text = kind.fixed_text().expect("fixed kinds have a spelling");
            assert!(seen.insert(text), "duplicate spelling {text:?}");
        }
        assert_eq!(seen.len(), 14 + 27 + 10);
    }

    #[test]
    fn keyword_lookup_round_trips() {
        let keywords: Vec<_> = TokenKind::FIXED.iter().filter(|k| k.is_keyword()).collect();
        assert_eq!(keywords.len(), 13);
        for kind in keywords {
            let text = kind.fixed_text().unwrap();
            assert_eq!(TokenKind::keyword(text), Some(*kind));
        }
        for not_keyword in ["layers", "gradient", "Fn", "LET", "f", "", "in"] {
            assert_eq!(TokenKind::keyword(not_keyword), None, "{not_keyword:?}");
        }
    }

    #[test]
    fn names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for kind in TokenKind::FIXED {
            assert!(seen.insert(kind.name()));
        }
        let literal_kinds = [
            TokenKind::Ident("x"),
            TokenKind::Int {
                digits: "1",
                suffix: None,
            },
            TokenKind::Float {
                digits: "1.0",
                suffix: None,
            },
            TokenKind::Str(""),
            TokenKind::DocComment(""),
            TokenKind::Error,
            TokenKind::Eof,
        ];
        for kind in literal_kinds {
            assert!(seen.insert(kind.name()));
            assert_eq!(kind.fixed_text(), None);
        }
    }

    #[test]
    fn dtype_round_trips() {
        for dtype in Dtype::ALL {
            assert_eq!(Dtype::from_suffix(dtype.as_str()), Some(dtype));
            assert_eq!(dtype.to_string(), dtype.as_str());
        }
        for bad in ["F32", "f128", "i2", "bf", "", "_f32"] {
            assert_eq!(Dtype::from_suffix(bad), None, "{bad:?}");
        }
    }
}

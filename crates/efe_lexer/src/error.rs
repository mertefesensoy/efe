//! Lexing errors.

use std::borrow::Cow;
use std::fmt;

use crate::Span;
use crate::chars::{is_invisible, is_nfd_combining_mark, is_superscript};

/// One lexing problem, located in the source.
///
/// `LexError` owns no heap data and borrows nothing, so it is cheap to collect and
/// can outlive the source text. Every error lies inside the span of an
/// [`Error`](crate::TokenKind::Error) token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexError {
    /// What went wrong.
    pub kind: LexErrorKind,
    /// The offending source bytes. Never empty, never crosses a line break.
    pub span: Span,
    /// 1-based line of the span's first char.
    pub line: u32,
    /// 1-based column of the span's first char, counted in chars.
    pub col: u32,
}

impl LexError {
    /// A short suggestion for fixing the error, if there is one. See
    /// [`LexErrorKind::hint`].
    #[must_use]
    pub fn hint(&self) -> Option<Cow<'static, str>> {
        self.kind.hint()
    }
}

impl fmt::Display for LexError {
    /// Formats as `line:col: message`, then `; help: hint` when there is a hint.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.col, self.kind)?;
        if let Some(hint) = self.hint() {
            write!(f, "; help: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for LexError {}

/// The kinds of lexing error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LexErrorKind {
    /// A run of one or more consecutive characters that cannot start any token,
    /// such as `$`, `#`, `²` or an emoji. A whole run is one error.
    UnexpectedChar {
        /// The first character of the run.
        first: char,
        /// How many characters the run holds.
        count: u32,
    },
    /// A run of whitespace characters other than space, tab, CR and LF, such as
    /// NBSP (U+00A0) or EM SPACE (U+2003). Only reported between tokens: inside a
    /// string or comment, such characters are ordinary content.
    InvalidWhitespace {
        /// The first character of the run.
        first: char,
        /// How many characters the run holds.
        count: u32,
    },
    /// A string with no closing `"` before the end of its line or of the file.
    UnterminatedString,
    /// A backslash escape other than `\n \t \r \0 \\ \"` and `\u{…}`. Holds the
    /// character after the backslash. The whole string becomes one `Error`
    /// token, and this error points at just the two-character escape.
    InvalidEscape(char),
    /// A `\u{…}` escape that doesn't name a character. The whole string
    /// becomes one `Error` token, and this error points at the escape, from
    /// its backslash to where it went wrong.
    InvalidUnicodeEscape(UnicodeEscapeError),
    /// An exponent marker with no digits after it, as in `1e` or `1e+`.
    MissingExponentDigits,
    /// An `_` in a number followed by neither a digit nor a suffix letter, as in
    /// `1_`, `1__000` or `1_+2`.
    TrailingUnderscore,
    /// An `_suffix` that is not one of the 15 dtype suffixes, as in `3_f128`.
    UnknownSuffix,
    /// Identifier characters glued directly onto a number, as in `3abc`.
    IdentAfterNumber,
    /// A radix prefix with no digit of its base after it, as in `0x` or
    /// `0b_1`. Holds the base: 16, 8 or 2.
    MissingRadixDigits(u32),
    /// A character that isn't a digit of the literal's base, as in `0b102`,
    /// `0o8` or `0xFG`.
    InvalidDigit {
        /// The base: 16, 8 or 2.
        base: u32,
        /// The first character that isn't a digit of it.
        digit: char,
    },
    /// A fraction or a float suffix on a hex, octal or binary literal, as in
    /// `0x1.5` or `0x1_f32` (where `_f32` would otherwise read as hex
    /// digits). Such literals are integers. Holds the base.
    RadixNotInteger(u32),
    /// An uppercase radix prefix, as in `0X1F`, `0B1` or `0O7`. Holds the
    /// letter as written.
    UppercaseRadixPrefix(char),
    /// A `{` in an `f"…"` string with no `}` before the string or its line
    /// ends, as in `f"{x"`. Points at the `{`.
    UnclosedInterpolation,
    /// A `{}` in an `f"…"` string with no value in it, or with only a comment.
    EmptyInterpolation,
    /// A `}` alone in the text of an `f"…"` string; a literal one is `}}`.
    LoneCloseBrace,
}

/// The name of a radix in messages: "hex", "octal" or "binary".
fn radix_name(base: u32) -> &'static str {
    match base {
        16 => "hex",
        8 => "octal",
        _ => "binary",
    }
}

/// A radix's prefix: `0x`, `0o` or `0b`.
fn radix_prefix(base: u32) -> &'static str {
    match base {
        16 => "0x",
        8 => "0o",
        _ => "0b",
    }
}

/// What is wrong with a `\u{…}` escape in a string literal.
///
/// A valid escape is `\u{` then one to six hex digits then `}`, naming a
/// Unicode scalar value: at most U+10FFFF and not a surrogate (U+D800 to
/// U+DFFF), since a `str` holds UTF-8, which has no surrogates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UnicodeEscapeError {
    /// `\u` not followed by `{`, as in `\u41`.
    NoBrace,
    /// `\u{}`: no hex digits.
    Empty,
    /// More than six hex digits, as in `\u{0000041}`.
    TooLong,
    /// A character other than a hex digit or `}` between the braces.
    BadChar(char),
    /// No `}` before the string or its line ends, as in `"\u{41"`.
    Unclosed,
    /// A surrogate, U+D800 to U+DFFF. Holds the value.
    Surrogate(u32),
    /// A value above U+10FFFF, the largest code point. Holds the value.
    TooLarge(u32),
}

impl LexErrorKind {
    /// A short suggestion for fixing this kind of error, if there is one.
    ///
    /// Most hints are fixed text (`Cow::Borrowed`, no allocation). A hint for an
    /// invisible character names its code point, because the caret under it
    /// points at what looks like empty space; that one is built on demand.
    #[must_use]
    pub fn hint(&self) -> Option<Cow<'static, str>> {
        Some(Cow::Borrowed(match self {
            Self::UnexpectedChar { first, .. } => match *first {
                '\u{FEFF}' => {
                    "invisible character U+FEFF (byte order mark), only allowed at the very start of a file"
                }
                c if is_nfd_combining_mark(c) => {
                    "combining mark, the file may be NFD; save it as NFC"
                }
                c if is_invisible(c) => {
                    return Some(Cow::Owned(format!(
                        "invisible character {}; delete it",
                        Cp(c)
                    )));
                }
                '\'' => "strings use double quotes; there are no char literals",
                c if is_superscript(c) => {
                    "superscripts are not part of names; write the operation out, as in `x ** 2`"
                }
                _ => return None,
            },
            Self::InvalidWhitespace { .. } => {
                "only space, tab, CR and LF are whitespace; this often comes from text copied out of a PDF or web page"
            }
            Self::UnterminatedString => "close the string with `\"` on the same line",
            Self::InvalidEscape(_) => r#"valid escapes are \n \t \r \0 \\ \" and \u{…}"#,
            Self::InvalidUnicodeEscape(e) => match e {
                UnicodeEscapeError::NoBrace | UnicodeEscapeError::Empty => {
                    "write the code point in hex between braces, as in `\\u{1F600}`"
                }
                UnicodeEscapeError::TooLong => {
                    "the largest code point, U+10FFFF, needs six digits: `\\u{10FFFF}`"
                }
                UnicodeEscapeError::BadChar(_) => "only hex digits go between the braces",
                UnicodeEscapeError::Unclosed => "close the escape with `}`",
                UnicodeEscapeError::Surrogate(_) => {
                    "a `str` holds UTF-8, which has no surrogates; write the character's own code point"
                }
                UnicodeEscapeError::TooLarge(_) => "code points end at U+10FFFF",
            },
            Self::MissingExponentDigits => "write digits after the exponent, as in `1e-4`",
            Self::TrailingUnderscore => {
                "remove the `_`, or follow it with a digit or a dtype suffix such as `_f32`"
            }
            Self::UnknownSuffix => {
                "valid suffixes: f16 bf16 f32 f64 f8e4m3 f8e5m2 i4 i8 i16 i32 i64 u8 u16 u32 u64"
            }
            Self::IdentAfterNumber => {
                "put a space between the number and the name, or use a dtype suffix such as `_f32`"
            }
            Self::MissingRadixDigits(base) | Self::InvalidDigit { base, .. } => match base {
                16 => "hex digits are 0 to 9 and a to f (or A to F), as in `0x3F`",
                8 => "octal digits are 0 to 7, as in `0o17`",
                _ => "binary digits are 0 and 1, as in `0b1010`",
            },
            Self::RadixNotInteger(base) => match base {
                16 => "it is an integer; convert it, as in `f32(0x3F)`",
                8 => "it is an integer; convert it, as in `f32(0o17)`",
                _ => "it is an integer; convert it, as in `f32(0b1010)`",
            },
            Self::UppercaseRadixPrefix(c) => match c {
                'X' => "write the prefix in lowercase: `0x`",
                'O' => "write the prefix in lowercase: `0o`",
                _ => "write the prefix in lowercase: `0b`",
            },
            Self::UnclosedInterpolation => {
                "close it with `}`; a string can't go inside `{…}`, so bind it to a `let` first, and `{{` is a literal `{`"
            }
            Self::EmptyInterpolation => {
                "put a value between the braces, or write `{{}}` for literal braces"
            }
            Self::LoneCloseBrace => "write `}}` for a literal `}`",
        }))
    }
}

impl fmt::Display for LexErrorKind {
    /// The error message alone, without position or hint.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedChar { first, count } => {
                if *count <= 1 {
                    write!(
                        f,
                        "unexpected character `{}` ({})",
                        Shown(*first),
                        Cp(*first)
                    )
                } else {
                    write!(
                        f,
                        "{count} unexpected characters, starting with `{}` ({})",
                        Shown(*first),
                        Cp(*first)
                    )
                }
            }
            Self::InvalidWhitespace { first, count } => {
                if *count <= 1 {
                    write!(f, "invalid whitespace character {}", Cp(*first))
                } else {
                    write!(
                        f,
                        "{count} invalid whitespace characters, starting with {}",
                        Cp(*first)
                    )
                }
            }
            Self::UnterminatedString => f.write_str("unterminated string literal"),
            Self::InvalidEscape(c) => {
                write!(f, "invalid escape sequence `\\{}`", Shown(*c))
            }
            Self::InvalidUnicodeEscape(e) => match e {
                UnicodeEscapeError::NoBrace => f.write_str("`\\u` must be followed by `{`"),
                UnicodeEscapeError::Empty => f.write_str("empty unicode escape `\\u{}`"),
                UnicodeEscapeError::TooLong => {
                    f.write_str("a unicode escape has at most six hex digits")
                }
                UnicodeEscapeError::BadChar(c) => {
                    write!(f, "invalid character `{}` in a unicode escape", Shown(*c))
                }
                UnicodeEscapeError::Unclosed => f.write_str("unclosed unicode escape"),
                UnicodeEscapeError::Surrogate(v) => {
                    write!(f, "`\\u{{{v:X}}}` is a surrogate, not a character")
                }
                UnicodeEscapeError::TooLarge(v) => {
                    write!(
                        f,
                        "`\\u{{{v:X}}}` is beyond U+10FFFF, the largest code point"
                    )
                }
            },
            Self::MissingExponentDigits => f.write_str("exponent has no digits"),
            Self::TrailingUnderscore => {
                f.write_str("`_` in a number must be followed by a digit or a dtype suffix")
            }
            Self::UnknownSuffix => f.write_str("unknown dtype suffix"),
            Self::IdentAfterNumber => f.write_str("identifier characters directly after a number"),
            Self::MissingRadixDigits(base) => write!(
                f,
                "`{}` has no {} digits after it",
                radix_prefix(*base),
                radix_name(*base)
            ),
            Self::InvalidDigit { base, digit } => {
                write!(f, "`{}` isn't a {} digit", Shown(*digit), radix_name(*base))
            }
            Self::RadixNotInteger(base) => write!(
                f,
                "a {} literal can't have a fraction or a float suffix",
                radix_name(*base)
            ),
            Self::UppercaseRadixPrefix(c) => write!(f, "the prefix `0{c}` must be lowercase"),
            Self::UnclosedInterpolation => f.write_str("this `{` is never closed"),
            Self::EmptyInterpolation => f.write_str("`{}` holds no value"),
            Self::LoneCloseBrace => f.write_str("a `}` alone in an `f\"…\"` string"),
        }
    }
}

/// Formats a char for a message, between backticks: as itself when it is
/// visible, escaped (`\u{301}`, `\t`) when it is a control or invisible char.
///
/// `char::escape_debug` alone would also escape `'`, `"` and `\`, which are
/// perfectly visible: a stray `'` would read as `\'`, and the escape `\'` as `\\'`.
struct Shown(char);

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            c @ ('\'' | '"' | '\\') => write!(f, "{c}"),
            c => write!(f, "{}", c.escape_debug()),
        }
    }
}

/// Formats a char as its code point, `U+00A0`.
struct Cp(char);

impl fmt::Display for Cp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "U+{:04X}", u32::from(self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(kind: LexErrorKind) -> LexError {
        LexError {
            kind,
            span: Span::new(4, 5),
            line: 2,
            col: 3,
        }
    }

    #[test]
    fn display_includes_position_message_and_hint() {
        let e = err(LexErrorKind::InvalidDigit {
            base: 2,
            digit: '2',
        });
        assert_eq!(
            e.to_string(),
            "2:3: `2` isn't a binary digit; help: binary digits are 0 and 1, as in `0b1010`"
        );
        let e = err(LexErrorKind::UppercaseRadixPrefix('X'));
        assert_eq!(
            e.to_string(),
            "2:3: the prefix `0X` must be lowercase; help: write the prefix in lowercase: `0x`"
        );
    }

    #[test]
    fn unexpected_char_messages() {
        let one = LexErrorKind::UnexpectedChar {
            first: '$',
            count: 1,
        };
        assert_eq!(one.to_string(), "unexpected character `$` (U+0024)");
        assert_eq!(one.hint(), None);
        let run = LexErrorKind::UnexpectedChar {
            first: '#',
            count: 3,
        };
        assert_eq!(
            run.to_string(),
            "3 unexpected characters, starting with `#` (U+0023)"
        );
        let sup = LexErrorKind::UnexpectedChar {
            first: '²',
            count: 1,
        };
        assert!(sup.hint().unwrap().contains("x ** 2"));
    }

    #[test]
    fn whitespace_messages() {
        let nbsp = LexErrorKind::InvalidWhitespace {
            first: '\u{A0}',
            count: 1,
        };
        assert_eq!(nbsp.to_string(), "invalid whitespace character U+00A0");
        assert!(nbsp.hint().unwrap().contains("PDF"));
    }

    #[test]
    fn is_a_std_error() {
        let boxed: Box<dyn std::error::Error> = Box::new(err(LexErrorKind::UnterminatedString));
        assert!(boxed.to_string().contains("unterminated string literal"));
    }

    #[test]
    fn every_kind_has_a_message() {
        let kinds = [
            LexErrorKind::UnexpectedChar {
                first: '$',
                count: 1,
            },
            LexErrorKind::InvalidWhitespace {
                first: '\u{2003}',
                count: 2,
            },
            LexErrorKind::UnterminatedString,
            LexErrorKind::InvalidEscape('q'),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::NoBrace),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::Empty),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::TooLong),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::BadChar('g')),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::Unclosed),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::Surrogate(0xD800)),
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::TooLarge(0x11_0000)),
            LexErrorKind::MissingExponentDigits,
            LexErrorKind::TrailingUnderscore,
            LexErrorKind::UnknownSuffix,
            LexErrorKind::IdentAfterNumber,
            LexErrorKind::MissingRadixDigits(16),
            LexErrorKind::InvalidDigit {
                base: 8,
                digit: '9',
            },
            LexErrorKind::RadixNotInteger(2),
            LexErrorKind::UppercaseRadixPrefix('O'),
            LexErrorKind::UnclosedInterpolation,
            LexErrorKind::EmptyInterpolation,
            LexErrorKind::LoneCloseBrace,
        ];
        for kind in kinds {
            assert!(!kind.to_string().is_empty());
            if matches!(kind, LexErrorKind::InvalidUnicodeEscape(_)) {
                assert!(kind.hint().is_some(), "{kind} has no hint");
            }
        }
        assert_eq!(
            LexErrorKind::InvalidUnicodeEscape(UnicodeEscapeError::Surrogate(0xD800)).to_string(),
            "`\\u{D800}` is a surrogate, not a character"
        );
        assert_eq!(
            LexErrorKind::InvalidEscape('q').to_string(),
            "invalid escape sequence `\\q`"
        );
    }
}

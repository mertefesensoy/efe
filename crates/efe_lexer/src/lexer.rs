//! The lexer: a cursor over the source that turns it into tokens and errors.
//!
//! # Progress guarantee
//!
//! Every pass through the main loop either consumes at least one char or emits
//! `Eof` and stops. Trivia skipping consumes or returns, and [`Lexer::scan_token`]
//! always consumes the token's first char before looking at anything else. So
//! lexing finishes in O(n) cursor steps for any input, and never stalls.
//!
//! # Panic freedom
//!
//! The cursor only moves by `char::len_utf8`, so `pos` stays on a char boundary.
//! On top of that, every slice goes through `str::get`, falling back to `""`, and
//! line/column counters saturate instead of overflowing. No input can panic it.

use crate::chars::{is_ident_continue, is_ident_start, is_line_break, is_whitespace};
use crate::{Dtype, LexError, LexErrorKind, LexOutput, Span, Token, TokenKind, UnicodeEscapeError};

/// A saved cursor position: byte offset plus 1-based line and char column.
#[derive(Debug, Clone, Copy)]
struct Mark {
    pos: usize,
    line: u32,
    col: u32,
}

/// The lexer state.
///
/// Contract: [`Lexer::new`] then [`Lexer::run`] once. `run` consumes the lexer and
/// returns every token (ending with exactly one `Eof`) and every error, in source
/// order.
#[derive(Debug)]
pub(crate) struct Lexer<'a> {
    src: &'a str,
    /// Byte offset of the next unread char. Always on a char boundary.
    pos: usize,
    /// 1-based line of the next unread char.
    line: u32,
    /// 1-based column, in chars, of the next unread char.
    col: u32,
    /// Set when a line break is consumed; cleared when a token is pushed. Tokens
    /// never contain line breaks, so this is exactly "a line break lies between
    /// the previous token and the next one".
    newline_pending: bool,
    tokens: Vec<Token<'a>>,
    errors: Vec<LexError>,
}

impl<'a> Lexer<'a> {
    /// Creates a lexer at the start of `src`. A UTF-8 byte order mark at offset 0
    /// is skipped without taking a column, so the first real char is at 1:1.
    pub(crate) fn new(src: &'a str) -> Self {
        let mut lexer = Self::part(src);
        if src.starts_with('\u{FEFF}') {
            lexer.pos = '\u{FEFF}'.len_utf8();
        }
        lexer
    }

    /// Creates a lexer for a part of a file, such as a hole of an `f"…"`. A byte
    /// order mark at its offset 0 isn't at the start of the file, so it is an error.
    pub(crate) fn part(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
            col: 1,
            newline_pending: false,
            tokens: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Lexes the whole source. Never panics.
    pub(crate) fn run(mut self) -> LexOutput<'a> {
        loop {
            self.skip_trivia();
            let start = self.mark();
            let Some(first) = self.peek() else {
                self.push(TokenKind::Eof, start);
                break;
            };
            let kind = self.scan_token(first, start);
            self.push(kind, start);
        }
        LexOutput {
            tokens: self.tokens,
            errors: self.errors,
        }
    }

    // ----- Cursor helpers -----

    /// The unread rest of the source.
    fn rest(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or("")
    }

    /// The source between two byte offsets, or `""` if they are not valid.
    fn slice(&self, start: usize, end: usize) -> &'a str {
        self.src.get(start..end).unwrap_or("")
    }

    /// The next unread char, without consuming it.
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// The char after the next one, without consuming anything.
    fn peek_next(&self) -> Option<char> {
        self.peek_nth(1)
    }

    /// The char `n` positions ahead (`peek_nth(0) == peek()`), without consuming.
    fn peek_nth(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    /// Consumes one char and updates line and column.
    ///
    /// Line breaks: `\n` ends a line; `\r` ends a line unless a `\n` follows, so
    /// `\r\n` counts once (at its `\n`) and a lone `\r` counts on its own.
    fn advance(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        let ends_line = c == '\n' || (c == '\r' && self.peek() != Some('\n'));
        if ends_line {
            self.line = self.line.saturating_add(1);
            self.col = 1;
            self.newline_pending = true;
        } else {
            self.col = self.col.saturating_add(1);
        }
        Some(c)
    }

    /// Consumes chars while `pred` holds and returns the consumed text.
    fn eat_while(&mut self, mut pred: impl FnMut(char) -> bool) -> &'a str {
        let start = self.pos;
        while self.peek().is_some_and(&mut pred) {
            self.advance();
        }
        self.slice(start, self.pos)
    }

    fn mark(&self) -> Mark {
        Mark {
            pos: self.pos,
            line: self.line,
            col: self.col,
        }
    }

    /// Pushes a token spanning from `start` to the cursor.
    fn push(&mut self, kind: TokenKind<'a>, start: Mark) {
        self.tokens.push(Token {
            kind,
            span: Span::new(start.pos, self.pos),
            line: start.line,
            col: start.col,
            preceded_by_newline: self.newline_pending,
        });
        self.newline_pending = false;
    }

    /// Builds an error spanning from `start` to the cursor.
    fn error_at(&self, kind: LexErrorKind, start: Mark) -> LexError {
        LexError {
            kind,
            span: Span::new(start.pos, self.pos),
            line: start.line,
            col: start.col,
        }
    }

    /// Records an error spanning from `start` to the cursor.
    fn error(&mut self, kind: LexErrorKind, start: Mark) {
        let err = self.error_at(kind, start);
        self.errors.push(err);
    }

    // ----- Trivia -----

    /// True if the cursor is at a doc comment: exactly three slashes. Four or more
    /// slashes make a regular comment.
    fn at_doc_comment(&self) -> bool {
        let rest = self.rest();
        rest.starts_with("///") && !rest.starts_with("////")
    }

    /// Skips whitespace and regular `//` comments. Stops before a doc comment,
    /// which is a token. The line break ending a comment is left for the next
    /// iteration, where it counts toward `preceded_by_newline`.
    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(c) if is_whitespace(c) => {
                    self.advance();
                }
                Some('/') if self.peek_next() == Some('/') && !self.at_doc_comment() => {
                    self.eat_while(|c| !is_line_break(c));
                }
                _ => return,
            }
        }
    }

    // ----- Tokens -----

    /// Scans one token whose first char is `first` (not yet consumed). Always
    /// consumes at least that char.
    fn scan_token(&mut self, first: char, start: Mark) -> TokenKind<'a> {
        if self.at_doc_comment() {
            self.advance();
            self.advance();
            self.advance();
            return TokenKind::DocComment(self.eat_while(|c| !is_line_break(c)));
        }
        self.advance();
        match first {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semi,
            '+' => TokenKind::Plus,
            '%' => TokenKind::Percent,
            '@' => TokenKind::At,
            // `//` never reaches here: skip_trivia took comments, and doc comments
            // were handled above.
            '/' => TokenKind::Slash,
            '-' => self.pick('>', TokenKind::Arrow, TokenKind::Minus),
            '*' => self.pick('*', TokenKind::StarStar, TokenKind::Star),
            '=' => match self.peek() {
                Some('=') => self.take(TokenKind::EqEq),
                Some('>') => self.take(TokenKind::FatArrow),
                _ => TokenKind::Eq,
            },
            '!' => self.pick('=', TokenKind::BangEq, TokenKind::Bang),
            '<' => match self.peek() {
                Some('=') => self.take(TokenKind::LtEq),
                Some('<') => self.take(TokenKind::LtLt),
                _ => TokenKind::Lt,
            },
            '>' => match self.peek() {
                Some('=') => self.take(TokenKind::GtEq),
                Some('>') => self.take(TokenKind::GtGt),
                _ => TokenKind::Gt,
            },
            '^' => TokenKind::Caret,
            '.' => match self.peek() {
                Some('.') => self.take(TokenKind::DotDot),
                Some('*') => self.take(TokenKind::DotStar),
                _ => TokenKind::Dot,
            },
            // Maximal munch: `||` and `|>` before `|`, `&&` before `&`
            // (decision 107), so `a | |> f` is `a`, `|`, `|>`, `f`.
            '|' => match self.peek() {
                Some('|') => self.take(TokenKind::PipePipe),
                Some('>') => self.take(TokenKind::PipeGt),
                _ => TokenKind::Pipe,
            },
            '&' => self.pick('&', TokenKind::AmpAmp, TokenKind::Amp),
            '"' => self.scan_string(start),
            c if c.is_ascii_digit() => self.scan_number(start),
            c if is_ident_start(c) => self.scan_ident(start),
            c => self.scan_invalid_run(c, start),
        }
    }

    /// Maximal munch for two-char operators: if the next char is `second`, consume
    /// it and return `long`; otherwise return `short`.
    fn pick(&mut self, second: char, long: TokenKind<'a>, short: TokenKind<'a>) -> TokenKind<'a> {
        if self.peek() == Some(second) {
            self.take(long)
        } else {
            short
        }
    }

    /// Consumes one more char and returns `kind`.
    fn take(&mut self, kind: TokenKind<'a>) -> TokenKind<'a> {
        self.advance();
        kind
    }

    /// Records an error from `start` to the cursor and returns `Error`.
    fn fail(&mut self, kind: LexErrorKind, start: Mark) -> TokenKind<'a> {
        self.error(kind, start);
        TokenKind::Error
    }

    /// Identifier or keyword, or an `f"…"` string. The first char is
    /// consumed.
    fn scan_ident(&mut self, start: Mark) -> TokenKind<'a> {
        self.eat_while(is_ident_continue);
        let text = self.slice(start.pos, self.pos);
        if text == "f" && self.peek() == Some('"') {
            return self.scan_fstring(start);
        }
        TokenKind::keyword(text).unwrap_or(TokenKind::Ident(text))
    }

    /// A run of chars that cannot start a token. The first char is consumed.
    ///
    /// The run continues while chars stay invalid and stay in the same class:
    /// non-ASCII whitespace and other invalid chars form separate runs so each
    /// gets the right message. Every valid token start ends a run.
    fn scan_invalid_run(&mut self, first: char, start: Mark) -> TokenKind<'a> {
        let whitespace_run = first.is_whitespace();
        let mut count: u32 = 1;
        while let Some(c) = self.peek() {
            if starts_token(c) || is_whitespace(c) || c.is_whitespace() != whitespace_run {
                break;
            }
            self.advance();
            count = count.saturating_add(1);
        }
        let kind = if whitespace_run {
            LexErrorKind::InvalidWhitespace { first, count }
        } else {
            LexErrorKind::UnexpectedChar { first, count }
        };
        self.fail(kind, start)
    }

    /// A string literal. The opening quote is consumed.
    ///
    /// Strings are single-line. On a bad escape, scanning continues to the closing
    /// quote: the whole literal becomes one `Error` token, with one narrow error per
    /// bad escape. Without a closing quote before the line break or end of input,
    /// the literal so far becomes an `Error` token and lexing resumes at the line
    /// break, on the next line.
    fn scan_string(&mut self, start: Mark) -> TokenKind<'a> {
        let content_start = self.pos;
        let first_error = self.errors.len();
        let mut bad_escape = false;
        loop {
            match self.peek() {
                None | Some('\n' | '\r') => {
                    // Keep errors in source order: the unterminated-string error
                    // starts at the opening quote, before any escape errors.
                    let err = self.error_at(LexErrorKind::UnterminatedString, start);
                    self.errors.insert(first_error, err);
                    return TokenKind::Error;
                }
                Some('"') => {
                    let raw = self.slice(content_start, self.pos);
                    self.advance();
                    return if bad_escape {
                        TokenKind::Error
                    } else {
                        TokenKind::Str(raw)
                    };
                }
                Some('\\') => {
                    let escape_start = self.mark();
                    self.advance();
                    match self.peek() {
                        Some('n' | 't' | 'r' | '0' | '\\' | '"') => {
                            self.advance();
                        }
                        Some('u') => {
                            self.advance();
                            if let Some(problem) = self.scan_unicode_escape() {
                                self.error(
                                    LexErrorKind::InvalidUnicodeEscape(problem),
                                    escape_start,
                                );
                                bad_escape = true;
                            }
                        }
                        // A backslash right before the end of the line escapes
                        // nothing; the next iteration reports the open string.
                        None | Some('\n' | '\r') => {}
                        Some(other) => {
                            self.advance();
                            self.error(LexErrorKind::InvalidEscape(other), escape_start);
                            bad_escape = true;
                        }
                    }
                }
                Some(_) => {
                    self.advance();
                }
            }
        }
    }

    /// An `f"…"` string (decisions 110 and 112); `f` is consumed and the
    /// cursor is on the quote. Text is scanned as in a string (the same
    /// escapes), with `{{` and `}}` for literal braces; each `{` opens a hole
    /// (`scan_hole`). As for a string, one line at most, and on any problem
    /// the whole literal becomes one `Error` token with one error per
    /// problem. [`crate::fstr_parts`] splits a clean one the same way.
    fn scan_fstring(&mut self, start: Mark) -> TokenKind<'a> {
        self.advance(); // "
        let content_start = self.pos;
        let first_error = self.errors.len();
        let mut bad = false;
        loop {
            match self.peek() {
                None | Some('\n' | '\r') => {
                    let err = self.error_at(LexErrorKind::UnterminatedString, start);
                    self.errors.insert(first_error, err);
                    return TokenKind::Error;
                }
                Some('"') => {
                    let raw = self.slice(content_start, self.pos);
                    self.advance();
                    return if bad {
                        TokenKind::Error
                    } else {
                        TokenKind::FStr(raw)
                    };
                }
                Some('\\') => bad |= !self.scan_escape(),
                Some('{') if self.peek_next() == Some('{') => {
                    self.advance();
                    self.advance();
                }
                Some('}') if self.peek_next() == Some('}') => {
                    self.advance();
                    self.advance();
                }
                Some('}') => {
                    let at = self.mark();
                    self.advance();
                    self.error(LexErrorKind::LoneCloseBrace, at);
                    bad = true;
                }
                Some('{') => bad |= !self.scan_hole(),
                Some(_) => {
                    self.advance();
                }
            }
        }
    }

    /// One escape in a string's text; the cursor is on the backslash. False
    /// if it was reported as bad.
    fn scan_escape(&mut self) -> bool {
        let escape_start = self.mark();
        self.advance();
        match self.peek() {
            Some('n' | 't' | 'r' | '0' | '\\' | '"') => {
                self.advance();
                true
            }
            Some('u') => {
                self.advance();
                match self.scan_unicode_escape() {
                    Some(problem) => {
                        self.error(LexErrorKind::InvalidUnicodeEscape(problem), escape_start);
                        false
                    }
                    None => true,
                }
            }
            // A backslash right before the end of the line escapes nothing;
            // the caller reports the open string.
            None | Some('\n' | '\r') => true,
            Some(other) => {
                self.advance();
                self.error(LexErrorKind::InvalidEscape(other), escape_start);
                false
            }
        }
    }

    /// A `{…}` hole of an `f"…"` string; the cursor is on the `{`. The hole
    /// ends at the `}` that closes it, counting `(`, `[` and `{` inside, and
    /// its first `:` outside any of those starts the format spec, which runs
    /// to the `}` (decision 112). A `"` or a line break ends the string, so
    /// the hole is unclosed: a string can't go inside one. The expression's
    /// own lexer errors are reported where they are. False on any problem.
    fn scan_hole(&mut self) -> bool {
        let open = self.mark();
        self.advance(); // {
        let expr_start = self.mark();
        let mut depth: u32 = 0;
        let mut expr_end = None;
        loop {
            match self.peek() {
                None | Some('\n' | '\r' | '"') => {
                    let err = LexError {
                        kind: LexErrorKind::UnclosedInterpolation,
                        span: Span::new(open.pos, open.pos + 1),
                        line: open.line,
                        col: open.col,
                    };
                    self.errors.push(err);
                    return false;
                }
                Some('}') if depth == 0 || expr_end.is_some() => {
                    let end = expr_end.unwrap_or(self.pos);
                    self.advance();
                    return self.check_hole(open, expr_start, end);
                }
                // In the spec, only `}` matters.
                Some(_) if expr_end.is_some() => {
                    self.advance();
                }
                Some(':') if depth == 0 => {
                    expr_end = Some(self.pos);
                    self.advance();
                }
                Some('(' | '[' | '{') => {
                    depth += 1;
                    self.advance();
                }
                Some(')' | ']' | '}') => {
                    depth = depth.saturating_sub(1);
                    self.advance();
                }
                Some(_) => {
                    self.advance();
                }
            }
        }
    }

    /// The expression of a closed hole, from `expr_start` to `end`: an error
    /// if it is empty or holds only a comment, and its own lexer errors, placed in the source.
    fn check_hole(&mut self, open: Mark, expr_start: Mark, end: usize) -> bool {
        let text = self.slice(expr_start.pos, end);
        if text.trim().is_empty() {
            self.error(LexErrorKind::EmptyInterpolation, open);
            return false;
        }
        let inner = crate::lex_part(text);
        // Only a comment, as in `{// x}`: there is no token but the end.
        if inner.errors.is_empty() && inner.tokens.len() <= 1 {
            self.error(LexErrorKind::EmptyInterpolation, open);
            return false;
        }
        let mut ok = true;
        for e in inner.errors {
            ok = false;
            self.errors.push(LexError {
                kind: e.kind,
                span: Span::new(e.span.start + expr_start.pos, e.span.end + expr_start.pos),
                line: expr_start.line,
                col: expr_start.col + e.col - 1,
            });
        }
        ok
    }

    /// The rest of a `\u{…}` escape, after its `\u`; `None` if it names a
    /// character. On a problem it stops where the problem is: before a quote
    /// or line break (which end the string), after any other wrong char. The
    /// rest of the string is then scanned as usual.
    fn scan_unicode_escape(&mut self) -> Option<UnicodeEscapeError> {
        if self.peek() != Some('{') {
            return Some(UnicodeEscapeError::NoBrace);
        }
        self.advance();
        let mut value: u32 = 0;
        let mut digits: u32 = 0;
        loop {
            match self.peek() {
                Some('}') => {
                    self.advance();
                    break;
                }
                Some(c) if c.is_ascii_hexdigit() => {
                    self.advance();
                    digits = digits.saturating_add(1);
                    if digits <= 6 {
                        value = value * 16 + c.to_digit(16).unwrap_or(0);
                    }
                }
                None | Some('"' | '\n' | '\r') => return Some(UnicodeEscapeError::Unclosed),
                Some(c) => {
                    self.advance();
                    return Some(UnicodeEscapeError::BadChar(c));
                }
            }
        }
        match (digits, value) {
            (0, _) => Some(UnicodeEscapeError::Empty),
            (7.., _) => Some(UnicodeEscapeError::TooLong),
            (_, 0xD800..=0xDFFF) => Some(UnicodeEscapeError::Surrogate(value)),
            (_, 0x11_0000..) => Some(UnicodeEscapeError::TooLarge(value)),
            _ => None,
        }
    }

    /// A number literal. The first digit is consumed.
    ///
    /// Grammar (with `D` = a digit run, see [`Lexer::eat_digit_run`]):
    ///
    /// ```text
    /// number   = D [ "." D ] [ exponent ] [ "_" suffix ]
    /// exponent = ("e" | "E") [ "+" | "-" ] D
    /// ```
    ///
    /// `.` joins the number only if a digit follows it, so `0..10`, `1.*x` and
    /// `1.foo` start with an `Int`. If anything goes wrong, the rest of the
    /// identifier-like run glued to the number is swallowed too, and the whole run
    /// becomes one `Error` token with one error.
    fn scan_number(&mut self, start: Mark) -> TokenKind<'a> {
        // `0x`, `0o`, `0b` (decision 116). A leading zero alone stays
        // decimal: `017` is seventeen, as in Rust.
        if self.slice(start.pos, self.pos) == "0" {
            match self.peek() {
                Some('x') => return self.scan_radix(start, 16),
                Some('o') => return self.scan_radix(start, 8),
                Some('b') => return self.scan_radix(start, 2),
                Some(c @ ('X' | 'O' | 'B')) => {
                    self.eat_while(is_ident_continue);
                    return self.fail(LexErrorKind::UppercaseRadixPrefix(c), start);
                }
                _ => {}
            }
        }
        self.eat_digit_run();
        let mut is_float = false;
        let mut problem = None;

        if self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            self.advance();
            self.eat_digit_run();
            is_float = true;
        }

        if matches!(self.peek(), Some('e' | 'E')) {
            let after_e = self.peek_next();
            let has_sign = matches!(after_e, Some('+' | '-'));
            let first_digit = if has_sign { self.peek_nth(2) } else { after_e };
            if first_digit.is_some_and(|c| c.is_ascii_digit()) {
                self.advance(); // e
                if has_sign {
                    self.advance();
                }
                self.eat_digit_run();
                is_float = true;
            } else if has_sign || !after_e.is_some_and(is_ident_continue) {
                // `1e`, `1e+`, `1e-x`, `1e)`: an exponent was started but has no digits.
                self.advance(); // e
                if has_sign {
                    self.advance();
                }
                problem = Some(LexErrorKind::MissingExponentDigits);
            }
            // Otherwise, as in `2else`, the `e` begins glued identifier chars,
            // which the check at the end reports.
        }

        let digits_end = self.pos;
        let mut suffix = None;
        if problem.is_none() && self.peek() == Some('_') {
            // An `_` followed by a digit was already taken as a separator.
            if self.peek_next().is_some_and(is_suffix_start) {
                self.advance(); // _
                let name = self.eat_while(is_ident_continue);
                match Dtype::from_suffix(name) {
                    Some(dtype) => suffix = Some(dtype),
                    None => problem = Some(LexErrorKind::UnknownSuffix),
                }
            } else {
                self.advance(); // _
                problem = Some(LexErrorKind::TrailingUnderscore);
            }
        }

        if self.peek().is_some_and(is_ident_continue) {
            self.eat_while(is_ident_continue);
            problem.get_or_insert(LexErrorKind::IdentAfterNumber);
        }

        if let Some(kind) = problem {
            return self.fail(kind, start);
        }
        let digits = self.slice(start.pos, digits_end);
        if is_float {
            TokenKind::Float { digits, suffix }
        } else {
            TokenKind::Int { digits, suffix }
        }
    }

    /// A hex, octal or binary literal; `0` is consumed and the cursor is on
    /// the prefix letter.
    ///
    /// ```text
    /// radix  = "0" ("x" | "o" | "b") R { ["_"] R } [ "_" int-suffix ]
    /// ```
    ///
    /// with `R` a digit of the base. An `_` followed by a whole dtype
    /// suffix that ends the literal is the suffix, even in hex, where `f32`
    /// would otherwise read as digits: an integer suffix is kept, a float
    /// one is an error (`0x1_f32`). Otherwise an `_` is a separator when a
    /// digit of the base follows it. Like a decimal literal, the whole
    /// glued run becomes one `Error` token on any problem.
    fn scan_radix(&mut self, start: Mark, base: u32) -> TokenKind<'a> {
        self.advance(); // x, o or b
        match self.peek() {
            Some(c) if c.is_digit(base) => {}
            Some(c) if c.is_ascii_alphanumeric() => {
                self.eat_while(is_ident_continue);
                return self.fail(LexErrorKind::InvalidDigit { base, digit: c }, start);
            }
            _ => {
                self.eat_while(is_ident_continue);
                return self.fail(LexErrorKind::MissingRadixDigits(base), start);
            }
        }
        let mut problem = None;
        let mut suffix = None;
        let mut digits_end;
        loop {
            digits_end = self.pos;
            match self.peek() {
                Some(c) if c.is_digit(base) => {
                    self.advance();
                }
                Some('_') => {
                    // A suffix is at most 6 chars (`f8e4m3`); 7 are read so a
                    // longer run is never one. Bounded, so a literal with many
                    // separators stays linear.
                    let word: String = self
                        .rest()
                        .chars()
                        .skip(1)
                        .take(7)
                        .take_while(|&c| is_ident_continue(c))
                        .collect();
                    if let Some(d) = Dtype::from_suffix(&word) {
                        self.advance(); // _
                        self.eat_while(is_ident_continue);
                        if d.is_float() {
                            problem = Some(LexErrorKind::RadixNotInteger(base));
                        } else {
                            suffix = Some(d);
                        }
                        break;
                    }
                    match self.peek_next() {
                        Some(c) if c.is_digit(base) => {
                            self.advance(); // a separator
                        }
                        Some(c) if is_suffix_start(c) => {
                            self.advance();
                            self.eat_while(is_ident_continue);
                            problem = Some(LexErrorKind::UnknownSuffix);
                            break;
                        }
                        _ => {
                            self.advance();
                            problem = Some(LexErrorKind::TrailingUnderscore);
                            break;
                        }
                    }
                }
                Some('.') if self.peek_next().is_some_and(|c| c.is_ascii_digit()) => {
                    self.advance();
                    self.eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
                    problem = Some(LexErrorKind::RadixNotInteger(base));
                    break;
                }
                _ => break,
            }
        }
        if let Some(c) = self.peek().filter(|&c| is_ident_continue(c)) {
            self.eat_while(is_ident_continue);
            problem.get_or_insert(if suffix.is_none() && c.is_ascii_alphanumeric() {
                LexErrorKind::InvalidDigit { base, digit: c }
            } else {
                LexErrorKind::IdentAfterNumber
            });
        }
        if let Some(kind) = problem {
            return self.fail(kind, start);
        }
        TokenKind::Int {
            digits: self.slice(start.pos, digits_end),
            suffix,
        }
    }

    /// Consumes digits and `_` separators. An `_` counts as a separator only when
    /// a digit follows it; any other `_` is left for the suffix logic. Called with
    /// the cursor on or just after a digit.
    fn eat_digit_run(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_ascii_digit() => {
                    self.advance();
                }
                Some('_') if self.peek_next().is_some_and(|c| c.is_ascii_digit()) => {
                    self.advance();
                    self.advance();
                }
                _ => return,
            }
        }
    }
}

/// Can `c` begin a token? Used to end invalid-char runs.
fn starts_token(c: char) -> bool {
    matches!(
        c,
        '(' | ')'
            | '{'
            | '}'
            | '['
            | ']'
            | ','
            | ':'
            | ';'
            | '+'
            | '-'
            | '*'
            | '/'
            | '%'
            | '@'
            | '='
            | '!'
            | '<'
            | '>'
            | '.'
            | '|'
            | '&'
            | '^'
            | '"'
    ) || c.is_ascii_digit()
        || is_ident_start(c)
}

/// Can `c` follow `_` to begin a dtype suffix? Letters only: not `_`, `∇` or `∂`.
fn is_suffix_start(c: char) -> bool {
    c.is_alphabetic() && is_ident_start(c)
}

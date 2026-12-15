# efe_lexer

The lexer for the language: a new systems programming language for building AI
systems (LLMs, ML models, neural networks). The language's public name is not
decided yet. Source files use the `.efe` extension, and the toolchain is called
`efe`: crates are named `efe_*`, and a future CLI will be `efe`.

This repository holds the first stage of that toolchain. It turns `.efe` source
text into tokens.

- **Pure Rust, `std` only.** It has no dependencies, not even dev-dependencies.
- **Safe.** The crate is `#![forbid(unsafe_code)]`.
- **Zero-copy.** Identifiers, literals and doc comments are `&str` slices of the
  source, so nothing allocates per token.
- **Never panics.** That holds on any input, and a deterministic fuzz test checks it.
- **Recovers from errors.** One pass reports every problem, and each bad region
  shows up as an `Error` token, so a parser can carry on.

## Quick start

```sh
cargo build
cargo test
cargo run --example dump -- examples/attention.efe
```

The `dump` example prints each token on its own line (`line:col`, kind, lexeme,
newline flag), then renders every error with a caret line. It exits with 0 for a
clean file, 1 if there were lexing errors, and 2 if it could not read the file.

```text
error: unexpected `|`
 --> 2:11
  |
2 | let y = a | b & c;
  |           ^
  = help: did you mean || or |>?
```

## API

```rust
use efe_lexer::{lex, tokenize, render_error, unescape, TokenKind};

let src = "let y = x @ W₁ |> relu;";
let out = lex(src);                    // LexOutput { tokens, errors }
for err in &out.errors {
    eprint!("{}", render_error(src, err));
}
assert_eq!(out.tokens[0].kind, TokenKind::Let);
assert_eq!(&src[out.tokens[1].span], "y");

let tokens = tokenize(src);            // Ok(tokens) only if there were no errors
```

| Item | What it is |
|------|------------|
| `lex(src) -> LexOutput` | Every token (ending with `Eof`) and every error, in one pass. Never panics. |
| `tokenize(src) -> Result<Vec<Token>, Vec<LexError>>` | A thin wrapper over `lex`: `Ok` only when there are no errors. |
| `Token<'a>` | `kind`, `span`, `line`, `col`, `preceded_by_newline`. `Copy`, 56 bytes on 64-bit targets. |
| `TokenKind<'a>` | The token variants listed below. Literal payloads borrow the source. |
| `Span { start, end }` | Half-open byte offsets on char boundaries. `&src[span]` works when `src: &str`. |
| `Dtype` | The 15 numeric suffixes. |
| `LexError` | `kind`, `span`, `line`, `col`. Implements `Display` and `std::error::Error`. Owns no heap data. `hint()` returns `Option<Cow<'static, str>>`, which allocates only for hints that name a code point. |
| `render_error(src, &err) -> String` | The source line with `^^^` under the span, plus a help line. |
| `unescape(raw) -> Cow<str>` | Processes a string payload's escapes. Stays `Borrowed` when there is no backslash. |

## Token reference

### Keywords

Keywords are ASCII and must match exactly: `Fn` and `layers` are identifiers.

| Keyword | Kind | | Keyword | Kind |
|---------|------|-|---------|------|
| `fn` | `Fn` | | `if` | `If` |
| `let` | `Let` | | `else` | `Else` |
| `mut` | `Mut` | | `for` | `For` |
| `tensor` | `Tensor` | | `while` | `While` |
| `grad` | `Grad` | | `return` | `Return` |
| `layer` | `Layer` | | `true` | `True` |
| | | | `false` | `False` |

### Operators

| Spelling | Kind | Meaning |
|----------|------|---------|
| `+` | `Plus` | addition |
| `-` | `Minus` | subtraction, negation |
| `*` | `Star` | multiplication |
| `/` | `Slash` | division |
| `%` | `Percent` | remainder |
| `@` | `At` | matrix multiplication |
| `**` | `StarStar` | power |
| `.*` | `DotStar` | elementwise multiplication |
| `\|>` | `PipeGt` | pipe a value through layers |
| `=` | `Eq` | assignment |
| `==` | `EqEq` | equal |
| `!=` | `BangEq` | not equal |
| `<` | `Lt` | less than |
| `>` | `Gt` | greater than |
| `<=` | `LtEq` | less than or equal |
| `>=` | `GtEq` | greater than or equal |
| `!` | `Bang` | logical not |
| `&&` | `AmpAmp` | logical and |
| `\|\|` | `PipePipe` | logical or |
| `->` | `Arrow` | return type |
| `..` | `DotDot` | range |

### Delimiters

| Spelling | Kind | | Spelling | Kind |
|----------|------|-|----------|------|
| `(` | `LParen` | | `,` | `Comma` |
| `)` | `RParen` | | `:` | `Colon` |
| `{` | `LBrace` | | `;` | `Semi` |
| `}` | `RBrace` | | `.` | `Dot` |
| `[` | `LBracket` | | | |
| `]` | `RBracket` | | | |

### Literals and other tokens

| Kind | Example | Payload |
|------|---------|---------|
| `Ident(&str)` | `x`, `θ`, `∇loss`, `W₁`, `xᵢ` | the name |
| `Int { digits, suffix }` | `42`, `1_000`, `8_i4` | digits as written (with `_`), optional `Dtype` |
| `Float { digits, suffix }` | `0.5`, `1e-4`, `2.5e-3_bf16` | literal as written without the suffix, optional `Dtype` |
| `Str(&str)` | `"a\tb"` | raw text between the quotes, escapes not processed |
| `DocComment(&str)` | `/// Shapes: [seq, d]` | text after `///`, leading space kept |
| `Error` | | marks source that could not be lexed; a `LexError` says why |
| `Eof` | | always last, span `len..len` |

### Dtype suffixes

An `_` followed by one of the following:

`f16` `bf16` `f32` `f64` `f8e4m3` `f8e5m2` `i4` `i8` `i16` `i32` `i64` `u8` `u16` `u32` `u64`

Examples: `1e-4_f16`, `0.5_bf16`, `8_i4`, `1_000_f32`.

## Lexing rules

### Whitespace and line breaks

- Only four characters are whitespace: space, tab, `\n` and `\r`. A UTF-8 byte
  order mark is also allowed at byte offset 0, where it is skipped and takes no
  column.
- Line breaks are `\n`, `\r\n` (which counts once), and a lone `\r`.
- Any other Unicode whitespace between tokens is an error, such as NBSP
  (U+00A0), EM SPACE (U+2003), vertical tab or form feed. This catches code
  pasted from PDFs and web pages. Inside strings and comments, these characters
  are ordinary content.
- A byte order mark anywhere other than offset 0 is an error.

### Positions

- **Spans** are half-open byte ranges into the source, always on char
  boundaries.
- **`line` and `col`** are 1-based and point at the token's first char.
  Columns count Unicode scalar values (`char`s), not bytes, so `θ` and `🦀` each
  take one column. A tab takes one column.
- **`preceded_by_newline`** is true if at least one line break lies between the
  end of the previous token (or the start of the file) and this token, including
  the line break that ends a skipped comment. Both newline-sensitive and
  brace-only block syntax stay possible; that choice is not made yet.

### Comments

- `//` runs to the end of the line and is skipped.
- Exactly `///` produces a `DocComment` token. It holds the text after the
  slashes, up to but not including the line break, so the `\r` of `\r\n` is
  excluded. The token's span covers the `///` as well.
- Four or more slashes make a regular comment.
- There are no block comments in v1: `/*` lexes as `/` then `*`.

### Identifiers

- **Start:** `_`, any `char::is_alphabetic` character, or the math symbols
  `∇` (U+2207) and `∂` (U+2202). Both are category Sm, so `is_alphabetic`
  rejects them; they are added so gradients read naturally.
- **Continue:** any start character, plus ASCII digits, subscript digits
  `₀`–`₉` (U+2080–U+2089), and subscript letters such as `ᵢ`, `ₐ` and `ⱼ`.
- **Superscripts are never identifier characters.** That covers digits like
  `²` and letters like `ⁿ`, `ᵀ` and `ⁱ`. So `x²`, `xⁿ` and `Aᵀ` lex as a name
  followed by an error, instead of silently becoming names. Subscript letters
  can only continue a name, never start one.
- **Keywords** are matched exactly, after the whole identifier has been read.

Approximations, stated plainly:

- **No Unicode tables.** These rules approximate
  [UAX #31](https://www.unicode.org/reports/tr31/) (`XID_Start` /
  `XID_Continue`), with `char::is_alphabetic` from `std` standing in for the
  real properties.
- **Combining marks** (Mn/Mc) are not accepted after a letter unless
  `is_alphabetic` happens to include them. So decomposed `é` (`e` + U+0301)
  splits into `e` and an error, while precomposed `é` (U+00E9) works. Digits
  from other scripts are not identifier characters either.
- **Decomposed (NFD) text.** PDF copy-paste and macOS file names can store a
  letter as base plus mark, such as `ş` = `s` + U+0327. Normal typing gives the
  single precomposed character, so `ŞİMDİ` typed normally is one identifier. In
  NFD text, each mark is an error with the hint "combining mark, the file may
  be NFD; save it as NFC".
  - The hint applies to the 43 combining marks that appear in Unicode's
    canonical decompositions and that `is_alphabetic` rejects.
  - The 73 decomposition marks it accepts, mostly Indic vowel signs, lex
    silently as part of a name. In those scripts, NFD and NFC spellings are
    different identifiers.
- **The superscript and subscript letter lists were generated.** They hold the
  characters that Unicode 15.0 tags `<super>` or `<sub>` and that Rust 1.95's
  `is_alphabetic` accepts. Letters added in later Unicode versions are not
  covered.
- **No NFC normalization.** Two names that look the same can be different
  identifiers.
- **No confusable detection.** For example, Latin `a` and Cyrillic `а` are
  different names.

### Numbers

- **Integers** are `[0-9]` followed by digits and `_` separators. An `_`
  followed by a digit is a separator. An `_` followed by a letter starts a
  dtype suffix. Any other `_` is an error, as in `1_`, `1__000` and `1_+2`. The
  same separator rule applies to the fraction and exponent digits of floats.
- **Floats** are `digits.digits` with an optional exponent, or `digits`
  followed by an exponent. An exponent is `[eE][+-]?digits`, and an exponent
  with no digits (`1e`, `1e+`) is an error.
- **A `.` joins a number only when a digit follows it.** So `1.` followed by a
  non-digit lexes as `Int` then `.`:

  | Source | Tokens |
  |--------|--------|
  | `0..10` | `Int .. Int` |
  | `1.*x` | `Int .* Ident` |
  | `t.T` | `Ident . Ident` |
  | `.5` | `Dot Int` (there are no leading-dot floats) |

- **Negative numbers** are the `-` operator followed by a literal. The lexer
  never produces negative literals.
- **Suffixes** are stored as a `Dtype` on the literal, separate from the digit
  slice. The lexer does not check that a suffix fits its literal, so `3_f32` is
  an `Int` with suffix `F32`. It also never computes the value, so there are no
  overflow checks at this stage.
- **One error per bad run.** An unknown suffix (`3_f128`), or identifier
  characters glued directly onto a number (`3abc`, `0x1F`, `2else`), is one
  error covering the whole run.
- **Known quirk, shared with Rust:** `x.0.1` lexes as `x`, `.`, `0.1`. A parser
  that wants tuple indexing has to split the float.

### Strings

- `"..."` on a single line. The payload is the raw slice between the quotes,
  with escapes not processed. `unescape` processes them.
- The valid escapes are `\n`, `\t`, `\r`, `\0`, `\\` and `\"`.
- **Bad escapes.** Any other escape is an error, but lexing continues to the
  closing quote. The whole literal then becomes one `Error` token, and each bad
  escape gets its own error, pointing at just the two-character escape.
- **Unterminated strings.** A string still open at the end of its line or of
  the file is an error. The text so far becomes an `Error` token, and lexing
  resumes on the next line. A backslash right before the line break escapes
  nothing.

### Operators: maximal munch

The longest operator wins:

| Source | Tokens |
|--------|--------|
| `...` | `..` then `.` |
| `!=` | `!=` (not `!` then `=`) |
| `\|\|>` | `\|\|` then `>` |
| `**` | `**` (not two `*`) |
| `&&&` | `&&` then a lone-`&` error |

### Errors and recovery

- **No panics, no early exit.** Lexing never panics, continues after every
  error, and collects all errors in one pass, in source order.
- **Every problem is visible twice.** It pushes a `LexError` and is also
  covered by an `Error` token, so the parser can see something was there. Every
  error lies inside an `Error` token, and every `Error` token holds at least
  one error.
- **Runs.** A run of consecutive invalid characters is one error, not one per
  character. Non-ASCII whitespace and other invalid characters form separate
  runs, so each gets the right message. A lone `|` or `&` is always its own
  error.

| Error | Example | Hint |
|-------|---------|------|
| `UnexpectedChar` | `$`, `#?`, `²`, `🦀`, `a` U+200B `b` | depends on the first character: a combining mark gets the NFD hint, an invisible character (zero-width, bidi control, mid-file BOM, control) is named by code point, plus hints for superscripts and `'` |
| `InvalidWhitespace` | NBSP, U+2003 | only space, tab, CR and LF are whitespace |
| `LonePipe` | `a \| b` | did you mean \|\| or \|>? |
| `LoneAmpersand` | `a & b` | did you mean &&? |
| `UnterminatedString` | `"abc` + end of line | close the string on the same line |
| `InvalidEscape(c)` | `"\q"` | the list of valid escapes |
| `MissingExponentDigits` | `1e`, `1e+` | write digits after the exponent |
| `TrailingUnderscore` | `1_`, `1__0` | remove the `_` or add a digit or suffix |
| `UnknownSuffix` | `3_f128` | the list of valid suffixes |
| `IdentAfterNumber` | `3abc`, `0x1F` | add a space or use a suffix |

## Out of scope for v1

The following are deliberately left out of v1:

- compound assignment (`+=`)
- hex and binary literals
- char literals
- raw strings
- string interpolation
- block comments
- the parser

## Testing

`cargo test` runs these suites:

- **Unit tests** in each module.
- **Integration tests** in `crates/efe_lexer/tests/`: operators, identifiers,
  numbers, comments, strings, positions, errors, the sample program, and the
  fuzz test.
- **Doc tests** in the crate documentation.

A shared invariant checker in `tests/common/mod.rs` runs on every input that goes
through the test helpers (`kinds`, `errs`, `checked`), on the sample program, and
on every fuzz input. A few tests call `lex` directly to inspect one field. The
checker verifies that:

- spans are in bounds, on char boundaries, ordered and non-overlapping;
- every span's text matches its token;
- nothing but whitespace and comments lies between tokens;
- `line`, `col` and `preceded_by_newline` match an independent recomputation;
- every error lies inside an `Error` token;
- `tokenize` agrees with `lex`.

The fuzz test is deterministic and needs only `std`: a linear congruential
generator builds 25,000 random inputs.

## Layout

```text
Cargo.toml                 workspace (resolver 3, edition 2024)
crates/efe_lexer/          the lexer crate
  src/lib.rs               public API: lex, tokenize, LexOutput
  src/lexer.rs             the cursor and scanning logic
  src/token.rs             Token, TokenKind, Dtype
  src/span.rs              Span
  src/error.rs             LexError, LexErrorKind, hints
  src/chars.rs             character classes, superscript/subscript tables
  src/render.rs            render_error
  src/unescape.rs          unescape
  tests/                   integration and fuzz tests
examples/dump.rs           token dumper (registered by crates/efe_lexer/Cargo.toml)
examples/attention.efe     sample program using every token kind
docs/implementations/      one design record per change
memory/MEMORY.md           project memory: decisions and state
```

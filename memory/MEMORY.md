# Project memory: efe_lexer

Read this first in any new session. Keep it current; stale memory misleads.

## What this is

This repo holds the lexer for **the language**: a new, AI-focused systems
programming language. Its public name is **not decided**, so never invent one.
It is the first stage of the `efe` toolchain, which is planned as follows:

- source files use the `.efe` extension;
- crates are named `efe_*`;
- a future CLI will be called `efe`;
- the plan is to build up from the bottom: lexer, then parser, and so on.

## State (2026-12-15)

- `efe_lexer` v1 is implemented.
  - build, test, fmt and clippy (`-D warnings`) all pass on rustc 1.95.0 on
    Windows;
  - 126 tests: 31 unit, 93 integration, 2 doctests;
  - `size_of::<Token>()` is 56 bytes.
- The design records are `docs/implementations/2026-12-15-lexer-v1.md` and
  `docs/implementations/2026-12-15-nfd-and-invisible-char-hints.md`.
- Remote: `github.com/mertefesensoy/efe_lexer` (private). The local clone is at
  `C:\Users\senso\Desktop\Projects\efe_lexer`.
- Work lands on branch `lexer-v1`, and the owner merges it into `main`.
- **Never push without being asked.** Commits carry no Claude/AI attribution
  lines.

## Hard constraints from the spec

- Pure Rust, `std` only: no external crates, not even dev-dependencies.
- `#![forbid(unsafe_code)]`.
- `lex` never panics, on any input.
- Out of scope for v1, do not add:
  - compound assignment;
  - hex and binary literals;
  - char literals;
  - raw strings;
  - interpolation;
  - block comments;
  - the parser.

## Decisions made with the owner (do not re-ask)

1. `examples/` lives at the workspace root. The crate claims `dump.rs` through
   `[[example]] path = "../../examples/dump.rs"`.
2. A string with a bad escape becomes one `Error` token. Each bad escape gets
   its own narrow `LexError`.
3. Superscript letters (`ⁿ ᵀ ⁱ`) are never identifier characters. Subscript
   letters (`ᵢ ₐ`) only continue identifiers. The tables were generated from
   Unicode 15.0 `<super>`/`<sub>` tags intersected with Rust's
   `is_alphabetic`.
4. A lone `\r` is a line break, the same as `\n` and `\r\n`.
5. Implementation docs (`docs/implementations/`) and this file are committed
   with the code.
6. Error hints, requested in the owner's review:
   - A combining mark from an NFD decomposition (`s` + U+0327) gets "combining
     mark, the file may be NFD; save it as NFC".
   - An invisible character gets "invisible character U+XXXX; delete it", and
     a mid-file BOM gets its own variant of that hint.
   - `hint()` returns `Option<Cow<'static, str>>`.
   - Error runs were deliberately not split by character class.

## Conventions

- Every meaningful change gets `docs/implementations/YYYY-MM-DD-<slug>.md`,
  written from `_TEMPLATE.md`.
- New lexer behaviour needs a targeted test in `crates/efe_lexer/tests/`. It
  must also keep `tests/common/mod.rs::check_invariants` passing, because the
  fuzz test runs that check on 25,000 inputs.
- Operator kinds are named by spelling: `PipeGt` for `|>`, `BangEq` for `!=`,
  `AmpAmp` for `&&`.

## Environment quirks

- `C:\Users\senso\.cargo\bin` is **not on PATH**. Prefix each command with
  `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
- Git has `core.autocrlf=true` globally. `.gitattributes` forces LF, so spans
  in `examples/*.efe` stay stable.

## Likely next steps

- The parser crate (`efe_parser`). It will need to decide on block syntax,
  using `preceded_by_newline`.
- **Parser reminder from the owner:** `x.0.1` lexes as `x`, `.`, `0.1`, with a
  float in the middle. If the language ever gets tuple indexing (`t.0.1`), the
  parser must split that float into `0`, `.`, `1`, the same problem Rust had.
  The lexer stays as it is.
- CI (GitHub Actions on Linux and Windows), plus an MSRV 1.85 build.
- Optionally a streaming `Lexer` API, and benchmarks.

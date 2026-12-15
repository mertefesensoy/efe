# Project memory: the efe toolchain (lexer and parser)

Read this first in any new session. Keep it current; stale memory misleads.

## What this is

This repo holds the front end of **the language**: a new, AI-focused systems
programming language. Its public name is **not decided**, so never invent one
(README and docs included). It is the `efe` toolchain, planned as follows:

- source files use the `.efe` extension;
- crates are named `efe_*`;
- a future CLI will be called `efe`;
- the plan is to build up from the bottom: lexer, then parser, and so on.

## State (2026-12-15)

- `efe_lexer` v1 is done and merged.
- `efe_parser` v1 is done and merged into `main` through
  mertefesensoy/efe_parser#1 (merge commit `cc4b9b7`, 2026-12-15). The parser
  record (section 5) lists decisions the owner has not signed off yet; change
  them in follow-up work if asked.
  - Build, test, fmt and clippy (`-D warnings`) all pass on rustc 1.95.0 on
    Windows.
  - Tests: 228 in the workspace. The lexer has 128 (32 unit, 93 integration, 3
    doctests); the parser has 100 (7 unit, 90 integration, 3 doctests).
  - Sizes on 64-bit targets: `Token` 56 bytes, `Expr` 64, `Stmt` 184, `Item`
    208, `Type` 64, `Block` 48, `Diagnostic` 88.
- The design records are in `docs/implementations/`:
  - `2026-12-15-lexer-v1.md`;
  - `2026-12-15-nfd-and-invisible-char-hints.md`;
  - `2026-12-15-parser-v1.md`, which also holds the stack measurements and the
    v2 TODOs.
- **Repos.** The work now lives in `github.com/mertefesensoy/efe_parser`
  (private), cloned at `C:\Users\senso\Desktop\Projects\efe_parser`.
  - Its `main` has a merge commit (`0445f38`) importing all of `efe_lexer`'s
    history; the owner chose this.
  - Work lands on a feature branch, goes through a pull request, and is merged
    with a merge commit, as for `lexer-v1` and `parser-v1`. The merged
    `parser-v1` branch was kept on GitHub.
  - The old clone at `Desktop\Projects\efe_lexer` (remote `efe_lexer`) is the
    lexer-only predecessor. Do not work there.
  - The local `efe_parser` clone also has a remote named `efe_lexer` pointing
    at that old clone, used only for the history import.
- **Never push without being asked, and ask before every commit.** Commits
  carry no Claude/AI attribution lines.

## Hard constraints from the specs

- Pure Rust, `std` only. The lexer has no dependencies; the parser depends only
  on `efe_lexer`, by path. No external crates, including dev-dependencies.
- `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` in both crates.
- `lex` and `parse` never panic, on any input.
- **The lexer is frozen** apart from additive helpers that the owner approves:
  - its keyword list must not change (`struct`, `param`, `buffer` and `in` stay
    identifiers);
  - `examples/attention.efe` must not change, because the lexer's tests depend
    on its exact bytes.
- Parser v1 is out of scope for:
  - name resolution, type or shape checking;
  - generics, closures, tuples, methods;
  - imports and modules;
  - compound assignment and pattern matching;
  - struct literals and dimension arithmetic, which are v2 TODOs.

## Decisions made with the owner (do not re-ask)

Lexer:

1. `examples/` lives at the workspace root. Each crate claims its example with
   `[[example]] path = "../../examples/<name>.rs"`.
2. A string with a bad escape becomes one `Error` token. Each bad escape gets
   its own narrow `LexError`.
3. Superscript letters (`ⁿ ᵀ ⁱ`) are never identifier characters. Subscript
   letters (`ᵢ ₐ`) only continue identifiers.
4. A lone `\r` is a line break, the same as `\n` and `\r\n`.
5. Implementation docs and this file are committed with the code.
6. Error hints:
   - NFD combining marks get "combining mark, the file may be NFD; save it as
     NFC";
   - invisible characters are named by code point;
   - `hint()` returns `Option<Cow<'static, str>>`.

Parser:

7. **Repo.** The parser lives in `efe_parser`, with `efe_lexer`'s history merged
   in. See State above.
8. **Two depth limits.**
   - `MAX_NESTING = 256` counts brackets, blocks, `if`, prefix operators
     (including a leading `..`), the right side of `**`, and the operand of a
     paren-less `grad`. Every recursive cycle must pass through one of these;
     two did not at first and recursed without bound.
   - `MAX_EXPR_DEPTH = 1024` caps the whole expression tree, counting each
     operator of a chain, so long `a + b + …` chains cannot overflow `Drop` or
     later passes.
9. **Newlines.** A call `(` or index `[` must start on the same line as what it
   applies to. At a line start it begins a new statement, so a forgotten `;` is
   reported where it belongs. Binary operators and `.` at a line start still
   continue the expression.
10. **`to_sexpr` layout.** Items, layer members, struct fields and the
    statements of blocks that have any go on their own lines; everything else
    stays inline.

## Conventions

- Every meaningful change gets `docs/implementations/YYYY-MM-DD-<slug>.md`,
  written from `_TEMPLATE.md`.
- New lexer behaviour needs a targeted test in `crates/efe_lexer/tests/`, and
  must keep `tests/common/mod.rs::check_invariants` passing.
- **Parser tests** assert on `to_sexpr` output.
  - Helpers in `crates/efe_parser/tests/common/mod.rs`: `expr`, `body`, `sexpr`,
    `diags`, `parse_error_kinds`.
  - Every input goes through `check_invariants`: span nesting, sorted
    diagnostics, positions, and exact lexer pass-through.
- **Golden snapshot.** `crates/efe_parser/tests/snapshots/tiny_transformer.sexpr`.
  To update it, run `EFE_BLESS=1 cargo test -p efe_parser --test sample`, then
  review the diff.
- **Stack discipline in the parser.** Functions on a recursion cycle (the
  expression chain, blocks, lists) must keep small frames.
  - Binary operators are a loop over the heap stack `levels`, never recursion
    on binding power.
  - Build nodes and report errors in `#[inline(never)]` helpers.
  - Push statements into `BlockBuilder` instead of returning them.
  - Use `measure_begin`/`measure_end`, not closures.
  - After cutting off an over-deep expression, restore `peak`.
  - Re-measure every deep shape (parser record, section 6) after touching these
    functions: a debug build needs about 968 KiB at the nesting limit, close to
    Windows' 1 MiB main stack; release needs about 456 KiB.
  - The measuring tool is not in the repo. It is a small example that parses
    one deep input on a thread with a given stack size, driven by a binary
    search.
- Operator kinds are named by spelling: `PipeGt` for `|>`, `BangEq` for `!=`.

## Environment quirks

- `C:\Users\senso\.cargo\bin` is **not on PATH**. Prefix each command with
  `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
- Git has `core.autocrlf=true` globally. `.gitattributes` forces LF, so spans
  in `examples/*.efe` stay stable.

## Likely next steps

- **v2 TODOs**, recorded in the README and the parser record:
  - struct literals (`Config { d: 512 }`): choose Rust's header rule or a new
    literal syntax;
  - dimension arithmetic in shapes (`tensor[f16; D, 4 * D]`).
- **Owner reminder:** `x.0.1` lexes as `x`, `.`, `0.1`. If tuple indexing ever
  arrives, the parser must split that float. Today the parser reports both `x.0`
  and `x.0.1` as "numeric fields are not supported".
- Name resolution and type/shape checking on the AST.
- CI (GitHub Actions on Linux and Windows), plus an MSRV 1.85 build.
- Optionally, benchmarks and coverage-guided fuzzing.

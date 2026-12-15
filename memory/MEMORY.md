# Project memory: the efe toolchain

Read this first in any new session. Keep it current; stale memory misleads.

## What this is

This repo holds the toolchain for **the language**: a new, AI-focused systems
programming language. Its public name is **not decided**, so never invent one
(README and docs included). It is the `efe` toolchain, planned as follows:

- source files use the `.efe` extension;
- crates are named `efe_*`;
- the command-line tool is `efe` (crate `efe_cli`); every stage plugs into
  `efe check`;
- the plan is to build up from the bottom: lexer, then parser, and so on.

## State (2026-12-15)

What exists (describe content here, not branch status, which goes stale):

- **`efe_lexer` v1.**
- **`efe_parser` v1**, merged through PR #1. The parser record (section 5)
  lists decisions the owner has not signed off yet; change them in follow-up
  work if asked.
- **Stage 0 (housekeeping).**
  - The repo was renamed to `efe`, and the old `efe_lexer` repo archived.
  - The `efe check` CLI.
  - The stack fix: the tools parse on an 8 MiB thread, and a 1 MiB regression
    test guards the parser.
  - Record: `2026-12-15-stage-0-housekeeping.md`.
- **Stage 1 (name resolution).** The `efe_resolve` crate, plugged into
  `efe check`. Record: `2026-12-15-stage-1-name-resolution.md`. Its section 5
  lists nine choices the owner has not signed off yet, led by "name errors
  appear only after a clean parse".
- **Checks.** Build, test, fmt, clippy (`-D warnings`) and doc all pass on rustc
  1.95.0 on Windows.
- **Tests:** 310 in the workspace.
  - lexer 128 (32 unit, 93 integration, 3 doctests);
  - parser 115 (7 unit, 105 integration including the 15-test stack suite, 3
    doctests);
  - resolver 52 (7 unit, 44 integration including 6 stack and 2 fuzz tests, 1
    doctest);
  - CLI 15 (4 unit, 11 integration).
- **Sizes on 64-bit targets:** `Token` 56 bytes, `Expr` 64, `Stmt` 184, `Item`
  208, `Type` 64, `Block` 48, `Diagnostic` 88.
- **Design records** are in `docs/implementations/`:
  - `2026-12-15-lexer-v1.md`;
  - `2026-12-15-nfd-and-invisible-char-hints.md`;
  - `2026-12-15-parser-v1.md`, which also holds the stack measurements and the
    v2 TODOs;
  - `2026-12-15-stage-0-housekeeping.md`;
  - `2026-12-15-stage-1-name-resolution.md`.
- **Repos.**
  - The work lives in `github.com/mertefesensoy/efe` (private, renamed from
    `efe_parser`; the old URL redirects), cloned at
    `C:\Users\senso\Desktop\Projects\efe`.
  - Its `main` has a merge commit (`0445f38`) importing all of `efe_lexer`'s
    history; the owner chose this.
  - `github.com/mertefesensoy/efe_lexer` is archived. Its old clone at
    `Desktop\Projects\efe_lexer` is the lexer-only predecessor. Do not work
    there.
  - Work lands on a feature branch, goes through a pull request, and is merged
    with a merge commit. Merged branches are deleted (`parser-v1` was).
- **Never push without being asked, and ask before every commit.** Commits
  carry no Claude/AI attribution lines.

## Hard constraints from the specs

- Pure Rust, `std` only, with no external crates, including dev-dependencies:
  - the lexer has no dependencies;
  - the parser depends only on `efe_lexer`;
  - the resolver on `efe_lexer` (for its renderer) and `efe_parser`;
  - the CLI on `efe_parser` and `efe_resolve`, all by path.
- `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` in every crate.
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

7. **Repo.** The parser lives in this repo (now `efe`), with `efe_lexer`'s
   history merged in. See State above.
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

Stage 0:

11. **The 8 MiB thread lives in the tools, not the library.** `efe check` and
    `parse_dump` parse on an 8 MiB thread. `parse()` spawns no threads.
12. **The 1 MiB regression test.** `crates/efe_parser/tests/stack.rs` parses
    every worst-case deep shape on a 1 MiB thread.
13. **The CLI.** The crate is `crates/efe_cli` (package `efe_cli`, binary
    `efe`). `efe check` output is rustc-style:
    - diagnostics go to stderr with the path in the `-->` line;
    - each file ends with a summary line, `path: ok` or `path: N errors`;
    - exit codes are 0, 1 and 2 (2 wins).
14. **Local folder.** It is `Desktop\Projects\efe`, renamed from `efe_parser`.

Stage 1 (name resolution):

15. **`self` is written as the first parameter of a layer method:**
    `fn forward(self, x)`, then `self.W_q`.
    - It is a contextual keyword, so not a lexer keyword.
    - `self` anywhere else is an error, and so is a type annotation on it.
    - A bare member name gets the hint "write `self.W_q`".
16. **The prelude is a table** in `crates/efe_resolve/src/prelude.rs`. It holds
    math, activations, reductions, shape ops, `cross_entropy`, `parameters` and
    `print`, plus the samples' helpers `embed`, `unembed` and `batch`.
    - `log` is the natural logarithm; output is `print`.
    - A file's own names shadow built-ins.
17. **Dimension variables are implicit in signatures.** An unknown name in a
    function's parameter or return types, or in a layer member's type, declares
    one. Elsewhere a dimension name must be a constant or an existing
    variable.
18. **Rust-style shadowing.** A `let` may reuse any name. Duplicates are errors
    only within one item scope: items, parameters, members, fields, and call
    labels.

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
  - At the nesting limit a debug build needs about 968 KiB, release about 456
    KiB (parser record, section 6). `tests/stack.rs` fails if any shape stops
    fitting in 1 MiB.
  - The headroom is small, so re-measure after touching these functions. The
    measuring tool is not in the repo: a small example that parses one deep
    input on a thread with a given stack size, driven by a binary search.
- **New stages plug into `efe check`.** Add their diagnostics to
  `check_source` in `crates/efe_cli/src/main.rs`, and a CLI test.
  - A stage runs only if the stages before it were clean.
  - It renders through `efe_lexer::render_report`.
- **Resolver tests.** `crates/efe_resolve/tests/common/mod.rs::check_invariants`
  asserts that every name has exactly one of a use or an error. Keep it passing:
  a new name position in the AST must be added to the resolver and to that
  walk.
- **Later stages read resolution by span.** `ResolveOutput::use_at(span)` gives
  the declaration for a name. The AST has no node ids.
- **A tree walk must recurse only where the parser's nesting limit counts.**
  The parser builds chains up to 1024 deep in a loop, so a walker loops down
  the left spine and recurses only into right-hand parts (see `visit_expr` in
  the resolver). Measure with a stack bisection, debug and release, before
  claiming a new walker is safe: in release the resolver's walk can need more
  than the parse (392 vs 200 KiB on the precedence ladder).
- **Reset per-item state, and test it with two items.** Each function, method
  or layer resets its scope, dimension variables, `self` and layer context;
  the isolation tests in `resolve.rs` fail if any reset is removed.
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
- **Type and shape checking (stage 2).** Not yet resolved, waiting for it:
  - field access on anything but `self` (`cfg.d_model`, `attn.forward`);
  - named-argument labels against the callee's parameters;
  - prelude signatures;
  - mutability of assignments.
- **Open questions from stage 1:**
  - dimension variables in struct field shapes;
  - whether built-in types (`f32(x)`) and dimension variables (`len(x) == B`)
    become usable as values.
- CI (GitHub Actions on Linux and Windows), plus an MSRV 1.85 build.
- Optionally, benchmarks and coverage-guided fuzzing.

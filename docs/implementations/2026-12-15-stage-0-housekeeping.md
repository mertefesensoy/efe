# Stage 0: housekeeping (stack fix, repo rename, `efe check`)

- **Date:** 2026-12-15
- **Status:** implemented
- **Scope:** new crate `crates/efe_cli`; `crates/efe_parser/tests/stack.rs`;
  `examples/parse_dump.rs`; workspace manifest; README; memory; GitHub repos;
  local clone

## 1. Problem / Motivation

The owner's Stage 0 plan had three items, each closing a gap left by parser v1.

1. **Stack.** The parser bounds its recursion, but at its 256-level nesting
   limit an unoptimized build needs about 968 KiB of stack. That is just under
   the 1 MiB a Windows main thread has. Two risks followed:
   - a tool running in debug on the main thread had almost no margin;
   - nothing would notice if a later change made the parser's frames bigger.
2. **Naming.** The repo was called `efe_parser`, but it now holds the whole
   toolchain. The lexer-only predecessor repo, `efe_lexer`, was still live and
   could be mistaken for the current code.
3. **No way to use the toolchain.** Each stage had only test-only examples
   (`dump`, `parse_dump`). A real `efe check file.efe` gives every future stage
   one place to plug in. It also makes the toolchain usable day to day.

## 2. What Changed

| File / place | Change |
|--------------|--------|
| `Cargo.toml` | Adds `crates/efe_cli` to the workspace members. |
| `Cargo.lock` | Records the new `efe_cli` package. |
| `crates/efe_cli/Cargo.toml` | New package `efe_cli`, depending only on `efe_parser` by path; builds the binary `efe`. |
| `crates/efe_cli/src/main.rs` | The `efe` command: `check`, `--help`, `--version`; reading files as UTF-8; the 8 MiB checking thread; putting the path into each diagnostic's `-->` line; exit codes; four unit tests. |
| `crates/efe_cli/tests/cli.rs` | Nine tests that run the built binary: clean, broken, mixed-error, several, deeply nested, missing and non-UTF-8 files, usage errors, `--help` and `--version`. |
| `crates/efe_parser/tests/stack.rs` | The 1 MiB stack regression test: fifteen tests, one per worst-case deep shape. |
| `examples/parse_dump.rs` | Builds its report on an 8 MiB thread, then prints it. The output is unchanged. |
| `README.md` | Retitled `efe`. Covers the three crates, the `efe` command, the stack policy and the new tests, with updated quick start and layout. |
| `memory/MEMORY.md` | The new repo name, folder and CLI. Decisions 11–14. Branch-status lines replaced with content-only state, which does not go stale. |
| `docs/implementations/2026-12-15-stage-0-housekeeping.md` | This record. |
| GitHub | `mertefesensoy/efe_parser` renamed to `mertefesensoy/efe`, and `mertefesensoy/efe_lexer` archived, both by the owner. |
| Local clone | `origin` points at `mertefesensoy/efe`. The `efe_lexer` remote was removed; it pointed at the old local clone and only served the history import. The folder is renamed to `Desktop\Projects\efe` after the commit. |

The lexer and the parser library are unchanged.

## 3. Implementation Approach

### `efe check`

- **Flow.** For each path on the command line, in order:
  1. Read the file. Bytes that are not UTF-8 are reported with the offset of
     the first bad byte; the lexer works on `&str`, so this is the boundary.
  2. On an 8 MiB thread, run `efe_parser::parse` and render every diagnostic
     with `render_diagnostic`.
  3. Print the report and a summary line to stderr.
- **`check_source(path, src) -> (String, usize)`** is the hook for later
  stages.
  - It returns every diagnostic rendered (each followed by a blank line) and
    how many there were. It is pure: it does no I/O.
  - A later stage runs after the parser on the same file and appends its own
    diagnostics.
- **`with_path(rendered, path)`** puts the path into the second line of a
  rendered diagnostic: ` --> 2:14` becomes ` --> bad.efe:2:14`.
  - That line is the gutter, then `--> `, then the position, as
    `render_report` writes it.
  - Only that line is edited, so a message that contains `-->` is left alone.
  - Doing this in the CLI keeps the lexer and parser renderers unchanged.
- **Exit status** is the maximum over the files:
  - 0 for clean;
  - 1 for lexing or parse errors;
  - 2 for a file that cannot be read or is not UTF-8.

  So a usage or I/O problem is never hidden behind "has errors". A usage error
  (no command, `check` with no files, an unknown command) exits 2 and prints
  the usage text.

### The 8 MiB thread

`on_big_stack(f)` runs `f` on a thread with an 8 MiB stack and returns its
result:

- It uses `std::thread::Builder::stack_size` and `spawn_scoped`, so `f` can
  borrow the file's text without copying it.
- A panic in `f` is re-raised with `resume_unwind`. The parser never panics,
  but the tool should not hide one if it ever happens.
- If the OS refuses to create the thread, the tool reports that for the file
  and exits 2.

`parse_dump` does the same with a few lines of its own (examples cannot share
code). It builds its whole report on the thread, then prints it.

### The 1 MiB regression test

`tests/stack.rs` has one test per worst-case shape. Each spawns a thread with a
1 MiB stack, then parses, prints (`to_sexpr`) and drops a 10,000-deep input of
that shape. Finally it asserts that the depth limit, not the stack, stopped it.

- **The shapes** are the ones measured in the parser record:
  - calls, with and without a precedence ladder inside;
  - indexes, arrays, parentheses;
  - `if` in conditions, `if` statements, `else if` chains;
  - `for` loops, blocks, `**` chains, prefix chains;
  - paren-less `grad`, misplaced open ranges;
  - a flat 100,000-term sum.
- **A separate binary.** A stack overflow aborts the whole process instead of
  failing one test. So the test lives in its own binary, and its header says
  how to find the failing shape (`--test-threads=1`).

## 4. Mathematical / Statistical Details

Purely structural apart from the stack sizes, so only those are recorded here.

- **Measured needs at the nesting limit** (parser record, section 6; Windows,
  rustc 1.95, 64 KiB granularity): at most 968 KiB in a debug build and 456 KiB
  in release.
- **1 MiB test, debug build:** the headroom is 1024 − 968 = 56 KiB (about 5%).
  That is small by design: the test exists to fail when frames grow.
- **8 MiB tools:** the headroom is 8192 − 968 = 7224 KiB in a debug build. That
  is 8.5 times the worst measured need, so moderate frame growth or another
  platform's ABI cannot reach it.

## 5. Design Decisions

Decided with the owner (Stage 0 questions):

1. **The 8 MiB thread lives in the tools, not in `parse()`.**
   - *Why:* the library stays thread-free, so it works from any thread and on
     targets without threads, and costs no thread spawn per call. The tools,
     which own their main thread, take the margin.
   - *Alternative:* `parse()` itself on an 8 MiB scoped thread. Every caller
     would be safe, at the cost of a thread per call.
2. **The local folder is renamed to `Desktop\Projects\efe`**, to match the repo.
   It is renamed last, after the commit, so no step runs from a moving folder.
3. **The CLI crate is `crates/efe_cli`**, with package `efe_cli` and binary
   `efe`.
   - *Why:* it keeps the rule that every crate is named `efe_*`.
   - *Alternative:* a package named `efe`.
4. **rustc-style output**, with the path in the `-->` line and a per-file
   summary that says `ok` for clean files.
   - *Alternative:* silent on success. It was rejected because one `ok` line
     makes a clean run visible.

Decided during implementation:

- **Everything goes to stderr except `--help` and `--version`.** That includes
  the `ok` lines. A diagnostics stream and a result stream would interleave
  unpredictably in a terminal; compilers conventionally report on stderr.
- **`efe check` takes one or more files.** That costs one loop over
  `efe check file.efe`, and exit codes combine by maximum.
- **The path is shown as typed** (`Path::display`), not made absolute, so
  output matches the command line.
- **The repo rename and archive were done by the owner** on GitHub. This change
  only follows them locally (`origin` URL, remote cleanup, docs, memory).

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run --bin efe -- check examples/tiny_transformer.efe
cargo test -p efe_parser --test stack
```

Results on 2026-12-15 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`):** all pass.
- **Tests:** 256 pass in the workspace.
  - `efe_lexer`: 128, unchanged.
  - `efe_parser`: 115 (7 unit, 105 integration of which 15 are the new stack
    tests, 3 doctests).
  - `efe_cli`: 13 (4 unit, 9 integration).
- **`efe check examples/tiny_transformer.efe`** prints
  `examples/tiny_transformer.efe: ok` and exits 0.
- **`parse_dump`.** Its output on the sample still begins with exactly the
  golden snapshot, compared with line endings normalized to LF.
- **The stack test has teeth.** With its thread cut to 512 KiB, the stack
  tests overflowed and the binary aborted (`STATUS_STACK_OVERFLOW`). At 1 MiB
  all 15 pass.
- **Deep input through the CLI.** `efe check` on a 10,000-deep file of calls,
  each holding a precedence ladder, exits 1 with exactly one "nesting too deep".
  This is the `deep_nesting_is_one_error_not_a_crash` test.
- **GitHub:**
  - `mertefesensoy/efe` exists, and the old `efe_parser` name resolves to it;
  - `mertefesensoy/efe_lexer` reports `isArchived: true`.

**Not covered:**

- **Other platforms.** Linux and macOS were not run. The 1 MiB test's 56 KiB
  debug headroom is a Windows figure, so on another platform or compiler
  version it may need re-measuring.
- **CI.** There is none, so nothing runs these checks automatically.
- **Windows path display.** The CLI tests use whatever path form the system
  temp folder gives; `\` versus `/` in the `-->` line is not normalized.

## 7. Related Docs

- `docs/implementations/2026-12-15-parser-v1.md`: the depth limits, and the
  stack measurements this builds on (section 6).
- `README.md`: "The `efe` command" and "Depth limits".
- `memory/MEMORY.md`: decisions 11–14.

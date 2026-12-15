# Single-use dimension guard, and CI

- **Date:** 2026-12-15
- **Status:** implemented
- **Scope:**
  - `crates/efe_resolve`: the guard;
  - `.github/workflows/ci.yml`: new;
  - the sample program and the parser's golden snapshot (one dimension
    becomes `_`);
  - README, the Stage 1 record, memory.

## 1. Problem / Motivation

The owner reviewed Stage 1 and suggested two small improvements before Stage 2.

- **Dimension typos passed silently.** In
  `fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt])`, `Tt` simply became a
  second dimension variable. That is the known cost of implicit dimension
  variables. Name resolution reported nothing, and the type checker could not
  either, since two unrelated variables are allowed to differ.
- **Nothing ran on GitHub.** Every check ran on one Windows machine. Each report
  so far said Linux and macOS were never tested, and the declared minimum Rust,
  1.85, was never built.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_resolve/src/resolver.rs` | Counts each dimension variable's uses, and reports one named only once at the end of its function or layer. |
| `crates/efe_resolve/src/error.rs` | New kind `ResolveErrorKind::SingleUseDim`. |
| `crates/efe_resolve/src/lib.rs` | The rule in the crate docs. The doc example's `B` is now used twice. |
| `crates/efe_resolve/tests/resolve.rs` | Six tests for the guard. Two isolation tests now use each dimension twice, so they still test isolation only. |
| `crates/efe_resolve/tests/common/mod.rs` | The invariant checker allows exactly one `SingleUseDim` error beside the use of a dimension variable named once. |
| `examples/tiny_transformer.efe` | `train_step`'s `tokens: tensor[i32; B, T]` becomes `tensor[i32; _, T]`: its `B` was used once. |
| `crates/efe_parser/tests/snapshots/tiny_transformer.sexpr` | The same one-line change. |
| `.github/workflows/ci.yml` | New: fmt, clippy, test and doc on Linux, Windows and macOS with the pinned Rust 1.95.0, and a Rust 1.85 build on Linux. |
| `README.md` | The guard in the resolution rules, with real output; a "Continuous integration" section; the workflow in the layout. |
| `docs/implementations/2026-12-15-stage-1-name-resolution.md` | The owner's review of the nine pending choices: seven accepted, #5 and #6 reopened for Stage 2. |
| `docs/implementations/2026-12-15-dim-guard-and-ci.md` | This record. |
| `memory/MEMORY.md` | The review, the Stage 2 decisions, the guard and CI. |

## 3. Implementation Approach

### The guard

- **Counting.** Each dimension variable of the current function (`fn_dims`) or
  layer (`layer_dims`) is a `DimSlot`: its name, `DefId`, the span of its
  declaring occurrence, and a use count.
  - The declaring occurrence counts 1.
  - Every later lookup through `use_dim` adds 1. That covers a later dimension
    in the signature or return type, a body annotation, and even a wrong-kind
    value use (`len(x) == B`), which already has its own error.
  - A layer's variables are also counted from its methods' signatures and
    bodies, since a method looks them up after its own.
- **Reporting.** At the end of `visit_fn` (for the function's variables) and of
  `visit_layer` (for the layer's), `report_single_use_dims` reports each
  variable with a count of 1, at its only occurrence.
  - The occurrence still resolves to the variable, so later stages lose
    nothing.
  - The message is "dimension `Tt` is used only once".
  - The hint is "did you mean `T`? Use `_` for an unconstrained dimension" when
    a close name exists, otherwise "use `_` for an unconstrained dimension".
- **One typo, one error.** In `fn f(x: tensor[f16; B, T], y: tensor[f16; B,
  Tt])`, both `T` and `Tt` are used once, but there is one typo.
  - **Pairs.** Two single-use variables of the same function or layer form a
    pair when either is the closest name to the other. The relation is checked
    both ways because a one-letter name like `T` has no closest name of its own
    (section 4). Only `Tt` finds `T`.
  - **Reporting.** Single-use variables are taken latest first, and each takes
    the nearest earlier unpaired partner. A pair gets one error, at its later
    name, suggesting the earlier one.
  - **Order of the typo.** In the owner's example that reads "`Tt` … did you
    mean `T`?". With the typo first (`B, Tt` then `B, T`) it reads "`T` … did
    you mean `Tt`?". The checker can't know which spelling is the typo, and
    one error that names both is enough to find it. A test covers each order.
  - Reports go out in source order.
- **Candidates for the hint,** in order:
  1. the other variables of the same function or layer, in declaration order;
  2. while a method is checked, the layer's variables;
  3. the constants, in source order.

  `suggest::closest` picks among them, as for every other hint.

### CI

- **Triggers.** One workflow runs on every pull request and every push to
  `main`.
- **`test` job.** It runs on `ubuntu-latest`, `windows-latest` and
  `macos-latest`, with `fail-fast: false` so that one system's failure doesn't
  hide another's. It does four things:
  1. installs Rust 1.95.0 (`RUST_VERSION`, the toolchain used locally) with
     `rustfmt` and `clippy`, through the runners' own `rustup`;
  2. runs `cargo fmt --all --check` and `cargo clippy --workspace
     --all-targets -- -D warnings`;
  3. runs `cargo test --workspace`;
  4. runs `cargo doc --workspace --no-deps` with `RUSTDOCFLAGS=-D warnings`.
- **`msrv` job.** On Linux, it installs Rust 1.85 and runs `cargo +1.85 build
  --workspace --all-targets`.
- **Shell.** Every step runs in bash (`defaults.run.shell`), which is Git Bash
  on Windows. PowerShell, the Windows default, would split the unquoted
  `rustfmt,clippy` into two arguments.
- **Permissions and actions.** The workflow can only read the repository
  (`permissions: contents: read`). The only action is `actions/checkout@v7`
  (v7.0.1 was the latest release on 2026-12-15).
- **Line endings.** `.gitattributes` already forces LF on checkout, so the
  byte-exact `examples/*.efe` and the snapshot are identical on Windows
  runners.

## 4. Mathematical / Statistical Details

The hint uses the resolver's existing edit-distance rule (Stage 1 record,
section 4):

- **Distance.** Levenshtein distance over chars.
- **Limit.** A name of `n` chars accepts a candidate at distance
  `L(n) = ⌊max(n, 3) / 3⌋`, or 0 when `n = 1`.
- **Case.** A case-only difference counts as 0.
- **Ties** go to the first candidate in the order above.

For `Tt` against `T`, `n = 2`, `L = 1` and the distance is 1, so `T` is
suggested. For a one-letter name only a case-only match qualifies, so a lone
`T` next to `Tt` gets no edit-distance hint. That's why a pair is formed when
*either* name is closest to the other: `closest(Tt) = T`, while `closest(T)` is
nothing.

The pairing relation is `pair(a, b) ⇔ closest(a) = b ∨ closest(b) = a`. Taking
variables latest first, each `a` pairs with the nearest earlier `b` that is
still unpaired, so every variable is in at most one pair, and the result
doesn't depend on hash order.

## 5. Design Decisions

Decided with the owner:

1. **The guard is an error, not a warning.** That matches Go, which rejects
   unused variables. The toolchain stays at one severity.
   - *Alternative:* a warning, which would add a severity to diagnostics and to
     `efe check`'s exit status.
2. **Every use in the function or layer counts,** not just the signature.
   - Once Stage 2 lets a body read `B` as an integer, a variable named once in
     the signature and read in the body relates the size to the computation.
     That is not a typo.
3. **The guard and CI land in one small PR before Stage 2,** rather than with
   its first part.
4. **CI runs fmt, clippy and the tests on Linux, Windows and macOS,** plus a
   1.85 build. Which toolchain runs them is pending (choice 3 below).

Pending the owner's sign-off (choices made while building):

1. **The guard also covers a layer's dimension variables.** The owner's
   suggestion named signatures. A layer's member types declare variables
   for the whole layer, so a name used once across the layer is reported too.
   For a `param`, `_` is an odd fix: a constant is the likelier intent, and a
   close constant is what the hint suggests.
2. **One error per pair, at the later name, suggesting the earlier.** Reporting
   both would give two errors for one typo. With `Seq` and `Seqq`, `Seq`'s
   error would even suggest the typo. When the typo comes first, the one error
   suggests it (section 3); the name in the hint still shows where to look.
3. **The lint and test toolchain is pinned to 1.95.0,** the local one, instead
   of floating `stable`. A new clippy lint can't turn `main` red without a code
   change, but the pin has to be raised by hand.

Implementation choices:

- **No third-party actions,** and no caching. Every action runs with the
  workflow's token, so GitHub's own checkout is the only code the workflow
  trusts. Builds are small enough without a cache.
- **Triggers are pull requests and pushes to `main`,** not every branch push.
  That keeps private-repository minutes for changes on their way to `main`.
  macOS minutes count much faster against the allowance than Linux minutes.
- **The MSRV job builds but doesn't test,** because building is what catches
  a newer API. Tests run on 1.95.0.

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run --bin efe -- check examples/tiny_transformer.efe
```

Results on 2026-12-15 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Checks.** Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`) all
  pass.
- **Tests.** All tests pass, 316 in the workspace:
  - lexer 128;
  - parser 115;
  - resolver 58 (52 before, plus 6 guard tests);
  - CLI 15.
- **Real output.** `efe check` on the owner's example,
  `fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt]) { }`, prints one error at
  `Tt` (1:46) with "did you mean `T`? Use `_` for an unconstrained dimension".
  The README shows that output.
- **Order of the typo.** A review found that the first version reported two
  errors when the typo came first (`B, Tt` then `B, T`), because the
  one-letter `T` has no closest name. A test for that order failed, and the
  symmetric pairing (section 4) fixed it.
- **The sample.** `efe check examples/tiny_transformer.efe` prints `ok` after
  its one single-use `B` became `_`.
- **CI's first run** (mertefesensoy/efe#4, recorded in Stage 2a) was green on
  every job. Linux, Windows and macOS each ran all 316 tests on rustc 1.95.0,
  including the 1 MiB stack tests. Rust 1.85.1 built every target. Linux,
  macOS and Rust 1.85 had never been tried before.

**Not covered:**

- **Single-use dtype or rank variables.** Neither exists yet; they arrive in
  Stage 2a. Whether the guard covers them is open: library signatures such as
  `fn len(x: tensor[E; ..S]) -> i64;` name each once on purpose.
- **Trees with `Error` nodes.** The guard reports an absence, so a use lost
  inside an `Error` node makes a false "used only once". `efe check` resolves
  only clean parses, but a library caller resolving a broken tree can see
  one.
- **Stack figures on Linux and macOS.** CI runs the 1 MiB stack tests on both
  for the first time. A failure there means re-measuring on that system, not
  a bug in the guard.

## 7. Related Docs

- `docs/implementations/2026-12-15-stage-1-name-resolution.md`: dimension
  variables, the hint rule, and the owner's review.
- `README.md`: "Rules" under "Name resolution", and "Continuous integration".
- `memory/MEMORY.md`: the Stage 2 decisions.

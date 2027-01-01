# Project memory: the efe toolchain

Read this first in any new session. Keep it current; stale memory misleads.

## What this is

This repo holds the toolchain for **Efe**, a new, AI-focused systems
programming language. The name is settled and final (decision 89): write
"Efe" in prose (README, records, this file, doc comments, messages), never
"the language". It is the `efe` toolchain, planned as follows:

- source files use the `.efe` extension;
- crates are named `efe_*`;
- the command-line tool is `efe` (crate `efe_cli`); every stage plugs into
  `efe check`;
- the plan is to build up from the bottom: lexer, then parser, and so on.

## State (2026-12-26, through G4, the IR reader and the freeze of `efe-ir 1`)

**Next action:** the rest of the native backend, in waves (decision 373). Wave 1 is being worked on: step 6 of
increment 2, random programs (row 14); the
assembler's last forms; the runtime for increment 3; the memory rules checked again; and release trust, item 7 of the roadmap.
Version 0.1.0 is public, and the four READMEs begin with its downloads. What is left of its order in
`docs/self-hosting/compiler.md` is the website, for which the owner brings the design. A problem that makes a downloaded
file fail, print something wrong or endanger a user is still fixed. The next release follows `release/README.md`.
**The independent toolchain:** rows 1 to 13, 15 and 16 are done: the documents, the fix of F19, packed `list[u8]`, the
executable writer, the assembler, its check against `llvm-mc`, increment 1 of the backend, the assembler's other
instructions with AVX2 and F16C, steps 1 to 5 of increment 2 (whole numbers; `match`, `for` and the block counter; globals and numbers without
a type; `f32` and `f64`; their text), and the math functions in `runtime/math`, which the interpreter uses too, in a Rust port. `efe build` can build 9 of the 37 programs of the READMEs'
count, where 0.1.0 can build 3. Each wave is one draft PR into `main` (decision 373). The next free decision
number is 383. 344 to 346 are reserved for the toolchain's next PRs.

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
  `efe check`, merged through PR #3. Record:
  `2026-12-15-stage-1-name-resolution.md`.
  - The owner reviewed its nine pending choices: 1–4 and 7–9 are accepted, and
    #5 (struct dims) and #6 (dims and dtypes as values) are reopened for
    Stage 2 (decisions 22–30).
- **Single-use dimension guard and CI**, merged through PR #4 (record
  `2026-12-15-dim-guard-and-ci.md`).
  - A dimension variable named once in its function or layer is an error,
    `SingleUseDim`.
  - `.github/workflows/ci.yml` runs fmt, clippy, test and doc on Linux,
    Windows and macOS, plus a Rust 1.85 build.
  - Its first run was green everywhere: 316 tests on each system, and a
    1.85.1 build.
- **Stage 2a (grammar for Stage 2)** (record `2026-12-16-stage-2a-grammar.md`).
  - Dtype variables (`tensor[E; …]`, `_`) and rests (`..S`, `..`).
  - Dimension arithmetic (`+ - *`, parentheses), parsed iteratively.
  - Struct dimensions (`struct Batch[B, T]`, `Batch[B, T]`).
  - Body-less `fn …;`, which the resolver rejects outside the library.
  - Dimensions as values, conversions `f32(x)`, and no shadowing of signature
    variables.
  - The guard for every kind of variable.
  - `render_labeled_report` in the lexer.
  - The sample's MLP uses `4 * D`. It doesn't use the other new forms yet;
    that is a question for 2c.
  - Merged through PR #5.
- **Stage 2b (the checker)** (record `2026-12-16-stage-2b-checker.md`). The
  `efe_check` crate, plugged into `efe check` after a clean resolve.
  - Element types (strict, with untyped literals, sizes and constants),
    sizes as polynomials in a normal form, trailing-dims broadcasting, `*`
    against `.*`, matmul with a `.T` hint, calls with fresh variables bound in
    two passes, struct construction, conversions, fields, methods, `.T`,
    indexing and slices, statements, mutability, constants in dependency
    order.
  - The sample checks clean after six conversions.
  - `efe_resolve` now exports `LineIndex` and `closest` for the checker.
  - Merged through PR #6 (`ebdccf3`), green on all four CI jobs.
- **Stage 2c (the library)** (record `2026-12-16-stage-2c-library.md`).
  - `std/prelude.efe` declares 26 built-ins as signatures written in Efe,
    with `where` bounds. `efe_resolve::library()` parses and resolves it once
    (library mode); the prelude's function names come from it plus
    `prelude::SPECIAL`.
  - `where E: float | int | number` on any function: checked at calls, and
    inside generic bodies (an unbounded `E` takes no literal).
  - Merged through PR #7 (`680f697`), green on all four CI jobs: 466 tests
    on Linux, Windows and macOS, and a Rust 1.85.1 build. That completed
    Stage 2.
  - The checker lowers library signatures into call templates
    (`efe_check/src/library.rs`) and types the ten special built-ins and
    `axis:` by rule (`builtins.rs`).
  - The sample uses every 2a form and checks clean with real types: only
    `θ` and `∇θ` (`tensor[_]`, from `parameters`) are not fully known.
- **Stage 2d (the training model)** (record `2026-12-16-stage-2d-training.md`).
  - Member initializers (`param W: T = normal(D, D, std: 0.02);`), layers
    built by calling them with members by name, the `param` rule, layer
    cycles reported.
  - `grad(loss, wrt: model)` is a `Model`; layer arithmetic (`+ -` same
    layer, `* /` by a float, `-g`) and `norm(layer)`; `normal`, `uniform`.
  - The sample has a `Model` layer, a `Step` struct, and updates with
    `model - lr * clip_grad(g, max_norm: 1.0)`.
  - With it, the four review fixes: `_T` names, the body hint, constant
    values in labels, the `expand` hint for matmul and `maximum`.
- **Stage 3a (the IR)** (record `2026-12-16-stage-3a-ir.md`), from branch
  `stage-3a` through a pull request, merged once its CI was green.
  - The `efe_ir` crate: `lower`, `lower_source`, `verify`, `print`. SSA with
    `scf`-like regions, slots for `let mut`, `return` as a region terminator,
    `check` ops for gradual values, `dim` ops for sizes read as numbers,
    `tape` on functions with `grad`.
  - `efe ir file.efe` prints the IR (exit codes as `efe check`).
  - The checker gained decision 64's hint, decision 74's rule, decisions
    77–80, and `CheckOutput::untyped_constants` and `weak`.
  - Its record's section 5 lists 32 choices made while building: 1–7, 9–22,
    24, 25 and 27–32 accepted (decision 81); 8, 23 and 26 replaced by
    decisions 77, 79 and 80. Merged through PR #11 (`0f41440`), green on all
    four CI jobs: 532 tests on Linux, Windows and macOS, and a Rust 1.85.1
    build.
- **Stage 3b (the interpreter)** (record
  `2026-12-16-stage-3b-interpreter.md`), merged through PR #12.
  - The `efe_interp` crate: `run`, `Options` (seed, call and block limits,
    the stack backstop), `STACK_SIZE`, `Stats` (`copies`), `Stop`,
    `RuntimeError`, `render`. Bit-exact storage per
    element type, copy-on-write values, weak values, checked integers, IEEE
    rounding to the narrow floats, runtime type checks at calls, returns,
    constructions and `check` ops; xoshiro256** for `normal` and `uniform`.
  - `efe run file.efe [--seed N]` (exit 0/1/2/3), and one stdout writer for
    every command (decision 82).
  - Its record's section 5: all 31 choices decided (decisions 83–86).
- **Stage 3c (training)** (record `2026-12-16-stage-3c-training.md`),
  merged through PR #13.
  - The tape (`efe_interp/src/tape.rs`): leaves at the call of a function
    containing `grad`, one exhaustive recording table, backward in `f64`,
    the 2 GiB size cap (`Options::tape_budget`), nested `grad` an error.
  - The `wrt:` rule in the checker (kind `WrtPath`); `argmax` (prelude);
    `load_idx` (special, `efe_interp/src/idx.rs`); `CheckReason::Loaded`.
  - Gradient checks (`src/gradcheck.rs`, 57 cases through programs, plus a
    completeness test); the CI training test (`efe_cli/tests/training.rs`);
    `examples/mnist_mlp.efe` reached 94.95% (decision 87).
  - Its record's section 5: all 20 choices accepted (decision 88).
- **Efe's name** (decision 89): "the language" replaced everywhere; record
  `2026-12-17-efe-name.md`.
- **Stage 4 (the tiny transformer runs)** (record
  `2026-12-17-stage-4-text.md`).
  - Four special built-ins: `load_bytes` (`efe_interp/src/text.rs`),
    `randint` (Lemire's method, `Rng::below`), `sample` (`temperature:`),
    `print_text` (lossy UTF-8; a built-in the interpreter runs as an op).
    `batch` is gone.
  - `examples/tiny_transformer.efe` has `main`: a config block, bytes,
    learned positions, momentum, random windows, fixed-window evaluation,
    the unigram entropy, generation. Seed 0 (bf16): training 1.9564474,
    held-out 2.104634, against an entropy of 3.309 (decision 103); 3,000
    steps in 224 s in release (13.4 steps a second), 231 s in all.
  - The CI text test (`efe_cli/tests/text.rs`), the `efe ir` determinism
    test, a composite gradient check of the forward pass.
  - Its record's section 5: 22 choices made while building, all accepted
    (decision 104).
  - Went through PR #15 (`stage-4`): the rename commit, the stage commit
    and a wrap-up commit with the CI results. CI was green on all four
    jobs: 646 tests on Linux, Windows and macOS (641 plus `limits.rs` in
    release), and a Rust 1.85.1 build.
- **Stage G1a (the IR contract fix and the `str` core)** (record
  `2026-12-17-g1a-ir-contract-and-str.md`).
  - The IR text: span ends (`@l:c..l:c`), `check %v, reason`, string
    constants through `efe_lexer::escape` (decisions 111, 118).
  - The lexer: `\u{…}` escapes (`InvalidUnicodeEscape`), `escape`.
  - `str`: a built-in type (`prelude::TYPES`), `+`, comparisons by bytes,
    `len`, `s[i]` a `u8`, slices by byte offset with boundary checks
    (`efe_check::text`, at compile time for constant text and offsets),
    no byte writes; in-place appends (lowering reads `s` after the parts;
    `analyze`'s `take_text` and slot rule); `Value::Str(Rc<String>)`.
  - Its record's section 5 lists 19 choices made while building, all
    accepted (decision 121). Choice 19 is a **blocker before the backend
    stage**: appends are linear only for `s = s + …` on a local, while
    `out = emit(out, x)` and `st.out = st.out + x` copy every time
    (quadratic, measured); G1d fixes it (decision 122).
  - Went through PR #16 (`g1a`): the stage commit and a sign-off commit.
    CI was green on all four jobs: 683 tests on Linux, Windows and macOS
    (678 plus `limits.rs` in release), and a Rust 1.85.1 build.
- **Stage G1b (bit operations and integer literals)** (record
  `2026-12-17-g1b-bit-operations.md`).
  - The lexer: `& | ^ << >>` tokens (`Amp`, `Pipe`, `Caret`, `LtLt`,
    `GtGt`; `LonePipe`/`LoneAmpersand` gone); hex, octal and binary literals
    with four new errors; `int_value`, the one reader of literal values.
  - The parser: the five operators between `|>` and `+ -` (D2).
  - The checker (`efe_check::bits`, shared with the interpreter): integers
    only, one type for `& | ^`, any integer count for shifts, counts known
    while checking judged after inference (`shift_counts`), `!` bitwise on
    integers, constants folding through them.
  - The IR: `bitand bitor bitxor shl shr`. The interpreter: every integer
    type, `i4` included; `<<` discards bits, `>>` is arithmetic on signed.
  - Its record's section 5 lists 20 choices made while building, all
    accepted (decision 124). Choice 18: in untyped code a bit operator on
    an untyped number computes it as an `i64` (`x & !0x0F` with a `u8` `x`
    fails there, works typed); the workaround is `!u8(0x0F)`, and G1c adds
    it as a hint (decision 125).
  - Went through PR #17 (`g1b`): the stage commit and a sign-off commit.
    CI was green on all four jobs: 725 tests on Linux, Windows and macOS
    (720 plus `limits.rs` in release), and a Rust 1.85.1 build.
- **Stage G1c (conversions, the bytes bridge, interpolation)** (record
  `2026-12-17-g1c-conversions-and-interpolation.md`).
  - First, the owner's follow-ups: the `!u8(0x0F)` hint on an untyped bit
    result that doesn't fit, carried by the value (`Tensor::bits`, added in
    `value::convert`) so it reaches every conversion, with a differential
    test of 400 random expressions (decision 125); a body without `->` that ends with (or
    `return`s) a value of unknown type is a runtime error (`check`
    reasons `dropped_tail`, `dropped_return`), and `_` is a type (`-> _`)
    (decision 126).
  - `str(x)` (a `convert` to `str`, `print`'s text); `parse_<type>` ×15 and
    `parse_bool` (one IR built-in `parse`); `bytes`, `from_utf8` (naming
    the bad byte), `from_utf8_lossy`; all in `std/prelude.efe`.
  - `f"…"`: one `FStr` token (`efe_lexer::fstr_parts` shared with the
    parser), `ExprKind::Interp`, holes parsed by a boxed sub-parser at the
    outer depth, specs read and checked by `efe_check::fmt` (shared with
    the interpreter), lowered to `add`s and `format %v, %spec`.
  - Paths are any `str`; the sample has `let CORPUS = "…";` and prints with
    `print(from_utf8_lossy(…))`; `print_text` is deprecated in the docs.
  - `examples/strings.efe`: word counts, a formatted table, characters
    against bytes, packing three fields into a `u32` and back.
  - Its record's section 5 lists 22 choices made while building, all
    accepted (decision 127).
  - Timing (release, alone, same day): MNIST medians `main` 7.75 s, G1c
    7.85 s (final build, 12 alternating each; an earlier rotation of 9 each
    gave `main` 7.85, G1b 7.66, G1c 7.54) (94.95%); Tiny Shakespeare back to back `main` 229.9 s,
    G1c 230.4 s (final build, G1c first; an earlier pair, `main` first,
    gave 247.2 s and 232.7 s; one lone run 252.1 s), outputs
    byte-identical (1.9564474 and 2.104634). Ten
    alternating MNIST pairs had shown G1c +0.29 s (t ≈ 2.1); the rotation
    put it fastest. No difference beyond noise; neither that gap nor one
    16.3 s run is explained. Single MNIST runs vary 7.1–9.5 s, so compare
    medians of rotated runs. A freshly copied binary's first launch costs
    1–4 s more (likely Defender): launch a new copy once before timing.
- **Stage G1d (last-use moves, adaptive local constants)** (record
  `2026-12-17-g1d-moves-and-adaptive-lets.md`).
  - Item 0: the decision-125 hint for an untyped top-level constant built
    with bit operators (`let K = 1 << 7;` meeting an `i8`), from the IR
    (`returns_bits`), since its initializer runs typed `i64` ops.
  - Item 1 (decision 122): `efe_interp::moves` (new). A value read once
    moves into its reader (`OWN`); a slot's last read takes it
    (`LAST_READ`, backward liveness, closed-form loop heads since there is
    no `break`/`continue`); a field about to be replaced moves out of its
    struct (`FIELD_OUT`/`TAKE_BASE`) or the slot's struct (`PLACE_OUT`, a
    forward scan in the region). `Value::Moved` marks a hole (reading it is
    an internal error); `Options::moves` turns it all off. The owner's
    measurement, release: helper 0.267 → 0.800 s before, 0.061 → 0.115 s
    after; field 0.216 → 0.760 s, then 0.038 → 0.065 s.
  - Timing against `main` (G1c): MNIST 7.71 s and 7.96 s (no difference,
    94.95% both); Tiny Shakespeare 231.3/236.6 s and 224.9/235.0 s, output
    byte-identical. Quick mode (300 steps): +0.36 s (1.2%) by wall time
    over 8 pairs, equal by CPU time (28.70 vs 28.67 s; moves off 29.81 s).
    A possible ~1% on Shakespeare, not established; cause unknown, not
    profiled.
  - Item 2 (decisions 128–132): an immutable, unannotated `let` of a
    constant expression of an open number kind adapts per use
    (`CheckOutput::adaptive_locals`; IR `adapt %v : T`; the value weak,
    computed where the `let` is). Untyped code too.
  - Its record's section 5 lists 14 choices made while building, all
    accepted (decision 133), and 6 more (15–20) from the review fixes,
    accepted (decision 139).
  - The review fixes (decision 133): an integer constant computed with `/`
    (local or top-level, or naming one) used as a float is a compile error
    (`CheckErrorKind::IntegerDivision`), a runtime error in untyped code
    (`Tensor::idiv`, refused in `adopt` and `common_dtype`; any untyped
    `int / int`, so untyped `x * (7 / 2)` too); a weak literal past `u64` or
    below `i64` fails to compile again. `provenance` (was `returns_bits`)
    follows named constants. 779 tests.
- **Stage G1e (path liveness, weak kinds, constants)** (record
  `2026-12-18-g1e-path-liveness-and-constants.md`), on branch `g1e`.
  - `efe_interp::moves` is one backward liveness pass over places (a slot
    or a value, and a field path; `Held` slots apart from observed paths):
    a value's last use takes it (`Moves::takes`, read with `Frame::at`),
    `LAST_READ`, `FIELD_OUT` (a field of a struct value, its path's last
    use), `PLACE_OUT` (a slot's chain read). `kill_written` subtracts a
    written path from a live path holding it, by the layout. The fuzzer is
    a test (`movefuzz.rs`, 400 by default, `EFE_MOVEFUZZ`).
  - `Dt::Weak(WeakKind)`, written `{integer}`/`{float}`, made only by
    lowering; untyped constants compute weakly (`provenance` gone).
  - `efe_check::consts` evaluates constants' values as the run's weak
    arithmetic does, or gives up; `constant_ranges` reports typed uses that
    can't hold them (`LiteralRange`); `narrow_overflows` is shared with
    literals.
  - The shapes, release, 100k → 200k: state through a struct 0.355 →
    1.031 s before, 0.155 → 0.299 s after; with a `let` 0.368 → 1.080 s,
    then 0.152 → 0.292 s; a field in a branch 0.299 → 0.857 s, then
    0.095 → 0.177 s. The pass: 20 ms (release) on a 4,023-line function.
  - Its record's section 5 lists 11 choices made while building, all
    accepted (decisions 140 and 141). Merged as PR #20 (`0dc3a5b`); CI ran
    789 tests on Linux, Windows and macOS, and a Rust 1.85.1 build.
  - Memory, as in G1b: largest test binary 258.6 MiB committed (unchanged);
    the built suite +0.80 GiB committed; a rebuild from a removed debug
    build +6.06 GiB (330 s), with `-j 2` +0.76 GiB (308 s). The rebuild was
    forced with `cargo clean --profile dev -q`, then `cargo test --workspace
    -q` (`-j 2` added for the second); repeat it that way. README line
    added under the Shakespeare run (decision 138).
  - Timing against `main` (G1d): MNIST medians 7.29/7.27 s (94.95% both);
    Shakespeare full runs 216.1/222.7 s and 223.2/261.4 s (the last with
    the least free memory), outputs byte-identical; quick mode CPU medians
    27.14/27.30 s, G1e 0.09 s less on average over 8 pairs: no difference.
- **The IR reader in Efe** (record `2026-12-23-efe-ir-reader.md`), in `compiler/`:
  `efe run compiler/ir_check.efe -- app.ir` reads, checks and reprints a file.
  `ir/module.efe` documents the tables as the backend's interface. The first
  error stops it with exit status 4, line, column and byte.
- **Checks.** Build, test, fmt, clippy (`-D warnings`) and doc run locally on
  rustc 1.95.0 on Windows, and in CI on Linux, Windows and macOS for every pull
  request. Read a PR's CI jobs before merging it. Only 1.95.0 is installed
  locally, so the 1.85 build is checked only in CI.
- **Tests:** 784 in the workspace (Stage G1e, local; 779 at G1d, 762 at
  G1c, 720 at G1b, 678 at G1a, 641 at Stage 4).
  - lexer 150 (41 unit, 103 integration including 18 string and 17 number
    tests, 6 doctests);
  - parser 149 (8 unit, 138 integration including the 21-test stack suite, 3
    doctests);
  - resolver 101 (8 unit, 92 integration including 9 stack, 2 fuzz and 38
    signature tests, 1 doctest);
  - checker 160 (18 unit, 52 rules, 18 library, 21 layers, 8 Stage 4
    built-ins, 10 `str`, 10 bits, 4 conversions, 3 sample, 12 stack, 3 fuzz,
    1 doctest);
  - IR 40 (12 constructs, 3 sample, 15 verifier, 9 stack, 1 doctest);
  - interpreter 155 (20 unit: 3 gradient checks, 6 generator, 6 rounding, 1
    decoding, 3 parse, 1 move-analysis timing; 17 ops, 14 programs, 10
    errors, 5 limits, 12 tape, 3 `load_idx`, 10 Stage 4 built-ins, 14 `str`,
    11 bits, 13 conversions, 5 returns, 6 untyped bits, 7 moves, 1 movefuzz,
    6 lets, 1 doctest); CI also runs `limits.rs` in release;
  - CLI 29 (5 unit, 22 integration, 1 training, 1 text).
  - The parser's, resolver's and checker's helpers also lower every program
    that checks clean (about 3,000 per run, fuzz included).
- **Sizes on 64-bit targets:** `Token` 56 bytes, `Expr` 64, `Stmt` 200, `Item`
  248, `Type` 80, `Block` 48, `Diagnostic` 88. Stage 2a grew `Type`, and 2c
  `Item` (a function's bounds); the parser's stack use did not change. (2d's
  member initializers live in `LayerMember`, behind a `Vec`, so `Item` is
  unchanged.)
- **Design records** are in `docs/implementations/`:
  - `2026-12-15-lexer-v1.md`;
  - `2026-12-15-nfd-and-invisible-char-hints.md`;
  - `2026-12-15-parser-v1.md`, which also holds the stack measurements and the
    v2 TODOs;
  - `2026-12-15-stage-0-housekeeping.md`;
  - `2026-12-15-stage-1-name-resolution.md`;
  - `2026-12-15-dim-guard-and-ci.md`;
  - `2026-12-16-stage-2a-grammar.md`. Its section 5 lists nine 2a choices,
    all accepted.
  - `2026-12-16-stage-2b-checker.md`. Its section 5 lists 14 choices made while
    building, all accepted. Section 6 has the stack measurements.
  - `2026-12-16-stage-2c-library.md`. Its section 5 lists ten choices made
    while building, all accepted.
  - `2026-12-16-stage-2d-training.md`. Its section 5 lists ten choices made
    while building, all accepted.
  - `2026-12-16-stage-3a-ir.md`. Its section 5 holds C1–C25 as accepted, and
    32 choices made while building, all decided (decision 81).
  - `2026-12-16-stage-3b-interpreter.md`. Its section 5's 31 choices are
    all decided (decisions 83–86). Section 3 has the stack measurement.
  - `2026-12-16-stage-3c-training.md`. Its section 5's 20 choices are
    all accepted (decision 88). Section 3 has the stack re-measured with the tape; section 6
    the MNIST result and the hand-derived gradient.
  - `2026-12-17-efe-name.md`: every place "the language" became "Efe".
  - `2026-12-17-stage-4-text.md`. Section 5 lists 22 choices made while
    building, all accepted (decision 104), and the TODOs found, the
    IR-contract ones first; section 6 the tuning,
    the bf16/f32 curves, the speed, the passage and the CI headroom.
  - `2026-12-17-g1a-ir-contract-and-str.md`. Section 5 lists 19 choices
    made while building, all accepted (decision 121), choice 19 with the
    blocker; section 4 the UTF-8 and append arithmetic; section 6 the
    golden-diff check and the regression check of the append tests.
  - `2026-12-17-g1b-bit-operations.md`. Section 5 lists 20 choices made
    while building, all accepted (decision 124), and G1c's two follow-ups;
    section 4 the two's-complement arithmetic within a width and the tests'
    reference.
  - `2026-12-17-g1c-conversions-and-interpolation.md`. Section 5 lists 22
    choices made while building, all accepted (decision 127); section 4 the
    radix, precision and round-trip arithmetic; section 6 the timing against
    `main` before G1 and PR #18's CI.
  - `2026-12-18-g1e-path-liveness-and-constants.md`. Section 5 lists 11
    choices made while building, all accepted (decisions 140 and 141), and
    the dead-branch behaviour change; section 4 why liveness per
    place stays gen/kill and how the constant evaluation mirrors the run;
    section 6 the shapes, the pass's time, the memory and the timing.
  - `2026-12-18-g2a-enums-and-match.md`. Section 5 lists 23 choices made
    while building: 1 and 2 decided (decisions 150, 151), 3–23 accepted
    (decision 152); section 3 the parser's
    one-frame `match` and the run-time work lists; section 6 the acceptance
    test, the stack bisection and the timing.
  - `2026-12-18-g2b-patterns.md`. Section 5 lists 20 choices made while
    building, all accepted (decision 158); section 4 the interval
    arithmetic of coverage; section 6 the stack regression caught and the
    older constant-chain gap found.
  - `2026-12-17-g1d-moves-and-adaptive-lets.md`. Section 5 lists 14 choices
    made while building, accepted (decision 133), 6 more from the review
    fixes, accepted (decision 139), and the TODOs; section 4 why
    each loop's liveness needs one or two passes, and the deliberate float
    change; section 6 the owner's measurement before and after.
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
  - the checker on `efe_lexer`, `efe_parser` and `efe_resolve`;
  - the CLI on `efe_parser`, `efe_resolve` and `efe_check`, all by path.
- The IR depends on the lexer, parser, resolver and checker; the interpreter
  on those and the IR; the CLI on all of them. The parser, resolver and checker have one dev-dependency, `efe_ir`
  (decision 75), for their test helpers.
- The standard library is `std/prelude.efe` at the workspace root, built into
  `efe_resolve` with `include_str!`.
- `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` in the toolchain.
  The only unsafe exceptions are the test allocators of decisions 208 and
  259.
- `lex` and `parse` never panic, on any input.
- **The lexer is frozen** apart from additive helpers that the owner approves
  (Stage G1 lifts it for its listed changes only, decision 120 D1, and
  Stage G2 for `match` and `=>`, decision 150):
  - its keyword list must not change beyond those (`struct`, `param`,
    `buffer`, `in` and `enum` stay identifiers);
  - `attention.efe` must not change, because the lexer's tests depend on its
    exact bytes. It is in `crates/efe_lexer/tests/fixtures/` since 2026-12-26.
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
    `print`, plus the samples' helpers `embed`, `unembed` and `batch`
    (`batch` was removed in Stage 4, decision 92).
    - `log` is the natural logarithm; output is `print`.
    - A file's own names shadow built-ins.
17. **Dimension variables are implicit in signatures.** An unknown name in a
    function's parameter or return types, or in a layer member's type, declares
    one. Elsewhere a dimension name must be a constant or an existing
    variable.
18. **Rust-style shadowing.** A `let` may reuse any name. Duplicates are errors
    only within one item scope: items, parameters, members, fields, and call
    labels.

Stage 1 review, the guard and CI:

19. **Seven Stage 1 defaults are accepted.** From the Stage 1 record's section
    5:
    - name errors only after a clean parse, as Go does;
    - one item namespace, in any order;
    - only `self.x` field access resolved;
    - labels not resolved;
    - a parameter is never a dimension;
    - no type on `self`;
    - no hint for one-letter names.
20. **A dimension variable named once is an error** (not a warning), with
    "did you mean `T`? Use `_` for an unconstrained dimension". Every use in
    the function or layer counts.
    - Two close single-use names, where either is closest to the other, get
      one error at the later name. The owner accepted this, and also covering
      layer dims.
21. **CI** runs on pull requests and pushes to `main`: Linux, Windows and macOS,
    plus a Rust 1.85 build.
    - Steps run in bash everywhere.
    - It uses only `actions/checkout`, and no third-party actions.
    - Lint and tests use a pinned 1.95.0 (`RUST_VERSION`), the local toolchain;
      the owner accepted the pin. Raise it on purpose.

Stage 2 (type and shape checking), decided before any code:

22. **Dtypes.** Mixing is an error. Two tensors must share a dtype. A scalar
    (rank 0) adapts to a tensor's dtype within its kind: float to float, int
    to int. Ints and floats never mix. Unsuffixed literals take their type from
    context, defaulting to i64 or f32. Conversion is a call to the dtype:
    `f32(x)`. This partly reverses Stage 1's "built-in types are not values":
    a dtype is callable.
23. **Broadcasting: trailing dims, exact.** Scalars combine with anything. A
    lower-rank tensor must equal the other's last dims exactly (`[B, T, H] +
    [H]`). There is no size-1 stretching; `expand(x, B, T, D)` is the
    explicit form. Matmul keeps its own batch rule: `[B, T, D] @ [D, V]`
    gives `[B, T, V]`.
24. **Unknowns match anything** (gradual checking). `_` matches any size, a
    missing rank (`tensor[f32]`) any rank, and an untyped parameter isn't
    checked. Two known sizes that differ are errors.
25. **Built-ins are a library written in Efe:** `std/prelude.efe`, built into
    the checker.
    - The parser gains body-less `fn …;` (library only), rank variables `..S`,
      and dtype variables (a capitalized name in the dtype slot, as in
      `tensor[E; ..S]`). The last two are usable in user signatures too.
    - `print`, `len`, `transpose`, `reshape`, `zeros` and `parameters` keep
      special rules in Rust.
26. **Dimension arithmetic in shapes: `+ - *`.**
    - This answers v2 TODO 2.
    - Dims are compared in a normal form, so `B * T` equals `T * B`, and
      `4 * D` equals 2048.
    - Only plain names get bound at a call, and `/` stays out.
    - Dimension variables are readable as integers in bodies (`zeros(B, T)`,
      `reshape(x, B * T, D)`), which reopens #6.
27. **Struct dims are declared on the struct:**
    `struct Batch[B, T] { x: tensor[f16; B, T]; }`.
    - Uses write `Batch[B, T]`, or plain `Batch` for fresh, unrelated sizes.
    - Layers keep the Stage 1 rule.
28. **`*` scales, `.*` is elementwise.** `*` needs at least one scalar side.
    Tensor times tensor is `.*` (elementwise) or `@` (matmul); `A * B` on two
    tensors is an error with that hint.
29. **Shape errors carry a label after the carets**, as in the owner's example
    (`^^^^ [B, T, D] @ [V, D]: D ≠ V`). That needs an additive renderer helper
    in `efe_lexer`, which the owner approved.
30. **Stage 2 ships as three PRs:**
    - 2a, grammar: parser and resolver additions and the renderer label;
    - 2b, checker: the `efe_check` crate, with built-ins checked loosely;
    - 2c, library: real signatures, with the sample checking clean against a
      golden snapshot.

Stage 2 defaults, announced to the owner before 2b and since implemented and
accepted (decision 48). The name rule among them ended with decision 89:

- **Constants are compared by value** (`D` equals 512). A constant evaluator
  also reports cycles like `let A = A;`.
- **Argument labels are checked** against the callee, and so is mutability of
  assignments.
- **A hint only suggests code the checker accepts.** The owner's example hint
  `h @ W_out.T` needs `.T`; add `x.T` (swap the last two dims) or change the
  hint.
- **The sample changes for strict dtypes.** It needs about six conversions,
  among them the LR schedule's `WARMUP / step`, which is integer division
  today, and a bf16 `causal_mask`.
- **Efe's name.** The owner's Stage 2 text said "Efe", and docs wrote "the
  language" until the owner settled the name. Decision 89 settled it: Efe.

Stage 2a (grammar), decided with the owner:

31. **The single-use guard covers dtype and rank variables everywhere,** the
    library included. The wildcards are `_` (dtype or size) and `..` (any
    dims), so the library writes `fn len(x: tensor[_; ..]) -> i64;`.
32. **A `let` or `for` variable can't take a signature variable's name**
    (`let B = 3;` is an error). It covers a method's parameter named like its
    layer's dimension too; the owner accepted that extension.
33. **Rank and dtype variables are declared only in a function's signature,**
    not in layers or structs (accepted).
34. **`fn f(x: tensor[f16; 2 * N])` resolves in 2a;** the 2b checker reports
    "`N` can't be inferred" (accepted).
35. **The AST growth is accepted:** `Type` 80 bytes, `Stmt` 200, `Item` 224.

The other 2a choices (record section 5: items 1–3 and 5–7) were accepted
later (decision 48).

Stage 2b (the checker), decided with the owner:

36. **A size read as a number is untyped,** like an integer literal: it
    becomes whatever number type its context needs (`i64` by default), so
    `1.0 / sqrt(D)` works.
37. **A scalar is a tensor of rank 0.** `f32` matches `tensor[E; ..S]` with
    an empty `S`, so one library signature covers scalars and tensors.
38. **`x |> f(a, b)` is `f(x, a, b)`,** as in Elixir; `x |> f` is `f(x)`.
39. **`/` on two integers truncates,** as in Rust and C.

40. **Four 2b defaults are accepted:**
    - two typed scalars must share an element type;
    - only `let mut` roots can be assigned (not parameters, constants, loop
      variables or `self`);
    - top-level constants without an annotation stay untyped (Go-like), while
      a local `let k = 3;` is `i64`; so the sample writes `/ WARMUP`, not
      `/ f32(WARMUP)`;
    - a `for` variable takes its bounds' integer type (`i64` for literals).
41. **An `if` without `else` is an error only where its value is used**
    (`let x = if c { 1.0 };`, an argument, a return value). As a statement,
    or the last expression of a body without `->` or of a loop, its value is
    dropped. Implemented with `discard_at` / `take_discard` in the checker.

Stage 2c (the library), decided with the owner:

42. **Bounds are a `where` clause:** `where E: float`, `int` or `number`, on
    any function. A `where` mention counts as a use for the single-use guard
    (amends decision 31). Inside a generic body, `E` may only do what its
    bound allows: an unbounded `E` takes no literal (`x * 0.5` needs
    `float`), numeric operators need `number` (`x + x`), integer uses need
    `int`, and nothing makes `E` a `bool`. This tightened 2b, where such
    bodies passed.
43. **One axis rule, with a known value** (a literal, `-1`, a constant):
    `axis:` on `sum`, `mean`, `max`, `min`, `norm`, `softmax`, `len`, and the
    positions of `transpose(k, -2, -1)`. The plain calls are library
    signatures. The elementwise pair is `maximum(a, b)` / `minimum(a, b)`, as
    in NumPy.
44. **The helpers take the embedding table:** `embed(table, tokens)`,
    `unembed(h, table)`, so widths and vocabularies are checked. The sample
    has an `Embedding` layer (`param table: tensor[bf16; V, D]`) and `V`.
    `batch(i)` stays opaque.
45. **Extras in 2c:** `expand(x, B, T, D)` (size-1 stretching, suggested by
    the size-1 broadcast hint), and the sample shows the 2a forms (generic
    bounded `clip`, `struct Batch[B, N]`).
46. **Announced with the plan:** `zeros`/`ones` adapt like `0.0`, and
    `parameters(…)` is `tensor[_]` until Efe has lists.
47. **Four 2c choices are accepted:** `len` is an untyped integer (adapts
    like a size); an element type no argument determines is unknown in the
    result (also when only a literal sits beside an untyped argument), for
    library and user functions; a `for` variable is integer-only;
    `transpose(x)` with one argument swaps the last two dimensions.

The Stage 2 defaults announced above are implemented: constants compare by
value (with cycles reported), labels and mutability are checked, `x.T`
exists for the hint, and the sample has its six conversions.

48. **Every remaining Stage 2 choice is accepted** (2026-12-16, after 2c
    merged): the 2a record's items 1–3 and 5–7, the 2b record's 2–4, 6–8,
    10 and 12–14, and the 2c record's 3 and 6–10. Among them: `/ % **` are
    elementwise; plain `Batch` has fresh sizes; building a layer is
    unsupported (layers come in as parameters); a size has at most 64 terms;
    a constant used as a size must be an integer; `maximum`/`minimum` are
    rules; `Item` is 248 bytes; bounds are function-only. No Stage 2 choice
    is pending.

Stage 2d (the training model), decided with the owner:

49. **Initializers are `= expr` on a member** (params and buffers). Building
    a layer (`Attention()`, members by name) uses them; a member without one
    must be given. This supersedes decision 48's "building a layer is
    unsupported".
50. **Layer sizes stay implicit:** unknown from outside; construction binds
    them only within the call, and arithmetic checks the layer type. Declared
    layer sizes (`layer Lin[I, O]`) are a recorded TODO.
51. **A gradient has the layer's own type** (params hold gradients, buffers
    are zero). Layer arithmetic: `+ -` between one layer type, `* /` by a
    float scalar, unary `-`, through nested layers; `norm(layer)` is the
    global L2 norm (`f32`). A `param` must be a float tensor or a layer;
    other state is a `buffer`. `grad`'s `wrt:` must be a float tensor or a
    layer.
52. **Four review fixes** (the review itself was never found; the owner
    confirmed these four readings of it):
    a name starting with `_` (`_T`) is exempt from the single-use guard
    (amends decision 20); the missing-body hint is "add a body: `{ … }`";
    labels show a constant's value when it decides a mismatch
    (`4 * D (= 2048) ≠ 2047`); the `expand` hint also covers matmul batch
    dimensions and `maximum`/`minimum`.
53. **Four 2d choices are accepted:** initializers can't read `self` or other
    members; an integer literal scaling a layer adapts to a float (`2 * g`);
    a layer result keeps its left layer operand's buffers; the `_` exemption
    covers struct dimensions too.
54. **Every remaining 2d choice is accepted** (2026-12-16): a member given
    twice is the resolver's `DuplicateArgument`; `layer + unknown` is the
    layer, and a layer with a known non-layer under `+`/`-` is an error;
    `normal` and `uniform` labels are optional untyped floats; a cycle is
    reported once, buffers included; the sample's additions (`future_mask`,
    `rope_frequencies`, `clip_grad`, `Step`, `Model`, `θ`); the `expand`
    hint only with every size known. No Stage 2d choice is pending.

Stage 3 (the IR, the interpreter, training), decided with the owner before
any code (2026-12-16):

55. **IR form:** SSA with structured control flow, like MLIR's `scf`.
    Functions stay functions, every op defines one value, and `if`/`for`/
    `while` stay as nested regions.
56. **`grad` in Stage 3 uses a tape in the interpreter.** Compile-time
    differentiation of the IR is a later stage; the tape will be its oracle.
57. **`efe run file.efe` calls `fn main()`.** A file without `main` is a clear
    error. `efe check` doesn't change.
58. **Data enters through one built-in, `load_idx(path)`** (MNIST's IDX
    format). Its result shape is unknown at compile time and checked at
    runtime against the `let` annotation.
59. **Precision:** ops compute in f32 (f64 for `f64`); each result is rounded
    to its declared dtype when stored. bf16, f16, `f8e4m3`, `f8e5m2` and `i4`
    storage is bit-exact.
60. **Randomness is reproducible:** a fixed default seed, changed with
    `efe run --seed N`; `normal` and `uniform` use one documented std-only
    generator.
61. **Speed:** single-threaded, cache-friendly loops (matmul in i-k-j order).
62. **Three PRs:** 3a IR, 3b interpreter, 3c training.
63. **MNIST is not committed.** The README explains how to download and
    decompress it into a git-ignored `data/`, naming a verified mirror. Tests
    and CI use only tiny IDX files the tests generate.
64. **Review fix:** `zeros`/`ones` keep making floats. Where an integer or
    bool is expected, the error gets the hint "`zeros` makes floats; convert
    it: `i64(zeros(4))`", naming the expected type. Lands in 3a.
65. **Exit codes of `efe run`:** 0 ok, 1 compile errors, 2 usage or a `.efe`
    file that can't be read, 3 any runtime error (a `load_idx` file that
    can't be read or parsed included).
66. **The tape is strict.** It is scoped to the call of the function that
    contains the `grad`; its parameters become leaves on entry; on return the
    tape is dropped and results are detached.
    - The checker enforces `wrt:` at compile time: a parameter of the
      enclosing function (`self` included), or a path of field and member
      accesses from one (`model.mlp`, `data.model`). No indexing and no
      calls. The path must end at a float tensor or a layer; a struct, an
      integer tensor or a buffer is rejected with a hint (for a buffer:
      "buffers aren't trained; make it a param"). The hint for anything else
      is to move the step into a function that takes the model as a
      parameter, as `train_step` does.
    - The rule relies on parameters being immutable; its documentation says
      so, so that mutable parameters, if they ever come, stay out of `wrt:`.
    - A size cap on the tape is a safety net for loops inside one call, with
      a clear error naming the limit.
    - v2 TODOs: `wrt:` on locals; the gradient of a slice (`wrt: W[0]`).
67. **Integer overflow is a checked runtime error,** for every integer dtype,
    with the hint to convert first (`i64(x)`).
68. **Conversions that can't represent the value are runtime errors:** NaN or
    an out-of-range float to an integer, and an integer narrowed out of range
    (`u8(300)`, `i4(9)`).
69. **Narrow-float overflow follows IEEE:** f16, bf16 and e5m2 overflow to
    ±inf; e4m3 has no infinity and saturates to ±448 (OCP's saturating
    mode). NaN stays NaN.
70. **`print`:** arguments separated by one space; a named argument prints as
    `name: value`; strings without quotes; floats as the shortest text that
    reads back to the same value in their own dtype; bools as `true`/`false`;
    tensors as NumPy-style nested brackets, and past 1,000 elements each
    dimension shows its first and last 3 entries around `...`.
71. **Prelude and checker additions for MNIST: only `argmax` and
    `load_idx`.** `argmax(x)` is in the prelude (`-> i64`, a flat index, the
    first on ties) with the `axis:` rule. `load_idx` is special: a string
    literal argument, `tensor[_]` result; an unannotated `let` is allowed.
72. **The CI training test:** a generated, linearly separable dataset (2-D, 2
    classes, 64 examples, tiny IDX files written by the test), a 2→8→2 MLP
    with SGD under `efe run`; the last loss must be at most 10% of the first
    within 200 steps, and training accuracy 100%.
73. **Early `return` is a region terminator,** an alternative to `yield`: the
    last op of its region, checked by the verifier with the function's
    return type. TODO for the compile-time AD stage: a return-elimination
    pass into single-exit regions, tested by running both forms through the
    interpreter and comparing outputs.
74. **`&&` and `||`: the left operand decides.** A scalar `bool` left side
    short-circuits, and then the right side must be a scalar `bool` too: a
    compile error if it is statically a tensor (hint: put the tensor on the
    left, or expand the scalar), a runtime error if that is only known at
    runtime. A tensor left side is elementwise, both sides evaluated. The
    result type never depends on the left side's value. Lands in 3a.
75. **Every test program also lowers.** `efe_ir` is a dev-dependency of the
    parser, resolver, checker and CLI crates (a dev-dependency cycle, which
    Cargo allows for integration tests). Their shared test helpers lower and
    verify every program that checks clean; each `Cargo.toml` says why. The
    `efe_ir` tests also lower `examples/*.efe`.
76. **The plan's choices C1–C25 are accepted, with two changes.** Constants
    are evaluated in dependency order, ties broken by source order (the
    checker accepts forward references). `x[i] = v` writes in place only
    under copy-on-write single ownership, and tensors the tape saved count
    as owners; tests cover `let mut a = b; a[0] = 1;` leaving `b` unchanged
    and an index assignment after a recorded op. `gelu` is documented as the
    tanh approximation, and the 1,000-call limit is tested in a debug build
    on the 8 MiB thread. The C list is in the 3a record, section 5.

Stage 3a, decided with the owner when 3a was reviewed, before its commit:

77. **3a's building choices 1–7 and 9–21 are accepted; 8 is replaced:**
    integer literals whose type is known at compile time must fit it. `fn
    f() -> i8 { 300 }`, `fn f() -> u8 { -1 }`, `let X: i4 = 8;` and a literal
    beyond `i128` are compile errors (`LiteralRange`) giving the type's
    range. A `-` written right before a literal is folded in first, so
    `-8_i4` is fine. Only weak literals (type unknown until runtime) keep
    the runtime check of decision 67.
78. **A layer construction that leaves a size with no source is a checker
    error** at the call (`LayerSize`): `Sq()` where only `W`'s initializer
    reads `Q`, with the hint "pass a member that has it, as in `Sq(W: …)`".
    The runtime op `dim.unbound` stays as a backstop. Declared layer sizes
    (`layer Lin[I, O]`) stay the v2 TODO of decision 50.
79. **3a's choices 22, 24 and 25 are accepted; 23 changed: float literals
    must stay finite.** A literal (integer or float) whose type is a known
    float type and whose value rounds past the type's largest finite value
    (`f8e4m3`'s 448 included) is a compile error (`LiteralRange`), with a
    hint naming that value. Precision loss is fine. Runtime overflow keeps
    decision 69.
80. **Choice 26 fixed: sizes only inside arithmetic are declaration errors.**
    A struct or layer size that appears only inside arithmetic and never as
    a whole dimension is a checker error at its declaration, with a hint.
    **Invariant:** a program that checks clean reaches `dim.unbound` only
    through untyped code. In fact lowering a clean program emits none, and
    every lowering test helper asserts it.

Stage 3b, decided with the owner when it started (2026-12-16):

81. **3a's choices 27–32 are accepted** (both new size errors reuse
    `CannotInfer`; the check at a size's read; one notion of a readable size
    in the checker and the IR; the round-to-nearest-even overflow rule for
    float literals; a literal beyond `i128` typed as a float is too large;
    the no-`dim.unbound` assertion). No 3a choice is pending.
82. **Stdout never panics on a closed pipe.** `efe ir big.efe | head -1`
    panicked ("failed printing to stdout: Broken pipe", exit 101). Every
    stdout write in the CLI (`check`'s `--help`/`--version`, `ir`, and
    `run`'s `print`) goes through one writer that treats `BrokenPipe` as a
    quiet, successful exit (status 0). A CLI test closes the read end early.
    Lands in 3b.
83. **3b's choices 1–25 are accepted,** except 21 and 23, which the owner
    changed (decisions 84 and 85). Choices 26–31 of the 3b record, made
    while carrying those out, are pending.
84. **Depth limits are counts, on a 64 MiB thread (C21 as first
    proposed).** At most 1,000 calls and 5,000 open blocks (`if`/`else`
    branches, loop conditions and bodies, `&&`/`||` right sides; not a
    function's body), so a program stops at the same op in debug and
    release. `efe_interp::STACK_SIZE` is 64 MiB, sized so a debug build
    fits both limits with a wide margin (worst measured 18,861 KiB; 20,779
    KiB after 3c's tape). The
    byte guard (`stack_budget`, 60 MiB) stays only as a backstop no
    program reaches with the default limits (decision 86: a test reaches
    it on purpose). `limits.rs` tests the exact edges; CI runs it in debug and
    release. Replaces 3b choice 21.
85. **A weak value a float type can't hold is a runtime error,** like a
    weak integer out of range: it isn't rounded to infinity or saturated.
    The thresholds are decision 79's (round to nearest, ties to even:
    `f16` 65520 fails, `f8e4m3` 464 becomes 448). Explicit conversions
    (`f16(x)`) keep decision 69. Replaces the float half of 3b choice 23.
    Also asked for with it: the README notes that low-precision values
    print in shortest round-trip form (`f8e4m3`'s 448 prints `450.0`).
86. **3b's choices 26, 27 and 29–31 are accepted; 28 changed:** the stack
    backstop gets a test that reaches it through the public option
    (`Options::stack_budget`) and asserts the "out of stack" error and the
    exit status 3 (landed in 3c). No 3b choice is pending.
87. **C24 kept for MNIST** (batch 100, lr 0.1, 3 epochs, He-normal, zero
    biases, no shuffling, pixels in [0, 1], `--release`), with a check:
    this setup normally reaches about 95–97% test accuracy in 3 epochs; a
    result clearly below 95% must be investigated before merging (re-run
    the gradient checks, compare a hand-derived gradient for one batch),
    and the report shows the per-epoch accuracy. Result on 2026-12-16:
    94.95% (seed 0), 95.01% and 94.66% (seeds 1, 2), 94.87% on average; a
    pure-Python hand-derived gradient for batch 0 matched to `f32`
    precision, and 20 SGD steps matched step by step (4.8e-7 relative).
88. **3c's 20 choices are accepted.** Two notes from the owner: `f64`
    gradients (choice 1) don't simulate low-precision gradient noise; and
    seed 0's 94.95% is the expected MNIST result. The setup (plain SGD, no
    momentum, no shuffling, pixels in [0, 1] but not normalized) sits at
    the low edge of 95–97%, and the independent 20-step reference rules out
    a gradient bug. A run well below it is a regression to investigate.

Efe's name, decided with the owner (2026-12-17, with the Stage 4 brief):

89. **The name is settled: Efe.** It is final, not a working title.
    - In prose (README, design records, this file, doc comments, error
      messages that name the language) write "Efe". Every "the language"
      written while the name was undecided was replaced; the record
      `2026-12-17-efe-name.md` lists each place. Never fall back to "the
      language" as a stand-in for the name.
    - The command, the extension and the crates stay `efe`, `.efe` and
      `efe_*`.
    - Where the bare word is ambiguous or taken (a future GitHub
      organization, website or hashtag), the handle is `efe-lang`, as Go
      uses `golang`. Nothing needs it yet.

Stage 4 (the tiny transformer runs), decided with the owner in the brief
(2026-12-17):

90. **Byte-level tokens.** `load_bytes(path)` (special) returns the file as
    `tensor[u8; _]`; the path is a string literal, as for `load_idx`; a
    `let` annotation's size is checked at runtime (`CheckReason::
    LoadedBytes`). The vocabulary is the 256 byte values. No strings or maps
    in this stage.
91. **Dataset: Tiny Shakespeare,** not committed: the README's download
    commands (from karpathy/char-rnn on GitHub, the copy nanoGPT fetches)
    into the git-ignored `data/tinyshakespeare.txt`, stopping at the first
    failure. CI trains on a small text the test generates.
92. **Random windows:** `randint(low, high, n)` draws `n` reproducible
    integers from the seeded generator. It replaced the placeholder
    `batch(i)`, which left the prelude and every program and golden
    (`examples/attention.efe`, the frozen lexer fixture, still has the word
    as a token: it doesn't parse and never resolved).
93. **Proof of success:** a loss target derived from the data plus
    generated text; `sample(logits, …)` draws a token; `print_text` prints
    bytes as text.
94. **Direction: Efe will self-host its backend.** After Stage 4 come
    general-purpose stages: strings and bit operations; enums and `match`;
    lists, maps and type generics with a memory model; modules and file
    I/O. Then a backend written in Efe, bootstrapped through the
    interpreter and checked by a fixed-point test. Until then: every new
    built-in stays forward-compatible with a later string or bytes type (no
    string semantics a later `str` would contradict), and `efe ir`'s text
    stays deterministic: it becomes the contract between the Rust front end
    and the Efe backend. (Found in Stage 4: the text doesn't print a
    `check` op's reason, so a backend reading it couldn't reproduce those
    messages; see the Stage 4 record's TODOs.)

Stage 4, decided with the owner before code and after the first measured
runs (2026-12-17):

95. **Model size:** the sample's one block (attention + MLP) as written,
    single-head attention as written (`n_heads` only sets the score scale,
    `1/sqrt(d_model / n_heads)`), `d_model` 64, context `T` 64, batch 16,
    vocabulary 256, 3,000 steps.
96. **Two additions beyond what running needs:** a learned position
    embedding (`param pos: tensor[bf16; T, D]` in `Embedding`, added to the
    token embeddings) and SGD with momentum 0.9 (`Step` carries
    `velocity: Model`; `v = velocity * MOMENTUM + clip_grad(g)`, then
    `model - lr * v`). The finite-loss check stays on every step. The
    unused `rope_freqs` buffer (and `rope_frequencies`) and `ROT90` were
    removed. TODOs side by side: multi-head attention, and RoPE instead of
    learned positions. The momentum run's learning rate is its own,
    measured: `BASE_LR` 1.0 with `WARMUP` 200 (the warmup then
    inverse-square-root schedule as written), best of five on the full
    3,000 steps (record section 6).
97. **bf16 kept, by measurement** (three seeds, full runs, final settings):
    training loss bf16 1.956/1.987/1.986, f32 2.012/1.986/1.980; means 1.976
    and 1.993. The owner's 0.02-nat rule should have been one-sided (firing
    only if bf16 is worse) and compared seed means, since the seed-to-seed
    spread (~0.03) is wider than 0.02. All three seeds' curves are in the
    record. Follow-up: f32 master weights with bf16 compute through explicit
    casts, the proper mixed-precision recipe, for longer runs with stronger
    learning-rate decay, where the rounding risk is larger.
98. **The CI test shrinks the shipped sample:** every setting it changes
    (sizes, steps, the data path, the quick dev setting) sits in one marked
    config block at the top of `tiny_transformer.efe`
    (`// ----- Config: begin` … `// ----- Config: end -----`). The test
    replaces the whole block in one substitution and fails if the markers
    are missing, repeated or out of order. The "sample holds the phrase"
    assertion is measured over seeds 0–49 like the loss threshold.
99. **`print_text(x)`, lossy UTF-8:** a `u8` scalar or row, decoded as
    UTF-8 with one U+FFFD per maximal ill-formed subpart (Rust's
    `from_utf8_lossy`, WHATWG), then a line break like `print`. Raw bytes
    were ruled out: Rust's stdout on a Windows console refuses invalid
    UTF-8 (checked: `InvalidData`, "Windows stdio in console mode does not
    support writing non-UTF-8 byte sequences"), which would end `efe run`
    with exit 2. `print` with an option was ruled out too: its named
    arguments already label values (decision 70).
100. **`sample(logits, temperature: t)`:** one `i64` index per row of the
     last dimension (`[..S, V]` gives `tensor[i64; ..S]`); `temperature:`
     is optional (1 by default) and must be finite and above 0 (greedy is
     `argmax`). `top_k:` is a TODO.
101. **The config block's data path is a one-line function,** `fn corpus()
     -> tensor[u8; _] { load_bytes("data/tinyshakespeare.txt") }`: no
     language change (paths stay string literals). **Superseded in G1c**
     (decision 120's D10): `let CORPUS = "…";`, a `str` constant, now
     that `load_bytes` takes any `str` path. The quick dev setting is
     `let QUICK = false;`: true runs 300 steps and a 100-byte sample.
102. **The download ran the README's own command,** exactly as written
     (PowerShell), so the one download also verified the README. The file:
     1,115,394 bytes, MD5 `6fb458f1232090904fb40fe944165e91` (equal to the
     TensorFlow mirror's published hash), SHA-256
     `86c4e6aa9db7c042ec79f339dcb96d42b0075e16b8fc2e86bf0ca57e2dc565ed`
     (recorded in the README). GitHub's ETag for the file is not a hash of
     its content.
103. **The milestone:** final training loss <= 2.309 nats (1.0 below the
     training split's unigram entropy, 3.309) and held-out loss <= 2.409
     (0.9 below), both on fixed windows. **The expected result** is seed
     0's run with the final settings (bf16): training 1.9564474, held-out
     2.104634 (Windows, this machine). The run is deterministic on one
     platform (another system's `exp` and `tanh` may differ in the last
     bit; since 2027-01-01 it is the same on every system, and these numbers
     stayed the same), so any change that moves them here must be explained in its pull
     request, as with MNIST's 94.95%.
104. **All 22 Stage 4 building choices are accepted** (2026-12-17; record
     section 5), among them: `randint` is half-open with `i64` values;
     `print_text` is a built-in the interpreter runs, not a new op kind;
     `load_bytes` is typed `tensor[u8; _]`; nested arrays left the sample;
     the CI phrase has ten distinct bytes; the sample's early stop waits
     for a 100-step mean; the CI loss limit is 0.023. The owner also asked
     that the IR-contract TODOs be ordered with "print a `check` op's
     reason in the IR text" first, since a self-hosted backend needs it. No
     Stage 4 choice is pending.

Stage G1 (strings and bit operations), decided with the owner in the brief
(2026-12-17):

105. **`str` is validated UTF-8,** like Rust's: always valid, stored as
     bytes; `len` and slices use byte offsets. Slicing at a non-character
     boundary is a runtime error (a compile error when the offsets are
     constant). Invalid bytes enter only through an explicit, checked
     conversion.
106. **`str` has value semantics,** under C10: `s = s + t` appends in place
     when `s` has a single owner and copies only when shared. Building
     output in a loop must be amortized linear, with a test that measures it.
107. **Bit operations use Rust's symbols:** `& | ^ << >>` on integer scalars
     and tensors, with Rust's precedence (shifts bind tighter than `&`, then
     `^`, then `|`, all above comparisons, below `+ -`). `!x` is bitwise not
     on integers and logical not on `bool`. A shift count that is negative
     or at least the bit width is a runtime error (a compile error when
     constant), consistent with decision 67. `>>` on signed integers is
     arithmetic. The lexer's lone-`&`/`|` errors and hints are replaced;
     `&&`, `||` and `|>` keep their meaning by maximal munch (`a | |> f`,
     `a|b` tested).
108. **Number to text:** `str(x)` for integers, floats and bools, in the
     shortest round-trip form `print` uses; `parse_i64(s)`, `parse_f64(s)`
     and friends back, with a runtime error naming the text and the target
     type. `print` and `str(x)` must agree.
109. **The bytes bridge (amended before code):** `bytes(s) -> tensor[u8;
     _]`, and **`from_utf8(b)`** from a `u8` tensor, checked (invalid UTF-8
     is a runtime error naming the byte offset), mirroring `bytes(s)`.
     `str(x)` only formats and never decodes, so a `str(b[0])` against
     `str(b[0..1])` trap can't exist. The Stage 4 TODOs retire: `print(s)`
     prints a `str` as text, `print_text` is deprecated (kept working,
     marked in the docs), `tiny_transformer.efe`'s data path (`fn corpus()`;
     the brief said `fn text()`, which doesn't exist) becomes a string
     constant, and `load_bytes`/`load_idx` take any `str` expression.
110. **String interpolation** (`"step {i} loss {l}"`); details in decision
     112.
111. **The IR contract fix:** `efe ir` prints each `check` op's reason, so a
     backend reading the text can reproduce every runtime error message;
     the text stays deterministic, and every string op prints its operands
     unambiguously (escaped string constants).

Stage G1, decided with the owner before code (2026-12-17; the answers came
partly as messages, partly through the question dialogs):

112. **Interpolation:** only `f"…"` strings interpolate; `{{` and `}}` are
     literal braces. The braces hold any one-line expression without a
     string literal. An optional spec, a Rust-style subset (fill and align
     `< > ^`, width, `0` padding, `.N` for floats, `x X b o` for integers),
     starts at the first `:` outside parentheses and brackets, so named
     arguments work (the test: `{mean(softmax(x, axis: 1)):.3}`, decision
     123). Specs are allowed on scalars and `str` only in G1; a spec on a
     tensor is a compile error.
113. **`s[i]` is the `u8` byte at offset `i`;** `s[a..b]` is a `str`.
114. **`<` on `str` compares bytes,** which is code-point order. The docs say
     it isn't locale-aware: Turkish `ı`/`İ` don't sort as a dictionary would.
115. **Iterating over characters waits for G3** (lists).
116. **Integer literals:** hex `0x3F`, binary `0b1010`, octal `0o17`, with
     `_` separators, lowercase prefixes. `017` stays decimal, as in Rust.
117. **Shifts:** `<<` discards the bits it pushes out; only the count is
     checked. The count may be any integer type; the result has the left
     side's type. The principle, for the record: **arithmetic operators are
     checked, bit operators work on bits.** The README must say `<<` is not
     multiplication (use `*` for checked multiplication).
118. **`efe ir` prints span ends:** `@9:5..9:24`, so a backend can draw the
     carets a runtime error draws.
119. **`from_utf8_lossy(b)`** prints the sample's generated text (one U+FFFD
     per ill-formed part, as `print_text` does), so `str` stays valid.
120. **The plan's defaults are accepted, D4 replaced by decision 109:**
     - D1: the lexer freeze is lifted for G1's changes only (five operator
       tokens, `FIXED` 44→49; radix literals; `\u{…}`; interpolated
       strings; `LonePipe`/`LoneAmpersand` removed; new error kinds). The
       keyword list and `examples/attention.efe` don't change.
     - D2: precedence, loosest first: `||` < `&&` < comparisons < `..` <
       `|>` < `|` < `^` < `&` < `<< >>` < `+ -` < `* / % @ .*` < `**`.
     - D3: `& | ^` on `bool` is an error with hints (`&&`, `||`, `!=`); on
       floats an error, and `x ^ 2` on a float hints `**`.
     - D5: `parse_<dtype>` for the 15 dtypes plus `parse_bool`, accepting
       exactly what `str(x)` prints plus a leading `+` (no whitespace, `_`
       or radix); errors name the text and the type; narrow floats round as
       literals do, tested exhaustively for 8- and 16-bit types.
     - D6: radix literals take integer suffixes only; `0x1_f32` and
       `0xA_bf16` are lexer errors (not Rust's silent `0x1F32`); `0X1F` is
       an error with a hint.
     - D7: IR string escapes are the source's (`efe_lexer::escape`).
     - D8: `check %v, reason` (`annotation`, `scalar_logic`, `loaded`,
       `loaded_bytes`).
     - D9: boundary errors at compile time only for constant text and
       offsets.
     - D10: `fn corpus()` becomes `let CORPUS = "…";` inside the config
       block, read with `load_bytes(CORPUS)`; the CI test follows.
     - D11: appends stay in place by lowering `s = s + e1 + … + en` with the
       parts first, then `local.get`, the adds and `local.set` in a row.
     - **The split:** three PRs, G1a (the IR contract fix and the `str`
       core), G1b (bit operations and integer literals), G1c (conversions,
       the bytes bridge, interpolation, `examples/strings.efe`, re-timing).
     - **Baseline before G1** (2026-12-17, release, this machine, `main`):
       MNIST 8.9 s (94.95%), Tiny Shakespeare 272.9 s (1.9564474 and
       2.104634, as recorded). The Stage 4 record says 231 s; the cause of
       the difference isn't established (other commands ran during the
       baseline). Compare G1c against a same-day baseline, run alone.

Stage G1a, decided with the owner at its review (2026-12-17):

121. **G1a's 19 building choices are accepted.** Choice 19 stays as is for
     G1a and is a **blocker before the backend stage**: appends are linear
     only for `s = s + …` on a local variable. The owner's measurement:
     through a helper, 100k → 200k appends took 0.20 s → 0.71 s
     (quadratic), against 0.024 s → 0.044 s for a local. A backend written
     in Efe would build its output through helpers and state structs, so
     this must be fixed first (decision 122).
122. **A small G1d, after G1c: liveness-based moves on last use.** A value
     read for the last time moves instead of being shared, so
     `out = emit(out, x)`, `st.out = st.out + p`, and tensors the same way
     (`x = f(x)`, `st.w[i] = v`), write in place. Those shapes are its
     acceptance tests.
123. **G1c's format test is `{mean(softmax(x, axis: 1)):.3}`:** the colon
     rule (the spec starts at the first `:` outside parentheses and
     brackets) on a scalar.

Stage G1b, decided with the owner at its review (2026-12-17):

124. **G1b's 20 building choices are accepted.**
125. **G1c's first item: a hint for an untyped bit result that doesn't fit.**
     The runtime error ("can't convert -16 to `u8`", choice 18) gets the
     hint to write the type explicitly (`!u8(0x0F)`). The owner's
     differential test of 400 random expressions: 370 matches, 30 such
     errors with no hint, 0 different values. G1c keeps that property
     (typed and untyped give the same value, or untyped fails with the
     hint) as a test.
126. **G1c's second item: a value an untyped function drops.** A
     pre-existing bug, also on `main`: `fn g(x) { x + 1 }` returns `()`,
     silently dropping the value, while the typed version is a compile
     error. When a function with no `->` ends with a value other than `()`
     at runtime, that is a runtime error worded like the compile error.
     **`-> _` declares an unknown return type** (gradual, checked when the
     program runs, as an untyped parameter is), and the error's hint offers
     it.

Stage G1c, decided with the owner at its review (2026-12-17):

127. **G1c's 22 building choices are accepted.**
128. **G1d's scope, planned after G1c merges, two items:**
     1. **Last-use moves** (decision 122): `out = emit(out, x)` and
        `st.out = st.out + p` append in place, which removes the blocker
        of decision 121. The acceptance test is the owner's measurement:
        through a helper, 100k → 200k appends took 0.20 s → 0.71 s
        (quadratic), against 0.024 s → 0.044 s for a local; the helper
        and field shapes must scale linearly like the local.
     2. **An immutable local `let` bound to an unannotated literal or
        constant expression adapts per use,** like a top-level constant:
        `let mask = 0x3F; w & mask` with a `u32` `w` is a compile error
        today, while a top-level `let MASK = 0x3F;` works. `let mut` keeps
        a fixed type (decision 40).

Stage G1d, decided with the owner at its plan (2026-12-17):

129. **An adaptive local stays local, with an IR op `adapt`** (option B).
     Hoisting it to a hidden global would move its evaluation to program
     start: `fn never() { let d = 1 / 0; print(d); } fn main() { print(1); }`
     prints 1 on `main` and must still (a test). `adapt` is the conversion
     `global.get @X : T` already performs, split out.
130. **A use nothing constrains gets the default, `i64` or `f32`** (option
     A), as a top-level constant does (`let T = 1.0 / 3.0; print(T)` prints
     0.33333334). Computed in `f64`, a float `let` with several operations
     changes in the last bit: `let t = 0.1 * 0.1 + 0.2; print(t)` in a
     function printed 0.21000001 and now prints 0.21, as at top level. A
     deliberate change, tested; MNIST (94.95%) and the Shakespeare output
     must stay unchanged.
131. **Only literals, operators and constants adapt** (option A), never a
     call. The record notes that a top-level `let C = sqrt(2.0);` adapts
     while the same line in a function doesn't; that fails at compile time,
     never silently.
132. **Untyped code follows the same rule** (option A), and the
     differential test gains a returned value: `fn k() -> _ { let m = 15; m }`
     with `x + k()` for a `u8` `x` gives 16, as `fn k() -> _ { M }` and
     `fn k() -> _ { 15 }` do on `main`.

Stage G1d, decided with the owner at its review (2026-12-17):

133. **G1d's 14 building choices are accepted, with two fixes before the
     merge:**
     1. An integer constant (local or top-level) whose value comes from a
        `/`, in its expression or through a constant it names (`let r = q +
        1;`), used as a float type is a compile error suggesting `7.0 / 2.0`
        or `f32(q)`: `let q = 7 / 2; x * q` gave 9.0 for an `f32` `x = 3.0`
        while `x * (7 / 2)` gives 10.5, without a warning. In untyped code,
        a runtime error at the use. Integer uses don't change; constants
        without `/` (`WARMUP`) still work with floats. Tests: local and
        top-level `q`, `let HALF = 1 / 2;`, a constant naming `q`, `WARMUP`,
        typed/untyped pairs in the differential test.
     2. A literal past `u64` is a compile error again (`let big =
        99999999999999999999;` compiled on G1d, failing only when run), in
        typed and untyped functions.
     Then push, and merge once all four CI jobs pass.
134. **G1e, a short stage before G2, planned after G1d merges, with
     questions:**
     1. Moves for state passed through a struct: `fn step(st: St) -> St {
        St(out: st.out + "x", n: st.n + 1) }` takes 0.30 → 0.88 s for 100k →
        200k steps, since `st` is read twice (choice 3). Fields each read
        only once should move. Acceptance: this shape and the `let n = st.n
        + 1;` version run in linear time.
     2. Moves across branches (choice 4), including `st.out = if c { st.out
        + p } else { q }`; G2's `match` will use the same path.
     3. Top-level integer constants work like local ones, so `let ALL =
        0xFFFF_FFFF_FFFF_FFFF;` works with a `u64` (choice 11's TODO).
     4. Constant errors at compile time: when a constant's value is known
        while compiling and a typed use can't hold it, report it then, as
        `x + 300` is (`let k = 300;` with a `u8`; `let full = !0;` with a
        `u32`).
     5. The test suite's peak memory on Windows (asked again; measured in
        G1b's record, to confirm with the owner).

Stage G1e, decided with the owner at its plan (2026-12-18):

135. **One backward liveness pass over field paths** (option A) replaces
     G1d's forward scan and also fixes item 1 (in `St(out: st.out + "x",
     n: st.n + 1)` the read of `st.out` is that path's last use).
     Acceptance: G1d's six shapes still make no copy; the state-passing and
     branch shapes run in linear time; the on/off test passes, plus the
     owner's fuzzer (`movefuzz.rs`) as a test. Edges: reading all of `st`
     keeps every `st.…` path live, assigning `st.inner` ends `st.inner.s`,
     a value the next loop iteration needs never moves. Report the pass's
     own time on a large file.
136. **Top-level constants are weak like local ones, integers and floats**
     (option A), but weak values don't print as `_` in the IR, which means
     "type unknown": they print their kind, as the checker's messages do,
     for top-level constants and G1d's local ones alike. The backend needs
     the kind. (The owner wrote `{int}`; the messages write `{integer}`,
     which the IR uses: G1e record choice 6.)
137. **Constant values are checked against typed uses while compiling,
     integers and floats** (option A), reusing the literal range check's
     code so they can't drift: `1e39` as `f32` is refused, `1e-50` stays
     allowed and gives 0.0 as `x * 1e-50` does. A value depending on a
     constant computed by a call keeps the runtime check.
138. **Re-measure the suite's peak memory on G1e's final suite,** the same
     way as G1b (option A). If a rebuild still adds about 3 GiB, the README
     says: build before a long training run, or limit cargo's parallel jobs
     with `-j`.

Stage G1e, decided with the owner at its review (2026-12-18):

139. **G1d's choices 15–20 are accepted.** Choice 15 is the right trade:
     untyped `x * (7 / 2)` fails with an explanation instead of giving 9.0,
     and typed code still gives 10.5.
140. **G1e's choice 11 is accepted, and `{integer}` stays** (choice 6),
     since the checker already writes it. An inline `u8(300)` is already a
     runtime error, so `u8(k)` matching it is consistent; if explicit
     conversions are ever checked while compiling, change literals and
     constants together. Choice 7 and the remaining nine wait for the
     owner's review on Linux; G1e's PR is not merged before that review.

G1e, decided with the owner after the review on Linux (2026-12-18):

141. **G1e merges (PR #20, `0dc3a5b`) and its choices 1–10 are accepted.**
     Follow-ups for G2's first commit, not blocking the merge:
     1. The fuzz test takes the owner's extended generator (`movefuzz2.rs`:
        ten G1e shapes and a seed; 100,000 programs showed no difference on
        G1e), 400 programs by default, an `EFE_MOVEFUZZ_SEED` variable, no
        `/tmp` dump.
     2. Two hints: an overflow past `u64` (`0xFFFF_FFFF_FFFF_FFFF + 1`)
        suggested `i64(x)`, a narrower type (also on `main`), so suggest a
        type that holds the result, or a float past every integer type;
        and the `!0` hint said untyped bit operations "compute as an
        `i64`", but weak values now reach `u64`, so it is reworded.
     3. The G1e record notes that a typed use in a dead branch (`if false {
        x + k }`, `k = 300`, a `u8` `x`) now fails to compile, as `x + 300`
        already did; on `main` it ran.
     Then plan G2 (enums and `match`) with questions.

Stage G2 (enums and `match`), decided with the owner at its plan
(2026-12-18):

142. **Variants have named fields and are written `Shape.Circle`:**
     `enum Shape { Circle(r: f32), Rect(w: f32, h: f32), Empty }`, built
     `Shape.Circle(r: 2.0)` as structs are. Pattern fields bind by name, not
     position: `Shape.Rect(w, h)` binds the fields called `w` and `h` in any
     order, `Rect(w: width)` renames, and an unknown name is an error. G4's
     module paths will also use `.`.
143. **Patterns:** variants, literals (integers, `bool`, `str`) and `|`,
     plus half-open integer range patterns (`0x30..0x3A =>`), since a lexer
     matches bytes by range. Or-patterns don't bind names in G2. A `match`
     on integers or `str` needs a `_` arm; no float patterns.
144. **Recursive enums, no `Option` yet** (it waits for G3's generics).
     Acceptance: a 1,000,000-node `Cons` list can be built, dropped,
     compared and printed without a stack overflow, so none of these
     recurse once per node. A struct that contains itself without an enum
     in between is a compile error.
145. **`match` is an IR op with one region per arm.** The verifier rejects
     a `match` without every variant or a `_` arm. The moves fuzzer gains
     `match` arms.
146. **Range patterns are open-ended, never past the type:** `0x80..`
     reaches the type's end and `..0x30` starts at its beginning; a bound
     outside the type (`0x100` on a `u8`) is a compile error, the rule G1e
     applies to every other use. `..0x80` and `0x80..` together cover a
     `u8`, and the exhaustiveness check must see that (so an integer
     `match` covering its type needs no `_`, amending decision 143).
147. **No bare binding; constants as patterns.** A bare name as a whole arm
     (`n =>`) is an error with the hint to write `_`, so `ZERO =>` can't
     silently bind; a constant whose value is known while compiling is a
     literal pattern or a range bound. An arm that can never match is a
     compile error: a repeated literal, or a range earlier arms already
     cover.
148. **A variant pattern names every field, or `..` for the rest**
     (`Shape.Rect(w, ..)`). Patterns are qualified, as construction is.
149. **`==` and `!=` on enums and structs** give one `bool` when every field
     compares to one (numbers, `bool`, `str`, and such enums and structs);
     a tensor field is a compile error naming it. A value with a NaN field
     isn't equal to itself, as with floats: documented and tested. Compared
     without recursion, so a long list works.

150. **The lexer freeze is lifted for G2's listed changes only** (G2a's
     choice 1, as decision 120 D1 did for G1): `match` becomes a keyword and
     `=>` the token `FatArrow` (`FIXED` 49→51). `enum` stays contextual, an
     identifier to the lexer like `struct`, `param`, `buffer` and `in`: an
     item when a name follows it, a name everywhere else (`let enum = 1;`).
     `examples/attention.efe` doesn't change; the kinds added after it (G1's
     five bit operators, `match`, `=>`) are covered by a fixture of their
     own, `crates/efe_lexer/tests/fixtures/later_tokens.efe`.
151. **An arm's value is an expression** (G2a's choice 2, accepted): an
     assignment or a `return` goes in a block. Written after `=>` without
     one, it is an error whose hint quotes it in a block: `` an assignment
     is a statement: put it in a block, as in `=> { more = false; }` ``.
     G2a's other 21 choices wait for the owner's review on Linux.
152. **G2a merges (PR #21, `79036d5`) and its choices 3–23 are accepted**
     after the owner's review on Linux.
153. **A `_` arm after every value is already covered is unreachable**
     (decision 147 applied, found in the review): `Shape.Circle(r) => r,
     Shape.Rect(..) => 1.0, Shape.Empty => 2.0, _ => 0.0` compiles on G2a,
     and in G2b it is an error whose hint says every variant is already
     covered. The same rule holds for G2b's integer coverage: a `_` after
     `..0x80` and `0x80..` on a `u8`.

Stage G2b, decided with the owner at its plan (2026-12-18):

154. **Constants as patterns, top-level and local:** a top-level constant
     or an immutable local `let` whose value is known while compiling,
     integer, `bool` or `str` (`let KW_FN = "fn";`), so a lexer can name
     its keywords as well as its bytes. Any other name in a pattern is an
     error with the hint to compare it in an `if`.
155. **Or-pattern alternatives that can never match are errors, each:**
     an alternative fully covered by earlier arms, or by earlier
     alternatives of its own arm, is an error at that alternative. Partial
     overlap is fine, and the first arm wins.
156. **`efe ir` prints patterns in the arm header, folded:** each
     alternative with constants replaced by their values, as literals
     (`48 | 50..58 | ..0 => {`, `"fn" => {`, `true => {`). The verifier
     checks coverage with intervals.
157. **`examples/enums.efe` is a tiny front end,** using only what exists
     after G2: a tokenizer matching bytes by range, its tokens in a
     recursive enum (`Toks.Cons(t: Tok, rest: Toks)`, not a list), a
     recursive-descent parser into an `Expr` enum, and an evaluator. Bad
     input (`12 * (3 +)`) ends with a message from the program, not an
     interpreter error. A test checks its output, and it joins the
     examples in the moves on/off test.

158. **G2b merges (PR #22, `45df68f`) and its 20 choices are accepted**
     after the owner's review on Linux.
159. **The older stack gap is fixed in a small change of its own, before
     G3** (branch `const-worklists`): `constant_expr`, `consts::eval`,
     `has_bits` and `has_division` walk with work lists, and a stack test
     checks the shape with the longest chain the parser accepts inside 250
     nested `if`s, on 1 MiB in debug and release.

Stage G3 (lists, maps, generics over types, the memory model), decided
with the owner at its plan (2026-12-18):

160. **A list is written `[…]`, by its items and its context; its type is
     `list[T]`.** Numbers or tensors make a tensor, as before, unless the
     literal stands where a list is expected; any other items make a list.
     The context reaches only a literal in a typed position (an
     annotation, an argument, a field, a return value), never through an
     operator: `let a: list[i64] = [1, 2] + [3, 4];` is a type error, not
     a join. `[]` without an expected type is an error. A tensor literal
     where a list is needed gets the hint `let xs: list[i64] = …`.
161. **Type parameters are declared `[type T]`,** on functions, enums and
     structs alike: `fn first[type T](xs: list[T]) -> T`, `enum
     Option[type T] { Some(v: T), None }`. Sizes and dtypes keep their
     declaration by first use (`T` is the transformer's size variable), so
     an undeclared, misspelled type (`Shap`) stays an error rather than
     becoming a generic. A declared type variable used as a size is an
     error.
162. **Lists change through functions and `xs[i] = v`:** `push`, `pop`,
     `insert` and `remove` return the new list, written in place when it
     is held once (as `s = s + t` is); there are no methods. Discarding
     their result is a compile error with the hint `xs = push(xs, x)`.
     Acceptance: `xs = push(xs, x)` runs in linear time through a local,
     a helper and a field, as G1d's shapes do.
163. **Map keys are comparable values, iterated in insertion order:**
     integers, `bool`, `str`, and enums and structs whose fields all
     compare (decision 149's set), with no float anywhere inside a key,
     nested fields included, since a `NaN` key could be stored but never
     found. Replacing a value keeps the key's position; a key removed and
     inserted again goes to the end.
164. **`m[k]` on a missing key is a runtime error naming the key; `get(m,
     k)` returns `Option[V]`; `has(m, k)` is for code that isn't sure.**
     `m[k] = v` inserts or replaces. Removing a missing key is a runtime
     error naming it, as reading one is; decision 162's discarded-result
     rule covers `remove(m, k)`. Acceptance: counting words with `m[w] =
     m[w] + 1` takes linear time through a local and a field.
165. **`pop` and `remove` return the list without the element; read it
     first:** `let x = last(xs); xs = pop(xs);`, `let x = xs[i]; xs =
     remove(xs, i);`. `last` and `pop` on an empty list are runtime errors.
     Acceptance: a stack loop of `push`, `last` and `pop` takes linear
     time.
166. **`Option` and `Result` are written in Efe in `std/prelude.efe`:**
     `enum Option[type T] { Some(v: T), None }`, `enum Result[type T, type
     E] { Ok(v: T), Err(e: E) }`, matched as any other enum. A program's
     own `Option` or `Result` hides the prelude's instead of clashing with
     it.
167. **A generic body is checked once, with bounds:** `T` may be stored,
     passed, returned and matched, nothing more, unless a bound allows it.
     The bounds are a small built-in set for now, `eq` (compares with `==`)
     and `key` (a map key, decision 163), with no user traits: `fn
     count[type K](xs: list[K]) -> map[K, i64] where K: key`. `where`
     stays contextual after a return type, as `enum` is, so the lexer
     freeze needs no new lift. G3a's record states how generics appear in
     the IR before the contract freezes: one generic function that keeps
     its type parameters, which a backend may specialize later.
168. **Iteration: `for x in xs` walks a list** (the value it had when the
     loop started, by value semantics); `keys(m)` and `values(m)` return
     lists in insertion order; `chars(s)` returns `list[str]`, one code
     point each (decision 115). Acceptance: `for x in xs { xs = push(xs,
     x); }` stops after the original length and copies once, not per step;
     `for x in xs { ys = push(ys, x); }` takes linear time.
169. **Compact values, with targets:** enums and small structs store their
     fields without a whole tensor header each, and lists of scalars store
     plain numbers. Acceptance, measured on Linux and Windows: G2a's
     1,000,000-node list at most 64 bytes per node; a `list[i64]` of
     1,000,000 items at most 16 MB; MNIST at 94.95%, Tiny Shakespeare
     byte-identical, and quick-mode pairs showing no slowdown.
170. **G3 splits into four PRs:** G3a, type parameters, generic enums and
     structs, bounds, `Option` and `Result` in the prelude; G3b, lists,
     `for x in xs`, `chars`, and their acceptance; G3c, maps and their
     acceptance; G3d, the compact values, a PR of its own after maps, so
     the representation change is reviewed alone with its memory, output
     and speed measurements.

G3a, decided with the owner before its checker (2026-12-18):

171. **A type argument nothing else fixes comes from a typed position:**
     an annotation, an argument, a field, a return value, the other
     branch of an `if` or `match`, or the other side of `==` (`if found {
     Option.Some(v: i) } else { Option.None }` and `x == Option.None` need
     no annotation). Anywhere else, a variant that leaves a type parameter
     unfixed is an error with the hint to annotate, as in `let x:
     Option[i64] = …`. The same holds for `[]` (`if c { xs } else { [] }`,
     decision 160); arithmetic operators still pass no context.
172. **Type arguments are inferred only;** a call never names them.
     `first[i64](xs)` gets a hint that type arguments are inferred and to
     annotate the value, not a generic indexing error.
173. **`where` bounds go on functions and on enum and struct
     declarations, with implied bounds:** `struct Counter[type K] where K:
     key { … }`; using `Counter[f32]` is an error at the use; a function
     taking `c: Counter[K]` gets `K: key` from `Counter`'s declaration
     without repeating it.
174. **The prelude's enums appear in `efe ir` only when used,** printed in
     a fixed place: first, in prelude order, so goldens don't depend on
     where a program first mentions `Option`.
175. **A value of a type variable formats like any value** (G3a, asked
     while building): `print(x)`, `str(x)` and `f"{x}"` accept a `T` and go
     through one formatting routine, so they always agree. A format spec on
     a `T` (`f"{x:.3}"`) is a compile error: a spec needs a number or a
     `str` known while compiling, and `T` isn't gradual.
176. **Recursion keeps its type variables,** in types and in calls (G3a,
     asked while building). Inside a generic enum or struct, a type on a
     cycle back to it takes only bare type variables or closed types as
     arguments (`List[T]`, `List[i64]`; `Nest[Option[T]]` is an error with
     the hint `Nest[T]`). A call that can reach its caller again, directly
     or through other functions, likewise gives the callee's type variables
     only bare type variables or closed types (`fn f[type T](x: T) {
     f(Option.Some(v: x)) }` is an error). Otherwise the checker's walks
     never end and decision 167's promise that a backend may specialize
     every generic function can't hold.
177. **`str` formats enums and structs too** (G3a's choice 11, answered
     before its commit): `str(x)` accepts an enum or a struct directly, as
     `print` and `f"{x}"` do, so decision 175's three agree on every enum,
     struct and type variable. G2's rule (`str(s)` an error with the hint
     that `print` shows it) goes. `str` of an enum, a struct or a `T`
     lowers to `format`, as `f"{x}"` does. A tensor of rank 1 or more stays
     an error (decision 109 keeps decoding in `from_utf8`).
178. **Run-time checks of type arguments are G3b's planning question**
     (G3a's choice 18): G3a keeps its behaviour, pinned by its test (an
     enum is checked by its enum only, decision 145; a type variable not at
     all). G3b's plan asks it, since lists face the same question and a
     one-level field check would scan every element of a list on each typed
     call. Its options include values carrying their type arguments from
     construction, so the check costs the same at any size, with "unknown"
     for values untyped code builds without enough information.
179. **G3a is merged** (PR #24, `aba2d10`) and its choices are signed off
     after the owner's review on Linux, except choice 23.
180. **A top-level constant with an unfixed type argument needs an
     annotation** (G3a's choice 23, changed in G3b's first commit): `let N:
     Option[i64] = Option.None;`. Taking the type from the first typed use
     made the function checked second get the error, so reordering
     functions moved it.

G3b, decided with the owner (2026-12-18):

181. **Lists and generic enums carry their type arguments when the program
     runs** (decision 178's question). Non-generic enums don't need to:
     decision 145 covers them, and G3d's 64-byte target is set on G2a's
     non-generic list. In untyped code a generic enum takes its arguments
     from its fields, and building an inconsistent one is a runtime error
     there. Checks are emitted only where a value of unknown static type
     reaches a typed parameter, so typed code pays nothing; the same check
     covers generic functions' type variables (`same(1, "a")` from untyped
     code fails at the call, and a float stops at a `key` bound).
182. **Strings inside records and lists print quoted and escaped**
     (`Q(s: "x, y")`, `["a, b"]`); `print(s)` on a plain string stays raw.
     Tests: `["a, b"]` and `["a", "b"]` print differently, and every
     example's output is unchanged.
183. **Lists compare with `==` by elements,** when the element type
     compares; a list of keys is a `key`. Acceptance: a list nested
     1,000,000 deep is dropped, compared and printed without a stack
     overflow, built both untyped (`let mut l: _ = [1];` then `l = [l]`,
     which also builds a 1,000,000-deep carried type) and typed through
     `enum Tree { Node(kids: list[Tree]), Leaf }`.
184. **List operations beyond decision 162:** slices `xs[a..b]`,
     `concat(xs, ys)`, and `contains`, `index_of` and `reverse` written in
     Efe in the prelude as generic functions, hidden by a program's own
     items as `Option` is. Lists join only with `concat`: `+` on two lists
     is an error with the hint `concat(xs, ys)`, so `+` stays arithmetic.
     Acceptance: `contains`, `reverse` and `xs = concat(xs, ys)` take
     linear time.
185. **The prelude's functions written in Efe appear in `efe ir` only when
     used,** first, in the prelude's order, as decision 174 does for
     `Option`.
186. **G3b splits into two PRs:** G3b, choice 23's change (decision 180)
     first, then lists, quoted strings and the prelude's functions, with
     each list holding a slot for its element type; G3b2, decision 181's
     run-time checks and carried type arguments for lists, generic enums
     and type variables, reviewed alone, as G3d's representation change
     is.
187. **The prelude's Efe functions are checked and lowered once, as their
     own unit, and linked into the programs that use them;** their ops
     print positions in the prelude, marked: `@std:13:5..13:20`. A runtime
     error inside one renders against `std/prelude.efe`, with "called
     from" notes in the user's file. The prelude's text is compiled into
     the binary (`include_str!`), not read from `std/` on disk, so programs
     and their error messages work from any directory; a test runs a
     program using `contains` from a directory without `std/`.
188. **`index_of(xs, x)` returns `Option[i64]`.** A program calling it gets
     `Option`'s layout even if it never names `Option`: "used" (decisions
     174, 185) counts what the functions a program calls use.
189. **The prelude's functions resolve names against the prelude and the
     built-ins only** (G3b's choice 12, changed before its PR): a
     program's own items never reach inside them. Decision 166 hides the
     prelude's items in the program, not the other way round. A program
     with its own `push` still gets the correct `reverse`. Where a
     program's own `Option` hides the prelude's and it calls `index_of`,
     the result is the prelude's `Option`, named `std.Option` in messages,
     values and the IR (`enum @std.Option`).
190. **Moves follow index paths** (G3b's choice 21, fixed before its PR):
     `xs[i] = push(xs[i], v)` moves the item out of the list in `xs` and
     writes it back, as G1d does for fields, when the index is a constant,
     an SSA value (a loop variable, an immutable `let`), or the same `let
     mut` variable unwritten between the read and the write. A path step is
     a field or an index (`moves::Step`, `Key`); an index ends a path. Two
     index steps may alias unless both are different constants, so a read
     is checked against every step it may overlap; an item also moves when
     the next write to the slot refills exactly it before anything reads
     the slot. Release: 10,000 steps 0.020 s, 40,000 steps 0.036 s (1.72 s
     and 20.4 s before). G3c reuses it for `m[k] = push(m[k], v)`.
191. **G3b is merged** (PR #25, `7dd8ad8`) and its 21 choices are signed
     off after the owner's review on Linux (choices 12 and 21 as decisions
     189 and 190).

G3b2, decided with the owner (2026-12-18):

192. **A check of carried type arguments is an IR op at the caller,**
     emitted at every boundary decision 181 names (an argument, a `let`, a
     field, a return) only where the value's static type is unknown or has
     unknown parts. Typed code emits nothing, and `efe ir` shows every
     check, so a backend reproduces each runtime error (decision 111).
193. **A list or generic enum carries its element type's dtype, rank and
     sizes,** the first item fixing the carried type, except for sizes: an
     untyped list's sizes widen to `_` when items differ (a list of
     variable-length sequences is normal in ML), while a different kind,
     dtype or rank is a runtime error at the change. Unknown parts are
     filled in by later items. A typed parameter with a size variable that
     meets `_` sizes checks dtype and rank at the call and leaves sizes to
     the item reads. Boundary checks walk only the parameter's type; `push`
     compares carried types by pointer first, so items of one deep type
     aren't walked again.
194. **G3b2's first commit is the rank limit:** a tensor's rank stops at
     64, as NumPy's does, with a clean error (the TODO below).
195. **A call's checks are one op per call,** `check.call @same(%a, %b)`,
     emitted when any argument's static type is unknown. The typed
     arguments seed the call's binding of its type variables, and the
     unknown ones are checked against it (`same(x, u)` with `x: i64` checks
     `u` against `i64`), with the variables' bounds. The error names the
     clash by argument: "`same`'s `T` is `i64` from its first argument but
     `str` from its second".
196. **Acceptance: a differential test plus the named cases.** Random
     programs pass lists, generic enums and values of type variables across
     calls, `let`s, fields and returns: each typed program that fails to
     compile has an untyped twin whose runtime error is at the same call,
     `let`, field or return (not later inside the callee), and each that
     compiles runs the same untyped. Run like the moves fuzzer: a fixed seed
     and a small count in CI, environment variables for a larger count and
     another seed. The named cases: `same(1, "a")`, a float at a `key`
     bound, and `Option[str]` into `fn get(o: Option[i64])`.
197. **Weak numbers in a list or enum convert, at the change and once at a
     typed boundary** (the owner, after the advisor's review found that
     `f([], 300)` with `fn f(xs: list[u8], x)` printed `[300]`): an item
     joining a list of known element type converts at the change, and a
     list or enum still carrying a weak type converts once where it meets a
     known one, so untyped code matches typed code exactly (refusing or
     tracking ranges would both fail decision 196's test). Conditions:
     (1) in place when the argument is the caller's last use, else the weak
     list keeps its converted copy for that target type, dropped when the
     list changes; acceptance: an untyped loop calling `fn peek(xs:
     list[u8], i: i64) -> u8` 100,000 times on a 100,000-item weak list
     takes linear time; (2) nested lists convert without recursion: a weak
     list nested 1,000,000 deep passes a typed boundary without a stack
     overflow; (3) an error names the item and its value: "item 3 is 300,
     and `u8` holds only 0 to 255"; (4) weak floats round once to the
     target dtype, as typed code rounds its literals.
198. **G3b2 is merged** (PR #26, `513b886`) and its 30 choices are signed
     off after the owner's review on Linux.
199. **G3d's acceptance includes typed code paying nothing for carried
     types.** On Linux, 1,000,000 typed `xs = push(xs, Option.Some(v: i))`
     take 13% more CPU than on `main` (median 0.787 s against 0.696 s, the
     ranges not overlapping), and a typed generic list 3% more. G3d removes
     the per-construction cost (a construction op carries its carried type,
     resolved once when the program is loaded, instead of a per-site
     lookup) and skips `push`'s type comparison when the list's element type
     is fully known. Acceptance: that benchmark within noise of `main`'s
     time.

G3c, decided with the owner (2026-12-19):

200. **A map is written `["a": 1, "b": 2]`, `[:]` when empty,** typed by
     its items or its context as a list literal is (decision 160).
201. **`get_or(m, k, d)` is in the prelude, written in Efe.** The moves
     analysis treats `get_or(m, k, d)` as a read of the path `m[k]`, so
     grouping with `m[k] = push(get_or(m, k, []), v)` reuses decision
     190's move and works in place; if that isn't feasible, document `if
     !has(m, k) { m[k] = []; } m[k] = push(m[k], v);` as the linear form
     instead. Acceptance includes counting and grouping in linear time,
     through a local and a field.
202. **`==` on maps is true for the same pairs, order ignored;** a map
     prints in insertion order with text quoted (decision 182), `[:]` when
     empty. A map is `eq` but not a `key`.
203. **A repeated key in a literal is a compile error when both keys are
     known while compiling;** otherwise the later value wins, at the first
     key's position.
204. **Maps carry their key and value types, as lists do** (decisions 181,
     192–197): a typed boundary compares them in constant time, weak keys
     and values convert, a weak map passed repeatedly to typed code keeps
     its converted copy, and an untyped insert of a key with a float inside,
     or of a key or value of another kind, is an error where it happens.
     From the start, avoiding the cost G3b2's review found: a map's carried
     type comes from its construction op, resolved once when the program is
     loaded, not a per-construction lookup, and an insert into a map whose
     types are fully known skips the comparison. Acceptance: a typed loop
     of 1,000,000 `m[k] = v` inserts within noise of the same loop without
     carried types. Counted since 2026-12-26, because a busy machine stretches a
     time: such a loop makes no comparison, walks over no entry, and allocates
     the same bytes ([record](../docs/implementations/2026-12-26-count-inserts.md)).
205. **`for k in m` is a compile error with the hint `for k in keys(m)`,**
     leaving room for a pair form once tuples exist.
206. **G3c is one PR** (`map[K, V]` through every stage, the literal, the map
     functions, `get_or` and its moves, carried types, the acceptance), then
     G3d.
207. **G3c's further conditions** (the owner, starting the build): a fixed,
     std-only hasher instead of `HashMap`'s random seed, so runs and timings
     reproduce and a backend can match the layout; the moves fuzzer gains
     map statements (`get_or` grouping, aliased keys), the boundary fuzzer
     typed and untyped map twins with weak keys and values; acceptance also
     covers a 1,000,000-entry map built, compared, printed and dropped in
     release, an untyped map nested 1,000,000 deep without recursion, and
     250 nested map literals within 1 MiB in the stack tests. Commit as the
     work goes; open the PR; no merge before the owner's review on Linux.

G3d, decided with the owner (2026-12-19):

208. **Live allocation bytes decide G3d's memory acceptance.** Wrap
     `System` with a counting global allocator in
     `crates/efe_interp/tests/footprint.rs`. This is the repository's first
     unsafe code. Keep the exception in that file's allocator implementation
     alone, in a separate binary with one test because the counter is
     process-wide. Gate on the increase from immediately before construction
     until the completed value is held. Report the build peak too and
     require the exact starting live count after drop. Use the same
     counter on `main` and the candidate. Report Linux and Windows process
     memory without additional unsafe code. A large gap above live bytes
     goes to review and never decides acceptance. Allocator rounding can
     turn a 64-byte request into 80 bytes on Linux, and process deltas
     depend on earlier frees. Work locally toward the limits on Windows.
     No WSL setup or Actions measurements. The owner measures Linux process
     memory in the G3d review. G3d stays local until G3c (#27) has been
     reviewed and merged, then goes up as its own PR.

209. **Store ordinary numeric scalars inline, pack `list[i64]` as eight
     bytes per entry and inline two enum fields beside the declaration.**
     A 16-byte value vector with capacity 1,048,576 costs 16,777,216 bytes
     before its header and cannot meet the 16 MB limit. A two-field enum
     uses 48 bytes of payload and a 16-byte `Rc` header on x86-64. Prepare
     non-generic fieldless variants at load so creating a cons chain does
     not add a separate terminal allocation to the measured build.

210. **G3c's 24 choices are signed off.** The owner reviewed `d7dea5f`
     on Linux and PR #27 merged as `1943174`. Debug and release each
     passed 994 tests. On new seeds, the moves fuzzer passed 100,000
     programs and the boundary fuzzer passed 200,000 without a difference.
     All map probes passed, typed inserts were within 2% of the unchecked
     loop, reviewed counting and grouping forms were linear, and training
     executed the same instructions as `main` with about 2% more wall
     time. See `docs/implementations/2026-12-19-g3c-maps.md`.
     **TODO for decision 190:** `m[i % 100] = push(get_or(m, i % 100, []), i)`
     and `xs[i % 100] = push(xs[i % 100], i)` copy every iteration and run
     quadratically. The list case dates to G3b. Separate occurrences lower
     to distinct SSA values. Recognize identical side-effect-free key
     expressions to recover both moves.

211. **Self-hosting and training roadmap.** The first Efe backend emits
     assembly for x86-64. Keep s390x as a TODO. Measure and improve
     training speed before compiler throughput. Prioritize GPU tensor
     kernels for training performance. Add CPU threads first, then
     multiple GPUs on one machine, then multiple machines. The first OS,
     ABI, assembly dialect, toolchain and GPU platform remain open.

212. **Use instruction counts for G3d's remaining training speed gap.**
     In the owner's Linux review of the G3d PR, compare quick-mode Tiny
     Shakespeare with G3c. If G3d executes no more instructions, count
     its small wall-time gap as code layout. If it executes more, use the
     per-function counts to locate the extra work. The earlier unpinned
     Windows profiles identify the faulty matmul assembly but their
     per-function time deltas are not a matched comparison.

213. **G3d's Linux review passed at `5ad4b89` (PR #29).** Debug passed
     998 tests and release passed 999. Moves fuzzer seed 8675309 passed
     100,000 programs and boundary fuzzer seed 27182818 passed 200,000.
     All five live allocation totals matched Windows and all returned to
     baseline after drop. Decision 199 passed for both typed workloads.
     Quick Tiny Shakespeare was byte-identical and ran about 12% faster
     in four A-B-B-A pairs. Decision 212 passed with 527.57 billion
     instructions against G3c's 587.01 billion (−10.1%). Matmul dropped
     from 136.06 to 70.55 billion. Outside it, G3d added about 6.1 billion
     (+1.35%). The new `Tensor::i128_at` used 11.08 billion, partly offset
     by 4.11 billion fewer in `Data::i128_at`. Resolve the tensor's scalar
     or array representation before element loops in the same PR and
     compare pinned Windows timings again. The G3d implementation record
     holds the raw Linux measurements.

G4, decided with the owner (2026-12-20):

214. **Dotted imports bind their last segment.** `import foo.bar` binds
     `bar`. An optional `as` supplies a different binding. A clash with
     a top-level item in the importing file is a compile error. Module
     identity comes from the file path.
215. **Resolve modules from the entry file's directory.** `foo.bar`
     maps to `foo/bar.efe`. Every module path segment matches its
     on-disk spelling and case, including on Windows. The toolchain
     owns the `std` namespace. Resolve data paths from the process
     working directory.
216. **Top-level items are private by default.** The contextual `pub`
     keyword applies only before a top-level item, like `enum` and
     `struct`. A public item's exposed types must be public. This applies
     to function signatures, struct and layer fields, public layer methods,
     enum variant fields, and annotated or inferred public constant types.
     A public struct exposes all its fields in G4.
217. **Reject import cycles.** List the cycle chain with each import's
     source position. Initialize acyclic dependencies first and
     initialize shared modules once.
218. **Entry arguments follow `--`.** `main(args: list[str])` receives
     only the program arguments after the separator. Non-UTF-8 arguments
     and arguments to a parameterless `main()` are usage errors (2).
     A main returning `Err(e)` prints `e` to stderr and exits 4. Keep
     0 for success, 1 for compile errors and 3 for runtime errors.
219. **Whole-file I/O returns `Result`.** Provide `read_text`,
     `read_bytes`, `write_text` and `write_bytes`. The prelude defines
     the I/O error enum in Efe. Its errors carry the path and invalid
     UTF-8 carries the byte offset as well. Preserve exact bytes,
     including line endings, with no automatic BOM insertion or
     stripping. Use `str` and `tensor[u8; _]`. Record that `list[u8]`
     uses 16-byte value slots on the 64-bit runtime. The file API uses
     byte tensors. Decision 223 sets the deadline for byte-list packing.
     Read and write failures carry a portable `FileIoKind` beside the OS
     message.
220. **Stage output in the destination directory.** Use a recognizably
     named temporary file and clean it up on failure. Replace an
     existing destination only after a successful write. A replacement
     refused because the Windows destination is held open returns an
     I/O error with the original intact. G4 writes do not sync to disk.
221. **File I/O is an ordinary runtime effect.** Use the G3b resolver
     call graph to reject the new file operations in module initializers
     and differentiated execution, including through helpers. Guard
     unresolved call paths in the interpreter. Static and runtime
     diagnostics for the same context use the same message. A function
     taking a gradient is differentiated for its entire invocation. For
     differentiated file effects, the diagnostic suggests doing the file
     operation in the caller.
222. **Compare bytes with a length-first prelude function.** Add
     `same_bytes(a: tensor[u8; _], b: tensor[u8; _]) -> bool` in Efe.
     Return `false` for unequal lengths before comparing elements, and
     test that case. Tensor `==` is elementwise and can fail on unequal
     lengths with `shapes of == don't match: [3] == [2]`. Add conversions
     between `list[u8]` and `tensor[u8; _]` in both directions in the
     same G4 file I/O slice. Preserve length and all bytes in order.
223. **Pack `list[u8]` before Efe emits binary output.** This gates an
     Efe assembler or object-file writer. Text assembly can ship first
     and use an external assembler.
224. **First native target and release packaging.** The demo and first
     native releases target x86-64 Windows, using PE/COFF and the Microsoft
     x64 ABI. Following the Zig-style packaging approach, the release zip
     bundles LLVM's `llvm-mc` and `lld-link` and supplies import libraries
     generated from `.def` files. Record both bundled tools as external
     dependencies. Users need no separate toolchain installation.
     **Long-term TODO:** Build a fully self-hosted toolchain and ecosystem
     in Efe, including an assembler and a Windows executable writer. Packed
     `list[u8]` (decision 223) is the first prerequisite. Use LLVM's output
     as the differential reference for the writer until it matches, then
     drop the bundled tools. A small release-workflow PR can follow the
     pre-freeze work and publish Windows, Linux and macOS zips with examples,
     a README with the SmartScreen note, and SHA-256 checksums.

Pre-freeze follow-ups, decided with the owner (2026-12-21). Decisions
225–231 are also in the directory-cache record
(`docs/implementations/2026-12-21-module-directory-cache.md`):

225. **Scope of the directory-cache PR.** The PR contains the loader code,
     its tests, its implementation record and the G4 record's
     module-loading paragraph rewritten against `main`, and nothing else.
226. **Count directory reads directly.** Count `read_dir` calls in the
     loader state and assert in a test that reads equal the distinct
     directories a load reaches.
227. **Directory-cache measurement protocol.** Use a fresh release build of
     `062380d` as "before". Run A-B-B-A rounds with nothing else running
     and report medians at 1,500, 3,000 and 6,000 modules. Complete the
     record from the template with full verification.
228. **Pre-freeze documentation.** `pre-freeze.md`, the `compiler.md`
     decision 224 edits, `HANDOFF.md` and `runtime.md` land together as
     their own docs PR (`docs/pre-freeze-plan`) after #32 merges. That PR
     also adds these decisions to this log.
229. **Back up and move the directory-cache work.** Commit the uncommitted
     work locally on `codex/module-directory-cache`, without pushing, and
     move its worktree from `target/worktrees/` to a folder beside the
     repository, out of reach of `cargo clean`.
230. **Leftover edits.** Keep the main checkout's leftover G4-record and
     decision 224 edits in the labelled stash `efe-leftovers-2026-12-21`
     until #32, the directory-cache PR and the docs PR have merged. Drop
     it after checking that nothing in it is still needed.
231. **Directory-cache timing evidence.** Keep all three Windows timing
     runs in the record, labelled as disturbed: apps open, background
     activity and a 40-minute suspend. Present their growth ratios as
     shape only. Acceptance rests on the direct read-count test and the
     owner's Linux timings against 0.44, 1.62 and 5.68 s.
232. **Independent toolchain, no demo path.** This supersedes the bundling
     and release parts of decision 224.
     - The first target stays x86-64 Windows with PE/COFF and the
       Microsoft x64 ABI.
     - Nothing from LLVM is bundled, and there are no release zips for now.
     - The backend still emits assembly text first.
     - Efe gets its own assembler and PE executable writer, written in
       Efe. The writer builds the `kernel32.dll` import table.
     - The runtime calls Windows APIs directly and implements its own math
       functions.
     - LLVM's `llvm-mc` is used only in CI, as a byte-for-byte reference
       for Efe's machine code, and is never shipped. Text assembly
       therefore does not ship with an external assembler, as decision 223
       allowed.
     - Packed `list[u8]` (decision 223) comes right after the Efe reader.
     - Release packaging returns once the toolchain is independent (it did with decision 352).

PR 4, the IR freeze candidate, decided with the owner (2026-12-21). These
are also in `docs/implementations/2026-12-21-ir-freeze-candidate.md`:

233. **Where the IR specification lives.** The `efe-ir 1` grammar and
     per-operation reference live in `docs/ir/efe-ir-1.md`. After the
     freeze, that file changes only for wording that leaves the meaning
     alone. Anything else goes into `docs/ir/efe-ir-2.md`.
234. **Canonical input only, written with `-o`.** A reader accepts only the
     canonical bytes the printer writes. `efe ir <file> -o <out>` writes
     those exact bytes, because Windows PowerShell 5.1's `>` saves UTF-16
     with a byte-order mark. The specification documents `-o` as the way
     to produce reader input. Reader errors name what they found
     (byte-order mark, UTF-16, CRLF, tab) and point to `-o`.
     `.gitattributes` already keeps the goldens LF.
235. **Print every missing fact.** Every fact the field audit finds
     missing from the text, such as `Param::size_of`, is printed
     explicitly. Readers never recover meaning by scope reasoning.
236. **Inventory tests, no Rust parser.** Rust tests check that every
     golden starts with `efe-ir 1`, and exhaustive matches over `OpKind`
     and the other IR enums make a new variant fail to compile until the
     reference covers it. The Efe reader in PR 5 stays the first parser.
237. **`efe ir -o` writes like decision 220.** It stages a temporary file
     in the destination directory and replaces `<out>` only after a
     successful write. A compile error or a failed write leaves an
     existing `<out>` intact.
238. **Header, then a blank line.** The text starts with `efe-ir 1`, then
     an empty line, then the declarations. The grammar states exactly what
     a module with no declarations prints.
239. **Commits for PR 4.** Commit each planned piece locally once fmt,
     Clippy and its tests pass, starting with the record and decisions
     233–239. Ask before any push.
240. **Spell an initializer's size parameter `size_of`.** A parameter that
     carries a layer size prints its type and then the size:
     `fn @Lin.init.b(%O: i64 size_of O)`.
241. **Every prelude item is named `std.<name>` in the IR.** Prelude enums,
     structs and functions, and every use of them in types, ops and calls,
     always print as `@std.<name>` (`std.Option[i64]`,
     `enum.new @std.Option.None`, `call @std.contains(…)`). This replaces
     today's spelling, where a prelude enum prints as `@Option` unless the
     program declares its own `Option`. Imported modules are already
     qualified everywhere (`@geo.shapes.Shape`). Only IR names change:
     program output stays `Option.Some(v: 1)`. Because decision 215
     reserves `std`, the prefix also marks which layouts and functions
     are the standard library's.
242. **Function variables go in the declaration brackets.** A function
     declares its dimension, rank and element-type variables in the
     bracket that structs already use, before its type parameters:
     `fn @f[B, ..S, dtype E, type T](…)`.
243. **Type every value defined without an op line.** Match-arm bindings
     and the `for` variable carry ` : ty` right after the value:
     `@std.Option.Some(v: %3 : i64) => {`, `for %3 : i64 in %2 {`.
244. **Fix the list loop variable's type in PR 4, in its own commit.** A
     `for` variable has the type the checker gives it: a range literal's
     bounds' integer type, `i64` for a range value, a list's element type,
     and `unknown` for an `unknown` iterable. Until now lowering typed the
     variable of every loop over a list as `i64`. A test pins every loop
     form, and the record says which analyses read the type.
245. **Reject an untyped float literal past `f64` at compile time.** A
     weak or generic float literal beyond `f64`'s finite range fits no float
     type, so it is a compile error worded like the integer one: "float
     literal `1e400` is too large for any float type; the widest, `f64`,
     holds up to 1.7976931348623157e308" (or "too small", with "down to",
     for a negative one). Valid IR then never holds an unrepresentable
     `{float}` constant. The interpreter's runtime check stays only as a
     backstop.
246. **Exact rounding for the narrow float types gets its own PR before
     PR 5.** It changes no IR text. Until it lands, a typed `f16`, `bf16`,
     `f8e4m3` or `f8e5m2` constant rounds through `f64` (decimal to `f64`,
     then to the type), which is a known deviation from decision 247.
     - That PR adds one integer-only routine for every float type, `f32`
       and `f64` included, so Rust's own parse can check the shared path.
     - The interpreter and the checker's range check both use it.
     - Tests compare it against Rust's parse on `f32` and `f64`. For `f16`,
       `bf16` and the `f8` types, they run at every midpoint (just below,
       exactly at, just above), at each type's largest finite value and
       overflow threshold, and at the smallest subnormal.
247. **What a float constant means.** A float constant keeps its source
     text without underscores.
     - With a concrete float type, or a dtype variable bound when it runs,
       a constant is its exact decimal rounded once, to nearest-even,
       directly to that type, never through `f64`.
     - A `{float}` constant's value is its decimal rounded once to `f64`
       when its `const` runs. `adapt` and `global.get` to another float
       type convert that `f64` with round-to-nearest-even, so a weak
       constant can round twice, by design. Decisions 128 and 136 stand.
     - Decision 137's compile-time check for an adapted constant uses the
       same `f64`-then-convert path, so the check and the run agree at the
       overflow edge.
     - The `float_constants` fixture pins both cases:
       `let x: f32 = 1.000000059604644775390625000001;` is greater than
       1.0, while the same literal through `let c` and through a top-level
       `let G` gives exactly 1.0.
248. **Declared types are named with `@` in types, and an own layer is
     `own @Lin`.**
     - Every struct, enum and layer is written `@Name` wherever a type names
       it, as layouts, ops and calls already do: `%v: @f32`, `list[@Lin]`,
       `@std.Option[i64]`, `@geo.shapes.Shape`.
     - The view of a layer from its own methods, where its dimensions are
       fixed sizes, is `own @Lin`, as in `%self: own @Lin`.
     - A bare word in a type is then always a built-in, an IR word such as
       `own`, or a variable from the function's brackets.
     - Before this, a program's `struct f32` and the built-in `f32` printed
       the same. The `type_names` fixture pins the difference.
249. **Type arguments spell the two unknowns apart.** As a type argument,
     `unknown` is anything and `_` is a scalar of unknown element type, as
     both already are when they are a whole type: `list[unknown]`,
     `list[_]`. As a size or a tensor's element type, `_` is unknown, as
     before. The two behave differently in a run-time check, and both
     printed `list[_]`.
250. **`::` separates an item from its members.** `.` separates modules
     and the item; `::` comes before a layer's method (`@Lin::forward`),
     a member's initializer (`@Lin::init::b`) and an enum's variant
     (`@Shape::Circle`, `@std.Option::Some`), wherever they are named. A
     layer `Lin` and a module `Lin`, or an enum `Shape` and a module
     `Shape`, printed the same names before. Only IR text changes: program
     output and diagnostics stay `Option.Some(v: 1)`. The inventory test
     asserts that function names, and type names, are unique in a module's
     IR.
251. **A size that names a constant is `@N`.** `tensor[f32; @N]`, as in
     `global.get @N`, also when imported (`@geo.N`) and inside a size
     expression (`@N + 1`). A bare size is always a variable: from the
     function's or layout's brackets, or one of the function's own layer's
     sizes.
252. **Fix the two lowering leaks in PR 4, one commit each.**
     - (a) A match arm's bindings take the matched value's type arguments.
       They had the enum's own type variable.
     - (b) A size, rank or element type the checker inferred for one call
       and left open, or a callee's own variable, is written as unknown in
       the caller. A program that passed a later check only through the
       leak now fails it, as the annotated program does.
     - The verifier rejects any leftover inference variable, and any
       variable not declared in the function's or layout's brackets or by
       the function's own layer.
253. **A declaration's sizes hold across its members.** `struct.new` and
     `layer.new` check every member against its declared type, with one
     binding of the declaration's sizes made afresh for each value built.
     What a list, map or generic value carries counts, not only a plain
     tensor's shape.
     - A write to a field checks the value against the field's type with
       the sizes and arguments the struct's static type knows
       (`check %u, field : tensor[f32; 2]` for a `Q[2]`), whatever the
       field's type is. Before, a write from untyped code was checked only
       where the type carried something.
     - Where a size isn't known statically, `field_set` checks the
       resulting value with one fresh binding, as `struct.new` does. A
       layer's sizes are never in its type, so its writes always do.
     - The cost is one shape or carried-type comparison per member. A list
       or map is never scanned, so one that carries `_` for its items'
       size passes.
254. **Checks for items entering a list or map get their own PR before
     PR 5,** because they change what the IR contains. Today
     `l[0] = u`, `push(l, u)` and `m["b"] = u` accept a size-3 tensor into
     size-2 items, while an annotated literal rejects it.
     - Audit every way an item enters: `index_set`, `push`, map inserts,
       `get_or`'s default, and every other built-in or prelude function
       that stores one.
     - Lowering emits a check against the static item type where the
       value's own type leaves something open, and none where the types
       already prove it, so typed loops keep today's IR and speed.
     - Rerun the append and grouping scaling tests, the footprint gates
       and movefuzz.
     - Until then the specification says what these ops check today, and
       that it changes before the freeze.
255. **PR 4b also covers `where` constraints and containers that carry no
     item size.** Both decide what a backend can trust in the text, so both
     are settled before PR 5.
     - `where E: float` on an element-type variable is printed in the IR and
       checked at run time for untyped callers, as a commit of its own.
       Every other `where` constraint is audited the same way.
     - A list or map that doesn't carry its items' size passes for one that
       names it, and reading an item then gives a value of another size than
       the line's type says. How to fix it is **open**. The owner prefers a
       constant-time check when an item is read (indexing, loops, `get`,
       match bindings) and the container doesn't carry the size its static
       type claims. The options come with their cost on the hot loops.
     - Until then the specification says plainly that an item's static size
       isn't guaranteed in this case.
     - PRs 4a and 4b start only after PR 4 has been reviewed.
256. **A type parameter can't take a word that IR types write bare.**
     `range`, `never`, `unknown` and `own` are rejected on functions,
     methods, structs and enums, with the message and help line of `str` and
     `list`. In `fn g[type unknown](x: unknown, u)`, both parameters printed
     `unknown`, the first meaning the variable and the second any type.
     - The list comes from the bare words in the type grammar of
       `docs/ir/efe-ir-1.md`. A test fails if a word is added there that a
       type parameter can still take.
     - `own` always stands before an `@`, so it was never ambiguous. It is
       reserved for clarity.
     - A size variable may have any of these names, since its position tells
       it apart. An element-type variable starts with a capital.
257. **`parse_<type>` rounds once too, and its work is bounded.** `parse_f16`,
     `parse_bf16`, `parse_f8e4m3` and `parse_f8e5m2` use the routine of
     decision 246, so text and literals read the same. Because they read
     outside text:
     - overflow and underflow are decided from the decimal exponent before
       any big integer is built, and the exponent saturates while it is read;
     - only as many significant digits are kept as the type can need, plus a
       sticky flag for any nonzero digit after them. Leading and trailing
       zeros don't defeat this.
     - Tests: `1e1000000000`, `1e-1000000000`, `0e1000000000`, a million
       digits, `0.` with a million zeros and a digit, a halfway case decided
       only by its last, very distant digit, and negative zero.
258. **One integer-only routine with a short path.** When the digits and the
     power of ten fit, the routine divides in 128-bit integers, otherwise in
     big integers. Both end in the same rounding step. Tests force both paths
     on the same inputs, the exact boundary where the short path stops
     included, and compare `f32` and `f64` with Rust's parse on random inputs
     from a recorded seed. Loop and training costs are reported before and
     after. If a common literal such as `0.1` or `1e-5` gets clearly slower,
     the owner hears of it before the push.
259. **Tests of linear time count allocated bytes, not seconds.** Decision
     208's exception grows by one test binary with its own counting
     allocator. It counts per thread, because tests in one binary run in
     parallel, and counts `realloc` as well as `alloc`. Library crates keep
     `#![forbid(unsafe_code)]`.
260. **A test that guards against scanning counts comparisons.** A scan
     allocates nothing, so allocated bytes can't see it. The loop test in
     `members.rs` counts the type comparisons the check makes, through a
     counter that isn't public, and so does any other test of this kind.
     - Every converted test is shown to fail with the quadratic behaviour
       it was written for put back; for `members.rs` that is an item scan.
     - The string, list and map tests of the same pattern change in the same
       commit. The map-insert overhead test and the lexer's 5-second limit
       measure something else and keep their clocks.
261. **Every write to a variable whose slot has a type is checked,** annotated
     or inferred, as a commit of its own in PR 4b. `let mut n = 1; n = u;`
     left `"text"` in `local $n: i64`. The check is the one an annotated `let`
     gets, and none is emitted where the types already prove it. This
     replaces the G3b2 stage's choice to leave assignments out.
262. **A join is typed by what every branch guarantees.** An unknown branch
     makes the open part unknown, so a later annotation is checked:
     `let n = if c { u } else { 1_i64 }; let m: i64 = n;` stored `"text"` in
     `m`. This covers `if`, `match`, nested blocks and every other op that
     yields. If it changes a golden, or costs a typed hot loop anything, the
     owner sees it first.
263. **A struct's or enum's `where` clause is checked where a value is built
     or written,** by `struct.new`, `enum.new` and `field_set`, and only for
     declarations that have one. This replaces choice 9 of the G3b2 record,
     "bounds are held at calls only".
264. **The read options are measured with and without a struct's sizes in the
     carried type.** Lists of structs without sizes must cost nothing extra,
     and reads in a hot loop are measured. Nothing runs while CI or a review
     needs the machine.
265. **A new check reason, `item`,** for every value that enters a list, map
     or generic enum, the items of a literal included. For a map the error
     says whether the key or the value is wrong. If checking on read needs a
     reason of its own, its name is settled in PR 4b too, before the freeze.
266. **A soundness mode for tests.** The interpreter compares every op's
     result, every slot and every block argument with its printed type, in
     constant time, and fails on a mismatch. It runs over all goldens, the
     examples and both fuzzers, and boundaryfuzz also passes untyped values
     through assignments, joins, containers and fields. The rule to prove: a
     value always fits its printed type, except where the specification lists
     an exception. What it finds goes to the owner as one batch. PR 4b's code
     waits until #36 is merged.
267. **An integer literal or a weak integer variable where a float is wanted
     is a float.** `sqrt(1 / 4)` gives 0.5, as it does with a type annotation,
     and `let a = 9; print(sqrt(a));` works. `let a = 1 / 4; sqrt(a)` stays a
     compile error, `print(1 / 4)` still prints 0, and a typed integer such as
     `sqrt(1_i64)` stays an error.
268. **A generic call converts its untyped arguments to the type the call
     settles on.** `get_or(m, "z", u)` of a `map[str, u8]` with `u` 200 gives
     a `u8`. A value that can't become that type fails at the call, naming the
     argument and the type. This replaces the part of decision 197 that left
     such a value to the next typed boundary. If only untyped arguments could
     settle the type, the result is unknown.
269. **A type that isn't guaranteed is printed as unknown, even where a
     compile error is lost.** `let n = if c { u } else { 1.5 }; let m: i64 =
     n;` fails when that branch runs. Where the expected type is known
     directly (an annotated `let`, a return, an argument, a field), each known
     branch still fails to compile.
270. **An empty list or map and `Option.None` fit any item type.** Corrected by
     decision 306: a typed place doesn't give them one, and only one whose line
     doesn't write the type in full carries none.
271. **How the fourteen causes are fixed.** One commit per cause, a shared
     root first, each with its tests passing. After each, the soundness mode
     runs over the goldens and a short fuzz run, and the record says which
     causes are left.
     - Typed programs keep their IR: every golden line that changes is listed
       with its cause, and the owner sees any new check in the transformer or
       MNIST examples.
     - Every program of the test suite whose compile error is lost or becomes
       a run-time error is listed.
     - No program gives an internal toolchain error, and the fuzzers fail on
       one.
     - At the end the mode reports nothing on the goldens, the examples and
       both fuzzers with fresh seeds, except what the specification lists. It
       is part of the normal test suite, with a short fuzz run.
     - A new cause joins the list and is fixed too, unless it needs a decision
       about the language.
272. **An item is checked when it is read, and a carried type has a struct's
     sizes.** A container may carry a size its printed type names as unknown,
     and may cross a boundary like that. An item read from it never does: it
     is matched with its printed type at the read, and a mismatch is a runtime
     error there that names the container's type and the item's. A list of
     sized structs carries their sizes, so reading one costs nothing extra.
     Refusing or scanning such a container at the boundary, and printing the
     item's size as unknown, were measured and not taken. This settles
     decisions 255 and 264.
273. **The check on read is part of what the reading ops mean.** No op and no
     reason is printed for it, so typed programs keep their IR. The
     specification lists every op and call it applies to, what is compared and
     when it can be skipped, and what every op that takes a whole container
     does. The inventory test fails if an op that reads an item is missing
     from that list. The soundness mode accepts only the exceptions the
     specification lists.
274. **Two effects of the freeze rules on typed programs are intended.** The
     value of a whole number in a `let mut`, a list or a map is no size, so
     decision 269 covers `let mut n = 2; let t: tensor[f32; 3] = ones(n);`:
     it compiles, and fails when it runs. And `fn total(h: Held[N], …)`,
     looping over `h.l`, stops at an item of another size than the first,
     since each item is printed `tensor[f32; N]`. A function for items of any
     size takes `list[tensor[f32; _]]`.
275. **The Efe reader lives in `compiler/` at the root.** `compiler/ir_check.efe`
     is its entry file and `compiler/ir/` holds its modules. The backend's
     entry file goes beside it later and imports the same modules.
276. **The reader's data are numbered tables, with one enum variant per op.**
     Types, values, ops and regions are numbers into tables, and each distinct
     type is stored once. One-field structs (`TypeId`, `ValueId`, `OpId`,
     `RegionId`) keep the kinds of number apart if their cost is acceptable:
     measure them against plain `i64` and show the owner before settling. Every
     op keeps its source location and its position in the IR file, since the
     backend's errors need both. The tables are documented as an interface:
     what each number means, which orders are guaranteed, and what a backend may
     rely on.
277. **The reader's printer rebuilds everything except names and constant
     digits.** Those two are checked against the grammar as they are read, so a
     spelling that isn't canonical is rejected, not copied through. Value
     numbers and slot suffixes are recomputed and compared with the text. The
     Rust test compares the bytes, not only the Efe program. A test shows that
     the gate isn't trivial: it changes one stored field at a time (a type, a
     size term, a location, an operand) before printing, and the comparison
     must fail.
278. **The reader stops at the first error, with exit status 4.** No input may
     cause a runtime error (3) or an internal error. Mutated goldens test it,
     with bytes and lines deleted, inserted, swapped and truncated and the seed
     recorded: each either prints a proper error or is a valid file that
     reprints exactly.
279. **The reader checks what the Rust verifier checks.** The record lists every
     verifier rule with its sentence in the specification, its check in the
     reader and its invalid test file. A rule missing one of the three is a
     finding. The reader also runs over the IR of the existing fuzzers'
     programs, and must accept and exactly reprint everything the Rust
     verifier accepts.
280. **The specification's gaps are fixed first, in PR 5.** The reader is
     written from the specification, not from the Rust printer, and every place
     where the specification isn't enough is a finding to fix there. A gap that
     only a change to the printed IR or its meaning can close goes to the owner.
281. **The reader runs in `cargo test --workspace`.** It adds less than about 60
     seconds in debug on the slowest CI job, and the owner gets the real
     figures. If it goes over, the normal run gets fewer mutations, never fewer
     goldens.
282. **What freezes `efe-ir 1`, and what guards it.** Files that `EFE_BLESS`
     can't touch pin a copy of the goldens and the inventory: every op,
     built-in, option, type form, check reason, bound and declaration form, and
     the specification's grammar blocks. A test fails if anything is added,
     removed or renamed. After the freeze wording may be clarified, but a new
     form, a removed form or a changed meaning goes into `efe-ir 2`. Before the
     freeze the owner gets a list of what the plan after it (packed `list[u8]`,
     the backend, compile-time autodiff) would need as a new op or type. The
     freeze is its own last commit, added only after the owner's Linux review of
     the draft PR and their confirmation.
283. **The reader's numbers are one-field structs** (`TypeId`, `ValueId`,
     `OpId`, `RegionId`). Measured, they cost 1.4 to 1.8 µs and about 340 bytes
     more per op when the tables are built, where reading a line of IR takes
     roughly 300 µs.
284. **Float bits and wrapping arithmetic join `efe-ir 1`, in a PR of their
     own before the freeze.** The runtime will be written in Efe, and `rng.rs`
     and `map.rs` need wrapping 64-bit multiplication. The operations that
     compile-time autodiff may need (summing down to another tensor's shape,
     adding at repeated indices, choosing by a mask) wait for the autodiff
     stage: no design says yet which ones the pass uses, and a guess frozen now
     would stay. They then bring `efe-ir 2`.
285. **Names.** `to_bits(x)`, and one function per type to go back, such as
     `f32_from_bits(b)`, because 16 bits can be an `f16` or a `bf16`. The IR has
     one `from_bits`, which takes its type from the line as `parse` does.
     Wrapping is `wrapping_add`, `wrapping_sub` and `wrapping_mul`, for every
     integer type, modulo 2^width.
286. **`to_bits` takes signed integers too**, `i8` to `i64`, and gives the
     unsigned integer of the same width. `i8_from_bits` to `i64_from_bits` go
     back. An unsigned integer is returned unchanged, so generic code can call
     it on any type that has an unsigned type of its width. `i4` and `bool` are
     errors. Where the element type is a variable or unknown, the result's
     element type is printed as unknown.
287. **A number without a type is an error in them, with no default,** since the
     width decides the answer. A literal beside a typed value takes its type and
     must fit it, as with `+`. Tensors work element by element, and wrapping
     broadcasts as `+` does.
288. **`to_bits` of a value that `grad` differentiates is a runtime error**, not
     a silent zero, because `f32_from_bits(to_bits(x))` gives `x` back. The error
     names `to_bits` and says how to avoid it.
289. **A `let mut` variable has a type, so it is never "a number without a
     type"** (corrects an example of decision 287). The question card for
     decision 287 gave `let mut h = 5; wrapping_mul(h, 3)` as an error. That was
     wrong: `h` is an `i64` slot, so the call runs as `i64`, in typed and
     untyped code alike. What has no type is a literal, `let a = 5`, `len(x)`
     and a size such as `N`.
290. **`to_bits` refuses every float the gradient function was given**, and what
     is computed from them, whether or not it is the target of the `grad` (makes
     decision 288 exact). It is what the tape records, and a backend can follow
     it without looking ahead to `wrt:`.
291. **An operand must fit the type it takes before it wraps**, a typed number
     beside a tensor too. This differs from `+`, which checks only its result:
     on a `u8` tensor `[200, 1]`, `t + -1_i64` is `[199, 0]`, and
     `wrapping_add(t, -1_i64)` is an error. Without it, 300 would become 44.
292. **The moved-field bug gets a PR of its own**, after this one and before the
     freeze commit. The rule to prove is that moving a value never changes a
     program's result or its errors. The [pre-freeze plan](../docs/self-hosting/pre-freeze.md) lists what the
     PR covers.
293. **A constant is computed after every constant it needs**, also through the
     functions it calls, directly or not, across modules, and a cycle is a
     compile error that shows the path (`N` → `f` → `M` → `g` → `N`). Source
     order stays wherever the dependencies allow it, so no golden changes. A
     constant of type `()` works, as a local variable of that type does. Both
     fixes get a PR of their own before the freeze commit.
294. **A cycle through a branch that never runs is an error too**, so whether a
     program is accepted doesn't depend on values. The hint suggests passing the
     value as an argument or splitting the function.
295. **The IR states and guarantees it.** No function that a global's body can
     reach reads that global or a later one, and the Rust verifier checks it.
     The Efe reader gets the same check, with invalid files, in PR 5 after this
     PR merges.
296. **A method found by name counts once a value of its layer can exist**:
     some constant needs code that makes one, since before `main` no other
     exists. Counting every method of that name rejected programs that run
     today. The search repeats, because such a method can make another layer.
     Making a layer counts its members' initializers and what they call, and it
     doesn't matter where the layer is held. Record:
     `2026-12-24-constant-order.md`.
297. **A loop variable of unknown type takes its bounds' type** when the program
     runs, as the README and the IR's specification already said. Until now it was
     always an `i64` there. Two typed bounds must have the same type, a literal
     takes the other's, and two literals give `i64`. A range keeps its bounds'
     types when it is passed around. A known type stays as it is, whatever the
     bounds are, and the printed IR doesn't change.
298. **A range that its loop variable can't hold is an error before the first
     step.** Only the first and last integers must fit, the last being the end
     minus one. An empty range is never an error for its size.
299. **An integer becomes the nearest value of a float type, rounded once** with
     ties to even (F4 of the list of what must settle before the freeze). `bf16`
     went through `f64` and could be off by one step above 2^53.
300. **A size past `i64` fits no dimension.** It was skipped as if it weren't
     known, so any tensor was accepted. A size is computed in `i64` as it is
     printed, and every step counts, as in ordinary arithmetic and in the checker.
     Every dimension is between 0 and the largest `i64`, of an empty tensor too.
     A size that names an unbound variable says nothing, whatever the rest of it
     is: until then `A * D` was 0 with `A` 0, and `A * D - C * D` cancelled.
301. **`sum` of nothing is `0.0`**, along an axis too, and so is `norm` of an empty
     tensor. `sum([-0.0])` stays `-0.0` (F12 of the freeze list).
302. **`max`, `min`, `maximum` and `minimum` give the first of two equal numbers**,
     by an explicit comparison, since the standard library's choice between `0.0`
     and `-0.0` differs by platform. A NaN still wins (F13).
303. **A `get_or` that is read in place counts as the call it is written as**, and
     as the block that the `match` in it opens, in that order and with the same
     errors. Moves must not decide where a program stops (F14).
304. **`maximum` and `minimum` convert their operands as `+` does, and then
     compare** (F15): below `f64`, both become an `f32` first. The gradient sees
     the same ties. Of integers, only the result must fit. Record for 297 to 304:
     `2026-12-24-large-integers.md`.
305. **A lookup in a map refuses every key that `m[k] = v` would** (F16): a key of
     another type, one that can't be a key (a float inside counts also where the
     rest of its type is unknown), and one whose type an untyped key in the map
     doesn't fit, whether or not the map holds an equal number. The one
     exception is an untyped integer that the map's type can't hold: the map
     doesn't have it. `==` of two maps is another question: decision 311.
     Record: `2026-12-24-map-keys.md`. The specification says so in the owner's
     words, in PR 5.
306. **The meanings that the specification left open are part of `efe-ir 1`** (F1 to
     F13, F16 to F18 of the lists from the backend and runtime plans; F2 and F4 are
     decisions 297 to 299, F12 and F13 301 and 302, F16 305). Each sentence was run as a
     program and is kept as a test, `spec_text.rs`. Record:
     `2026-12-23-efe-ir-reader.md`, "The other freeze points".
     - F1 corrects decision 270: an empty list or map carries its item type only if
       the line that made it writes that type in full, where a size may be `_` and
       the rank is known: `tensor[f32]` and a shape with `..` aren't in full. An
       enum carries something for each type parameter by itself: what its line writes,
       if that is in full and has no `_`, or else what its fields show (F17). What
       carries nothing keeps carrying nothing in any typed place. In both rules a
       struct's or an enum's name without brackets has the sizes `_` and `unknown`
       type arguments, and a layer's name is always in full.
     - F3: `array` of values that aren't tensors is a list.
     - F5: how structs, enums, lists and maps compare, and what is an error there.
     - F6: a map keeps the order in which its keys were first added.
     - F7: the shapes of `matmul`. A batch dimension of size 1 isn't stretched.
     - F8: a pattern number that the value's type can't hold is an error only if the
       match reaches it.
     - F9: at least 1,000 open calls and 5,000 open blocks.
     - F10: the math functions give Annex F's special values. Their last bits stay
       with the interpreter.
     - F11: `matmul` rounds each product before adding it, so nothing is fused. The
       order in which it adds is left to the interpreter.
     - Decision 309: `matmul` and `unembed` add their products to `0.0`, so a result
       whose products are all `-0.0` is `0.0`, where `sum` of them is `-0.0`.
     - F18: only `convert` makes a float from a weak integer that `div` gives. The
       operators but `@`, the unary ones, `round`, `floor`, `ceil`, `reshape` and
       `index_set` pass that on, and shifts only from the left. Any other result may
       become a float.
307. **An `array` of untyped integers that don't all fit an `i64` is a runtime
     error** in `efe-ir 1`. The later fix belongs in the checker, which can give
     the array its type from `u64(…)`, so the meaning of the IR doesn't change.
308. **Types are compared at any depth, and no comparison of types recurses once
     per level.** The seed stopped at 256 levels, and at 64 structs in each other.
     The specification has no limit. Only the text of an error is cut off with `…`.
     A conversion remembers the types it has settled, so a deep value costs the
     same at each level. Record: `2026-12-24-deep-types.md`.
310. **The values of two maps compare from first to last**, in the left map's
     order, each one completely before the next. Every key is looked up first, so
     a missing key gives `false` before any value is compared.
311. **`==` of two maps compares what their keys hold, and not the types they
     carry.** Two empty lists, two `Option.None`, or `Result.Ok(v: 1)` of
     `Result[i64, u8]` and of `Result[i64, str]` are equal, although a lookup of one
     in the other's map is an error (305). Keys of different kinds, declarations or
     number types still differ. The seed did this already, and the specification says
     it in the owner's words. (309 is under 306.)
312. **`remove` of a value of unknown type prints `unknown` and takes any key**,
     since it may be the list's or the map's. It printed `list[unknown]` also for
     a map, and a key such as `"a"` didn't compile. With a known list or map
     nothing changes. In untyped code, a function of a list, a map or a `str`
     that gets something else says what it takes and what it got, never "internal
     error". The specification describes both forms among the built-ins that the
     prelude doesn't declare. Record: `2026-12-25-remove-of-unknown.md`.
313. **An untyped integer's value alone decides its type.** It is an `i64` if
     that holds it, otherwise a `u64`, and an untyped tensor is a `u64` one only
     if an element needs it. `!`, `<<` and `>>` use the operand's type by that
     rule, and a write uses the tensor's before the write. `-`, `abs`, `sum`,
     `max`, `min` and `@` of untyped integers alone are exact, and the result
     must fit one of the two types. The run took the type in which it happened to
     store the operand, so `!C` gave 2^64 - 9 where the checker had -9. `[…]` of
     untyped integers alone stays an `i64` tensor.
     Section 9 of the specification states it. Record: `2026-12-25-weak-integers.md`.
314. **Untyped arguments settle an element-type variable `E` together**, where no
     typed one does. A float makes it `f32`, or `f64` if a finite value is beyond
     the finite range of `f32`. Integers alone make it `i64`, or `u64` if one is
     above `i64`, and `f32` with `E: float`. A negative one beside one above `i64`,
     a float with `E: int` and an integer from `/` with a float are errors. Then
     every such argument has the type `E`, in any order. Untyped items in a list,
     map, enum or generic struct whose type names `E` count like arguments; the
     owner approved that this changes programs that ran. An empty container that
     carries no item type settles nothing, and one that carries a type counts as
     its items would. Inside the function, such a container converts its items too
     wherever it meets a type that names `E`: `return`, `let`, an assignment, a
     field, an item of a list or map. The test `written_types.rs` compares every
     place with the type written out. A type variable `T` still leaves its weak
     arguments and items weak, and typed code keeps its rule. Record: the same.
315. **`@` on integers is exact, typed or not.** Only the result has to fit, so the
     order of the products doesn't matter, and an error names the exact result.
     Record: the same.
316. **The pinned goldens bind the reader, not the compiler.** The compiler may
     lower a program differently within `efe-ir 1`. The pinned copies and the
     pinned inventory change only with `efe-ir 2`. For PR 5's freeze.
317. **`HANDOFF.md` is gone.** No PR updates or recreates it. What was still true and
     stood only there is in the README ("How to change Efe safely", "Verification
     before a PR"). The next action stands in `docs/self-hosting/pre-freeze.md` and
     here. Notes for handing work to another session stay outside the repository.
318. **CI reads the reader's rule files in its release step.** Of the reader tests'
     98 CPU seconds in debug, these 271 files took 62 and the random changes 5, so
     fewer random changes couldn't keep the tests under decision 281's 60 seconds.
     The test is ignored in debug, with the release command in its text, and it
     fails unless it read all 271. The 40 files of the random changes stay.
319. **`efe-ir 1` is frozen.** A new, a removed or a changed form needs `efe-ir 2`, and
     so does any changed meaning. After the freeze only the specification's wording
     may get clearer. `crates/efe_ir/tests/efe-ir-1/` holds exact copies of the 41
     goldens of the commit before, and the list of forms. A test compares the copies
     with a list of their names, so none can go missing, and one fails for an added,
     a removed or a renamed form. `EFE_BLESS` writes neither. The owner merges every
     PR themself.
320. **A PR that changes `docs/ir/efe-ir-1.md` says for each changed sentence why its
     meaning stays the same.** The owner's rule since the freeze. The PR of the
     toolchain's documents does the same for the two contracts.
321. **The order of the toolchain's PRs,** the owner's: the documents, the fix of F19,
     packed `list[u8]`, the executable writer, the assembler, the check against `llvm-mc`, the backend's
     increment 1, the math functions. Each is a draft PR of its own into `main`, the
     outside reviewer checks it, and the owner merges. Agents don't merge. The assembler
     merges without the 28 instructions and the AVX2 and F16C table that aren't written
     yet. Its PR lists them in `assembly.md`, with a test that each gives an error with
     its place. The check against `llvm-mc` is a Rust test without Python, in a PR and a
     workflow of its own, and it never skips silently. `docs/self-hosting/compiler.md`
     says what each PR needs. A rule of `assembly.md` or `object.md` changes only with the
     owner's decision. Record: `2026-12-25-toolchain-documents.md`. Decisions 348, 349 and 351 change
     what comes after the backend's increment 1.
322. **The backend's design,** the owner's answers D1 to D11 in
     `docs/self-hosting/backend.md`, section 2: the module `raw`, plain reference counts
     with moves, two words for `unknown`, the interpreter's limits and error texts, SSE2
     with AVX2 and F16C only for tensors and never a fused multiply-add, tensors row
     after row, one body for a generic function, unwind tables, arguments on the stack,
     and small `u8` and `bool` tensors before self-compilation. The owner also accepted
     the 16 points in which increment 1 departs from the first text (section 14 there).
323–334. **What follows from it,** in the table of the record
     `2026-12-24-backend-design.md`, where they were backend-design-1 to 12: containers
     store by the type they carry (323), items enter as a code and a payload (324), drops
     are decided when compiling (325), dead objects form a chain (326), the running place
     is a number in the frame (327), the AVX2 check is printed only where it's needed
     (328), at most 64 MiB of stack (329), all counts in one file (330), one unwind record
     (331), stack probes from 4,096 bytes on (332), a write tests for a part that moved
     out (333), and what the third net refuses (334).
335. **Only `u8` joins `i64` as an element type that a list packs,** the owner, 2026-12-24
     (packed-1). A `list[u8]` takes one byte per item in the interpreter (decision 223), and
     1,000,000 items take at most 2,000,000 live bytes, which `footprint.rs` checks. A list
     whose numbers have no type yet stays unpacked. Record: `2026-12-24-packed-byte-lists.md`.
336. **`bytes_to_list` and `list_to_bytes` keep their Efe bodies,** the owner, 2026-12-24
     (packed-2). Making them built-ins would change the IR. Record:
     `2026-12-24-packed-byte-lists.md`.
337. **An error of `==` between a `list[i64]` and a list of tensors names what the program
     compared,** the owner, 2026-12-24: the list, or the struct with its field, as for every
     other item type. Record: `2026-12-24-packed-byte-lists.md`.
338. **Draft 9 of the object contract,** the owner, 2026-12-25: the executable writer refuses
     three more kinds of unwind record, since a program with one can crash or never end. No
     `Addr64` stands in `.xdata`. The frame register is 5, `rbp`, or none. "A record with a
     frame register has the offset 0, its last two steps are one of kind 3 and a push of
     register 5, and no other step is a push." The writer can't catch a record that fits
     another function; the backend's own test covers that. In `docs/self-hosting/object.md`,
     with the reasons in `docs/implementations/2026-12-24-pe-writer.md` (pe-9).
339. **Three sentences of the assembly contract,** the owner, 2026-12-26, which say what the
     assembler's parser already did. Of `.L<number>`: "The number is decimal, without a leading
     zero, because it is a part of the name." Of an offset behind a name: "As in `disp`, `n`
     itself has no sign." Of the file: "The last line ends in LF too." No text is accepted or
     refused that wasn't before. In `docs/self-hosting/assembly.md`, with a test of its own.
     Record: `2026-12-24-assembler-parser.md`.
340. **Increment 1 of the backend departs from the design in 16 places,** accepted by the owner,
     2026-12-24. Those that a user can see: a program that could open more than 5,000 blocks is
     refused until increment 2 counts them. Until increment 5 an error of stdout shows Windows'
     number and not its text, and arguments for a `main` without a parameter are ignored. The whole
     list is in `2026-12-24-backend-increment-1.md`.
341. **A native program writes each `print` at once, at its end,** the owner, 2026-12-25, as the
     interpreter does. It is one write if the text fits the buffer. So a program whose reader leaves
     early ends as in the interpreter. A program never changes the console's code page, because that
     would outlast it. Record: `2026-12-24-backend-increment-1.md` (backend-15).
342. **A constant that doesn't fit stops a native program only where the program gets to it,** the owner,
     2026-12-26, as in the interpreter: `i8(300)` in a branch that never runs stops nothing. Its value is
     checked while compiling. For a power past 128 bits the interpreter's hint was wrong and `backend.md`
     right, so the interpreter changed (#60). Record: `2026-12-26-backend-whole-numbers.md`, with the
     decisions backend-31 to backend-37 on how whole numbers are built.
343. **`cargo test` keeps ten tests of the native backend, and CI's release step runs all of them,** the
     owner, 2026-12-26, for the time that CI takes. That step has Rust's overflow checks on, which a
     release build lacks otherwise. After a change of the backend, the assembler or the runtime, run
     it by hand too; the command is in `docs/reference.md`. Record: `2026-12-26-backend-whole-numbers.md`.
347. **An operation that needs a type must come after the line that settles it.** `[]`, `[:]`
     and `Option.None` leave a type open (decision 171). An operator, a field, an index,
     `len`, a condition and the like on such a value is an error at that place if only a
     later line settles the type. The error names the value, and its hint writes out the
     line with the type. `==` and `!=` settle the type instead, as decision 171 says. The
     owner asked for the error; before, these programs passed `efe check` and ended in an
     internal error. **Code that never runs is treated like all other code, which is a
     change:** a few programs with such an operation, or with a type mistake, after a
     `return` ran before and are refused now. The owner's condition is that a program that
     runs may be refused only for something in code that never runs.
     Record: `2026-12-25-settled-later.md`.
348. **`**` on floats comes with the backend's increment 8, not 2,** the owner, 2026-12-26. In increment
     2 it couldn't print what the interpreter prints, which uses the system's C library, and nothing in
     the compiler needs it. The math functions become row 15 of the order in
     `docs/self-hosting/compiler.md`. The interpreter's switch to them is row 16, a PR of its own. It may
     change the last digits of printed results, but no golden. Both can be prepared beside increment 2.
     This changes the order of decision 321. Record: `2026-12-26-increment-2-rules.md`, also for 349 to 351.
349. **The 22 SSE instructions that increment 2 needs, with 46 forms, are a PR of their own,** the owner,
     2026-12-26: row 8 of the order, after the check against `llvm-mc`, which compares them, and before
     the step with `f32` and `f64`. The assembler's PR stays as it is.
350. **A range that needs an object is refused until the increment that brings it,** the owner,
     2026-12-26: one in a `let mut`, from an `if` or a `match`, or in a global comes with 3, one that a
     generic function takes or gives back with 4, and one of an untyped function with 7. A range that
     only a `for`, a `print` or a slice of the same function reads directly has no object.
351. **Increment 2 comes in six steps, each a PR of its own, and copies the interpreter where the design
     was silent,** the owner, 2026-12-26: the order of a loop's errors, what opens a block, how floats
     print, and all error texts, also the one at 2^63 and 2^64, which lacks the `.0`. In
     `docs/self-hosting/backend.md`, sections 4, 7, 9, 10 and 12.
352. **Version 0.1.0 is a preview, and release packaging is back,** the owner, 2026-12-26: the checker and
     the interpreter for Windows, Linux and macOS, and native `.exe` files as an experimental part. This
     ends the pause of decision 232, because the way from the IR to the `.exe` is now Efe's own. In order:
     the project files; the README, a guide and its test, and then the README's translations; `efe build`;
     the release workflow, which starts only when the owner pushes the tag; the website. In
     `docs/self-hosting/compiler.md`.
353. **The compiler and the runtime are built into `efe`,** the owner, 2026-12-26, like the standard library:
     one file works from any folder, and the compiler always fits its `efe`. All steps of `efe build` run in
     one go. The 2 to 3 seconds for a small program are good enough for 0.1.0.
354. **`efe build` shows the first place that it can't compile yet,** the owner, 2026-12-26, in words for
     somebody who only knows the guide: "`efe build` can't compile this yet", the line with a mark, and what
     is covered. The IR's words follow in a note, for bug reports. A mistake in the program looks as in `efe
     check`. The READMEs say how many programs can be built, and a test keeps the number right.
355. **On Linux and macOS, `efe build` writes the Windows `.exe` too,** the owner, 2026-12-26. The last line
     says that it is a program for Windows, and a test compares the bytes on all three systems.
356. **`efe build app.efe` writes `app.exe` into the current folder,** the owner, 2026-12-26, and replaces an
     older one. `-o` names another file, and `--keep` also leaves the IR and the assembly text beside it. A
     failed build leaves an old file as it was, and a source file is never overwritten. "Experimental" is one
     word in the last line, and whole sentences in the help, the README and the message of decision 354.
     Record of 353 to 356: `docs/implementations/2026-12-26-efe-build.md`.
357. **0.1.0 has four files,** the owner, 2026-12-26 (decision 361 replaces the Linux part): Windows x86-64 with
     its C runtime inside, macOS for Apple and for Intel processors, and a static Linux x86-64 (musl). The
     static Linux build is tried first. If a test fails there because of digits, the work stops and the owner
     decides: no test is loosened, and no expected digit changes.
358. **A zip is small and has a start page,** the owner, 2026-12-26: `efe`, the examples, `START.txt`,
     `LICENSE`, `NOTICE` and the licences of what is built in. `START.txt` says that the file isn't signed, and
     what was tested only on GitHub's machines. A step that it gives for macOS applies to this one program and
     never to the whole system. One file has the SHA-256 checksums of all four zips.
359. **The owner's tag starts a release, and it stays a draft until the owner publishes it,** the owner,
     2026-12-26. Each zip is unpacked and tested on the machine that built it, and the Linux one also on Ubuntu
     22.04. Only the job that makes the draft may write. A pull request never makes a release, and if one
     exists for the tag, the workflow stops and overwrites nothing. Agents never push the tag or publish.
360. **"Get started" in the four READMEs changes in a pull request of its own,** the owner, 2026-12-26, merged
     after the release is public, so that it never points to a file that doesn't exist.
361. **The Linux file is a normal build from a container of Ubuntu 20.04,** the owner, 2026-12-26, in place of
     the static one of 357. The trial's numbers are the reason: the static build passed every test, but 335 of
     28,000 results had other digits, and bigger programs took 1.26 to 1.5 times as long. The container is
     pinned by its digest and has the Rust version of `ci.yml`. CI fails if the file needs a glibc above 2.31
     or a new library. `START.txt` names the systems, and says that Alpine and older ones need a build from
     source.
     Record of 357 to 361: `docs/implementations/2026-12-26-release-workflow.md`.
362. **Only shipping 0.1.0 counts now,** the owner, 2026-12-26. All other technical work rests until the owner says
     otherwise: no step 2 of the backend's increment 2, no new language features, no extra refactoring. A problem outside
     the release becomes a known limitation or a TODO. It is fixed only if it makes a downloaded file fail, print
     something wrong or endanger a user.
363. **Decision 362 is lifted for two pieces of work only,** the owner, 2026-12-28: step 2 of the backend's increment 2
     (row 10: `match`, `for` and the block counter), and the math functions (row 15). Each is a pull request of its own,
     and they are made side by side. Everything else of 362 still holds, and step 3 waits for the owner. The interpreter
     didn't switch to the math functions then: that is row 16, done on 2027-01-01.
364. **Where main can do more than the version to download, a text says both, and the download comes first,** the owner,
     2026-12-28. The four READMEs name how many of their programs 0.1.0 can build, and then how many main can. The same
     holds for every other place on main that says what `efe build` covers, such as the guide and `docs/reference.md`: a
     reader with 0.1.0 has to see what works only on main. `release/README.md` says that the next release goes back to
     one number.
- **TODO:** find out why the static Linux build with musl is slower (decision 361). Another way for later is a
  static build with glibc inside (`+crt-static`): the outside reviewer tried it on Ubuntu 24.04 with glibc
  2.39. None of 28,000 results differed, the speed was about the same, and 1,481 tests passed. The owner didn't
  choose it for 0.1.0, because of the duties of glibc's licence, the LGPL.
365. **`pow64` gets one more term, and its comment promises 0.68 ulp,** the owner, 2026-12-29. `**` in `f64` was off by up to 0.6414
     ulp near `x` = 1.0078, where the comment promised 0.62. The series of the logarithm now goes up to `r^10/10`. The largest
     error found since is 0.5905, and 0.68 is proven by hand. The owner's limit for `f64` stays 1 ulp. Record: math-14 in
     `docs/implementations/2026-12-24-runtime-math.md`.
366. **Step 3 of the backend's increment 2 may start,** the owner, 2026-12-29, after merging rows 10 (#71) and 15 (#70): globals and
     weak integers (row 11), with the check of untyped constants that step 2 left for it. The rest of 362 still holds. Step 4
     and row 16 wait for the owner.
367. **The order of the plans in `docs/roadmap.md`,** the owner, 2026-12-29: items 1 and 2 together (parsing that can fail gently,
     `assert` and an own message), then 12 (lists of layers), then 11 with "Save and load" (pretrained weights), then 5 (file
     permissions). The other eight have no order. All of it comes after the steps that are planned now, and 362 still holds.
368. **The hint "this number has no type yet" of `efe build` goes, unless step 4 needs it,** the owner, 2026-12-29, after merging
     step 3 (#74). It does: step 4 still refuses an untyped `1.5` that becomes an `f32` while the program runs, and there a type
     helps. So it stays until step 5, and step 4 has to teach it floats. The message for `let F = 1.5;` says that decimal numbers aren't
     covered. Record: `2026-12-29-decimal-numbers-message.md`. **With step 5 it is gone** (2027-01-01).
369. **Step 4 of the backend's increment 2 may start,** the owner, 2026-12-29, after merging #75: `f32` and `f64` (row 12). The
     rest of 362 still holds. Steps 5 and 6 and row 16 wait for the owner.
370. **A plain constant without a type becomes an `f32` while compiling,** the owner, 2026-12-29: it is rounded to `f64` first and then to
     `f32`, as `efe run` does, and its digits are never parsed as an `f32`. Step 5 brought what step 4 still refused: a computed value, and a
     constant outside functions.
371. **The hint for an untyped float that step 4 refuses says `f32(F)`,** the owner, 2026-12-29. A type at the declaration can change
     results, and fails where `F` is also an `f64`. The code that looked for a whole type goes, with its tests.
372. **An untyped float is one word in a native program,** the owner, 2026-12-29, like an `f64`, since in typed code it is always a float.
     A whole number made by `/` that would become one is an error, so its mark is checked before the code is dropped.
373. **The rest of the native backend is built in waves,** the owner, 2027-01-01, after merging #76: increments 2 to 9 of
     `backend.md`, several parts at the same time, with security in every wave. This replaces decisions 362 and 369, which let no
     technical work start. One draft PR for each wave, which the owner merges. Items 7 and 8 of `docs/roadmap.md` move forward,
     and the signed files of item 7 stay open, since there is no certificate.
374. **Control Flow Guard is decided with increment 7,** the owner, 2027-01-01. Efe's generated code has no call through a register before. Until
     then the documents say that it is missing.
375. **Only the newest release gets security fixes, and no time is promised,** the owner, 2027-01-01. It stands in `SECURITY.md`.
376. **The error for a whole number made by `/` that becomes a float without a type is put into plain words,** the owner, 2027-01-01:
     ``an integer computed with `/` can't become a float: integer division rounds toward zero``, with the hint ``write the division with
     floats, as in `7.0 / 2.0`, or convert it explicitly with `f64(…)` ``. The interpreter and the native runtime change together.
377. **Efe's parser is fuzzed with `cargo-fuzz`, for one hour each night on `main`,** the owner, 2027-01-01. It lives in `fuzz/`, outside the
     product, with a lock file of its own that pins its three packages (`libfuzzer-sys`, `arbitrary`, `cc`). The workflow may only read. Its results are
     public, which is fine for the parser. Before anything that handles memory or a stranger's files is fuzzed, the owner decides how a serious
     finding stays private. The seven packages of Efe still have no dependency.
378. **Errors show hidden characters in a visible form,** such as `\u{1b}`, the owner, 2027-01-01: control characters, and the invisible ones that change
     the direction of text, such as U+202E and U+2066 to U+2069. It holds wherever an error shows something from outside: the source line, names,
     texts and file names. The interpreter and native programs change together. What a program prints itself stays as it is.
379. **The text of floats stays exact and slow for now,** the owner, 2027-01-01. A faster way for ordinary numbers comes after increment 6, unless a test gets
     too slow before, and this version is its reference.
380. **The assembler's contract says why LLVM's two special cases for VEX never come up,** in the owner's words, 2027-01-01. Section 5 of `assembly.md` has the
     sentence. Addresses may use `r8` to `r11`, as `backend.md` says.
381. **When there is no memory for a text, the message is its own,** the owner, 2027-01-01: ``there isn't enough memory for a `str` of N bytes``. The
     tensor's message, which section 11 of `backend.md` asked for, names a shape, and a text has none.
382. **A whole number has one sign at most,** the owner, 2027-01-01: `parse_i64("+-5")` gave -5, and is an error now, ``can't read "+-5" as `i64` ``, for every whole
     type, in the interpreter and natively. `"+5"` and `"-5"` stay. Record: `2027-01-01-one-sign.md`.
- **TODO:** print ordinary floats faster in native programs, after increment 6 (decision 379). `runtime/shortest.efe` computes each one with long whole numbers. The
  outside review measured 200,000 lines in a loader of its own on Linux: `f64` 2.4 s against 0.4 to 0.5 in `efe run`, `f32` 1.1 against 0.4, and `f64` near 1e-300 21 against
  1.1. On GitHub's Windows runner: `f64` 4.15 s against 1.01, `f32` 1.86 against 0.95, near 1e-300 26.35 against 1.81. Today's version is exact, so a faster one is compared with it.
- **TODO:** the backend doesn't check whether a constant *with* a type fits that type, as `const 300 : u8`. The checker does, so only
  IR written by hand can have one: `ir_check.efe` and the backend accept it (run). A check belongs in the reader of the IR. Compare it with the frozen `efe-ir 1` first. The
  owner left it for later on 2026-12-29.
- **TODO:** `@` on `i64` and `u64` in `backend.md` follows the old rule that stopped at 128
  bits. Decision 315 needs exact sums, for which a third word is enough. Design it again
  before the backend's increment 8.
- **TODO:** an error on an untyped integer may name `u64` for a number that fits an
  `i64`, as in "`exp` needs a float element type, but this is `u64`". Only the text
  is wrong. Found with decision 313.
- **TODO:** a map literal, or a list literal of containers, doesn't compile as an
  argument whose type names `E`, as in `f(u8([1, 2]), ["a": u8([3, 4])])`. With the
  map in a `let` first it does. Found with decision 314.
- **TODO:** `let a = p.a; p = p; p.a = push(a, i);` copies the list without need, and so
  does `let k = p; p = k;` in place of `p = p`: 12.2 MB instead of 65 KB for 1,000 passes,
  growing with their square. The owner left it so with the fix of F19. Look at it again if a
  real program, or the self-hosted compiler, has such a line. Record: `2026-12-25-put-back.md`.
- **TODO:** a function of a tensor of any shape, such as `sum` or `exp`, says too much about an open
  type in two cases, and the right line after it is refused. `sum(k)` of a key `k` of a `[:]` makes
  the key a tensor, which no map takes. And after `sum(v)`, a `let u = v;` gives the elements their
  default type: a later `push` of an `f32` tensor "should be `tensor[i64]`". `sum(v)` alone is
  fine. Writing the type of the list or map helps. Found with decision 347; older than it.
- **TODO:** `remove(v, 0)` takes the list form while the type of `v` is open, since that runs today. So
  a later line can't make `v` a map with integer keys. Any other key gets the error of decision 347.
- **TODO:** constants that call methods of one name can still depend on their order in the file.
  Which method a call means isn't known when the constants are put in order, so every method of that
  name counts. If the constants then seem to need each other in a circle, though they don't, the
  first in the file goes first, and a valid program can be refused. Older than decision 347.
  Record, with an example: `2026-12-26-checker-follow-ups.md`.
- **TODO:** a second error on the same variable can still show `list[_]`. After
  `v1 = if c { v1 } else { [3] };`, which already has its own error, `same(v1, [3])` says that
  its argument "should be `list[_]`": the first error made the open type unknown. Only the text
  is wrong, and `_` there reads like a type to write. Found in the review of decision 347.
- **TODO:** Rust 1.85 warns about an unused variable `index` in `crates/efe_interp/src/interp.rs`,
  which newer versions don't. It came with b3308c1. The build passes.

The G2 split (proposed with the plan): the follow-ups of decision 141 as
G2's first commit; G2a, enums, construction, `==`, `print`, `match` on
variants with exhaustiveness, the `match` op, moves and the fuzzer's arms,
the 1,000,000-node acceptance; G2b, literal, range and or-patterns,
constants as patterns, unreachable arms, and the example.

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
    on binding power. Dimension arithmetic is a shunting-yard over two heap
    stacks (`parse_dim` in `parser/types.rs`); a recursive first version
    needed 1,032 KiB in debug.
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
- **Stack discipline in the checker.** `expr()` in `crates/efe_check/src/expr.rs`
  is a heap-stack evaluator: operators, pipes, calls (arguments and a method's
  base), ranges, fields, parentheses and `grad` never recurse. Only indices,
  arrays, `if` and blocks do.
  - Functions on that recursion path stay thin dispatchers; the heavy work goes
    in `#[inline(never)]` helpers that run after the recursion returns
    (`index` → `index_apply`, `stmt` → `bind_let`, `for` → `loop_var`).
  - `Ty::Tensor` holds a `Box<TensorTy>`; build one with `Ty::from_tensor` or
    `Ty::tensor`.
  - Every shape fits in the parser's own worst case (968 KiB debug, 456 KiB
    release since 2c); `crates/efe_check/tests/stack.rs` has 10 tests. The first
    recursive version needed 2,182 KiB in debug.
  - No closures on the recursion path (a debug build gives each its own
    frame), and comparisons with temporaries go in out-of-line helpers
    (`take_discard`). Windows rounds thread stacks to 64 KiB, so measured
    figures move in 64 KiB steps.
- **Built-ins.** A new built-in goes in `std/prelude.efe` when one signature
  can type it; otherwise add its name to `prelude::SPECIAL` and a rule to
  `call_builtin` in `crates/efe_check/src/builtins.rs`. Library variable ids
  carry `LIBRARY_BIT` and live only in templates; a call renames every one,
  and the checker's invariant fails if a type names an id outside the file.
- **Predict snapshot changes before blessing them,** then compare (the 2c
  type snapshot matched a hand prediction on all 29 lines).
- **IR tests.** `crates/efe_ir/tests/programs/NAME.efe` lowers to `NAME.ir`
  (`constructs.rs` lists the names, so a missing file fails); the sample's IR
  is `tests/snapshots/tiny_transformer.ir`, which the CLI test also compares
  `efe ir`'s output with. Bless both with `EFE_BLESS=1 cargo test -p efe_ir
  --test sample --test constructs`, after reviewing the diff by hand.
  `verify.rs` breaks one rule per test: add one for every new verifier rule.
- **The IR text is a contract** (decisions 94, 111, 118). Every op prints
  `@l:c..l:c`; a `check` prints its reason's `name()`; string constants go
  through `efe_lexer::escape`. A new `CheckReason` needs a name and must
  appear in some golden (`constructs.rs` checks both); a new op that holds
  text must print it through `escape`.
- **`efe-ir 1` is frozen** (decision 319). Never edit `crates/efe_ir/tests/efe-ir-1/`,
  and never change a form or a meaning in `docs/ir/efe-ir-1.md`: that is `efe-ir 2`,
  which the owner decides. The compiler may lower a program differently within
  `efe-ir 1`, and then only the normal goldens change (decision 316).
- **A new rule of the IR** needs its sentence in `docs/ir/`, its check in
  `verify.rs` and in `compiler/ir/`, and an invalid file in
  `crates/efe_cli/tests/ir_files/`, counted in `RULE_FILES` in `ir_reader.rs`
  (`EFE_BLESS=1 cargo test --release -p efe_cli --test ir_reader` writes
  `errors.txt`; read the diff). A new module of the reader goes in `MODULES`
  there, after what it imports.
- **`f"…"` strings** are split in one place, `efe_lexer::fstr_parts`, used
  by the lexer's checks (through the same rules in `scan_hole`) and the
  parser; the lexer tests' invariant checker asserts the parts tile every
  clean one. A format spec is read and checked only by `efe_check::fmt`.
- **Moves live in `efe_interp::moves`;** a new op that reads or writes a
  slot or a struct field needs its case there (a new region op: its
  liveness, like `If`'s or `For`'s; G2's `match` is one). Run the fuzzer
  with `EFE_MOVEFUZZ=20000` in release after changing the pass. A moved slot is `None` and a
  moved field `Value::Moved`: reading either must stay an internal error,
  and `moves.rs`'s on/off test must keep passing. The same goes for anything
  that shows or compares a value with a part missing (`Fail::moved`): never a
  text for it. Writing a variable's own `local.get` back reads all of it (F19);
  `put_back.rs` brings that bug back with `FORGET_PUT_BACK`, so that its programs
  reach these errors. A new op that *checks* one
  part of a value against the others must count as looking at them
  (`CHECKED`, decision 292), and a new way to change a list, map or tensor
  must update its `misfits` index.
- **A `check` reason needs a golden;** unit-typed `check` ops print without
  `%n =` (`check %1, dropped_tail`), which `constructs.rs` reads too.
- **Integer literal values** come only from `efe_lexer::int_value` (any
  base, `_` ignored). Never parse an `Int` token's digits with `parse`: they
  may be `0x3F`.
- **Bit operator rules** (widths, shift counts, their messages) live in
  `efe_check::bits`, used by the checker and the interpreter. A shift count
  known while checking is judged in `shift_counts`, after inference.
- **The lexer's sample fixture is frozen,** so its every-token-kind test
  exempts the operators added in G1 (`Amp`, `Pipe`, `Caret`, `LtLt`,
  `GtGt`); a later token needs the same exemption and its own tests.
- **`str` offsets** have one set of rules and messages, `efe_check::text`,
  used by the checker (constant text and offsets) and the interpreter
  (everything else). Change them there only.
- **In-place appends** rely on two things staying together: lowering's
  `append` (parts first, then `local.get`, `add`s, `local.set` in a row) and
  `analyze`'s `take_text` and slot rule. `strings.rs` in `efe_interp` fails
  on copies (`Stats::copies`) and on quadratic time if either breaks.
- **Stdout in the CLI** goes only through `write_stdout` or the `Stdout`
  writer (decision 82); never `print!`/`println!`, which panic on a closed
  pipe. The CLI test `a_closed_pipe_ends_the_command_quietly` fails if one
  creeps back in.
- **Stack discipline in the interpreter.** `call`, `region`, `op` and the
  region ops stay thin; op work goes in `#[inline(never)]` helpers
  (`simple`, `enter`, `check_return`, `call_op`). Depth is bounded by counts
  (decision 84): every nested region goes through `block`, every call
  through `invoke`. At both limits debug needs at most 20,779 KiB of the
  64 MiB thread (3c record section 3); re-measure the shapes there if a change
  grows a frame on the recursion path, or adds a recursive construct. Run
  the interpreter only on a `STACK_SIZE` thread (tests' `common` helpers
  do). `stack_check` is a backstop; keep it at every call and region.
- **Sizes from the program** go through `element_count` (checked product)
  and `try_vec`/`try_vec_with_capacity` (`try_reserve_exact`): never a bare
  `product()` or `vec![x; n]` on a size a program chose. `element_count`
  also checks the product of the nonzero sizes, so for every live tensor
  any product of its sizes fits a word; that invariant is what makes the
  bare products in strides and reductions safe. Any new way to make a shape
  (3c's `load_idx`) must go through it.
- **A `bool` is never weak.** Set `weak` only on numeric results.
- **A weak value takes a type only through `value::adopt`** (decision 85),
  never `convert`, which is for explicit conversions (decision 69).
- **The tape.** Every compute op in `interp.rs` calls `record` with its
  operands as they were (before any implicit conversion) and its result;
  `record` clears the result's mark first. Implicit float-to-float
  conversions (`adopt`, `settled`) keep the mark (`keep_mark`), or weak
  leaves drop off the tape. A new op or built-in must be
  classified in `tape::rule` / `tape::builtin_class` (no catch-all), and a
  differentiable one needs a case in `src/gradcheck.rs` (the completeness
  test fails otherwise). Re-measure the stack shapes (3c record section 3)
  if a change grows `simple`, `invoke` or `record`.
- **The sample's config block.** Every setting the CI text test changes
  sits between `// ----- Config: begin` and `// ----- Config: end -----` at
  the top of `examples/tiny_transformer.efe` (decision 98), the data path
  in `let CORPUS = "…";` (since G1c; it was `fn corpus()`, decision 101). The test replaces the block in one substitution and
  fails if a marker is missing, repeated or out of order: keep both
  markers, and keep anything the test must change inside them.
- **The expected Tiny Shakespeare result** is seed 0's training 1.9564474
  and held-out 2.104634 (decision 103), on Windows. The run is
  deterministic on every system since 2027-01-01, and seed 0 gives these
  numbers on all three: a change that moves them must be explained in its
  pull request.
- **CI text test headroom** is remeasured with
  `EFE_TEXT_SEEDS=200 cargo test -p efe_cli --test text -- --nocapture`
  (a line per seed, about 4.5 minutes). Its phrase has ten distinct bytes on
  purpose (record section 5, choice 15). Fifty seeds weren't enough to find
  the early-stop failure (choice 21); 200 were.
- **Tiny Shakespeare** lives in the git-ignored `data/tinyshakespeare.txt`
  (downloaded 2026-12-17 with the README's own command; MD5 and SHA-256 in
  the README). Never commit it.
- **MNIST data** lives in the git-ignored `data/` (downloaded 2026-12-16 from
  torchvision's first mirror, MD5s checked). Never commit it. Tests of refused
  allocations use sizes past any 47-bit address space (petabytes), since an
  overcommitting OS may grant terabytes lazily.
- **Interpreter tests** assert exact printed output only where the value is
  exact everywhere (`exp(0)`, `sqrt(4)`, uniform draws); transcendental
  results were compared with a tolerance, since the platform's math library
  could differ in the last bit. Since 2027-01-01 they have the same bits everywhere, so a new test may compare them exactly.
- **Readable sizes.** The checker's `readable_in` and the IR's `source_in`
  must agree: a size is readable as a whole dimension of a tensor, or of a
  struct whose dimension its fields carry. Change both together; the
  no-`dim.unbound` assertion in the test helpers catches a mismatch.
- **Weak values.** `CheckOutput::weak` lists the values no context typed; the
  table holds their default, the IR an unknown element type (`_`). Range
  checks and the interpreter's adapting rely on it: use `is_weak`, never
  the table's default, to decide a literal's runtime type.
- **Every clean test program also lowers.** The invariant checkers in the
  parser's, resolver's and checker's `tests/common/mod.rs` call `lowers(src)`
  (decision 75). A new lowering bug shows up as a failure in another crate's
  test, with the program in the message.
- **Stack discipline in the IR.** Lowering walks the operator tree on a heap
  stack (`lower/expr.rs`). The functions on the recursion path (`expr`,
  `apply`, `leaf`, `logic`, `if_expr`, `block`, `stmt`, `for_stmt`; the
  verifier's `region`/`op`; the printer's `region`/`op`) stay thin, with the
  work in `#[inline(never)]` helpers. `crates/efe_ir/tests/stack.rs` runs the
  deep shapes on 1 MiB; lowering, verifying and printing add no stack over
  checking (record section 6). A first verifier needed 1,143 KiB and printer
  1,651 KiB on 250 nested `if`s.
- **Checker tests.** Helpers in `crates/efe_check/tests/common/mod.rs`:
  `checked`, `errors`, `clean`, `one_error`, `type_of`, `lets`. Every input
  goes through `check_invariants`: a sorted, unique type table with no
  variable left in it (checked structurally: no `Dt::Var`, `Atom::Fresh` or
  `Rest::Fresh`), a type for every value in the tree (an independent walk),
  and sorted, renderable diagnostics. The types snapshot updates with
  `EFE_BLESS=1 cargo test -p efe_check --test sample`.
- **New stages plug into `efe check`.** Add their diagnostics to
  `check_source` in `crates/efe_cli/src/main.rs`, and a CLI test.
  - A stage runs only if the stages before it were clean.
  - It renders through `efe_lexer::render_report`, or `render_labeled_report`
    for a label after the carets (shape errors).
- **Resolver tests.** `crates/efe_resolve/tests/common/mod.rs::check_invariants`
  asserts that every name has exactly one of a use or an error. Keep it passing:
  a new name position in the AST must be added to the resolver and to that
  walk. The one allowed exception is a `SingleUseDim` error beside the use of a
  signature variable named once (or a struct dimension no field uses).
- **Test inputs must not trip the guard by accident.** A test about something
  else should name each dimension, rank and dtype variable at least twice
  (`fn f(x: tensor[f32; B]) -> tensor[f32; B] { x }`), or use the wildcards
  `_` and `..`. And a size named only in the return type can't be inferred
  (`CannotInfer`): give it a parameter too.
- **Dimension trees** (`DimKind::Binary`) can be about 1024 levels deep. A
  walker uses a work list, as `resolve_dim` does, or recurses with a small
  frame; the S-expression printer and `Drop` recurse, within 200 KiB in debug.
- **A use and an error never share a start** (the completeness invariant). So
  an error about a name that also resolves goes on another span, or the name
  gets no use: the arity error sits on `Batch` and `Batch` then has no use.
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

- **Later plans,** which nobody works on yet: [the roadmap](../docs/roadmap.md).
- **v2 TODOs**, recorded in the README and the parser record:
  - struct literals (`Config { d: 512 }`): choose Rust's header rule or a new
    literal syntax;
  - dimension arithmetic in shapes (`tensor[f16; D, 4 * D]`), done in Stage
    2a (decision 26).
- **Owner reminder:** `x.0.1` lexes as `x`, `.`, `0.1`. If tuple indexing ever
  arrives, the parser must split that float. Today the parser reports both `x.0`
  and `x.0.1` as "numeric fields are not supported".
- **Stage 3 is complete:** 3a (the IR, PR #11), 3b (the interpreter, PR
  #12) and 3c (training, PR #13) are merged, and every choice in their
  records is signed off. An MLP written in Efe trains on MNIST
  (94.95% at seed 0, decision 88).
- **Stage 4 is complete** (PR #15) and every choice in its record is
  signed off (decision 104). The tiny transformer trains on Tiny
  Shakespeare and writes text.
- **After Stage 4** (decision 94): general-purpose stages (strings and bit
  operations; enums and `match`; lists, maps and type generics with a
  memory model; modules and file I/O), then a backend written in Efe,
  bootstrapped through the interpreter and checked by a fixed-point test.
  The order and scope of each stage is the owner's call: ask. The process
  stays: a plan and questions first, a record per PR, ask before each PR's
  first commit and before every push.
- **Stage G2 is merged** (G2a PR #21, G2b PR #22, `45df68f`). The
  constant-chain stack fix is merged too (PR #23, `8f5d779`, decision
  159). G3 is planned (decisions 160–176): G3a generics, G3b lists, G3c
  maps, G3d compact values. **G3a is merged** (PR #24, `aba2d10`, decision
  179); choice 23 changes in G3b's first commit (decision 180). G3b is
  planned (decisions 181–188) and merged (PR #25, `7dd8ad8`, decision
  191). **G3b2 is merged** (PR #26, `513b886`, decision 198): carried
  types, their checks and decision 197's conversions. **G3c, maps, is
  merged** (PR #27, `1943174`). The owner signed off its 24 choices after
  Linux review (decision 210). The self-hosting handoff merged next in
  PR #28 (`802f829`). G3d's compact values are based on that revision.
  Its acceptance includes decisions 169, 199, 208 and 212. Ask before
  each first commit and every push.
- **G3c's maps, in short:** `crates/efe_interp/src/map.rs` holds a map's
  entries in insertion order and an open-addressing table hashed with a
  fixed FNV-1a over a fixed encoding (README, "Maps" under "What running
  does", spells it out for a backend); `crates/efe_interp/src/interp/maps.rs`
  builds a `[function][value]` table of map sites at load, so a typed
  `map.new` and a typed `m[k] = v` skip the carried-type bookkeeping;
  `get_or` is a read of the path `m[k]` in `moves.rs`. Found while
  building, all fixed: the interpreter's `carries` lacked maps (any map
  passed a check), a map item didn't make a list, `get` without a named
  `Option` failed, nested map literals took 1,095 KiB to parse, and an
  untyped lookup with a key of another kind missed silently (now an error
  when a lookup misses, choice 22).
  **For G3d (decision 199):** a typed insert skips the bookkeeping only
  when the map's carried types are settled (neither unknown nor weak); a
  map built by generic code carries unknown types, and skipping there let
  untyped code add a `str` to a `map[str, i64]`. G3d's typed `push` needs
  the same guard.
- **G3b2's carried types, in short:** lists and generic enum values carry
  their type arguments (`crates/efe_interp/src/carried.rs`); a closed
  static type is stamped, interned; a boundary from untyped code is a
  `check` (`annotation`, `field`, `return`) or a `check.call`, emitted only
  where the type met carries something (`efe_ir::types::carries`). An
  untyped value given to a stamped site (a list literal's item, a field
  declared `T`) is checked first, or the stamp would lie.
- **Weak numbers (decision 197), in short:** flags `WEAK` and `HAS_DT` on
  carried nodes decide in constant time; `Interp::convert` (in
  `interp/checks.rs`) walks a value against a target with a work list; a
  shared list keeps one converted copy (`ListVal::converted`, keyed by the
  target's shared node, dropped by `ListVal::changed`). Every list mutation
  must call `changed()`.
- **G3b's choice 21 is fixed** (decision 190): moves follow index paths.
- **TODO (from G3b's choice 13): the call graph for prelude calls.** Which
  of the prelude's Efe functions a program uses is found by scanning their
  text for `name(`; when G4 adds modules, use the resolver's call graph.
- **TODO (from G3b's choice 14): link every prelude function at once.**
  `efe check` checks calls against the signatures and skips the prelude's
  bodies; add a test that links all of them into one program, so a body
  that stops compiling is caught without a program that calls it.
- **Done in G3b2's first commit (decision 194): a rank limit.** Untyped
  `l = [l]` starting from a number stacked tensors, growing the rank
  without limit in quadratic time (rank 20,000 in 0.28 s on Linux, `main`
  and G3b alike). A tensor now has at most 64 dimensions
  (`efe_parser::MAX_RANK`): the resolver refuses a type with more, the
  checker a `[…]` literal, a list of sizes or a built-in's result, and the
  interpreter a tensor growing past it (stack, sizes, `embed`, IDX
  headers). Ask before each first commit
  and every push.
- **G3a's run-time gap is closed:** G3b2's carried types check type
  variables, lists and generic enums at untyped boundaries (decisions 181,
  192–197), and G3c's maps refuse a float key where it is inserted. A
  built-in's result counts as a use of `Option` since G3c: lowering scans
  the checker's recorded types as well as the names (decision 174).
- **The older stack gap is fixed** (decision 159, PR #23, record
  `2026-12-18-const-worklists.md`): a long chain of literals in an
  adaptive local inside 250 nested `if`s needed 1,730 KiB to check in a
  debug build; the four constant helpers now walk with work lists, and the
  shape needs 643 KiB.
- **TODO: arithmetic over typed known constants** (from G2b's choice 4):
  `let c: u8 = a + 9;` isn't a known constant today, while `let c = a +
  9;` is, because `constant_expr` accepts names of top-level constants and
  adaptive locals only. A typed local constant should fold through
  arithmetic too, so it can be a pattern.
- **TODO: deep values and types that are slow**, found with decision 308. A generic
  struct doesn't carry its type, so it is read from the fields each time, with a call
  for each level: 10,000 in each other take about 40 s. The checker's time for a type
  grows with about the cube of its depth: two lists that are 256 levels deep, built one
  level a line, take about 20 s to compile, and so does one of 2,000 levels, built 200 at
  a time.
- **TODO: two mistakes in untyped code**, found with decision 312. `len(x, axis: 5)`
  of a list or a map counts the items and ignores the axis, where typed code doesn't
  compile. A `for` over a map says "a `for` loop runs over a range", although it runs
  over a list too; typed code asks whether it walks the keys or the values.
- **TODO: converting one of two swapped type parameters** takes twice as long for
  each level: with `enum Turn[type X, type Y] { Go(a: X, b: Y, next: Turn[Y, X]),
  Stop }`, 22 levels of untyped numbers take 5 s when only `X` gets a type. On
  `main` too; found by movefuzz in PR 4d.
- **TODO after the freeze: appending to a list inside a list's item copies it.** A move
  path ends at an index (decision 190), so `rs[k].ops = push(rs[k].ops, x)` is
  quadratic. 80,000 appends take 0.8 s on Linux with `i64` items and 29 s with one-field
  structs. Taking the list out first (`let mut o = rs[k].ops; rs[k].ops = []; o = push(o,
  x); rs[k].ops = o;`) is linear, and the IR reader does that in `parse.efe`.
- **TODO: a double click on `efe.exe` helps nobody.** Without a command, `efe` prints its
  help and ends, so Windows shows only a window that closes at once. `START.txt` leads to
  the terminal instead. Left as it is for 0.1.0, by the owner's decision.
- **Optional TODO: `codegen-units = 1` for release builds.** With the default,
  code layout alone moved typed loops by 5 to 12% in the owner's Linux review of
  PR 4d. With one unit the difference was 2% or less, with about 1% more
  instructions. It would make timing comparisons steadier. Not changed now.
- **TODO: sort coverage intervals once** (from G2b's choice 19): coverage
  re-sorts and re-merges the intervals for every alternative, quadratic in
  an arm's alternatives; 20,000 integer arms take 4.8 s to check on Linux
  (the owner's measurement), which a generated table could reach. Keep one
  sorted, merged set and insert into it.
- **For G3's memory model:** two 1,000,000-node lists and their printed
  text peaked at about 600 MiB on Linux (the owner's measurement, G2a's
  acceptance test), a few hundred bytes per node: each `EnumVal` is an
  `Rc` with a `Vec` of `Value`s, and a `Value` holds a whole tensor
  header. A compact layout for enums and small structs belongs there.
- **TODO for the speed stage: a faster exact path for decimals of 16 to 19
  digits with small exponents** (from PR 4a). `parse_f64` of a text such as
  `1.2345678901234567e-10`, common in data files, takes the big-integer path:
  about 600 ns, where it took 200. It has to stay integer-only and fall back
  to big integers whenever it can't be sure of the rounding.
- **Bits and wrapping** (record `2026-12-23-bits-and-wrapping.md`, decisions
  284 to 291) close G1b's TODO about signed and unsigned bit patterns.
- **Measure stack, don't guess it.** A deep construct's stack cost per
  stage is found by bisecting a thread's size with a small probe binary
  (`scratchpad/stackprobe`: path dependencies on the crates, a stage name,
  a size in KiB, a file), since an overflow aborts the process. G2a's
  first `match` needed 1,095 KiB at depth 250 in debug; one recursive
  frame with helpers brought it to 646 KiB (an `if` needs 449 KiB; the
  parser's worst case is 968 KiB).
- **Timing needs a quiet machine.** On 2026-12-17 Tiny Shakespeare beside
  `cargo test` ran out of memory (step 2,200). Shakespeare peaks at 45.6 MiB
  (owner, Linux), and the built test suite adds 0.30 GiB committed, but a
  rebuild adds 3.05 GiB (several `rustc`s), on a machine at 22.5 of a 30.6
  GiB commit limit before any work (G1e: a clean debug rebuild +6.06 GiB,
  with `-j 2` +0.76 GiB). Never time or train while cargo builds.
  Alone it took 384 s (273 s for `main` earlier that day): re-time with
  `main`'s binary and the branch's back to back, nothing else running.
- **Blocker before the backend stage** (decision 121): appends and tensor
  writes through a helper (`out = emit(out, x)`) or a struct field
  (`st.out = st.out + p`) copy every time, which is quadratic. G1d must land
  before the backend is written in Efe.
- **TODO: an array of untyped integers that don't all fit an `i64`** (decision 307), as in
  `u64([1, 9223372036854775808])`, is a runtime error; `let t: tensor[u64; 2] = [1,
  9223372036854775808];` works. The later fix belongs in the checker, which can give
  the array its type from `u64(…)`, so that the meaning of the IR doesn't change.
- **IR-contract TODOs** (decision 94: `efe ir`'s text becomes the contract
  with a backend written in Efe), most urgent first:
  1. ~~print a `check` op's reason~~: done in G1a, with span ends and
     escaped strings (decisions 111, 118);
  2. a return-elimination pass into single-exit regions (decision 73),
     checked by running both forms through the interpreter.
- **Model TODOs (Stage 4):** multi-head attention; RoPE instead of learned
  positions; `top_k:` for `sample`; f32 master weights with bf16 compute
  through explicit casts.
- **Stage 3 TODOs** (decision 66): `wrt:` on locals and on slices.
- Known gaps from Stage 2: declared layer sizes (`layer Lin[I, O]`,
  decision 50's TODO), bounds and generics are function-only, and
  `parameters(…)` is `tensor[_]` until there are lists.
- Optionally, benchmarks and coverage-guided fuzzing.

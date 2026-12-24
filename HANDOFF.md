# Efe project handoff

**19 December 2026 · Start here when taking over the compiler or training work.**

The destination is a compiler written in Efe that can rebuild itself natively,
and an Efe training stack that can train and resume a small real model. The
first backend will read the text from `efe ir` and emit assembly text for
**x86-64 Windows with PE/COFF and the Microsoft x64 ABI** (decision 224).
Efe's own assembler and PE executable writer, written in Efe, turn that
text into executables. No LLVM tools ship with Efe, and there are no
release zips for now (decision 232). **s390x is a TODO.** The Rust
toolchain is the working seed and the reference for how programs behave.
It can already train models on the CPU.

**Next action** — Finish PR 5 of the
[pre-freeze plan](docs/self-hosting/pre-freeze.md), the Efe reader in `compiler/`:
it reads the printed IR, checks it and prints it again, byte for byte, on every
golden. What is left is PR 4h ([mertefesensoy/efe#45](https://github.com/mertefesensoy/efe/pull/45)),
which compares types at any depth and the values of two maps from first to last, the
sentence here that follows from it, the owner's Linux review, and then a last commit that
declares `efe-ir 1` frozen and pins it (decision 282). PRs 1 to 4g have merged (#31,
#32, #33, #35 to #39, #41, #43 and #44), so the format is specified in
[`docs/ir/efe-ir-1.md`](docs/ir/efe-ir-1.md), and every value fits the type the IR
prints for it, but for the two exceptions listed there.

## Where to pick up

| Read | Use it for |
|---|---|
| [Runtime and modules](docs/self-hosting/runtime.md) | Reproduce the G3c and G3d measurements and find the G4 module and file I/O plan. |
| [Compiler and bootstrap](docs/self-hosting/compiler.md) | Identify gaps in the printed IR, specify the grammar, build the Efe reader and x86-64 emitter, and test both fixed points. |
| [Pre-freeze plan](docs/self-hosting/pre-freeze.md) | Review the three follow-up PRs, the freeze candidate and the Efe reader gate. |
| [Training and the wider project](docs/self-hosting/training.md) | Replace the tape, measure training, emit GPU kernels, grow the ML library, and demonstrate a small Cassandra-like model. Includes parallelism, tools and packages. |
| [README](README.md) | Look up today's syntax, static and runtime rules, CLI, datasets and test suites. Use the README at the revision you run. |
| [Project decisions](memory/MEMORY.md) and [implementation records](docs/implementations/) | Look up the reasoning, rejected alternatives and measured results. Decision numbers below refer to this repository's log. Check later entries before relying on an older status heading. |

## Snapshot and scope

These are the reference checkpoints. Recheck the current branch and PR before
resuming.

| Revision | What you can use |
|---|---|
| [`513b886`](https://github.com/mertefesensoy/efe/commit/513b886), `main` at handoff | Through [G3b2, #26](https://github.com/mertefesensoy/efe/pull/26). Generics and prelude `Option` and `Result` came in [G3a](docs/implementations/2026-12-18-g3a-generics.md). [G3b](docs/implementations/2026-12-18-g3b-lists.md) added lists, `for x in xs` and `chars`. [G3b2](docs/implementations/2026-12-18-g3b2-run-time-checks.md) enforces carried types and weak-number conversions at runtime. |
| [`1943174`](https://github.com/mertefesensoy/efe/commit/1943174), G3c merge | Adds maps through every stage. The owner signed off all 24 choices on Linux. See the [G3c record](docs/implementations/2026-12-19-g3c-maps.md) and decisions 199–207 and 210. |
| [`802f829`](https://github.com/mertefesensoy/efe/commit/802f829), G3d base | Includes the G3c runtime and the original self-hosting handoff. Use it as the merged G3c reference for G3d comparisons. |

**Already decided.** Keep the G3d representation change in its own PR after
maps. Use `.` for module paths. Write the IR reader, assembly backend,
compile-time autodiff pass and eventually the whole front end in Efe.
Prove the backend can reproduce its output before claiming a self-hosted
compiler. Decision 211 records x86-64 assembly first, s390x as a follow-up,
training speed before compiler throughput, GPU tensor kernels as the
training performance priority, and threads before multi-GPU and
multi-machine execution.

Decision 224 selects the first Windows target. Decision 232 replaces its
bundling and release plan with an independent toolchain: Efe's own
assembler and PE executable writer, with LLVM's `llvm-mc` only as a CI
reference. The [compiler guide](docs/self-hosting/compiler.md#independent-toolchain)
has the details.

**Still open.** The written IR grammar, assembly dialect, tool versions,
runtime boundary, GPU platform and model specification remain owner
decisions. The examples and test plans in these notes are proposals unless
tied to an existing decision. Bring up the next choice when it affects the work.

### How to read older status notes

Some entries in the decision log describe an earlier revision. In
particular, G2a is already in both checkpoints. The old warning about
quadratic appends through helpers and fields motivated
[G1d](docs/implementations/2026-12-17-g1d-moves-and-adaptive-lets.md) and
[G1e](docs/implementations/2026-12-18-g1e-path-liveness-and-constants.md).
Keep the move and copy-count tests when implementing an assembly writer.
G3b2 closed the earlier gap for generic checks at untyped boundaries.
The [G1a changes](docs/implementations/2026-12-17-g1a-ir-contract-and-str.md)
already print check reasons, span ends and escaped strings. The complete
versioned IR grammar is still ahead.

Keep these smaller issues with the stages that can demonstrate a need.

| When | Follow-up |
|---|---|
| Writing generated match tables | [G2b choices 4 and 19](docs/implementations/2026-12-18-g2b-patterns.md) track folding arithmetic on typed local constants as patterns and avoiding repeated sorting of coverage intervals. |
| Encoding values in a backend | [G1b choice 8](docs/implementations/2026-12-17-g1b-bit-operations.md) left signed/unsigned bit reinterpretation open, and `to_bits` and `i64_from_bits` now do it ([record](docs/implementations/2026-12-23-bits-and-wrapping.md)). A numeric cast has different semantics. |
| Extending model code | Revisit differentiation with respect to locals or slices, genuine multi-head attention, rotary positions and top-k sampling independently of compiler bootstrap. |

## Reproduce the starting point

Work in `mertefesensoy/efe`. The archived `efe_lexer` repository is historical.
Run from the workspace root. The workspace uses Rust 2024, minimum Rust 1.85.
[CI](.github/workflows/ci.yml) pins 1.95.0 with rustfmt and Clippy.
On Windows, if Cargo is missing from PATH, run
`$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` in PowerShell.

```sh
git status --short --branch
git rev-parse HEAD
rustc --version
cargo build --locked --bin efe
cargo run --locked --bin efe -- check examples/tiny_transformer.efe
cargo run --locked --bin efe -- ir crates/efe_ir/tests/programs/carried.efe
cargo run --locked --bin efe -- run examples/hello.efe
cargo run --locked --bin efe -- run crates/efe_ir/tests/programs/lists.efe
```

The check prints `examples/tiny_transformer.efe: ok` to stderr. Compare the
IR to [carried.ir](crates/efe_ir/tests/programs/carried.ir). The last two
programs print the following, in order.

```text
y [[1.25, 0.5], [0.0, 1.5]]
sum 3.25 mean: 0.8125 positive: 3
a
b
[1, 2] 2 3 false ["a", "b"] true
```

On a revision with G3c, also run
`cargo run --locked --bin efe -- run crates/efe_ir/tests/programs/maps.efe`.
Expect this line.

```text
["x": 2, "y": 1] ["odd": [1, 3], "even": [2]] ["b": 2] true Option.None ["x", "y"] [2, 1] 2 false
```

These checks need no dataset. `efe check` accepts several files and checks
each independently. `efe ir` and `efe run` each take one Efe source file.
`run` supports `--seed N` (default 0) and passes arguments after `--` to
`main(args: list[str])`. An entry may return a prelude `Result`. Exit codes
are 0 for success, 1 for compile or entry errors, 2 for usage or input-file
errors, 3 for runtime failure and 4 for a returned `Err(e)`. Preserve
stdout for results and stderr for diagnostics. A closed
stdout pipe ends quietly. There is no standalone IR input command today.

## Follow a program through the repository

| Entry point | What crosses the boundary | First place to look when it breaks |
|---|---|---|
| [CLI](crates/efe_cli/src/main.rs) | Sources and paths, diagnostic rendering, clean-stage checks, stack sizes and exit status | [CLI tests](crates/efe_cli/tests/cli.rs) including cross-process IR stability |
| [Lexer](crates/efe_lexer/src/lib.rs) | Borrowed lexemes, byte spans, line-break flags, errors and recovery | [Token invariants](crates/efe_lexer/tests/common/mod.rs), [string escapes](crates/efe_lexer/src/unescape.rs) |
| [Parser](crates/efe_parser/src/lib.rs) | Tokens to a spanned [syntax tree](crates/efe_parser/src/ast.rs). `parse` includes lexing | [Parser tests](crates/efe_parser/tests/), S-expression snapshot, recovery and stack cases |
| [Resolver](crates/efe_resolve/src/lib.rs) | `ResolveOutput::use_at(span)` maps names to definitions. Scopes include the embedded [prelude](std/prelude.efe) | [Name completeness](crates/efe_resolve/tests/common/mod.rs), [special names](crates/efe_resolve/src/prelude.rs) |
| [Checker](crates/efe_check/src/lib.rs) | `CheckOutput` holds types, shapes, weak values and pattern information by span | [Inference](crates/efe_check/src/infer.rs), [dimension arithmetic](crates/efe_check/src/dim.rs), [generics](crates/efe_check/src/generics.rs), [built-ins](crates/efe_check/src/builtins.rs) |
| [IR](crates/efe_ir/src/lib.rs) | Checked program to [structured SSA](crates/efe_ir/src/ir.rs). `lower_source` also links needed Efe prelude bodies. `verify` checks structure and `print` produces text | [Lowering](crates/efe_ir/src/lower/), [verifier](crates/efe_ir/src/verify.rs), [goldens](crates/efe_ir/tests/programs/) |
| [Interpreter](crates/efe_interp/src/lib.rs) | In-memory module, writer and `Options` to output, statistics or a stop | [Execution](crates/efe_interp/src/interp.rs), [values](crates/efe_interp/src/value.rs), [moves](crates/efe_interp/src/moves.rs), [tape](crates/efe_interp/src/tape.rs) |

For example, follow `contains(words, "b")` in
[lists.efe](crates/efe_ir/tests/programs/lists.efe). Find its generic body
in the prelude and its linked function with `@std:` spans in
[lists.ir](crates/efe_ir/tests/programs/lists.ir). The call exercises type
bounds, list iteration, early return and source attribution in one small
program. Keep it as a regression case through G4 and the Efe reader.

## How to change Efe safely

- Keep the seed crates in safe Rust with `std` and workspace paths only.
  Preserve `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]` in the
  seed crates. Decisions 208 and 259 permit two unsafe exceptions in tests,
  the `GlobalAlloc` implementations in the separate
  [footprint](crates/efe_interp/tests/footprint.rs) and
  [allocations](crates/efe_interp/tests/allocations.rs) tests. Discuss new
  toolchain or runtime dependencies before introducing them.
- Preserve LF and the exact bytes of [attention.efe](examples/attention.efe).
  The lexer is frozen apart from agreed changes. New contextual forms need
  parser tests. Preserve recovery and deterministic diagnostic order.
- Run a later stage only on clean input. Test both positive and negative
  paths. The parser, resolver and checker test helpers also lower clean
  programs. A failure there can originate in the IR.
- Preserve the 256 nesting, 1,024 expression depth and 64 tensor rank
  limits. Keep the 1 MiB front-end stack regressions. The CLI uses an
  8 MiB checking stack and `efe_interp::STACK_SIZE` (64 MiB) for execution.
  Runtime limits count 1,000 calls and 5,000 open blocks. Use work lists
  for deep values, including destruction. Measure stack changes on both
  debug and release builds.
- For a new built-in, check the prelude, special names, type rules, IR and
  printer, verifier, execution, moves and gradient classification. Add
  coverage to the relevant stages. When a snapshot changes, predict and
  review the diff. Leave `EFE_BLESS` unset for verification.
- Use a feature branch and a PR. Discuss scope and open choices with the
  owner first. Carry forward the project's commit and push approvals for
  each new task. Include a dated [implementation record](docs/implementations/_TEMPLATE.md)
  with decisions, evidence and gaps. Keep generated binaries, datasets,
  logs and model weights out of the commit.

### Verification before a PR

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

Set `RUSTDOCFLAGS` to `-D warnings` for the last command. CI runs these on
Linux, Windows and macOS, plus `cargo +1.85 build --workspace --all-targets`
on Linux. Use `-j 2` for Cargo builds on a memory-constrained host. Finish
builds before timing or training. Keep the raw command, revision, OS, seed,
results and any missing evidence in the PR.

## Milestones and what each proves

| Order | Evidence to bring back |
|---|---|
| G3c → G3d | Owner's maps review, then a standalone change meeting the memory, runtime and training comparisons on Linux and Windows. |
| G4 | An Efe program split across files can read input, emit output and report file-specific errors. |
| Target and IR contract | Verify the x86-64 Windows target and write a versioned grammar covering every golden and every semantic input the backend needs. |
| Backend in Efe | Reader and verifier first. Then assembly for a small program, followed by enough coverage to compile the backend itself. |
| Backend fixed point | Interpreted and native Efe backends emit the same assembly for the backend IR in CI. Rust still supplies the front end. |
| Compile-time autodiff and speed | A verified Efe IR-to-IR transform matches reference gradients. Measure complete training steps first and compiler throughput second. |
| Fully native compiler | Efe lexer, parser, resolver, checker, lowering and driver rebuild the complete compiler with matching output in CI. |
| GPU and ML | Generated kernels, model persistence, loaders, layers, optimizers and precision policies are validated on real training. |
| Parallel execution | Threaded CPU tests, then single-host multi-GPU equivalence, then recoverable multi-machine training. |
| Tools and packages | Formatter, language server, debugger, standard library and repeatable package builds work on a real project. |
| End-to-end proof | A small Cassandra-like model trains, saves, resumes, evaluates and produces a reproducible result from a clean checkout. |

The table gives the requested direction. Sequence individual PRs with the
owner. In particular, GPU correctness work can begin once tensor semantics
and the runtime boundary are clear. The whole-compiler fixed point need
not delay measurements of real training bottlenecks.

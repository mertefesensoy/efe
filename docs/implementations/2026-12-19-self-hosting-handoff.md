# Efe self-hosting handoff

- **Date** — 2026-12-19
- **Status** — Documentation complete. The compiler and training roadmap describes future work.
- **Scope** — README, project handoff and three technical guides

## 1. Problem and motivation

The working compiler, stage decisions and benchmarks span several revisions.
A new contributor needs to know what can run on a clean checkout, what is
still under review and how to work toward a native compiler and GPU
training without committing to an ABI or model design prematurely.

## 2. What changed

| File | Purpose |
|---|---|
| [README](../../README.md) | Entry point to the handoff. |
| [HANDOFF.md](https://github.com/mertefesensoy/efe/blob/f9bf06e/HANDOFF.md) | Baselines, decisions, setup, source map, tests and milestone order. |
| [runtime.md](../self-hosting/runtime.md) | Maps review, compact value probes, memory and speed comparisons, modules and I/O. |
| [compiler.md](../self-hosting/compiler.md) | Contract audit, reader and verifier, x86-64 assembly and two bootstrap checks. |
| [training.md](../self-hosting/training.md) | Reference programs, autodiff, GPU training, checkpoints, parallel execution, tools, packages and the model demonstration. |

## 3. Implementation approach

Pin the two baselines separately. `513b886` has lists and carried types.
`d7dea5f` adds maps. Link directly to the latter revision for files that
do not exist on the former. Preserve the independent Linux review of
[PR #27](https://github.com/mertefesensoy/efe/pull/27). Each guide identifies
what exists, the next open decisions and the evidence needed for later PRs.

## 4. Mathematical and statistical details

No executable algorithm changed. The guides separate live allocation
measurements from process peaks, deterministic assembly comparisons from
floating-point tolerances and same-platform reference runs from new
hardware measurements. Prior benchmark values retain their original
workload and provenance.

## 5. Design decisions

- Start with x86-64 assembly. Keep s390x as a TODO. Defer choices about
  assemblers, linking, ABI, runtime services and GPU tools to the owner.
- Check the backend on a fixed IR input, then check the complete compiler
  on Efe source after porting the front end. The two comparisons exercise
  different parts of the toolchain.
- Keep proposed work separate from the reference manual. This change
  introduces no IR version, compiler flag, language feature or CI job.

## 6. Verification

Reproduce with Rust 1.95.0 on Windows from each revision. Run
`cargo test --locked --workspace -j 2`. Follow the
[smoke checks](https://github.com/mertefesensoy/efe/blob/f9bf06e/HANDOFF.md#reproduce-the-starting-point) on their
respective revisions.

- On `d7dea5f` the workspace passed 994 tests. The maps, lists and hello
  programs produced the outputs recorded in the handoff.
- On `513b886` the CLI checked the transformer and ran the list and hello
  programs. Its IR stdout matched all 24 small IR fixtures and the
  transformer snapshot byte for byte. Calling the compiler guide's
  `firsts` function on an empty list exited with status 3 and identified
  line 19, column 5, the start of the index expression.
- The small derivative in the training guide returned `[4.0, -6.0]`.
  All three compact-value probes passed `efe check` at their written
  bounds. Smoke runs with 64 items gave `63`, `64 63` and
  `64 Option.Some(v: 63)`. These runs establish behavior only.
- Checked the relative Markdown links, headings, pinned Git paths and
  code fences in the new documents. `cargo fmt --all --check` passed.

This documentation change does not establish Linux acceptance, rerun full
dataset training or validate a native compiler or GPU implementation.

## 7. Related docs

See [the project decision log](../../memory/MEMORY.md), the
[G3b2 record](2026-12-18-g3b2-run-time-checks.md), and the
[G3c review record](https://github.com/mertefesensoy/efe/blob/d7dea5f/docs/implementations/2026-12-19-g3c-maps.md).

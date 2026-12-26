# The README and the guide

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/readme-guide`
- **Scope:** `README.md`, `docs/guide/`, `docs/examples.md`, `docs/reference.md`, `assets/`, `examples/`, one test in
  `crates/efe_cli`, and the place of the lexer's sample. No change to the language or to any message

## 1. Problem / Motivation

The README was a reference of 3,200 lines for people who work on the toolchain. Somebody who had never seen Efe found no way in.
[Version 0.1.0](../self-hosting/compiler.md#version-010) (decision 352) needs a short README, a guide for beginners, and a
test that keeps both true.

## 2. What Changed

| File | Change |
|------|--------|
| `README.md` | New and short: what Efe is, the demo, how to install it, the examples, and what doesn't work yet |
| `docs/reference.md` | The old README. Only its link targets, its first line, its layout and its list of tests changed |
| `docs/guide/` | A start page and ten pages, from the first program to error messages |
| `docs/examples.md` | What each example shows, how to run it, how long it takes, which data it needs, and what it prints |
| `assets/` | The logo and the recording of the demo, as the owner supplied them |
| `examples/learn.efe` | The program of the demo |
| `examples/hello.efe`, `strings.efe`, `mnist_mlp.efe`, `tiny_transformer.efe` | Their first comments say `efe run …`, and name the reference for the downloads. The number of lines is the same, so the golden IR is too |
| `examples/attention.efe` | Moved to `crates/efe_lexer/tests/fixtures/`, because it doesn't pass the checker. The tests that skipped it no longer have to |
| `crates/efe_cli/tests/docs.rs` | New: runs the programs of all these pages |
| `crates/efe_interp/tests/moves.rs` | Runs `learn.efe` in place of `attention.efe`, which it could only skip |
| `CONTRIBUTING.md`, `docs/self-hosting/`, `memory/MEMORY.md` | Links to the reference, and the next action |

## 3. Implementation Approach

**The guide.** Each page uses only what the pages before it explained. It starts with a whole program and its output, then says what
each part does, shows one mistake with Efe's real message, and ends with exercises and a table.

**The test** reads the fenced blocks of a page:

- An `efe` block with `fn main()` is a complete program. The test writes it into a folder of its own, runs `efe check` and
  `efe run`, and compares standard output and standard error with the next `text` block. That block also decides the exit status:
  1 if it starts with `error:`, 3 if it has a `runtime error:`, and else 0.
- An `efe` block without `fn main()` is a module, and starts with its file name, as in `// rooms.efe`. Any other block
  is a fault, so no Efe code on these pages stays unchecked.
- The file's name comes from such a first line, or from the place in the error message.
- The tables of examples in the README and in `docs/examples.md` have to list exactly the files in `examples/`. Examples without
  data run, and the others are only checked. A last line `…` stands for the rest of an output.

## 4. Mathematical / Statistical Details

Two printed floats `a` and `b` count as the same if `|a − b| ≤ 0.0001 · max(a, b) + 0.000001`. `exp`, `log`, `**` and a few other
functions come from the system's C library, so their last digits differ: a loss of the demo is `7.326792e-6` on Linux and
`7.3267915e-6` on Windows. The fixed part is there because the loss of a trained model is a difference close to zero, which makes
such an error large in proportion. Whole numbers, signs and all other text have to be equal.

## 5. Design Decisions

- **`cargo install --path`** in the README, not `cargo build`: afterwards `efe` works in every folder, with the same commands on
  all three systems.
- **The outputs come from the programs.** A script put them into the pages, and the test compares them from now on.
- **The messages about missing data still say "the README shows how to download"** (the owner). It links to the steps.
- **The language links are text for now.** They become links together with the translations.

## 6. Verification

```sh
cargo test -p efe_cli --test docs
```

- A fresh clone was installed and used on Windows as the README says. The outside reviewer did the same on Linux, with the README
  at d358a10.
- Eleven faults were planted in the pages, such as a wrong number, a missing line, a module without its name and an example that
  isn't listed. The test noticed each one.
- Each exercise of the guide that asks "what happens?" was tried.
- Both long examples were timed on an Intel Core i7-13650HX with nothing else running, on 2026-12-26: `mnist_mlp.efe` took 11.9
  to 12.5 seconds, and `tiny_transformer.efe` 7 minutes 21 seconds. The build of 2026-12-17 ran in turn with the new one and wasn't
  faster: 12.1 to 14.0 seconds for MNIST, and 53.6 and 54.7 seconds against 53.0 and 53.2 for 300 steps of the transformer. Tied to
  a fast core of the processor, MNIST took 6.4 seconds and the 300 steps 35. The reference's 3 minutes 50 seconds are from
  2026-12-17. Why that run was so much faster isn't known.

**Not covered:** the installation on macOS and on a computer without Rust. The test runs on all three systems in CI, but
nobody has followed the guide there by hand. The two examples with data are checked in CI, and run only by hand.

## 7. Related Docs

- [The order for version 0.1.0](../self-hosting/compiler.md#version-010)

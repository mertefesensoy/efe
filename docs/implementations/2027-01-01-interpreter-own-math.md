# The interpreter computes with Efe's own math functions

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** `crates/efe_check`, `crates/efe_interp`, the test of the pages, `docs/examples.md`, `docs/guide/README.md`

Row 16 of [the order](../self-hosting/compiler.md#the-order-of-the-pull-requests).

## 1. Problem / Motivation

The interpreter took `exp`, `log`, `sin`, `cos`, `tanh` and `**` on floats from the platform's math library. Its last bits
depend on the system: `4117.0_f32 ** 2.0` was 16949690 on Windows and 16949688 on Linux. Native programs will use the functions in
`runtime/math/`, written in Efe. They are compared with the interpreter byte for byte, so both have to compute the same bits.

### The plan

1. `crates/efe_check/src/math.rs`: a port of `runtime/math/` to Rust, line by line, with the same tables. It is in `efe_check`,
   because the checker computes `**` between constants, and the interpreter depends on that crate already.
2. Everything that a program can reach uses it: the five functions, `**`, `softmax`, `gelu`, `sigmoid`, `cross_entropy`, `normal`,
   `sample`, the gradients, and the checker's constants.
3. `crates/efe_interp/tests/own_math.rs`: the same bits as the Efe files, which the interpreter itself runs.
4. All 2^32 arguments of `f32`: the hashes of the results have to be those of the record of the Efe functions.
5. Every printed number that changes: old, new, and the exact result, from Python with whole numbers.
6. The time of the training examples, before and after, on one runner.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/math.rs` | New: the port, with a test that compares its tables with the Efe file. |
| `crates/efe_check/src/math/tables.rs` | New: the constants and tables, as bits. |
| `crates/efe_check/src/lib.rs` | The module is public, for the interpreter. |
| `crates/efe_check/src/consts.rs` | `**` between constants uses it, with a test. |
| `crates/efe_check/src/checker.rs` | The two powers of 2 in the limit of `bf16` are built from their exponent. |
| `crates/efe_interp/src/ops.rs`, `builtins.rs`, `tape.rs`, `rng.rs` | Each call of the platform's functions is one of the port. |
| `crates/efe_interp/src/round.rs` | The narrow types get their powers of 2 from `two`. |
| `crates/efe_interp/tests/own_math.rs` | New: the tests of section 6. |
| `crates/efe_cli/tests/docs.rs` | Compares the output of the pages' programs exactly. It allowed 1e-4 of a number before. |
| `crates/efe_interp/tests/ops.rs`, `text.rs`, `crates/efe_cli/tests/text.rs`, `training.rs` | Comments no longer say that systems differ. |
| `.github/workflows/ci.yml` | All 2^32 arguments on Linux, in the release tests. |
| `docs/reference.md`, `docs/self-hosting/`, `release/start/linux.txt`, `CHANGELOG.md`, `memory/MEMORY.md` | They no longer say that the last digits depend on the system. |
| `docs/examples.md`, `docs/guide/README.md` | One loss, and what the last digits are in 0.1.0 and since then. |

## 3. Implementation Approach

**One port, used everywhere.** `efe_check::math` has twelve public functions, `exp32` to `pow64`, each named as in its Efe file,
and `two(n)`, which is 2^n. They take a number and give one, have no state, and stop for no argument. Each does the operations of its Efe
file in the same order, with the same grouping. Rust never joins two of them into a fused multiply-add by itself, so each rounds
alone, as in Efe.

- **The tables** are in `math/tables.rs`, as bits. A test reads `tables.efe` and compares every name and every number.
- **The types in between:** `f16`, `bf16`, `f8e5m2` and `f8e4m3` compute in `f32` and round once more, as before. A float without
  a type computes in `f64`. So two versions of each function are enough.
- **Where the platform was called:** the five functions, `**` in `f32` and `f64`, `sigmoid`, `gelu`, `softmax`, `cross_entropy` and its slope,
  `sample`, `normal`, the slopes of `**`, `sin`, `cos` and `gelu`, and `**` between constants in the checker. The order of every
  sum is as it was.
- **`powi` too:** it was used for powers of 2 in the narrow types, and Rust doesn't promise its last bit. `two(n)` builds the number from its exponent.
- **`softmax` computed each `exp` twice,** once for the sum and once for the result. Now it keeps the first. The bits are the same.

**What still comes from Rust's library:** `sqrt`, `%`, `round`, `floor`, `ceil` and `trunc`. IEEE 754 gives each of them
exactly one right result, so they can't depend on the system. `remainders_and_rounding_are_exact` compares `%`, `round`, `floor` and
`ceil` with the whole-number code of `runtime/floats.efe`.

## 4. Mathematical / Statistical Details

The functions, their error bounds and the proofs are in [the record of the Efe files](2026-12-24-runtime-math.md), section 4.
Nothing in them changed here. What this work adds is one claim: **the port gives the same bits.** It rests on

1. all 2^32 arguments of the five `f32` functions, compared by hash;
2. for `f64` and `**`, where no list can be complete, the same operations in the same order, and the comparisons of section 6.

The hash is FNV-1a with 64 bits: h starts at `0xCBF29CE484222325`, and each byte b gives h = (h xor b) × `0x100000001B3` modulo
2^64. Each of the 4,096 parts holds the results of 2^20 arguments with neighbouring bits, as little-endian `u32`s. The number
compared is the hash of the 4,096 hashes.

## 5. Design Decisions

- **In `efe_check`, not in a crate of its own.** The checker needs `**`, and the interpreter depends on the checker already.
  `efe_check::bits` is there for the same reason.
- **A port by hand, not the Efe files run by the interpreter.** Running them for each `exp` would be many times slower.
- **Tables copied and compared, not read when Efe starts.** `efe` stays one file, and a changed table fails a test.
- **A search of the sources as a test.** The platform's function gives the same number for most arguments. So a forgotten call
  could pass a comparison, above all on Linux. The search finds it by its name.
- **The steps of `softmax` and the others are written again in Efe in the test,** from section 10 of `backend.md`. So
  the test also checks that section, which the native backend will follow.

## 6. Verification

```sh
cargo test -p efe_check --lib math
cargo test -p efe_interp --test own_math
cargo test --release -p efe_interp --test own_math -- --include-ignored
```

The last one goes through all 2^32 arguments and takes about two and a half minutes.

| Test | What it compares |
|---|---|
| `the_tables_are_those_of_the_efe_files` | Every name and number of `tables.rs` with `tables.efe` |
| `the_functions_give_the_bits_of_the_efe_files` | The built-ins and `**` with the Efe files: every pattern of the four narrow types, every pair of the two 8-bit types, random and special arguments and all pairs of those |
| `the_scalar_form_gives_the_same_bits` | The same with the files as they are, one number at a time |
| `what_is_built_on_the_functions_gives_the_bits_of_its_steps` | `sigmoid`, `gelu`, `softmax`, `cross_entropy` and nine slopes, in `f32` and `f64`, with their steps written in Efe |
| `random_draws_give_the_bits_of_their_steps` | `normal` and `sample` with their steps, from the same random numbers |
| `numbers_without_a_type_compute_in_f64`, `a_constant_power_has_the_bits_of_the_run` | Floats without a type, and the checker's constants |
| `remainders_and_rounding_are_exact` | `%`, `round`, `floor`, `ceil` with `runtime/floats.efe` |
| `every_system_prints_the_same` | One hash over 100,000 and more printed letters |
| `nothing_calls_the_platforms_math_library` | The sources: no such call outside unit tests |
| `every_f32_gives_the_bits_of_the_efe_files` | All 2^32 arguments of the five functions |

**All 2^32 arguments** gave the five hashes of the Efe functions on Windows and Linux (x86-64) and on macOS (ARM):
`exp` `9f1d7f9e61f46e98`, `log` `15fde52c22e3918c`, `tanh` `18b6301b44a843f2`, `sin` `dd3f6e2118c9dc7d`, `cos` `bed9d62cf33045e5`.

### Printed numbers that change

Base `6001f51` and the new version ran side by side on Windows, Linux and macOS: the 48 complete programs of the README, the guide, the reference
and the other pages, every `.efe` file of the repository with a `main` with two seeds, and the two training examples with made-up data. **The new version's output is the same on
all three systems,** compared by one SHA-256 of everything. Against the old version only `learn.efe` changes:

| Where | Old | New, everywhere | Correct steps | No rounding |
|---|---|---|---|---|
| `examples/learn.efe`, 7th loss | 0.020648453, macOS 0.020648455 | 0.020648453 | 0.020648453 | 0.02064849134 |
| 15th loss | 7.3267915e-6, Linux 7.326792e-6 | 7.3267915e-6 | 7.3267915e-6 | 7.327189786e-6 |
| 16th loss | 2.7830931e-6, macOS 2.783093e-6 | 2.783093e-6 | 2.783093e-6 | 2.783557369e-6 |
| `4117.0_f32 ** 2.0`, in `backend.md` and `compiler.md` | 16949688.0, Windows 16949690.0 | 16949688.0 | 16949688.0 | 16949689 |

- **Correct steps** is the program written again in Python, without the interpreter: each operation rounded as the types say, and
  each logarithm, sine and cosine is the nearest `f64`, which `runtime/math/reference/exact.py` proves with whole numbers. All 16
  losses and the four learned numbers are those of the new version.
- **No rounding** is the same training with fractions, from the same 256 random numbers. It shows how much of a loss is rounding: these
  two are a difference close to zero, so they have about four correct digits in any version.
- 4117² is 16949689, halfway between two `f32`s. The even one is 16949688, so that is the right result.

A NaN from these functions now always has the same bits. Before, its sign could be set, which only `to_bits` shows: for `x = -1.0_f32`, `to_bits(log(x))` was
`0xFFC00000` on Linux and Windows, and is `0x7FC00000`.

`docs/examples.md` shows the new 16th loss. **No expected number in a test changed, no golden of trees, types or IR, and no tolerance got
wider.** The test of the pages has none any more.

**With the real data nothing changes.** Both training examples ran on GitHub in full length, with the data that `reference.md` names and its checksums:

- **Before and after, on Windows:** seeds 0, 1 and 2 of both examples print the same output, byte for byte. Before is `db1c45f`.
- **On Windows, Linux and macOS:** seed 0 of both prints the same output with the new functions.
- **The numbers of the pages are right:** 94.95% for MNIST, 1.9564474 and 2.104634 for Tiny Shakespeare, the tables of the three seeds, and the written passage.

### Time

Both versions on one GitHub runner, in turns, with made-up data of the same size as the real one. The middle of 7 runs of MNIST and 5 of the transformer with `QUICK`:

| Program | System | Before | After | |
|---|---|---:|---:|---:|
| `mnist_mlp.efe` | Linux | 8.32 s | 8.51 s | +2% |
| | Windows | 12.91 s | 13.60 s | +5% |
| `tiny_transformer.efe`, 300 steps | Linux | 33.95 s | 37.51 s | +10% |
| | Windows | 48.59 s | 51.52 s | +6% |

**On another Linux runner the transformer took 41.84 s before and 48.17 s after, which is +15%,** and MNIST 9.96 s and 10.01 s. On Windows the runs of
one version differ by up to 6%.

- **Single functions are two to five times slower than the platform's.** 20 million numbers on Linux took, before and after: `exp` 0.08 s and 0.29 s, `tanh` 0.09 s and
  0.44 s, `sin` 0.20 s and 0.77 s, `log` 0.17 s and 0.44 s, `**` 0.34 s and 0.88 s, all in `f32`.
- **Four functions are always inlined:** `exp32`, `exp64`, `tanh32` and `tanh64`. That made `exp` and `tanh` of a whole tensor about twice as fast. **It hardly helped
  the transformer:** in two runs on Linux it was 16% slower than before without it, and 15% with it.
- **Why a call is slow:** in the machine code the first conversion from `f32` keeps half of an old register, so each call waits for the one before. This is read from the
  code, and not measured by itself.
- **Not all of it is explained.** On tensors of the transformer's shapes, `gelu`, `cross_entropy`, `softmax` and their slopes account for about 3 of the 6 seconds on the
  slower runner. Scores that the mask sets to -1e9 aren't the rest: `softmax` of those took 0.20 s in both versions.

**In a debug build** `own_math` takes 16 to 25 seconds, so CI can run it there.

**In full length, with the real data,** one run each on Windows, before and after on the same runner:

| Program | Seed | Before | After | |
|---|---:|---:|---:|---:|
| `mnist_mlp.efe` | 0 | 9.0 s | 9.1 s | +1% |
| | 1 | 8.6 s | 9.4 s | +9% |
| | 2 | 9.2 s | 9.7 s | +5% |
| `tiny_transformer.efe` | 0 | 328.6 s | 345.3 s | +5% |
| | 1 | 404.5 s | 412.7 s | +2% |
| | 2 | 397.4 s | 412.0 s | +4% |

With the new functions seed 0 took 6.8 s and 313.6 s on Linux, and 7.2 s and 375.5 s on macOS. The old version wasn't run there.

### Planted faults

40 faults, one at a time, on Linux and on Windows, at 771b1a7. 33 of them put one call back to the platform's library, one for each place.

- **All were noticed.** On each system the comparisons of results see 35, and the search of the sources sees the other five.
- **Only the search sees,** on both systems: `exp` in `cross_entropy` in both types, its `log` in `f64`, and `exp` in `sample`; on Linux also `tanh` in the `gelu` of `f32`, and on
  Windows the `log` of `cross_entropy` in `f32`. There the platform gives the same bits, or the result is rounded to `f32` or to an index, which hides the last bit.
- **The faults found one in the test:** with Windows line ends the search also read the unit tests. It is corrected.

### What nobody has checked

- `f64` and `**` with all arguments. No run can go through 2^64 of them.
- The five functions for all 2^32 arguments in a debug build. Rust 1.85 only ran `cargo check`, over the whole workspace, without errors.
- How much slower full training got on Linux and macOS.
- Seeds 1 and 2 with the real data on Linux and macOS.

**An independent check** by an agent that wrote none of it, on Linux, Windows and macOS: 1,033,457 results against exact values from Python's whole numbers, none wrong. The worst
errors were 0.5064 ulp for `exp` in `f64`, 0.5366 for `tanh` and 0.5166 for `**`. 966 programs with infinities, NaNs and wrong arguments had the same status and message before
and after. On Linux and Windows the finished program takes none of these functions from the system any more, and on macOS neither. Of 15 planted faults, 8 were noticed.
Tests for 5 more came with the check: `powers_at_the_ends_give_the_bits_of_the_efe_files`, `a_constant_beside_the_overflow_midpoint_is_judged_by_its_value`, and a wider search for platform calls.
Two stay unnoticed: a narrow `softmax` whose sum is an `f64`, which changed 1 of 3,200 results, and the slope of `0 ** 0` to its exponent, a line that this work didn't change.

## 7. Related Docs

- [Math functions for the runtime, in Efe](2026-12-24-runtime-math.md)
- [Compiler and runtime plan](../self-hosting/compiler.md), row 16
- [The backend](../self-hosting/backend.md), section 10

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
| `docs/examples.md`, `docs/guide/README.md` | One loss, and every system prints the same. |

## 3. Implementation Approach

**One port, used everywhere.** `efe_check::math` has twelve public functions, `exp32` to `pow64`, each named as in its Efe file,
and `two(n)`, which is 2^n. They take a number and give one, have no state, and never panic. Each does the operations of its Efe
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

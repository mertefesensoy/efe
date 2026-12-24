# Math functions for the runtime, in Efe

- **Date:** 2026-12-24
- **Status:** planned
- **Scope:** `runtime/math/`, `crates/efe_cli/tests/runtime_math.rs`

Decisions here are named `math-1`, `math-2` and so on. They get project numbers after
`efe-ir 1` is frozen.

## 1. Problem / Motivation

Native Efe programs will have no C runtime (decision 232), so `exp`, `log`, `sin`, `cos`,
`tanh` and `**` of floats need their own implementation. Today the interpreter calls the
platform's C library, whose last bits depend on the system: `4117.0_f32 ** 2.0` is 16949690
on Windows and 16949688 on Linux.

These functions are written in Efe with operations that round the same way everywhere.
Later the interpreter switches to a Rust port of the same operations, in a pull request of
its own, and then Windows, Linux and macOS give the same bits.

What the owner decided for this track:

- `exp`, `log`, `sin`, `cos` and `tanh` are **correctly rounded in `f32`**, checked on all
  2^32 inputs, and under 1 ulp in `f64`.
- `**` in `f32` gives exact results exactly, rounds exact ties to even, and is within
  0.5000001 ulp elsewhere.
- The reference results of the 16-bit types are checked in as one hash per 256 patterns.
- Only `+ - * / sqrt`, conversions, comparisons and bit operations, each rounded by itself:
  no fused multiply-add, and nothing from a platform's math library.
- Where a function gives a NaN, it is one fixed pattern per type.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-runtime-math.md` | This record. |

### The plan

| # | Piece | State |
|---|---|---|
| 1 | The reference script with its proof of precision, and the reference results | to do |
| 2 | `exp` and `log` in `f32`, with the test harness and the check over 2^32 inputs | to do |
| 3 | `sin` and `cos` in `f32`, for arguments of any size | to do |
| 4 | `tanh` in `f32` | to do |
| 5 | The five functions in `f64` | to do |
| 6 | `**` in `f32` and `f64` | to do |
| 7 | What the narrow types still lack | to do |

| File | What it will hold |
|---|---|
| `runtime/math/parts.efe` | What the functions share: choosing without a branch, table lookup, rounding once |
| `runtime/math/tables.efe` | Constants and tables as exact bits, written by a script |
| `runtime/math/{exp,log,sincos,tanh,pow}.efe` | The functions |
| `runtime/math/make_tables.py` | Writes `tables.efe` |
| `runtime/math/reference/exact.py` | The functions to any precision, with proven bounds |
| `runtime/math/reference/make.py` | Writes the reference results, `reference/*.txt` |
| `crates/efe_cli/tests/runtime_math.rs` | The tests |

## 3. Implementation Approach

**Scalar code without branches.** Each function is a chain of operations on plain `f32`, `f64`
and `u64` values, and a choice is a bit mask. The backend turns that into plain machine code,
and the Rust port is a translation line by line. The test replaces the scalar types in the
signatures with tensors, which runs the same operations on thousands of inputs at once, about
50 times faster in the interpreter. That makes exhaustive tests affordable.

**`f32` goes through `f64`.** The result is computed as a sum of two `f64`s, far more precise
than an `f32`, and rounded once. **Narrow types go through `f32`**, as the IR text says: the
argument is converted to `f32`, and the `f32` result is rounded again.

**A reference that proves itself.** `exact.py` works with integers and returns two bounds that
enclose the exact value. If both round to the same float, that float is correct.

## 4. Mathematical / Statistical Details

To be written with each piece.

## 5. Design Decisions

To be written with each piece.

## 6. Verification

To be written with each piece.

## 7. Related Docs

- [Compiler and runtime plan](../self-hosting/compiler.md)
- [Runtime](../self-hosting/runtime.md)
- [Float bits and wrapping arithmetic](2026-12-23-bits-and-wrapping.md)

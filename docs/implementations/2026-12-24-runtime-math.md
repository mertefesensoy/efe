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
| `runtime/math/reference/exact.py` | The five functions to any precision with proven bounds, and rounding to each float type. |
| `runtime/math/reference/check.py` | Checks `exact.py` against facts it doesn't use. |
| `runtime/math/reference/make.py` | Writes the reference results. The same script always writes the same bytes. |
| `runtime/math/reference/exp.txt`, `log.txt` | The reference results of `exp` and `log`. |

### The plan

| # | Piece | State |
|---|---|---|
| 1 | The reference script with its proof of precision, and the reference results | done for `exp` and `log`; the other functions add their file with their code |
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

### 4.1 Why the references are right

An interval at precision `P` is a pair of integers `(lo, hi)` for all numbers from `lo / 2^P` to
`hi / 2^P`. Every function in `exact.py` returns one that contains the exact value. That
needs three things.

**Operations.** Each returns an interval that contains the result for any numbers inside its
operands. The product of two intervals has its smallest and largest value at one of the four
products of their ends. What doesn't fit is rounded down for `lo` and up for `hi`.

**Series.** Each is cut off, and what is left out is added to the bounds. A unit is `2^-P`.

| Series | It stops | The rest is below |
|---|---|---|
| `2 atanh z = 2(z + z^3/3 + …)`, `0 <= z <= 1/3` | after a term under 1 unit | `1/9 + 1/81 + … = 1/8` unit, because each term is under 1/9 of the last. 1 is added to `hi`. |
| `atan(1/n) = 1/n - 1/(3n^3) + …` | after a term under 1 unit | the next term, because the terms fall and alternate. 1 at both ends. |
| `e^s = 1 + s + s^2/2! + …`, `\|s\| < 1/256` | after a term of at most 2 units | `2/256 + 2/256^2 + …`, under 1 unit. 1 at both ends. |
| `sin r`, `cos r`, `\|r\| <= pi/4` (and a little more) | after a term of at most 2 units | the next term, which is smaller. 2 at both ends. |

**Reductions.** `ln 2 = 2 atanh(1/3)` and `pi = 16 atan(1/5) - 4 atan(1/239)` (Machin) are
intervals too, with as many extra bits as the argument has before its point, and 32 more.

| Function | Reduction |
|---|---|
| `exp x` | `x = k ln 2 + r`, `0 <= r < ln 2`, then `e^r = (e^(r/256))^256` |
| `log x` | `x = 2^k m`, `2/3 <= m < 4/3`, then `k ln 2 + 2 atanh((m-1)/(m+1))` |
| `sin x`, `cos x` | `x = k pi/2 + r`, `\|r\| <= pi/4`, and `k mod 4` picks the function and the sign |
| `tanh x` | `(E - 1) / (E + 1)` with `E = e^(2\|x\|)`, which grows with `E`, so the ends of `E` give the ends of the result |

**Rounding.** `nearest` rounds both ends of the interval. Rounding never reverses an order, so if
both give the same float, the exact value gives it too. If they differ, the precision doubles.
This ends, because the exact value is never a float or the middle between two: by Lindemann's
theorem `e^x`, `sin x`, `cos x` and `tanh x` are transcendental for a rational `x` other than 0,
and so is `ln x` for one other than 1. Those two arguments are handled apart.

**What supports the code itself** (`check.py`, all passing):

| Check | Points |
|---|---|
| 100 digits of `pi` and `ln 2` | |
| `exp` and `log` contain the value of Python's `decimal`, another implementation, at 80 digits | 4,000 |
| `sin^2 + cos^2 = 1`, the triple angle of `sin`, the double angle of `tanh`, arguments up to `2^1024` | 1,000 |
| `sin(10^22) = -0.8522008497671888017727058937…` | |
| Intervals at 8 to 200 bits agree with those of 200 bits more, constants included | 5,000 |
| Rounding picks the nearest of the two neighbours, and the even one in a tie, for all six types | 18,000 |

The checks fail on faults put in on purpose: a wrong `ln 2` or `pi`, a tail bound of the wrong
sign, seven squarings instead of eight, ties rounded up, a wrong quadrant.

### 4.2 The reference files

`exp.txt` and `log.txt` hold, as bits in hex:

- `f32`: 957 and 900 points, each with the nearest `f32` and the rest up to the exact value in 1/65536 of
  the distance between floats there, so a test measures an error instead of just seeing one. They are
  chosen by kind: any argument, near overflow, subnormal arguments and results, around the
  smallest normal result, near 1, and where a table changes from one entry to the next.
- `f8e4m3` and `f8e5m2`: the results of all 256 patterns.
- `f16` and `bf16`: one hash per 256 patterns, over all 65,536 of them. FNV-1a with 64 bits, over
  each result's low byte and then its high byte.

A narrow type's result is the correctly rounded `f32` result, rounded again to the type, as the IR
text asks. A NaN is the fixed pattern of section 5.

## 5. Design Decisions

**math-1. References are written in Python's integers, with intervals.** Nothing may be
installed, and `decimal` has only `exp` and `ln`. An interval is a proof for each point, where a
high precision alone would be a belief.

**math-2. One NaN per type:** quiet, positive, without a payload. The IR text allows any, and x86 and
ARM make different ones, so without this the hashes would differ between platforms.

| `f8e4m3` | `f8e5m2` | `f16` | `bf16` | `f32` | `f64` |
|---|---|---|---|---|---|
| `7f` | `7e` | `7e00` | `7fc0` | `7fc00000` | `7ff8000000000000` |

## 6. Verification

```bash
python -I runtime/math/reference/check.py          # the arithmetic, about 9 s
python -I runtime/math/reference/make.py --check   # the files are what the script writes, about 15 s
```

Run with Python 3.12.10 on Windows 11. `cargo test` never runs Python, so a change to the script
or the files needs these two by hand.

## 7. Related Docs

- [Compiler and runtime plan](../self-hosting/compiler.md)
- [Runtime](../self-hosting/runtime.md)
- [Float bits and wrapping arithmetic](2026-12-23-bits-and-wrapping.md)

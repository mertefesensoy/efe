# Math functions for the runtime, in Efe

- **Date:** 2026-12-24
- **Status:** written and tested. Every `f32` is checked for all five functions, and every pair of `f16` and `bf16` for `**`. The long sweeps are through. `pow64` has one more term since 2026-12-29 and promises less than 0.68 ulp (section 6, "Where this stands")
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
| `runtime/math/reference/exp.txt`, `log.txt`, `sin.txt`, `cos.txt`, `tanh.txt` | The reference results. |
| `runtime/math/reference/make_power.py`, `pow.txt` | The same for `x ** y`. |
| `runtime/math/make_tables.py` | Writes `tables.efe`. |
| `runtime/math/tables.efe` | Constants and tables, as exact bits. |
| `runtime/math/parts.efe` | What the functions share: masks, a table lookup, rounding once, the one NaN. |
| `runtime/math/exp.efe`, `log.efe`, `sincos.efe`, `tanh.efe` | `exp32`, `log32`, `sin32`, `cos32` and `tanh32`. |
| `runtime/math/pow32.efe`, `pow64.efe` | `pow32` and `pow64`. |
| `runtime/math/exp64.efe`, `log64.efe`, `sincos64.efe`, `tanh64.efe`, `parts64.efe` | The same for `f64`, and what they share. |
| `crates/efe_cli/tests/runtime_math.rs` | The tests, and the check over all 2^32 arguments. |
| `crates/efe_cli/tests/runtime_math/exact.rs`, `exact64.rs` | Correctly rounded `f32` results, and bounds around `f64` results, from integers alone. |
| `crates/efe_cli/tests/runtime_math/double.rs`, `power.rs`, `power64.rs` | The tests of the `f64` functions, and of powers. |

### The plan

| # | Piece | State |
|---|---|---|
| 1 | The reference script with its proof of precision, and the reference results | done for the five functions in `f32` and the narrow types |
| 2 | `exp` and `log` in `f32`, with the test harness and the check over 2^32 inputs | done |
| 3 | `sin` and `cos` in `f32`, for arguments of any size | done |
| 4 | `tanh` in `f32` | done |
| 5 | The five functions in `f64` (4.7) | done, the long sweeps too |
| 6 | `**` in `f32` and `f64` (4.8) | done, the long sweeps too. `pow64` sums its series up to `r^10/10` since 2026-12-29 (math-14) |
| 7 | What the narrow types still lack | done, see "The narrow types" in section 6 |

| File | What it will hold |
|---|---|
| `runtime/math/parts.efe` | What the functions share: choosing without a branch, table lookup, rounding once |
| `runtime/math/tables.efe` | Constants and tables as exact bits, written by a script |
| `runtime/math/{exp,log,sincos,tanh,pow}.efe` | The functions |
| `runtime/math/make_tables.py` | Writes `tables.efe` |
| `runtime/math/reference/exact.py` | The functions to any precision, with proven bounds |
| `runtime/math/reference/make.py` | Writes the reference results, `reference/*.txt` |
| `crates/efe_cli/tests/runtime_math.rs` | The tests |

### The plan to finish (2026-12-28)

The work went on after `main` was merged in (7c53fe8). In this order, each piece with a commit of its own:

| # | Piece | State |
|---|---|---|
| A | The findings of the independent check: the distances that are off by one unit, the hash of `log`, what the hash of the code doesn't cover, narrow types that are rounded twice | done |
| B | What the narrow types still lack: the plan above never said what that is, so the list comes first | done |
| C | The same bits on every system: one hash over results of all functions, compared with a constant, so that three green systems in CI prove it | done: CI passed it on Windows, Linux and macOS at f92114f |
| D | A script for the long sweeps of `f64` and the powers that can stop and go on | done, and the sweeps are through |
| E | The hard cases of `sin`, `cos` and `tanh`, when the run over their parts is through | done |
| F | One more term in `pow64`, and a promise that is proven by hand (math-14) | done |

The code of the `f32` functions doesn't change in any of them. It is what the run over all arguments checks.

## 3. Implementation Approach

**Scalar code without branches.** Each function is a chain of operations on plain `f32`, `f64`
and `u64` values, and a choice is a bit mask. The backend turns that into plain machine code,
and the Rust port is a translation line by line.

**Two forms from one source.** The test runs the scalar form as it is, and a *wide* form for
speed: in each line that starts a function it turns the scalar types into tensors of rank 1, and it
replaces the one line that reads a table. A parameter named `quarter` stays a scalar, because
it is the same for every element: it tells a sine from a cosine. The operations are the same, and the IR text defines
them element by element. The interpreter runs the wide form about 50 times faster, which makes
exhaustive tests affordable. `the_scalar_form_gives_the_same` compares the two.

**`f32` goes through `f64`.** The result is computed as a sum of two `f64`s, far more precise
than an `f32`, and rounded once. **Narrow types go through `f32`**, as the IR text says: the
argument is converted to `f32`, and the `f32` result is rounded again.

**A reference that proves itself.** `exact.py` works with integers and returns two bounds that
enclose the exact value. If both round to the same float, that float is correct.

**All 2^32 arguments.** `exact.rs` does the same as `exact.py` for `f32`, in 128-bit integers and
fast enough for every argument. `every_f32` compares the Efe function with it. So correct
rounding in `f32` doesn't rest on an error analysis of the Efe code. It rests on `exact.rs`, whose
bounds are in its comments, and which agrees with the reference files that Python made. The run
is split into 4,096 parts of 2^20 arguments, logs each finished part with a hash of its
results, stops after a few minutes and goes on where it stopped. `EFE_MATH_ALL=tanh:920-1042` asks for some
of the parts.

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

One file for each function holds, as bits in hex:

- `f32`: 900 to 963 points, each with the nearest `f32` and the rest up to the exact value in 1/65536 of
  the distance between floats there, so a test measures an error instead of just seeing one. (Up to
  commit ed835cf that rest was off by up to 0.25 of a step where a result is close to 0: the bounds were
  only as close as rounding needs. The results themselves were right. `exact64.rs` disagreed with
  the first `f64` file and so found it. `check.py` checks the rest now. Until 2026-12-28 a rest could
  still be off by one unit where two whole numbers were open. Now both bounds have to give the same
  one. That changed one line of all files, `sin` of `b613e8f3`.) They are
  chosen by kind: any argument, near overflow, subnormal arguments and results, around the
  smallest normal result, near 1, and where a table changes from one entry to the next. For `sin` and
  `cos` also the 20 largest `f32`s and, for each power of 2 from `2^-23` to `2^104` times a whole number
  of 24 bits, one that lies close to a multiple of `pi/2`.
- `f8e4m3` and `f8e5m2`: the results of all 256 patterns.
- `f16` and `bf16`: one hash per 256 patterns, over all 65,536 of them. FNV-1a with 64 bits, over
  each result's low byte and then its high byte.

A narrow type's result is the correctly rounded `f32` result, rounded again to the type, as the IR
text asks. A NaN is the fixed pattern of section 5.

**Rounding twice is visible in 9 places.** For most arguments it makes no difference whether the exact
value is rounded to the narrow type at once, or to an `f32` first. A script compared both with `exact.py` for
all patterns of the four types and all five functions, 657,920 results. They differ at these arguments of
`f16`, by one step, and nowhere in `bf16`, `f8e4m3` and `f8e5m2`:

| Function | Argument | Rounded once | Through `f32`, as the IR text says and as the functions give |
|---|---|---|---|
| `exp` | `1f79` | `3c07` | `3c08` |
| `exp` | `25cf` | `3c17` | `3c18` |
| `log` | `1d78` | `c53b` | `c53c` |
| `sin` | `32b3` | `32a7` | `32a6` |
| `sin` | `5cb0` | `bbff` | `bc00` |
| `sin` | `b2b3` | `b2a7` | `b2a6` |
| `sin` | `dcb0` | `3bff` | `3c00` |
| `cos` | `2b7c`, `ab7c` | `3bfd` | `3bfc` |

So "correctly rounded" is true of `f32` only. In `f16` these results are a little more than half a step
from the exact value. That is the rule of `efe-ir 1`, and not something this code may repair.

### 4.3 `exp` in `f32`

`x = n ln2/32 + r` with the nearest whole `n`, so `|r| <= ln2/64 < 0.01084`, and
`e^x = 2^(n/32) e^r`. All in `f64`:

- `n` is up to 4,802 in size, 13 bits. The first part of `ln2/32` has 39, so `n` times it is exact,
  and so is the first subtraction. The two parts together are off by less than 2^-94 after the
  multiplication.
- `2^(n/32)` is a table entry times a power of 2, which only changes the exponent. What the entry
  lacks is in a second table.
- `e^r - 1 - r` is summed up to `r^7/7!`. What is left out is below `2^-67`.
- The largest rounding errors are in `r` and in `r + …`, up to `2^-60` each, and in the product with
  the power, up to `2^-59.5`. The code also leaves out the product of what the table entry lacks
  with `e^r - 1`, up to `2^-59.8`.

These add up to `2^-57.8`, relative to the result, while two `f32`s are at least `2^-24` apart. So
`high + low` is good enough unless the exact result is within about `2^-33` of a step of the
middle between two `f32`s. Only a check of every argument can rule that out (4.1). It is rounded once (`parts.round32`): first to an odd `f64`, whose last
bit says that something was lost, then to an `f32`. Without that step an `f64` that happens to be
the middle between two `f32`s would hide on which side the exact value lies.

Measured, with the same operations in Python floats at 40,000 random arguments: `high + low` is at
most `2^-58.1` from the exact result, relative to it.

Arguments below -104 or above 89 are replaced by those two, whose results are 0 and infinity.

### 4.4 `log` in `f32`

`x = 2^k z` with `z` from 0.691 to 1.383, and `ln x = k ln 2 - ln c + ln(1 + r)`, where `c` comes from
a table of 64 numbers near `1/z` and `r = z c - 1`. All in `f64`:

- `z` has 24 bits and `c` 13, so `z c` and `r` are exact, and `|r| <= 1/128`.
- `ln 2` and `-ln c` are each split into a multiple of `2^-42` and a rest. The sum of the first parts,
  `base`, is below 128 and so exact.
- `base + r` is rounded, and what it loses is found exactly, because `base` is 0 or not
  below `|r|` in size. `make_tables.py` checks that for every entry and every `k`.
- `ln(1 + r) - r` is summed up to `r^9/9`. What is left out is below `2^-73`.

Around 1 (from 0.996 to 1.0078) `c` is 1 and `k` is 0, so the result is `r` plus the series and no
large numbers cancel. The error relative to the result is largest there, `r^9/10` of it or `2^-66`,
besides roundings of about `2^-60`. Elsewhere the result is at least 0.0039 in size and the error
below about `2^-66`, so below about `2^-58` of it.

Measured in the same way, relative to the result: at most `2^-59.9` at 40,000 arguments from 0.97 to
1.03, and `2^-62.7` at 40,000 of any size.

An `f32` below the normal range is a normal `f64`, so it needs no path of its own. Zeros, infinities,
NaNs and negative numbers compute with 1, and their result is put in at the end.

### 4.5 `sin` and `cos` in `f32`

**The angle, in turns** (Payne and Hanek's method). `|x| = m 2^e` with `m` of 24 bits, and only the
fraction of `m 2^e / (2 pi)` matters. A bit of `1/(2 pi)` that gives whole turns after the
multiplication can be left out, so 128 bits from the right place are enough. Their product
with `m` is computed in 32-bit halves, and its first 96 bits are used. They are off by less than
`2^-96` of a turn. The `f32` nearest to a multiple of `pi/2` leaves about `2^-31` of a turn, so
the error is at most about `2^-64` of any result. One path serves every size of argument.

**64 points.** The angle is the nearest of 64 points of the turn, `a`, plus `r` with `|r| <= pi/64`:

`sin(a + r) = sin a + cos a r + sin a (cos r - 1) + cos a (sin r - r)`.

- `r` is the fraction times `2 pi`, as `r0 + r1`, where `r0` has 26 bits.
- The table has each sine as a multiple of `2^-26` and a rest, and a cosine is a sine 16 points
  further. So `cos a r0` is exact, and so is what `sin a + cos a r0` loses, because `sin a` is
  0 or larger than `cos a r0`.
- `cos r - 1` is summed up to `r^8/8!`, and `sin r - r` up to `r^9/9!`. What is left out is below
  `2^-65` and `2^-69 r`.

What remains to be rounded is small, so the sum `high + low` is much better than one `f64`. That is
needed: about `2^30` arguments of either function have a result that isn't trivial, and an error
of `2^-53` would make one or two of them wrong. Below 1/32 the angle is its own `r`, exactly.

Measured as for `exp`: at most `2^-59.8` from the exact result at 5,000 arguments each of any size, up
to 100, and from 1/64 to 1/8, and `2^-64.3` at 128 arguments chosen close to multiples of `pi/2`, one
for each power of 2.

### 4.6 `tanh` in `f32`

With `s = |x|`:

- Below 1/16, `s - s^3/3 + 2 s^5/15 - …` up to `s^13`. What is left out is below `2^-65 s`.
- From there on, `e^(2s) = p + g` by the steps of `exp32`, where `p` is a table entry times a power
  of 2, and `tanh s = (p - 1)/(p + 1) + 2 g / ((p + 1)(p + g + 1))`. The first quotient is cut to 26
  bits, so what it leaves over can be computed exactly and joins the second part.
- From 10 on, the result is 1.

The second part is at most `2^-3.5` of the result, and its rounding errors add up to about `2^-50` of
itself, so the sum is within `2^-53` of the exact result. Measured: at most `2^-54.8` at 18,000
arguments. That is less precise than the others. But only about `2^27` arguments have a result that
isn't trivial, and most of them are far better.

### 4.7 The five functions in `f64`

**Target.** The owner accepted less than 1 ulp. A step is the distance between neighbouring `f64`s.

**Design.** The same steps and tables as for `f32`. The result is again `high + low`, and the last
addition rounds it. What differs, because an `f64` argument has 53 bits and not 24:

| Function | Difference |
|---|---|
| `exp` | A whole number up to 34,441 needs a first part of `ln2/32` with at most 37 bits. The power of 2 is multiplied in last, as two factors, so that a result next to the largest doesn't overflow on the way. A result below the normal range is first rounded to a multiple of its last bit, by adding and subtracting a power of 2: otherwise it would be rounded twice. |
| `log` | `z c` doesn't fit. `z` is split into 32 bits and the rest, both products are exact, and `r` has two parts. An argument below the normal range is multiplied by `2^54` first. |
| `sin`, `cos` | 192 bits of `1/(2 pi)` instead of 128, from a table of 1,216. The fraction of the turn is added up from four pieces of 32 bits without loss, because the nearest `f64` to a multiple of `pi/2`, `7506ac5b262ca1ff`, leaves only about `2^-63.5` of a turn. |
| `tanh` | The series serves arguments up to 1/4 and goes to `s^23`. At 1/16, where it ends for `f32`, the other formula could be off by 0.6 of a step before the last rounding by the bound by hand, and by 0.2 measured (28,000 arguments). |

**Error.** The last rounding adds up to half a step to these:

| Function | Before the last rounding, by hand | Measured | What decides it |
|---|---|---|---|
| `exp` | 0.036 | 0.024 | the same terms as for `f32` (4.3), `2^-57.8` of the result |
| `log` | 0.03 | 0.010 | near 1, the roundings in `r^2/2`: about `2^-59` of the result. Elsewhere about `2^-65`, and a result of 0.0039 has steps of `2^-60` |
| `sin`, `cos` | 0.012 | 0.006 | `sin a (cos r - 1)` for the point next to 0: about `2^-64`, and a result of 0.049 has steps of `2^-57` |
| `tanh` | 0.15 | 0.069 | from 1/4 on, the second part, `2^-5.6` of the result with about eight roundings |

"Measured" is the largest of 8,000 arguments for each of two to four ranges, computed by the same
operations in Python with exact fractions. So the bounds in the tests are 0.55 ulp, and 0.65 for `tanh`.

**Files.** `exp64.efe`, `log64.efe`, `sincos64.efe`, `tanh64.efe` and `parts64.efe`. The `f32` files stay as they
are, so the hashes of their code stay valid. New tables go into `tables.efe`: a hash covers only the
tables that a module names.

**Measuring without a full run.** 2^64 arguments can't be checked. Instead:

1. *Reference points*, 900 to 1,028 for each function in an `[f64]` section, by the same script as for `f32`.
2. *Sweeps.* `exact64.rs` encloses the exact result in integers, much closer than a step. `cargo test`
   compares 32,768 arguments or more of each function with it, and a run by hand in a release build many
   millions. An argument is `first + i * stride` as a pattern, so a sweep covers all sizes evenly or any
   range closely.
3. *The error before the last rounding*, as above.

**Finding hard cases.** Two things make an argument hard:

- *An angle near a multiple of `pi/2`*, where the reduction cancels nearly everything. For each exponent the
  worst ones are multiples of a denominator in the continued fraction of `2^e / (pi/2)`, so the
  script finds them exactly, as for `f32`. The 100 worst of all exponents are among the points, and 40
  arguments near a multiple of `pi/2` where a carry between two words of the product decides.
- *A result near the middle between two floats.* These aren't needed for a bound below 1 ulp, but
  they show the largest error. The sweeps print the arguments with the largest errors, and the
  worst go into the reference file, where Python confirms them. This finds the worst of the arguments
  tried, not of all.

### 4.8 Powers

**Target in `f32`.** The owner's: exact results exact, exact ties to even, at most 0.5000001 ulp for the rest.
In `f64`: less than 1 ulp, as for the other functions.

**Steps in `f32`,** all in `f64`: `x^y = e^(y ln |x|)`, and a sign.

1. `ln |x| = high + low` by the steps of `log32`, before its rounding. Off by about `2^-59.5` of itself.
2. `y ln |x|` as a sum of two. `y` has 24 bits and the first part of `high` 26, so their product is exact.
3. `e^(p + q)` by the steps of `exp32`, with `q` added to the small terms. The exponent is at most 104 in size, so the
   error from step 1 grows to about `2^-52` of the result, which is `2^-28` of a step. Measured: at most
   `2^-30.1` of a step at 30,000 pairs with exponents from 60 to 88 in size, by the same operations in Python.
4. The result is rounded to 48 bits, and then to an `f32`.

**Why 48 bits.** An `f32` or an exact middle between two has at most 25 bits. The computed value is off by `2^-52`
of itself and so rounds to that number exactly, because 48 bits are `2^-48` apart at half a unit. The conversion
then gives an exact result exactly and rounds a tie to even. No other step has to know which pairs are
exact. The price is up to `2^-25` of a step for a result that isn't exact but very close to a middle. Together
0.5 + 0.00000003 + 0.000000004, below 0.5000001.

**Special cases** by C's Annex F, the same as `powf` gives on Windows today (308 of 484 pairs in the investigation, those where
it decides):

| Arguments | Result |
|---|---|
| `y` is 0, or `x` is 1 | 1, also if the other one is a NaN |
| any other NaN | the NaN |
| `x` below 0 and finite, `y` not a whole number | the NaN |
| `x` below 0 or -0, `y` odd | the result for `\|x\|` with a minus |
| `x` is -1, `y` infinite | 1 |
| `x` is 0 or infinite, `y` infinite | the limit: 0 or infinity |

Without branches: 0, an infinity and a NaN take a finite stand-in, so large that the exponent lands beyond the range
for any `y` but 0.

**Steps in `f64`.** In a file of its own, `pow64.efe`. The exponent can be 745, so `ln |x|` has to be known to about
`2^-66` of itself. So `r^2/2` is a sum of two as well: the square of the first 26 bits of `r` is exact. The last step
follows `exp64`, with its care for results below the normal range.

| Source of the error in `f64`, for `x` beside 1.0078 and an exponent of 709 | `x` below it | `x` above it |
|---|---|---|
| The series of `ln` ends at `r^10/10`. What it leaves out is `r^11/11` | 0.0005 | 0.0005 |
| The roundings around `r^3/3` and what follows, which are `2^-15.6` of `ln x`: 7.3 below and 8.2 above, in units of `2^-53` of them | 0.105 | 0.113 |
| `r` has a second part above the step, and `r^2` times that part is left out | 0 | 0.021 |
| The last step, as in `exp64` | 0.036 | 0.036 |
| Together, if all of them add up | 0.142 | 0.171 |

So the bound by hand is 0.671 ulp with the last rounding, and `pow64` promises less than 0.68. Measured before the last rounding: up to 0.088 below, and 0.097 above.

The 7.3 and 8.2 are these roundings, each at its largest, as a part of the sum `tail` in the code. A rounding is half a last bit, so it weighs
less where the number is just below a power of 2:

| Rounding | Below | Above |
|---|---|---|
| `s = r r`, and `s r` | 0.50 + 0.50 | 0.52 + 0.53 |
| The constant 1/3, and `first` | 0.50 + 0.75 | 0.50 + 0.75 |
| `first + s (…)`, and its product with `s r` | 0.75 + 0.75 | 0.75 + 0.78 |
| The sums in `low`: with `r_rest - half_rest`, with `rest` (0 below), with what the first sums lost | 2 x 0.75 | 3 x 0.78 |
| `m low`, and the sum `p1` | 1 + 1 | 1 + 1 |
| Together | 7.3 | 8.2 |

The other roundings are under a thousandth of these. The three of the last term belong to them: the constant 1/10, its product with `r`, and
the difference `1/9 - r/10`. They only change the sum `1/9 - r/10` by a few `2^-53` of itself, and `r^6` times that sum is less than `2^-43` of `tail`. An exponent of 709.8 makes one unit 0.0144 of a step below, and 0.0139 above.

**The term `r^10/10` is new since 2026-12-29.** Until cdf9e38 the series ended at `r^9/9`. That left out 0.070 of a step below and 0.059 above, always with
the same sign, so the bound by hand was 0.73. But the comment in `pow64.efe` promised 0.62: the first version of this table counted four roundings and
forgot what is left out. This pair missed it:

| `x` | `y` | Before | Now, the nearest | Error before | Error now |
|---|---|---|---|---|---|
| `3ff0200b14d27778`, about 1.007823 | `40f5ff54566cd8e3`, about 90101.3 | `7f3ef9addcb476e8` | `7f3ef9addcb476e7` | 0.64140 ulp | 0.35860 ulp |

Three computations agree on both errors to 0.00001: `exact.py`, `exact64.rs`, and the reference that the second independent check wrote for itself.

*The form.* The code has `tables.PART9 - r .* 0.1` where it had `tables.PART9`. A plain `0.1` and not a new entry in `tables.efe`: that file is shared with the `f32`
functions, and any error of the constant is far too small to matter. The outside reviewer tried the same form.

*Where the error is largest.* Where `r` is large and `ln x` is not larger, and that is only next to the table step at 1.0078125. Below it `c` is 1 and
`r` is `x - 1`, up to 1/128. Above it `c` is 0.9846 and `r` starts at -0.0077. At the other steps `ln x` is at least twice as large as `r`, or `r` is
smaller. What is left there are the roundings of `tail`, which weigh most where `tail` is
the largest part of `ln x`. Searched with random pairs, 35 to 38 million each before and 51 to 53 million each now, with exponents from 600 to 709.7 in size:

| `x` | Before the last rounding: old | new | After it: old | new |
|---|---|---|---|---|
| 0.7071 to 1.4142 | 0.109 | 0.066 | 0.573 | 0.543 |
| 0.97 to 0.98 | 0.028 | 0.028 | 0.527 | 0.526 |
| 0.988 to 0.9885 | 0.030 | 0.031 | 0.528 | 0.528 |
| 0.9955 to 0.9962 | 0.037 | 0.037 | 0.532 | 0.534 |
| 1.0076 to 1.0078125 | 0.118 | 0.073 | 0.606 | 0.560 |
| 1.0078125 to 1.0082 | 0.135 | 0.086 | 0.616 | 0.570 |
| 1.0155 to 1.016 | 0.027 | 0.028 | 0.526 | 0.526 |
| 1.02 to 1.03 | 0.053 | 0.042 | 0.541 | 0.534 |

Another 61 million pairs from 0.7071 to 1.4142, with exponents from 700 and results in the upper part of a binade, gave at most 0.554 with the new code. So the 0.58 of the tests
holds outside the region with room to spare.

**A term that is easy to forget.** In `e^(p+q)`, `p = whole ln2/32 + u`, and the series has to run over `u + q`, not over `u`
with `q` added at the end: that leaves out `q u`. In `f64` it is up to `2^-50.5` of the result, and the first version was
wrong by up to 5 ulp. In `f32` it is `2^-53.5`, which the bound allows, but `pow32` does the same.

**Checks.**

- *References:* pairs of arguments, `x y result rest`, by `exact.py`. Whether `x^y` is an exact number is decided with whole
  numbers: `y = n / 2^k`, so `x` has to be a `2^k`-th power. Otherwise no result is a tie, and more bits always settle it.
- *Every exact tie in `f32`*, found by search: 930 in the normal range and 2,353 below it. Of the powers of 2 that `x` can
  have as a factor, the test takes 1 and both ends of the range; with both signs of `x` 10,013 pairs.
- *Every pair of the 8-bit types*, one hash for each `x`. That is less data than all results in full, and still
  every pair is compared.
- *The special cases* by a function written by hand, 30 values for each argument, in the scalar and the wide form.
- *Sweeps* over rectangles of patterns against integers in Rust: five in `f32` with 16,384 pairs each and nine in `f64`
  with 8,192. By hand any number. Two of the nine lie where `pow64` is least precise, and have a bound of 0.595 instead of 0.58.

## 5. Design Decisions

**math-1. References are written in Python's integers, with intervals.** Nothing may be
installed, and `decimal` has only `exp` and `ln`. An interval is a proof for each point, where a
high precision alone would be a belief.

**math-2. One NaN per type:** quiet, positive, without a payload. The IR text allows any, and x86 and
ARM make different ones, so without this the hashes would differ between platforms.

| `f8e4m3` | `f8e5m2` | `f16` | `bf16` | `f32` | `f64` |
|---|---|---|---|---|---|
| `7f` | `7e` | `7e00` | `7fc0` | `7fc00000` | `7ff8000000000000` |

Two rules follow for the tests. Where an `f32` result is compared with a reference, any NaN counts as any
other. For the narrow types that was so until 2026-12-28; now those comparisons are bit by bit. The hashes of the
16-bit types have the fixed pattern in place of every NaN. Where the
functions are compared with themselves on another platform, or with the Rust port, the bits
of the NaN count too. `one_nan_for_each_type` checks them.

For a narrow type the last operation is a `convert` of the `f32` NaN, which the IR text also leaves
free. The interpreter gives the pattern above. A backend has to as well.

**math-3. Scalar source, tensors only in the test.** The plan was one source for any rank. The
backend design holds a tensor that may be a scalar as two words, so such a function would not
become plain scalar code. The source is scalar now, and the test widens it.

**math-4. No branches,** although a branch could skip work, for instance for `exp` of a huge
argument. Without them one run of the wide form takes the same path as every scalar call, so
an exhaustive test covers all of the code, and the port stays line by line.

**math-5. Integers for the check of all arguments,** not a second floating-point formula with
more precision: its own rounding errors would need the analysis that the check is meant to
replace.

**math-6. More precision than `f32` needs.** The hard cases show that `exp` and `log` could do without
five of their operations' results (section 6). They stay: they cost a few additions and
multiplications, and without them correct rounding would hold only because no argument happens to be
unlucky. `f64` needs the same steps anyway.

**math-7. The hash of the results is asserted, not only printed** (`the_same_bits_on_every_system`). CI doesn't show the
output of tests that pass, and somebody would have to compare three logs. The price: a wanted change of an `f64`
result needs a new constant.

**math-8. No function of its own for a narrow type.** A backend converts, calls the `f32` function and converts back, as
the IR text says. Five functions times four types would be 20 more names that only do that.

**math-9. The hard cases go into `make.py` by hand.** They come out of the log of the run over all arguments, once
for each function. A script that edits `make.py` isn't worth keeping. What matters is checked: `exact.py`
computes each result anew, and the Efe code and `exact.rs` have to agree with it.

**math-10. No pin for a function that isn't through.** `sin` and `cos` got the hash of their code in the test only when
all 4,096 parts had passed. A hash for a part of them would claim more than was checked.

**math-11. A changed rectangle gets a new name in the log of the long sweeps.** `pow_tiny` and `pow64_near` are items of their own.
Otherwise a piece that was finished with the old rectangle would count for the new one.

**math-12. The hash over results keeps its old pairs.** The rectangles of the sweeps changed, but the hash still uses the ones from before.
So its number stays the one that three systems have confirmed.

**math-13. The 0.58 for `pow64` stays, except in one named region.** There the bound is 0.595, just above the largest error that was found, 0.5905. A
looser bound there, or everywhere, would hide the loss of a term.

**math-14. One more term in `pow64`, and a new promise,** the owner, 2026-12-29 (decision 365). The choice was between the term `r^10/10` and only a
higher number in the comment, 0.73. The term takes away the largest single part of the error, and that part always had the same sign. It costs
two operations for each call. The comment now says 0.68, because that is what the count by hand proves. The largest error found is smaller.

## 6. Verification

```bash
python -I runtime/math/reference/check.py          # the arithmetic, about 9 s
python -I runtime/math/reference/make.py --check   # the files are what the script writes, about 30 s
```

Run with Python 3.12.10 on Windows 11. `cargo test` never runs Python, so a change to the scripts
or the files needs these by hand, and `python -I runtime/math/make_tables.py --check`.

```bash
cargo test -p efe_cli --test runtime_math -- --nocapture    # about 18 s in a debug build
```

| Test | What it checks |
|---|---|
| `f32_results_are_the_nearest` | The error at each reference point is at most 0.5 ulp, and the result is the nearest `f32` |
| `special_values` | Zeros, infinities, NaNs, the largest and smallest, from a table written by hand |
| `one_nan_for_each_type` | The bits of the NaN, for each NaN of the 8- and 16-bit types and eight of `f32` |
| `every_narrow_pattern` | All patterns of `f16`, `bf16`, `f8e4m3` and `f8e5m2`, NaNs bit by bit |
| `the_scalar_form_gives_the_same` | Scalar and wide form at each reference point |
| `the_scalar_form_gives_the_same_for_narrow_types` | The same for every 8-bit pattern and every 61st of 16 bits |
| `an_f32_is_rounded_to_a_narrow_type_by_shifts` | The rounding that the tests of narrow powers use, against the interpreter's `convert` |
| `the_same_bits_on_every_system` | One hash over 333,312 results, compared with a constant |
| `a_sum_is_rounded_once` | `parts.round32` on sums on, beside and one `f64` away from the middle between two `f32`s |
| `only_operations_that_round_alike_everywhere` | The IR of the functions holds only `+ - * /`, `sqrt`, conversions, comparisons and operations on bits, and no branch |
| `the_integer_check_agrees_with_the_reference` | `exact.rs` against Python's results |
| `f64_results_are_within_their_bound` | The error at each `f64` reference point: at most 0.55 ulp, and 0.65 for `tanh` |
| `special_values_of_f64`, `the_scalar_form_of_f64_gives_the_same` | As for `f32`, NaNs bit by bit |
| `the_integer_bounds_agree_with_the_reference` | `exact64.rs` against Python's distances |
| `the_bounds_of_a_logarithm_hold` | The bounds of `exact64::log` at six arguments, against `exact.py` with 300 bits |
| `power::*`, `power64::*` | The checks of 4.8 |
| `powers_beside_a_table_step` | The 16 reference pairs of `pow64` near `x` = 1.0078: at most 0.595 ulp, and the pair that missed the former promise has the nearest result |
| `a_sweep_over_f64` | 32,768 arguments or more of each function against `exact64.rs`, and with `EFE_MATH_SWEEP` any number |
| `the_code_is_the_one_that_was_checked` | The code of all five functions is what passed for all 2^32 arguments |
| `every_f32` | Seven short ranges, and with `EFE_MATH_ALL` all 2^32 arguments |

By hand on Windows 11, x86-64, rustc 1.95.0. In CI at f92114f on Windows, Linux and macOS, the last on ARM (aarch64). What changed after that commit
has only run on Windows 11 here.

**All 2^32 arguments.** 4,096 parts of 2^20 for each function, in the wide form, release build. A part is
only logged after all its results were compared.

| Function | Code of commit | Parts that ran, all right | Hash of the hashes |
|---|---|---|---|
| `exp` | 647d48c | **0 to 4095: every `f32`** | `9f1d7f9e61f46e98` |
| `log` | 647d48c for parts 0 to 3945, 7c53fe8 for 3946 to 4095 | **0 to 4095: every `f32`** | `15fde52c22e3918c` |
| `tanh` | 7c53fe8 | **0 to 4095: every `f32`** | `18b6301b44a843f2` |
| `sin` | 7c53fe8 | **0 to 4095: every `f32`** | `dd3f6e2118c9dc7d` |
| `cos` | 7c53fe8 | **0 to 4095: every `f32`** | `bed9d62cf33045e5` |

So the wide forms of all five functions give the nearest `f32` for every argument. For the scalar form that follows as far as both forms do the same, which is checked
at the points named below. Two things have changed since 647d48c:

- Only comments of `exp.efe` and `log.efe`. The hashes of their code are equal in 647d48c and 7c53fe8:
  `b64b216f6f55d24d` and `4929db3d4d7ab5f6`. So the two halves of the run for `log` checked the same code.
- `exact.rs`: the part that `exp` shares with `tanh` is a function of its own now. The run used the
  version before that. The new one agrees with every reference point, but hasn't checked all arguments
  of `exp` and `log` again.

The hash covers the bits of all results, the NaNs too. So the same run on Linux or macOS shows with
one number whether the interpreter gives the same bits there.

Measured on this laptop while other work ran on it: with 8 threads about 2.4 parts a second for `exp`
and `log`. With one thread a part takes 2.3 s for `exp`, 3.4 s for `log`, 5.5 s for `sin`, 5.0 s for `cos`
and 4.2 s for `tanh`. From that, the time with 8 threads for what was left on
2026-12-24 (estimated). All of them are done since 2026-12-29:

| Step | Parts | Arguments | Time |
|---|---|---|---|
| 1 | `log:2727-4095` | below 0, all NaN | 9 min |
| 2 | `tanh:920-1042` | from 2^-12 to 10 | 2 min |
| 3 | `sin:920-2039`, `cos:920-2039` | from 2^-12 to the largest | 33 min |
| 4 | the rest of the three from 0 up | the result is x, 1, or a NaN | 40 min |
| 5 | the three below 0 | the same sizes; the sign is put on at the end | 85 min |

Steps 2 and 3 are where a result can be wrong by a rounding. They come first, `tanh` before the others
because it has the least precision to spare.

**The scalar form at other arguments.** The run over all arguments uses the wide form. The scalar
form is compared at the reference points, the hard cases, the special values and some ranges. Beyond those, a
throwaway script ran it at random arguments and compared the results with `exact.py`: 100,000 each for
`exp` and `log`, 40,000 each for `sin`, `cos` and `tanh`. None was wrong (efe.exe built in release from
17c4f1f).

**Hard cases.** The run also lists every argument whose exact result lies within `2^-25` of a step of the
middle between two `f32`s: 34 for `exp`, 134 for `log`, 79 for `sin`, 81 for `cos` and 4 for `tanh`. Those of the last three
come from the parts 920 to 2039, and 920 to 1042 for `tanh`: their results for a negative argument only have
another sign. The whole runs found just these again with a minus: 158 in all for `sin`, 162 for `cos` and 8 for `tanh`. The parts of `tanh` from 0 up that are outside this range have no hard case, and neither have those of `sin` and `cos`. All are in the
reference files, where Python found the same results. A change that moves the result by less than `2^-25` of a step can only make one
of these arguments wrong, and all of them are tested. So such a change is either noticed or harmless.

**What the tests can't notice.** Between that and an error of about `2^-10` of a step there is a gap. With
one entry of `EXP_POWER` off by `2^-37` every point passes: only one argument in 32 uses the entry, and
only one of those in some thousands is near enough to a middle. The check of all arguments does find
such an error, so the code is tied to it. `the_code_is_the_one_that_was_checked` holds a hash of the
code that passed: the module, `parts.efe` and the tables that the module names, without comments. When it
changes, the test fails and asks for the check again. All five functions have their hash there,
`sin` and `cos` since 2026-12-29.

**What that hash doesn't cover.** It ties the run to the Efe code, and to nothing else that the run used:

| Not in the hash | What covers it instead |
|---|---|
| The interpreter that ran the code | The tests here, at the arguments that they try. The rules of the operations themselves are tested in `efe_interp` |
| `widen`, which makes the wide form | `the_scalar_form_gives_the_same`, at the reference points |
| `exact.rs`, which decided what is right | `the_integer_check_agrees_with_the_reference`, against Python at the reference points and the hard cases |

They stay out on purpose. In the hash, any change to the interpreter would ask for hours of checking again.
Whoever changes how the interpreter computes with floats should run the check again by hand: the last column
of the table above says with one number for each function whether a result changed.

For the `f64` functions this means: a new function in `exp.efe` or a new helper in `parts.efe` would
change the hashes of the `f32` functions as well, although their results stay the same. So the `f64`
code gets files of its own, or the hash is narrowed to the functions that `exp32` and the others
reach. The snapshot of 647d48c then has to give the same new hash.

**Faults made on purpose.** Each was planted in a copy of the sources, one at a time, and `runtime_math`
ran in a release build. Each of these makes at least one test fail, besides the one that compares the
hash of the code:

| Function | Faults |
|---|---|
| `exp` | infinity from 88.5 on, not 89; the NaN isn't fixed; `1/5!` in place of `1/6!`; the series lacks `r^5/5!`; no `EXP_STEP_LO` |
| `log` | negative arguments don't give a NaN; +infinity for 0; an entry of `LOG_LO` is 0; the series ends at `r^5/5`; no `LN2_LO` |
| `sin`, `cos` | `1/4!` in place of `1/3!`; infinity isn't a NaN; the last bit of the third word of `TURN`; a lost sign; a cosine from the wrong point of the turn |
| `tanh` | the NaN isn't fixed; 1 from 8.5 on; a wrong coefficient of `s^5` |
| `round32` | no step to an odd number; a step from an odd one; a step of half the size inwards; the sign of the sum ignored; no step for a loss below 0 |

These make none fail, for the reason above: each moves the result by at most about `2^-28` of a step. So they
change no `f32`, and the code is a little more precise than it has to be.

| Function | Faults |
|---|---|
| `exp` | the last bit of an entry of `EXP_POWER`; no `EXP_REST`; the series ends at `r^6/6!`; the sum is rounded to an `f64` first |
| `log` | without what `base + r` loses; the series ends at `r^7/7` |

For `sin`, `cos` and `tanh` two faults of that kind were open until their hard cases were there. Planted again on 2026-12-28,
with the hard cases in the files:

| Fault | Now |
|---|---|
| The last bit of the fourth word of `TURN` | No test fails. It moves the angle by less than `2^-64` of a turn, and only from 2^87 on. That is below `2^-25` of a step unless the result is smaller than about `2^-12`, and then the hard cases don't prove that it is harmless. Settled on 2026-12-29: with the fault, `sin` and `cos` are still right at every argument from 2^87 up, the parts 1712 to 2039. A negative argument only changes the sign |
| The last bit of the fifth word | No test fails, and it has no effect: no argument reaches that bit. The same run with this fault also gave only right results |
| The series of `tanh` used up to 1/4 | No test fails, **but it is not harmless**: up to about `2^-13` of a step, by hand. The check of all arguments finds wrong results in the parts 998 and 999 within two seconds, such as `3e608deb` |
| The last bit of the third word of `TURN` | Noticed by three tests |

So for these three functions the tests alone don't protect the code. The hash of the code does. `tanh` has it since
2026-12-28, and `sin` and `cos` since 2026-12-29. So any change of their code fails a test now, also these.

*The same for `f64`,* 38 faults in `exp64.efe`, `log64.efe`, `sincos64.efe`, `tanh64.efe`, `parts64.efe` and
`tables.efe`, each in a copy that `EFE_MATH_ROOT` names. 32 are noticed. The first round missed four of
those, so the tests got the ranges in `a_sweep_over_f64` and the 40 arguments where a carry decides. These six pass:

| Fault | Why |
|---|---|
| `exp`: `k <= -1` instead of `k <= 0`; `TURN64`: last bit of the last word | No effect: for k = 0 no `y` is that small, and no argument reaches that bit |
| `exp` without `r^7 / 7!`; `tanh` without the term `s^23` | A loss of accuracy that stays within the bound |
| `tanh`: the series up to 0.3 instead of 1/4 | The same |
| `tanh`: the series up to 1/16 only | Up to 0.7 ulp, but so rarely above 0.65 that a short sweep doesn't meet it |

So a passing test shows the bound for the arguments that it tries, not that every constant is right.

*The same for `pow32`,* 20 faults, of which 16 are noticed. Three more:

| Fault | Why |
|---|---|
| The first product isn't exact | For an exact result or a tie, `y` is a small number, and the product is exact anyway. Elsewhere up to `2^-23` of a step |
| Rounding to 46 bits instead of 48 | Exact results and ties still come out right. The error passes the bound for about 1 pair in 10 million |
| The series of `ln` ends at `r^7/7` | Only for `x` near 1 and a large exponent, and there up to `2^-21` of a step |

They break the promise of 0.5000001 ulp, but only for pairs that lie that close to a middle. Only a long sweep can
meet one. The 20th fault showed that a term did nothing: the first sum of `ln |x|` loses no bits. The term is gone.

*For `pow64`* 20 faults, of which 19 are noticed. With the last, a result is 0 from `e^-745` on instead of `e^-746`. The exact
result there is at most 0.569 of the smallest `f64`, so the error is within the 0.58 that the test allows.

### The narrow types (2026-12-28)

**What they lacked.** The plan only said that something is missing. From the tests as they were at 7c53fe8:

| Missing | Now |
|---|---|
| The bits of a NaN that a function makes itself, as `log` of -1 or `sin` of infinity. The comparison with the reference took any NaN for any other, and `one_nan_for_each_type` gave the narrow types only NaNs as arguments | `every_narrow_pattern` compares every bit |
| The scalar form, which is what a backend compiles: `f16(exp32(f32(x)))` | `the_scalar_form_gives_the_same_for_narrow_types` |
| The special cases of `**`: zeros, infinities, NaNs, 1, the ends of the range | `special_powers_of_narrow_types`: 784 pairs for each type |
| `**` in `f16` and `bf16` at more than 400 pairs | `a_sweep_over_powers_of_16_bits`: 16,384 pairs for each, and by hand all 2^32 |
| The bits of a NaN and the scalar form of `**` | At the 400 reference pairs of 16 bits, and every pair of 8 bits, of which every 13th in the scalar form |

What was there already: all patterns of the five functions, and all pairs of the 8-bit types for `**`, against
results from Python. No Efe code changed: none of the new tests found a wrong result.

**How a narrow power is checked without Python.** `exact64.rs` gives bounds of the exact result. `nearest32`
rounds it to an `f32` with integers. If the middle between two `f32`s lies between the bounds, the result
counts as exactly that middle and goes to the even one, because the bounds are at most 2^-79 of the result apart.
`narrowed` rounds that `f32` to the type by shifts. So neither uses the interpreter or the platform.

**One bound.** `**` in `f32` may be off by up to 0.5000001 ulp, so it may miss the nearest `f32` where the exact
result is that close to a middle. If that middle lies right beside a middle of the narrow type, the narrow result is
the neighbour of what this test asks for. That would be allowed, and no pair has shown it. Trying
all 2^32 pairs of a type settles it. That was step 7 of the long sweeps: every pair gives just what this test asks for, in both types.

**All 16-bit patterns in the scalar form** take too long for `cargo test`, so it takes every 61st.

### The same bits on every system (2026-12-28)

`the_same_bits_on_every_system` computes 333,312 results of all functions and compares one hash of their bits with a
constant, `6250 9123 fb01 3f6f`. It is an assertion and not only a line of output, because CI doesn't show the output of a test
that passes. So a green run on a system means that it gives these bits.

| Part | Results |
|---|---|
| The five functions in `f32`, eight ranges each, 256 arguments each in the scalar form, and narrow types | 208,640 |
| The five in `f64`: over all patterns, over the ranges of the sweeps, and 256 each in the scalar form | 66,816 |
| `pow32`: the rectangles of the sweeps, `f16`, `bf16`, and 256 scalar | 28,928 |
| `pow64`: the same | 28,928 |

- *Where it matters.* The five functions in `f32` are compared with the one right answer in any case. An `f64` result and a power in `f32`
  only have to be within a bound, so without this test two systems could differ in the last bit and both pass.
- *The arguments* are fixed ranges, not the reference points, because those still grow.
- *When it changes on purpose:* a new formula for an `f64` function may change it and still be right. Then the new number
  goes in, and the record says why.
- *So far:* the same number on Windows 11, x86-64, in a debug and in a release build, and in CI at f92114f on Windows, Linux and macOS. The Mac is ARM (aarch64).

**Looked for in the tests and gone:** `powi`. The standard library says that its precision may differ between platforms. The
tests used it for powers of 2 only. `two` in `exact64.rs` makes those from bits. The interpreter itself still uses `powi` where it reads a pattern of a narrow type (`decode` in `round.rs`). That
isn't changed here, and the hash covers it. Other functions of the platform's math library
aren't used in these tests. The files are read with LF or CRLF.

**Time.** All 28 tests take 17 to 18 s in debug and 3 s in release on this laptop (i7-13650HX), with the check of all arguments
running beside them on two threads. Before the new tests it was 13 to 14.5 s.

**Faults for the new tests.** In a copy (`EFE_MATH_ROOT`), one at a time. Four in `f64` that passed every test before
fail this one now: `exp` without `r^7 / 7!`, `tanh` without `s^23`, and its series up to 0.3 or up to 1/16. For the other tests:

| Fault | Noticed by |
|---|---|
| `log32` gives its NaN a sign for `x` below 0 | `every_narrow_pattern`, `one_nan_for_each_type`, the two hashes |
| `pow32`: `1 ** NaN` is a NaN | `powers_of_every_pair_of_8_bits`, `special_powers`, `special_powers_of_narrow_types` |
| `pow32`: every `y` from 256 on counts as even | `a_sweep_over_powers_of_16_bits` and three more |
| The interpreter gives a narrow NaN a sign | Six tests of narrow types and powers, and the hash |
| The interpreter rounds a tie up in a narrow type | `every_narrow_pattern`, `powers_of_every_pair_of_8_bits`, `special_powers_of_narrow_types`, `an_f32_is_rounded_to_a_narrow_type_by_shifts` |
| `narrowed` rounds a tie up | The last two of these |
| `widened` takes every normal number twice as large | `special_powers_of_narrow_types`, `a_sweep_over_powers_of_16_bits` |
| `nearest32` rounds down up to 1/32 of a step above a middle | `powers_at_the_reference_pairs`, which compares it with Python's results. It got that line because no test noticed this fault at first |

Two faults in `f32_to_bf16` of the interpreter make no test here fail. A conversion to `bf16` doesn't use that function.
Rounding `pow32` to 46 bits instead of 48 still passes, as 4.8 and the list above say.

### The long sweeps of `f64` and the powers

All steps are through since 2026-12-29. `sweep64b.sh` in the folder `_lead2/long`, outside the repository, runs them with two threads at the lowest
priority, in pieces of up to about 2.5 minutes, and goes on from a log of what is finished. An item of `EFE_MATH_SWEEP` takes a
range of blocks for that: `pow:32:0-15` is the first half of `pow:32`. Both halves together try the same arguments as the whole.

| Step | Items | Results | Time with 2 threads (estimated) |
|---|---|---|---|
| 1 | `exp`: 0.001 to 709.7, and -0.001 to -745.2 | 2 x 64 blocks of 2^20 | 3 min |
| 2 | `log`: all positive numbers, 0.9 to 0.999, 1.001 to 1.1 | 3 x 32 | 2 min |
| 3 | `sin` and `cos`: 0.02 to 1000, and 1000 to 1.7e308 | 4 x 48 | 7 min |
| 4 | `tanh`: 0.001 to 19.1, and 0.25 to 0.4 | 64 + 32 | 3 min |
| 5 | `pow32`: four rectangles of 32 blocks, and `pow_tiny`, one of 32 | 160 | 4 min |
| 6 | `pow64`: seven rectangles of 20 blocks | 140 | 5 min |
| 7 | `**` in `f16`, and in `bf16`: every pair | 2 x 4,096 | 90 min each |
| 8 | `pow64_near`: two rectangles of 40 blocks where the error is largest | 80 | 3 min |

The times come from two to four blocks of each kind, measured with two threads while the other check ran. Step 7 is new. Steps 6 and 8 ran
with the new `pow64`, with a log of their own. All pairs of a rectangle are different, which the test
checks now. Before, the fifth one of `pow32` had only 2^23 different pairs, so its 32 blocks were 8 blocks four times.

**Results** (Windows 11, release builds). Every result is within its bound:

| Sweep | Results | Largest error in ulp | Bound |
|---|---|---|---|
| `exp` | 134,217,728 | 0.52642 | 0.55 |
| `log` | 100,663,296 | 0.50962 | 0.55 |
| `sin` | 100,663,296 | 0.50714 | 0.55 |
| `cos` | 100,663,296 | 0.50633 | 0.55 |
| `tanh` | 100,663,296 | 0.58545 | 0.65 |
| `pow32` | 142,606,336 different pairs, and 33,554,432 of `pow_tiny` | 0.5000000, and 4 not the nearest | 0.5000001 |
| `pow64` until cdf9e38, without the region beside 1.0078 | 146,800,640 | 0.52608 | 0.58 |
| **`pow64` now**, the same pairs | 146,800,640 | 0.52608 | 0.58 |
| **`pow64` now**, beside 1.0078 | 83,886,080 | 0.57490 | 0.595 |
| `**` in `f16` | 4,294,967,296: every pair | none is wrong; 2,470,176,774 need arithmetic | |
| `**` in `bf16` | 4,294,967,296: every pair | none is wrong; 3,149,859,334 need arithmetic | |

| Which build | What it ran |
|---|---|
| eea3744 | `exp`, `log`, `sin`, `cos`, `tanh`, `pow32`, the old `pow64`, and `pow_f16` in the blocks 0 to 671 |
| 9a2df40 | `pow_tiny`, `pow_f16` from block 672 on, and `pow_bf16` |
| a6c24f3 | the new `pow64` |

Between eea3744 and a6c24f3 only `pow64.efe` changed in the Efe code, and nothing in the interpreter (`git diff`). The powers in `f32` and the narrow types go through `pow32.efe`, which
doesn't use `pow64.efe`. So their results count for the code of today. "Wrong" in a 16-bit type means: not the nearest `f32`, rounded again.

The build of eea3744 still had the old fifth rectangle of `pow32`, with 8 blocks of different pairs. The last piece of `pow_f16` has 0 pairs that need arithmetic. The old test asked for more than 1 in 100 there.

### Where this stopped (2026-12-24, 19:19)

The owner stopped all tracks because usage ran low. Written by the lead from the commits and logs.

- **All arguments in `f32`:** `exp` is through, all 4,096 parts. Of `log`, 3,946 are right, 0 to 3945. Parts 3946 to 4095 are left, then `tanh`, `sin` and `cos`
  (steps 2 to 5 above). The log is `_lead\probes\math\all-647d48c.log`, and the run goes on from there.
- **`f64` and the powers** are written for `f32` and `f64`, with the tests named above. The long sweep over `f64` at ae1288f had only started.
- **`cargo test --workspace` passes** (added later that day) at 740ea5d, debug, Windows, rustc 1.95.0: 97 groups, 1,225 passed, none failed, 1 ignored
  (`footprint`, which is run by hand). An earlier run had failed at a timing test in `efe_interp/tests/maps.rs`, on a busy machine. It passed now.
- **Open:** see the next sections.

- **The independent check** of `exp` and `log` (ed835cf) is a draft (`_lead\probes\math-check\draft.md`). So far: two arguments near 1 where a
  distance in the reference file is off by one unit, and a section `[f64]` that a header names and that isn't there.

### The findings of the independent check (2026-12-28)

| Finding | State |
|---|---|
| Two distances in `log.txt` off by one unit, at `3f80000c` and `3f7fffff` | They were right again since 9c6c62d. The cause wasn't gone: `exact.nearest` took the distance from one bound only. Now both bounds have to agree. `check.py` asks for the nearest whole number instead of one that is off by at most 1. The old `exact.py` fails that at 1 of 1,000 random points, and one line of `sin.txt` was wrong |
| The header names a section `[f64]` that isn't there | It is there since 9c6c62d |
| `log` has no hash of its code in the test | It has one now, because all its parts are through |
| What the hash of the code doesn't cover | Said in section 6 and in the test |
| Narrow types are rounded twice | Said in 4.2, with all 9 arguments where it shows. The draft had found the three of `exp` and `log` |

One trap: a power can lie exactly halfway between two whole numbers of 1/65536, and then the bounds never
agree. That needs 70 bits, so `exact_power` recognizes exact results of up to 80 bits now, not 60.
`check.py` has 20 such squares. With the old limit the first of them never ended (stopped after 20 s).

### The second independent check (2026-12-29)

An agent that didn't write the code checked the branch at f92114f. Its scripts are in `_lead2/probes/check-b`, outside the repository.

**What it tried.** A reference of its own, with other formulas for pi, ln 2 and the functions, against `exact64.rs`, `exact.rs` and the
Efe code: about 114,000 arguments and pairs of the `f64` functions, and 38,500 in `f32`. The error of each `f64` function before its last rounding. A
search for the worst pairs of `pow64`. Narrow types. The constants and tables. The five `f32` functions gave no wrong result.

**What it found, and what changed.** The pairs of `pow64` were computed again before anything changed. The findings about `log` and `error32` were confirmed by
putting the old code back: then the new tests fail. For the last piece of `pow_f16` the new run counted 0 pairs that need arithmetic, of 67,108,864, so the old test had to fail.

| Finding | State |
|---|---|
| The last piece of `pow_f16` in the long sweep fails although every pair is right: its `x` are only -infinity and NaNs, and the test wanted 1 of 100 pairs to need arithmetic | Corrected. The share is counted among the pairs whose `x` is finite and not 0. A sweep that computes nothing where it should still fails |
| `pow64` is off by 0.5971 and 0.5954 ulp at two pairs, above the 0.58 of the tests | Both pairs are in `pow.txt`, and two rectangles cover the region. **More searching found 0.64140, above the promised 0.62.** Settled with one more term, see below |
| The fifth rectangle of `pow32` repeats its pairs after 2^23 | Corrected: `y` from 1/16 to 1, so 2^25 different pairs, all of its 32 blocks. The others had enough: 2^26, 2^26, 2^30 and 2^25, and 2^52 or more in `f64` |
| `exact64::log` for k = 0: the result can be 7.92 units above the lower bound, and the bound allowed 6 | Corrected to 11, derived again. The most in 66,001 arguments was 9.05. Results of `exact64::pow` don't change: it uses the lower bound only, and has 2^40 units to spare |
| `error32` stops the test for `y ln x` between about -746 and -730, because it needs a power of 2 above 2^1023 | Corrected, and tested with 0.5 and 2 to such powers |
| Texts that claimed too much or were out of date | Corrected |

*Found while correcting:* `powers_of_f64_at_the_reference_pairs` compared nothing finer than about 1,000 steps. It turned the patterns of two results into `f64`s
before it subtracted them, and their last bits were lost. Now it subtracts integers. Every reference pair passes the 0.58, but for the two new ones, which had the 0.62 then. The sweeps
and the other functions weren't affected: they compare in another way.

**`pow64` and 0.62 ulp.** Two searches of the old code took random pairs with results in the upper part of a binade and exponents from 700 to
709.7 in size:

| `x` | Pairs | Above 0.60 | Above 0.61 | Above 0.62 | Largest |
|---|---|---|---|---|---|
| 1.00775 to 1.0078125 | 121,842,484 | 1,068 | 67 | 1 | 0.62190 |
| 1.0078125 to 1.0079 | 122,913,127 | 10,497 | 1,814 | 206 | 0.64141 |

The searches ran a copy of `pow64` in Rust. At the eight worst pairs that were tried again the Efe code gives the same error, by two references in Python.
The owner chose one more term and a new promise (math-14). The outside reviewer had tried that term on Linux at cdf9e38, against mpmath with 300 bits: 0.3586 instead of 0.6414 at the pair of 4.8,
and at most 0.550 in 134,000 random pairs. The same two searches with the new code, with other random pairs:

| `x` | Pairs | Above 0.58 | Above 0.60 | Largest |
|---|---|---|---|---|
| 1.00775 to 1.0078125 | 176,960,603 | 0 | 0 | 0.57437 |
| 1.0078125 to 1.0079 | 171,763,242 | 5 | 0 | 0.58622 |

A search before the change, with the term in the Rust copy only, had taken 123 million pairs of both regions and found 0.57441 and 0.59047, with 7 above 0.58. So the largest error is still above the step, but at other pairs. Six of
these worst pairs are in `pow.txt` now, beside the ten worst of the old code. The Efe code gives the same errors at all 16, by two references in Python.

**The old code fails the new tests.** In a copy with the old line in `pow64.efe`, `powers_beside_a_table_step` finds 10 of its 16 pairs above 0.595, and `powers_of_f64_at_the_reference_pairs` fails too.
The other 29 tests pass, also `the_same_bits_on_every_system`: its number is the same for the old and the new code, so none of its 28,928 results of `pow64` changed.
With the new term added instead of subtracted four tests fail, also a short sweep and the hash.

**Faults for the new tests.** One at a time, in a copy:

| Fault | Noticed by |
|---|---|
| `exact64::log` allows 6 units, as before | `the_bounds_of_a_logarithm_hold` |
| `error32` divides once, as before | `powers_far_below_the_range` |
| The test counts no arithmetic for narrow powers, or takes every number for a NaN | `a_sweep_over_powers_of_16_bits`, `special_powers_of_narrow_types` |
| The rectangle of `pow_tiny` as before, in a long sweep | `a_sweep_over_powers` |
| 0.58 also beside the table step, with the old `pow64` | `powers_of_f64_at_the_reference_pairs`, `a_sweep_over_powers_of_f64` |
| The old `pow64` | `powers_beside_a_table_step`, `powers_of_f64_at_the_reference_pairs` |
| The patterns subtracted as `f64`s, as before | `powers_of_f64_at_the_reference_pairs` |

### Where this stands (2026-12-29)

**All arguments in `f32`.** Done: all 4,096 parts of all five functions are right, from a copy of 7c53fe8, on Windows 11 in a release build. No
argument is unchecked. The Efe code of these functions is the same today, and the test compares its hash.

**What isn't checked:**

- `f64` and the powers in `f32` and `f64` at all arguments: no sweep can try 2^64 of them.
- All arguments on Linux, macOS and ARM. CI runs the tests there, with some arguments of each function.
- Rust 1.85: CI builds the workspace with it. The tests ran with 1.95.0 only.
- Native code: no backend compiles these functions yet.

**CI at f92114f:** Windows 1,482 passed, none failed, 88 ignored. Linux and macOS 1,467 passed, none failed, 57 ignored each.
Since then `pow64.efe`, the tests of the math functions, their reference files with the scripts, and documents changed. No CI has run the new `pow64` when this is written. Here, on Windows 11, x86-64, rustc 1.95.0, the
whole suite at a6c24f3 in pieces, debug: 121 groups, 1,485 passed, none failed, 88 ignored. `runtime_math` passes with 31 tests in a debug and in a release build. `cargo fmt` and `clippy` are clean, and
`cargo +1.85 check` passes for `runtime_math`. `check.py` and the three scripts with `--check` pass, with Python 3.12.10. Only documents changed after that.

**Next:**

1. CI on the three systems with the new `pow64`.
2. Row 16: the interpreter uses these functions.

## 7. Related Docs

- [Compiler and runtime plan](../self-hosting/compiler.md)
- [Runtime](../self-hosting/runtime.md)
- [Float bits and wrapping arithmetic](2026-12-23-bits-and-wrapping.md)

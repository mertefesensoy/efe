# Loops over every integer, one rounding to a float, and sizes past `i64`

- **Date:** 2026-12-24
- **Status:** implemented
- **Scope:** `efe_interp` (ranges, conversions, sizes), `efe_check` (sizes, powers), the IR
  specification

PR 4f of the [pre-freeze plan](../self-hosting/pre-freeze.md). Planning the backend and the
runtime found two bugs in the Rust seed that give a wrong result without an error (F2 and
F4 of that list). Both are fixed here, before `efe-ir 1` freezes, with what else checking
the same kind of place found. Decisions 297 to 300.

## 1. Problem / Motivation

Each of these ran on `17c4f1f` without an error, except the power.

| Program | Printed | Right |
|---|---|---|
| `for i in 18446744073709551613_u64..18446744073709551615_u64` | Nothing | Two steps |
| `for i in 9223372036854775806_u64..9223372036854775809_u64` | One step | Three |
| `fn f(b) { for i in 253_u8..b { print(i); } }` with `b` = 258 | 253 to 257, though `i` is printed as `u8` | An error |
| `for i in x[0]..x[1]`, where `x` is a `tensor[E; 2]` of `u8` | `i` was an `i64`, though it is printed as `E` | A `u8` |
| `fn f(a, b) { for i in a..b { … } }` with `u8` bounds | `i` was an `i64` | A `u8`, as the README says |
| `f32(bf16(2549037389091700735))` | 2.5580446e18 | 2.5400302e18 |
| `fn f(x: tensor[f32; N])` with `N` = 2^64 - 1, given 4 numbers through untyped code | Accepted | An error |
| The same with `N * N` and `N` = 2^40 | Accepted | An error |
| `len(zeros(18446744073709551615_u64, 0))` | 9223372036854775807 | No such tensor |
| `1_u64 ** 18446744073709551615_u64` | An error: it overflows | 1 |

A slice or a text index past `i64` was refused, but the message named another number than the
program's.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/value.rs` | `RangeVal`: a range's exact bounds and their types. An integer becomes a narrow float without rounding first. Each dimension must fit an `i64`. |
| `crates/efe_interp/src/interp.rs` | The loop variable's type, the check before the first step, and what a size comes to. |
| `crates/efe_interp/src/round.rs` | `int_to_odd`. |
| `crates/efe_interp/src/{index,format,ops}.rs`, `interp/sound.rs` | Use the exact bounds, the shared power, and the three outcomes of a size. |
| `crates/efe_check/src/dim.rs` | `Poly::value` and `SizeValue`: not known yet, a number, or too large. |
| `crates/efe_check/src/bits.rs`, `consts.rs`, `typed_consts.rs` | `int_pow`, one power for constants and for the run. |
| `crates/efe_check/src/{text,expr}.rs` | Byte offsets of any integer type. |
| `crates/efe_interp/tests/ranges.rs`, `int_to_float.rs` | New: loops, slices, powers and sizes; and conversions. |
| `docs/ir/efe-ir-1.md` | "Loops" in section 9, and "The value of a size" in section 6. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The rules, the decisions and the plan. |

No golden changed, and the printed IR is the same.

## 3. Implementation Approach

**Ranges.** A range held two `i64`s, and each bound was cut to fit. It now holds `i128`s, which
have room for every integer type, and the type of each bound, or none for a weak one. A loop
takes its variable's printed type if that is known, the element type it stands for if it is
a variable, and otherwise the bounds' type. It then checks the first and the last integer
once. The counter is an `i128`, so it can pass the largest `u64`.

**Sizes.** All comparisons of a size go through `Interp::dim`, the deferred ones after a call's
arguments, and the soundness mode's own check. All three ask `Interp::eval`, which gave
`None` both for a size that isn't bound yet and for one that it couldn't compute, and `None`
passed. These are two outcomes now.

## 4. Mathematical / Statistical Details

**Rounding once.** The narrow types are rounded from an `f64`. An integer above 2^53 may not be
one, and rounding it to the nearest `f64` can land exactly halfway between two values of the
narrow type. That loses which side it was on, and ties to even may then go the wrong way.
2549037389091700735 is one below a halfway point of `bf16`, and its nearest `f64` is that
point.

`int_to_odd` instead cuts the integer to its 53 leading bits and sets the last one if it cut
off anything but zeros. A halfway point of a type with `p` bits needs `p + 1` bits, so for
`p` ≤ 51 an integer that isn't one never becomes one, and it stays on its side. So the second
rounding gives what one rounding would. `bf16` has 8 bits, `f16` 11, and the `f8` types 3
and 4. `f32` and `f64` are rounded from the integer directly. Only `bf16` was ever wrong,
since the others overflow long before 2^53.

**The value of a size.** A size is a sum of products. It is computed in `i64` in its printed
order, and a step outside `i64` makes it too large. Let `M` be the sum over all terms of the
coefficient's magnitude times each factor's, with 1 for a factor 0. No step in any order is
larger than `M`, so if `M` fits an `i64` the value is computed in any order. Only otherwise
does the interpreter follow the printed order, which needs the names.

## 5. Design Decisions

The owner's answers:

297. **A loop variable of unknown type takes its bounds' type.** The README and the
     specification said so, and the seed didn't. Keeping `i64` would have changed no program,
     but loops over large `u64` values couldn't have run in untyped code. An untyped loop over
     `u8` bounds that adds an `i64` to its variable ran before, and is an error now, as in typed
     code.
298. **A range that the variable can't hold is an error before the first step**, so nothing
     is left half done, and a backend checks once per loop and not once per step.
299. **An integer is rounded once to a float.** The IR's specification says so in PR 5, where the
     section it belongs in is.
300. **A size past `i64` fits no dimension.** The owner left open whether a step outside `i64`
     counts if the result would fit. It does: the checker already refuses such a size when
     it can compute it, `N * N / N` with `N` = 2^40 stops at `N * N` in ordinary arithmetic, and a
     backend can use its overflow flag. A size has only `+`, `-` and `*`, so `N * N / N` can't
     be written as one; the tests use `A * A - A * B + 4`.

**Left as it is.** `u64([1, 9223372036854775808])` is a runtime error, because an array of
untyped integers takes the type of the first. It is a TODO for the checker.

## 6. Verification

```sh
cargo test -p efe_interp --test ranges --test int_to_float
cargo test -p efe_check --lib dim
```

Run on Windows 11 with rustc 1.95.0:

- **Loops against a model**, for every pair of the nine integer types, with bounds beside the
  limits of both: both typed, one typed, neither, literals, and ranges through a parameter,
  a function's result, a variable and an element type. Each step's type is checked, and
  nothing is printed before an error.
- **Conversions.** 130,600 to the six float types, beside every kind of halfway point up to
  2^64, by seven routes, against distances in whole numbers. 68,964 more against exact
  fractions in Python (seed 98010).
- **Sizes past `i64`** in 17 places that compare one, each also with a size that fits and
  with `_`. The value of 40,000 random sizes matches their printed text, computed step by step.
- **The tests find the bugs.** All of them fail on `17c4f1f`, and the four on sizes fail on the
  commit before the one that fixes them.
- **Fuzzers with new seeds.** movefuzz 5,000 of each kind (98001), boundaryfuzz 10,000 and
  5,000 routes (98002, 98003), 20,000 expressions and 10,000 sizes (98004, 98005) and
  orderfuzz 4,000 (98006). The soundness mode found only the two accepted exceptions: 2,073
  empty containers and 28 open sizes.
- **Speed.** CPU cycles in 15 alternating pairs, beside another session's builds, as the median
  ratio to `17c4f1f`: a typed loop of 1.2 million steps 0.91, 150,000 short loops 0.995, and
  200,000 calls that compare sizes 0.86. So nothing got slower; the machine was too busy to
  call any of it faster.
- **Suites.** 1,216 tests in debug and 1,217 in release, fmt, Clippy, the docs, and a build
  with Rust 1.85. No golden changed.

**Not checked:** Linux and macOS, other than in CI.

## 7. Related Docs

- [Specification of `efe-ir 1`](../ir/efe-ir-1.md), sections 6 and 9
- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Order of constants](2026-12-24-constant-order.md), the PR before this one

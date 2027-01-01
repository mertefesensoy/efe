# The backend's increment 2, step 4: `f32` and `f64`

- **Date:** 2026-12-29
- **Status:** written; what ran where is in section 6
- **Scope:** `compiler/backend/`, `compiler/build.efe`, `runtime/`, `crates/efe_cli/`, documents

## 1. Problem / Motivation

`efe build` refuses every decimal number. Step 4 of [increment 2](../self-hosting/backend.md#what-increment-2-needs) (row 12 of
[the order](../self-hosting/compiler.md#the-order-of-the-pull-requests), decision 369) compiles `f32`, `f64` and floats without a type.
What has to print a float waits for step 5.

## 2. What Changed

| File | Change |
|---|---|
| `runtime/floats.efe` | New: `round`, `floor`, `ceil` and `%` |
| `runtime/fail.efe`, `runtime/runtime.efe` | The report of a whole number made by `/` that would become a float; the new file |
| `compiler/backend/floats.efe` | New: constants, arithmetic, comparisons, `sqrt` and conversions of floats |
| `compiler/backend/body.efe`, `scalar.efe`, `convert.efe`, `number.efe`, `calls.efe` | Send floats there, and call the runtime for rounding and `%` |
| `compiler/backend/facts.efe` | What of floats is covered, and what is refused |
| `compiler/build.efe` | `simple` knows the one refusal that `f32(…)` helps against |
| `crates/efe_cli/src/native.rs`, `toolchain.rs` | The messages; the two new files |
| `crates/efe_cli/tests/backend_common/floats.rs` | New: tables of programs with the results from Rust, and random programs |
| `crates/efe_cli/tests/backend_files/floats.efe`, `floats.s`, `tools/rounding.efe` | New: the golden, and the runtime's functions against the built-in ones |
| `crates/efe_cli/tests/backend_run.rs`, `backend_text.rs`, `build.rs` | The new tests, and the changed ones below |
| `docs/self-hosting/backend.md`, `compiler.md`, `pre-freeze.md`, `docs/reference.md`, `CHANGELOG.md`, `release/start/common.txt`, `memory/MEMORY.md` | What is covered now, and what comes next |

**The READMEs stay.** `main` builds 7 of the 37 programs, as before. The others need lists, structs, tensors or the text of a float.

**Existing tests that changed.** No test was removed but for the two unit tests that decision 371 replaces.

| Test | Change | Reason |
|---|---|---|
| `the_driver`, and the test of a broken runtime beside it (`backend_text.rs`) | `print(1.5_f64)` is refused at the `print`, not at the constant | The constant is covered |
| `refuses_ops_that_are_not_covered`, `refuses_other_untyped_numbers`, `refuses_types_that_are_not_covered` | `f16` and `bf16` stand where `f32` and `f64` stood | `f32` and `f64` are covered. New lines have the refusals of floats that stay |
| `refuses_globals` | A global `f16`; and `let G = 1.5;` that becomes an `f32` | A global `f32` and `{float}` are covered |
| `a_number_needs_no_type` (`build.rs`) | The place is the list, not the number in it | The number is covered |
| `a_decimal_number_is_explained` (`build.rs`) | Other programs, and one note for each reason | The old note said that `f32` and `f64` aren't covered |
| The message for something that isn't covered (`build.rs`) | The new list of what is covered | The same |
| `goes_through_every_golden` (`backend_text.rs`) | `f32`, `f64` and `{float}` are on the list of covered globals. Two programs more, with a tensor and an `f16` as a global | They are covered. The only golden file with a `main` and a global that was refused was one with a `{float}`, so the check needed new ones |
| The same | `values.ir` is the one file with nothing left that isn't covered. Before, each file had something | It has only `f32` arithmetic, `if` and `print` of text |
| `the_message_says_what_the_backend_covers` (`native.rs`) | Two types and four functions more | The same |
| `a_number_gets_the_first_type_that_fits`, `a_number_gets_the_type_of_the_parameter` (`native.rs`) | Replaced by `a_number_gets_an_f32_around_it` | Decision 371: the hint suggests `f32(…)` now, and no longer looks for a whole type |

## 3. Implementation Approach

**Covered:** `+ - * / %`, comparisons, `neg`, `abs`, `sqrt`, `round`, `floor`, `ceil`, `to_bits`, `from_bits`, constants, globals, parameters,
results and variables, conversions between `f32` and `f64`, from whole numbers and `bool`, and to `bool`.

**Refused with its place:** `print` of a float, a float that becomes a whole number, a float without a type that becomes an `f32` while the
program runs (step 5); `**` on floats, the math functions, and the four narrow types (increment 8).

**A float in a word.** Between two ops a float is its bits, zero-extended, in a home or in `rax`, as a whole number is. An op moves its operands into
`xmm0` and `xmm1`, computes, and moves the result back. So homes, calls and results stay as they are, and no other `xmm` register is used.

**Order of the work**

1. The runtime, in Efe on numbers: `round`, `floor`, `ceil` and `%`, against the interpreter's built-ins.
2. The code generator: constants, arithmetic, comparisons, conversions, globals, refusals.
3. The messages of `efe build`, documents, the count of programs.
4. Tables of special values, random bits, goldens, the scan, planted faults, the whole suite, and an independent check.

## 4. Mathematical / Statistical Details

**Comparing.** `ucomisd` sets ZF, PF and CF: all three if a side is a NaN, ZF alone if the sides are equal, CF alone if the left side is below, and none if it
is above. So `==` is ZF without CF (`sete` and `setae`), and `!=` is "not ZF, or CF" (`setne` or `setb`). `<` and `<=` swap their
sides and read "above" and "above or equal", which are false for a NaN. `setnp`, which the design named, isn't needed. A small Rust
program with these instructions agreed with Rust on 121 pairs of special values.

**A constant without a type** is the `f64` nearest to its digits. Where it becomes an `f32`, that `f64` is rounded again (decision 370). For
1.000000059604644775390625000001 this gives 1.0, where the digits alone would give the next `f32` above. So half of it has the bits 1056964608,
and 1056964609 if the constant stands where an `f32` is wanted.

**Rounding.** For 0 ≤ a < 2^52, the sum a + 2^52 lies where neighbouring `f64`s are 1 apart. So the processor rounds a to a whole number, to the even one of two
equally near, and taking 2^52 off again is exact. `floor` takes 1 off if that is above x, and `ceil` adds 1 if it is below. `round` and `ceil` put the sign of x back, so
`ceil(-0.5)` is `-0.0`. `floor` gives a 0 only for an x from 0 on, which has the right sign already.

**`%`.** Write |x| = m · 2^p and |y| = n · 2^q, with m and n below 2^53. If |x| < |y|, the result is x. Otherwise p ≥ q, and the size of the result is
(m · 2^(p-q) mod n) · 2^q, which is exact. The power is taken in steps of at most 11 bits, so that no product reaches 2^64.

**An `f32` through `f64`.** Each `f32` is an `f64`. The result of `round`, `floor`, `ceil` or `%` on two `f32`s is again an `f32`: a whole number near an `f32` needs no
more bits than that, and a remainder has no bit below the last one of both sides. So going back loses nothing.

**A `u64` n of 2^63 or more** becomes 2 · f(n >> 1 | n & 1), where f rounds a signed number once. The last bit stands for what was cut off, so a number beside a halfway
point is never taken for the halfway point. Doubling is exact.

## 5. Design Decisions

- **`f32(F)` in the hint** (decision 371). `let A = if yes() { 16777216.0 + 1.0 - 16777216.0 } else { 0.0 };` is 1.0 as an `f32`, and 0.0 with
  `let A: f32`, since then all of it is computed in `f32` (run). `f32(F)` keeps the result. Only a number beyond the range of `f32` differs: it gives
  infinity, and without `f32(…)` it is an error.
- **One word for a float without a type** (decision 372). In typed code a `{float}` is always a float: the checker makes a whole number one where it
  stands. That is a `global.get` or an `adapt` from `{integer}` to `{float}`, and it checks the mark of `/` first.
- **One version of the four runtime functions, in `f64`.** The design named a second constant for `f32`. One version is half the code, and exact (section 4).
- **NaNs are made equal in the tests, not in the programs.** A `!=` that is wrong for a NaN could otherwise hide itself.
- **The hint of a refusal names only what helps.** `print` of a float, a float that becomes a whole number, `**` and the four narrow types have a note each, and none of
  them speaks of a type.

## 6. Verification

**Run only on the Windows laptop of this work, with less than 4 GB of free memory.** So nothing was built there with cargo. The interpreter of step 3's build ran the new
compiler instead, and each native program was compared with `efe run`, with all NaNs counted as equal:

- **Every table of `backend_common/floats.rs`,** also against Rust's own results: the special values in every op, 400 rounds of random bits, whole numbers, constants,
  floats without a type. Also 5 random programs, 8 of the 10 errors by `/`, the program of the golden, and `examples/primes.efe`, whose text is that of step 3. No difference.
- **`runtime/floats.efe`** against the built-in functions, in the interpreter: 26,844 comparisons, and before that 20,000 rounds of random numbers. No difference.
- **The refusals:** the 44 of the tests in `backend_text.rs` and `build.rs`, with their places and reasons.
- **The count:** 7 of the 37 programs.
- **The test files and `efe_cli`** were type-checked with `rustc`, not run.

**38 planted faults,** each in a copy of its own. 30 were noticed at once. The others:

| Fault | What it was |
|---|---|
| In `%`, a normal divisor with a remainder below the normal numbers was put back wrongly | **A gap in the tests.** Both random tests take such numbers now, and notice it |
| `floor` without the sign of x | The code did nothing. It is gone |
| An `f32` moved with `movq`, in and out | Only the bits above the `f32` differ, and every reader ignores those. The golden `floats.s` shows it, no result does |
| `left >= 12` for `left >= 11`, and `p = 1` left out for a remainder of 0 | The same result in more steps. `4096` for `2048` is noticed |
| `from_bits` to an `f32` without its own narrowing | The `u32` that it takes has zeros there already |
| `>=` for `>` in `floor` | The backend refused the runtime. Written as `!(n < x)`, it is noticed |

**The independent check,** by an agent that wrote none of this: 71 random programs of its own and about 25 written by hand, all as under `efe run`; about 15
refusals; and `f32(…)` around 215 marked places in 60 programs, with the same output each time. It found no wrong code. It found the two tests that failed in the
first run of CI (`goes_through_every_golden`, which failed once more in the second run, and `a_decimal_number_is_explained`), three complaints of `clippy`, and a comment that was too strong.

**In CI:** the whole suite. To run it: `cargo test --release -p efe_cli`, and `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run float_` for
other random programs.

## 7. What is left

- **Step 5** prints floats, and covers what is refused here for that reason. Then `ON_UNTYPED`, `untyped_number` and `simple` can go, with their tests.
- **A text that isn't Efe code.** Where a whole number made by `/` becomes a float without a type, the interpreter says ``can't become `a float` `` and
  ``convert it explicitly with `a float(…)` ``. The runtime copied it exactly. Both have plain words since
  [the record on visible errors](2027-01-01-visible-errors-and-a-strangers-folder.md).

## 8. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 4, 10 and 12
- [Step 3](2026-12-29-backend-globals-weak-integers.md) and [the message for decimal numbers](2026-12-29-decimal-numbers-message.md)

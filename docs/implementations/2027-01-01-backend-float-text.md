# The backend's increment 2, step 5: printed floats, in the code generator

- **Date:** 2027-01-01
- **Status:** written; what ran where is in section 6
- **Scope:** `compiler/backend/`, `compiler/build.efe`, `crates/efe_cli/src/native.rs`, tests

## 1. Problem / Motivation

After [step 4](2026-12-29-backend-floats.md) `efe build` computed with `f32`, `f64` and floats without a type, but refused what needs the text of one:
`print`, a float that becomes a whole number, and a float without a type that becomes an `f32` while the program runs. The last two need it for their
errors. Step 5 of [increment 2](../self-hosting/backend.md#what-increment-2-needs) covers them. This record is about the generated code. The digits
come from the runtime (`runtime/shortest.efe`), and aren't described here.

## 2. What Changed

| File | Change |
|---|---|
| `compiler/backend/floats.efe` | `to_whole`: a float as a whole number. `adapted`: a float without a type as an `f32`, with its check. `fits_f32` takes the bits of a constant |
| `compiler/backend/convert.efe`, `numbers.efe`, `body.efe` | Send both there, also from `global.get` |
| `compiler/backend/printing.efe` | `print` of a float |
| `compiler/backend/calls.efe` | The four new functions of the runtime |
| `compiler/backend/covered.efe`, `facts.efe` | `print` of floats is covered, and the two conversions are no longer refused. `constants`, `is_from` and a part of `source_type` are gone |
| `compiler/build.efe`, `crates/efe_cli/src/native.rs` | The advice to write `f32(…)` is gone, and so are the notes about printing and whole numbers |
| `crates/efe_cli/tests/backend_common/float_text.rs`, `backend_run_floats.rs`, `backend_text_floats.rs`, `backend_files/float_text.efe`, `float_text.s` | New: the tests of this step |
| `crates/efe_cli/tests/backend_common/native.rs`, `backend_run.rs` | `whole_cases` moved to the first, so both test files can use it |

**Existing tests that changed or went.**

| Test | Change | Reason |
|---|---|---|
| `a_number_gets_an_f32_around_it` (`native.rs`) | Gone | It tested `untyped_number`, which wrote the advice. Nothing is refused for that reason any more |
| `a_number_that_becomes_an_f32_gets_a_hint` (`build.rs`) | Replaced by `decimal_numbers_build` | The same. Its programs build now |
| `a_reason_about_a_decimal_number_is_known` (`native.rs`) | The lines about `print` and whole numbers are gone, two about `**` and `adapt` are new | Nothing is refused for those reasons |
| `a_decimal_number_is_explained` (`build.rs`) | Four programs that build now are gone, one with `**` on a global is new | The same |
| `what_is_not_covered_yet_is_shown_in_plain_words` (`build.rs`) | The message no longer ends with "It can't print decimal numbers yet" | It can |
| `the_driver`, and the test of a broken runtime (`backend_text.rs`) | `1.5_f16` stands for `1.5_f64` | They need a program that is refused |
| `refuses_ops_that_are_not_covered` (`backend_text.rs`) | The seven lines about `print` and conversions are gone, one with `**` on `{float}` is new | They are covered |
| `refuses_globals` (`backend_text.rs`) | `G ** 2.0` stands for `G + 1_f32`, and `1.5_f16` for `1.5_f64` | The same |
| `refuses_floats_as_another_type` (`backend_text.rs`) | The constant `1e39` is no longer refused. The two refusals beside it are in `refuses_conversions_that_no_program_has` | The run reports it: `a_constant_that_no_f32_holds` and `a_constant_too_large_for_an_f32_stops` |
| `goes_through_every_golden` (`backend_text.rs`) | `float_constants.ir` and `int_floats.ir` have nothing left that isn't covered, and the list is sorted | Both print floats. The order of a folder isn't the same everywhere |
| `the_start_page_says_what_efe_build_covers` (`docs.rs`) | `len("a")` stands for `0.5` | It needs a program that is refused |

## 3. Implementation Approach

**Printing.** The bits of a float are one word, and the runtime gets that word: `rt.print.f32(bits)`, `rt.print.f64(bits)`. For a float without a type it is
`rt.print.weak(19, bits)`. Labels, spaces and the order of the arguments are as for every other type.

**A float as a whole number.** `to_whole` widens an `f32` to an `f64`, keeps those bits in `rdx` for the report, and uses `cvttsd2si`, which cuts off what
stands behind the point. Then it checks, and calls `rt.fail.convert_float(bits, to)` if the type can't hold the number.

**A float without a type as an `f32`.** `adapted` rounds it with `cvtsd2ss`. If the result is an infinity and the number wasn't one, it calls
`rt.fail.adapt_float(bits, to)`. Only `adapt` and `global.get` have this check. `f32(x)` is a `convert` and gives the infinity, as under `efe run`.

**A constant** becomes an `f32` while compiling if that gives a finite number. Any other one goes the way of a number that only the running program knows, so `f32(…)` gives an infinity there and an
`adapt` reports it. The checker refuses an `adapt` of such a constant before, so only IR written by hand has one.

**The bits in both reports are those of an `f64`.** The two functions don't get the type that the number had, and a report shows every float as an `f64`.

## 4. Mathematical / Statistical Details

`cvttsd2si` gives the whole part of x if that is from -2^63 to 2^63 - 1. For every other x, and for a NaN, it gives -2^63. Call the result r.

- **Types below 64 bits:** r has to be in the range of the type. -2^63 is in none of them, so a NaN and a number too large are caught by the same comparison.
- **`i64`:** r = -2^63 is right only if x is exactly -2^63. The next `f64` below is -2^63 - 2048, and the next above is -2^63 + 1024, which gives another r.
  So then the bits of x have to be 0xC3E0000000000000.
- **`u64`:** r from 0 on is right. This takes each x above -1 and below 2^63, and -0.5 gives 0. If r is below 0, the code computes r' from x - 2^63:
  - For x from 2^63 to below 2^64 the subtraction is exact, since x is a multiple of 2048. r' is from 0 to 2^63 - 2048, and setting the top bit adds 2^63.
  - From 2^64 on, x - 2^63 is at least 2^63, so r' = -2^63.
  - For x from -1 down, x - 2^63 is at most -2^63 after rounding, so r' = -2^63. A NaN stays one, with the same r'.
  - So r' below 0 is the error, and there is no other one.

**Infinity as an `f32`.** Without its sign, an infinity has the bits 0x7F800000, and every NaN has more. So equality finds the infinities alone. The number was finite if the 11 bits of its exponent
aren't all ones. The smallest size that rounds to an infinity is the middle between the largest `f32` and 2^128, 3.4028235677973366e38, which goes to the even side, upwards.

## 5. Design Decisions

- **`f64` bits in both reports,** and not a code for the type before. That would be a third argument that changes no text.
- **No comparison with the limits of the type as floats.** The interpreter compares so, and then needs a second step for 2^63 and 2^64. Checking the whole number afterwards uses the
  code that other conversions have.
- **The check for infinity reads bits.** `ucomisd` with a constant would also work, but needs the constant in a register and a rule for NaN.
- **`u64` doesn't branch on x >= 2^63 first.** The first result already says it, so there is one comparison less, and the numbers below 2^63 take the short way.

## 6. Verification

**The normal run** of the branch, with the runtime of commit 57f02a9: [53139646433](https://github.com/mertefesensoy/efe/actions/runs/53139646433). Linux: 1535 tests passed and 8 are
left out. Windows: 62 and 62 passed. After it, one special case was taken out (the last planted fault below). The run of the branch's last commit covers that.
The tests of this step compare each native program with `efe run`, byte for byte. Those of the first three points also compare it with what Rust computes:

- **Printing:** every power of 2 of both types with the numbers beside it and the other sign; each power of ten from 1e-8 to 1e20, and 16 hard numbers, each with four neighbours in both types,
  and without a type; 80,000 random floats.
- **Whole numbers:** both types into all nine whole types, at each limit, half a step and one step beside it, and at the next floats. Everything that fits is in one program. Of the errors,
  each kind has a few, each in a run of its own, with its text. 2^63 and 2^64 and the floats after them are all in.
- **Floats without a type** where they meet an `f32`: 17 numbers in five places each, with both sides of the middle that rounds to an infinity.
- **Random programs:** 6 of step 4's, with each result printed as a float. Only `efe run` says what they print.
- **Every error** is compared with its place and the quoted line, since stderr has to be the same.
- **A constant that no `f32` holds** is the one thing without a second opinion: `efe run` never gets such a program, so the test has the text of the error.

**By hand, on a branch that isn't merged, and before the special case was taken out,** in [53140684707](https://github.com/mertefesensoy/efe/actions/runs/53140684707): 1,000,000 random floats, 200 random programs, and all 2,601 errors of
floats as whole numbers beside the 2,619 numbers that fit. No difference.

**20 planted faults,** one at a time, in the same code, in [53140687890](https://github.com/mertefesensoy/efe/actions/runs/53140687890). Each was tried against the tests of this step and the tests of `backend_text.rs` about floats and refusals. The native tests of step 4 weren't run for this. 19 were noticed:

| Where | Faults |
|---|---|
| Printing | The code of a whole number for a float without a type; `rt.print.f64` for an `f32`; code and payload swapped |
| `to_whole` | An `f32` not widened; -2^63 refused; no check for `i64`; no second check for `u64`; its top bit left out; another number than 2^63 taken off; the wrong type in the error |
| `adapted` | None in `global.get`; the check also in `f32(…)`; an infinity refused; the sign not left out; another number in the error; `f64` in the error; every constant taken as one that fits |
| Refusals | `adapt` of a float to any type; `convert` to a number without a type |

The golden notices most of them by itself, since it has the text. Of the 17 that change what a program does, 16 were also noticed by a native program. For the other, every constant taken as one that fits, the
native test wasn't among those that were run; a test of the text noticed it.

**The one that nothing noticed** was a case of its own for a constant in `f32(…)`. Without it, the program makes the same infinity while it runs. So the case changed no result, and it is gone.

To run it: `cargo test --release -p efe_cli --test backend_run_floats --test backend_text_floats -- --include-ignored`, on Windows for the first.
`EFE_SEEDS=100..125` before it prints 1,000,000 other floats in `prints_random_floats`.

**One failure on the way was the test's own.** `refuses_floats_as_another_type` first had a line that gave an `adapt` the type `i32` in the IR text, where the result goes to a parameter of
the type `f32`. The IR reader refused that, with "the argument for `a` of `@f` doesn't fit its type" (`compiler/ir/check.efe`), before the backend saw it. So that text was never a valid
program, and the backend made nothing wrong. `refuses_conversions_that_no_program_has` has the same refusal in a program where only a `print` reads the result, which takes every type.

**`main` builds 9 of the 37 programs, and built 7 before.** Both new ones are in `docs/guide/variables-and-types.md`:

- the one with the operators, which starts with `print(7 + 2, 7 - 2, 7 * 2);` and prints `7.0 / 2.0`
- the one with `let price: f32 = 2.5;`, which prints `f32(count) * price` and `price * 2`

The other seven have no float: `first-program.md`, three in `functions.md`, `eggs.efe` in `modules.md`, the `steps` in `variables-and-types.md`, and `examples/primes.efe`.

## 7. What is left

- `**` on floats, the math functions and the four narrow types stay refused, each with its place. They belong to increment 8.

## 8. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 4, 10 and 12
- [Step 4](2026-12-29-backend-floats.md)

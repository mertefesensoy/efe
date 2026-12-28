# The native backend, increment 2, step 1: whole numbers

- **Date:** 2026-12-26
- **Status:** implemented, and checked by somebody who wrote none of it (section 6)
- **Scope:** `compiler/backend/`, `runtime/`, `crates/efe_cli/tests/backend*`, `docs/self-hosting/backend.md` (section 12, two places, and `**` in section 10)

## 1. Problem / Motivation

Increment 1 compiles `i64`, `u64`, `u8` and `bool`. A program with any other whole number is refused, and so are bit operations,
shifts, `**`, `abs`, `wrapping_…` and the bits of a number. This is the first of the six steps of increment 2
([What increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)).

**New:** the types `i4` `i8` `i16` `i32` `u16` `u32`; conversions between the nine whole types and `bool`, both ways; `&` `|` `^` `<<`
`>>` `**`; `abs`, `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `to_bits`, `i8_from_bits` to `i64_from_bits`. An untyped constant may
stand in a conversion, `i32(300)`, and as a shift count, `x << 3`.

**Still refused, with its place:** every other use of an untyped number (step 3), `match` and `for` (step 2), floats (steps 4 and 5), and an op with two
sides of different types, which only hand-written IR has.

## 2. What Changed

| File | Change |
|------|--------|
| `compiler/backend/number.efe` | New. What the files below share: the code of an op with its checks, a table of the types, whether a word fits a type, and the low bits of a word as a number of a type |
| `compiler/backend/scalar.efe` | Arithmetic for every width, bit operations, shifts, `abs`, `wrapping_…` |
| `compiler/backend/convert.efe` | New. Conversions, `to_bits` and `from_bits` |
| `compiler/backend/facts.efe` | The new ops and types, beside those of increment 1; two sides of one type; where an untyped constant may stand |
| `compiler/backend/body.efe` | The built-ins, `**` as a call, `print` by sign |
| `compiler/backend/calls.efe` | The new functions of the runtime |
| `runtime/fail.efe` | All ten type names, the three hints, shifts and powers |
| `runtime/power.efe` (new), `runtime/runtime.efe`, `runtime/wide.efe` | `**`, and a power of two words |
| `crates/efe_cli/tests/backend_common/whole.rs` | New. Makes the test programs from tables, with what they have to print by 128-bit arithmetic in Rust |
| `crates/efe_cli/tests/backend_run.rs`, `backend_text.rs`, `backend_files/` | The tests of section 6 |
| `docs/self-hosting/backend.md` | The names of the runtime's functions, and `**` by steps |
| `.github/workflows/ci.yml`, `docs/reference.md` | All tests of the backend in the release step, with overflow checks (decision 343) |
| `crates/efe_cli/src/toolchain.rs` | `convert.efe`, `number.efe` and `power.efe` are built into `efe`, for [`efe build`](2026-12-26-efe-build.md) |
| `crates/efe_cli/src/native.rs`, `tests/build.rs`, `docs/reference.md` | `efe build` says that it covers every whole type, and suggests each of them for a number without a type |
| `compiler/backend/facts.efe` | `PROGRAM_TYPES` and `PROGRAM_OPS` are `pub`, for the test that compares them with those words |

## 3. Implementation Approach

**A number is a whole word:** a signed one with its sign in all 64 bits, an unsigned one with zeros above it. Every op may rely on that and leaves it so.

**First the exact result, then the range.** For a type of at most 32 bits, one word holds the exact result of each op. Only a product of two `u32`
needs the word without a sign. The checks:

| Type | A word fits if |
|---|---|
| `i8` `i16` `i32` | `movsx` or `movsxd` of its low part gives the same word |
| `u8` `u16` | it isn't above the largest value, compared without a sign |
| `u32` | `mov ecx, eax` gives the same word |
| `i4` | it is -8 to 7, two comparisons |

**Four places where the obvious code is wrong.** Each has a test and a planted fault:

1. **From `u64` into a signed type.** 18446744071562067968 has the bits of -2147483648, so the check with `movsxd` lets it through. A number of an
   unsigned type is compared with the largest value of the target instead, without a sign.
2. **`!` on `u32`.** `xor rax, 4294967295` doesn't exist. So it is `not`, and then `mov eax, eax`.
3. **`<<`** drops the bits that it pushes out, and the rest is read as the type: `1_i8 << 7` is -128. For `i4` that is `shl` and `sar` by 60.
4. **`-128_i8 / -1`.** In 64 bits `idiv` doesn't trap, and gives 128. The range check finds it.

**An untyped constant in a conversion** is checked while compiling. If its value is in the target type, the result is a constant like any other, and `bool` gives 0 or 1.
If not, the code at that place jumps straight to the report. The program is compiled all the same, so `i8(300)` gives its error when the running program gets there, after all that
it printed before, and nothing if it never does. **An untyped shift count** is an `i64` if it is below 0, and else a `u64`, and goes through the check of any other count.
A constant whose uses aren't all of these two kinds is refused at its own place, as before.

**`**`** is a function of the runtime. A negative exponent is an error, also for a base of 1. The bases 0, 1 and -1 are answered at once. For all others the size
is multiplied step by step in one word. If the result doesn't fit, `rt.fail.power` computes it again in two words, up to 2^127, for the message.

**The runtime's new functions:** `rt.fail.small_u64(op, v, code)`; `rt.fail.shift_i64` and `shift_u64(count, code)`; `rt.power.signed` and `unsigned(a, b, code)`,
which report their own errors.

**Order of work:**

1. `number.efe` and `convert.efe`, the types, increment 1's ops for them, untyped constants in conversions, and two sides of one type.
2. Bit operations, shifts, `abs`, `wrapping_…`, the bits of a number, untyped shift counts.
3. `power.efe` and `**`, and the corrections to `backend.md`.
4. Planted faults, the times, and this record.

## 4. Mathematical / Statistical Details

**Why one word is enough.** For types of at most 32 bits, a size is at most 2^32 - 1. A sum is below 2^33. A product of two `i32` is at most 2^62, and one of
two `u32` at most (2^32 - 1)^2, which is below 2^64 but can be above 2^63.

**The steps of a power.** For a base of size 2 or more, 2^127 is reached after at most 127 steps and passed after 128, so the loop ends whatever the exponent is. The interpreter
computes in 128 bits with a sign. So -2^127 is the last number that it shows, and from +2^127 on it shows the two operands.

**The hint** of an overflow goes by the type T and the exact number N, as in `backend.md`: T has less than 64 bits and `i64` holds N; else `i64` or `u64` holds
N; else none does.

## 5. Design Decisions

- **backend-31. One more file than planned, `number.efe`: a departure from the plan.** `scalar.efe` needs the low bits of a word after `<<`, `convert.efe` needs them for `from_bits`, and both make
  code with checks. Two files that import each other don't exist in Efe. *The other choice* was one file for everything, too long to check by reading.
- **backend-32. An untyped constant in a conversion is checked while compiling** (the owner), and only the error is left to the program. The digits are compared with the limits of the type in
  `number.efe`, which the checks in the program use too. *The first version* (dd5933a) left the whole check to the program. The count of a shift still does that. The checker
  refuses every constant count out of range whose value it knows, but not one of 2^63 or more in a `let`, so the check in the program stays (section 6).
- **backend-33. An untyped constant is refused where it stands,** and not where it is used, so the messages of increment 1 stay.
- **backend-34. The list of increment 1 stays by itself in `facts.efe`,** because the generator of random programs is compared with it.
- **backend-35. A power in one word first,** and in two only for an error. The design squared. Steps are easier to check, and there are at most 128. A loop with 10,000,000 powers
  of 2 with exponents from 1 to 62 took 0.75 to 0.81 s, and 0.1 s without the power, so about 70 ns for each (three runs each, this machine).
- **backend-36. Four test programs instead of one or five.** What takes the time is the size of the text, since the backend and the assembler run in the interpreter, in a debug build. One program for
  all was the longest test of the file, and added 61 s. Four that start together added 22 s on the same day, with all their cases on all types.
- **backend-37. `cargo test` has six of the nine types whole, and `i8`, `i16` and `u16` only beside their limits** (the lead). These three share their code with other types but for the width. The rest is in the
  four `every_` tests, which CI's step for the large tests runs without a change there.

**Departures from the plan,** which had been approved before the code:

| Departure | Reason |
|---|---|
| `number.efe`, a file more | backend-31 |
| A constant in a conversion is checked by the compiler, not by the program | The owner's answer to the first version, backend-32 |
| `**` works in one word, and in two only for the message of an error. The plan had two words throughout | backend-35 |
| Four test programs, and a part of the types only in a release build | The time, backend-36 and backend-37 |
| No test has a constant shift count out of range in Efe source | #61 refuses it. The counts are in variables and in IR written by hand |

## 6. Verification

```text
cargo test -p efe_cli --test backend_run --test backend_text
cargo test --release -p efe_cli --test backend_run -- --ignored every_
```

`backend_run` needs Windows. `backend_text`, which has `whole_powers` and the goldens, runs on every system.

**What the tests compare.** Each program runs natively and in the interpreter, and stdout, stderr and the exit status have to be the same bytes. What the results are and which
of them fit comes from Rust's `i128`, so a mistake that both sides share shows too.

| Test | What |
|---|---|
| `all_arithmetic` | `+ - * / %`, the six comparisons, `-` and `!` at the edges of `i4` `i32` `u32`, every pair of `i4`. **Not `i64`, `u8` and `u64`,** which `numbers` of increment 1 has. Its results are compared with the interpreter only, and not with `i128`. Constants without a type: both limits of all nine types, 38 wrong ones in a conversion, each behind a `print`, and three places where a wrong one never runs. Shift counts of 2^63 and 2^64 - 1 in a `u64` variable, for `<<` and `>>`, with an `i64` and a `u64` on the left. `bool(300)` in ops that show its word, as a constant and from a variable, and 5000000000 as the right side of `wrapping_…` |
| `all_bits` | `&` `\|` `^`, shifts, `abs`, `wrapping_…`, `to_bits` and `from_bits` on the same six types |
| `all_conversions` | Those six and `bool`, each into each. **`beside`:** `i8`, `i16` and `u16`, with one error for each check: `+ - *`, `-x`, `**`, conversions, shift counts, a division and a remainder by 0, and for `i8` and `i16` also `/` by -1 and `abs`. What fits: both limits and most ops on them, with `%`, `** 1`, and `from_bits` for `i8` and `i16`. **It doesn't have** `&` `\|` `^`, five of the six comparisons, conversions from and into `bool` or into each other, and a negative exponent. Those are in the `every_` tests |
| `all_powers` | `**` on those six, on both sides of 2^63, 2^64 and 2^127, with exponents 0, -1, 127, 128, 2^32 and the largest of the type. `1 ** -1` and 2^127 itself are cases of their own |
| `untyped_counts` | Constant shift counts out of range, in IR written by hand: 32 and -1 for an `i32`, 2^63 and 2^64 - 1 for a `u64`. The interpreter reads no IR, so the expected text stands in the test |
| `every_arithmetic`, `every_bits`, `every_conversions`, `every_powers` | The same on all nine types and with every error, but `every_arithmetic` leaves out `i64`, `u8` and `u64` too. Ignored in a debug build, and part of CI's step for the large tests |
| `whole_powers` | `runtime/power.efe` and `wide.power` in the interpreter against `i128`: edges, and 540 pairs that look random and are always the same. Each power that has to be refused runs alone, with a `raw.exit` that stops the interpreter |
| `the_text_of_whole_numbers` | A golden with the text of each new form. The scan of the texts and the assembler take it |
| `refuses_two_types_in_one_op`, `refuses_other_untyped_numbers` | IR written by hand with an `i64` and a `u8` in one op, for nine ops, and constants without a type in every other place |

**The three places for a wrong constant** (the owner), one signed and one unsigned type each: in a branch that never runs (`no_branch`), in a loop of no rounds (`no_rounds`), and after a
`print` whose text appears first (each of the 38 cases). A fourth is a function that is never called (`never`).

**Constant shift counts that are out of range.** The checker refuses one whose value it knows, also with a name: `let n = 40; f() << n` for an `i32`, and
`let n = -1` (run). It keeps known values as `i64`s, and since #61 it reads literals beyond them. **So the check in the program stays reachable from Efe source,** by a constant in a `let` that is 2^63 or more:
`let n = 9223372036854775808; f() << n`, and also with 18446744073709551615. `let n = -9223372036854775808` passes too, because its digits alone are 2^63. The native program and the interpreter give the same error for all three (run).
Every other constant count out of range reaches the check only in IR written by hand. A count that isn't a constant, as in `x << (if b { 64 } else { 0 })`, is an `if` that gives an
untyped number, and is refused at its place until step 3 (run). From a `let mut` it is an `i64`, and stops as in the interpreter (run).

**Times** on Windows 11 with 20 processors, building not included, after the last merge of `main`. No other heavy job of these tracks had a slot, but the machine wasn't empty, and it
was slower than some hours before: `backend_run` had taken 146 and 155 s in debug then. So only neighbouring runs can be compared.

| Tests, seconds | Debug | Release | Release with overflow checks |
|---|---|---|---|
| `backend_run`, 31 tests | 208, 234, 212, 226 | 61, 56 | 45, 64, 49 |
| `backend_text`, 50 tests | 130, 143, 153, 163 | 23, 24 | 25, 25 |
| The large tests of `backend_run`, 7 | not run | 211, 231, 150, 197 | not run |
| The large test of `backend_text`, 1 | not run | 73, 75 | not run |

"Overflow checks" is a release build with `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true`. It took 76 s to build with two jobs in an empty folder of its own. The variable works: `i32::MAX + 1` in a throwaway test panicked with it
("attempt to add with overflow") and gave -2147483648 without it.

**What step 1 adds,** each pair one after the other:

| | Without its tests | With them | More |
|---|---|---|---|
| `backend_run`, debug | 177, 193 | 212, 226 | 35, 33 |
| `backend_text`, debug | 160, 170 | 153, 163 | nothing that can be measured |
| The large tests of `backend_run`, release | 58, 50 | 150, 197 | 92, 147 |

So `cargo test` takes about 35 s longer, a little more than the 30 s that were allowed. Held to four processors, in release, the four `every_` tests took 171, 368 and 160 s, and the three large tests of increment 1 in the same file 39, 53 and 39 s (the third run is after the last merge, the others before it).

**After the independent check** the tests of both files hardly take longer. In debug, old and new tests in turn, on the same evening: `backend_run` 120 and 139 s before, 121 and 131 s after; `backend_text` 74 and 74 s before, 77 and 89 s after.

**The slowest tests in a debug build,** in seconds, with all of the file running at once. So a time includes waiting for the others, and the sum means nothing:

| `backend_run` | | `backend_text` | |
|---|---|---|---|
| `blocks` | 205 | `refuses_another_runtime` | 132 |
| `a_long_chain` | 170 | `refuses_a_program_for_its_stack` | 86 |
| `random_programs` | 160 | `the_driver` | 70 |
| `all_conversions` | 153 | `refuses_too_many_blocks` | 68 |
| `numbers` | 151 | `a_frame_of_a_page` | 60 |
| `prints_more_than_the_buffer_holds` | 145 | `goes_through_every_golden` | 60 |
| `all_arithmetic` | 135 | `refuses_broken_ir_with_both_places` | 58 |
| `all_powers` | 126 | `marks_at_least_one_character` | 54 |
| `all_bits` | 111 | `random_programs_have_everything` | 52 |
| `frames` | 97 | `refuses_other_untyped_numbers` | 49 |

**A small part that `cargo test` could keep,** if the owner wants the rest only in the release step (a proposal, nothing is changed): `slice`, `reports`, `untyped_counts`, `all_arithmetic` and `all_powers` of `backend_run`
(44 and 45 s in debug), and `the_text_of_whole_numbers`, `whole_powers` and `refuses_two_types_in_one_op` of `backend_text` (25 and 29 s). By the table below it would still notice all 48 planted faults,
but 14 of them only by the golden: those of shifts, `wrapping_…`, `abs`, and conversions. With `all_bits` and `all_conversions` too, each fault but "two types let through" is noticed by a test that compares results. That takes 58 and 58 s for `backend_run` instead of 44 and 45, and is what this record recommends. What it would miss of increment 1 wasn't tried.

**Decided by the owner on 2026-12-26 (decision 343):** the larger of the two proposals. `cargo test` keeps those seven tests of `backend_run` and three of `backend_text`. All others are left out of a debug build, and CI's release step runs
every test of both files with the overflow checks on. To run them by hand, in Bash:

```text
CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true cargo test --release -p efe_cli --test backend_run --test backend_text -- --include-ignored
```

On the same machine, one run each, building not included: the ten tests took 81 s in debug, 47 for `backend_run` and 29 for `backend_text`. All 89 tests of both files took 209 s in release with the overflow checks, 156 and 50. All passed.
CI's step for the depth limits stays an ordinary release build, because that is what users get. So CI builds in release twice.

**What a debug build notices and a release build doesn't:** an overflow in the Rust code of `efe`, which the overflow checks bring back, and one `debug_assert!`, in `crates/efe_cli/src/modules.rs` (read: the only one
outside of tests). It stands where every program is compiled, so the other tests of `cargo test` still reach it in debug. That a debug build uses the stack differently is assumed, not looked at.

**Planted faults.** 48, one at a time on committed code, each undone afterwards. **Each was noticed by `cargo test` itself,** without the ignored tests. "Golden" is `the_text_of_whole_numbers`. It notices
any change of the text it holds, so it says little about the results. None of the 48 was noticed by the golden alone. The independent check then planted others, below.

| Fault | Native tests that noticed it | On every system |
|---|---|---|
| sar for shr | `all_bits` | golden |
| shr for sar | `all_bits`, `all_conversions` | golden |
| shift width one too large | `untyped_counts`, `all_bits`, `all_conversions` | golden |
| shift width one too small | `all_bits`, `all_conversions` | golden |
| count without its check | `untyped_counts`, `all_bits`, `all_arithmetic`, `all_conversions` | golden |
| count checked with a sign | `untyped_counts`, `all_bits`, `all_arithmetic` | golden |
| signed count reported without a sign | `untyped_counts`, `all_bits`, `all_arithmetic` | golden |
| << keeps the bits pushed out | `all_bits`, `all_conversions` | golden |
| wrapping keeps the upper bits | `all_bits`, `all_conversions` | golden |
| i4 without its range check | `all_bits`, `all_conversions`, `all_arithmetic` | golden |
| i4 without its lower limit | `all_arithmetic`, `all_conversions` | golden |
| i4 lets 8 through | `all_bits`, `all_arithmetic`, `all_conversions` | golden |
| i8 without its range check | `all_conversions` | golden |
| i16 without its range check | `all_conversions` | golden |
| i32 without its range check | `all_bits`, `all_arithmetic`, `all_conversions` | golden |
| u8 and u16 without their range check | `all_conversions` | golden |
| u8 and u16 checked with a sign | `all_conversions` | golden |
| u32 without its range check | `all_arithmetic`, `all_conversions` | golden |
| i16 checked as i8 | `all_conversions` | golden |
| the check with a sign on a u64 | `all_conversions` | golden |
| i64 and u64 without a check | `all_conversions` | golden |
| a u32 product reported with a sign | `all_arithmetic` | golden |
| ! on u32 without its second line | `all_arithmetic` | golden |
| i4 low bits read without a sign | `all_bits` | golden |
| abs without a check | `all_bits`, `all_conversions` | golden |
| smallest / -1 without a check | `all_arithmetic`, `all_conversions` | golden |
| constant: one above the limit fits | `all_arithmetic` | none |
| constant: the largest left out | `all_arithmetic` | golden |
| constant: the smallest left out | `all_arithmetic` | golden |
| constant: below the smallest fits | `all_arithmetic` | none |
| limit of i16 one too large | `all_arithmetic`, `all_conversions` | golden |
| limit of u32 one too small | `all_arithmetic` | none |
| lower limit of i32 one too large | `all_arithmetic` | none |
| a wrong constant stops the compiler | `all_arithmetic` | golden |
| hint: 2^63 counted as an i64 | `all_bits`, `all_powers` | none |
| two types let through | none | `refuses_two_types_in_one_op` |
| a count needs the same type | `untyped_counts`, `all_bits`, `all_arithmetic`, `all_conversions` | `refuses_two_types_in_one_op`, golden |
| power: the smallest number refused | `all_powers` | none |
| power: 1 ** -1 let through | `all_powers` | none |
| power: wrong sign for an odd exponent | `all_powers` | `whole_powers` |
| power: the sign left out of the message | `all_powers`, `all_conversions` | none |
| power: one step too few | `all_powers`, `all_conversions` | `whole_powers` |
| power: 126 steps at most | `all_powers` | `whole_powers` |
| power: +2^127 shows its number | `all_powers` | none |
| power: just above 2^127 let through | none | `whole_powers` |
| power: the carry left out | `all_powers` | `whole_powers` |
| power: always the code of i64 | `all_powers`, `all_conversions` | golden |
| hint past 128 bits by the type | `all_powers` | none |

Two of them first showed less than they should. The first form of "`1 ** -1` let through" didn't compile, and planted again it went unnoticed, because `cargo test` left that case to the release test. So did "+2^127 shows
its number". Both are now cases of their own in `all_powers`. "Just above 2^127 let through" shows only in `whole_powers`, and "two types let through" only in the test with IR written by hand, since no Efe program leads there.
"A wrong constant stops the compiler" is a fault that breaks the compilation on purpose.

The faults ran before the last changes of the tests (the shift counts, and the two cases above). After these only the two faults that the changes were for ran again. **None of these 48 was planted after the merge of `main`**
at 6ea5154, with #59 and #61. It changed nothing in `compiler/backend/` or `runtime/` (by a diff), and all tests of both files passed on it. The faults of increment 1 weren't planted again.

**Changed tests of increment 1.** Two refusals were of ops that compile now: `print(i64(f() == 1))` and `print(i32(f()))` became `print(f64(f()))`, a variable of `1_i32` became `1_f32`,
and `&` and `abs` became `match` and `len`. No golden of increment 1 changed.

**The independent check.** Somebody who had written none of it ran a release build on Windows, at 50951b0, with a model of their own in Python: 36 random programs, 12,606 results and 2,121 errors over every op, type and operand form,
1,320 powers and 1,829 errors of `**`, and 22 cases of constants. **No result and no text of an error was wrong** for a program that the checker accepts. Of 16 faults that they planted, `cargo test` missed 5, and 4 showed only in the golden.

What changed because of it, in the tests and in this record. The compiler and the runtime stayed as they were:

- **`whole_powers` sees a refusal.** In the interpreter `raw.exit` did nothing, so a power that was refused wrongly went on and gave the right number.
- **`beside`** has `%`, `from_bits`, `** 1` and a division by 0.
- **`all_arithmetic`** has the two `bool`s and the long constant. `print` shows any word but 0 as `true`, so `print(bool(300))` had shown nothing.
- **Two types in one op** are refused in a test for `rem`, `pow`, `bitand`, `bitor`, `bitxor` and `eq` too.

Eight faults, planted one at a time after these changes, on the merged tree:

| Fault | Native tests that noticed it | On every system |
|---|---|---|
| `largest(4)` in `runtime/power.efe` set to 32766 | `all_conversions` | `whole_powers` |
| A long constant in `wrapping_…` that isn't loaded (`right.before` left out) | `all_arithmetic` | golden |
| `bool(300)` as a constant that keeps its digits | `all_arithmetic` | golden |
| A variable of 300 as a `bool` that keeps its number | `all_arithmetic` | golden |
| `pow` with two types let through | none | `refuses_two_types_in_one_op` |
| `bitand` with two types let through | none | `refuses_two_types_in_one_op` |
| `rem` on `u16` missing from the list | `all_conversions` | none |
| `from_bits` to `i16` missing from the list | `all_conversions` | none |

**Known limits with IR written by hand.** No Efe program leads there, and the interpreter reads no IR to compare with. One of each was run:

- **A wrong result type is compiled without a word.** `add %a, %a : i8` with two `i64` of 100 prints 200, and `const 300 : i8` prints 300. `facts.efe` looks at the types of the operands, and at the result type only for constants, `if`, conversions and `from_bits`, to see that the type is covered.
- **`to_bits` and `from_bits` between types that don't belong together** give "bug in the native backend: no code for `to_bits`", at the place of the function and not of the op: `to_bits` of an `i32` as a `u8`, `from_bits` of a `u32` as an `i8`.
- **An untyped constant above 2^64 - 1 or below -2^63** gets through as a shift count. The assembler stops it: "expected a number from -9223372036854775808 to 18446744073709551615", at a place in the assembly text. In a conversion the one above, 18446744073709551616, ends the same way.

**Not checked:** Linux and macOS, which CI covers. The generator of random programs doesn't make the new ops (step 6). The faults of increment 1 weren't planted again. The full test suite hadn't run with these last tests when this was written. The random programs of the independent check aren't in the repository.

**With `efe build`.** The command came to `main` while this step was in review, and was merged into it. What changed for the command:

- **The suggested type.** For a number without a type, `efe build` tries `i64`, `u64`, `i32`, `u32`, `i16`, `u16`, `i8`, `u8` and `i4` in this order, and names the
  first with which the program is still right. The wide types come first, because a program that needs no particular type does best with `i64`.
  With `let n = 5; f(n)` and an `f` that takes an `i16`, it suggests `5_i16`. A test builds the program with that change and, on Windows, runs it.
  Another asks the checker about all nine types.
- **The bytes of `primes.exe`:** 26,624 instead of 25,600. The program uses only `i64`, but the runtime's functions that report an error now know every whole
  type, and they are in every program. The new hash went in after all 89 tests of the backend had passed.
- **The count stays 3 of 37.** The other programs need more than whole numbers.

## 7. What steps 2 to 6 need

The content of the steps is in [What increment 2 needs](../self-hosting/backend.md#what-increment-2-needs) (decision 351). This is what the code says about them. Read, not tried.

**Where a new op goes,** in this order:

1. `compiler/backend/facts.efe`: the op with its types in `PROGRAM_OPS`, and a new type in `PROGRAM_TYPES`. What isn't in the lists is refused at its place. `works_on` says which types an op is looked up by,
   `operands` which values it reads, and `has_two_sides` whether both sides must have one type. If a constant without a type may stand there, `gives_a_type` and `looked_at` have to know.
2. `scalar.efe` or `convert.efe`: the instructions and the checks, as a `number.Code`. It lists each check that can fail with the runtime function that reports it.
3. `body.efe`: an arm in the `match` over the ops, which loads the operands, takes the `Code`, and stores the result.
4. `calls.efe`: a row for each new runtime function. The table is compared with the runtime's IR before anything is printed. Then the function itself in `runtime/`.
5. Tests: the golden `whole.efe` or a new one, a table in `whole.rs`, the refusals in `backend_text.rs` that no longer hold, and planted faults. A new instruction form has to be in the assembler and in the test's scan.

**What each step has to update for `efe build`:**

- **New files** in `compiler/` or `runtime/`: the lists in `crates/efe_cli/src/toolchain.rs`, which build them into `efe`.
- **What is covered:** the words of `COVERED` in `crates/efe_cli/src/native.rs`, the sentence in `docs/reference.md`, and the list of types and ops in the unit test
  `the_message_says_what_the_backend_covers` of `native.rs`. The start page of the release, `release/start/common.txt`, says the same words, and a test in `docs.rs` compares them.
- **`primes.exe`,** if its bytes change: its size and hash, `PRIMES` in `crates/efe_cli/tests/build.rs`.
- **The number of programs** that can be built, if it changes: in all four READMEs. The ignored test in `docs.rs` shows the new one.
- **Only in step 2:** the note "`for` loops aren't covered yet" in `native.rs`, with its test in `build.rs`, and the function `simple` in `compiler/build.efe`, which counts such a loop as the only thing that is missing. No test covers `simple` itself.

**To try one program,** with a release build of `efe`:

```text
efe build a.efe --keep
```

It leaves `a.ir` and `a.s` beside `a.exe`. The compiler and the runtime are built into `efe`, so build `efe` again after each change to them.

Then compare what `a.exe` and `efe run a.efe` print, on both streams, and their exit status.

**The runtime** may use only what `RUNTIME_OPS` names: a part of the ops on `i64`, `u64` and `bool`, with `if`, `while`, variables and calls. A text is only a constant that `raw.text` reads. It has no list, global, `match` or `for`. Each of its `+ - *` is checked, and a failure is an internal error.
The bit operations of this step compile for programs, but aren't in that list, so a runtime function that needs them has to add them there.

| Step | What is there | What will be hard |
|---|---|---|
| **2. `match`, `for`, blocks** | `body.efe` writes `if` and `while` with a list of what is left to do (`todo`), so no function calls itself. `graph.efe` computes both bounds, and `program.efe` refuses a program above 5,000 blocks | **The counter of blocks.** It takes the place of the refusal, only where the bound is above 5,000, and has to stop at the same op as the interpreter. The order of the two limits counts: calls are checked first. **The loop to the last number of a type,** which may not add 1 to it. A range with bounds of another type than the variable has three errors in a fixed order |
| **3. Globals and weak integers** | A constant without a type stands as digits (`Where.Number`). `facts.given_a_type` lets it pass only into a conversion or a shift count. `facts.uncovered` refuses every global | **Every value has one home of 8 bytes,** and a weak number needs two words. That changes `Where`, the homes, the arguments of calls and the results. After that, an `if` that gives `{integer}` can be a shift count. Today it is refused |
| **4. `f32` and `f64`** | `convert.efe` and `number.efe` know whole types only: `number.width` is 0 for all others, which gives `NONE`, and most of these functions then stop. **`fits` doesn't:** any type that it doesn't know gets the check of `u32`. The SSE instructions are on `main` (#59) | The operands stand in `rax` and `rcx` everywhere. NaN in comparisons, and the conversions at the limits of the whole types |
| **5. The text of floats** | `wide.efe` has sums, products and powers of two words | The digits come from exact integers: four numbers of at most 36 digits of 32 bits each, in a fixed block of the runtime's variables ([section 11](../self-hosting/backend.md#what-is-written-in-what)). `runtime/output.efe` lists those variables today, and has no such block. This part is Efe on `raw`, so only native runs test it |
| **6. Generated programs** | The generator is compared with `facts.FIRST_TYPES` and `FIRST_OPS` (`backend_files/tools/ops.efe`), the part of increment 1 | From then on it is compared with `PROGRAM_TYPES` and `PROGRAM_OPS`, and the two `FIRST_` lists can go (backend-34) |

**What later increments wait for,** so that it isn't lost while the toolchain is parked:

- **Before increment 3:** text on a console, with a test that a program started on a console can still write to a file, and `used()` of `output.efe`, which gives a 0 after `flush()`
  ([record of increment 1](2026-12-24-backend-increment-1.md)).
- **Before increment 4:** the model of ownership for parts that are taken out before a branch and put back after it ([`backend.md`](../self-hosting/backend.md)).
- **Before increment 8:** `@` on `i64` and `u64` with exact sums needs a new design (a TODO in `memory/MEMORY.md`), and the math functions. These are unfinished on the branch `track/math`, whose record says what is left.

**Open questions**

- **For whoever does step 3:** whether the check of an untyped constant count should move to the compiler once a weak number may be a count. Today it stays in the program (backend-32), and a constant of 2^63
  or more in a `let` reaches it, or -2^63.
- **For whoever does step 2:** whether `facts.efe` should check the result types of ops, and the range of untyped constants. Without that, IR written by hand can compile into a wrong program (section 6).
- **Not a question, but easy to miss:** the names of the runtime's functions for steps 2 to 5 are a proposal in `backend.md`, and a step may change them. If it does, section 12 has to say so.

## 8. Related Docs

- [The backend's design](../self-hosting/backend.md), above all sections 4, 10 and 12
- The records of [increment 1](2026-12-24-backend-increment-1.md) and of [the rules for increment 2](2026-12-26-increment-2-rules.md)

# The native backend, increment 2, step 3: globals and weak integers

- **Date:** 2026-12-29
- **Status:** done, and checked independently. Waits for the outside reviewer
- **Scope:** `compiler/backend/`, `compiler/build.efe`, `runtime/`, `crates/efe_cli/`, `docs/self-hosting/backend.md` (section 12)

## 1. Problem / Motivation

Step 2 compiles whole numbers, `if`, `while`, `match` and `for`. A program with a global is refused, and so is a number that keeps no type
of its own, as in `print(4)`. This is the third of the six steps of increment 2
([What increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)), row 11 of the list of work, decision 366.

**New:** globals that are whole numbers, `bool`, `str`, `()` or a weak integer; weak integers in every op that a checked program can
have them in; `adapt`; the check of the range of untyped constants.

**The goal:** a native program gives the same stdout, stderr and exit status as `efe run`.

**Still refused, with its place:** a float global, `{float}`, a weak integer that becomes a float (step 4), a global of type `range` and
every range with an object (increment 3), and `{integer}` as a parameter, a function's result, a variable or the variable of a `for`. The
checker makes no such program, but somebody could write such IR.

## 2. What Changed

| File | Change |
|---|---|
| `compiler/backend/globals.efe` | New: the initializers as functions, what `_start` does with them, and the places |
| `compiler/backend/weak.efe` | New: numbers without a type. How one stands in two words, its ops, and how it gets a type |
| `compiler/backend/graph.efe` | Several roots. Each bound is the largest one over the roots |
| `compiler/backend/facts.efe` | Looks at the initializers instead of refusing each global, covers `{integer}`, `global.get` and `adapt`, and refuses a constant that no two words hold |
| `compiler/backend/body.efe` | `global.get`, `adapt`, weak numbers in `match`, loops, shifts, `print` and results |
| `compiler/backend/number.efe`, `scalar.efe`, `calls.efe`, `names.efe`, `program.efe`, `compiler/build.efe` | A constant count without a check, the reports, `global.<name>`, and the program with its initializers |
| `runtime/fail.efe`, `print.efe`, `wide.efe`, `power.efe` | The reports of numbers without a type, printing one, and `**` on two |
| `crates/efe_cli/src/native.rs`, `toolchain.rs` | What `efe build` says that it covers, and the two new files |
| `crates/efe_cli/tests/` | The tests of section 6, and `backend_common/weak.rs`, which computes what has to come and writes random programs |
| `docs/self-hosting/backend.md`, `docs/reference.md`, `release/start/common.txt`, `CHANGELOG.md`, the four READMEs | What is covered now. `main` can build 7 of the 37 programs, 2 more than before |

## 3. Implementation Approach

**1. Globals.** Each global gets a function that computes it, its **initializer**, and a place in `.bss`. `_start` calls the initializers in
the order of the IR, stores what they give, and then calls `main`. The backend adds the initializers to the program's functions as functions
without parameters. So calls, blocks, stack, refusals and code need no second way.

- *The names.* The place is `global.<name>`, as `assembly.md` says. The initializer is `fn.<name>$20$init`, which is the spelling
  of `<name> init`. No IR name has a blank, so no function has this name.
- *No place for `()`*, and no `.bss` lines without a global. The text of a program without globals stays the same, byte for byte.
- *The call graph* has several roots: `main`, and each initializer. A limit holds from each root. The stack is the largest need of one root,
  and not the largest frame plus the largest path of another one. `main` may also be called by an initializer.

**2. Weak integers.** One is two words: a code and a payload ([section 4](../self-hosting/backend.md#4-values)). In the frame it has two
homes, the code at the lower address. A constant has none.

**3. The ops.** One scheme for all of them (backend-50 in section 5):

1. *Widen:* the payload and a high word, which together are the exact number with a sign in 128 bits. The high word is 0 for code 18, and the
   payload's sign for code 17. The lowest bit of the code tells the two apart, and the marks don't touch it.
2. *Compute* in two words.
3. *Classify:* 17 if the high word is the sign of the low one, else 18 if the high word is 0, else an error. That one names `i64` if the high word is below 0, and else `u64`.

**4. Elsewhere.** `match`, the bounds of a range and the count of a shift compare the same two words.

**Order.** (1) This plan. (2) Typed globals. (3) The two words, with `if`, `match`, `print`, `convert`, `adapt` and `global.get`. (4) The ops.
(5) Weak numbers that are matched, that are bounds or counts. (6) The range of untyped constants. (7) What `efe build` says, and the documents.
Each part is a commit that builds and passes its tests. An op without its part stays refused.

**The instruction forms.** Everything that the scheme needs is in the assembler: `adc r,r`, `adc r,i`, `sbb r,r`, `sar r,i`, `neg`, `not`,
`mul`, `div`, `setcc`, `and r,i`, `xor r,r`, `lea` of a global, and `mov` to `[rip + name]` and `[rcx + 8]`. *Checked:* a file with 36
instructions assembled with `compiler/asm_check.efe`, run by a release build of a4b8649 on Windows. Its bytes weren't compared with LLVM's,
which the assembler's own tests do for each form.

**What the interpreter does** (run, release build of a4b8649, 32 small programs with every number behind a call, because the checker computes
globals that it can):

- `^` can overflow: -2^63 `^` 2^64 - 1 is -2^63 - 1, an error that names `i64`. `&`, `|`, `!` and `>>` can't.
- `-3 ** 18446744073709551615` and `18446744073709551615 ** -3` show the sign of each side by itself.
- A loop's bound that no `i64` holds is an error of the conversion, `` can't convert 18446744073709551615 to `i64` ``, also if the range is
  empty: the IR has a `global.get` into `i64` there.
- Every overflow of a weak op has the hint "no integer type holds it".

## 4. Mathematical / Statistical Details

Let *n* be a weak number, *p* its payload read without a sign, and *c* its code without marks. Then *n* = *p* for *c* = 18, and
*n* = *p* - 2^64 * (the top bit of *p*) for *c* = 17. In two words with a sign, the low one is *p*, and the high one is 0 or -1.

- **Finding the code.** The result *r* has the words *low* and *high*. It fits `i64` exactly if *high* is 64 times the top bit of *low*. Else it
  fits `u64` exactly if *high* is 0. Else the sign of *high* is the sign of *r*, and says whether the error names `i64` or `u64`.
- **`+`, `-`, unary `-`:** both sides are from -2^63 to 2^64 - 1, so the result is far inside of 128 bits.
- **`*`:** `mul` gives *p* times *q*. If *n* is below 0, *p* is 2^64 too large, so the product is 2^64 * *q* too large. So *q* is taken off the high word, and
  the same for the other side. The part with 2^128 falls away. The result is right between -2^127 and 2^127 - 1. Only two sides above 0 can
  give more, at most (2^64 - 1)^2. There the top bit of *high* is set though no side is below 0, which is the check.
- **`/` and `%`:** the sizes are at most 2^64 - 1, so one `div` is enough. A quotient gets its sign from both sides, and a remainder that of the left one.
  Only a quotient can fail to fit, as in (2^64 - 1) / -1. A remainder is not larger than either side.
- **`&`, `|`, `^`:** on two words with a sign they give the exact result. `^` of a number below 0 and one with code 18 can be below -2^63.
- **`<<` and `>>`** go by the type of the left side. For `>>`, the bits are turned around below 0, shifted with zeros, and turned back. That is a shift with the sign.
- **`**`:** the runtime computes the size and refuses what doesn't fit. The result is below 0 exactly if the left side is and the exponent is odd. Any other one with the top bit has code 18.
- **Comparisons** subtract in two words, which can't overflow. So `jl` and `jge` are right for every pair.

## 5. Design Decisions

- **backend-50. The widening is inline, and a call of the runtime gives one word.** Only `**` calls the runtime, which gives the payload. The sign of
  a power is known from its sides, so the caller finds the code. *The other choice,* two result words, would be a new rule for every call of the runtime.
- **backend-51. An initializer is one of the program's functions,** added behind the others before anything looks at the program. So refusals, the
  call graph, the stack and the code treat it as they treat a function. *The other choice,* a second list next to the functions, needs a second case in each of these places.
- **backend-52. The stack is bounded for each root by itself.** An initializer with a large frame and `main` with a deep recursion don't add up, since one
  ends before the other starts. The bounds go once over the groups of the graph for all roots together, so many globals cost nothing more.
- **backend-53. The name of an initializer is that of its global with a blank and `init`.** The error of too much stack names the global instead: "computing the global `N` takes … bytes".
- **backend-55. In memory the code has the lower address, in the frame as in a global.** In registers the payload is in `rax` and the code in `rdx`.
  A name takes no offset in the assembler's language, so the payload of a global needs a `lea` first.
- **backend-56. A type without code for its check stops the assembler.** `number.fits` treated each unknown type as a `u32`. Now it gives a line that
  isn't an instruction. So a mistake there can't become a program with a wrong check.
- **backend-57. IR in which a number loses its type, or gets one without a check, is refused.** Only `global.get`, `convert` and `adapt` give a
  type to a number without one, and no op takes a type away. The checker makes no other IR.
- **backend-58. An op that can't fail has no check.** Those are `!`, `abs`, `&`, `|`, `%`, `<<`, `>>` and the comparisons, by the ranges of their two words.
  The table of all pairs of edges would show a number that doesn't fit, since its code would be wrong.
- **backend-59. A constant count of a shift is checked while compiling** (the open question of backend-32). One that is in range needs no check in
  the program, whether it has a type or not. One that isn't stays an error of the run at its place, and never a refusal: the interpreter prints what
  comes before it, or never gets there. *The other choice,* a refusal, would stop programs that `efe run` runs.
- **backend-60. A loop with a weak bound always compares in two words,** and then checks the first and the last number, as step 2 does for two types. So no
  second kind of loop is needed. The variable itself always has a type.
- **backend-61. The code of `build.rs`'s note "this number has no type yet" stays,** though no program gets it any more: `facts.efe` covers `{integer}` wherever
  the checker leaves one. To remove it is a change of its own (see section 6).
- **backend-62. An untyped constant below -2^63 or above 2^64 - 1 is refused where it stands,** also where a conversion would give the error of the run.
  Only IR that somebody wrote has one. The digits are compared as text, so the check itself can't overflow. The reader of the IR already refuses such a pattern.
- **backend-54. A `global.get` of a typed global as another type is refused.** The checker makes none, but the reader of the IR lets it through.

## 6. Verification

Each part gets its tests with it: native programs against `efe run`, goldens, refusals with their place, and planted faults.

Everything here ran on one laptop with Windows 11, in a release build with overflow checks, unless the table says debug.

| Test | What it does |
|---|---|
| `weak_numbers`, `weak_conversions` | Numbers at the edges out of an `if` in a global, into each type. **Rust computes what has to come,** and the interpreter runs the same program |
| `weak_ops`, `weak_arithmetic`, `every_weak_op` | Each op on pairs of edges, with its errors. `every_weak_op` runs every error, by hand and in CI |
| `weak_flow` | `match`, loops, bounds and shift counts with weak numbers, also beside a number with a type |
| `marks_of_a_bit_operation`, `codes_with_marks` | The marks. The second one uses a changed runtime that prints the whole code, because no program shows the mark of `/` yet |
| `globals`, `a_global_of_another_module_fails`, `limits_of_globals` | The order of initializers that print, an error after output, 1,000 and 1,001 calls, 5,000 and 5,001 blocks in an initializer, and an initializer that calls `main` |
| `weak_programs` | 12 random programs with 16 cases each, against the interpreter. The test doesn't know the results |
| `the_text_of_globals`, goldens `weak.s`, `weak_ops.s` | The text that comes out. I read `globals.s` and the start of `weak.s` at the end, not every line of the others |
| `refuses_globals`, `refuses_untyped_places`, `refuses_too_wide_numbers` | Refusals with their places, and constants and patterns at both ends and one beyond. A pattern beyond is refused by the reader of the IR |
| `bounds_of_several_roots` | The call graph with several roots |

**Results:**

| Command | Result |
|---|---|
| `cargo test --release -p efe_cli`, all test files, at 5e316af | No test failed. `backend_run` 47 passed and 9 ignored, `backend_text` 57 and 1, `build` 9, `docs` 6 and 1, the unit tests of `efe` 12 |
| CI's release step in two parts, at 6909cb6: the 9 ignored tests of `backend_run`, and all of `backend_text` and `docs` | 9, 58 and 7 passed |
| `cargo test --release -p efe_interp -p efe_cli --test limits --test zeros --test ir_reader` | 7, 5 and 10 passed |
| `cargo test --workspace` in debug, in pieces | No test failed. Of `backend_run` 14 ran and 42 are left to the release step, of `backend_text` 6 and 52. `build` 9, `docs` 6. All crates but `efe_cli`: 1,281 passed, 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `cargo doc` with warnings denied | Clean |
| `cargo +1.85 check --workspace --all-targets` | No error, and one warning in `efe_interp`, which this step doesn't touch. The tests ran only with 1.95.0 |
| `weak_programs` by hand, with the seeds 100 to 189 | 90 programs with 1,440 cases, and all agree. 269 of them end without an error |

**Not checked:** Linux and macOS, and the CI. No test ran with Rust 1.85. The range of constants that *have* a type isn't checked by the backend. IR written by hand can still have one that its type can't hold.
The mark of `/` was seen only with the changed runtime.

**What the random programs don't have:** patterns beyond `i64` and `u64` or without a bound, a global of another type than a weak integer, loops of more than three steps, and calls below an initializer that are deeper than one. The tables have the patterns.
Most cases end with an error, so what stands behind it in the function doesn't run.

**Faults planted in the compiler and the runtime.** 27, one at a time, with an exact undo. `git status` was clean after the run. When the fault of the power's code ran a second time, only the new pair in `weak.rs` was changed. Only the tests that I chose for each fault ran.

| The fault | Seen by |
|---|---|
| The two words of a global swapped | `weak_numbers` |
| A code compared with its marks, in a conversion | `weak_programs` |
| The same in the runtime | `marks_of_a_bit_operation`, `weak_programs` |
| No mark of a bit operation | `codes_with_marks`, `marks_of_a_bit_operation` |
| No mark of `/` | `codes_with_marks` |
| A sum loses the marks | `codes_with_marks`, `marks_of_a_bit_operation` |
| A shift takes the marks of its count too | `codes_with_marks` |
| `abs` keeps the marks | `codes_with_marks`, `marks_of_a_bit_operation` |
| An overflow names `i64` instead of `u64` | `weak_arithmetic` |
| A shift count's error names the other type | `weak_arithmetic` |
| A product without the correction for the sign | `weak_arithmetic` |
| A product past 2^127 - 1 not seen | `weak_arithmetic` |
| A high word above 0 passes | `weak_arithmetic` |
| A power's code taken only from the sign of its left side | `weak_arithmetic`, after a pair was added |
| A pattern compared by the payload alone | `weak_flow` |
| The last number of a loop without the borrow | `weak_flow` |
| An end of 0 after a weak start | `weak_flow` |
| A bound with a type loses its sign | `weak_flow` |
| A constant count of 64 passes | `untyped_counts` |
| The last initializer is no root | `refuses_globals`, `the_text_of_globals` |
| Initializers in another order | `globals`, `limits_of_globals` |
| -2^63 refused as a constant | `refuses_too_wide_numbers` |
| -2^63 - 1 passes | `refuses_too_wide_numbers` |
| 2^64 - 1 refused | `refuses_too_wide_numbers` |
| 2^64 passes | `refuses_too_wide_numbers` |
| A parameter without a type passes | `refuses_untyped_places` |
| A loop's variable without a type passes | `refuses_untyped_places` |

The fault of the power's code was **not** found at first. The table had no number below 0 whose square is above 2^63 - 1. It has -3037000500 now, and the fault is seen.

**Code that no program reaches any more** (backend-61): in `native.rs` the note about a number without a type, with `untyped_number`, `is_number`, `ON_UNTYPED`, `clean`
and `still_checks`, and `simple` in `compiler/build.efe`. The unit tests of these still pass. I tried 38 small programs, such as `f32(G)`, `round(4)` and `[G, G]`. None that `efe build` refused got such a note. I recommend to remove both in a change of its own, since this one shouldn't remove tests.

**Decided later** (decision 368): it stays, because step 4 needs it for numbers like `1.5`. The message for `let F = 1.5;` says now what isn't covered. See
[the record](2026-12-29-decimal-numbers-message.md).

**The independent check,** by an agent that wrote none of this, on the same laptop: no program behaved differently from `efe run`, and no refusal was
wrong. It compared output, errors and exit status.

- 90 random programs from a generator of its own, with 30 weak globals each. 84 of them run to the end, which fills the gap named above.
- 840 cases with one failing expression each, 351 of which end with an error of the run.
- Programs made by hand: powers, products and quotients at the limits, errors in initializers, 1,500 globals, calls, blocks and stack close to their limits, loops at both ends of the range, and
  23 refusals.
- It planted no faults, and didn't run IR written by hand.
- *What it found:* the code that no program reaches (above), and that the message for `let F = 1.5;` lists constants outside functions as covered. Only its line for a bug
  report names the type. Both stay as they are here.

**Changed tests, with the reason:**

- `refuses_globals` (`backend_text.rs`) said that every global is refused. Three of its programs compile now. It has the types that are still refused, and what is refused in an initializer, with places in two files.
- `goes_through_every_golden` expected that refusal for each program with a global. It expects it now, with the type, where the first global has a type that isn't covered.
- `bounds_of_random_graphs` has 300 graphs with up to three roots besides its 600 with one, which are the same as before. `bounds_of_several_roots` is new. The tools `walk.efe`, `stack.efe`, `ops.efe` and `sweep.efe` pass a list of roots or the module with its initializers.
- The list of ops in the unit test of `native.rs` has `global.get` and `adapt`.
- `refuses_ops_that_are_not_covered` and `refuses_other_untyped_numbers` said that every bare number is refused, as in `print(4)`. It is covered now. They have what is still refused.
- `PRIMES` in `build.rs` has another hash. The program has as many bytes as before. In `runtime/fail.efe`, `negative_power` shares its text with the new function for numbers without a type, so the functions behind it stand in other lines, and the program has the line numbers of the runtime in it.
- `a_note_suggests_only_what_helps` in `build.rs` is `a_number_needs_no_type` now. Its programs with a bare number build. The two with something else are refused for that, and no note asks for a type.
- The goldens `whole.s` and `for.s` changed: a constant count in range has no check, and a bound without a type is printed by `rt.print.weak`.
- `the_message_says_what_the_backend_covers` and `what_is_not_covered_yet_is_shown_in_plain_words` have the new list of what is covered.
- In `build.rs`, four tests used a bare number as an example of what isn't covered. `what_is_not_covered_yet_is_shown_in_plain_words` uses `len("abc")` now. `a_number_for_an_i16_builds` and `the_first_program_of_the_guide_builds` build their programs without a change.

## 7. What is done, and what comes next

All seven parts, and the independent check. Next is step 4 (`f32` and `f64`), which waits for the owner.

## 8. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 3, 4, 6 to 10 and 12
- [Step 1](2026-12-26-backend-whole-numbers.md) and [step 2](2026-12-28-backend-match-for-blocks.md)

# The native backend, increment 2, step 2: `match`, `for` and the block counter

- **Date:** 2026-12-28
- **Status:** in progress
- **Scope:** `compiler/backend/`, `compiler/build.efe`, `runtime/fail.efe`, `crates/efe_cli/`, `docs/self-hosting/backend.md` (section 12)

## 1. Problem / Motivation

Step 1 compiles whole numbers, `if` and `while`. A program with a `match` or a `for` is refused, and so is one that could open
more than 5,000 blocks at once, because nothing counts them. This is the second of the six steps of increment 2
([What increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)).

**New:** `match` with patterns of whole numbers and `bool`; `for` over a range; ranges that need no object; `print` of such a range; the
counter of open blocks.

**The goal:** a native program gives the same stdout, stderr and exit status as `efe run`.

**Still refused, with its place:** a range that needs an object, `match` on a number without a type, on a text or on an enum, a `for` over a
list, and `adapt`, which gives `let n = 3;` its type where `n` is used (step 3).

## 2. What Changed

| File | Change |
|---|---|
| `compiler/backend/facts.efe` | Covers `match`, `range` and `for`. A range that needs an object is refused where it is made. An untyped constant may be the bound of a range |
| `compiler/backend/body.efe` | The code of `match` and `for`, the print of a range, and the check and the count of blocks |
| `compiler/backend/convert.efe` | `bound`, the check of the first and the last number of a loop |
| `compiler/backend/graph.efe` | `depths` says how many blocks are open in each region, for `match` and `for` too. `counts_blocks` replaces `too_many_blocks` |
| `compiler/backend/program.efe`, `calls.efe` | No refusal for blocks any more, and the six new functions of the runtime |
| `runtime/fail.efe` | `range_open`, `range_first_i64`, `range_first_u64`, `range_last_i64`, `range_last_u64` and `blocks` |
| `compiler/build.efe`, `crates/efe_cli/src/native.rs` | What `efe build` says that it covers. The note on `for` loops is gone |
| `crates/efe_cli/tests/backend_common/flow.rs` | New: tables of programs for `match` and `for` |
| `crates/efe_cli/tests/backend_common/blocks.rs` | Each kind of block at the limit |
| `crates/efe_cli/tests/backend_common/scan.rs`, `planted.rs` | The three uses of the counter of blocks that the scan allows, and 23 planted faults |
| `crates/efe_cli/tests/backend_run.rs`, `backend_text.rs`, `build.rs` | The tests of section 6 |
| `README.md`, its three translations, `docs/reference.md`, `docs/examples.md`, `CONTRIBUTING.md` | What 0.1.0 can build and what `main` can (decision 364) |
| `crates/efe_cli/tests/docs.rs` | `counted` has the sentence with both numbers |
| `CHANGELOG.md`, `release/README.md`, `release/start/common.txt` | A section "Unreleased", what goes back to one number at the next release, and what `efe build` covers |
| `docs/self-hosting/backend.md` | Sections 3, 6, 7, 9, 12 and 14 say what this step settled |
| `crates/efe_cli/tests/backend_files/` | `match.efe`, `for.efe` with their goldens, `loops.efe`, and `tools/walk.efe` and `tools/nodes.efe` without the place that isn't shown any more |

## 3. Implementation Approach

**`match`.** The value is loaded into `rax` once. Then each pattern is a comparison and a jump to its arm, in the order of the text. `_`
is a jump without a comparison. The arms follow, each a region that ends in a jump behind the last one, as the two regions of an `if` do. An
`int3` stands where no pattern matched. The IR reader has checked that this can't happen.
Comparisons go by the type of the value: with a sign for `i4` to `i64`, and without one for `u8` to `u64`.

**A range has no code of its own.** The backend remembers the two bounds, and whoever reads the range reads them from their homes. A bound is a value,
and a value never changes after it was made, so nothing has to be copied. Only `for` and `print` may read a range. Any other op that takes or gives one is refused.

**`for`.** `T` is the type of the loop's variable, which the IR says. There are two forms:

| | When | The loop |
|---|---|---|
| Plain | `T` has every number of the types of both bounds | Compares the next number with the end. Nothing is checked |
| Checked | Any other bounds | Compares the bounds exactly. If there is a first step, checks the first number and then the last one, which is the end less 1. Runs up to and including the last number, and compares for equality before it adds 1 |

A constant without a type counts as a `T` if `T` holds it, and else as an `i64` below 0 and a `u64` above. A missing start is the constant 0. Without an end, the
code goes straight to the report.

**The order,** as in the interpreter: no end, the first number, the last number, and then the check for one more block. The last three only if there is a first
step. All four stand at the `for`.

**Blocks.** `rt.raw.blocks` holds the open blocks of the functions further out. `graph.efe` computes the most that can be open, as before. Only a program
where that is above 5,000 gets the counter:

- An `if`, a `match` or a `while` in `d` blocks of its function compares the counter with 5,000 - (`d` + 1), before anything of it runs. A `for` does so before its first step.
- A call in `d` blocks adds `d` right before the `call` and takes it off right after. With `d` = 0 there is nothing to add.

**The scan** allows `rt.raw.blocks` in three forms only: `cmp` with a number and then `jg`; `add` of a number right before the `call` of a function of the program; and `sub` of the same
number right after it.

**Order of work:** this plan; `match`; `for`; the counter; `efe build` and the texts; planted faults, generated comparisons and the whole suite.

## 4. Mathematical / Statistical Details

**Comparing two bounds exactly.** A word of any type but `u64` is right when it is read with a sign, and a word of an unsigned type is right without one. So:

- If neither bound is a `u64`, they are compared with a sign.
- If one is, they are compared without a sign. If the other one is of a signed type, its sign is looked at first: a start below 0 is below every
  end, and with an end below 0 there is no step.

**The end less 1 can be below 0 although the end's type has no sign:** `-3..0` with an end of type `u8`. The last number is -1 then. It fits, because the first number is lower and fits.
Only an end of 0 gives this, and `sub` sets the carry flag for it. So the check of the last number is skipped then. The subtraction can't overflow: the end is above the start.

**Why the plain form never overflows.** The number before the addition is below the end, so the number after it is at most the end, which `T` holds.

## 5. Design Decisions

All of these are inside the step, follow the documents, and are easy to change later. They go on from those of step 1.

| | Decision | Why, and what else was possible |
|---|---|---|
| backend-38 | **A range has no home of its own.** The backend remembers its two bounds as values | A value never changes, so a copy would only cost instructions. `backend.md` says that the bounds are in the frame, and there they are |
| backend-39 | **`print` of a range is covered, also of one without a bound.** A `match` on one is too, if all its arms are `_` | Section 7 of the design counts a `print` as a reader that needs no object. It takes a few lines, and a refusal would need a reason |
| backend-40 | A range that needs an object is refused **where it is made**, as ``the native backend can't compile a `range` that needs an object yet`` | A variable's type has no place in the IR, so it would be the function's first line. That line is used only if no range is made at all, which only IR that somebody wrote can have |
| backend-41 | **A `for` tests for the next step after its body,** and once before the first step | One jump less for each step. The check for one more block then stands between the two, where it runs once |
| backend-42 | **A bound counts as checked only if the variable's type lacks some of the bound's numbers.** Else the plain form is used, also with two types, such as `u8` and `i32` for an `i64` | `backend.md` names only equal types. The wider case needs no check either, for the same reason |
| backend-43 | The errors of a range are `range_open()`, `range_first_i64(v, code)`, `range_first_u64`, `range_last_i64` and `range_last_u64` | One function for each sign, as `convert_i64` and `convert_u64` have it |
| backend-44 | The code after a `for` without an end stays in the text, and the body doesn't | As for a constant that no conversion can hold (step 1). Nothing jumps there |
| backend-45 | `depths` in `graph.efe` is used by the bounds and by the code | Two computations could differ, and then the counter would be missing or wrong |
| backend-46 | The scan allows the counter of blocks in **three forms only:** `cmp` before `jg`, `add` right before a `call` of the program, and `sub` right after it, of the same number | A wrong line there would shift the limit without any other sign. That the numbers themselves are right only the tests at the limit show |

**The function `simple` in `compiler/build.efe` stays.** `untyped_number` in `native.rs` uses it, to suggest a type for a number only where nothing else is in the way.
It no longer counts ranges and loops as in the way, because they are covered now. `a_note_suggests_only_what_helps` in `build.rs` has two new cases: a loop up to a variable
without a type, where the note helps, and a loop over a list, where it doesn't.

**Should `facts.efe` check the result types of ops, and the range of untyped constants?** That is the open question of step 1. Only IR that somebody wrote can have such a
mistake, since `efe build` compiles only what the checker has checked.

- **Result types: no.** `facts.efe` would repeat the typing rules of about 40 ops, and each later step would add its own. If the project wants to accept IR from others, the
  place is `compiler/ir/check.efe`, once for every backend. That is a piece of work of its own, and nothing in increment 2 needs it. Adding it later costs no more than now.
- **The range of untyped constants: yes, but in step 3.** That step gives such a constant two words and has to read its digits anyway. Then a number that no 64 bits
  hold can be refused with its place, in a few lines. Today the assembler refuses it, at a place in the assembly text.

**Where the texts name 0.1.0 beside `main`** (decision 364). I searched all Markdown and text files outside `docs/self-hosting/`, `docs/implementations/` and `memory/` for `efe build`:

| Place | What it says now |
|---|---|
| "Native programs" in `README.md` and its three translations | 3 of the 37 programs with 0.1.0, 5 with `main` |
| "What doesn't work yet" and the table of examples in the four READMEs | Unchanged: both versions cover little, and both build `primes.efe` |
| "Native programs" in `docs/reference.md` | What 0.1.0 can't build: `match`, `for`, a range, and more than 5,000 open blocks |
| `docs/examples.md` | 0.1.0 can build `primes.efe` too. It is still the only example that builds |
| `CONTRIBUTING.md`, and the tests in `docs/reference.md` | The test compares the number for `main`, and that of 0.1.0 is fixed |
| `docs/guide/` | Doesn't mention `efe build` |
| `release/start/common.txt`, the message of `efe build` | Only what their own version covers |

The 5 are three programs on the guide's page on functions, one on that on variables and types, and `primes.efe`. `counted` still builds all programs. It compares the whole sentence with both
numbers in all four READMEs, and fails if the total isn't 37 any more, because the sentence gives one total for both versions.

**A test that was changed or replaced, and why.** The documents planned the first two. The others follow from code or a text that is gone:

- `the_readmes_say_how_many_programs_can_be_built` in `docs.rs`: the sentence has two numbers now (decision 364). It is as strict as before, and compares 0.1.0's too.
- `the_example_has_the_same_bytes_on_every_system_and_runs_on_windows` in `build.rs`: the hash is another one, because the lines in `runtime/fail.efe` moved. The size is the same.
- `refuses_ops_that_are_not_covered`: its cases for `match` and `for` compile now. New cases stand there for what is still refused.
- `refuses_too_many_blocks` and `refuses_more_blocks` are `counts_blocks_where_needed` and `counts_more_blocks` now: the programs aren't refused any more. The tests say which of
  them have the counter. `backend_run.rs` runs all of them, and before it ran only those that weren't refused.
- `bounds_of_graphs`, `bounds_of_random_graphs` and `reads_calls_and_blocks`: the place to show for too many blocks is gone, since nothing shows it. All numbers are the same as before. In its place stands whether blocks are counted.
- In `planted.rs`, a `sub` of the counter of blocks alone was right. Now it is a planted fault.
- `a_note_suggests_only_what_helps` in `build.rs`, and `only_a_range_that_a_loop_goes_over_is_in_a_for` in `native.rs`: the note that `for` loops aren't covered isn't true any more.

## 6. Verification

Everything here ran on Windows 11 with a release build that has overflow checks, as CI does it. A debug build, Linux and macOS come with the last part.

| Test | What it does |
|---|---|
| `all_flow`, `every_flow` in `backend_run.rs` | `match` on six types, or on all nine: each limit, the numbers beside every bound, and overlapping patterns. `for` over ranges with each pair of four types, or of all nine, as bounds, and with constants. **Rust computes what has to come,** and the interpreter runs the same program |
| `loops_with_another_variable` | The same loops with a variable of each of the nine types. No checked program has them, so the test changes the IR, and only Rust says what has to come |
| `loops_and_ranges` | A range without an end, two errors at once, one range for several readers, loops in loops, `return` out of a loop |
| `blocks_of_each_kind` | 23 kinds of block and loop with exactly 5,000 blocks open and with one more. An empty `for` runs in both. The three errors of a range come before that of the blocks |
| `blocks`, `more_blocks` | The 14 programs of increment 1's table, of which it refused 8. All behave as in the interpreter |
| `the_text_of_match`, `the_text_of_for` | Goldens, which I read. None has the counter of blocks |
| `the_scan_finds_what_was_planted`, `the_scan_follows_every_way` | 19 and 4 new planted faults around the counter |

**After the block counter, in that release build:** `backend_text` 53 passed, `backend_run` 43 passed, both with `--include-ignored`, `build` 8, `docs` 6, and the unit tests of `efe` 12.
**After the texts:** `docs` 7 with `--include-ignored`, so the READMEs have the right numbers, `build` 8 and the unit tests of `efe` 12.

## 7. What is done, and what comes next

- [x] `match`
- [x] `for`
- [x] The block counter
- [x] `efe build`, texts, `CHANGELOG.md`, the function `simple`
- [x] A recommendation on the open question of step 1: whether `facts.efe` should check result types, and the range of untyped constants
- [ ] Planted faults, generated comparisons, the whole suite

## 8. Related Docs

- [The backend's design](../self-hosting/backend.md), sections 7, 9 and 12
- The record of [step 1](2026-12-26-backend-whole-numbers.md), above all its section 7

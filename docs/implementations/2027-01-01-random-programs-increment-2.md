# Random programs with everything of increment 2

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** tests of `efe_cli` only: `backend_common/random.rs` and what belongs to it, `backend_run_random.rs`, `backend_text_random.rs`

## 1. Problem / Motivation

Steps 1 to 5 of [increment 2](../self-hosting/backend.md#what-increment-2-needs) each have tests for their own forms. Nothing tested the forms together:
a `match` on an `i4` inside a loop over a `u64`, whose result meets a number without a type. Step 6 asks for random programs that do, and that
run natively and in the interpreter.

## 2. What Changed

| File | Change |
|---|---|
| `backend_common/random.rs` | The generator of increment 1 knows more types and forms, if `wide` is set. `wide_sample(seed)` gives such a program. `each` runs a check on many seeds and collects what fails |
| `backend_common/random/wide.rs` | New: the forms and the errors of increment 2, and how they are dealt |
| `backend_common/random/shrink.rs` | New: makes a program that shows a fault small |
| `backend_common/nested.rs` | `patterns`, `number` and `recursion` are functions that the generator calls too. Its programs stay the same |
| `backend_files/tools/forms.efe` | New: says which entries of `covered.efe` some programs don't use |
| `backend_run_random.rs` | New, only Windows: each case natively and in the interpreter |
| `backend_text_random.rs` | New, every system: each case ends as it has to, no form and no report is missing, the backend compiles the programs, and the search for a small program works |

## 3. Implementation Approach

**One writer, two kinds of programs.** `sample` gives the programs of increment 1, and a test still pins their hashes. `wide_sample` uses the same functions with more
types and more forms. What only the second kind has stands in `wide.rs`.

**What a program has to have is dealt.** `deals()` lists each form with each type, `faults()` each error. The seeds n and n + 1 share both lists: an even seed gets the even entries, and an
odd seed the odd ones. A form is the first thing in a function that case 0 runs, before anything could leave the function, so it is compiled and it runs. An error has a case of its own. Around them chance decides.

**Some values are dealt too,** because chance seldom finds them: a number that is outside of a type by exactly 1, `-(0.0)`, `ceil` of a number between -1 and -0.5, `%` of two floats that are far apart, `>>` of a number below 0
without a type, and a `u64` just above the middle of two floats. Runs with planted faults didn't find these before.

**The tests don't trust the lists.** `forms.efe` reads the IR of two programs and compares it with `PROGRAM_OPS` and `PROGRAM_TYPES` in `covered.efe`. So a form that somebody adds to the backend and not to the generator fails a test.
`ERRORS` in `backend_text_random.rs` names a message for each report of increment 2 in `runtime/fail.efe`, and each has to be dealt. That list is kept by hand: a new report in `fail.efe` doesn't fail a test.

**Numbers without a type** come from globals such as `let TWO = if yes(1) { 2 } else { 1 };`. The checker can't know their value, so it doesn't compute with them and refuses nothing.

**An error is planned with its text.** The generator knows how each message starts and what else it has. The interpreter has to give that message, and then the native program has to give the same bytes.

**If a case differs,** `shrink` looks for a small program that differs in the same way: the same two statuses, and the same of stdout and stderr. First it keeps only the case that differs, and what `main` can still get to. Then it
drops half of a block at once, then a quarter and so on, then single statements. At the end it puts a part of an expression in place of the whole. It never asks about the same program twice. What the checker refuses is never run. It asks nothing new after four minutes.

**If Windows had to end a program,** the log on GitHub gets the seed, the case and the status, and no program. Such a program may show a fault in security, and the log is public.

## 4. Mathematical / Statistical Details

Where nothing may fail, each operand is brought into a range from which the op can't leave its type. H is the largest number of the type.

- **Sum and difference:** both sides are at most h = min(99, H / 2) in size, so the result is at most 2h ≤ H. Without a sign, h is added to the left side before a subtraction.
- **Product:** both are at most r = min(15, ⌊√H⌋), so the product is at most H.
- **Quotient and remainder:** the right side is b % (k + 1) + k + 1 with a sign, which is from 1 to 2k + 1, for k = min(98, H / 2). Without a sign 1 is added and not k + 1. It is never 0, and never -1.
- **Power:** the largest pairs are 2 and 2 in 4 bits, 3 and 4 in 8, 6 and 5 in 16, 11 and 8 in 32, 30 and 12 in 64. The powers are 4, 81, 7,776, 214,358,881 and 531,441 × 10^12. Each is below H.
- **Shift:** the count is c % (w + 1) for a type without a sign, where w is the largest count. With a sign it is c % (k + 1) + k with k = ⌊w / 2⌋, so from 0 to 2k ≤ w.
- **A float as a whole number:** `within64(x, low, high)` gives x if low < x < high, and else low + 1.5. Here low is the smallest number less 1 and high the largest plus 1. Cutting off what stands behind the point then stays in the type. For `i64` and `u64` the two
  limits round to -2^63 and 2^63, or to -1 and 2^64, so x itself is inside. low + 1.5 rounds to -2^63 for `i64`, which fits.

**A NaN** may have other bits on the processor than in the interpreter. The programs take the bits of a float only through `bits32` and `bits64`, which give 1 for each NaN. Printing one is the same on both.

## 5. Design Decisions

- **No second generator.** One that stands beside the first would have to learn blocks, calls, limits and recursions again. The price is a flag in a few places.
- **No statement about results.** The generator knows how an error starts, and not what a program prints. Only the interpreter says that, so both have to agree and a fault in both stays hidden.
- **Two seeds share the lists,** because one program with everything would be twice as long to read.
- **`adapt bool` is left out of the comparison.** It is in `covered.efe`, but the checker never makes a `bool` of a number without a type.
- **`range_first_i64` and `range_last_i64` are not in `ERRORS`.** The variable of a loop has the type of both bounds, or is an `i64`, which holds every number of a type with a sign. So no checked program gets there.
- **The search saves questions.** Measured on `windows-latest`, one costs 3 to 4 seconds for a small program and 25 for a whole one. So it asks about up to eight small ones at once, and not about more than
  150,000 bytes of IR.

## 6. Verification

```
cargo test --release -p efe_cli --test backend_text_random                       # every system
cargo test --release -p efe_cli --test backend_run_random                        # Windows: the seeds 1 and 2
EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run_random     # others
```

All of it ran on GitHub, with Rust 1.95 in release. Nothing was built on a laptop.

| What | Where | Result |
|---|---|---|
| The seeds 1100 to 1249, each case natively and in the interpreter | `windows-latest`, run 53178472555, the tests of db91250 | The same stdout, stderr and status in every case |
| The seeds 1 and 2, natively | The same system, in every run | The same. Both together took 41 s in run 53170175807 and 61 s in run 53186326741 |
| The seeds 100 to 299, only in the interpreter: each case ends as planned | `ubuntu-latest`, run 53178037383 | All do |
| 53 planted faults against the seeds 1 and 2 | `windows-latest`, run 53178459803 | 45 found, each by a program that ran and differed. 8 not found |
| These 8 against the seeds 3 to 22 | `windows-latest`, run 53184563288 | 2 more found, 6 not |

Two earlier versions of the generator ran the seeds 1100 to 1249 too, without a difference (runs 53154422761 and 53170195274). **No random program has shown a difference between a native program and
`efe run` so far, and Windows had to end none.**

**The planted faults that were not found** with the seeds 1 and 2:

| Fault | With the seeds 3 to 22 | What the programs lack |
|---|---|---|
| A pattern compares unsigned numbers with a sign | Found by seed 4 | Chance decides |
| `<` on floats is also true for a NaN | Found by seed 16 | Chance decides: a NaN is rare |
| `NaN == NaN` | Not found | The same |
| A loop over unsigned numbers compares with a sign | Not found | A loop over `u64` from below 2^63 to above it |
| The code of a power is always 17 | Not found | A power of numbers without a type from 2^63 on |
| The largest `i16` is 32766 for a power | Not found | A power that is 32767 |
| `-2 ** 7` is no `i8` | Not found | A power that is the smallest number of its type |
| `%` on floats loses a step | Not found | Two floats whose distance needs that step. An earlier version of the programs had them by chance |

So these programs don't replace the tests of steps 1 to 5 at the edges of each op. Whether those find these faults was not tried here.

**The small program.** The fault runs above used an older search, which seldom got small in its four minutes. That doesn't change what they found, since the search starts after a case differs. The search of this version was measured with
four of the faults on `windows-latest` (run 53189799456):

| Fault | Where it shows | What is left after four minutes |
|---|---|---|
| A float too large for an `f32` becomes an infinity | In a case of its own | 9 lines |
| `u16` holds 65536 | In a case of its own | About 35 lines |
| A `u16` keeps 15 bits, and a loop runs once more | In case 0, which calls many functions | More than 45 lines: two calls in `main` of about 15, and what they need |

**A program that Windows ends.** None did, so this was tried with a runtime that ends with the status 0xC0000005 after each error (run 53191370325). The log had the seed, the case and the status, and no line of a program. A real crash was
not tried.

### Runs that were red

None of them showed a fault of the product. Each one showed a fault of these tests.

| Run | What it showed | What changed |
|---|---|---|
| 53147054779 | Two tests: the hashes weren't pinned yet, and `ERRORS` had 2147483648 where `2 ** 32` in an `i32` names 4294967296 | The hashes, and the number in the test. 4294967296 is the right result of the power |
| 53152796588 | The hashes of a changed generator, a clippy warning, and the small program was too long: empty lines and a statement over two lines stayed | The search joins such a statement and drops empty lines |
| 53153911704 | Only the hashes of a changed generator | The hashes |
| 53158802829 | It didn't compile: `ERRORS` had 52 entries and its type said 51 | The number |
| 53159268901 | The hashes, and the small program was too long. The only `^` stood in an argument of another type than its `let`, so nothing shorter passed the checker | The search also drops the type of the `let` |
| 53169441013 | A new check of the search itself: it cut `f(b, c ^ d)` into `b`, `c` and `d`, and never tried `c ^ d` | It tries each argument as a whole too |
| 53178037383 | Only the hashes of a changed generator | The hashes |

### Not checked

- Only `quick.yml` has run: release, Rust 1.95, Linux and Windows. macOS, Rust 1.85 and the debug tests of `ci.yml` have not run with these tests.
- The sizes of the types and limits are those of x86-64 on Windows. Nothing ran on another processor.
- A fault that the interpreter and the native program share stays hidden, except for the text of an error.
- The random programs have no texts that are joined, no lists, no tensors and no objects. These are not in increment 2.

## 7. Related Docs

- [The backend's design](../self-hosting/backend.md), steps of increment 2
- [Printed floats](2027-01-01-backend-float-text.md), step 5

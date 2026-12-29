# The native backend, increment 2, step 3: globals and weak integers

- **Date:** 2026-12-29
- **Status:** planned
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

Filled in part by part; the whole table comes with part 7.

| File | Change |
|---|---|
| `compiler/backend/globals.efe` | New: the initializers as functions, what `_start` does with them, and the places |
| `compiler/backend/graph.efe` | Several roots. Each bound is the largest one over the roots |
| `compiler/backend/facts.efe` | Looks at the initializers instead of refusing each global, and covers `global.get` |
| `compiler/backend/weak.efe` | New: numbers without a type. How one stands in two words, and how it gets a type |
| `runtime/fail.efe`, `print.efe`, `wide.efe`, `power.efe` | The reports of numbers without a type, printing one, and `**` on two |
| `compiler/backend/body.efe`, `names.efe`, `program.efe`, `compiler/build.efe` | `global.get`, `global.<name>`, and the program with its initializers |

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

Comes with the ops.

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
  Only IR that somebody wrote has one. The digits are compared as text, so the check itself can't overflow.
- **backend-54. A `global.get` of a typed global as another type is refused.** The checker makes none, but the reader of the IR lets it through.

## 6. Verification

Each part gets its tests with it: native programs against `efe run`, goldens, refusals with their place, and planted faults.

**Changed tests, with the reason:**

- `refuses_globals` (`backend_text.rs`) said that every global is refused. Three of its programs compile now. It has the types that are still refused, and what is refused in an initializer, with places in two files.
- `goes_through_every_golden` expected that refusal for each program with a global. It expects it now, with the type, where the first global has a type that isn't covered.
- `bounds_of_random_graphs` has 300 graphs with up to three roots besides its 600 with one, which are the same as before. `bounds_of_several_roots` is new. The tools `walk.efe`, `stack.efe`, `ops.efe` and `sweep.efe` pass a list of roots or the module with its initializers.
- The list of ops in the unit test of `native.rs` has `global.get` and `adapt`.
- `refuses_ops_that_are_not_covered` and `refuses_other_untyped_numbers` said that every bare number is refused, as in `print(4)`. It is covered now. They have what is still refused.
- `PRIMES` in `build.rs` has another hash. The program has as many bytes as before. In `runtime/fail.efe`, `negative_power` shares its text with the new function for numbers without a type, so the functions behind it stand in other lines, and the program has the line numbers of the runtime in it.
- `a_note_suggests_only_what_helps` in `build.rs` is `a_number_needs_no_type` now. Its programs with a bare number build. The two with something else are refused for that, and no note asks for a type.
- The goldens `whole.s` and `for.s` changed: a constant count in range has no check, and a bound without a type is printed by `rt.print.weak`.
- In `build.rs`, four tests used a bare number as an example of what isn't covered. `what_is_not_covered_yet_is_shown_in_plain_words` uses `len("abc")` now. `a_number_for_an_i16_builds` and `the_first_program_of_the_guide_builds` build their programs without a change.

## 7. What is done, and what comes next

Parts 1 to 6. Next is part 7: what `efe build` says, and the documents.

## 8. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 3, 4, 6 to 10 and 12
- [Step 1](2026-12-26-backend-whole-numbers.md) and [step 2](2026-12-28-backend-match-for-blocks.md)

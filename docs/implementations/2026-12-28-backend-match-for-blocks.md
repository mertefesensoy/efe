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

Filled in as the parts are done.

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
| Plain | `T` holds every number of the types of both bounds | Compares the next number with the end. Nothing is checked |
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

Filled in as the parts are done.

## 6. Verification

The tests that `backend.md` names for this step, with results from the interpreter, and from a model in Rust where the interpreter can't run the IR.

## 7. What is done, and what comes next

- [x] `match`
- [x] `for`
- [ ] The block counter
- [ ] `efe build`, texts, `CHANGELOG.md`, the function `simple`
- [ ] A recommendation on the open question of step 1: whether `facts.efe` should check result types, and the range of untyped constants
- [ ] Planted faults, generated comparisons, the whole suite

## 8. Related Docs

- [The backend's design](../self-hosting/backend.md), sections 7, 9 and 12
- The record of [step 1](2026-12-26-backend-whole-numbers.md), above all its section 7

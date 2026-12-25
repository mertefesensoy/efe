# Types that are settled later

- **Date:** 2026-12-25
- **Status:** implemented, on `codex/settled-later`, from `main` at `ec6982a`.
- **Scope:** `efe_check`, a new test in `efe_interp`, documentation. No golden, no example and no
  sentence of `efe-ir-1.md` changes.

## 1. Problem / Motivation

`let l = []` doesn't say what the list holds. The checker keeps a placeholder for that type and fills
it at the first line that says more, such as `l = push(l, 3)` (decision 171). Two things went wrong:

- A plain name kept the placeholder after a later line had filled it. So `x + 1` in
  `l = push(l, 3); for x in l { print(x + 1); }` passed `efe check`, and `efe run` stopped with an
  internal error. `x.s`, `-x`, `len(x)` and others were refused, with messages such as
  "`In` has no fields".
- A binary operator on a value whose type wasn't settled *yet* gave the error type and reported nothing.
  The program passed `efe check` too, and stopped with the same internal error.

## 2. What Changed

| File | Change |
|---|---|
| `crates/efe_check/src/settled.rs` | New: notes each operation on an open type, and reports it with its hint once the whole program is checked |
| `crates/efe_check/src/expr.rs` | A plain name gets the filled type; unary operators, fields, methods, indexes, conversions and format specs use the new error |
| `crates/efe_check/src/ops.rs` | A binary operator resolves both sides; `==` and `!=` settle an open side, any other operator is an error |
| `crates/efe_check/src/checker.rs` | Loops and conditions use the new error; the checker tracks which code never runs |
| `crates/efe_check/src/builtins.rs` | The built-ins that need a type use the new error |
| `crates/efe_check/src/patterns.rs` | `match` uses the new error; a number without a fixed type no longer accepts a pattern of another kind |
| `crates/efe_check/src/ty.rs` | An open type inside another prints as `…`, not `_` |
| `crates/efe_interp/tests/settled.rs` | New: 13 tests |
| `README.md` | The rule |
| `memory/MEMORY.md` | Decision 347, two TODOs; the TODO on this bug is gone |
| `docs/implementations/2026-12-25-put-back.md` | One more case that needs a copy (the owner's note on F19) |

## 3. Implementation Approach

### The plan, written before the code

1. **A plain name gets the filled type.** `Checker::expr` resolves placeholders for a leaf, as it does
   for operators and calls. An operand can also be settled by its neighbour, as in `x + f(x)`, so an
   operator resolves its operands again when it is applied.
2. **An operator on a type that isn't settled yet is an error at the operator.** The checker notes the
   use and reports it at the end of the check, when it knows how the type was settled later, so that the
   hint can write it out. If nothing ever settles the type, the error at the `[]` stays the only one.
3. **`==` and `!=` settle the type** from their other side, as decision 171 says. They are an error only
   if neither side is known.
4. **Only programs that stop with the internal error may become errors.** The lowering drops code after a
   `return`, so such code runs today with an unsettled operator in it, and has to stay accepted.
5. **`_` never stands for a type in a message.** The other operations use the same error.

Tests first: each operation against the version with the type written out, and a random test of programs
with `[]`, `[:]` and `Option.None`. Both have to fail on `main`.

### How it works

- **Noting and reporting are separate.** Where an operation meets an open type, `unsettled` notes it and
  the operation gets the error type. `report_unsettled` runs when the whole program is checked. By then a
  later line has settled the type, so the hint can write it: `let mut l: list[i64] = []`. The hint names
  the `let` that made the container, not the variable read from it.
- **Code that never runs.** Lowering drops what follows an expression or a statement that always returns. The
  checker now tracks the same in `left`, the place of that `return`:

  | Construct | What it does to `left` |
  |---|---|
  | `return` | sets it |
  | `if`, `match` | sets it if every branch or arm does |
  | `&&`, <code>&#124;&#124;</code> | a `return` in the right side doesn't count, one before it does |
  | `for` | a `return` in the header ends the loop and what follows, one in the body doesn't |
  | `while` | neither the condition nor the body counts, since lowering gives each a region of its own |
  | `a[i] = v` | the value comes before the index |

  A use in such code isn't reported, unless its error type fills the type of a value made in code that does
  run. The first version of this missed some of these cases. The test that compares the checker with lowering
  was written for that reason, and it found the `for` header and the order in an assignment.
- **`match` on a number without a fixed type.** The random test found a second way to the internal error:
  `match 3 { "a" => … }`, and the same with `true` or an enum's variant, or `match 1.5 { 1 => … }`. The
  checker accepted these on `main` and the verifier refused them. They get the error that a number with a
  type gets, except in code that never runs, where such a program runs today.

## 4. Mathematical / Statistical Details

None. The change is structural.

## 5. Design Decisions

- **An error, and not a second pass that finds the type.** A second pass could give `x + 1` its type from
  the later `push`. It would change how types are inferred everywhere. The owner asked for the error.
- **`==` settles the type.** Decision 171 names "the other side of `==`" as a place that does. So
  `for x in l { print(x == 1); }` before `push(l, 3)` is accepted.
- **Printing, storing and passing on stay allowed**, since they need no type and such programs run today.
- **One exception to "no program that runs today is refused".** It needs a wrong type in code that never
  runs. In `fn main() { let mut l = []; print(1); return; l = push(l, 3); for x in l { print(x == "a"); } }`
  the type of `x` was not known on `main`, so the mistake went unseen. It is known now, and it is an
  error, as it already was on `main` with `let mut l: list[i64] = []`.
- **Two older faults stay**, as TODOs in `memory/MEMORY.md`: `exp(v)` and `sum(v)` settle an open type too
  narrowly, and `remove(v, k)` takes the list form. Both refuse valid programs, on `main` too. Neither ends
  in an internal error.

## 6. Verification

```sh
cargo test -p efe_interp --test settled
EFE_SETTLED=20000 EFE_SETTLED_SEED=7 cargo test --release -p efe_interp --test settled what_the_checker
```

- **The tests fail on `main`.** Of the 13 tests, 11 fail there. The two others check the test's own table and
  programs that already run.

  | Test | Wrong on `main` | Now |
  |---|---|---|
  | Each operation before the type is settled | 1,028 of 1,377 | 0 |
  | Each operation after the type is settled | 198 of 1,377 | 0 |
  | Each operation in code after a `return` | 197 of 459 | 0 |
  | Random programs | 606 of 800 | 0 |
  | Random control flow with a `return` | 722 errors in 800 programs | 0 |

  Each program is compared with the one that writes the type out. For a refused one, the hint is applied
  and the program must then print the same.
- **60,000 random programs, on `main` and here.** Some hold wrong types on purpose. None ends in an internal
  error here; 6,393 do on `main`. All 11,151 whose result stays the same kind give the same output or
  runtime error. 9,763 that `main` refused run now. 76 that ran on `main` are refused, and all 76 are the
  exception of section 5: `main` refuses each of them too once its types are written out.
- **90,000 random programs** of the permanent test, seeds 7 to 10, 21 and 22 with 15,000 each. All pass, and
  about 46 % are accepted. The 13 tests also pass in the soundness mode (`EFE_SOUND`).
- **80,000 random control flows,** seeds 1 to 8. The test marks one place, asks lowering whether it keeps
  that place, and compares: the checker must report a use there exactly if lowering keeps it. 71,098 programs
  could be compared, and all agree. The others put a block that always returns where `main` allows none.
- **The IR** of the 88 Efe files in the repository is the same byte for byte (78 compile, and the errors of
  the 10 others are the same).
- **The time of `efe check`**, in CPU cycles, 24 runs each, alternating, release build on Windows. Other
  builds ran on the computer, so the clock says little. `main` against itself shows the noise:

  | File | `main` | Here | Median, here / `main` | Median, `main` / `main` |
  |---|---|---|---|---|
  | 3,000 functions full of open types, 0.8 MB | 1,020 M | 1,070 M | 1.05 | 0.99 |
  | 4,000 functions with written types, 1.1 MB | 1,380 M | 1,382 M | 1.00 | 0.99 |
  | 300 functions with chains of 450 operators, 0.7 MB | 1,122 M | 1,181 M | 1.05 | 1.02 |

  So `efe check` takes up to 5 % longer, on a file full of open types. An earlier run gave 1.04, 1.02 and 0.98,
  so for the two other files the difference is hardly more than the noise.
- **The stack.** `efe_check`'s stack test overflowed in a debug build with the first version, since the new
  local variables were on the stack once for each nested block. They now live in `outer_left`, on the heap, and
  the work is in functions that return before the next level starts. Each of the 17 shapes was measured in
  steps of 8 KiB: none needs more than on `main`, and `else if` chains need 451 KiB and not 513.

**Not checked:**

- Linux and macOS. CI does that.
- The random programs have up to three open variables in one function, and each is settled by a write, a
  push or an annotated `let`. Settling through a generic function, a field, a call or a branch has 13
  directed programs, and nothing random.
- The checker decides which code a `return` keeps from running, and lowering decides it again. The random
  control flows compare the two for `if`, `match`, loops, blocks, `&&`, `||`, calls, pipes, struct literals,
  indexes and assignments. They don't have methods,
  `f"…"`, tensors or slices. 20 programs with those were compared with `main` by hand, and none differs.

## 7. Related Docs

- [What a copy that is put back needs](2026-12-25-put-back.md): where the bug was first noted
- [The plan for the compiler](../self-hosting/compiler.md)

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
| `crates/efe_check/src/checker.rs` | Loops, ranges and conditions use the new error |
| `crates/efe_check/src/builtins.rs` | The built-ins that need a type use the new error |
| `crates/efe_check/src/patterns.rs` | `match` uses the new error; a number without a fixed type no longer accepts a pattern of another kind |
| `crates/efe_check/src/ty.rs` | An open type inside another prints as `…`, not `_` |
| `crates/efe_interp/tests/settled.rs` | New: 12 tests |
| `README.md` | The rule |
| `memory/MEMORY.md` | Decision 347, which numbers are reserved, three TODOs; the TODO on this bug is gone |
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
4. **Only programs that stop with the internal error may become errors.** This was the owner's first condition.
   The lowering drops code after a `return`, so such code runs today with an unsettled operator in it. The
   first version therefore tracked which code never runs, and stayed silent there. The owner then dropped
   the condition, and that part was removed (section 5).
5. **`_` never stands for a type in a message.** The other operations use the same error.

Tests first: each operation against the version with the type written out, and a random test of programs
with `[]`, `[:]` and `Option.None`. Both have to fail on `main`.

### How it works

- **Noting and reporting are separate.** Where an operation meets an open type, `unsettled` notes it and
  the operation gets the error type. `report_unsettled` runs when the whole program is checked. By then a
  later line has settled the type, so the hint can write it: `let mut l: list[i64] = []`. The hint names
  the `let` that made the container, not the variable read from it.
- **`match` on a number without a fixed type.** The random test found a second way to the internal error:
  `match 3 { "a" => … }`, and the same with `true` or an enum's variant, or `match 1.5 { 1 => … }`. The
  checker accepted these on `main` and the verifier refused them. They get the error that a number with a
  type gets.

## 4. Mathematical / Statistical Details

None. The change is structural.

## 5. Design Decisions

- **An error, and not a second pass that finds the type.** A second pass could give `x + 1` its type from
  the later `push`. It would change how types are inferred everywhere. The owner asked for the error.
- **`==` settles the type.** Decision 171 names "the other side of `==`" as a place that does. So
  `for x in l { print(x == 1); }` before `push(l, 3)` is accepted.
- **Printing, storing and passing on stay allowed**, since they need no type and such programs run today.
- **Code that never runs is treated like all other code. This is a change.** `main` already refuses a type
  mistake after a `return`: `1 + "a"`, `if 3 { }`, and `x.s` on an open type. Only an operator on an open type
  slipped through there, as did a mistake hidden behind an open type. In
  `fn main() { let mut l = []; print(1); return; l = push(l, 3); for x in l { print(x == "a"); } }` the type of
  `x` was not known on `main`, so the mistake went unseen. The first version exempted unsettled operators in
  such code. It needed 187 more lines in the checker and a second random test that compared it with lowering, and
  a rule that differs from the one for other mistakes. The condition is now: a program that runs on `main` may
  be refused only if the mistake or the unsettled operator is in code that never runs.
- **An operator whose other side returns needs no type.** `main` accepts `"a" + { return; }` with any type on the
  left. So `x + { return; }` stays accepted for an open `x`.
- **Two older faults of the checker stay**, as TODOs in `memory/MEMORY.md`: `exp(v)` and `sum(v)` settle an open type too
  narrowly, and `remove(v, k)` takes the list form. Both refuse valid programs, on `main` too. Neither ends
  in an internal error.

## 6. Verification

```sh
cargo test -p efe_interp --test settled
EFE_SETTLED=20000 EFE_SETTLED_SEED=7 cargo test --release -p efe_interp --test settled what_the_checker
```

- **The tests fail on `main`.** Of the 12 tests, 9 fail there. The three others check the test's own table and
  programs that already run.

  | Test | Wrong on `main` | Now |
  |---|---|---|
  | Each operation before the type is settled | 1,028 of 1,377 | 0 |
  | Each operation after the type is settled | 198 of 1,377 | 0 |
  | Random programs | 606 of 800 | 0 |

  Each program is compared with the one that writes the type out. For a refused one, the hint is applied
  and the program must then print the same.
- **60,000 random programs, on `main` and here.** Some hold wrong types on purpose.

  | On `main` | Here | Programs |
  |---|---|---|
  | Runs | Runs, with the same output or runtime error | 10,609 |
  | Runs | Refused | 618 |
  | Internal error | Runs | 3,355 |
  | Internal error | Refused | 3,038 |
  | Refused | Runs | 6,068 |
  | Refused | Refused | 36,312 |

  None ends in an internal error here. Of the 618, 540 have only operations on an unsettled type, 64 only type
  mistakes, and 14 both. **Every error in them stands after the `return`.** `main` refuses all 78 with a mistake
  too once their types are written out.
- **90,000 random programs** of the permanent test, seeds 7 to 10, 21 and 22 with 15,000 each. All pass, and
  about 41 % are accepted. The 12 tests also pass in the soundness mode (`EFE_SOUND`).
- **The IR** of the 88 Efe files in the repository is the same byte for byte (78 compile, and the errors of
  the 10 others are the same).
- **The time of `efe check`**, in CPU cycles, 14 runs each, alternating, release build on Windows, pinned to one
  core. `main` against itself shows the noise. So `efe check` takes about 2 to 4 % longer.

  | File | `main` | Here | Median, here / `main` | Median, `main` / `main` |
  |---|---|---|---|---|
  | 3,000 functions full of open types, 0.8 MB | 799 M | 833 M | 1.04 | 1.02 |
  | 4,000 functions with written types, 1.1 MB | 1,052 M | 1,074 M | 1.02 | 0.99 |
  | 300 functions with chains of 450 operators, 0.7 MB | 951 M | 969 M | 1.02 | 0.99 |

- **The stack.** Each of the 17 shapes of `efe_check`'s stack test was measured in a debug build, in steps of
  8 KiB. None needs more than on `main`. `else if` chains need 451 KiB and not 513, and long chains inside
  nested `if` statements 839 and not 901.

**Not checked:**

- Linux and macOS. CI does that.
- The random programs have up to three open variables in one function, and each is settled by a write, a
  push or an annotated `let`. Settling through a generic function, a field, a call or a branch has 13
  directed programs, and nothing random.
- In the 60,000 programs, code that never runs always follows a `return` at the start of `main`.

## 7. Related Docs

- [What a copy that is put back needs](2026-12-25-put-back.md): where the bug was first noted
- [The plan for the compiler](../self-hosting/compiler.md)

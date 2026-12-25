# The type of a weak integer

- **Date:** 2026-12-25
- **Status:** implemented and checked on Windows, on `codex/weak-integers`, from `main` at `1b29a85`. Waiting for its Linux review.
- **Scope:** `efe_interp`, `efe_check` (constants in patterns), documentation. PR 4j of the [pre-freeze plan](../self-hosting/pre-freeze.md), before the freeze.

## 1. Problem / Motivation

A weak integer is an integer without a type: a literal, a constant, or what an operator computes from
them. The interpreter stores it as an `i64`, or as a `u64` above that. Some operators took the *stored*
type of their operand for the type of the result, whatever the numbers were. On `main`:

| Program, where `B` is 2^63 and `u` hides a type | The checker | The run |
|---|---|---|
| `let C = B >> 60; !C` | -9 | 18446744073709551607 |
| `-B` | -2^63 | Error: `-` overflows `u64` |
| `![1, B][0..1]`, untyped | | 18446744073709551614 |
| `t[1] = 5; t[0] = -1` on an untyped `t` of `[1, B]` | | Error: can't convert -1 to `u64` |
| `sum(u([9223372036854775807, 9223372036854775807]))` | | Error, though `a + b` works |

The first is a wrong result without an error. The review of PR 5 found it.

`typed_consts.rs`, which folds constants for patterns, had the same mistake for an untyped part of a
typed constant, such as the count in `1 << (!(B >> 60) + 12)`.

**Two more, found while planning.** Each has its own commit, and each goes further than the owner's rule,
so both wait for the owner's yes:

- (`502614a`) An untyped value above `i64` that binds an element type variable binds it to `u64`, but stayed untyped
  itself. So in `fn f(x: tensor[E; N], …)`, `u(x) * 0.5` ran, though `x` is printed with `E`, a `u64`.
  With an `i64` it is an error. The new rule would also have made `!` of a slice of `x` wrong there.
- (`9dc8b04`) `@` on integers stopped where a partial sum left `i128`, though the final sum fits, as in
  `[lo, lo, hi, hi, 1, 1] @ [lo, lo, lo, lo, lo, lo]`, which is 0 (`lo` and `hi` are the ends of `i64`).
  The rule asks for this on untyped integers. The commit changes `@` on typed integers too, as section 9
  of the specification says: integers compute exactly, and only the result must fit.

**An open question about `502614a`.** The specification says that where only weak arguments could settle
a variable, "they stay weak", and that "the order of the arguments doesn't matter". For a type variable
`T` the seed does that. For the element type of a tensor parameter it doesn't: the first argument settles
`E`, as `i64`, `u64`, `f32` or `f64`. So with untyped arguments `f([1, 2], [1.5, 2.5])` is an error and
`f([1.5, 2.5], [1, 2])` runs. Typed code takes both orders. Neither side is changed here. The commit
follows what the seed does today.

## 2. The owner's rule of 2026-12-25 (decision 313)

The value alone decides. A weak integer is an `i64` if that holds it, otherwise a `u64`. A weak tensor
is a `u64` only if an element needs it.

- `!`, `<<` and `>>` use the operand's type by that rule. For a shift that is the left operand.
- `-`, `abs`, `sum`, `max`, `min` and `@` on weak integers alone compute exactly, and the result must
  fit one of the two types.
- Writing into a weak tensor uses the tensor's type by the rule, before the write.
- `[…]` stays as it is: weak items alone give an `i64` tensor, and a larger item is an error.

## 2b. The owner's answers of 2026-12-25 (decisions 314 to 316), and the plan for them

**314. Untyped arguments settle an element type together.** For an element-type variable `E` that no
typed argument settles: a weak float makes it `f32`, or `f64` if a finite value is beyond `f32`; integers
alone make it `i64`, or `u64` if one is above `i64`, and a negative one beside that is an error. With
`E: float`, integers alone give `f32`. With `E: int`, a float is an error. An integer from `/` still
can't become a float. Then every such argument has the type `E`. The order doesn't matter. A type
variable `T` keeps its rule, and so does typed code.

Plan, one commit each:

1. *Tensors.* `settle_args` asks all weak arguments before it binds `E`, and then converts them. The
   first one no longer decides. No program that runs changes its result.
2. *What a list, map, enum or struct carries.* Found while planning: where a type names `E` inside a
   container, nothing compares or converts untyped items. `fn f(y: tensor[E; N], x: list[tensor[E; N]])`
   with a `u8` tensor and an untyped list of `[1, 300]` runs, and prints 300 from a
   `list[tensor[u8; 2]]`. A function that returns `list[tensor[E; N]]` can hand floats to a typed caller.
   From then on a settled `E` acts as the type it stands for: in the vote, in the bounds, in the
   comparison (`fit`) and in the conversion (`target`, `conform`). This changes programs that run, so it
   is a commit of its own and the owner decides.

**315. An exact `@` for typed integers too** (`9dc8b04`). An overflow error names the exact result, also
where that is outside 128 bits, and the first one in the result's order. The same products in another
order give the same answer. Ordinary products must not get slower than on `main`.

**316. The pinned goldens bind the reader, not the compiler.** The compiler may lower a program
differently within `efe-ir 1`. The pinned copies and the pinned inventory change only with `efe-ir 2`.

## 3. What Changed

| File | Change |
|---|---|
| `crates/efe_interp/src/value.rs` | `Tensor::weak_int_type` says which type a weak integer has by the rule. `settled` gives an integer above `i64` the type `u64`, where it stayed untyped. |
| `crates/efe_interp/src/ops.rs` | `!`, `<<` and `>>` ask `weak_int_type`. `int_data` stores what an operator on integers gives and words the error; `+`, `-`, `!`, the shifts and `@` use it. `@` counts what leaves `i128`. |
| `crates/efe_interp/src/builtins.rs` | `abs`, `sum`, `max` and `min` use `int_data`. |
| `crates/efe_interp/src/index.rs`, `interp.rs` | `writable` gives a weak tensor its type by the rule before `index_set` converts the value. |
| `crates/efe_interp/src/misfits.rs` | `refused` answers from the tensor's index whether an element needs a `u64`, so a write doesn't read the whole tensor. |
| `crates/efe_check/src/typed_consts.rs` | `-`, `!` and the shifts of an untyped part no longer keep the operand's type. |
| `crates/efe_interp/src/work.rs` | New test: a write into an untyped `u64` tensor costs the same at any length. |
| `crates/efe_interp/tests/weak_ints.rs` | New: the checker's value against the run's and against exact arithmetic. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The rule for users, decision 313, and the plan. |

`crates/efe_check/src/consts.rs` had the rule already and is unchanged. So is the printed IR.

## 4. Implementation Approach

**The stored type says nothing.** A slice, a write, `reshape` or `zeros_like` may leave small numbers in
a `u64` tensor. That is harmless as long as nobody reads the stored type of a weak integer, so the three
places whose result depends on it ask `weak_int_type`. A stored `i64` is always right, and only a stored
`u64` needs a look at the numbers.

**What an operator gives** goes through `int_data`: `i64` if that holds every element, else `u64`, else
an error. If one element is negative and another needs a `u64`, the error says that no integer type holds
both; before, it said that a number such as -4 is outside `i64`.

**A write into a weak tensor** asks the index of misfits that the tensor keeps (decision 292). The index
is built once and brought up to date at each write, so `n` writes stay linear. If no element needs a
`u64`, the tensor becomes an `i64` one, once.

## 5. Mathematical Details

Let `W = {-2^63 … 2^64 - 1}`, the numbers that an `i64` or a `u64` holds. For a weak scalar `x`, its type
`T(x)` is `i64` if `x < 2^63`, else `u64`. For a weak tensor, `T(x)` is `u64` if any element is 2^63 or
more, else `i64`.

- `!x` is `-x - 1` if `T(x)` is `i64`, else `2^64 - 1 - x`.
- `x << c` is `x · 2^c mod 2^64`, read as a number of `T(x)`. `x >> c` is `⌊x / 2^c⌋`. `0 ≤ c < 64`.
- `-x`, `|x|`, sums, `max`, `min` and `Σ xᵢyᵢ` are computed in the integers.
- The result `r` is an error unless every element is in `W` and one of the two types holds them all. So
  a tensor with a negative element and one of 2^63 or more is an error.

`@` adds in `i128`. A product of two numbers of `W` leaves `i128` only if both are above `2^63`; both
operands are then `u64`, every term is positive, and the sum can't fit. A sum that leaves `i128` is kept
modulo `2^128` with a count of how often it wrapped, up or down. The exact sum is the kept number if that
count ends at 0, and otherwise it is outside `W`.

## 6. Design Decisions

- **The operators ask, instead of storing every weak tensor in its smallest type.** That would add a scan
  to each slice, write and `reshape`, for a type that few operators read.
- **`settled` is proposed here, not later.** It lets a value differ from its printed type, and without it
  the new rule would turn a right `!` into a wrong one there.
- **Both extra commits can be taken out.** `9dc8b04` reverts cleanly. `502614a` conflicts in
  `weak_ints.rs`, where its test, `a_number_that_settles_an_element_type_has_it`, has to go by hand.
  Without either one, all other tests of `efe_interp` pass in release.
- **The soundness mode shows why `502614a` belongs before the freeze.** Without it, the mode reports that
  `x` "prints `tensor[E; N]`, but holds `tensor[{integer}; 2]`". With it, `weak_ints.rs` has no finding.

## 7. Verification

```
cargo test --release -p efe_interp --test weak_ints
EFE_WEAKFUZZ=6000 EFE_WEAKFUZZ_SEED=103001 cargo test --release -p efe_interp --test weak_ints -- --nocapture
```

**The tests.** `weak_ints.rs` makes random chains of `+`, `-`, `*`, `&`, `|`, `^`, `!`, `<<`, `>>`, `-x`,
`abs`, `max`, `min`, `sum` and `@` around 2^63. For numbers it compares three values: the checker's (a
constant used as a pattern), the run's, and exact arithmetic. For tensors, which the checker doesn't fold,
it compares the run with exact arithmetic, also after slices, writes and `reshape`. 200 chains of each run
normally. 12,000 of each with seeds 103011 and 103012 were clean on the final code, with 138,111 steps of
numbers that have a value. 12,000 with seeds 103001 and 103002 were clean before the last speed changes.

**No other place depends on how the number is stored.** 153 small programs use the same untyped numbers
twice, once stored as a `u64` and once as an `i64`: in loops, ranges, keys, comparisons, patterns, indices,
items, fields, generic calls, conversions, reductions and options. 151 give the same output and the same
error. The other two differ in the error's text only: `mean` and `exp` need a float and name `u64` where
the number is an `i64`. That is a TODO. On `main` 28 of the 153 differ.

**Each part is needed.** With any one of these taken out, a test fails: the type of `!`, of the shifts, of
a write, and what `-`, `@`, `abs`, `sum` and `max` store, and the two in `typed_consts.rs`. Two aren't
observable: `!` and the shifts give numbers of the operand's type, so storing them by either way is the
same. A write that reads the whole tensor fails the test in `work.rs`, with 16 times the comparisons for
4 times the writes.

**Old and new side by side**, 9,000 random programs in two seeds:

| Programs | Same | Only another error text | Now run | Now stop | Run, other output | Stop, other output before |
|---|---|---|---|---|---|---|
| 3,000 with types | 2,997 | 3 | 0 | 0 | 0 | 0 |
| 3,000 untyped, small numbers | 2,935 | 61 | 3 | 0 | 0 | 1 |
| 3,000 untyped, around 2^63 | 2,696 | 222 | 56 | 2 | 17 | 7 |

The three typed ones are an `@` whose result no `i128` holds. The error named 2^127 - 1 as the result,
which it wasn't, and now names none. The two that stop follow from the rule: `!` gives negative numbers
where it gave large ones, and a write of a number above `i64` meets a tensor whose numbers fit an `i64`.

**Speed**, in CPU cycles, median of 21 alternating pairs on one Windows machine that wasn't idle:

| Program | Default build | One codegen unit |
|---|---|---|
| `i64` and `u64` numbers in a loop | +1.5% to +4% | +0.9% |
| the same without types | +3% to +6% | +2.9% |
| `sum`, `max`, `min`, `abs` of 500,000 `i64`s | +0.8% | -1.6% |
| `@` of two 160 by 160 `i64` matrices | +5.5% to +6.1% | -25% |
| 400,000 writes into a tensor | +4.8% to +5.9% | +3.2% |

The column for one codegen unit was measured before the last change to writes, which only moved a rare
case out of line. The figures of the default build move by a few percent with where the compiler places the code, as the
matrix product shows. `@` on floats has its own loop, which didn't change.

**The full check** (seeds 103001 to 103006): Clippy, rustfmt, the documentation and Rust 1.85 pass.
All 1,256 release tests pass. In debug 1,254 of 1,255 passed; the last one, a timing test of map
inserts (`typed_inserts_cost_what_inserts_cost`), failed while all checks ran at once, and passes alone,
with the same times as on `main`. No golden and no example changed. The fuzzers found nothing: moves on
and off (2,000 programs three ways), typed against untyped calls (5,000), bit functions, routes (3,000),
orders of constants (1,000). The soundness mode, with 10,000 random programs, 10,000 with sizes, the
boundary fuzzer and the map tests, reported only its documented exception for empty containers.

**Limits.** All of this ran on Windows. The Linux review and CI are still to come.

## 8. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Constants and their values](2026-12-18-g1e-path-liveness-and-constants.md), decisions 136 and 137
- [Large integers](2026-12-24-large-integers.md), decision 268 and the order of conversions

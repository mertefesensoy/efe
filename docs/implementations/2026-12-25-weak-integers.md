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

**Two more, found while planning**, each with commits of its own (decisions 314 and 315):

- An untyped value above `i64` that settles an element type stayed untyped itself. So in
  `fn f(x: tensor[E; N], …)`, `u(x) * 0.5` ran, though `x` is printed with `E`, a `u64`. With an `i64` it
  is an error. The first untyped argument decided `E`, so `f(u([1, 2]), u([1.5, 2.5]))` was an error and
  `f(u([1.5, 2.5]), u([1, 2]))` ran. Inside a list, map, enum or struct, nothing compared or converted
  untyped items with `E` at all: a `list[tensor[u8; 2]]` could hold 300.
- `@` on integers stopped where a partial sum left `i128`, though the final sum fits. So the same
  products gave 0 in one order and an error in another.

## 2. The owner's rule of 2026-12-25 (decision 313)

The value alone decides. A weak integer is an `i64` if that holds it, otherwise a `u64`. A weak tensor
is a `u64` only if an element needs it.

- `!`, `<<` and `>>` use the operand's type by that rule. For a shift that is the left operand.
- `-`, `abs`, `sum`, `max`, `min` and `@` on weak integers alone compute exactly, and the result must
  fit one of the two types.
- Writing into a weak tensor uses the tensor's type by the rule, before the write.
- `[…]` stays as it is: weak items alone give an `i64` tensor, and a larger item is an error.

## 2b. The owner's answers of 2026-12-25 (decisions 314 to 316)

**314. Untyped arguments settle an element type together.** For an element-type variable `E` that no
typed argument settles:

- A weak float makes it `f32`, or `f64` if a finite value is beyond the finite range of `f32`. Lost
  precision doesn't count, and neither do infinities and NaN.
- Integers alone make it `i64`, or `u64` if one is above `i64`. A negative one beside that is an error in
  any order.
- With `E: float`, integers alone give `f32`. With `E: int`, a float is an error in any order. An integer
  from `/` still can't become a float (F18).
- Then every such argument has the type `E`. The order doesn't matter. A type variable `T` keeps its rule,
  also in `list[T]`, and so does typed code.
- **Items count like arguments**, wherever a parameter's type names `E` in a list, map, enum or generic
  struct. This changes programs that run today, which the owner approved. For plain tensors no program
  that runs changes its result.
- **The same inside the function**, wherever such a container meets a type that names `E`: at a `return`,
  a `let`, an assignment, a field, and an item of a list or map. `main` keeps its untyped items there. The
  owner approved this for `return` and `let`, and asked for a search of every other place, which are to
  follow the same rule. The search found the rest of this list. Section 7 has all of them.
- **Empty containers.** One that carries no item type settles nothing. One that carries a type counts as
  its items would: with a type such as `u8` like a typed argument, and with a weak type like an integer
  that fits `i64` or a float that fits `f32`, whatever it held before.

**315. An exact `@` for typed integers too.** An overflow error names the exact result, also where 128
bits don't hold it, and the first one in the result's order. The order of the products changes nothing.
Ordinary products must not get slower than on `main`.

**316. The pinned goldens bind the reader, not the compiler** (for PR 5's freeze). The compiler may lower
a program differently within `efe-ir 1`. The pinned copies and the pinned inventory change only with
`efe-ir 2`.

## 3. What Changed

| File | Change |
|---|---|
| `crates/efe_interp/src/value.rs` | `Tensor::weak_int_type` says which type a weak integer has by the rule. `settled` gives an integer above `i64` the type `u64`, where it stayed untyped. `Tensor::needs_f64` says whether a finite number is beyond `f32`. |
| `crates/efe_interp/src/ops.rs` | `!`, `<<` and `>>` ask `weak_int_type`. `int_data` stores what an operator on integers gives and words the error; `+`, `-`, `!`, the shifts and `@` use it. `Products` computes an integer `@`: in 128 bits where no sum can leave them, and otherwise in 192 (`Wide`), which it also prints in full. |
| `crates/efe_interp/src/builtins.rs` | `abs`, `sum`, `max` and `min` use `int_data`. |
| `crates/efe_interp/src/index.rs`, `interp.rs` | `writable` gives a weak tensor its type by the rule before `index_set` converts the value. |
| `crates/efe_interp/src/interp/checks.rs` | `settle_elements` asks all arguments for each element-type variable before `settle_args` converts them. `fit` compares untyped items with a settled variable, and the bounds look into containers. |
| `crates/efe_interp/src/carried.rs`, `interp.rs` | `Stands` says what the variables of a call stand for, so that `target` gives a container that names `E` its type, at a call, a `return`, an annotation and a field. An error names the settled `E`. |
| `crates/efe_interp/src/misfits.rs` | `Left::meets` finds the variable that an untyped item meets. `refused` answers from the tensor's index whether an element needs a `u64`, so a write doesn't read the whole tensor. |
| `crates/efe_check/src/typed_consts.rs` | `-`, `!` and the shifts of an untyped part no longer keep the operand's type. |
| `crates/efe_interp/src/work.rs` | New test: a write into an untyped `u64` tensor costs the same at any length. |
| `crates/efe_interp/tests/weak_ints.rs` | New: the checker's value against the run's and against exact arithmetic. |
| `crates/efe_interp/tests/element_types.rs` | New: what untyped arguments and items settle, against a model written apart from the code. |
| `crates/efe_interp/tests/written_types.rs` | New: at every place, a type that names `E` does what the type written out does. |
| `crates/efe_interp/tests/common/mod.rs` | The soundness mode takes a program's arguments. |
| `README.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The rules for users, decisions 313 to 316, and the plan. |

`crates/efe_check/src/consts.rs` had the rule already and is unchanged. So is the printed IR.

## 4. Implementation Approach

**The stored type says nothing.** A slice, a write, `reshape` or `zeros_like` may leave small numbers in
a `u64` tensor. That is harmless as long as nobody reads the stored type of a weak integer, so the three
places whose result depends on it ask `weak_int_type`. A stored `i64` is always right, and only a stored
`u64` needs a look at the numbers.

**What an operator gives** goes through `int_data`: `i64` if that holds every element, else `u64`, else
an error. If one element is negative and another needs a `u64`, the error says that no integer type holds
both; before, it said that a number such as -4 is outside `i64`.

**A call settles in two steps.** First every argument with a type of its own binds the element-type
variables it names; two that differ are an error, as before. For each variable still open, the untyped
arguments vote: is one a float, is a finite float beyond `f32`, is an integer above `i64`. What a
container carries says which kind its items are, and the index of misfits (decision 292) says whether one
is too large, so a call doesn't read every item. The vote only decides. Then each argument is converted,
and a number that the type can't hold is an error there, which names the argument.

**From then on a settled variable acts as the type it stands for.** `target`, which says what a value
converts to, and `fit`, which compares, know the binding of the call. So the same rule holds at a
`return`, an annotation, a pushed item and a field inside the function. For a plain tensor or number they
did the same on `main`. For a container, each of them changes what a program can give (section 7).

**An integer `@` picks its loop once.** With `a` and `b` the largest absolute values of the two sides and
`k` products in each sum, no sum leaves `i128` if `a·b·k < 2^127`. This holds for every type below 64 bits
and for all but large numbers of the others, and that loop has no check in it. The rest is added in 192
bits.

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

**`@`.** A sum has `k < 2^63` products, each below `2^128` in absolute value, so it is below `2^191` and
192 bits hold it: `s = h · 2^128 + l` with `0 ≤ l < 2^128`. Adding a product changes `l`, and `h` by one
where `l` wraps. The error prints `s` in decimal, in groups of 19 digits by repeated division by `10^19`.
Every partial sum is exact, so the order of the products changes nothing.

**`f64` instead of `f32`.** A finite `x` is beyond `f32` if it doesn't round to a finite `f32`, so if
`|x| ≥ 2^128 - 2^103`. A number between the largest `f32` and that bound still gives `f32`.

## 6. Design Decisions

- **The operators ask, instead of storing every weak tensor in its smallest type.** That would add a scan
  to each slice, write and `reshape`, for a type that few operators read.
- **`E` is settled before the freeze, not later.** Without it a value differs from its printed type: the
  soundness mode reports that `x` "prints `tensor[E; N]`, but holds `tensor[{integer}; 2]`".
- **Containers follow the same rule** (the owner's choice). The other way was one more exception to "every
  value fits its printed type", which every backend would have had to copy.
- **An empty container counts if it carries a type** (the owner's choice). Otherwise a call would depend on
  whether a list happens to be empty: with an empty `list[tensor[u8; 2]]` it would stop, with an item run.
- **Two loops for `@`, not one.** One loop that checks every addition was 5 to 6% slower than on `main`.

## 7. Verification

```
cargo test --release -p efe_interp --test weak_ints
EFE_WEAKFUZZ=6000 EFE_WEAKFUZZ_SEED=103001 cargo test --release -p efe_interp --test weak_ints -- --nocapture
```

**The tests.** `weak_ints.rs` makes random chains of `+`, `-`, `*`, `&`, `|`, `^`, `!`, `<<`, `>>`, `-x`,
`abs`, `max`, `min`, `sum` and `@` around 2^63. For numbers it compares three values: the checker's (a
constant used as a pattern), the run's, and exact arithmetic. For tensors, which the checker doesn't fold,
it compares the run with exact arithmetic, also after slices, writes and `reshape`. 200 chains of each run
normally. 12,000 of each with seeds 106011 and 106012 were clean on the final code, with 137,998 steps of
numbers that have a value, and so were 24,000 with seeds 103001, 103002, 103011 and 103012 on earlier states.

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

**Element types.** `element_types.rs` settles every pair of nine kinds of number (small, negative, above
`i64`, small but stored as a `u64`, from `/`, a float, infinity, a float that rounds to the largest `f32`,
a float beyond it) in both orders, without a bound, with `E: float` and with `E: int`, and compares value
and type with a model written apart from the code. The same pairs run with one side in a list, map,
`Option`, struct and a list of maps of structs. Three arguments run in every order, and so do the items of
a list. Empty containers, emptied by `remove`, by a slice or written with a type, settle what one small
item settles, before and after the other arguments.

**Every place where a value meets a type that can name `E`.** `written_types.rs` has 87: parameters,
`return`, `let`, assignments, generic structs, enum fields, writes to fields, lists, maps and tensors,
the built-ins that add or read an item, match arms, the results of `if` and `match`, loops and methods.
Each gets an untyped value twice, in a function whose types name `E` and in the same one with `u8`,
`i64` or `f32` written out. Both must print the same, give the same type and stop with the same error.
The value is a tensor or one number, alone or in a list, map, `Option`, generic struct, list of structs
or map of `Option`s, and it is small, too large, rounded, or can't become a float. `E` is settled by a
typed argument or by untyped ones. A normal run compares 20,835 values, and one with two more values and
numbers in all seven containers compared 33,929. **None differ.**

The same test with `main`'s interpreter finds 13,776 differences among the 20,835 values. All of them are
where a container of untyped items meets a type that names `E`: the value is one, or the place itself makes
one, as in `let l: list[tensor[E; 2]] = z`. Where a plain tensor or number meets such a type directly, none
differ. The differences are at 62 of the 87 places. At 16 of these a parameter takes the untyped container
itself. The other 46 differ by themselves:

| What `main` does differently when the value is a container | Places in the test |
|---|---|
| A `return`, also of a method and of a function that is called inside | `return`, `early return`, `return if`, `return of a callee`, `return twice`, `method return` |
| An annotation, also of a struct or enum that is built there, and what a match arm or `for` then reads | `let`, `let if`, `let match`, `struct new`, `struct in struct`, `enum new`, `enum two written`, `enum own let`, `list literal written`, `arm of let`, `for of let`, `open size` |
| An assignment to a variable, with or without a written type | `assign`, `assign weak first`, `assign unwritten`, `assign in loop`, `while`, `slot param` |
| A write to a field | `field write` and its three forms, `field in field` |
| A field of an enum that another field settles | `enum two`, `arm of new` |
| An item of a list or map: a literal, `push`, `insert`, `concat`, a write | `list literal`, `push`, `push empty`, `push mut`, `insert`, `list set`, `for writes`, `concat`, `remove`, `map literal`, `map set`, `map set empty`, `map replace` |
| An argument of a function or method that is called inside | `param of a callee`, `method param` |

One change (`ae8f738`) fixed all of them, since each asks `target` for the type, and `target` now knows
what `E` stands for. The code didn't change after the search. So at each of them a program that runs on
`main` can give other output or stop now. Of the 13,776 differences on `main`, the 16 parameter places
included, 7,131 are another value, 5,113 a value where the written type stops, 192 the reverse, and 1,340
only another error. In the IR each of these places has a `check`, a `return` or a call.

With the type written out, `main` and this change give the same for all 20,835 values. So each place that
names `E` now gives what it gives on `main` with the type written out.

- The error's text may differ in one way: where a call settles a type, it also names the argument and the
  field, as section 9 of the specification asks.
- A struct's field, a layer's member and a map's key can't name `E`: the first two are resolver errors,
  and a bound can't make `E` a `key`. A range over `E` needs `where E: int`, and an integer pattern on an
  `f32` is a compile error with the type written out and a runtime error with `E`.
- **TODO, on `main` too:** a map literal, or a list literal of containers, can't stand directly as an
  argument whose type names `E`: `f(u8([1, 2]), ["a": u8([3, 4])])` doesn't compile ("the values of a map
  must have one type: `tensor[E; 2]` and `tensor[u8; 2]`"). It compiles with `u8` written out, or with
  the map in a `let` first. It is never a wrong result.

**`@`.** The review's sum gives 0 in all 120 orders of its products, and another gives the same error. 6,000
random products agree with Python's integers (seeds 10502 and 10513); 918 of them had a result that 128
bits don't hold.

**Calls that settle `E`, old and new**, 15,000 generated ones (seeds 10501, 10503 and 10504):

| | Run on `main` | The same now | Other output | Stop now | Stopped on `main`, run now |
|---|---|---|---|---|---|
| 7,500 with tensors only | 3,183 | 3,183 | 0 | 0 | 1,066 |
| 7,500 with a container | 3,302 | 2,012 | 935 | 355 | 1,282 |

All 935 print what `main` prints for the same call when its arguments already have the settled type. The
355 stop for these reasons:

| Reason | Calls |
|---|---|
| An integer from `/` where `E` is a float type | 138 |
| A float where the bound is `E: int` | 71 |
| Both of these | 16 |
| A float where a typed argument makes `E` an integer type | 61 |
| The same, and an integer that `E` can't hold | 3 |
| A negative integer beside one above `i64` | 22 |
| An integer that `E` can't hold | 19 |
| A float or integer beyond the range of `E` | 17 |
| The body computes a result that `E` can't hold; `main` stops there too with typed arguments | 8 |

**Types that name `E` inside a function, old and new**, 11,000 generated programs (seeds 10701 to 10703)
where an untyped value meets such a type at a `return`, an annotation, a push or a field write. Where the
value is a plain tensor, and it always is one at the push and the field write here, every program that runs
on `main` gives the same. At a `return` or an annotation of a list, map, `Option` or struct 2,156 run on
`main`:

| | Programs |
|---|---|
| The same now | 825 |
| Other output, each what typed arguments give on `main` | 529 |
| Stop now: a float where `E` is an integer type | 380 |
| Stop now: an integer from `/` where `E` is a float type | 154 |
| Stop now: an integer that `E` can't hold | 147 |
| Stop now: a number beyond the range of `E` | 121 |

**Integer programs, old and new**, 9,000 random ones (seeds 10511 and 10512) after the last change to `@`:
of 3,000 typed programs, none changed its output and seven name another number in an error, now the exact
one. Of the untyped ones, those around 2^63 change as decision 313 says.

**Speed**, in CPU cycles, median of 7 alternating pairs on one Windows machine that wasn't idle. Two copies
of `main` differ by up to 2% in the same measurement.

| Program | Against `main` |
|---|---|
| `@` of two 160 by 160 matrices, `i64` | -59% |
| the same, `i32` | -59% |
| the same, `i64` numbers near 2^63 | -54% |
| `@` of two vectors of 4,096 `i64`s | -35% |
| `@` of two 2 by 2 matrices | +1% |
| `i64` and `u64` numbers in a loop | +4% |
| the same without types | +5% |
| `sum`, `max`, `min`, `abs` of 500,000 `i64`s | -1% |
| 400,000 writes into a tensor | +4% |
| A typed call that names `E` | +2% |
| An untyped call that settles `E` from two small tensors | +37% |
| The same with an untyped list of 100 tensors | 4.9 times |

The last two convert numbers that `main` left alone. A parameter that writes `i64` in place of `E` converts
them on `main` too: the call with the list then costs nearly the same there (0.50 against 0.53 billion
cycles), and the one with two small tensors less (1.15 against 1.64).

**The full check** on the final code, `84f48bb` (seeds 10601 to 10606): all 1,272 debug and 1,273 release
tests pass, and so do Clippy, rustfmt, the documentation and the build on Rust 1.85. No golden and no
example changed. The fuzzers found nothing: moves on and off (2,000 programs three ways), typed against
untyped calls (5,000), bit functions, routes (3,000), orders of constants (1,000), and 6,000 chains of each
kind with each of the seeds 106011 and 106012. The soundness mode, with 10,000 random programs, 10,000 with
sizes, the boundary fuzzer, the map tests, `weak_ints.rs` and `element_types.rs`, reported only its
documented exception for empty containers. 10,000 more calls that settle `E` (seeds 10614 and 10615) say the
same as the tables above: the 2,073 with tensors only that run on `main` are unchanged, all 674 with other
output print what typed arguments give on `main`, and the 253 that stop do so for the reasons listed.

**Again with `written_types.rs`**, on `2b63bf0` with new seeds (10801 to 10806, and 108012 for 6,000
chains of each kind): all 1,273 debug and 1,274 release tests pass, with Clippy, rustfmt, the documentation
and the build on Rust 1.85. The fuzzers found nothing, and the soundness mode again reported only empty
containers, also for the programs of `written_types.rs`. The code is that of `84f48bb`.

**Limits.** All of this ran on Windows. The Linux review and CI are still to come.

## 8. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Constants and their values](2026-12-18-g1e-path-liveness-and-constants.md), decisions 136 and 137
- [Large integers](2026-12-24-large-integers.md), decision 268 and the order of conversions

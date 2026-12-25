# The type of a weak integer

- **Date:** 2026-12-25
- **Status:** planned, on `codex/weak-integers`, from `main` at `1b29a85`.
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

**Two more, found while planning:**

- An untyped value above `i64` that binds an element type variable binds it to `u64`, but stayed untyped
  itself. So in `fn f(x: tensor[E; N], …)`, `u(x) * 0.5` ran, though `x` is printed with `E`, a `u64`.
  With an `i64` it is an error. The new rule would also have made `!` of a slice of `x` wrong there.
- `@` on integers stopped where a partial sum left `i128`, though the final sum fits, as in
  `[lo, lo, hi, hi, 1, 1] @ [lo, lo, lo, lo, lo, lo]`, which is 0 (`lo` and `hi` are the ends of `i64`).

## 2. The owner's rule of 2026-12-25 (decision 313)

The value alone decides. A weak integer is an `i64` if that holds it, otherwise a `u64`. A weak tensor
is a `u64` only if an element needs it.

- `!`, `<<` and `>>` use the operand's type by that rule. For a shift that is the left operand.
- `-`, `abs`, `sum`, `max`, `min` and `@` on weak integers alone compute exactly, and the result must
  fit one of the two types.
- Writing into a weak tensor uses the tensor's type by the rule, before the write.
- `[…]` stays as it is: weak items alone give an `i64` tensor, and a larger item is an error.

## 3. What Changes

| File | Change |
|---|---|
| `crates/efe_interp/src/ops.rs` | `int_type` says which type a weak integer has by the rule; `!`, `<<`, `>>` use it. `weak_ints` stores what weak integers give and words the error; `-`, `!`, the shifts and `@` use it too. `@` counts what leaves `i128`. |
| `crates/efe_interp/src/builtins.rs` | `abs`, `sum`, `max` and `min` use `weak_ints`. |
| `crates/efe_interp/src/interp.rs` | `index_set` gives a weak tensor its type by the rule before it converts the value. |
| `crates/efe_interp/src/misfits.rs` | Answers from the tensor's index whether an element needs a `u64`, so a write doesn't read the whole tensor. |
| `crates/efe_interp/src/value.rs` | `settled` gives an integer above `i64` the type `u64`, where it stayed untyped. |
| `crates/efe_check/src/typed_consts.rs` | `-`, `!` and the shifts of an untyped part no longer keep the operand's type. |
| `crates/efe_interp/tests/weak_ints.rs` | New: the checker's value against the run's and against exact arithmetic. |

## 4. Implementation Approach

**The stored type says nothing.** A slice, a write, `reshape` or `zeros_like` may leave small numbers in
a `u64` tensor. That is harmless as long as nobody reads the stored type of a weak integer, so the three
places whose result depends on it ask `int_type`. A stored `i64` is always right, and only a stored
`u64` needs a look at the numbers.

**What an operator gives** goes through `weak_ints`: `i64` if that holds every element, else `u64`, else
an error.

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
- **`settled` is fixed here, not later.** It lets a value differ from its printed type, and the new rule
  would turn a right `!` into a wrong one there.

## 7. Verification

To be filled in: tests, full checks, old and new side by side, and speed.

## 8. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Constants and their values](2026-12-18-g1e-path-liveness-and-constants.md), decisions 136 and 137
- [Large integers](2026-12-24-large-integers.md), decision 268 and the order of conversions

# The hint for a power past 128 bits

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/power-hint`, from `main` at `593b7d5`
- **Scope:** `wider_hint` in `crates/efe_interp/src/ops.rs`, and its test

## 1. Problem / Motivation

`10_i8 ** 40` stopped with the hint "convert to a wider type first, as in `i64(x)`". No integer type holds 10^40, so the
advice leads to the next error. [`backend.md`](../self-hosting/backend.md) has the right rule: "Neither holds it" gives "no
integer type holds it …". `10_i16 ** 20`, which fits in 128 bits, already followed it.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/ops.rs` | `wider_hint` takes an unknown result as one that no type holds |
| `crates/efe_interp/tests/errors.rs` | New test `a_power_past_128_bits_fits_no_integer_type` |

## 3. Implementation Approach

`wider_hint` gets the exact result, or `None` if 128 bits don't hold it. Its test for "this type holds the result" was
`is_none_or`, so `None` counted as held. The branches for `u64` and `i64` excluded `None` themselves, and the first one, for
types below 64 bits, didn't. Now the test is `is_some_and`, and the two exclusions are gone, because it covers them. For a
known result both say the same, so its hint can't change.

## 4. Mathematical / Statistical Details

A signed 128-bit number holds -2^127 to 2^127 - 1, and every integer type of Efe lies within that. So a result outside it fits
no type. An `i4` can't get there: its largest result in size is (-8)^7.

## 5. Design Decisions

- **The checker stays as it is.** It computes constants only for the patterns of a `match`, and says
  `` `N` can't be used in this pattern because `10 ** 40` overflows `i8` ``, without a hint. All other constants are computed
  while the program runs, and get the new hint.
- **No rule changes.** `backend.md` had the right one, so this brings the interpreter to it.

## 6. Verification

```text
cargo test -p efe_interp --test errors a_power_past
```

- The test has a power past 128 bits for each integer type but `i4`, with a negative base for the signed ones, and an exponent
  above 2^32 - 1. Beside them stand results of the other two hints. On `main` it fails at `10_i8 ** 40`.
- **The program before and after,** on 1,942 small programs: powers in all nine types, with bases at both limits and exponents
  up to 2^32, and `+`, `-` and `*` at the limits. 385 change, and each only in this hint: `i8` 65, `i16` 84, `i32` 92, `u8` 44, `u16`
  48, `u32` 52. These are all the powers past 128 bits in types below 64 bits. The other 1,557 give the same output, errors and
  status, and each hint agrees with the exact result computed in Python.

**Not covered:** the grid ran by hand on Windows, and isn't in the repository.

## 7. Related Docs

- [What the backend's increment 2 needs](../self-hosting/backend.md#what-increment-2-needs), with the rule for the three hints

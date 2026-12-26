# Shift counts from 2^63 on

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/shift-counts`, from `main` at `dcc7066`
- **Scope:** the checker's rule for known shift counts, its test, and three documents

## 1. Problem / Motivation

`x << 64` with an `i64` `x` is an error while checking. `x << 9223372036854775808` passed the check, and stopped only when the
program ran. The same held for every literal count from 2^63 to 2^64 - 1, for `<<` and `>>`, and for every integer type.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/ops.rs` | `literal_count` reads a count from its literal if no `i64` holds it |
| `crates/efe_check/src/checker.rs` | A known count is kept as an `i128` |
| `crates/efe_check/tests/bits.rs` | Counts around 2^63 and 2^64 in the test of known shift counts |
| `docs/self-hosting/backend.md` | The first two steps of increment 2 no longer say that the SSE instructions are in review |
| `memory/MEMORY.md` | Decision 352, version 0.1.0, and the next action |
| `docs/self-hosting/compiler.md`, `docs/self-hosting/pre-freeze.md` | Release packaging is back, and the next action |

## 3. Implementation Approach

The checker keeps the value of a known integer as an `i64`, so it knew nothing about a count that needs a `u64`. Now
`bitwise` asks `literal_count` when that value is missing. It takes a literal, with any parentheses and minus signs around it,
and returns its value if it lies in -2^63 to 2^64 - 1. The message and its place come from the same code as before.

-2^63 had the same cause, because its digits alone are 2^63. So `x << -9223372036854775808` is now an error while checking too.

## 4. Mathematical / Statistical Details

The widest integer type has 64 bits, so every count from 64 on is out of range, whatever the left side's type is.

## 5. Design Decisions

- **Only literals.** Keeping all known integers as `i128` would also change how sizes and constants are computed. These counts
  still stop when the program runs: a sum such as `9223372036854775807 + 1`, a name that holds such a number, and a count
  inside a tensor.
- **No wrapping shifts.** Efe has `wrapping_add`, `wrapping_sub` and `wrapping_mul`, and none of them has a count.
- **Two errors for one literal** can happen, as in `x << 9223372036854775808_i64`: it doesn't fit its own type, and it is out of
  range as a count. `x << 300_u8` already did the same.

## 6. Verification

```text
cargo test -p efe_check --test bits
```

The test has nine integer types, both operators and eight spellings of a count, with the message and the place of each.
18446744073709551616 and -9223372036854775809 still get only the error that no integer type holds them.

**Not covered:** the counts that section 5 names.

## 7. Related Docs

- [What the backend's increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)
- [The order for version 0.1.0](../self-hosting/compiler.md#version-010)

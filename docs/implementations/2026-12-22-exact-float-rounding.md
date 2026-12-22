# Exact float rounding

- **Date:** 2026-12-22
- **Status:** planned
- **Scope:** `crates/efe_check` (the routine, the range check),
  `crates/efe_interp` (literals, `parse_<type>`, tests of linear time)

## 1. Problem / Motivation

A typed `f16`, `bf16`, `f8e4m3` or `f8e5m2` constant is rounded twice, from
its decimal to `f64` and then to its type, while `docs/ir/efe-ir-1.md` says
once (decisions 246 and 247). On `b6650ec`:

| Program | Prints | Rounded once |
|---|---|---|
| `let x: bf16 = 1.003906250000000000000000000001;` | `1.0` | 1.0078125 |
| `parse_bf16("1.003906250000000000000000000001")` | `1.0` | 1.0078125 |
| `let x: f16 = 65519.99999999999999999999999;` | "beyond the finite range of `f16`" | 65504 |

This is PR 4a of [the pre-freeze plan](../self-hosting/pre-freeze.md). It
changes no IR text.

Two tests also failed on a busy machine while PR 4 was being checked, because
they compare wall times: `every_shape_takes_linear_time` and
`a_weak_list_converts_once_for_a_loop_of_calls`.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/decimal.rs` | New: the routine. |
| `crates/efe_check/src/checker.rs`, `consts.rs` | The range check of literals and constants' values use it. |
| `crates/efe_interp/src/interp.rs`, `parse.rs` | Literals and `parse_<type>` use it. |
| `crates/efe_interp/tests/allocations.rs` | New: the tests that count allocated bytes. |

## 3. Implementation Approach

The routine lives in `efe_check`, as the text-offset rules shared by the
checker and the interpreter do (`efe_check::text`), so the frozen lexer stays
as it is.

1. **Tests of linear time,** as a commit of its own.
2. **The routine,** with its own tests.
3. **Its users:** the checker's range check, the interpreter's literals and
   `parse_<type>`. The checker's midpoint table stays for decision 137, which
   converts an `f64` value.
4. **Measurements,** then the documents.

## 4. Mathematical / Statistical Details

A format has `m` mantissa bits and bias `b`. Its smallest normal exponent is
`1 - b`. The text is a sign and an exact value `D × 10^q`, with `D` an
integer.

1. **Digits.** Leading zeros are skipped and trailing zeros dropped. Every
   value the format holds, and every midpoint between two of them, is a
   multiple of `2^-(b + m)`, or an integer below `2^(b + 2)`. So its
   significant digits are at most `L = 7(b + m)/10 + (m + 2)/3 + 2` or
   `(b + 2)/3 + 2`, whichever is larger. `L` digits are kept. If a later one
   is nonzero, the value lies strictly between two neighbours of `L` digits
   with no midpoint between them, so one sticky flag says all that rounding
   needs.
2. **Exponent.** With `p` the place of the first digit, the value is in
   `[10^(p-1), 10^p)`. Since `10 > 2^3`, it overflows when
   `3(p - 1) >= b + 1`, and for `p <= 0` it is below half the smallest
   subnormal when `3p <= -(b + m)`. Neither needs a big integer, and what is
   left has a bounded exponent.
3. **Quotient.** The first 64 bits `X` of the value, the exponent `e` of its
   first bit, and whether anything nonzero follows. On the short path, `D`
   has at most 19 digits and `|q| <= 19`, so `D × 10^q` or
   `(D << s) / 10^-q` fits in 128 bits. Otherwise a long division in big
   integers gives the same 64 bits.
4. **Rounding.** The format keeps `m + 1` bits, fewer for a subnormal. The
   dropped bits and the sticky flag are compared with one half: above rounds
   up, below down, exactly half to the even code. The code is
   `((max(e, 1 - b) + b - 1) << m) + kept`, where a carry raises the
   exponent by itself. A code past the largest finite one overflows.

## 5. Design Decisions

The owner's answers of 22 December 2026, as numbered in `memory/MEMORY.md`:

257. **`parse_<type>` rounds once too, and its work is bounded.** `parse_f16`,
     `parse_bf16`, `parse_f8e4m3` and `parse_f8e5m2` use the routine of
     decision 246, so text and literals read the same. Because they read
     outside text:
     - overflow and underflow are decided from the decimal exponent before
       any big integer is built, and the exponent saturates while it is read;
     - only as many significant digits are kept as the type can need, plus a
       sticky flag for any nonzero digit after them. Leading and trailing
       zeros don't defeat this.
     - Tests: `1e1000000000`, `1e-1000000000`, `0e1000000000`, a million
       digits, `0.` with a million zeros and a digit, a halfway case decided
       only by its last, very distant digit, and negative zero.
258. **One integer-only routine with a short path.** When the digits and the
     power of ten fit, the routine divides in 128-bit integers, otherwise in
     big integers. Both end in the same rounding step. Tests force both paths
     on the same inputs, the exact boundary where the short path stops
     included, and compare `f32` and `f64` with Rust's parse on random inputs
     from a recorded seed. Loop and training costs are reported before and
     after. If a common literal such as `0.1` or `1e-5` gets clearly slower,
     the owner hears of it before the push.
259. **Tests of linear time count allocated bytes, not seconds.** Decision
     208's exception grows by one test binary with its own counting
     allocator. It counts per thread, because tests in one binary run in
     parallel, and counts `realloc` as well as `alloc`. Library crates keep
     `#![forbid(unsafe_code)]`.
260. **A test that guards against scanning counts comparisons.** A scan
     allocates nothing, so allocated bytes can't see it. The loop test in
     `members.rs` counts the type comparisons the check makes, through a
     counter that isn't public, and so does any other test of this kind.
     - Every converted test is shown to fail with the quadratic behaviour
       it was written for put back; for `members.rs` that is an item scan.
     - The string, list and map tests of the same pattern change in the same
       commit. The map-insert overhead test and the lexer's 5-second limit
       measure something else and keep their clocks.

## 6. Verification

To be filled in as each piece passes.

## 7. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [The `efe-ir 1` specification](../ir/efe-ir-1.md), section 10
- [IR freeze candidate](2026-12-21-ir-freeze-candidate.md)

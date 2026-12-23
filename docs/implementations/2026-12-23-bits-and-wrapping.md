# Float bits and wrapping arithmetic

- **Date:** 2026-12-23
- **Status:** in progress
- **Scope:** `std/prelude.efe`, `crates/efe_resolve`, `crates/efe_check`,
  `crates/efe_ir`, `crates/efe_interp`, `docs/ir/efe-ir-1.md`

This PR came out of planning PR 5 of [the pre-freeze plan](../self-hosting/pre-freeze.md).
It adds built-ins, so it has to merge before `efe-ir 1` freezes.

## 1. Problem / Motivation

The runtime will be written in Efe. Three things it needs couldn't be written
cleanly:

- **Wrapping multiplication.** The random generator (SplitMix64 and xoshiro256**)
  and the map's FNV-1a hash multiply modulo 2^64. Efe's `*` stops at an overflow.
- **The bits of a float**, for the constants in an executable and for `exp` and
  `log`. A loop of halvings finds them, but loses the sign of `-0.0`.
- **A signed integer's bits as an unsigned one.** `u64(-5)` is an error, and going
  through 32-bit halves takes six operations.

## 5. Design Decisions

284. **Float bits and wrapping arithmetic join `efe-ir 1`, in a PR of their
     own before the freeze.** The runtime will be written in Efe, and `rng.rs`
     and `map.rs` need wrapping 64-bit multiplication. The operations that
     compile-time autodiff may need (summing down to another tensor's shape,
     adding at repeated indices, choosing by a mask) wait for the autodiff
     stage: no design says yet which ones the pass uses, and a guess frozen now
     would stay. They then bring `efe-ir 2`. (Decisions 274 to 283 are on PR 5's
     branch, which is rebased after this PR.)
285. **Names.** `to_bits(x)`, and one function per type to go back, such as
     `f32_from_bits(b)`, because 16 bits can be an `f16` or a `bf16`. The IR has
     one `from_bits`, which takes its type from the line as `parse` does.
     Wrapping is `wrapping_add`, `wrapping_sub` and `wrapping_mul`, for every
     integer type, modulo 2^width.
286. **`to_bits` takes signed integers too**, `i8` to `i64`, and gives the
     unsigned integer of the same width. `i8_from_bits` to `i64_from_bits` go
     back. An unsigned integer is returned unchanged, so generic code can call
     it on any type that has an unsigned type of its width. `i4` and `bool` are
     errors. Where the element type is a variable or unknown, the result's
     element type is printed as unknown.
287. **A number without a type is an error in them, with no default,** since the
     width decides the answer. A literal beside a typed value takes its type and
     must fit it, as with `+`. Tensors work element by element, and wrapping
     broadcasts as `+` does.
288. **`to_bits` of a value that `grad` differentiates is a runtime error**, not
     a silent zero, because `f32_from_bits(to_bits(x))` gives `x` back. The error
     names `to_bits` and says how to avoid it.

## 7. Related Docs

- [`efe-ir 1`](../ir/efe-ir-1.md)
- [Bit operations and integer literal forms](2026-12-17-g1b-bit-operations.md),
  whose choice 8 left the signed and unsigned conversion open
- [Exact float rounding](2026-12-22-exact-float-rounding.md)

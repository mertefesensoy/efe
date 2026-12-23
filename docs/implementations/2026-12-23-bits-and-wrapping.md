# Float bits and wrapping arithmetic

- **Date:** 2026-12-23
- **Status:** merged into `main` as `c2b4fcb` (#38). Passed the owner's Linux
  review on 23 December 2026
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

## 2. What Changed

| File | Change |
|------|--------|
| `std/prelude.efe` | Ten signatures, `f16_from_bits` to `i64_from_bits`, at the end of the file so that no other function's source location moves. |
| `crates/efe_resolve/src/prelude.rs` | `to_bits`, `wrapping_add`, `wrapping_sub` and `wrapping_mul` among the built-ins the checker types by rule. |
| `crates/efe_check/src/bits.rs` | `bits_type`, the unsigned type of a number's width, and the messages the checker and the interpreter share. |
| `crates/efe_check/src/bit_calls.rs` | New: the rules of `to_bits` and the wrapping operations. |
| `crates/efe_ir/src/ir.rs` | Five built-ins: `to_bits`, `from_bits`, `wrapping_add`, `wrapping_sub`, `wrapping_mul`. |
| `crates/efe_interp/src/bits.rs` | New: the operations at run time. |
| `crates/efe_interp/src/tape.rs` | A class of its own for `to_bits`, which refuses a value on the tape. |
| `docs/ir/efe-ir-1.md` | "Bits and wrapping". |
| `crates/efe_interp/tests/efe/` | `rng.efe` and `hash.efe`: the random generator and the map's hash in Efe. |
| Tests | `float_bits.rs`, `bit_functions.rs`, unit tests in `bits.rs`, `rng.rs` and `map.rs`, the golden `bit_functions`, and new operands in three generators. |

## 3. Implementation Approach

**The checker** gives `from_bits` ordinary signatures, because the function's
name fixes both types. The other four are rules. `to_bits`' result depends on its
operand's type, and none of the four may give a number a default type. A call
whose numbers all lack a type is reported at the call, before the context could
give them one, so `let c: u8 = wrapping_add(200, 100)` is an error too.

**In the IR** they are built-ins, with no new kind of line. `from_bits` takes its
type from the line, as `parse` does.

**The interpreter** already stores the narrow floats as their patterns, so it
copies them. `f32` and `f64` go through `to_bits` and `from_bits` of the Rust
types. No path goes through another float type: `round::decode` keeps no NaN
payload, and converting an `f32` to `f64` and back makes a signalling NaN quiet.

**On the tape** `to_bits` has the class `Refused`. The tape's rule for it is an
error, raised only when the operand is on the tape that is recording.

### Two things `+` doesn't need

- **An operand must fit before it wraps.** Beside a `u8` tensor, a typed `i64`
  300 takes the tensor's type. For `+` the check of the result catches it. A
  wrapping operation has no such check and would answer 44, so it checks the
  operand. One consequence: `t + -1_i64` works on a `u8` tensor when the result
  fits, and `wrapping_add(t, -1_i64)` is an error.
- **`u64` times `u64` needs more than `i128`.** The interpreter computes integers
  in `i128`, which can't hold every such product. The product modulo 2^128 is
  enough, since 2^w divides it.

### Does anything need the bits of a followed value?

Checked before making it an error. Nothing does:

| Where | Why not |
|---|---|
| `exp`, `log` and the other functions in the runtime | They are the IR's own ops with their own gradient rules, on the tape and in the planned autodiff pass. Their bodies are never differentiated. |
| The prelude's functions with bodies | None takes a float by itself or computes with one. |
| The random generator | It works on integers. `f32_from_bits` of a draw is a new float. |
| The map's hash | A float is never part of a key (decision 163). |
| Printing and `str` of a followed value | They are ops, whose implementation reads the value. |
| The executable writer | It handles constants, with no gradient around. |

## 4. Mathematical Details

For a type of width `w`, let `r` be the exact sum, difference or product. The
result is the one value `v` of the type with `v = r` modulo `2^w`: `0 <= v < 2^w`
for an unsigned type, `-2^(w-1) <= v < 2^(w-1)` for a signed one. The
interpreter takes the low `w` bits of `r` modulo `2^128` and, for a signed type,
subtracts `2^w` when the highest of them is set. `i4` has `w = 4`.

A narrow float's value for the tests comes from its definition alone. With sign
`s`, exponent field `E` of `e` bits, mantissa field `M` of `m` bits and
`bias = 2^(e-1) - 1`, it is `(-1)^s * M * 2^(1 - bias - m)` for `E = 0` and
`(-1)^s * (2^m + M) * 2^(E - bias - m)` otherwise. The highest `E` holds the
infinities and NaNs, except in `f8e4m3`, whose only NaNs have every bit of `E`
and `M` set.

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
289. **A `let mut` variable has a type, so it is never "a number without a
     type"** (corrects an example of decision 287). The question card for
     decision 287 gave `let mut h = 5; wrapping_mul(h, 3)` as an error. That was
     wrong: `h` is an `i64` slot, so the call runs as `i64`, in typed and
     untyped code alike. What has no type is a literal, `let a = 5`, `len(x)`
     and a size such as `N`.
290. **`to_bits` refuses every float the gradient function was given**, and what
     is computed from them, whether or not it is the target of the `grad` (makes
     decision 288 exact). It is what the tape records, and a backend can follow
     it without looking ahead to `wrt:`.
291. **An operand must fit the type it takes before it wraps**, a typed number
     beside a tensor too. This differs from `+`, which checks only its result:
     on a `u8` tensor `[200, 1]`, `t + -1_i64` is `[199, 0]`, and
     `wrapping_add(t, -1_i64)` is an error. Without it, 300 would become 44.
292. **The moved-field bug gets a PR of its own**, after this one and before the
     freeze commit. The rule to prove is that moving a value never changes a
     program's result or its errors. The [pre-freeze plan](../self-hosting/pre-freeze.md) lists what the
     PR covers.

## 6. Verification

```powershell
cargo test --workspace
cargo test --release -p efe_interp --test float_bits
cargo test -p efe_interp --lib efe_version
$env:EFE_BOUNDARYFUZZ = "50000"; cargo test --release -p efe_interp --test boundaryfuzz bit_functions -- --nocapture
```

### What the tests cover

| Claim | Test |
|---|---|
| Every pattern of the 8- and 16-bit floats goes both ways, with the value the format defines | `every_narrow_pattern_goes_both_ways_with_its_value`, and at storage level `each_direction_keeps_the_stored_pattern` |
| Patterns survive variables, `if`, calls (typed, generic, untyped), lists, tensors (indexed, written, reshaped, transposed, expanded), struct fields, layers, enum fields and maps | `narrow_patterns_survive_every_place` and `wide_patterns_survive_every_place` |
| Wrapping, all pairs of `i4`, `i8` and `u8`, as scalars and broadcast | `wrapping_is_exhaustive_for_i4_i8_and_u8` |
| Wrapping against Rust for the wider types: 60 values each, all pairs | `wrapping_matches_rust_for_the_wider_types` |
| SplitMix64, xoshiro256** and Lemire's draw: 40 seeds, 25 outputs of each kind | `rng::tests::the_efe_version_gives_the_same_draws` |
| The map's hash: 462 keys (integers with negatives, `u64`, `bool`, `str`, enums, structs, lists) | `map::tests::the_efe_version_gives_the_same_hash` |
| Untyped code refuses what typed code refuses, and prints the same otherwise | `bit_functions_agree_between_typed_and_untyped_code` |
| What a gradient follows, as the specification lists it | `what_a_gradient_follows`, `an_inner_gradient_function_does_not_end_the_following` and `the_specification_lists_the_zero_gradients` |
| Globals keep a signalling NaN of each float type | `patterns_survive_globals` |

For the 16-bit types, a debug run takes every zero, subnormal, infinity and NaN
through every place, and one normal value in 13. A release run takes all 65,536.
CI runs this test in debug only, so the full set has run on Windows only.
The random patterns of `f32` and `f64` use the seed `0x5EED_2026_1223`.

### Mistakes put back

Each of these was put into the code alone, and the tests failed:

| Mistake | Tests that failed |
|---|---|
| `from_bits` of an `f32` through f64 | `each_direction_keeps_the_stored_pattern`, `wide_patterns_survive_every_place` |
| `to_bits` of an `f32` tensor through f64 | `each_direction_keeps_the_stored_pattern`, `wide_patterns_survive_every_place` |
| `f16` patterns through decode and encode | `each_direction_keeps_the_stored_pattern`, `every_narrow_pattern_goes_both_ways_with_its_value`, `narrow_patterns_survive_every_place`, `places_notice_a_changed_pattern` |
| `f16` patterns with their bytes swapped, `bf16` left alone | `each_direction_keeps_the_stored_pattern`, `every_narrow_pattern_goes_both_ways_with_its_value`, `known_patterns`, `narrow_patterns_survive_every_place`, `places_notice_a_changed_pattern`, `untyped_code_uses_the_types_its_values_have` |
| `i4` wraps like an `i8` | `wrapping_is_exhaustive_for_i4_i8_and_u8` |
| A signed result keeps its low bits only | `wrapping_is_exhaustive_for_i4_i8_and_u8`, `wrapping_matches_rust_for_the_wider_types` |
| An operand wraps before it fits | `bit_functions_agree_between_typed_and_untyped_code` |
| An operand wraps before it fits, right side | `bit_functions_agree_between_typed_and_untyped_code`, `what_meets_a_type_must_fit_it_before_it_wraps` |
| Two untyped numbers default to `i64` | `bit_functions_agree_between_typed_and_untyped_code`, `untyped_code_stops_where_typed_code_does_not_check` |
| `to_bits` of a followed value gives zero | `to_bits_of_a_followed_value_stops`, `what_a_gradient_follows` |
| The scalar `u64` path adds instead of subtracting | `wrapping_matches_rust_for_the_wider_types`, `the_efe_version_gives_the_same_draws` |

A detour of an `f32` through `f64` first went unnoticed. The compiler had
removed it: an optimized build turns `f64::from(x) as f32` back into `x`. With
the detour kept, the tests fail. That a debug run and a release run can differ
here is why the code never converts.

### Final checks

On Windows, with rustc 1.97.0, at `c24b12c`. What came after it changed only
tests and text, and the tests it touched ran again:

- The debug suite (1,171 passed, one ignored) and the release suite (1,172
  passed), the footprint gates, clippy, rustfmt, the documentation and a build
  on Rust 1.85.
- On fresh seeds, without a difference: 300,000 random expressions in the
  soundness mode (seeds 3452027661, 2423439403 and 4138678603), 100,000 calls of
  the bit functions, typed against untyped (2211061 and 734312725), 20,000
  routes in the soundness mode (3345396945), boundaryfuzz 60,000 (4198785745)
  and movefuzz 40,000 (3499656275). About a third of the calls of bit functions
  have an operand that doesn't compile, and are skipped.

**Not checked:** 32-bit x86, whose older floating-point registers can change a
signalling NaN when a float is moved. Efe doesn't target it. Speed wasn't
measured.

### Linux review

By the owner, on `81f409d`, with rustc 1.97.0. It found nothing to fix.

| Check | Result |
|---|---|
| Release tests | 1,174 passed |
| Soundness mode, 200,000 expressions, seed 93001 | Clean |
| Soundness mode, 50,000 sizes, seed 93002 | Clean |
| Soundness mode, boundaryfuzz 40,000, seed 93003 | Clean |
| Soundness mode, 40,000 routes, seed 93004 | Clean |
| Movefuzz, 20,000 programs, seed 93005 | Passed |
| An independent version in Python | 18,000 wrapping cases and 18,000 bit cases, none wrong. It didn't cover `bf16`, `f8e4m3` or `f8e5m2`. |
| xoshiro256** and SplitMix64 against a separate Python version | Equal after 20,000 steps |
| Instructions in a 3-step training run | 39,622,269,170, against 39,620,427,690 before: 1,841,480 more, under 0.005% |

### An older bug these tests found

The release suite of `efe_interp` was also run in the soundness mode. It isn't
clean: besides 331 findings of the two kinds the specification excepts, it
reported 95 sizes that don't fit, all of one struct in `float_bits.rs`. The
struct is fine. The cause is on `main` since PR 4, and isn't changed here. A field's last read moves it out of the
struct, and the size check of a later write then sees the struct without it:

- **A valid program stops.** With `struct Out[N] { i: In[N]; w: tensor[f32; N]; }`
  and an untyped `c`, `print(s.i.a); s.w = c;` fails with "field `i` of `Out`
  should be `In[N]`, but it is `In`".
- **A wrong size is accepted.** With `struct Pair[N] { a: tensor[f32; N]; w:
  tensor[f32; N]; }`, `print(s.a); s.w = c;` takes a `c` of size 3 beside an `a`
  of size 2, unless `s.a` is read again later.

With moves off, the first program runs and the second stops, as the
specification says. movefuzz doesn't generate structs with sizes, so it missed
this.

## 7. Related Docs

- [`efe-ir 1`](../ir/efe-ir-1.md)
- [Bit operations and integer literal forms](2026-12-17-g1b-bit-operations.md),
  whose choice 8 left the signed and unsigned conversion open
- [Exact float rounding](2026-12-22-exact-float-rounding.md)

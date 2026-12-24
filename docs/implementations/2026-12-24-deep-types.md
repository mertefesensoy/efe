# Compare types at any depth, and map values from first to last

- **Date:** 2026-12-24
- **Status:** planned, on `codex/deep-types` from `main` a24b0b4. No code is written yet.
- **Scope:** `efe_interp`, documentation. PR 4h of the [pre-freeze plan](../self-hosting/pre-freeze.md), before the freeze.

## 1. Problem / Motivation

The interpreter stops comparing types past 256 levels, and the specification has no limit. `main`
does the same. Measured with lists that are nested through `push([], …)`:

| Case | Result today |
|---|---|
| A variable of a list of `i64` takes an untyped list of `str` | Refused at 256 levels, **accepted from 257** |
| `[]` whose line writes the type | Carries nothing from 257 levels |
| `Option.None` whose line writes the type | Carries nothing from 256 levels |
| A call, and `push` | Still refuse a wrong type at 260 levels, and accept the right one |

## 2. The owner's answers of 2026-12-24, word for word

**Depth (decision 308):** "Fix the seed, with these conditions: No comparison of types may recurse
once per level. An untyped value 1,000,000 levels deep, built in a loop, then pushed and compared
with ==, takes about 1 s today. It must still work, without running out of stack or getting much
slower. Go through every place that uses either MAX_DEPTH, in carried.rs and checks.rs. Only the
text of an error may still be cut off with …. Test 255, 256, 257, 258 and 2,000 levels for
variables, [], Option.None, calls, returns, fields and push."

**`matmul` (decision 309), text only, in PR 5:** "matmul and unembed add their products to 0.0, so a
result whose products are all -0.0 is 0.0." Check it first for every float type and shape, and tell
the owner if one differs.

**Maps (decision 310):** "Change to first to last, in the same PR as the first question's fix. All
keys are still looked up first, so a missing key gives false before any value is compared. Then the
values are compared in the left map's order, each one completely before the next, also inside nested
lists, structs and maps. Correct the sentence in #40, and test both orders: one pair that differs
before one that can't be compared, and the reverse."

## 3. Implementation Approach (plan)

1. **`carried.rs`:** give `closed`, `target`, `bind_params`, `settle`, `join_at` and `static_flags` a
   work list, as `holds` has. `write` is the text of an error and keeps its limit. `size_in` has no
   limit but recurses, and is part of comparing sizes.
2. **`checks.rs`:** the same for `fit`.
3. **Without a limit, but recursive:** `compare` in `sound.rs`, and the walks over a written type:
   `names_param`, `names_size`, `names_type`, `each_size`, `subst_params`, `names_sizes`, `names_var`
   and `open_size`. The cache in `closed` is keyed by `Ty`, whose derived `Hash` and `Eq` recurse too.
4. **`holds_container` in `reads.rs`** stops at 64 nested structs, which may skip a check in the same
   way. Not tested yet.
5. **Conversion:** `convert_one` settles the carried type again at each level. Today the limit hides
   that. Without it, a deep value costs the square of its depth. Remember settled pairs by pointer
   within one conversion.
6. **Maps:** `records_equal` in `interp.rs` pushes the values in order onto a stack, so it compares
   the last first. Reverse what each map pushes, after all its keys were found.

## 4. Measurements to keep

One run each at 1,000,000 levels, three at a time on a busy machine, `main`'s code in release:

| Program | Time |
|---|---|
| `l = [l]`, then `push` and `==` | 3.8 s |
| `push([], l)`, then `push` and `==` twice | 5.1 s |
| Untyped numbers, then a `u8` list pushed after them | 4.3 s |
| A `u8` list, then untyped numbers pushed after it | **More than 50 s, today** |
| Empty lists beside full ones | 4.4 s |
| Sizes that differ | 4.7 s |
| A call that binds `T` twice | 4.1 s |
| An untyped value at a typed parameter | 2.1 s |
| Enums | 5.6 s |
| Maps | 11.8 s |
| Generic structs, 1,000 and 10,000 levels only | 1.5 s and **47 s, today** |

The owner's figure of about 1 s is for a quiet machine. The two slow rows are older than this change.

**Reaching 2,000 levels from source.** A written type may be about 256 levels deep. One new list per
line takes 20 s to compile at 2 × 256 levels. A function that returns 100 levels,
`fn w[type T](x: T) -> list[…[T]…]`, called 20 times, takes 11 s to check and 25 s to run. Returning
200 levels from an untyped builder should be faster, but wasn't tried.

## 5. Verification (to do)

The owner's list above, with the soundness mode; both orders of maps; every row of the table again on
a quiet machine, against `main`; full suites, fuzzers with new seeds, Clippy, docs and Rust 1.85. No
golden may change.

Probes and their scripts are in `efe-integers-evidence/deep` (`mil.py`, `prof.py`) and
`efe-integers-evidence/f` (`p22.py`, `p27.py` to `p29.py`), beside the repository.

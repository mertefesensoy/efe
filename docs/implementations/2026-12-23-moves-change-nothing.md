# Moves change nothing

- **Date:** 2026-12-23
- **Status:** in progress, not reviewed. See "Still to do" in section 6.
- **Scope:** `crates/efe_interp`

PR 4d of [the pre-freeze plan](../self-hosting/pre-freeze.md), decision 292.

## 1. Problem / Motivation

The interpreter moves a value out of its variable or field at its last use, so
that a later write needs no copy. That must never change what a program prints
or its errors. It did, in three ways, all on `main`:

1. **A check missed a field that had moved out.** With
   `struct Out[N] { a: tensor[f32; N]; b: tensor[f32; N]; }`,
   `let i = p.a; p.b = u;` accepted a `u` of size 3 beside an `a` of size 2. A
   generic struct accepted a list of another type, and a layer a wrong size.
   With a nested struct, a valid program stopped.
2. **A write inside a container didn't count as needing it.** In typed code,
   `let q = g.l; g.l[0] = 5; print(q);` crashed with an internal error when
   nothing read `g` afterwards.
3. **A read whose result nothing uses didn't count as a read.**
   `let q = l[0]; print(q); let r = l[0]; l[0] = z;` crashed the same way.

movefuzz missed all three: it had no structs with sizes, and it printed every
variable at the end, so no field was ever read for the last time.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/moves.rs` | Finds the moves whose place a later check looks at (`CHECKED`), and counts the part an op goes through as needed (`Step::Shell`). |
| `crates/efe_interp/src/value.rs` | `Value::Moved` can hold the type of the value that left. |
| `crates/efe_interp/src/interp.rs`, `interp/maps.rs`, `value/list.rs` | Leave that type behind, and check against it. |
| `crates/efe_interp/src/carried.rs` | A moved part's type and sizes count in its struct's type. |
| `crates/efe_interp/src/interp/sound.rs` | The soundness mode compares moved parts instead of skipping them. |
| `crates/efe_interp/tests/movefuzz.rs` | Generates structs and layers with sizes and type parameters, and compares the output before an error too. |
| `crates/efe_interp/tests/moves.rs` | `a_check_sees_what_moved_out`: the reduced programs. |

## 3. Implementation Approach

**The type stays behind.** The analysis runs twice when a function writes a field
that is checked against others. The second run counts those checks as reads. A
move that only the first run allows is one whose place a check still looks at.
There, the empty place keeps the value's type with its sizes, the same type a
list carries. Everywhere else nothing is kept, so a loop such as
`s.items = push(s.items, x)` does no extra work as it runs.

**One case shares the value instead.** When a write fixes a generic struct's type,
untyped numbers in its other fields convert to it, and 300 doesn't fit `u8`. A
type can't say that, only the value can. So where a check still looks at the
place, a value holding untyped numbers stays shared. A loop that takes such a
list out, writes another field of the same generic struct, and puts the list
back therefore copies it each time.

**Every op needs the part it goes through.** `g.l[0] = 5` needs the list in `g.l`,
whatever becomes of its items. The analysis now has a live path for that. It
stops the list from moving out, but not an item inside it, so
`xs[i] = push(xs[i], v)` still changes the item in place.

## 5. Design Decisions

292. **The moved-field bug gets a PR of its own**, and a moved field keeps its
     type and sizes in its place rather than a copy of the value. The rest is in
     [the plan](../self-hosting/pre-freeze.md).

Counting a check as a full read was the simpler choice. It would copy the value
in every such case, and not only for untyped numbers.

**The soundness mode hid the first bug.** Since PR 4b it skipped a struct with a
moved field, which is where the wrong size was.

## 6. Verification

```powershell
cargo test -p efe_interp --test moves --test allocations
$env:EFE_MOVEFUZZ = "8000"; cargo test --release -p efe_interp --test movefuzz -- --nocapture
```

On Windows, in release, unless it says otherwise:

- The suite of `efe_interp` passes in the soundness mode: 318 tests. The 95 sizes
  that PR 4c's record lists are gone, and what is left are the two kinds the
  specification excepts.
- `sized_structs_and_layers_run_the_same_with_moves_off`, on the final code:
  32,000 programs (seeds 2352008513, 2635666303, 1519765495 and 162697079). About
  one in five runs to the end, and the rest stop with the same error.
- The older generator: 24,000 programs (2290266287, 3120987617 and 2231636537).
- The allocation tests (debug) and the footprint gates pass.
- With a part of the fix taken out, the named test fails each time. The fuzzer
  finds the first bug without the remembered type, and the second without
  `Step::Shell`, in all four shards of 3,000. It hasn't been shown to find
  the untyped-number case.

**Still to do:**

- The full workspace suites, clippy, documentation and Rust 1.85.
- The written audit of enum payloads, lists and maps. The generator has them, but
  nobody has gone through the code place by place.
- An allocation test for a loop that writes a checked field between taking a list
  out and putting it back.
- Timing against `main`.
- A fuzzer run that finds the untyped-number case.

## 7. Related Docs

- [The pre-freeze plan](../self-hosting/pre-freeze.md)
- [Float bits and wrapping](2026-12-23-bits-and-wrapping.md), whose tests found it
- [Items and constraints](2026-12-22-items-and-constraints.md)

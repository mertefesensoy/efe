# Compare types at any depth, and map values from first to last

- **Date:** 2026-12-24
- **Status:** implemented, on `codex/deep-types`, with PR 4g (#44) merged in.
- **Scope:** `efe_interp`, documentation. PR 4h of the [pre-freeze plan](../self-hosting/pre-freeze.md), before the freeze.

## 1. Problem / Motivation

The interpreter stopped comparing types past 256 levels, and the specification has no limit. Measured
on `main` with lists that are nested through `push([], …)`:

| Case | Result on `main` |
|---|---|
| A variable of a list of `i64` takes an untyped list of `str` | Refused at 256 levels, **accepted from 257** |
| `[]` whose line writes the type | Carries nothing from 257 levels |
| `Option.None` whose line writes the type | Carries nothing from 256 levels |
| A call, and `push` | Still refuse a wrong type at 260 levels, and accept the right one |
| A size that a list carries, inside structs that hold each other | Compared through 65 structs, **ignored from 66** |

The last row had a limit of its own, of 64, in `holds_container`.

The values of two maps compared from the last to the first, while lists and structs compare from
first to last. It shows where one pair of values differs and another can't be compared: the order
decides between `false` and an error.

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

## 3. What Changed

| File | Change |
|---|---|
| `crates/efe_interp/src/carried.rs` | Building, binding, joining and settling a type, and the walks over one, use work lists and have no depth limit. `Pairs` and `parts` are the shared walks. A closed type is found by its parts instead of by its written form. `Settled` remembers what one conversion has settled. |
| `crates/efe_interp/src/interp/checks.rs` | `fit` uses `Pairs`, without a limit. One `Settled` for each conversion. |
| `crates/efe_interp/src/interp/sound.rs` | The soundness mode compares with `Pairs`. |
| `crates/efe_interp/src/interp.rs` | The values of two maps compare from first to last. `each_size`, `names_type` and `names_size` use `parts`. |
| `crates/efe_interp/src/interp/reads.rs` | `holds_container` looks through any number of structs, each once. `names_sizes` and `names_var` use `parts`. |
| `crates/efe_interp/src/interp/sites.rs` | A typed `push` compares two shared nodes by address instead of two written types, and a typed lookup walks both types. `open_size` uses `parts`. |
| `crates/efe_interp/src/misfits.rs` | The way to a number that not every type holds is a chain that the levels of a value share (`Route`), where each level kept a copy. |
| `crates/efe_interp/src/work.rs` | A conversion's steps are counted, and a test holds its cost per level. |
| `crates/efe_interp/tests/deep.rs` | New: depths, nested structs and million-level values. |
| `crates/efe_interp/tests/allocations.rs` | A number deep in a value takes memory in proportion to the depth. |
| `crates/efe_interp/tests/maps.rs` | The order in which two maps compare. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The order of maps, decisions 308 and 310, two TODOs, and the next action. |

## 4. Implementation Approach

1. **Walks.** `Pairs` holds the pairs of a written type and a carried one that are still to compare,
   in the order the recursion had. It hands out the first part of a type without storing it, so a
   type that is only deep allocates nothing. `parts` does the same for one written type.
2. **Building a type** needs its parts first, so `join`, `settle` and `target` keep a second list of
   the parts that are done. Lists around a type are counted instead, since they are the usual case.
3. **One node for each closed type.** The table was keyed by the written type, whose derived hash and
   equality recurse. It is now keyed by the declaration, the sizes and the addresses of the parts'
   nodes, which are themselves in the table. Two closed types are one node exactly when they are equal.
4. **Conversion.** A value settles its carried type at each of its levels, and each is a part of the
   one above. The limit of 256 hid that this costs the square of the depth. One conversion now
   remembers what it has settled, by address, from the first type more than 64 levels deep. It keeps
   those nodes, so an address can't be used again meanwhile.
5. **Maps.** `==` keeps the pairs still to compare on a stack. A map looks up all its keys, and then
   reverses the pairs it added, so the first is on top.

6. **Numbers that not every type holds.** A check that looks at an untyped 300 later keeps the way to
   it: a step for each level. Each level of the value kept a copy of that way. It now adds one step in
   front and shares the rest. The ways compare and drop without recursion.

Only `write`, which makes the text of an error, still stops at a depth: 16 levels, then `…`.

## 5. Mathematical Details

Let a value be *d* levels deep. Converting it visits each level once and settles the type found
there. A type of *k* levels takes *k* steps to settle, so without a memory the total is
1 + 2 + … + *d* = *d*(*d* + 1)/2. Level *k*'s type is a part of level *k* + 1's, so with it each type
is settled once and the total is proportional to *d*. `work.rs` counts the steps: 500 levels against
2,000 give a ratio of 4.00 both for untyped numbers after typed ones and the other way round.

The ways to a number add up the same: copies take 1 + 2 + … + *d* steps, and shared ones *d*. Four times
the depth now allocates 3.8 to 4.0 times the bytes, against 11.9 with copies.

## 6. Design Decisions

- **No larger limit, and none in the specification.** The owner chose a fix over a sentence, because
  the places stopped at different depths and every backend would have had to copy that.
- **Lists around a type are counted.** A first version kept a work list for them too, and converting
  short untyped lists took about 17 % more CPU cycles than on `main`. Counting them removed that.
- **The memory starts at 64 levels.** Below that, settling a type again is a few steps, so a
  conversion of ordinary values keeps no table. The number itself wasn't tuned.
- **What still recurses.** A written type's own copy, equality and drop, which Rust derives. The
  interpreter compares no written types with them any more. The checker does, and compiling limits
  how deep those get. Its time grows with about the cube of the depth: a program with one type of
  1,000 levels takes about 1 s to check and one of 2,000 about 7 s, and lowering doubles that. `main`
  has the same checker. This is a TODO.
- **A typed lookup in a map** skips its check where the static types of the key and of the map's
  keys are one (PR 4g). That compared them with `==`, which recurses, and had the limit of 256 too.
  `one_known_key` walks both types at once instead. Comparing nodes, as for `push`, wouldn't do: a
  key type that names a type parameter has none.
- **Shared ways, because deep lookups now need them.** On `main` a lookup by a typed key in a map with
  an untyped 300 stops comparing at 256 levels and says `false`. Comparing further reaches the check
  of that number, whose copies took 1 GB at 8,000 levels and would have taken terabytes at a million.
  The first version of this PR did that. Its tests used the number 1, which every type holds. Moving
  an item out of an untyped list has the same cost on `main`: 258 MB at 4,000 levels, and 13 MB here.
- **A key that holds one value twice at each level** takes twice the time for each level to hash, 1 s at
  24 levels. `main` does the same. This is a TODO.
- **Reading a generic struct's type** also recurses, since a struct doesn't carry its type: it comes
  from its fields, each time. It compares nothing, and `main` does the same. 10,000 structs in each
  other take about 40 s, so depth costs time long before it costs stack. This is a TODO.

## 7. Verification

`cargo test --release -p efe_interp --test deep --test maps` runs the owner's list:

- **255, 256, 257, 258 and 2,000 levels**, for lists and for `Option`: 7 kinds of list and 5 of
  `Option` in 9 and 5 places. The places are a variable, a call, a return, a new struct, a field that
  is written, `push` on typed and on untyped lists, an enum, and a lookup in a map with such keys. The
  kinds are the right type, a wrong item type, a wrong depth, untyped numbers, and `[]` and
  `Option.None` whose line writes the right type, a wrong one or none. Each case runs normally, with moves off and in the soundness mode, and
  all three must agree.
- **70 structs in each other**, with a list whose size is wrong at the bottom.
- **A million levels** (200,000 in debug builds): two values pushed together and compared with `==`,
  typed after untyped and the reverse, empty beside full, two sizes, a call, a return, a struct, two
  lookups in a map, and a wrong type at the bottom, which is refused.
- **Memory:** a lookup, and a write after a move, with 300 at the bottom of lists, options, and structs
  in lists. They run at 250 and 1,000 levels, so that a copy at each level shows without filling the
  memory.
- **Maps:** a pair that differs before one that can't be compared, and the reverse; the same inside a
  list, a struct and another map; with the right map in another order; and a missing key, which gives
  `false` before any value is compared.

**How the deep types get into the tests.** The checker takes seconds for a type of 2,000 levels, and
CI runs the suite in debug. So the tests lower a small program with types of three lists and put more
lists around their items in the lowered module. One test compares that with what the checker gives for
types of 40 levels, for all 88 programs, line by line but for the positions, and verifies the module.
It fails if the deepening leaves out enum arguments, return types or variables. Another test runs from
the source at 257 levels. The whole file takes 6 s in debug, and 14 s beside the other tests. A first
version wrote the types in the source, and took minutes there.

With `main`'s code the tests of depths, of nested structs and of the order of maps fail. The one that
compares the lowered modules passes, since it tests only the tests.

**Checks**, Windows 11, rustc 1.95.0:

- With PR 4g merged in, 1,239 debug and 1,240 release tests pass, and no golden changed.
- One older test, `typed_inserts_cost_what_inserts_cost`, failed twice while all checks ran at once.
  It compares two times and allows 10 % and 30 ms: 748 ms against 641 in debug, and 710 ms against 615
  in release. Alone it passes, three times of three in release. A million such inserts take the same
  CPU cycles as with PR 4g's code: ratios of 1.05 and 0.90 in two sets of 15 pairs, 1.03 and 1.01 for
  a copy of the same program, and 0.82 Gcycles for the fastest run of each. So it was the load.
- New fuzzer seeds, with no finding: 6,000 programs of movefuzz (100801), 10,000 of boundaryfuzz
  (100802), 3,000 routes (100803), 20,000 of soundness (100804 and 100805) and 1,000 of orderfuzz
  (100806), and as many in each of two earlier rounds (100501 to 100506, 100701 to 100706). The map tests also pass in the soundness mode.
- Clippy, formatting and the docs are clean, and it builds on Rust 1.85. That version reports an
  unused variable, on `main` too.

**A million levels**, on a quiet machine, in turns, medians of 3 to 7 runs:

| Program | `main` | Here |
|---|---:|---:|
| Two lists built with `push`, pushed together, and `==` twice | 1.61 s | 1.59 s |
| The same built with `[l]`, and `==` once | 1.04 s | 1.14 s |
| A wrong type at the bottom, refused | 1.28 s | 1.28 s |
| A call that binds `T` twice | 1.43 s | 1.30 s |
| Empty at the bottom, then full | 1.27 s | 1.40 s |
| Two sizes at the bottom | 1.27 s | 1.49 s |
| Untyped numbers, then typed ones | 1.26 s | 2.37 s |
| Typed numbers, then untyped ones (one run) | over 20 s | 3.25 s |

The seventh row does more than before: `main` stopped giving the numbers' lists a type at 256 levels.
In the eighth, `main` took the square of the depth.

**With 300 at the bottom**, a million levels, one run each: a lookup in lists took 3.9 s and 1.4 GB, one
in options 3.3 s and 0.8 GB, and a write after a move 4.7 s and 1.7 GB. All three stop with "300, and
`u8` holds only 0 to 255". At 60,000 levels, ten operations on lists, options and maps each took under
0.6 s and 150 MB.

**Lookups with other keys**, a million levels, one run each: from 1.3 s to 3.5 s, and 4.7 s for two
comparisons of maps.

**Ordinary code**, in CPU cycles against `main`, 9 pairs of runs each: 1.01 (converting), 0.75
(nested lists), 1.03 (structs), 1.00 (generic code) and 1.01 (`push`), with `main` against a copy of
itself at 0.93 to 0.99. Comparing maps gave 1.13 there, and 0.97 and 1.04 in two more sets of 13
pairs, with the copy at 0.99 and 1.03. So these show no slowdown, but couldn't show one below about
5 %.

Short values that keep the way to a 300, in lookups and moves, take the same cycles with shared ways as
with copies: 0.98 in 11 pairs, and 1.02 for a copy of the same program.

**Not covered.** Linux and macOS outside CI.

## 8. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Moves change nothing](2026-12-23-moves-change-nothing.md), where the soundness mode and the types of moved values come from

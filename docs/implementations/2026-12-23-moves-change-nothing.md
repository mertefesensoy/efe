# Moves change nothing

- **Date:** 2026-12-23
- **Status:** implemented and merged
  ([#39](https://github.com/mertefesensoy/efe/pull/39), `5b77156`)
- **Scope:** `crates/efe_interp`

PR 4d of [the pre-freeze plan](../self-hosting/pre-freeze.md), decision 292.

## 1. Problem / Motivation

The interpreter moves a value out of its variable or field at its last use, so
that a later write needs no copy. That must never change what a program prints
or its errors. It did, in five ways, all on `main`:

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
4. **A loop's key was taken for the same item in the next pass.** In typed code,
   `for i in 0..3 { print(xs[i]); xs[2] = s; let a = xs[2]; xs[i] = f; }`
   crashed at `i = 2`: writing `xs[i]` seemed to put back what the next pass
   reads as `xs[i]`.
5. **A write to a list or map of untyped numbers missed one that had moved out.**
   With `[1, 300]`, `let r = l[1]; l[0] = 1_u8;` was accepted. The write makes
   the list a `list[u8]`, which 300 doesn't fit.

One more fault doesn't depend on moves. Converting a list that was emptied made
it forget its type, so a `list[u8]` field with nothing in it then accepted a
text beside it. The specification says that a carried type only gains.

movefuzz missed all of these. It had no structs with sizes and no untyped
numbers in containers, and it printed every variable at the end, so no field was
ever read for the last time.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/moves.rs` | Finds the moves whose place a later check looks at (`CHECKED`), counts the part an op goes through as needed (`Step::Shell`), and gives a loop's key a new item in each pass (`Step::Except`). |
| `crates/efe_interp/src/misfits.rs` | New: which untyped numbers in a value can't become which types, by the part of the type they meet, kept up to date by lists, maps and tensors. |
| `crates/efe_interp/src/value.rs`, `value/list.rs`, `value/tensor.rs`, `map.rs`, `index.rs` | `Value::Moved` can hold the type and the misfits of the value that left. A change to a list, map or tensor updates its index if it has one. |
| `crates/efe_interp/src/interp.rs`, `interp/checks.rs`, `interp/maps.rs`, `interp/sites.rs` | Leave these behind, and check and convert against them. A conversion keeps the type a container carries. |
| `crates/efe_interp/src/carried.rs` | A moved part's type and sizes count in its struct's type. `settle` gives the type after a conversion. |
| `crates/efe_interp/src/interp/sound.rs` | The soundness mode compares moved parts instead of skipping them. |
| `crates/efe_interp/src/format.rs`, `src/lib.rs` | `Value::Moved` now holds something, and the new module. |
| `crates/efe_interp/tests/movefuzz.rs` | Two new generators: structs and layers with sizes and type parameters, and untyped numbers near the types' limits. All compare the output before an error too. |
| `crates/efe_interp/tests/moves.rs`, `tests/allocations.rs`, `src/work.rs` | The reduced programs, values 100,000 deep, and loops that must stay linear, by bytes and by comparisons. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The new tests, the next step, the rules for later changes, and one rule for PR 5 to add to the specification. |
| `docs/implementations/2026-12-23-bits-and-wrapping.md`, `2026-12-22-items-and-constraints.md` | The Linux review of PR 4c. |

## 3. Implementation Approach

**The type stays behind.** The analysis runs twice when a function has a write
that is checked against other parts. The second run counts those checks as reads.
A move that only the first run allows is one whose place a check still looks at.
There, the empty place keeps the value's type with its sizes. Everywhere else
nothing is kept, so a loop such as `s.items = push(s.items, x)` does no extra
work as it runs.

**So do the numbers a check may refuse.** An untyped number takes the type it
meets, and one that doesn't fit is an error naming its place and value: "item 1
is 300, and `u8` holds only 0 to 255". The type can't say that. Keeping the
value would, but then the loop that changes it copies it in every pass. So the
place keeps the first number that each type refuses, which is all the error can
depend on.

**A list, map or tensor keeps its own index of them**, once it has been asked.
Otherwise finding them would read every number in every pass. A change only notes
the place it wrote; the next question reads the places noted. The index groups the
numbers by which types they don't fit and by which part of the type they meet,
with a sorted set of places per group, and the first of each group is what the
place keeps. The sets are blocks of up to 512 places, each with an offset, so that
removing a list's first item moves the places after it by changing one number per
block. A map also counts its removed entries, because an error numbers an entry
among those still there. A container that is never asked has no index, and pays
eight bytes for its place.

**In a struct or enum, that part is a type parameter.** The declaration says which
one: with `enum Chain[type T] { More(v: T, next: Chain[T]), End }`, every number in
a chain meets `T`, at any depth. So an enum that holds itself has as few groups as
one that doesn't. In `enum Turn[type X, type Y] { Go(a: X, next: Turn[Y, X]) }` the
two change places at each level, and the declaration says that too. An enum never
changes, so the interpreter remembers what it found in each one, in a table beside
the values: an enum's node has no room left in the 64 bytes that decision 145's
test allows. A weak reference keeps an address in it from naming a later value.
Finding the numbers uses a list of work instead of recursion, so depth costs no
stack.

**A loop's key means another item in the next pass.** A path through a key that
the loop computes becomes, for the pass before, a path through any item. A write
to `xs[i]` then takes `i` out of it, so `xs[i] = push(xs[i], v)` still moves. A
key from outside the loop stays exact.

**Every op needs the part it goes through.** `g.l[0] = 5` needs the list in `g.l`,
whatever becomes of its items. That stops the list from moving out, but not an
item inside it.

### The audit: what leaves a place, and what looks at it later

Every place in the interpreter where a value leaves the one that held it:

| Way out | What may still look at the place | Test |
|---|---|---|
| A value's last use takes it (`Moves::takes`) | Nothing: no later op names it. An error in the same op uses the value in hand. | `a_value_read_again_is_not_moved` |
| A variable's last read takes it (`LAST_READ`) | Nothing before the next write, which checks the new value only | `the_edges_of_path_liveness` |
| A field of a value (`FIELD_OUT`) | A `field_set` of another field: it reads all the others, so the field doesn't move. One of the same field doesn't look at it. | `a_check_sees_what_moved_out` (its case out of a parameter) |
| A field of a variable's struct (`PLACE_OUT`) | Sizes: a write to another field of a struct, a nested one or a layer | `a_check_sees_what_moved_out` |
| | Type arguments and `where` clauses: a write to a generic struct | `a_check_sees_what_moved_out` |
| | The conversion of untyped numbers by such a write | `a_conversion_sees_the_numbers_that_moved_out` |
| An item of a list | The conversion of the others by a write to one, the replaced item included; the checks of a struct around the list | `a_conversion_sees_the_numbers_that_moved_out` |
| A map's value, by `m[k]` or `get_or` | The same | `a_conversion_sees_the_numbers_that_moved_out` |
| An item at a key the loop computes | The next pass, under another key | `a_loop_key_names_another_item_in_the_next_pass` |
| A read inside a path, as in `s.xs[s.i]` | The rest of the path | `a_read_inside_a_path_may_take_the_variable` |
| An enum's fields, in a `match` arm | Nothing: only the last use of the enum moves them, and an enum in a variable moves as a whole | `a_matched_value_read_again_is_not_moved` |
| A list a `for` walks | Nothing moves: the loop holds the list and shares its items | `a_loop_walks_the_list_as_it_was_when_it_started` |
| Numbers inside an enum or struct that holds itself | The conversion, at any depth and through swapped parameters | `numbers_are_found_at_any_depth`, `a_parameter_is_followed_through_an_enum_that_swaps_two` |
| Parts taken inside one op: a conversion, `concat`, a new struct | Nothing: the op owns the value, and an error ends the program | `a_conversion_sees_the_numbers_that_moved_out` |

What can look at a place later: `agree_with_others` (sizes), `fields_agree` (type
arguments, and conversion), `check_bounds` (`where`), `list_add` with `retype`
and `map_add` (items), and the soundness mode. Printing, `==`, calls and returns
read the whole value, which stops any part of it from moving.

## 4. Mathematical / Statistical Details

For a value `v` with untyped numbers `x_1, x_2, …` in the order a conversion
meets them, converting `v` to a type `t` stops at the first `x_i` outside the
range of the element type that `t` gives it. Let `K(x)` be the set of number
types that can't hold `x`. Two numbers with the same `K` and the same part of `t`
are refused by the same types, so only the first of them can be the one the error
names. The groups `(part, K)` are few: `K` takes about 30 values in all, and a
declared type has a fixed number of parts, since a type parameter counts as one at
any depth.
The place therefore keeps at most one number per group, sorted by position, and
the first one that `t` refuses is the first that `v` has.

## 5. Design Decisions

292. **The moved-field bug gets a PR of its own**, and a moved field keeps its
     type and sizes in its place rather than a copy of the value. The rest is in
     [the plan](../self-hosting/pre-freeze.md).

- **The first misfit of each kind, not the smallest and largest number.** Those
  two say whether a list fits, but not which item the error names. They also
  have to be searched for again when the largest one is replaced.
- **Looking only 64 enum values deep and keeping the rest whole** was the first
  version. It copied a list of enums 100 deep in every pass: 8.0 s for 40,000 steps
  against 61 ms on `main`. Grouping by type parameter needs no limit.
- **A plain sorted set of places** renumbered every place after a removed item. A
  queue of 40,000 steps took 39.7 s against 0.2 s on `main`.
- **Counting a check as a full read** was the simpler choice. It copies the value
  in every pass of eight ordinary loops (section 6).
- **Letting go of a shared value after the last check** keeps the loop linear only
  where the list changes after the check. `let xs = push(g.items, x); g.last = y;`
  changes it before.
- **The item that a write replaces converts with the others**, as before. `l[0] =
  1_u8` with 300 in `l[0]` is still an error. No text says otherwise, and the run
  without moves is the reference.
- **The soundness mode hid the first bug.** Since PR 4b it skipped a struct with a
  moved field, which is where the wrong size was.

## 6. Verification

**Each mistake put back alone** is caught, with a random seed each time:

| Mistake put back | Found by the test | Found by movefuzz, generating |
|---|---|---|
| Nothing is left behind | `a_check_sees_what_moved_out`, `a_conversion_sees_the_numbers_that_moved_out`, `a_parameter_is_followed_through_an_enum_that_swaps_two` | sizes, untyped numbers |
| Untyped numbers leave only their type | the same three | untyped numbers |
| A write inside doesn't need its container, nor does an unused read (one line fixes both) | `a_check_sees_what_moved_out` | sizes, untyped numbers |
| A loop's key names the same item in the next pass | `a_loop_key_names_another_item_in_the_next_pass` | untyped numbers |
| A write to an item doesn't look at the others | `a_conversion_sees_the_numbers_that_moved_out` | untyped numbers |
| The type left behind stays untyped after a conversion | `a_check_sees_what_moved_out`, `a_conversion_sees_the_numbers_that_moved_out` | untyped numbers |
| A changed item isn't read again | `a_conversion_sees_the_numbers_that_moved_out`, `a_list_keeps_its_index_right` | untyped numbers |
| A pushed number isn't noted | the same two | untyped numbers |
| A type parameter keeps its place at every level | `a_parameter_is_followed_through_an_enum_that_swaps_two` | untyped numbers |
| Only the first block of places moves | `places_match_a_plain_set` | not found: its lists are too short |
| Finding the numbers recurses | `a_deep_value_takes_no_stack` | not found: its values are 80 deep |

**Time.** Median milliseconds of a whole run, `main` (`c2b4fcb`) / this branch, in
alternation, on Windows with no other build running. Each program takes untyped
numbers out of a generic struct, list or map, writes a part that is checked with
them, and puts them back:

| Program | 10,000 steps | 20,000 | 40,000 |
|---|---|---|---|
| list, changed after the check | 19 / 26 | 24 / 37 | 39 / 63 |
| list, changed before the check | 19 / 25 | 28 / 38 | 45 / 59 |
| list, check on a path not taken | 21 / 28 | 27 / 34 | 47 / 62 |
| list, `pop` | 21 / 32 | 26 / 44 | 50 / 77 |
| list, last item removed | 26 / 35 | 41 / 56 | 69 / 81 |
| list, first item removed | 30 / 41 | 74 / 107 | 209 / 264 |
| list, inserted at the front | 36 / 42 | 70 / 85 | 212 / 255 |
| list in a list | 19 / 30 | 27 / 42 | 40 / 65 |
| map | 20 / 32 | 28 / 49 | 50 / 77 |
| map, first entry removed | 41 / 58 | 67 / 88 | 125 / 164 |
| tensor | 24 / 36 | 41 / 56 | 64 / 105 |
| list in an `Option` | 27 / 38 | 37 / 51 | 59 / 82 |
| list of enums 100 deep | 22 / 30 | 33 / 46 | 45 / 79 |
| list of trees 100 deep | 42 / 50 | 67 / 83 | 120 / 152 |
| list inside an enum 100 deep | 1,175 / 1,588 | 2,339 / 3,026 | 4,456 / 6,237 |

Six pairs each, two for the last row, which was timed before the last two small
changes. Starting takes about 15 ms of each, which hides the ratio in short runs,
so two went further. The first row takes 57 / 96 for 80,000 steps and 110 / 171 for
160,000, and "last item removed" 99 / 155 and 191 / 304: linear on both. No row is
quadratic where `main` is linear. The first version, which kept the value, took
1,083, 2,879 and 11,247 ms for the first row (one run each).

Ordinary typed programs of 300,000 steps, 10 or 16 pairs: appends 189 / 185, calls
272 / 278, item writes 275 / 275, map writes 362 / 360, and untyped appends
64 / 62. **A typed field that moves past a checked write is slower: 106 / 144**,
about 0.13 µs a pass, for the type it leaves. The two training examples show no
difference (four pairs, within the noise).

**Memory.** What was found in an enum value stays while the value does, and a
dropped one's 64 bytes stay until the table is next cleared of them. A chain of
100,000 untyped links with a check at every step peaks at 54.6 MiB, and at 14.3 on
`main`. Without the check it is 14.3 and 14.2. A list of 40,000 numbers with a
check at every step peaks at 8.2 and 8.1.

**To repeat the checks:**

```powershell
cargo test --release -p efe_interp --test moves --test allocations
```

```powershell
$env:EFE_MOVEFUZZ=6000; $env:EFE_MOVEFUZZ_SEED=3206556909; cargo test --release -p efe_interp --test movefuzz -- --nocapture
```

The second runs all three generators with one seed: random programs, sizes
(`sized_structs…`) and untyped numbers (`untyped_numbers…`).

**Checks** on the final code unless noted:

- 1,190 debug and 1,191 release tests, formatting, clippy, docs and the build on
  Rust 1.85.
- movefuzz, fresh seeds: 20,000 random programs (2989544745, 3197152303), 12,000 with
  sizes (1434019339, 1827581939) and 24,000 with untyped numbers (3206556909,
  3795578245, 2353784403, 3267924635).
- At `bb6d7d4`, before two small changes for speed: movefuzz 40,000 (3225119447),
  boundaryfuzz 60,000 (3090431897), 100,000 bit calls (3552995885, 2393396067), and
  the soundness mode below.
- The soundness mode over 300,000 expressions (3240201411, 3803367545, 3933857501),
  20,000 routes (971407777) and the interpreter's whole suite finds only the two
  exceptions the specification lists. The 95 sizes it found in PR 4c are gone.

**Not checked, and limits:**

- Linux and macOS, before CI.
- Only about 1 in 13 generated programs with untyped numbers runs to its end. The
  others stop at an error, whose text and earlier output are compared.
- **Converting one of two type parameters that change places at each level** takes
  twice as long for each level, on `main` too: 5 s at 22 levels. It has nothing to do
  with moves and isn't fixed here. The generator keeps that type at most 5 deep.
- A loop that adds to a generic struct through an untyped helper function
  (`fn add(g0, x)`) is quadratic on `main` and stays so.

### Linux review

By the owner, on `67d81fe`, with rustc 1.97.0. It found nothing to fix. CI's four
jobs (Linux, Windows, macOS and Rust 1.85) passed on the same commit.

| Check | Result |
|---|---|
| Release tests | 1,190 passed |
| Footprint gates | Passed |
| Movefuzz, 20,000, seed 94001 | No findings |
| Random expressions in the soundness mode, 100,000, seed 94002 | No findings |
| Sizes in the mode, 50,000, seed 94003 | No findings |
| Boundaryfuzz, 30,000, and 30,000 calls of the bit functions in the mode, seed 94004 | No findings |
| Boundaryfuzz's routes in the mode, 30,000, seed 94005 | No findings |
| An independent generator, which compares each program with a copy where nothing can move | 185 differences in 2,500 programs on `main` (`c2b4fcb`), none in 11,500 on `67d81fe` |
| Instructions in a 3-step training run | 39,621,432,428 |

Typed loops took 5 to 12% longer on Linux with the default build. With
`codegen-units = 1` the difference is 2% or less, with about 1% more
instructions, so it comes from the code's layout. Building releases that way is an
optional TODO in `memory/MEMORY.md`.

## 7. Related Docs

- [The pre-freeze plan](../self-hosting/pre-freeze.md)
- [Float bits and wrapping](2026-12-23-bits-and-wrapping.md), whose tests found it
- [Items and constraints](2026-12-22-items-and-constraints.md)

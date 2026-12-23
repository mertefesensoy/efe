# Moves change nothing

- **Date:** 2026-12-23
- **Status:** implemented, waiting for review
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
| `crates/efe_interp/src/misfits.rs` | New: which untyped numbers in a value can't become which types, kept up to date by lists, maps and tensors. |
| `crates/efe_interp/src/value.rs`, `value/list.rs`, `value/tensor.rs`, `map.rs`, `index.rs` | `Value::Moved` can hold the type and the misfits of the value that left. A change to a list, map or tensor updates its index if it has one. |
| `crates/efe_interp/src/interp.rs`, `interp/checks.rs`, `interp/maps.rs`, `interp/sites.rs` | Leave these behind, and check and convert against them. A conversion keeps the type a container carries. |
| `crates/efe_interp/src/carried.rs` | A moved part's type and sizes count in its struct's type. `settle` gives the type after a conversion. |
| `crates/efe_interp/src/interp/sound.rs` | The soundness mode compares moved parts instead of skipping them. |
| `crates/efe_interp/tests/movefuzz.rs` | Two new generators: structs and layers with sizes and type parameters, and untyped numbers near the types' limits. All compare the output before an error too. |
| `crates/efe_interp/tests/moves.rs`, `tests/allocations.rs`, `src/work.rs` | The reduced programs, and loops that must stay linear, by bytes and by comparisons. |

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
Otherwise finding them would read every number in every pass. The index groups
the numbers by which types they don't fit and by which part of the type they
meet, with a sorted set of positions per group. A push, a write or a removal at
the end updates it in logarithmic time, and the first of each group is what the
place keeps. A map also counts its removed entries, because an error numbers an
entry among those still there. A container that is never asked has no index, and
pays eight bytes for its place.

**An enum that holds itself has a limit.** The index looks at most 64 enum values
deep, because such a value has no bound. The place keeps a deeper part whole, so
the next change to it copies (section 6).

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
| A field of a value (`FIELD_OUT`) | A `field_set` of another field: it reads all the others, so the field doesn't move. One of the same field doesn't look at it. | `the_edges_of_path_liveness` |
| A field of a variable's struct (`PLACE_OUT`) | Sizes: a write to another field of a struct, a nested one or a layer | `a_check_sees_what_moved_out` |
| | Type arguments and `where` clauses: a write to a generic struct | `a_check_sees_what_moved_out` |
| | The conversion of untyped numbers by such a write | `a_conversion_sees_the_numbers_that_moved_out` |
| An item of a list | The conversion of the others by a write to one, the replaced item included; the checks of a struct around the list | `a_conversion_sees_the_numbers_that_moved_out` |
| A map's value, by `m[k]` or `get_or` | The same | `a_conversion_sees_the_numbers_that_moved_out` |
| An item at a key the loop computes | The next pass, under another key | `a_loop_key_names_another_item_in_the_next_pass` |
| A read inside a path, as in `s.xs[s.i]` | The rest of the path | `a_read_inside_a_path_may_take_the_variable` |
| An enum's fields, in a `match` arm | Nothing: only the last use of the enum moves them, and an enum in a variable moves as a whole | `a_matched_value_read_again_is_not_moved` |
| A list a `for` walks | Nothing moves: the loop holds the list and shares its items | `every_program_runs_the_same_with_moves_off` |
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
names. The groups `(part, K)` are few: `K` takes about 30 values in all.
The place therefore keeps at most one number per group, sorted by position, and
the first one that `t` refuses is the first that `v` has.

## 5. Design Decisions

292. **The moved-field bug gets a PR of its own**, and a moved field keeps its
     type and sizes in its place rather than a copy of the value. The rest is in
     [the plan](../self-hosting/pre-freeze.md).

- **The first misfit of each kind, not the smallest and largest number.** Those
  two say whether a list fits, but not which item the error names. They also
  have to be searched for again when the largest one is replaced.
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

**Each mistake put back alone** is found by a named test and by a fuzzer, with a
random seed each time:

| Mistake put back | Found by the named test | Found by the fuzzer's generator |
|---|---|---|
| Nothing is left behind | `a_check_sees_what_moved_out`, `a_conversion_sees_the_numbers_that_moved_out` | sizes, untyped numbers |
| Untyped numbers leave only their type | the same two | untyped numbers |
| A write inside doesn't need its container | `a_check_sees_what_moved_out` | sizes, untyped numbers |
| A loop's key names the same item in the next pass | `a_loop_key_names_another_item_in_the_next_pass` | untyped numbers |
| A write to an item doesn't look at the others | `a_conversion_sees_the_numbers_that_moved_out` | untyped numbers |
| The type left behind stays untyped after a conversion | the first two | untyped numbers |
| A changed item keeps its old number in the index | `a_list_keeps_its_index_right` | untyped numbers |
| A pushed number is missing from the index | `a_list_keeps_its_index_right`, `a_conversion_sees_the_numbers_that_moved_out` | untyped numbers |

The generator of untyped numbers first missed the fourth and the seventh, and
found the sixth in one run of three. It now also writes loops by key, loops that
put a value back, and two writes beside one moved place. The older generator
finds none of the eight.

**Time.** Median milliseconds of a whole run, `main` (`c2b4fcb`) and this branch
in turn, on Windows with no other build running. Each program takes untyped
numbers out of a generic struct, list or map, writes a part that is checked with
them, and puts them back:

| Program | 10,000 steps | 20,000 | 40,000 |
|---|---|---|---|
| list, changed after the check | 23 / 26 | 36 / 41 | 47 / 63 |
| list, changed before the check | 26 / 30 | 36 / 48 | 55 / 67 |
| list, check on a path not taken | 24 / 26 | 33 / 39 | 58 / 72 |
| list, `pop` | 24 / 29 | 34 / 45 | 49 / 75 |
| map | 27 / 30 | 37 / 45 | 69 / 80 |
| map, first entry removed | 58 / 68 | 96 / 112 | 120 / 155 |
| tensor | 30 / 42 | 43 / 64 | 61 / 98 |
| list in a list | 24 / 31 | 42 / 55 | 53 / 89 |
| list of enums 10 deep | 22 / 95 | 35 / 174 | 63 / 411 |
| **list of enums 100 deep** | 25 / 619 | 28 / 1,973 | 61 / 7,964 |
| **list inside an enum 100 deep** | 1,246 / 1,873 | 2,328 / 4,189 | 5,127 / 13,168 |

Six pairs each, two for the last two rows. All are linear but those two, which
pass the limit of 64. Before the index existed, the first row took 1,083, 2,879
and 11,247 ms on this branch (one run each).

Ordinary programs of 300,000 steps, 10 or 16 pairs: typed appends 182 / 180, calls
274 / 275, untyped appends 63 / 61, item writes 280 / 290 and map writes
371 / 393. A typed field that moves past a checked write pays for the type it
leaves: 105 / 139, about 0.1 µs a pass. The training examples show no difference.

**Checks.** 1,186 debug and 1,187 release tests; formatting, clippy, docs and the
build on Rust 1.85. On this branch, fresh seeds: movefuzz 40,000 (102146631),
18,000 with sizes (59949227, 45574567, 2047702343) and 18,000 with untyped
numbers (2117204465, 3112756531, 1787742217); boundaryfuzz 60,000 (3082446487);
100,000 bit calls (3843554691, 3165020959). The soundness mode over 300,000
expressions (2935402631, 3901061147, 2226087747), 20,000 routes (523305227) and
the interpreter's whole suite finds only the two exceptions the specification
lists.

**Not checked:** Linux and macOS, before CI. Only about 1 in 12 generated
programs with untyped numbers runs to its end; the others stop at an error, whose
text and earlier output are compared. No generator makes an enum that holds
itself: `a_conversion_sees_the_numbers_that_moved_out` runs three depths.

## 7. Related Docs

- [The pre-freeze plan](../self-hosting/pre-freeze.md)
- [Float bits and wrapping](2026-12-23-bits-and-wrapping.md), whose tests found it
- [Items and constraints](2026-12-22-items-and-constraints.md)

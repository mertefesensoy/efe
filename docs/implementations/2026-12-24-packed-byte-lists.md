# Packed byte lists

- **Date:** 2026-12-24
- **Status:** implemented and checked on Windows; not reviewed on Linux yet
- **Scope:** `crates/efe_interp`, and the documents that name the memory of a `list[u8]`

Decision 223: `list[u8]` takes one byte per item in the interpreter, before Efe's own
assembler and executable writer produce binary output. "Read", "measured" and "assumed"
are used as different words here.

## 1. Problem / Motivation

A `list[u8]` keeps each byte as a whole value of 16 bytes (measured on Windows, release:
16.0 private bytes per item, against 8.0 for `list[i64]` and 1.0 for a `tensor[u8; _]`).
The assembler and the executable writer hold their output in such lists.

Only the storage may change. A program's output, its errors and its IR stay the same, with
moves on and off, apart from one error text that the owner approved (section 3, piece 1).

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-packed-byte-lists.md` | This record. |
| `crates/efe_interp/src/value/list.rs` | `u8` as the second packed type. `Items::iter` gives the items however they are stored. Unit tests hold a packed list against the same numbers kept as values. |
| `crates/efe_interp/src/interp.rs` | `==` between a packed and an unpacked list names what the program compared, and stops at a part that moved out: `leaves_equal`, split out of `records_equal`. `list_index_set` packs again after a write. |
| `crates/efe_interp/src/map.rs`, `format.rs` | The arms for bytes: a key's hash and equality, and the printed text. |
| `crates/efe_interp/src/value.rs` | `list_values_equal` compares lists stored in two ways through `Items::iter`, as `records_equal` does. |
| `crates/efe_interp/src/put_back.rs` | 32 cases with a part that moved out beside or around a packed list, with the bug of F19 brought back. |
| `crates/efe_interp/tests/lists.rs` | The changed error text, for six item types, five shapes, `==` and `!=`, on both sides. |
| `crates/efe_interp/tests/bytelists.rs` | New: small programs, and comparisons for three item types, with exact output, or the error's text, place and hint, with moves on and off. |
| `crates/efe_interp/tests/bytefuzz.rs` | New: random programs dense in byte lists, with moves on and off, and a digest to compare two builds. |
| `crates/efe_interp/tests/movefuzz.rs` | A fourth test: packed lists as parts of structs, enums, lists and maps that are read, changed and put back. |
| `crates/efe_interp/tests/allocations.rs` | Twelve ways to build, change or convert a `list[u8]`: linear with moves, quadratic without. 35 ways to come by one: a byte per item. |
| `crates/efe_interp/tests/footprint.rs` | Six ways to hold 1,000,000 bytes, each in 2,000,000 live bytes at most. |
| `README.md`, `docs/self-hosting/object.md`, `runtime.md` | The memory of a `list[u8]`. In `object.md` it's an item on costs, and no rule changes. |
| `docs/self-hosting/compiler.md`, `pre-freeze.md`, `memory/MEMORY.md` | This step is done, and decisions 335 to 337. |

## 3. Implementation Approach

A list packs by the element type it *carries* when it runs (decision 169 and the
[G3d record](2026-12-19-g3d-compact-values.md)), not by its static type. So an untyped list, a
`list[_]` or a list in generic code packs at its first typed `u8`. A weak list, whose
numbers have no type yet, stays unpacked, because each number has flags of its own.

| Piece | What | State |
|---|---|---|
| 1 | The error text of `==` between a `list[i64]` and a list of tensors, in a commit of its own | done |
| P1 | Tests that pin today's behaviour, passing on the unchanged interpreter | done |
| P2 | One path for two lists stored in different ways, still with `i64` as the only packed type | done |
| P3 | `u8` as the second packed type, and the memory limit | done |
| P4 | Fuzzers, planted faults and memory figures | done |
| | Speed against `main`, with nothing else running | done |

**Piece 1.** Since G3d, `records_equal` compares a packed list with an unpacked one through a
nested call for each item. The nested call forgets which value the program compared and
which field the list is in, so the error names the item's type instead. The comparison of
two values that hold no others moves to `leaves_equal`, which is given both.

| `==` with a list of `tensor[f32; 2]` | Before | Now, as for every other item type |
|---|---|---|
| `list[i64]` on the left | `` `==` doesn't apply to `i64`: the field of `` `` is a tensor `` | `` … to `list`: … `` |
| `list[i64]` on the right | `` … to `tensor[f32; 2]`: … `` | `` … to `list`: … `` |
| In a field `l` of `P` | `` … to `i64`: the field of `` `` is a tensor `` | `` … to `P`: its field `l` is a tensor `` |

No other error text changes, and no golden did.

**P1.** `bytelists.rs` pins single cases. A script took the expected texts from the build of
`17c4f1f`, and I read each one. Its mixed comparisons run for `u8`, `i32` and `i64`, and must
differ only in the type's name.

`bytefuzz.rs` finds what nobody thought of. It draws from 83 kinds of statement, each of which
prints its name when it ends, so the test can require that every kind ran. A quarter of the
programs get one of 44 statements that are mostly errors, in their second round. Moves on
against off can't see a fault that both share. For that, `EFE_BYTEFUZZ_DIGEST` writes a hash of
each program's output and error, and the unpacked and the packed interpreter must write the same
file. Both must come from the same base: after a rebase, the unpacked one is built again from the
rebased tests.

**P2.** Two lists stored the same way compare as slices. Any other pair goes through one
path in the first and the third of the three equalities, whose meanings differ. For map
keys it came with the merge with `main`, below. `Items::iter` lends an item that is
kept as a value and makes one from a packed number, so the path has one loop for any two forms:

| Equality | `list[u8]` against `list[i64]` |
|---|---|
| A program's `==` (`records_equal`) | An error naming both types, in their order; `true` if both are empty |
| Map keys (`key_eq`, `hash`) | Unequal, unless both are empty (decision 305) |
| The interpreter's own (`same_values`) | Unequal, unless both are empty |

**P3.** `Items` has a third form, `U8(Vec<u8>)`. The macro `packed!` makes the forms, says which
scalars go in, and packs by the carried type. `on_items!` gives a method one arm for every packed
form, so the methods of a list are written once. Only a scalar of exactly type `u8`, without flags,
goes in as a byte: `f8e4m3` is stored as a raw byte too, and an untyped 300 must be refused, not
cut to 44. Packing takes just the memory it needs.

A list can gain its type while an item is out of it, as in `xs[0] = u8(xs[0])`. With that gap it
can't pack, so `xs[i] = v` packs again once the item is back. For a list that is packed, or of
another type, that is one look at how it is stored and one at its type.

**Where `main` walks over items.** The merge with `main` (`ec6982a`) brought the rule for keys of
another type (decision 305) and the rules for a part that moved out (F19). A packed list holds only
settled numbers, and taking one out copies it, so no part of it is ever out. I read every place
that walks over the items of a list or matches on values:

| Place | Why it is right for a packed list |
|---|---|
| `map.rs`, `hash_and_moved` (the inner function of `hash`) | Its arm for bytes feeds the mark 1 and the number as 16 bytes for each item, which is what a value that is an integer feeds, of any type. So a packed key has the hash of the same list kept as values. It leaves `moved` as it is, since no item is out. |
| `map.rs`, `holds_moved` | It looks only into lists that keep values. In a packed one there is nothing to find. |
| `map.rs`, `key_eq` | Bytes against bytes compare as slices: one type, no flags. Bytes against another form go item by item through `key_eq`, so `number_eq` decides as for two values: another type is unequal, and a number without a type equals the same integer. The arms for `list[i64]` do the same. |
| `misfits.rs` (`leaves`, `found`) | They look for numbers without a type yet. A list with one isn't packed. |
| `interp/checks.rs` | Only lists without a type are converted, and `ListVal::new` or `retype` packs the result. |
| `interp.rs`, `records_equal` | It was wrong, by this work. See below. |
| `interp.rs`, indices, slices, `for`, `last`, parts that move out and back | They go through `get`, `slice`, `take` and `set`, which have an arm for packed items. |
| `interp/maps.rs`, `reads.rs`, `sites.rs`, `sound.rs`, `carried.rs` | They read the type that a list carries, not its items. |
| `value.rs`, dropping a list | Numbers hold nothing to drop. |
| `builtins.rs` and `ops.rs` (`sum`, `@`) | They take tensors, no lists. |

In `records_equal`, a list with a part that moved out, compared with a packed one, gave an ordinary
error that named the part as "a value that moved". It must stop with the internal error. The check
for such a part now stands in `leaves_equal`, where both ways to get there meet. Only the bug of F19
could show it, and that is fixed.

## 4. Mathematical / Statistical Details

None: a structural change. The growth of a list doubles its capacity, so 1,000,000 pushed
bytes hold 1,048,576 bytes and a header of 96 (computed, and measured since). The limit in
`footprint.rs` is 2,000,000 live bytes, decision 208's measure.

## 5. Design Decisions

- **packed-1 (decision 335). Only `u8` joins `i64`.** One packed form for every element type would need a
  second dispatch per item, and floats carry tape marks and, in the small types, compare
  otherwise than their bits do.
- **packed-2 (decision 336). `bytes_to_list` and `list_to_bytes` keep their Efe bodies.** Making them built-ins
  would change the IR. They take about 0.7 µs per byte (measured, release, on a busy machine).

The owner decided three things before the work began (2026-12-24): packed-1 and packed-2, which were
listed as assumptions and accepted, with the memory limit of 2,000,000 bytes; and the corrected error
text of `==` (section 3, piece 1; decision 337), approved as recommended. Everything else in section 3 is the
author's choice.

## 6. Verification

All on Windows 11, x86-64, rustc 1.95.0. Linux and macOS weren't run.

**Piece 1**

- `cargo test -p efe_interp --test lists` (debug): 12 passed. On the code before the change,
  `an_error_of_equality_names_what_was_compared` fails at its first `list[i64]` case with the
  old text.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are
  clean, and `cargo test --workspace` (debug) passes: 1,203 passed, none failed, 1 ignored
  (`footprint`, which is a release test).
- Neighbours: 538 programs, each with `list[i64]` and again with `list[i32]`, compared with 20
  other values, used as keys, changed, indexed and passed to built-ins, by a script outside the
  repository. Before, 24 pairs differed by this error. After, the only differences left are the
  map lookups by floats below, and texts that name `i64` for another reason (an index's type,
  a map's values). It is a list of forms and not a proof that no other text differs.

**P1**, on the interpreter as piece 1 left it, still unpacked

- `cargo test -p efe_interp --test bytelists` (debug): 7 passed.
- `cargo test -p efe_interp --test bytefuzz` (debug, the default 400 programs and seed): 310 ran
  to the end, 90 stopped at the same error with moves on and off, none before its risky
  statement, and all 82 kinds of statement ran. Two runs wrote the same digest. With `EFE_SOUND`
  the only findings are `Empty`, 26 of them. The long runs with new seeds belong to P4.
- `cargo test -p efe_interp --test allocations byte_lists` (debug): four times the steps allocate
  3.1 to 3.8 times the bytes with moves, and 15.2 to 15.8 times without. The bound is 4.5. If
  every copy were a sixteenth of its size, as with one byte per item, it would still be 11 times
  or more without moves (computed), so the test keeps its teeth after P3.
- `footprint.rs`, each case once through `EFE_FOOTPRINT_REPORT` (debug, 1,000,000 items): no
  copies, and all memory returned. This shows that the cases work. Live bytes today:

| Case | Live | Peak |
|---|---|---|
| `bytes`, by `push` | 16,777,312 | 16,777,640 |
| `bytes-slice` | 16,000,096 | 32,777,792 |
| `bytes-concat` | 16,000,096 | 32,777,984 |
| `bytes-tensor`, by `bytes_to_list` | 16,777,312 | 17,777,848 |
| `bytes-untyped`, from untyped numbers | 16,000,096 | 83,109,236 |

- Planted faults, all undone. A `push` that stores the wrong item, only when the list has one
  owner: `bytelists` fails in three tests, and `bytefuzz` at its first program. A `push` that
  always copies: `byte_lists_take_linear_time` fails with 15.8 times; `bytefuzz` rightly passes,
  since the output is the same.
- The first version of both tests missed the one place where P3 adds behaviour: an untyped list
  that gains its type while an item is out, as in `l[0] = u8(l[0])`. They used lists of the static
  type `_`, which the move analysis doesn't follow. A panic planted there in `retype` passed both.
  With eight more cases and six more kinds of statement, it fails both.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean,
  and `cargo test --workspace` (debug) passes: 1,212 passed, none failed, 1 ignored (`footprint`).
  That run was on `c35d455`. After it only `bytelists.rs` and `bytefuzz.rs` changed, and those two
  tests, the formatter and clippy ran again.

**P2**

- Three unit tests in `value/list.rs` (debug) hold a packed list against the same numbers kept as
  values: 4,000 random changes, after each of which the items, both internal equalities, the hash
  and the printed text agree; what may be packed at all; and 45 other lists on either side of both
  equalities. They run over a table of the packed types, with `i64` alone so far.
- `bytefuzz`, `bytelists`, `lists`, `maps` and `carried` pass (debug), and the digest of the
  fuzzer's 400 programs is the one that the code before P2 wrote.

**P3**

- **The same behaviour.** `bytelists` passes unchanged, and `bytefuzz` writes the digest that the
  unpacked interpreter wrote for its 400 programs (debug). With `EFE_SOUND` the findings are the
  same 26 of kind `Empty`. In release, both built from the rebased tree, 20,000 programs with the
  new seed 2072123325 give one digest too: 15,044 ran to the end and 4,956 stopped at the same
  error, with moves on and off. The long comparison belongs to P4.
- **One byte per item.** `a_byte_list_stores_a_byte_per_item` (debug, so CI runs it) slices a list
  of 1,000 items 40 times, made in 35 ways, among them the ways I know for a list to gain its type. Each takes at
  most 1.21 bytes per item, the slice's header included.
- **Live bytes for 1,000,000 items**, by `footprint.rs` (debug; release gives the same live
  bytes and passes the limit):

| Case | Before | Now | Peak now |
|---|---|---|---|
| `bytes`, by `push` | 16,777,312 | 1,048,672 | 1,049,000 |
| `bytes-slice` | 16,000,096 | 1,000,096 | 2,049,152 |
| `bytes-concat` | 16,000,096 | 1,000,096 | 2,049,344 |
| `bytes-tensor`, by `bytes_to_list` | 16,777,312 | 1,048,672 | 9,000,281 |
| `bytes-untyped`, from untyped numbers | 16,000,096 | 1,000,096 | 84,109,140 |
| `bytes-gained`, by a write of its own item | 16,777,312 | 1,000,096 | 17,777,728 |

- **Still linear.** Four times the steps allocate 3.0 to 3.8 times the bytes, and 8.7 to 13.4 times
  without moves (the bound is 4.5).
- The unit tests of P2 now run for `u8` as well, and compare a packed `list[u8]` with floats,
  tensors, `bool`, text and lists too: it must answer as its unpacked form does, whatever that is.
- `maps::typed_inserts_cost_what_inserts_cost` failed once while the machine was fully loaded, at
  2.05 times where 1.1 is allowed. It compares two timings of a loop that uses no list. Five more
  runs of the same binary gave 0.82 to 1.36, so I take it for noise.

### Rebase onto PR 43

Rebased from `17c4f1f` to `a24b0b4` (PR 43, with F12 to F15). The head before it was `cddb07f`.
There were no conflicts, and `git range-diff` shows every commit unchanged. The commit ids in this
record are from before the rebase, but for those that say otherwise.

PR 43 changes what loops over integers do and how an integer becomes a float. No result pinned here
changed: `bytelists` passes as it was, and the digest of `bytefuzz` is the same before and after.

On the rebased P3 (`c59a672`), `cargo test --workspace` (debug) passes: 1,237 passed, none failed,
1 ignored (`footprint`, which passes in release). It is also the first full run with P2. After it,
two comments and one more way to make a list in `allocations.rs` changed. Those tests, the
formatter and clippy ran again and are clean.

### Merge with `main` at `ec6982a` (2026-12-25)

One merge commit. `format.rs` and `allocations.rs` keep both sides. `efe-ir 1` is frozen: no IR text
and no golden changed.

**Two tests expect something else now**, both for decision 305 alone. A lookup by a key of another
type used to find a key with the same numbers, and is an error now. The unpacked build of `main`
gives the same for every case.

| Test | Before | Now |
|---|---|---|
| `lists_are_keys_by_their_numbers` | Lookups in untyped code by a `list[i64]` and a `list[i32]` found a `list[u8]` key with the same numbers, and one by a `list[u8]` found a `list[i64]` key | The first of them in each of the two programs is the error "this map's keys are …" |
| `a_packed_list_equals_what_one_of_values_does` | Of the 45 other lists, 9 were equal as a key | 3: by type, and one of numbers without a type yet |

**P4.** Each long run was watched: a run in which the script or its programs stood still for more
than a minute would have been done again. None did.

- **No program changes its output.** Both sides are release builds, from `main` at `ec6982a` and
  from `aaead86`, after which only one word of the code changed (`10453e6`, below). 3,731 programs gave the same exit code, stdout,
  stderr, files and IR: 3,643 that earlier work saved, and every example, test program and module of
  the compiler in the repository. Of these, 2,602 compile and have a `main`: 2,171 ended normally and
  426 stopped at a runtime error. One ran out of memory in both builds, so it shows nothing, and four
  ended with another status. 679 don't compile and 450 have no `main`, so of those only the messages
  and the IR are compared. The reader of the IR, written in Efe, did the same with all 353 IR files of
  the tests: it accepts 90 and refuses 263. Only 15 of the programs name `list[u8]`, and a build that prints bytes as signed
  numbers gives no difference in any of them. So this shows that programs without byte lists are
  untouched, and next to nothing about byte lists. The next point covers those.
- **Random programs**, release, in both builds with the same tests. Compared are the output, the
  error, the number of copies, and in the soundness mode what it found. No seed was used before,
  but for 2072123325, with which P3 ran an earlier version of `bytefuzz`.

| Programs | Count | Seeds | Runs in each build | Same |
|---|---|---|---|---|
| `bytefuzz` | 200,000 | 2072123325, 1320032961, 3907718453, 811250347 | 400,000 | all |
| `bytefuzz`, also in the soundness mode | 100,000 | 1633410315, 407044623, 2963301177, 1190477539 | 400,000 | all, with 14,070 findings in each, all `Empty` |
| `movefuzz`, packed lists as parts | 100,000 | 2334321747, 616444849, 3518840267, 95517121 | 200,000 | all; a kept copy went back in 93,522 |
| The same, also in the soundness mode | 10,000 | 1874466093 | 40,000 | all, no findings |
| `movefuzz`, the first test | 50,000 | 2746350111, 1405916587 | 100,000 | all |
| `movefuzz`, sizes | 25,000 | 3370259041 | 50,000 | all |
| `movefuzz`, untyped numbers | 25,000 | 1010358913 | 49,448 | all |
| `boundaryfuzz`, typed and untyped twins | 100,000 | 527941919, 284221881 | 160,649 | all |
| `boundaryfuzz`, bit functions | 20,000 | 4038181695 | 17,848 | all |
| `boundaryfuzz`, routes | 100,000 | 307364421, 563893857 | 88,453 | all |
| Expressions | 400,000 | 3230796903, 1759002215 | 157,239 | all |
| Sizes from numbers | 100,000 | 774047351 | 72,006 | all |
| `orderfuzz` | 20,000 | 2217469845, 690114433 | 18,006 | all, but see below |

  Every test passed in both builds, but for `orderfuzz` with the seed 690114433. It reports one of its
  10,000 programs, number 4080, the same in both builds: the checker names a cycle through `L0.m1`
  that the fuzzer's model doesn't have. The program has another
  cycle, so it is an error either way. Without that cycle the checker accepts it, so the second message is wrong,
  and nothing right was seen to be refused. Neither the checker nor this fuzzer is changed here, and `main`
  does the same. As a control, two of these comparisons against a build that prints bytes
  as signed numbers differ, with 500 and 400 programs.

- **They reach packed bytes.** 5,000 programs of each kind with the seed 4171150325 (release).
  How many runs did each thing with a packed `list[u8]` at least once:

| Runs | With a packed one | Pushed | Inserted, removed or popped (most) | Written | An item taken out | Sliced | Joined | Compared with bytes | With values | As a key | Printed |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `bytefuzz`: 10,000 | 10,000 | 10,000 | 3,576 | 7,025 | 974 | 3,656 | 5,118 | 3,338 | 910 | 10,000 | 9,558 |
| `movefuzz`, packed lists as parts: 10,000 | 10,000 | 8,112 | 2,862 | 7,607 | 514 | 4,670 | 4,794 | 5,934 | 0 | 10,000 | 9,982 |
| `movefuzz`, sizes: 10,000 | 8,320 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `movefuzz`, untyped numbers: 9,886 | 685 | 458 | 0 | 48 | 4 | 0 | 0 | 0 | 0 | 0 | 10 |
| `boundaryfuzz`, twins: 8,003 | 85 | 31 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `boundaryfuzz`, routes: 4,425 | 93 | 59 | 1 | 1 | 0 | 3 | 4 | 0 | 0 | 0 | 0 |

  `movefuzz`'s first test, the expressions and the order of constants have no `list[u8]`: they show
  that nothing else changed.

- **Planted faults**, one at a time, on a copy (debug). The digest says whether the output of the
  random programs changed:

| Fault | Tests that fail | Output of `bytefuzz` / `movefuzz` |
|---|---|---|
| One `push` in seven unpacks the list | `a_byte_list_stores_a_byte_per_item`, `a_packed_list_changes_as_one_of_values_does` | same / same |
| `x[i] = v` doesn't pack again | `a_byte_list_stores_a_byte_per_item` | same / same |
| A slice of bytes keeps values | `a_byte_list_stores_a_byte_per_item`, `a_packed_list_changes_as_one_of_values_does` | same / same |
| A number without a type yet goes in as a byte | `a_list_is_packed_only_where_nothing_is_lost`, `a_packed_list_changes_as_one_of_values_does` | same / same |
| The hash of a byte feeds another mark | `lists_are_keys_by_their_numbers`, `a_part_that_moved_out_near_a_packed_list_is_never_shown`, `a_packed_list_changes_as_one_of_values_does` | differs / same |
| A packed key never equals one kept as values | `lists_are_keys_by_their_numbers`, `a_part_that_moved_out_near_a_packed_list_is_never_shown`, `a_packed_list_changes_as_one_of_values_does` and 1 more | differs / same |
| `==` of two packed lists compares only the lengths | `equality_compares_types_too` | differs / same |
| `==` of a packed and an unpacked list skips the first item | `equality_compares_types_too`, `a_part_that_moved_out_near_a_packed_list_is_never_shown` | same / same |
| Bytes print as signed numbers | `a_list_of_untyped_numbers_gains_the_type`, `lists_are_keys_by_their_numbers`, `lists_are_read_and_changed` and 3 more | differs / differs |
| The bug of F19 is back | `packed_lists_as_parts_run_the_same_with_moves_off`, `a_part_that_moved_out_near_a_packed_list_is_never_shown` | same / stops at the fault |
| Taking a byte out leaves 0 behind | `a_packed_list_changes_as_one_of_values_does` | same / same |
| Items taken out of a list with one owner lose the last one | `a_byte_list_stores_a_byte_per_item`, `a_list_of_untyped_numbers_gains_the_type`, `byte_lists_take_linear_time` and 3 more | differs / stops at the fault |
| Joining two packed lists drops the last item | `a_byte_list_stores_a_byte_per_item`, `a_list_of_untyped_numbers_gains_the_type`, `byte_lists_take_linear_time` and 2 more | differs / differs |
| `same_values` of a packed and an unpacked list skips the first item | `a_packed_list_equals_what_one_of_values_does` | same / same |
| `same_values` of two packed lists compares only the lengths | `a_packed_list_equals_what_one_of_values_does` | same / same |
| `Items::iter` gives the first item twice | `equality_compares_types_too` | differs / same |

  Each run had 20 tests and the default 400 programs, and passes without a fault. The first round of
  these found two gaps in the tests, both closed. No test noticed the 0 that taking a byte left
  behind, since with the right rules for moves that place is always written again. `bytefuzz` didn't
  notice the two faults in keys, so it looks up keys of untyped numbers now.

- **Nothing leaves a list unpacked by accident.** With a check planted that a list of settled `i64`s
  or `u8`s stays unpacked only while an item is out of it, the unit tests and 14 of the test files
  (debug, the fuzzers with their default counts) fail only in one unit test,
  `a_list_is_packed_only_where_nothing_is_lost`, which tries to pack other numbers on purpose. The
  files are those of lists, byte lists, maps, moves, reads, generics, carried types, allocations,
  soundness, whole programs and the four fuzzers.

- **Memory.** `footprint.rs` in release: the live bytes of the tables above, in the build of `main`
  and in this one, and every limit holds.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.
  `cargo test -p efe_interp` (debug): 454 passed, none failed, 1 ignored (`footprint`).

**The independent check** (release, on 66d5722), by somebody who wrote none of it. No program gave another output, error,
place, number of copies or finding of the soundness mode than `main`, but for the approved text of `==`:

- 44,668 random programs of a generator of its own, 17,187 programs that pair 38 lists in 13 forms (24 differ, all by
  the approved text), and 113 written by hand. Moves on and off never differed.
- 340 programs with the bug of F19 brought back in both builds. Both do the same, and none shows a part that moved out.
- 40 kinds of loop and 1,500 random ones make as many copies as on `main`. No loop was found in which packing again after
  `x[i] = v` becomes quadratic. That is evidence and not a proof.
- 22 planted faults, of which 20 were noticed. The other two changed the order in which `==` compares a packed list
  with an unpacked one: from the last item, or all items before it answers. A new case of `equality_compares_types_too`
  has a first item that differs and a number that doesn't fit after it. Both faults were planted again, and it notices them.
- No test had a layer with a byte list. `a_layer_holds_a_byte_list` has one now, with the output of `main`.

**Rust 1.85** didn't build this at first: a closure in `Items::iter` borrowed `self`, which 1.95 accepts there and 1.85
doesn't. It takes the reference with `move` now (`10453e6`), which changes nothing else.

**The whole workspace,** on a copy of `10453e6`: every step of CI passed, 1,330 tests in a debug build, none failed, 2 are left
out of an ordinary run, and 22 in the release step. `cargo +1.85 check --workspace --all-targets` passed too.
40,000 random programs of `bytefuzz` (seeds 2930174415 and 871236049) and 10,000 of `movefuzz` with packed lists as parts
(3350718292) give the same as the commit before the fix, built from its own sources (release).

### Time against `main`

Release builds of `ec6982a` and `aaead86`, on a laptop with an i7-13650HX, with no other test or build running. The
builds run in turns (A B B A) on one core, 10 or 25 rounds. Each time is the shortest, start of the program
included. A first run of 5 rounds had moved by up to 15 to 20% from round to round, so these rows were measured again.

| Program | `main` | Packed | Ratio |
|---|---|---|---|
| `u8`: 20 times `==` of 1,000,000 | 2,574 ms | 344 ms | 0.13 |
| `u8`: 50,000 slices of 1,000 | 423 ms | 76 ms | 0.18 |
| `u8`: 20,000 inserts and removes | 79 ms | 21 ms | 0.27 |
| `u8`: 50,000 times `concat` of 16 | 35 ms | 18 ms | 0.52 |
| `u8`: 4,000,000 pushes | 533 ms | 505 ms | 0.95 |
| `u8`: 1,000,000 writes `x[i] = v` | 449 ms | 443 ms | 0.99 |
| `u8`: 1,000,000 reads | 663 ms | 662 ms | 1.00 |
| `u8`: 100,000 empty lists | 34 ms | 35 ms | 1.04 |
| `i64`: 1,000,000 pushes | 124 ms | 121 ms | 0.98 |
| `f32`: 500,000 pushes, reads and writes | 248 ms | 247 ms | 1.00 |
| `str`: 300,000 pushes, reads and writes | 213 ms | 218 ms | 1.03 |
| Structs: 300,000 pushes into a field | 165 ms | 167 ms | 1.01 |
| Maps: 300,000 writes, `i64` keys | 327 ms | 334 ms | 1.02 |
| Maps: 200,000 writes, `list[i64]` keys | 228 ms | 233 ms | 1.02 |
| 2,000,000 steps of arithmetic | 1,118 ms | 1,121 ms | 1.00 |
| The assembler: 8,000 instructions | 755 ms | 755 ms | 1.00 |

The largest private memory of the whole process fell from 98.3 to 8.1 MiB for 4,000,000 pushes, from 130.6 to 9.8 MiB
for the comparisons, and from 27.2 to 9.8 MiB for the reads and writes. In programs without byte lists it's the same.

Programs without byte lists take the same time within 3%. Some measured slower, by 1 to 3%. Single rows move as much
between two runs, so that isn't shown to be a loss, and a small one isn't ruled out.

### What wasn't checked

- Linux and macOS, which CI runs, and any 32-bit or big-endian system. With Rust 1.85 it was checked that everything
  compiles, and no test ran.
- `movefuzz` never compares a packed list with an unpacked one. `bytefuzz` and the independent check do.
- Whether a move that takes one byte wrongly would be noticed. A packed list keeps the number that is
  taken out, as `list[i64]` has since G3d. So such a bug can't print a gap, and doesn't stop the
  program either.
- Lists too large for this machine's memory.
- The saved programs reach next to no byte lists, as said above. What is known about those comes
  from the random programs and the tests, which cover the forms their authors thought of.

## 7. Related Docs

- Decisions 169, 199, 208 and 223 in [memory/MEMORY.md](../../memory/MEMORY.md)
- [Stage G3d, compact values](2026-12-19-g3d-compact-values.md)
- [A copy that is put back](2026-12-25-put-back.md)
- [Moves change nothing](2026-12-23-moves-change-nothing.md)
- [Runtime](../self-hosting/runtime.md)

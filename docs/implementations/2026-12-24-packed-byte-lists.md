# Packed byte lists

- **Date:** 2026-12-24
- **Status:** in progress. Sections 3 to 5 are the plan until a piece is marked done.
- **Scope:** `crates/efe_interp`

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
| `crates/efe_interp/src/interp.rs` | `==` between a packed and an unpacked list names what the program compared: `leaves_equal`, split out of `records_equal`. `list_index_set` packs again after a write. |
| `crates/efe_interp/src/value/list.rs` | `u8` as the second packed type. `Items::iter` gives the items however they are stored. Unit tests hold a packed list against the same numbers kept as values. |
| `crates/efe_interp/src/map.rs`, `format.rs` | The arms for bytes: a key's hash and equality, and the printed text. |
| `crates/efe_interp/src/value.rs` | `list_values_equal` compares lists stored in two ways through it, as `records_equal` does. |
| `crates/efe_interp/tests/lists.rs` | That text, for six item types, five shapes, `==` and `!=`, on both sides. |
| `crates/efe_interp/tests/bytelists.rs` | New: 101 small programs, and 11 comparisons for three item types, with exact output, or the error's text, place and hint, with moves on and off. |
| `crates/efe_interp/tests/bytefuzz.rs` | New: random programs dense in byte lists, with moves on and off, and a digest to compare two builds. |
| `crates/efe_interp/tests/allocations.rs` | Twelve ways to build, change or convert a `list[u8]`: linear with moves, quadratic without. 34 ways to come by one: a byte per item. |
| `crates/efe_interp/tests/footprint.rs` | Six ways to hold 1,000,000 bytes, each in 2,000,000 live bytes at most. |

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
| P4 | Fuzzers, planted faults, speed and memory figures | planned |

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

`bytefuzz.rs` finds what nobody thought of. It draws from 82 kinds of statement, each of which
prints its name when it ends, so the test can require that every kind ran. A quarter of the
programs get one of 44 statements that are mostly errors, in their second round. Moves on
against off can't see a fault that both share. For that, `EFE_BYTEFUZZ_DIGEST` writes a hash of
each program's output and error, and the unpacked and the packed interpreter must write the same
file. Both must come from the same base: after a rebase, the unpacked one is built again from the
rebased tests.

**P2.** Two lists stored the same way compare as slices. Any other pair goes through one
path in the first and the third of the three equalities, whose meanings differ. Map keys keep
the arms they have, because of the open question in section 6. `Items::iter` lends an item that is
kept as a value and makes one from a packed number, so the path has one loop for any two forms:

| Equality | `list[u8]` against `list[i64]` |
|---|---|
| A program's `==` (`records_equal`) | An error naming both types, in their order; `true` if both are empty |
| Map keys (`key_eq`, `key_hash`) | Equal if the numbers are |
| The interpreter's own (`same_values`) | Unequal, unless both are empty |

**P3.** `Items` has a third form, `U8(Vec<u8>)`. The macro `packed!` makes the forms, says which
scalars go in, and packs by the carried type. `on_items!` gives a method one arm for every packed
form, so the methods of a list are written once. Only a scalar of exactly type `u8`, without flags,
goes in as a byte: `f8e4m3` is stored as a raw byte too, and an untyped 300 must be refused, not
cut to 44. Packing takes just the memory it needs.

A list can gain its type while an item is out of it, as in `xs[0] = u8(xs[0])`. With that gap it
can't pack, so `xs[i] = v` packs again once the item is back. For a list that is packed, or of
another type, that is one look at how it is stored and one at its type.

A `list[u8]` as a map key finds what it found before. Against a list in another form, `key_eq`
compares it item by item as two numbers, so it follows the rule for numbers when F16 changes that.
`key_eq` keeps its own arm for a `list[i64]`.

## 4. Mathematical / Statistical Details

None: a structural change. The growth of a list doubles its capacity, so 1,000,000 pushed
bytes hold 1,048,576 bytes and a header of 96 (computed, and measured since). The limit in
`footprint.rs` is 2,000,000 live bytes, decision 208's measure.

## 5. Design Decisions

- **packed-1. Only `u8` joins `i64`.** One packed form for every element type would need a
  second dispatch per item, and floats carry tape marks and, in the small types, compare
  otherwise than their bits do.
- **packed-2. `bytes_to_list` and `list_to_bytes` keep their Efe bodies** (the owner's answer
  to question 14 of the tracks). They take about 0.7 µs per byte (measured, release, on a
  busy machine).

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
  unpacked interpreter wrote for its 400 programs (debug). The long comparison belongs to P4.
- **One byte per item.** `a_byte_list_stores_a_byte_per_item` (debug, so CI runs it) slices a list
  of 1,000 items 40 times, made in 34 ways, among them every way to gain the type. Each takes 1.16
  bytes per item, the slice's header included.
- **Live bytes for 1,000,000 items**, by `footprint.rs` (debug; the counts don't depend on the
  build or on what else runs):

| Case | Before | Now | Peak now |
|---|---|---|---|
| `bytes`, by `push` | 16,777,312 | 1,048,672 | 1,049,000 |
| `bytes-slice` | 16,000,096 | 1,000,096 | 2,049,152 |
| `bytes-concat` | 16,000,096 | 1,000,096 | 2,049,344 |
| `bytes-tensor`, by `bytes_to_list` | 16,777,312 | 1,048,672 | 9,000,281 |
| `bytes-untyped`, from untyped numbers | 16,000,096 | 1,000,096 | 84,109,140 |
| `bytes-gained`, by a write of its own item | not measured | 1,000,096 | 17,777,728 |

- **Still linear.** Four times the steps allocate 3.0 to 3.8 times the bytes, and 8.7 to 13.4 times
  without moves (the bound is 4.5).
- The unit tests of P2 now run for `u8` as well, and compare a packed `list[u8]` with floats,
  tensors, `bool`, text and lists too: it must answer as its unpacked form does, whatever that is.
- `maps::typed_inserts_cost_what_inserts_cost` failed once while the machine was fully loaded, at
  2.05 times where 1.1 is allowed. It compares two timings of a loop that uses no list. Five more
  runs of the same binary gave 0.82 to 1.36, so I take it for noise.

### Open question

**A float or a tensor finds an integer key, in untyped code** (F16 on the freeze list). Found while looking for places
where the storage shows, and older than this work. Each line was run on `17c4f1f`:

```
fn u(x) -> _ { x }
fn main() {
    let m: map[u8, i64] = [1: 7];
    print(has(u(m), u(1.5)));       // true
    print(get(u(m), u(ones(2))));   // Option.Some(v: 7)
    print(u(m)[u(1.5_f32)]);        // 7
    print(has(u(m), u(zeros(0))));  // the interpreter panics, exit code 101
}
```

`key_hash` and `key_eq` (`map.rs`) read a tensor's first element as an integer and look at
neither its type nor its shape, and an empty tensor has no first element.

- The wrong answers are the same for keys of type `i32` and `i64`, and for `list[u8]` and
  `list[i32]` looked up by a list of floats or tensors.
- The panic comes for `list[u8]` and `list[i64]` keys too, and with a list of empty tensors.
- Typed code refuses such a key while compiling. At run time only `list[i64]` keys, being packed,
  give an error to a list of floats: "this map's keys are `list[i64]`, not `list[f32]`".

- **a. Refuse such a key for every integer key type**, with that error. Recommended, as a change
  of its own: a wrong answer and a panic become an error that already exists, and decision 163
  allows no float inside a key.
- **b. Leave it.**

Until it is answered, packing changes nothing here: a packed `list[u8]` key must find what an
unpacked one does, and `list[i64]` keeps its error. No test pins either result. Changing it later
costs a test of the key's type and shape in `key_hash` and `key_eq`.

### Where this meets other open work

Read, not merged or tried. EFE's draft PR 43 (`codex/large-integers`, caa5901) changes seven files
of this crate, and the approved F13, F14 and F15 will change `builtins.rs` and `interp/maps.rs`.

| Place | PR 43 | This work |
|---|---|---|
| `interp.rs`, `for_op` | The loop over a range | Nothing: the loop over a list, just above, reads through `Items::get` |
| `interp.rs`, `list_index` | The type of a range's bounds | Nothing: `Items::slice` and `Items::get` stay |
| `interp.rs`, `list_index_set`, `records_equal` | Nothing | P3 and P2 |
| `value.rs`, `Value::Range`, `convert` | Both | Nothing |
| `value.rs`, `list_values_equal` | Nothing | P2, about 75 lines above the new `RangeVal` |
| `format.rs`, the text of a value | The arm for ranges | The arm for lists, 20 lines below |
| `interp/maps.rs`, `builtins.rs` | F14 in `place_out_get_or`; F13 and F15 in `extremum` | Nothing |

## 7. Related Docs

- Decisions 169, 199, 208 and 223 in [memory/MEMORY.md](../../memory/MEMORY.md)
- [Stage G3d, compact values](2026-12-19-g3d-compact-values.md)
- [Moves change nothing](2026-12-23-moves-change-nothing.md)
- [Runtime](../self-hosting/runtime.md)

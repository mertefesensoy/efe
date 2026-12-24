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

## 3. Implementation Approach

A list packs by the element type it *carries* when it runs (decision 169 and the
[G3d record](2026-12-19-g3d-compact-values.md)), not by its static type. So an untyped list, a
`list[_]` or a list in generic code packs at its first typed `u8`. A weak list, whose
numbers have no type yet, stays unpacked, because each number has flags of its own.

| Piece | What | State |
|---|---|---|
| 1 | The error text of `==` between a `list[i64]` and a list of tensors, in a commit of its own | planned |
| P1 | Tests that pin today's behaviour, passing on the unchanged interpreter | planned |
| P2 | One path for two lists stored in different ways, still with `i64` as the only packed type | planned |
| P3 | `u8` as the second packed type, and the memory limit | planned |
| P4 | Fuzzers, planted faults, speed and memory figures | planned |

**Piece 1.** Since G3d, `records_equal` compares a packed list with an unpacked one through a
nested call for each item. The nested call forgets which value the program compared and
which field the list is in, so the error names the item's type instead. The comparison of
two values that hold no others moves to a function of its own, which is given both.

**P2.** Two lists stored the same way compare as slices. Any other pair goes through one
path, for each of the three equalities, whose meanings differ:

| Equality | `list[u8]` against `list[i64]` |
|---|---|
| A program's `==` (`records_equal`) | An error naming both types, in their order; `true` if both are empty |
| Map keys (`key_eq`, `key_hash`) | Equal if the numbers are |
| The interpreter's own (`same_values`) | Unequal, unless both are empty |

**P3.** A macro names the packed types, so another integer type is one more line. Only a
scalar of exactly type `u8`, without flags, goes in as a byte: `f8e4m3` is stored as a
raw byte too, and an untyped 300 must be refused, not cut to 44. A list that gains its type
while an item is moved out can't pack around the gap, so the write that gave it the type
packs it afterwards.

## 4. Mathematical / Statistical Details

None: a structural change. The growth of a list doubles its capacity, so 1,000,000 pushed
bytes should hold 1,048,576 bytes and a header of 96 (computed). The limit in
`footprint.rs` is 2,000,000 live bytes, decision 208's measure.

## 5. Design Decisions

- **packed-1. Only `u8` joins `i64`.** One packed form for every element type would need a
  second dispatch per item, and floats carry tape marks and, in the small types, compare
  otherwise than their bits do.
- **packed-2. `bytes_to_list` and `list_to_bytes` keep their Efe bodies** (the owner's answer
  to question 14 of the tracks). They take about 0.7 µs per byte (measured, release, on a
  busy machine).

## 6. Verification

To be written with each piece.

### Open question

**A float finds an integer key, in untyped code.** Found while looking for places where
the storage shows. On `main`, with `fn u(x) -> _ { x }` and `let a: map[i64, str] = [1: "one"];`,
`has(u(a), u(1.5))` is `true` and `get(u(a), u(1.9))` gives `"one"`: `key_eq` and `key_hash`
(`map.rs`) cut the float to an integer. Typed code refuses such a key while compiling, and
a key that isn't found gives the error "this map's keys are `i64`, not `f32`".

Lists as keys do the same, except `list[i64]`, whose packed form gives the error. So packing
`u8` the same way would turn a wrong answer into the right error, which is still a change.
Until this is answered, no test here pins either result.

## 7. Related Docs

- Decisions 169, 199, 208 and 223 in [memory/MEMORY.md](../../memory/MEMORY.md)
- [Stage G3d, compact values](2026-12-19-g3d-compact-values.md)
- [Moves change nothing](2026-12-23-moves-change-nothing.md)
- [Runtime](../self-hosting/runtime.md)

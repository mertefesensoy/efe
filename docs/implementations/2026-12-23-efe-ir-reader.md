# The Efe reader and the freeze of `efe-ir 1`

- **Date:** 2026-12-23
- **Status:** in progress
- **Scope:** a reader in Efe, its tests in Rust, `docs/ir/efe-ir-1.md`

This is PR 5 of [the pre-freeze plan](../self-hosting/pre-freeze.md), the last
one before `efe-ir 1` freezes.

## 1. Problem / Motivation

`efe ir` prints a format that nothing reads yet. Rust tests check that the
specification names every form (decision 236), but only a reader written from it
shows that it is enough. The backend in Efe starts from the same reader, so its
data structures are the backend's input.

## 2. What Changed

Nothing yet besides this record.

## 3. Implementation Approach

### Steps

Each is a commit, once fmt, Clippy and its tests pass.

1. Fix what the specification leaves out (below).
2. Bytes, header and tokens. Errors name a byte-order mark, UTF-16, a CR or a
   tab, and point to `efe ir <file> -o <out>` (decision 234).
3. Types and declarations. All names are collected first, because a layout may
   name a later one, and `@Q[N, T]` splits into sizes and types only with `Q`'s
   layout.
4. Bodies: ops, regions, slots, patterns and locations.
5. The printer, and the byte comparison on every golden.
6. The checks, with one invalid file per rule.
7. The freeze and its guard, after the Linux review (decision 282).

### What Efe offers a reader

Nothing is missing that would need a language change first. Each row was tried.

| Need | Result |
|---|---|
| Parser state passed through functions | Linear: 5,000, 20,000 and 80,000 steps, each appending to a list and a text in the state. No copies build up. |
| Errors as values | Written with `match`. There is no `?`, `break` or tuple, so it is longer, but works. |
| Failing with a message | `main` returns `Result.Err`: the text goes to stderr and the exit status is 4. |
| Naming UTF-16 | `read_text` says only that byte 0 isn't UTF-8. A second look with `read_bytes` tells UTF-16 from other bad input. |
| `\u{h}` to a character | Built from its UTF-8 bytes with `from_utf8`. |
| Integers past `i64` | `parse_i64` stops the program when a number doesn't fit, so the reader compares digits before it converts. |

### Depth

The interpreter stops at 1,000 nested calls.

- **Regions** nest up to 255 deep in valid IR (nested `while`; `if` and `&&`
  reach 251). A recursive reader with four calls per level wouldn't fit.
- **Types have no limit.** `let a1 = [a0]; let a2 = [a1]; …` infers a type one
  level deeper per line. 600 lines print a type 600 deep, though the source nests
  nothing.

So regions and types are read, checked and printed with explicit stacks.

### Time

Windows 11, rustc 1.95.0, at `7ee35f3`. **Another session's build ran at the same
time (23 to 33% load), so these are rough.** The probe splits the text into
tokens, takes each op line apart, looks up its operands, gives each distinct type
a number, and prints the text again. It doesn't parse types or check rules.

| Input | Build | Median |
|---|---|---|
| `tiny_transformer.ir`, the largest golden, 49,620 bytes | release | 360 ms of 7 runs (289 to 1,211) |
| The same | debug | 1.2 s of 3 runs |
| All 40 goldens joined, 124,492 bytes | release | 1.0 s of 5 runs |
| Four copies of the largest, 198,480 bytes | release | 1.1 s of 5 runs |

In single runs, 16 copies (793,920 bytes) took 5.1 s, against 1.4 s for four and
0.5 s for one, so the time grows in proportion. The full reader does more per
line. Two to three times the probe is a guess until it exists: about 1 s for the
largest golden in release, and 3 to 4 s in debug.

The IR of a program is 3 to 4 times its source (`enums.efe`: 10,789 bytes to
31,526). A reader of about 60 KB would give roughly 200 KB of IR, which the
backend later reads.

An op stored as one enum variant per operation costs what an op with a name and a
list of operands does: 309 and 345 ms for 40,000 ops, one run each.

### What the specification leaves out

After the freeze only its wording may change, so these come first.

| Gap | Today |
|---|---|
| The blank line after the header | The grammar contradicts the text and the goldens. `File` puts a blank line before the declarations, and `Global` and `Function` start with one of their own, so a file without layouts would have two. The goldens have one. |
| Where a value may be used | Not stated. The Rust verifier: from its definition to the end of its region, nested regions included. |
| Which types may meet | Not stated for `yield`, `return`, `local.set` and call arguments. The verifier compares the kind or declaration, and the element type and rank where both are known. |
| `match` covers every value | Only implied. The verifier wants `_`, or every variant, integer or `bool`. |
| An op's location lies inside its function's | Not stated. The verifier checks it. |
| How deep types nest | Not stated: without limit. |

The verifier's check of spans against the source's length can't be made from the
text alone.

## 4. Mathematical / Statistical Details

None beyond the canonical order of sizes, in section 6 of the specification.

## 5. Design Decisions

The owner's answers:

275. **The Efe reader lives in `compiler/` at the root.** `compiler/ir_check.efe`
     is its entry file and `compiler/ir/` holds its modules. The backend's
     entry file goes beside it later and imports the same modules.
276. **The reader's data are numbered tables, with one enum variant per op.**
     Types, values, ops and regions are numbers into tables, and each distinct
     type is stored once. One-field structs (`TypeId`, `ValueId`, `OpId`,
     `RegionId`) keep the kinds of number apart if their cost is acceptable:
     measure them against plain `i64` and show the owner before settling. Every
     op keeps its source location and its position in the IR file, since the
     backend's errors need both. The tables are documented as an interface:
     what each number means, which orders are guaranteed, and what a backend may
     rely on.
277. **The reader's printer rebuilds everything except names and constant
     digits.** Those two are checked against the grammar as they are read, so a
     spelling that isn't canonical is rejected, not copied through. Value
     numbers and slot suffixes are recomputed and compared with the text. The
     Rust test compares the bytes, not only the Efe program. A test shows that
     the gate isn't trivial: it changes one stored field at a time (a type, a
     size term, a location, an operand) before printing, and the comparison
     must fail.
278. **The reader stops at the first error, with exit status 4.** No input may
     cause a runtime error (3) or an internal error. Mutated goldens test it,
     with bytes and lines deleted, inserted, swapped and truncated and the seed
     recorded: each either prints a proper error or is a valid file that
     reprints exactly.
279. **The reader checks what the Rust verifier checks.** The record lists every
     verifier rule with its sentence in the specification, its check in the
     reader and its invalid test file. A rule missing one of the three is a
     finding. The reader also runs over the IR of the existing fuzzers'
     programs, and must accept and exactly reprint everything the Rust
     verifier accepts.
280. **The specification's gaps are fixed first, in PR 5.** The reader is
     written from the specification, not from the Rust printer, and every place
     where the specification isn't enough is a finding to fix there. A gap that
     only a change to the printed IR or its meaning can close goes to the owner.
281. **The reader runs in `cargo test --workspace`.** It adds less than about 60
     seconds in debug on the slowest CI job, and the owner gets the real
     figures. If it goes over, the normal run gets fewer mutations, never fewer
     goldens.
282. **What freezes `efe-ir 1`, and what guards it.** Files that `EFE_BLESS`
     can't touch pin a copy of the goldens and the inventory: every op,
     built-in, option, type form, check reason, bound and declaration form, and
     the specification's grammar blocks. A test fails if anything is added,
     removed or renamed. After the freeze wording may be clarified, but a new
     form, a removed form or a changed meaning goes into `efe-ir 2`. Before the
     freeze the owner gets a list of what the plan after it (packed `list[u8]`,
     the backend, compile-time autodiff) would need as a new op or type. The
     freeze is its own last commit, added only after the owner's Linux review of
     the draft PR and their confirmation.

## 6. Verification

The probes are throwaway programs outside the repo, and none of them is the start
of the reader. Not measured: Linux, macOS, and a quiet machine.

## 7. Related Docs

- [`efe-ir 1`](../ir/efe-ir-1.md)
- [The pre-freeze plan](../self-hosting/pre-freeze.md)
- [The compiler guide](../self-hosting/compiler.md), "Build the reader in Efe"
- [Items entering lists and maps, and constraints](2026-12-22-items-and-constraints.md)

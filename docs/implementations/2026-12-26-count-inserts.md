# Typed inserts are counted, not timed

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/insert-cost`, from `main` at `a08a0fd`
- **Scope:** tests of `crates/efe_interp`, and one counter that is empty outside its unit tests. No program
  runs differently.

## 1. Problem / Motivation

`typed_inserts_cost_what_inserts_cost` in `crates/efe_interp/tests/maps.rs` compared two clock times: a loop of
typed map inserts with and without map types (decision 204). It allowed 10% and 30 ms more, on the best of five runs.
A busy machine stretches either side, so it failed without a fault:

- on macOS in the CI of [#57](https://github.com/mertefesensoy/efe/pull/57), with 365 ms against 284 ms;
- on Windows beside other builds, several times. Once it measured 2.05 times where 1.1 is allowed
  ([packed lists](2026-12-24-packed-byte-lists.md), [deep types](2026-12-24-deep-types.md),
  [large integers](2026-12-24-large-integers.md), [`remove`](2026-12-25-remove-of-unknown.md)).

## 2. What Changed

| File | Change |
|---|---|
| `crates/efe_interp/src/work.rs` | New test `a_typed_insert_compares_no_types`. A second counter, `walked`, for the entries that a walk over a map reads |
| `crates/efe_interp/src/map.rs` | `MapVal::iter` calls `walked` for each entry |
| `crates/efe_interp/tests/allocations.rs` | New test `typed_inserts_allocate_what_inserts_do` |
| `crates/efe_interp/tests/maps.rs` | The timing is now `how_long_typed_inserts_take`, a measurement that is run explicitly and can't fail for being slow |
| `memory/MEMORY.md` | Decision 204 says that its acceptance is counted |

## 3. Implementation Approach

An insert costs more with map types only if it does more. Three kinds of work are counted, and the numbers are
the same in every run, on every system and under any load:

- **Comparisons of values and types.** 100 and 400 typed inserts make equally many: none for the insert, whatever
  the values are.
- **Entries read by a walk over the map.** None, for both numbers of inserts.
- **Allocated bytes.** 10,000 typed inserts allocate exactly the bytes of the same loop without map types.

Each count has a control in the same test, so an equality can't hold because nothing was counted: 400 inserts into a
map without known types make over 400 comparisons, and `len(keys(m))` in a loop of 40 reads 780 entries.

## 4. Mathematical / Statistical Details

`keys` before the insert number `i`, counted from 0, reads `i` entries, so `n` rounds read `n(n - 1) / 2`: 780 for 40.

## 5. Design Decisions

- **Counting instead of measuring again before a failure.** Measuring again makes a false failure rarer, and it stays
  possible while the machine is busy. A count has no noise and needs no limit.
- **The time stays as a measurement.** Decision 204 is about time, and a person can still look at it on a quiet machine.
  It is ignored in a normal run, as `how_long_writing_takes` of the executable writer is.
- **A counter for walks.** A walk allocates and compares nothing, so the two older counts can't see one. The call is empty
  outside the unit tests, as `compared` is.

## 6. Verification

```text
cargo test -p efe_interp --lib a_typed_insert_compares_no_types
cargo test -p efe_interp --test allocations typed_inserts_allocate_what_inserts_do
cargo test --release -p efe_interp --test maps how_long -- --ignored --nocapture
```

The measurement, for 1,000,000 inserts (release, Windows, nothing else running, best of five, run three times): 276, 262 and
262 ms with map types, and 269, 263 and 266 ms without. So there is no difference beyond the noise.

**Faults planted in a copy, one at a time.** Each adds work to every typed insert, and each fails at least one test:

| Fault, at every typed insert | Comparisons and walks | Bytes |
|---|---|---|
| The shortcut for known types is never taken | fails | fails |
| One small allocation | passes | fails |
| The key is hashed a second time | passes | fails |
| A walk over all entries | fails | passes |
| The value's type is looked up again | fails | fails |

**The other tests that look at a clock** don't have this problem, and stay as they are. None compares two times. Each has a
fixed limit against a program that hangs or a cost that grows with the square (times: debug, Windows; those of the fuzz files beside the other tests, so under load):

| Test | Limit | Takes | Why load doesn't matter |
|---|---|---|---|
| `numbers.rs`: `a_long_radix_literal_lexes_in_linear_time` | 5 s | the whole test 0.06 s | 80 times below |
| `pe_writer.rs`: programs that have to end | 60 s | 69 s for all 37 tests of the file, beside others. A single program wasn't timed | A limit for one that hangs |
| `pe_writer.rs`: two programs that never end | 300 ms | | They have to be still running then. A slow machine can't change that |
| `pe_writer.rs`: removing a file that a virus scanner may hold | 15 s | | It tries again until then |
| `pe_writer.rs`: `how_long_writing_takes` | none | | Ignored, and can't fail for being slow |
| `moves.rs`: `the_pass_is_fast_on_a_large_function` | 10 s | 0.24 s | 40 times below |
| `fuzz.rs` of the parser, the checker and the resolver | 300 s | 40, 53 and 36 s for each file | 5 times below or more. Alone they take 24, 25 and 14 s |

**Not covered:**

- A cost that neither allocates, compares, nor walks with `iter`, such as a loop over plain numbers, or one over the
  map's own fields in `map.rs`. Only the measurement would show it.
- The tests count one shape of loop, with an `i64` key and distinct keys.

## 7. Related Docs

- [Maps](2026-12-19-g3c-maps.md), decision 204 and the first measurement
- [Exact float rounding](2026-12-22-exact-float-rounding.md), where allocated bytes replaced other times

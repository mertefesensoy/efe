# Stage G3d — compact values

- **Date** — 2026-12-19
- **Status** — The owner signed off review head `5ad4b89` on Linux in
  [PR #29](https://github.com/mertefesensoy/efe/pull/29). Memory gates and
  decisions 199 and 212 passed. This PR also moves tensor representation
  selection out of element loops in response to the profile.
- **Base** — `main` at `802f829` after [G3c (#27)](https://github.com/mertefesensoy/efe/pull/27)
  and [the handoff (#28)](https://github.com/mertefesensoy/efe/pull/28).
  `d7dea5f` is the reviewed G3c runtime used in the Windows measurements.
- **Scope** — Interpreter storage and forward matrix multiplication,
  tests, measurements and handoff updates.

## 1. Problem and motivation

Decision 169 sets two memory goals across Windows and Linux. The non-generic
million-node cons chain must fit in 64 bytes per node and a million-element
`list[i64]` in 16 MB. Decision 199 additionally requires recovering the cost
of typed pushes and generic construction against G3b before carried types.
Those are separate goals. Speeding up a constructor does not reduce its
retained memory.

## 2. What changed

| File in `crates/efe_interp` | Change |
|---|---|
| [tests/footprint.rs](../../crates/efe_interp/tests/footprint.rs) | One integration test with a counting allocator, live and peak snapshots, process observations and an exact drop check. |
| [src/value.rs](../../crates/efe_interp/src/value.rs) | Store a single converted integer in a one-element buffer. Allocate the loop fallback only on failure in `interp.rs`. |
| [src/value/tensor.rs](../../crates/efe_interp/src/value/tensor.rs) | Store scalar bits, dtype and weak-number flags inline. A shared descriptor holds shaped tensors and tape-marked scalars. |
| [src/value/list.rs](../../crates/efe_interp/src/value/list.rs) | Store settled `list[i64]` entries in a plain integer vector. Preserve carried types and the general representation for other values. |
| [src/value/fields.rs](../../crates/efe_interp/src/value/fields.rs) | Inline up to two fields in the parent allocation. Use a vector for larger variants and records. |
| [src/interp/sites.rs](../../crates/efe_interp/src/interp/sites.rs) | A common table of type decisions for each IR operation. Test that a list, an enum constructor and a push in a loop share a type at load. |
| [src/carried.rs](../../crates/efe_interp/src/carried.rs) | Remove the hash table keyed by static type addresses. Retain the type interner. |
| [src/interp.rs](../../crates/efe_interp/src/interp.rs) and [checks.rs](../../crates/efe_interp/src/interp/checks.rs) | Use the prepared entries. Guard typed pushes and defer building enum diagnostic context until needed. |
| [src/interp/maps.rs](../../crates/efe_interp/src/interp/maps.rs) | Use the shared table for existing map construction and insert decisions. |
| [tests/carried.rs](../../crates/efe_interp/tests/carried.rs) | An empty list from generic code must acquire a type on a typed push. An untyped push of a string afterwards fails at the push. |

### Loop inputs resolved before iteration

The representation choice sits outside loops that previously called
`Tensor::i128_at` or `Tensor::f64_at` for each element. Set up a direct
reader over `Data` for an array, or capture the scalar's converted value
once. This does not allocate a temporary buffer for a scalar. The same
pattern covers boolean readers that can delegate to `f64_at`. Integer
matmul and sampling can borrow `Data` directly because they already
require non-scalar inputs. Scalar lookups for keys, formatting and
diagnostics still use the scalar accessors.

## 3. Implementation approach

Walk each function's operations and nested regions once, indexing the
existing table by function and result ID. A closed list records its element
type. A closed generic enum records its type. For partial generic enums
retain known arguments and let the existing field inference fill in the
rest. Enums reconstructed during conversion still infer from converted
fields. Map construction stores the two closed types and typed insertions
retain G3c's check that both runtime types are settled.

Prepare a push only if the item's static type matches the element type
exactly and the latter resolves to a closed node. At execution require
pointer equality with the actual carried type, no unknown or weak flags,
and no weak number in the item. Otherwise use the existing conversion and
join. Both paths keep copy-on-write, cache invalidation and last-use moves.
The common table replaces the map-only table. No second array per function
is needed.

## 4. Measurement method and Windows results

### Decision 208 — count live allocations

The owner chose requested live allocation bytes for acceptance. The
repository's first unsafe code is the `GlobalAlloc` implementation in
[tests/footprint.rs](../../crates/efe_interp/tests/footprint.rs). This
separate integration test executable has exactly one test because its
counter covers the process. The file denies unsafe code except on that
implementation. The libraries and CLI still forbid it.

The allocator delegates to `System`. It counts successful allocations
including zeroed ones, subtracts the layout size on deallocation, and
adjusts by the size difference only after a successful reallocation.
A failed reallocation leaves the old block live. The peak tracks the
highest requested live total, including build temporaries. Allocator
internals and a possible transient physical copy inside `System.realloc`
are outside this metric. Before measuring Efe, the same test exercises
allocation, growth, shrinkage, peak retention and release with a byte vector.

Each Efe fixture calls the same functions with three items to initialize
move analysis and shared type caches. It then builds one million items.
Empty `print()` lines signal the fixed-buffer test writer. The three
markers have identical interpreter overhead. The argument `n` stays live
until after the last marker.

1. Before calling `build`, read the starting count and reset the peak.
2. Once `build` returns and its frame is gone, record live and peak bytes
   minus that starting count. The completed value is still held.
3. Move the value to `consume`, verify the result, return and require
   the live count to equal the starting count exactly. The test also
   checks the expected output and zero copy-on-write copies.

The release gate checks both construction deltas before failing. The
non-generic chain must fit in 64,000,000 bytes including the terminal
`Nil`. The scalar list must fit in 16,000,000 bytes (decimal MB).
A 64-byte per-node payload with a separately allocated terminator would
still exceed this first limit. No empty-case subtraction or rounding is
applied. A cached type already held before construction contributes zero
to the delta. This replaces the earlier estimates based on field sizes.

### Process memory and ownership of review

Measure process bytes just before construction and just after taking
the live snapshot. Windows uses `Get-Process` private committed bytes.
Linux reads private clean plus private dirty pages from
`/proc/self/smaps_rollup` in KiB and multiplies by 1,024. The two OS
counters describe different things. An unavailable reading is reported
explicitly. Neither the process delta nor the build peak decides acceptance.

Process gaps deserve review because the allocator can round a 64-byte
allocation up to 80 bytes on Linux, and previous frees can change the
observed delta. Windows is the local development host. The owner measures
Linux process memory during the separate G3d PR review after G3c is
reviewed and merged. No WSL setup or GitHub Actions measurements.

### Windows x86-64 MSVC, Rust 1.95.0, release

For each row run a fresh process with one case. The identical test file
was compiled against a clean export of `main` at `513b886` and the G3d
working tree based on `d7dea5f`. Its SHA-256 was
`55b731b6d949f344f30754d17a4a89d630d0c632ce32dc967bcaa85f3df80e1a`.
All units are bytes. Start and after are absolute counter values. The
other columns are increases above the respective starting readings.

| Revision | One million items | Start | Live | Peak | After drop | Private delta |
|---|---|---:|---:|---:|---:|---:|
| main | Cons | 155,405 | 232,000,056 | 232,000,875 | 155,405 | 300,097,536 |
| G3d | Cons | 193,558 | 208,000,056 | 208,000,859 | 193,558 | 266,948,608 |
| main | i64 list | 158,699 | 130,331,720 | 130,332,488 | 158,699 | 168,615,936 |
| G3d | i64 list | 196,816 | 106,331,720 | 106,332,488 | 196,816 | 135,065,600 |
| main | Option list | 161,879 | 234,331,720 | 234,332,552 | 161,879 | 301,178,880 |
| G3d | Option list | 200,044 | 210,331,720 | 210,332,536 | 200,044 | 267,636,736 |
| main | Pair list | 162,149 | 354,331,720 | 354,333,017 | 162,149 | 469,315,584 |
| G3d | Pair list | 200,530 | 306,331,720 | 306,333,017 | 200,530 | 402,083,840 |
| G3d | i64 map | 199,337 | 165,052,016 | 165,052,723 | 199,337 | 193,912,832 |

**Findings.** The Windows process deltas exceed the G3d live amounts by
58,948,552 bytes for cons and 28,733,880 bytes for the i64 list. Record
these gaps for review. They do not represent leaked live allocations.
Every after-drop reading exactly matched its starting count.

The first type-site changes left all four comparable live counts unchanged.
The scalar change then removed three unused i64 slots per retained integer.
That saved 24,000,000 bytes on each of the first three workloads and
48,000,000 on the pair workload. On G3c, before the scalar change, the
same map test held 189,052,016 bytes. This `main` predates maps. The map
uses `m[i] = i` and shares the key and value payload.

Before compact storage, each cons node used 56 bytes for the shared enum
allocation, 96 bytes for two 48-byte field slots and 56 bytes for the
integer's own allocation. That is 208 bytes per node, plus the 56-byte
terminal node. On main the integer used 80 bytes, for 232 bytes per node.
The scalar list used a 72-byte header and 48 × 1,048,576 = 50,331,648 bytes
of slots on both revisions. Its million integer allocations contributed
80,000,000 bytes on main and 56,000,000 after shrinking the integer buffers,
for totals of 130,331,720 and 106,331,720. The saving came entirely from
each integer's allocation.

A vector of 16-byte general values at that capacity alone would cost
16,777,216 bytes. The compact `list[i64]` therefore stores raw eight-byte
integers. The same capacity takes 8,388,608 bytes plus the list header.

### Windows compact layout

| One million items | Live bytes | Build peak above start | Windows private delta | Returned to start |
|---|---:|---:|---:|---|
| Non-generic cons chain | 64,000,000 | 64,000,261 | 83,456,000 | Yes |
| `list[i64]` | 8,388,688 | 8,388,948 | 6,184,960 | Yes |
| Option list | 80,777,296 | 80,777,572 | 100,663,296 | Yes |
| Pair list | 72,777,296 | 72,778,009 | 83,861,504 | Yes |
| i64 map | 41,943,152 | 41,943,411 | 42,532,864 | Yes |

The typed `map[i64, i64]` inserts one million distinct `m[i] = i` pairs.
Live bytes divided by entry count are **41.943 bytes per entry** on G3d
against **189.052** on G3c, a **77.8% reduction** on this workload. The
average includes the entry array, open-addressing index, spare capacity
and retained values. A fresh map probe on each revision reproduced the
live totals and exact drop recovery. The map result is for review, with
no numeric acceptance limit.

The cons process delta exceeds its live bytes by 19,456,000. The list's
process delta is lower than its live bytes in this run. Process accounting
includes pages available for reuse before the baseline. Both differences
are observations for review. The acceptance test uses live bytes.

### Typed construction timing

Decision 199 requires one million typed `Option.Some` pushes and one
million typed generic list nodes to recover the pre-G3b2 cost within
measurement noise. The owner's Linux review of G3b2 measured a push
median of 0.787 s versus 0.696 s before G3b2, and a 3% cost for the
typed generic list. Windows results below beat the pre-G3b2 comparison
for both workloads. The owner's matching Linux check passed, as shown
in the Linux review section below.
Following G3c choice 21, the typed `push` fast path skips the carried-type
check only when the list's actual element type is settled. The prepared
type must match and the item must not require weak-number conversion.

Before the scalar allocation change, each release binary had one warm-up
and six measured launches, alternating G3b → G3c → G3d and the reverse.
Same Windows machine, same source per
case, one process at a time. CPU is `TotalProcessorTime`. Wall time includes
process startup and shutdown. The change includes both prepared type
entries and lazy construction of diagnostic strings.

| 1,000,000 iterations | G3b `7dd8ad8` | G3c `d7dea5f` | G3d first change |
|---|---:|---:|---:|
| Typed option pushes, median CPU seconds | 1.195 | 1.352 | 0.938 |
| Typed option pushes, median wall seconds | 1.323 | 1.424 | 1.007 |
| Typed generic cons, median CPU seconds | 1.422 | 1.461 | 1.078 |
| Typed generic cons, median wall seconds | 1.501 | 1.546 | 1.205 |

The push loop used `xs = push(xs, Option.Some(v: i))` with a typed
`list[Option[i64]]` and printed `1000000 Option.Some(v: 999999)`.
The generic chain used `Chain[i64]` and `Chain.Cons(head: i, tail: xs)`
directly in the loop, then printed the final head `999999`. These measurements
cover the direct typed paths only.

After the storage changes, a fresh Windows series used the same inputs,
one warm-up and six measured launches per binary. The benchmarks ran
without tests or training in the background.

| 1,000,000 iterations | G3b `7dd8ad8` | G3c `d7dea5f` | Compact G3d |
|---|---:|---:|---:|
| Typed option pushes, median CPU seconds | 0.844 | 0.961 | 0.375 |
| Typed option pushes, median wall seconds | 0.922 | 1.040 | 0.422 |
| Typed generic cons, median CPU seconds | 0.969 | 0.984 | 0.398 |
| Typed generic cons, median wall seconds | 1.035 | 1.060 | 0.444 |

### Quick training timing

The initial 300-step Tiny Shakespeare runs had byte-identical output and
ran in G3c, G3d, G3d, G3c order with no builds or tests in the background.

| Run | Revision | CPU seconds | Wall seconds |
|---|---|---:|---:|
| 1 | G3c | 38.91 | 40.63 |
| 2 | G3d | 42.84 | 44.64 |
| 3 | G3d | 41.67 | 43.69 |
| 4 | G3c | 36.31 | 38.00 |

G3d averaged 42.26 CPU seconds against 37.61 for G3c, about 12% longer
in this series. Later exploratory runs also had a large absolute shift
in the G3c reference, reaching 51.02 CPU seconds in the last comparison.
Direct floating-point widening and a specialized bf16 encoder did not
close the gap in those trials, so both experiments were removed. A
profile and fresh paired runs are needed to establish the cause and
clear the speed criterion.

#### Allocation calls during training

Both release builds used `CARGO_PROFILE_RELEASE_DEBUG=true` and the same
copy of `tests/footprint.rs`. Set `EFE_FOOTPRINT_REPORT=training` and
`EFE_FOOTPRINT_CORPUS` to the absolute corpus path, then run the existing
footprint test with `--nocapture`. The allocator checks itself and records
calls around steps 10 through 109 of the seeded 300-step quick program.
The markers use identical empty print operations. The training output
matched across the builds.

| Calls for 100 steps | G3c `d7dea5f` | Compact G3d | Change |
|---|---:|---:|---:|
| Allocation | 587,378 | 561,947 | −25,431 |
| Zeroed allocation | 4,100 | 4,100 | 0 |
| Reallocation | 13,011 | 13,011 | 0 |
| Total | 604,489 | 579,058 | −25,431 |

The compact build makes 4.2% fewer allocation calls in this window.
The counter is for call counts. Timed runs use the ordinary CLI without
allocator instrumentation.

#### Windows CPU profiles

Capture the G3c and G3d `efe.exe` binaries separately with WPR's
`CPU.Verbose` profile in file mode. Both are release builds with
`CARGO_PROFILE_RELEASE_DEBUG=true`. Run from the repository root with
`run target/g3d-quick.efe --seed 0` and keep each executable with its
matching PDB. The quick workload enables `QUICK` in
`examples/tiny_transformer.efe` and uses the same corpus for both runs.
The traces go in `target/g3d-g3c-cpu.etl` and `target/g3d-g3d-cpu.etl`.
Recording requires elevation on this Windows machine. The saved files
can be analyzed offline with PerfView. Use the sampled CPU stacks for
`efe` to compare the two revisions at function level. The speed gate
calls for four A-B-B-A comparisons after a fix.

PerfView resolved each `efe` process against its matching local PDB and
exported sampled CPU stacks by function. G3c had 33,384 samples and G3d
had 32,418. Both processes used `run target/g3d-quick.efe --seed 0`.
Neither run was pinned to a single core type. On this hybrid CPU the
pair cannot establish comparable elapsed CPU-time differences by
function. The table is retained as raw profiling evidence.
The table reports sampled CPU seconds. Exclusive time counts samples
in the function itself, including inlined work. Inclusive time counts
samples in the function or its callees. Inclusive rows can overlap.

| Function or module | G3c exclusive | G3d exclusive | G3c inclusive | G3d inclusive |
|---|---:|---:|---:|---:|
| `Interp::grad_op` | 0.000 | 0.000 | 18.426 | 15.892 |
| `Tape::backward` | 0.002 | 0.000 | 18.131 | 15.636 |
| `Tape::propagate` | 14.967 | 12.717 | 17.926 | 15.458 |
| `ops::binary` | 0.006 | 0.004 | 7.020 | 9.294 |
| `ops::matmul` | 3.188 | 6.671 | 3.900 | 7.415 |
| `builtins::call` | 0.303 | 0.241 | 4.019 | 4.343 |
| `value::convert` | 0.002 | 0.002 | 3.446 | 2.547 |
| Float binary iterator | 1.679 | 1.516 | 1.776 | 1.663 |
| Windows kernel, unresolved functions | 4.201 | 3.540 | 4.209 | 3.551 |
| C runtime, unresolved functions | 1.653 | 1.373 | 1.678 | 1.393 |

The forward `matmul` samples led to the faulty inner loop. The instruction
pointers in the WPR captures place 2,947 samples in the G3c `f32` inner
loop and 6,440 in the G3d equivalent. Both binaries process eight `f32`
outputs per SIMD iteration. The G3c loop uses a row pointer calculated
outside the vector loop. G3d recalculates the right operand address inside
each eight-output iteration, including the batch remainder on the
32-bit division path. The hot loops are at RVAs `0x76ba0` and `0x19aa0`
in the respective builds. The source arithmetic in the loop is the same.

The apparent 2.250 s reduction in `Tape::propagate` and the apparent
3.483 s increase in `matmul` are observations from this unpinned pair.
They do not support a causal time budget. The 2.9% lower total sampled
CPU time in this pair likewise measures only these two runs. The assembly
establishes the forward defect. Subtracting the apparent `matmul` cost
from the unpinned total would predict roughly a 10% gain after the fix,
which the paired measurements did not show.

#### Forward matrix multiplication fix

The G3c floating-point loop and the original G3d loop had the same
indexing and multiply-add expressions. G3c read the `Vec<usize>` shape
and `Rc<Data>` directly from a `Tensor` struct. G3d made `Tensor` an enum
for inline scalars. Its shaped variant stores the shape and buffer in an
`Rc<Array>` descriptor. The forward kernel began reading dimensions
through `shape()` and elements through `values_f32()` and `values_f64()`.
Those accessors match the tensor variant and delegate to the same `Data`
conversion for shaped operands. With the new accessors and representation
in the same function as the loop, the Windows release optimizer brought
part of the right-operand batch address calculation into the vector loop.
The assembly identifies the misplaced calculation. The measurements do
not isolate a single accessor or compiler pass as its trigger.

The fix reads shape and rank into locals, computes the batch offsets in
the caller, and passes three slices for one batch to a non-inlined
floating-point kernel. The kernel takes a right-hand row slice before
multiplying its elements. Its inputs contain no batch index or tensor
descriptor. The summation order is unchanged for both `f32` and `f64`.
For `f32`, the optimized vector loop at RVA `0x14020` loads from fixed row
bases, multiplies, adds, stores, and advances by eight columns. The
scalar tail uses the same row bases. The `f64` vector loop likewise
advances by four columns. Integer divisions in the helper are confined to
slice chunk-count setup before the loops. The pre-fix and fixed assembly
listings are kept in the local `target/g3d-analysis` directory.

| Related kernel | Check |
|---|---|
| Forward `f64` matmul | The original G3d SIMD loop also repeated the right-hand batch division and base calculation. The same fix removes both from the `f64` loop at RVA `0x141f0`. |
| Forward integer matmul | The original G3d release kept the batch remainder outside the column loop but repeated the right-row stride calculation inside it. G3c and the fixed G3d assembly both compute that stride outside the column loop. Integer inputs still use checked arithmetic and the per-element accessor. |
| Backward matmul | The sampled G3d dot product at RVA `0xadfa0` and gradient update at `0xae590` both use established row bases with only a column offset. Neither loop contains integer division. |
| Elementwise binary, comparison, and shift | Their `%` expressions implement broadcasting of the current element. The dividend changes on every iteration. |
| Softmax, reductions, cross entropy, and unembed | The source reads axis sizes, strides, or vocabulary width before iteration. Forward unembed calls the fixed matmul. Its backward rule uses position and vocabulary rows without a batch remainder. |

#### Paired speed after the fix

Four Windows A-B-B-A blocks compared G3c `d7dea5f` (A) with fixed G3d
(B). Both CLIs were optimized builds with `CARGO_PROFILE_RELEASE_DEBUG=true`
on Rust 1.95.0 x86-64 MSVC. Each invocation ran the same 300-step Tiny
Shakespeare quick program and corpus with seed 0. The runs were sequential
without recording, builds, or tests in the background. All 16 standard
outputs had the same SHA-256. The table gives process CPU seconds in run
order and the change in the two-run mean for each revision.

| Block | A | B | B | A | CPU mean change | Wall mean change |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 44.125 | 31.156 | 33.469 | 34.359 | −17.66% | −8.21% |
| 2 | 31.109 | 30.734 | 52.656 | 38.109 | +20.47% | +22.75% |
| 3 | 29.328 | 32.172 | 45.000 | 48.141 | −0.38% | −2.15% |
| 4 | 49.031 | 48.359 | 36.719 | 35.094 | +1.13% | +1.00% |
| Overall mean | | | | | +0.31% | +2.68% |

Mean CPU time was 38.662 s for G3c and 38.783 s for fixed G3d. Mean
wall time was 40.548 s and 41.636 s respectively. The large variation
between adjacent runs of the same binary makes the ordinary Windows
series inconclusive for decision 169's speed gate. The raw timestamps,
CPU and wall values, and output hashes are in `target/g3d-fixed-abba.csv`.

A separate four-block diagnostic used the same binaries and workload,
with both child processes pinned to group 0, logical CPU 4, a performance
core on the i7-13650HX. The process affinity was checked on every launch.
All 16 outputs also matched the ordinary series byte for byte.

| Block | A | B | B | A | CPU mean change | Wall mean change |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 35.781 | 36.953 | 36.266 | 35.281 | +3.03% | +3.98% |
| 2 | 34.984 | 34.703 | 34.297 | 33.516 | +0.73% | −1.02% |
| 3 | 32.984 | 33.578 | 34.234 | 33.141 | +2.55% | +3.10% |
| 4 | 34.328 | 35.422 | 38.422 | 37.469 | +2.85% | +3.24% |
| Overall mean | | | | | +2.30% | +2.33% |

The pinned mean was 34.686 s versus 35.484 s CPU time and 36.965 s versus
37.826 s wall time. All four pinned blocks were slower on CPU time.
Decision 212 left the gate to the Linux instruction-count review. G3c
executed the same training instructions as its baseline in the #27
review despite about 2% higher wall time. The raw pinned runs for G3d
before the accessor follow-up are in `target/g3d-fixed-abba-cpu4.csv`.

### Owner's Linux review of `5ad4b89`

The owner passed 998 debug and 999 release tests. The moves fuzzer ran
100,000 programs at seed `8675309` and the boundary fuzzer ran 200,000 at
seed `27182818`, with no differences. Every live total below matched
Windows, and every workload returned to its starting live bytes on drop.

| One million items | Live bytes | Linux process delta |
|---|---:|---:|
| Non-generic cons chain | 64,000,000 | 79,978,496 |
| `list[i64]` | 8,388,688 | 0 (reused pages) |
| Option list | 80,777,296 | 95,985,664 |
| Pair list | 72,777,296 | 79,982,592 |
| i64 map | 41,943,152 | 71,147,520 |

Decision 199 passed. The table gives median seconds for one million typed
operations.

| Workload | G3b | G3c | G3d |
|---|---:|---:|---:|
| `Option.Some` pushes | 0.883 | 0.892 | 0.488 |
| Generic cons nodes | 1.091 | 0.964 | 0.384 |

Decision 212 passed. Quick mode printed identical output, executed
527.57 billion instructions versus 587.01 billion on G3c (−10.1%),
and ran about 12% faster in four A-B-B-A pairs. All net instruction
savings came from forward `matmul`, which fell from 136.06 to 70.55
billion instructions. Outside `matmul`, G3d added about 6.1 billion
instructions (+1.35%). The new `Tensor::i128_at` accounted for 11.08
billion instructions, partly offset by 4.11 billion fewer in
`Data::i128_at`. That extra dispatch is a likely contributor to the
earlier Windows +2.3% gap. The counts identify the Linux work and do
not measure Windows layout costs directly.

### Windows same-core retest after resolving tensor reads

The follow-up reran four A-B-B-A blocks on the same logical CPU 4,
comparing the same G3c binary (`d7dea5f`) with the updated G3d release
build. Both used release debuginfo, the same quick-mode program and
corpus, and seed 0. Every launch checked its process affinity. All 16
outputs matched the prior quick-mode output byte for byte.

| Block | G3c CPU s | G3d CPU s | G3d CPU s | G3c CPU s | CPU mean change | Wall mean change |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 35.234 | 34.797 | 33.781 | 35.000 | −2.36% | +3.46% |
| 2 | 34.969 | 34.062 | 35.359 | 35.219 | −1.09% | −1.43% |
| 3 | 34.359 | 34.062 | 33.953 | 34.062 | −0.59% | −2.45% |
| 4 | 34.172 | 34.203 | 33.484 | 33.891 | −0.55% | +3.35% |
| Overall mean | | | | | −1.16% | +0.69% |

The CPU means were 34.613 s for G3c and 34.213 s for G3d. Wall means
were 38.055 s and 38.319 s respectively. CPU time improved in every
block. Wall time went both ways, with a 0.264 s higher overall mean.
The raw runs are in `target/g3d-resolved-abba-cpu4.csv`.

## 5. Compact storage decisions

1. Store rank-zero values inline with their dtype and weak flags. The
   shaped tensor descriptor also holds tape marks when autodiff tracks a
   scalar. Reshaping can share the tensor element buffer and updates still
   copy on write. Ordinary range bounds use a shared pair to keep the
   general value size at 16 bytes.
2. Pack settled `list[i64]` values as `Vec<i64>`. A typed literal or a
   list whose unknown type settles can use the packed storage. General
   values retain their weak markers until conversion. Both list
   representations use the same visible equality and map key encoding.
3. Store up to two fields inline, with a vector for larger records.
   A two-field enum uses 48 bytes for the payload and 16 bytes for the
   `Rc` header on x86-64. A normal unit test checks the combined layout,
   including padding, on 64-bit targets. A non-generic fieldless variant
   is prepared when loading its construction site, so the chain's `Nil`
   is already live at the start of measurement. Drop walks the fields
   iteratively.

## 6. Verification and reproduction

Run locally from the root with the pinned compiler. The standard debug
suite skips the dedicated measurement. Run the debug smoke check explicitly.

```sh
cargo fmt --all --check
cargo clippy --locked -p efe_interp --all-targets -- -D warnings
cargo test --locked -p efe_interp --test footprint -- --ignored --nocapture
cargo test --locked --workspace -j 2
cargo test --locked --release -j 2 -p efe_interp -p efe_cli
```

For the direct comparison below, use a clean temporary export of the
intended main revision. Keep all generated files under `target/`. This
example uses Bash, including Git Bash on Windows. Replace the pinned
revision with the reviewed main commit when repeating the comparison.

```sh
set -eu
mkdir -p target
ref=$(mktemp -d target/g3d-reference.XXXXXXXX)
git archive --output="$ref/source.tar" 513b886 Cargo.toml Cargo.lock crates std examples
tar -xf "$ref/source.tar" -C "$ref"
probe=crates/efe_interp/tests/footprint.rs
cp "$probe" "$ref/$probe"
cmp "$probe" "$ref/$probe"
for manifest in "$ref/Cargo.toml" Cargo.toml; do
    echo "$manifest"
    for case in cons ints options pairs; do
        EFE_FOOTPRINT_REPORT="$case" cargo test --locked --release \
            --manifest-path "$manifest" -p efe_interp --test footprint -- --nocapture
    done
done
EFE_FOOTPRINT_REPORT=map cargo test --locked --release -p efe_interp --test footprint -- --nocapture
unset EFE_FOOTPRINT_REPORT
cargo test --locked --release -p efe_interp --test footprint -- --nocapture
```

Report mode selects one workload and retains the value and drop checks.
The last command applies both live byte limits. Windows release results
are listed above. With the forward matrix multiplication fix, the full
debug workspace run passed 998 tests. Its one ignored allocator test
also passed when run explicitly. The interpreter and CLI release run
passed all 261 tests, including the memory gate. The full MNIST run at
seed 0 matched G3c byte for byte
and reached 94.95% test accuracy. The full 3,000-step Tiny Shakespeare
run at seed 0 also matched byte for byte, including the generated text.
Its training loss was 1.9564474 and its held-out loss was 2.104634.

The Linux process counter parser passed a synthetic input check on Windows.
The owner's Linux process measurements are recorded above. The compact
build passed 20,000 release boundary fuzz cases and
20,000 move-analysis fuzz cases with the default seeds.

## 7. Related docs

[Decisions 169, 181, 199, 204 and 208–212](../../memory/MEMORY.md),
[G3b2 runtime checks](2026-12-18-g3b2-run-time-checks.md),
[G3c maps](2026-12-19-g3c-maps.md), and
[the G3d handoff in PR #28](https://github.com/mertefesensoy/efe/blob/f9bf06e/docs/self-hosting/runtime.md).

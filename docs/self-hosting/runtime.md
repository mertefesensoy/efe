# From collections to a compiler written in Efe

[Project handoff](../../HANDOFF.md) · [Compiler](compiler.md) · [Training](training.md)

## Reviewed G3c baseline

The implementation at [`d7dea5f`](https://github.com/mertefesensoy/efe/tree/d7dea5f)
merged in [PR #27](https://github.com/mertefesensoy/efe/pull/27) as
`1943174`. The owner signed off all 24 choices on Linux (decision 210).
The [G3c record](../implementations/2026-12-19-g3c-maps.md) has the choices,
the verification results and the repeated-key TODO for decision 190.

Three choices deserve particular attention.

1. **Choice 22.** A missed lookup from untyped code has to validate the
   key. For a map with string keys, `has(u(m), 1)` must report a type
   error when `u` hides the type. Returning `false` would conceal the bug.
2. **Choice 5.** An index into an unknown value may be a map key. Delay
   the integer check until the base is known. If that base is a list, name
   the actual non-integer index type.
3. **Choice 23.** The fixed FNV-1a encoding uses a variant position and
   fields, without process-local declaration IDs. Follow the
   [G3c README](https://github.com/mertefesensoy/efe/blob/d7dea5f/README.md#what-running-does)
   when writing a second implementation. A hash collision still needs an
   equality comparison. Reproduce the encoding on a small vector of keys
   before trusting native lookups.

### Semantics to keep across representations

| Feature | Observable behavior | Regression to try |
|---|---|---|
| Generic values | `Option[T]` and `Result[T, E]` are ordinary Efe enums. A user declaration can hide a prelude name. Generic bodies are checked once, with `eq` and `key` bounds. | Use `get` without spelling `Option` anywhere. The returned enum still needs its layout in IR. |
| Lists | Give numeric lists a `list[i64]` context to distinguish them from tensor literals. `push`, `pop`, `insert`, `remove` return a new value. Assign the result. | Append to the list being iterated. The loop visits only the original elements. Check alias contents and copy counts. |
| Maps | `[:]` needs context. `m[k]` and `remove` fail on a missing key. `get` returns an option. `get_or` is Efe code. A key cannot contain floats. Maps cannot themselves be keys. | Compare `m[w] = get_or(m, w, 0) + 1` with a prefilled counter. Group into lists through a field and through a local. |
| Order | `keys` and `values` follow insertion order. Replacement preserves position. Reinsertion after removal appends. Equality ignores order. | Check two maps inserted in opposite orders. Test repeated literal keys known at compile time and computed duplicates at runtime. Only the latter keep the last value at the first position. |
| Iteration | `for x in xs` walks a list by value. `chars(s)` produces one string per code point. A direct `for k in m` is rejected. | Iterate `for k in keys(m)` while changing `m`. Include a multibyte string key. |

### Reproduce the review

Run in a checkout containing G3c. Start with [the workspace checks](../../HANDOFF.md#verification-before-a-pr).
These extra commands exercise the cases whose cost or depth changes in release.

```sh
cargo test --release -p efe_interp --test maps -- --test-threads=1
cargo test --release -p efe_interp --test moves --test lists --test enums --test carried
cargo test --release -p efe_parser -p efe_resolve -p efe_check -p efe_ir --test stack
```

For longer differential tests on Linux, run the following from the root.

```sh
EFE_MOVEFUZZ=20000 cargo test --release -p efe_interp --test movefuzz
EFE_MOVEFUZZ=20000 EFE_MOVEFUZZ_SEED=12345 cargo test --release -p efe_interp --test movefuzz
EFE_BOUNDARYFUZZ=20000 cargo test --release -p efe_interp --test boundaryfuzz
EFE_BOUNDARYFUZZ=20000 EFE_BOUNDARYFUZZ_SEED=987654321 cargo test --release -p efe_interp --test boundaryfuzz
```

PowerShell uses `$env:EFE_MOVEFUZZ = "20000"` and the same Cargo command
without the assignment. Use a fresh shell or clear the variables afterwards.
Keep any failing seed, generated program and first diagnostic. The
[moves fuzzer](../../crates/efe_interp/tests/movefuzz.rs) compares executions
with moves enabled and disabled. The [boundary fuzzer](../../crates/efe_interp/tests/boundaryfuzz.rs)
compares typed programs with untyped twins, including the line of failure.

G3c adds a million distinct typed inserts with map type tracking enabled
and disabled, a million-entry map built twice, compared, printed and
dropped, and a million levels of untyped nesting. Run heavy measurements
in isolation. The debug entry-count test is smaller. The
[map tests](https://github.com/mertefesensoy/efe/blob/d7dea5f/crates/efe_interp/tests/maps.rs)
contain the exact workload and timing bound. The test switch that disables
map type tracking is only for cost comparisons.

## G3d — compact values

The [G3d record](../implementations/2026-12-19-g3d-compact-values.md) has
the implementation, Windows measurements and Linux review checklist.
Decisions 208 and 209 settle the live allocation metric and compact Rust
layout. Decision 212 supplies the Linux instruction-count rule for
training speed. The descriptions below preserve the G3c baseline and the
implementation plan that led to G3d.

### What occupied memory in G3c

- [value.rs](../../crates/efe_interp/src/value.rs) stores a scalar as
  `Value::Tensor`. `Tensor` has shape and shared storage even at rank zero.
  `Data` already uses dtype-specific vectors for tensor elements. A plain
  `Vec<Value>` still reserves room for the largest variant on every item.
- `Value::Enum` points to `EnumVal` with a definition, variant index,
  `Vec<Value>` fields and optional carried type. Structs and layers use
  `Rc<Agg>` with field vectors. A two-field cons cell therefore pays for
  two general values plus allocations. Non-generic enums use declaration
  identity and need no type arguments.
- `ListVal` holds `items`, an element type and a cached converted copy.
  [carried.rs](../../crates/efe_interp/src/carried.rs) shares runtime type
  nodes. [checks.rs](../../crates/efe_interp/src/interp/checks.rs) walks
  values against targets without recursive descent. Changing a list must
  invalidate its converted copy through `changed()`. Check the map cache too.
- On G3c, [map.rs](https://github.com/mertefesensoy/efe/blob/d7dea5f/crates/efe_interp/src/map.rs)
  stores entries and a separate open-addressing index.
  [interp/maps.rs](https://github.com/mertefesensoy/efe/blob/d7dea5f/crates/efe_interp/src/interp/maps.rs)
  prepares site metadata indexed by function and value at load time.
  Use that as the starting point for removing repeated type work.

### G3d implementation plan

1. Add the probes and publish before numbers. Record size and alignment of
   `Value`, `Tensor`, `EnumVal`, `Agg` and `ListVal`, then count the buffers
   and shared allocations that those sizes exclude. Establish separate
   construction, traversal, formatting and destruction measurements.
2. Put list reads, iteration, updates and extraction behind a small set of
   operations. Compare typed scalar storage with a general storage fallback.
   A typed million-element `i64` payload alone is 8,000,000 bytes. Reserve
   the rest of the budget for capacity, headers and type metadata. Test
   empty lists, slices, growth, aliases and a weak list gaining a type.
3. Compare compact field slots with indirect storage for larger values.
   Sketch a cons node, a unit variant, an `Option[i64]`, a two-field struct,
   a nested generic and a tensor-bearing layer in bytes. Include allocation
   count, alignment, ownership and iterative destruction. Reject a proposal
   that reaches the node target by making common layer operations copy.
4. Resolve a closed list or enum construction site's type once on load.
   Elide redundant comparison on a typed `push` only if the incoming value
   is statically safe **and** the actual carried element is settled. A
   generic constructor can leave it unknown even at a typed use. Establish
   the type before accepting a fast path. Test a subsequent invalid untyped
   insert. Preserve conversion and bounds errors before mutating the value.
5. Audit [list operations](../../crates/efe_interp/src/interp.rs), equality,
   indexing, match binding, formatting, hashing and [liveness](../../crates/efe_interp/src/moves.rs).
   Test last uses through locals, helpers, fields, indices and `get_or`.
   Shared values, including tensors saved for gradients, remain unchanged
   after a write. Check `Stats::copies` as well as elapsed time.
6. Preserve weak integer ranges, single rounding of weak floats, labels such
   as the offending item and the distinction between implicit adoption and
   explicit conversion. Verify that moving a value never exposes a moved
   slot or field to an Efe program. Run the differential suites above.

### Evidence sheet

Collect separate rows for Linux and Windows. Keep the exact commit and
compiler flags for every binary. A pair of runs means identical inputs on
the same idle host. Alternate order, warm up both executables, record CPU
and wall time, report medians and spread, and repeat inconclusive pairs.

| Workload | Acceptance or purpose |
|---|---|
| 1,000,000 nodes of G2a's **non-generic** `List.Cons(head: i64, tail: List)` | At most 64 bytes per node. Preserve the [two-list equality and print test](../../crates/efe_interp/tests/enums.rs) separately. |
| 1,000,000 items in `list[i64]` | At most 16 MB. Record raw bytes to make the MB convention explicit. |
| Small structs, generic list, million-entry map | Report bytes per item, capacity and load. Include removals, tombstones and compaction for maps. No additional numeric limits agreed. |
| 1,000,000 typed `Option.Some` pushes and a typed generic list | Recover the pre-G3b2 cost within measurement noise. Decision 199 reports Linux medians of 0.787 s vs 0.696 s for pushes and a 3% cost for the generic list. |
| MNIST, quick and full Tiny Shakespeare | Seed 0 MNIST 94.95%, byte-identical text runs against the same-platform baseline and no quick-mode slowdown. See [training checks](training.md#reference-runs). |

For the memory gates, use the dedicated test from decision 208. Take the
live allocation delta from just before construction until the completed
value is held. Divide by the live item count for a per-entry result.
Report the peak and process delta separately, and verify exact live-byte
recovery after drop. The existing enum stress test holds two lists and
printed text. Its high water mark cannot establish bytes per node.

### Inputs for the first measurements

Run each program in its own process. For both memory probes, sample just
after the loop while `xs` is still live. Printing only the head or the last
item keeps formatted output small. For an empty control, replace the loop
bound with zero and remove any call to `last`. Keep the original stress
tests as separate correctness checks.

**Non-generic cons cells** — The final head should be `999999`.

```efe
enum List {
    Cons(head: i64, tail: List),
    Nil,
}

fn main() {
    let mut xs = List.Nil;
    for i in 0..1000000 {
        xs = List.Cons(head: i, tail: xs);
    }
    match xs {
        List.Cons(head, tail) => print(head),
        List.Nil => print("empty"),
    }
}
```

**Scalar list** — The expected length and last item are `1000000 999999`.

```efe
fn main() {
    let mut xs: list[i64] = [];
    for i in 0..1000000 {
        xs = push(xs, i);
    }
    print(len(xs), last(xs));
}
```

**Typed push cost** — The last element should be `Option.Some(v: 999999)`.

Use the merged G3c revision for the immediate before/after comparison.
For decision 199 also reproduce [G3b at `7dd8ad8`](https://github.com/mertefesensoy/efe/commit/7dd8ad8),
the pre-carried-types reference in the [G3b2 timing record](../implementations/2026-12-18-g3b2-run-time-checks.md).
A comparison against only a newer `main` could hide the original regression.
Re-run the owner's exact benchmark where available. This minimal input
isolates the typed loop for development.

```efe
fn main() {
    let mut xs: list[Option[i64]] = [];
    for i in 0..1000000 {
        xs = push(xs, Option.Some(v: i));
    }
    print(len(xs), last(xs));
}
```

Save as `target/handoff-push.efe` after building and run
`cargo run --release --bin efe -- run target/handoff-push.efe`. For timing,
invoke the built release binary directly. Keep the generic and untyped
workloads separate so a gain on one cannot mask a regression on another.

## G4 — modules and general file I/O

The owner approved [the G4 plan](../implementations/2026-12-20-g4-modules-and-file-io.md)
and decisions 214–223. Use entry-rooted, case-exact dotted imports and keep
`std` for toolchain modules. The plan records the driver arguments, file API,
effect checks, and acceptance tests.

### Modules

Slice 1 resolves entry-rooted imports and initializes each module once in
dependency order. The source bundle gives every file a disjoint byte range
and maps spans back to file-local positions. IR uses dotted module labels.
The [module tests](../../crates/efe_cli/tests/modules.rs) cover the two-file
case, aliases and visibility, the shared initializer in a diamond, exact
case, cycles, and diagnostics in imported files.

Slice 2 uses the resolver's call edges to select reachable prelude bodies
in declaration order. The linker appends them in the prelude namespace
and maps their spans with `PreludeSegment`. The [prelude tests](../../crates/efe_ir/src/prelude.rs)
check transitive reachability through an import and link every Efe
prelude body in one verified image (G3b choices 13 and 14).

### Files and the first backend driver

`load_idx` and `load_bytes` remain available for datasets. The G4 APIs are
`read_text`, `read_bytes`, `write_text` and `write_bytes`.

The driver takes arguments after `--` and can return `Err(e)` for exit 4.
Whole-file I/O returns `Result` with the prelude's `FileIoError`. Read and
write failures include a portable `FileIoKind` and the OS message. Data paths
resolve from the process working directory. Writes stage bytes beside the
destination and publish them on success, with no sync to disk. The checker
follows resolved call edges, and the interpreter guards unresolved calls
from module initialization and differentiation.

Use `same_bytes` for whole-buffer equality. It returns `false` for
different lengths before comparing contents. Use `bytes_to_list` and
`list_to_bytes` to convert between `list[u8]` and `tensor[u8; _]`. Pack `list[u8]` before
an Efe binary-output program. It comes right after the Efe reader, ahead
of Efe's own assembler and PE executable writer (decision 232).

**Exit test** — Run a two-module Efe utility from another directory. Read
a golden IR file as text, write it unchanged, and compare bytes. Test
empty input, a Unicode path, invalid UTF-8, missing input and a write
failure. Exercise embedded zero bytes in the binary file API tests.
Ensure diagnostics name the right source, the previous valid output
survives the write failure and the exit status is observable by a build
script. The [pre-freeze plan](pre-freeze.md) covers the directory cache
and the other changes that land before the IR candidate.

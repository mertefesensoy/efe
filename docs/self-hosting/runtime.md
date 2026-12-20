# From collections to a compiler written in Efe

[Project handoff](../../HANDOFF.md) · [Compiler](compiler.md) · [Training](training.md)

## Close the maps review first

The implementation at [`d7dea5f`](https://github.com/mertefesensoy/efe/tree/d7dea5f)
is in [PR #27](https://github.com/mertefesensoy/efe/pull/27). The
[record, sections 5 and 6](https://github.com/mertefesensoy/efe/blob/d7dea5f/docs/implementations/2026-12-19-g3c-maps.md)
contains 24 choices and the Windows measurements. Review the exact head,
including any fixes after that commit. Preserve the owner's Linux review
before merging (decision 207). CI alone cannot supply that sign-off.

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

**First decision with the owner.** Agree how to count live bytes, spare
capacity and allocator overhead on both operating systems. Then compare a
packed scalar list and a compact field representation on paper before
changing the interpreter. The accepted targets come from decisions 169,
170, 181 and [199](https://github.com/mertefesensoy/efe/blob/d7dea5f/memory/MEMORY.md#L1607-L1615).
No machine ABI follows automatically from a Rust storage choice.

### What occupies memory today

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

### Proposed implementation sequence inside the G3d PR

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

For a first memory estimate, hold one structure live, subtract a matched
empty run and divide the difference by live items. Repeat at several sizes
to see capacity jumps. Compare against an explicit accounting of reachable
allocations, counting shared buffers once. Record process peak separately.
The existing enum stress test holds two lists and printed text. Its high
water mark cannot establish bytes per node.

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

**Settled** — Dotted names for module paths. Efe code needs to read IR and
write assembly. **Open** — Declaration and import syntax, visibility,
module roots, relative paths, cycles, text and binary I/O signatures,
failure reporting, overwrite behavior and how a program receives paths.

### Modules

1. Start with a two-file example. Decide how a dotted path maps to a file,
   how to distinguish modules from fields, methods and enum variants,
   and how public names interact with prelude shadowing. Cover identical
   basenames, duplicate imports, cycles and missing modules.
2. Give every source stable identity before combining span tables. Today
   two declarations at byte zero in separate files would have the same
   offset. Carry file identity through resolution, type tables, lowering,
   runtime errors and IR locations. Keep the source buffers alive for
   borrowed names. Test CRLF, Unicode and a diagnostic inside an import.
3. Replace the transitive prelude body text search in
   [`prelude_functions_used`](../../crates/efe_ir/src/lib.rs) with edges
   from resolved uses. Today `lower_source` appends selected bodies,
   resolves them with `resolve_linked` and maps spans with `PreludeSegment`.
   Preserve prelude isolation. Add one test linking all Efe prelude bodies
   together, including those no example calls (G3b choices 13 and 14).
4. Make module discovery and initialization deterministic. Test a diamond
   importing one shared global, shuffled discovery order and a build in
   another directory. Preserve independent `efe check a.efe b.efe` behavior
   unless a CLI change is explicitly chosen.

### Files and the first backend driver

`load_idx` and `load_bytes` already take string paths. `bytes`, `from_utf8`
and `from_utf8_lossy` bridge text and bytes. These support today's datasets.
There is no general writer, and `main` currently takes no arguments.

Choose how Efe receives input and output paths before designing a driver.
A small whole-file API that returns `Result` is one candidate. Decide on
UTF-8 validation, binary round trips, partial writes and replacement of an
existing output. Keep module search rules separate from data paths relative
to the process working directory. Define whether file effects can occur in
initializers or differentiated functions. A compiler must never emit a
successful-looking partial artifact after an error.

**Exit test** — Run a two-module Efe utility from another directory. Read
a golden IR file, write it unchanged, and compare bytes. Repeat with an
empty file, embedded zero bytes on the binary path, a Unicode path, invalid
UTF-8 on the text path, missing input and a write failure. Ensure diagnostics
name the right source, the previous valid output survives the chosen failure
policy and the exit status is observable by a build script. Then move to
[the IR contract](compiler.md).

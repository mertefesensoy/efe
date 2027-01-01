# Pre-freeze changes and the IR contract

The owner verified the merged G4 fixes on Linux at `4ea6993`. This is the
starting point for the follow-ups. The three pre-freeze changes get separate
PRs. Base each on `main` and keep its tests and measurements with the change.

| PR | Scope | Acceptance |
|---|---|---|
| 1 · Repeated integer keys | Extend decision 190's move analysis | Repeated list and map keys run in linear time with moves enabled. Moves on and off agree on output and runtime errors. |
| 2 · Match checking | Fold typed known integer expressions and maintain coverage intervals incrementally | Existing diagnostics are byte-identical. New pattern errors name the failing operation and values. Recheck 20,000, 40,000 and 80,000 arms. |
| 3 · Directory-listing cache | Cache exact directory names for each entry-file load | Enumerate each directory once per load. Loading scales linearly at 1,500, 3,000 and 6,000 modules. |
| 4 · IR freeze candidate | Header, written grammar, metadata audit and goldens | The printer emits the candidate format and every fact the backend needs is accounted for. |
| 4a · Exact float rounding | One integer-only decimal-to-float routine for every float type, in the interpreter and the checker's range check (decision 246) | It matches Rust's parse on `f32` and `f64`, and is right at every midpoint, limit and smallest subnormal of `f16`, `bf16` and the `f8` types. |
| 4b · Items entering lists and maps, and constraints | Check a value whose own type leaves something open against the static item type, on every way in (decision 254). Print and check `where E: float`, and settle containers that carry no item size (decision 255). | A size-3 tensor no longer enters size-2 items, an untyped caller can't pass an `i64` tensor to a float-only function, and the specification says exactly when an item's static size holds. Typed loops keep today's IR and speed. |
| 4c · Float bits and wrapping | `to_bits`, `from_bits` and wrapping `+`, `-` and `*`, which the runtime in Efe needs (decision 284) | Every bit pattern survives, wrapping matches Rust, and the random generator and the map's hash written in Efe match the Rust ones. |
| 4d · Moves change nothing | The interpreter keeps the type and sizes of a value that moved out, so a later check still sees them (decision 292) | A program gives the same result and the same errors with moves on and off, on structs and layers with sizes too, and loops of appends stay linear. |
| 4e · Order of constants | A constant is computed after everything the functions it calls can read, and a constant of type `()` works (decisions 293 to 296) | Random programs with constants, functions, layers and modules in any order run or give a proper error, and the verifier checks the order. |
| 4f · Large integers | Loops run over every integer of a range, an integer is rounded once to a float, a size past `i64` fits nothing, and the sign of a zero no longer depends on the platform (decisions 297 to 304) | Loops match a model for every pair of integer types at their limits, and conversions to every float type match exact arithmetic beside every midpoint. No golden changes, and typed loops keep their speed. |
| 4g · Keys of another type | A lookup in a map refuses every key that a write refuses (decision 305) | Every pair of a map and a key of any kind gives the same with a lookup as with a write, but for the one exception. Typed lookups keep their speed. |
| 4h · Types at any depth, and the order of map values | Compare types at any depth without recursion, and the values of two maps from first to last (decisions 308 and 310) | Values of a million levels work, and wrong types are refused at 255 to 2,000 levels. |
| 4i · `remove` of an unknown value | `remove` of a value of unknown type prints `unknown` and takes any key, and a wrong kind of container is a proper error (decision 312) | Every built-in runs on every kind of value of unknown type: no result differs from its printed type, and none gives an internal error. |
| 4j · The type of an untyped number | The value alone decides whether an untyped integer is an `i64` or a `u64` (decision 313). Untyped arguments settle an element type together (decision 314), and an integer `@` is exact (decision 315). | The run gives what the checker folds, on random chains of operators around 2^63, for numbers and tensors. Every pair of untyped arguments settles the same type in both orders, also inside containers. At every place, a type that names `E` does what the type written out does. |
| 5 · Efe IR reader | Parse, check and reprint the candidate format in Efe | Every golden parses and reprints byte for byte. Declare `efe-ir 1` frozen when this passes. |

Open each change as its own PR for the owner's Linux review before merging.
Merge PR 2 before generating PR 4's goldens because match checking can change
the IR that programs produce. PR 1 changes move analysis inside the interpreter,
so it can proceed independently of the freeze candidate, as can PR 3. The Efe
reader follows the freeze candidate. PRs 4a and 4b came out of PR 4's audit.
Both must merge before PR 5: 4b changes what the IR contains, and 4a makes
the interpreter do what the specification says. They don't depend on each
other.

After the Efe reader come packed `list[u8]` (decision 223), Efe's own PE executable
writer and its assembler. The [independent toolchain](compiler.md#independent-toolchain)
section explains the plan (decision 232). The release workflow comes with [version 0.1.0](compiler.md#version-010).

All of these PRs have merged into `main`, each after its Linux, Windows, macOS
and Rust 1.85 CI jobs passed. #32, #33, #35 to #41, #43 to #45, #47 and #48 also
passed the owner's Linux review. PR 5's reader passes the gate below, and its last
commit declares `efe-ir 1` frozen.

**Next action:** the rest of the backend, in waves (decision 373). Next in [this order](compiler.md#the-order-of-the-pull-requests) is
step 6 of the backend's increment 2, random programs, row 14. [Version 0.1.0](compiler.md#version-010) is public, and [the four READMEs begin with its
downloads](../implementations/2026-12-26-get-started.md). What is left of its order is the website, for which the owner brings the design.
The next release follows [Making a release](../../release/README.md).
**The independent toolchain:** step 6 is the last of [six
steps](backend.md#what-increment-2-needs), and what it needs stands in the records of [step
1](../implementations/2026-12-26-backend-whole-numbers.md#7-what-steps-2-to-6-need),
[step 2](../implementations/2026-12-28-backend-match-for-blocks.md#7-what-is-done-and-what-comes-next),
[step 3](../implementations/2026-12-29-backend-globals-weak-integers.md#7-what-is-done-and-what-comes-next) and
[step 4](../implementations/2026-12-29-backend-floats.md#7-what-is-left). The tracks of the
toolchain come as pull requests of their own. Rows 1 to 13 and 15 are done: the documents, [the fix of F19](../implementations/2026-12-25-put-back.md),
a bug of the interpreter, [packed `list[u8]`](../implementations/2026-12-24-packed-byte-lists.md),
[the executable writer](../implementations/2026-12-24-pe-writer.md),
[the assembler](../implementations/2026-12-24-assembler.md),
[its check against `llvm-mc`](../implementations/2026-12-26-llvm-mc-check.md),
[increment 1 of the backend](../implementations/2026-12-24-backend-increment-1.md),
[the assembler's SSE instructions](../implementations/2026-12-26-sse-instructions.md),
[whole numbers in the backend](../implementations/2026-12-26-backend-whole-numbers.md),
[`match`, `for` and the block counter](../implementations/2026-12-28-backend-match-for-blocks.md),
[globals and numbers without a type](../implementations/2026-12-29-backend-globals-weak-integers.md),
[`f32` and `f64`](../implementations/2026-12-29-backend-floats.md), [their text](../implementations/2027-01-01-backend-float-text.md) and
[the math functions](../implementations/2026-12-24-runtime-math.md).

| PR | Merged as | Merge commit |
|---|---|---|
| 1 · Repeated integer keys | [#31](https://github.com/mertefesensoy/efe/pull/31) | `062380d` |
| 2 · Match checking | [#32](https://github.com/mertefesensoy/efe/pull/32) | `6895a2a` |
| 3 · Directory-listing cache | [#33](https://github.com/mertefesensoy/efe/pull/33) | `ebfe25c` |
| 4 · IR freeze candidate | [#35](https://github.com/mertefesensoy/efe/pull/35) | `b6650ec` |
| 4a · Exact float rounding | [#36](https://github.com/mertefesensoy/efe/pull/36) | `70ba538` |
| 4b · Items entering lists and maps, and constraints | [#37](https://github.com/mertefesensoy/efe/pull/37) | `67fcffe` |
| 4c · Float bits and wrapping | [#38](https://github.com/mertefesensoy/efe/pull/38) | `c2b4fcb` |
| 4d · Moves change nothing | [#39](https://github.com/mertefesensoy/efe/pull/39) | `5b77156` |
| 4e · Order of constants | [#41](https://github.com/mertefesensoy/efe/pull/41) | `17c4f1f` |
| 4f · Large integers | [#43](https://github.com/mertefesensoy/efe/pull/43) | `a24b0b4` |
| 4g · Keys of another type | [#44](https://github.com/mertefesensoy/efe/pull/44) | `4ea7d75` |
| 4h · Types at any depth, and the order of map values | [#45](https://github.com/mertefesensoy/efe/pull/45) | `a84474a` |
| 4i · `remove` of an unknown value | [#47](https://github.com/mertefesensoy/efe/pull/47) | `1b29a85` |
| 4j · The type of an untyped number | [#48](https://github.com/mertefesensoy/efe/pull/48) | `bfaf3aa` |
| 5 · Efe IR reader | [#40](https://github.com/mertefesensoy/efe/pull/40) | `d9fe969` |

## PR 1 · Repeated integer keys

Decision 190 recognizes the same SSA value or unchanged mutable slot.
Each occurrence of `i % 100` gets a different SSA value today. Extend key
identity in [moves.rs](../../crates/efe_interp/src/moves.rs) to recognize
structurally identical fixed-width scalar integer `+`, `-`, `*`, `/`, `%`,
`&`, `|`, `^`, `<<`, `>>` and unary minus. Compare the exact opcode and
type, ordered operand identities, and the existing version of any mutable
input. Preserve evaluation order and evaluate each occurrence as before,
including its runtime checks. Keep the existing conservative alias rule for
different nonconstant keys.

Cover the owner's original and follow-up reproducers.

```efe
xs[i % 100] = push(xs[i % 100], i);
m[i % 100] = push(get_or(m, i % 100, []), i);
xs[(i + 1) % n] = push(xs[(i + 1) % n], i);
xs[i & 7] = push(xs[i & 7], i);
m[i % 10 + 1] = push(get_or(m, i % 10 + 1, []), i);
```

Run each with moves on and off at increasing iteration counts. Compare
output, errors and copy counts, and measure release scaling. The moved path
should avoid copying the growing list on each iteration. Include distinct
keys, changes to mutable operands between uses, effectful calls as keys or
operands, and checked arithmetic failures. Extend the moves fuzzer with
repeated-expression forms and record its seeds and program counts.

**TODO for a later change** — Recognize equivalent string-key construction
from `str(k)`, f-strings and concatenation. Keep this reproducer as the
regression case for that change.

```efe
g[str(k)] = push(get_or(g, str(k), []), v);
```

## PR 2 · Match checking

### Typed known constants

Extend [the match checker's constant lookup](../../crates/efe_check/src/patterns.rs)
to fold arithmetic, bitwise operations and shifts over immutable typed
integer constants. Follow resolved binding identity and the type chosen by
the checker at each operation, including that type's width, signedness
and intermediate overflow rules. Keep this path separate from the weak
constant evaluator's default-width rules.

For example, given `let a: u8 = 1;`, `let c: u8 = a + 9;` can name a
pattern value of 10. Keep the existing IR forms for folded patterns. When
a pattern requires a known constant and evaluating it fails, report the
failing operator and operand values, for example `250 + 9` overflows
`u8`. Apply the same rule to range bounds. An initializer whose value is
never required as a known constant keeps its existing evaluation behavior.

Test chained and parenthesized bindings, shadowing, local and imported
typed constants, signed and unsigned boundaries, overflow in an
intermediate operation, division by zero, and shift counts. Cover mutable
bindings and other values that still require runtime evaluation. Compare
successful folds with interpreter results.

### Incremental integer intervals

Keep a sorted set of disjoint, merged intervals. A predecessor lookup
answers whether the current integer range is covered. An insertion merges
only adjacent and overlapping intervals. Use that same set for
exhaustiveness and gap reporting. Keep source-ordered alternatives and
spans for diagnostics. When an alternative is already covered, find the
earliest single-pattern witness if one exists, and retain the existing
combined-coverage hint otherwise. The successful path should avoid both
sorting all previous intervals and scanning them for a diagnostic witness.

Compare existing diagnostic output byte for byte against the baseline,
using identical source text and paths. Include overlapping and adjacent
ranges, partial coverage, disjoint intervals, the first containing witness,
combined coverage, alternatives within an arm, wildcards and dtype
boundaries. Recheck the owner's generated 20,000-arm case, then repeat at
40,000 and 80,000 arms. Record release checker timings under the same
conditions and include sorted and shuffled inputs to expose insertion or
search costs. The checker should avoid quadratic scaling on these valid
tables.

## PR 3 · Directory-listing cache

In [modules.rs](../../crates/efe_cli/src/modules.rs), retain an exact-name
lookup for each directory path reached during one entry graph's load.
Populate it on first access using the on-disk names. Resolve subsequent
components from the listing while keeping discovery and initialization
in dependency order. Each entry in `efe check a.efe b.efe` gets its own
cache. Preserve missing-module diagnostics, directory and filename case
checks on Windows, and the reservation of `std`.

Check a shared directory with many sibling modules and a graph with
several directory levels. Verify the enumeration count and record release
`efe check` timings for the same generated fixtures before and after.
Keep fixture layout, working directory, build profile and filesystem
cache conditions comparable. Report time per module and the ratios across
the two doublings. Acceptance is linear loading at the three agreed sizes,
supported by the one-listing-per-directory check.

| Modules | Owner's Linux baseline |
|---:|---:|
| 1,500 | 0.44 s |
| 3,000 | 1.62 s |
| 6,000 | 5.68 s |

Directory reads accounted for 96% of the measured time.

## PR 4 · IR freeze candidate

`efe_ir` lowers Efe and verifies in-memory IR. It prints IR text, and
no current component parses that text. The candidate publishes the first
line `efe-ir 1` and migrates every golden. The reader will require that
header and diagnose missing or unsupported versions. After the freeze,
bump the number for any change to the grammar or meaning, including an
additive change.

Write the full grammar, covering the encoding and whitespace rules,
lexical tokens and escaping, layouts, globals, functions, types,
dimensions, operands, regions, patterns, terminators and source locations.
Specify canonical UTF-8 output with LF line endings, then spell out the
accepted input rules separately. Write the operation reference with the
type, effect and error rules alongside the syntax. Audit every field in
`Module`, `Function`, `Op` and their layouts against the text. Document
how to recover derivable data and encode missing semantic data before
the candidate is accepted. Check entry identity, initializer size
bindings, declaration order, type variables, `tape`, check reasons and
the G4 file effects in that audit.

### Location spelling and source lookup

| In IR | Source lookup |
|---|---|
| `@line:col..line:col` | The original entry file supplied with the program. |
| `@foo.bar:line:col..line:col` | `foo/bar.efe` under the entry file's directory using G4's case-exact lookup. |
| `@std:line:col..line:col` | The toolchain's matching `std/prelude.efe` source. |

Lines and columns are 1-based. Columns count Unicode characters (Unicode
scalar values), and the end is exclusive. Document the existing source
line-break and BOM rules so the reader can reproduce coordinates for LF,
CRLF, a lone CR and a leading BOM. Keep the logical identity and
coordinates when source text is unavailable. A diagnostic can still
report the location without rendering a source snippet.

Add a golden with overlapping line numbers in the entry file, an imported
module and the prelude, with Unicode before a reported column. Check the
exclusive end, CRLF and deterministic output from different checkout
directories. Include G4 module and file-I/O fixtures alongside the
existing construct goldens and large training snapshot.

## PR 4a · Exact float rounding

Built, and recorded in
[its implementation record](../implementations/2026-12-22-exact-float-rounding.md).
It also covers `parse_<type>`, whose text comes from outside, so its work is
bounded (decision 257).

Before it, a typed `f16`, `bf16`, `f8e4m3` or `f8e5m2` constant rounds twice,
from its decimal to `f64` and then to its type. The specification says once
(decision 247). Add one integer-only routine for every float type, `f32` and
`f64` included, so Rust's own parse can check the shared path. The
interpreter and the checker's range check both use it. It changes no IR
text.

Compare it with Rust's parse on `f32` and `f64`. For the narrow types, test
every midpoint (just below, exactly at, just above), each type's largest
finite value and overflow threshold, and the smallest subnormal.

## PR 4b · Items entering lists and maps, and constraints

The audits, the decisions and the measuring plan are in
[its implementation record](../implementations/2026-12-22-items-and-constraints.md).
They add three things to what follows: every write to a typed variable is
checked (decision 261), joins are typed by what every branch guarantees (262),
and a soundness mode for tests compares every value with its printed type
(266).

**State:** all of it is built and waits for review. The owner chose the first
option below, with a struct's sizes carried (decisions 272 and 273): an item is
compared with its printed type when it is read, and a container may stay open.
What follows is the plan as it was.

`l[0] = u`, `push(l, u)` and `m["b"] = u` accept a size-3 tensor into a list
or map of size-2 items when `u` is untyped, while an annotated list literal
emits `check %u, annotation : tensor[f32; 2]` and rejects it. The collection
then carries an unknown size, which later checks accept.

Audit every way an item enters a list or map: `index_set`, `push`, map
inserts, `get_or`'s default, and any other built-in or prelude function that
stores one. Have lowering emit a check against the static item type when the
value's own type leaves something open. Emit none where the types already
prove it. Rerun the append and grouping scaling tests, the footprint gates
and movefuzz.

**Constraints, as a commit of its own (decision 255).** `where E: float` on
an element-type variable is neither printed nor checked at run time, so an
untyped caller passes a `tensor[i64; 2]` to a float-only function. Print the
constraint in the IR and check it at run time for untyped callers. Then
audit every other `where` constraint the same way: `float`, `int`,
`number`, `eq` and `key`, on element-type and type parameters, on functions,
methods, structs and enums, and on the prelude's own signatures. For each,
record whether it is printed, whether it is checked for an untyped caller,
and which op checks it.

**Containers that carry no item size: open, for the owner to decide before
PR 5 (decision 255).** A function that takes `list[tensor[f32; 2]]` accepts a
`list[tensor[f32; _]]` holding a size-3 tensor, and `index %l[%0] :
tensor[f32; 2]` then yields the size-3 value. Seen on `0696f3f`:

| Container | Read by | Result |
|---|---|---|
| A list carrying `_`, from an annotation or from mixed sizes | `l[0]`, `l[0..1][0]`, `for`, `last` | The size-3 value. `sum(x * 2)` prints `6.0`, and `len(x)` prints `3`. |
| A map carrying `_` | `m[k]`, `get`, `get_or`, `values` | The same |
| An `Option` or enum around either | A match binding | The same |
| An untyped value stored in a struct's `list[tensor[f32; 2]]` field | `s.l[0]` | The same |
| A list of structs, `list[Q[3]]` for `list[Q[2]]` through an untyped caller | `l[0]` | The size-3 struct |
| A list typed with a constant size, `list[tensor[f32; N]]` | | Rejected at the call: it carries the number |

`062380d` gives the same wrong sizes in every row that isn't rejected. Options to
bring, each with its measured cost on the hot loops:

1. **Check on read** (the owner's preference). Where an item is read by
   indexing, a loop, `get` or a match binding, and the container doesn't
   carry the size its static type claims, compare the item's size with that
   type. Constant time per read, and nothing where the container carries it.
2. **Refuse at the boundary.** `check.call` and `check` reject a container
   that carries `_` where the type names a size. Nothing per read, but it
   also refuses containers whose items all fit.
3. **Scan at the boundary.** Check every item once, where the container
   enters the typed code. Exact, but linear in the length for each call.
4. **Print what is guaranteed.** Give an item read from such a container the
   type `tensor[f32; _]`. No cost at run time, but it loses static sizes
   in every loop over a typed list.

The specification now lists every op that reads an item, under
["Reading an item"](../ir/efe-ir-1.md#reading-an-item).

## PR 4c · Float bits and wrapping

Planning PR 5 listed what the work after the freeze needs from the format. The
runtime will be written in Efe, and its random generator and map hash multiply
modulo 2^64, which Efe couldn't express. An executable's constants need a
float's bits, and `exp` and `log` are usually written with them. These are
built-ins, so they have to be in the format before it freezes. Decisions 284
to 291 and the
[record](../implementations/2026-12-23-bits-and-wrapping.md) have the rules.

What compile-time autodiff may need waits for its own stage: summing down to
another tensor's shape, adding at repeated indices, and choosing by a mask. No
design says yet which of them the pass uses, and a guess frozen now would stay.

## PR 4d · Moves change nothing

The tests of PR 4c found a bug that is on `main` since PR 4. A value's last read
moves it out of the struct that holds it, and a check that runs later no longer
sees it. With
`struct Out[N] { a: tensor[f32; N]; b: tensor[f32; N]; }`:

```efe
fn f(o: Out[_], u) {
    let mut p = o;
    let i = p.a;
    p.b = u;
    print(p.b, i);
}
```

For an `o` of size 2, a `u` of size 3 is accepted. Adding `p.a` to the `print`
makes the write an error, as it should be. A valid program can also stop, when
the moved part is a field of a nested struct. The specification is right, and
the interpreter is wrong. The PR comes after 4c and before the freeze commit
(decision 292):

- **The rule to prove:** moving a value never changes a program's result or its
  errors. The place a value left keeps its type and sizes, rather than a copy of
  the value, so nothing gets slower. If that doesn't work, the cost of the
  alternative goes to the owner first.
- Loops such as `s.items = push(s.items, x)` stay linear, and the allocation
  tests prove it.
- The same problem is looked for wherever a check or a result reads a value
  after part of it moved: structs, layers, nested fields, enum payloads, lists
  and maps.
- PR 4b made the soundness mode skip fields that had just moved. Whether that
  hid this bug is checked, and the skip becomes a comparison with the remembered
  type.
- movefuzz compares runs with moves on and off, with the text of the errors, and
  generates structs and layers with sizes and untyped writes after a field's
  last read. It is shown to find the bug with the fix taken out.

## PR 4e · Order of constants

The review of PR 5's reader found two bugs in the Rust seed. A constant that reads
another through a function was computed too early, and `let G = u();` broke the
verifier when `u` returns `()`. The first changes the order that globals are
printed in, so it has to be settled before the freeze
([record](../implementations/2026-12-24-constant-order.md)). The specification now
says which globals a body may read (decision 295), and PR 5's reader checks it too.

## PR 4f · Large integers

Before the freeze, the work on the backend and the runtime listed the meanings that
the specification leaves open. Two of them were bugs in the seed that gave a wrong
result without an error: a loop over `u64` values above the largest `i64` ran too few
times or not at all, and an integer could become the wrong `bf16`. This PR fixes both,
and what checking the same kind of place found: loop variables of another type than the
printed one, and sizes that weren't compared
([record](../implementations/2026-12-24-large-integers.md)). It also settles which zero
two operations give (F12 and F13 of that list), counts a `get_or` that is read in place as
a call (F14), and converts the operands of `maximum` and `minimum` as `+` does (F15). The
other points are text, in PR 5: see "The other freeze points" there.

## PR 4g · Keys of another type

In untyped code a lookup compared the first number of a key and not its type, so `m[1.5]`
gave the value of the key 1, and an empty tensor as a key stopped the interpreter (F16 of the
same list). A lookup now refuses what a write refuses
([record](../implementations/2026-12-24-map-keys.md)).

## PR 4h · Types at any depth, and the order of map values

The seed stopped comparing types past 256 levels, so a variable of a list of `i64` could
hold a list of `str`. Past 65 nested structs it didn't compare the size that a list
carries. It now compares types at any depth, without recursion. The values of two maps
compare from first to last, as lists and structs do
([record](../implementations/2026-12-24-deep-types.md)).

## PR 4i · `remove` of an unknown value

`remove` is a list's function and a map's. Where the checker didn't know which, it printed
`list[unknown]`, also when the program removed a key from a map. Now it prints `unknown` and
takes any key. Built-ins that get the wrong kind of container in untyped code say so,
where some called it an internal error
([record](../implementations/2026-12-25-remove-of-unknown.md)).

## PR 4j · The type of an untyped number

An operator on an untyped integer took the type in which the interpreter stored the number,
so `!(B >> 60)` with `B` = 2^63 was a `u64`, where the checker had -9. Now the value alone
decides, as the checker always did. In a call with only untyped arguments, the first one decided
the element type, and items inside containers were neither compared nor converted. Now all of them
decide together and then have that type. A sum of integer products no longer depends on their order
([record](../implementations/2026-12-25-weak-integers.md)).

## PR 5 · Efe reader and freeze gate

Read the candidate with G4's text API. Parse into structured declarations,
types, operations, regions and locations, resolve their references, and
check the invariants needed by the backend. Retain IR-input offsets for
parser diagnostics and original Efe coordinates for source diagnostics.
Reprint from the parsed representation.

Run a byte comparison for every checked-in IR golden, including the
construct corpus, the training snapshot and the new location fixtures.
Test rejection of missing and unsupported headers, invalid escapes,
malformed or missing locations, bad references, invalid bindings and
truncated regions. Keep grammar, printer and golden fixes together if
the reader exposes a candidate ambiguity. The full Efe round trip is the
first executable test of the grammar and the gate for declaring
`efe-ir 1` frozen.

It passes, and `efe-ir 1` is frozen. A new, removed or changed form needs `efe-ir 2`, and
so does any changed meaning; only the specification's wording may get clearer (decision
319). `crates/efe_ir/tests/efe-ir-1/` holds a copy of the 41 goldens and the list of forms.

PR 5's review found two bugs in the seed, which PR 4e fixed. The reader checks PR
4e's rule on the order of globals too.

PR 4d found one rule that the specification didn't state, and PR 5 added it: a
write that gives a list or map of untyped numbers a type converts the item
it replaces too, so `l[0] = 1_u8` is an error if `l[0]` holds 300.

### The other freeze points

The plans for the backend and the runtime listed the points that the specification
left open or that the seed did differently (F1 to F18). PRs 4f and 4g change the
seed. PR 5 adds the text for F1 to F13 and F16 to F18, each sentence with programs
that are kept as tests (decision 306).

The [record](../implementations/2026-12-23-efe-ir-reader.md) lists each rule with its
test. The [compiler guide](compiler.md) has the field audit checklist and
existing fixtures to start from. The [G4 record](../implementations/2026-12-20-g4-modules-and-file-io.md)
and the [G2b match record](../implementations/2026-12-18-g2b-patterns.md)
hold the earlier evidence for the follow-ups.

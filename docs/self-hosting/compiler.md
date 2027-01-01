# The Efe compiler and its two fixed points

[Runtime and G4](runtime.md) · [Autodiff and training](training.md)

## First target

The first native target is **x86-64 Windows**, with **PE/COFF and the
Microsoft x64 ABI** (decision 224). The backend is Efe code. Its first
component is a reader for `efe ir` text, and the Rust seed initially lowers
that Efe source. The backend emits assembly text, and Efe's own assembler
and PE executable writer turn it into Windows executables (decision 232; see
[Independent toolchain](#independent-toolchain)). The s390x port remains a
TODO.

**Where the choices for Windows bring-up are settled, and the one that is open**

| Choice | Settled in | Consequence to test |
|---|---|---|
| Minimum CPU features and Microsoft x64 ABI test coverage | [`backend.md`](backend.md), D5 and sections 7 and 11 | Link a routine that takes more arguments than fit in registers. Check stack alignment, callee-saved registers, return values and external calls. |
| Assembly dialect and symbol spelling | [`assembly.md`](assembly.md). The CI reference is `llvm-mc` 22.1.2, with the flags in `assembly.md` ([record](../implementations/2026-12-26-llvm-mc-check.md)). | Assemble a generated file with Efe's assembler and, in CI, with `llvm-mc`, then compare the machine-code bytes. Write the executable in a clean directory and run it. Make failures visible to the driver. |
| Between the assembler and the executable writer | [`object.md`](object.md) | The writer turns the shared example into a program without the assembler, and the assembler gives exactly that object. |
| Process entry, runtime implementation and host services | [`backend.md`](backend.md), sections 3 and 11 | Name every dependency for allocation, I/O, error exits, math and startup. Distinguish temporary seed support from what a deployed compiler will require. |
| Internal representation and calling convention | [`backend.md`](backend.md), sections 4 to 7 | Specify scalar widths, alignment, tags, tensor descriptors, by-value aggregates, borrowed inputs, owned results, releases and cleanup on early returns. |
| Diagnostics | [`backend.md`](backend.md), section 9 | Carry file, function and source spans through code generation. Show a failing instruction's Efe expression, including a prelude call. |
| Debug information | **Open.** The design has unwind tables only, so a debugger can walk the stack but shows no source lines. | Decide what an executable carries beyond that, and test it with a debugger. |

A few operations on `u8` and `bool` tensors of rank 1 come before self-compilation, because the
compiler's own source uses them (D11 in `backend.md`).

Separate target-neutral types, control flow and runtime interfaces from
register selection, instruction spelling and ABI rules. The later s390x
port should reuse the reader and verifier. Revisit byte order, layout,
register classes, calling convention, host tools and test hardware then.
Keep serialization explicit so it never depends on dumping host memory.

## Independent toolchain

Efe goes straight to an independent toolchain, with no separate demo path
(decision 232, which supersedes the bundling and release parts of decision
224). The first target stays x86-64 Windows with PE/COFF and the Microsoft
x64 ABI. Efe bundles no LLVM tools. Release zips come with [version 0.1.0](#version-010).

- **Assembly text first.** The backend emits x86-64 assembly text. That
  text is what reviewers inspect and tests compare byte for byte.
- **Efe's own assembler and PE executable writer,** written in Efe, turn
  the text into Windows executables. The writer also builds the import
  table for `kernel32.dll`, because Windows has no stable system-call
  interface.
- **No C runtime.** The runtime calls Windows APIs directly, so math
  functions such as `exp` and `log` need their own implementations.
- **LLVM only as a CI reference.** For the same assembly, Efe's
  machine-code bytes must match LLVM's `llvm-mc`. It runs only in CI and
  never ships with Efe.
- **Packed `list[u8]` (decision 223) comes first of the tracks.** The assembler and the
  executable writer handle bytes. They need it for their memory, not for their results.

### The order of the pull requests

The owner's order (decision 321). Every track is a draft pull request of its own into `main`. The
outside reviewer checks each one, and the owner merges. Agents don't merge. 1 to 13, 15 and 16 are done.
14 comes next.

| | Pull request | Needs | What it has to do |
|---|---|---|---|
| 1 | **The documents:** [`assembly.md`](assembly.md), [`object.md`](object.md), [`backend.md`](backend.md) | Nothing | Bring the contracts before the code that follows them, with no rule changed |
| 2 | **The fix of F19,** a bug of the interpreter: a kept copy that was put back printed `<moved>` | Nothing | The random tests find it on `main` first. Then no program shows `<moved>` with status 0, and the gates for time and memory of updates in place still hold |
| 3 | **Packed `list[u8]`** | 1 and 2 | Two of its tests fail on top of `main`. They get the key rule of decision 305: only what they expect changes, and the PR explains it. It shows that no program changes its output, and measures time and memory against `main`, also for programs without byte lists. It corrects the item on `list[u8]` in `object.md`. |
| 4 | **The executable writer** | 1 | Brings `compiler/object.efe` and `compiler/pe/`. Merged before 3, as [#51](https://github.com/mertefesensoy/efe/pull/51). |
| 5 | **The assembler,** with its reader of the text | 1 | The findings of the check of its parser are fixed first, and the three planted breaks are now noticed. `assembly.md` listed what wasn't written yet: 28 instructions with 60 forms, and the table of AVX2 and F16C forms. A test showed that each of them gave an error with its place. It merged without them. Since 2027-01-01 it has all of them ([record](../implementations/2027-01-01-vector-instructions.md)). |
| 6 | **The check against `llvm-mc`** | 5, whose test files it reads, `functions.txt` too | A Rust test, without Python, that a normal run ignores, with the reason in its text. A workflow of its own installs LLVM and runs it. There it fails if `llvm-mc` is missing or has another version than the pinned one, or if it compares 0 cases. `ci.yml` keeps installing nothing but Rust. It replaced the probe #42, which is closed. |
| 7 | **The backend's increment 1** (#46) | 4 and 5 | Its copies of the reader, the assembler and the writer went when it took `main` in ([record](../implementations/2026-12-24-backend-increment-1.md)) |
| 8 | **The assembler's SSE instructions** for single numbers: 22, with 46 forms | 5 and 6 | The check against `llvm-mc` compares each new form. They left the list of what wasn't written yet in `assembly.md`. The other 6 of the 28 came later, with AVX2. |
| 9 | **Step 1 of the backend's increment 2:** whole numbers of every width | 7 | Every program in its tests gives the interpreter's output, errors and status, byte for byte ([record](../implementations/2026-12-26-backend-whole-numbers.md)) |
| 10 | **Step 2 of the backend's increment 2:** `match`, `for` and the counter of open blocks | 9 | Every program in its tests gives the interpreter's output, errors and status, byte for byte ([record](../implementations/2026-12-28-backend-match-for-blocks.md)) |
| 11 | **Step 3 of the backend's increment 2:** globals and numbers without a type | 10 | Every program in its tests gives the interpreter's output, errors and status, byte for byte ([record](../implementations/2026-12-29-backend-globals-weak-integers.md)) |
| 12 | **Step 4 of the backend's increment 2:** `f32`, `f64` and floats without a type | 8 and 11 | Every program in its tests gives the interpreter's output, errors and status, byte for byte, with all NaNs counted as equal ([record](../implementations/2026-12-29-backend-floats.md)) |
| 13 | **Step 5 of the backend's increment 2:** `print` of floats, floats into whole numbers, and what step 4 left | 12 | Every program in its tests gives the interpreter's output, errors and status, byte for byte. 2.4 million floats against exact whole numbers ([record](../implementations/2027-01-01-backend-float-text.md)) |
| 14 | **Step 6 of the backend's increment 2,** the last of [six](backend.md#what-increment-2-needs): random programs | 13 | Every program in its tests gives the interpreter's output, errors and status, byte for byte |
| 15 | **The math functions** ([#70](https://github.com/mertefesensoy/efe/pull/70)) | 1 | `exp`, `log`, `sin`, `cos`, `tanh`, and `**` on floats, written in Efe. Increment 8 of the backend needs them |
| 16 | **The interpreter's switch** to these functions, in a Rust port of the same operations. Also for what is built on them, such as `softmax`, `gelu`, `normal` and gradients, and for `**` between constants in the checker | 15 | The same bits as the Efe files, on all three systems. Increment 8 needs it, since native code is compared byte for byte ([record](../implementations/2027-01-01-interpreter-own-math.md)) |

15 and 16 can be prepared beside 11 to 14, since only increment 8 needs them (decision 348).

**The switch changed the last digits of some printed results.** `4117.0_f32 ** 2.0` printed 16949690.0
on Windows before it, and prints 16949688.0 everywhere since. This was asked of it, and its record says what happened to every expected
result:

- **No golden changes,** and none of the pinned copies. They are the text of trees, types and IR, and
  `**` stays an op in the IR, so no golden holds a computed result. If one does change, that is an error
  in the pull request.
- **An expected number in a test, a document or an example that does change** is listed with its old and
  its new value. The new one is checked against the exact result, not only copied from the output. No
  tolerance gets wider.
- **After it, all three systems must print the same,** so a test may compare their bits.

**The math functions of row 15 are written** ([record](../implementations/2026-12-24-runtime-math.md)). The five in `f32` give the nearest
result for every argument, and `**` in `f16` and `bf16` is checked for every pair. In `f64` they are within 0.55 ulp, `tanh` within 0.65 and `**` within 0.68. The
interpreter and the checker use them too, in a Rust port with the same bits (row 16).

### Version 0.1.0

The owner's decision 352: a preview, with the checker and the interpreter for Windows, Linux and macOS, and
native `.exe` files as an experimental part. It brings back the release packaging that decision 232 put off,
because the way from the IR to the `.exe` is now Efe's own. These pull requests come one at a time, in this order:

1. The project files: the licence, security, conduct and contributing, and the forms for issues and pull requests.
2. The README and a guide for beginners, with a test that runs their programs. The README's translations,
   into Turkish and Simplified and Traditional Chinese, are a pull request of their own.
3. `efe build app.efe`, which makes `app.exe`: [what it does](../reference.md#native-programs) and
   [how](../implementations/2026-12-26-efe-build.md).
4. The release workflow, with zips for the three systems and checksums. A release starts only when the owner
   pushes the tag, and stays a draft until the owner publishes it. [Its design](../implementations/2026-12-26-release-workflow.md)
   is decisions 357 to 361.
5. "Get started" in the four READMEs, merged after the release is public ([record](../implementations/2026-12-26-get-started.md)).
6. The website, for which the owner brings the design.

1 to 5 are done.

## Turn the IR text into a versioned contract

The printer is deterministic and tested, and its text has a version header and
a standalone specification, [`efe-ir-1.md`](../ir/efe-ir-1.md), which is frozen.
The rest of this section is the plan that led there. Where it and the
specification differ, the specification is right.

The [approved pre-freeze plan](pre-freeze.md) defines the PR sequence.
Land a candidate grammar, header, goldens and metadata audit together.
The next PR builds the first IR text parser in Efe. Declare `efe-ir 1`
frozen when that reader parses and reprints every golden byte for byte.

Read [the original IR record](../implementations/2026-12-16-stage-3a-ir.md),
[the span and check changes](../implementations/2026-12-17-g1a-ir-contract-and-str.md),
[ir.rs](../../crates/efe_ir/src/ir.rs), [print.rs](../../crates/efe_ir/src/print.rs),
[the type writer](../../crates/efe_check/src/ty.rs) and
[verify.rs](../../crates/efe_ir/src/verify.rs) together. Keep
[the checked-in corpus](../../crates/efe_ir/tests/programs/) open beside them.

Here is a complete function from [carried.ir](../../crates/efe_ir/tests/programs/carried.ir).

```text
fn @firsts(%xs: list[str]) -> str @18:1..20:2 {
  %0 = const 0 : {integer} @19:8..19:9
  %1 = index %xs[%0] : str @19:5..19:10
  return %1 @19:5..19:10
}
```

`%xs` is a parameter, `%0` a weak integer and `%1` the indexed string.
The final location covers the source expression. End positions are
exclusive. The return has no printed result. Reconstructing a function
requires handling all four facts.

For a first parser test, the following EBNF describes just the subset
above. It accepts one parameter, one or more constants or index operations,
and a final return. Ignore horizontal whitespace between tokens. `NL`
means one LF, `Name` an Efe identifier, and `Nat` one or more decimal
digits. This excerpt covers the function syntax inside a versioned file.

```ebnf
Function = "fn", "@", Name, "(", "%", Name, ":", Type, ")",
           "->", Type, Span, "{", NL, Def, { Def }, Ret, "}", NL ;
Type     = "str" | "list", "[", Type, "]" ;
Span     = "@", Nat, ":", Nat, "..", Nat, ":", Nat ;
Value    = "%", (Name | Nat) ;
Def      = "%", Nat, "=", (IntConst | Index), Span, NL ;
IntConst = "const", Nat, ":", "{integer}" ;
Index    = "index", Value, "[", Value, "]", ":", Type ;
Ret      = "return", Value, Span, NL ;
```

First vary the input to isolate syntax from validation. Removing `]`
should fail in the parser. Replacing `return %1` with `return %9` should
parse and fail in the verifier. Running the original function on an empty
list should fail at the index expression in the source program.

### What to specify before freezing a version

1. **Envelope.** Emit `efe-ir 1` on the first line and migrate the
   unversioned goldens. Require the reader to diagnose a missing or
   unsupported header. Specify the encoding, line endings and final
   newline. Define accepted input separately from canonical printer output.
2. **Lexical grammar.** Include Unicode names, generated dotted names,
   quoted strings and escapes, integer and floating spellings, labels,
   brackets, delimiters and whitespace. Distinguish `@name` from a source
   location. A string can contain braces, commas, quotes and `@`. Splitting
   lines on spaces or commas loses information.
3. **Module grammar.** Specify prelude and user enum layouts, struct fields,
   layer params and buffers, member initializers and methods, globals in
   dependency order, functions, type parameters and bounds, return types,
   `untyped` and `tape`. Define symbol uniqueness, binding, forward references
   and the entry point, including G4 module identity.
4. **Type grammar.** Cover unit, range, strings, scalar dtypes, tensors,
   dimension expressions, unknown sizes and rank rests, nominal and generic
   types, lists, maps, `unknown`, `{integer}` and `{float}`. Audit how the
   type writer represents unknowns and variables. Demonstrate which facts
   can be recovered from scope and which need an explicit new spelling.
5. **Body grammar.** Parameters keep names. Results are numbered within a
   function. Mutable slots use `$name` with suffixes for collisions.
   Specify local declarations, operands and labels, optional result/type
   pairs, locations, nested regions, `else`, `do`, match alternatives,
   bindings and terminators. Only unused unit results omit the assignment
   and type. A `for` defines its iteration variable in the header, and
   match arms introduce values for the fields they bind.
6. **Per-op reference.** For every `OpKind`, unary and binary operation,
   built-in, option and check reason, record spelling, arity, operand
   roles, type and shape relation, effects, error behavior and valid
   regions. Include source evaluation order, aliasing and numeric behavior.
   Use exhaustive inventories so a new Rust variant requires a decision.
7. **Locations.** Preserve the entry shorthand, dotted module labels and
   the `@std:` label. Lines and columns are 1-based, columns count Unicode
   characters, and the end is exclusive. Apply the
   [source lookup rule](pre-freeze.md#location-spelling-and-source-lookup).
   Test an imported file and the prelude with the same line numbers.
8. **Compatibility.** Keep the grammar, examples, verifier cases and
   version policy in one reviewed change. After the freeze, any change to
   the grammar or meaning requires a new version number, including
   additive changes. Record the migration of every affected golden.

### Audit what a reader must recover

Make one row per field in `Module`, `Function`, `Op` and their layouts.
Classify it as printed, derivable by a documented rule, internal to Rust,
or missing and required. For the last category change the contract before
relying on it. Use the following cases to catch ambiguities.

| Start with | Question the reader must answer |
|---|---|
| [lets](../../crates/efe_ir/tests/programs/lets.ir), [carried](../../crates/efe_ir/tests/programs/carried.ir) | Does `adapt` preserve the original weak value for another use? Can the reader distinguish `check.call` from a call and preserve `check` reasons, targets and diagnostics? |
| [gradual](../../crates/efe_ir/tests/programs/gradual.ir) | Does `%u.?field` trigger dynamic lookup? Does `call.method %u.go(%v, k: %2)` keep the label for runtime dispatch? |
| [sizes](../../crates/efe_ir/tests/programs/sizes.ir), [type parameters](../../crates/efe_ir/tests/programs/type_params.ir) | Which dimension, dtype, rest and type variables bind afresh per call? Can the reader rebuild the operand that supplies a size? |
| [places](../../crates/efe_ir/tests/programs/places.ir), [named arguments](../../crates/efe_ir/tests/programs/named_args.ir) | Are argument evaluation order, `index_set`, `field_set` and the enclosing write-back preserved? |
| [early return](../../crates/efe_ir/tests/programs/early_return.ir), [short circuit](../../crates/efe_ir/tests/programs/short_circuit.ir) | Does `return` leave the function from nested regions? Does a scalar skip its RHS, a tensor evaluate both sides, and an unknown left operand defer the decision? |
| [patterns](../../crates/efe_ir/tests/programs/patterns.ir), [enums](../../crates/efe_ir/tests/programs/enums.ir) | Are ordered alternatives, range ends, wildcards and arm-local bindings recoverable? |
| [lists](../../crates/efe_ir/tests/programs/lists.ir), [G3c maps](https://github.com/mertefesensoy/efe/blob/d7dea5f/crates/efe_ir/tests/programs/maps.ir) | Can the reader distinguish prelude functions, empty typed values and alternating key/value pairs, including a built-in returning `Option`? |
| [grad](../../crates/efe_ir/tests/programs/grad.ir), [transformer](../../crates/efe_ir/tests/snapshots/tiny_transformer.ir) | Can it distinguish parameters and buffers, initializer and method symbols, tape scope, loss and `wrt` target? |

Two concrete reconstruction problems are worth testing early.

- **Initializer sizes.** In [layers.ir](../../crates/efe_ir/tests/programs/layers.ir),
  `@Lin::init::b[O](%O: i64 size_of O)` takes a dimension, and `size_of`
  names the layer's size it carries (decision 240). Test two layers with the
  same dimension name and different actual sizes.
- **File locations.** `Module::prelude` maps appended byte ranges to
  their original offsets. The printer emits `@std:` coordinates instead.
  An Efe reader can keep the original coordinates directly. It still
  needs a file identity and source text to draw the same caret as
  [the error renderer](../../crates/efe_interp/src/error.rs). When a source
  is unavailable, report the logical source identity and the saved position.

### Build the reader in Efe

Use [enums.efe](../../examples/enums.efe) for a small example of scanning
and parsing in Efe. It parses arithmetic, so it provides a pattern for
control flow and error handling only. Start with the function above.

1. Read validated text using G4. Track the offset in the IR file separately
   from the Efe location encoded on an op. A malformed escape belongs to
   the IR file. A runtime bounds error belongs to the original program.
2. Tokenize with bounded work and checked numeric conversions. Parse module
   headers and layouts, collect symbols, then resolve bodies. Use explicit
   stacks or bounded nesting. Keep declaration order separate from lookup
   tables. Avoid repeated whole-string copies on large files.
3. Reconstruct scoped values, types, slots, labels and regions. Verify
   references, arity, dominance, terminators, admissible yields, return
   types, condition types, field indices, pattern bindings, spans and tape
   flags. Treat malformed external IR as input errors. The seed verifier
   was designed for modules produced by a trusted lowerer.
4. Reprint canonically in Efe from its parsed representation. Compare
   every golden byte for byte, including
   [the construct corpus](../../crates/efe_ir/tests/constructs.rs), the
   transformer snapshot and the new cross-file fixtures. This comparison
   gates the freeze. Execution comparisons follow as the backend comes up.
5. Add one invalid case per invariant, starting from
   [verifier tests](../../crates/efe_ir/tests/verify.rs). Include truncation,
   invalid escapes, unknown versions and ops, duplicate IDs, values used
   outside an arm, odd `map.new` operands, invalid spans, wrong arity and
   missing terminators. Fail deterministically before emitting assembly.

## Bring up x86-64 incrementally

| Increment | Implementation and proof |
|---|---|
| First executable | Compile a constant expression and a call. Use a small harness or observable output to check the exact result. Make unsupported ops fail at their spans. |
| Scalars and flow | Start with explicit stack slots for temporaries if useful. Cover signedness, width, overflow and shift rules, comparisons, branches, loops, mutable slots, early returns, recursion and call frames. Test errors as well as results. |
| Compiler data | Add strings, UTF-8, conversions, matching, structs, enums, generic functions, list iteration, ordered maps, copy-on-write and file operations. Exercise `examples/enums.efe` and the reader itself. |
| Self-compilation | Lower the backend's actual sources with the seed and inventory every reachable op, built-in, layout and host call. Close those gaps before claiming that it can compile itself. Include compiler diagnostics and failure paths in the corpus. |
| Tensor execution | Exercise exact dtype storage, shape checks, views or copies, broadcasting, indexing, matmul, reductions and layer initialization. Compare `hello.efe`, then training. Keep first-class errors for features still missing. |

For each increment compare interpreter and native stdout, stderr, exit
status and files for the same input and seed. Include invalid indexes and
a failed call in the prelude. Use exact comparisons for discrete results
and the [numeric policy](training.md#reference-runs) for floating results.
A simple correct emitter makes a useful reference before register allocation,
specialization or other optimizations.

## Fixed point 1 — backend

The notation below describes future build steps. It is not a set of CLI
commands available today. `B` is the Efe backend source including its reader.
`R` is the Rust front end and lowerer. `I` is the Rust IR interpreter.
`link` runs Efe's own assembler and PE executable writer with the Efe
runtime (decision 232).

```text
b.ir = R(B)
A1   = I(b.ir, input=b.ir, target=T)
B1   = link(A1)
A2   = B1(input=b.ir, target=T)
B2   = link(A2)
A3   = B2(input=b.ir, target=T)

require bytes(A1) == bytes(A2) == bytes(A3)
```

The first run uses the backend IR twice, once as the program being
interpreted and once as data read through G4. The next run uses the native
executable. Compare A1 with A2 as the first CI gate. A3 checks a further
generation. Also run both native backends on independent inputs and execute
their products. A compiler that always writes the same wrong assembly can
satisfy the equality test.

### CI evidence and triage

- Build from a pinned seed, sources, prelude, target, flags and runtime,
  and pin the CI reference `llvm-mc` version. Record input and output
  hashes. Keep each
  generation in its own clean directory. Run twice from different paths.
- Compare raw canonical assembly bytes. Avoid timestamps, absolute build
  paths, unordered iteration, random labels and environment-dependent
  newlines at generation time. Never normalize away a real difference.
  Binary comparison is an additional test once toolchain metadata is
  reproducible.
- On failure save both inputs, target configuration, first differing
  function and line, diagnostics and output hashes. Compare parsed IR
  first, then symbol order, then per-function assembly, then link/runtime
  behavior. A mismatch only after linking points to a different boundary.
- Keep a negative CI test that introduces a known changed output and
  proves the comparison fails. Run clean bootstrap without cached stage
  outputs. Keep the seed available until its replacement can recover a
  clean build.

## Fixed point 2 — whole compiler

Port in stages after the backend works. Keep the Rust seed as a differential
reference during the transition.

1. **Lexer.** Compare token kind, source slice, byte spans, newline flags,
   recovery and messages on existing fixtures and generated input. Keep
   the identifier and invisible-character rules.
2. **Parser.** Compare S-expressions and diagnostics. Exercise the nesting
   and long-chain tests, line-sensitive postfix rules, patterns, generics,
   layers and multi-file errors.
3. **Resolver.** Compare binding identity by source declaration, module
   graph, prelude isolation, shadowing, single-use dimension guard and
   failures. Raw IDs may differ across implementations.
4. **Checker.** Compare type tables, weak values, dimension normalization,
   generic bounds, inference, tensor shapes and error labels. Include
   invalid programs that stop before lowering.
5. **Lowerer, verifier, printer and driver.** Reproduce module ordering,
   source mapping, checks, evaluation order, CLI behavior and the frozen
   IR. Include the Efe autodiff pass in the complete build where enabled.

Let `C` be all compiler sources and required Efe libraries. Use the Rust
front end plus the native backend to build the first complete compiler.
Then remove Rust compiler services from the rebuild path.

```text
C1 = link(B2(R(C)))
C2 = build_with(C1, C)
C3 = build_with(C2, C)

require canonical_IR(C1, C) == canonical_IR(C2, C)
require assembly(C1, C) == assembly(C2, C)
require assembly(C2, C) == assembly(C3, C)
```

Here `build_with` includes Efe's own assembler and PE executable writer
(decision 232). Compare the
artifacts from those actual builds. Verify clean self-rebuilds and the
positive, negative and training corpora with C2 and C3. Inventory any
remaining Rust runtime, host tools or seed artifacts explicitly. A fully
native claim requires an Efe compiler and a reproducible native rebuild
without calling the Rust front end, interpreter or a hidden Rust compiler
stage. Keep OS dependencies, such as the `kernel32.dll` imports, visible.

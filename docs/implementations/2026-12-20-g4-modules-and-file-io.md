# Stage G4 — modules and file I/O

- **Date** — 2026-12-20
- **Status** — All three G4 slices implemented.
- **Base** — G3 completed in [PR #29](https://github.com/mertefesensoy/efe/pull/29), merged at `e8d3aee`.

## Goal

Let a multi-file Efe utility receive input and output paths, read a golden
`efe ir` file, write it back, and report failures to the caller. Decision 94
requires deterministic IR on the way to a self-hosted backend. Dotted module
paths are already agreed. Decision 211 sets x86-64 assembly as the first
backend output, with s390x as a follow-up. G4 supplies the driver facilities
for that backend. The versioned IR grammar, target OS and ABI belong to the
[compiler plan](../self-hosting/compiler.md).

## Approved choices

1. **Imports (214).** `import foo.bar` binds `bar` in the importing file.
   An optional `as` alias supplies a different name. A clash with a top-level
   name or another import binding is a compile error. A module's path supplies
   its identity.
2. **Source root (215).** Load `foo.bar` from `foo/bar.efe` under the entry
   file's directory. Match every module path component's on-disk case,
   including on Windows. Reserve `std` for toolchain modules. Data paths
   resolve relative to the process working directory.
3. **Visibility (216).** Top-level items are private unless declared `pub`.
   `pub` is contextual and is a keyword only before a top-level item, like
   `enum` and `struct`. Exposed types must be public, including function
   signatures, struct and enum fields, layer fields and method signatures,
   and annotated or inferred public constant types. A public struct
   exposes all its fields in G4.
4. **Cycles (217).** Reject import cycles. The diagnostic lists the chain and
   the source position of every import in it. Initialize acyclic dependencies
   first and initialize each shared module once.
5. **Driver entry (218).** Keep `fn main()` and support a main that takes
   `args: list[str]`. The list contains only arguments after the CLI's `--`.
   A main can return `Result`. `Err(e)` prints `e` to stderr and exits 4.
   Success exits 0. Compile, usage and runtime errors retain codes 1, 2 and
   3 respectively. A non-UTF-8 program argument or program arguments supplied
   to a parameterless main are usage errors (2).
6. **File APIs (219).** Provide whole-file `read_text`, `read_bytes`,
   `write_text` and `write_bytes`. They return `Result` with an I/O error enum
   written in Efe in the prelude. Error variants carry the path. Invalid UTF-8
   also carries the byte offset. Text reads validate UTF-8. Read and write
   exact bytes without newline translation or automatic BOM insertion or
   stripping. Use `str` for text and `tensor[u8; _]` for binary data.
   `list[u8]` uses 16-byte value slots on the 64-bit runtime. G4 records that
   limit and uses the packed byte tensor across the file API. Decision 223
   makes byte-list packing a prerequisite for Efe binary writers.
7. **Publishing writes (220).** Write to a recognizably named temporary file
   beside the destination. Publish only after writing succeeds, replacing an
   existing destination. Remove the temporary on failure. If Windows refuses
   replacement because the destination is held open, return the I/O error
   and preserve the original. G4 writes do not sync to disk.
8. **File effects (221).** Permit the new file operations in ordinary runtime
   functions. Reject them in module initializers and during differentiated
   execution, including calls through helpers. Use the resolver call graph
   for the static check and an interpreter guard for calls it cannot see.
   Both paths use the same diagnostic text for the same context.

### Byte helpers and the binary-output prerequisite

- **Byte helpers (222).** Add `same_bytes(a: tensor[u8; _], b: tensor[u8; _]) -> bool`
  in the Efe prelude. Compare lengths first and return `false` for unequal
  lengths. Then compare the bytes in order and return a single boolean.
  Tensor `==` is elementwise and can raise a shape error such as
  `shapes of == don't match: [3] == [2]`. Add prelude conversions in both
  directions, with the working names `bytes_to_list(tensor[u8; _]) -> list[u8]`
  and `list_to_bytes(list[u8]) -> tensor[u8; _]`. Preserve length, order,
  and all byte values.
- **Packed byte lists (223).** Pack `list[u8]` before any Efe program emits
  binary output, including an assembler or object-file writer. The first
  backend can emit assembly text and invoke an external assembler before
  this storage change lands.

## Implementation sequence

1. **G4 modules and source identity.** Start with a two-file example that
   exercises the approved syntax. Carry file identity with byte spans through
   resolution, checking, lowering, IR locations and runtime diagnostics.
   Keep source buffers alive for borrowed names. Resolve module references
   using bindings so field, method and enum-variant paths keep their existing
   meaning. Load and order the graph deterministically. Give sources stable
   names in printed IR so a different checkout directory yields the same
   text. Keep the existing single-source APIs and independent
   `efe check a.efe b.efe` behavior.
2. **G4 prelude linking.** Once modules have resolver identities, use resolved
   call edges to discover which Efe prelude bodies to link. Replace the
   transitive `name(` text search in `prelude_functions_used`. Preserve
   prelude isolation, user shadowing, `std.` qualification and the prelude
   enum layouts required by checked result types. Add the all-prelude
   link test in this slice. Use the shared graph for transitive file-effect
   checks.
3. **G4 file I/O and driver.** Add the whole-file API, byte helpers,
   entry arguments, effect restrictions, interpreter guard and exit status.
   Route filesystem failures through the prelude error type. Check and
   lower the fixture with `efe check` and `efe ir`, then use `efe run` to
   exercise text file effects. Keep source discovery separate from data
   file access.
4. **Pre-freeze follow-ups.** After G4, close the move-analysis and match-checker
   TODOs below in separate reviewable changes. Generate the IR candidate's
   goldens with file-aware source locations after the match-checker change
   lands. The interpreter's move analysis can proceed independently.

## Landing places for follow-ups

| Item | Where it lands | Evidence |
|---|---|---|
| Resolver call graph for prelude use (G3b choice 13) | G4 modules, in the prelude-linking slice | An imported module reaches a transitive prelude helper. Shadowed names, comments and strings create no call edges. Link in deterministic order. |
| Link every prelude function (G3b choice 14) | G4 modules, alongside the call graph | Take the current set of Efe-bodied prelude functions as explicit roots. Link them into one image, check and lower it, verify the IR, and assert that every body occurs once. This catches unused bodies without a handwritten list. |
| Repeated-key moves (decision 190) | Separate interpreter change after G4, independent of the IR freeze candidate | Match separately lowered occurrences of the same fixed-width integer expression. Check linear appends, copy counts and identical output with moves on and off. Cover distinct keys, mutations between reads and effectful expressions. |
| Arithmetic over typed known constants (G2b choice 4) | Pre-freeze match-checker follow-up after G4 module resolution | Fold immutable typed operands in cases such as `let c: u8 = a + 9`, then use the result as a pattern. Preserve dtype, overflow diagnostics and binding identity. Lower using the existing IR pattern forms. |
| Sorting coverage intervals (G2b choice 19) | Same pre-freeze match-checker follow-up, before generated match tables | Maintain ordered, merged integer coverage incrementally in the checker, while preserving source-order diagnostics. The verifier already sorts once for exhaustiveness. Recheck the owner's 20,000-integer case and test disjoint, overlapping and boundary intervals. |
| Packed `list[u8]` (decision 223) | Before the first Efe binary writer. The assembly-text milestone can proceed independently. | Measure the packed payload and check that appends, aliases and both byte conversions preserve values and order. |

## Slice 1 implementation

Each entry loads its imports in source order and records files in dependency
order. The loader checks spelling against directory entries before opening a
module. The resolver gives each file an independent namespace and uses the
dotted module name for its linked items.

Files are lexed separately. Each receives a disjoint byte range in one source
bundle, so existing span-keyed tables can distinguish the same offset in
different files. The index maps spans back to file-relative offsets for
diagnostics and runtime call traces. IR points into imported files with
`@module.path:line:col..line:col` and into the entry file with the existing
`@line:col..line:col` form.

The parser stores public item offsets on the file. An `Item` is still 272
bytes on Windows x86-64. The checker's field selection runs outside its
recursive index frame, preserving the 1 MiB stack test.

The CLI module tests cover decisions 214–217 and exercise prelude linking
from an imported module.

On Windows, the debug workspace run passed 1,006 tests, including all eight
module tests and both resolver fuzz tests. The opt-in G3d footprint test
was ignored. Formatting and workspace Clippy checks passed.

## Slice 2 implementation

The resolver records each statically known call with its enclosing
declaration, target `DefId` and source span. This includes direct and piped
calls, imported functions, and methods called through `self`. Slice 3
will use these edges for file effects, with an interpreter check for
targets the resolver cannot identify.

Prelude linking starts from calls that resolve to prelude built-ins in the
program graph, including calls in imported modules. It translates those
roots into library `DefId`s and follows the library's own call edges. The
linker emits each reachable Efe body once in prelude declaration order.
The bodies still compile in the prelude namespace, with `@std:` source
positions and `std.` names where the program shadows a prelude name.

The all-prelude test discovers the Efe-bodied functions from the parsed
library, checks and lowers them in one linked image, verifies its IR and
checks that each body appears exactly once. A separate library fixture
tests transitive and recursive calls through an imported module, including
space before the argument list, user shadowing, comments and strings.

On Windows, the debug workspace run passed 1,009 tests. The opt-in G3d
footprint test was ignored. Formatting, workspace Clippy, and the
documentation build with warnings denied passed.

## Slice 3 implementation

`efe run` passes only the UTF-8 strings after `--` to a `list[str]` entry.
Both entry forms can return the prelude's `Result`. The driver prints the
payload of `Err(e)` on stderr and exits 4.

The prelude declares `FileIoError.Read`, `Write` and `InvalidUtf8`. All
variants carry the path. `InvalidUtf8` carries the zero-based byte offset.
`Read` and `Write` carry the OS message and a portable `FileIoKind` of
`NotFound`, `PermissionDenied`, `IsDirectory` or `Other`.
The write operations return the byte count as a `u64` on success. Text
and byte operations preserve the exact bytes, including any existing BOM.
Writes use a `.efe-write-*.tmp` sibling and close it before replacement.
Failure preserves any existing destination and removes the temporary.
Writes do not sync to disk.

The checker follows call edges backwards from file operations, including
through layer constructors to their defaults. The interpreter checks
whether a file operation runs during a module initializer or under an
active differentiation tape. Both paths use the same diagnostic for each
context. A function taking `grad` runs under the tape from entry to
return, including work before and after the `grad` expression. The
differentiation diagnostic suggests doing the file operation in the caller.

`same_bytes`, `bytes_to_list` and `list_to_bytes` are Efe prelude bodies.
`list[u8]` still uses 16-byte value slots on the 64-bit runtime. File APIs
use packed byte tensors. An Efe assembler or object-file writer still
requires packed byte lists under decision 223.

On Windows, 1,018 debug workspace tests passed, including the nine new
driver and file I/O tests and the all-prelude link test. The opt-in G3d
footprint test was ignored. Formatting, workspace Clippy, and the
documentation build with warnings denied passed.

## Linux review of PR #30

The owner's review of `9cd96b8` passed the Linux tests, fuzzers, memory
gates and speed gate. Quick-mode training instructions were **+0.004%**
against `main`, with identical output.

The review extended decision 216 to every public item, added portable
file error kinds, and clarified the differentiation boundary and help
text. These fixes have their own commit.
On Windows, all 19 module and file I/O integration tests and workspace
Clippy passed after the fixes.

**Directory-listing follow-up.** At G4, exact-case lookup reread each
directory for every import. The owner measured 1.6 s for 3,000 modules
and 5.7 s for 6,000, with 96% of time in directory reads. The
[directory-listing cache](2026-12-21-module-directory-cache.md) shares
the exact-name lookup across imports in each load.

## Exit checks

- Load a diamond graph with one shared initializer. Test identical basenames,
  import collisions in either declaration order, a case mismatch on Windows,
  the reserved `std` namespace, and a missing module. Check the import chain
  and every source position on a cycle. Test a private type in a public
  signature, public struct fields, and `pub` as an ordinary identifier outside
  its contextual position. Confirm deterministic `efe ir` and attribute
  Unicode and CRLF diagnostics to the correct file at shared byte offsets.
- Run the two-module text driver from a different working directory. Copy a
  golden IR file byte for byte. Test empty input, a Unicode path, exact line
  endings, a UTF-8 error after a valid prefix, and a missing input. Exercise
  empty data and embedded zero bytes at the binary file API boundary.
  Test replacement success and a refused replacement of a held-open
  destination on Windows. Check preservation of the original and removal
  of the temporary. Verify `--` boundaries, non-UTF-8 arguments, arguments
  to a parameterless main, and `Err(e)` on stderr with exit 4.
- Verify `same_bytes(bytes("abc"), bytes("ab"))` returns `false`. Test both
  argument orders, equal empty inputs, equal nonempty inputs and equal-length
  inputs with a differing byte. Round-trip empty containers and bytes
  including `0`, `128` and `255` through both conversion directions.
- Compare static and interpreter diagnostics for file effects in initializers
  and differentiated execution. Cover a helper chain and a call target the
  static graph cannot resolve. Permit the same operation in an ordinary
  runtime function.
- Preserve existing single-file behavior, prelude shadowing and dataset
  readers. Run the workspace checks with the all-prelude link test.

## References

- [Decisions 94, 190, 211 and 214–223](../../memory/MEMORY.md)
- [Self-hosting runtime guide](../self-hosting/runtime.md#g4--modules-and-general-file-io)
- [G3b lists and prelude choices](2026-12-18-g3b-lists.md)
- [G2b patterns and coverage choices](2026-12-18-g2b-patterns.md)

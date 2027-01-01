# efe

This is the reference. If you are new to Efe, start with the [README](../README.md) and the [guide](guide/README.md).

The toolchain for Efe, a new systems programming language for building AI
systems (LLMs, ML models, neural networks). Source files use the `.efe`
extension, and the toolchain is called `efe`: crates are named `efe_*`, and the
command-line tool is `efe`.

The IR's text format, [`efe-ir 1`](ir/efe-ir-1.md), is frozen. The
[pre-freeze plan](self-hosting/pre-freeze.md) shows how it got there and what
comes next. For the plan to bootstrap an
Efe compiler that emits x86-64 assembly, see the
[compiler guide](self-hosting/compiler.md).

This repository holds the toolchain so far:

- **`crates/efe_lexer`** turns `.efe` source text into tokens.
- **`crates/efe_parser`** turns those tokens into a syntax tree with spans.
- **`crates/efe_resolve`** connects every name in that tree to its declaration.
- **`crates/efe_check`** gives every expression a type and a shape, and reports
  what doesn't fit, such as `[B, T, D] @ [V, D]`.
- **`crates/efe_ir`** lowers a checked file to the intermediate representation
  (IR): SSA values with structured control flow. `efe ir file.efe` prints it.
- **`crates/efe_interp`** interprets the IR: `efe run file.efe` calls the
  program's `fn main()`.
- **`std/prelude.efe`** is the standard library: the built-in functions,
  declared in Efe itself. The resolver takes their names from it,
  and the checker their signatures.
- **`crates/efe_cli`** builds the `efe` command. `efe check file.efe` runs every
  checking stage and prints its diagnostics; `efe ir file.efe` also lowers the
  file and prints its IR; `efe run file.efe` runs it. Each new stage plugs
  into it.

All crates share the same guarantees:

- **Pure Rust, `std` only.** Each crate depends only on the workspace crates
  below it: the parser on the lexer, the resolver on both, the checker on all
  three, the IR on all four, the interpreter on all five, the CLI on the
  lexer, the parser, the resolver, the checker, the IR and the interpreter. The one dev-dependency is `efe_ir`, in the parser, the resolver
  and the checker: their test helpers lower every program that checks clean
  (see "Testing").
- **Safe.** The toolchain crates use `#![forbid(unsafe_code)]`. The only
  exceptions in the repository are the counting allocators of two tests,
  [footprint](../crates/efe_interp/tests/footprint.rs) and
  [allocations](../crates/efe_interp/tests/allocations.rs) (decisions 208 and 259).
- **Zero-copy.** Names, literals and doc comments are `&str` slices of the
  source, in tokens and in the tree alike.
- **Never panics.** That holds on any input, and deterministic fuzz tests check
  it.
- **Recovers from errors.** One pass reports every problem. A bad region becomes
  an `Error` token, then an `Error` node, and everything around it still parses.

## Quick start

```sh
cargo build
cargo test
cargo run --bin efe -- check examples/tiny_transformer.efe
cargo run --bin efe -- ir examples/tiny_transformer.efe
cargo run --release --bin efe -- run examples/hello.efe
cargo run --example parse_dump -- examples/tiny_transformer.efe
cargo run --example dump -- crates/efe_lexer/tests/fixtures/attention.efe
```

- **`efe check`** prints every diagnostic, then one summary line per file.
- **`parse_dump`** prints the syntax tree as an S-expression, then renders every
  diagnostic (lexing and parsing alike) with a caret line.
- **`dump`** prints each token on its own line (`line:col`, kind, lexeme, newline
  flag), then every lexing error.

All three exit with 0 for a clean file, 1 if there were errors, and 2 if a file
could not be read.

## The `efe` command

```text
efe check <file.efe>...   lex, parse, resolve and type-check each file; print every diagnostic
efe ir <file.efe> [-o <out.ir>]
                          check a file, then print its intermediate representation,
                          or write its exact bytes to <out.ir>
efe run <file.efe> [--seed N] [-- <args>...]
                          check a file, then run its `fn main()`
efe build <file.efe> [-o <out.exe>] [--keep]
                          check a file, then make a Windows program of it (experimental)
efe --help                print usage
efe --version             print the version
```

`cargo build` puts the binary at `target/debug/efe`. For a function whose
line 2 forgot its `;`, `efe check bad.efe` prints, on stderr:

```text
error: expected `;`
 --> bad.efe:2:14
  |
2 |     let a = 1
  |              ^

bad.efe: 1 error
```

- **Output.** Diagnostics use the lexer's caret format, with the file's path in
  the `-->` line, as rustc prints them. Control characters, and invisible ones that
  change the direction of text, are shown as `\u{1b}`. In the source line a tab stays.
  Each file ends with one summary line: `path: ok`, or `path: N errors`. Everything goes to stderr except `--help`,
  `--version` and the IR that `efe ir` prints.
- **`efe ir`** takes one file. If it checks clean, its IR goes to stdout (see
  "The IR" below) and the exit status is 0; otherwise its diagnostics and the
  summary line go to stderr, with status 1, as for `efe check`. A module that
  breaks the IR verifier's rules is a bug in the toolchain; it is reported on
  stderr, with status 1. `-o <out.ir>` writes the exact bytes to a file
  instead, the input an IR reader accepts: Windows PowerShell 5.1's `>` would
  save UTF-16. It replaces the file only after a successful write, so a
  failed check or write leaves an existing one as it was. A source file of the
  program is not replaced. On macOS, Efe can't see this if the source comes from
  `/dev/stdin`.
- **`efe run`** takes one entry file and optionally `--seed N` (default 0)
  for `normal` and `uniform`. It checks and lowers the program, then runs
  `main()` or `main(args: list[str])`. Only UTF-8 arguments after `--` are
  passed to the program. The entry can return nothing or a prelude `Result`.
  A successful return exits 0. A returned `Err(e)` prints `e` on stderr and
  exits 4. Compile and invalid-entry errors exit 1, usage or unreadable
  entry-file errors exit 2, and runtime errors exit 3. Program arguments
  given to a parameterless entry are a usage error.
- **`efe build`** makes a Windows program of one entry file: see "Native programs" below.
- **Standard output never panics.** Every command writes stdout through one
  writer. When the reader goes away (`efe ir big.efe | head -1`), the command
  stops quietly with status 0, as a Unix filter does.
- **Exit status.** 0 if every entry and its imports are clean, and 1 for
  compile errors, including unreadable imports. A usage error or an entry
  file that cannot be read as UTF-8 gives 2, which wins over 1.
- **Stack.** Each file is checked on a thread with an 8 MiB stack. At the
  parser's nesting limit, an unoptimized build needs close to 1 MiB, all a
  Windows main thread has; resolving and type-checking stay within that.
  `parse_dump` does the same. The libraries themselves spawn no
  threads (see "Depth limits" below).
- **What it covers.**
  - Today `efe check` runs the lexer, the parser, name resolution, and type and
    shape checking.
  - Each stage runs only on a file the stages before it passed cleanly. A
    declaration lost to a syntax error would otherwise make every use of it look
    undefined, and an undefined name would cascade into type errors.
  - Later stages add their diagnostics to the same report.

### Native programs

`efe build app.efe` checks a program like `efe check`, and then makes `app.exe`, a program for Windows on x86-64. It is
**experimental** (decisions 353 to 356). The program needs no other file, and prints what `efe run` prints.

- **What version 0.1.0 covers** is whole numbers of every type, `bool`, functions, `if`, `while` loops and printing, also of constant
  text. It refuses a program that could have more than 5,000 blocks open at once.
- **What `main` covers** so far is whole numbers of every type, `f32`, `f64`, `bool`, constants outside functions, functions, `if`, `match`,
  `while` loops, `for` loops over a range and printing, also of constant text. A constant outside functions can be a whole
  number, a decimal number, a `bool`, a text or `()`. A range works in a `for` loop or a `print`, directly or from a `let`
  without `mut`. A program that could have more than 5,000 blocks open at once is built too, and stops with the same error as under
  `efe run` if that happens.
- **Decimal numbers** on `main` can be computed, compared, printed, and converted from and to whole numbers. `**` on decimal
  numbers, `exp` and its like, and the four narrow types aren't covered yet.
- **In both,** only functions that `main()` reaches count. On `main`, those that a constant outside functions reaches count too, and so
  does each such constant, also one that nothing uses: it is computed before `main()` starts. [The design](self-hosting/backend.md) says what comes next.
- **Types of numbers.** In 0.1.0 a literal needs a type, from a `let x: i64`, a parameter or a suffix as in `2_i64`. Only the
  number in a conversion, as in `i32(300)`, and the count of a shift need none. On `main` no number needs a type.
- **On Linux and macOS** it writes the same file, byte for byte, and the last line says that it is a program for Windows.
- **Files.** Without `-o`, the program goes into the current folder, with the name of the source file. `-o <out.exe>` gives
  another place, whose folder has to exist. An older file there is replaced, but only after everything else has worked. A source file of
  the program is never replaced. `--keep` also writes the IR and the assembly text beside the program, as `app.ir` and `app.s`.
- **Something that isn't covered yet** gives this message on stderr, for the first such place:

  <!-- The test `what_is_not_covered_yet_is_shown_in_plain_words` has the exact message. -->

  > error: \`efe build\` can't compile this yet

  Under it stand the line with a mark, what is covered, and the backend's own words for a bug report. If the place is
  inside the standard library, the message shows the call that leads there. In 0.1.0, a note suggests a type for a number without one,
  as in `2_i64`, but only if the program is still right with it and needs nothing else that isn't covered. A mistake in the program gets the same message as from `efe check`.
- **Exit status.** 0 if the program is written, 1 for a mistake in the program or something that isn't covered, and 2 for a
  usage error or a file that can't be read or written.

**How it works.** The compiler is written in Efe: `compiler/build.efe` with the backend, the assembler and the `.exe` writer. It is
built into `efe` together with the runtime, as the standard library is, and the interpreter runs it. So `efe` works from any
folder, and whoever changes `compiler/` or `runtime/` has to build `efe` again to try it. `crates/efe_cli/src/toolchain.rs` lists the files.

## Modules

Given an entry file and `util/math.efe` under the same directory:

```efe
// util/math.efe
pub fn double(n: i64) -> i64 { 2 * n }
```

```efe
// app.efe
import util.math;

fn main() { print(math.double(21)); }
```

`efe check app.efe`, `efe ir app.efe`, and `efe run app.efe` follow the
imports from `app.efe`'s directory. Each entry passed to `efe check` has its
own graph. Imports match the exact case of all directory and file names,
including on Windows. The toolchain reserves `std`.
The file of an import has to be an ordinary file, also behind a link, and may have at most 64 MiB.

The last path component becomes the local binding. `import util.math as m;`
binds `m` instead. Import bindings and top-level declarations must have
distinct names within a file. Only `pub` items can be used through another
file's import. Public structs expose every field, and public function
signatures, enum variant fields, exported layer members and public constants
must expose public types. Write `m.Type` in a type annotation and
`m.Enum.Variant` to build or match an enum variant.

Imports initialize before the files that depend on them. When several files
import the same module, it initializes once. A cycle is a compile error
with the position of each import in the cycle. Printed IR uses dotted
source labels, for example `@util.math:2:1..2:41`.

## File I/O

Paths are relative to the process working directory. The prelude provides
these whole-file operations.

| Operation | Successful result |
|---|---|
| `read_text(path)` | UTF-8 text as `str` |
| `read_bytes(path)` | File bytes as `tensor[u8; _]` |
| `write_text(path, text)` | Number of bytes written as `u64` |
| `write_bytes(path, data)` | Number of bytes written as `u64` |

Each returns a `Result` with a `FileIoError` on failure. `Read(path, kind, message)`
and `Write(path, kind, message)` carry a portable `FileIoKind` and the OS
message. Match on `FileIoKind.NotFound`, `PermissionDenied`, `IsDirectory`,
or `Other`. `InvalidUtf8(path,
offset)` gives the zero-based byte offset of the first invalid sequence.
Reads and writes preserve line endings and any existing byte-order mark.

Writes stage bytes in a `.efe-write-*.tmp` file beside the destination.
After closing it, they replace the destination in one rename. A failure
removes the temporary and leaves any previous destination in place. This
includes a replacement Windows refuses because the destination is held open.
Writes do not sync data to disk.

File I/O can run in ordinary functions. Module initializers and execution
under a differentiation tape cannot run these four operations, even through
helpers. The checker follows resolved calls, and the interpreter guards
the paths whose targets are learned at runtime.
A function taking `grad` is differentiated from entry to return. Do file
operations in its caller.

`same_bytes(a, b)` compares entire byte tensors and returns `false` when
their lengths differ. `bytes_to_list(data)` and `list_to_bytes(items)` copy
between byte tensors and `list[u8]`. Byte tensors are packed, and a `list[u8]`
takes one byte per item too, with room to grow after `push`. On the 64-bit
runtime, a list of numbers without a type yet takes 16 bytes per item.

## Name resolution

`efe_resolve::resolve(src, &file)` connects every name to its declaration. It
covers each name used as a value, a type or a tensor dimension, and each
`self.member`. A layer method whose `forward` misspells a parameter gets:

```text
error: layer `Attention` has no member `Wq`
 --> model.efe:9:26
  |
9 |         let q = x @ self.Wq;
  |                          ^^
  = help: did you mean `self.W_q`?
```

| Item | What it is |
|------|------------|
| `resolve(src, &file) -> ResolveOutput` | Resolves a parsed file. Never panics; skips `Error` nodes. |
| `ResolveOutput<'a>` | `defs` (every declaration, indexed by `DefId`), `uses` (every resolved name, sorted by span), `diagnostics` (sorted by span). `def(id)`, `use_at(span)`. |
| `Def<'a>` | `name`, `kind` (`DefKind`), and `span` (`None` for built-ins). |
| `DefKind` | `Fn`, `Layer`, `Struct`, `Const`, `Member { layer, role }`, `Field`, `Param`, `SelfParam`, `Local { mutable }`, `LoopVar`, `DimVar { owner }`, `RankVar { owner }`, `DtypeVar { owner }`, `BuiltinFn`, `BuiltinType`. |
| `Use` | The name's `span`, the `def` it refers to, and its `role`: `Value`, `Type`, `Dim` or `Member`. |
| `ResolveError` | `kind`, `message`, `span`, `line`, `col`, `hint`. Implements `Display` and `std::error::Error`. |
| `render_resolve_error(src, &err)` | The lexer's caret format. |

### Rules

- **Items.** Top-level items (`fn`, `layer`, `struct`, `enum`, `let`
  constants) share one namespace and are visible everywhere in the file, in
  any order. A constant that is a size or a pattern may also stand after
  another constant whose type or value needs it. Structs and layers are types, and also constructors:
  `Config(d: 512)`.
- **Enums** (Stage G2a). An enum is a type; its variants are reached through
  it, `Shape.Circle`, which resolves the enum as a type and the variant as a
  value, at the variant's own name. An unknown variant is an error naming
  the closest (`` `Shape` has no variant `Circel` `` with the hint ``did you
  mean `Shape.Circle`?``). A local of the enum's name hides it: `Shape.x` then
  reads a field of the local. A `match` arm's names are locals of that arm
  only, each bound once.
- **Locals.** A `let`, a parameter or a `for` variable is visible from the next
  statement to the end of its block.
  - A `let` is resolved before its name is bound, so `let x = x + 1` reads the
    outer `x`.
  - Shadowing is allowed, in the same block or an inner one, as in Rust:
    `let x = x |> norm;`.
- **Duplicates** are errors, and the hint points at the first declaration. They
  are: two items with one name, two parameters of one function, two members of
  one layer, two fields of one struct, and two `name:` arguments in one call.
- **`self`** is a contextual keyword.
  - It may only be the first parameter of a layer method, untyped:
    `fn forward(self, x)`. There it names the layer.
  - `self.member` is checked against the layer's `param`s, `buffer`s and
    methods.
  - A bare member name is an error with the hint to write `self.`. `self`
    anywhere else is an error.
- **Dimensions.** A name in a tensor shape is a top-level constant or a
  dimension variable.
  - An unknown name in a function's parameter or return types declares a
    dimension variable for that function. In a layer member's type, it declares
    one for the whole layer.
  - Every use of `B` in one signature means the same size, and the body can
    use it.
  - Anywhere else (bodies and constants), a dimension name must already exist.
    A struct field's dimension must be one the struct declares, or a constant.
  - The names inside dimension arithmetic resolve the same way: in
    `tensor[f16; B, 4 * D]`, `D` is the constant and `B` the variable. The
    first occurrence of a new name, even inside `2 * N`, declares it.
  - A parameter is never a dimension, in the signature (`fn f(n, x:
    tensor[f32; n])`) or in the body.
  - A dimension variable reads as an integer in the body (`zeros(B, T)`,
    `len(x) == B`): a size is known at run time from the input shapes.
  - A `let` or `for` variable may not take the name of a dimension, rank or
    dtype variable in scope (`let B = 3;`): the value and the shape would
    differ. Nor may a method's parameter take its layer's dimension's name.
- **Rank and dtype variables.** In a function's signature, `..S` declares a
  rank variable (any number of dimensions), and a capitalized name in a
  tensor's element slot declares a dtype variable: `fn relu(x: tensor[E; ..S])
  -> tensor[E; ..S]`.
  - The element slots are read first, so a bare `E` anywhere in the signature
    (`-> E`, `a: E`) is the dtype variable, in any order. A bare unknown type
    is never declared, so `x: Confg` still gets "did you mean `Config`?".
  - Only a function's signature declares them. In a body they must come from
    the signature; in a layer member, a struct field or a constant they are
    errors.
  - Dimension, rank and dtype variables share one namespace per function:
    `tensor[T; B, T]` is an error. An item wins over a would-be dtype
    variable: `tensor[Config; B]` is "a struct, not an element type".
- **Struct dimensions.** `struct Batch[B, T] { x: tensor[f16; B, T]; }`
  declares the struct's dimensions, in order.
  - A use names them, `Batch[B, T]` (in a signature that declares `B` and
    `T`), or writes plain `Batch` for fresh, unrelated sizes.
  - The number of dimensions must match the declaration. A struct without a
    list, a layer and a built-in type take none.
  - A declared dimension that no field uses is an error.
- **Conversions.** A dtype called like a function converts: `f32(x)`,
  `x |> f32`, or a dtype variable's `E(x)`. Anywhere else a dtype is still not
  a value, and the error suggests the call.
- **Functions without a body** (`fn relu(…) -> …;`) are an error in your files,
  with the hint "add a body: `{ … }`". The standard library declares the
  built-ins this way (`efe_resolve::resolve_library` accepts them).
- **Initializers** (`param W: T = normal(D, D, std: 0.02);`) may name
  constants, items, built-ins and the layer's own sizes. They run while the
  layer is built, so `self` and the other members are not available, and the
  errors say so.
- **`where` bounds** (`where E: float`) must each name one of the function's
  element-type variables, once. A bound counts as a use for the single-use
  guard, so `fn finite(x: tensor[E; ..S]) -> tensor[bool; ..S] where E: float`
  names `E` enough.
- **The single-use guard.** A dimension, rank or dtype variable named only once
  in its function or layer is an error. It relates nothing to anything, so it
  is a typo or should be a wildcard: `_` for a dimension or a dtype, `..` for
  any number of dimensions. Inside arithmetic (`2 * N`) the hint is to make
  the whole dimension `_`. Every use counts: the signature, the return type
  and the body. When two such names of one kind are close, as in
  `fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt])`, they get one error, at
  the later name, suggesting the earlier. A name that starts with `_` (`_T`)
  is used once on purpose and is never reported, as `_x` in Rust:

    ```text
    error: dimension `Tt` is used only once
     --> f.efe:1:46
      |
    1 | fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt]) { }
      |                                              ^^
      = help: did you mean `T`? Use `_` for an unconstrained dimension
    ```
- **Types** are structs, layers, the built-in types and dtype variables. Using
  a function as a type, a type as a value, or a local as a dimension is a
  "wrong kind" error.
- **Hints.** A misspelt name gets "did you mean …?". The candidate is the name
  in scope of the right kind with the smallest edit distance (over chars, not
  bytes).
  - Names of two to five chars allow 1 edit, six to eight allow 2, and so on.
    One-char names allow none, except a change of case.
  - Ties go to the innermost scope.
- **Left to the checker.** Field access on anything but `self` (`cfg.d_model`),
  and named-argument labels, need types, so `efe_check` checks them (see "Type
  and shape checking" below).

### The prelude

Every file can use these without declaring them. A file's own item or local
with the same name shadows a built-in. Most functions are declared by the
standard library, `std/prelude.efe`; the rest (`prelude::SPECIAL` in
`crates/efe_resolve/src/prelude.rs`) are typed by rules. "Built-ins" under
type checking lists what each takes.

| Group | Names |
|-------|-------|
| Elementwise math | `abs` `exp` `log` `sqrt` `round` `floor` `ceil` `sin` `cos` `tanh` |
| Activations | `relu` `gelu` `sigmoid` `softmax` |
| Reductions | `sum` `mean` `max` `min` `norm` `argmax` |
| Elementwise pairs | `maximum` `minimum` |
| Shapes and creation | `len` `transpose` `reshape` `expand` `zeros` `ones` `normal` `uniform` `zeros_like` `ones_like` |
| Random draws | `randint` `sample` |
| Checks | `finite` |
| Bits and wrapping | `to_bits`, and `<type>_from_bits` for the six float types and `i8` to `i64` (`f32_from_bits` `i64_from_bits` …); `wrapping_add` `wrapping_sub` `wrapping_mul` |
| Training | `cross_entropy` `parameters` |
| Data | `load_idx` `load_bytes` |
| Text (Stage G1c) | `bytes` `from_utf8` `from_utf8_lossy` `parse_bool` and `parse_<type>` for each numeric dtype (`parse_i64` `parse_f32` …); `str(x)` is the type `str` called |
| Model helpers the samples use | `embed` `unembed` |
| Output | `print` (`print_text`, deprecated) |
| Enums (Stage G3a) | `Option[type T]` (`Some(v: T)`, `None`) and `Result[type T, type E]` (`Ok(v: T)`, `Err(e: E)`), written in Efe; a file's own `Option` or `Result` hides them |
| Lists (Stage G3b) | `push` `pop` `insert` `remove` `last` `concat` `chars`, signatures; `contains` `index_of` `reverse`, written in Efe and compiled with a program that calls them (decision 187) |
| Maps (Stage G3c) | `get` `has` `keys` `values`, signatures; `get_or`, written in Efe (decision 201); `remove(m, k)` and `len(m)` share the list built-ins' names |
| Types | `list`, which takes its element type: `list[i64]`; `map`, which takes its key and value types: `map[str, i64]` |
| Types | `bool` and the 15 numeric dtypes (`f16` `bf16` `f32` … `u64`) |

`log` is the natural logarithm; progress output uses `print`.

## Type and shape checking

`efe_check::check(src, &file, &resolved)` gives every expression a type and a
shape, and reports what doesn't fit before anything runs. `efe check` runs it
on every file that parsed and resolved cleanly:

```text
error: matmul inner dimensions don't match
 --> model.efe:2:18
  |
2 |     let logits = h @ W_out;
  |                  ^^^^^^^^^ [B, T, D] @ [V, D]: D ≠ V
  = help: did you mean `h @ W_out.T`?
```

| Item | What it is |
|------|------------|
| `check(src, &file, &resolved) -> CheckOutput` | Checks a parsed and resolved file. Never panics; treats `Error` nodes and unresolved names as already reported. |
| `CheckOutput` | `types` (every expression's type, sorted by span, each span once), `diagnostics` (sorted by span start), `untyped_constants` (the constants each use of which adapts to its context), `weak` (the values no context typed, whose type the table gives as its default), `constant_order` (the top-level constants in the order they are computed). `type_at(span)`, `is_weak(span)`, `has_errors()`. |
| `CheckError` | `kind` (`CheckErrorKind`), `message`, `span`, `line`, `col`, `label` (the note after the carets), `hint`. Implements `Display` and `std::error::Error`. |
| `render_check_error(src, &err)` | The lexer's caret format, with the label after the carets. |
| `type_text(&ty, &resolved)` | A type as you would write it: `tensor[bf16; B, _, 4 * D]`, `f32`, `Batch[B, T]`. |
| `ty`, `dim` | The type model: `Ty`, `TensorTy`, `Shape`, `Dt`, `Rest`; sizes as `Dim`, `Poly`, `Atom`. |

### Rules

- **Types.** A tensor type has an element type and a shape. A scalar such as
  `f32` is a tensor of rank 0, so one library signature can cover scalars and
  tensors. Structs (`Config`, `Batch[B, T]`), layers, `str` and ranges are
  the other types.
- **Text: `str`** (Stage G1a). Valid UTF-8, indexed by **byte offsets**
  (decisions 105 and 113). It is a type of its own, not an element type:
  `fn f(name: str) -> str`, a struct field `label: str`, `let NAME = "x";`;
  `tensor[str]` is an error.
  - `a + b` joins two `str` values; `== != < <= > >=` compare them into a
    `bool`. Nothing else applies, and a `str` never meets a number: `"n=" + 3`
    is an error: write `"n=" + str(3)`, or `f"n={n}"` (Stage G1c).
  - `<` compares bytes, which is Unicode **code-point order**, not a
    dictionary's: it isn't locale-aware, so Turkish `ı` and `İ` (U+0131,
    U+0130) sort after every ASCII letter, and `İ` before `ı` (decision 114).
  - `len(s)` counts bytes: `len("Şensoy")` is 7.
  - `s[i]` is the byte at offset `i`, a `u8`. `s[a..b]` (and `s[a..]`,
    `s[..b]`, `s[..]`) is the `str` between two offsets, which must lie on
    character boundaries. When the text and the offsets are known while
    checking (a literal or a constant holding one; integer literals or
    constants), an offset out of range or inside a character is a compile
    error: `"Şensoy"[1..]` gives "byte offset 1 is inside the character `Ş`
    (bytes 0..2)", with the hint "slice at a character boundary: 0 or 2".
    Otherwise the same message comes when the program runs.
  - A `str` is never changed byte by byte: `s[0] = 65` is an error with the
    hint `s = s[..i] + t + s[i + 1..]`.
- **Bit operators** (Stage G1b, decisions 107 and 117): `& | ^ << >>` on
  integer scalars and tensors, elementwise with the same broadcasting as `+`,
  and `!x`, which is bitwise not on an integer and logical not on a `bool`.
  - `& | ^` need one element type on both sides, as `+` does: `i32 & i64`
    is an error with the hint to convert one side. An untyped literal adapts
    (`x & 0x0F` with a `u8` `x` is a `u8`), and `let m: u8 = !0;` is 255.
  - A shift has its left side's type, and its count may be any integer type:
    `x << i` with a `u8` `x` and an `i64` loop variable `i` is a `u8`.
  - A shift count that is negative, or at least the left type's width (`i4`
    has 4 bits), is a compile error when the count is known while checking:
    "shift count 8 is out of range for `u8`, which has 8 bits: it must be 0 to
    7". Otherwise the same message comes when the program runs. The width is
    the left side's final type, so `let x: i4 = 1 << 5;` is caught.
  - On `bool` they are errors with hints (`&&`, `||`, `!=` for `^`), and on
    floats too; `x ^ 2.0` gets "`^` is exclusive or; for a power, write
    `x ** 2.0`".
  - Constants fold through them, so `let K = 1 << 3;` is a size of 8, and
    stay untyped: `let MASK = (1 << 6) - 1;` adapts to a `u32` as `63`
    would. A `<<` folds only with the width it will have when the program
    runs (a known integer type, or an untyped constant's `i64`), so
    `"abc"[0x80_u8 << 1]` is `"abc"[0]`.
- **Text from values and back** (Stage G1c, decisions 108, 109, 119):
  - `str(x)` is `print`'s text of one value: `str(0.1_bf16)` is `0.1`, the
    shortest text that reads back. Since Stage G3a it formats an enum or a
    struct too, `str(Option.Some(v: 1))` is `Option.Some(v: 1)` (decision
    177). It never decodes bytes: that is
    `from_utf8(b)`, checked, and `from_utf8_lossy(b)`, which replaces each
    bad part with U+FFFD. `bytes(s)` gives a `str`'s bytes.
  - `parse_<type>(s)` for each of the 15 types, and `parse_bool(s)`, read
    exactly what `str` writes, plus a leading `+`: no spaces, `_` or `0x`.
    So `parse_t(str(x))` gives back `x`, bit for bit, for every value of
    every type except NaN, which reads back as a NaN (and `NaN != NaN`).
- **Interpolated strings** (decisions 110, 112, 123): only `f"…"`
  interpolates; `{{` and `}}` are literal braces.
  - A hole `{value}` holds any one-line expression without a string
    literal in it (bind one to a `let` first). Without a spec, it shows any
    value as `print` does, a tensor or a struct included.
  - `{value:spec}`: the spec starts at the first `:` outside parentheses and
    brackets, so `{mean(softmax(x, axis: 1)):.3}` works. It is a subset of
    Rust's, `[[fill]align][0][width][.precision][x|X|b|o]`: `{name:>8}`,
    `{n:04}`, `{l:.3}`, `{word:*^10}`, `{w:08x}`. Widths count characters.
  - A spec goes on a scalar or a `str`, and its parts must fit: `.N` a
    float, `x X b o` an integer (two's complement when negative, as in
    Rust: `{-1_i8:x}` is `ff`), `0` a number. Each of those is checked while
    checking; a value whose type isn't known then is checked when the
    program runs, with the same messages.
- **`-> _`** declares a return type not written down (decision 126): the
  value is checked when the program runs, as an untyped parameter is.
  `_` works wherever a type is written.
- **Sizes** are polynomials over names with integer coefficients, compared in a
  normal form: `B * T` equals `T * B`, and `4 * D` equals `2048` when `D` is
  512. Messages keep the names you wrote, and when a constant's value decides
  a mismatch, the label shows it too: `4 * D (= 2048) ≠ 2047`. A constant used
  as a size must be an integer. A size that overflows, or grows past 64 terms,
  is an error.
- **Unknowns match anything.** `_`, a tensor type without a rank
  (`tensor[f32]`), an untyped parameter and what `parameters(…)` returns are
  gradual: they fit any size, rank or type, and everything known around them
  is still checked. An element type that no argument of a call determines
  (all of them untyped) is unknown in the result, not its default; so is one
  that only a literal determines beside an untyped argument, since the
  untyped one might be any type the literal adapts to. A type is only claimed
  where it is certain (decision 269): an operator with a side of unknown
  element type, a reduction of one, and a broadcast against an open rank leave
  open what the other side can't settle.
- **An assignment is checked as a `let` is** (decision 261). A variable has
  one type, written or inferred, so `let mut n = 1; n = u;` with an untyped
  `u` holding text stops at the assignment.
- **An `if` or a `match` has the type every branch guarantees** (decision
  262). `let n = if c { u } else { 1.5 };` is of unknown type, and `let m: i64
  = n;` is checked when the program runs. Where the expected type is known
  directly, as in `let m: i64 = if c { u } else { 1.5 };`, a return, an
  argument or a field, each known branch must fit it while compiling
  (decision 269).
- **Element types never mix.**
  - Two tensors, or two typed scalars, must share one element type:
    `bf16 + f32` is an error, with the hint `bf16(y)`.
  - A scalar adapts to a tensor's element type within its kind, so an `f32`
    learning rate times a `bf16` gradient is `bf16`.
  - Integers and floats never mix: `0.001 * step` with `step: i64` gets the
    hint `f32(step)`.
  - Unsuffixed literals, sizes read as numbers (`1.0 / sqrt(D)`), and top-level
    constants without an annotation take their type from context, or `i64` and
    `f32` when there is none. A value no context typed (`300` in `u * 300`
    with an untyped `u`) is weak: when the program runs it takes the type of
    what it meets.
  - **A local constant adapts to each use** (Stage G1d, decision 128): an
    immutable `let` without an annotation whose value is a constant
    expression (number literals, arithmetic and bit operators, top-level
    constants and other such locals) works like a top-level constant.
    `let mask = 0x3F;` then serves `w & mask` with a `u32` `w` and `b & mask`
    with a `u8` `b`. Its value is computed where the `let` is, weak (an
    `i64` or `f64`), and each use converts it, so a value a use can't hold
    (`let k = 300;` meeting a `u8`) is an error when the program runs, at
    the use, as for a top-level constant. A use nothing types keeps the
    default, `i64` or `f32`.
    - `let mut k = 3;` is an `i64`, fixed where it is bound (decision 40), and
      so is a `let` with an annotation, a suffix (`0x3F_i64`) or a call:
      `let c = sqrt(2.0);` in a function is an `f32`, so `w * c` with a
      `bf16` `w` is a compile error, though a top-level `let C = sqrt(2.0);`
      adapts (the top-level rule looks at the type, the local one at the
      expression). Never a silent difference.
    - A float expression rounds once, from its `f64` value, where it used
      to round at each step in `f32`: `let t = 0.1 * 0.1 + 0.2; print(t)`
      prints `0.21`, as the same top-level constant does, where it printed
      `0.21000001` before G1d.
    - Its value is weak, so it holds `u64` values too: `let all =
      0xFFFF_FFFF_FFFF_FFFF;` serves a `u64`. Since Stage G1e a top-level
      constant is weak the same way (decision 136), so `let ALL = …;` does
      too.
  - **A constant's value is checked against typed uses while compiling**
    (Stage G1e, decision 137), as a literal's is. Where the value is known
    then (literals, operators, constants), a typed use that can't hold it is
    an error:
    - "`k` is 300, and `u8` holds only 0 to 255" (`let k = 300;` meeting a
      `u8`);
    - "`full` is -1, and `u32` holds only 0 to 4294967295", with the
      `!u32(0x0F)` hint (`let full = !0;`);
    - "`big` is 1e39, beyond the finite range of `f32`" (`let big = 1e39;`),
      while `1e-50` gives 0.0, as `x * 1e-50` does.
    - The literal check's rules decide, from the same code. A value that
      depends on a call, or whose computation the run would stop (an
      overflow, `1 / 0`), is checked when the program runs, where it
      happens; so is any use in untyped code.
  - **A whole number where a float is wanted is a float** (decision 267):
    `sqrt(1 / 4)` is 0.5, as it is with a type annotation, and `let a = 9;
    sqrt(a)` is 3.0. `sqrt(1_i64)` stays an error, and `print(1 / 4)` prints 0.
  - **An integer constant computed with `/` is never a float** (decision
    133). `let q = 7 / 2;` is 3, while `x * (7 / 2)` with an `f32` `x`
    divides exactly (10.5). So `x * q` is a compile error, "`q` is an
    integer computed with `/`, which rounds toward zero, so it can't be used
    as `f32`", hint "write the division with floats, as in `7.0 / 2.0`, or
    convert it: `f32(q)`".
    - That holds local or top-level, and through a constant that names one
      (`let r = q + 1;`).
    - Integer uses don't change, `f32(q)` converts, and constants without
      `/` (`WARMUP`) work with floats as before.
    - Untyped code stops at the use instead: "an integer computed with `/`
      can't become `f32`". That covers any `/` of two untyped integers, so
      untyped `x * (7 / 2)` stops too, where typed code gives 10.5.
  - **An integer literal must fit its type.** `300` as an `i8` is an error
    ("integer literal `300` doesn't fit `i8`, which holds -128 to 127"), and
    so are `-1` as a `u8` and any literal beyond `i128`. A `-` written right
    before a literal is part of it, so `-8_i4` fits. A weak literal is
    checked when the program runs, except one past `u64` or below `i64`,
    which fits no integer type and is an error while compiling, typed or
    untyped (`let big = 99999999999999999999;`).
  - **A literal of a float type must stay finite.** `1e5` as an `f16` is an
    error ("float literal `1e5` is beyond the finite range of `f16`", with
    the hint that the largest finite `f16` is 65504), and so is `500.0` as an
    `f8e4m3` (largest 448). Losing precision is fine: `65519.0` rounds to an
    `f16`'s 65504. A value computed when the program runs overflows to
    infinity instead (`f8e4m3` saturates at 448).
  - `f32(x)` converts: it keeps `x`'s shape and changes its element type.
- **Elementwise operators** (`+ - / % ** .*` and comparisons): two shapes
  combine when they are equal, or when the lower-rank one equals the other's
  last dimensions exactly, as a bias `[H]` with `[B, T, H]`. Nothing stretches
  a size of 1: `[B, 1, D] + [B, T, D]` is an error, labelled `1 ≠ T`, whose
  hint is the `expand(…)` call that does (for `maximum`, `minimum` and a
  matmul's batch dimensions too). `/` on integers truncates.
- **`*` needs a scalar on one side.** `A * W` on two matrices is an error whose
  hint points to `.*` (elementwise) and `@` (matrix product).
- **`&&` and `||`: the left side decides.** A scalar `bool` on the left
  short-circuits (the right side runs only if needed), so the right side must
  be a scalar `bool` too: `c && m` with a tensor `m` is an error, with the hint
  to put the tensor on the left (`m && c`) or to expand the scalar. A tensor
  on the left is elementwise, both sides evaluated. A right side whose rank
  isn't known is checked when the program runs.
- **`@`** follows NumPy, except that a batch size of 1 isn't stretched. The inner sizes (the left's last, and the right's
  second to last) must be equal, and the leading dimensions combine as for an
  elementwise operator: `[B, T, D] @ [D, V]` is `[B, T, V]`. A rank-1 operand
  is a vector. When the right side looks transposed (its last size is the one
  that fits), the hint suggests `.T`, which swaps the last two dimensions.
- **Indexing.** An integer index drops a dimension, and a range slices it. A
  slice's size is `end - start` when both are known, so `x[.., ..T - 1]` has
  size `T - 1`. The number in a `let mut`, a list or a map may change, so
  `let mut n = 2; ones(n)` has the size `_`.
- **Calls.**
  - A function's sizes, rank variables and element-type variables are bound
    fresh at each call, from the arguments. Sizes written as arithmetic
    (`2 * N`) are then checked against those bindings.
  - A size that no parameter names on its own can't be bound, and is reported
    at the signature: "`N` can't be inferred from the parameters".
  - Arguments match by position, then by label. A misspelt label gets "did
    you mean", and no "missing argument" error on top of it.
  - `x |> f(a)` is `f(x, a)`, and `x |> f` is `f(x)`.
  - Structs are built with named arguments, and their dimensions come from the
    fields: `Batch(x: x, y: y)` is a `Batch[B, T]`.
  - Layers are built by calling them (see "Layers" below).
  - Built-ins are typed by the standard library's signatures, or by rules
    (see "Built-ins" below).
- **`where` bounds.** A function's element-type variables can be bounded:
  `where E: float`, `int` or `number` (any numeric type, not `bool`).
  - At each call, the argument must fit the bound: `exp` of an `i64` tensor is
    an error, with the hint `f32(i)`.
  - Inside the body, `E` may only do what its bound allows. Without a bound
    it could be `bool`, so `x * 0.5` and `relu(x)` need `where E: float`;
    `x * 2`, `x + x`, `-x`, `x < y` and `x @ y` need `where E: number`; an
    `E` used as an index or a size needs `where E: int`. No bound makes `E` a
    `bool`, so `&&`, `!` and conditions never take one. `x == y`, conversions
    and library calls that don't need a bound (`zeros_like`) work on any `E`.
    The hint names the missing bound.
- **Layers.**
  - **Initializers.** A member can say what it starts with:
    `param W_q: tensor[bf16; D, D] = normal(D, D, std: 0.02);`. The
    initializer is checked against the member's type, in the layer's own
    context (its sizes are fixed, as in its methods).
  - **Building.** `Attention()` builds a layer. Members are given by name and
    override their initializers (`Attention(W_q: w)`); a member without an
    initializer must be given ("`Attention(…)` needs `causal_mask`, which has
    no initializer"). A layer size an initializer reads (`Q` in `param W:
    tensor[f32; Q, Q] = normal(Q, Q)`) must come from a member given, one
    that has it as a whole dimension: `Sq()` is an error, with the hint
    `Sq(W: …)`.
  - **Every size must be readable.** A struct's or layer's size that appears
    only inside arithmetic (`struct Twice[N] { x: tensor[f32; 2 * N]; }`) is
    an error where it is declared: no value can tell what `N` is. And a size
    read as a number must be carried by something passed in: a whole
    dimension of a tensor, or of a struct whose fields carry it. The layer's own sizes are renamed for each call, so the
    members given must agree on them; the result's type is the layer, whose
    sizes stay unknown from outside.
  - **`param` or `buffer`.** A `param` is trained, so it must be a float
    tensor or a layer; other state is a `buffer`.
  - **Nesting.** A layer can hold layers (`param attn: Attention =
    Attention();`), but not one that leads back to it: `layer A { param a: A; }`
    is an error, reported once per cycle.
  - **Gradients.** `grad(loss, wrt: model)` with a layer has the layer's own
    type: its params hold gradients, and its buffers are zero. `wrt:` must be
    a float tensor or a layer (decision 66), and it must name a parameter of
    the enclosing function (`self` included) or a path of field and member
    accesses from one: `model`, `model.mlp`, `self.W`, `data.model`. A local,
    a constant, an index (`W[0]`), a call or other computed value, or a
    buffer is an error, with a hint (for a local: move the step into a
    function that takes the model as a parameter, as `train_step` does). The
    rule relies on parameters being immutable: each such path names one
    value for the whole call.
  - **Arithmetic.** Member by member, through nested layers: `+` and `-`
    between two layers of one type, `*` by a float scalar on either side, `/`
    by one on the right, and `-g`. A result keeps its left layer operand's
    buffers, so `model - lr * g` is a new `Model` with `model`'s buffers.
    Anything else on a layer is an error.
  - **`norm(g)`** of a layer is the global L2 norm of its params, an `f32`, for
    clipping: `g * (max_norm / norm(g))`.
- **Fields and methods.** `b.x` is the field's type with the struct's sizes
  filled in. `attn.forward(x)` calls a layer's method. A layer's sizes are
  fixed inside its own methods and unknown from outside.
- **Enums and `match`** (Stage G2a, decisions 142–149).
  - `enum Shape { Circle(r: f32), Rect(w: f32, h: f32), Empty }` declares
    variants with named fields. A variant is built as a struct is, its
    fields by name: `Shape.Circle(r: 2.0)`; one without fields is
    `Shape.Empty`. An enum may contain itself (`enum List { Cons(head: i64,
    tail: List), Nil }`); a struct that contains itself without an enum in
    between can never be built, so it is an error naming the path
    (`` struct `Node` contains itself, so no value of it can be built:
    `Node.next` ``).
  - `match v { pattern => value, … }` takes the first arm whose pattern
    matches. A pattern is `_`, or a variant naming the fields it binds by
    name, in any order: `Shape.Rect(w, h)`, `Shape.Rect(w: width, ..)`
    renames `w` and stands `..` for the rest, `w: _` binds nothing. Without
    `..` a pattern names every field.
  - **Literal, range, constant and or-patterns** (Stage G2b, decisions
    143, 146, 154, 155). On an integer: a number (`0x41`, `-1`), a
    half-open range (`0x30..0x3A` includes its start and stops before its
    end; `0x80..` runs to the type's end and `..0x30` from its start), or a
    constant. On a `bool`: `true`, `false`. On a `str`: a text. A constant
    is a top-level constant or an immutable local whose value is known
    while compiling (`let KW_FN = "fn";`); any other name is an error with
    the hint to compare in an `if`, and a name never binds, so `n =>` is an
    error with the hint to write `_`. `A | B` takes either; it binds no
    names. There are no float patterns. A number or bound the value's type
    can't hold, and an empty range (`5..5`), are errors. An arm's value is an expression or a
    block; an assignment or a `return` goes in a block, `=> { x = 1; }`,
    and written without one it is an error whose hint quotes it in a block
    (decision 151).
  - Without `_`, a `match` covers its value's type: every variant of an
    enum, every integer of its type (`..0x80` and `0x80..` cover a `u8`;
    a gap is named as a pattern, `` this `match` doesn't cover `58..` ``),
    or `true` and `false`. A `str`, and an integer whose type is known only
    when the program runs, need `_`. An arm, or one alternative of an arm,
    that earlier ones already cover can never match and is an error: a
    repeated variant or literal, a covered range, anything after `_`, and a
    `_` after everything is covered (`every variant of `Shape` is already
    covered`). Partial overlap is fine; the first arm wins. The arms' values
    join as an `if`'s branches do; in statement position they are dropped.
    A value of unknown type is matched against the enum its patterns name.
  - An enum has no fields to read: `s.r` is an error with the hint to match
    it.
  - `==` and `!=` compare two enums or two structs of one type: the same
    variant and equal fields. Every field must compare to one `bool`
    (numbers, `bool`, `str`, and such enums and structs); a tensor field is
    an error naming it. Numbers compare as `==` does, so a value with a
    `NaN` field is not equal to itself, as a float `NaN` isn't. `<` and the
    other operators don't apply.
- **Generics** (Stage G3a, decisions 161, 166, 167, 171–176).
  - `fn first[type T](l: List[T]) -> Option[T]`, `enum List[type T] { …
    }` and `struct Batch[B, type T] { … }` declare type variables in `[…]`
    after the name; a struct lists its sizes first. A name that is neither
    declared nor a type stays an error (`Shap` never becomes a generic), and
    a type variable is not a size.
  - A type names its arguments by place, `List[i64]`, `Pair[str, f32]`,
    `Batch[4, i64]`; a type named alone (`Option`) has unknown ones.
  - A call's type arguments are inferred, never written: `first[i64](xs)`
    is an error with the hint to drop the brackets and annotate the value.
    A type argument the arguments don't fix comes from a typed position:
    an annotation, an argument, a field, a return value, the other branch of
    an `if` or a `match`, or the other side of `==`. `let o: Option[i64] =
    Option.None;` and `if found { Option.Some(v: i) } else { Option.None }`
    need nothing more; `let x = Option.None;` is an error, ``nothing here
    says what `Option.None`'s `T` is``, with the hint to annotate it.
    Operators pass no context. A value of unknown type fixes nothing and
    leaves the arguments it meets unknown. A top-level constant settles its
    type where it is declared (decision 180): `let N = Option.None;` is an
    error with the hint `let N: Option[i64] = …`, whatever uses it.
  - Inside generic code a value of type `T` may be stored, passed,
    returned and matched; `print(x)`, `str(x)` and `f"{x}"` format it as
    `print` shows any value, through one routine (decision 175), and a
    format spec on it (`f"{x:.3}"`) is an error. Since decision 177 `str`
    formats an enum or a struct directly too. `==` and `!=` need
    `where T: eq`, or `key`; any other operation is an error.
  - **Bounds.** `where T: eq` allows `==` on `T`; `where K: key` also
    rules out a float anywhere inside, struct and enum fields included,
    since a `NaN` key could be stored but never found. They go on functions
    and on enum and struct declarations, `struct Counter[type K] where K:
    key { … }`; a function taking a `Counter[K]` gets `K: key` without
    writing it. Every bound is checked once types have settled, so a hole a
    later annotation fills is checked as what filled it: `` `Option[f32]`
    can't be `wrap`'s `K`, which must be `key` ``. So is `==` on a value
    whose type arguments weren't fixed yet. A bound failing on a bare type
    variable hints `` add `where T: key` after the signature ``.
  - **Recursion keeps its type variables** (decision 176). A generic type
    on a cycle back to itself takes bare type variables or closed types as
    arguments: `Tree[T]` and `Tree[i64]` inside `Tree`, not
    `Nest[Option[T]]` inside `Nest`. A call that can reach its caller again,
    directly or through other functions, gives the callee's type variables
    bare type variables or closed types too: `fn f[type T](x: T) {
    f(Option.Some(v: x)) }` is an error. Otherwise the types a program runs
    at would never end, and a backend couldn't specialize it.
  - A struct holding itself through a type argument (`struct S { b:
    Box[S]; }` with `struct Box[type T] { v: T; }`) is the error above; an
    enum in between ends the chain.
  - **When the program runs**, one function serves every type: a value of
    a type variable is passed as it is. Where untyped code calls a generic
    function, a `check.call` binds the type variables from the arguments
    once, the typed ones seeding it, and holds them to their bounds, so
    `same(1, "a")` fails at the call ("`same`'s `T` is `{integer}` from its
    first argument but `str` from its second") and a float stops at a `key`
    bound (Stage G3b2, decisions 181 and 195; see "Carried types" under
    "What running does"). It holds element-type variables to their bounds
    too: `fn half(x: tensor[E; ..S]) … where E: float` stops an untyped `i64`
    (decision 255).
  - A struct's or enum's `where` clause holds where a value is built or
    written, also in untyped code (decision 263).
- **Lists** (Stage G3b, decisions 160, 162, 165, 168, 183, 184, 188).
  - `list[T]` holds items of one type. `[…]` is a list by its items or its
    context: text, enums, structs, lists or type variables make one
    (`["a", "b"]` is a `list[str]`); numbers and tensors make a tensor, as
    before, unless the literal stands where a list is expected. That
    context is an annotation, an argument (by place or by label), a field,
    a return value, a body's value or a `for` header, looking through
    parentheses, blocks, `if` and `match`, never through an operator:
    `let xs: list[i64] = [1, 2];` and `total([1, 2])` are lists, while `xs
    == [1, 2]` compares a list with a tensor, an error whose hint is `let
    xs: list[i64] = […];`.
  - `[]` is always a list; its element type comes from a typed position or
    the other branch of an `if` or `match` (decision 171), and nothing
    giving it is an error with the hint `let x: list[i64] = …`.
  - **A type that a later line settles** (decision 347). After that line, the
    value works as if its type had been written. Before it, the value can be
    printed, stored and passed on, and `==` settles its type from the other
    side. Anything else that needs the type is an error there, such as an
    operator, a field, an index, `len` or a condition: in `let mut l = [];
    for i in 0..3 { for x in l { print(x + 1); } l = push(l, i); }`, `` `+`
    needs the type of `x`, and nothing before it settles that type ``, with
    the hint `let mut l: list[i64] = []`. The same holds for `[:]` and
    `Option.None`, and in code after a `return`. `remove(v, k)` needs the
    type of `v` only if `k` can't be an integer: with one, it is taken as
    a list's.
  - **Changing a list:** `push(xs, x)`, `pop(xs)`, `insert(xs, i, x)` and
    `remove(xs, i)` return the changed list, written in place when it is
    held once; there are no methods. Dropping the result is an error with
    the hint `` keep it: `xs = push(xs, 2)` `` (decision 162). `xs[i] = v`
    replaces an item. `last(xs)` reads the last item; read an item before
    removing it (decision 165). `last` and `pop` of an empty list, an index
    out of range, and a slice out of range are runtime errors.
  - **Reading a list:** `xs[i]` is an item and `xs[a..b]` a new list (one
    index or one range); `len(xs)` counts items, an `i64`; `for x in xs`
    walks the list as it was when the loop started (decision 168);
    `chars(s)` gives a `str`'s code points as a `list[str]`.
  - **Joining and comparing:** lists join only with `concat(xs, ys)`; `+`
    on two lists is an error with the hint `concat(xs, ys)`, so `+` stays
    arithmetic (decision 184). `==` compares items when they compare
    (decision 183): a list of tensors is an error, and a list of keys is a
    `key`. `str(xs)` and `f"{xs}"` format a list as `print` does.
  - **In the prelude, written in Efe:** `contains(xs, x)` and
    `index_of(xs, x)` (with `where T: eq`; `index_of` returns an
    `Option[i64]`, decision 188) and `reverse(xs)`. A file's own item of
    the name hides each. Inside them, names resolve against the prelude and
    the built-ins only, never the program's items (decision 189): a
    program's own `push` doesn't change `reverse`, and where it has its own
    `Option`, `index_of` returns the prelude's, named `std.Option`.
  - A struct holding a list of itself (`struct S { kids: list[S]; }`) is not
    a cycle: a list may be empty. Recursion through a list keeps its type
    variables, as any other (decision 176).
- **Maps** (Stage G3c, decisions 163, 164, 168, 200–205).
  - `map[K, V]` maps keys of one type to values of one type. `K` must be a
    `key` (decision 163): an integer, `bool`, `str`, or an enum, struct or
    list of those, with no float anywhere inside, so a `NaN` can never be
    stored and then not found. A map is never a `key` itself. A signature
    that mentions `map[K, V]` with a type variable `K` gets `K: key`
    without writing it (decision 173).
  - **The literal** (decision 200) is `["a": 1, "b": 2]`, typed by its
    entries or its context as a list literal is: `let m: map[str, f32] =
    ["a": 1];` gives `1.0`. `[:]` is the empty map; nothing giving its
    types is one error, on the key's type, with the hint `let x: map[str,
    i64] = …`. The parser tells a map from a list by the first entry's
    `:`. Two keys whose values are known while compiling and equal are an
    error naming the key (decision 203); computed keys that turn out equal
    behave as successive `m[k] = v`: the later value wins, at the first
    key's position.
  - **Reading a map** (decision 164): `m[k]` is the value at `k` (a missing
    key is a runtime error naming it, with the hint to test it with `has`
    or read it with `get` or `get_or`), `get(m, k)` an `Option[V]`,
    `has(m, k)` a `bool`, `get_or(m, k, d)` the value or `d`, and `len(m)`
    the number of entries. A key of another type is an error ("this map's
    keys are `str`, not `{integer}`"), whether or not the map holds an equal
    number; a map takes one key, never a slice.
  - **Changing a map:** `m[k] = v` inserts or replaces; a replaced key keeps
    its place (decision 163). `m = remove(m, k)` deletes, written in place
    when the map is held once; removing a missing key is a runtime error
    naming it, and dropping the result is decision 162's error. A key
    removed and inserted again goes to the end. `remove` of a value whose
    type isn't known may be the list's or the map's: it takes any key, and
    its result is of unknown type too (decision 312).
  - **Walking a map** (decision 168): `keys(m)` and `values(m)` are lists
    in insertion order. `for k in m` is an error with the hint `for k in
    keys(m)`, which leaves room for a pair form once tuples exist (decision
    205).
  - **Comparing and formatting** (decision 202): `==` is true when both maps
    hold the same keys with equal values, in any order. Keys compare by what
    they hold, not by the types they carry (decision 311): `1_u8` and `1_i64`
    differ, and two empty lists are equal. Every key is looked up first, and
    then the values compare in the left map's order, each one completely
    before the next (decision 310). A map of tensors doesn't compare.
    A map prints in insertion order as its literal reads,
    text quoted (`["a": 1, "b": 2]`), `[:]` when empty; `str(m)` and
    `f"{m}"` agree. Any other operator on maps is an error.
  - **An index into a value of unknown type** is checked when the program
    runs, since the value may be a map: `u(xs)["a"]` on a list is a runtime
    error, "an index must be an integer, not `str`".
  - **Order is not a locale's** (decision 114): `keys` follows insertion,
    never a sort.
- **Statements.**
  - An annotated `let` must fit its annotation.
  - Only a `let mut` variable, or a field or index of one, can be assigned.
  - `return` and a body's final expression must fit the declared return type.
    A function without `->` returns nothing.
  - A condition is a `bool` scalar.
  - An `if` without `else` has no value. Where its value would be used
    (`let x = if c { 1.0 };`, an argument, a return value), a block that ends
    in a value is an error, with the hint to add an `else`. As a statement,
    or as the last expression of a body without `->` or of a loop, its value
    is dropped and that's fine.
  - A `for` loop runs over an integer range. Its variable has the bounds'
    integer type: `i32` in `0..n` with `n: i32`, and `i64` when the bounds are
    literals. In untyped code it takes the bounds' type when the program runs,
    and two different types are an error there too (decision 297).
  - A loop whose variable can't hold every integer of its range is a runtime
    error before the first step (decision 298): `for i in 253_u8..n` with an
    untyped `n` of 257. With 256 it runs three times, since the end is excluded.
- **Constants** are checked in dependency order, so each can use the ones it
  depends on. They are computed before `main`, each after every constant it
  needs, also through the functions it calls, in any module (decision 293).
  - A cycle is an error that shows the path, also through a branch that never
    runs: with `let N = f(); fn f() -> i64 { M } let M = g(); fn g() -> i64 { N }`,
    ``constant `N` is defined in terms of itself: `N` → `f` → `M` → `g` → `N` ``.
  - A method called on a value of unknown type counts as every method of that
    name whose layer some constant's code makes (decision 296). Annotate the
    value with its layer to count only that one.

More examples, as `efe check` prints them:

```text
error: `+` needs one element type on both sides, but these are `bf16` and `f32`
 --> model.efe:2:5
  |
2 |     x + y
  |     ^^^^^
  = help: convert one side, as in `bf16(y)`

error: the shapes of `+` don't match
 --> model.efe:5:5
  |
5 |     a + b
  |     ^^^^^ [B, 1, D] + [B, T, D]: 1 ≠ T
  = help: a size of 1 doesn't stretch by itself; stretch it explicitly: `expand(a, B, T, D)`

error: `*` needs a scalar on one side
 --> model.efe:8:5
  |
8 |     A * W
  |     ^^^^^ [M, K] * [K, M]
  = help: use `.*` for elementwise multiplication, or `@` for matrix multiplication
```

### Built-ins

The standard library, `std/prelude.efe`, declares most built-ins as
signatures written in Efe, and each call is checked like a call of your own
function:

```text
fn exp(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float;   // also log sqrt sin cos tanh relu gelu sigmoid softmax
fn abs(x: tensor[E; ..S]) -> tensor[E; ..S] where E: number;  // also round floor ceil
fn finite(x: tensor[E; ..S]) -> tensor[bool; ..S] where E: float;
fn zeros_like(x: tensor[E; ..S]) -> tensor[E; ..S];           // also ones_like
fn sum(x: tensor[E; ..]) -> E where E: number;                // also max min
fn argmax(x: tensor[E; ..]) -> i64 where E: number;
fn mean(x: tensor[E; ..]) -> E where E: float;                // also norm
fn cross_entropy(logits: tensor[E; ..S, _], targets: tensor[I; ..S]) -> f32 where E: float, I: int;
fn embed(table: tensor[E; _, D], tokens: tensor[I; ..S]) -> tensor[E; ..S, D] where I: int;
fn unembed(h: tensor[E; ..S, D], table: tensor[E; V, D]) -> tensor[E; ..S, V];
fn bytes(s: str) -> tensor[u8; _];                            // text, Stage G1c
fn from_utf8(b: tensor[u8; _]) -> str;                        // also from_utf8_lossy
fn parse_i64(s: str) -> i64;                                  // and parse_<type> for every type, and parse_bool
fn f32_from_bits(b: tensor[u32; ..S]) -> tensor[f32; ..S];     // and <type>_from_bits for the other float types and i8 to i64
```

`cross_entropy` gives an `f32` loss whatever the logits' type, as in
mixed-precision training. The library's variables are its own: a call
renames each for that call, so none can reach your types.

The rest can't be one signature, because their result's shape depends on an
argument's value, they take any number of arguments, or they read a file or
the random generator. They are typed by rule:

| Call | Type |
|------|------|
| `print(…)` | `()`; any arguments |
| `len(x)`, `len(x, axis: k)` | the size of dimension `k` (0 by default): an integer that adapts like a size |
| `transpose(x, a, b)`, `transpose(x)` | `x` with dimensions `a` and `b` (the last two) swapped |
| `reshape(x, d1, …, dn)` | `x`'s elements as `[d1, …, dn]`; the element count must stay the same |
| `zeros(d1, …, dn)`, `ones(…)` | a tensor of those sizes, with a float element type that adapts like `0.0`; `f16(zeros(B, T))` converts. Where an integer or a `bool` is expected, the error's hint converts: "`zeros` makes floats; convert it: `i64(zeros(4))`" |
| `normal(d1, …, dn, mean:, std:)`, `uniform(d1, …, dn, low:, high:)` | random tensors of those sizes, for initializers; the labels are optional floats, and the element type adapts like `0.0` |
| `expand(x, d1, …, dn)` | `x` stretched to `[d1, …, dn]`: only sizes of 1 stretch, and leading dimensions may be added |
| `maximum(a, b)`, `minimum(a, b)` | elementwise; the operands are broadcast and converted as for `+`, and then compared |
| `parameters(l1, …)` | every parameter of those layers: `tensor[_]`, until Efe has lists |
| `norm(layer)` | the global L2 norm of the layer's params, an `f32` |
| `sum`, `mean`, `max`, `min`, `norm`, `softmax` with `axis: k` | `x` without dimension `k` (with it, for `softmax`); the element type is checked against the library's bound |
| `argmax(x, axis: k)` | an `i64` tensor: `x`'s shape without dimension `k` |
| `load_idx(path)` | a tensor whose element type and shape are known only when the file is read: `tensor[_]`. The path is any `str` (a literal before Stage G1c). A `let` annotation is checked against the data when the program runs |
| `load_bytes(path)` | the file's bytes, `tensor[u8; _]`: the element type and rank are known, the length only when the file is read. The path is any `str`; a `let` annotation's size is checked when the program runs |
| `randint(low, high, n)` | `n` integers drawn from `low..high` (the high bound excluded, like a range): `tensor[i64; n]`. The bounds are integer scalars; when both are known, the range must not be empty |
| `sample(logits, temperature: t)` | one index drawn per row of the last dimension: `[..S, V]` gives `tensor[i64; ..S]`, an `i64` for a single row. The logits are floats with at least one dimension; `temperature:` is an optional float (1 by default) |
| `str(x)` | `str`: the text `print` shows for one value, a number, a `bool`, a `str`, and since Stage G3a an enum, a struct or a type variable's value (decisions 108, 175, 177). A tensor of rank 1 or more is an error; for a `u8` row the hint is `from_utf8(b)` |
| `len(xs)`, `push(xs, x)`, `pop(xs)`, `insert(xs, i, x)`, `remove(xs, i)`, `last(xs)`, `concat(xs, ys)`, `chars(s)` | lists (Stage G3b): `len` an `i64`; the changing ones the new `list[T]` (in place when the list is held once); `last` a `T`; `chars` a `list[str]`. Indices are `i64`. Signatures in `std/prelude.efe` except `len`, typed by its rule |
| `m[k]`, `get(m, k)`, `has(m, k)`, `get_or(m, k, d)`, `keys(m)`, `values(m)`, `remove(m, k)`, `len(m)` | maps (Stage G3c): `m[k]` a `V` (a missing key is a runtime error naming it); `get` an `Option[V]`; `has` a `bool`; `get_or` a `V`, written in Efe; `keys` a `list[K]` and `values` a `list[V]`, in insertion order; `remove` the new `map[K, V]` (in place when held once); `len` an `i64` |
| `print_text(x)` | **deprecated** (decision 109): use `print(from_utf8_lossy(b))`, which prints the same. It still works: `()`, printing a `u8` scalar or row as UTF-8 text. Another element type is an error with the hint `u8(x)`, a matrix one with the hint to print a row |

An axis counts from the end when negative (`-1` is the last), and its value
must be known: a literal, `-1`, or a constant. When it or the tensor's rank
isn't known, the shape is unknown. An axis out of range is an error.

## The IR

`efe_ir::lower(src, &file, &resolved, &checked)` turns a checked file into a
`Module`: the program as SSA values with structured control flow, in the
style of MLIR's `scf` dialect. It is what the interpreter will run, and what
compile-time differentiation and code generation will start from. `efe ir`
prints it. The text's grammar and the meaning of every op are in
[`docs/ir/efe-ir-1.md`](ir/efe-ir-1.md), and its first line is always
`efe-ir 1`:

```text
efe-ir 1

fn @report(%step: i64, %loss: f32) @171:1..181:2 {
  %0 = const 100 : i64 @173:15..173:18
  %1 = rem %step, %0 : i64 @173:8..173:18
  %2 = const 0 : i64 @173:22..173:23
  %3 = ne %1, %2 : bool @173:8..173:23
  if %3 @173:5..175:6 {
    return @174:9..174:16
  } else {
    yield @173:5..175:6
  }
  %4 = const 1000.0 : {float} @177:21..177:28
  %5 = adapt %4 : f32 @178:22..178:27
  %6 = mul %loss, %5 : f32 @178:15..178:27
  %7 = round %6 : f32 @178:9..178:28
  %8 = adapt %4 : f32 @178:31..178:36
  %9 = div %7, %8 : f32 @178:9..178:36
  %10 = const "step" : str @180:11..180:17
  print %10, %step, loss: %9 @180:5..180:37
  return @172:33..181:2
}
```

| Item | What it is |
|------|------------|
| `lower(src, &file, &resolved, &checked) -> Module` | Lowers a file that every earlier stage passed cleanly. Never panics. |
| `lower_source(src) -> Option<Module>` | Parses, resolves, checks and lowers; `None` if any stage reported a problem. |
| `verify(&module) -> Vec<VerifyError>` | Every structural rule the module breaks; empty for a lowered clean file. |
| `print(&module, src) -> String` | The text form above. |
| `Module` | `functions`, `globals` (in evaluation order), `structs`, `layers` (layouts), `defs` (names and kinds of the source's declarations), `main`. |
| `Function`, `Region`, `Op`, `OpKind` | A function's parameters, return type, slots, body and value types; each op's result, type, span and kind. |

### What the IR is

- **Functions stay functions.** A method is a function `@Layer::method` whose
  first parameter is `self`. Each member initializer is a function
  `@Layer::init::member` taking the layer's sizes it reads, and each
  constant's value is computed in its `global` block. `.` separates modules
  and an item, `::` an item and its members, and everything of the prelude is
  `@std.<name>`.
- **Every op defines one value,** with a type (the checker's types: sizes stay
  symbolic, as `tensor[bf16; B, _, 4 * @D]` with a constant `D`, and
  unknowns stay unknown) and the
  span of the source it came from. An op with no meaningful value (`local.set`,
  `print`, `for`) defines a `()` value, which the text doesn't print.
- **The text is a contract** for a backend written in Efe (decision 111):
  - each op ends in `@line:col..line:col`, from where its source starts to
    just after where it ends (columns count chars), so a reader can underline
    what a runtime error underlines;
  - a `check` op names its reason: `check %3, loaded_bytes` (`annotation`,
    `scalar_logic`, `loaded`, `loaded_bytes`, since Stage G1c
    `dropped_tail` and `dropped_return`, decision 126, and since Stage G3b2
    `field` and `return`, decision 192, and `item`, decision 265);
  - a call from untyped code to a function whose parameters carry a list's
    element type, a generic type's arguments or a type variable is preceded
    by `check.call @f(%a, %b)` (Stage G3b2, decision 195), and a function's,
    struct's or enum's bounds print after its signature (`fn @same[type
    T](%a: T, %b: T) -> bool where T: eq`), so a backend reading the text
    reproduces every runtime error. A `call.method` or `field_set` found by
    name has no check op, since its callee or field is known only when the
    program runs: the interpreter checks it where it resolves the name,
    with `check.call`'s rules and the field's declared type, and a backend
    resolving names must do the same;
  - a string constant is written as a source literal would be: `"`, `\` and
    `\n \t \r \0` escaped, other control and invisible characters as
    `\u{…}`, everything else as itself.
- **`let mut` variables live in slots,** `local.get $x` and `local.set $x, %v`;
  everything else is SSA.
- **A weak value's type names its kind** (Stage G1e, decision 136):
  `{integer}` or `{float}`, as messages write them. `_` stays for an element
  type or a size nothing knows, and `unknown` for a type nothing knows, whole
  or as an argument (`list[unknown]`).
  `print(7)` lowers `const 7 : {integer}`, and `ones(O)` with nothing around
  it is `tensor[{float}; O]`.
- **A local constant** (decision 128) is a weak value computed where its
  `let` is: `%0 = const 63 : {integer}`. Each use whose type is known is
  `%5 = adapt %0 : u32`, the conversion `global.get` of an untyped constant
  performs, split out; a use no context types reads `%0` itself.
- **Enums** (Stage G2a). Each enum's layout is a line, `enum @Shape {
  Circle(r: f32), Rect(w: f32, h: f32), Empty }`; a value is built by
  `%2 = enum.new @Shape::Rect(%0, %1) : @Shape`, its fields in declared order.
  A `match` is an op with one region per arm, each headed by its pattern:
  `@Shape::Rect(w: %5 : f32, h: %6 : f32) => {` defines the fields the arm binds, in
  field order (a field not bound isn't listed), and `_ => {` matches
  anything. Since Stage G2b an arm's alternatives are folded to values and
  joined by ` | ` (decision 156): `48..58 | 65 => {`, `..0 => {`, `"fn" |
  "let" => {`, `true => {`. Each region ends as an `if`'s does.
- **Generics** (Stage G3a, decision 167). A generic function stays one
  function that keeps its type variables, `fn @first[type T](%l: @List[T])
  -> @std.Option[T]`; values of a type variable are passed as they are, and a
  backend may specialize the function per type later, which decision 176
  keeps finite. Layouts list their type variables as declared, `struct
  @Pair[type A, type B] { a: A, b: B }` and `enum @List[type T] { Cons(head:
  T, tail: @List[T]), Nil }`, and a value's type names its arguments,
  `@std.Option[i64]`. `str(x)` of a type variable's, an enum's or a struct's
  value lowers to `format %x, ""`, as `f"{x}"` does. The prelude's `Option` and `Result` appear only in a
  program that uses them, first, in the prelude's order (decision 174),
  so where a program first mentions one doesn't move the text.
- **Lists** (Stage G3b). A list literal is `%2 = list.new %0, %1 :
  list[i64]` (`list.new` alone for `[]`); a `[…]` the checker made a tensor
  stays `array`. The list functions are built-ins, `%6 = push %4, %5 :
  list[i64]`; `index` and `index_set` read and replace an item or slice a
  list, and `for %x in %xs { … }` walks a list as it walks a range. The
  prelude's functions written in Efe that a program calls are compiled with
  it and printed first, in the prelude's order (decision 185); their
  positions are in `std/prelude.efe`, marked `@std:167:1..175:2`
  (decision 187), so a backend knows which text a position is in.
- **Maps** (Stage G3c). A map literal is `%4 = map.new %0: %1, %2: %3 :
  map[str, i64]`, its keys and values in source order (`map.new` alone for
  `[:]`). `m[k]` and `m[k] = v` are `index` and `index_set` on a map, and
  `get`, `has`, `keys`, `values` and `remove` are built-ins, `%5 = get %m,
  %k : @std.Option[i64]`. `get_or` is linked from the prelude like `contains`.
  `remove` of a value of type `unknown` prints `unknown` (decision 312).
  A map's layout is not in the text: a backend that needs to match the
  interpreter's order and hashing reads "Maps" under "What running does".
- **Control flow is structured.** `if` has two regions, which yield its value;
  `for %i in %r { … }` runs over a range; `while { … condition %c } do { … }`
  has a condition region and a body. `return` ends any region and leaves the
  function, and `unreachable` ends a region whose every branch returned.
- **Tensors, structs and layers are values.** `x[i, j] = v` is
  `local.set $x, index_set(local.get $x, [i, j], v)`, and `s.f = v` uses
  `field_set` the same way. The value is evaluated first, then the indices,
  as in Rust.
- **Constants** are evaluated once, before `main`, each after all that its
  code can read, with ties in source order. An untyped constant (`let WARMUP = 1_000;`) is weak
  (`global @WARMUP: {integer} untyped`), computed as a local constant is,
  and each use converts it to the type the checker gave that use.

### What lowering removes

- `x |> f(a)` is `f(x, a)`; named arguments are put in parameter order, and a
  struct is built with its fields in declared order.
- An `if` used as a value yields from its regions; a block's tail is its value;
  a body's tail is returned.
- `Attention()` calls the initializer of every member not given, then builds
  the layer. A layer size an initializer reads comes from a given member's
  shape (the checker makes sure one gives it).
- A value no context typed (see "Type and shape checking") has the element
  type `_`: `const 300 : _`, `dim %x, 0 : _`. It takes its type when the
  program runs.
- Every size a clean program reads has a source, so lowering it never needs
  `dim.unbound`; that op, which raises a runtime error naming the size,
  remains as a backstop for files with errors and untyped code.
- `model - lr * g`, `-g` and `norm(model)` expand member by member, through
  nested layers, at the expression; a result's buffers come from its left
  layer operand.
- A scalar `a && b` becomes `if a { b } else { false }`; a tensor's is the
  elementwise `and`; one whose rank isn't known is `and_then`, decided when
  the program runs.
- A size read as a number (`zeros(B, T)`) reads the dimension of the argument
  that binds it: `dim %x, 0`, negative after a `..`, through struct fields or
  `self`'s members when needed.
- A `let` annotation more precise than its value's type (an untyped
  parameter, a `tensor[_]`) becomes a `check` op, run when the program runs.
  So does an assignment to a variable of such a type, and a value that enters
  a list, map or generic enum of such an item type.
- A function that contains a `grad` is marked `tape`.

### The verifier

Every value is defined once, before its uses, in its region or an enclosing
one, with the type its definition gives it. Every region ends in a terminator
that fits it (an `if` arm in `yield` with a value exactly when the `if` has
one, a loop body in a value-less `yield`, a `while` condition in `condition`;
`return` and `unreachable` anywhere), and only there. A `return` fits the
function's return type, a `yield` its `if`, a write its slot, a call's
arguments the callee's parameters (element type and rank, where both are
known). Functions, globals, slots, layouts and field indices exist, and calls
and constructions have one value per parameter, field or member; a
`map.new`'s keys and values come in pairs (Stage G3c). No type is
the already-reported `{error}`. Spans lie in the source and in their function.
A function is marked `tape` exactly when it holds a `grad`. No function that a
global's body can reach reads that global or a later one (decision 295).

## Running programs

`efe_interp::run(&module, &mut out, &options)` evaluates a lowered module's
constants, in dependency order, then calls its `fn main()`; what `print`
prints goes to `out`. Run it on a thread of `efe_interp::STACK_SIZE` bytes
(64 MiB), as `efe run` does:

```text
runtime error: shapes of `+` don't match: [2, 3] + [4]
 --> model.efe:2:5
  |
2 |     a + b
  |     ^^^^^
  = note: called from model.efe:6:5
  = note: called from model.efe:10:5
```

| Item | What it is |
|------|------------|
| `run(&module, &mut out, &options) -> Result<Stats, Stop>` | Runs `main`. |
| `run_with_args(&module, &args, &mut out, &options)` | Passes UTF-8 arguments to `main` and reports a returned `Err(e)` separately from runtime errors. |
| `Options` | `seed` (for `normal` and `uniform`, default 0), `max_calls` (default 1,000), `max_blocks` (default 5,000), `tape_budget` (what one `grad`'s tape may hold, its nodes and saved tensors, default 2 GiB), and `stack_budget`, a backstop (default 60 MiB). |
| `STACK_SIZE` | 64 MiB: the stack a run needs. |
| `Stop` | `Error(RuntimeError)`, `OutputClosed` (a broken pipe), or `Output(io::Error)`. |
| `RuntimeError` | `message`, `span`, `hint`, and `calls`, the active call sites, innermost first. |
| `render(src, path, &err)` | The caret report, headed `runtime error:`, with up to ten `note: called from` lines. |
| `Stats` | `copies`: how often `x[i] = v` had to copy a shared tensor. |

### What running does

- **Values.** A tensor stores its elements in its own element type: a `u8`
  image takes a byte per pixel, a `bf16` tensor two bytes per element, an
  `i4` one byte per element. Tensors, structs, enums and layers are values,
  shared until written (copy-on-write).
- **Enums** (Stage G2a). A variant's fields are checked against their types
  where it is built, so a typed use checks only which enum a value is. A
  `match` takes its value when that is its last read, and an arm's fields
  move out of a value held once, so `t = match t { Tok.Word(s) =>
  Tok.Word(s: s + "x"), … }` appends in place. Dropping, comparing and
  printing never recurse once per field: a 1,000,000-node list is built,
  compared, printed and freed in constant stack (decision 144). A value of
  another kind than an arm's pattern expects, possible only in untyped
  code, is a runtime error where typed code fails to compile (`` this
  `match` matches a `Shape`, not `i64` ``), and so is a pattern number its
  type can't hold (`` the pattern `300` doesn't fit `u8` ``); a weak value
  matches by value.
- **Lists** (Stage G3b). A list is a value, shared until written: `xs =
  push(xs, x)`, `xs[i] = v` and the other changes write in place when the
  list is held once, through a local, a helper or a field, and copy it
  first otherwise (`Stats::copies` counts each copy). A list inside a list
  changes in place too: `xs[i] = push(xs[i], v)` moves the item out and
  writes it back when the index is a constant, an immutable value or the
  same `let mut` variable at the read and the write (decision 190), as a
  field does. A list carries its element type (below), so a typed boundary
  checks it at the same cost at any size. Dropping, comparing and printing
  never recurse: a list nested 1,000,000 deep is fine (decision 183). In
  untyped code, a `[…]` whose items aren't all tensors is a list, decided
  when the program runs. Text inside a list, a struct or an enum prints
  quoted and escaped, as a literal is written (`["a, b"]`, `Q(s: "x, y")`;
  decision 182); a `str` on its own prints raw. A runtime error inside one
  of the prelude's functions points into `std/prelude.efe`, whose text is
  compiled into the toolchain, with "called from" notes in the program
  (decision 187).
- **Carried types** (Stage G3b2, decisions 181 and 192–196). A list carries
  its element type, and a generic enum value its type arguments, from the
  moment it is built, so where a value whose type isn't fully known
  statically meets a typed parameter, `let`, field or return, a check
  compares what it carries, never the items: the same cost at any size.
  - **What is carried:** a tensor's element type, rank and sizes; `str`; an
    enum's or a struct's declaration and type arguments; a list's element
    type; a map's key and value types (Stage G3c, decision 204). A
    non-generic enum carries nothing (decision 145 checks it by its enum).
    A struct's sizes and type arguments come from its fields when a check
    needs them, and a container carries them (decision 272).
  - **Where it comes from:** a `[…]` or a generic enum written where its
    type is fully known takes that type, one shared node per type; an
    untyped value given there is checked first (`let xs: list[i64] =
    [u(1)]`). Elsewhere it comes from the items or fields. `[]` and
    `Option.None` where nothing fixed their type, including inside a generic
    function, carry an unknown type, which every boundary takes and later
    items fill in.
  - **At load time** the interpreter resolves known list, generic enum
    and map types once per construction site. A typed `push` skips the
    type comparison when the item and list element have the same closed
    static type, the list actually carries that shared type and the item
    needs no weak-number conversion. A list from a generic function can
    still carry an unknown type. Its first push establishes what it holds.
  - **What enters** a container of known item type through `push`, `insert`,
    `concat`, `xs[i] = v`, `m[k] = v`, a literal or a generic enum is checked
    against that type, sizes included, where its own type leaves something
    open (decisions 254 and 265): "this item should be `tensor[f32; 2]`, but
    it is `tensor[f32; 3]`", or this key, this value, or field `v` of
    `Option.Some`.
  - **Changes:** `push`, `insert`, `concat`, `xs[i] = v` and the `[…]` of
    untyped code keep one kind, element type and rank: anything else is an
    error where it happens (``` `push` can't put a `str` in a `list[i64]` ```).
    Sizes that differ widen to `_` (a list of variable-length sequences is
    normal). A typed place that meets `_` sizes checks element type and rank
    only, leaving the sizes to the item reads.
  - **What is read** (decisions 272 and 273). An item always has the sizes its
    static type names. Where the container carries `_` for one, `xs[i]`, `m[k]`,
    a `for`, `last`, a `match` binding and the result of a generic call compare
    the item with its type: "this item of a `list[tensor[f32; _]]` should be
    `tensor[f32; 2]`, but it is `tensor[f32; 3]`". Where it carries the size, or
    the type names none, a read compares nothing. The container itself may stay
    open, as may a slice of it or a list inside it.
  - **Type parameters.** In a call of `fn pick[type T](a: T, x) -> T`, an
    untyped `x` returned as `T` must be what `a` made it, and the fields of a
    `struct S[type T] { a: T; b: T; }` agree on `T`, as an enum's do.
  - **Weak numbers convert** (decision 197), so untyped code matches typed
    code exactly. A weak number takes only a type of its kind (an integer
    any number type, a float a float type), at a change and at a boundary:
    one joining a list of known type converts there (`300` pushed onto a
    `list[u8]` fails: "this item can't become `u8`"), a call converts its
    untyped arguments to the type the others settle ("argument `b` of `same`
    can't become `u8`: …", decision 268; see below where all are untyped),
    a list whose type turns known converts its earlier weak items once, and
    a list or enum still carrying a weak type converts where it meets a
    known one. It converts in place when it is held only there; otherwise a
    list keeps its converted copy for that type until it changes, so a
    typed function called on it in a loop converts it once. Floats round
    once to the target, as typed code rounds its literals.
  - **Untyped arguments settle an element type together** (decision 314). In
    a call of `fn f(x: tensor[E; N], y: tensor[E; N])` with only untyped
    tensors, a float makes `E` an `f32`, or an `f64` if a finite value is
    beyond `f32`. Integers alone make it an `i64`, or a `u64` if one is above
    `i64`, and an `f32` with `where E: float`. All of them then have that type,
    in any order: `f(u([1, 2]), u([1.5, 2.5]))` gets `[1.0, 2.0]`, where `u`
    hides a type. A number that the type can't hold is an error. Items in a
    list, map, enum or generic struct whose type names `E` count like
    arguments. An empty one counts by the type it carries, if it carries one.
    Inside the function, a `return`, `let`, assignment, field or item of such a
    type converts its items the same way.
    A type variable `T` leaves untyped values as they are.
  - **The checks** are IR ops, emitted only where a value's static type
    isn't fully known and the type it meets carries a list's element type,
    a generic type's arguments or a type variable, so typed code runs none:
    `check %v, field` and `check %v, return` (`annotation` for a `let` or an
    assignment, and `item` for what enters a container), and `check.call
    @f(…)` before a call, which
    binds `f`'s type variables once across the arguments and holds them to
    `f`'s bounds (`where T: eq` in the IR), as one type: sizes that differ
    clash there, as `same(zeros(2), zeros(3))` fails to compile. A
    `check.call` only reads its arguments, so a value moved into the call
    is still held once. A method or a field found by name, of a value whose
    type wasn't known statically, is checked the same way where the name is
    resolved, with no op before it. An assignment to a variable and a write
    to a field are boundaries whatever the type.
  - **Sizes across members** (decision 253). Building a struct or layer
    binds its sizes afresh and holds every member to them, by a tensor's
    shape and by what a list, map or generic value carries. A write to a
    member holds the result to them where the static type doesn't fix the
    size, which for a layer is always, so a layer can't be resized one
    member at a time. A list that carries a `_` size passes, and its items are
    held to the size when they are read.
  - Bounds are held at calls, and a struct's or enum's also where a value is
    built or     built or written (decision 263). A carried type as deep as a million nested
    lists is built, joined, compared and dropped without recursion; a check
    walks only the type it is given.
- **Arithmetic.** Floats compute in `f32` (`f64` for `f64`), and each result
  is rounded to its element type, to nearest with ties to even; `@` and the
  reductions accumulate in `f32` (`f64`) and round once. Integers compute
  exactly: a result that doesn't fit its type is an error with the hint to
  convert first, as is dividing by zero.
- **Conversions.** An explicit conversion between floats (`f16(x)`) rounds;
  overflow becomes infinity (`f8e4m3`, which has none, saturates at ±448).
  From a float to an integer it truncates, and NaN or a value out of range
  is an error; narrowing an integer out of range is an error too.
- **Checks.** Everything the checker couldn't know is checked: every op's
  shapes and element types; each call's arguments against its parameters,
  which binds the callee's sizes (`B` in `tensor[f32; B, D]`) and checks that
  they agree; results; struct and layer construction; and the `check` ops.
- **Weak values.** A literal or size no context typed takes the type of what
  it meets, converted before the op: an integer becomes any number, a float
  any float. So untyped code computes what typed code computes (`u == 0.1`
  with a `bf16` `u` compares with the `bf16` 0.1). A weak value its type
  can't hold is an error, as the same literal in typed code is at compile
  time: `u * 300` with a `u8` `u`, `u * 1e39` with an `f32` `u`, `u * 1000`
  with an `f8e4m3` `u` (rounding is fine: `464.0` becomes `f8e4m3`'s 448).
  Alone it is an `i64` (a `u64` above `i64`'s range) or an `f32` (an `f64`
  above `f32`'s). A comparison always gives a plain `bool`.
  - **An untyped integer's value alone decides between `i64` and `u64`**
    (decision 313), whatever it was computed from: with `B` 2^63, `B >> 60` is
    8, an `i64`, so `!(B >> 60)` is -9. An untyped tensor is a `u64` one only if
    an element needs it. `!`, `<<` and `>>` work in that type, and a write into
    such a tensor has to fit it. `-`, `abs`, `sum`, `max`, `min` and `@` of
    untyped integers alone are exact, so `-B` is -2^63. A result that neither
    type holds is an error. `[…]` of untyped integers alone is an `i64` tensor.
- **`x[i] = v`** writes in place when the tensor has one owner; if something
  else shares it (`let mut a = b;`), the first write copies, so `b` never
  changes.
- **Maps** (Stage G3c, decisions 163, 204 and 207).
  - **Layout:** a map is its entries in insertion order (a removed entry
    leaves a hole, compacted once holes outnumber the entries and 8) and an
    open-addressing table of indices into them, probed linearly, grown to
    keep it at most half full. Replacing a value keeps its entry; removing
    and inserting again appends.
  - **Hashing is fixed:** FNV-1a over 64 bits, from offset basis
    `0xcbf29ce484222325` and prime `0x100000001b3`, over an encoding of the
    key: an integer is byte `1` and its value as a 16-byte little-endian
    `i128`; a `bool` byte `2` and `0` or `1`; a `str` byte `3`, its byte
    length as a little-endian `u64`, then its bytes; an enum byte `4`, its
    variant's position in its declaration as a little-endian `u32`, then
    its fields; a struct byte `5`, then its fields; a list byte `6`, its
    length as a `u64`, then its items. Every key of one map has one type,
    so no declaration is named: everything hashed is in the value and the
    IR's text. No seed is random, so a run, its
    timing and a backend's table are the same every time; the order a
    program sees is insertion order either way. Hashing and equality walk
    keys with a work list, never recursion.
  - **Carried types** work as a list's: a map built where its types are
    fully known takes them from its `map.new`, resolved once when the
    program is loaded, and an `m[k] = v` whose map, key and value types are
    all fully known skips the comparison, so typed code pays nothing.
    Elsewhere the first entry fixes the key and value types; a key or value
    of another kind is an error where it is inserted, and so is a key with
    a float inside. Weak keys and values convert at the change and once at
    a typed boundary, naming the entry ("the value of entry 1 is 300, and
    `u8` holds only 0 to 255"), and a weak map keeps its converted copy for
    a loop of typed calls.
  - **Lookups** refuse every key that `m[k] = v` would, as typed code does
    while compiling (decisions 196 and 305): a key of another type than the
    map's ("this map's keys are `str`, not `{integer}`"), one that no map can
    have, such as a tensor or a key with a float inside, or a range ("a map is
    read by a key, not sliced") is an error. So is a key whose type an untyped
    key in the map doesn't fit. A key of the map's type that isn't there gives
    `false`, `Option.None` or the default, and so does an untyped integer that
    the map's type can't hold. Typed code checks nothing when it runs: where
    the key has the static type of the map's keys, the checker has compared
    them.
  - **Moves:** `m[k] = v` writes in place when the map is held once, and
    `m[k] = push(get_or(m, k, []), v)` moves the value at `k` out, pushes,
    and puts it back (decision 201), as `xs[i] = push(xs[i], v)` does
    (decision 190): `get_or(m, k, d)` counts as a read of the path `m[k]`.
    So counting (`m[w] = get_or(m, w, 0) + 1`) and grouping take linear
    time, through a local and a field.
- **A value moves on its last use** (Stages G1d and G1e, decisions 122 and
  135), so building text or a tensor writes in place wherever it is held:
  `s = s + t`, `out = emit(out, t)`, `st.out = st.out + t`,
  `st.a.out = st.a.out + t`, `x = step(x)`, `st.w[i] = v`, state passed
  through a struct (`St(out: st.out + "x", n: st.n + 1)`), a field
  read in a branch (`st.out = if c { st.out + p } else { q }`), and a map's
  value grouped through `get_or` (`m[k] = push(get_or(m, k, []), v)`) each
  make no copy and take linear time.
  - One backward liveness pass over field paths finds every last use
    (`crates/efe_interp/src/moves.rs`). Its places are a variable or a
    value, and a field path in it. Along every path through the regions,
    the next pass of a loop included, it knows what may still be read.
  - A value's last use takes it: an argument into the callee, a parameter
    into what reads it, an operand into its op.
  - A variable's last read before it is assigned again, or the function
    returns, takes its value.
  - A field read that is its path's last use moves the field out, of a
    struct value or of a variable's struct. Reading all of `st` keeps every
    `st.…` path live; assigning `st.inner` ends `st.inner.s`; a value the
    next pass of a loop needs never moves.
  - Putting a copy back reads all of it: with `let k = st; … st = k`, no part of
    `st` that is read before the copy moves out, because `st` gets it back.
  - A part that moved out never gets into any output. If the pass is ever wrong,
    `print`, `str`, `==` and a map's key stop with an internal error.
  - Anything else that holds the value keeps it: the write copies.
    `Options::moves` turns moving off. A test runs the IR's programs and the
    examples both ways, and the owner's fuzzer (`movefuzz.rs`) random
    programs, and each requires the same output.
- **Bit operators work on bits; arithmetic is checked** (decision 117).
  `<<` is **not multiplication**: it keeps the low bits of the shifted value
  and discards the bits it pushes out, so `0x80_u8 << 1` is 0 and
  `1_i32 << 31` is -2147483648, where `0x80_u8 * 2` is an overflow error. Use
  `*` for checked multiplication. `>>` on a signed integer copies the sign
  bit in (arithmetic shift): `-128_i8 >> 7` is -1. Only the shift count is
  checked (`0` to the width minus one). `& | ^ !` work within the type's
  width, `i4` included.
- **Bits and wrapping arithmetic** (decisions 284 to 288).
  - `to_bits(x)` gives a number's bits as the unsigned integer of its width,
    and `f32_from_bits(b)` and its like go back: `to_bits(1.5_f32)` is
    `1069547520_u32`. Every pattern is kept, the sign of `-0.0` and each NaN
    included. They are also how a signed integer becomes unsigned without a
    range check: `to_bits(-5_i64)` is `18446744073709551611_u64`, where
    `u64(-5)` is an error. `i4` and `bool` have no bits to give.
  - `wrapping_add`, `wrapping_sub` and `wrapping_mul` compute modulo 2^width
    where `+`, `-` and `*` stop at an overflow. All of them work element by
    element, and the wrapping ones broadcast as `+` does.
  - **A number without a type is an error**, because the width decides the
    answer: `to_bits(1.5)` and `wrapping_add(200, 100)` don't compile, even
    where the context has a type. One typed side is enough, and a literal
    beside it must fit: `wrapping_add(x, 300)` with a `u8` `x` is an error,
    never 44. `let mut h = 5;` makes an `i64` variable, so `h` has a type.
  - **`to_bits` of a value that `grad` follows is a runtime error.** A function
    that calls `grad` follows every float it is given and what it computes from
    them. Call `to_bits` in its caller and pass the bits in, or use it on the
    value the function returns.
- **One exception to weak values matching typed code:** a bit operator on an
  untyped number alone computes it as an `i64` (a `u64` for a number above
  `i64`'s range). With a `u8` `x`, typed code
  reads `x & !0x0F` as `x & 0xF0`, but in untyped code `!0x0F` is the weak
  `i64` -16, which no `u8` holds, so it fails; likewise `1 << 7` meeting an
  `i8`. Convert first (`!u8(0x0F)`) to get the same value in both. The
  error says so (decision 125): "an untyped bit operation works on 64 bits
  before it meets a type; write the type explicitly, as in `!u8(0x0F)`"
  (worded so since G2, as weak values reach `u64`), wherever the value
  meets the type: an operand, an argument, an annotation, a return, a
  store, an array, a built-in or `u8(!x)`. A differential test
  of 400 random bit expressions checks that untyped code gives typed code's
  value or this error, and never a different value.
- **A function without `->` drops no value silently** (decision 126). Typed,
  `fn g(x: i64) { x + 1 }` is a compile error; untyped, `fn g(x) { x + 1 }`
  checks when it runs that the value is `()`, and otherwise stops with the
  same words: "`g` has no `->`, but its body ends with a value of type
  `{integer}`", hint "add `-> _` to the signature to return it, or end the
  body with `;`". `return v;` there is checked the same way. An `if` at the
  end of such a body still has no value (decision 41), typed or not.
- **A `str` is a value too** (decision 106). `s = s + t` appends in place
  when `s` has one owner and copies only when it is shared, so building
  output in a loop takes linear time: lowering evaluates the parts first and
  reads `s` right before the appends, and the read is its last before the
  assignment, so the text moves out of its slot, is appended to, and moves
  back. `Stats::copies` counts the copies `+` had to make, as it does for
  `x[i] = v`.
- **Short-circuits.** A scalar `a && b` evaluates `b` only when `a` is true.
- **Depth.** At most 1,000 calls and 5,000 blocks (`if`/`else` branches,
  loop bodies and conditions, `&&`/`||` right sides) may be open at once;
  one more is an error ("too many nested calls", "too deeply nested"). Both
  are counts, so a program stops at the same point in a debug and a release
  build, on every platform. At both limits a debug build needs at most
  about 20 MiB of stack, under a third of the 64 MiB thread; a byte guard
  just below 64 MiB is only a backstop, which no program reaches with the
  default limits (a test reaches it on purpose through `stack_budget`).
- **Sizes.** A tensor whose sizes multiply past a machine word (even with a
  size of 0 among them), or whose memory the system refuses, is an error,
  not a crash.
- **Randomness.** xoshiro256**, seeded through SplitMix64 from `--seed`;
  every random built-in draws from that one stream, in program order.
  `uniform` is exact (the top 24 bits of a draw for an `f32`, 53 for an
  `f64`); `normal` is Box–Muller, both values of each pair in order.
  `randint(low, high, n)` uses Lemire's multiply-and-reject method, which is
  unbiased and uses integers only, so its draws are the same on every
  system. `sample(logits, temperature: t)` draws each row's index with
  probability `softmax(logits / t)`, from one 53-bit uniform per row. One
  seed gives the same numbers on every system: `normal` and `sample` use
  Efe's own `log`, `exp`, `cos` and `sin`.
- **`sample`'s errors.** A NaN or `+inf` logit, a row with no finite logit,
  and a temperature that isn't finite and above 0 are errors (for the most
  likely index, use `argmax`). A `-inf` logit is an index that can't be
  drawn.
- **`print`** separates its arguments by one space and prints a named one as
  `name: value`. Tensors print as nested brackets; past 1,000 elements each
  dimension shows its first and last 3 entries around `...`, a matrix's rows
  on lines of their own.
- **Low-precision values print in shortest round-trip form:** the shortest
  decimal that reads back to the same value in the value's own type, not
  its exact value. So `f8e4m3`'s 448 prints as `450.0` (in `f8e4m3`, 450
  rounds to 448), `f16`'s largest, 65504, prints as `65500.0`, and a `bf16`
  0.1 prints as `0.1`, as NumPy does for `float16`. Convert to `f32` to see
  more digits: `f32(x)` of that `f8e4m3` prints `448.0`.
- **Gradients** (decisions 56 and 66). `grad(loss, wrt: x)` walks a tape
  that lasts for one call of the function containing it:
  - when that call starts, every float tensor of its parameters becomes a
    leaf (a layer's buffers are marked as such);
  - every float op on the tape records while the call runs, in the
    functions it calls too, keeping the tensors its derivative needs (shared,
    not copied: writing into one later copies it first, C10);
  - when the call returns, the tape is dropped and the result leaves it. So
    a training loop calls a step function (`train_step`), and memory stays
    bounded however long it runs.

  The backward pass accumulates in `f64` and rounds each gradient to its
  tensor's type once. A layer's gradient has the layer's type, with zero
  buffers. A `grad` that runs while another call's tape records (nested
  `grad`) is an error, and so is a tape whose nodes and saved tensors pass
  `tape_budget` (2 GiB). `max`, `min` and `argmax` send the gradient to the
  first of ties; `maximum` and `minimum` split it on ties; `relu` and `abs`
  have slope 0 at 0. Rounding, comparisons and `finite` have no gradient, and
  `to_bits` of a value on the tape is an error.
- **Data.** `load_idx("path")` reads an uncompressed IDX file, the format
  MNIST ships in: type codes 0x08 (`u8`), 0x09 (`i8`), 0x0B (`i16`), 0x0C
  (`i32`), 0x0D (`f32`) and 0x0E (`f64`), big-endian. A path is relative to
  the directory `efe run` runs in. A missing file, a bad magic number, a
  truncated or over-long file, and a `.gz` path are errors that say so;
  the file's length is checked against its header before anything is
  allocated. Annotate what the file holds (`let x: tensor[u8; 60000, 28,
  28] = load_idx(…)`): the annotation is checked when the file is read.
  `load_bytes("path")` reads a whole file as a `tensor[u8; n]`: every file
  is valid bytes, so its only errors are a missing file, a directory, a
  file that can't be read, and memory running out (its buffer is reserved
  from the file's length, fallibly, before reading).
- **`print_text(x)`** is deprecated (decision 109): `print(from_utf8_lossy(b))`
  prints the same. It still prints a `u8` scalar or row as text and ends the line,
  as `print` does. The bytes are decoded as UTF-8, and each ill-formed
  sequence shows as U+FFFD (`�`), one per maximal ill-formed subpart, as
  Rust's `from_utf8_lossy` and the WHATWG Encoding Standard do. So the
  output is always valid UTF-8, and a Windows console, which refuses other
  bytes, shows the same text as a pipe or a file. A weak integer takes
  `u8` (`print_text(65)` prints `A`).
- **`argmax(x)`** is the flat index of the largest element, and `argmax(x,
  axis: k)` the index along `k`: the first of ties, and a NaN beats every
  number.
- **Not yet.** `parameters` was replaced by layer-shaped gradients; it says
  so when called. (`batch`, the samples' stand-in for training data, was
  removed in Stage 4: `load_bytes` and `randint` windows replace it.)
- **Built-ins.** `gelu` is the tanh approximation, `0.5 x (1 + tanh(√(2/π)
  (x + 0.044715 x³)))`. `softmax` and `cross_entropy` subtract the maximum
  before `exp`. `max`, `min`, `maximum` and `minimum` give NaN when a NaN
  takes part, and otherwise the first of equal numbers, as in `max([-0.0, 0.0])`,
  which is `-0.0` (decision 302). `sum` and `norm` of nothing are `0.0`. `round` ties to even. Indices must be in range, with no
  negative indices and no clamping.

## Training on MNIST

`examples/mnist_mlp.efe` trains a 784→128→10 MLP on MNIST with minibatch
SGD, written entirely in Efe: batches of 100, learning rate 0.1,
3 epochs, He-normal weights, zero biases, no shuffling, pixels scaled to
[0, 1]. MNIST isn't in the repository (decision 63): download it into
`data/`, which git ignores.

**1. Download** the four files from the mirror torchvision uses first,
`https://ossci-datasets.s3.amazonaws.com/mnist/` (checked on 2026-12-16):

```powershell
New-Item -ItemType Directory -Force data
foreach ($f in "train-images-idx3-ubyte", "train-labels-idx1-ubyte", "t10k-images-idx3-ubyte", "t10k-labels-idx1-ubyte") { Invoke-WebRequest "https://ossci-datasets.s3.amazonaws.com/mnist/$f.gz" -OutFile "data/$f.gz" }
```

```sh
mkdir -p data && for f in train-images-idx3-ubyte train-labels-idx1-ubyte t10k-images-idx3-ubyte t10k-labels-idx1-ubyte; do curl -fo "data/$f.gz" "https://ossci-datasets.s3.amazonaws.com/mnist/$f.gz" || break; done
```

**2. Check** them against the MD5 sums in torchvision's source
(`Get-FileHash -Algorithm MD5 data/*.gz` in PowerShell, `md5sum data/*.gz`
elsewhere):

| File | Bytes | MD5 |
|------|------:|-----|
| `train-images-idx3-ubyte.gz` | 9,912,422 | `f68b3c2dcbeaaa9fbdd348bbdeb94873` |
| `train-labels-idx1-ubyte.gz` | 28,881 | `d53e105ee54ea40749a09fcbcd1e9432` |
| `t10k-images-idx3-ubyte.gz` | 1,648,877 | `9fb629c4189551a2d022fa330f9573f3` |
| `t10k-labels-idx1-ubyte.gz` | 4,542 | `ec29112dd5afa0611ce80d1b7f02629c` |

**3. Decompress** them: `load_idx` reads uncompressed files. Python's `gzip`
works on every system; `gzip -dk data/*.gz` works where `gzip` is installed:

```sh
python -c "import gzip, shutil, glob; [shutil.copyfileobj(gzip.open(f), open(f[:-3], 'wb')) for f in glob.glob('data/*.gz')]"
```

The decompressed files are 47,040,016, 60,008, 7,840,016 and 10,008 bytes.

**4. Run**, from the repository's root (the paths in the example are
relative to it), in a release build:

```powershell
cargo run --release --bin efe -- run examples/mnist_mlp.efe
```

It prints the test accuracy before training, the loss of every 100th batch,
and the test accuracy after each epoch. On an Intel Core i7-13650HX under
Windows 11 (rustc 1.95.0; the interpreter uses one thread) each epoch takes
about 4 seconds, test pass included, and the test accuracy after three
epochs is about 95%:

| Seed | Before | Epoch 1 | Epoch 2 | Epoch 3 |
|-----:|-------:|--------:|--------:|--------:|
| 0 (default) | 10.82% | 92.15% | 93.92% | 94.95% |
| 1 | 10.04% | 92.20% | 94.01% | 95.01% |
| 2 | 8.94% | 91.86% | 93.52% | 94.66% |

The expected result is seed 0's 94.95%: a run well below it is a regression.
That sits at the low edge of the 95–97% such a model usually reaches,
because the setup is the plainest one: SGD with no momentum, no shuffling,
and pixels scaled to [0, 1] but not normalized. An independent reference
(the same weights, 20 SGD steps in `f64`) matched every step's loss, which
rules out a gradient bug.

## Training on Tiny Shakespeare

`examples/tiny_transformer.efe` trains a one-block, byte-level transformer
on Tiny Shakespeare (about 1.1 MB of plays), then writes a passage of its
own. The text isn't in the repository: download it into `data/`, which git
ignores.

**1. Download** the file from Andrej Karpathy's char-rnn repository, the
copy nanoGPT's preparation script fetches (checked on 2026-12-17):

```powershell
New-Item -ItemType Directory -Force data
Invoke-WebRequest "https://raw.githubusercontent.com/karpathy/char-rnn/master/data/tinyshakespeare/input.txt" -OutFile data/tinyshakespeare.txt
```

```sh
mkdir -p data && curl -fLo data/tinyshakespeare.txt "https://raw.githubusercontent.com/karpathy/char-rnn/master/data/tinyshakespeare/input.txt"
```

Each stops at its first failure: `Invoke-WebRequest` and `curl -f` fail on
an HTTP error instead of saving the error page.

**2. Check** it (`Get-FileHash -Algorithm SHA256 data/tinyshakespeare.txt`
in PowerShell, `sha256sum data/tinyshakespeare.txt` elsewhere):

| File | Bytes | SHA-256 |
|------|------:|---------|
| `tinyshakespeare.txt` | 1,115,394 | `86c4e6aa9db7c042ec79f339dcb96d42b0075e16b8fc2e86bf0ca57e2dc565ed` |

Its MD5, `6fb458f1232090904fb40fe944165e91`, is also the hash the
TensorFlow mirror (`storage.googleapis.com/download.tensorflow.org/data/shakespeare.txt`)
publishes for its copy.

**3. Run**, from the repository's root, in a release build:

```powershell
cargo run --release --bin efe -- run examples/tiny_transformer.efe
```

**Build before a long training run** (decision 138). A rebuild of the
tests with cargo's default parallel jobs added 6.1 GiB of committed memory
on the development machine (Windows, 2026-12-18), and on 2026-12-17 a
training run beside one ran out of memory. Run `cargo build --release`
first, or limit cargo's parallel jobs with `-j`: the same rebuild with
`-j 2` added 0.8 GiB and took no longer there (308 s against 330 s).

It trains on the first 90% of the bytes, with random 64-byte windows
drawn by `randint`, and keeps the last 10% held out. It prints the
training text's unigram entropy (the best loss a model that ignores context
can reach), the loss of every 100th step, the training and held-out losses
over fixed windows, and then a 500-byte passage that continues the first
64 bytes of the held-out text. The settings sit in the config block at the
top of the file; `let QUICK = true;` makes a 300-step run for development.

The model: one block (single-head attention and an MLP, `bf16` weights),
`d_model` 64, a learned position embedding, the byte embedding tied to the
output; SGD with momentum 0.9, a learning rate warming up to 1.0 over 200
steps and then decaying as `1/sqrt(step)`, gradients clipped to norm 1.
Batches of 16, 3,000 steps.

On an Intel Core i7-13650HX under Windows 11 (rustc 1.95.0; one thread)
the run took about 3 minutes 50 seconds on 2026-12-17: 13.4 steps per second,
plus 3 seconds to load and measure the text and 4 to evaluate and write. On
2026-12-26, with nothing else running, it took 7 minutes 21 seconds. The
interpreter didn't get slower in between: 300 steps took 53.0 and 53.2 seconds
with the new version, and 54.7 and 53.6 with the one of 2026-12-17. The
processor has fast and slow cores, and Windows chooses. Tied to a fast core,
those 300 steps took 35 seconds, and the MNIST example took 6.4 seconds and not 12.

| Measure | Seed 0 (default) | Seed 1 | Seed 2 |
|---|---:|---:|---:|
| Unigram entropy of the training text | 3.309 | 3.309 | 3.309 |
| Final training loss | 1.956 | 1.987 | 1.986 |
| Held-out loss | 2.105 | 2.116 | 2.119 |

The milestone is a training loss at most 2.309 nats (1.0 below the
entropy) and a held-out loss at most 2.409 (0.9 below). The expected result
is seed 0's, 1.9564474 and 2.104634. The run is deterministic on every system,
so a change that moves them is a change to explain. On 2027-01-01 seed 0 gave
the same output, byte for byte, on Windows, Linux and macOS. On Windows all three
seeds gave the same output before and after the change to Efe's own `exp` and `tanh`,
here and for MNIST. Seed 0 writes:

```text
e:
Would weat sit theeminess, cour stoinsstaintir reamolesn's unfatest falll UCLETIO:
The mally not.


COPENTIXERSS:
'Comitisy, you, nothat, lothat buth, ant leman to to my no steall worese of me or dron walll cold crown iren fore ath tho takety noth's lik nothink
peay conpe's we inst ire browhall halllony Romallannd not ire day know willl,
What seed hise and fromenleaty
Ou to maden to my ant to thiman:
Thimant o't, lath'd Rican cond if Marde,
How deagalt to prant streaths of wegir my bre ir wil
```

It has learned the shape of a play (speakers' names in capitals with a
colon, line breaks, punctuation) and many short words, but not yet
sentences: about what a model of this size reaches in 3,000 steps.

## Text and bits: `examples/strings.efe`

`examples/strings.efe` (Stage G1c) needs no data. It counts words in a line
of text, prints a table of counts with f-string widths, counts characters
against bytes in `"Şensoy"`, and packs a 6-bit opcode, a 5-bit register and
a 16-bit immediate into one `u32`, then decodes them, reading the immediate
back as signed:

```sh
cargo run --release --bin efe -- run examples/strings.efe
```

```text
18 words in 84 bytes
Şensoy: 7 bytes, 6 characters, from byte 2: ensoy
word       count    share
-------------------------
to             3    16.7%
be             2    11.1%
the            2    11.1%
question       1     5.6%
mind           1     5.6%
word ae20fffe = 10101110001000001111111111111110
opcode 43, register 17, immediate 65534
immediate as signed: -2
round trip: true
text and back: -41 0.1
```

A test in `crates/efe_interp/tests/conversions.rs` checks this output
exactly.

## A tiny front end: `examples/enums.efe`

`examples/enums.efe` (Stage G2b, decision 157) needs no data. It turns
arithmetic text into tokens, tokens into a tree, and the tree into a value,
using only what Stage G2 has: the tokenizer matches bytes by range against
named constants (`ZERO..COLON => …`) and words against `str` constants
(`KW_NEG => …`); the tokens are a recursive enum (`Toks.Cons(t: Tok, rest:
Toks)`), since lists come in Stage G3; a recursive-descent parser builds an
`Expr` enum; and every failure is an enum value the program prints, so no
input stops it with an interpreter error:

```sh
cargo run --release --bin efe -- run examples/enums.efe
```

```text
input:  12 * (3 + 4) - 5
tokens: 12 `*` `(` 3 `+` 4 `)` `-` 5
tree:   (- (* 12 (+ 3 4)) 5)
value:  79
input:  neg 7 + abs (2 - 9) * 3
tokens: `neg` 7 `+` `abs` `(` 2 `-` 9 `)` `*` 3
tree:   (+ (neg 7) (* (abs (- 2 9)) 3))
value:  14
input:  100 / (4 - 2 * 2)
tokens: 100 `/` `(` 4 `-` 2 `*` 2 `)`
tree:   (/ 100 (- 4 (* 2 2)))
error:  division by zero
input:  12 * (3 +)
tokens: 12 `*` `(` 3 `+` `)`
error:  expected a number or `(`, found `)`
input:  2 # 3
error:  unexpected byte 0x23 at byte 2
input:  pow 2 3
error:  unknown word `pow` at byte 0
input:  (1 + 2
tokens: `(` 1 `+` 2
error:  expected `)`, found the end
input:  1 2
tokens: 1 2
error:  unexpected 2 after the expression
```

A test in `crates/efe_interp/tests/enums.rs` checks this output exactly, and
the example runs with moves on and off in `moves.rs`.

## Parser API

```rust
use efe_parser::{parse, render_diagnostic, to_sexpr};

let src = "let y = x @ W₁ + b |> relu;";
let out = parse(src);                  // ParseOutput { file, diagnostics }
for d in &out.diagnostics {
    eprint!("{}", render_diagnostic(src, d));
}
assert_eq!(to_sexpr(&out.file), "(file\n  (const y (pipe (+ (@ x W₁) b) relu)))");
```

| Item | What it is |
|------|------------|
| `parse(src) -> ParseOutput` | Lexes and parses in one pass. Never panics. |
| `parse_tokens(src, &tokens) -> ParseOutput` | Parses an existing token stream. Tolerates any slice: no `Eof`, empty, or tokens from another source. |
| `ParseOutput<'a>` | `file: File<'a>` (always present, with `Error` nodes where parsing failed) and `diagnostics: Vec<Diagnostic>`, sorted by span start. |
| `Diagnostic` | `Lex(LexError)` or `Parse(ParseError)`. `span()`, `line()`, `col()`, `message()`, `hint()`. Implements `Display` and `std::error::Error`. |
| `ParseError` | `kind: ParseErrorKind`, `span`, `line`, `col`, `hint: Option<Cow<'static, str>>`. Implements `Display` and `std::error::Error`. |
| `render_diagnostic(src, &d) -> String` | The lexer's caret format, for every diagnostic. |
| `to_sexpr(&file) -> String` | A compact, deterministic S-expression view of the tree, for tests and tools. |
| `File`, `Item`, `Stmt`, `Expr`, `Type`, … | The tree. Every node has a `span`, and a parent's span contains its children's. |
| `MAX_NESTING`, `MAX_EXPR_DEPTH` | The depth limits: 256 and 1024. |
| `MAX_RANK` | The most dimensions a tensor has: 64 (Stage G3b2). |

### The syntax tree

- **Nodes.** `Item`, `Stmt`, `Expr` and `Type` are `{ kind, span }` structs; each
  `kind` enum has an `Error` variant. Children are held in `Box` and `Vec`.
- **Doc comments.** `///` lines right before an item, a layer member or a struct
  field are attached to it as `docs: Vec<&str>`, and the node's span starts at
  the first of them.
- **Literals** keep the lexer's payload: digits plus `Option<Dtype>`, the raw
  string slice, and `true`/`false`.
- **Sizes** on 64-bit targets: `Expr` 64 bytes, `Stmt` 200, `Item` 248, `Type`
  80, `Block` 48, `Diagnostic` 88. Stage 2a grew `Type` by 16 bytes (struct
  dimension arguments and dtype variables), and with it `Stmt` and `Item`; the
  parser's stack use at its limits did not change. Stage 2c grew `Item` by 24
  more, for a function's `where` bounds.

### S-expressions

`to_sexpr` prints every node as `(head child…)`, and names and literals as
written. Items, layer members, struct fields, and the statements of a block that
has any start on their own lines; everything else stays on one line.

| Source | S-expression |
|--------|--------------|
| `fn f(x: T, y) -> U { … }` | `(fn f ((x: T) y) -> U (block …))` |
| `fn f(x: T) -> U;` (no body) | `(fn f ((x: T)) -> U)` |
| `struct S[B, T] { x: T; }` | `(struct S [B T] (x: T))` |
| `param W: T;` / `buffer m: T;` in a layer | `(param W: T)` / `(buffer m: T)` |
| `let D = 512;` at the top level | `(const D 512)` |
| `let mut x: f32 = 0.0;` | `(let mut (x: f32) 0.0)` |
| `x[i] = v;` / `return;` / `f(x);` | `(= (index x i) v)` / `(return)` / `(expr (call f x))` |
| `{ a; b }` | `(block (expr a) b)`: the tail is the bare last element |
| `a + b \|> relu` | `(pipe (+ a b) relu)`; other operators print as spelled |
| `-x`, `!x`, `(x)` | `(neg x)`, `(not x)`, `(paren x)` |
| `a..b`, `a..`, `..b`, `..` | `(range a b)`, `(range a ())`, `(range () b)`, `(range () ())` |
| `f(a, key: v)`, `x[i, j]`, `x.w` | `(call f a (key: v))`, `(index x i j)`, `(. x w)` |
| `grad(L, wrt: θ)`, `[1, 2]` | `(grad L (wrt: θ))`, `(array 1 2)` |
| `tensor[f16; B, 512, _]`, `tensor[f16]` | `(tensor f16 B 512 _)`, `(tensor f16)` |
| `tensor[E; ..S, 4 * D + 1]`, `tensor[_; ..]` | `(tensor E ..S (+ (* 4 D) 1))`, `(tensor _ ..)` |
| `Batch[B, T]` (a type) | `(Batch B T)` |
| `/// Hi` before an item | `(doc " Hi" (fn …))` |
| any `Error` node | `(error)` |

## Grammar

The parser is recursive descent. Binary operators use Pratt-style binding
powers, run as a loop over an explicit stack.

### Items

```text
file        = ( import_decl | item )* EOF
import_decl = "import" IDENT ("." IDENT)* ["as" IDENT] ";"
item        = DOC* ["pub"] ( fn_decl | layer_decl | struct_decl | enum_decl | const_decl )
fn_decl     = "fn" IDENT [ type_params ] "(" [ fn_param ("," fn_param)* [","] ] ")" [ "->" type ] [ where_clause ] ( block | ";" )
type_params = "[" "type" IDENT ("," "type" IDENT)* [","] "]"
fn_param    = IDENT [ ":" type ]                    // type annotations are optional
where_clause= "where" bound ("," bound)* [","]
bound       = IDENT ":" ( "float" | "int" | "number" | "eq" | "key" )
layer_decl  = "layer" IDENT "{" layer_member* "}"
layer_member= DOC* ( ("param" | "buffer") IDENT ":" type [ "=" expr ] ";" | fn_decl )
struct_decl = "struct" IDENT [ "[" decl_param ("," decl_param)* [","] "]" ] [ where_clause ] "{" ( DOC* IDENT ":" type ";" )* "}"
decl_param  = IDENT | "type" IDENT                  // sizes first, then types
const_decl  = "let" IDENT [ ":" type ] "=" expr ";"   // `let mut` at top level is an error
enum_decl   = "enum" IDENT [ type_params ] [ where_clause ] "{" [ variant ("," variant)* [","] ] "}"
variant     = DOC* IDENT [ "(" [ IDENT ":" type ("," IDENT ":" type)* [","] ] ")" ]
```

- A `fn` ending in `;` has no body. The grammar allows it anywhere; name
  resolution accepts it only in the standard library, which declares the
  built-ins that way.
- `struct Batch[B, T]` declares the struct's dimensions; see "Struct
  dimensions" under name resolution.
- A `where` clause bounds the function's element-type variables:
  `fn half(x: tensor[E; N]) -> tensor[E; N] where E: float { x * 0.5 }`, and
  since Stage G3a its type variables, `where T: eq` or `where K: key`, on
  functions, enums and structs. An unknown bound is an error listing the
  five; after any error in the clause the parser skips to the body, so the
  function survives.
- `[type T]` declares type variables (Stage G3a, decision 161): after a
  function's or an enum's name, and after a struct's sizes. `type` is
  contextual: special only there, an ordinary name elsewhere. The name can't
  be an item's, a built-in's, or `range`, `never`, `unknown` or `own`, which
  the IR's types use (decision 256).

- A run of `///` lines documents the item, member or field right after it,
  blank lines included. There is no file-level doc comment: use `//` for a
  header.
- **Contextual keywords.** `import`, `as`, `pub`, `struct`, `enum`, `param`, `buffer`, `in`,
  `where` and `type` (and the bound names `float`, `int`, `number`, `eq`,
  `key`) are identifiers to
  the lexer. They
  are special only in the positions above (`in` only in a `for` header);
  everywhere else they are ordinary names, so `let param = 1;` is valid.
- There are no nested `fn` (or `layer`, `struct`, `enum`) declarations inside
  blocks.
- `match` is a keyword (Stage G2a, decision 150): `let match = 1;` is an
  error. `enum` is contextual, as `struct` is: an item when a name follows
  it, a name everywhere else.

### Types

```text
type        = "tensor" "[" elem [ ";" shape ] "]"
            | [IDENT "."] IDENT ["[" type_arg ("," type_arg)* [","] "]"]
type_arg    = type | dim                            // a size or a type, by the declaration's place
elem        = DTYPE | UPPER_IDENT | "_"             // f16, a dtype variable E, any
shape       = item ("," item)* [","]                // at most one rest
item        = ".." [IDENT] | dim                    // ..S names the dims, .. does not
dim         = term (("+" | "-") term)*
term        = atom ("*" atom)*
atom        = IDENT | INT | "_" | "(" dim ")"       // `_` only on its own
DTYPE       = bool | f16 | bf16 | f32 | f64 | f8e4m3 | f8e5m2 | i4 | i8 | i16 | i32 | i64 | u8 | u16 | u32 | u64
```

- `tensor[f16]` has a known element type and an unknown rank.
- **Element slot.** A name whose first letter is uppercase (`E`, `Σ`) is a
  dtype variable, and `_` means any element type.
  - A name that differs from a real dtype only in case (`F32`) is an error with
    "did you mean `f32`?", not a variable.
  - An unknown lowercase name is an error whose hint lists the valid ones.
- **Rests.** `..S` and `..` stand for any number of dimensions, possibly none;
  `..S` names them (a rank variable). A shape holds at most one, anywhere:
  `tensor[E; ..S, V]`. A struct's dimension arguments take none.
- **At most 64 dimensions** (`MAX_RANK`, NumPy's limit; Stage G3b2, decision
  194). A type with more is an error from the resolver, with the hint to use
  `..`; a `[…]` literal, a list of sizes (`zeros`, `ones`, `normal`,
  `uniform`, `reshape`, `expand`) or a built-in's result (`embed`) past it
  is a compile error; and a tensor that would grow past it when the program
  runs is a runtime error. Untyped `l = [l]` starting from a number used to
  grow a tensor's rank without limit, in quadratic time; it now stops at 65,
  with the hint to start from a list (`["x"]`).
- **Dimension arithmetic.** A dimension may use `+`, `-` and `*` over names and
  integers, with the usual precedence, left-associative, and parentheses:
  `tensor[f16; B * T, 4 * D]`.
  - `/`, `%`, `**` and a leading `-` are errors with one clear message.
  - `_` can't be part of arithmetic.
  - Parentheses are not a node: the dimension inside keeps its own span, and a
    parent's span includes them.
- A tensor type, or a struct's dimension list, with any error inside becomes one
  `Error` type.

### Statements and blocks

```text
block       = "{" stmt* [ expr ] "}"                // a final expr without ";" is the block's value
stmt        = "let" ["mut"] IDENT [ ":" type ] "=" expr ";"
            | place "=" expr ";"                    // assignment is a statement, not an expression
            | "return" [ expr ] ";"
            | block_like                            // no ";" needed after these
            | expr ";"
block_like  = if_expr | "for" IDENT "in" expr block | "while" expr block | block
if_expr     = "if" expr block [ "else" ( if_expr | block ) ]
```

- A `place` is a name, a field access or an index. Anything else on the left of
  `=` is an "invalid assignment target".
- `if` and blocks are also expressions: `let lr = if s < w { a } else { b };`.
  `for` and `while` are statements only.
- An `if` or block at the start of a statement ends at its `}`, as in Rust, so
  `if c { a } else { b } - 1` is two statements. Wrap it in parentheses to use
  its value in an operator. A `;` right after a block-like statement is allowed.

### Expressions

From loosest to tightest:

| Level | Operators | Associativity |
|-------|-----------|---------------|
| 1 | `\|\|` | left |
| 2 | `&&` | left |
| 3 | `== != < > <= >=` | none: `a < b < c` is an error, hint `use a < b && b < c` |
| 4 | `..` | none; either side may be omitted: `a..b`, `a..`, `..b`, `..` |
| 5 | `\|>` | left: `a + b \|> relu` is `(a + b) \|> relu`, and `x \|> f == y` is `(x \|> f) == y` |
| 6 | `\|` (bitwise or) | left |
| 7 | `^` (bitwise exclusive or) | left |
| 8 | `&` (bitwise and) | left |
| 9 | `<< >>` (shifts) | left |
| 10 | `+ -` | left |
| 11 | `* / % @ .*` | left |
| 12 | prefix `- !` | |
| 13 | `**` | right, and tighter than a prefix on its left: `-x ** 2` is `-(x ** 2)`, `2 ** 3 ** 2` is `2 ** (3 ** 2)`, and `2 ** -1` works |
| 14 | call `f(args)`, index `x[i, j]`, field `x.name` | postfix |

The bit operators (Stage G1b) keep Rust's order among themselves: shifts
bind tighter than `&`, then `^`, then `|`, all tighter than comparisons and
looser than `+ -` (decision 107). So `a & b == c` is `(a & b) == c` (not C's
`a & (b == c)`), `1 << n - 1` is `1 << (n - 1)`, and `0..n & m` is
`0..(n & m)`. They are tighter than `|>`, so `a & b |> f` is `(a & b) |> f`,
as `a + b |> f` is (decision 120).

- **Calls.** Arguments are positional, then named: `f(a, b, key: v)`. A
  positional argument after a named one is an error. Structs and layers are
  built with named-argument calls: `Config(d: 512, heads: 8)`.
- **`grad`** (a keyword) is `grad(expr, wrt: expr)`: exactly one positional
  argument and one `wrt:` argument. Anything else is an error with the hint
  `write grad(expr, wrt: x)`.
- **Primaries** are literals, names, `( expr )`, array literals (`[a, b]`,
  `[[1, 2], [3, 4]]`), map literals (`["a": 1, "b": 2]`, `[:]`, Stage G3c:
  a `:` after the first entry at the bracket's own depth makes a map), blocks, `if` and `match` expressions, `grad(...)` and
  `f"…"` strings.
- **`match`** (Stage G2a) is `"match" expr "{" arm ("," arm)* [","] "}"`,
  with `arm = pattern "=>" expr`, `pattern = alt ("|" alt)*` and `alt = "_"
  | [IDENT "."] IDENT "." IDENT [ "(" [ field ("," field)* ] [ "," ".." ] ")" ] | bound
  | [bound] ".." [bound]` (a range names at least one bound), a field being
  `name`, `name: binding` or `name: _`, and a bound a literal (`-` allowed
  before a number) or a name (Stage G2b). The `,` after an arm whose value is a block may be
  left out. A `match` has at least one arm, and counts as one nesting
  level, as an `if` does. Each hole of an `f"…"` is parsed as one expression by a parser of
  its own, counted as one nesting level, as a parenthesis is.
- **Newlines.** They matter in one place besides the missing-`;` rule: a call
  `(` or an index `[` must start on the same line as what it applies to. At the
  start of a line it begins a new statement, so a forgotten `;` on the line
  before is reported there instead of silently becoming `f(x)[a, b]`. Binary
  operators and `.` at a line start continue the expression, so a pipeline can
  be split over lines.
- There are no tuples, closures, methods, or fields on literals. Field names
  must be identifiers: `x.0` is an error ("numeric fields are not supported").

### Error recovery

- **No panics, no endless loops.** Every recovery step consumes at least one
  token, and all errors are reported in one pass, at most one per position.
- **Statements** recover by skipping to just after the next `;`, or stopping
  before `}`. They also stop before a `let`, `return`, `for` or `while` that
  begins a line.
- **Items** recover by skipping to the next `fn`, `layer`, `struct` or `let` at
  bracket depth 0. Nesting is tracked, so a broken item's body is skipped
  whole.
- **Missing `;`.** When a `;` is expected and the next token starts a new line,
  closes the block or ends the file, the error points just after the previous
  token, at the end of its line, and parsing continues as if the `;` were there.
- **Unclosed `(`, `[` or `{`** is reported at the opener, with a hint saying
  where the closer was expected (`add ) at 1:15`).
- **A mismatched closer** that nothing is waiting for (`f(a]`) is reported once
  and taken as the right one.
- **Lexer errors** are passed through unchanged. A lexer `Error` token becomes
  an `Error` node silently: the parser never reports a second error at it.
- **Stray doc comments.** A `///` comment that is not before an item, member or
  field is an error with the hint `use // for ordinary comments`. A run of them
  is one error.

### Depth limits

- **Nesting.** Brackets, blocks, `if` and `match` expressions, prefix
  operators (including a leading `..`), the right side of `**`, and the
  operand a paren-less `grad` takes along may nest 256 levels deep (`MAX_NESTING`; a function body counts as
  one). One more is a single "nesting too deep" error, and the parser skips to
  the end of that construct, so 10,000 nested parentheses give one error, not a
  stack overflow.
- **Expression depth.** Chains such as `a + b + c`, `x.a.b` or `f()()` are built
  in a loop, not by recursion, but they still make a tree as deep as the chain.
  An expression tree may be at most 1024 levels deep (`MAX_EXPR_DEPTH`),
  counting each operator of a chain. So everything that later walks the tree
  recursively (`Drop`, `to_sexpr`, future passes) has a guaranteed bound. A part
  that is cut off no longer counts toward the levels around it, so one over-deep
  spot gives one error, not one per enclosing level.
- **Stack use at the limits,** measured on Windows (x86_64, rustc 1.95), for the
  worst shapes: calls inside calls, with or without a full ladder of operators of
  every precedence inside each call. That is at most 456 KiB in a release build
  and 968 KiB in a debug build, including building, printing and dropping the
  tree. Binary operators are parsed by a loop over a heap-allocated stack of
  precedence levels, not by recursion, so a ladder of precedences costs no extra
  stack. Nested `match` arms (Stage G2a) need at most 646 KiB in a debug build
  at the limit (nested `if`s, 449 KiB), every stage through printing the IR
  included.
- **The library spawns no threads.** `parse` runs on the caller's thread. The
  toolchain's own tools (`efe check`, `parse_dump`) parse on an 8 MiB thread, so
  they have ample margin in every build. A caller that parses untrusted input on
  a 1 MiB thread in a debug build should do the same.
- **Dimensions.** Parentheses in a dimension count toward `MAX_NESTING`, and
  each operator toward `MAX_EXPR_DEPTH`, like an expression's. Dimension
  arithmetic is parsed by a loop over two heap stacks, so even 10,000 nested
  parentheses need only about 24 KiB. The deepest valid dimensions (250
  parentheses, a 1000-term chain) print and drop in at most 200 KiB in a debug
  build.
- **Regression test.** `crates/efe_parser/tests/stack.rs` parses each worst-case
  shape on a 1 MiB thread, so a change that grows the parser's frames past that
  fails the suite.

### v2 TODO

Two v1 limits were deliberate and planned for v2. The second is done.

1. **Struct literals** (`Config { d: 512 }`).
   - **What is missing:** in v1, structs and layers are built only with
     named-argument calls, `Config(d: 512)`.
   - **Why it was deferred:** a block and a struct literal start the same way,
     so `if x {` is ambiguous.
   - **Open question:** Rust's rule (no struct literals in `if`, `while` and `for`
     headers, which the parser already tracks for its error message), or a
     different literal syntax.
   - **v1 behavior:** one error, "struct literals are not supported yet", with the
     hint `use Config(d: 512)` built from the literal. Parsing continues after it.
2. **Dimension arithmetic in shapes** (`tensor[f16; D, 4 * D]`): **done in
   Stage 2a.**
   - **The open question** was whether shapes are constant-folded only, or
     symbolic dimensions that the checker reasons about. The owner chose
     symbolic: `+`, `-` and `*` over names and integers, compared in a normal
     form, so `B * T` equals `T * B` and `4 * D` equals 2048 when `D` is 512.
     Only a plain name is bound at a call, and `/` stays out.
   - **Today:** see "Dimension arithmetic" under Types. The sample's MLP writes
     `4 * D` instead of a separate `H`.

Struct literals are still marked with a `// TODO(v2)` comment where the feature
would go, in `crates/efe_parser/src/parser/exprs.rs` (`struct_literal`).

### Out of scope for v1

Type and shape checking (Stage 2b), generics beyond signature variables,
closures, tuples, methods, compound assignment, pattern
matching, and struct literals.

## Lexer API

```rust
use efe_lexer::{lex, tokenize, render_error, unescape, escape, TokenKind};

let src = "let y = x @ W₁ |> relu;";
let out = lex(src);                    // LexOutput { tokens, errors }
for err in &out.errors {
    eprint!("{}", render_error(src, err));
}
assert_eq!(out.tokens[0].kind, TokenKind::Let);
assert_eq!(&src[out.tokens[1].span], "y");

let tokens = tokenize(src);            // Ok(tokens) only if there were no errors
```

| Item | What it is |
|------|------------|
| `lex(src) -> LexOutput` | Every token (ending with `Eof`) and every error, in one pass. Never panics. |
| `tokenize(src) -> Result<Vec<Token>, Vec<LexError>>` | A thin wrapper over `lex`: `Ok` only when there are no errors. |
| `Token<'a>` | `kind`, `span`, `line`, `col`, `preceded_by_newline`. `Copy`, 56 bytes on 64-bit targets. |
| `TokenKind<'a>` | The token variants listed below. Literal payloads borrow the source. |
| `Span { start, end }` | Half-open byte offsets on char boundaries. `&src[span]` works when `src: &str`. |
| `Dtype` | The 15 numeric suffixes. |
| `LexError` | `kind`, `span`, `line`, `col`. Implements `Display` and `std::error::Error`. Owns no heap data. `hint()` returns `Option<Cow<'static, str>>`, which allocates only for hints that name a code point. |
| `render_error(src, &err) -> String` | The source line with `^^^` under the span, plus a help line. |
| `render_report(src, span, line, col, message, hint) -> String` | The same format for any message at any span. `render_error` is built on it, and the parser uses it for its own errors. |
| `render_labeled_report(src, span, line, col, message, label, hint) -> String` | The same, with a short label after the carets (`^^^^ [B, T, D] @ [V, D]: D ≠ V`). For the type checker's shape errors. An empty label gives `render_report`'s output exactly. |
| `unescape(raw) -> Cow<str>` | Processes a string payload's escapes. Stays `Borrowed` when there is no backslash. |
| `int_value(digits) -> Option<u128>` | The value of an `Int` token's digits, decimal or radix (`0x3F`, `0o17`, `0b1010`), `_` ignored; `None` past `u128`. Every stage reads literal values through it. |
| `fstr_parts(raw) -> Vec<FStrPart>` | The text and `{…}` holes of an `FStr` token, by byte offsets; the parser builds `f"…"` from them. `unescape_fstr` processes a text part. |
| `escape(text) -> Cow<str>` | The inverse: writes text as a string payload (`"`, `\`, `\n \t \r \0`, and every other control or invisible character as `\u{…}`). `unescape(&escape(t)) == t`, and the result lexes as one `Str`. `efe ir` writes string constants with it. |

## Token reference

### Keywords

Keywords are ASCII and must match exactly: `Fn` and `layers` are identifiers.

| Keyword | Kind | | Keyword | Kind |
|---------|------|-|---------|------|
| `fn` | `Fn` | | `if` | `If` |
| `let` | `Let` | | `else` | `Else` |
| `mut` | `Mut` | | `for` | `For` |
| `tensor` | `Tensor` | | `while` | `While` |
| `grad` | `Grad` | | `return` | `Return` |
| `layer` | `Layer` | | `true` | `True` |
| `match` | `Match` | | `false` | `False` |

### Operators

| Spelling | Kind | Meaning |
|----------|------|---------|
| `+` | `Plus` | addition |
| `-` | `Minus` | subtraction, negation |
| `*` | `Star` | multiplication |
| `/` | `Slash` | division |
| `%` | `Percent` | remainder |
| `@` | `At` | matrix multiplication |
| `**` | `StarStar` | power |
| `.*` | `DotStar` | elementwise multiplication |
| `\|>` | `PipeGt` | pipe a value through layers |
| `=` | `Eq` | assignment |
| `==` | `EqEq` | equal |
| `!=` | `BangEq` | not equal |
| `<` | `Lt` | less than |
| `>` | `Gt` | greater than |
| `<=` | `LtEq` | less than or equal |
| `>=` | `GtEq` | greater than or equal |
| `!` | `Bang` | logical not on a `bool`, bitwise not on an integer |
| `&&` | `AmpAmp` | logical and |
| `\|\|` | `PipePipe` | logical or |
| `&` | `Amp` | bitwise and |
| `\|` | `Pipe` | bitwise or |
| `^` | `Caret` | bitwise exclusive or |
| `<<` | `LtLt` | shift left |
| `>>` | `GtGt` | shift right |
| `->` | `Arrow` | return type |
| `=>` | `FatArrow` | a `match` arm (Stage G2a) |
| `..` | `DotDot` | range |

### Delimiters

| Spelling | Kind | | Spelling | Kind |
|----------|------|-|----------|------|
| `(` | `LParen` | | `,` | `Comma` |
| `)` | `RParen` | | `:` | `Colon` |
| `{` | `LBrace` | | `;` | `Semi` |
| `}` | `RBrace` | | `.` | `Dot` |
| `[` | `LBracket` | | | |
| `]` | `RBracket` | | | |

### Literals and other tokens

| Kind | Example | Payload |
|------|---------|---------|
| `Ident(&str)` | `x`, `θ`, `∇loss`, `W₁`, `xᵢ` | the name |
| `Int { digits, suffix }` | `42`, `1_000`, `8_i4` | digits as written (with `_`), optional `Dtype` |
| `Float { digits, suffix }` | `0.5`, `1e-4`, `2.5e-3_bf16` | literal as written without the suffix, optional `Dtype` |
| `Str(&str)` | `"a\tb"` | raw text between the quotes, escapes not processed |
| `DocComment(&str)` | `/// Shapes: [seq, d]` | text after `///`, leading space kept |
| `Error` | | marks source that could not be lexed; a `LexError` says why |
| `Eof` | | always last, span `len..len` |

### Dtype suffixes

An `_` followed by one of the following:

`f16` `bf16` `f32` `f64` `f8e4m3` `f8e5m2` `i4` `i8` `i16` `i32` `i64` `u8` `u16` `u32` `u64`

Examples: `1e-4_f16`, `0.5_bf16`, `8_i4`, `1_000_f32`.

## Lexing rules

### Whitespace and line breaks

- Only four characters are whitespace: space, tab, `\n` and `\r`. A UTF-8 byte
  order mark is also allowed at byte offset 0, where it is skipped and takes no
  column.
- Line breaks are `\n`, `\r\n` (which counts once), and a lone `\r`.
- Any other Unicode whitespace between tokens is an error, such as NBSP
  (U+00A0), EM SPACE (U+2003), vertical tab or form feed. This catches code
  pasted from PDFs and web pages. Inside strings and comments, these characters
  are ordinary content.
- A byte order mark anywhere other than offset 0 is an error.

### Positions

- **Spans** are half-open byte ranges into the source, always on char
  boundaries.
- **`line` and `col`** are 1-based and point at the token's first char.
  Columns count Unicode scalar values (`char`s), not bytes, so `θ` and `🦀` each
  take one column. A tab takes one column.
- **`preceded_by_newline`** is true if at least one line break lies between the
  end of the previous token (or the start of the file) and this token, including
  the line break that ends a skipped comment. The v1 grammar uses braces and
  `;`; the parser reads this flag to report a missing `;` at the end of the
  line it belongs to, and to keep a `(` or `[` at a line start from continuing
  the line before.

### Comments

- `//` runs to the end of the line and is skipped.
- Exactly `///` produces a `DocComment` token. It holds the text after the
  slashes, up to but not including the line break, so the `\r` of `\r\n` is
  excluded. The token's span covers the `///` as well.
- Four or more slashes make a regular comment.
- There are no block comments in v1: `/*` lexes as `/` then `*`.

### Identifiers

- **Start:** `_`, any `char::is_alphabetic` character, or the math symbols
  `∇` (U+2207) and `∂` (U+2202). Both are category Sm, so `is_alphabetic`
  rejects them; they are added so gradients read naturally.
- **Continue:** any start character, plus ASCII digits, subscript digits
  `₀`–`₉` (U+2080–U+2089), and subscript letters such as `ᵢ`, `ₐ` and `ⱼ`.
- **Superscripts are never identifier characters.** That covers digits like
  `²` and letters like `ⁿ`, `ᵀ` and `ⁱ`. So `x²`, `xⁿ` and `Aᵀ` lex as a name
  followed by an error, instead of silently becoming names. Subscript letters
  can only continue a name, never start one.
- **Keywords** are matched exactly, after the whole identifier has been read.

Approximations, stated plainly:

- **No Unicode tables.** These rules approximate
  [UAX #31](https://www.unicode.org/reports/tr31/) (`XID_Start` /
  `XID_Continue`), with `char::is_alphabetic` from `std` standing in for the
  real properties.
- **Combining marks** (Mn/Mc) are not accepted after a letter unless
  `is_alphabetic` happens to include them. So decomposed `é` (`e` + U+0301)
  splits into `e` and an error, while precomposed `é` (U+00E9) works. Digits
  from other scripts are not identifier characters either.
- **Decomposed (NFD) text.** PDF copy-paste and macOS file names can store a
  letter as base plus mark, such as `ş` = `s` + U+0327. Normal typing gives the
  single precomposed character, so `ŞİMDİ` typed normally is one identifier. In
  NFD text, each mark is an error with the hint "combining mark, the file may
  be NFD; save it as NFC".
  - The hint applies to the 43 combining marks that appear in Unicode's
    canonical decompositions and that `is_alphabetic` rejects.
  - The 73 decomposition marks it accepts, mostly Indic vowel signs, lex
    silently as part of a name. In those scripts, NFD and NFC spellings are
    different identifiers.
- **The superscript and subscript letter lists were generated.** They hold the
  characters that Unicode 15.0 tags `<super>` or `<sub>` and that Rust 1.95's
  `is_alphabetic` accepts. Letters added in later Unicode versions are not
  covered.
- **No NFC normalization.** Two names that look the same can be different
  identifiers.
- **No confusable detection.** For example, Latin `a` and Cyrillic `а` are
  different names.

### Numbers

- **Integers** are `[0-9]` followed by digits and `_` separators. An `_`
  followed by a digit is a separator. An `_` followed by a letter starts a
  dtype suffix. Any other `_` is an error, as in `1_`, `1__000` and `1_+2`. The
  same separator rule applies to the fraction and exponent digits of floats.
- **Hex, octal and binary integers** (Stage G1b, decision 116): `0x3F`,
  `0o17`, `0b1010`, with `_` separators between digits (`0xdead_beef`,
  `0b1010_0101`) and an optional integer suffix (`0xFF_u8`). The prefix is
  lowercase; hex digits may be either case. A leading zero alone is decimal:
  `017` is 17, as in Rust. The token's digits keep the prefix (`Int {
  digits: "0x3F" }`), and `int_value` gives the value. An `_` followed by a
  whole dtype suffix that ends the literal is the suffix even in hex, so a
  float suffix is an error rather than more hex digits: `0x1_f32` doesn't
  silently mean `0x1F32`, as it does in Rust.
- **Floats** are `digits.digits` with an optional exponent, or `digits`
  followed by an exponent. An exponent is `[eE][+-]?digits`, and an exponent
  with no digits (`1e`, `1e+`) is an error.
- **A `.` joins a number only when a digit follows it.** So `1.` followed by a
  non-digit lexes as `Int` then `.`:

  | Source | Tokens |
  |--------|--------|
  | `0..10` | `Int .. Int` |
  | `1.*x` | `Int .* Ident` |
  | `t.T` | `Ident . Ident` |
  | `.5` | `Dot Int` (there are no leading-dot floats) |

- **Negative numbers** are the `-` operator followed by a literal. The lexer
  never produces negative literals.
- **Suffixes** are stored as a `Dtype` on the literal, separate from the digit
  slice. The lexer does not check that a suffix fits its literal, so `3_f32` is
  an `Int` with suffix `F32`. It also never computes the value, so there are no
  overflow checks at this stage.
- **One error per bad run.** An unknown suffix (`3_f128`), identifier
  characters glued directly onto a number (`3abc`, `2else`), or a bad radix
  literal (`0x`, `0b102`, `0x1.5`, `0X1F`) is one error covering the whole
  run.
- **Known quirk, shared with Rust:** `x.0.1` lexes as `x`, `.`, `0.1`. A parser
  that wants tuple indexing has to split the float.

### Strings

- `"..."` on a single line. The payload is the raw slice between the quotes,
  with escapes not processed. `unescape` processes them.
- The valid escapes are `\n`, `\t`, `\r`, `\0`, `\\`, `\"` and `\u{…}`:
  one to six hex digits naming a Unicode scalar value (`\u{15E}` is `Ş`,
  `\u{1F600}` is 😀). A surrogate (`\u{D800}`), a value above U+10FFFF, an
  empty `\u{}`, seven digits, a missing brace or a non-hex digit is an
  `InvalidUnicodeEscape` error, pointing at the escape.
- **Bad escapes.** Any other escape is an error, but lexing continues to the
  closing quote. The whole literal then becomes one `Error` token, and each bad
  escape gets its own error, pointing at just the two-character escape.
- **`f"…"` strings** (Stage G1c) are one `FStr` token holding the raw text.
  `fstr_parts` splits it into text (escapes and `{{`/`}}` included) and
  `{…}` holes: a hole ends at the `}` that closes it, counting `(`, `[` and
  `{` inside, and its first `:` outside those starts the spec. A `"` ends
  the string, so a hole can't hold a string. Each hole's expression is
  lexed on its own and its errors placed in the line. New errors:
  `UnclosedInterpolation` (`f"{x"`), `EmptyInterpolation` (`f"{}"`) and
  `LoneCloseBrace` (`f"a } b"`). Only `f` right before the quote starts
  one: `f "x"` is a name and a string.
- **Unterminated strings.** A string still open at the end of its line or of
  the file is an error. The text so far becomes an `Error` token, and lexing
  resumes on the next line. A backslash right before the line break escapes
  nothing.

### Operators: maximal munch

The longest operator wins:

| Source | Tokens |
|--------|--------|
| `...` | `..` then `.` |
| `!=` | `!=` (not `!` then `=`) |
| `\|\|>` | `\|\|` then `>` |
| `**` | `**` (not two `*`) |
| `&&&` | `&&` then `&` |
| `a\|b` | `a`, `\|`, `b` |
| `a \| \|> f` | `a`, `\|`, `\|>`, `f` (a missing operand for the parser) |
| `<<=` | `<<` then `=` |
| `>>>` | `>>` then `>` |

### Errors and recovery

- **No panics, no early exit.** Lexing never panics, continues after every
  error, and collects all errors in one pass, in source order.
- **Every problem is visible twice.** It pushes a `LexError` and is also
  covered by an `Error` token, so the parser can see something was there. Every
  error lies inside an `Error` token, and every `Error` token holds at least
  one error.
- **Runs.** A run of consecutive invalid characters is one error, not one per
  character. Non-ASCII whitespace and other invalid characters form separate
  runs, so each gets the right message. Any character that starts a token,
  `|`, `&` and `^` included, ends a run.

| Error | Example | Hint |
|-------|---------|------|
| `UnexpectedChar` | `$`, `#?`, `²`, `🦀`, `a` U+200B `b` | depends on the first character: a combining mark gets the NFD hint, an invisible character (zero-width, bidi control, mid-file BOM, control) is named by code point, plus hints for superscripts and `'` |
| `InvalidWhitespace` | NBSP, U+2003 | only space, tab, CR and LF are whitespace |
| `UnterminatedString` | `"abc` + end of line | close the string on the same line |
| `InvalidEscape(c)` | `"\q"` | the list of valid escapes |
| `InvalidUnicodeEscape(e)` | `"\u{D800}"`, `"\u41"`, `"\u{}"` | depends on the problem: braces, at most six digits, no surrogates, at most U+10FFFF |
| `MissingExponentDigits` | `1e`, `1e+` | write digits after the exponent |
| `TrailingUnderscore` | `1_`, `1__0` | remove the `_` or add a digit or suffix |
| `UnknownSuffix` | `3_f128` | the list of valid suffixes |
| `IdentAfterNumber` | `3abc`, `2else` | add a space or use a suffix |
| `MissingRadixDigits(base)` | `0x`, `0b_1` | the base's digits, as in `0x3F` |
| `InvalidDigit { base, digit }` | `0b102`, `0o8`, `0xFG` | the base's digits |
| `RadixNotInteger(base)` | `0x1.5`, `0x1_f32` | it is an integer: convert it, as in `f32(0x3F)` |
| `UppercaseRadixPrefix(c)` | `0X1F`, `0B1` | write the prefix in lowercase |

## Out of scope for the v1 lexer

The following are deliberately left out of v1:

- compound assignment (`+=`)
- char literals
- raw strings
- block comments

## Testing

`cargo test` runs these suites for all crates:

- **Unit tests** in each module.
- **Lexer integration tests** in `crates/efe_lexer/tests/`: operators,
  identifiers, numbers, comments, strings, positions, errors, the sample program,
  and the fuzz test. The sample (`tests/fixtures/attention.efe`) is frozen, so the
  token kinds added later (the bit operators, `match`, `=>`) are held to the
  same rules in a fixture of their own, `tests/fixtures/later_tokens.efe`
  (decision 150).
- **Parser integration tests** in `crates/efe_parser/tests/`: expressions
  (every precedence level against its neighbours), statements, types, items and
  doc comments, recovery (missing `;`, many errors in one file, lexer errors,
  delimiters, depth limits, the struct-literal TODO error), the Stage 2a forms
  (dtype variables, rests, dimension arithmetic and its errors, struct
  dimensions, bodies left out), `where` clauses and their recovery, `enum`
  items and `match` with their errors (Stage G2a, `enums.rs`; since G2b
  literal, range, constant and or-patterns, and their errors), type
  parameters on functions, enums and structs, type arguments and `where` on
  declarations with their errors (Stage G3a, `generics.rs`), the sample
  program, and the fuzz test. They
  assert on `to_sexpr` output, so they read like the grammar.
- **The parser's stack test** in `crates/efe_parser/tests/stack.rs`: every
  worst-case deep shape on a 1 MiB thread. It is a separate test binary, because
  a stack overflow aborts the whole process. If it aborts, rerun it with
  `--test-threads=1` to see which shape was running.
- **Resolver tests** in `crates/efe_resolve/tests/`. They cover:
  - every rule above, plus isolation between items, in `resolve.rs` (Stage
    4's special built-ins among them, and `batch` no longer resolving);
  - the Stage 2a names (dtype and rank variables, struct dimensions,
    arithmetic, conversions, dimensions as values, missing bodies, the guard
    for every kind of variable) and `where` bounds, in `signatures.rs`;
  - the standard library, in `prelude.rs`'s unit tests: it parses and resolves
    with no diagnostics, and declares exactly the functions that aren't
    special;
  - enums (Stage G2a), in `enums.rs`: what `Shape.Circle` resolves to, an
    unknown variant naming the closest, duplicates, a pattern on a struct
    or an unknown name, an arm's names being its own, a local hiding an
    enum; and since G2b, names in patterns resolving to constants (an
    unknown one with the hint to write `_`) and or-patterns binding none;
  - generics (Stage G3a), in `generics.rs`: type variables and what they
    resolve to, a misspelled type staying an error, a type variable as a
    size and a type where a size goes, argument counts, duplicates and
    clashes with items, bounds on the right kind of variable, a call naming
    type arguments, and the prelude's `Option` and `Result` with a file's
    own hiding them;
  - the sample program, in `sample.rs`;
  - a 1 MiB stack test, in `stack.rs`, on the deepest programs that still parse
    cleanly. One is a 760-term chain inside 250 nested `if` statements. The
    resolver walks a left-leaning chain in a loop, so in a debug build it never
    needs more stack than the parser does for the same input (the record has
    the measurements, release included);
  - a fuzz test, in `fuzz.rs`, on 12,000 inputs, including trees full of
    `Error` nodes (since G3a its pool holds generic snippets too).

  Their invariant checker walks the tree on its own and asserts that every name
  has exactly one of a resolved use or an error: nothing is silently skipped.
  The one exception is a dimension variable named only once, which resolves
  and carries its "used only once" error.
- **Checker tests** in `crates/efe_check/tests/`. They cover:
  - every rule above, in `check.rs`;
  - the standard library and the built-ins, in `library.rs`: the library
    checks clean, each signature types its calls, bounds at calls and in
    generic bodies, every special rule, and the axis rule;
  - Stage 4's built-ins, in `text.rs`: the types `load_bytes`, `randint`,
    `sample` and `print_text` give, and each of their errors (a path that
    isn't a literal, float bounds, an empty known range, integer or scalar
    logits, a non-float temperature, bytes that aren't `u8`, a matrix to
    print);
  - Stage G1c, in `conversions.rs`: `str(x)` and its errors, the types of
    `parse_*`, `bytes` and `from_utf8`, `f"…"` holes of any value, and every
    spec error at its spec (one that doesn't read, a tensor, a precision on
    an integer, a radix on a float, `0` on a `str`, a width past 65,535);
  - the bit operators and radix literals, in `bits.rs`: the types of `& | ^
    << >> !`, one integer type for `& | ^` and any for a count, the `bool`
    and float errors with their hints, a known shift count against every
    integer type's width (`i4` too, and a width set by the context), radix
    literals' ranges, and constants folding through them;
  - `str`, in `strings.rs`: the type in annotations, parameters, returns,
    fields and constants; `+` and the comparisons; every operator that
    doesn't apply; `len`; bytes and slices; every compile-time offset
    error, with multi-byte text (`"Şensoy"`, `"a😀"`); no writing byte by
    byte; no `str` in an array; no `str(x)` before Stage G1c;
  - enums and `match` (Stage G2a), in `enums.rs`: building by name and its
    errors, patterns binding by field name, renaming, `_` and `..`, a
    pattern leaving fields out, unknown and repeated fields, coverage of
    every variant, arms that can never match, a pattern of another enum or
    type, an untyped value matched against its patterns' enum, arm types,
    a recursive enum, `==` on enums and structs with its errors (a tensor
    field, two types, `<`), struct cycles, the hint for `s.r`, and since
    G3a `str(s)` checking clean (decision 177);
  - Stage G2b's patterns, in `patterns.rs`: coverage of `bool`, `i8`, `u8`
    and `i4` without `_`, gaps named as patterns, `_` after full coverage,
    covered literals, ranges and alternatives (by one pattern or several),
    numbers and bounds outside the type, empty ranges, constants of every
    kind (top-level and local) and other names, and kinds that don't fit;
  - lists (Stage G3b), in `lists.rs`: text and records making a list and
    numbers a tensor; every typed position making a literal a list, through
    parentheses, blocks, `if` and `match`; an operator giving no context,
    with the hint; `[]` and its element type, from context or an error;
    items of one type; the list functions' types; indexing, slices and
    `xs[i] = v`; a dropped change, for each of the four functions (and a
    file's own `push` exempt); `+` with the hint to `concat`; `==` and its
    tensor errors; a list of keys as a `key`; a struct holding a list of
    itself; recursion through a list; formatting; and `index_of` with a
    hidden `Option`. Since G3b `generics.rs` also has a constant naming
    its type arguments (decision 180), whatever the order of its uses;
  - generics (Stage G3a), in `generics.rs`: types from arguments, fields
    and `match` with type arguments, every typed position fixing a hole and
    the error when none does, operators passing no context, unknown values
    leaving holes unknown, type arguments carrying no values, `==` and its
    bounds, what a `T` value allows (formatting yes, a format spec no),
    `key` with floats nested anywhere, bounds checked once types settle,
    declaration bounds at uses and implied inside, recursion keeping type
    variables in types and calls, a struct cycle through a type argument,
    a file's own `Option`, and a hole that would contain itself. Every
    checker test also checks that no hole is left in the type table;
  - layers as values, in `layers.rs`: building from initializers and named
    members, the `param` rule, cycles, gradients, layer arithmetic, `norm` of
    a layer, `normal` and `uniform`, constant values in labels, and the
    `expand` hint for matmul and `maximum`;
  - the sample program, in `sample.rs`: it checks clean, every `let` and
    constant has the type in the golden snapshot
    `tests/snapshots/tiny_transformer.types`, and undoing one of its
    conversions (the `bf16` mask, `bf16(self.keep)`), passing a transposed
    embedding table, dropping the mask's initializer, or scaling the update
    by an integer is an error;
  - a 1 MiB stack test, in `stack.rs`, on the deepest programs that still
    parse cleanly: chains, nested calls and pipes into calls, nested library
    calls, a precedence ladder inside calls, and nested parentheses, blocks,
    `if` values, indices, arrays and `grad`, 250 nested `match` arms, the
    longest constant chains the parser accepts (773 terms in a local
    inside 250 nested `if`s, 1,024 in a top-level constant; decision 159),
    and since G3a 256 levels of type arguments and 255 of `Option.Some(…)`
    through a generic function, and since G3b 256 levels of `list[…]` and
    250 nested list literals, and since G3c 256 levels of `map[…]`, 250
    nested map literals with and without an annotation, and a chain of 250
    reads into them (as are the resolver's and the IR's; the parser's test
    nests 10,000 map literals, stopped by the depth limit);
  - maps, in `maps.rs` (Stage G3c): a literal typed by its entries or its
    context, `[:]` typed by every typed position (the other branch of an
    `if` or a `match`, the other side of `==`, an argument, a return, a
    field), `[:]` without types as one error, a key known twice, `map`'s
    `K` held to `key` (floats anywhere inside, a map, implied in a
    signature), the map functions' types, every misuse with its message,
    `==` on maps, dropping `remove`'s result, and a map making a `[…]` a
    list;
  - a fuzz test, in `fuzz.rs`, on 16,000 inputs under a watchdog: token
    soups, mutations of the sample, and random expressions over typed
    parameters and built-in calls. Of those expressions, over 5,000 of 6,000
    must reach the
    checker; more than a quarter of those must be type errors, and some must
    check clean, so the generator exercises both paths. Since G3a the pool
    holds generic snippets: type parameters, `Option` values, a polymorphic
    `Nest`, a recursive call wrapping its argument.

  Their invariant checker asserts that the type table is sorted and has one
  entry per span, that no inference variable is left in it, that every value
  in the tree has a type (from an independent walk), and that every
  diagnostic is sorted, positioned right, and renders with its label.
- **IR tests** in `crates/efe_ir/tests/`. They cover:
  - one small program per construct, each with its golden IR, in
    `constructs.rs` (`tests/programs/NAME.efe` lowers to `NAME.ir`; since
    Stage G3a `type_params` shows generic functions, layouts with type
    variables and with sizes then types, the prelude's `Option` and
    `Result` printed first in the prelude's order, and `str` of a type
    variable's value lowered to `format`; since G3c `maps` shows `map.new`,
    the map built-ins and `get_or` linked from the prelude; since G3b `lists` shows
    `list.new`, the list built-ins, a loop over a list, and `contains`
    linked from the prelude, printed first with `@std:` positions), plus
    direct checks of short-circuits, size reads, an unbound layer size, the
    order of assignment, the tape mark and the order of constants;
  - `tests/modules`, a program of several files with its golden IR;
  - `inventory.rs`: every op, type form and printed field has a golden and is
    named in the specification, names are unique, and types that differ
    print differently. It also compares the forms and the grammar with
    `tests/efe-ir-1/forms.md`, the list from the freeze of `efe-ir 1`, and fails
    if one is added, removed or renamed: that needs `efe-ir 2`, so
    `EFE_BLESS` doesn't write this file. `spec.rs`: the specification's
    examples are in the goldens;
  - the IR contract (decision 111): every `check` reason has a name that
    reads back and appears in some golden, and a string constant reads back
    through the lexer;
  - the sample's golden IR (`tests/snapshots/tiny_transformer.ir`) and every
    example that checks clean, in `sample.rs`;
  - the verifier, in `verify.rs`: each test breaks one rule in a module that
    verifies and expects that rule's error, so a verifier that accepted
    everything would fail (since G2a also a `match` missing a variant or
    every arm, a bind of a field or a variant that doesn't exist, and an
    `enum.new` with a field too few; since G2b an integer `match` missing
    values, a number or bound outside its type, a pattern of another kind,
    and binds on an arm of alternatives);
  - a 1 MiB stack test, in `stack.rs`: the checker's deepest shapes, plus long
    and nested short-circuits, a 1,000-part `str` append and text in 250
    parentheses, lowered, verified and printed (the longest constant chains
    among them, decision 159).
- **Every program the other suites check also lowers.** The parser, resolver
  and checker have `efe_ir` as a dev-dependency, and their invariant checkers
  call `lowers(src)`: when a test input checks clean, it is lowered, verified
  and printed. That covers about 3,000 programs, their fuzz tests included
  (the checker's typed-expression fuzz must leave over 1,000 of its inputs
  clean, so it feeds the IR too). The CLI's tests do the same for the sample.
- **Interpreter tests** in `crates/efe_interp/tests/`, plus unit tests of
  the rounding (every pattern of every narrow float round-trips; ties,
  overflow, NaN and subnormals by bit pattern), of the generator (the
  SplitMix64 and xoshiro256** reference outputs, Box–Muller's pairs,
  `randint`'s bounded draws against an independent Python reference and a
  χ² test of their evenness) and of `print_text`'s decoding (one U+FFFD per
  maximal ill-formed subpart). They cover:
  - every op and built-in against hand-computed values, at inputs whose
    results are exact on every platform, in `ops.rs`;
  - whole programs with their expected output: constants, layers, structs,
    generics, weak values (untyped code prints what typed code prints),
    size binding at calls, method calls, fields and short-circuits on
    untyped values, seeds, in-place writes (no copy in a mask loop; one
    copy, and an unchanged original, for `let mut a = b; a[0] = 9;`), in
    `programs.rs`;
  - runtime errors rendered whole, `-->` line and carets included, with
    their notes; tensors too large to count or to allocate; weak values a
    float type can't hold, in `errors.rs`;
  - the depth limits at their exact edges (1,000 calls, 5,000 blocks, and
    the call where a deeper recursion stops), in `limits.rs`, which CI runs
    in a debug and a release build;
  - the tape: a layer's gradient with zero buffers, member paths, an
    unused input, two `grad`s in one call and a tape per call, nested
    `grad`, the size cap, an index assignment after a recorded op (C10),
    the runtime checks of an untyped `wrt:`, and gradients' types, in
    `tape.rs`;
  - `load_idx` for every IDX element type, the annotation check, and each
    bad file, in `idx.rs`;
  - Stage G1c, in `conversions.rs`: `str` agrees with `print` and reads
    back through `parse_*` for every type; parse errors with their span;
    `bytes` and back, invalid UTF-8 naming its byte, lossy decoding;
    interpolation (alignment by characters, zero padding with a sign,
    precision, every radix in two's complement, any value without a spec,
    the colon rule with `axis: 1`, a spec checked at runtime for an untyped
    value, 1,000 appends of f-strings with no copy) and
    `examples/strings.efe`'s exact output; in `returns.rs`, the dropped
    value and `return` errors (tails of partly known type included) and
    `-> _`; in `untyped_bits.rs`, the differential test of 400 random bit
    expressions and the hint at each of ten conversions;
  - Stage G1d, in `moves.rs`: every shape of decision 122 (a local, a
    helper, a field, a nested field, a tensor through a helper, a tensor
    field) with no copy in 100,000 steps and in linear time; sharing still
    copies; values read again aren't moved (`emit(out, out)`, the field read
    whole on the right side, loops, branches, `while`); gradients through
    moved values; and every IR test program and example run with moves on
    and off, printing the same. Since decision 292 also what a later check
    must still see of a value that moved out: its type, its sizes and the
    untyped numbers in it. In `lets.rs`, local constants at two types,
    from bit operators, floats, sizes, computed where the `let` is (`1 / 0`
    in a function never called), the deliberate `0.21`, and errors at the
    use. In `untyped_bits.rs`, also 200 let-bound masks against typed and
    inline code, a value returned through `-> _`, the hint for a top-level
    constant built with bit operators (and one naming it), and constants
    from `/` (local, top-level, `HALF`, through a constant) with five types
    each, typed and untyped: the same integer, or a compile error and a
    runtime error as floats;
  - Stage G1e: in `moves.rs`, three more shapes (state through a struct,
    with a `let`, a field in a branch) with no copy, and the edges of path
    liveness (a whole read after a write, a real share, assigning
    `st.inner`, values a loop's next pass needs); in `movefuzz.rs`, the
    owner's fuzzer, 400 random programs over strings, nested structs and
    tensors with moves on and off (`EFE_MOVEFUZZ=20000` for more, and
    `EFE_MOVEFUZZ_SEED` for another seed; since G2 the owner's extended
    generator, with G1e's shapes, since G2a enums and `match` arms, and
    since G3a generic functions passing strings, structs and tensors, and
    since G3b a list pushed onto and walked, and a list of lists changed at
    keys that may alias, and in all three of its tests copies of whole variables
    in an immutable `let` that go back, always, in one branch or in one pass of a
    loop); in the crate's own tests, 31 programs around such copies, each run also
    with moves off and with the bug F19 brought back, where nothing may show a
    part that moved out; in
    `lets.rs`, known values that don't fit a typed use as compile errors and
    untyped ones as runtime errors, and weak top-level constants holding
    `u64` values; and, in the crate's own tests, the move analysis timed on
    a 4,000-line function;
  - Decisions 293 to 296: in `constants.rs`, constants that wait for each
    other through functions, sizes, methods and layers, each way of making a
    layer that a method found by name counts for, and `()`; in
    `orderfuzz.rs`, 400 random programs whose constants, functions, layers
    and modules come in two random orders, against a model of their own
    (`EFE_ORDERFUZZ=20000` for more, `EFE_ORDERFUZZ_SEED` for another seed);
  - Stage G3b2, decision 197 and the review's fixes, in `carried.rs`: weak
    numbers converting at a change and at a boundary, with the item named;
    an untyped loop of 100,000 calls on a weak list in linear time; a weak
    list a million deep at a typed boundary; a float rounding once; a
    layer's method, a method and a field found by name; one size at a type
    variable; a weak number refused a type of another kind; and the
    fuzzer's weak literals (`7`, `300`, `2.5`), `u8` and lists of numbers;
  - Stage G3b2, in `carried.rs`: decision 196's named cases (`same(1,
    "a")`, a float at a `key` bound, an `Option[str]` into `get(o:
    Option[i64])`) failing at the call; the typed arguments seeding a
    binding, and weak literals taking a type in either order; every
    boundary (an argument, a `let`, a field, a return) with its message; a
    list's one kind, element type and rank under `push`, `insert`, `concat`,
    `xs[i] = v` and an untyped `[…]`; sizes widening to `_` and binding a
    size variable when known; unknown parts passing; an inconsistent
    generic enum; a check down 250 levels of `list[…]` and a list a million
    deep; and a typed call emitting no check while 80,000 pushes stay
    linear. In `boundaryfuzz.rs`, the differential test of decision 196: 200
    random programs (`EFE_BOUNDARYFUZZ=20000` for more,
    `EFE_BOUNDARYFUZZ_SEED` for another seed), each one value at one
    boundary (an argument, a `let`, a field, a return, a generic call, a
    `key` bound), typed and untyped: where the model says it fits, both
    print the same; where it doesn't, the typed form's compile error and
    the untyped twin's runtime error are on the boundary's line. In
    `moves.rs`, three shapes through untyped code, so a `check.call` sits
    between the move and the call, with no copy; in `movefuzz.rs`, three
    statements through untyped code. In `efe_ir`, the `carried` golden
    (`check.call`, `field`, `return`, `where`), and a 250-level `list[…]`
    meeting a `let` and a parameter at 1 MiB. The rank limit: a type, a
    literal, a list of sizes and `embed`'s result past 64 dimensions as
    compile errors, and untyped `l = [l]` stopping at 65;
  - Stage G3c, in `maps.rs`: insertion order (a replaced key keeps its
    place, a removed key inserted again goes to the end), removals at scale
    (3,333 of 5,000 keys removed and 1,667 inserted again, then one key
    removed and inserted 20,000 times: order, `len` and every lookup
    right), computed keys that turn out equal (the later value at the first
    key's place, typed and untyped), an untyped lookup with a key of
    another kind failing at the read, an untyped index of any value failing
    cleanly on its line, the map
    functions, `get`'s `Option` without naming it (and `std.Option` beside a
    program's own), `==` in any order, text quoted, missing keys named on a
    read and a removal, an untyped map's one key and one value type, a
    map's types at every boundary, a typed insert settling a map built by
    generic code, weak keys and values converting with the entry named, a
    weak map converting once for a loop of 10,000 to 40,000 typed calls,
    decision 207's acceptance (a map of 1,000,000 entries built, compared,
    printed and dropped in release, 100,000 in a debug build; an untyped
    map nested 1,000,000 deep, compared, printed and dropped), and decision
    204's (a typed loop of 1,000,000 `m[i] = i`, distinct keys, in release
    within 10% and 30 ms of the same loop with `Options::map_types` off).
    In `moves.rs`, counting through `m[w]` in a local and in a field,
    counting through `get_or` in a local, in a field and over 100 keys,
    grouping through `get_or` at a constant key, a computed key and in a
    field, and a map of lists at a key, each with no copy in 100,000 steps; in `movefuzz.rs`, thirteen map statements
    (counting, grouping, keys that may alias, a field, a kept copy, reads at
    a key, a map through untyped code); in `boundaryfuzz.rs`, maps among
    the values, with `str`, `i64` and `u8` keys and weak keys and values,
    and a map never a `key`. In `efe_ir`, the `maps` golden (`map.new`, the
    map built-ins, `get_or` linked from the prelude);
  - Stage G3b, in `lists.rs`: building, reading, changing and printing
    lists; text in a list printed quoted, so `["a, b"]` and `["a", "b"]`
    differ; `contains`, `index_of` and `reverse`; every runtime bound error;
    `==` by items with a `NaN`; decision 168's acceptance (a loop over the
    list it pushes onto stops after the original length and copies once,
    and a loop pushing onto another list takes linear time); decision 184's
    (`contains`, `reverse` and `concat` in linear time); decision 183's (a
    list nested 1,000,000 deep, untyped and through a recursive enum,
    compared, printed and dropped in a debug build); an untyped `[…]` of
    lists; and an error inside a prelude function pointing into
    `std/prelude.efe`, and a prelude function untouched by the program's
    own `push` and `Option` (decision 189). In `moves.rs`, seven list shapes
    (a local, a helper, a field, a stack of `push`, `last` and `pop`, and a
    list inside a list at a constant, a `let` and a `let mut` index) write
    in place for 100,000 steps (decisions 162, 165 and 190), copying once
    per step with moves off (at 2,000 steps, since a list copy is
    quadratic); and the edges of index paths (an item read between that may
    be the same, the index variable written between, another index written
    back);
  - Stage G3a, in `moves.rs`: two in-place shapes through a generic
    function (a string, and a struct); in `generics.rs`: the acceptance test
    of decision 145 on a
    generic `List[T]` (1,000,000 nodes built through a generic `push`,
    measured by a generic `len`, compared, printed and dropped, in a debug
    build); one function over text, enums, structs, floats and `Option`;
    `Option` and `Result` from the prelude; `print`, `str` and `f"{x}"`
    agreeing on every kind of value; a size through a type argument checked
    when the program runs; a generic struct with sizes and a type, checked
    at a typed call from untyped code; untyped callers checked at a
    generic call and an enum's type arguments checked at a typed call
    (since G3b2, replacing G3a's choices); and `str` of an enum or a struct, typed and untyped,
    equal to `print`'s text;
  - Stage G2b, in `enums.rs`: literal, range, constant and or-patterns in
    order (partial overlap, first arm wins), untyped code's runtime errors
    (another kind, a number its type can't hold) and weak values matching
    by value, and `examples/enums.efe`'s exact output;
  - Stage G2a, in `enums.rs`: arms with their fields, printing, `==` on
    variants and fields, a `NaN` field never equal to itself, untyped code's
    runtime errors (a value of another type, a field's type, a tensor field,
    two types), and the acceptance test of decision 144, in a debug build:
    a 1,000,000-node list built, walked, compared, printed and dropped; in
    `moves.rs`, appends through `match` arms with no copy, and a matched
    value read again not moved; in `limits.rs`, `match` arms counted as
    blocks;
  - the bit operators, in `bits.rs`: `& | ^ !` on every pair of a value set
    for every integer type and `<< >>` for every count from 0 to the width
    minus one, against Rust's own integer types (and a two's-complement
    reference for `i4`, which agrees with Rust's on the others); a count out
    of range for every type, with its span; bits pushed out against checked
    `*`; untyped values; broadcasting; gradual code's errors; packing three
    fields into a `u32`;
  - `str`, in `strings.rs`: joining, code-point order, bytes and slices of
    `"Şensoy"`, every offset error with its rendered span, value semantics
    (`Stats::copies`), appends to themselves and through a block, 100,000
    appends with no copy, a timing check that appends take linear time
    (40,000 of 256 bytes against 10,000, best of three, below 8×; a copy per
    append gives 16×), a 1,000-part append, a gradual mismatch naming both
    types, `str` ops in a function that takes `grad`, and a `str` buffer
    through `grad`, layer arithmetic and `norm`;
  - Stage 4's built-ins, in `text.rs`: `load_bytes` (every byte value, an
    empty file, the annotation check, a missing file, a directory),
    `print_text` (valid and invalid UTF-8, weak and untyped values),
    `randint` (exact draws, the same on every system, from the whole `i64`
    range too; an empty range, a range past `i64`, a negative count) and
    `sample` (exact only where the distribution leaves no choice; otherwise
    the shares of 20,000 draws against the softmax, at two temperatures;
    and each bad logit and temperature).

  Gradient checks are unit tests (`src/gradcheck.rs`): every differentiable
  op (every `@` rank and batch case, broadcasting, indexing, loops and
  `if`s included) against central finite differences in `f64`, relative
  error below 1e-6, through programs that take `grad`; `cross_entropy` on
  its `f64` kernel as well; and the tiny transformer's forward pass in small
  (tied embeddings, broadcast positions, a sliced causal mask, `transpose`
  over a batch dimension, `softmax`, `unembed`). A completeness test fails if an op the tape
  calls differentiable has no check.

  Every interpreter test runs its program on a 64 MiB thread, as `efe run`
  does.
- **CLI tests** in `crates/efe_cli/tests/cli.rs`. They run the built `efe` binary
  for clean, broken, unreadable, non-UTF-8 and deeply nested files, for name
  errors, for resolution waiting on a clean parse, for type checking waiting on
  a clean resolve, for a shape error's exact output (the label after the
  carets), for `efe ir` (the sample's IR equals the golden snapshot, every
  test program and the sample print the same text in five separate
  processes, a file with errors exits 1, usage errors exit 2), for `efe run` (the output,
  `--seed`, exit codes 0 to 3, and `examples/hello.efe`), for a reader that closes the pipe early
  (`efe ir` and `efe run` exit 0 quietly), and for usage errors, `--help` and
  `--version`, and since Stage G3b for a program using the prelude's
  `contains`, run and failing from a directory with no `std/` (decision
  187). The CLI's unit tests also run a program into the stack
  backstop on purpose, through `Options::stack_budget`, and check it ends as
  a runtime error with exit status 3.
- **The documents' test** in `crates/efe_cli/tests/docs.rs` checks and runs
  every complete program of the README and the guide, and every example that
  needs no data, and compares the output with what the page shows. It
  has to be exactly the same. An `efe` block without
  `fn main()` has to start with its file name, as in `// rooms.efe`: later
  programs of the page import it. It also compares the README's translations
  with it: their headings, blocks and examples, but not their sentences.
  One of its tests counts how many programs `efe build` can build, and
  compares that with the number for `main` in all four READMEs. The number
  for 0.1.0 is fixed. The test is slow in debug, so
  it runs in release only, in CI too: `cargo test --release -p efe_cli --test
  docs -- --ignored`.
- **The tests of `efe build`** in `crates/efe_cli/tests/build.rs` build
  `examples/primes.efe` and compare its size and hash with fixed ones, so it
  is the same on every system; on Windows they run it too. If a change of the
  backend, the assembler, the `.exe` writer or the runtime changes the bytes,
  the test shows the new numbers. They also compare the messages, and check
  that no file is written that has to stay.
- **The IR reader's tests** in `crates/efe_cli/tests/ir_reader.rs` run
  `compiler/ir_check.efe`, compiled once, on many files and compare the bytes:
  - every IR golden and example comes back exactly;
  - so does every golden from the freeze of `efe-ir 1`, in
    `crates/efe_ir/tests/efe-ir-1/`. The test has their names and a hash of
    them, and `EFE_BLESS` doesn't write them;
  - `tests/ir_files` has one file per rule that breaks only that rule, and
    `errors.txt` the error of each. These files are slow in debug, so the test
    runs in release only, in CI too: `cargo test --release -p efe_cli --test
    ir_reader` (`EFE_BLESS=1` with it rewrites `errors.txt`; read the diff);
  - `ir_changes.efe` changes one stored field at a time before printing, and
    each change must show, so nothing is copied from the input;
  - goldens with random changes to their bytes and lines give a proper error or
    come back exactly (`EFE_IRFUZZ=2500` for 10,000 of them over every golden,
    `EFE_IRFUZZ_SEED` for another seed);
  - `EFE_IR_FILES=<folder>` reads every `.ir` file there. With
    `EFE_IR_DUMP=<folder>`, the interpreter's tests and fuzzers write the IR of
    each program they run into one.
- **The training test** in `crates/efe_cli/tests/training.rs` (decision 72):
  a 2→8→2 MLP written in Efe trains with SGD, under the debug
  `efe` binary, on 64 linearly separable 2-D points the test writes as IDX
  files and the program reads with `load_idx`. For seeds 0 to 4, the loss
  after 200 steps must be at most 10% of the first and the training
  accuracy 100%. Measured over seeds 0 to 49, the worst ratio was 0.011
  (9× under the threshold) and every seed reached 100%.
- **The text test** in `crates/efe_cli/tests/text.rs` (decision 91): the
  shipped `examples/tiny_transformer.efe`, its config block replaced in one
  substitution (a 16-wide model, a 16-byte context, 150 steps), trains under
  the debug `efe` binary on `Efe runs!` and a line break, repeated 400
  times. For seeds 0 to 4, run as concurrent processes, the final training
  and held-out losses must be at most 0.023 nats (a hundredth of the
  text's unigram entropy, `ln 10`), and the 60-byte sample must hold the
  phrase at least 3 times. Measured over seeds 0 to 199
  (`EFE_TEXT_SEEDS=200 cargo test -p efe_cli --test text -- --nocapture`):
  the worst losses were 0.0003 and 0.0005 (46× under), and every seed wrote
  the phrase 5 times, the most that fits.
- **Doc tests** in the crate documentation.

Each crate has a shared invariant checker in `tests/common/mod.rs`, run on every
input that goes through its test helpers, on its sample program, and on every
fuzz input.

The lexer's checker verifies that:

- spans are in bounds, on char boundaries, ordered and non-overlapping;
- every span's text matches its token;
- nothing but whitespace and comments lies between tokens;
- `line`, `col` and `preceded_by_newline` match an independent recomputation;
- every error lies inside an `Error` token;
- `tokenize` agrees with `lex`.

The parser's checker walks the whole tree and verifies that:

- every span is in bounds and on char boundaries;
- every parent span contains its children's spans;
- diagnostics are sorted, in bounds, with `line`/`col` matching an independent
  recomputation, and at most one parse error per position;
- the lexing errors are passed through exactly: none dropped, none duplicated;
- every diagnostic renders, and `to_sexpr` handles the tree.

Both fuzz tests are deterministic and need only `std`: a linear congruential
generator builds 25,000 random inputs for the lexer, and 22,000 for the parser.
For the parser, 20,000 are random token soups and 2,000 are mutations of the
sample program. A watchdog thread fails the parser's fuzz test if it does not
finish, which catches endless loops as well as panics.

To update a golden snapshot after an intended change, run
`EFE_BLESS=1 cargo test -p efe_parser --test sample` (the syntax tree),
`EFE_BLESS=1 cargo test -p efe_check --test sample` (the types), or
`EFE_BLESS=1 cargo test -p efe_ir --test sample --test constructs` (the IR),
then review the diff of the files in that crate's `tests/`.

### G3d memory acceptance

Run `cargo test --release -p efe_interp --test footprint -- --nocapture`
with `EFE_FOOTPRINT_REPORT` unset. This binary has one test because its
allocator observes the entire process. The small debug check is opt-in
with `cargo test -p efe_interp --test footprint -- --ignored --nocapture`.
Measurements run locally. Release builds require a million non-generic
cons nodes to hold at most 64,000,000 additional bytes and a million
`list[i64]` entries to hold at most 16,000,000. Both must return exactly
to the initial live byte count after drop. Ordinary scalars store their
bits inline. Settled `list[i64]` values use a contiguous integer buffer,
and up to two enum or struct fields fit inline in their parent.

For a baseline, set `EFE_FOOTPRINT_REPORT` to `cons`, `ints`, `options`,
`pairs` or `map` and run the same release command. This measures one case
without the size limit and retains the drop and result checks. Compare
identical copies of the test on both revisions. Only use `map` on G3c or
later. The [implementation record](implementations/2026-12-19-g3d-compact-values.md)
explains the peak and process readings, which are reported separately.

### How to change Efe safely

- **Test what has to fail too,** and not only what works. A new contextual form
  needs parser tests. Keep the parser's recovery and the order of its
  diagnostics.
- **A failing parser, resolver or checker test can come from the IR,** because
  their helpers also lower every program that checks clean.
- **A new built-in** touches the prelude, the special names, the type rules, the
  IR and its printer, the verifier, the interpreter, the moves and the gradient
  classes. Check each of them, and add tests to the stages it changes.
- **Leave `EFE_BLESS` unset when you verify.** With it, a test writes the golden
  file instead of comparing with it.
- **Discuss the scope and the open choices with the owner first.**
- **Keep generated binaries, logs and model weights out of a commit,** as well as
  datasets.

### Verification before a PR

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp -p efe_cli --test limits --test zeros --test ir_reader
CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true cargo test --release -p efe_cli --test 'backend_run*' --test 'backend_text*' --test docs -- --include-ignored
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

In PowerShell, set `$env:RUSTDOCFLAGS = "-D warnings"` before the last command, and
`$env:CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS = "true"` before the one above it.
Give the exact commands, the revision, the system, the seed, the results and what
is still missing in the PR.

### Continuous integration

`.github/workflows/ci.yml` runs on every pull request and every push to `main`:

- **On Linux, Windows and macOS,** in three jobs that run at the same time:
  - `lint`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo doc` with
    warnings denied.
  - `debug`: `cargo test`, all of it.
  - `release`: the interpreter's depth-limit tests again in a release build, to show they
    stop at the same points there, and so do its tests of zeros. The IR reader's
    tests run there too, with the rule files that are too slow in debug.
    Then comes what is too slow in debug, in a release build of its own with Rust's overflow
    checks on: all tests of the native backend, of which `cargo test` has only twenty, and the
    count of the programs that `efe build` covers.

  These run on Rust 1.95.0, the toolchain the project is checked with locally. It is pinned in
  the workflow, so a new clippy lint can't turn `main` red with no code change. Raise it on
  purpose.
- **On Linux, with Rust 1.85,** the workspace's declared minimum: a build of
  every target, which catches newer APIs used by accident.

`.github/workflows/quick.yml` runs on every push to a branch called `lane/…` or `wave/…`, where work goes on before it is
a pull request. It says sooner whether a change is right, and doesn't replace `ci.yml`: it has no debug tests, no macOS and
no Rust 1.85.

- **On Linux:** fmt, clippy, and all tests in a release build with overflow checks. If one fails, the run keeps a patch called
  `expected`, with the expected files as they would be now. Each change in it needs a reason before it goes in.
- **On Windows,** in two jobs: the tests that start a real `.exe`, and those about names and paths (`hidden*` and `strangers_*`).
  `.github/native-tests.sh` lists them, and each job takes every second one. The run keeps `efe.exe` for seven days.

`.github/workflows/llvm-mc.yml` compares the assembler in `compiler/asm/` with LLVM's `llvm-mc`
22.1.2, on Linux only. It runs the tests of `asm_llvm.rs`, which a normal `cargo test` leaves out.
LLVM is a reference for the bytes, and no part of the toolchain.

`.github/workflows/release.yml` makes a release when the owner pushes the tag of a version. After the four zips are built and tested, the job
`attest` signs which workflow, commit and tag made each file. `draft` checks these proofs, makes the draft and looks whether it is complete.
`unreleased` stops a second run for a version that is out. In a pull request none of these three runs.

In the first three files, a new push cancels the older run of the same pull request or branch, so that no
machine checks an outdated commit. A run on `main` is never cancelled.

The project depends only on `std`, so `ci.yml` installs nothing but Rust,
through the `rustup` already on GitHub's runners. All actions in
the workflows are GitHub's own, and each is named by its full commit hash. Each job names its own rights.
[The workflows and their rights](security/workflows.md) says which and why, and how to raise an action.
`crates/efe_cli/tests/workflows.rs` fails for everything in a workflow that isn't on its lists, and holds every job of
`release.yml` word for word. Every step runs in bash, Git Bash on Windows,
so each command means the same on all three systems. `.gitattributes` keeps every text file LF on
checkout, so the byte-exact samples and snapshots match on Windows too.

## Layout

```text
Cargo.toml                 workspace (resolver 3, edition 2024)
.github/workflows/ci.yml   CI: fmt, clippy, test, doc on Linux, Windows, macOS; a Rust 1.85 build
.github/workflows/llvm-mc.yml  CI: the assembler's bytes against LLVM's
.github/workflows/quick.yml  a quick check of each push to lane/** and wave/**
.github/workflows/release.yml  the files of a release, their proof of origin, and the draft
.github/native-tests.sh   the tests that quick.yml runs on Windows, in parts
.github/ISSUE_TEMPLATE/    the forms for a bug and an idea; pull_request_template.md is beside it
LICENSE, NOTICE            Apache License 2.0, and whose work Efe is
CONTRIBUTING.md            how to build, test and report a bug, and what a pull request needs
SECURITY.md                how to report a security problem in private
CODE_OF_CONDUCT.md         the Contributor Covenant 2.1
README.md, README.*.md     the README in English, and its translations
assets/                    the logo, and the recording of the demo in the README
crates/efe_lexer/          the lexer crate
  src/lib.rs               public API: lex, tokenize, LexOutput
  src/lexer.rs             the cursor and scanning logic
  src/token.rs             Token, TokenKind, Dtype
  src/span.rs              Span
  src/error.rs             LexError, LexErrorKind, hints
  src/chars.rs             character classes, superscript/subscript tables
  src/render.rs            render_error, render_report, render_labeled_report
  src/unescape.rs          unescape, escape
  src/number.rs            int_value
  src/fstr.rs              fstr_parts, unescape_fstr: the parts of an f"…" string
  tests/                   integration and fuzz tests
  tests/fixtures/attention.efe  the sample with every token kind but the later ones (predates the grammar; frozen)
crates/efe_parser/         the parser crate
  src/lib.rs               public API: parse, parse_tokens, ParseOutput
  src/ast.rs               the syntax tree
  src/error.rs             Diagnostic, ParseError, ParseErrorKind, Found
  src/parser/mod.rs        cursor, doc comments, diagnostics, lists, recovery, depth limits
  src/parser/items.rs      file, fn, layer, struct, top-level let
  src/parser/stmts.rs      blocks and statements
  src/parser/exprs.rs      the operator loop and every expression form
  src/parser/types.rs      named and tensor types
  src/sexpr.rs             to_sexpr
  src/render.rs            render_diagnostic
  tests/                   integration, stack and fuzz tests, golden snapshot
crates/efe_resolve/        name resolution
  src/lib.rs               public API: resolve, ResolveOutput, Def, DefKind, Use, Role
  src/resolver.rs          the walk: items, scopes, self and members, signature variables
  src/prelude.rs           the built-in names: the library's functions, the special ones, the types
  src/library.rs           std/prelude.efe, parsed and resolved once
  src/suggest.rs           "did you mean": edit distance and ranking
  src/error.rs             ResolveError, ResolveErrorKind, render_resolve_error
  src/lines.rs             line and column of a byte offset
  tests/                   rules, signatures, sample, stack and fuzz tests
crates/efe_check/          type and shape checking
  src/lib.rs               public API: check, CheckOutput, type_text
  src/checker.rs           the walk: signatures, constants, functions, statements, assignment
  src/expr.rs              expressions on a heap stack; calls, binding, fields, indices
  src/ops.rs               binary operators: element types, broadcasting, matmul
  src/builtins.rs          built-in calls: library templates, the special rules, the axis rule
  src/library.rs           the library's signatures, lowered once into call templates
  src/ty.rs                Ty, TensorTy, Shape, Dt, Rest, and their text
  src/dim.rs               sizes as polynomials: Dim, Poly, Atom
  src/infer.rs             element-type inference (union-find)
  src/error.rs             CheckError, CheckErrorKind, render_check_error
  src/decimal.rs           a decimal rounded once to any float type, in integers: literals, their range check and parse_<type>
  src/text.rs              byte offsets into a `str`: the rules and messages the interpreter shares
  src/bits.rs              integer widths, shift counts and the type of a number's bits: the rules and messages the interpreter shares
  src/bit_calls.rs         the rules of `to_bits` and the wrapping operations
  src/consts.rs            a constant's value while compiling, mirroring the run's weak arithmetic
  src/fmt.rs               format specs of f"…" holes: read, checked, padded; shared with the interpreter
  tests/                   rules, library, layers, Stage 4's built-ins, `str`, sample, stack and fuzz tests, golden snapshot
crates/efe_ir/             the IR
  src/lib.rs               public API: lower, lower_source, verify, print
  src/ir.rs                Module, Function, Region, Op, OpKind and the rest
  src/lower/mod.rs         the module: layouts, ids and the order of constants, before any body
  src/lower/func.rs        one function: parameters, statements, slots, `if`, loops, assignment
  src/lower/expr.rs        expressions on a heap stack; calls, built-ins, short-circuits
  src/lower/layer.rs       layer construction, layer arithmetic and norm, where sizes are read from
  src/types.rs             annotations as types; members seen from outside; when to check
  src/verify.rs            the verifier
  src/print.rs             the text form
  tests/                   constructs, sample, verifier and stack tests; golden IR
crates/efe_interp/         the interpreter
  src/lib.rs               public API: run, Options, Stats, Stop, RuntimeError, render
  src/interp.rs            frames, regions, ops, calls, runtime type checks
  src/interp/checks.rs     carried types at construction and change; the `check`s and `check.call` that compare them
  src/carried.rs           carried types: nodes, flags, joins, without recursion
  src/interp/reads.rs      the check of an item with its printed type when it is read
  src/interp/sound.rs      the soundness mode for tests: every value against its printed type
  src/interp/sites.rs      carried types resolved at load time for lists, enums and maps
  tests/footprint.rs       standalone live allocation and peak measurement for G3d
  src/interp/maps.rs       map inserts, reads, the map built-ins, `get_or`'s move
  src/map.rs               MapVal: entries in insertion order, the open-addressing table, the fixed FNV-1a hash
  src/moves.rs             which values move on their last use: one backward liveness pass over field paths
  src/value.rs             Value, Tensor, Data (storage per element type), conversions
  src/ops.rs               elementwise operators, broadcasting, matmul
  src/builtins.rs          the built-in functions
  src/bits.rs              `to_bits`, `<type>_from_bits` and the wrapping operations
  src/index.rs             indexing and index assignment
  src/format.rs            how print shows values
  src/round.rs             rounding to bf16, f16 and FP8
  src/rng.rs               xoshiro256**, SplitMix64, Box-Muller, Lemire's bounded draw
  src/error.rs             RuntimeError, Stop, render
  src/tape.rs              the tape for `grad`: marks, the recording table, backward rules
  src/idx.rs               load_idx: the IDX reader
  src/text.rs              load_bytes, and the lossy UTF-8 decoding of print_text and from_utf8_lossy
  src/parse.rs             parse_<type>: reading text as a value
  src/work.rs              a counter of comparisons for unit tests: checks must not walk a list's items
  src/testing.rs           runs an Efe program in a unit test
  src/put_back.rs          copies of a variable that are put back (unit tests)
  tests/efe/               the random generator and the map's hash written in Efe, compared with rng.rs and map.rs
  src/gradcheck.rs         gradient checks against finite differences (unit tests)
  tests/                   ops, programs, errors, depth limits, the tape, load_idx, Stage 4's built-ins, `str`, carried types, maps and the boundary fuzzer
crates/efe_cli/            the `efe` command
  src/main.rs              efe check, efe ir, efe run, efe build, --help, --version; one stdout writer; the 8 MiB thread
  src/native.rs            efe build: its files, its messages, and the call of the compiler
  src/toolchain.rs         the compiler and the runtime, built into the command
  tests/cli.rs             runs the built binary
  tests/build.rs           what efe build writes and says; the bytes of examples/primes.efe
  tests/training.rs        the CI training test: an MLP on generated IDX data
  tests/text.rs            the CI text test: the shipped tiny transformer on a generated phrase
  tests/docs.rs            runs the programs of the README, the guide and the examples page, and compares the README's translations
  tests/ir_reader.rs       runs the IR reader below on goldens, invalid files and mutations
compiler/ir_check.efe      reads, checks and reprints one IR file: `efe run compiler/ir_check.efe -- app.ir`
compiler/ir/               the IR reader's modules, written in Efe:
  source.efe, token.efe    bytes, positions and errors; names, numbers and strings
  module.efe, words.efe    the tables a backend works on, documented as an interface; each word of the format
  types.efe, parse.efe     types and sizes; declarations and bodies
  check.efe, print.efe     the rules that need the whole body; the canonical text
compiler/backend_check.efe turns IR text into assembly text for x86-64 Windows, with `runtime/`
compiler/backend/          the native backend's modules, written in Efe (whole numbers of every width, `f32`, `f64`, `bool` and constant text)
compiler/build.efe         the compiler of `efe build`: IR to a Windows `.exe`, with the three parts below in one go
compiler/asm_check.efe     turns assembly text into the text form of an object; its modules are in `compiler/asm/`
compiler/pe_check.efe      turns an object into a Windows `.exe`; its modules are in `compiler/pe/`
runtime/                   what a native program needs at run time: start, output, errors, in Efe and a little assembly
examples/dump.rs           token dumper (registered by crates/efe_lexer/Cargo.toml)
examples/parse_dump.rs     tree and diagnostics dumper (registered by crates/efe_parser/Cargo.toml)
examples/hello.efe         a first program for `efe run` (a layer, a loop, `print`); its output is exact and tested
examples/learn.efe         the demo of the README: a model that learns four numbers
examples/strings.efe       text and bits: word counts, a formatted table, packing three fields into a u32 and back
examples/enums.efe         a tiny front end: arithmetic text to tokens to a tree to a value, with enums and `match`
examples/primes.efe        prime numbers with `while` loops; `efe build` can build it
examples/mnist_mlp.efe     a 784-128-10 MLP that trains on MNIST (data in the git-ignored `data/`)
examples/tiny_transformer.efe  a byte-level transformer that trains on Tiny Shakespeare and writes text (data in `data/`); uses nearly every construct of the grammar
std/prelude.efe            the standard library: built-in functions as signatures written in Efe
docs/guide/                the guide for beginners, one page per topic
docs/examples.md           what each example shows, how long it takes and what it prints
docs/reference.md          this file
docs/ir/                   the IR text format, one specification per version
docs/security/             the threat model, the rights of the workflows, how to check a download
docs/implementations/      one design record per change
memory/MEMORY.md           project memory: decisions and state
```

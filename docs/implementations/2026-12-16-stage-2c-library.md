# Stage 2c: the standard library, `where` bounds and the built-in rules

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:**
  - New `std/prelude.efe`: the built-in functions as signatures in the
    language.
  - `crates/efe_parser`: the `where` clause.
  - `crates/efe_resolve`: library mode, bound resolution, the prelude's names
    from the library.
  - `crates/efe_check`: bound-aware inference, library templates, the special
    built-ins and the axis rule, new hints.
  - The sample program and both snapshots.
  - README, this record, memory.

## 1. Problem / Motivation

Stage 2b checked built-in calls loosely: their arguments were typed, and every
result was `unknown`. 11 of the sample's 27 values were unchecked, and two of
its six conversions (the `bf16` mask, `bf16(self.keep)`) couldn't be
confirmed. Decision 25 makes the built-ins a library written in the language,
and decision 30 makes 2c the stage where the sample checks clean with real
types against a golden snapshot.

Two gaps came up in the planning:

- **Generic functions were unconstrained.** `fn half(x: tensor[E; N]) ->
  tensor[E; N] { x * 0.5 }` checked clean, and so did `half` of a `bool` or an
  `i64` tensor. A bound on built-ins like `exp` would be bypassed by any
  generic wrapper unless bounds also apply inside generic bodies.
- **The sample helpers couldn't be checked.** A library signature can't name
  the sample's sizes (`D`, `T`, the vocabulary), so `embed` and `unembed` as
  drafted would have left the embedding width and the vocabulary unchecked.

## 2. What Changed

| File | Change |
|------|--------|
| `std/prelude.efe` | New: 26 signatures with doc comments, `where` bounds on the element types. |
| `crates/efe_parser/src/ast.rs` | `FnDecl.bounds`; new `Bound` and `BoundKind` (`Float`, `Int`, `Number`). |
| `crates/efe_parser/src/parser/items.rs` | Parses `where E: float, …` after the return type; recovers to the body on an error. |
| `crates/efe_parser/src/error.rs` | New `UnknownBound`. |
| `crates/efe_parser/src/sexpr.rs` | Prints `(where (E float) …)`. |
| `crates/efe_parser/src/lib.rs` | Re-exports `Bound`, `BoundKind`; the size guard allows `Item` 248 bytes. |
| `crates/efe_parser/tests/{items,fuzz}.rs`, `tests/common/mod.rs` | Two `where` tests, fuzz snippets, bounds in the span walk. |
| `crates/efe_resolve/src/library.rs` | New: the library's text (built in) and `library()`, parsed and resolved once. |
| `crates/efe_resolve/src/prelude.rs` | Function names now come from the library plus `SPECIAL`; tests that the library is clean and declares exactly the rest. |
| `crates/efe_resolve/src/resolver.rs` | Library mode (no `MissingBody`, built-in functions not in scope); `resolve_bounds`. |
| `crates/efe_resolve/src/{lib,error}.rs` | `resolve_library`; `BadBound`; docs. |
| `crates/efe_resolve/tests/{signatures,fuzz}.rs`, `tests/common/mod.rs` | Three bound tests, fuzz snippets, bound names in the completeness walk. |
| `crates/efe_check/src/infer.rs` | Kinds `Number`, `Float`, `Int`, `Any`; a fallible meet; bounds of the function's own dtype variables. |
| `crates/efe_check/src/library.rs` | New: library signatures lowered once into call templates with their own variables. |
| `crates/efe_check/src/builtins.rs` | New: the built-in dispatcher, template calls, the axis rule, and the rules for the ten special built-ins. |
| `crates/efe_check/src/expr.rs` | `call_sig` shared by user and library calls; bounds give callee variables their kind; undetermined element types become unknown; hints for a missing bound and for a wrong element type. |
| `crates/efe_check/src/checker.rs` | Records `where` bounds; `bounds` map. |
| `crates/efe_check/src/ops.rs` | `expand` hint for a size-1 mismatch; missing-bound hint; a `bool` operand's hint converts to the other side's type. |
| `crates/efe_check/src/lib.rs` | Module list; crate docs for bounds and built-ins. |
| `crates/efe_check/tests/library.rs` | New: 17 tests. |
| `crates/efe_check/tests/{check,sample,stack,fuzz}.rs`, `tests/common/mod.rs` | The loose-built-ins test removed; three mutation tests on the sample; nested library calls on 1 MiB; built-ins and bounds in the fuzz pools; no foreign id in any type. |
| `examples/tiny_transformer.efe` | `V`, an `Embedding` layer, `struct Batch[B, N]`, `load`, a generic bounded `clip`, `finite_share`; the helpers take the table. |
| `crates/{efe_parser,efe_check}/tests/snapshots/*` | Re-blessed. |
| `README.md` | Crate list, the prelude, bounds in name resolution and in type checking, a "Built-ins" section, the grammar, testing, layout. |
| `memory/MEMORY.md` | Stage 2b merged; 2c state, decisions, conventions. |

## 3. Implementation Approach

### The library file

`std/prelude.efe` sits at the workspace root, like `examples/`. `efe_resolve`
includes it at build time (`include_str!`), and `library()` parses and
resolves it once (`LazyLock`). It is resolved in **library mode**:

- functions may have no body;
- the built-in functions are not in scope, since this is where they come from
  (the types are).

A unit test asserts zero diagnostics and the exact list of 26 names. Nothing
panics if the file were broken: whatever parsed is used.

### Names

`prelude::functions()` is the library's function names in source order, then
`SPECIAL` (`len`, `transpose`, `reshape`, `zeros`, `ones`, `expand`,
`maximum`, `minimum`, `parameters`, `print`). That is also the order for "did
you mean". Every existing suggestion test passed unchanged.

### `where` bounds

- **Parser.** After the return type, `where` (a contextual keyword) starts a
  list of `IDENT ":" ("float" | "int" | "number")`. An unknown bound name is
  `UnknownBound`, with the three listed. After any error the parser skips to
  the body's `{` or the `;`, so the function survives.
- **Resolver.** `resolve_bounds` runs after the signature's types. Each bound
  must name one of the function's dtype variables, once (`BadBound`
  otherwise, with "did you mean" among them). Naming it records a use, so the
  single-use guard counts it: `fn finite(x: tensor[E; ..S]) -> tensor[bool;
  ..S] where E: float` is fine.
- **Checker.** `fn_sig` records each bound. `Infer::bound_param` tells the
  inference what each function-own dtype variable is known to be; a call's
  renamed variable gets the bound's kind.

### Inference kinds (`infer.rs`)

| Kind | From | May become | Default |
|------|------|------------|---------|
| `Number` | an integer literal, a size, `where E: number` | any number type | `i64` |
| `Float` | a float literal, `where E: float` | a float type | `f32` |
| `Int` | `where E: int`, a `for` variable | an integer type | `i64` |
| `Any` | an unbounded dtype variable | anything | unknown |

Today's 2b `Int` ("any number") is renamed `Number`; the new `Int` is
integer-only.

### Library templates (`efe_check/src/library.rs`)

A checker over the library's own resolution turns each signature into types
once (`LazyLock`). Then:

- every variable id gets `LIBRARY_BIT` (the top bit) set, so it can never
  equal an id of a user's file;
- the template lists its own variables (sort and bound), so a call never looks
  a library id up in the user's tables.

`call_template` renames every listed variable for the call, then goes through
`call_sig`, the same pairing, binding and finishing as a user function. The
tests' invariant checker asserts that no type in the output names an id
outside the file's own table.

### Bounds inside generic bodies

`E` reaches a body as `Dt::Param`. Two places enforce its bound:

- **Unification.** A literal (or a bounded callee's variable) may become `E`
  only within `E`'s bound (section 4). That covers `x * 0.5`, `relu(x)` and
  every library call.
- **Operators and integer uses.** `x + x` unifies `E` with itself, which
  needs no variable. So every numeric operator (`+ - * / % ** .*`, ordering
  comparisons, `@`, prefix `-`, `maximum`, `minimum`) also checks that `E`'s
  bound guarantees a number (`lacks_kind`). An index, a range bound, a size
  and an axis check for an integer, and `grad`'s loss for a float. No bound
  gives `bool`, so `&&`, `||`, `!` and conditions reject `E`.

Element types are compared first, so `x * 0.5` with an unbounded `E` names
the bound it needs (`float`) rather than `number`.

### Undetermined element types

A callee's dtype variable that no argument determined (every argument it
appears in is untyped) becomes unknown in the result, not its default.
Without this, `relu(x)` with an untyped `x` would have been `tensor[f32; ..]`.
The same holds when only a literal determined it beside an untyped
argument: in `clip(g, 1.0)` with an untyped `g`, the `1.0` would otherwise
make the result `f32`, though `g` might be `bf16`. Both rules apply to user
functions too.

### The built-in dispatcher (`builtins.rs`)

`call_builtin` runs after the arguments are typed (on the heap stack, so no
recursion):

- a name in `SPECIAL` goes to its rule;
- `sum`, `mean`, `max`, `min`, `norm` and `softmax` called with `axis:` go to
  the axis rule, which checks the element type against the library
  signature's bound;
- every other name is a library template.

The rules are listed in the README's "Built-ins" section. Sizes passed as
arguments (`reshape(x, B * T, D)`, `zeros(B, T)`) use the value a size or a
literal carries; axes must have a known value, with constants folded.

### Hints

- A literal meeting an unbounded `E`, or a bounded built-in called on one:
  "`E` may be any element type; bound it in the signature: `where E: float`".
- A known type a bounded parameter doesn't take: "`exp` needs a float
  element type for `x`, but this is `i64`", with "convert, as in `f32(i)`".
  The axis rule uses the same wording.
- `E` used where its bound doesn't reach: "`+` needs a numeric element type,
  but `E` isn't bound to one", with "bound it in the signature:
  `where E: number`".
- A shape mismatch caused by a size of 1: "stretch it explicitly:
  `expand(a, B, T, D)`", when the other side's shape is fully known.
- A `bool` operand: convert to the other side's type (`bf16(self.keep)`), not
  always `f32`.

### The sample

- The helpers take the embedding table, held by a new `Embedding` layer with
  `param table: tensor[bf16; V, D]` and a vocabulary constant `V`.
- `struct Batch[B, N]` holds `tokens` and `targets`. `load(step)` builds one
  from `batch(…)` by slicing: `all[.., ..T]` and `all[.., 1..T + 1]`, both of
  size `T` by polynomial arithmetic.
- `clip` is generic: `fn clip(g: tensor[E; ..S], max_norm: E) -> tensor[E;
  ..S] where E: float`.
- `finite_share(x: tensor[f32])` keeps a rank-less tensor type in the sample,
  which the parser's every-construct test requires.

## 4. Mathematical / Statistical Details

### Kinds as sets of types

Write `⟦k⟧` for the element types a kind allows:
`⟦Number⟧ = ints ∪ floats`, `⟦Float⟧ = floats`, `⟦Int⟧ = ints`,
`⟦Any⟧ = all`.

- **Meet** (joining two open variables) is set intersection, when one of
  the four kinds names it: `meet(a, b) = k` with `⟦k⟧ = ⟦a⟧ ∩ ⟦b⟧`. So
  `meet(Number, Float) = Float`, `meet(Any, k) = k`, and
  `meet(Float, Int)` is empty: a clash.
- **Admits** (a variable becoming a known type `e`): `e ∈ ⟦k⟧`.
- **Within** (a variable of kind `v` becoming the function's own `E`, whose
  bound gives kind `p`): allowed iff `⟦p⟧ ⊆ ⟦v⟧`. `E` is one fixed but unknown
  type of `⟦p⟧`, so the variable must accept all of them. An unbounded `E` has
  `p = Any`, and only an `Any` variable takes it: `x * 0.5` (a `Float`
  variable) fails.
- **Guarantees** (an operator's own need): `E` is a number, a float or an
  integer exactly when `⟦p⟧ ⊆ ⟦Number⟧`, `⟦Float⟧` or `⟦Int⟧`. `x + x`
  involves no variable, so this is the check that rejects it for an
  unbounded `E` (`⟦Any⟧` includes `bool`).

### Axes

For a tensor of rank `r`, an axis `k` is valid iff `−r ≤ k < r`, and its
index is `k` if `k ≥ 0`, else `r + k`. A reduction removes that index; softmax
keeps the shape.

### `reshape`

With old sizes `d₁ … dₘ` and new sizes `e₁ … eₙ`, both fully known, the call
is valid iff `Π dᵢ ≡ Π eⱼ` as polynomials (with constants' values
substituted, as in every size comparison). `[B, T, D] → [B * T, D]` passes;
`→ [B * T, 2 * D]` fails with `B * D * T ≠ 2 * B * D * T` (the normal form
orders atoms by name).

### `expand`

With `x`'s sizes `d₁ … dₘ` and the target `e₁ … eₙ`: valid iff `m ≤ n` and,
aligned from the end, each `dᵢ ≡ e_{n−m+i}` or `dᵢ = 1`.

## 5. Design Decisions

Decided with the owner:

1. **Bounds are a `where` clause** with `float`, `int` and `number`, usable in
   any function. A `where` mention counts as a use for the single-use guard
   (amending decision 31). Inside a generic body, `E` may only do what its
   bound allows.
2. **One axis rule, with a known value; `maximum`/`minimum`** for the
   elementwise pair, as in NumPy. Reductions and `softmax` are library
   signatures for the plain call.
3. **The helpers take the embedding table,** so widths and vocabularies are
   checked; the sample gains an `Embedding` layer and `V`. `batch(i)` stays
   opaque.
4. **Extras:** `expand(x, B, T, D)`, and the sample shows the 2a forms
   (dtype variables, rests, bounds, struct dimensions).
5. **Two choices announced with the plan:** `zeros`/`ones` adapt like `0.0`,
   and `parameters(…)` is `tensor[_]` until the language has lists.

Choices made while building. Before the commit the owner accepted 1, 2, 4
and 5. After the merge, the same day, the owner accepted the rest (3 and
6–10), so all ten are decided:

1. **`len` is an untyped integer** that adapts like a size (decision 36),
   not a fixed `i64`. So `1.0 / f32(len(x))` and `f32(len(x))` both work, and
   `len(x) * 0.5` does too.
2. **`transpose(x)` with one argument** swaps the last two dimensions, like
   `.T`.
3. **`maximum` and `minimum` are rules, not signatures,** so they broadcast
   like `+` (`maximum(x, 0.0)` works).
4. **An element type no argument determines is unknown** in the result, for
   library and user functions alike, and so is one only a literal determines
   beside an untyped argument.
5. **A `for` variable is integer-only** (`Int`), not "any number".
6. **`Item` grows from 224 to 248 bytes** for a function's bounds. Items are
   not on any recursion path.
7. **The library sees no built-in functions,** only types: its signatures
   don't call anything.
8. **The suggestion order of built-ins** follows the library file, then
   `SPECIAL`.
9. **The sample:** `struct Batch[B, N]` with `tokens` and `targets`, built by
   `load(step)` from `batch(…)`; `finite_share` keeps a rank-less type in it.
10. **Bounds apply to functions only,** not to layer or struct variables
    (consistent with decision 33).

Implementation choices:

- **Templates with a high bit, not a shared id space.** Resolving the library
  into the user's table would mix spans from two sources. The high bit, the
  template's own variable list, and an invariant check keep the two apart.
- **The axis rule reads the bound from the library signature,** so a
  reduction's element-type rule lives in one place.

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --no-deps
cargo run --bin efe -- check examples/tiny_transformer.efe
```

Results on 2026-12-16 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Checks.** Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`) all
  pass.
- **Tests:** 466 in the workspace, up from 439.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 132 | none |
  | parser | 133 | 131 | two `where` tests |
  | resolver | 96 | 92 | three bound tests, one library unit test |
  | checker | 88 | 67 | 18 library tests, a mutation test, a stack test, two unit tests; one loose-built-ins test removed |
  | CLI | 17 | 17 | none |

- **The snapshot was predicted first.** Before regenerating
  `tiny_transformer.types`, I wrote down the expected type of each of its 29
  lines by hand. The result matched all 29. The 11 lines that were `unknown`
  are now typed (for example `scores: tensor[bf16; B, _, _]`,
  `logits: tensor[bf16; _, T, V]`, `loss: f32`), except `θ` and `∇θ`, which
  are `tensor[_]` by design.
- **Mutation tests on the sample.** Reverting the mask to `f32`, dropping
  `bf16(self.keep)`, or passing a transposed embedding table to `unembed` is
  now an error. Before the library, the first two were invisible.
- **Found in review, and fixed with tests:**
  - **Operators ignored bounds.** `fn add(x: tensor[E; N]) -> tensor[E; N]
    { x + x }` passed, and so did `add(b)` with a `bool` tensor, though
    `b + b` written directly is an error. The same hole was in prefix `-`,
    ordering comparisons, `@`, `maximum`, `&&`, `!`, conditions, indices and
    `grad`'s loss. Bounds now apply to all of them.
  - A literal beside an untyped argument decided the element type (above).
  - Two wordings for one error (a library call and the axis rule).
  - **Coverage.** A table test calls every built-in with no arguments, a
    `bool` tensor, a struct, five arguments and an `axis:`. None panics, and
    every invariant holds, including the one that no library id leaks.
- **Real output** for the body side of bounds:

  ```text
  error: `*` needs one element type on both sides, but these are `E` and `{float}`
   --> bounds.efe:2:5
    |
  2 |     x * 0.5
    |     ^^^^^^^
    = help: bound it in the signature: `where E: float`
  ```

- **Stack.** These are the smallest stacks that pass, by bisection with a
  temporary probe (not committed). Every 2b shape measured the same as before.
  New shapes, in KiB:

  | Shape | Debug | Release |
  |-------|------:|--------:|
  | 250 nested `relu(` | 968 | 456 |
  | 250 nested `maximum(a, ` | 968 | 456 |

  968 KiB is the parser's own worst case; release builds now peak at 456 KiB.
  `tests/stack.rs` runs both shapes on a 1 MiB thread.
- **Fuzz.** The checker's pools gained library calls, special rules, axes and
  a bounded generic function. The resolver's gained `where` snippets. The
  typed-expression fuzz still meets its targets: more than 5,000 of 6,000
  expressions reach the checker, and between a quarter and all of those are
  rejected.

**Not covered:**

- **One library.** There are no imports or user libraries, and library mode
  is only reachable through `resolve_library`.
- **No bounds on layers or structs.** Their dtype variables don't exist
  (decision 33).
- **`parameters` and `print` are loose.** `print` takes anything, and
  `parameters` returns `tensor[_]`.
- **The `expand` hint covers elementwise operators only.** Matmul's batch
  dimensions and `maximum` don't suggest it.
- **The stack figures are Windows measurements.** CI runs the stack tests on
  Linux and macOS as pass or fail.
- **No coverage-guided fuzzing, and no benchmarks.**

## 7. Related Docs

- `README.md`: "The prelude", "Type and shape checking" ("Rules" and
  "Built-ins"), "Grammar" ("Items"), "Testing", "Layout".
- `docs/implementations/2026-12-16-stage-2b-checker.md`: the checker this
  extends, and its stack discipline.
- `docs/implementations/2026-12-16-stage-2a-grammar.md`: body-less functions,
  dtype and rank variables, the guard.
- `memory/MEMORY.md`: decisions 22–30, the 2a, 2b and 2c answers.

# Stage 2b: the type and shape checker (`efe_check`)

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:**
  - New crate `crates/efe_check`.
  - `crates/efe_resolve`: two items made public (`LineIndex`, `closest`).
  - `crates/efe_cli`: runs the checker; two tests.
  - The sample program (six conversions) and the parser's snapshot.
  - README, this record, memory.

## 1. Problem / Motivation

The checker is the reason the language exists. A matmul whose inner sizes
don't match, such as `[B, T, D] @ [V, D]`, fails in PyTorch at run time,
sometimes hours into training. `efe check` should reject it as soon as the file
is written:

```text
error: matmul inner dimensions don't match
 --> model.efe:2:18
  |
2 |     let logits = h @ W_out;
  |                  ^^^^^^^^^ [B, T, D] @ [V, D]: D ≠ V
  = help: did you mean `h @ W_out.T`?
```

Stage 2a gave the grammar and the names this needs: dtype and rank variables,
size arithmetic, struct dimensions, conversions, sizes as values, and the
renderer label. Stage 2b is the checker itself. Stage 2c will add the library
that gives the built-ins real signatures.

## 2. What Changed

| File | Change |
|------|--------|
| `Cargo.toml` | Adds `crates/efe_check` to the workspace. |
| `crates/efe_check/Cargo.toml` | New crate; depends on the lexer, the parser and the resolver by path, and nothing else. |
| `crates/efe_check/src/lib.rs` | Public API: `check`, `CheckOutput` (`types`, `diagnostics`, `type_at`, `has_errors`), `type_text`; the rules in the crate docs, with the matmul example as a doctest. |
| `crates/efe_check/src/ty.rs` | The type model: `Ty`, `TensorTy` (boxed inside `Ty`), `Shape` (prefix, optional rest, suffix), `Dt`, `Rest`; how types print. |
| `crates/efe_check/src/dim.rs` | Sizes as polynomials in a normal form: `Poly`, `Dim`, `Atom`, checked arithmetic, substitution. |
| `crates/efe_check/src/infer.rs` | Element-type inference: a union-find over variables of kind Int (any number), Float or Any. |
| `crates/efe_check/src/error.rs` | `CheckError` (with a `label`), `CheckErrorKind` (16 kinds), `render_check_error`. |
| `crates/efe_check/src/checker.rs` | The walk: signatures, constants in dependency order, function bodies, statements, assignment, `for` ranges, constants used as sizes, written types, size comparison. |
| `crates/efe_check/src/expr.rs` | Expressions on a heap stack; names, literals, arrays, `if`; calls, pipes, methods, struct construction, conversions; binding a signature at a call; fields, `.T`, indexing. |
| `crates/efe_check/src/ops.rs` | Binary operators: element types, `*` against `.*`, broadcasting, matmul, comparisons, logic, and their hints. |
| `crates/efe_check/tests/check.rs` | 43 rule tests. |
| `crates/efe_check/tests/sample.rs` | The sample checks clean; the types of its `let`s and constants match a golden snapshot. |
| `crates/efe_check/tests/snapshots/tiny_transformer.types` | That snapshot. |
| `crates/efe_check/tests/stack.rs` | 9 stack tests on a 1 MiB thread. |
| `crates/efe_check/tests/fuzz.rs` | 3 fuzz tests, 16,000 inputs. |
| `crates/efe_check/tests/common/mod.rs` | Test helpers and the invariant checker. |
| `crates/efe_resolve/src/lines.rs`, `suggest.rs`, `lib.rs` | `LineIndex` and `closest` become public and are re-exported, so the checker reuses the resolver's positions and its "did you mean". |
| `crates/efe_cli/Cargo.toml`, `src/main.rs` | The CLI depends on the checker and runs it on every file that parsed and resolved cleanly; docs on what it covers, exit status, and stack. |
| `crates/efe_cli/tests/cli.rs` | The matmul example's exact output, and type checking waiting for a clean resolve. |
| `examples/tiny_transformer.efe` | Six changes the strict element-type rule needs (section 5). |
| `crates/efe_parser/tests/snapshots/tiny_transformer.sexpr` | Re-blessed: exactly those six changes. |
| `README.md` | The crate list, the `efe` command, a new "Type and shape checking" section, testing, layout. |
| `memory/MEMORY.md` | Stage 2b state, decisions, conventions. |

## 3. Implementation Approach

### The type model

- **`Ty`.** A tensor (`Tensor(Box<TensorTy>)`), a struct with its sizes
  (`Struct { def, dims }`), a layer (`Layer { def, own }`, where `own` is true
  for `self`), and `Str`, `Unit`, `Range`, `Never`. Two more are gradual:
  `Unknown` (not known yet, such as a built-in's result) and `Error` (already
  reported). Both fit anything, so one error doesn't cascade.
- **`TensorTy`.** An element type `Dt`, a `Shape`, and `value`: for an integer
  scalar whose value is known as a size (`4`, `D`, `T - 1`), that size. Slices
  use it: `x[.., ..T - 1]` has size `T - 1`.
- **A scalar is a tensor of rank 0** (the owner's 2b answer), so one library
  signature can cover scalars and tensors.
- **`Shape`.** `prefix`, an optional `rest`, and `suffix`. A shape with no rest
  has every dimension in `prefix`. A rest is a rank variable of the callee
  (`Param`), one renamed for a call (`Fresh`), or unknown (`tensor[f32]`, which
  fits any rank).
- **`Dt`.** `Known(ElemType)`, `Param(DefId)` (a dtype variable inside its own
  function), `Var(u32)` (an inference variable) or `Unknown`.

### The walk (`checker.rs`)

`run` works in four steps:

1. **Signatures.** Every function's, layer member's and struct field's types.
   A size that no parameter names on its own is reported here: "`N` can't be
   inferred from the parameters" (`CannotInfer`).
2. **Constants,** in dependency order (Kahn's algorithm over the constants
   each value names). A constant on a cycle is a `ConstCycle` error, and is
   still typed. A constant's integer value, when known, goes into
   `const_values` for size comparison. After this step, every constant used
   as a size is checked to be an integer (`sizes_from_constants`): signatures
   are read before constants are typed, so it can't happen earlier.
3. **Bodies,** of functions and layer methods.
4. **Settling.** Every type in the table gets its open element types
   defaulted (`i64` for Int, `f32` for Float), and the table is sorted and
   deduplicated.

### Expressions on a heap stack (`expr.rs`)

- **The evaluator.** `expr` keeps two heap stacks. `tasks` holds
  `(node, apply)` pairs, and `values` holds the types computed so far.
  - **Visiting a node** pushes the node back, marked "apply", then pushes its
    operands last-first. So they are typed in source order, and their types
    land on `values` in that order.
  - **Applying a node** pops its operands' types and calls the rule for that
    node (`apply_node`).
- **What runs on it.** Binary operators, pipes, calls (the arguments, and a
  method's base), ranges, fields, parentheses, prefix operators and `grad`.
- **What still recurses.** Only what has a bracket or block of its own:
  indices, array items, and the bodies of `if` and blocks. The parser's
  nesting limit bounds those.
- **Why.** The first version recursed through calls and needed 2,182 KiB of
  stack in a debug build for 100 calls holding a precedence ladder (section
  6). That is over the 1 MiB the stack tests allow.
- **Small frames on the recursion path.** The functions that stay on the stack
  during recursion are thin dispatchers. The heavy work runs in
  `#[inline(never)]` helpers after the recursion returns, for example
  `index` → `index_apply`, `stmt` → `bind_let`, and `for` → `loop_var`.
  `TensorTy` is boxed, so a `Ty` is small wherever it sits in a frame.

### Calls

A call of a function, or a layer method, goes through `call_typed`:

1. **Rename** the callee's dimension, rank and dtype variables to fresh ones
   for this call (`Subst`). A layer method called from outside the layer also
   turns the layer's own sizes into unknowns. Inside the layer (`self`), they
   stay fixed.
2. **Pair** the arguments with the parameters, by position and then by label
   (`pair_args`). Too many, a repeated one, an unknown label (with "did you
   mean") and missing ones are reported. After an unknown label, missing
   arguments aren't reported too: one mistake, one error.
3. **Bind** in two passes (`bind_args`). Pass 1 binds each fresh variable
   that a parameter's type names on its own: a plain size, a rest or a dtype.
   Pass 2 checks every argument against its parameter, with those bindings in
   place. So `f(x: tensor[f32; 2 * N], y: tensor[f32; N])` checks `x` against
   `2 * N` after `y` has bound `N`.
4. **Finish** the return type: each fresh variable becomes what it was bound to,
   or unknown.

Other calls:

- **Structs** are built with named arguments (`construct`). The struct's
  dimensions are fresh variables, bound from the fields, so
  `Batch(x: x, y: y)` is a `Batch[B, T]`.
- **Conversions** (`f32(x)`, or a dtype variable `E(x)`) keep the shape, change
  the element type, and keep a known integer value only when converting to an
  integer.
- **Built-ins** are checked loosely until Stage 2c: their arguments are typed,
  and their result is `Unknown`.
- **Building a layer** (`Attention()`) is `Unsupported`.
- **A pipe** `x |> f(a)` is `f(x, a)`, and `x |> f` is `f(x)` (the owner's 2b
  answer).

### Operators (`ops.rs`)

- **Element types.** Both sides' element types are unified (section 4). A clash
  is a `DtypeMismatch`, with a conversion hint that names the side to convert,
  as in `bf16(y)` or `f32(step)`.
- **`*`** needs a scalar on one side (`NeedsScalar`). Its hint points to `.*`
  and `@`.
- **Elementwise shapes** follow the trailing-dims rule (section 4). A mismatch
  is labelled after the carets, as in `[B, 1, D] + [B, T, D]: 1 ≠ T`.
- **Matmul** checks the inner sizes, then combines the batch dimensions with
  the same trailing-dims rule. When the right side's last size is the one
  that fits, the hint is `did you mean `h @ W_out.T`?`.
- **Comparisons** give `bool` with the combined shape. `&&` and `||` need
  `bool`.

### Statements

- **`let`.** An annotated `let` checks its value against the annotation.
  Either way the bound type is settled (defaulted) where it is bound, so a
  local `let k = 3;` is an `i64` for every later use.
- **Assignment.** The target's root must be a `let mut` local (`NotMutable`
  otherwise, with a hint per kind of root: parameter, constant, loop variable,
  `self`). The value must fit the target's type.
- **`return` and a body's last expression** must fit the declared return
  type. A function without `->` returns nothing.
- **`for`** runs over an integer range. `loop_range` types the bounds, then
  `loop_var` unifies their element types with one fresh integer variable and
  settles it. So the variable is `i32` in `0..n` with `n: i32`, and `i64` when
  the bounds are literals. Bounds of two different integer types are an
  error.
- **Conditions** (`if`, `while`) must be `bool` scalars.
- **An `if` without `else` has no value** (decided with the owner). The field
  `discard_at` holds the span of the expression about to be typed in
  statement position. A statement sets it, and so does the last expression of
  a loop body or of a function body without `->`. An `if` or block in that
  position passes it on to its own last expression (and an `if` to its
  `else`). `take_discard` compares by span and clears it, so a stale mark
  never matches. Anywhere else, an `if` without `else` whose block ends in a
  value is one `Mismatch` error at the `if`, and its type is `Error`, so
  nothing cascades.

## 4. Mathematical / Statistical Details

### Sizes: polynomials in normal form

- **What a size is.** Either `Unknown` (`_`) or a polynomial `p` with integer
  coefficients over atoms. An atom is a declared size (a dimension variable or
  a constant, `Name(def)`), or a callee's size renamed for one call
  (`Fresh(k)`).
- **The normal form.** `p = Σᵢ cᵢ · mᵢ`, where each monomial `mᵢ` is a sorted
  multiset of atoms (empty for the constant term), each `cᵢ ≠ 0`, the terms are
  sorted by monomial, and there is at most one term per monomial. So equality
  of polynomials is equality of term lists: `B·T = T·B`, and `D + D = 2·D`.
- **Arithmetic.**
  - Sum: merge the two term lists, adding coefficients and dropping zeros.
  - Product: multiply every pair of terms (concatenate and sort the
    monomials, multiply the coefficients), then normalize.
  - Coefficients are `i64` with checked arithmetic, so an overflow is an error.
  - A result with more than 64 terms is `TooComplex`. Either error is
    reported once (`DimTooComplex`), and the size becomes unknown.

### Comparing sizes (`dim_eq`)

For sizes `a` and `b`:

1. If either is `Unknown`, they are equal (gradual).
2. If their polynomials are equal, they are equal: `4·D = 4·D`.
3. If either still holds a `Fresh` atom (a call's size not bound yet), they
   are equal. Binding decides it later.
4. Otherwise, substitute every constant `c` with a known value `v(c)` in both,
   and compare again: with `D = 512`, `4·D = 2048`.

Messages print the sizes as written, so the names are kept.

### Element types: union-find with kinds

- **Variables.** Each variable has a kind: `Int` (an integer literal or a
  size, which can become any number type), `Float` (a float literal), or `Any`
  (a callee's dtype variable).
- **Unifying two variables** merges them, and the merged kind is their meet:
  Float wins over Int, and Int wins over Any.
- **Unifying a variable with a known type `e`** binds it if the kind admits
  `e`:
  - Int admits every number type.
  - Float admits only float types.
  - Any admits everything.
- **Unifying two known types** fails unless they are equal. `Unknown` unifies
  with anything.
- **Defaults.** An open variable defaults to `i64` (Int), `f32` (Float) or
  `Unknown` (Any). `default_dt` commits the default, so every use of that
  variable sees it.
- **Why integers and floats never mix.** A float literal is a Float variable,
  which doesn't admit `i64`. An integer-typed operand is `Known(i64)`, which
  doesn't admit a float. So `0.001 * step` with `step: i64` fails.

### Broadcasting: trailing dims, exact

For elementwise `a op b`, with shapes of known rank `r_a ≤ r_b`:

- the result is `b`'s shape;
- it is valid when `a[i] ≡ b[r_b − r_a + i]` for every `i < r_a`, where `≡`
  is `dim_eq`.

An unknown size in `b` takes the matching size of `a`. A scalar (`r_a = 0`)
always fits. When a shape has a rest (an unknown or variable number of
dimensions), the sizes known at its end are still compared, and the result
keeps the shape that has the rest; two different rests give a shape of
unknown rank.

### Matmul

For `a @ b`:

- **Inner sizes.** `k_a` is `a`'s last size. `k_b` is `b`'s second to last
  size, or its only one when `b` has rank 1. They must satisfy `k_a ≡ k_b`.
- **Result shape.**
  - (1, 1): a scalar.
  - (1, r): `b`'s shape without its second to last size.
  - (r, 1): `a`'s shape without its last size.
  - Otherwise, `broadcast(a[..r_a−2], b[..r_b−2]) ++ [a[r_a−2], b[r_b−1]]`.

### Slices

`x[lo..hi]` on a dimension of size `d` has size `hi − lo`. A missing `lo` is
0, and a missing `hi` is `d`. If either bound isn't known as a size, the
result is unknown. An integer index drops the dimension.

## 5. Design Decisions

Decided with the owner, before 2b:

1. **Decisions 22–28** (memory): the ones this stage implements.
   - 22: strict element types; scalars adapt within their kind; `f32(x)`
     converts.
   - 23: trailing dims, exact.
   - 24: unknowns match anything.
   - 26: size arithmetic, compared in a normal form.
   - 27: struct dimensions.
   - 28: `*` needs a scalar side.
2. **The 2b answers:**
   - A size read as a number is untyped, like a literal.
   - A scalar is a rank-0 tensor.
   - `x |> f(a, b)` is `f(x, a, b)`.
   - `/` on integers truncates.

Decided with the owner when 2b was reviewed, before the commit:

3. **Four of the choices below are accepted:** 1 (typed scalars share an
   element type), 5 (only `let mut` roots are assigned), 9 (top-level
   constants stay untyped, with the two sample lines that differ from the
   preview), and 11 (a `for` variable takes its bounds' type).
4. **An `if` without `else` is an error only where its value is used.** As a
   statement its value is dropped. Rust's stricter rule (a statement `if`
   whose block ends in a value needs `;`) and leaving it allowed were the
   alternatives.

Choices made while building. 1, 5, 9 and 11 were accepted before the commit
(above). On 2026-12-16, after Stage 2c merged, the owner accepted the rest
(2–4, 6–8, 10 and 12–14), so all fourteen are decided:

1. **Two typed scalars must share one element type.** Only literals, sizes and
   untyped constants adapt.
2. **`/`, `%` and `**` are elementwise** like `+`. Only `*` needs a scalar
   side.
3. **`.T` swaps the last two dimensions,** and needs rank 2 or more.
4. **A plain `Batch`,** with no dimensions written, has fresh, unrelated
   sizes for each value.
5. **Only `let mut` roots can be assigned:** `x = …`, `x.f = …` and `x[i] = …`
   with `x` a `let mut` local. A parameter, a constant, a loop variable and
   `self` can't be.
6. **Building a layer is "not supported yet".** Layers come in as parameters.
7. **A size has at most 64 terms.**
8. **"`N` can't be inferred" is reported once, at the signature,** not at each
   call.
9. **Top-level constants without an annotation stay untyped,** as in Go:
   `let D = 512;` adapts to each use. A local `let k = 3;` is an `i64`. That is
   why the sample's `WARMUP` needs no conversion.
10. **Constants compare by value, and messages keep their names.**
11. **A `for` variable has the bounds' integer type** (`i32` in `0..n` with
    `n: i32`), or `i64` for literal bounds, as in Rust and Go 1.22's
    range-over-int.
12. **A constant used as a size must be an integer.** The error is reported
    at each use.
13. **The sample's six changes** differ from the preview approved in the
    element-type question in two places: `BASE_LR * f32(step + 1) / WARMUP` and
    `(WARMUP / f32(step)) ** 0.5`. `WARMUP` is an untyped constant (choice 9),
    so it needs no `f32(…)`.
14. **`LineIndex` and `closest` are now public in `efe_resolve`.** The plan
    named only one of them.

Implementation choices:

- **A heap-stack evaluator instead of recursion** (section 3): the only way to
  keep calls, the most common nesting in real code, inside the 1 MiB budget
  in a debug build.
- **Boxing `TensorTy`.** It shrinks every `Ty` in a frame. It cost no test
  churn, because every construction goes through `Ty::from_tensor` or
  `Ty::tensor`.
- **Errors are built as text when found.** Types are printed then, with the
  inference state of that moment, so messages don't depend on later
  unification.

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
- **Tests:** 439 in the workspace, up from 370.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 132 | none |
  | parser | 131 | 131 | none (the snapshot is re-blessed) |
  | resolver | 92 | 92 | none |
  | checker | 67 | — | 8 unit, 44 rules, 2 sample, 9 stack, 3 fuzz, 1 doctest |
  | CLI | 17 | 15 | the matmul output, type checking after a clean resolve |

- **The sample** checks clean. Its parser snapshot's diff is exactly the six
  changes.
  - **Flagged.** The checker reported four of them before they were made:
    `d_head ** 0.5` (an integer with a float), the two learning-rate lines
    (the same), and `step % 8_i32` (`i64` with `i32`).
  - **Not flagged.** The mask's `bf16` and `bf16(self.keep)` mix element types
    with values that come from built-ins (`transpose`, `gelu`). Those values
    are unknown until 2c, so the checker can't confirm those two changes yet.
  - **Unknowns.** 11 of the 27 values in the type snapshot are `unknown`: each
    one touches a built-in.
- **The invariant checker** runs on every test input and every fuzz input. Its
  "no variable left" check is structural: it looks for `Dt::Var`,
  `Atom::Fresh` and `Rest::Fresh` in every type. A first version searched
  printed types for `{integer}`, which the printer never produces, so it could
  not fail. With the final settling step disabled, the new check fails 22 of
  the rule tests.
- **Found in review, and fixed with a test each:**
  - A `for` variable was one open element type shared by every use. `y * i`
    with `y: f32` silently made `i` a float, and `x[i]` then failed as "not an
    integer".
  - A float or `bool` constant was accepted as a size.
- **Stack use.** These are the smallest stacks that pass, found by bisection
  in 8 KiB steps with a temporary probe (not committed). The probe parses,
  resolves and (in the second figure) checks one input.

  | Shape (deepest that parses cleanly) | Parse + resolve, debug | + check, first version | + check, final, debug | + check, final, release |
  |-------------------------------------|-----------------------:|-----------------------:|----------------------:|------------------------:|
  | 1000-term chain | 200 | 200 | 200 | 136 |
  | 760-term chain in 250 nested `if` | 456 | 1094 | 584 | 328 |
  | 250 nested parentheses | 520 | 520 | 520 | 328 |
  | 250 nested blocks | 328 | 520 | 328 | 328 |
  | 100 calls holding a precedence ladder | 392 | 2182 | 392 | 392 |
  | 127 calls holding a precedence ladder | 520 | — | 520 | 456 |
  | 250 nested calls | 968 | — | 968 | 456 |
  | 250 pipes into calls | 968 | — | 968 | 456 |
  | 250 nested indices | 840 | — | 840 | 520 |
  | 250 nested arrays | 712 | — | 712 | 392 |
  | 250 nested `if` values | 456 | — | 456 | 328 |
  | 250 nested `grad` | 904 | — | 904 | 456 |

  All figures are KiB. Windows rounds a thread's stack to 64 KiB, so they move
  in 64 KiB steps. 127 rungs is the longest ladder that parses (128 passes the
  parser's total depth limit). Along the way:
  - A heap stack for operators only took the 100-rung ladder to 1,670 KiB.
  - Thinning the recursion path took it to 1,606 KiB.
  - Boxing `TensorTy` took it to 968 KiB, but 250 pipes into calls still
    needed 1,480 KiB.
  - Moving calls onto the heap stack settled every shape at or below the
    parser's own worst case, 968 KiB.
  - Re-measuring after the review fixes caught a 64 KiB regression on the
    chain inside nested `if` statements (520 to 584 KiB): the `for` variable's
    map insert had been inlined into `stmt`. Moved into a helper, it was back
    to 520.
  - The `if`-without-`else` rule then took it to 648, and nested `if` values
    from 456 to 520. Moving the span comparison out of line
    (`take_discard`) and typing a block's last expression without a closure
    brought them to 584 and 456, and nested blocks from 392 down to 328. The
    table shows this final tree.

  `tests/stack.rs` runs each of these on a 1 MiB thread.

**Not covered:**

- **Built-ins are unchecked.** Their results are unknown until the 2c library
  gives them signatures. So anything that passes through `softmax`,
  `transpose` and the like is unchecked downstream.
- **No size-1 stretching, no `expand`.** `expand` is not in the prelude yet.
- **The stack figures are Windows measurements.** CI runs the stack tests on
  Linux and macOS as pass or fail. The checker's stack test has the same
  headroom as the parser's, about 56 KiB in a debug build.
- **No coverage-guided fuzzing, and no benchmarks.**

## 7. Related Docs

- `README.md`: "Type and shape checking", "The `efe` command", "Testing",
  "Layout".
- `docs/implementations/2026-12-16-stage-2a-grammar.md`: the grammar, names and
  renderer label this builds on.
- `docs/implementations/2026-12-15-parser-v1.md`: the parser's depth limits,
  which bound the checker's recursion.
- `memory/MEMORY.md`: decisions 22–30, the Stage 2a and 2b answers.

# Stage 2d: the training model, and four review fixes

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:**
  - `crates/efe_parser`: member initializers.
  - `crates/efe_resolve`: initializers' scope; the `_` guard exemption and
    the missing-body hint (review fixes).
  - `crates/efe_check`: building layers, the `param` rule, layer cycles,
    layer gradients and arithmetic, `norm` of a layer, `normal` and
    `uniform`; constant values in labels and the wider `expand` hint (review
    fixes).
  - The sample program and the snapshots.
  - README, this record, memory.

## 1. Problem / Motivation

Through Stage 2c a training step couldn't be written in the language:

- **Layers couldn't be built.** `Attention()` was "not supported yet"
  (accepted as a 2b choice in decision 48), so layers only arrived as
  parameters, and nothing said what a parameter starts as.
- **Gradients didn't fit layers.** `grad(loss, wrt: m)` already returned the
  layer's type, but nothing could be done with it: `lr * g` was "`*` doesn't
  apply to `Model`". The sample worked around it with `parameters(…)`, a
  `tensor[_]` list, and a per-tensor `θ[i] = θ[i] - …` loop, so the update was
  unchecked.
- **Gaps found probing:** a layer could contain itself (`layer A { param a:
  A; }`) or two layers each other, silently, and `grad` accepted a struct or
  an integer tensor as `wrt:`.

The owner asked for layer construction with parameter initializers, `grad`
returning a layer-shaped gradient, and `model - lr * g`, plus four small
fixes from an earlier review.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_parser/src/ast.rs` | `MemberKind::Param` and `Buffer` gain `init: Option<Expr>`. |
| `crates/efe_parser/src/parser/items.rs` | `param W: T = expr;` and the same for buffers; grammar comment. |
| `crates/efe_parser/src/sexpr.rs` | Prints `(param W: T = expr)`. |
| `crates/efe_parser/tests/{items,fuzz}.rs`, `tests/common/mod.rs` | An initializer test with recovery; fuzz snippets; initializers in the span walk. |
| `crates/efe_resolve/src/resolver.rs` | Resolves initializers after the layer's sizes, with their own hints for `self` and members; `single_use` exempts names starting with `_`; the missing-body hint says to add a body. |
| `crates/efe_resolve/src/prelude.rs` | `normal` and `uniform` are special built-ins. |
| `crates/efe_resolve/tests/{signatures,sample,fuzz}.rs`, `tests/common/mod.rs` | Three tests (the `_` exemption, the body hint, initializer scope); the sample test follows the new sample; initializers in the completeness walk. |
| `crates/efe_check/src/checker.rs` | `Member::Value` records the initializer and the name's span; the `param` rule (`trainable`); layer cycles (`layer_cycles`, `layer_edges`); initializers checked against their member (`initializers`). |
| `crates/efe_check/src/expr.rs` | `construct_layer` replaces the "not supported" error; `grad_target`; unary `-` on a layer. |
| `crates/efe_check/src/ops.rs` | `layer_arithmetic` and `layer_factor`; `Sides` (operand texts and trailing dims) for the `expand` hint; `dim_shown` for constant values in labels. |
| `crates/efe_check/src/builtins.rs` | `norm` of a layer; `normal` and `uniform` (`random_rule`); `maximum` passes its operands for the hint; labels use `dim_shown`. |
| `crates/efe_check/src/error.rs` | New `LayerCycle`. |
| `crates/efe_check/tests/layers.rs` | New: 15 tests. |
| `crates/efe_check/tests/{check,sample,fuzz}.rs` | The unsupported-layer test removed, a label updated; a fourth sample mutation; fuzz snippets with layers. |
| `examples/tiny_transformer.efe` | Initializers on every member; a `Model` layer holding the three; `future_mask` and `rope_frequencies` (for loops and index assignment); `clip_grad`; a `Step` struct; `train_step` returns `Step(model: model - lr * clip_grad(g, max_norm: 1.0), loss: loss)`; `train` builds the model with `Model()`. |
| `crates/{efe_parser,efe_check}/tests/snapshots/*` | Re-blessed. |
| `README.md` | Initializers and the `_` rule under name resolution; "Layers" under type checking; constant values in labels; the wider `expand` hint; `normal`, `uniform`, `norm(layer)`; the grammar; testing; layout. |
| `memory/MEMORY.md` | 2d state and decisions; decision 48's layer item superseded; decision 20 amended. |

## 3. Implementation Approach

### Initializers

- **Parser.** After a member's type, `= expr` before the `;`. A missing value
  is the usual "expected an expression" error with an `Error` node, and a
  missing `;` is reported at the line's end, so the next member still
  parses.
- **Resolver.** Initializers are resolved after every member type, so a
  layer's own sizes (declared by those types) can be read as values:
  `param W: tensor[f32; K, K] = normal(K, K)`. While one is resolved,
  `in_initializer` is set: there is no `self` ("`self` isn't available in an
  initializer") and a bare member name gets "an initializer can't read other
  members", instead of the method-oriented hints.
- **Checker.** `initializers` checks each against its member's type with
  `expect`, in the layer's context, where its sizes are fixed atoms, as in
  its methods.

### Building a layer (`construct_layer`)

- Members are given by name. Positional arguments, unknown names (with "did
  you mean"), method names and repeats are errors; the result is still the
  layer, so one mistake doesn't cascade.
- Every member without an initializer must be given; one error lists them
  all.
- The layer's own sizes are renamed fresh for the call, and the given members
  go through `bind_args`, the same binding as a call. So `Aff(W: w, b: b)`
  with `W: [I, O]` and `b: [O]` checks that `w` and `b` agree on `O`.
- The result is `Ty::Layer { def, own: false }`: from outside, a layer's
  sizes stay unknown, as the owner chose.

### Members, the `param` rule and cycles

- `Member::Value` now records whether the member has an initializer and its
  name's span.
- **`trainable`.** A `param` must be a float tensor or a layer (or unknown);
  anything else is an error whose hint rewrites it as a `buffer`.
- **`layer_cycles`.** After every layer is collected, a depth-first search
  with an explicit stack walks layer-typed members from each layer. On
  reaching the start, it reports the path, once per cycle: "layer `P`
  contains itself, so it can never be built: `P.q` → `Q.p`". Every layer on
  a reported cycle is skipped as a later start.

### Gradients and arithmetic

- **`grad_target`.** `wrt:` must be a float tensor (a known float type, an
  open variable that isn't integer-only, `E` bounded to `float`, or unknown)
  or a layer; the result is its type.
- **`layer_arithmetic`**, reached from `binary` when either side is a layer:
  - `+` and `-` need two layers of one type (an unknown side is gradual);
  - `*` takes a layer and a float scalar in either order, `/` a layer by one
    on the right; `layer * layer` is the same "needs a scalar" error as for
    tensors;
  - everything else on a layer is an error that lists what a layer takes.
- **`layer_factor`.** The scalar must be a float: a known float, a literal or
  other open variable (made `Float`; an integer literal adapts, as in
  `2 * g`), `E` bounded to `float`, or unknown. It is not unified with any one
  member's type: each member adapts, as a typed scalar does with a tensor.
- **Unary `-`** of a layer is a layer.
- **`norm(layer)`** is an `f32`, checked before the library's `norm`
  signature.

### New built-ins

`normal(d1, …, dn, mean:, std:)` and `uniform(d1, …, dn, low:, high:)` take
sizes like `zeros`; the labels are optional float scalars, unified with the
result's element type, which adapts like `0.0`.

### The review fixes

1. **`_T`.** `single_use` (one predicate for functions, layers and struct
   dimensions) skips a name starting with `_`, so `_T` is a deliberate
   single-use name. Decision 20 is amended.
2. **The library hint.** The missing-body hint is now "add a body: `{ … }`".
3. **Constant values in messages.** `dim_shown` writes a size, plus ` (= n)`
   when constants in it fold to a number. Every `x ≠ y` label uses it:
   broadcast, matmul, `reshape` and `expand`.
4. **The `expand` hint.** `broadcast` takes `Sides`: each operand's text and
   the dimensions after the broadcast ones. A matmul passes its matrix
   dimensions, so the hint for a size-1 batch dimension is
   `expand(q, B, T, K)`; `maximum` and `minimum` pass their operands too.

## 4. Mathematical / Statistical Details

### Layer arithmetic as a vector space

A layer `L` with params `p₁ … pₙ` (each a float tensor, or a layer, which
unfolds the same way) is treated as the tuple `(p₁, …, pₙ)`:

- `a ± b = (aᵢ ± bᵢ)` for two values of `L`;
- `s · a = a · s = (s · aᵢ)` and `a / s = (aᵢ / s)` for a float scalar `s`;
- `−a = (−aᵢ)`.

Buffers are not coordinates: a gradient's buffers are zero, and a result
keeps its left layer operand's buffers (for `s · a`, `a`'s), so an update
`model − lr · g` keeps `model`'s.

### Global norm

`‖g‖ = √(Σᵢ ‖pᵢ‖²)` over every param, nested layers included: the norm the
sample's `clip_grad` scales by, `g · min(1, max_norm / ‖g‖)`.

### Cycles

The layer graph has an edge `A → B` for each member of `A` whose type is the
layer `B`. A layer can be built iff it lies on no cycle. The search from each
`A` is iterative, with a `seen` set, so it terminates on any graph and is
linear in its edges per start.

### Constant values in labels

For a size `p`, `dim_shown(p)` is `text(p)`, followed by ` (= n)` when
substituting every constant's value folds `p` to the number `n` and `p` is not
already a number.

## 5. Design Decisions

Decided with the owner:

1. **Initializers are `= expr` on the member,** for params and buffers. A
   member left out of a construction starts from its initializer, and one
   without an initializer must be given.
2. **Layer sizes stay implicit,** unknown from outside; construction and
   arithmetic are checked by layer type. Declared layer sizes (`layer
   Lin[I, O]`) are a later TODO.
3. **A gradient has the layer's own type,** with zero buffers; the
   arithmetic above, `norm` of a layer, and the `param` rule.
4. **The four review fixes,** as described in section 3.

Choices made while building. Before the commit the owner accepted 1, 4, 8
and 9. After it, the same day, the owner accepted the rest (2, 3, 5–7 and
10), so all ten are decided:

1. **Initializers can't read other members or `self`;** they can read the
   layer's own sizes, constants, items and built-ins.
2. **A member given twice** is the resolver's existing `DuplicateArgument`
   error; the checker's own check only matters for unresolved input.
3. **`layer + unknown` is the layer** (gradual), and `layer - x` with a known
   non-layer `x` is an error.
4. **A layer's scale factor isn't unified with any member's type;** an
   integer literal (`2 * g`) adapts to float.
5. **`normal` and `uniform` labels are optional** (`mean`/`std`,
   `low`/`high`), with no defaults written in the checker; they are untyped
   floats like `zeros`.
6. **A cycle is reported once,** at the member that closes it, with the whole
   path. Members of both kinds count, buffers too.
7. **The sample** gained `future_mask` and `rope_frequencies` (initializers
   computed with `for` loops and index assignment), `clip_grad`, `Step` and a
   `Model` layer; `θ` now names the rotary frequencies, keeping a non-ASCII
   name for the parser's boundary test. `parameters` and the generic `clip`
   stay but are no longer used by the training step.
8. **A layer result keeps its left layer operand's buffers** (`a + b` keeps
   `a`'s; `s * a` keeps `a`'s).
9. **The `_` exemption covers struct dimensions too** (`struct S[_N]`), since
   one predicate serves every scope.
10. **The `expand` hint appears only when every size in the call is known;**
    a `_` can't be written in it.

Implementation choices:

- **Construction reuses `bind_args`,** so member mismatches read like
  argument mismatches ("member `W` of `Lin` should be …").
- **`Sides` carries texts, not expressions,** so built-in rules (which only
  have argument spans) can give the same hint as operators.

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
- **Tests:** 484 in the workspace, up from 466.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 132 | none |
  | parser | 134 | 133 | an initializer test |
  | resolver | 99 | 96 | three |
  | checker | 102 | 88 | 15 layer tests; the unsupported-layer test removed |
  | CLI | 17 | 17 | none |

- **The snapshot was predicted first.** I wrote the expected type of all 33
  lines of `tiny_transformer.types` by hand before regenerating it; the
  result matched every line (after the one rename to `θ` the parser test
  required, applied to the prediction too). The update's `g: Model` and
  `s: Step` are among them.
- **Mutation tests on the sample** now include dropping the mask's
  initializer, which makes `Attention()` (inside `Model`'s initializer)
  "needs `causal_mask`, which has no initializer", and replacing the update's
  `lr` with the integer `step`, which is "a layer scales by a float, not
  `i64`".
- **Found in review, and fixed with tests:**
  - The `expand` hint suggested `expand(a, _, T, D)` when the target had an
    unknown size; it now appears only when every size is known.
  - The checker's completeness walk didn't visit initializers; it does now,
    so every initializer's type is in the table.
  - The typed-expression fuzz had no layer operand; it now has `l`, `-l`,
    `Lw()`, `norm(l)` and `grad(s, wrt: l)`, and still meets its reach and
    reject targets.
- **Real output** of the review fixes:

  ```text
  [4 * D] + [2047]: 4 * D (= 2048) ≠ 2047
  [B, T, D] @ [V, D]: D (= 512) ≠ V (= 1000)
  = help: a size of 1 doesn't stretch by itself; stretch it explicitly: `expand(q, B, T, K)`
  = help: add a body: `{ … }`
  ```

- **Stack.** Re-measured by bisection with the temporary probe: every shape
  is unchanged from Stage 2c, at most 968 KiB in a debug build (the parser's
  own worst case) and 456 KiB in release. Building layers, layer arithmetic
  and initializers are not on a recursion path.

**Not covered:**

- **Declared layer sizes.** A layer's sizes are unknown from outside, so
  `Lin(W: w)` binds them only within the call, and two `Lin`s of different
  sizes add without an error.
- **What `normal` and `uniform` default to** is a runtime matter; the checker
  only types them.
- **`grad`'s target is checked by type only:** `grad(loss, wrt: 2)` passes,
  though a literal has no gradient.
- **Constant values appear in `≠` labels only;** a whole-type mismatch still
  prints `tensor[f32; 4 * D]` without the value.
- **Cycles through structs aren't reported:** `struct S { s: S; }`, or a layer
  that holds a struct holding the layer.
- **The sample** no longer calls `parameters` or the generic `clip`; both
  stay, unused, as the parser's every-construct test keeps `..S` and `where`
  in it.
- **No runtime.** Nothing executes; the gradient's semantics are those
  documented here.
- **The stack figures are Windows measurements.**

## 7. Related Docs

- `README.md`: "Name resolution" (initializers, the guard), "Type and shape
  checking" ("Layers", "Built-ins"), "Grammar" ("Items").
- `docs/implementations/2026-12-16-stage-2c-library.md`: the library, bounds
  and built-in rules this extends.
- `docs/implementations/2026-12-16-stage-2b-checker.md`: the checker and its
  stack discipline.
- `memory/MEMORY.md`: decisions 48 onward.

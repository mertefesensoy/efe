# Stage 2a: grammar and names for signatures, shape arithmetic and struct dimensions

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:**
  - `crates/efe_lexer`: one additive renderer function.
  - `crates/efe_parser`: types, items, the AST, the S-expression printer, error
    kinds, tests.
  - `crates/efe_resolve`: signature variables, struct dimensions,
    conversions, dimensions as values, missing bodies, tests.
  - The sample program and its snapshot.
  - README, this record, memory.

## 1. Problem / Motivation

Stage 2 is type and shape checking. Before any code, the owner settled ten
questions, recorded as decisions 22–30 in `memory/MEMORY.md`. Several of them
need grammar and name rules that did not exist:

- **The built-ins become a library written in the language.**
  - `fn relu(x: tensor[E; ..S]) -> tensor[E; ..S];` needs a function without a
    body, dtype variables (`E`) and rank variables (`..S`).
  - Drafting every prelude signature on paper first showed what else the
    library needs:
    - `_` as "any element type";
    - a rest that is followed by sizes (`cross_entropy(logits: tensor[E; ..S, V],
      …)`);
    - a bare dtype variable as a scalar type (`norm(…) -> E`).
- **Dimension arithmetic in shapes:** `tensor[bf16; D, 4 * D]`. That was v2
  TODO 2.
- **Struct dimensions** (reopened Stage 1 choice #5):
  `struct Batch[B, T] { … }`, used as `Batch[B, T]`.
- **Dimensions readable as integers** (reopened Stage 1 choice #6): `zeros(B,
  T)`.
- **Conversions** by calling a dtype: `f32(x)`.
- **Shape errors with the shapes after the carets**, as in the owner's example.
  That needs a renderer label.

Stage 2a delivers all of that as grammar and name resolution, with no type
checking. Stage 2b adds the checker (`efe_check`), and Stage 2c the library and
its real signatures.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/render.rs` | New `render_labeled_report`: `render_report` with a label after the carets. Both now share one private body; existing output is unchanged. |
| `crates/efe_lexer/src/lib.rs` | Re-exports `render_labeled_report`. |
| `crates/efe_parser/src/ast.rs` | `FnDecl.body` is optional; `StructDecl.dims`; `TypeKind::Applied { name, args }`; the tensor element slot is `Elem` (`Known`, `Var`, `Any`); `DimKind::Rest` and `DimKind::Binary`; `DimOp`. `Dim` and `DimKind` lose `Copy`. |
| `crates/efe_parser/src/parser/types.rs` | Element-slot rules, rests, dimension arithmetic (a shunting-yard over two heap stacks), and struct dimension arguments, with their errors and recovery. |
| `crates/efe_parser/src/parser/items.rs` | `fn …;` without a body, and `struct Name[B, T]`. |
| `crates/efe_parser/src/error.rs` | `DimArithmetic` becomes `DimOperator`; new `UnknownInDimExpr`, `TwoRests`, `RestOutsideShape`. |
| `crates/efe_parser/src/sexpr.rs` | Prints the new forms: `(fn f (…) -> U)` without a block, `(struct S [B T] …)`, `(Batch B T)`, `(tensor E ..S (* 4 D))`, `(tensor _ ..)`. |
| `crates/efe_parser/src/lib.rs` | Re-exports `Elem` and `DimOp`; the size guard now allows `Type` 80, `Stmt` 200, `Item` 224 bytes. |
| `crates/efe_parser/tests/*` | New type and item tests, three stack-test shapes, fuzz snippets; the invariant walker covers the new nodes; the v2-TODO arithmetic test is replaced. |
| `crates/efe_parser/tests/snapshots/tiny_transformer.sexpr` | The MLP's shapes print `(* 4 D)`; the `H` constant is gone. |
| `crates/efe_resolve/src/lib.rs` | `DefKind::RankVar` and `DefKind::DtypeVar`; `Role` docs. |
| `crates/efe_resolve/src/error.rs` | New kinds `DimArity`, `ShadowsSignatureVariable`, `MissingBody`; `SingleUseDim` covers every signature variable. |
| `crates/efe_resolve/src/resolver.rs` | Signature variables of three kinds in one list per function, layer or struct. Also: the dtype pre-scan, struct dimensions and arity, conversions, dimensions as values, the shadowing rule, missing bodies, the guard for every kind, and an iterative walk over dimension arithmetic. |
| `crates/efe_resolve/tests/signatures.rs` | New: 28 tests for the Stage 2a names. |
| `crates/efe_resolve/tests/{resolve,stack,fuzz}.rs`, `tests/common/mod.rs` | Two tests flip on purpose; a deep-dimension stack test; fuzz snippets; the completeness walk covers every new name position. |
| `examples/tiny_transformer.efe` | The MLP writes `4 * D` in four shapes; the `H` constant and its comment are removed. |
| `README.md` | Name-resolution rules, grammar (items, types), S-expressions, sizes, depth limits, v2 TODO 2 marked done, the lexer API, testing, layout. |
| `docs/implementations/2026-12-15-dim-guard-and-ci.md` | The real first CI run. |
| `memory/MEMORY.md` | Stage 2a state, decisions, conventions. |

## 3. Implementation Approach

### The renderer label (`efe_lexer`)

- **How.** `render_report` and the new `render_labeled_report` call one private
  `render` that takes an optional label. With a label, the caret line becomes
  `{gutter} | {padding}{carets} {label}`.
- **Edge cases.**
  - An empty label is no label.
  - Line breaks inside a label print as spaces.
  - On a span that covers several lines, the carets cover only the first
    line, as before, and the label follows them there.
- **Unchanged output.** Existing output is byte-identical: every lexer test,
  and every test of a later stage that renders, passes unchanged.

### Parser

- **Element slot.** In `tensor[X; …]`:
  - a dtype or `bool` is `Elem::Known`;
  - `_` is `Elem::Any`;
  - a name whose first character is uppercase (`char::is_uppercase`, so `E` and
    `Σ` qualify) is `Elem::Var`.
  - A name that equals a real dtype ignoring case (`F32`, `BF16`, `Bool`) is an
    `UnknownDtype` error with "did you mean `f32`?", not a variable.
  - Any other unknown name is the old `UnknownDtype` error with the list of
    element types.
- **Rests.** `..S` or `..` is one item of a shape: `DimKind::Rest(Option<Ident>)`.
  It can sit anywhere in the shape. A second rest in one shape is `TwoRests`,
  and a rest among a struct's dimension arguments is `RestOutsideShape`.
- **Dimension arithmetic** is parsed without recursion, as a shunting-yard over
  two heap stacks:
  - **The stacks.** `operands` holds the dimensions built so far.
    `ops` holds operators waiting for their right operand, and open
    parentheses.
  - **The loop.** Each turn reads any number of `(`, one atom (a name, an
    integer or `_`), and any `)` that close our own parentheses. Then it reads
    an operator or stops.
  - **Reduction.** Before an operator is pushed, every pending operator that
    binds at least as tightly is reduced, so operators are left-associative,
    with `*` above `+` and `-`.
  - **Parentheses.** Each `(` is entered in the parser's `depth` (the nesting
    limit) and pushed on its open-delimiter stack, exactly as a bracket is.
  - **Depth.** Each reduction computes the new node's height and checks
    `depth + height` against `MAX_EXPR_DEPTH`.
  - **Why not recursion.** The first version recursed on binding power, four
    frames per parenthesis, and needed 1,032 KiB of stack in a debug build at
    the nesting limit. That is over the 1 MiB the stack tests allow. It also
    broke the parser's own rule, recorded in memory, that operators run on a
    heap stack. Section 6 has the measurements.
- **Spans.** Parentheses are not nodes. The dimension inside keeps its own span,
  so a name's span is just the name, which name resolution relies on. A
  `Binary` node's span runs from its left operand's first token (a `(` if it is
  parenthesized) to its right operand's last, so its source text is balanced:
  `(B + 1) * T`.
- **Errors.**
  - `/`, `%` and `**` are one `DimOperator` error, and the rest of the
    dimension is skipped. The check comes where the loop expects an operator,
    before the check for an open `(`, so `(D / 2)` reports the operator and
    not an unclosed parenthesis.
  - A leading `-` is the same kind, with "can't be negative".
  - `_` as an operand is `UnknownInDimExpr`.
  - When an error happens inside parentheses, `close_dim_parens` skips to each
    open `(`'s `)` and consumes it, so the closers don't cascade into errors of
    the enclosing list.
  - A shape with any error is one `Error` type, as before.
- **Items.**
  - A `fn` whose signature is followed by `;` has `body: None`. A missing body
    with no `;` keeps the old "a function body is a block" error.
  - `struct Name[B, T]` parses a list of names: `_` or a number is an error, and
    the fields survive.
- **Types.** `Name[dim, …]` after a type name is `TypeKind::Applied`.

### Name resolution

- **Signature variables.** Each function, layer and struct keeps one list of
  `SigVar { name, def, span, uses, kind }`, where `kind` is `Dim`, `Rank` or
  `Dtype`. That replaces Stage 1's dimension-only lists.
  - The lists are searched function first, then layer, then struct.
  - One namespace means `tensor[T; B, T]` is a wrong-kind error.
- **Dtype pre-scan.** Before a signature's types are resolved,
  `declare_dtype_vars` walks the element slots of every parameter type and the
  return type.
  - Each new capitalized name becomes a `DtypeVar` with zero uses.
  - Resolving the types then counts every occurrence, the declaring one
    included. So a bare `E` anywhere in the signature finds it, in any order.
  - A name that is already an item, a built-in, a parameter or another variable
    is not declared; resolving it reports the clash ("items win").
  - A bare unknown type (`x: Confg`) is never declared, so its "did you mean"
    hint survives.
- **Modes.** A dimension name is resolved in one of four modes.
  - **Function signature:** a new name declares a dimension, and `..S` a rank
    variable.
  - **Layer member types:** a new name declares a layer dimension. A rank
    variable is an error.
  - **Struct fields:** a name must be one of the struct's dimensions or a
    constant.
  - **Lookup,** in bodies and constants: the name must already exist.
  - Only a function's signature declares rank and dtype variables. Elsewhere
    they are errors whose hint says so, worded for "in a function body" or "not
    in a function" (the `in_fn` flag).
- **Arithmetic.** `resolve_dim` walks a dimension tree with a work list. Since
  operands are pushed right then left, names are taken left to right, so the
  first occurrence of a new name declares it, even inside `2 * N`.
- **Struct dimensions.**
  - **Declaration.** `visit_struct` declares each name of `[B, T]` as a
    `DimVar` owned by the struct. It records a use there, and the fields'
    shapes count further uses.
  - **Errors at the list.** A repeated name is a duplicate. A name that is
    already an item is an error ("`D` is already a constant"). A dimension
    with no use beyond its declaration is reported as not used by any field.
  - **Arity.** Pass 1 records each struct's dimension count, and
    `resolve_applied` checks the arguments against it.
  - **The name on an arity error.** With the wrong count, or on a struct
    without a list, a layer or a built-in type, the error sits at the name, and
    the name gets no use. A use and an error must never share a start.
- **Values.** A dimension variable in value position is a use with
  `Role::Value`: an integer known at run time. A rank variable there is a
  wrong-kind error, and a dtype variable gets the conversion hint.
- **Conversions.** In callee position (`f32(x)`, and the right side of `|>`), a
  built-in type or a dtype variable resolves with `Role::Value`. A local or an
  item of the same name still comes first. Anywhere else, a built-in type is
  "a built-in type, not a value" with the hint `f32(x)`.
- **Shadowing.** `report_shadowing` reports `ShadowsSignatureVariable` when a
  name belongs to a signature variable in scope. It runs for a `let`, a `for`
  variable, and a method's parameter named like one of its layer's
  dimensions (`fn g(self, K, …)` in a layer with `K`). The name is then bound
  anyway, so its own uses resolve to it.
  - **Element slots.** They look up signature variables before locals, as shapes
    do, so a local that took a variable's name doesn't cascade into a second
    error.
- **`E[N]`.** A dtype variable given dimensions is an arity error at the name,
  like `f32[N]`. It still counts as a use of `E`, so the guard stays quiet.
- **Missing bodies.** `visit_fn` resolves the signature as usual, then reports
  `MissingBody` at the function's name.
- **The guard** (`report_single_use`) runs for a function, a layer or a struct,
  once per variable kind.
  - **Pairing.** A pair forms only within one kind, and the candidates for "did
    you mean" are of the same kind. Constants also count for sizes.
  - **Wildcard hints.**
    - Dimensions: "use `_` for an unconstrained dimension".
    - Rank variables: "use `..` for any number of dimensions".
    - Dtype variables: "use `_` for any element type".
  - **Struct scope.** It reports "not used by any field of `Batch`", and does
    not pair.
  - **Inside arithmetic.** A dimension declared inside arithmetic (`2 * N`) gets
    "use `_` in place of the whole dimension (`_` can't be part of
    arithmetic)", since `2 * _` is itself an error. The work list carries an
    "inside" flag to each name for that.

## 4. Mathematical / Statistical Details

### Shunting-yard

- **Precedence.** `prec(+) = prec(-) = 1` and `prec(*) = 2`.
- **Reduction.** Reading operator `o`, while the top of `ops` is an operator
  `t` with `prec(t) ≥ prec(o)`, reduce `t`: pop `rhs`, then `lhs`, and push
  `lhs t rhs`. Then push `o`. Reducing on `≥` rather than `>` makes equal
  precedence left-associative: `B - T - 1` is `(B - T) - 1`.
- **Closing a parenthesis.** On `)`, reduce until the top is the matching
  `Open`, then pop it.
- **End of the dimension.** Reduce everything left. A remaining `Open` is an
  unclosed `(`.

### Height and depth

- **Height.** A node's height is `h(leaf) = 1` and
  `h(a op b) = max(h(a), h(b)) + 1`.
- **The limit.** A reduction is refused when
  `depth + h > MAX_EXPR_DEPTH (1024)`, where `depth` includes every open
  parenthesis. So the deepest tree any walker sees has height at most 1024,
  and parentheses nest at most 256 levels.
- **Walkers.** The S-expression printer and `Drop` recurse once per level. The
  resolver uses a work list.

### The guard

- **Rule.** Unchanged from the guard record, applied per kind `k`.
  - The single-use variables are `S_k = { v : kind(v) = k, uses(v) = 1 }`.
  - Pairs form within `S_k` only:
    `pair(a, b) ⇔ closest(a) = b ∨ closest(b) = a`.
  - `closest` ranges over variables of kind `k` (and constants when `k` is
    Dim).

### Where the normal form comes in

- **What 2b will do.** Decision 26 compares dimensions in a normal form
  (polynomials over names with integer coefficients), so `B * T = T * B` and
  `4 * D = 2048` when `D = 512`.
- **What 2a does.** That comparison is the checker's job in 2b. Stage 2a only
  parses and resolves the expressions, and folds nothing.

## 5. Design Decisions

Decided with the owner:

1. **Decisions 22–30** (memory): the ten Stage 2 answers. This stage implements
   the grammar and names of three of them, plus the renderer label:
   - 25, the built-ins as a library in the language;
   - 26, dimension arithmetic, `+ - *`;
   - 27, struct dimensions declared on the struct;
   - 29, the label after the carets (the additive lexer function).
2. **The guard covers dtype and rank variables everywhere,** the library
   included, with `_` and `..` as the wildcards.
3. **A local can't take a signature variable's name** (`let B = 3;` is an
   error). The same check now covers a method's parameter named like its
   layer's dimension, which would split value and shape the same way. The
   owner accepted that extension.
4. **The three pending choices of the guard-and-CI PR are accepted:**
   - the guard on layer dimensions;
   - one error per close pair;
   - the pinned 1.95.0 toolchain.
5. **Stage 2a started as planned,** grammar first, before the checker.

Choices made while building. Before the commit the owner accepted 4, 8 and 9
(and the parameter extension above). On 2026-12-16, after Stage 2c merged,
the owner accepted the rest (1–3 and 5–7), so all nine are decided:

1. **"Capitalized" is `char::is_uppercase` on the first character,** so `Σ` is a
   dtype variable and `θ` is not. A case-only spelling of a real dtype (`F32`)
   is an error, not a variable.
2. **One rest per shape, anywhere,** and an unnamed `..` as well as `..S`. A
   struct's dimension arguments take no rest.
3. **Arithmetic errors.**
   - `/`, `%`, `**` and a leading `-` are one error.
   - `_` can't be an operand.
   - Parentheses are not nodes, and a parent's span includes them.
4. **Rank and dtype variables are declared only in a function's signature,**
   not in a layer member or a struct field. A layer or struct generic over
   dtype or rank would be a new decision.
5. **Struct dimensions.**
   - A list name that is already an item is an error.
   - Each unused one is reported, with no pairing.
   - On an arity error the name, not the arguments, carries the error.
6. **Conversions accept every built-in type and every dtype variable** in
   callee position, `bool(x)` included. A local or item of the same name
   wins.
7. **Functions without a body parse anywhere** and are rejected by name
   resolution with `MissingBody`. The library gets its own entry point in 2c,
   which will accept them there.
8. **A new name first seen inside arithmetic declares the variable,** as in
   `fn f(x: tensor[f16; 2 * N])`. Decision 26 says only a plain name is bound at
   a call, so the 2b checker will report "`N` can't be inferred" when nothing
   else binds it. Resolution doesn't guess.
9. **The AST grows,** and the growth is accepted:
   - `Type` from 64 to 80 bytes, which takes `Stmt` from 184 to 200 and `Item`
     from 208 to 224.
   - Every parser stack shape measured the same as before (section 6).
   - The alternative was a slice-free `Elem::Var` (the name taken from the
     span) to keep `Type` at 64, at the cost of the zero-copy convention.

Implementation choices:

- **The dimension parser is iterative** (section 3). Recursion would have needed
  more than 1 MiB of stack in a debug build.
- **Dtype variables are declared in a pre-scan,** while dimensions and rank
  variables are declared on first sight. Only dtype variables can be referred
  to by a bare type name before their declaring occurrence; dimensions are
  never named outside a shape.

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run --bin efe -- check examples/tiny_transformer.efe
```

Results on 2026-12-16 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Checks.** Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`) all
  pass.
- **Tests:** 370 in the workspace, up from 316.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 128 | 3 renderer tests and 1 doctest |
  | parser | 131 | 115 | 9 type tests (net), 2 item tests, 4 stack tests, 1 unit test |
  | resolver | 92 | 58 | 32 in `signatures.rs`, 2 stack tests |
  | CLI | 15 | 15 | none |

- **Found in review, and fixed with a test each:**
  - `(D / 2)` reported "unclosed `(`" instead of the operator error.
  - The single-use hint inside arithmetic said "use `_`", which leads to
    another error.
  - A method parameter could take a layer dimension's name silently.
  - `E[N]` resolved cleanly.
  - A reported `let E` cascaded into a second error in a later element slot.

  Each of these was first reproduced with `efe check`.
- **The deepest combined shape** that still parses cleanly fits on 1 MiB in
  both stack tests: a 760-term dimension inside 250 nested blocks.

- **The sample.** `efe check examples/tiny_transformer.efe` prints `ok` with the
  MLP's `4 * D` shapes. The snapshot's diff is exactly those four shapes and
  the removed constant.
- **Real output** of an arity error:

  ```text
  error: `Batch` takes 2 dimensions, but 1 was given
   --> batch.efe:5:12
    |
  5 | fn loss(b: Batch[B]) -> tensor[f32; B] {
    |            ^^^^^
    = help: write all of them, `_` for any you don't need to name, or `Batch` alone
  ```

- **Parser stack use.** The smallest stack that passes, by bisection in 8 KiB
  steps with a temporary probe (not committed). The probe parses, prints and
  drops one input, and covers the parser record's 15 shapes plus the new ones.
  - **Existing shapes.** Every one matches the parser record exactly, debug and
    release: at most 968 KiB in debug, 456 KiB in release. The larger `Stmt`
    changed nothing measurable.
  - **New shapes:**

    | Shape | Recursive first version (debug) | Iterative (debug) | Iterative (release) |
    |-------|--------------------------------:|------------------:|--------------------:|
    | 10,000 `(` in a dimension (cut at 256) | 1032 KiB | 24 KiB | 24 KiB |
    | 10,000 `(D * ` in a dimension | 1032 KiB | 24 KiB | 24 KiB |
    | 10,000 `(` in `Batch[…]` | 1032 KiB | 24 KiB | 24 KiB |
    | a 100,000-term dimension chain (cut at 1024) | 200 KiB | 200 KiB | 72 KiB |
    | the deepest valid: 250 nested `(D * ` | — | 72 KiB | 24 KiB |
    | the deepest valid: a 1000-term chain | — | 200 KiB | 72 KiB |

- **Resolver stack.** The deepest valid dimensions resolve on a 1 MiB thread
  (new test). The walk is a work list, so its depth doesn't grow with the tree.
- **Isolation.** I planted three mutants: no `struct_vars.clear()`, no
  `in_fn = false`, no `fn_vars.clear()`. Each made a test fail. The `in_fn` one
  was confirmed by hand after a scripted run misreported it.
- **CI.** The guard-and-CI PR's first run was green on Linux, Windows and
  macOS: 316 tests each on rustc 1.95.0, plus a Rust 1.85.1 build of every
  target. This branch's run will be in its pull request.

**Not covered:**

- **No type checking.** Dimensions are parsed and resolved, but nothing
  compares shapes, folds `4 * D` or checks a conversion's argument yet. That
  is 2b.
- **No library yet.** Body-less functions are always an error until 2c gives
  the library its entry point.
- **Bounds on dtype variables** ("float only") don't exist, so a library
  `relu(x: tensor[E; ..S])` will accept a bool tensor. It is a 2c question.
- **Optional and variadic arguments** (`len(x, axis: 1)`, `print`, `zeros(B,
  T)`) stay special rules for 2c.
- **Stack figures** are Windows measurements. CI runs the stack tests on Linux
  and macOS too, as pass or fail.

## 7. Related Docs

- `README.md`: "Name resolution" (rules), "Grammar" (items, types, depth limits,
  v2 TODO), "S-expressions", "Lexer API".
- `docs/implementations/2026-12-15-parser-v1.md`: the parser's depth limits and
  stack discipline.
- `docs/implementations/2026-12-15-stage-1-name-resolution.md` and
  `2026-12-15-dim-guard-and-ci.md`: the resolver and the guard this extends.
- `memory/MEMORY.md`: decisions 22–30 and the Stage 2a answers.

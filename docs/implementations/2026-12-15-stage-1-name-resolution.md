# Stage 1: name resolution (`efe_resolve`)

- **Date:** 2026-12-15
- **Status:** implemented
- **Scope:** new crate `crates/efe_resolve`; `efe check` in `crates/efe_cli`; the
  sample program (`log` → `print`) and the parser's golden snapshot; README;
  memory

## 1. Problem / Motivation

After parsing, a name is just text. `x` in `x @ W` does not yet point at a
specific `let`, parameter, field or function. So two things were missing:

- **Reports** of names that nothing declares, or that are declared twice.
- **Name links.** Every later stage (type and shape checking) needs to know
  what each name refers to.

Stage 1 adds both, and it answers a question the grammar left open: how a
layer method reaches the layer's own parameters.

## 2. What Changed

| File | Change |
|------|--------|
| `Cargo.toml` | Adds `crates/efe_resolve` to the workspace members. |
| `Cargo.lock` | Records the new `efe_resolve` package and the CLI's new dependency. |
| `crates/efe_resolve/Cargo.toml` | New library crate, depending only on `efe_lexer` (for its renderer) and `efe_parser`, by path. |
| `crates/efe_resolve/src/lib.rs` | Public API: `resolve`, `ResolveOutput`, `Def`, `DefId`, `DefKind`, `MemberRole`, `Use`, `Role`; crate docs with the rules and a doctest. |
| `crates/efe_resolve/src/resolver.rs` | The resolver: built-ins, the item pass, and the walk with its scope stack, `self` and members, and dimension variables. Left-leaning chains are walked in a loop, so the walk recurses only where the parser's nesting limit counts. |
| `crates/efe_resolve/src/prelude.rs` | The built-in functions and types, as one table, with tests that it has no duplicates and matches the dtypes. |
| `crates/efe_resolve/src/suggest.rs` | "Did you mean": Levenshtein distance over chars, the distance limit, and deterministic ties. |
| `crates/efe_resolve/src/error.rs` | `ResolveError`, `ResolveErrorKind` (9 kinds) and `render_resolve_error`. |
| `crates/efe_resolve/src/lines.rs` | `LineIndex`: line and column of a byte offset by the lexer's rules, with a test against the lexer's own positions. |
| `crates/efe_resolve/tests/common/mod.rs` | Helpers and the invariant checker, with its own AST walk for completeness. |
| `crates/efe_resolve/tests/resolve.rs` | 34 tests, one area per group: scopes and shadowing, items, `self` and members, dimensions, types, duplicates, built-ins and hints, and isolation between items. |
| `crates/efe_resolve/tests/sample.rs` | The sample resolves cleanly, and its names point at the expected declarations. |
| `crates/efe_resolve/tests/stack.rs` | Parse and resolve the deepest programs that still parse cleanly, on a 1 MiB thread (6 shapes). |
| `crates/efe_resolve/tests/fuzz.rs` | 12,000 deterministic LCG inputs with a watchdog: no panic, no hang, invariants hold, on trees with `Error` nodes too. |
| `crates/efe_cli/Cargo.toml` | Depends on `efe_resolve`. |
| `crates/efe_cli/src/main.rs` | `check_source` runs the resolver after a clean parse and merges every stage's diagnostics by position; module docs updated. |
| `crates/efe_cli/tests/cli.rs` | Two tests: name errors with hints, and resolution waiting for a clean parse. |
| `examples/tiny_transformer.efe` | `log("step", …)` → `print("step", …)`: `log` is the natural logarithm in the prelude. |
| `crates/efe_parser/tests/snapshots/tiny_transformer.sexpr` | Re-blessed: the same one-line change. |
| `README.md` | New "Name resolution" section (API, rules, prelude), plus updates to the crate list, the `efe` command, testing and layout. |
| `docs/implementations/2026-12-15-stage-1-name-resolution.md` | This record. |
| `memory/MEMORY.md` | Stage 1 state, decisions 15–18, conventions. |

The lexer and the parser library are unchanged.

## 3. Implementation Approach

### Output: a side table, not a changed tree

The AST has no node ids, and adding them would change the parser, its size
guards and its snapshot. So the resolver returns its result beside the tree:

- **`defs`** lists every declaration, indexed by `DefId`. Each has a name, a
  kind and the span of its name (`None` for built-ins).
- **`uses`** lists every resolved name. Each has the name's span, the `DefId`
  it refers to, and its role (`Value`, `Type`, `Dim`, `Member`). They are
  sorted by span start.
  - Every name is a distinct token, so starts are unique, and
    `use_at(span)` is a binary search.
  - A later stage that meets a name in the tree looks it up by the name's
    span.
- **`diagnostics`** are sorted by span start.

### The walk (`resolver.rs`)

1. **Built-ins.** The prelude's functions and types become the first `Def`s.
2. **Items.** Every top-level item is declared before any body is visited, so
   items are visible in any order. A second item with the same name is reported,
   and the first one keeps the name.
3. **Bodies.** Each item is visited in source order:
   - **Constant:** its type, with dimensions in lookup mode, then its value.
   - **Struct:** fields, checked for duplicates. Field types also use lookup
     mode, so a struct field cannot declare a dimension variable.
   - **Function:**
     - First the signature: parameter types, then the return type, with
       dimensions in *declare* mode.
     - Then the parameters are bound in a new scope, with `self` checked and
       duplicates reported.
     - Then the body.
   - **Layer:**
     - All members are declared first: `param`, `buffer` and methods share one
       namespace, with duplicates reported.
     - Then the `param` and `buffer` types, which declare the layer's dimension
       variables.
     - Then each method, visited as a function with the layer as context, so a
       method can reach every member through `self`.

**Scopes.** There are two parts:

- **`locals`** maps each name to the stack of its live bindings. A lookup is
  one hash probe on the innermost binding.
- **`scopes`** lists the names each open block bound, so leaving the block pops
  exactly those.

A `let` visits its value before binding its name, and binds a new entry even if
the name is already bound. That is Rust-style shadowing. A loop variable is
bound in a scope around the loop body, after the range is visited.

**State between items.** Everything that belongs to one function, method or
layer is reset when it ends: its scope, its dimension variables, its `self`,
and the layer context. Section 6 lists the tests that fail if any reset is
removed.

**Stack use.** `visit_expr` walks the left spine of an expression (`lhs` of a
binary operator, the callee of a call, the base of an index or field, the
start of a range, the inside of parentheses and prefix operators) in a loop,
and recurses only into the right-hand parts. The parser allows a chain 1024
levels deep but builds it in a loop, so a recursive walk down that chain would
be the deepest recursion anywhere in the toolchain. With the loop, every
remaining recursion goes through a construct that the parser's 256 nesting
limit counts. The order of visits does not matter: an expression binds no
names outside its own blocks, and uses and errors are sorted at the end.

**Lookup by position.**

| Position | Searched, in order | Accepted kinds |
|----------|--------------------|----------------|
| value (`x`) | locals, items, built-ins, then dimension variables (found only to report the wrong kind) | locals, parameters, items (structs and layers as constructors), built-in functions |
| type (`: T`) | items, built-ins | structs, layers, built-in types |
| dimension (`[f32; N]`) | the function's dimension variables, the layer's, items, locals | dimension variables and constants |
| `self.name` | the layer's members | any member |

- **Wrong kind.** A name found with the wrong kind gets "`g` is a function, not
  a type". A local used as a dimension gets "`n` is a local variable, not a
  dimension". A dimension variable used as a value gets "`B` is a dimension
  variable, not a value".
- **Parameters in a signature.** While a signature is read its parameters are
  not bound yet, but their names are known. A parameter name in a shape
  (`fn f(n, x: tensor[f32; n])`) is "`n` is a parameter, not a dimension", the
  same error the body gives, instead of quietly becoming a dimension variable
  beside the parameter.
- **Unknown dimensions.** In declare mode an unknown dimension name becomes a
  `DimVar`, owned by the function or method, or by the layer for member types.
  In lookup mode it is `UndefinedDim`.

**`self`.**
- In a layer method, a first parameter named `self` becomes a `SelfParam`. A
  type annotation on it is an error, but it still counts.
- A `self` declared anywhere else is an `InvalidSelf` error: another parameter
  position, a top-level function, a `let`, a loop variable, an item, a member or
  a field.
- Using `self` without one in scope is `SelfUnavailable`. Its message depends on
  whether this is a layer method that forgot `self`, or not a layer method at
  all.
- `self.name` is checked only when `self` resolved, so a missing `self` gives one
  error, not two.

**Hints.**
- **Bare member name.** If an undefined value is a member of the enclosing
  layer, the hint says to write `self.name`.
- **Otherwise,** candidates are collected in a fixed preference order:
  1. locals, innermost first;
  2. the layer's members, offered as `self.name`, only when `self` is
     available;
  3. items in source order;
  4. built-in functions in prelude order.

  The closest one wins (section 4).
- **Types** take candidates from structs, layers and built-in types. **Members**
  take them from the layer's members.
- **Dimensions** take candidates from dimension variables and constants. If
  none is close, the hint explains where a dimension may come from.

### Plugging into `efe check`

`check_source` keeps a list of (start offset, rendered diagnostic).

1. Parse, and add every lexing and parse diagnostic.
2. Only if that list is still empty, resolve and add the resolver's errors.
3. Sort by offset (stable), put the path into each `-->` line, and count.

A later stage adds a step in the same way. Everything runs on the existing 8
MiB checking thread.

## 4. Mathematical / Statistical Details

### Edit distance and the hint threshold

- **Distance.** For strings `a` and `b`, as sequences of chars,
  `lev(a, b)` is the Levenshtein distance: the fewest single-char insertions,
  deletions and substitutions that turn `a` into `b`. It is computed with the
  standard dynamic programme:
  `D[i][j] = min(D[i-1][j] + 1, D[i][j-1] + 1, D[i-1][j-1] + [a_i ≠ b_j])`. That
  takes O(|a|·|b|) time and two rows of memory.
- **Threshold.** For a misspelt name of `n` chars, a candidate qualifies if
  `lev ≤ L(n)`, where `L(n) = 0` for `n < 2`, and `⌊max(n, 3) / 3⌋` otherwise.
  This is rustc's rule, except for one-char names:

  | `n` | `L(n)` |
  |-----|--------|
  | 1 | 0 |
  | 2–5 | 1 |
  | 6–8 | 2 |
  | 9–11 | 3 |

  A one-char name allows no edits because every other single letter is one edit
  away. One-letter names (`B`, `N`, `x`) are idiomatic, so "did you mean `D`?"
  for `N` would be noise.
- **Case.** A candidate equal to the name when both are lowercased counts as
  distance 0, so `config` finds `Config` even though `lev` = 1.
- **Choice.** The qualifying candidate with the smallest distance wins. Ties go
  to the earliest in the preference order (section 3), which makes hints
  deterministic and prefers the innermost scope.
- **Example.** `Wq` → `W_q`: `n = 2`, `L = 1`, `lev = 1` (insert `_`).

### Invariants (tests/common)

For each resolution of a source `s`:

- `uses` are strictly increasing by span start, every `DefId` is in range, and
  `s[use.span] = defs[use.def].name`.
- **Completeness.** Let `N` be the set of name spans that an independent walk of
  the tree finds: value names, named types, named dimensions, and `self.member`
  names whose `self` resolved. Then for every `n ∈ N`, exactly one holds:
  - `n` has a use;
  - `n` has an error starting at `n.start`.

  Nothing is silently skipped, and nothing is both resolved and reported.
- Diagnostics are sorted, in bounds, on char boundaries, render, and carry
  `(line, col)` equal to an independent recount at `span.start`.

### Fuzz generator

Knuth's MMIX LCG, as in the other fuzz tests:
`x_{k+1} = (6364136223846793005 · x_k + 1442695040888963407) mod 2^64`, with
outputs from the high bits.

- **Snippet soup.** 10,000 cases of 0–79 snippets from a 55-entry pool aimed at
  resolution, such as `self.`, `layer L {`, `tensor[f32; `, `B`, `W_q` and
  `Wq`.
- **Mutated sample.** 2,000 copies of the sample with 1–4 random deletions or
  insertions.
- **Every case** is parsed, then resolved whatever the parse errors. The
  invariants are checked under a 300 s watchdog.

## 5. Design Decisions

Decided with the owner (Stage 1 questions):

1. **`self` is written as the first parameter of a layer method**
   (`fn forward(self, x)`, then `self.W_q`).
   - *Why:* it matches the existing sample, snapshot and parser tests. It also
     keeps member access visible at the use, which most ML readers know from
     Python.
   - *Alternatives:* an implicit `self` in every method, or implicit fields
     (`x @ W_q`).
2. **A prelude table includes the samples' helpers** (`embed`, `unembed`,
   `batch`), so the sample's code stayed as it was.
   - `log` is the natural logarithm, so the sample's progress call became
     `print`.
   - *Alternative:* the prelude without the helpers, with the sample defining
     them itself.
3. **Dimension variables are implicit in signatures.** Elsewhere a dimension
   name must be a constant or an existing variable.
   - *Cost:* a typo in a signature silently creates a new variable. Shape
     checking will catch mismatches later.
   - *Alternatives:* dimensions must be constants; or implicit anywhere.
4. **Rust-style shadowing.** Duplicates are errors only within one item scope
   (items, parameters, members, fields, call labels).
   - *Alternatives:* no shadowing at all (Zig-style); or shadowing only in
     inner blocks.

**Reviewed by the owner after the merge.** These were defaults in the plan or
choices made while building, and none was asked as a question. The owner then
reviewed them:

- **Accepted as they are:** 1 (Go's compiler does the same), 2, 3, 4, 7, 8
  and 9.
- **Reopened for Stage 2:** 5 and 6, with the owner's reasons in the items
  below. The decisions taken for Stage 2 are in `memory/MEMORY.md`.

The nine choices, as shipped in Stage 1:

1. **`efe check` reports name errors only for a file that lexed and parsed with
   no errors.** This is the one a user meets first: any lexing or parse error,
   even a missing `;` that the parser recovered from, hides every name error in
   that file until it is fixed.
   - *Why:* a recovered parse can lose a declaration (a `let` swallowed by an
     `Error` node), and every later use of it would be reported as undefined.
   - *Alternative:* resolve anyway, and drop "not defined" errors near parse
     errors. The library already resolves any tree and skips `Error` nodes, so
     this is a change in `efe check` only.
2. **Items share one namespace and are visible in any order.** Structs and
   layers are both types and constructors, so `Config(d: 512)` resolves to the
   struct.
3. **Field access is resolved only for `self.member`,** whose type is known from
   context. `cfg.d_model` needs the declared type of `cfg`, and a field of an
   un-annotated `let` needs inference. Both belong to the type checker.
4. **Named-argument labels are not resolved** (that needs the callee's
   signature), but a duplicate label is an error now.
5. **Struct field shapes declare no dimension variables.** The owner's
   dimension rule names functions and layers only. A struct with a symbolic
   shape will need a decision (struct-level variables, or generics).
   - *Reopened.* `struct Batch { x: tensor[f16; B, T]; }` is how one describes
     a data batch. The owner chose dimensions declared on the struct,
     `struct Batch[B, T] { … }`, used as `Batch[B, T]` or plain `Batch`.
6. **Built-in types and dimension variables are not values.** `f32` in an
   expression is "`f32` is a built-in type, not a value", and `len(x) == B` is
   "`B` is a dimension variable, not a value". Both may change when casts and
   shape-dependent code arrive.
   - *Reopened.* ML code needs dimensions as numbers all the time (`zeros(B,
     T)`, `reshape(x, B * T, D)`, `1.0 / sqrt(D)`). They are known at run time
     from the input shapes, so Stage 2 makes `B` readable as an integer. Stage
     2 also makes a dtype callable as a conversion, `f32(x)`.
7. **A parameter is never a dimension,** in the signature or in the body
   (section 3).
8. **A type annotation on `self` is an error** (`fn f(self: L)`), with the hint
   to write plain `self`. The parameter still counts as `self`, so the body
   gives no second error.
9. **One-char names get no edit-distance hint.** That is a change from rustc;
   see section 4.

Implementation choices with no effect on the language:

- **Errors own their message text** (`message: String`), unlike the lexer's and
  parser's kind-derived messages, because each message names the identifier
  involved.
- **The resolver depends on `efe_lexer` directly** for `render_report`, rather
  than adding a re-export to the parser.

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run --bin efe -- check examples/tiny_transformer.efe
```

Results on 2026-12-15 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`):** all pass.
- **Tests:** 310 pass in the workspace.
  - `efe_lexer`: 128, unchanged.
  - `efe_parser`: 115, unchanged.
  - `efe_resolve`: 52 (7 unit, 44 integration, 1 doctest).
  - `efe_cli`: 15 (4 unit, 11 integration).
- **The sample:** `efe check examples/tiny_transformer.efe` prints `ok` and exits
  0. The resolver records over 150 uses for it, all checked by the
  completeness invariant.
- **A file full of name errors:**
  - Each error is reported once, with the expected hint: a misspelt member, a
    bare member name, a misspelt built-in, a duplicate parameter, an undefined
    dimension in a body, a duplicate function.
  - The single-letter dimension `N` first got the hint "did you mean `D`?",
    which led to the one-char rule in section 4.
- **Stack.** A review found a clean program deeper than the first stack tests:
  a 760-term chain inside 250 nested `if` statements (each `if` followed by
  another statement). With a recursive walk it overflowed the 1 MiB thread.
  Walking the left spine in a loop (section 3) fixed it. The smallest stack
  that passes, found by bisection in 8 KiB steps with a temporary probe (not
  committed):

  | Clean program | Parse only (debug) | Parse + resolve, before (debug) | Parse + resolve, after (debug) | Parse only (release) | Parse + resolve, after (release) |
  |---------------|-------------------:|--------------------------------:|-------------------------------:|---------------------:|---------------------------------:|
  | 760-term chain in 250 `if` statements | 456 KiB | 1032 KiB | 456 KiB | 328 KiB | 328 KiB |
  | 1000-term chain | 200 KiB | 904 KiB | 200 KiB | 136 KiB | 136 KiB |
  | 250 nested parentheses | 520 KiB | 520 KiB | 520 KiB | 328 KiB | 328 KiB |
  | 250 nested blocks | 328 KiB | 328 KiB | 328 KiB | 200 KiB | 200 KiB |
  | 100 calls holding a precedence ladder | 392 KiB | 712 KiB | 392 KiB | 200 KiB | 392 KiB |

  - After the fix, in a debug build, resolving never needs more stack than
    parsing the same input. In release it can: on the precedence ladder the
    walk needs 392 KiB where the parse needs 200 KiB. That is still well inside
    1 MiB.
  - The most any case needs is 520 KiB (250 parentheses, debug): about half of
    the 1 MiB test thread and about 6% of the 8 MiB thread `efe check` runs
    on.
  - The tests have teeth: on a 128 KiB thread the stack tests overflow and
    abort, and before the fix the new shape overflowed at 1 MiB.
- **Isolation between items.** Five mutants were planted one at a time, and
  each made a named test fail:

  | Mutant | Caught by |
  |--------|-----------|
  | no `pop_scope` at the end of a function | `parameters_do_not_leak_into_the_next_function` |
  | no `fn_dims.clear()` | `dim_variables_belong_to_one_function` |
  | no `self_def = None` | `self_belongs_to_one_method` |
  | no `layer_dims.clear()` | `layer_dims_and_members_stay_inside_their_layer` |
  | no `self.layer = None` | `layer_dims_and_members_stay_inside_their_layer` |

  Before these tests every rule test used a single function or layer, and the
  invariant checker compares only a use's text with its declaration's name, so
  a leaked declaration with the same name would have passed.

**Not covered:**

- **Type-dependent field access** (`cfg.d_model`, `attn.forward`) is not
  checked. A misspelt field there is found only by the type checker.
- **Named-argument labels** are not checked against the callee's parameters.
- **The prelude is provisional.** It has no signatures, so `relu(1, 2, 3)`
  resolves.
- **Mutability is not checked.** Assigning to a non-`mut` binding is not
  reported yet.
- **Unused names get no warnings.** The toolchain has no warnings at all yet.
- **Self-referential constants resolve silently.** `let A = A;` and
  `let A = B; let B = A;` are accepted, because items are visible in any order.
  A cycle check belongs to constant evaluation.
- **Only Windows was run.** The stack figures are Windows measurements, on
  x86_64 in this toolchain version; another OS or compiler can differ.
- **Fuzzing is not coverage-guided.**

## 7. Related Docs

- `README.md`: "Name resolution", "The `efe` command".
- `docs/implementations/2026-12-15-parser-v1.md`: the tree this walks, and its
  depth limits.
- `docs/implementations/2026-12-15-stage-0-housekeeping.md`: `efe check` and the
  8 MiB checking thread.
- `memory/MEMORY.md`: decisions 15–18.

# Stage G3b2: carried types and their run-time checks

- **Date:** 2026-12-18
- **Status:** on branch `g3b2` in three commits: the rank limit
  (`a567668`, decision 194), the run-time checks (`aa50565`), and the fixes
  from a review before the push, with decision 197's conversions. The
  choices in section 5 wait for the owner's review on Linux.
- **Scope:** the rank limit; carried types on lists and generic enum
  values; `check.call` and the `field` and `return` checks; bounds in the
  IR; tests in every crate, a differential fuzzer, the moves shapes and
  fuzzer, the README and MEMORY.md

## 1. Problem / Motivation

Before G3b2, a value built by untyped code passed a typed boundary with
only its outer kind checked:

- untyped code passed an `Option[str]` where `fn get(o: Option[i64])` takes
  an `Option[i64]`, and the mismatch showed only at `get`'s return (G3a's
  choice 18, decision 178);
- a typed parameter `list[str]` checked only that a value was a list, so a
  list of integers reached the body;
- a type variable wasn't checked at all: `same(1, "a")` from untyped code
  reached the body, and a float reached a `key` function.

Each of these lets an error appear later, in code that did nothing wrong.

A review before the push (third commit) found what the first version
missed, each a case where untyped code ran on where typed code fails to
compile: weak numbers inside a list or an enum (`f([], 300)` with `fn
f(xs: list[u8], x)` printed `[300]`), sizes at a type variable
(`same(zeros(2), u(zeros(3)))` ran), and three boundaries lowering never
sees (a layer's method, a method and a field found by name). The owner
settled the weak numbers as decision 197: convert, at the change and once at
a typed boundary, so untyped code matches typed code exactly.
Decision 181 settled that lists and generic enums carry their type
arguments from construction, so a boundary checks them at the same cost at
any size; decisions 192–196 fixed where and how (an IR op at the caller,
what is carried, one op per call, the acceptance test). Decision 194 put
the owner's rank-limit TODO first: untyped `l = [l]` from a number grew a
tensor's rank without limit, in quadratic time.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_parser/src/lib.rs` | `MAX_RANK = 64` (first commit). |
| `crates/efe_resolve/src/{error,resolver}.rs` | `RankLimit`: a tensor type past 64 dimensions, with the hint to use `..` (first commit). |
| `crates/efe_check/src/{error,expr,builtins}.rs` | `RankLimit`: a `[…]`, a list of sizes, or a built-in's result past 64 dimensions (first commit). |
| `crates/efe_check/src/{checker,lib}.rs` | `CheckOutput::type_bounds`: each bounded type variable's bound, own or implied. |
| `crates/efe_interp/src/{builtins,idx,interp}.rs` | The rank limit when the program runs: stacking, sizes, `embed`, IDX headers (first commit). |
| `crates/efe_ir/src/ir.rs` | `bounds` on functions, structs and enums; `OpKind::CheckCall`; `CheckReason::Field` and `Return`. |
| `crates/efe_ir/src/lower/{mod,func,expr}.rs` | `bounds_of`, `field_type`; `boundary`, `boundary_if`, `check_call`: the checks at calls, fields, returns and list literal items. |
| `crates/efe_ir/src/types.rs` | `needs_check` into type arguments; `carries`. |
| `crates/efe_ir/src/print.rs` | `check.call @f(…)`; `where T: eq` after a signature or a declaration. |
| `crates/efe_ir/src/verify.rs` | A `check.call` names a function and gives it its number of arguments. |
| `crates/efe_interp/src/carried.rs` | New: carried types, their flags, joins and text, without recursion. |
| `crates/efe_interp/src/interp/checks.rs` | New: what a list or an enum carries when built and changed; the matcher; `check.call`. |
| `crates/efe_interp/src/value.rs` | `ListVal::elem` is the carried type; `EnumVal::ty` a thin pointer to a generic enum's; a list's `==` compares items only. |
| `crates/efe_interp/src/interp.rs` | Construction and list changes carry types; `check` compares them; `check.call` runs. |
| `crates/efe_interp/tests/carried.rs` | New: the named cases, every boundary, changes, sizes, unknowns, depth, cost. |
| `crates/efe_interp/tests/boundaryfuzz.rs` | New: decision 196's differential test. |
| `crates/efe_interp/tests/{moves,movefuzz}.rs` | Shapes and statements through untyped code. |
| `crates/efe_interp/tests/{generics,lists}.rs`, `crates/efe_cli/tests/cli.rs` | G3a's two pinned behaviours replaced; the prelude-error tests fail inside `contains` another way. |
| `crates/efe_ir/tests/programs/carried.{efe,ir}` | New golden; `lists.ir` and `type_params.ir` gain `where T: eq`. |
| `crates/efe_ir/tests/{constructs,stack}.rs` | The new golden; a 250-level `list[…]` meeting a `let` and a parameter at 1 MiB. |
| `crates/efe_interp/src/carried.rs` (third commit) | `unify` for type variables (sizes don't widen); flags for weak numbers and known element types; `target`; shared scalar and enum nodes, a per-site cache. |
| `crates/efe_interp/src/interp/checks.rs` (third commit) | `check_args`, shared by `check.call` and a method found by name; the iterative converter; weak items and fields converting at a change. |
| `crates/efe_interp/src/value.rs` (third commit) | A list keeps its converted copy for one target, dropped when it changes. |
| `crates/efe_interp/src/interp.rs` (third commit) | A method and a field found by name are checked; `conform` converts and rebuilds a struct whose fields changed; a weak number takes only a type of its kind; list changes convert and drop the copy. |
| `crates/efe_ir/src/lower/expr.rs` (third commit) | A layer's method gets a `check.call`. |
| `crates/efe_interp/tests/{carried,boundaryfuzz}.rs`, `{lists.rs, cli.rs}` (third commit) | Decision 197's acceptance; the review's holes pinned; weak literals and lists of numbers in the fuzzer; the prelude-error tests stop inside `contains` by the block limit. |
| `README.md`, `memory/MEMORY.md` | Carried types, the IR's new text, the tests; decisions 191–197 and the state. |

## 3. Implementation Approach

**The carried type** (`carried.rs`) is a tree of shared nodes, `Rc<RtTy>`:
unknown; a tensor's element type (known, weak integer or weak float) and
sizes (`None` for an unknown rank, a `None` size for `_`); `str`, `()`, a
range; a layer; a struct or an enum with its type arguments; a list with
its element type. Each node stores three flags when it is made: a float
inside, something `==` can't compare inside, an unknown part inside. A
declaration's flags come from its fields' declared types, computed once
per run to a fixed point.

- A list's `elem` is its carried element type. A generic enum value holds
  `Option<Rc<RtTy>>`, its whole carried type; a non-generic one holds
  `None` (decision 145 checks it by its enum). A struct carries nothing:
  its type arguments are read from its fields when a check needs them.
- **Built:** where the site's static type is closed (no unknown, variable,
  weak or rest part), the site takes it, interned, so every value built at
  sites of one type shares a node. Elsewhere the type comes from the items
  or fields, joined; an inconsistent generic enum is an error there.
- **Changed:** `push`, `insert`, `xs[i] = v`, `concat` and an untyped `[…]`
  join the new items' types into the list's. A clash is an error where it
  happens; the common case is decided without building a node (a tensor
  compared in place, a list or an enum by pointer first).

**The checks.** Lowering emits a check only where a value's static type
isn't fully known and the type it meets carries a list's element type, a
generic type's arguments or a type variable (`carries` and `needs_check`):

- a `let` annotation: `check %v, annotation : T`, as before, now also into
  type arguments (`list[_]` meeting `list[str]`);
- a field: `check %v, field : T`; a return: `check %v, return : T`;
- a call of a function: `check.call @f(%a, %b)`, emitted once when any
  argument needs it, holding every argument;
- two places that would otherwise be stamped wrongly: a list literal's
  untyped item against the element type its context fixed, and a field
  declared as a bare type parameter against what the context fixed. Both
  are checked even where the type carries nothing, because the value built
  takes the static type as its carried one.

When the program runs, a `check` runs `conform` as before and then the
matcher on what the value carries. `check.call` matches each argument in
order against its parameter's type with one set of bindings, so the typed
arguments seed the type variables and the unknown ones are checked
against them; then it holds each bound variable to its bound by the node's
flags. It borrows its arguments in the frame, neither taking nor cloning
them, so a value moved into the call is still held once there.

**The review's fixes (third commit).**

- **Weak numbers convert** (decision 197). Two flags say, in constant time,
  whether a carried type holds a weak number and whether a target knows an
  element type. `convert` walks a value against a target with a work list
  of values to convert and records to rebuild, never recursing; a value
  held only there converts in place, and a shared list keeps its converted
  copy keyed by the target's shared node, dropped when the list changes. A
  rebuilt list or enum takes its carried type from what it now holds, never
  from the target. At a change (`push`, `insert`, `concat`, `xs[i] = v`, an
  untyped `[…]`, a generic enum's fields), a weak item takes the list's
  known type, and a list whose type turns known converts its earlier weak
  items once. At a boundary, `conform` converts what the static type
  knows; a `check` compares the carried type first, so a weak float meeting
  `u8` is a mismatch, not a conversion. At a type variable, `check.call`
  converts a copy to what the variable bound, so `300` meeting a `u8` the
  first argument bound fails at the call.
- **A weak scalar takes only a type of its kind** everywhere a boundary
  converts one: an integer any number type, a float a float type. `let b:
  bool = u(300)` and `let n: i64 = u(2.5)` ran before G3b2 and now fail at
  the `let`, as typed code fails to compile them.
- **A type variable binds one type:** `unify` is the join without widening
  sizes, a `_` on the left staying `_` as typed inference leaves it.
- **Every boundary:** a layer's method gets a `check.call` in lowering; a
  method found by name has the same check where the interpreter finds it,
  and a field written by name is checked against its declared type there.
  These two have no op: the name is resolved only when the program runs.
  An assignment to an annotated `let mut` is not one of the four
  boundaries.
- **Cost:** one shared node per scalar element type, closed types sharing
  their inner nodes, enum nodes of shared arguments shared (bounded by the
  program's types, so a deep chain never pins memory), a site cache by the
  op's address, a `Cons` reusing its tail's node, and an enum's bindings on
  the stack.

**Bounds in the IR.** The checker exports each bounded type variable's
bound; lowering puts the bounds of a function's, struct's or enum's type
parameters on it, and the text prints them after the signature.

**The rank limit** (the first commit) is one constant, `MAX_RANK = 64`,
checked where a rank is written (a type), built while compiling (a `[…]`, a
list of sizes, a built-in's result) and grown when the program runs
(stacking, sizes, `embed`, IDX headers).

## 4. Mathematical / Statistical Details

**The join.** Carried types are ordered by how much they say: unknown is
below everything; a tensor type with a `_` size is above the same type
with that size known (it holds more values). `join(a, b)` is the least type
holding both, or a clash:

- unknown joins anything to the other;
- element types: equal known types join to themselves; a weak integer and
  a known number type join to the known one; a weak float and a known float
  type join to the known one; two weak kinds join to a weak float if either
  is one; anything else clashes (a weak float with an integer type, `bool`
  with a number, two known types that differ);
- sizes: ranks must be equal (else a clash); each size is kept where equal
  and widened to `_` where it differs; an unknown rank takes the other's;
- an enum or a struct: the same declaration (else a clash), arguments
  joined pairwise; a list: element types joined; other kinds must match.

`holds(a, b)` is true exactly when `join(a, b) = a`, and is computed with a
work list, so two separately built types a million levels deep compare in
constant stack. A join returns `a`'s own node when it holds `b`, so a list
keeps its node across a loop of pushes. Rebuilding a joined type recurses,
limited to 256 levels; past that the joined part is unknown, which passes
every check (only untyped `l = [l]` builds types that deep).

**Flags.** For a node, `flags = def_flags(decl) ∨ ⋁ flags(arguments)`, and
for a declaration `def_flags(D) = ⋁ static_flags(field types of D)`, with
type parameters contributing nothing. The second is a least fixed point
over the program's declarations, reached by iterating from all-zero: the
values only grow and there are three bits per declaration, so it ends
after at most `3 × declarations + 1` rounds. `eq` holds when "not
comparable" is clear, `key` when "not comparable" and "float" are both
clear; an unknown part fails neither.

**Cost.** A boundary check walks the type it is given (at most the
program's own nesting), never the items: constant in the list's length.
`push` compares the item with the carried type: by pointer for a list or
an enum built at a site of the list's type, in place for a tensor; a join
builds new nodes only when the type changes, at most a few times per list.

## 5. Design Decisions

The design is decisions 181 and 192–197. These choices were made while
building and wait for the owner's sign-off:

1. **Stamping and interning.** A `[…]` or a generic enum whose static type
   is closed takes it, one node per type in the run; the advisor's point
   that only shared nodes make `push`'s pointer test hit.
2. **Untyped values at a stamped site are checked first.** A list
   literal's untyped item, and a field declared as a bare type parameter,
   get a `check` against what the context fixed even where it carries
   nothing. Found by the `carried` golden: without it, `let o:
   Option[i64] = Option.Some(v: u("x"))` would carry `Option[i64]` and
   hold a `str`.
3. **Inside a generic body, `[]` and `Option.None` carry an unknown type:**
   a function has no run-time value of its type variables (decision 167).
4. **A typed boundary only checks.** It never fills in an unknown carried
   part: an empty untyped list passed as `list[i64]` still carries unknown,
   and takes any first item.
5. **Weak numbers** (now decision 197's): a weak item joins a known type
   of its kind, as typed `same(1_u8, 1)` compiles, and converts to it; an
   untyped `[1]` joined by `1.5_f32` prints `[1.5, 1.0]`. Messages write
   `{integer}` and `{float}`, as the interpreter's other messages do, not
   the default `i64`.
6. **One `_` for sizes.** A `_` written in a type and sizes that differed
   are the same `_`; neither is filled in later.
7. **Item reads aren't checked.** A size variable meeting `_` sizes stays
   unbound at the call, as every list parameter's did before G3b2; the
   first check meeting an item binds it. Sizes the list knows do bind it,
   and a clash with another argument fails at the call.
8. **Structs carry nothing.** Their type arguments are read from the
   fields when a check needs them; a struct's sizes aren't carried and
   print as `_` (`Batch[_, i64]` against `Batch[4, str]`), and are still
   checked at the callee's entry.
9. **Bounds are held at calls only**, not where a generic enum or struct is
   built (an earlier version checked enums when built; structs didn't, so
   it went).
10. **`check.call` binds its own sizes and type variables;** the callee's
    entry check still runs and binds the callee's.
11. **Reasons:** `field` and `return` are new; a list literal's item uses
    `annotation`. A list item's check points at the whole literal.
12. **Limits:** a join rebuilds at most 256 levels (unknown past that);
    text prints 16 levels (`…` past that); drop and `holds` use work lists;
    `Debug` on a carried type is shallow.
13. **A list's `==` compares items only**, like `same_values` and a
    program's `==`: two lists of the same items may carry types of
    different precision.
14. **Bounds print in the IR** as `where T: eq, K: key`; `lists.ir` and
    `type_params.ir` change by exactly that.
15. **Messages:** "`same`'s `T` is `{integer}` from its first argument but
    `str` from its second"; "`count`'s `K` is `{float}` from its first
    argument, which isn't `key`" with a hint naming decision 163; "argument
    `o` of `get` should be `Option[i64]`, but it is `Option[str]`"; "this
    field's value …", "the returned value …"; "`push` can't put a `str` in
    a `list[i64]`" with the hint "a list's items have one kind, element
    type and rank; only their sizes may differ"; "`concat` can't join …";
    "a list can't hold both `str` and `list[str]`"; "`Two.Both`'s `T` is
    `{integer}` from field `a` but `str` from field `b`".
16. **`carries`** asks for a known type argument: `list[_]` and `Option[_]`
    emit nothing, since `conform` already checks the kind.
17. **The fuzzer's twin** erases a value's static type through `u`, writes
    `[]` and `Option.None` as untyped helpers, builds its records with
    untyped helpers (`some`, `boxed`) so weak fields stay weak, and a list of
    numbers by untyped pushes (`app`), since an untyped `[…]` of numbers is
    a tensor. Values include weak literals (`7`, `300`, `2.5`) and `u8`. A
    list of numbers appears only where a list type reaches it directly:
    typed code gives `[7]` inside `Option.Some(v: …)` or `Box(v: …)` no list
    context. The generic and `key` kinds use suffixed literals only, and a
    `u8` place never gets `300`, so a twin's list never fails while it is
    built. The model decides on values: an empty list fits any list type,
    `None` any `Option`, `7` any number type, `300` any but `u8`, `2.5` a
    float type. With the checks switched off it reports twins that run where
    typed code fails to compile, so the oracle can fail.
18. **`EnumVal` grows by one pointer** (8 bytes), filled only for generic
    enums; G3d's 64-byte target is measured on G2a's non-generic list.
19. **G3a's pinned behaviours are replaced:** the two tests are renamed for
    what they check now. Since decision 197 nothing a value can do fails
    inside `contains` (every type and range error stops at the call), so
    the prelude-error tests open 4,998 blocks first and stop at the block
    limit where `y == x` opens the 5,001st.
20. **Rank limit** (first commit): the resolver's error with the hint
    ``use `..` for any number of dimensions``; the checker's for a `[…]`, a
    list of sizes (`zeros`, `ones`, `normal`, `uniform`, `reshape`,
    `expand`) and a built-in's result through one check where a signature's
    result is built; two stack tests that nested 250 numeric `[…]` now nest
    lists of text, and the checker keeps the numeric case as an error.

Choices of the third commit (the review's fixes and decision 197):

21. **A weak scalar takes only a type of its kind at any boundary**, an
    integer any number type and a float a float type. Before G3b2 a weak
    `300` became `true` at a `bool` and a weak `2.5` became an `i64`; typed
    code refuses both while compiling, and the fuzzer's weak literals found
    it. This changes behaviour older than G3b2.
22. **A converted copy is kept per list for one target**, keyed by the
    target's shared node: a closed target. A target with an unknown or
    variable part converts each time. The copy goes when the list changes,
    including a move out through an index path.
23. **Enums keep no copy:** a generic enum carrying a weak type converts at
    each boundary (in place when held once). The owner's condition names
    lists; an enum chain meeting a typed boundary in a loop pays its length
    each time.
24. **At a type variable, `check.call` converts a copy** to what the
    variable bound, to fail where typed code fails; the callee takes the
    value as it is (one function serves every type), and the next typed
    boundary converts it, reusing a list's copy.
25. **A `check` compares the carried type before it converts**, so a value
    the target can't describe is a mismatch, and a rebuilt list or enum
    takes its type from what it holds; a clash while rebuilding is the
    boundary's mismatch.
26. **"item 3"** counts from 0, as `xs[3]` does; a field is named
    (``field `v` is 300``); a nested item names its innermost place only.
27. **A struct holds a weak number** if one of its fields does, looked at
    shallowly; `conform` rebuilds a struct whose fields converted, which it
    didn't before (a generic struct's weak list reached typed code as it
    was).
28. **A type variable binds one type:** sizes that differ clash; `_` stays
    `_` on the left, as typed inference leaves a gradual size.
29. **The by-name boundaries have no op:** a method or a field found by
    name is checked where the interpreter resolves it. The IR contract says
    so; a backend resolving names does the same.
30. **Cost work:** shared scalar nodes, shared inner nodes of closed types,
    enum nodes shared when every argument is shared (bounded by the
    program's types), a per-site cache by address, a `Cons` reusing its
    tail's node, bindings on the stack for up to four type parameters.

## 6. Verification

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

All pass on Windows 11 with rustc 1.95.0: **959 tests** (939 at G3b). The
release depth-limit and stack tests pass.

| Crate | Tests | Change from G3b |
|-------|------:|--------|
| lexer | 152 | unchanged |
| parser | 167 | unchanged |
| resolver | 122 | +1: a tensor type past 64 dimensions |
| checker | 225 | +1: a literal, sizes and `embed` past 64 dimensions |
| IR | 55 | unchanged in number: the `carried` golden, and a 250-level shape in the lists stack test |
| interpreter | 208 | +18: `carried.rs` (16), `boundaryfuzz.rs` (1), the rank limit (1); three shapes join `moves.rs` |
| CLI | 30 | unchanged |

**The acceptance tests.**

- Decision 196's named cases fail at the call: `same(1, "a")`, a float at
  a `key` bound, an `Option[str]` into `fn get(o: Option[i64])`.
- The differential test, `boundaryfuzz.rs`, with weak literals and lists of
  numbers since the review: 200 programs in CI; 20,000 in release under
  each of two seeds (the default and 12345): 12,963 and 12,920 fit and
  printed the same typed and untyped; 7,037 and 7,080 failed on the
  boundary's line in both forms; no finding. Each of the six boundary
  kinds is about a sixth of them. The first version of the extended
  generator found three things, all fixed: the converter labelled a list
  with its target's type when an item didn't fit (`[7, 2.5]` meeting
  `list[u8]`), weak scalars took a type of another kind, and the model
  gave typed `[7]` list context inside `Box(v: …)`, which it doesn't have.
- Decision 197: `f([], 300)` with `fn f(xs: list[u8], x)` fails at the
  `push`, "item 3 is 300, and `u8` holds only 0 to 255" in its test; a list
  whose type turns known converts its earlier weak items; an untyped loop
  calling `fn peek(xs: list[u8], i: i64) -> u8` 25,000 and 100,000 times on
  as many weak items takes linear time (the converted copy is reused); a
  weak list nested 1,000,000 deep passes a typed boundary; a weak float
  rounds once (`1.0004882812509095` gives `1.001` as `f16`, as typed code
  does, where through `f32` it would give `1.0`).
- The review's holes: a layer's method, a method and a field found by
  name, sizes at a type variable, and weak scalars of another kind each fail
  at their boundary.
- Moves: three shapes through untyped code (a list through a helper, a list
  in a field through a helper, text through a generic helper), each with a
  `check.call` before the call, make no copy in 100,000 steps and take
  linear time; the moves fuzzer, with three statements through untyped
  code, ran 20,000 programs in release under each of two seeds, all the
  same with moves on and off.
- Decision 183's acceptance still holds: a list a million deep, untyped,
  carrying a type a million deep, built, compared and dropped.
- A typed call emits no check; 80,000 pushes of `Option.Some` through a
  typed helper make no copy and take linear time.

**Stack.** A value 250 levels of `list[…]` deep with an unknown at the
bottom, meeting a `let` and a parameter, lowers on a 1 MiB thread in debug
and release.

**Timing and results.** Release builds against `main` (`7dd8ad8`, G3b
merged), each launched once first, run alone. Both examples give `main`'s
results exactly: MNIST 94.95%, and Tiny Shakespeare's output byte-identical
in quick mode and in full (losses 1.9564474 and 2.104634).

| Program | `main` | G3b2 |
|---------|-------:|-----:|
| `mnist_mlp.efe`, median of 6 alternating, first series | 12.98 s | 13.75 s |
| `mnist_mlp.efe`, median of 6 alternating, second series (final build) | 15.59 s | 14.00 s |
| quick mode (300 steps), CPU median of 6 alternating | 27.95 s | 27.67 s |
| `tiny_transformer.efe`, G3b2 first | 311.6 s | 212.4 s |

These wall times aren't speed figures. MNIST took about twice its time in
every earlier series (7.23 s on `main` at G3b) on both builds, with the
machine on its high-performance plan, on mains power, at full clock and at
3% load after; the cause isn't established. Within each series the builds
alternate and swap places (G3b2 6% slower in the first MNIST series, 10%
faster in the second), and the series overlap (`main` 12.37–14.69 s and
G3b2 12.20–14.18 s in the first). By CPU time, quick mode shows no
slowdown. Neither example builds a list or a generic enum, so the new
paths don't run in them. The second MNIST series used the final build,
after the last change (a list function's name no longer formatted per
call).

**After the review's fixes** (the third commit), against the same `main`
binary, with the machine back to its usual speed:

| Program | `main` | G3b2 |
|---------|-------:|-----:|
| `mnist_mlp.efe`, 4 alternating runs | 8.55–8.96 s | 8.47–9.15 s |
| quick mode, CPU, 4 alternating runs | 32.02–33.19 s | 32.16–33.89 s |
| G3a's 1,000,000-node generic `List[T]`, built twice and compared, CPU | 3.33–3.47 s | 3.59–3.77 s |
| 1,000,000 `push`es of `Option.Some` through a typed helper and through untyped code, CPU | 2.34–2.41 s | 2.72–2.73 s |
| peak memory of those two | 583 and 557 MiB | 583 and 557 MiB |

The examples are unchanged within their spread, with identical output.
The two microbenchmarks run the new paths on every value: the generic list
costs 3–13% more CPU, the pushes 13–17%, and peak memory is the same. The
first version of the checks cost 30% and 20–28% on them, and 77 MiB more on
the pushes; sharing nodes (choice 30) brought that down.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-18-g3b-lists.md`: the lists that now carry
  their type.
- `docs/implementations/2026-12-18-g3a-generics.md`: choice 18, which this
  stage replaces.
- `memory/MEMORY.md`: decisions 181 and 191–196.
- `README.md`: "What running does" (carried types), "The IR", "Generics",
  "Testing", "Grammar" (the rank limit).

# Stage G3a: generic functions, enums and structs

- **Date:** 2026-12-18
- **Status:** merged (PR #24, `aba2d10`). Choices 11 and 18 were answered
  before the commit (decisions 177 and 178); the rest are signed off
  (decision 179) except choice 23, which G3b's first commit changes
  (decision 180)
- **Scope:** the parser (`[type T]`, type arguments, `where` on
  declarations), the resolver (type variables, the prelude's enums, type
  arguments by place, calls naming type arguments), the checker (holes,
  type arguments through calls, constructions, fields and patterns, bounds,
  the recursion rules), the IR (type parameters in the text, the prelude's
  enums), the interpreter, `std/prelude.efe`, tests in every crate, the
  fuzzers, the README and MEMORY.md

## 1. Problem / Motivation

The self-hosted backend (decision 94) needs containers: G3b's lists and
G3c's maps are generic, and a compiler written in Efe would otherwise write
one list type per element type. G3a adds what they stand on (decisions
160–176):

- type variables on functions, enums and structs, `fn first[type T](l:
  List[T]) -> Option[T]`, with type arguments inferred, never written;
- `Option` and `Result`, written in Efe in the standard library;
- the built-in bounds `eq` and `key`, on functions and declarations, with
  bounds implied by a parameter's type;
- a type argument nothing else fixes taken from a typed position, and an
  error with an annotation hint when none fixes it;
- rules that keep recursion finite, so a backend may specialize every
  generic function (decision 176);
- how generics appear in `efe ir`, recorded before the IR contract is
  frozen (decision 167).

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_parser/src/ast.rs`, `lib.rs` | `FnDecl`, `StructDecl` and `EnumDecl` gain `type_params`; structs and enums gain `bounds`; `TypeKind::Applied` takes `TypeArg`s (a size or a type); `BoundKind::Eq` and `Key`. |
| `crates/efe_parser/src/parser/items.rs` | `[type T]` after a function's or enum's name and after a struct's sizes (`type` contextual); `where` on structs and enums; errors for a size in the wrong list and for `[type]`. |
| `crates/efe_parser/src/parser/types.rs` | Type arguments: a type (`tensor[…]`, `Name[…]`) or a size, nested types inside the nesting limit. |
| `crates/efe_parser/src/sexpr.rs` | `[B type T]`, `(where (T eq))`, nested type arguments. |
| `crates/efe_parser/src/lib.rs` (`node_sizes`) | `Item`'s bound raised from 248 to 272 bytes (choice 15). |
| `crates/efe_resolve/src/lib.rs`, `error.rs`, `resolver.rs` | `DefKind::TypeVar`; type parameters declared per function, enum and struct; type arguments resolved by the declaration's places; the prelude's enums declared for each file unless the file declares the name (`ResolveOutput::prelude_enums`); `TypeArgsInCall`; bound kinds checked against variable kinds. |
| `crates/efe_check/src/ty.rs` | `Ty::Struct` and `Ty::Enum` carry `args`; `Ty::Param` (a type variable) and `Ty::Hole` (an unfixed type argument). |
| `crates/efe_check/src/generics.rs` (new) | Substitution, bounds (`satisfies`, obligations checked once types settle), implied bounds, the prelude enums' signatures, `==` on a type variable, and both recursion rules. |
| `crates/efe_check/src/checker.rs` | Holes (`new_hole`, `fill_hole`, `occurs`, `holes_unknown`, `resolve_holes`), `fits` on type arguments, type arguments read from annotations, open holes reported, a literal that became a type argument not weak. |
| `crates/efe_check/src/expr.rs` | A hole per callee type variable at each call; binding through holes; struct construction with type arguments; fields substituted; `str(x)` and a format spec on a `T`. |
| `crates/efe_check/src/enums.rs`, `patterns.rs`, `ops.rs`, `infer.rs`, `error.rs` | Variants built and matched with type arguments; `uncomparable` on whole types with the `where T: eq` hint; struct cycles through type arguments; `CheckErrorKind::Bound`. |
| `crates/efe_ir/src/ir.rs`, `types.rs`, `lower/*.rs`, `print.rs`, `verify.rs` | `type_params` on `StructLayout`, `EnumLayout` and `Function`; `EnumLayout::prelude`; type arguments in annotations and fields; prelude enum layouts when used, printed first; `str(x)` of a type variable lowered to `format`; a type variable fits anything in the verifier. |
| `crates/efe_interp/src/interp.rs`, `format.rs` | A type variable accepts any value; a struct's field checked against its type argument; `str_of` delegating to `print`'s routine, enums and structs included (decision 177). |
| `std/prelude.efe` | `enum Option[type T]` and `enum Result[type T, type E]`. |
| `crates/*/tests/generics.rs` (new: parser, resolver, checker, interpreter) | Each rule and error (section 6). |
| `crates/efe_ir/tests/programs/type_params.efe`, `.ir` (new), `constructs.rs` | The golden IR of generics. |
| `crates/*/tests/stack.rs`, `crates/*/tests/fuzz.rs`, `crates/efe_interp/tests/movefuzz.rs`, `moves.rs`, test helpers | Deep type arguments and values on 1 MiB; generic snippets in the parser's, resolver's and checker's fuzz pools; generic statements in the moves fuzzer; two generic shapes among the in-place shapes; the walkers' type arguments; no hole left in the type table. |
| `crates/efe_parser/tests/items.rs`, `crates/efe_resolve/tests/signatures.rs` | Four messages updated (choice 14). |
| `crates/efe_check/tests/enums.rs` | `str(s)` of an enum checks clean (decision 177). |
| `README.md`, `memory/MEMORY.md` | The rules, the grammar, the prelude, the IR text, the tests; decisions 158–176. |

## 3. Implementation Approach

**Type variables are opaque inside generic code.** A function's `[type T]`
becomes `Ty::Param(T)` in its body: values of it may be stored, passed,
returned, matched and formatted (decision 175), and compared with `==`
under `eq` or `key`. A generic body is checked once (decision 167), not per
use.

**Holes.** Every type argument that isn't written is a hole, an
inference variable of the checker (`Ty::Hole(n)`):

- a call makes one hole per callee type variable, so a recursive call
  (`last(tail, d)` inside `last[type T]`) binds a fresh `T`, not its
  caller's; the parameter templates are instantiated with the holes, and the
  arguments fill them through `fits`;
- `Option.None` and `Shape`-like constructions do the same per enum or
  struct parameter;
- `fits` fills an open hole with what it meets (after an occurs check, and
  without the literal values the checker tracks for sizes), or checks what
  already fills it. That is decision 171's typed positions: an annotation,
  an argument, a field and a return value meet the value through `fits`;
  the other branch of an `if` or `match` through `join`; the other side of
  `==` through `compare_records`. Operators don't call `fits` on a hole, so
  they pass no context;
- every expression's type is recorded with its filled holes replaced, so
  later rules see `Option[i64]`, not a hole;
- when every function is checked, each hole still open is one error at
  the value that opened it (`` nothing here says what `Option.None`'s `T`
  is ``, with an annotation in the hint), and reads as an error after.

**Bounds** are recorded as obligations, a type argument with its bound and
place, at calls, constructions and annotations, and checked once every hole
and element type has settled. So is `==` on a record whose type arguments
aren't all fixed yet: a hole filled later with a tensor gets decision 149's
error. `satisfies` walks whole types, substituting
type arguments into fields, so `Option[Option[f32]]` reaches its `f32`. An
implied bound (decision 173) is taken while a function's signature is read:
its own type variable at a bounded place takes that place's bound.

**The recursion rules** (decision 176) run after the signatures, before any
walk over a type's fields:

- for types, an edge from each enum or struct to every declaration its
  fields name; for each reference from a declaration `D` to a declaration
  that reaches `D` again, every type argument must be a bare type variable
  or mention none;
- for calls, the same over the call graph the checker records while
  checking bodies, on the type arguments each call gives its callee;
- "reaches back" is computed once, as strongly connected components
  (Kosaraju's two passes): a callee reaches its caller again exactly when
  both are in one component.

**The prelude's enums** are parsed with the library; the resolver declares
them for each file that doesn't declare the name, with definitions that
have no span, and the checker and the lowering read their field types from
the library's text by name.

**How generics appear in the IR** (decision 167, before the contract
freeze). One function per generic function, keeping its type variables:
`fn @first[type T](%l: List[T]) -> Option[T]`. Its values of type `T` are
passed as they are; a backend may specialize it per type later, which
decision 176 keeps finite. Layouts list type variables after sizes, as the
source does (`struct @Batch[B, type T]`), and types name their arguments
(`Option[i64]`). The prelude's enums appear only in a program that uses
them, first, in the prelude's order (decision 174).

**At run time** one function serves every type. `conform` accepts any value
for a type variable, checks a struct's field against the value's type
argument, and checks an enum by its declaration only (decision 145).

## 4. Mathematical / Statistical Details

**Unification.** Holes form a union-find without ranks: `holes[n]` is
`None` (open) or the type filling it; `follow` walks a chain of holes. A
hole `h` is filled with `t` only if `h` doesn't occur in `t` (through filled
holes), so no type is infinite: `let x = Option.None; x ==
Option.Some(v: x)` is a mismatch, not a loop. Each fill is constant work
plus the occurs check, linear in `t`'s size.

**Why the recursion rules make types finite.** Take a generic declaration
`D` with type variables `p₁…pₖ`, and the closed types `c₁…c_m` written in
the declarations on cycles through `D`. Under the rule, every argument of a
reference on such a cycle is some `pᵢ` or some `cⱼ`. Starting from `D[a₁…aₖ]`,
every instantiation reached along the cycles has arguments drawn from `{a₁…aₖ}
∪ {c₁…c_m}`, so at most `(k + m)^k` instantiations per declaration: finite.
`Nest[Option[T]]` breaks this, since `Option[T]`, `Option[Option[T]]`, …
are all distinct. The same argument, over the call graph, bounds the
instantiations a specializing backend would generate.

**Cost.** Both rules compute strongly connected components once, linear
in the declarations (or functions) and the references (or calls) between
them. A generated file of 3,000 generic functions in one call cycle checks
in 0.07 s in a release build, and one of 3,000 generic enums in one
reference cycle, compared with `==`, in 0.04 s. `satisfies` and
`uncomparable` keep a list of the whole types seen, quadratic in the
instantiations a type reaches, which the rule keeps finite.

## 5. Design Decisions

The design is decisions 160–176 (G3's plan; 175 and 176 asked while
building). These 26 choices were made while building and wait for the
owner's sign-off:

1. **Holes are per call and per construction,** filled by the first type
   that meets them and checked by later ones; a recursive call never shares
   its caller's.
2. **A type named alone (`Option`) has unknown arguments,** as `Batch`
   alone has unknown sizes.
3. **A value of unknown type fills the holes it meets with "unknown",**
   with no error: `show(Option.None)` with an untyped `show`, and `x ==
   Option.None` with an untyped `x`, check clean (gradual in, gradual out).
4. **An operator with a bare hole operand is an error type with no message
   of its own;** the hole is reported where it opened, once.
5. **Every bound is checked once types settle,** annotations' included,
   so a declaration's bound sees fields declared later. A value and its
   annotation each failing a bound are both reported, where each is
   written.
6. **Implied bounds** come from the types of a function's parameters and
   return value.
7. **`key` and element-type variables:** a scalar whose element type is a
   dtype variable is a `key` only if that variable is bounded `int`.
8. **A type argument carries no value:** `pick(3, 4)` is an `i64` whose
   value isn't tracked, so a size given by it is checked when the program
   runs.
9. **A literal that became a type argument takes its default with it**
   (`print(Option.Some(v: 1))` lowers `const 1 : i64` inside `Option[i64]`);
   one that became nothing more than a generic function's result stays weak
   (`print(id(1))` is `{integer}`, as `print(1)` is).
10. **The recursion rules** count a closed type (`Tree[i64]`) as allowed;
    a field breaking the type rule is reported once and read as unknown
    after, so nothing walks it again; a call breaking the call rule is
    reported once, at the call.
11. **`str` of a type variable's value lowers to `format %x, ""`,** the op
    `f"{x}"` lowers to, so a backend specializing `T` keeps one meaning;
    `str_of`'s accepted cases go through the same routine, so the three
    agree by construction. **Answered (decision 177):** `str` accepts an
    enum or a struct directly too, lowered to `format` the same way, and
    G2's rule goes.
12. **Declaration lists:** `[type]` alone is an error with the hint `[type
    T]`; a size after a type in a struct's list, and a size in a function's
    or enum's list, are errors with hints.
13. **A type's name where a size goes** is "a size goes here, not a type";
    after an arity error, a type's name among the arguments is read as the
    type, not as a new size.
14. **Messages changed:** "`Config` takes no dimensions" is now "takes no
    arguments"; the arity count reads "2 arguments (1 size, then 1 type)";
    a bound on a dimension says "only a type or element-type variable takes
    a bound"; the unknown-bound hint lists five bounds. Four tests updated.
15. **`Item` grew by 24 bytes** (a function's type parameters), to 272;
    items aren't on a recursion path, and `Expr`, `Stmt` and `Type` kept
    their sizes.
16. **IR API changes:** `type_params` on `StructLayout`, `EnumLayout` and
    `Function`, and `EnumLayout::prelude`; the prelude's enums print before
    the structs.
17. **The verifier and the interpreter accept any type for a type
    variable;** the checker has checked each use.
18. **Untyped callers aren't checked against type variables at run time:**
    `same(1, "a")` from untyped code fails at the `==` inside the body, not
    at the call, and a float reaches a `key` function. A run-time check
    would cost every call of every generic function, typed or not.
    Likewise **an enum's type arguments aren't checked at run time**
    (decision 145 checks the enum only): untyped code passes an
    `Option[str]` to `fn get(o: Option[i64])`, and the mismatch shows at
    the first check that meets the field, here `get`'s result. A struct's
    type arguments and sizes are checked at a typed call. **Answered
    (decision 178):** G3a keeps this, pinned by its test; G3b's plan asks
    it, since a list faces the same question.
19. **The hint of an unfixed hole** shows the declaration with `i64` for
    each variable (`Option[i64]`), or the callee's return type with `i64`.
20. **`CheckErrorKind::Bound`** is used for bound errors and for both
    recursion rules.
21. **The prelude's enums' field types** are read by name (a type variable,
    a built-in type, a prelude enum), enough for `Option` and `Result`.
22. **The moves fuzzer** gains statements 48–51 (strings, structs and
    tensors through `idg`, `wrapg` and `getg`); the nested ones move to
    52–57.
23. **A top-level constant with a hole** (`let N = Option.None;`) takes its
    type argument from its first typed use, and later uses must agree; it
    doesn't adapt per use as a weak number does.
24. **The prelude's enums count as used by name** (a use of the enum or a
    variant). G3c's `get` returns an `Option` a program may never name, so
    G3c must count a built-in's result too.
25. **`==` on a record with an open hole is checked once types settle**
    (the review's case `let a = Option.None; a == Option.None; let c:
    Option[tensor[f32; 2]] = a;`).
26. **A bound failing on a bare type variable** hints `` add `where T: key`
    after the signature ``.

**Alternatives not taken.** Checking each generic body per instantiation
(decision 167 chose once, with bounds). Monomorphizing in the lowering
(decision 167 keeps one function; a backend may specialize). Explicit type
arguments in calls (decision 172). Computing bounds per declaration to
allow polymorphic recursion (decision 176 forbids it).

## 6. Verification

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

All pass on Windows 11 with rustc 1.95.0: **906 tests** (859 at the
stack fix). The release depth-limit and stack tests pass.

| Crate | Tests | Change from the stack fix |
|-------|------:|--------|
| lexer | 152 | unchanged |
| parser | 167 | +6: `generics.rs`, and nested type arguments on 1 MiB |
| resolver | 119 | +9: `generics.rs`, and the deepest generics on 1 MiB |
| checker | 208 | +22: `generics.rs`, and the deepest generics on 1 MiB |
| IR | 54 | +1: the deepest generics on 1 MiB; the `type_params` golden inside the constructs test |
| interpreter | 177 | +9: `generics.rs`; the two generic shapes join `moves.rs`' existing tests |
| CLI | 29 | unchanged |

**The acceptance tests.**

- Decision 145's, on a generic `List[T]`: 1,000,000 nodes built through a
  generic `push`, measured by a generic `len`, compared, printed and
  dropped, in a debug build.
- Decision 171's typed positions, each in a test, and the error when none
  fixes a hole; decision 172's hint for `first[i64](xs)`; decision 173's
  implied bound; decision 174's place in the IR; decisions 175 and 176.

**Stack.** On Windows (rustc 1.95.0, debug), 256 levels of `Option[…]`
need 900 KiB to resolve (the parser 709), and 255 levels of
`Option.Some(…)` 964 KiB to parse; checking and lowering add nothing.
Both are under the parser's own worst case, 968 KiB, and run in the four
stack tests on 1 MiB, in debug and release.

**The fuzzers.** The parser's, resolver's and checker's pools gained
generic snippets (`[type T]`, `Option[Option[`, `where K: key`,
`Option.None`, `E[E[T]]`, a polymorphic `Nest`, a recursive call wrapping
its argument) and pass their full counts under the watchdog. The moves
fuzzer, with generic statements, ran 400 programs by default and 20,000 in
release, every one lowering and giving the same output with moves on and
off, and the in-place shapes gained two through a generic function, with
no copy in 100,000 steps.

**Timing and results.** Release builds against `main` (`8f5d779`, the
stack fix merged), each launched once first, run alone. Both examples give
`main`'s results exactly: MNIST 94.95%, and Tiny Shakespeare's output
byte-identical in quick mode and in full (losses 1.9564474 and 2.104634).

| Program | `main` | G3a |
|---------|-------:|----:|
| `mnist_mlp.efe`, median of 6 alternating | 7.35 s | 7.56 s |
| quick mode (300 steps), CPU median of 6 alternating | 27.26 s | 27.46 s |
| `tiny_transformer.efe`, G3a first | 214.5 s | 216.9 s |

Every gap is under 3% and inside the spread of each series (MNIST's runs
span 6.75–7.78 s on G3a and 7.06–7.91 s on `main`). G3a touches the
interpreter only where a value meets a type variable or a generic struct,
which neither example has. The timed G3a binary was built before the
review's fixes (`join` beside an unknown branch, calls outside a body,
`==` checked once types settle, the components, `str` of a `T` lowered to
`format`). They change the checker, the lowering of code neither example
contains, and one test the interpreter no longer makes on every `str(x)`;
none is on a path the examples' run time depends on, so the series wasn't
repeated.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-18-g2a-enums-and-match.md`: enums, `match`
  and decision 145's acceptance test this extends.
- `docs/implementations/2026-12-18-g2b-patterns.md`: the patterns generic
  enums are matched with.
- `memory/MEMORY.md`: decisions 158–178.
- `README.md`: "The prelude", "Type and shape checking" (generics),
  "Grammar", "The IR", "Testing".

# Stage G2a: enums and `match` on variants

- **Date:** 2026-12-18
- **Status:** merged (PR #21, `79036d5`); choices 1 and 2 decided
  (decisions 150, 151), 3–23 accepted (decision 152)
- **Scope:** every crate: the lexer (`match` and `=>`), the parser,
  the resolver, the checker (`enums.rs`), the IR (`enum.new`, `match`, the
  verifier), the interpreter (enum values, `match`, `==`, printing, the
  moves pass); tests in each, the moves fuzzer, the README, MEMORY.md

## 1. Problem / Motivation

A compiler written in Efe (decision 94) represents tokens, syntax trees and
IR ops, each one of several kinds with different data. Until now Efe could
write that only as structs with a tag field and unused fields, read with
`if` chains that nothing checks for completeness. Stage G2 adds enums and
`match` (decisions 142–149); this first part, G2a, is the core:

- `enum` declarations with named-field variants, built as structs are,
  `Shape.Circle(r: 2.0)`, recursive ones included (`List.Cons(head: …,
  tail: …)`);
- `match` on variants, with fields bound by name, coverage of every variant
  checked by the checker and by the IR verifier, and arms that can never
  match reported;
- `==` and `!=` on enums and structs;
- the acceptance test of decision 144: a 1,000,000-node list built,
  compared, printed and dropped without a stack overflow;
- `match` as an IR op with one region per arm (decision 145), the moves pass
  through it, and the owner's moves fuzzer extended with arms.

G2b adds literal, range and or-patterns, constants as patterns, integer
coverage and `examples/enums.efe` (the split proposed with the plan).

## 2. What Changed

The three follow-ups of decision 141 (the fuzzer, two hints, the
dead-branch note) are on the same branch and listed in their own commit;
this table is G2a.

| File | Change |
|------|--------|
| `crates/efe_lexer/src/token.rs`, `lexer.rs` | `match` becomes a keyword and `=>` the token `FatArrow`; `enum` stays an identifier (decision 150). |
| `crates/efe_lexer/tests/operators.rs`, `sample.rs`, `fixtures/later_tokens.efe` (new) | `=>` by maximal munch (`==>`, `=>=`, `= >`), `match` a keyword and `enum` a name; the kinds added after the frozen sample (G1's bit operators, `match`, `=>`) in a fixture of their own, held to the sample's rules. |
| `crates/efe_parser/src/ast.rs`, `lib.rs` | `ItemKind::Enum` (`EnumDecl`, `Variant`, `VariantField`), `ExprKind::Match` (`MatchExpr`, `Arm`, `Pattern`, `PatternKind`, `FieldPattern`). |
| `crates/efe_parser/src/parser/items.rs` | `enum` items, `enum` contextual as `struct` is; an `enum` inside a block is the nested-item error. |
| `crates/efe_parser/src/parser/exprs.rs` | `match` and patterns, in one small recursive frame with helpers (section 3); the errors and their hints, an assignment or `return` after `=>` among them (decision 151). |
| `crates/efe_parser/src/parser/stmts.rs` | A `match` statement needs no `;`, as an `if` doesn't. |
| `crates/efe_parser/src/sexpr.rs` | `(enum E (A (x: f32)) (B))` and `(match v (arm PATTERN value) …)`. |
| `crates/efe_resolve/src/lib.rs`, `error.rs`, `resolver.rs` | `DefKind::Enum` and `Variant`; variants defined after the items; `Shape.Circle` paths; pattern variants; arm scopes; `UnknownVariant`. |
| `crates/efe_check/src/enums.rs` (new) | Enum signatures, construction, `match` (patterns, binds, coverage, unreachable arms), `==` on enums and structs, struct cycles, the `s.r` hint. |
| `crates/efe_check/src/ty.rs` | `Ty::Enum { def }`, shown by its name. |
| `crates/efe_check/src/checker.rs`, `expr.rs`, `ops.rs`, `error.rs`, `lib.rs` | The hooks: names, paths, calls, `fits`, `join` for arms, the walkers, `==` dispatch, three error kinds (`Unreachable`, `NotExhaustive`, `StructCycle`), and the `str(s)` hint. |
| `crates/efe_ir/src/ir.rs` | `EnumLayout`, `VariantLayout`, `ArmPattern`, `MatchArm`; `OpKind::EnumNew` and `OpKind::Match`. |
| `crates/efe_ir/src/lower/mod.rs`, `expr.rs`, `func.rs`, `types.rs` | Enum layouts, variant paths to `enum.new`, `match` lowering with binds at each arm's start. |
| `crates/efe_ir/src/print.rs` | `enum @Shape { … }`, `enum.new @Shape.Circle(%r)`, and arms headed `@Shape.Rect(w: %5, h: %6) => {`. |
| `crates/efe_ir/src/verify.rs` | `enum.new`'s fields; a `match`'s arms: one enum, real variants and fields, binds in field order with the field's type, coverage or `_`. |
| `crates/efe_interp/src/value.rs` | `Value::Enum(Rc<EnumVal>)`; `EnumVal`'s drop and equality without recursion (`same_values`). |
| `crates/efe_interp/src/interp.rs` | `enum.new` (fields conformed), `match` (taking the value, moving fields out), `==` on enums and structs, `conform` by enum only. |
| `crates/efe_interp/src/format.rs` | `value_text` with a work list: structs and enums print as they are built. |
| `crates/efe_interp/src/moves.rs` | `match` as an `if` with one region per arm, its binds defined at each arm's start. |
| `crates/*/tests/enums.rs` (new, five crates) | The rules and errors of each stage; the interpreter's has the acceptance test. |
| `crates/efe_ir/tests/programs/enums.efe`, `.ir` (new) | The golden IR of enums and `match`. |
| `crates/efe_ir/tests/verify.rs` | Six broken-module tests for `match` and `enum.new`. |
| `crates/*/tests/stack.rs`, `crates/efe_interp/tests/limits.rs` | 250 nested `match` arms in each stage on 1 MiB; arms counted as blocks. |
| `crates/efe_interp/tests/moves.rs`, `movefuzz.rs` | Appends through arms with no copy; a re-read value not moved; the fuzzer's enum statements. |
| `crates/*/tests/fuzz.rs`, `crates/*/tests/common/mod.rs`, `crates/efe_parser/tests/sample.rs`, `recovery.rs` | Enum snippets in the fuzz pools; the independent walkers learn the new nodes. |
| `README.md` | Enums in name resolution, checking, the grammar, the token tables, the IR, running, the depth limits and the testing list. |
| `memory/MEMORY.md` | G2a's state and decisions. |

## 3. Implementation Approach

**Syntax.** `enum` is contextual (decision 150): an item when a name
follows it, as `struct`; `match` is a keyword and `=>` a token.
`enum Shape { Circle(r: f32), Rect(w: f32, h: f32), Empty }`: a
variant's fields are a parameter list's shape, each typed. A `match` is
`match v { pattern => value, … }`; a pattern is `_` or `Enum.Variant` with
an optional field list, each field `name`, `name: binding` or `name: _`,
and a last `..`. The `,` after a block value may be left out. Both `match`
and the field list count against the nesting limit as an `if` does.

**Stack: one small frame per nested `match`.** The first version parsed an
arm in `parse_arms` → `parse_arm` → the arm's value, three frames holding
patterns and arms across the recursion. 250 nested arms needed 1,095 KiB of
stack in a debug build (against 449 KiB for 250 nested `if`s), over the
1 MiB the tests allow. Now `parse_match` is the only frame on the path: a
helper parses the pattern and `=>` and returns it boxed (8 bytes), the
arm's value is parsed in `parse_match` itself, and another helper builds
the arm. 250 nested arms need 646 KiB, below the parser's own worst case
(968 KiB); every later stage needs no more (measured with a probe program
bisecting the thread size, section 6). The other stages walk `match` as
they walk `if`, so their frames match `if`'s.

**Names.** The resolver defines every enum's variants right after the
items, so `Shape.Circle` resolves in a function before the enum. A field
access whose base is a name of an enum (not hidden by a local) is a variant
path: the enum is recorded as a type at its name, and the variant as a
value at the variant's name. A pattern names its enum the same way. Each
arm is a scope holding the names its pattern binds, immutable locals.

**Checking** (`efe_check::enums`).

- `enum_signature` records each variant's fields with their types.
- The base of a variant path types as nothing (its use is a type); a bare
  `Shape` as a value is an error. `Shape.Circle(r: …)` is checked as a
  struct construction is (`pair_args`, `bind_args`), and `Shape.Empty` as a
  value; either way the result is `Shape`, so one mistake doesn't cascade.
- `match_expr`: the value is typed, then each arm in order. A variant
  pattern must belong to the value's enum (or, for a value of unknown type,
  the enum the first variant pattern names); a variant matched before, or
  anything after `_`, is `Unreachable`; each named field must exist and be
  named once, and without `..` every field must be named; each binding gets
  its field's type. The arms' types join as `if`'s branches do. At the end,
  without `_`, every variant must be covered (`NotExhaustive`, listing up
  to three and a count).
- `compare_records`: `==`/`!=` with an enum or a struct on a side needs one
  type on both sides and a type whose fields all compare, found with a work
  list over the types (`uncomparable`); the first tensor field is named.
- `struct_cycles`: a depth-first search over struct-typed fields, with an
  explicit stack as `layer_cycles` has, reports a struct that reaches itself
  without passing through an enum, once per cycle, at the field that closes
  it.

**IR.** `enum @Shape { … }` lines follow the structs. `enum.new` names the
variant by its index in the layout and takes the fields in declared order.
`match` has one region per arm; an arm's `binds` are `(field index, value)`
pairs in field order, defined at the region's start like a `for`
variable. The printer defines those values in the arm's header, so names
stay in program order. The verifier checks every arm against the layout,
the binds against the fields (order and exact type), and coverage.

**Running.**

- `EnumVal { def, variant, fields }` behind an `Rc`. Its `Drop` takes its
  fields into a work list and, for every enum or struct held only there,
  takes that one's fields too: a chain of any length, through enums and
  structs, is freed in constant stack. `same_values` (Rust's `==` for
  values) and the program's `==` (`records_equal`) use work lists, and so
  does `value_text`.
- `enum.new` conforms each field to its type, as struct construction does,
  so an enum value's fields always have their types and `conform` checks
  only which enum a value is: no walk down a list at each call.
- `match` reads its value with `get` (which takes it on its last read), picks
  the first arm whose pattern matches, and binds the fields: moved out when
  the value has one owner (`Rc::try_unwrap`), cloned (an `Rc` each)
  otherwise. No arm matching, possible only for a value of unknown type, is
  a runtime error naming the expected enum and the value's type.
- The moves pass treats `match` as an `if` with one region per arm: the
  places live at its start are the union of each arm's, with the arm's
  binds killed, then the value is read whole. So an append in an arm, or
  through one (`st.out = match t { … }`), writes in place, as decision 135
  made it for `if`.
- `grad` with respect to a struct is already an error, so an enum's fields
  are never leaves; the tape's `detach` doesn't walk into enums, since a
  mark of a finished tape's generation is ignored.

## 4. Mathematical / Statistical Details

**Equality** (decision 149). For values `a` and `b` of one enum, `a == b`
holds when they are the same variant and each field pair is equal; for
structs, when each field pair is equal; for numbers, as the program's `==`
on two scalars (IEEE 754 equality after the usual type adoption), so
`-0.0 == 0.0` and `NaN ≠ NaN`. Hence `==` is not reflexive on a value with
a `NaN` field, exactly as on a float, and `a != b` is `¬(a == b)`. There is
no identity shortcut (comparing a value with itself still compares its
fields), since one would make `p == p` true for a `NaN` field.

**Coverage.** Without `_`, a `match` on an enum with variants `V` covers it
when the set of variants its arms name equals `V`. An arm is unreachable
when an earlier arm already matches every value it matches: here, an arm
after `_`, or an arm naming a variant an earlier arm named (variant
patterns bind but never test fields, so two arms of one variant match the
same values).

**Stack cost.** Measured, not computed: the smallest thread on which each
stage finishes, found by bisection to 8 KiB, on a debug build (section 6).
Per nested `match` the parser needs about 2.6 KiB, against 1.8 KiB per
nested `if`.

## 5. Design Decisions

The design is decisions 142–149. These choices were made while building.
Choices 1 and 2 are decided (decisions 150 and 151); 3–23 are accepted
after the owner's review on Linux (decision 152). The review found one
gap, for G2b (decision 153): a `_` arm after every variant is covered
compiles, though it can never match.

1. **Decided (decision 150): `match` is a keyword and `=>` a token;
   `enum` stays contextual.** The lexer freeze is lifted for these only.
   A contextual `match` would be ambiguous (`if match(x) {`); `enum` isn't,
   since it starts an item only when a name follows, as `struct` does.
   `examples/attention.efe` doesn't change, and the kinds added after it
   are covered by `tests/fixtures/later_tokens.efe`.
2. **Decided (decision 151): an arm's value is an expression.** An
   assignment or a `return`, statements in Efe, goes in a block:
   `List.Nil => { more = false; }`. Written without one, it is reported
   with the hint quoting it in a block, `` an assignment is a statement:
   put it in a block, as in `=> { more = false; }` ``, and the arm is
   skipped.
3. **A `match` needs at least one arm** (`match s {}` is a parse error with
   a hint), so the IR never has an empty `match`.
4. **A local hides an enum of its name:** `Shape.Circle` is then a field of
   the local, which the checker reports. Variants live under their enum
   only, so they never clash with other names.
5. **Variant definitions follow all the items** in the resolver's
   declaration list (they used to be "items in source order, then their
   insides"), so variant paths resolve anywhere.
6. **A binding named twice in one pattern** (`Rect(w: a, h: a)`) is the
   resolver's duplicate error; a field named twice is the checker's.
7. **Building a variant mirrors building a struct:** fields by name, the
   same pairing errors; `Shape.Empty()` and a bare `Shape.Circle` are
   errors with hints. A bare `Shape` is "an enum, not a value".
8. **Errors' places:** coverage at the matched value (as Rust), an
   unreachable arm at its pattern, a missing field at the pattern, an
   unknown one at its name.
9. **A repeated variant is unreachable** in G2a already: decision 147 names
   repeated literals and covered ranges, and a repeated variant is the
   same case.
10. **A value of unknown type is matched against the enum its first
    variant pattern names,** coverage included; at runtime another type
    is an error, `` this `match` matches a `Shape`, not `i64` ``.
11. **Arms join as `if`'s branches do,** with the message "the arms of
    `match` have different types", showing a literal's type as `{float}`
    as the `if` message does.
12. **`==` on gradual fields:** a field of unknown type compiles and is
    checked when the program runs; there, a tensor field is the checker's
    message, and two different types are "`==` compares two values of one
    type".
13. **Struct cycles are reported once per cycle,** at the field that
    closes it, naming the path (`` `A.b` → `B.a` ``).
14. **An enum that can't be built** (every variant contains it, or none
    exist) is not an error, as in Rust; no value of it can exist.
15. **Enums are not array items, `param`s, or `grad` targets;** a
    `buffer` may hold one. These follow from the existing rules (an array
    holds numbers, a `param` is trained); I added nothing.
16. **The IR prints binds in field order,** whatever the pattern's order;
    a field not bound isn't listed, so an arm header is unambiguous.
17. **The verifier requires each bind's type to be the field's exactly**
    and binds in strictly increasing field order.
18. **`conform` checks an enum value's enum only,** relying on
    construction having conformed its fields; this is what keeps a call
    taking a 1,000,000-node list from walking it.
19. **Enum fields are never detached from the tape.** Marks of an old
    tape's generation are ignored, and `grad` can't take a struct, so no
    gradient flows into an enum.
20. **Printing:** `Shape.Circle(r: 1.0)` and `Shape.Empty`, as built;
    strings inside print raw, as they already did inside structs.
21. **Two hints:** `s.r` on an enum says to match it, naming a variant
    with fields; `str(s)` on an enum or struct says `print` shows it.
22. **`parse_match` keeps a boxed pattern** across the arm's value and
    allows clippy's `boxed_local` there, for the stack (section 3).
23. **The fuzzer's distribution changes:** ten new statements (36–45) and
    a nested `match` (50, 51) shift the old ones' numbers, so a seed gives
    different programs than the owner's generator did. The old shapes are
    all still there.

**Alternatives not taken.** Positional variant fields (decision 142 chose
names). Lowering `match` to `if` chains (decision 145 chose an op the
backend can see). A recursive `Drop` with a depth limit (fails the
acceptance test). Conforming enum fields at each typed use (walks a list
per call).

## 6. Verification

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

All pass on Windows 11 with rustc 1.95.0: **838 tests** (785 with the
follow-ups alone, 784 at G1e). The release depth-limit tests pass, and so
do the stack tests in release.

| Crate | Tests | Change from the follow-ups |
|-------|------:|--------|
| lexer | 152 | +2: `match` a keyword and `enum` a name; the later-tokens fixture |
| parser | 159 | +10: `enums.rs` (7, decisions 150 and 151 among them), nested `match` on 1 MiB (3) |
| resolver | 108 | +7: `enums.rs` (6), 250 nested arms on 1 MiB |
| checker | 177 | +17: `enums.rs` (16), 250 nested arms on 1 MiB |
| IR | 48 | +8: the verifier (7), 250 nested arms on 1 MiB; the `enums` golden inside the constructs test |
| interpreter | 165 | +9: `enums.rs` (6), `moves.rs` (2), `limits.rs` (1) |
| CLI | 29 | unchanged |

**The acceptance test** (`efe_interp/tests/enums.rs`, debug build): a
1,000,000-node `List` is built in a loop, summed by a `while` over a
`match`, compared with another (equal) and with a longer one (not equal),
printed (1,000,000 `List.Cons(`, the text ending in a million `)`), and
dropped, in about 9 s.

**The stack** (debug, bisected to 8 KiB with a probe running each stage on
a thread of the given size):

| Shape | Parse | Through lowering, verifying, printing |
|-------|------:|------:|
| 250 nested `if` values | 449 KiB | 449 KiB |
| 250 nested `match` arms, first version | 1,095 KiB | 1,095 KiB |
| 250 nested `match` arms, now | 646 KiB | 646 KiB |
| 10,000 nested `match` (past the limit) | 646 KiB | n/a |

**The moves fuzzer** (with enums and `match`): 400 programs by default and
20,000 in release, all the same with moves on and off, every one lowering.

**Timing and results.** Release builds against `main` (`0dc3a5b`), each
binary launched once first. Both examples give `main`'s results exactly:
MNIST 94.95%, and Tiny Shakespeare's output byte-identical in every run
(losses 1.9564474 and 2.104634).

| Program | `main` | G2a |
|---------|-------:|----:|
| `mnist_mlp.efe`, median of 10 alternating | 7.26 s | 7.21 s |
| `tiny_transformer.efe`, G2a first | 212.4 s | 224.0 s |
| `tiny_transformer.efe`, `main` first | 210.5 s | 218.2 s |
| quick mode (300 steps), CPU median of 6 alternating, first series | 26.55 s | 27.11 s |
| quick mode, CPU median of 6 rotated, second series | 27.13 s | 27.52 s |

- **MNIST shows no difference.**
- **Tiny Shakespeare may be 1–2% slower; that isn't established, and no
  cause was found.** In the first quick series every G2a run was slower
  than every `main` run (by 0.56 s on the medians). Moving the new
  interpreter paths out of line changed nothing (27.91 and 28.13 s against
  27.25 s in a third series). The second series' ranges overlap (`main`
  26.69–28.38 s, G2a 26.78–27.98 s). The full runs were 7.7 and 11.6 s
  slower; single full runs of the same code have differed by up to 20 s.
- **A control: `main` plus only the follow-ups** (which change error
  messages, nothing on a hot path), against `main` and G2a, CPU medians of
  8 rotated rounds: a scalar loop 1.719 / 1.742 / 1.703 s, a 256×256
  matmul loop 0.992 / 0.977 / 0.992 s, calls taking a struct 1.297 / 1.297
  / 1.320 s, and the quick mode 27.13 / 27.26 / 27.52 s. Dispatch and the
  matmul kernel show nothing; Windows' CPU clock ticks every 15.6 ms, about
  1% of the small programs.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only;
PR #21's four jobs passed).

**Memory** (the owner's measurement on Linux): two 1,000,000-node lists
and their printed text peaked at about 600 MiB, a few hundred bytes per
node. Not a G2 requirement; noted for G3's memory model.

## 7. Related Docs

- `memory/MEMORY.md`: decisions 142–149 (the design) and the G2 split.
- `docs/implementations/2026-12-18-g1e-path-liveness-and-constants.md`:
  the path liveness `match` reuses (decision 135).
- `README.md`: "Name resolution", "Type and shape checking" (enums and
  `match`), "The IR", "What running does", "Grammar", "Token reference",
  "Depth limits", "Testing".

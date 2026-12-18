# Stage G1d: last-use moves and local constants that adapt

- **Date:** 2026-12-17
- **Status:** implemented and merged (PR #19); choices 1–14 accepted
  (decision 133), 15–20 from the review fixes accepted (decision 139)
- **Scope:** `efe_interp` (the move analysis, `moves.rs`; its use in
  `interp.rs`; `Value::Moved`; `Options::moves`; the decision-125 hint for
  untyped constants; `adapt`), `efe_check` (adaptive locals), `efe_ir` (the
  `adapt` op and its lowering), tests, README, `memory/MEMORY.md`.

## 1. Problem / Motivation

The small stage between G1c and the backend stage (decisions 122 and 128).
It has two items, and a gap found while planning it.

1. **Last-use moves.** G1a made `s = s + t` on a local append in place
   (decision 106). Building text through a helper or a struct field still
   copied at every step, which made it quadratic. The owner measured it: through a
   helper, 100k → 200k appends took 0.20 s → 0.71 s, against 0.024 s →
   0.044 s for a local. A backend written in Efe builds its output exactly
   that way, so decision 121 made this a blocker. The acceptance shapes are
   `out = emit(out, x)` and `st.out = st.out + p`, with tensors written the
   same way (`x = step(x)`, `st.w[i] = v`).
2. **Local constants that adapt.** `let mask = 0x3F; w & mask` with a `u32`
   `w` was a compile error, because a local `let k = 3;` was an `i64`
   (decision 40), while a top-level `let MASK = 0x3F;` adapts to each use.
   An immutable `let` of a constant expression now adapts too. `let mut`
   keeps a fixed type.
3. **The gap (item 0).** Planning found that the G1c hint (decision 125)
   missed an untyped top-level constant built with bit operators. With
   `let K = 1 << 7;` used with an `i8`, the error was "can't convert 128 to
   `i8`", without the hint.

The owner's answers to the plan, recorded as decisions 129–132:
- **Decision 129:** an adaptive local stays local, with a new `adapt` op.
  Hoisting it to a hidden global would move its evaluation to program
  start, and then `fn never() { let d = 1 / 0; … }` would fail before
  `main`.
- **Decision 130:** a use nothing types gets the default, `i64` or `f32`.
  A float expression is rounded once from `f64`, a deliberate change that
  the owner asked to record and test.
- **Decision 131:** only literals, operators and constants adapt, never a
  call. The record notes that a top-level `sqrt(2.0)` adapts while the same
  line in a function doesn't.
- **Decision 132:** untyped code follows the same rule. The differential
  test gains a value returned through `-> _`.

The owner's review (decision 133) accepted choices 1–14 and asked for two
fixes before merging:
1. **An integer constant computed with `/` is never a float.** `let q = 7 /
   2;` is 3, so `x * q` with an `f32` `x = 3.0` gave 9.0, while `x * (7 /
   2)` gives 10.5, and nothing warned. Used as a float, such a constant, local
   or top-level, directly or through a constant it names (`let r = q + 1;`),
   is now a compile error suggesting `7.0 / 2.0` or `f32(q)`. In untyped code
   it is a runtime error at the use. Integer uses don't change, and constants
   without `/` (`WARMUP`) still work with floats.
2. **A literal past `u64` fails to compile again.** On `main`, `let big =
   99999999999999999999;` didn't compile; on G1d it failed only when the
   `let` ran. It fails to compile again, in typed and untyped functions.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/checker.rs` (fixes) | `int_div`, `has_division`, `note_division_use`, `division_uses`: the integer-division error; `literal_ranges` rejects a weak literal past `u64` or below `i64`. |
| `crates/efe_check/src/error.rs` | `CheckErrorKind::IntegerDivision`. |
| `crates/efe_interp/src/value.rs`, `ops.rs`, `builtins.rs` (fixes) | `Tensor::idiv`: set by `/` on weak integers and carried like `bits`; `adopt` and `common_dtype` refuse to make it a float (`idiv_as_float`). |
| `crates/efe_interp/src/interp.rs` (fixes) | `provenance` replaces `returns_bits`: a constant's bit and division flags from its IR, following constants it names. |
| `crates/efe_interp/src/moves.rs` (new) | The move analysis: single reads ([`OWN`]), slot liveness ([`LAST_READ`]), fields replaced in a struct value ([`FIELD_OUT`], [`TAKE_BASE`]) or in a slot's struct ([`PLACE_OUT`]). |
| `crates/efe_interp/src/interp.rs` | A frame carries its function's moves. `get` moves a value on its last read. `local.get` takes the slot on its last read. `field` moves a field out of a struct held once, and `field_out`/`place_out` move one out to be replaced. Item 0: `returns_bits` marks a stored untyped constant built with bit operators. `adapt` is implemented here. The old pattern-based moves are gone. |
| `crates/efe_interp/src/value.rs` | `Value::Moved`, a field moved out to be replaced. |
| `crates/efe_interp/src/format.rs` | `Value::Moved`'s text, never printed. |
| `crates/efe_interp/src/lib.rs` | `Options::moves`, on by default. |
| `crates/efe_check/src/checker.rs` | `adaptive` locals: `bind_let` keeps an immutable, unannotated constant expression of an open number kind open; `constant_expr` is the rule. |
| `crates/efe_check/src/expr.rs` | A use of an adaptive local gets a fresh type of its kind, as a top-level constant's does. |
| `crates/efe_check/src/lib.rs` | `CheckOutput::adaptive_locals`. |
| `crates/efe_ir/src/ir.rs`, `print.rs` | `OpKind::Adapt`, printed `adapt %v : T`. |
| `crates/efe_ir/src/lower/mod.rs`, `lower/expr.rs` | A typed use of an adaptive local lowers to `adapt`; a weak use reads the value. |
| `crates/efe_interp/tests/moves.rs` (new) | The acceptance shapes: no copy, linear time, sharing, values read again, gradients, every program with moves on and off. |
| `crates/efe_interp/tests/lets.rs` (new) | Local constants: two types, bit operators, floats, sizes, where the value is computed, the deliberate `0.21`, errors at the use. |
| `crates/efe_interp/tests/untyped_bits.rs` | 200 let-bound masks, a value returned through `-> _`, the hint for a top-level bit constant. |
| `crates/efe_check/tests/check.rs`, `bits.rs` | The new rule. Old cases now use `let mut`, where a fixed type is what they test. |
| `crates/efe_ir/tests/programs/lets.efe` and `.ir` (new), `constructs.rs` | A golden for `adapt`. |
| `crates/efe_ir/tests/programs/values.ir`, `snapshots/tiny_transformer.ir` | Re-blessed: `let half = 0.5` and the sample's `let scale = 1_000.0` now adapt. |
| `crates/efe_ir/src/print.rs` | The doc example follows the snapshot. |
| `README.md` | Moves, local constants, the IR's `adapt`, tests, layout. |
| `docs/implementations/2026-12-17-g1c-conversions-and-interpolation.md` | PR #18's CI results. |
| `memory/MEMORY.md` | Decisions 129–132, this stage's state. |

## 3. Implementation Approach

### Item 0: the hint for an untyped bit constant

An untyped constant's initializer is lowered with typed `i64` ops (C3), so
no weak bit result exists at runtime to carry G1c's `Tensor::bits` flag.
`returns_bits(f)` walks the initializer's IR instead. A value counts if a
bit operator (`& | ^ << >> !`) computed it, or computed something it was
computed from, and the function returns such a value. The stored constant
gets the flag, and `global.get` passes it to the conversion that fails.

### Item 1: last-use moves

**What moving means.** Values are reference-counted: a tensor's storage, a
`str`'s bytes, a struct's fields. A write copies first when anything else
holds the value. Moving drops a reference at the point of its last use
instead of later, so the writer holds the only one. A moved slot is empty
(`None`), and a field moved out holds `Value::Moved`. Reading either is an
internal error, so a wrong analysis fails loudly instead of computing with
a stand-in. `analyze(f)` runs once per function and gives a flag per value.

- **`OWN`: a value read once moves into its reader.** It must have exactly
  one reader, which lists it once, at the loop depth of its definition. A
  `for` body, and a `while` condition and body, add one level. So the read
  runs at most once per definition.
  - `get` then takes the value out of the frame instead of cloning it.
  - That covers call arguments (into the callee's parameters), parameters,
    the left side of `+`, `x[i] = v`'s base, `local.set`, `return`,
    `yield` and the rest. It replaces G1a's adjacency patterns.
- **`LAST_READ`: a slot's last read takes its value.** Backward liveness
  over the regions:
  - `local.get` generates, `local.set` kills, `return` and `unreachable`
    leave nothing live;
  - `if` joins its branches, `yield` and `condition` continue at their
    region's exit.
  - A `local.get` is a last read if its slot isn't live just after it.
- **`FIELD_OUT` and `TAKE_BASE`: a field about to be replaced.** The base
  of `field %b.f` may have exactly one other reader: a later
  `field_set %b.f` in the same region, at the same depth. Then the read
  moves the field out of `%b` (copy-on-write if `%b` is shared), and the
  `field_set` takes `%b` and refills the field. That is `st.w[i] = v` and
  the inner levels of `st.a.out = …`.
- **`PLACE_OUT`: a field replaced in the slot's struct.** In
  `st.out = st.out + p`, the right side reads `st.out` while `st` stays in
  its slot, because the assignment reads `st` again.
  - A read `local.get $st` then `field`s, each read only by the next, names
    a path, here `[out]`. If it is not the slot's last read, a forward scan
    of the rest of the region looks for the next access to that path.
  - The scan succeeds at the `local.set $st` whose value replaces the path,
    or a path above it.
  - It fails at a read of `$st` that could see the path, a nested region
    touching `$st`, or the end of the region.
  - Two helpers do the bookkeeping: `observed` finds the paths a
    `local.get` lets its readers see, and `replaced` finds the paths a
    `local.set` writes.
  - On success the read drops the value read so far, then moves the field
    out of the slot's struct (copy-on-write on the way down, only where
    shared).
- **Fields of a struct held once move out.** `field` on a struct it owns
  alone (`Rc::try_unwrap`) moves the field instead of cloning it.

With these, each shape keeps one reference:
- **`out = emit(out, x)`:** the get is the slot's last read, the argument
  moves into the parameter, the parameter moves into `+`, the result moves
  into `return` and then into the slot.
- **`x = step(x)`:** the same, and inside `step`, `let mut y = x;` moves
  the parameter and `y[0] = …` writes in place.

### Item 2: local constants that adapt

- **Checker.** In `bind_let`, an immutable `let` qualifies when:
  - it has no annotation;
  - its value passes `constant_expr`: number literals, parentheses, unary
    and arithmetic or bit operators, and names of constants or adaptive
    locals;
  - its type is a scalar of a number kind whose variable is still open (no
    suffix or context fixed it).
  Then the `let` keeps the type open, and `adaptive` records it with its
  kind. Each use's type is a fresh variable of that kind, exactly as for an
  untyped constant (`const_use`). The value's own variable is never unified
  with anything, so the checker lists it as weak (C4).
- **IR.** The value lowers as weak ops (`const 63 : _`), evaluated where the
  `let` is. A use whose type is known lowers to `adapt %v : T`; a use no
  context types reads `%v`.
- **Interpreter.** `adapt` is `global.get`'s conversion of an untyped
  constant, split out. It marks the value weak and adopts the use's type:
  - an integer the type can't hold is an error at the use;
  - so is a float too large for it (decision 85);
  - a bit result gets the decision-125 hint, from the weak value's own flag.

### The two review fixes

- **The compile error.** An integer constant whose value a `/` computed is
  recorded in `int_div`. That covers a top-level untyped constant of kind
  `Number` or `Int`, and an adaptive local not of kind `Float`, either with
  a `/` in its expression (call arguments included) or naming such a
  constant. Each use's type variable is noted. When inference is done, a
  use whose type is a float, or still open but of float kind (`q * 1.5`,
  `sqrt(q)`), is an `IntegerDivision` error: "`q` is an integer computed
  with `/`, which rounds toward zero, so it can't be used as `f32`", hint
  "write the division with floats, as in `7.0 / 2.0`, or convert it:
  `f32(q)`". An explicit `f32(q)` takes any number, so it never unifies the
  use with a float.
- **The runtime error.** Untyped code has no types to check, so the value
  carries a flag, as `bits` does for decision 125.
  - `/` on two weak integers sets `Tensor::idiv`, and any weak integer
    computed from such a value keeps it.
  - `adopt` (a weak value taking a type) and `common_dtype` (two weak
    values whose result is a float) refuse a flagged value with "an integer
    computed with `/` can't become `f32`: integer division rounds toward
    zero". `convert`, an explicit `f32(q)`, accepts it.
  - A top-level constant's initializer runs typed `i64` ops, so its flags
    come from its IR: `provenance` walks it, now also through the constants
    it names. That also gives `let K2 = K + 0;` the bit hint, which it
    lacked.
- **The literal bound.** `literal_ranges` used to skip weak literals except
  those past `i128`. A weak literal whose type, after defaults, is an
  integer type, and which lies past `u64::MAX` or below `i64::MIN`, fits no
  integer type, so it is now an error while compiling. A literal of a float
  type variable (`x * 99999999999999999999` with `E: float`) isn't weak and
  isn't checked.

## 4. Mathematical / Statistical Details

**Why each loop needs one or two extra passes.** Slot liveness is a gen/kill
problem. Since the IR has no `break` or `continue`, a region with exit set
`X` has an entry set of the form `F(X) = G ∪ (X ∩ P)`. Here `G` holds the
slots read before any write, and `P` the slots some path leaves unwritten.

- **`for`.** The head's live set `H` must satisfy `H = A ∪ F(H)`, with `A`
  live after the loop. Substituting gives `H = A ∪ G ∪ (H ∩ P)`. Its least
  solution is `H = A ∪ G`, which is `A ∪ F(A)`: one evaluation of the body.
- **`while`.** The head of a `while` (before its condition `C`) satisfies
  `H = C(A ∪ B(H))`. Starting from `H₀ = C(A)`, one step gives `H₁`. A
  second step adds nothing, because everything `B(H₁)` adds beyond `B(H₀)`
  is already in `B(H₀)` (the same `G ∪ (X ∩ P)` argument). So `H = H₁`.
- **Marking.** Each loop is then marked in one more pass with the exact
  exits. A depth-`d` nest costs `O(d · size)` passes in the worst case,
  never `2^d`. A program with loops nested 120 deep, alternating `for` and
  `while`, runs in 0.034 s.

**Copies.** `Stats::copies` counts each time a tensor's storage or a
`str`'s bytes had to be copied before a write. Over `n` steps a shape that
copies each time moves `Θ(n²)` bytes, and one that doesn't moves `Θ(n)`. So
`copies = 0` at 100,000 steps is the deterministic acceptance check, and the
time ratio (section 6) the measured one.

**The deliberate value change.** `let t = 0.1 * 0.1 + 0.2;` used to compute
`f32(f32(0.1) · f32(0.1)) + f32(0.2)`, rounding at each step: 0.21000001.
Now the whole expression is computed in `f64` (0.21000000000000002) and
rounded once to `f32`: 0.21, as a top-level constant has always done.
Rounding once from `f64` is at least as accurate as rounding each step.

- **An expression with an operator can differ.** The operands round
  differently too: `0.1 * 0.1` gives 0.010000000707805 with `f32`
  operands, and 0.009999999776482582 (the `f32` nearest 0.01) from `f64`.
- **A lone literal practically never differs.** Rounding a decimal to `f64`
  and then to `f32` gives what rounding it to `f32` directly gives, unless
  the decimal lies within half an `f64` unit of the midpoint between two
  `f32` values. The sample's `1_000.0`, exact in both, is unaffected.

## 5. Design Decisions

The design is decisions 122 and 128–133. Choices 1–14 were made while
building and are accepted (decision 133); choices 15–20 come from the
review fixes and are accepted too (decision 139).

1. **Item 0 takes the bit flag from the IR** (`returns_bits`), since an
   untyped constant's initializer runs typed `i64` ops. The alternative,
   lowering untyped initializers weak, would change every untyped constant's
   runtime path.
2. **Moves are interpreter-private:** `efe ir` is unchanged by item 1. A
   backend has its own memory model.
3. **`OWN` is per value, not per read:** one reader, which lists it once, at
   the same loop depth. A value read twice is shared at both reads, even
   where the second is the last. The special case that matters, a field
   read and then replaced, has its own flags (`FIELD_OUT`, `TAKE_BASE`).
4. **`PLACE_OUT` scans forward within one region** for the assignment
   replacing the path. A read in a branch, with the assignment after the
   branch, isn't moved (`st.out = if c { st.out + p } else { q }`); it copies.
5. **The approximations are safe ones.** A read the analysis can't
   classify counts as reading everything, and a write it can't classify as
   replacing nothing. That costs a copy, never a wrong value.
6. **`Value::Moved` marks a hole.** Reading it through `field` is an
   internal error. A whole-struct read of a hole is impossible by
   construction and isn't checked at runtime. The on/off test is the guard.
7. **`Options::moves`** (public, on by default) turns moving off, for that
   test. Off, nothing moves at all, not even G1a's appends.
8. **The acceptance tests.**
   - No copy at 100,000 steps for six shapes: a local, a helper, a field, a
     nested field, a tensor through a helper and a tensor field. With moves
     off each copies at least 99,999 times.
   - A 10k → 40k ratio under 8 for the four text shapes.
   - Every IR test program and the three examples without data print the
     same with moves on and off.
9. **The constant-expression rule is syntactic.** It admits number
   literals, parentheses, unary `-` and `!`, the arithmetic operators (`+ -
   * / % **`), the bit operators, and names of top-level constants or
   adaptive locals. Comparisons give a `bool`, and `@` and `.*` work on
   tensors, so they don't qualify. Sizes (`D`) don't either: they come from
   arguments.
10. **The type must still be an open variable of a number kind,** and a
    scalar. A suffix (`0x3F_i64`), an annotation or a context that fixed it
    keeps the `let` fixed.
11. **An adaptive local's value is weak, not typed `i64`.** So it holds
    `u64` values (`let all = 0xFFFF_FFFF_FFFF_FFFF;` serves a `u64`), where
    a top-level constant, computed in typed `i64`, fails at program start.
    A literal past `u64` is an error when the `let` runs ("too large for
    any integer type"), as in untyped code. The same weakness is what gives
    the untyped mirror and the `-> _` case for free.
12. **A use nothing types reads the weak value directly,** with no `adapt`.
    It prints with the weak default (`i64`, or `f32` for a float), as the
    owner chose (decision 130).
13. **A value a use can't hold is an error at that use, when the program
    runs** (`let k = 300;` meeting a `u8`), as for a top-level constant. A
    `let mut k = 300;` stays a compile-time `i64`.
14. **The checker tests that encoded decision 40's old local rule** now
    test it with `let mut`: `let s = 2; s` in an `i32` function, `let k = 3`
    being weak, and the two literals past `i64`.

15. **In untyped code the division rule covers any `/` of two untyped
    integers, not only constants.** The runtime flag can't tell a
    constant's `/` from an inline one. So untyped `x * (7 / 2)` with an
    `f32` `x`, 9.0 on `main`, is now the same error, where typed code gives
    10.5. That keeps decision 125's property: untyped code gives typed
    code's value, or fails with a hint. Limiting it to constants would need
    the IR to mark them.
16. **"Used as a float" is the use's settled type:** a float type, or an
    open variable of float kind. A use nothing types gets `i64` and prints
    as an integer, as before.
17. **"Computed with `/`" is syntactic:** any `/` in the constant's
    expression or a call's arguments in it, or a constant it names. A
    float-kind constant (`7.0 / 2`) divides floats and isn't one.
18. **The untyped refusal sits in `adopt` and `common_dtype`,** the two
    places a weak integer becomes a float. `convert`, the explicit
    conversion, accepts it.
19. **`provenance` follows named constants,** for the bit hint too
    (`let K2 = K + 0;`).
20. **The literal bound covers inline weak literals as well as `let`s**
    (`u + 99999999999999999999` in untyped code no longer compiles; it was
    a runtime error), and negative literals below `i64::MIN`.

**The top-level and local rules differ** (decision 131). A top-level `let C
= sqrt(2.0);` adapts, because its rule looks at the type: a scalar of an
open number kind. The same line in a function doesn't, because its rule
looks at the expression, and a call is not a constant expression. The
difference never passes silently: `w * c` with a `bf16` `w` is a compile
error ("`*` needs one element type on both sides, but these are `bf16` and
`f32`"). A test pins both.

**TODOs:**
- Moving across branches (choice 4).
- Making top-level untyped constants weak like local ones, so `u64` masks
  work at top level (choice 11).
- Both need the owner's decision.

## 6. Verification

Run on Windows 11 with rustc 1.95.0:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
```

All pass: **779 tests** (762 after G1c; 777 before the review fixes). The release depth-limit test, the
parser, checker and IR stack suites, and `moves.rs` also pass in release.

| Crate | Tests | Change |
|-------|------:|--------|
| lexer | 150 | unchanged |
| parser | 149 | unchanged |
| resolver | 101 | unchanged |
| checker | 159 | +2: the adaptive-let rule, the integer-division error (the literal bound joins an existing test) |
| IR | 40 | unchanged: the `lets` golden runs in `constructs.rs` |
| interpreter | 151 | +15: `moves.rs` (6), `lets.rs` (5), `untyped_bits.rs` (+4) |
| CLI | 29 | unchanged |

**The owner's measurement** (release, best of 5, 0.010 s of it process
start). The local's figures repeat G1a's linear append:

| Shape | G1c: 100k → 200k | G1d: 100k → 200k |
|-------|------------------|------------------|
| local, `out = out + "x"` | 0.035 → 0.063 s | 0.031 → 0.052 s |
| helper, `out = emit(out, "x")` | 0.267 → 0.800 s (3.0×) | 0.061 → 0.115 s (1.9×) |
| field, `st.out = st.out + "x"` | 0.216 → 0.760 s (3.5×) | 0.038 → 0.065 s (1.7×) |

**Snapshots.** The sample's IR changed as planned: `let scale = 1_000.0;`
is now `const 1000.0 : _` with an `adapt … : f32` at each of its two uses.
`values.ir`'s `let half = 0.5;` changed the same way. Everything else is
renumbering. The sample's type snapshot didn't change: it lists top-level
items only, not locals.

**Timing and results.** Release builds, against `main` (the G1c build),
each binary launched once first. Both examples give `main`'s results
exactly:

| Program | `main` | G1d | Result |
|---------|-------:|----:|--------|
| `mnist_mlp.efe`, median of 10 alternating | 7.71 s | 7.96 s | 94.95% on both |
| `tiny_transformer.efe`, G1d first | 231.3 s | 236.6 s | byte-identical output |
| `tiny_transformer.efe`, `main` first | 224.9 s | 235.0 s | byte-identical output |

- **MNIST shows no difference.** The pair-by-pair gaps go both ways (from
  -0.25 s to +0.86 s) and average +0.06 s.
- **Tiny Shakespeare may be about 1% slower; that isn't established.** The
  quick mode (300 steps, about 29 s) allows more pairs:
  - **8 alternating pairs by wall time:** G1d was 0.36 s slower on average
    (1.2%), slower in 6 pairs, equal in 1, faster in 1 (t ≈ 3.3).
  - **6 rotations measuring CPU time:** medians `main` 28.70 s, G1d
    28.67 s, and G1d with moves off 29.81 s.
  - **Reading:** moving makes the run faster than the same binary without
    it, so any gap between `main` and G1d comes from elsewhere: other code
    or layout. The machine was noisy in these series too (one run in each
    rotation took 36–52 s).
  - The full runs above, slower by 5.3 s and 10.1 s, sit within the 20 s
    that single runs of the same code differ by.
- **The cause isn't known.** I didn't profile. No per-op cost in G1d
  explains 1%: each operand read checks one flag in a vector.

**After the review fixes,** one run of each, release: MNIST 94.95% in
7.2 s and Tiny Shakespeare in 225.8 s, each output byte-identical to
`main`'s.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-17-g1a-ir-contract-and-str.md` (decision
  106, choice 19: the quadratic shapes), `2026-12-17-g1b-bit-operations.md`
  (choice 17: untyped bit constants), `2026-12-17-g1c-conversions-and-interpolation.md`
  (decision 125: the hint).
- `README.md`: "Type and shape checking" (local constants), "What running
  does" (moves), "What the IR is" (`adapt`), "Testing".
- `memory/MEMORY.md`: decisions 40, 121, 122, 125, 128–132.

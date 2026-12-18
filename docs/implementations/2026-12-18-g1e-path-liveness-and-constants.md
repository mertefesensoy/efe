# Stage G1e: path liveness, weak kinds in the IR, and constants

- **Date:** 2026-12-18
- **Status:** implemented and merged (PR #20, `0dc3a5b`); all 11 choices
  accepted (decisions 140 and 141)
- **Scope:** `efe_interp` (the move analysis rewritten as one backward
  liveness pass over field paths; the owner's fuzzer as a test; weak
  top-level constants at runtime), `efe_check` (`Dt::Weak`; constant values
  while compiling, `consts.rs`), `efe_ir` (weak types in lowering and the
  text), README, `memory/MEMORY.md`.

## 1. Problem / Motivation

A short stage between G1d and G2 (enums and `match`). The owner scoped it
with five items (decision 134) and answered the plan's questions (decisions
135–138):

1. **Moves for state passed through a struct.** `fn step(st: St) -> St {
   St(out: st.out + "x", n: st.n + 1) }` took 0.30 → 0.88 s for 100k →
   200k steps, because `st` is read twice (G1d's choice 3). Fields each read
   only once should move. The acceptance is this shape and its `let n =
   st.n + 1;` version in linear time.
2. **Moves across branches** (G1d's choice 4), including `st.out = if c {
   st.out + p } else { q }`; G2's `match` will use the same path. Decision
   135: one backward liveness pass over field paths, which also fixes item 1.
   - **Acceptance:** G1d's six shapes still make no copy, the new shapes
     run in linear time, the on/off test passes, and the owner's fuzzer
     (`movefuzz.rs`) becomes a test.
   - **Edges to test:** reading all of `st` keeps every `st.…` path live,
     assigning `st.inner` ends `st.inner.s`, and a value the next loop
     iteration needs never moves.
   - **Also reported:** the pass's own time on a large file.
3. **Top-level constants weak like local ones** (G1d's choice 11 TODO), so
   `let ALL = 0xFFFF_FFFF_FFFF_FFFF;` works with a `u64`. Decision 136
   covers integers and floats, and adds a requirement: weak values must not
   print as `_` in the IR, which already means "type unknown". The backend
   needs the kind.
4. **Constant errors while compiling.** When a constant's value is known
   while compiling and a typed use can't hold it, report it then, as
   `x + 300` already is: `let k = 300;` used with a `u8`, `let full = !0;`
   with a `u32`. Decision 137 adds:
   - integers and floats, reusing the literal range check's code so the two
     can't drift;
   - `1e39` as `f32` refused, while `1e-50` stays allowed and gives 0.0, as
     `x * 1e-50` does;
   - a value depending on a constant computed by a call keeps the runtime
     check.
5. **The test suite's peak memory on Windows,** measured again on G1e's
   final suite the same way as in G1b (decision 138). If a rebuild still
   adds about 3 GiB, the README gets a line: build before a long training
   run, or limit cargo's parallel jobs with `-j`.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/moves.rs` | Rewritten: one backward liveness pass over places (a slot or a value, and a field path in it). It gives each op the values whose last use it is, `LAST_READ`, `FIELD_OUT` and `PLACE_OUT`. A unit test times it on a large function. |
| `crates/efe_interp/src/interp.rs` | `Frame::at`, the op running now, so `get` takes a value at its last use. The `TAKE_BASE` special case is gone. `provenance` is gone: weak constants carry their own flags. |
| `crates/efe_interp/tests/movefuzz.rs` (new) | The owner's fuzzer: 400 random programs by default (`EFE_MOVEFUZZ` for more), each with moves on and off. |
| `crates/efe_interp/tests/moves.rs` | Three more acceptance shapes (state through a struct, with a `let`, a field in a branch), and the edges of path liveness. |
| `crates/efe_interp/tests/lets.rs` | Typed uses that can't hold a known value are compile errors now; untyped ones still fail at the use. A weak top-level constant holds `u64` values. |
| `crates/efe_interp/tests/untyped_bits.rs` | The bit hint, while compiling in typed code and when running in untyped code. |
| `crates/efe_check/src/ty.rs` | `Dt::Weak(WeakKind)`, written `{integer}` or `{float}`. |
| `crates/efe_check/src/expr.rs`, `infer.rs`, `ops.rs` | `Dt::Weak` where `Dt::Unknown` is handled (the checker never makes one). |
| `crates/efe_check/src/consts.rs` (new) | A constant's value while compiling, mirroring the interpreter's weak arithmetic, or giving up. |
| `crates/efe_check/src/checker.rs` | `const_vals`, `note_value`, `has_bits`, `constant_ranges`; `float_overflows` and the new `value_overflows` share `narrow_overflows`. |
| `crates/efe_check/src/lib.rs` | The `consts` module. |
| `crates/efe_check/tests/check.rs` | Constant values against typed uses. |
| `crates/efe_ir/src/lower/mod.rs`, `lower/func.rs`, `lower/expr.rs`, `types.rs` | A weak value's type is `Dt::Weak` of its kind. An untyped constant's initializer is weak (no more `i64`/`f64`). `weak_or_unknown`. |
| `crates/efe_ir/tests/constructs.rs`, goldens, `snapshots/tiny_transformer.ir` | `{integer}`/`{float}` where weak values printed `_`, and untyped constants' types. |
| `README.md`, `memory/MEMORY.md` | This stage. |

## 3. Implementation Approach

### Item 1 and 2: one backward liveness pass over places

**Places.** A place is a root and a field path in it:
- `Slot(s)`: what later readers observe of a variable;
- `Held(s)`: whether a variable is read again at all before it is written;
- `Value(v)`: an SSA value, present as a key while it is held, with the
  paths observed.

Being *held* and being *observed* differ. A `local.get` that only writes the
struct back with a field replaced observes none of its paths, but it still
needs the struct in the variable. The first version merged the two, and two
moves tests caught it as internal errors.

**The pass.** It walks each region backward, computing what is live before
each op from what is live after:
- **Definitions** kill their value.
- **`local.set`** ends the variable's hold. It also kills the paths it
  replaces (`replaced`), and turns a live path holding a replaced one into
  its other fields (`kill_written`): after `st.out = …`, a read of all of
  `st` sees the new `out`, so the old one is dead. The struct's layout gives
  the other fields; without it the holding path stays, which is safe.
- **`local.get`** marks the variable held and generates the paths its
  readers observe (`observed`, from G1d), or a chain's path.
- **A read of a value** marks it held and generates what it reads: the
  whole, a field path (`field`), or every field but one (a `field_set`'s
  struct).
- **Branches** join, `return` leaves nothing live, and `yield` and
  `condition` continue at their region's exit.

**Decisions, made in the marking pass:**
- **A value's last use takes it.** If no place of value `v` is live after
  op `u`, and `u` names `v` once, `u` takes `v`. This replaces G1d's
  "one reader" (`OWN`) and its `TAKE_BASE` case, and also covers a value
  read twice whose second read is the last.
- **`LAST_READ`:** the variable isn't held after its `local.get`.
- **`PLACE_OUT`:** a chain read (`local.get` then `field`s) whose path no
  live path overlaps, where the variable is still held.
- **`FIELD_OUT`:** a `field` of a value whose path no live path of that
  value overlaps, where the value is still held. This is `st.out` in
  `St(out: st.out + "x", n: st.n + 1)`: the read of `st.out` is its path's
  last use, though `st` is read again.

**Loops.** The pass is still gen/kill per place, so the closed forms of G1d
hold: one extra pass for a `for`, two for a `while`, linear in nesting
depth (section 4).

**The interpreter.** The `Frame` records the op running (`at`). `get` takes
a value when `moves.takes(at, v)` holds, which is a short list per op.
`FIELD_OUT` and `PLACE_OUT` run as in G1d. The pass is the only source of
moves.

### Item 3: weak constants and `{integer}` / `{float}`

- **The new element type.** `Dt::Weak(WeakKind)` is made only by lowering,
  from the checker's weak values: `ty_at` maps a weak span's default type
  to `{integer}` or `{float}`. `Dt::Unknown` (`_`) stays for what nothing
  knows. Where lowering and the runtime-check rule asked "is this
  `Dt::Unknown`?" they now ask `weak_or_unknown`.
- **Untyped constants.** An untyped constant's initializer used to be
  lowered with types widened to `i64`/`f64`. It now uses the ordinary weak
  types: the checker never unifies the initializer's own type variables
  with anything (each use gets a fresh one), so they are weak.
  - The global's type is weak too (`global @WARMUP: {integer} untyped`),
    and at runtime its value is a weak value, as a local constant's is.
  - So `ALL` holds `u64` values, and `9223372036854775807 + 1` is a `u64`
    instead of an overflow at start.
  - The operators set the bit and division flags themselves, so the IR walk
    that recovered them (`provenance`) is gone.

### Item 4: constant values while compiling

- **`consts::eval`** computes the value an untyped constant or an adaptive
  local will have, from literals, parentheses, unary `-` and `!`, the
  arithmetic and bit operators, and names of constants with known values.
  It mirrors the interpreter's weak arithmetic (section 4), or gives up.
  Giving up covers a call, an overflow, a division by zero, a negative
  power, and a shift count out of range: the run checks those, where they
  happen. So `fn never() { let d = 1 / 0; … }` still compiles.
- **Uses.** Each use of a constant with a known value is recorded with its
  type variable. When inference is done, `constant_ranges` checks the uses
  whose type is a known number type:
  - an integer outside an integer type's range: "`k` is 300, and `u8`
    holds only 0 to 255", with the decision-125 hint when bit operators
    built the value;
  - a number past a float type's finite range: "`big` is 1e39, beyond the
    finite range of `f32`", with the literal check's hint.
  - The error kind is the literal check's (`LiteralRange`). A use already
    reported for integer division isn't reported twice.
- **Shared with literals.** The float test shares the table of halfway
  points with the literal check (`narrow_overflows`). For `f32` and `f64`,
  a literal is tested by parsing its digits and a constant by its `f64`
  value, as the run converts it.

## 4. Mathematical / Statistical Details

**Liveness per place is still gen/kill.** Every op acts on each place
alone:
- a read generates it;
- a definition, a write of a path holding it, or the end of a variable's
  hold kills it;
- `kill_written` replaces a path holding the written one by a fixed set of
  other paths, which is still a per-place rule given the layout.
So each region's transfer function has the form `F(X) = G ∪ (X ∩ P)`, and
the closed forms of G1d's section 4 apply unchanged: the head of a `for` is
`after ∪ F_body(after)`, and a `while` needs one more pass.

**The constant evaluation mirrors the run.**
- A weak integer is exact in `i128`. A result outside `[i64::MIN,
  u64::MAX]` gives up, as the run's overflow error would stop it.
- The run stores a weak integer as an `i64` when it fits and as a `u64`
  otherwise. That decides `!x`: `!x` in two's complement for an `i64`, and
  `x XOR (2^64 − 1)` for a `u64`.
- It decides `x << c` too: the low 64 bits of `x · 2^c`, read back in the
  storage type, and `>>` is arithmetic on an `i64`, logical on a `u64`. A
  count outside `0..64` gives up.
- `/` and `%` truncate toward zero (Rust's `checked_div` and
  `checked_rem`); zero gives up.
- A weak float is an `f64`, and a weak integer meeting one converts by
  `as f64`.

**Float overflow.** A constant's value `v` is an `f64` that the run converts
to the use's type `d`:
- for `f32`, `v` overflows when `(v as f32)` is infinite and `v` finite;
- for the narrow types, when `|v|` lies past the halfway point `h_d` between
  `d`'s largest finite value and the next step up, or on it when that tie
  rounds up (G1b's table, now shared);
- `1e-50` rounds to 0.0 and is allowed, as underflow always was.

## 5. Design Decisions

The design is decisions 134–138. The choices below were made while
building. Choice 11 is accepted (decision 140), and `{integer}` stays
(choice 6, decision 140); after the owner's review on Linux, choices 1–10
are accepted too (decision 141):

1. **Held versus observed.** Taking a whole variable or value needs it
   unheld; moving a field out needs only that field's path unobserved.
   Merging the two was the first version's bug.
2. **Paths can be subtracted** (`kill_written`), using the layout. Without
   it, `st.out = st.out + "c"; whole(st)` copied each pass, because the
   later whole read kept the old `out` live. That case is in the tests:
   no copy. When `st` is really shared (`keep = st`), it copies.
3. **A value's last use takes it,** per use (a short list per op, read with
   the op running), not only a value read once. Values read twice by one
   op are never taken.
4. **A slot's chain read** (`local.get` then `field`s) is still a slot
   place, as in G1d. A struct value's field is a value place.
5. **The fuzzer is kept as given,** but for its count (400 by default,
   `EFE_MOVEFUZZ` for more) and the dump of programs to `/tmp`.
6. **`{integer}`, not `{int}`.** The owner asked for `{int}` and `{float}`
   "as the checker's messages do", and the messages write `{integer}` (and
   `{float}`), so the IR does too. If `{int}` is preferred, it is one line
   in `write_dt`.
7. **Every weak value gets its kind in the IR,** not only constants: a weak
   literal (`print(7)` is `const 7 : {integer}`) and a weak tensor (`ones(O)`
   with nothing around it is `tensor[{float}; O]`).
8. **An untyped constant's IR type is weak** (`global @WARMUP: {integer}
   untyped`). Its initializer computes weakly, so its value is the same
   for integers in `i64`'s range and for every float, while `u64` values
   now work.
9. **The evaluation gives up rather than guess.** Anything the run would
   stop on is left to the run, where it happens. That includes `1 / 0` and
   an overflow, which therefore never become compile errors, so decision
   129's `never()` still compiles.
10. **Messages.** "`k` is 300, and `u8` holds only 0 to 255", and "`big`
    is 1e39, beyond the finite range of `f32`" with the literal's hint. An
    integer value shows as an integer; a float plainly unless that is long
    (then `1e39`). The kind is `LiteralRange`.
11. **Explicit conversions aren't checked while compiling** (`u8(k)` with
    `k = 300` still fails when it runs). The owner's item named uses, and
    a conversion's argument isn't typed by its target. *Accepted (decision
    140):* an inline `u8(300)` is already a runtime error, so `u8(k)`
    matching it is consistent. If explicit conversions are ever checked
    while compiling, literals and constants change together.

**A behaviour change to know** (noted at the owner's review, decision 141):
a typed use in a dead branch now fails to compile. With `let k = 300;` and
a `u8` `x`, `if false { print(x + k); }` is "`k` is 300, and `u8` holds only
0 to 255", as `if false { print(x + 300); }` already was. On `main` before
G1e it ran, since the conversion that fails is never reached. Checked on
the G1d and G1e builds.

**TODO:** none new. G1d's choices 15–20 are accepted (decision 139).

## 6. Verification

Run on Windows 11 with rustc 1.95.0:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
$env:EFE_MOVEFUZZ = "20000"; cargo test --release -p efe_interp --test movefuzz -- --nocapture
```

All pass: **784 tests** (779 after G1d). The release suites (limits, moves,
movefuzz, and the parser, checker and IR stacks) pass too. The fuzzer at
20,000 programs: 20,000 same output, 0 different.

| Crate | Tests | Change |
|-------|------:|--------|
| lexer | 150 | unchanged |
| parser | 149 | unchanged |
| resolver | 101 | unchanged |
| checker | 160 | +1: constant values against typed uses |
| IR | 40 | unchanged (assertions moved to `{integer}`/`{float}`) |
| interpreter | 155 | +4: the fuzzer, the edges, weak top-level constants, the pass's timing (unit) |
| CLI | 29 | unchanged |

**The shapes** (release, best of 3, process start included):

| Shape | G1d: 100k → 200k | G1e: 100k → 200k |
|-------|------------------|------------------|
| `st = step(st)`, `St(out: st.out + "x", n: st.n + 1)` | 0.355 → 1.031 s (2.9×) | 0.155 → 0.299 s (1.9×) |
| the same with `let n = st.n + 1;` | 0.368 → 1.080 s (2.9×) | 0.152 → 0.292 s (1.9×) |
| `st.out = if … { st.out + "p" } else { st.out + "q" }` | 0.299 → 0.857 s (2.9×) | 0.095 → 0.177 s (1.9×) |
| `st = St(out: st.out + "x", n: st.n + 1)` in a variable | 0.123 → 0.219 s | 0.114 → 0.229 s |

**The pass's own time,** on one generated function of 4,023 lines and
29,129 values (struct writes and reads, appends, branches and loops nested
up to four deep): 20 ms in release, 163 ms in debug. A program with loops
nested 120 deep runs in 0.043 s.

**Goldens.** Every change in the IR goldens and the sample's snapshot is
one of the substitutions `_` → `{integer}`/`{float}` (a weak value, a weak
tensor's element type) or `i64`/`f64` → `{integer}`/`{float}` (an untyped
constant and its initializer). A diff ignoring those substitutions is empty.

**Memory** (decision 138), measured as G1b's was: each test binary sampled
every 20 ms, and the whole machine's committed and physical memory every
250 ms. Windows 11, 2026-12-18, 61 test binaries.

| What | G1b (2026-12-17) | G1e |
|------|------------------|-----|
| Largest test binary, committed | 258 MiB (`efe_interp` `errors`) | 258.6 MiB (the same) |
| Next largest | 76 MiB or less | 90.9 MiB (`efe_parser` `stack`), then 54.4 MiB |
| The built suite, added to the machine | +0.30 GiB committed, +0.37 GiB physical | +0.80 GiB committed, +0.59 GiB physical (100 s) |
| A rebuild first, added | +3.05 GiB committed, +1.14 GiB physical (263 s) | +6.06 GiB committed, +4.43 GiB physical (330 s) |
| The same rebuild with `-j 2` | not measured | +0.76 GiB committed, +0.92 GiB physical (308 s) |

- **How the rebuild was forced,** so the next measurement can repeat it:
  from the repository's root, `cargo clean --profile dev -q` (which removes
  `target/debug` and keeps `target/release`), then `cargo test --workspace
  -q` under `syspeak.ps1`. So it compiled every crate and test binary from
  nothing. The `-j 2` row is the same two commands with `-j 2` added to the
  second. G1b's record doesn't say how its rebuild was forced, so the two
  may not be comparable. The baselines were 22.5 GiB (G1b) and 20.5 GiB
  (G1e) committed of a 30.6 GiB limit.
- **The README line follows.** A rebuild still adds at least 3 GiB, so the
  README now says to build before a long training run, or to pass `-j`
  (`-j 2` added 0.8 GiB and was not slower).

**Timing and results.** Release builds, against `main` (G1d merged), each
binary launched once first. Both examples give `main`'s results exactly:
MNIST 94.95%, and Tiny Shakespeare's output byte-identical in every run,
losses 1.9564474 and 2.104634.

| Program | `main` | G1e |
|---------|-------:|----:|
| `mnist_mlp.efe`, median of 10 alternating | 7.29 s | 7.27 s |
| `tiny_transformer.efe`, G1e first | 216.1 s | 222.7 s |
| `tiny_transformer.efe`, `main` first | 223.2 s | 261.4 s |
| quick mode (300 steps), CPU median of 8 alternating | 27.14 s | 27.30 s |

- **MNIST shows no difference.**
- **Tiny Shakespeare shows none either, by the quick mode.** Over 8
  alternating pairs G1e used 0.09 s *less* CPU on average, the pairs going
  both ways (−1.08 to +0.75 s), and the wall-time medians were 27.77 s and
  27.68 s.
- **The two full runs were slower on G1e,** by 6.6 s and 38.2 s. The 261.4 s
  run had the least free memory of the series (4.8 GiB against 5.5–5.6 GiB),
  and single full runs of the same code have differed by up to 20 s before.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-17-g1d-moves-and-adaptive-lets.md` (moves,
  adaptive locals, choices 3, 4 and 11), `2026-12-17-g1b-bit-operations.md`
  (the memory measurement this one repeats).
- `README.md`: "What running does" (moves), "What the IR is" (weak kinds),
  "Type and shape checking" (constants), "Testing".
- `memory/MEMORY.md`: decisions 134–138.

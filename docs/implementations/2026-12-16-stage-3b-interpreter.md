# Stage 3b: the interpreter (`efe_interp`) and `efe run`

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:** new crate `crates/efe_interp`; `efe_cli` (`efe run`, and one
  stdout writer for every command, decision 82); CI (the depth-limit tests in
  release); README and memory.

## 1. Problem / Motivation

Stage 3a lowers checked programs to an IR; nothing runs it yet. 3b
interprets the IR, so `efe run file.efe` calls `fn main()` (decision 57).
It also checks at runtime what the checker could only leave unknown: untyped
parameters, `_` sizes, weak literals. 3c then adds the tape for `grad` and
trains on MNIST.

Folded in at the owner's request (decision 82): `efe ir big.efe | head -1`
panicked with "failed printing to stdout: Broken pipe" (exit 101) once the
output passed the pipe's buffer. Rust's `print!` panics when stdout's reader
has gone.

## 2. What Changed

| File | Change |
|------|--------|
| `Cargo.toml` | Adds `crates/efe_interp` to the workspace. |
| `crates/efe_interp/Cargo.toml` | The new crate; depends on the lexer, parser, resolver, checker and IR. |
| `crates/efe_interp/src/lib.rs` | The public API (`run`, `Options`, `Stats`, `Stop`, `RuntimeError`, `render`) and the crate documentation, with a doctest. |
| `crates/efe_interp/src/interp.rs` | Frames, regions, ops, calls and the call limit; runtime type checks (`conform`); the move analysis for in-place writes. |
| `crates/efe_interp/src/value.rs` | `Data` (storage per element type), `Tensor` (shape, shared storage, weak flag), `Value`, conversions between types. |
| `crates/efe_interp/src/ops.rs` | Elementwise operators, broadcasting, element-type rules, checked integer arithmetic, `@`. |
| `crates/efe_interp/src/builtins.rs` | Every built-in. |
| `crates/efe_interp/src/index.rs` | Indexing and `index_set`, by contiguous blocks. |
| `crates/efe_interp/src/format.rs` | How `print` shows values. |
| `crates/efe_interp/src/round.rs` | Rounding to `bf16`, `f16`, `f8e5m2`, `f8e4m3`; unit tests by bit pattern. |
| `crates/efe_interp/src/rng.rs` | SplitMix64, xoshiro256**, Box–Muller; unit tests. |
| `crates/efe_interp/src/error.rs` | `Fail`, `RuntimeError`, `Stop`, `render`. |
| `crates/efe_interp/tests/{ops,programs,errors,limits}.rs`, `tests/common/mod.rs` | The integration tests; `common` runs every program on a `STACK_SIZE` thread. |
| `.github/workflows/ci.yml` | Runs `limits.rs` again in a release build, on all three systems. |
| `crates/efe_cli/Cargo.toml`, `src/main.rs` | `efe run [--seed N]` on a 64 MiB thread; the `Stdout` writer and `write_stdout`, used by `--help`, `--version`, `ir` and `run`. |
| `docs/implementations/2026-12-16-stage-3a-ir.md` | C21 amended (decision 84); choices 27–32 accepted (decision 81). |
| `crates/efe_cli/tests/cli.rs` | `efe run` (output, seeds, exit codes, the quick-start example) and the closed-pipe test. |
| `examples/hello.efe` | A first program for `efe run`, used by the README's quick start; its output is exact and tested. |
| `README.md` | "Running programs", `efe run`, standard output, the tests, the layout. |
| `memory/MEMORY.md` | Decisions 81–82, the state, the conventions. |

## 3. Implementation Approach

### Values

- **`Data`.** One variant per element type, so storage is bit-exact
  (decision 59, C13):
  - `bf16` and `f16` as `u16` patterns, FP8 as `u8` patterns, `i4` as `i8`
    (one per byte);
  - every other type natively, so a `u8` MNIST image takes a byte per pixel.
- **`Tensor`.** A shape, an `Rc<Data>` shared until written (copy-on-write),
  and a `weak` flag (C4). A weak integer is stored as `i64`, a weak float as
  `f64`, so it loses nothing before it meets the type it takes.
- **`Value`.** A tensor, a string literal, a struct or layer (`Rc<Agg>`:
  declaration and fields, copy-on-write), a range, or `()`.

### Ops

- **Element types** (decision 22, C4):
  - both sides must share one type;
  - a weak side takes the other's (a weak integer any number, a weak float
    only a float), and is converted to it before the op (`settle`, through
    `adopt`), so untyped code computes what typed code computes: `u == 0.1`
    with a `bf16` `u` compares with the `bf16` 0.1, as the checker would
    have typed it;
  - `adopt` is the one path by which a weak value takes a type (an op's
    other side, a parameter, an annotation, a stored element, an untyped
    constant's use). A value the type can't hold is an error: an integer out
    of range (decision 68's message), or a float that rounds past the
    type's largest finite value, or an infinity into `f8e4m3`, which has
    none (decision 85). Explicit conversions use `convert` and round
    (decision 69);
  - weak values computed together stay weak; weak integers are stored as
    weak integer literals are (`i64`, or `u64` above that range);
  - a comparison or logic op gives a plain `bool`: a `bool` is never weak;
  - a typed scalar takes a tensor's type within its kind (an `f32` learning
    rate times a `bf16` gradient is `bf16`).
- **Shapes** (decision 23): equal, a scalar, or the lower rank equal to the
  other's last dimensions. Element `i` of the result reads `i mod len` of the
  shorter side.
- **Arithmetic** (C12):
  - floats compute in `f32` (`f64` for `f64`): decoded once, computed, rounded
    to the type once;
  - integers compute in `i128` and are checked into their type (decision 67),
    so `200_u8 + 200_u8` is an error.
- **`@`** follows NumPy and runs in i-k-j order (decision 61), accumulating in
  `f32` (`f64`, `i128`).
- **Sizes from the program** (`zeros`, `ones`, `normal`, `uniform`,
  `reshape`, `expand`, `embed`, array literals, a reduction's result, and
  `@`, whose result can be far larger than its operands) go through
  `element_count` and are allocated with `try_reserve_exact`, so a count past
  a machine word or a refused allocation is a runtime error, not a panic or
  an abort. `element_count` also requires the product of the *nonzero*
  sizes to fit (`zeros(0, 4294967296, 4294967296)` is an error): every
  tensor is made through it, so for a live tensor any product of its sizes
  fits a word, and strides, block lengths and a reduction over an empty axis
  can multiply sizes without overflow.
- **Indexing** selects contiguous blocks. Trailing dimensions selected whole
  are one block, copied with `extend_from_slice`, so `x[i * B..(i + 1) * B,
  ..]` on a `[60000, 784]` tensor copies 100 blocks, not 78,400 positions.
  `index_set` writes the same blocks.

### Calls and checks

- **A call** builds a `Frame`: a place per IR value and per slot, and an
  `Env` of the sizes, ranks and element types the signature binds.
- **`conform`** checks a value against a type and binds what isn't bound yet.
  - A tensor's element type must match, or the value is weak and converts.
  - Its rank must fit. Each plain size binds, or must equal its binding.
  - A size in arithmetic is evaluated (constants come from the globals),
    deferred until every argument has bound what it can.
  - A struct type checks its fields against the field types with the struct's
    own sizes, then relates those to the type's arguments (`Batch[B, T]`).
  - A method's `self` binds the layer's sizes from its members.
- **Where checks run:** call entry, `return`, struct and layer construction,
  and `check` ops (C11). A mismatch names the place ("argument `y` of `g`")
  and the bound sizes ("(with B = 3)").
- **The call limit.** At most `max_calls` (1,000) nested calls, counted on
  the stack of call sites that also feeds the `note: called from` lines.
  `main` and constants' inits are not counted and add no note.

### In-place writes (C10, decision 76)

`analyze` marks two patterns per function:

- a value read only by a `local.set` in its own region, which moves into the
  slot (each run of the region defines it afresh);
- `local.get $s` → `index_set` → `local.set $s` in a row, each value read
  once: the tensor moves out of the slot, is written with `Rc::make_mut`,
  and moves back.

With one owner, `make_mut` writes in place. With another (`let mut a = b;`
shares `b`'s storage), the first write copies, and `Stats::copies` counts
it. 3c's tape will hold its own reference to the tensors it saves, which
makes them owners too.

### Running and errors

- **`run`** evaluates the globals in the module's order, then calls `main`.
- **Errors.** An op's failure (`Fail`) becomes a `RuntimeError` with the op's
  span and the call sites. `render` heads the lexer's caret report with
  `runtime error:`, puts the path in its location line, and adds up to ten
  `= note: called from path:line:col` lines (then "and N more calls").

### Standard output (decision 82)

- **One writer.** `Stdout` implements `Write` over `io::stdout()`.
  `write_stdout` serves `--help`, `--version` and `efe ir`, and
  `efe_interp::run` writes to the same writer.
- **A broken pipe** is a quiet exit 0: `Stop::OutputClosed` for `run`, and
  `output_failed` for the others. Any other write failure prints `error:
  cannot write to stdout: …` and exits 2.

### Depth limits (C21, decision 84)

A run counts two things and stops when either passes its limit:

- **calls:** the active calls, at most `max_calls` (1,000); `main` and
  constants' inits aren't counted;
- **blocks:** the nested regions open at once across the active calls, at
  most `max_blocks` (5,000). `block` wraps every nested region (an `if` or
  `else` branch, a loop's condition or body, the right side of `&&`/`||`)
  with an increment, a check and a decrement; a function's body is part of
  its call, not a block.

They are counts, so a program stops at the same op in a debug and a release
build, on every platform: `limits.rs` pins the exact edges, and CI runs it in
both builds. The interpreter runs on a thread of `STACK_SIZE` (64 MiB, C21 as
first proposed); `efe run` checks, lowers and runs on one, and the tests'
helpers spawn one per program.

**Sizing.** `call`, `region`, `op` and the ops that hold regions stay thin,
with an op's work in `#[inline(never)]` helpers. Measured with a temporary
probe (bisection in 128 KiB steps, Windows, the byte backstop off), each
shape at the edge of both limits: 1,000 calls with 5 blocks open in each,
the deepest call printing.

| Shape | Debug | Release |
|-------|------:|--------:|
| plain recursion, one `if` per call (1,000 blocks) | 6,457 KiB | 2,749 KiB |
| `if` blocks | 15,409 KiB | 5,179 KiB |
| `for` bodies | 17,455 KiB | 5,179 KiB |
| `while` conditions and bodies | 17,199 KiB | 5,179 KiB |
| `&&` right sides (an untyped left side) | 18,861 KiB | 5,179 KiB |
| a method recursing through `self`, `if` blocks | 15,409 KiB | 5,179 KiB |

The worst, 18,861 KiB, is 29% of the 64 MiB thread. Per block a debug
build needs about 2–3 KiB and per call about 6.4 KiB, so 10,000 blocks
would have needed about 34 MiB (measured: 34,462 KiB for `&&`), over half
the thread; 5,000 keeps a margin above 3×. Every shape runs at the edge on
64 MiB.

**The byte backstop.** `stack_check` still runs at every call and region:
it compares the address of a local with the one taken when the run started,
and past `Options::stack_budget` (60 MiB, 4 MiB below the thread) stops with
"out of stack: the active calls and blocks need more than 60 MiB". With the
default limits on a `STACK_SIZE` thread nothing reaches it; it guards an
embedder's smaller thread or a shape nobody measured. The check is
`#[inline(never)]` and its error is built in a `#[cold]` helper. It relies
on stacks growing down, as they do on every supported target.

## 4. Mathematical / Statistical Details

- **Rounding to a narrow float** (`round.rs`). The `f64`'s 53-bit
  significand `s` is shifted right by `d` bits. A normal result keeps `m`
  mantissa bits, so `d = 52 − m`; a subnormal one also drops `1 − e`, where
  `e` is the target's biased exponent. Then `q = s >> d`, `r = s mod 2^d`,
  `h = 2^(d−1)`: round up when `r > h`, or `r = h` and `q` is odd. A
  normal's code is `((e − 1) << m) + q`, so a carry raises the exponent; a
  subnormal's code is `q`. Past the largest finite code: ±inf for the IEEE
  formats, ±448 for `f8e4m3` (decision 69). Decoding is exact:
  `M · 2^(1 − bias − m)` for a subnormal, `(1 + M/2^m) · 2^(E − bias)`
  otherwise.
- **When a float type holds a value** (`float_holds`, decision 85). The
  code above, before its overflow check, is the rounded magnitude; the
  value overflows when that code passes the largest finite code
  (`overflows`). That puts the thresholds where the checker puts them for
  literals (decision 79): `f16` holds `|x| < 65520` (65520 ties between
  65504 and 65536, and 65504's last bit is odd, so it rounds up), `bf16`
  `|x| < (2 − 2⁻⁸)·2¹²⁷`, `f8e5m2` `|x| < 61440`, `f8e4m3` `|x| ≤ 464`
  (464 ties between 448 and 480, and 448's last bit is even, so it rounds
  down); `f32` holds `x` when `x as f32` is finite. NaN fits every type; an
  infinity fits every type but `f8e4m3`.
- **The generator** (`rng.rs`). SplitMix64 from the seed gives the four words
  of xoshiro256**'s state. A uniform is `⌊x / 2^40⌋ · 2^−24` for `f32`
  (`⌊x / 2^11⌋ · 2^−53` for `f64`), so it is exact in `[0, 1)`.
  `uniform(low:, high:)` is `low + (high − low) · u`.
- **Box–Muller.** `r = √(−2 ln(1 − u₁))`, `z₀ = r cos(2π u₂)`,
  `z₁ = r sin(2π u₂)`; `normal(mean:, std:)` is `mean + std · z`. `z₁` is
  kept for the next draw of the same precision.
- **`softmax`**: `exp(xᵢ − m) / Σⱼ exp(xⱼ − m)` with `m = maxⱼ xⱼ` over the
  axis.
- **`cross_entropy`**: `(1/P) Σₚ (m + ln Σⱼ exp(xₚⱼ − m) − xₚ,tₚ)` over the
  `P` positions.
- **`gelu`** (C17): `0.5 x (1 + tanh(√(2/π) (x + 0.044715 x³)))`.
- **`norm`**: `√(Σ x²)`.

## 5. Design Decisions

Decided before: decisions 55–82 and C1–C25 (3a record).

**Choices made while building 3b.** The owner accepted 1–25 (decision 83)
except 21 and 23, which the owner changed (decisions 84 and 85); their new
text follows. Of 26–31, made while carrying those out, the owner accepted
26, 27 and 29–31 and changed 28 (decision 86). No 3b choice is pending.

**Errors and running**

1. **The runtime error format:**
   - the heading `runtime error:`;
   - up to ten `= note: called from path:line:col` lines, innermost first,
     then `= note: and N more calls`;
   - `main` and constants' inits add no note.
2. **A missing or wrong `main` exits 1,** as an error before running. Without
   `main` it is a plain `error:` line with a `help:`; with a wrong `main` it
   is a caret report at its declaration.
3. **`efe run` verifies the IR before running;** a failure is an internal
   error, exit 1.
4. **`--seed` takes a `u64` before or after the file.** Anything else exits 2.
5. **A stdout failure other than a broken pipe** prints `error: cannot write
   to stdout: …` and exits 2.

**Values and arithmetic**

6. **Weak values are a flag, stored as `i64`/`f64`.**
   - Weak with weak stays weak (`f64` if either is a float; integers are
     stored as `i64`, or `u64` above that range, choice 24).
   - A `bool` is never weak: comparisons, logic ops, untyped `bool`
     constants and arrays of `bool`s are plain `bool`s.
   - A weak float never becomes an integer.
   - `zeros`, `ones`, `normal` and `uniform` of unknown element type are
     weak `f64` tensors.
   - A weak value prints in the type it would take alone (`i64`, `f32`); in a
     message its type shows as `{integer}` or `{float}`.
7. **A typed scalar adapting to a tensor isn't rounded first:** `g_bf16 *
   lr_f32` computes with `lr`'s full `f32` value and rounds the product once.
8. **Integer `abs` of the smallest value is an overflow error.** Converting a
   float to `bool` treats NaN as true (nonzero).
9. **NaN:** comparisons follow IEEE (`!=` is true, the rest false);
   `max`, `min`, `maximum` and `minimum` propagate NaN; `relu(NaN)` is NaN.
10. **Empty tensors:** `sum` is 0, `mean` NaN, `norm` 0; `max` and `min` are
    errors, and so is `cross_entropy` of no positions.
11. **`cross_entropy`** computes in `f32` (`f64` for `f64` logits) with
    log-sum-exp. A target outside `0..C` is an error; the result is an `f32`.

**Indexing and loops**

12. **Indexing:** no negative indices and no clamping. A slice must satisfy
    `0 ≤ start ≤ end ≤ size`, and a missing start is 0.
13. **A `for` range without an end is an error;** without a start it begins
    at 0.

**Randomness**

14. **`normal` draws 24-bit uniforms for an `f32` and does Box–Muller in
    `f64`,** then rounds to `f32` and to the element type. This refines C15's
    "drawn in f32": `f32` resolution, `f64` arithmetic, so a platform's
    `f64` math differences rarely show. The spare value of a pair is kept
    per precision.

**Printing**

15. **Shortest round-trip text, as decision 70 says, is visible in the
    narrow types:** `f8e4m3`'s 448 prints `450.0` and `f16`'s 65504 prints
    `65500.0`, because each reads back to the same value in its type. NumPy
    prints `float16(65504)` the same way.
16. **Structs and layers print as `Name(field: value, …)`,** ranges as
    `a..b`, `()` as `()`.

**Interfaces and messages**

17. **`Stats::copies` is public,** so the in-place rule (C10) is tested by
    count, not by timing.
18. **Struct values carry no sizes;** a parameter `Batch[B, T]` binds `B` and
    `T` from its fields' shapes at the call.
19. **A method on a value of unknown type** pairs its arguments by position,
    then label, when the program runs. An unknown label is an error.
20. **Messages for `batch`, `parameters` and `grad`.** `grad`'s names Stage
    3c and goes away there. `batch` says it has no data source; `parameters`
    says a layer's gradient has the layer's type, with the hint
    `grad(loss, wrt: model)`.

**Added after review (the fixes in section 6):**

21. **Changed by the owner (decision 84).** Was: a byte guard
    (`stack_budget`, 7 MiB on the 8 MiB thread) stopped deep recursion,
    so the depth allowed depended on the build. Now: two counted limits,
    1,000 calls and 5,000 open blocks, on a 64 MiB thread sized so a debug
    build fits both with a wide margin; the byte guard is only a backstop
    (section 3, Depth limits).
22. **Sizes past a machine word, or past available memory, are runtime
    errors:** "the sizes of a tensor of shape [...] multiply past what this
    machine can count" (also when a size is 0, see section 3) and "there
    isn't enough memory for a tensor of shape [...]". Limits of this:
    - only the first allocation of a result whose size the program chose is
      fallible; later buffers (`normal`'s conversion to the element type,
      ops on tensors that already exist) still abort if memory runs out;
    - an OS that overcommits (Linux, macOS) may grant a large allocation
      lazily; the zero-fill then touches it, and the OS, not the
      interpreter, decides what happens. Only refused allocations are
      caught.
23. **A weak operand is converted to the common type before the op** (C4
    applied at the op, in `+`, comparisons, `maximum`, `minimum` and `@`).
    A weak integer meeting a narrower type out of its range is a
    conversion error at runtime (`u + 300` with a `u8` `u`: "can't convert
    300 to `u8`, which holds 0 to 255"), the runtime side of decision 77.
    **Changed by the owner (decision 85)** for floats. Was: a weak float
    past a float type's range followed decision 69 (`inf`, or 448 for
    `f8e4m3`). Now: it is a runtime error, "can't convert 1e39 to `f32`,
    whose largest finite value is 3.4028235e38", the runtime side of
    decision 79; rounding within range is still fine.
24. **A weak integer above `i64`'s range is a `u64`** until it meets a type,
    so `u + 18_446_744_073_709_551_000` with a `u64` `u` works. Weak
    integers computed together are stored the same way (`i64`, else `u64`):
    with a weak `u` of `-1` that sum is 18446744073709550999. Past both, it
    is an overflow error naming `u64` (above) or `i64` (below). A typed
    `let k = 18_446_744_073_709_551_000;` is still a compile error: the
    literal defaults to `i64` (decision 77).
25. **`examples/hello.efe`** is the quick start's program: a layer with
    fixed weights, a loop and `print`, with exact output, run by a CLI test.

**Made while carrying out decisions 84 and 85** (26, 27, 29–31 accepted,
28 changed; decision 86):

26. **The block limit is 5,000, and what counts as a block:** an `if` or
    `else` branch (an `if` without `else` enters an empty one when its
    condition is false), a loop's condition and body (one at a time), and
    the right side of `&&`/`||`; not a function's body. The error is "too
    deeply nested: more than 5000 blocks are open at once in the active
    calls", with the call limit's hint. 10,000 would have used over half the
    thread in debug (section 3); 5,000 allows every one of 1,000 calls five
    nested blocks.
27. **`STACK_SIZE` is a public constant (64 MiB) and `Options` gains
    `max_blocks`.** `stack_budget` defaults to 60 MiB, and its error now
    reads "out of stack: the active calls and blocks need more than 60
    MiB", so it can't be mistaken for the block limit. `efe run` checks,
    lowers and runs on one 64 MiB thread (reserved, not committed: only the
    pages a run touches use memory); `efe check` and `efe ir` keep 8 MiB.
28. **Changed by the owner (decision 86).** Was: the backstop was checked
    once by hand. Now (Stage 3c): a test reaches it on purpose through
    `Options::stack_budget` (256 KiB) and asserts the "out of stack" report
    and the exit status 3 (`the_stack_backstop_is_a_runtime_error` in the
    CLI's unit tests); with the default budget no program reaches it.
    Every interpreter test runs its program on a 64 MiB thread, and CI runs
    `limits.rs` in release as an extra step of the three test jobs.
29. **A weak float alone is an `f32`, or an `f64` when `f32` can't hold
    it,** mirroring choice 24 (`print(u)` with a weak 1e39 prints `1e39`).
    A weak float that binds a dtype variable takes the same type.
30. **The scope of decision 85:**
    - it applies wherever a weak value takes a type implicitly (an op's
      other side, a parameter, a `let` annotation, a stored element, an
      untyped constant's use), to weak integers taking a float type too
      (`let y: f16 = u` with a weak 70000 is an error, as `let y: f16 =
      70000;` is at compile time);
    - an infinity can't take `f8e4m3`, which has none;
    - explicit conversions keep decision 69: `f16(u)` of a weak 1e39 is
      `inf`;
    - a weak float literal past `f64`'s range (`1e400`) is an error where
      it is evaluated: "the literal 1e400 is too large for any float type".
      The checker leaves it to runtime when it is weak.
31. **The wording:** "can't convert 1e39 to `f32`, whose largest finite
    value is 3.4028235e38", with the checker's figures for each type, and
    the value printed as the shortest round-trip text (an integer prints
    as an integer: "can't convert 70000 to `f16`").

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
cargo test --release -p efe_interp --test limits
cargo run --bin efe -- run examples/hello.efe
cargo run --bin efe -- ir examples/tiny_transformer.efe | Select-Object -First 1
```

Results on 2026-12-16 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc):

- **Checks.** Build, fmt, clippy (`-D warnings`) and doc (`-D warnings`) pass.
- **Tests:** 594 in the workspace, up from 532.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 132 | none |
  | parser | 134 | 134 | none |
  | resolver | 99 | 99 | none |
  | checker | 111 | 111 | none |
  | IR | 36 | 36 | none |
  | interpreter | 57 | — | 10 unit (rounding and its overflow threshold, generator), 16 ops, 14 programs, 11 errors, 5 limits, 1 doctest |
  | CLI | 25 | 20 | `efe run` output, seeds, exit codes, the quick-start example, the closed pipe |

- **Decision 82's test fails without the fix.** With `efe ir`'s output put
  back on `print!`, the closed-pipe test reproduces the bug on Windows: exit
  101, "failed printing to stdout: The pipe has been ended. (os error 109)".
  With the writer it exits 0 quietly, for `efe ir` and `efe run` alike.
- **Three bugs a review found, each reproduced before the fix** (debug
  binary, Windows), and each now pinned by a test:
  - a recursion through five nested blocks, `down(999)`, overflowed the
    8 MiB thread and aborted. The first fix, a byte guard, the owner
    replaced with counted limits on a 64 MiB thread (decision 84); now that
    program runs (5,000 blocks, the limit), and one block more stops with
    the block-limit error, exit 3 (`blocks_stop_after_5000`);
  - `zeros(4294967296, 4294967296)` panicked on a multiply overflow (exit
    101) and `zeros(1_000_000_000_000)` aborted on allocation; now both are
    runtime errors, exit 3 (`huge_tensors_are_errors_not_crashes`, which
    also covers `@`, with a 2 PiB result no OS grants);
  - `fn f(u) { print(u == 0.1) }` called with a `bf16` printed `false`
    while the typed version printed `true`; now both print `true`
    (`untyped_and_typed_code_agree`);
  - a tensor with a size of 0 and huge other sizes (`zeros(0, 4294967296,
    4294967296)`) was created, then `sum(…, axis: 0)`, `print`, `transpose`,
    indexing and `expand` panicked on overflowing products (exit 101), and a
    sum over an empty axis aborted on allocation; now the shape is an error
    where it is made, and the sum's result is allocated fallibly
    (`huge_tensors_are_errors_not_crashes`);
  - a comparison between weak values gave a weak `bool`, which printed as
    `1` (`fn f(u) { print(u > 3) }` with `f(5)`); now it is a plain `bool`
    (`untyped_and_typed_code_agree`).
- **The depth limits, in debug and release** (`limits.rs`, run both ways
  here and in CI): 1,000 calls run and the 1,001st fails; 5,000 blocks run
  and the 5,001st fails; a recursion with ten blocks per call fails at the
  first block of call 501 ("and 491 more calls"), in both builds; smaller
  limits set through `Options` apply. The stack each shape needs at the
  edge is in section 3; every shape runs at the edge on 64 MiB.
- **Weak floats (decision 85):** each type's edge is tested both ways
  (`f8e4m3` 464 fits and 465 doesn't; `f16` 65519 fits and 65520 doesn't),
  along with the error report, an untyped constant, a weak integer into
  `f16`, infinity into `f8e4m3`, a literal past `f64`, and an explicit
  `f16(u)` still rounding to `inf`. Unit tests pin `overflows` to the
  checker's thresholds, and to `encode` for the IEEE formats.
- **Rendered spans.** Overflow, remainder by zero, negative powers, NaN and
  out-of-range conversions, index and slice errors are each compared as the
  whole report, `-->` line and caret included.
- **The gradual paths run:** a method called on an untyped layer (by
  position and by label; an unknown method, an unknown label, a missing
  argument, a method on a number), a field of an untyped struct, `.T` of an
  untyped matrix, and `&&`/`||` with an untyped left side, both scalar
  (short-circuiting, shown by a print in the right side) and tensor.
- **Op tests use exact inputs:** `exp(0)`, `sqrt(4)`, softmax of equal
  logits, `cross_entropy` of equal logits (`ln 4`, to 1e-6). Their expected
  text is the same on every platform. `gelu` is compared with its formula in
  `f64` (to 1e-15).
- **Rounding** is tested by bit pattern for each type: ties to even, overflow
  (`f16` 65520 to inf, `f8e4m3` 464 to 448 and 465 saturating), NaN,
  subnormals, and the largest subnormal rounding into the smallest normal.
  Every pattern of every narrow type round-trips. The `bf16` fast path
  agrees with the general one.
- **Determinism:** one seed gives the same `normal` and `uniform` output
  twice, and another seed differs.
- **In-place writes:** a 64×64 mask loop makes no copy; `let mut a = b;` and
  two writes make one copy, and `b` is unchanged.
- **Speed (release, this machine, after the fixes):** 600 forward passes of
  a 784→128→10 MLP on an `f32` batch of 100 (`relu(x @ w1)`, then
  `softmax(h @ w2, axis: 1)` and `sum`) take 0.43 s (three runs: 0.44, 0.44,
  0.42 s), with a temporary probe that wasn't committed.
- **Not verified here:** CI on Linux and macOS, and the Rust 1.85 build
  (CI's msrv job). The stack figures are measured on Windows only; other
  platforms' frames may differ somewhat, which the 3× margin is there to
  absorb. Cross-platform bit-equality of `normal` isn't claimed (see
  section 3). What an overcommitting OS does with a large lazily granted
  allocation (choice 22).

## 7. Related Docs

- `memory/MEMORY.md`, decisions 55–85.
- `docs/implementations/2026-12-16-stage-3a-ir.md` (the IR, and C1–C25).
- `README.md`, "Running programs".

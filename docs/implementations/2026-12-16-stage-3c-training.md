# Stage 3c: training (the tape, `load_idx`, `argmax`, MNIST)

- **Date:** 2026-12-16
- **Status:** implemented
- **Scope:** `efe_check` (the `wrt:` rule, `argmax`, `load_idx`),
  `efe_resolve` (the special built-in `load_idx`), `std/prelude.efe`
  (`argmax`), `efe_ir` (two built-ins, a check reason), `efe_interp` (the
  tape, derivatives, gradient checks, `load_idx`, `argmax`), `efe_cli` (the
  backstop test, the training test), `examples/mnist_mlp.efe`, README,
  memory, `.gitignore`.

## 1. Problem / Motivation

After 3b programs run, but `grad` was a runtime error, there was no way to
read data, and no way to measure accuracy. 3c makes training work end to
end: an MLP written entirely in `.efe` trains on MNIST, with a target of at
least 90% test accuracy. The owner expects 95–97% with C24's settings, and
asked that a result clearly below 95% be investigated before merging.

Also here, from 3b's review (choice 28, changed by the owner): the stack
backstop gets a test that reaches it through the public option and asserts
the error text and the exit status.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_interp/src/tape.rs` | New: marks, the recording table (`rule`, `builtin_class`), the tape (`leaf`, `push` with the size cap, `backward`), every backward rule, `detach`. |
| `crates/efe_interp/src/gradcheck.rs` | New (unit tests): 57 finite-difference cases, the completeness test, `cross_entropy` on its kernel. |
| `crates/efe_interp/src/idx.rs` | New: the IDX reader for `load_idx`. |
| `crates/efe_interp/src/interp.rs` | The tape's scope in `invoke` (`start_tape`, `leaves`), `record` at every compute op (`x.T` and `x[…] = v` included), `grad_op` and the gradient value; `CheckReason::Loaded`'s message; the backstop's message in KiB. |
| `crates/efe_interp/src/builtins.rs` | `argmax`, `load_idx`; the gather index lists of `transpose` and `expand` shared with the tape; `cross_entropy`'s `f64` kernel and its gradient. |
| `crates/efe_interp/src/value.rs` | `Tensor::mark`; `Data::byte_len`; a conversion to the same type drops the mark. |
| `crates/efe_interp/src/index.rs` | `select` visible to the tape. |
| `crates/efe_interp/src/lib.rs` | `Options::tape_budget` (2 GiB); the crate docs; the 3b docs' stale "10,000 blocks" corrected to 5,000. |
| `crates/efe_interp/tests/{tape,idx}.rs`, `ops.rs`, `errors.rs` | The tape's semantics; `load_idx`; `argmax`; the 3b "`grad` isn't supported yet" test removed. |
| `crates/efe_check/src/expr.rs`, `checker.rs`, `error.rs` | The `wrt:` rule (`wrt_path`, `member_is_buffer`, new kind `WrtPath`); hints for a struct or integer `wrt:`. |
| `crates/efe_check/src/builtins.rs` | `argmax` in the axis rule (an `i64` result); the `load_idx` rule. |
| `crates/efe_check/tests/layers.rs` | Tests of the `wrt:` rule, `argmax` and `load_idx`. |
| `crates/efe_resolve/src/prelude.rs` | `load_idx` in `SPECIAL`; `argmax` in the library list test. |
| `std/prelude.efe` | `argmax`. |
| `crates/efe_ir/src/ir.rs`, `lower/func.rs` | `Builtin::Argmax`, `Builtin::LoadIdx`; `CheckReason::Loaded` for an annotation on `load_idx`'s result. |
| `crates/efe_cli/src/main.rs` | `interpret` and `finish` (testable run and exit status); the backstop test. |
| `crates/efe_cli/tests/training.rs` | New: the CI training test (decision 72). |
| `examples/mnist_mlp.efe` | New: the 784→128→10 MLP on MNIST. |
| `.gitignore` | `data/`. |
| `README.md` | Gradients, `load_idx`, `argmax`, the `wrt:` rule, "Training on MNIST" (mirror, checksums, decompression, results), the tests, the layout. |
| `docs/implementations/2026-12-16-stage-3b-interpreter.md` | Choice 28 as changed; decisions 83–86. |
| `memory/MEMORY.md` | Decisions 86–88, the state, the conventions. |

## 3. Implementation Approach

### The `wrt:` rule (decision 66), at compile time

`wrt_path` walks the `wrt:` expression through parentheses and field
accesses down to a name:

- **Accepted:** a parameter or `self`, and any path of field and member
  accesses from one (`model.mlp`, `self.W`, `data.model`).
- **Rejected,** each with its own message and hint:
  - a local, a loop variable or a constant ("move the step into a function
    that takes the model as a parameter…");
  - an index (the gradient of a slice is a v2 TODO);
  - any other expression ("not a computed value");
  - a buffer, found from the type the checker recorded for the path's base
    and the member's role ("buffers aren't trained; make it a param").
- **The end type:** a struct or an integer tensor at the end is rejected by
  the existing type rule, which now has a hint.

Parameters are immutable, so each such path names one value for the whole
call. The rule's documentation says so: were mutable parameters added, they
would have to be excluded.

### The tape (decisions 56 and 66)

- **Scope.** `invoke` starts a tape when it enters a function whose IR is
  marked `tape` while no tape records (`start_tape`). Every float tensor
  reachable from the parameters becomes a leaf (`leaves`), recursing into
  layers (with each member's role, so buffers are marked) and structs. When
  that call returns, the tape is dropped and the result detached
  (`tape::detach`). A tape function entered while a tape records adds to it
  and owns nothing; if its own `grad` runs, that is the nested-`grad` error.
  Which call owns the tape is decided by call depth.
- **Marks.** `Tensor::mark` is `(generation, node)`. A mark of another
  generation is ignored, so a tensor kept from an earlier tape is never read
  as a node of the current one.
- **Recording.** Every compute op calls one `#[inline(never)]` `record`
  with its operands and result. That covers unary and binary ops,
  conversions, arrays, `x[…]`, `x[…] = v`, built-ins and `x.T`. `record`:
  - clears the result's mark first, so an op whose result shares its
    input's storage (`reshape`, a conversion to the same type) is never
    mistaken for its input;
  - returns when no operand is on the tape;
  - otherwise asks `tape::rule` (one exhaustive table, no catch-all) for the
    rule.

  Pass-through ops (locals, fields, construction, checks of a typed value)
  keep marks. Conversions that only implicit typing makes (`settle`,
  `adopt`, `store_as`) never matter: `record` is given the operands as they
  were, so the parents are right.
- **Rules save tensors, not copies.** A saved tensor shares its storage
  (`Rc`), so the tape is an owner for in-place writes (C10). `x[…] = v`
  gives the tape its base's shape and mark without holding its storage, so
  an unsaved base is still written in place.
- **The size cap.** `push` adds each saved storage once (by address, held
  alive by the tape), the rule's own index lists, and every node's own
  bookkeeping (its record, shape and parents), so a long chain of ops that
  save nothing is capped too; `leaf` adds a leaf's. Past
  `Options::tape_budget` (2 GiB) the run stops: "the tape of `grad` in `f`
  holds more than 2 GiB: its nodes and the tensors they save", with a hint
  pointing at `train_step`.
- **Implicit conversions keep the mark.** When a float takes another float
  type implicitly (`adopt`: a weak value meeting a typed parameter, an
  annotation or a return; `settled`: a weak value binding a dtype
  variable), the result keeps its place on the tape: it is the same value,
  so the gradient passes through unchanged. A weak leaf (an untyped
  parameter given a literal) would otherwise drop off the tape there.
- **Backward.** `grad_op` checks:
  - that it isn't nested;
  - that the loss is a float scalar;
  - that `wrt:` is a float tensor that isn't a buffer, or a layer (the
    runtime side of the rule, for untyped code).

  It then collects the leaves `wrt:` holds and calls `Tape::backward`:
  1. mark the nodes that lead to a target;
  2. walk from the loss down, only through those nodes, adding each node's
     contribution to its parents' adjoints (in `f64`).

  The gradient value has `wrt:`'s shape. Each tensor gets its adjoint,
  rounded once to its type, or zeros if the loss doesn't reach it. A
  layer's params get theirs and its buffers zeros.

### `argmax` and `load_idx`

- **`argmax`** is a prelude signature (`-> i64`); with `axis:` the axis rule
  gives an `i64` tensor.
- **`load_idx`** is special: the checker requires a string literal (by its
  source text) and gives `tensor[_]`. The reader (`idx.rs`):
  - refuses a `.gz` path before opening it;
  - validates the magic number, the type code and the sizes;
  - checks the file's length against the header before allocating;
  - decodes the data big-endian.

  An annotation on its result is a `check` op with the reason `Loaded`, so
  a mismatch names `load_idx` and suggests annotating what the file holds.

### The stack

Measured as in 3b, at both limits, after the tape's hooks:

| Shape | Debug | Release |
|-------|------:|--------:|
| plain recursion | 7,097 KiB | 2,877 KiB |
| `if` blocks | 16,815 KiB | 5,434 KiB |
| `for` bodies | 18,989 KiB | 5,434 KiB |
| `while` | 18,989 KiB | 5,434 KiB |
| `&&` right sides | 20,779 KiB | 5,434 KiB |
| a method through `self` | 16,943 KiB | 5,434 KiB |
| recursion under a recording tape | 16,815 KiB | 5,434 KiB |

The worst grew about 10%, from 18,861 KiB, and is 32% of the 64 MiB thread
(a margin of 3.15×).

## 4. Mathematical / Statistical Details

**Adjoints.** For a node `y = f(x₁, …)` with adjoint `ḡ = ∂L/∂y`, each
parent gets `ḡ · ∂y/∂xᵢ` added to its adjoint, in `f64`.

**Broadcasting.** Element `i` of a result reads element `i mod len(x)` of
an operand (3b's rule), so the operand's adjoint at `i mod len(x)` collects
`ḡᵢ`. That sums over the broadcast positions.

**Elementwise:**

| Op | Contribution to `a` | Contribution to `b` |
|---|---|---|
| `a + b`, `a − b` | `ḡ` | `±ḡ` |
| `a ⊙ b` | `ḡ b` | `ḡ a` |
| `a / b` | `ḡ / b` | `−ḡ a / b²` |
| `aᵇ` | `ḡ b a^(b−1)` | `ḡ aᵇ ln a`; 0 where `a = 0` and `b ≥ 0` |
| `a % b` (truncating) | `ḡ` | `−ḡ trunc(a / b)` |
| `−a` | `−ḡ` | |

The `b` term of `aᵇ` is computed only when `b` is on the tape, so a
constant exponent with a negative base never reads `ln a`.

**`@`.** Per batch `C = A B`: `Ā += Ḡ Bᵀ` and `B̄ += Aᵀ Ḡ`, summed into
each operand's own batch where batches were broadcast. A vector is a
`[1, k]` row on the left and a `[k, 1]` column on the right, as in the
forward pass.

**Unary built-ins:**

| Built-in | Slope |
|---|---|
| `exp` | `y` |
| `log` | `1/x` |
| `sqrt` | `1/(2y)` |
| `sin` | `cos x` |
| `cos` | `−sin x` |
| `tanh` | `1 − y²` |
| `sigmoid` | `y(1 − y)` |
| `relu` | `1` if `x > 0`, else `0` |
| `abs` | `sign x`, 0 at 0 |
| `gelu` | `½(1 + t) + ½ x (1 − t²) √(2/π)(1 + 3 · 0.044715 x²)`, with `t = tanh(√(2/π)(x + 0.044715 x³))` |

**`softmax`.** Along its axis, `x̄ⱼ = yⱼ (ḡⱼ − Σₖ ḡₖ yₖ)`.

**Reductions:**

- `sum`: `ḡ` to every element of the slice.
- `mean`: `ḡ / n`.
- `norm`: `ḡ xⱼ / ‖x‖`, or 0 where the norm is 0.
- `max`, `min`: `ḡ` to the first element equal to the result (the first NaN
  if the result is NaN) (C18).

**Shapes and indexing.**

- **Copies:** `reshape` and conversions between floats pass `ḡ` through
  unchanged.
- **Gathers:** `transpose`, `expand`, `x[…]` and `embed` read
  `out[k] = x[idx[k]]`, so the backward pass adds `x̄[idx[k]] += ḡₖ`. Repeated
  tokens and stretched sizes add up.
- **`x[…] = v`:** the base's adjoint is `ḡ` with the written positions zeroed;
  `v`'s is `ḡ` at those positions, summed where `v` repeats.
- **Arrays:** an array literal hands each item its slice of `ḡ`.

**Model built-ins.**

- `unembed(h, T) = h Tᵀ`: `h̄ = Ḡ T` and `T̄ = Ḡᵀ h`.
- `cross_entropy` over `P` positions and `C` classes:
  `L = (1/P) Σₚ (log Σ_c e^{xₚc} − xₚ,tₚ)`. Its gradient is
  `x̄ₚc = ḡ (softmax(xₚ)_c − [c = tₚ]) / P`, computed in `f64` from the
  logits. The loss's `f32` rounding doesn't enter it.
- `maximum`, `minimum`: the larger (smaller) side takes `ḡ`. Ties split it
  ½ and ½, and a NaN side takes it all (C18).

**The gradient check.**

- **Finite differences.** Central differences
  `n_i = (f(x + h eᵢ) − f(x − h eᵢ)) / 2h` with `h = 10⁻⁶`, for
  `f = Σ sin(out)`. Truncation error is `O(h²) ≈ 10⁻¹²`; rounding error is
  about `ε |f| / h ≈ 10⁻¹⁰`.
- **Measure.** `‖a − n‖₂ / max(‖a‖₂, ‖n‖₂) < 10⁻⁶`, over each input's
  whole gradient.
- **Inputs.** Drawn from a 64-bit LCG in `±[0.3, 1.7]`: away from 0, where
  `relu` and `abs` bend. Drawn values are practically never closer than `h`
  to a tie.

**He-normal initialization.** `W ~ N(0, 2 / fan_in)`, for ReLU layers. For
MNIST that is a standard deviation of `√(2/784) ≈ 0.0505` and
`√(2/128) = 0.125`.

## 5. Design Decisions

Decided before: decisions 55–86, C1–C25 as amended (C24 kept by the owner
for MNIST, with the rule that a result clearly below 95% is investigated).

**Choices made in 3c.** The owner accepted all 20 (decision 88), with a
note added to choice 1.

**The tape**

1. **The backward pass accumulates in `f64` for every float type,** and each
   gradient is rounded once to its tensor's type. Decision 59 is about
   stored values; adjoints aren't stored. One code path is checked by the
   `f64` gradient checks, and a `bf16` model's gradient isn't rounded at
   every step.
   *Note (owner):* `f64` gradients don't simulate low-precision gradient
   noise. A `bf16` or FP8 model trains here with cleaner gradients than it
   would get from kernels that compute its backward pass in its own type,
   so a low-precision result from this interpreter is an optimistic guide
   to one from such hardware.
2. **Leaves:** every float tensor reachable from the parameters, through
   layers and structs, with buffers marked. An integer tensor is never a
   leaf.
3. **A tape function called while a tape records adds to that tape.** Only
   its `grad` running is the error: "nested `grad` isn't supported: `inner`
   takes a gradient while the tape of `outer` is recording", with the hint
   "take the gradients one after the other, each in a call of its own".
4. **Marks carry the tape's generation,** and only the owning call's
   result is detached.
5. **The size cap counts each saved storage once (by address), the rules'
   own index lists, and each node's bookkeeping** (so ops that save nothing
   are capped too). `Options::tape_budget` is public (2 GiB), and its error
   names the limit and `train_step`: "holds more than 2 GiB: its nodes and
   the tensors they save".
6. **Zero-gradient ops are simply not tracked:** `round`, `floor`, `ceil`,
   `zeros_like`, `ones_like`. Comparisons, `finite`, `argmax`, `len` and
   integer results never are.
7. **Edge cases of the slopes:**
   - `aᵇ`'s exponent gets 0 where `a = 0` and `b ≥ 0`, and `ln a` is read
     only when the exponent is on the tape;
   - `%` follows `fmod`;
   - `norm` has slope 0 at 0;
   - a NaN side of `maximum` and `minimum` takes the whole gradient.
8. **`x.T` and `x[…] = v` record like any op.** The base of `x[…] = v` is
   given to the tape without its storage, so in-place writes stay in place.

**The checker**

9. **A new error kind, `WrtPath`,** with the messages above. Parentheses
   are allowed in a path. A loop variable is rejected like a local. A
   struct or integer `wrt:` keeps its 2d message and gains a hint.
10. **Untyped code is checked when `grad` runs:** a buffer, an integer
    tensor and a struct are runtime errors with the same wording.

**`argmax` and `load_idx`**

11. **`argmax`:** a NaN beats every number (the first NaN wins, as in
    `max`), the first of ties wins, an empty tensor is an error, and the
    result is always `i64`.
12. **`load_idx` is special, not a prelude signature.** A string literal is
    recognized by its source text, and the result is `tensor[_]`.
13. **`load_idx` errors:**
    - a `.gz` path is refused before it is opened;
    - a file longer than its header says is an error too;
    - a header too large to count is refused before allocating;
    - the wording of each error is as in the tests.
14. **An annotation on `load_idx`'s result is checked with its own reason
    (`Loaded`):** "the data `load_idx` read should be `T`, but it is `U`",
    with a hint to annotate what the file holds and reshape after.

**Tests and the examples**

15. **The gradient checks run through `.efe` programs,** a refinement of
    C22. This tests the recording as well as the rules: the loss is
    `Σ sin(out)`, `h` is 10⁻⁶, and the measure is the norm-based relative
    error. `cross_entropy` is checked on its `f64` kernel, and its program
    gradient must equal the kernel's (`f32` rounding of the loss doesn't
    reach the gradient).
16. **The training test's setup:**
    - 64 points, ±0.4 around (1, 0.5) and (−1, −0.5);
    - a 2→8→2 MLP with init std 1.0 and 0.5, learning rate 0.5;
    - seeds 0 to 4, a print every 50 steps, in the CLI's tests (the built
      binary).
17. **`mnist_mlp.efe`'s shape:**
    - `train_step` returns a `Step` struct (model and loss), so the loss
      prints without a second forward pass;
    - accuracy is measured in batches of 100;
    - the test accuracy is printed before training too.
18. **The README's MNIST steps:**
    - torchvision's first mirror, checked on 2026-12-16, with the MD5s from
      torchvision's source;
    - PowerShell and POSIX download commands;
    - a Python one-liner to decompress (with `gzip -dk` where available).

**Choice 28 (3b)**

19. **The backstop's error writes its budget in KiB below a whole MiB.** The
    test (`the_stack_backstop_is_a_runtime_error`) uses 256 KiB and asserts
    the report and `finish`'s exit status, 3. `run_source` was split into
    `interpret` and `finish` for it.

**Found by the final review**

20. **Implicit float conversions keep the tape's mark** (section 3), so
    untyped and typed parameters give the same gradient; explicit
    conversions record a node of their own.

## 6. Verification

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
cargo run --release --bin efe -- run examples/mnist_mlp.efe
```

Results on 2026-12-16 (rustc 1.95.0, Windows 11, x86_64-pc-windows-msvc,
Intel Core i7-13650HX, 15.6 GiB):

- **Checks.** Build, fmt, clippy and doc pass; `limits.rs` passes in
  release.
- **Tests:** 617 in the workspace, up from 594.

  | Crate | Tests | Before | New |
  |-------|------:|-------:|-----|
  | lexer | 132 | 132 | none |
  | parser | 134 | 134 | none |
  | resolver | 99 | 99 | none (`argmax` added to a list test) |
  | checker | 114 | 111 | the `wrt:` rule, `argmax`, `load_idx` |
  | IR | 36 | 36 | none |
  | interpreter | 75 | 57 | 13 unit (3 gradient checks: 57 cases, completeness, `cross_entropy`), 10 errors, 3 `load_idx`, 5 limits, 17 ops (`argmax`), 14 programs, 12 tape, 1 doctest |
  | CLI | 27 | 25 | the backstop's exit status, the training test |

  The interpreter lost one test: 3b's "`grad` isn't supported yet".
- **The gradient checks catch wrong rules.** With `Sub`'s sign flipped the
  check fails with relative error 2.0. With `exp`'s slope off by 0.1% it
  fails with relative error 1.0e-3. Both rules were restored.
- **A hand-derived gradient agrees.** A pure-Python reference reproduces
  the interpreter's generator exactly (SplitMix64, xoshiro256**, 24-bit
  uniforms, Box–Muller), so it starts from the same He-normal weights. It
  derives MNIST batch 0's loss and gradients in `f64`. The interpreter
  agrees to `f32` precision:

  | Quantity | Interpreter | Reference |
  |---|---|---|
  | loss | 2.3536189 | 2.3536184 |
  | `dW1[300, 0..4]` | 0.015683517, 0.0029397109, −9.7511045e-5, −0.00402772 | 0.015683517, 0.0029397108, −9.7511176e-5, −0.0040277206 |
  | `‖db1‖` | 0.12675484 | 0.12675485 |
  | `‖dW2‖` | 0.621365 | 0.6213649 |
  | `db2` | equal to 7 digits | |

- **The CI training test's headroom** (debug, seeds 0 to 49):
  - the loss ratio was at most 0.011 (9× under the 0.10 threshold), with a
    median of 0.0013;
  - every seed reached 100% training accuracy;
  - the test runs seeds 0 to 4 in 0.4 s.
- **MNIST** (release; per-line timestamps taken outside the program,
  which has no clock):

  | Seed | Before | Epoch 1 | Epoch 2 | Epoch 3 |
  |-----:|-------:|--------:|--------:|--------:|
  | 0 (default) | 10.82% | 92.15% | 93.92% | **94.95%** |
  | 1 | 10.04% | 92.20% | 94.01% | 95.01% |
  | 2 | 8.94% | 91.86% | 93.52% | 94.66% |

  Seed 0 took 4.05 s, 3.92 s and 3.88 s per epoch (600 steps and the
  10,000-image test pass), and 13.15 s in all, loading included. The loss
  fell from 2.35 at the first batch to about 0.12–0.16 by epoch 3.
- **The expected result is seed 0's 94.95%** (decision 88). The three
  seeds average 94.87%, two of them under 95%: the low edge of the 95–97%
  this kind of model usually reaches. The setup explains it:
  - plain SGD, with no momentum;
  - no shuffling: every epoch sees the batches in the same order;
  - unnormalized pixels: scaled to [0, 1], not to zero mean and unit
    variance.

  Momentum, shuffling and normalization each usually add a few tenths of a
  point. None was in C24. Both investigation steps were run:
  - the gradient checks pass (and catch a 0.1% error in one slope);
  - a hand-derived gradient for batch 0 agrees to `f32` precision.

  A third check, past one batch: the pure-Python reference also ran 20 SGD
  steps from the same weights. Every step's loss matched the
  interpreter's within 4.8e-7 relative, and the parameters' sums after 20
  updates within `f32` rounding. So the updates, the slicing and the tape's
  reuse across calls match too. That independent reference rules out a
  gradient bug as the cause of the result.
- **The README's commands, run as written** (a second download, approved by
  the owner), in a fresh scratch folder that was then deleted:
  - the PowerShell download fetched the four files, 9,912,422, 28,881,
    1,648,877 and 4,542 bytes;
  - `Get-FileHash -Algorithm MD5 data/*.gz` printed the four MD5s of the
    table;
  - the decompress one-liner, run in PowerShell and again in bash, gave
    files byte-identical to the checked ones.

  The `sh` download command was only parsed (its URLs expanded): running it
  too would have been a third download. *Follow-up (2026-12-17, owner's
  request):* its `curl` is followed by `|| break`, so a failed download
  stops the loop at once instead of surfacing at the decompress step.
  Checked without downloading: the README's line, run with a stand-in
  `curl` shell function that fails on the second file, stopped after that
  call and never fetched the last two.
- **Not verified here:**
  - CI on Linux and macOS, and Rust 1.85;
  - MNIST on another machine;
  - a full reference training run of three epochs (NumPy isn't installed;
    the pure-Python reference covers 20 steps).

## 7. Related Docs

- `memory/MEMORY.md`, decisions 55–88.
- `docs/implementations/2026-12-16-stage-3a-ir.md` (C1–C25).
- `docs/implementations/2026-12-16-stage-3b-interpreter.md` (the
  interpreter; choice 28's change).
- README, "Running programs" and "Training on MNIST".

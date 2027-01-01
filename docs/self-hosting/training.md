# Training, GPU execution and a real Efe project

[Runtime and modules](runtime.md) · [Compiler](compiler.md)

## Reference runs

Efe already trains on the CPU. Use the interpreter as the reference for
new autodiff, native and GPU implementations. Start with generated data in
CI and graduate to the two real examples before drawing speed conclusions.

```sh
cargo test -p efe_interp --lib gradcheck
cargo test -p efe_interp --test tape
cargo test -p efe_cli --test training --test text
```

- [Gradient checks](../../crates/efe_interp/src/gradcheck.rs) use central
  finite differences in `f64`, step `1e-6` and a relative L2 error threshold
  of `1e-6`. Cross-entropy returns `f32`, so its kernel gets a separate
  `f64` check. Preserve the test that accounts for every differentiable op.
- [The MLP test](../../crates/efe_cli/tests/training.rs) builds tiny IDX
  files for 64 separable two-dimensional points. The 2→8→2 model must
  reach 100% training accuracy and a final loss at most one tenth of the
  initial loss within 200 steps.
- [The text test](../../crates/efe_cli/tests/text.rs) replaces the config
  block in the actual transformer example. Preserve the begin and end
  markers. For seeds 0 through 4, both evaluation losses must be at most
  0.023 and the generated sample must contain the test phrase at least
  three times. These are smoke tests for learning, independent of network
  access and the local datasets.

For full runs follow the reference's instructions for
[MNIST](../reference.md#training-on-mnist) and
[Tiny Shakespeare](../reference.md#training-on-tiny-shakespeare). Check the
published hashes and decompress the IDX files first. Keep `data/` ignored.
Run from the repository root after building, with no other builds or tests
competing for CPU and memory.

```sh
cargo build --release --locked --bin efe
./target/release/efe run examples/mnist_mlp.efe --seed 0
./target/release/efe run examples/tiny_transformer.efe --seed 0
```

| Program | Recorded seed 0 result and conditions |
|---|---|
| [MNIST MLP](../../examples/mnist_mlp.efe) | Test accuracy 10.82% initially, then 92.15%, 93.92% and 94.95% over three epochs. Plain SGD, batch 100, learning rate 0.1. |
| [Tiny transformer](../../examples/tiny_transformer.efe) | Full run of 3,000 steps, training loss 1.9564474 and held-out loss 2.104634. Byte vocabulary 256, context 64, width 64, batch 16, learned positions, one attention head, gradient clipping and momentum 0.9. `n_heads` only affects scaling today. |

For a fast comparison make a copy under `target/` and change only
`let QUICK = false;` to `let QUICK = true;` in that copy. Run it from the
same working directory. It uses 300 steps and samples 100 bytes. Keep
the full-run loss comparison on the unchanged example. These are historical
baselines from [training](../implementations/2026-12-16-stage-3c-training.md)
and [text training](../implementations/2026-12-17-stage-4-text.md).
The [G3c measurements](https://github.com/mertefesensoy/efe/blob/d7dea5f/docs/implementations/2026-12-19-g3c-maps.md)
show why to repeat full runs in both orders.

Use exact output for representation-only changes. It is the same on every system.
Compare exact integers, shapes, error positions and deterministic random
draws where defined. `exp`, `log`, `sin`, `cos`, `tanh` and `**` give the same bits on every system.
The two results above were confirmed on 2027-01-01, with Efe's own math functions: seed 0 gives the same output on Windows, Linux and macOS.
For changed reduction order, hardware or precision, agree absolute and
relative tolerances before the run, check non-finite values explicitly,
then compare loss curves and evaluation over several seeds. Keep compiler
fixed-point comparisons byte-exact.

## Compile-time autodiff in Efe

**Today.** The checker restricts `grad(loss, wrt: x)` to a float scalar loss
and a target rooted at an immutable parameter. Locals and slices remain
future work. A function containing `grad` has a `tape` flag in
[the IR](../../crates/efe_ir/tests/programs/grad.ir). The interpreter records
operations across callees during that call. [tape.rs](../../crates/efe_interp/src/tape.rs)
classifies each op, saves tensors by shared ownership and walks backward
from loss to target. It accumulates in `f64` and rounds each gradient to
its target type once. Buffers get zero gradients. Nested recording is an
error and the default tape budget is 2 GiB.

**Goal.** An Efe pass consumes verified IR and produces verified IR with
explicit forward and reverse computations. Generated training code runs
without the interpreter's dynamic tape. Keep the tape as a test reference
until the transformed path covers the feature set.

### Suggested order of implementation

1. **Normalize control flow.** Implement decision 73's early-return
   elimination into single-exit regions. Compare both forms on the
   interpreter, including nested loops, short-circuit logic, side effects
   and failure order. Preserve source locations on generated operations.
   Establish a way to run transformed IR for comparison. The current CLI
   has no IR reader, so this needs an agreed test bridge or native runner.
2. **Choose a first derivative.** For `loss = sum(x .* x)` on a float vector,
   seed the scalar loss adjoint with one, broadcast it to the input shape
   and add both uses of `x`. For `[2, -3]` the expected gradient is
   `[4, -6]`. This catches an implementation that overwrites one contribution.
3. **Track activity.** Mark dependencies from the target to the loss,
   including calls. Choose how to generate backward functions and pass
   saved values. Preserve shape metadata, parameter paths, buffers, aliases
   and values overwritten by later updates. Emit an error on unsupported
   active ops until their rules exist.
4. **Extend rules.** Reverse broadcasting by summing over added axes,
   restore reduction dimensions, invert permutations and scatter-add
   repeated gather indices. For `Y = X @ W`, compare `dX = dY @ W.T` and
   `dW = X.T @ dY` on a matrix case before adding batch broadcasting.
   Include softmax, cross-entropy, embedding and tied-parameter updates.
5. **Handle effects and runtime control.** Preserve the branch taken and
   the actual iteration count. Decide which intermediate values to save
   or recompute. Random draws, file operations, prints and failed checks
   must never be replayed just to recover a value. A compile-time pass can
   still require runtime storage for a data-dependent loop. Define its
   limits and diagnostics.
6. **Validate.** Compare every rule with the tape, finite differences and
   hand cases. Include ties, kinks, zero-size dimensions, masked paths,
   repeated indices, casts, early exits and unused targets. Confirm that
   lower precision rounding and gradient clipping are applied at the right
   points. Verify each transformed module, run a whole optimizer step and
   then both training examples. Inspect reachable IR for leftover `grad`
   or tape dependence.

### A small reference for the new pass

Save this in `target/handoff-grad.efe`. Run it with
`cargo run --bin efe -- run target/handoff-grad.efe` and inspect the
original IR with `cargo run --bin efe -- ir target/handoff-grad.efe`.

```efe
fn square_grad(x: tensor[f32; 2]) -> tensor[f32; 2] {
    let loss = sum(x .* x);
    grad(loss, wrt: x)
}

fn main() {
    let x: tensor[f32; 2] = [2.0, -3.0];
    print(square_grad(x));
}
```

The seed prints `[4.0, -6.0]`. In the original IR, `square_grad` is marked
`tape` and contains `mul`, `sum` and `grad`. After transformation the same
program should give the same output with an explicit derivative. Efe uses
`.*` for elementwise multiplication of two tensors. `*` requires a scalar
on at least one side. Implicit broadcasting matches trailing dimensions
exactly. Stretching a singleton dimension requires `expand`.

For the first training regression, record the first different batch input,
forward logits, scalar loss, each parameter gradient and the first updated
weight. This distinguishes a loader or RNG mismatch from a derivative or
optimizer error.

## Measure training first, compiler second

| Workload | Record | First comparison |
|---|---|---|
| Training | Examples or tokens per second, median and tail step times, peak host/device memory, final loss and quality | Same model, input windows, seed, batch, dtype and step count. Split data loading, forward, backward, optimizer, transfers and synchronization. |
| Kernels | Shape, dtype, warm-up count, synchronized elapsed time, bytes moved and numerical error | Compare to [CPU ops](../../crates/efe_interp/src/ops.rs) and [built-ins](../../crates/efe_interp/src/builtins.rs) at actual model shapes. |
| Compiler | Cold and warm build time, peak memory, IR bytes per second and generated size | Separate scanning, parsing, resolution, checking, lowering, AD, code generation, assembly and linking. Include the backend and then compiler self-build. |

Pin commits, tool versions, host, device, power settings and data hashes.
Time a release binary after compilation. Warm up, alternate candidate and
baseline, retain individual results and summarize spread. Include end-to-end
time with setup and I/O alongside steady-state steps. Prioritize a measured
training bottleneck. Check allocations, unnecessary copies and repeated
work before changing arithmetic. For compiler speed, profile known risks
such as repeated pattern interval merging and prelude discovery on the
actual compiler corpus.

## GPU backend

**Owner choice when the first kernels are scoped.** Select available hardware,
driver/toolchain and kernel output format, how the host launches it, supported
dtypes, and what happens to unsupported operations. Keep the x86-64 host
assembly choice separate from GPU instruction or source format.

1. Inventory the tensor ops and shapes on one real step, including
   backward operations. Define placement, strides, layout, alignment,
   checked sizes, lifetimes, copies, synchronization and error reporting.
   Preserve the CPU path as a reference.
2. Generate an elementwise kernel on contiguous inputs first. Test zero,
   one, odd lengths, non-multiples of the workgroup size, broadcasts,
   aliases and bounds. Compare the full result before measuring speed.
3. Add reductions, matmul, softmax, cross-entropy, embedding/gather and
   their backward operations according to measured step cost. Check
   reduction order, overflow, accumulation precision, repeated-index
   updates and determinism separately. Make every CPU fallback and
   host-device transfer visible in a trace.
4. Keep weights, working buffers and optimizer state on the device across
   steps where possible. Synchronize before reading timers or checking
   output. Compare one update, then a training curve, peak memory and
   throughput. Consider tiling, fusion and buffer reuse after parity.
5. Keep host-only tests for generated text, launch shapes and unsupported
   operations. Require a real-device result for GPU speed claims. Record
   hardware and driver details, failing shapes, seed and generated kernel
   text with the run.

## ML library and parallel execution

Plans that nobody works on yet, such as pretrained weights, lists of layers and text tools, are in [the roadmap](../roadmap.md).

| Work | First deliverable | Required demonstration before relying on it |
|---|---|---|
| Save and load | Versioned metadata for named parameters, buffers, shapes, dtypes, byte order and payload lengths. Distinguish inference weights from resumable state. | Load in a fresh process. Reject incompatible names, invalid sizes, truncation and corrupted data without partially updating a live model. |
| Exact resume | Save optimizer slots, scheduler, step, data cursor, shuffle order and complete [RNG state](../../crates/efe_interp/src/rng.rs), including cached normal samples. Include early-stop state and any loss scaler. | Compare an uninterrupted run with stop/save/restart at the same step. Check the next batch, update, weights and evaluation on a deterministic configuration. |
| Loaders | Start with IDX batches and byte windows. Define split, shuffle, seed, batching, last partial batch and bounded prefetch. | Show sample coverage, no held-out leakage, bounded memory and resume at a batch boundary. |
| Layers and optimizers | Reuse current layers and momentum SGD. Candidate additions include real multi-head attention, rotary positions and an adaptive optimizer. | Derive a small update by hand, compare several steps, check every parameter and buffer, and measure held-out quality. Choose architecture with the owner. |
| Mixed precision | Choose parameter storage, compute, accumulation and update dtypes separately. A first experiment is `f32` master weights with `bf16` compute. | Compare against the current example and a higher-precision run. Track casts, underflow, overflow, non-finite gradients, quality and memory. |
| Threads | Decide ownership, thread pool, work partitioning, reduction order and deterministic mode. Current interpreter values use single-threaded `Rc`. | Compare one thread and several on uneven work, shared reads, writes and failures. Avoid sharing mutable interpreter objects across workers. |
| Multiple GPUs | Start with data parallel replicas. Define sharding, weighted gradient reduction, clipping order and synchronized updates. | Compare one global batch with the single-device result, including unequal final shards. Record communication time and peak memory per device. |
| Multiple machines | Define membership, ranks, collective order, timeouts, checkpoint ownership and restart policy. | Interrupt one worker deliberately. Show clean failure or recovery from a consistent checkpoint without duplicate samples or updates. |

If worker `i` reports a mean gradient `g_i` over `n_i` examples, the global
mean is `sum(n_i * g_i) / sum(n_i)`. Averaging worker means directly biases
a short final shard. For token losses use the appropriate count of valid
tokens. Compare clipping after the global reduction with the serial rule.

## Tools, standard library and packages

- **Formatter.** Start from token spans and recover comments and whitespace
  from source gaps. Preserve line breaks that determine calls and indexing.
  Require idempotence, stable comments and equivalent parsed structure.
  Include format strings, Unicode, patterns, layers and multi-file inputs.
- **Language server.** Reuse the module graph, spans, diagnostics, resolver
  and type tables. Start with diagnostics, go-to-definition and hover.
  Test source edits and position conversion on multibyte text and CRLF.
  Invalidate dependents after a public signature changes.
- **Debugger.** Map IR, generated instructions and inlined or generated AD
  code to source. Begin with breakpoints, stepping, stack frames and local
  values. Bound tensor previews. Test a loop, prelude call and runtime error
  in an imported file.
- **Standard library.** Grow from [the prelude](../../std/prelude.efe)
  into explicit modules. Keep compiler primitives small and test Efe
  implementations, including those no sample imports. Clarify which names
  remain implicit.
- **Packages.** Start with a local multi-module dependency. Decide manifest,
  versions, lockfile, checksums, caching, conflicts and distribution later.
  Test clean and offline builds, cycles, conflicting versions, an altered
  dependency and stable resolution across machines.

## End-to-end proof — a small Cassandra-like model

No Cassandra architecture, dataset, hardware budget or score has been
selected. At this milestone agree the task, model specification, evaluation
split, metric, resource limit and success criterion before training. Keep a
small deterministic developer case alongside the real run.

1. From a clean checkout build the native compiler, verify the fixed point,
   resolve dependencies and build the project from Efe sources. Record
   compiler, runtime, target, package lock, config, data hashes and seed.
2. Check a tiny batch by hand or against the CPU reference. Overfit a small
   sample, then train on the agreed split. Record loss, validation metric,
   throughput, memory and elapsed time.
3. Interrupt training, resume in a fresh process and compare against an
   uninterrupted control. Load exported weights independently for evaluation
   and a representative prediction or generation.
4. Deliver source, reproducible commands, environment details, model and
   dataset provenance, a run report and a way to verify artifacts. Keep
   large data and weights outside Git. Document any host runtime, GPU tool,
   CPU fallback or manual preparation still required.

A future handoff should end with the exact revision, evidence, unresolved
choices and one next experiment. This lets the next contributor resume
without reconstructing the project from chat history.

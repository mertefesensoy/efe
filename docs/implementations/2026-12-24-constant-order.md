# Constants are computed after everything they need

- **Date:** 2026-12-24
- **Status:** implemented
- **Scope:** `efe_check` (order and cycles), `efe_ir` (lowering, verifier), the IR
  specification, a new fuzzer

PR 4e of the [pre-freeze plan](../self-hosting/pre-freeze.md). The independent review of
the IR reader (PR 5) found two bugs in the Rust seed. Both are fixed here, before
`efe-ir 1` freezes. Decisions 293 to 296.

## 1. Problem / Motivation

**Order.** A top-level constant was computed after the constants its own expression
names, but not after those that the functions it calls read:

```efe
let N = f();
fn f() -> i64 { M }
let M = 3;
fn main() { print(N); }
```

`efe run` stopped with "internal error in the interpreter: constant `M` used before it
is computed", and `efe ir` printed `@N` before `@M`, so a backend would have computed
them in the wrong order too. Where only a size needed the later constant, nothing
stopped at all: with `let M = g();` 3, `fn f(x) -> tensor[f32; M] { x }` accepted a
tensor of size 2.

**A constant of type `()`.** `fn u() {} let G = u();` type-checks, but `efe ir` stopped
with an internal error: the initializer returned a value, and a function of type `()`
has none to return.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/const_order.rs` | New: the graph of what constants need, their order, and the cycle error with its path. |
| `crates/efe_check/src/{checker,expr,ops,lib}.rs` | Record what each method call may run and which operators make a layer; `CheckOutput::constant_order`. The old cycle error, without a path, is gone. |
| `crates/efe_ir/src/lower/mod.rs` | Takes the checker's order instead of working out its own. |
| `crates/efe_ir/src/lower/func.rs` | An initializer of type `()` ends in `return` without a value. |
| `crates/efe_ir/src/verify/order.rs` | New: the verifier's check of the order of globals. |
| `docs/ir/efe-ir-1.md` | States which globals a body may read, under "Globals". |
| `crates/efe_interp/tests/orderfuzz.rs` | New: the fuzzer. |
| `crates/efe_interp/tests/constants.rs` | New: order, cycles, methods by name, and `()`. |
| `crates/efe_check/tests/check.rs`, `crates/efe_ir/tests/verify.rs`, `crates/efe_cli/tests/modules.rs` | Cycle messages, broken modules for the verifier, and constants across modules. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The rule, the decisions and the plan. |

No golden changed.

## 3. Implementation Approach

**The graph.** The checker makes a node for each constant, function, method, struct, enum
and layer, and an edge for each name of one inside another: in an expression, as a size
in a type, and through the types of fields. Building a layer is a node of its own,
since it runs the members' initializers. A method call leads to the method that the
receiver's type says. This runs after every body is checked, because only then is
that type known.

**Methods found by name.** Where the receiver's type is unknown, the call can run any
method of that name whose layer can exist by then: one that some constant's code makes,
by building it or by arithmetic on layers (`a + b` makes a new one). The search starts
from all the constants. When it meets code that makes a layer, that layer's methods are
added wherever their name is called and are searched in turn, so a method that makes
another layer counts as well. It ends when nothing new is found.

**The order.** Constants are placed depth-first in source order, as before: each one's
needs first, those in source order. A constant met again before it is placed needs
itself. Then the shortest way back is found for each cycle and reported once:

```text
error: constant `N` is defined in terms of itself: `N` → `f` → `M` → `g` → `N`
  = help: a constant is computed before `main` starts, after all that the functions it
    calls can read, even in a branch they don't take: pass the value as an argument, or
    split the function
```

**The verifier** checks the same rule from the IR alone: `global.get` and sizes in types
are reads, `call` and `call.method` are edges, and `layer.new` makes a layer. The
specification states it in those terms, so the Efe reader can check it too.

## 4. Mathematical / Statistical Details

Write `a → b` if the code of `a` names `b`. A constant `c` **needs** a constant `d` if
there is a path from `c` to `d`. The order is valid if every constant comes after all
it needs, and one exists exactly when no constant needs itself.

- **Calls by name.** Let `E` be the set of layers that can exist before `main`. It is
  the smallest set such that a layer is in `E` if code reachable from a constant makes
  it, where a call of `m` by name reaches `L.m` for each `L` in `E`. Adding a layer only
  adds paths, so the set only grows and the search ends.
- **The checker's cost.** Once a constant is placed, everything its search met leads
  only to placed constants, so no later search follows it. Most programs are then linear
  in the size of the graph. The worst case is quadratic: a chain of functions in which
  each reads the next constant and calls the next function.
- **The verifier's cost** is linear. It visits the globals in order. What global `i`
  reached reads only globals before `i`, so it needs no second look for a later one.
- **Why the verifier accepts what the checker accepts.** Each edge the verifier follows
  comes from one the checker has: an op's type names a size or a layout only if the
  source names it, in that function or in one it reaches. Or the type comes from a
  constant that the function reads. Then that constant needs the size, so it comes
  after it, and whatever reads the constant comes later still.

## 5. Design Decisions

- **Where methods found by name stop** (decision 296). Counting every method of that name
  is simpler, but it rejected programs that run today: a layer used only in `main` could
  form a cycle through a common method name. Ordering by such calls without ever
  reporting an error would have left real cycles to run time, and every backend would
  have had to track which globals are computed.
- **Branches that never run count** (decision 294). `fn f(deep: bool) -> i64 { if deep { N }
  else { 1 } }` with `let N = f(false);` ran before and is now an error. Otherwise
  whether a program is accepted would depend on values.
- **The checker decides the order, and lowering takes it.** Lowering had its own copy of
  the old rule. Two copies could disagree, and only the checker knows receivers' types.
- **`()` works rather than being an error**, because `let x = u();` works in a function. The
  same program prints the same with its constants at the top level or in `main`.

**What changes for programs.** Some that ran are now rejected: a cycle through a branch
that isn't taken, and one through a method found by name when its layer can exist but
never reaches the call. No golden, example or existing test is among them. If
initializers print, their output can come in a different order.

## 6. Verification

```powershell
cargo test --workspace
cargo test --release -p efe_interp --test constants
$env:EFE_ORDERFUZZ = "20000"; $env:EFE_ORDERFUZZ_SEED = "97001"
cargo test --release -p efe_interp --test orderfuzz -- --nocapture
```

On Windows 11, rustc 1.95.0:

- **The fuzzer** writes programs with constants (of numbers, of `()` and holding layers),
  functions, layers and up to three modules, and shuffles the declarations. Its own
  model says whether a constant needs itself, by a plain search, and what each program
  prints, by computing each constant when it is first read. 80,000 programs (seeds 97001
  to 97004), each in two orders, all agree: 68,932 runs printed what the model says,
  2,824 stopped with a size that doesn't fit, and 88,244 got only cycle errors with a
  path the model has.
- **The verifier, by the same model.** Swapping two neighbouring globals must be an error
  exactly when one needs the other. It was, in all 82,906 swaps that must fail and
  250,128 that must not.
- **With the order fix taken out** (constants placed without following functions), 279 of
  400 programs fail: 208 with a cycle that isn't reported, and 71 whose globals the
  verifier finds out of order. On `main`, 375 fail. That count mixes causes: 208 missed
  cycles, 95 constants of type `()`, 1 stop at a constant not computed yet, 19 cycle
  errors without a path, and 52 orders that `main`'s verifier has no rule for.
- **Four smaller breakages** are each found in 400 programs too: not repeating the search
  for layers (12 fail), ignoring arithmetic on layers (7), and leaving sizes in layouts
  (15) or methods by name (21) out of the verifier.
- **The soundness mode** finds nothing in the tests of `constants.rs` or in 15,000 programs of
  the fuzzer (seeds 98001 to 98003).
- **Holding and making layers.** Twelve ways to make or hold one (a list, map, struct,
  enum, another constant, an initializer, a method found by name, arithmetic, and so on)
  are an error when a constant does it, and run when only `main` does.
- **Shapes the fuzzer doesn't write**, such as enum payloads, generic calls, gradients and
  sizes with arithmetic, are 13 programs in `tests/efe/constants/`. Eighteen kinds of
  receiver, such as an `if` that joins a layer with an untyped value or a loop
  variable, each lead to the right method.
- **PR 5's reader**, unchanged, reprints the IR of those programs and of ones with `()`
  constants exactly.
- **Cost.** `efe ir` on the reader's source (4,800 lines) takes 122 ms, against 112 on
  `main`, with the same IR. The worst shape above takes 966 ms at 8,000 constants,
  against 507. Medians of 11 runs.
- **Suites.** 1,202 tests pass in debug and 1,203 in release, with fmt, Clippy and the docs
  clean and a build with Rust 1.85.

**The owner's Linux review** of [#41](https://github.com/mertefesensoy/efe/pull/41) at
`b658fd9` found nothing: 1,202 release tests, 10,000 programs of this fuzzer with new
seeds, and 10,300 programs of the owner's own against a separate model, with generics,
enums and `grad`.

**Not checked:** macOS, other than in CI. The fuzzer doesn't write generics, enums
or `grad`, which only the 13 programs cover.

## 7. Related Docs

- [`efe-ir 1`](../ir/efe-ir-1.md), "Globals"
- [Pre-freeze plan](../self-hosting/pre-freeze.md), PR 4e

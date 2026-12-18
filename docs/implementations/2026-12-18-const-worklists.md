# The constant helpers walk with work lists

- **Date:** 2026-12-18
- **Status:** implemented (branch `const-worklists`, not committed)
- **Scope:** `crates/efe_check/src/checker.rs`, `consts.rs`; the checker's
  and the IR's stack tests; the README and MEMORY.md

## 1. Problem / Motivation

Found while building Stage G2b and present on `main` since Stage G1d
(adaptive locals, decision 128): a long chain of literals in an adaptive
local, `let s = 1 + 1 + …` with 760 terms inside 250 nested `if`s, needed
1,730 KiB of stack to check in a debug build. The stack tests promise that
every program that parses cleanly checks on 1 MiB, the size of a Windows
main thread; no test covered this shape, so the promise was broken
silently. Four helpers that decide and compute a constant's value while
compiling recursed down the operator chain: `constant_expr` (is it a
constant expression?), `consts::eval` (its value, decision 137),
`has_bits` (did a bit operator compute it?, decision 125) and
`has_division` (did a `/`?, decision 133's fix). The owner decided to fix
it in a change of its own, before Stage G3 (decision 159).

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/checker.rs` | `constant_expr`, `has_bits` and `has_division` walk the expression with a work list. |
| `crates/efe_check/src/consts.rs` | `eval` evaluates in post-order with a work list and a value stack; the operators moved into `unary` and `binary`. |
| `crates/efe_check/tests/stack.rs`, `crates/efe_ir/tests/stack.rs` | The longest constant chains the parser accepts, on 1 MiB: 773 terms in an adaptive local and in a typed one inside 250 nested `if`s, and 1,024 terms in a top-level constant. |
| `README.md`, `memory/MEMORY.md` | The new stack shapes; decisions 158–159 and two TODOs. |

## 3. Implementation Approach

The three predicates push a node's operands on a `Vec` and pop until it is
empty, returning as soon as the answer is known: `constant_expr` returns
`false` at the first operand that isn't constant, `has_bits` and
`has_division` return `true` at the first bit operator, `/`, or name of a
constant computed by one. The answers are the same as the recursive
versions': each visits the same nodes, and `||`/`&&` over the operands
becomes "any"/"all" over the work list.

`eval` meets each operator node twice: the first time it pushes the node
back, marked, then its right operand, then its left, so the left is
evaluated first, as before; the second time both values are on the value
stack, and it applies the operator (`unary`, `binary`, the old code
unchanged). Any operand that can't be known makes the whole value unknown
(`?`), as before. The stack holds at most the chain's length in entries on
the heap, and the frame is constant.

## 4. Mathematical / Statistical Details

None: the arithmetic is unchanged (`int_op`, `float_op`, `storage`), only
the order of traversal moved from the call stack to a `Vec`.

## 5. Design Decisions

1. **Work lists, not a depth limit.** A limit would refuse programs the
   parser accepts; the rest of the checker already walks expressions with
   work lists (`expr.rs`), so the helpers now match it.
2. **The longest chains the parser accepts** were found by bisection with
   `efe check`: 773 terms inside 250 nested `if`s (the 1,024-level
   expression limit counts each `if`), and 1,024 at top level.
3. **Three shapes in the test:** an adaptive local (all four helpers), a
   typed local (G2b's known values, through `constant_expr` and `eval`),
   and a top-level constant (G1e's weak constants).
4. **CI runs the stack tests in debug only;** release was checked here.
   The release step in CI runs the depth-limit tests, as before.

## 6. Verification

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_check --test stack
cargo test --release -p efe_ir --test stack
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

All pass on Windows 11 with rustc 1.95.0: **859 tests** (857 at G2b: the
checker's and the IR's new stack test). The stack tests of the parser,
resolver, checker and IR, and the depth-limit tests, pass in release too.

**The stack** (debug, bisected to 8 KiB with a probe running the stages on
a thread of the given size):

| Shape | Before | After |
|-------|-------:|------:|
| 760 literals in an adaptive local, inside 250 `if`s, checked | 1,730 KiB | 643 KiB |
| 773 literals, the parser's limit, checked | — | 643 KiB |
| 773 literals, lowered, verified and printed | — | 643 KiB |
| 760 variables (`c + c + …`) inside 250 `if`s, checked | 833 KiB | 643 KiB |

643 KiB is the parser's own cost for 250 nested `if`s with the chain: the
checker no longer adds to it.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-18-g2b-patterns.md`, section 6: where the
  gap was found.
- `docs/implementations/2026-12-18-g1e-path-liveness-and-constants.md`:
  the constant evaluation (decision 137).
- `memory/MEMORY.md`: decisions 158 and 159.

# `remove` of a value of unknown type

- **Date:** 2026-12-25
- **Status:** implemented, on `codex/remove-unknown`, on top of PR 4h (#45).
- **Scope:** `efe_check`, `efe_interp`, documentation. PR 4i of the [pre-freeze plan](../self-hosting/pre-freeze.md), before the freeze.

## 1. Problem / Motivation

`remove` is one name for two built-ins: `remove(xs, i)` on a list and `remove(m, k)` on a map. Where
the checker doesn't know the type of the operand, it took the list form. On `main`:

| Program, where `u` hides a type | Result |
|---|---|
| `remove(u([0: 5, 1: 6]), 1)` | Prints `list[unknown]`, and gives a map |
| `remove(u(["a": 1]), "a")` | Doesn't compile: "argument `i` of `remove` should be `i64`" |
| `remove(u([1_u8: 5]), 1)` | Error: the literal is printed as an `i64`, though `m[1]` finds the key |

The first is a value that doesn't fit its printed type, so a backend would read a map as a list. The
soundness mode reported it, in a test of PR 5. No fuzzer calls `remove` on a map of unknown type.

In untyped code, some built-ins also said "internal error" for a mistake in the program: `push`, `pop`,
`insert`, `last`, `concat` and `chars` on a map, and `get`, `has`, `keys` and `values` on a list.

## 2. The owner's answer of 2026-12-25

A PR of its own before the freeze (decision 312). `remove` of a value of unknown type prints `unknown`
and takes any key. With a known list or map nothing changes: a wrong index or key still doesn't compile.
Proper errors replace "internal error". A sweep of each built-in on each kind of value of unknown type
stays as a test: no result may differ from its printed type, and no message may contain "internal error".

## 3. What Changed

| File | Change |
|---|---|
| `crates/efe_check/src/builtins.rs` | `remove_rule` decides between the list's rule, the map's, and the one for a value of unknown type. |
| `crates/efe_interp/src/interp.rs` | `check_container` checks, in one place, the first argument of every function of a list, a map or a `str`. |
| `crates/efe_interp/tests/unknown.rs` | New: the sweep, `remove` on untyped lists and maps, uses of its result, copies, and the new messages. |
| `crates/efe_interp/tests/maps.rs` | One message: `remove(m, 1)` of an untyped map with `str` keys names the key `{integer}`, as `has`, `get` and `m[1]` do. It said `i64`. |
| `crates/efe_check/tests/maps.rs` | Keys that `remove` takes of an unknown value, and the mistakes that still don't compile. |
| `README.md`, `HANDOFF.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | Decision 312, two TODOs, rows for PRs 4h and 4i, and the next action. |

## 4. Implementation Approach

**Checker.** `remove_rule` looks at the type of the operand, given by position or as `xs:`.

| Operand | Rule | Result |
|---|---|---|
| A map, by position | The map's: the key has to fit the key type | The map's type |
| `unknown` | Two arguments, of any type | `unknown` |
| Anything else | The prelude's signature for lists | `list[T]` |

The second row binds both arguments to `unknown`, as a parameter without a type does. So a literal key
stays an untyped number, and `[]` or `Option.None` needs no type. `has` takes the same keys.

**Interpreter.** `check_container` runs before a call goes to the list or the map functions, so neither
has to handle the other kind. The message follows the others: "`push` takes a list, not `map`".

## 5. Design Decisions

- **`unknown`, not a type that means "a list or a map".** The format has no such type, and a new one
  before the freeze would cost every reader and backend a case.
- **The labels `xs:` and `i:` still work** on a value of unknown type, since programs that use them on
  an untyped list run today. `i:` takes any key there too.
- **An index of another integer type** works on an untyped list, as `xs[0_u8]` does.
- **More is checked when the program runs.** `list[unknown]` still told the checker that the result is a
  list, so `sum(remove(x, 0))` of an untyped `x` didn't compile. Now it stops when it runs, as `sum(x)`
  does.

## 6. Verification

`cargo test --release -p efe_interp --test unknown` and `cargo test --release -p efe_check --test maps`:

- **The sweep.** 104 names, all that the prelude has and the conversions, with one to three arguments,
  on 24 kinds of value: integers and floats, typed and untyped, `bool`, `str`, tensors, a range, lists,
  maps, empty ones, a struct, enums, a layer and `()`. A third argument is one of three. Every built-in
  gave a value at least once, and the test asserts that. The exception is `parameters`, which nothing
  implements. Without the fix, 458 calls are wrong: 2 print a wrong type, and the rest say "internal
  error". The sweep takes 3 s in debug.
- **`remove` of an untyped map**, 11 maps and keys (integers, `str`, `bool`, `Option`, an enum, a struct
  and a list), each key written out and untyped, by position and by name. **Of an untyped list**, 5
  indices and 12 wrong ones, also both ways. All run with moves on and off, and in the soundness mode.
- **The result** in a typed variable of the right and of a wrong type, a `for`, `push`, a second
  `remove`, and a variable that goes on changing.
- **A loop** of 1,000 `m = remove(m, k)` in untyped code copies nothing.
- **What still doesn't compile:** a wrong index on a known list, a wrong key on a known map, a wrong
  number of arguments, a wrong label, and a dropped result.

Not kept as tests:

- **Old and new side by side.** 600 programs that remove from an untyped list and use the result: 528
  behave the same, 64 stop when they run where they didn't compile, and 8 run now
  (`len(r, axis: 0)`). Every program that ran before gives the same.
- **Operators and syntax.** 67 forms, such as `a + b`, `a[b]`, `match` and `for`, on the same kinds of
  value: 3,043 results, none wrong.
- **PR 5's reader** accepts nine programs with the new line and prints them back unchanged. The Rust
  verifier accepts every program of the tests.
- **The IR of all 66 Efe files** in the repository is the same as before, and no golden changed.

**Checks**, Windows 11, rustc 1.95.0:

- All 1,246 debug and 1,247 release tests pass. In the full run, one older test also failed in debug:
  `typed_inserts_cost_what_inserts_cost` compares two clock times, and six parts of the check ran at
  once. Alone it passes, in debug and in release.
- New fuzzer seeds, with no finding: 6,000 programs of movefuzz (100901), 10,000 of boundaryfuzz
  (100902), 3,000 routes (100903), 20,000 of soundness (100904 and 100905) and 1,000 of orderfuzz
  (100906). The map tests also pass in the soundness mode.
- Clippy and formatting are clean, the docs build without a warning, and it builds on Rust 1.85. That
  version reports an unused variable, on `main` too.
- Loops of `push`, `pop`, `has` and `remove`, typed and untyped, take the same CPU cycles as before: a
  ratio of 1.00 in 9 pairs, and 1.03 for a copy of the same program.

**Not covered.** Linux and macOS outside CI. The sweep calls a function with values of unknown type, but
not with lists or maps that have such values inside.

## 7. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [Maps](2026-12-19-g3c-maps.md), where `remove` got its second meaning
- [Lookups with keys of another type](2026-12-24-map-keys.md)

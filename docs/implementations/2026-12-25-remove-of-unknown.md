# `remove` of a value of unknown type

- **Date:** 2026-12-25
- **Status:** planned, on `codex/remove-unknown`, on top of PR 4h (#45).
- **Scope:** `efe_check`, `efe_interp`, documentation. PR 4i of the [pre-freeze plan](../self-hosting/pre-freeze.md), before the freeze.

## 1. Problem / Motivation

`remove` is one name for two built-ins: `remove(xs, i)` on a list and `remove(m, k)` on a map. Where
the checker doesn't know the type of the operand, it took the list form. On `main`:

| Program, where `u` hides a type | Result |
|---|---|
| `remove(u([0: 5, 1: 6]), 1)` | Prints `list[unknown]`, and gives a map |
| `remove(u(m), "a")` | Doesn't compile: "argument `i` of `remove` should be `i64`" |
| `remove(u([1_u8: 5]), 1)` | Error: the literal is printed as an `i64`, though `m[1]` finds the key |

The first is a value that doesn't fit its printed type, so a backend would read a map as a list. The
soundness mode reported it, in a test of PR 5; no fuzzer calls `remove` on a map of unknown type.

In untyped code, some built-ins also said "internal error" for a mistake in the program: `push`, `pop`,
`insert`, `last` and `chars` on a map, and `get`, `has`, `keys` and `values` on a list.

## 2. The owner's answer of 2026-12-25

A PR of its own before the freeze (decision 312). `remove` of a value of unknown type prints `unknown`
and takes any key; with a known list or map nothing changes. Proper errors instead of "internal error".
A sweep of each built-in on each kind of value of unknown type stays as a test: no result may differ
from its printed type, and no message may contain "internal error".

## 3. Plan

1. **Checker.** `remove` with an operand of type `unknown`: two arguments without names take any key, and
   the result is `unknown`. With names (`xs:`, `i:`) the list's signature still checks them, and the
   result is `unknown` too, since the operand may be a map all the same.
2. **Interpreter.** The built-ins on lists, maps and strings check the kind of their first argument in
   one place, with one error that names what they take and what they got.
3. **Tests.** The sweep over all built-ins and kinds of value; `remove` on untyped lists and maps with
   each kind of key, with moves off and in the soundness mode; its result in a typed variable, a `for`,
   a `push` and a second `remove`; and the cases that must not change.
4. **Checks.** The verifier and PR 5's reader accept the new line, no golden or example changes, and a
   loop of `remove` in untyped code still changes its map in place.

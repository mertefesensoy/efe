# Constants in any order, and two operations on open types

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/checker-follow-ups`, from `main` at `44c9688`, with `3995373` merged in.
- **Scope:** `efe_check`, tests in `efe_interp`, documentation. No golden, no example and no sentence of
  `efe-ir-1.md` changes. No new decision: the owner's answers apply decision 347 and the README.

## 1. Problem / Motivation

The review of decision 347 left three points, and the first one led to a fourth.

- **A wrong path in a cycle error.** In program 4080 of the order fuzzer (seed 690114433), `C4` waits on
  a real cycle and calls `m1` on an item of `C0`, an `L1`. The error named `L0.m1`. The checker typed the
  constants on a cycle, and those waiting on one, *before* all others. So the type of `C0` wasn't known
  yet, and a method on an unknown type counts by name alone. This needs a real cycle, which has its own
  error, so no valid program was refused because of it.
- **Valid programs refused, depending on the order of the file.** This is the serious one. The README says
  that constants are visible "in any order". But this was an error, and ran with `K` above `A`:

  ```efe
  fn f(x: tensor[f32; K]) -> tensor[f32; K] { x }
  let A = f([1.0, 2.0]);
  let K = 2;
  ```

  The checker looked for what a constant needs only in the names of its own expression. It missed sizes in
  the signature or the fields of what the constant uses, sizes in an inner `let`, and patterns.
- **`exp(v)` on an open type** settled `v` as a tensor of a shape that belonged to that one call. No other
  tensor fits it, so the right `push` after it was refused.
- **`remove(v, "a")` on an open type** said that the index should be an `i64`, although `v` is a map
  from a later line.

## 2. What Changed

| File | Change |
|---|---|
| `crates/efe_check/src/const_order.rs` | New: `typing_order`, from the uses that name resolution recorded, and `placed`, which sorts |
| `crates/efe_check/src/checker.rs` | `constants` uses that order and types the constants on a cycle last. The old search for names is gone |
| `crates/efe_check/src/generics.rs` | The search for components takes any kind of node |
| `crates/efe_check/src/expr.rs` | A call leaves the sizes it doesn't settle open in the type of an open argument |
| `crates/efe_check/src/builtins.rs` | `remove` with a key that no list takes gets the error of decision 347 |
| `crates/efe_interp/tests/constants.rs` | 4 new tests, most of them in every order of the declarations |
| `crates/efe_interp/tests/orderfuzz.rs` | Every second program needs sizes and patterns while compiling |
| `crates/efe_interp/tests/settled.rs` | 3 new tests. The test's list of accepted wrong errors is shorter |
| `README.md` | Constants as sizes and patterns, and `remove` on an open type |
| `memory/MEMORY.md` | The next action and four TODOs |
| `docs/self-hosting/compiler.md`, `docs/self-hosting/pre-freeze.md` | The executable writer is done, packed lists are next |

## 3. Implementation Approach

### The plan, written before the code

1. Type a constant after all that it needs, wherever the file declares it, and those on a cycle last. The
   order in which constants *run* stays as it is.
2. Teach the order fuzzer each of those needs. It has to fail on `main` first.
3. `exp`: fill the open type with a tensor of unknown shape. Correct the TODO, which named `sum` wrongly.
4. `remove`: the error of decision 347, with its hint. `v` doesn't become a map, and `remove(v, 0)` stays.

### The order of typing

There are two orders, and only the first one changes:

- **Typing** (`typing_order`) comes before the rest of the check. A constant needs each constant that
  its declaration names anywhere, patterns and inner types included. It also needs the constants in the
  *types* of what it names: the signature of a function, the fields of a struct, an enum or a layer, and the
  types that those name in turn. Bodies and initializers have no part in it.
- **Running** (`order_constants`) comes after the check and does look into bodies. It isn't touched.

`typing_order` reads the uses that name resolution recorded, as the run order does. So it can't miss a form of
the syntax, which is how the old walk over the expression went wrong. For each constant it searches through the
types and stops at the constants. Types aren't nodes of the sort itself, since a type may hold itself.

**Methods.** Which method `x.m(…)` means isn't known before `x` has a type. The signatures of all methods
named `m` count, but only as a wish, so a wish never makes a cycle error. Constants whose needs and wishes lead
to each other form a circle (a strongly connected component). When only wishes are left, the next constant is one
of a circle that waits for nothing outside itself, and within it the first of the file. One that merely waits
behind a circle waits on. The search for components is the one that the check of generic calls already had.

**Cycles.** A need is always an edge of the run order too, so a constant without a place is always
reported there. Such constants are typed last, when all other types are known.

### Open types

- `bind_ty` fills an open argument with the parameter's type. The sizes and the rest `..S` that the
  call hasn't settled are now unknown in it, as they are in a call's result.
- `remove` asks for the type of `v` if the key's type is known and isn't an integer. The result keeps
  the open type of `v`, not the error type. In `v = remove(v, "a")` the error type would settle `v`, and the hint
  could only guess what a later line says.

## 4. Mathematical / Statistical Details

None beyond strongly connected components (Kosaraju's algorithm) and a topological sort (Kahn's algorithm) with two kinds of edges. With `n` constants, it costs the sum
of what each one reaches through types. The time to check 5,000 constants in a chain went from 159 to 162 ms, best
of three. The worst cases I built, 3,000 constants that each reach 400 types or 500 methods, went from 40 to 131 ms
and from 67 to 216 ms, with nothing else running.

## 5. Design Decisions

- **Dependencies, not "sizes first".** The first proposal typed all constants used as sizes before the others.
  It failed where a size needs another one: `let K = len(g([1.0, 2.0]));` with `g` using a later `M`. It was
  also wrong in kind: a size isn't special, only needed. The code is longer than the 50 lines first
  estimated: about 120 more than before.
- **One limit is left.** Constants that call methods of one name can still depend on the order of the file. Every
  method of that name counts, so constants can seem to need each other in a circle, directly or through others,
  though they don't. Then the first of the circle in the file goes first. This is refused, and runs with `J`
  above `X`:

  ```efe
  layer Q { param w: tensor[f32; 1]; fn m(self) -> i64 { 1 } }
  layer P { param w: tensor[f32; 1]; fn m(self, x: tensor[f32; J]) -> i64 { 3 } }
  layer R { param w: tensor[f32; 1]; fn m(self, x: tensor[f32; X]) -> i64 { 4 } }
  let X = { P(w: [1.0]).m([1.0, 2.0]); 2 };
  let J = { Q(w: [1.0]).m(); 2 };
  ```

  `J` never needs `X`: only the unused `R` makes it look so. `main` does the same. It is a TODO.
- **The circles came late.** The first version took the first constant of the file whenever only wishes were left.
  A constant that only waited behind a circle could then go too early, and a valid program was refused. The
  order fuzzer didn't find it, since none of its sizes called a method. Now some do.
- **An error for `remove`, not a new rule.** Making `v` a map for a key such as `"a"` was offered. The owner chose
  the error of decision 347.
- **Four of 40,000 random programs that were refused now stop at run time,** with an error of `push`. After `exp(v)`,
  the shape of `v` is unknown, so the checker no longer compares the shapes of two later items. `sum(v)`
  already worked that way.

## 6. Verification

```powershell
cargo test --release -p efe_interp --test constants --test orderfuzz --test settled
```

- **It fails on `main`.** Three of the four new tests in `constants.rs` fail with `main`'s checker. The fourth is
  the one on cycles, which already had their error. In 2,000 programs of the new order fuzzer, `main` fails 743.
- **Order fuzzer:** 36,000 programs pass, 6,000 each for the seeds 1 to 5 and 690114433.
- **The run order is the same.** For 3,000 programs of the old fuzzer, in two orders each and with neighbouring
  constants swapped, `main` and this branch write the same 15,826 IR files. They hold the constants in run
  order.
- **Programs that run today:** of 40,000 random programs with open types, 13,374 run on `main`. All of them give
  the same output and the same IR. 108 that `main` refuses now print, and 4 stop as described above.
- **The 96 `.efe` files** of the repository, those of the executable writer included, give the same IR.
- **Soundness mode:** in 2,000 random programs with open types and the directed tests, all it finds are empty
  containers that carry no type, as on `main`.
- **Not checked here:** what the pull request says.

## 7. Related Docs

- [Types that are settled later](2026-12-25-settled-later.md), decision 347.
- [The order of constants](2026-12-24-constant-order.md), decisions 293 to 296.
- [The order of the pull requests](../self-hosting/compiler.md#the-order-of-the-pull-requests).

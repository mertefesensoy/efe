# Items entering lists and maps, and constraints

- **Date:** 2026-12-22
- **Status:** planned. The audits are done; no code yet. The code starts when
  PR 4a has passed the owner's Linux review and merged.
- **Scope:** `crates/efe_ir` (lowering, printer), `crates/efe_interp`,
  `docs/ir/efe-ir-1.md`

## 1. Problem / Motivation

This is PR 4b of [the pre-freeze plan](../self-hosting/pre-freeze.md)
(decisions 254 and 255), the last one before PR 5 freezes `efe-ir 1`. A
backend that reads the text has to know which printed types and constraints it
can trust. Today it can't trust an item's size, a `where` constraint on an
element type, or, as the audit found, the type of an annotated variable that
is assigned again.

## 2. Audit: how an item gets in

Each route puts a value into a `list[tensor[f32; 2]]`, a map or a generic enum
of the same, in a function that doesn't know its type. The first four columns
are untyped values that don't fit; `f32; _` is a size-3 tensor whose static
type is `tensor[f32; _]`. Built from `c52d940`.

```text
route                         check emitted               size 3       i64    rank 2       str    f32; _   check emitted for f32; _
list literal, annotated       check annotation             stops     stops     stops     stops     stops   check annotation
list literal, argument        check annotation             stops     stops     stops     stops     stops   check annotation
list literal, struct field    check annotation             stops     stops     stops     stops     stops   check annotation
list literal, nested          check annotation             stops     stops     stops     stops     stops   check annotation
push                          none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
push onto a field             none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
push onto an item             none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
insert                        none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
index_set                     none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
index_set, field              none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
index_set, sized struct       none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
index_set, nested             none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
index_set, a list as item     none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
concat with a literal         none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
concat with an untyped list   none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
a generic function            check.call @add              stops     stops     stops     stops  ACCEPTED   none
assigning the whole list      none                      ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED   none
map literal, annotated        check annotation             stops     stops     stops     stops     stops   check annotation
map literal, struct field     check annotation             stops     stops     stops     stops     stops   check annotation
map insert                    none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
map replace                   none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
map insert, field             none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
map of lists, item            none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
map of lists, push(get_or)    none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
get_or's default              check.call @std.get_or       stops     stops     stops     stops  ACCEPTED   none
enum field, annotated         check annotation             stops     stops     stops     stops  ACCEPTED   check annotation
Option.Some, annotated        check annotation             stops     stops     stops     stops  ACCEPTED   check annotation
push of an untyped list       none                      ACCEPTED     stops     stops     stops  ACCEPTED   none
reverse of an untyped list    check annotation; check      stops     stops     stops     stops     stops   check annotation; check.call @std.reverse
values of an untyped map      check annotation             stops     stops     stops     stops  ACCEPTED   check annotation
assigning an annotated map    none                      ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED   none
assigning a struct's field    check field                  stops     stops     stops     stops  ACCEPTED   check field
assigning a typed variable    none                      ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED  ACCEPTED   none
```

What it shows:

1. **Literals are safe.** Their items are checked one by one (`annotation`).
2. **`push`, `insert`, `concat`, `m[k] = v` and `l[i] = v` let another size
   in,** at any depth. An element type, rank or kind that differs is stopped
   by the join. No check is emitted.
3. **A generic function checks an untyped argument, not one of a partly known
   type.** `add(l, x)` with `x: tensor[f32; _]` gets no `check.call`, though
   `T` is `tensor[f32; 2]` from the list. `get_or`'s default is the same.
4. **`Option.Some(v: x)` and other generic enums** check the enum after it is
   built. By then it carries `_`, which passes.
5. **Assigning to an annotated variable checks nothing,** not even the kind.
   This is not an item, and wasn't in the plan:

   ```efe
   fn go(u) { let mut n: i64 = 1; n = u; print(n); }
   fn main() { go("text"); }
   ```

   prints `text`, and the IR says `%4 = local.get $n : i64`. The same on
   `062380d`. The G3b2 record left assignments out of the four boundaries on
   purpose (an argument, a `let`, a field, a return), before the text was to
   be frozen.

`chars`, `keys` of a map with known keys, `read`-functions and the program's
arguments make lists of `str` or of the map's own key type, so nothing of
another type can enter there. `reverse`, `values`, `pop` and `remove` pass on
what is already inside.

## 3. Audit: every `where` constraint

"Printed" is about the declaration in the IR. The message is what an untyped
caller gets.

```text
fn, E: float                      NO   ACCEPTED, prints [1, 2]
fn, E: float, scalar E            NO   ACCEPTED, prints 1
fn, E: int                        NO   ACCEPTED, prints [1.0, 1.0]
fn, E: number                     NO   ACCEPTED, prints [true, true]
fn, E inside a list               NO   COMPILE error: dtype variable `E` is not defined
method, E: float                  NO   ACCEPTED, prints [1, 2]
method by name, E: float          NO   ACCEPTED, prints [1, 2]
fn, T: eq                         yes  `f`'s `T` is `Net` from its first argument, which isn't `eq`
fn, T: key                        yes  `f`'s `T` is `{float}` from its first argument, which isn't `key`
fn, list[T], T: key               yes  `f`'s `T` is `f32` from its first argument, which isn't `key`
method, T: key                    yes  `L.m`'s `T` is `{float}` from its second argument, which isn't `key`
method by name, T: key            yes  `L.m`'s `T` is `{float}` from its second argument, which isn't `key`
struct built, K: key              yes  ACCEPTED, prints 1.5
struct built, K: eq               yes  ACCEPTED, prints 1
struct field written, K: key      yes  ACCEPTED, prints 1.5
struct met by a typed parameter   yes  `g`'s `K` is `{float}` from its first argument, which isn't `key`
struct annotated, K: key          yes  this value should be `S[i64]`, but it is `S[{float}]`
enum built, K: key                yes  ACCEPTED, prints 1.5
map key written, float            -    a map's key can't have a float inside, and this one is `{float}`
map literal key, float            -    a map's key can't have a float inside, and this one is `{float}`
std contains, T: eq               -    `contains`'s `T` is `Net` from its first argument, which isn't `eq`
std index_of, T: eq               -    `index_of`'s `T` is `Net` from its first argument, which isn't `eq`
std abs, E: number                -    `abs` needs a float element type, but this is `bool`
std exp, E: float                 -    `exp` needs a float element type, but this is `i64`
std log, E: float                 -    `log` needs a float element type, but this is `i64`
std sqrt, E: float                -    `sqrt` needs a float element type, but this is `i64`
std round, E: number              -    `round` needs a float element type, but this is `bool`
std floor, E: number              -    `floor` needs a float element type, but this is `bool`
std ceil, E: number               -    `ceil` needs a float element type, but this is `bool`
std sin, E: float                 -    `sin` needs a float element type, but this is `i64`
std cos, E: float                 -    `cos` needs a float element type, but this is `i64`
std tanh, E: float                -    `tanh` needs a float element type, but this is `i64`
std relu, E: float                -    `relu` needs a float element type, but this is `i64`
std gelu, E: float                -    `gelu` needs a float element type, but this is `i64`
std sigmoid, E: float             -    `sigmoid` needs a float element type, but this is `i64`
std softmax, E: float             -    `softmax` needs a float element type, but this is `i64`
std sum, E: number                -    `sum` needs numbers, not `bool`
std mean, E: float                -    `mean` needs a float element type, but this is `i64`
std max, E: number                -    `max` needs numbers, not `bool`
std min, E: number                -    `min` needs numbers, not `bool`
std norm, E: float                -    `norm` needs a float element type, but this is `i64`
std argmax, E: number             -    `argmax` needs numbers, not `bool`
std finite, E: float              -    ACCEPTED, prints [true, true]
std cross_entropy, E: float       -    `cross_entropy` needs float logits, but these are `i64`
std cross_entropy, I: int         -    `cross_entropy` needs integer targets, but these are `tensor[{float}; 1]`
std embed, I: int                 -    `embed` needs integer tokens, not `tensor[{float}; 2]`
```

| Constraint | Printed | Checked for an untyped caller | By |
|---|---|---|---|
| `eq`, `key` on a function's or method's type parameter | Yes | Yes | `check.call`, or the by-name call |
| `float`, `int`, `number` on an element-type variable of a function or method | **No** | **No** | |
| `eq`, `key` on a struct or enum | Yes | **Not where it is built or written.** A typed parameter, `let`, field or return that meets the value does check it. | `check`, `check.call` |
| A map's keys (`key`, implied) | | Yes | `index_set`, `map.new` |
| The prelude's 23 built-ins with a constraint | Not listed: their signatures are in `std/prelude.efe` | Yes, but for `finite`, which accepts `i64` | The built-in |
| `contains`, `index_of` | Yes | Yes | `check.call` |

Typed code is refused while compiling in every one of these, a generic caller
without the constraint included.

## 4. Implementation Approach

One commit each, in this order:

1. **`where E: float`.** Print it in the same `where` clause, in the order it
   is declared. Emit `check.call` before a call whose argument leaves the
   element type of a constrained variable open, as decision 195 does for type
   parameters, and compare the bound there. Typed calls emit nothing. The
   by-name call uses the same comparison. `finite` checks its argument as the
   other built-ins do.
2. **Items entering.** Lowering emits a check of the value against the static
   item type for `push`, `insert`, `concat`, `index_set` and the fields of
   generic enums, where the value's own type leaves something open.
   `check.call` is emitted too where an argument leaves open what another one
   knows of the same type variable (point 3).
3. **Reads,** once the owner has chosen from the measurements below.

Assigned variables, constraints of a struct built by untyped code, the sizes
of structs in a carried type and the name of the new check are the owner's to
decide first.

## 5. Plan for measuring the read options

**Nothing is measured until PR 4a's review is done and the owner says the
machine is free.** The prototypes live on throwaway branches.

**What is compared,** each as a build of its own from one directory:

| Build | Rule |
|---|---|
| Baseline | `main` after PR 4a |
| Read | Check an item when it is read, if the container doesn't carry the sizes its static type claims |
| Read, struct sizes carried | The same, with a carried type that has a struct's sizes, so `list[Q[2]]` needs no check |
| Refuse | `check` and `check.call` refuse a container carrying `_` where the type names a size |
| Scan | `check` and `check.call` look at every item once in that case |
| Print `_` | The item's printed type loses its size. No run-time cost, so only the goldens and the lost static sizes are counted |

**How a read stays cheap.** Whether a carried type has an open size is fixed
when the type's node is made, so one flag on the node answers it. A read tests
that flag, and compares sizes only when it is set. Reads whose static item type
names no size, such as `list[i64]`, are known at load and test nothing.

**Loops:**

| Loop | Why |
|---|---|
| `s = s + l[i]` over `list[i64]`, and `for x in l` | No size is claimed: must cost nothing |
| `l[i]` and `for` over `list[tensor[f32; 2]]` that carries 2 | The common case: one flag |
| The same through `fn f(l: list[tensor[f32; N]])` | The claim is a variable |
| The same over a list that carries `_` | The case that pays |
| `m[k]`, `get` with a match, `get_or`, `values` | Every map read |
| `l[i]` over `list[Q[2]]` | Struct sizes, both ways |
| A call per step with a list of 10, 1,000 and 100,000 items carrying `_` | Where a scan costs, and a refusal doesn't |
| Grouping (`m[k] = push(get_or(m, k, []), x)`), `examples/enums.efe`, `examples/strings.efe` | Real shapes |
| The tiny transformer's quick run | Whole program |

**Method.** CPU time on one core, five A-B-B-A blocks per pair, the median and
the best of ten, with a control loop. Reported as nanoseconds per read. The
comparisons counted by `src/work.rs` say what changed without a clock, and the
tests of linear time run on every build. Instruction counts on Linux are the
owner's, if wanted.

**What each option breaks** is counted without a clock: the test suite, the
examples and 20,000 boundaryfuzz programs run on each build, and every program
whose result changes is listed.

## 6. Verification

The probes are `entry.py` and `where.py` in `efe-items-evidence`, beside the
repository. They compile and run small programs and time nothing.

## 7. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [The `efe-ir 1` specification](../ir/efe-ir-1.md), "Items" and "Layouts"
- [IR freeze candidate](2026-12-21-ir-freeze-candidate.md), decisions 254 and 255
- [G3b2: run-time checks](2026-12-18-g3b2-run-time-checks.md)

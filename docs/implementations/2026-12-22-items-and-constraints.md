# Items entering lists and maps, and constraints

- **Date:** 2026-12-22
- **Status:** implemented and merged
  ([#37](https://github.com/mertefesensoy/efe/pull/37), `67fcffe`)
- **Scope:** `crates/efe_check`, `crates/efe_ir` (lowering, printer,
  verifier), `crates/efe_interp`, `docs/ir/efe-ir-1.md`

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
5. **Assigning to a variable checks nothing,** not even the kind, whether its
   type is annotated or inferred. This is not an item, and wasn't in the plan:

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

Typed code that breaks one is refused while compiling, in each case tried: a
struct, a generic caller without the constraint (type parameter and element
type), and `finite`.

## 4. Audit: joins and slots

The untyped value `u` holds something else, and `let m: T = n;` follows. "NO"
means that `let` emits no check, because `n`'s printed type already claims `T`.

```text
form                      printed type                check at `let m: T` result
if, unknown first         i64                         NO                  WRONG, prints text
if, unknown second        i64                         NO                  WRONG, prints text
if, else if               i64                         NO                  WRONG, prints text
if, untyped literal       i64                         NO                  WRONG, prints text
if, size                  tensor[f32; 2]              NO                  WRONG, prints [1.0, 1.0, 1.0]
if, partly known size     tensor[f32; _]              yes                 stops: this value should be `tensor[f32; 2]`, but it is `tensor[f3
if, two sizes             ?                           ?                   COMPILE the branches of `if` have different types: `tensor[f32; 3]
if, list                  list[i64]                   NO                  WRONG, prints text
if, list of unknown       list[unknown]               yes                 stops: this value should be `list[i64]`, but it is `list[str]`
if, empty list            list[i64]                   not needed          right, prints [1]
match                     i64                         NO                  WRONG, prints text
match, unknown last       i64                         NO                  WRONG, prints text
match, size               tensor[f32; 2]              NO                  WRONG, prints [1.0, 1.0, 1.0]
block                     unknown                     yes                 stops: this value should be `i64`, but it is `str`
nested blocks             i64                         NO                  WRONG, prints text
if inside match           i64                         NO                  WRONG, prints text
&& with unknown right     unknown                     yes                 stops: the right side of a short-circuit, beside a scalar left sid
|| with unknown left      unknown                     yes                 stops: this value should be `bool`, but it is `tensor[bool; 2]`
list literal              i64                         NO                  stops: a list can't hold both `i64` and `str`
return, no arrow type     unknown                     yes                 stops: this value should be `i64`, but it is `str`
slot, inferred            i64                         NO                  WRONG, prints text
slot, inferred tensor     tensor[f32; 2]              NO                  WRONG, prints [1.0, 1.0, 1.0]
slot, annotated           i64                         NO                  WRONG, prints text
slot, in a loop           i64                         NO                  WRONG, prints text
slot, `n = n + u`         i64                         NO                  stops: `+` needs one element type on both sides, but these are `i6
```

- **The rule in `Checker::join`** (`crates/efe_check/src/expr.rs`), used by
  `if` and `match`, gives the other branch's type when one is unknown.
- **It depends on the order of the branches** when both are partly known. It
  keeps the first type that the other fits, and fitting goes both ways with an
  unknown size or argument. `if c { a } else { v }` with
  `a: tensor[f32; 2]` and `v: tensor[f32; _]` is typed `tensor[f32; 2]` and
  isn't checked; the branches swapped, it is `tensor[f32; _]` and is. A
  `match` of `list[i64]` and `list[_]` does the same.
- **Right already:** a block alone, `&&` and `||`, a call without a declared
  return type, an operator with an unknown side (`a + u` is `unknown`, since
  `u` can broadcast), and a list literal, whose items must agree.
- **A consequence of the new rule.** `let n = if c { u } else { 1.5 }; let m:
  i64 = n;` is a compile error today, because the join claims `f32`. With the
  join unknown, it becomes a run-time error, and only when that branch runs.
  The owner decides whether to keep the compile error when the changed goldens
  are shown.

## 5. Findings of the soundness mode

Run before any fix, as decision 266 asks. `efe_interp::run_sound` compares
every op's result, slot, block argument, parameter and returned value with its
printed type, in constant time, and records each place once without changing
the run. A normal run pays nothing measurable for the hooks: 297 to 312 ms for
an empty loop, 1,656 ms before and after for a sum, 3,531 and 3,562 ms for list
reads, 2,094 ms before and after for calls (best of ten, clock ticks of 15.6
ms).

**What ran,** on `19b664e` with the mode added:

| Programs | Result |
|---|---|
| 35 golden programs, 18 of them with a `main` written for the test, and the program of several files | Everything fits. `gradual` stops at its first check: its value would have to be a tensor and a struct at once. |
| `hello`, `strings`, `enums`, `mnist_mlp` in full, `tiny_transformer` for 2 steps | Everything fits |
| The tests of `efe_interp` | 6 mismatches in 4 programs (causes 6 and 14), and 3 containers that carry an open size |
| Movefuzz, 30,000 programs, seed 22247522 | Everything fits |
| Boundaryfuzz as it was, 100,000 programs, seed 1950127992 | 575 mismatches, all cause 6 |
| Boundaryfuzz's new routes, 300,000 programs, seed 4203143168 | Causes 1 to 4 and 6 to 8 |
| Random expressions over partly known types, 1,000,000 programs, seed 2494886031 | Causes 2, 4, 5 and 8 to 14 |

Only the first mismatch of each random program counts, so one cause doesn't
hide behind another.

**The causes.** All of them are the same on `062380d`.

| | Cause | Example, with `u` untyped | What happens |
|---|---|---|---|
| 1 | Assignments aren't checked (decision 261) | `let mut n = 1; n = u;` | `local $n: i64` holds `"text"` |
| 2 | A join takes the known branch's type (262) | `if c { u } else { 1_i64 }` | Printed `i64`, any value |
| 3 | An item of another size enters a container, or a container carrying `_` is read (254, 255) | `push(l, u)`, `m[k] = u` | `index` prints `tensor[f32; 2]`, holds size 3 |
| 4 | A partly typed argument of a generic call isn't checked. **Worse than the audit said:** not only its size, its element type too | `get_or(m, "z", l)` with `m: map[str, list[i64]]` and `l: list` | Printed `list[i64]`, holds `[1.5]` |
| 5 | `where E: float` isn't checked (255) | `halve(u)` with integers | `const 0.5 : E` where `E` is `i64`; the error comes from inside the function |
| 6 | **A weak map held by a struct is never converted.** `differs` in `interp/checks.rs` has no case for maps | `go(any(Box(v: m)))` with `fn go(b: Box[map[str, u8]])` | `200 + 200` prints `400` |
| 7 | **A map's fast insert ignores shapes.** `fully_known` in `interp/sites.rs` looks at element types alone | `m["b"] = x` with `x: tensor[f32]` or `tensor[f32; _]` | The map carries `tensor[f32; 2]` and holds a 2 by 2 tensor. A later `check.call` accepts it |
| 8 | **A generic call returns a weak argument as it was** | `let x = get_or(m, "z", u)` with `m: map[str, u8]`, `u` 200 | Printed `u8`; `x + x` prints `400` |
| 9 | **`&&` and `||` with an unknown side** | `x || u` with `x: f32`; `true && sum(e)` with `e: tensor[_; 3]` | The first is an internal error of the toolchain: the verifier rejects the IR. The second prints `bool`, holds `3.0` |
| 10 | **A reduction along an axis of an unknown element type prints a default** | `mean(e, axis: 0)`, `max(e, axis: 0)` | Printed `f32` and `i64`; a `f64` tensor gives a `f64`. Without `axis:` it is `_`, as it should be |
| 11 | **An operator takes the known side's element type** | `e + 1`, `0.5 + round(u)`, `maximum(e, 1)`, `[1, u]` | `let b: tensor[i64; 3] = e + 1;` accepts a `u8` tensor |
| 12 | **Broadcasting against an open rank keeps its first size** | `x + b` with `x: tensor[f32; 3, ..]`, `b: tensor[f32; 2, 3]` | Printed `tensor[f32; 3, ..]`, holds 2 by 3. A `let` that repeats the printed type then fails on a valid program |
| 13 | **An integer literal or size printed `{float}` is computed as an integer** | `sqrt(1 / 4)` | The IR says `const 1 : {float}`; it runs an integer division and stops with "`sqrt` needs a float". `let x: f32 = sqrt(1 / 4);` gives 0.5 |
| 14 | **`matmul` of two weak tensors settles** | `[[1, 2]] @ [[3], [4]]` | Printed `{integer}`, holds `i64`, and no longer adapts. A generic call of a weak tensor does the same |

Three more turned up while fixing:

| | Cause | Example | What happens |
|---|---|---|---|
| 15 | **Arithmetic on a layer's size in an initializer** | `buffer a: tensor[f32; _] = zeros(2 * N);` | `2 * N` printed `{integer}`, holds an `i64` |
| 16 | **A type variable only the context gives** | `let n: i64 = cast(u);` with `fn cast[type T](x) -> T { x }` | The call printed `i64`, held text, with no check |
| 17 | **`&&` and `||` promise the right side's shape,** though the left may short-circuit | `p && (x == d)` and `(d > 0.0) || y`, with `x`, `y` of size 3 and `d: tensor[f32]` | Printed `tensor[bool; .., 3]`. The first always holds a `bool`, the second does when `d` is a scalar. Found once in 500,000 random expressions, and once in 1,500,000 |

Four more came with the check on read (decisions 272 and 273), whose spec had to
say what every op compares. The routes of boundaryfuzz now build containers in
containers, structs, enums and maps, and pass sizes through variables:

| | Cause | Example | What happens |
|---|---|---|---|
| 18 | **A `check` against a type parameter compares nothing** | `fn pick[type T](a: T, x) -> T { x }`, `pick(1_i64, u)` | Printed `i64`, holds a text |
| 19 | **The fields of a generic struct needn't agree on its parameter** | `S(a: u, b: v)` with `struct S[type T] { a: T; b: T; }` | It carries `S[i64]` and `b` is a text. In a `list[S[i64]]`, `l[0].b` prints `i64` |
| 20 | **Entering a function doesn't compare what a container carries with a size variable** | `f(l, w)` with `fn f(l: list[tensor[f32; N]], w: tensor[f32; N])`, `l` of size 2 and `w: tensor[f32; _]` of size 3 | `N` is 3, and `l[0]` prints `tensor[f32; N]`, holds size 2 |
| 21 | **A struct whose size only a container in it knows passes any check** | `let h: Held[2] = u;` with `struct Held[N] { l: list[tensor[f32; N]]; }` that carries 3. The same for `Pair[list[tensor[f32; 2]]]` with fields of two sizes | `h.l` prints size 2, carries 3 |

None of them needed a new decision. 18, 20 and 21 are places where a value meets a
printed type that it doesn't fit. 19 takes the rule `enum.new` has had since
decision 193, and typed code already refuses such a struct.

The last two came out of the final checks. Running the tests of `efe_interp` in the
mode showed one mismatch in a test of `carried.rs`, which was cause 22. A new
generator for that class, `sizes_from_numbers_fit_their_printed_types`, stopped at
once on an internal error, 23. Both are on `main`, and need no untyped code:

| | Cause | Example | What happens |
|---|---|---|---|
| 22 | **A whole number's value outlives the number.** The checker knows the value of a number written in the program, to compute sizes, and kept it for a `let mut`, for the items of a list literal in a `for` header and for a map's literal | `let mut n = 2; n = 3; ones(n)`; `for n in [2, 3] { ones(n) }`; `ones(m["b"])` with `m = ["a": 2, "b": 3]` | Printed `tensor[f32; 2]`, holds size 3. `let t: tensor[f32; 2] = ones(n);` was accepted |
| 23 | **A read inside a path takes the variable first.** Not a mismatch but an internal error. An item moves out of a variable where its path ends, and whether it may was decided where the path starts | `print(s.xs[s.i]);` as the last use of a `let mut s`; `get_or(m, "a", get_or(m, "z", 5))`; `m["a"] = get_or(m, "a", m["a"])` | "a moved item outside a list", "a map value read after it was moved" |

22 falls under decision 269: a type that isn't guaranteed is printed as unknown,
even where a compile error is lost. `let mut n = 2; let t: tensor[f32; 3] = ones(n);`
now fails when it runs. No other generator made a size of a number that changes,
and movefuzz prints every variable at the end, so its reads are never the last.

**Not a mismatch, but an exception to state:** an empty list or map and
`Option.None` carry nothing for their item type (`Option[_]` where
`Option[i64]` is printed). No value is there to be wrong.

## 6. Implementation Approach

One commit each, in this order:

1. **The soundness mode** (decision 266), before any fix, so that it shows
   what is wrong today. It compares kind, element type, rank and sizes, with
   the function's variables as they are bound, and for a list, map or generic
   enum the carried type, never the items. It has to be reachable from the
   integration tests and the fuzzers, and cost a normal run nothing: it is a
   function of its own, `run_sound`. Its findings go to the owner as one batch.
2. **`where E: float`.** Print it in the same `where` clause, in the order it
   is declared. Emit `check.call` before a call whose argument leaves the
   element type of a constrained variable open, as decision 195 does for type
   parameters, and compare the bound there. Typed calls emit nothing. The
   by-name call uses the same comparison. `finite` checks its argument as the
   other built-ins do.
3. **Constraints of structs and enums,** where they are built or written
   (decision 263).
4. **Joins** (decision 262).
5. **Slots** (decision 261), after the joins, whose types they take.
6. **Items entering** (decisions 254 and 265). `check %u, item : T` before
   `push`, `insert`, `concat`, `index_set` and the fields of generic enums,
   where the value's own type leaves something open, and for the items of
   literals. `check.call` is emitted too where an argument leaves open what
   another one knows of the same type variable (point 3 of the first audit).
7. **Reads,** as decisions 272 and 273 say, chosen from the measurements below.
   Carrying struct sizes comes first, then the comparison at the read, then the
   specification and the test of its list.

Then the specification: the new reason, the constraint, what is checked where,
and the exceptions to the rule, if any are left.

### What each fix does

| Cause | Fix | Left after it |
|---|---|---|
| 6 | `differs` compares a map's types too, so a struct that holds a weak map converts it | 1–5, 7–14 |
| 7 | A map's fast insert needs the very types the map carries | 1–5, 8–14 |
| 12 | A broadcast against an open rank keeps only the sizes that are certain | 1–5, 8–11, 13, 14 |
| 9 | `&&` and `||` check both sides when one's type is open. Every fuzzer fails on an internal error | 1–5, 8, 10, 11, 13, 14 |
| 10 | A reduction along an axis keeps an unknown element type unknown | 1–5, 8, 11, 13, 14 |
| 11 | An operator claims an element type beside an unknown one only if it is certain | 1–5, 8, 13, 14 |
| 2 | A join has the type every branch guarantees. Where a typed place takes it directly, each known branch is held to that type while compiling | 1, 3–5, 8, 13, 14 |
| 1 | `local.set` is checked against the slot's type, written or inferred | 3–5, 8, 13, 14 |
| 13 | A whole number written where a float is wanted is a float constant; a weak integer variable is an `adapt … : {float}` | 3–5, 8, 14, 15 |
| 15 | Arithmetic on an initializer's size is typed by the size | 3–5, 8, 14 |
| 14 | `@` stays weak, and a call's element-type variable that nothing types takes its default | 3–5, 8 |
| 8 | A call converts its weak arguments to what the others settle | 3–5, 16 |
| 4, 16 | `check.call` where two arguments of one type variable leave an element type or a rank open; a result only its context types is checked | 3, 5 |
| 5 | `where E: float` is printed, verified and checked for untyped callers; `finite` refuses integers | 3, and decision 263 |
| (263) | `struct.new`, `enum.new` and `field_set` hold a value to its declaration's `where` clause | 3 |
| 3, entering | `check %v, item` on every way in; an enum carries its values' own sizes | 3, reading |
| 17 | Beside a scalar left side the result is a scalar; beside one that may be a scalar its shape is open | 3, reading |
| 3, reading | A carried struct has its sizes; an item is matched with its printed type when it is read | 18, 19 |
| 18 | A function that checks against its own type parameter knows what the call's arguments made of it | 19 |
| 19 | `struct.new` and `field_set` join what the fields make of each parameter, as `enum.new` does | |
| 20, 21 | In the commit of the check on read: entering a function and `check` compare what containers carry, a struct's own included | none known then |
| 23 | An item is not taken out of a variable if a read inside its path takes the variable or that item. The path is then read through the copy it started from | 22 |
| 22 | A `let mut`, a list literal's items and a map literal's keys and values forget the number's value | none |

**Four mistakes of mine, found and fixed on the way.** Nothing was pushed.

- The first version of the fix for joins put locals into `if_expr`, which is on
  the stack once per nested `if`, so the depth tests overflowed a 1 MiB stack
  in a debug build. The checks after each commit ran a release build only. The
  fix is folded into that commit, and the debug suite now runs on each commit.
- The fix of cause 14 gave a literal its default type also beside an argument
  of unknown type, so `two(u, 7)` failed for an `f64`. A commit of its own
  keeps it weak there. With it, `two(7, u)`, which `main` refuses because of
  the order of its arguments, works too.
- Since the commit that checks what enters a container, an enum's two fields of
  one parameter had to have one size even where typed code says `_`:
  `Two.Of(a: x, b: y)` with two `tensor[f32; _]` of sizes 2 and 3 stopped, a
  valid typed program. No test had it. The commit that carries a struct's sizes
  repairs it, with a test.
- The check on read made a grouping loop 25% slower. The final timings showed
  it, and `fd68cc1` repairs it (section 7).

### How an item is read

`OpKind::items` and `Builtin::items` in `efe_ir` say what each op does with the
items of a container, without a wildcard: it reads one, takes the container as a
whole, or neither. Everything follows from that one list:

1. **At load,** `claims_of` marks each value that such an op gives and whose
   printed type names a size: a size, a rank variable or `own`, at any depth. For
   a `call` it also asks whether the callee returns a type parameter, or a size
   that no tensor among its parameters binds.
2. **At the read,** a flag on the node of the container's carried type, `OPEN`,
   says whether a size in it is `_`. Without it, or without the mark, the read
   costs those two tests. A tensor whose sizes are constants or bound variables
   is then compared directly, and so is a list that carries such tensors. That
   direct comparison only ever says "fits". Anything else goes through `conform` and
   `carried_sizes`, the two functions that check a struct's members.
3. **A call's result is always compared** if it is marked, whatever its
   arguments carry. An argument can hold an open container out of sight: a
   `list[list[T]]` that is typed carries size 2 while a list in it carries `_`.
   The prototype compared only where an argument showed its open size.
4. **A size variable nothing has bound** takes the size of the first item. Only
   `fn f(h: Held[N])`, where `Held`'s size is in a list, can have one: the checker
   refuses a function whose `N` appears in lists alone.

The specification's table, the interpreter and the inventory test all come from
the same list. The test compares it with the text of the specification and with
the prelude's signatures: a function that takes a container of `T` and returns a
`T` must be a read.

**Whole containers.** No op makes a tensor of a list. There is no `stack`;
`array`, which `[x, y]` becomes for tensors, takes its items as operands, each
already read. `len`, `has`, `==`, `print` and f-strings show or count items
without giving one, and `==` refuses tensors that have a rank. Everything else
gives another container, which may stay open.

### What changes for programs

**Golden lines.** Two existing lines change, both by decision 255 and both only
by a `where` clause: `@halve` in `generics.ir` and `@clip` in
`tiny_transformer.ir`. No check appears in an existing golden or in an example
(`mnist_mlp` keeps its 4, the transformer has none). The check on read changes
none, since nothing is printed for it. New: `items`, `untyped`, `reads` and two
functions at the end of `generics`.

**Programs of the test suite.** Of the 3,643 programs the suite compiled on
`main` (2 that depend on the machine's memory left out), compared with `main`:

- **Compile errors lost: none.** One message changes: `fn f(x) { let x = x |>
  norm; let x = x * 2; … x }` says the body ends with a value of type `_`
  instead of `i64`, since `norm` of an untyped value may be any float.
- **Results that change: 6.** Four are the examples of cause 1 written for the
  soundness mode. They ran with a wrong value and now stop at the
  assignment. The other two stop where they did, with a new message: `300` into
  a `u8` through a call ("argument `b` of `same` can't become `Box[u8]`: …")
  and through `push` ("this item can't become `u8`: …").
- **IR that changes in more than a `where` clause: 15.** The 4 above and one like
  them gain a `check` before an assignment. 3 gain one for a result only the
  context types, 1 a `check.call` for `where E: float`, 1 a `check` before a
  `push`, and 1 prints `item` for `annotation`. Four only print another type: a
  broadcast is more precise, a join with `Option.None` is unknown, a size's
  arithmetic is `i64`, and literals of a generic call are `f32`.

These counts are from before the check on read. That work changes what 9 of 3,641
of these programs print, no IR, and stops 1 more: the `R(qs: u, c: v)` of
section 7, the mistake the prototype found too. The other 8 only word an error
differently.

**Behaviour changes for untyped code,** each a wrong value or a late error
before:

- an assignment, a `push`, `insert`, `concat`, `l[i] = v`, `m[k] = v`, a generic
  call and a constrained parameter stop where the wrong value arrives;
- `if c { u } else { 1.5 }` bound to a name is of unknown type, so a later
  mismatch is a run-time error instead of a compile error (decision 269);
- `S(k: 1.5)` with `where K: key` stops, as typed code refuses it;
- `finite` of integers stops;
- reading an item of another size than its type names stops at the read:
  `l[0]`, `for`, `last`, a `match` binding, `get_or` and generic calls;
- a list, map or enum of structs is held to their sizes where it meets a type:
  `list[Q[3]]` where `list[Q[2]]` is wanted stops at the call;
- an untyped value checked against a type parameter must be what the call's
  other arguments made it, and a generic struct's fields must agree;
- a size variable is one size in a call, also for what lists carry.

One typed program can stop that ran before: `fn total(h: Held[N], k: Held[N]) ->
tensor[f32; N]` that loops over `h.l`, called with items of different sizes. Its
item type says each has size `N`, and such a loop could only use an item without
its size. A function for items of any size takes `list[tensor[f32; _]]`.

**What now works:** `sqrt(1 / 4)` is 0.5, `let a = 9; sqrt(a)` is 3.0, `let l:
list[i64] = fresh();` as before, and a generic call whose untyped argument comes
second.

## 7. Plan for measuring the read options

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
| `l[i]` and `for` over `list[Q[2]]` | Struct sizes, both ways |
| `l[i]` and `for` over `list[R]`, where `R` has no sizes | Must cost nothing |
| `push` of a `Q[2]` | What carrying the sizes adds |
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

### Results

Measured on `244931a` with each option as a build of its own, from the branch
`proto/read-options`. Windows, rustc 1.95.0, one core, processor time, five
A-B-B-A blocks: 10 runs a cell, median and best in brackets. Another program
used the machine for part of the time, so the best is steadier than the
median. Clock ticks of 15.6 ms are 4 ns a step at 4,000,000 steps.

**What each option does** with a container that carries an open size and meets
a type that names one. "Fits" and "another" are the sizes of the items.

| | Today | Check on read | Scan at the boundary | Refuse at the boundary |
|---|---|---|---|---|
| Every item fits | runs | runs | runs | **stops** |
| One item has another size, and it is read | **wrong size, no error** | stops at that read | stops at the boundary | stops |
| One item has another size, and it isn't read | runs | runs | stops | stops |

**Time a step,** in nanoseconds, the loop included:

| Loop | Today | Read | Read, struct sizes carried | Refuse | Scan |
|---|---|---|---|---|---|
| Empty | 227 (223) | 227 (223) | 227 (223) | 227 (219) | 230 (223) |
| `l[i]`, `list[i64]` | 457 (453) | 457 (445) | 457 (449) | 461 (445) | 461 (457) |
| `for`, `list[i64]` | 227 (217) | 234 (225) | 232 (230) | 227 (225) | 228 (225) |
| `l[i]`, `list[R]`, `R` without sizes | 465 (453) | 461 (449) | 457 (441) | 465 (453) | 484 (457) |
| `l[i]`, size 2 carried | 467 (453) | 469 (457) | 475 (441) | 465 (453) | 469 (457) |
| `for`, size 2 carried | 241 (227) | 247 (236) | 288 (229) | 252 (229) | 239 (227) |
| `l[i]`, `list[tensor[f32; N]]` | 480 (457) | 475 (457) | 467 (449) | 479 (453) | 465 (457) |
| **`l[i]`, `_` carried** | 488 (457) | **586 (547)** | **617 (547)** | refused | 469 (457) |
| **`for`, `_` carried** | 275 (225) | **334 (324)** | **333 (322)** | refused | 231 (227) |
| `l[i]`, `_` carried, no size named | 521 (453) | 469 (453) | 455 (449) | 473 (461) | 533 (457) |
| `m[k]` | 492 (391) | 508 (406) | 504 (492) | 498 (496) | 516 (500) |
| `get` and a match | 641 (615) | 688 (615) | 995 (615) | 641 (625) | 646 (625) |
| `get_or` | 1375 (1359) | 1391 (1375) | 1391 (1344) | 1375 (1344) | 1359 (1328) |
| **`l[i]`, `list[Q[2]]`** | 461 (453) | **785 (754)** | 471 (449) | 477 (457) | 529 (461) |
| **`for`, `list[Q[2]]`** | 231 (223) | **653 (533)** | 237 (229) | 228 (223) | 229 (225) |
| `push` of a `Q[2]` | 141 (133) | 141 (125) | 137 (125) | 141 (133) | 141 (125) |
| `push` of a `Q[2]`, untyped | 180 (180) | 184 (172) | 148 (141) | 148 (133) | 180 (180) |
| Grouping | 922 (812) | 922 (797) | 922 (906) | 914 (891) | 930 (906) |
| **A call with 1,000 items, `_` carried** | 1,016 (781) | 1,016 (781) | 1,016 (781) | refused | **130,742 (121,172)** |
| **A call with 100,000 items, `_` carried** | 35,156 (31,250) | 31,250 (31,250) | 31,250 (23,438) | refused | **14,722,656 (11,265,625)** |

- **A read that has nothing to check costs nothing** that shows: one flag.
- **A checked read costs about 95 ns** for a tensor, on top of 230.
- **A struct costs about 300 ns at every read** unless its sizes are carried,
  since the list never says that it fits. Carried, it costs nothing at the read
  and nothing that shows at a `push`.
- **A scan makes a call cost what the list is long.** 1,000 calls with 100,000
  items took 15 s.
- **The transformer's 300 steps** give the same output in each build. The times
  vary by 13% between runs of one build (34.2 to 39.0 s), more than the options
  differ: the medians of the ratios are 1.02 for the read and 1.06 with struct
  sizes, over 3 blocks each. The transformer reads no such item, so nothing is
  expected; this run can't rule out a few percent.

**Programs that change,** against today's build:

| | Test suite, 3,641 | Stops now, ran before | Generated, 6,000 | Stops now, ran before |
|---|---|---|---|---|
| Read | 0 | 0 | 19 | 1 |
| Read, struct sizes carried | 5 | 1 | 78 | 2 |
| Refuse | 10 | **4** | 219 | **143** |
| Scan | 1 | 1 | 90 | 73 |

Most of the rest only word an error differently, where the message names a
struct's sizes or the wrong item is found earlier. The program of the test suite
that carrying struct sizes stops is a mistake nothing found before: `R(qs: u, c:
v)` with `struct R[N] { qs: list[Q[N]]; c: tensor[f32; N]; }`, items of size 2
and `c` of size 3. Refusing stops `pair(xs: list[tensor[i64; N]])` called with a
list of open size, which is what a size variable is for.

**Printing `_` for the item instead** costs nothing when a program runs and
loses compile errors in typed code: `layers[0] @ x` with `layers:
list[tensor[f32; 4, 4]]` and `x: tensor[f32; 3]` compiles then, and `let y:
tensor[f32; 2] = l[0];` needs a check. 341 of the 6,000 generated programs print
other lines, with 338 more checks. No golden and no program of the test suite
changes: few read an item of a sized tensor. The prototype leaves out `for` and
match bindings, so these are lower bounds.

**What the fixes cost a typed loop,** against `main` (ns a step): nothing that
shows for reads, `push`, grouping, assignments, joins, generic calls, `where E:
float`, `m[k] = v` and `Option.Some`. Untyped code pays for its new checks: an
untyped assignment 104 (94) against 52 (42), an untyped `push` 250 (188) against
188 (135).

**The final build against the prototype,** on `fd68cc1` (the two fixes after it
change neither the IR nor the output of 9,641 programs): ns a step, the loop
included, median and best of 6 runs a cell, A-B-B-A, with nothing else of ours
running. The computer was slower than on the day of the first table, so the
columns compare with each other and not with that one.

| Loop | Before the check on read | Prototype | Final |
|---|---|---|---|
| Empty | 328 (297) | 342 (285) | 330 (305) |
| `l[i]`, `list[i64]` | 699 (621) | 686 (605) | 668 (535) |
| `l[i]`, size 2 carried | 713 (648) | 781 (520) | 707 (570) |
| `l[i]`, `_` carried | 1033 (727) | 1295 (672) | 1096 (578) |
| `for`, `_` carried | 378 (273) | 525 (473) | 400 (352) |
| `m[k]` | 623 (570) | 645 (590) | 680 (617) |
| `get` and a match | 948 (688) | 932 (844) | 927 (906) |
| **`get_or`** | 2250 (2078) | 2156 (2078) | **2305 (2188)** |
| `l[i]`, `list[Q[2]]` | 773 (688) | 734 (676) | 705 (629) |
| `for`, `list[Q[2]]` | 282 (227) | 309 (234) | 357 (238) |
| `push` of a `Q[2]` | 141 (133) | 141 (133) | 141 (125) |
| `push` of a `Q[2]`, untyped | 180 (180) | 145 (141) | 148 (148) |
| Grouping | 719 (703) | 719 (719) | 742 (719) |
| A call with 10 items, `_` carried | 750 (734) | 742 (734) | 781 (766) |
| A call with 1,000 items, `_` carried | 781 (703) | 781 (781) | 781 (703) |
| A call with 100,000 items, `_` carried | 31,250 (31,250) | 31,250 (31,250) | 31,250 (23,438) |

- **It matches the prototype,** but for `get_or`, which costs about 100 ns or 5%
  more, in typed code too. An earlier run on `41d807a` said the same. That is the
  price of comparing every such result, which the prototype did not do.
- **Grouping was 25% slower at first:** 1,219 (1,172) on `41d807a` against
  977 (922). `get_or` gives a list there, and comparing it made a node for its
  type at every step. `fd68cc1` compares it directly. The builds before and
  after that commit give the same output and errors for 9,641 programs.
- **The cost of a call doesn't grow with the list.** At 100,000 items the time is
  that of building the list once, shared by 2,000 steps: 2 calls take as long as
  2,000.

## 8. Design Decisions

The owner's answers of 22 and 23 December 2026, as numbered in `memory/MEMORY.md`:

261. **Every write to a variable whose slot has a type is checked,** annotated
     or inferred, as a commit of its own in PR 4b. `let mut n = 1; n = u;`
     left `"text"` in `local $n: i64`. The check is the one an annotated `let`
     gets, and none is emitted where the types already prove it. This
     replaces the G3b2 stage's choice to leave assignments out.
262. **A join is typed by what every branch guarantees.** An unknown branch
     makes the open part unknown, so a later annotation is checked:
     `let n = if c { u } else { 1_i64 }; let m: i64 = n;` stored `"text"` in
     `m`. This covers `if`, `match`, nested blocks and every other op that
     yields. If it changes a golden, or costs a typed hot loop anything, the
     owner sees it first.
263. **A struct's or enum's `where` clause is checked where a value is built
     or written,** by `struct.new`, `enum.new` and `field_set`, and only for
     declarations that have one. This replaces choice 9 of the G3b2 record,
     "bounds are held at calls only".
264. **The read options are measured with and without a struct's sizes in the
     carried type.** Lists of structs without sizes must cost nothing extra,
     and reads in a hot loop are measured. Nothing runs while CI or a review
     needs the machine.
265. **A new check reason, `item`,** for every value that enters a list, map
     or generic enum, the items of a literal included. For a map the error
     says whether the key or the value is wrong. If checking on read needs a
     reason of its own, its name is settled in PR 4b too, before the freeze.
266. **A soundness mode for tests.** The interpreter compares every op's
     result, every slot and every block argument with its printed type, in
     constant time, and fails on a mismatch. It runs over all goldens, the
     examples and both fuzzers, and boundaryfuzz also passes untyped values
     through assignments, joins, containers and fields. The rule to prove: a
     value always fits its printed type, except where the specification lists
     an exception. What it finds goes to the owner as one batch. PR 4b's code
     waits until #36 is merged.
267. **An integer literal or a weak integer variable where a float is wanted
     is a float.** `sqrt(1 / 4)` gives 0.5, as it does with a type annotation,
     and `let a = 9; print(sqrt(a));` works. `let a = 1 / 4; sqrt(a)` stays a
     compile error, `print(1 / 4)` still prints 0, and a typed integer such as
     `sqrt(1_i64)` stays an error.
268. **A generic call converts its untyped arguments to the type the call
     settles on.** `get_or(m, "z", u)` of a `map[str, u8]` with `u` 200 gives
     a `u8`. A value that can't become that type fails at the call, naming the
     argument and the type. This replaces the part of decision 197 that left
     such a value to the next typed boundary. If only untyped arguments could
     settle the type, the result is unknown.
269. **A type that isn't guaranteed is printed as unknown, even where a
     compile error is lost.** `let n = if c { u } else { 1.5 }; let m: i64 =
     n;` fails when that branch runs. Where the expected type is known
     directly (an annotated `let`, a return, an argument, a field), each known
     branch still fails to compile.
270. **An empty list or map and `Option.None` fit any item type.** They carry
     none, and take the item type of the first typed place they reach. The
     specification says so.
271. **How the fourteen causes are fixed.** One commit per cause, a shared
     root first, each with its tests passing. After each, the soundness mode
     runs over the goldens and a short fuzz run, and the record says which
     causes are left.
     - Typed programs keep their IR: every golden line that changes is listed
       with its cause, and the owner sees any new check in the transformer or
       MNIST examples.
     - Every program of the test suite whose compile error is lost or becomes
       a run-time error is listed.
     - No program gives an internal toolchain error, and the fuzzers fail on
       one.
     - At the end the mode reports nothing on the goldens, the examples and
       both fuzzers with fresh seeds, except what the specification lists. It
       is part of the normal test suite, with a short fuzz run.
     - A new cause joins the list and is fixed too, unless it needs a decision
       about the language.
272. **An item is checked when it is read, and a carried type has a struct's
     sizes.** A container may carry a size its printed type names as unknown,
     and may cross a boundary like that. An item read from it never does: it
     is matched with its printed type at the read, and a mismatch is a runtime
     error there that names the container's type and the item's. A list of
     sized structs carries their sizes, so reading one costs nothing extra.
     Refusing or scanning such a container at the boundary, and printing the
     item's size as unknown, were measured and not taken. This settles
     decisions 255 and 264.
273. **The check on read is part of what the reading ops mean.** No op and no
     reason is printed for it, so typed programs keep their IR. The
     specification lists every op and call it applies to, what is compared and
     when it can be skipped, and what every op that takes a whole container
     does. The inventory test fails if an op that reads an item is missing
     from that list. The soundness mode accepts only the exceptions the
     specification lists.
274. **Two effects of the freeze rules on typed programs are intended.** The
     value of a whole number in a `let mut`, a list or a map is no size, so
     decision 269 covers `let mut n = 2; let t: tensor[f32; 3] = ones(n);`:
     it compiles, and fails when it runs. And `fn total(h: Held[N], …)`,
     looping over `h.l`, stops at an item of another size than the first,
     since each item is printed `tensor[f32; N]`. A function for items of any
     size takes `list[tensor[f32; _]]`.

## 9. Verification

The probes are `entry.py`, `where.py` and `joins.py` in `efe-items-evidence`, beside the
repository. They compile and run small programs and time nothing.

The soundness mode:

- `the_mode_sees_what_it_is_for` in `tests/soundness.rs`: a wrong kind, element
  type, rank and size and a weak number are each reported, and a program
  without one gives nothing.
- `goldens_and_examples_fit_their_printed_types` runs with every test run.
  `EFE_DATA` names the folder with the real data for the two training examples.
- `untyped_values_fit_their_printed_types` (`tests/boundaryfuzz.rs`, 1,000
  programs) and `random_expressions_fit_their_printed_types` (2,000) run with
  every test run. `EFE_ROUTES`, `EFE_EXPRS` and their `_SEED`s set more. The
  first also makes containers that carry an open size, of tensors and of sized
  structs, nested or held by a struct, and reads their items in every way.
- `EFE_SOUND=file` runs the other tests of `efe_interp` in the mode as well and
  adds what they find to the file.
- `sizes_from_numbers_fit_their_printed_types` (2,000 programs with every test
  run, `EFE_SIZES` for more) makes sizes and slice bounds of numbers in
  variables, lists, maps and fields, and runs each program with moves off too.
  Of its programs, 64% don't compile.
- **Limits.** A place is compared only if the program reaches it, and the test
  prints the count for each program. Items are compared when they are read, not
  where they lie. A size that nothing has bound compares equal.

Reading an item:

- `tests/reads.rs` in `efe_interp`: every op and call of the specification's
  list, on lists, maps, options, enums, struct and layer fields and nested
  containers, with items that fit and one that doesn't, and the text and place
  of the error.
- Two tests in `tests/inventory.rs` of `efe_ir` compare the specification's list
  with `OpKind::items` and `Builtin::items`, and with the prelude's signatures.
  With the row of `last` taken out of the specification, the first fails.
- `src/work.rs` counts the work of a loop that pushes to an open list and
  reads an item at each step: four times the steps do 3.80 to 3.98 times the
  work, though the list grows.
- **Skipping is not visible.** A build that compares at every read, whatever the
  container carries, gives the same output for 6,000 generated programs and the
  3,641 of the suite, and passes the suite.
- **What stops now.** Of 6,000 new generated programs 754 stop that ran on the
  build before. In 728 a size-3 value meets a place typed size 2, and in 26 a value
  of a wrong kind meets a typed place.

**What ran before the check on read,** in the mode, on fresh seeds. Nothing was
found but what reading an item explained:

| Programs | Seeds | Findings |
|---|---|---|
| Goldens and examples, `mnist_mlp` with the real data and `tiny_transformer` for 2 steps | | 0 |
| Movefuzz, 60,000 | 508516161 | 0, and the same output with moves off |
| Boundaryfuzz, 100,000 | 253843155 | 0, and typed and untyped programs agree |
| Boundaryfuzz's routes, 200,000 | 323267990 | 0, leaving out containers of open size and structs inside one |
| Random expressions, 4,500,000 | 2863519348, 1185219519, 1494316326 | 0 |

The first three ran before the fix of cause 17, which only the last reaches. No
program gave an internal error of the toolchain; every generator fails on one.
Each commit of a fix passed the debug suite, the depth tests on a 1 MiB stack
included.

**What ran at the end,** on `2789219`, the last commit that changes code. The mode
now accepts only the two exceptions of the specification. Windows, rustc 1.95.0:

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test --workspace`, debug | 1,143 passed; `footprint` is ignored in debug by design |
| `cargo test --workspace --release`, with `EFE_DATA` | 1,144 passed. `typed_inserts_cost_what_inserts_cost`, which compares clock times, failed once on `fd68cc1` while three other jobs ran (977 ms against 703), and twice before beside other builds. Alone it passed 7 times of 7, at 390 ms against 391 in release |
| `footprint` | The same as on `main`. Cons: 64,000,000 live and 64,000,261 peak bytes. Ints: 8,388,688 and 8,388,948 |
| `cargo +1.85 build --workspace --all-targets` | Passes, with one warning that `main` has too: 1.85 calls `index` unused in a pattern of `interp.rs` |
| `cargo doc --workspace --no-deps` with `-D warnings` | Passes |
| Goldens and examples, `mnist_mlp` with the real data, in the mode | 0 findings |
| The integration tests of `efe_interp` that use the shared helper, all but `footprint`, in the mode | 0 findings |
| Boundaryfuzz's routes, 200,000 programs, with containers of open size and of sized structs, in the mode | 0 findings; seeds 1491204537, 2545497085, 3341469841, 2196809133 |
| Random expressions, 1,200,000, in the mode | 0 findings; seeds 3282006365, 943923191, 3126618547, 2929503243 |
| Sizes from numbers that change, 400,000, new, in the mode | 0 findings, and the same output with moves off; seeds 1714636895, 460405291, 3327824979, 3212775657 |
| Boundaryfuzz, 200,000, in the mode | 0 findings, and typed and untyped programs agree; seeds 3126145563, 230856273, 3539490157, 2403443223 |
| Movefuzz, 100,000, in the mode | 0 findings, and the same output with moves off; seeds 3328178839, 70717867, 2391816083, 1634795045 |

`modeshards.sh` in `efe-items-evidence` runs the fuzzers in shards with seeds of their
own, `releaselane.sh` and `debuglane.sh` the rest. The same counts of routes,
expressions, boundaryfuzz and movefuzz passed on `fd68cc1` too, on other seeds.

**What the goldens and examples don't reach,** counted before the golden `reads`.
The first count, 3,504 of 4,254,
took the lines that end a block for places, and those hold no value. Without
them, and with longer drivers for `generics` and `library`, 3,501 places are
reached and **184 missed**:

| Program | Missed | What |
|---|---|---|
| `tiny_transformer` | 96 | `clip_grad` (60), `clip` (12) and `finite_share` (5), which a run of 2 steps doesn't enter, and parts of the training loop |
| `returns`, `enums`, `patterns`, `maps`, `early_return` and others | 78 | Branches and arms the program doesn't take, and functions its `main` doesn't call |
| `gradual` | 10 | It can't run to its end: its value would have to be a tensor and have a field. The new golden `untyped` does the same steps and does |

The 184 are of 63 forms, a form being an op with a kind of printed type:

| Reached with the same form by | Forms |
|---|---|
| Random expressions | 31 |
| Boundaryfuzz | 33 |
| Movefuzz | 25 |
| **Any of the three** | **52** |
| Only the other tests of `efe_interp`, run in the mode | 2 |
| Only the goldens, in another place (`normal`) | 1 |
| Only a new test, `what_the_goldens_do_not_reach_fits` | 6 |
| Nothing | 2 |

The new test runs `clip` in each branch and drops `()` values. The last two
can't be reached: an `if` of type `never` has no value, and the interpreter
doesn't support `parameters` yet. That a generator reaches a form doesn't mean
that it reaches that very place. The table is `efe-items-evidence/gaps.txt`,
made by `gaps.py`.

### Linux review

By the owner, on `3d4a08e`, with rustc 1.97.0. It found nothing to fix. CI's four
jobs (Linux, Windows, macOS and Rust 1.85) passed on the same commit.

| Check | Result |
|---|---|
| Release tests | 1,143 passed. Windows has one more, a Windows-only test in `crates/efe_cli/tests/file_io.rs`. |
| Footprint gates | Passed |
| Random expressions in the mode, 300,000, seed 81122001 | No findings |
| Sizes from numbers in the mode, 100,000, seed 81122002 | No findings |
| Boundaryfuzz in the mode, 40,000, seed 81122003 | No findings |
| Boundaryfuzz's routes in the mode, 60,000, seed 81122004 | No findings |
| Movefuzz in the mode, 30,000, seed 81122005 | No findings |
| The independent checker in Python, written from the specification | Accepts all 40 goldens |
| Instructions in a 3-step training run | 39,619,856,943 on `main`, 39,620,450,236 on the PR: 593,293 more, or 0.0015% |

The owner agreed with both effects on typed programs that the PR pointed out
(decision 274).

## 10. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [The `efe-ir 1` specification](../ir/efe-ir-1.md), "Items" and "Layouts"
- [IR freeze candidate](2026-12-21-ir-freeze-candidate.md), decisions 254 and 255
- [G3b2: run-time checks](2026-12-18-g3b2-run-time-checks.md)

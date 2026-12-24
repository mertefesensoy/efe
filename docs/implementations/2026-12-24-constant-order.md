# Constants are computed after everything they need

- **Date:** 2026-12-24
- **Status:** in progress
- **Scope:** `efe_check` (order and cycles), `efe_ir` (lowering of constants), a fuzzer

The independent review of the IR reader (PR 5) found two bugs in the Rust seed. The
owner wants both fixed in this PR, before `efe-ir 1` freezes.

## 1. Problem / Motivation

**Order.** A top-level constant was computed after the constants its own expression
names, but not after those that the functions it calls read:

```efe
let N = f();
fn f() -> i64 { M }
let M = 3;
```

`efe run` stopped with "internal error in the interpreter: constant `M` used before it
is computed", and `efe ir` printed `@N` before `@M`, which the specification forbids.
Where only a size needed the later constant, nothing stopped: `fn f(x) -> tensor[f32;
M] { x }` accepted a tensor of size 2 with `let M = g();` 3.

**A constant of type `()`.** `fn u() {} let G = u();` type-checks, but `efe ir` stopped
with an internal error, because the initializer returned a value from a function whose
type is `()`.

## 3. Implementation Approach

1. The checker builds one graph of what each constant, function, method, struct, enum
   and layer refers to: names in expressions, sizes in types, constructed layers'
   initializers, and method calls. The receiver's type says which method, and where it
   is unknown the edge goes to every method of that name.
2. From each constant it finds the constants it reaches through functions. The order is
   depth-first in source order, as before, so a program without such calls keeps its
   order.
3. A constant that reaches itself is an error that shows the path.
4. Lowering takes the checker's order instead of computing its own.
5. An initializer of type `()` ends in `return` without a value.
6. A fuzzer writes programs whose constants, functions and modules come in random order.

# The native backend for x86-64 Windows

[Compiler plan](compiler.md) · [Runtime](runtime.md) · [IR specification](../ir/efe-ir-1.md) ·
[Record](../implementations/2026-12-24-backend-design.md)

**Status:** 2026-12-26. An outside review passed for this text as it stood at f41bc70, before it came
to `main`. [The record](../implementations/2026-12-25-toolchain-documents.md#what-changed-in-the-design)
lists every place that changed after that, and
[another one](../implementations/2026-12-26-increment-2-rules.md) the rules that came with the
preparation of increment 2, each with a program and what the interpreter prints for it. The IR is
`efe-ir 1`, which is frozen, with the owner's clarifications F1 to F18. `main` has all of them, and the
fix of F19, at 3128113. Backend code starts with increment 1
([section 12](#12-instructions-and-increments)). **One rule here is out of date:** how `@` adds `i64`
and `u64` products. [Section 10](#exact-integer-sums) says so, and it is designed again before
increment 8.

Each figure or claim about behaviour is marked where it matters:

- **measured** or **run**: on Windows 11 (build 26300), one machine, with the release build of the
  seed or with a throwaway probe. [Section 13](#13-what-was-checked) lists them with their limits.
- **read**: in the seed's source or in the specification.
- **assumed**: from general knowledge or a vendor's documentation, not checked here.

Contents: [1 Efe](#1-efe-in-one-page) · [2 Decisions](#2-decisions) ·
[3 Pipeline and `raw`](#3-from-source-to-executable) · [4 Values](#4-values) ·
[5 Layouts](#5-layouts) · [6 Ownership](#6-ownership) · [7 Calls](#7-calls-and-frames) ·
[8 Stack](#8-the-stack) · [9 Errors and limits](#9-errors-and-limits) · [10 Numbers](#10-numbers) ·
[11 Runtime](#11-the-runtime) · [12 Instructions and increments](#12-instructions-and-increments) ·
[13 Checks](#13-what-was-checked) ·
[14 Decided questions, risks, review](#14-decided-questions-risks-and-where-to-look)

## 1. Efe in one page

Efe is a language for numeric and machine-learning programs. Today a program runs in an interpreter
written in Rust, called **the seed**. The goal is a compiler written in Efe that compiles itself.
This document designs the part that turns the compiler's intermediate text into machine code.

What a backend author has to know:

- **Values, no references.** `let b = a;` makes `b` a value of its own. A later `b[0] = 1` never
  shows in `a`. There are no pointers, no global variables that change, no closures, no exceptions,
  no threads and no destructors. The interpreter shares memory behind the scenes and copies before
  the first write (copy on write).
- **Types:** 16 number types (`bool`, `i4` to `i64`, `u8` to `u64`, `f16`, `bf16`, `f32`, `f64`,
  `f8e4m3`, `f8e5m2`), `str` (UTF-8 bytes), `list[T]`, `map[K, V]` in insertion order, structs,
  enums with fields, tensors (`tensor[f32; 2, 3]`), layers (structs of parameters), and `range`. A
  scalar is a tensor of rank 0.
- **Checked arithmetic.** Integer overflow, division by zero and a bad index stop the program with a
  message and the source line. `wrapping_add` and its like wrap.
- **Gradual types.** A parameter without a type has type `unknown`, and its operations are checked
  as the program runs. Typed code gives the same results, and pays nothing for it.
- **Weak numbers.** `5` in untyped code has no type of its own yet. It takes the type of the number
  it meets.
- **Carried types.** A list, a map and a generic enum know at run time what they hold. A typed
  boundary compares that type and never walks the items.
- **Limits.** At most 1,000 calls and 5,000 blocks may be open at once (section 9).

The backend's input is **`efe-ir 1`**, a text format. Values are `%n`, variables are slots `$x`,
control flow is nested regions (no jumps, no phi nodes), and each op ends with its source place,
`@line:column..line:column`:

```text
fn @at(%xs: list[i64], %i: i64) -> i64 @29:1..31:2 {
  %0 = index %xs[%i] : i64 @30:5..30:10
  return %0 @30:5..30:10
}
```

| Term | Meaning here |
|---|---|
| Word | 8 bytes |
| Object | A block on the heap, or a constant in the program, that starts with the 16-byte header of section 4 |
| Place | A position in the Efe source that an error can name |
| Home | The stack slot of one IR value or variable |
| Payload, code | The two words of a value whose type isn't known until run time |
| Move | Handing a value on without changing its count, because nothing reads it again |

## 2. Decisions

The owner decided the first group on 2026-12-24. The second group follows from it, and the outside
review passed it.

| # | Decided by the owner | Why | Cost of changing it later |
|---|---|---|---|
| D1 | The runtime reaches memory and Windows through a module `raw` of ordinary functions whose bodies the backend replaces. Only the runtime's own files can use it. | The IR needs no new op, and most of the runtime can be Efe | Low: it is between two of our own programs |
| D2 | Reference counts with moves, not atomic. **Every change of a count is behind one place in the backend.** | The language's in-place writes need to know that nobody else holds a value. A plain pair costs 0.8 ns, an atomic one 12 ns (measured, indicative). Threads may change this later. | Very high, but for the one place |
| D3 | An `unknown` value is two words: a code and a payload | Untyped arithmetic needs no allocation, and `i64`, `u64` and `f64` each use all 64 bits, so a tag has no room inside | High |
| D4 | Exactly 1,000 calls and 5,000 blocks, with the interpreter's errors at the same op | A program behaves the same in both, and the stack has a known bound | Low to loosen |
| D5 | SSE2 for every program. AVX2 and F16C only for programs with tensors, checked at startup: `this program needs a processor with AVX2`. **Never a fused multiply-add.** | A fused operation rounds once where the interpreter rounds twice | Low to raise |
| D6 | Tensors lie row after row, without gaps | Every kernel has one simple loop | High |
| D7 | One body for a generic function, with two-word values | Small code, and untyped callers need it anyway | Low |
| D8 | The interpreter's exact error text, with the source line | Programs can be compared byte for byte, errors included | Low |
| D9 | Unwind tables: 12 bytes for each function and one shared record | Debuggers and crash reports can walk the stack | Low |
| D10 | Inside Efe, arguments are on the stack and results in `rax` and `rdx`. Microsoft's convention only at Windows. | The whole program is compiled at once, so nobody else has to know | Low: the call emitter and the stubs |
| D11 | A few operations on `u8` and `bool` tensors of rank 1 come before self-compilation | The compiler's own source uses them | None |

| # | What follows from them | Section |
|---|---|---|
| P1 | What a container stores follows the type it *carries*, never the static type of the code that reads it | 4 |
| P2 | Every container op takes an item as a code and a payload, so typed, generic and untyped code call the same function | 6 |
| P3 | A value is dropped as soon as nothing on the path ahead reads it, with no flags at run time | 6 |
| P4 | A dead object holds the link to the next one in its own header, so freeing never recurses | 6 |
| P5 | The place that is running is a number in the frame, not a table of return addresses | 9 |
| P6 | A program is "with tensors" (D5) if its assembly contains an AVX2 or F16C instruction. The operations of D11 are SSE2. **Confirmed by the owner.** | 11 |
| P7 | The backend refuses a program whose frames could need more than the 64 MiB of stack | 8 |

## 3. From source to executable

```text
main.efe ──seed──> main.ir ──┐
                             ├─ backend ──> app.s ──assembler──> object ──PE writer──> app.exe
runtime/*.efe ─seed─> runtime.ir ┘
```

The backend, the assembler and the writer are Efe programs. The [assembly dialect](assembly.md) and
the [object structure](object.md) are contracts of their own. All of a program, with the runtime
parts it reaches, is one assembly text. The backend also gets the source files and the prelude's
text, for error messages.

### Two IR files, one text

Names, types and layouts belong to one IR file. So the backend reads each file into its own `Module`
and marks it with its **role**, *program* or *runtime*. The role decides the names:

| In the file | Program | Runtime |
|---|---|---|
| `@main`, `@geo.area` | `fn.main`, `fn.geo.area` | |
| `@list.push` | `fn.list.push` | `rt.list.push` |
| `@std.get_or` (prelude) | `fn.std.get_or` | `rt.std.get_or` |
| `@raw.load64` | `fn.raw.load64`, a function like any other | no function: replaced where it is called |

Generated code calls a fixed list of runtime functions by name (`rt.list.push`, `rt.fail.add_i64`).
The two files never share a type, only words, codes and the layouts of sections 4 and 5.

### `raw`, and why a user program can't reach it

`runtime/raw.efe` declares the functions, with bodies that do nothing, so the runtime type-checks
and lowers with today's seed (run). Where runtime code calls one, the backend prints instructions
instead:

| Functions | Become |
|---|---|
| `load8` to `load64`, `store8` to `store64` | One `mov`. Every load gives a `u64`, with zeros above, and every store takes one and stores its low bytes |
| `state()`, `buffer()`, `places()`, `lines()`, `files()`, `source()`, `frame()` | One `lea` or `mov`: the runtime's variables, the output buffer, the tables of section 9, and the `rbp` of the function that asks |
| `plain(at)` | Nothing: it gives back `at`, and marks memory without a header. Only some files may call it (section 6, the third net) |
| `numbers(t)` | One `mov`: the address at +24 of a tensor, where its numbers start. Only the files for tensors may call it |
| `text("…")`, `node("str")` | One `lea`: the address of a constant string, or of a static type node (section 11) |
| `keep`, `drop`, `drop_later`, `sole`, `fresh` | The count sequences of section 6, printed by `count.efe` |
| `link`, `linked` | The chain of dead objects, also in `count.efe` |
| `copy`, `copy_up`, `fill` | A call of `rt.raw.copy` and so on, in `runtime/raw.s` |
| `write_file`, `virtual_alloc` and so on, one for each Windows function | A call of its stub in `runtime/raw.s` (section 7) |

**What tells the two apart is the role of the module, never the name `raw`.** The backend looks up a
replacement only while it compiles the module it was given as the runtime. Nothing in the program's
IR can give it that role.

| A user program | Result today (run) |
|---|---|
| `import raw;` without a file `raw.efe` | Compile error: ``cannot find module `raw`: expected exact on-disk name `raw.efe` in …`` |
| `raw.load64(8)` without an import | Compile error: `` `raw` is not defined`` |
| Its own `raw.efe` with `load64`, imported | An ordinary module. `load64` returns what the user wrote, in the interpreter and natively. |

**The same keeps every other name apart.** The runtime has a module `math/exp.efe`, and a user may
have one as well. Both files then say `@math.exp.exp`, and the text has `rt.math.exp.exp` and
`fn.math.exp.exp`.

A user can't spell a name that starts with `rt.` either: the prefix comes from the backend, and an
Efe identifier has no dot. Whoever passes the backend another runtime file has built another
toolchain, which isn't a program reaching `raw`.

**Tests:**

1. The two compile errors above, as text.
2. A program whose own `raw.load64(at)` returns `at + 7` prints 15 for 8, natively and in the
   interpreter, and its assembly has `fn.raw.load64` with an ordinary body.
3. An IR file with a call of `@raw.load64` and no such function is refused by the IR reader.
4. The mutation: with the role check removed, test 2 must fail.
5. From increment 3 on: a program with its own `math/exp.efe`, whose `exp` adds 1 to an integer,
   prints 2 for `exp.exp(1)` and `1.0` for the built-in `exp(0.0)`, as the interpreter does (run in
   the seed).

**A user's own module `raw` is allowed,** and it is an ordinary module (the owner's decision).
Refusing it would gain nothing in safety, take an ordinary word away from users, and need a rule in
the seed's resolver.

### How the backend works

1. **Facts:** for each function, the held values at every op (section 6), the depth of blocks, and
   the call graph. For the program, which runtime functions it reaches.
2. **Code:** one function at a time, op by op. Each value has a home on the stack. An op loads its
   operands into registers, computes, and stores its result. No register holds a value from one op
   to the next.
3. **Data:** constants, type nodes, layouts, places and source lines, each once, numbered in the
   order of first use. So the same input gives the same bytes.

4. **The order of the text.** `_start`, the program's functions, the runtime's in Efe, those of
   `raw.s`, then `.pdata`, `.xdata`, `.rdata`, `.data` and `.bss`. **Only functions that `_start`
   reaches are printed,** each group in the order of its file. The program comes first, so its part
   of the text doesn't change when the runtime does.

This is slow code, and simple to check. A register allocator comes after the compiler compiles
itself. The naive text then stays as the reference.

An op or a type that isn't covered yet stops the backend at its place:

```text
main.efe:12:5: the native backend can't compile `matmul` yet
```

**This holds for the functions that the program reaches:** from `main` and from every global,
through `call`, and later through `call.method` to each method of that name. Nothing looks at the
others, since they never run. The reader has checked their IR all the same.

Some things have no op that would show them, and are refused as well:

- **a type that isn't covered yet** in the signature or a variable of a reached function, as in
  `fn main(args: list[str]) { print("ran"); }`, and a function with type parameters or sizes of its
  own;
- **a global of a type that isn't covered yet.** Steps 3 and 4 of increment 2 cover whole numbers, `f32`, `f64`, `bool`, `str`, `()`,
  `{integer}` and `{float}`. The seed computes all globals before `main`, also one that nothing uses: one that prints does so,
  and one that overflows ends the program (run). So a global is always reached, and so is all that its initializer calls.

The texts of these refusals, and of the others:

| When | Text |
|---|---|
| An op that is covered, but not for this type | ``main.efe:3:5: the native backend can't compile `eq` on `str` yet`` |
| A type in a signature or a variable, at the function's place | ``main.efe:1:1: the native backend can't compile `list[str]` yet`` |
| A global of a type that isn't covered, at its place | ``main.efe:2:1: the native backend can't compile `f32` yet`` |
| A range that needs an object ([section 7](#where-a-range-is)), where it is made | ``main.efe:3:5: the native backend can't compile a `range` that needs an object yet`` |
| Too much stack (section 8) | ``main.efe:3:1: this program could need 70 MiB of stack, and a native program has 64 MiB: a call of `f` takes 72000 bytes`` |
| No `main` | ``main.efe: this program has no `fn main()` `` |

## 4. Values

### Words, by static type

Homes, arguments and results are made of words. The static type, which is the one printed in the IR,
says how many:

| Static type | Words | Contents |
|---|---|---|
| A scalar of a known type | 1 | The number, sign- or zero-extended to 64 bits. `bool` is 0 or 1. A float is its bits, zero-extended. |
| `str`, list, map, struct, enum, layer, `range`, tensor of rank 1 or more | 1 | The address of an object |
| `()` | 0 | |
| `unknown`, a type parameter, a weak number, a scalar of unknown element type, a tensor that may be a scalar | 2 | The code, then the payload |

The code is at the lower address, and in `rdx` where a function returns two words. The payload is
exactly the word that a typed value would have. So a typed value becomes `unknown` by adding a
constant, and an `unknown` one whose code was checked becomes typed by dropping it.

### Codes

| Code | Payload |
|---|---|
| 0 | The address of an object, which says itself what it is |
| 1 to 16 | A number of type `bool` `i4` `i8` `i16` `i32` `i64` `u8` `u16` `u32` `u64` `f16` `bf16` `f32` `f64` `f8e4m3` `f8e5m2`, in this order. So `i64` is 6 and `u8` is 7. |
| 17, 18 | A weak integer that fits `i64`, and one above that, as a `u64` |
| 19 | A weak float, as an `f64`. In typed code only the payload is kept, in one word, since the code would always be 19 (decision 372). Untyped code adds it, from increment 7 on |
| 20 | `()`, with payload 0 |

A weak number may add 32, "made by `/`", or 64, "made by a bit operation". The language needs both:
only `convert` makes a float from a weak integer that comes from a division, and an error about the
other has its own hint (read).

**Where a division still shows** (F18, in the owner's words for the specification):

> Only `convert` makes a float from a weak integer that `div` gives. Anywhere else, one that would
> have to become a float is a runtime error. But the options `mean`, `std`, `low`, `high` and
> `temperature` take a number of any type by its value. The same holds for a weak integer that
> `add`, `sub`, `mul`, `div`, `rem`, `pow`, `bitand`, `bitor` or `bitxor` computes with such a one
> on either side, `shl` or `shr` with one on the left, or `neg`, `not`, `round`, `floor`, `ceil` or
> `reshape` from one. It also holds for a tensor that was one before an `index_set`, whatever is
> written into it. One that is only handed on, as by a variable, a call or an item of a list, stays
> what it is. What any other operation gives, such as `abs`, `sum`, `maximum`, `matmul`, `array`, or
> `index` on a tensor, may become a float.

So the mark is part of the code, and each of those ops puts the marks of its operands into the code
of its result. For `shl` and `shr` only the left operand counts: `(x << (x / 2)) * 1.5` is 84.0 for
a weak `x` of 7, and `((x / 2) << x) * 1.5` is an error (run). Every other op prints a code without
marks. The mark of a bit operation goes the same
ways, and `!` and the shifts set it too.

**Typed code needs the marks too,** so they come with increment 2: a global whose initializer has an
`if` stays weak. With `let H = if f(1) { 7 / 2 } else { 8 };`, a use of `H` as an `f32` is an error only
if the first arm ran (run). So only the running program knows the mark, and weak numbers can't all be
computed while compiling. And `u8(!a)` for a weak `a` of 15 has the hint about untyped bit operations.

| With a weak `x` of 7 (run in untyped code) | |
|---|---|
| `(x / 2) * 1.5`, `x / 2 == 3.0` | Error |
| `f64(x / 2)`, `abs(x / 2) * 1.5`, `normal(2, mean: x / 2, std: 0.0)` | 3.0, 4.5, `[3.0, 3.0]` |
| `t = [7, 8] / 2`, then `t[0] = 5`, then `t * 1.5` | Error. The mark is in the header's node, which `index_set` leaves alone |
| `t = [7, 8]`, then `t[0] = x / 2`, then `t * 1.5` | Runs: what is written doesn't bring its mark along |

54 expressions and 5 programs were run on this, and in a separate check 28 and 26 more.

### The header

Every object starts with 16 bytes:

| Offset | Size | What |
|---|---|---|
| +0 | 4 | The count, a signed number: how many homes, fields and items hold this object. **0 or less is never changed.** |
| +4 | 4 | The tag: an enum's variant, a tensor's rank, or what a list or map stores |
| +8 | 8 | The address of the header's type node |

A count of 0 is a constant: it can lie in `.rdata`, where a stray write would fault. A count that
grew past 2^31 - 1 becomes negative and the object is never freed, which leaks instead of freeing
too early. Negative counts are kept free for objects that threads share, later.

### Type nodes

A **type node** describes a type at run time. It is an object too, with a static node for each type
that the program's text names, and counted ones made while the program runs.

| Offset | Size | What |
|---|---|---|
| +0 | 16 | Header. The tag is the kind: 0 a type node, 1 nothing known, 2 a number or tensor, 3 `str`, 4 `()`, 5 `range`, 6 list, 7 map, 8 struct, 9 enum, 10 layer. 11 and up are variables, for the patterns below. |
| +16 | 4 | Flags, as the seed has them: has a float inside, has something `==` can't compare, has an unknown part, a weak number, a map, an open size and so on |
| +20 | 4 | How many arguments follow. For kind 2, the rank, or 0xffffffff if it isn't known. |
| +24 | 8 | Kind 2: the element code. Kinds 8 to 10: the address of the declaration's layout table. |
| +32 | 8 each | List: the item's node. Map: key and value. Struct and enum: sizes, then type arguments. Kind 2: the sizes, with -1 for one that is open. |

Two types are compared by address first, then part by part with a list of pending pairs on the heap,
never by recursion.

**What the header's node says depends on the kind.** Only containers have to carry their type; the
others show it:

| Object | Its header's node | The rest of its carried type |
|---|---|---|
| List, map, generic enum | The whole carried type | |
| `str`, `range` | The one static node | |
| Tensor | Element type only, rank not known | Its rank is the tag, and its sizes are in the object |
| Struct, layer, plain enum | Its declaration, without arguments | Worked out from its fields when a check asks, as the specification says |

A **pattern** is a node whose sizes and arguments may be variables of a function or declaration,
such as `tensor[f32; N]`. `check` and the entry of a function match a value against one. Patterns
come with gradual code (increment 7) and sized types (increment 8).

### What a container stores

**P1: a container stores its items by the type it carries.** The tag of a list says how:

| Tag | An item takes |
|---|---|
| 0 | 8 bytes, the address of an object |
| 1 to 16 | The type's own size: 1 byte for `bool` and `i4`, 2 for `f16`, 8 for `i64` |
| 17 | 16 bytes, code and payload: weak numbers |
| 20 | Nothing: `()`. Only untyped and generic code can make such a list. Its step is 0, so its capacity isn't computed from the block but is 2^63 - 1, and `push` only counts. `concat` checks the sum of the two lengths, since doubling 63 times would pass that, and reports it as memory that ran out |
| 255 | Nothing yet: it is empty and carries no item type |

A static type `list[unknown]` or `list[T]` says nothing about storage. So a `list[i64]` passes
through untyped or generic code and back without being converted. Typed code that reads a
`list[i64]` uses a fixed step of 8, **after** its bounds check: the only `list[i64]` that could
store something else is an empty one, and there the check fails first. A list of weak numbers never
gets that far: it is converted where it meets a typed place (run: at an annotation, an argument, a
return, a field, and as an item of another list).

A map's tag has the key's storage in bits 0 to 7 and the value's in bits 8 to 15. In a map a key or
value takes a whole word, or two if it is a weak number.

## 5. Layouts

Offsets are in bytes. Sizes are rounded up to 16, which is also the alignment of every heap object.
Fields come in declared order, each aligned to its size.

| Object | Layout | Size |
|---|---|---|
| `str` | header, +16 length, +24 capacity, +32 the bytes | 32 + capacity; `"hello"` is 48 |
| List | header, +16 length, +24 capacity, +32 the items | 32 + capacity × step |
| Struct | header, +16 the fields | below |
| Enum | header with the variant in the tag, +16 the variant's fields | below |
| Layer | exactly as a struct: `param` and `buffer` members in declared order, each by its declared type, which can be a scalar, a string or a list too | below |
| `range` | header, +16 start, +24 end, +32 the code of the start, +36 the code of the end, 4 bytes each, and 0 for a bound that is missing. A range keeps the types of its bounds (decision 297) | 48 |
| Tensor | header with the rank in the tag, +16 number of elements, +24 address of the first element, +32 owner, +40 the sizes, 8 each, then the elements | below |
| Map | header, +16 live entries, +24 used entries, +32 capacity, +40 address of the entries, +48 address of the table, +56 table size less one | 64, and two blocks |

A field takes the storage of its **declared** type: a known scalar its own size, an object 8 bytes,
anything of two words 16.

| Example | Bytes | Size |
|---|---|---|
| `List.Cons(head: i64, tail: List)` | 0 header, 16 `head`, 24 `tail` | **32** |
| `List.Nil`, `Option.None` | One static object for each variant and each node that the table of "Empty containers" gives it | 0 for each value |
| `Option.None` of a type made at run time | 0 header, with a counted node | 16 |
| `Option.Some(v: T)` | 0 header, 16 code, 24 payload | 32 |
| `struct P { x: f32; y: f32; on: bool; }` | 0 header, 16 `x`, 20 `y`, 24 `on` | 32 |
| `struct Loc` of four `i64` | 0 header, 16, 24, 32, 40 | 48 |
| `layer L { param W: tensor[f32]; buffer s: str; param k: f64; }` | 0 header, 16 `W`, 32 `s`, 40 `k`. `W` may be a scalar, so it takes two words | 48 |
| `list[u8]` of `n` | | 32 + n, rounded |
| `list[i64]` grown to 1,000,000 by `push` | Capacity 1,048,572 | 8,388,608 |
| `tensor[f32; 2, 3]` | 0 header, 16 six, 24 address, 32 owner, 40 two, 48 three, 56 to 80 the numbers | 80 |
| One entry of `map[str, i64]` | 0 hash, 4 live, 8 key, 16 value | 24 |

The project's limits are 64 bytes for a cons cell, and 16 MB for a `list[i64]` of a million items
built with `push` (decision 169). While that list grows for the last time, the old and the new block
are there together: 12,582,912 bytes.

**Growing.** A list or string without room moves to a new block whose size is the next power of two,
in bytes with the header, that holds what enters: 64, 128, 256 and so on. The capacity is what fits
into the block. All these sizes are in the table of section 11, so no byte is lost, and `n` pushes
copy fewer than 2 × `n` items. The two blocks of a map grow the same way. A list or string that is
made in one piece takes only what it needs.

**A move to another block changes no count.** Growing, and closing up a map's entries, move the words as they are, also
the 0 of [a part that moved out](#a-part-that-moved-out). There is no `keep`, no `drop` and no test. The old block goes
back to the allocator as memory and is never walked. Only a map's write can meet a 0 here: `push`, `insert`, `remove` and
`concat` read the whole container, so nothing is out of it (run in the model, for maps).

**Layout tables.** Copying, freeing, comparing, printing and looking a field up by name all read one
static table per struct, layer and variant: +0 a 0 that is never read (4 bytes), +4 the number of
fields (4), +8 the object's size (8), +16 its name, then from +24 on for each field 24 bytes: +0
offset (4), +4 storage tag (4), +8 name, +16 declared type, as a node or pattern. An enum's table is
+0 a 0 (4), +4 the number of variants (4), then from +8 on the address of each variant's table. The
0 is there so that no read of a table looks like a read of a count (section 6, the third net). Names
are static strings.

**Strings and slices copy.** `s[2..9]` and `xs[2..9]` are new objects, as in the seed.

**Maps.** Entries stay in the order their keys were first added. A key that is written again keeps
its place and its object, and only the value is replaced. A removed one is marked, and the entries
are closed up when a quarter of them is dead or the block is full. The table has 2 to 4 places of 4
bytes for each entry, each holding an entry's number plus 1. The hash is FNV-1a over the key's
bytes, as the README defines. Order never depends on it.

**An entry that is marked as removed holds stale addresses,** because `remove` has dropped its key and value already.
**Its place in the table stays.** A lookup that meets a marked entry goes on to the next place, before it compares anything:
the key is gone, and a 0 there would hide the keys behind it.
Everything that goes through the entries passes over it: the walk that frees the map, the copy, `keys`, `values`, `==`,
printing and closing up. A copy closes the entries up, so no stale word gets into the new block. The same holds for the
words behind a list's last item after `pop` and `remove`. (Run in the model: the walk, the copy and `keys` fault without it.)

**Which keys a lookup takes** (F16, the owner's decision). `index`, `get`, `has` and `remove` take
the keys that `index_set` could store in the map. Any other is a runtime error, whether or not the
map holds an equal number, and in an empty map too. Only a weak integer that the map's key type
can't hold isn't such an error: the map doesn't hold that key. In this order:

1. **Check the key,** only where the map, its key type or the key is `unknown` in the IR. Elsewhere
   the compiler has refused a wrong key already, and nothing is printed. A type parameter is no
   reason for a check, since the map and the key have the same one. **`index_set` calls the same
   function,** so the two can't drift apart:
   - A number, `bool` or `str` with the code that the map stores passes after one comparison of
     codes. An object whose node is the map's key node passes after one of addresses.
   - Otherwise the key's type is joined with the map's key type. If they don't join, that is the
     error ``this map's keys are `i64`, not `i32` ``.
   - The joined type must be one that a key can have, also in a map that carries no key type yet. A
     float, a tensor, a map, a range, a layer and `()` are not, and neither is a list, a struct or
     an enum with one of them inside. So a tensor in an empty map is an error, and so is 1.5 beside
     a weak integer key.
   - A lookup throws the joined type away and changes nothing. `index_set` keeps it.
   - A weak integer that the key type can't hold is the function's third answer. `index_set` reports
     it, and a lookup goes on as after a miss.
2. **Find it.** An empty map finds nothing and hashes nothing. Both the hash and the comparison take
   an integer by its value, whatever its type: its 8 bytes and then 8 bytes of its sign. The 8 bytes
   alone aren't enough, since a weak -1 and the key 2^64 - 1 of a `map[u64, _]` have the same ones.
3. **After a miss,** `get` gives `None`, `has` gives `false`, and `index` and `remove` report the
   missing key.

Because the check comes first, the hash never sees a tensor, a range or a float. Native code gets it
with untyped code, in increment 7. The seed does the same since decision 305:

| Lookup through `unknown` | Result (run) |
|---|---|
| `has` with 1 in `[1: 7]`, a `map[i64, i64]` | `true` |
| `has` with `1.5`, `1_i32` or `2_i32` in it | Error |
| `has` with 300 in `[1: 7]`, a `map[u8, i64]` | `false` |
| `has` with `Option.Some(v: x)`, where `x` is an untyped 300 and the keys are `Option[u8]`. (With a plain `v: 300` the option is an `Option[i64]`, which is an error) | `false` |
| `has` with `Option.Some(v: 1.5)`, where the keys are `Option[i64]` and hold 1 | Error |
| `has` with `1_i32` in a map with the weak key 1 | `true` |
| `has` with a tensor or a map in an empty map without a key type | Error |

**Tensors.** The address at +24 points into the object itself, and the owner is 0. Both are there so
that a slice of whole rows can later share its parent's numbers without a new layout. Only runs
without gaps can be shared (D6), so `transpose` always copies. The elements start at 40 + 8 × rank,
which isn't a multiple of 32. So vector code uses unaligned loads and stores only.

**Weak tensors.** `[7, 8]` is a tensor of weak integers until something gives it a type, such as a
`let` or a typed operand. In untyped code it stays one, also in a variable. "Weak", its marks and its
code hold for the whole tensor, as in the seed. So they are the element code in the header's node:
17, 18 or 19, plus 32 or 64. These are a few static nodes. An element takes 8 bytes.

- An op with two weak sides computes all elements first, and so does a weak `neg`. If all fit `i64`,
  the code of the result is 17. Else, if all fit `u64`, it is 18. So two times 2^63 - 1 plus `[1, 1]`
  gives two times 2^63 (run). Else it is an error, and with x for the first element that `i64` doesn't
  hold, it is one of three (run):
  - No element is negative: the first that `u64` doesn't hold, and the error names `u64`.
  - x is above 0, and `i64` holds the first negative element: the error names that one and x, as in
    `` `+` gives -1 and 9223372036854775808, and no integer type holds both ``.
  - Otherwise: x, and the error names `i64`.
- **Its elements alone decide a weak tensor's type** (decision 313): `u64` exactly if one is above
  2^63 - 1, whatever the tensor was computed from. Code 17 always means `i64`. Code 18 only says how
  the numbers are stored, because a slice of such a tensor or a write into it can leave only numbers
  that fit `i64`. So what goes by the type, which is `!`, `<<`, `>>`, `index_set` and a call that settles
  an element type, looks at the elements first if the code is 18, as the seed does (read). With a
  weak tensor `t` of 2^63 and 2, as `[a, 2] + [1, 0]` gives for an untyped `a` = 2^63 - 1, `!t[1..2]`
  is `[-3]`. (A `let` would make it a `tensor[i64; _]`, so a variable holds one only in untyped code.)
  There, `t[1] = -1` is an error, and fine after `t[0] = 1` (run).
  A number that is read out of a tensor gets its code from its value.
- `sum`, `@`, `max`, `min` and `abs` are exact too, and their results get their code in the same way:
  the `sum` of two times 2^63 - 1 is 18446744073709551614 (run).
- A weak tensor that meets a typed one takes its element type first, as a scalar does. After a `/`
  it can't become a float: `[7, 8] / 2` plus a `tensor[f32; 2]` is an error (run).
- Where both the shapes and the element types of two tensors are wrong, the error is about the
  shapes. **For `@` it is the other way round.** It looks at three things in this order: a side
  without a dimension, the element types, for which a weak side is converted, and then the inner
  sizes. So a weak `[300, 1]` `@` an `i8` of 3 says that 300 doesn't fit, and `+` that the shapes
  don't match (run, also for `unembed`, whose messages name `@`).
- **`array` of weak items only** gives `i64` numbers, or `f64` ones if an item is a float. The
  tensor is weak too. Each integer must fit `i64`, where `+` could go up to `u64`: `[a]` with a weak
  2^63 is an error. With a typed item, the weak ones take its type (run).

### Empty containers

The specification's words, the owner's F1 and F17:

> An empty list or map carries its item type only if the line that made it writes that type in full:
> with no `unknown`, unknown rank, type parameter, element-type variable, named size or rank
> variable in it. Only a size may be `_`. The rank is unknown in `tensor[f32]`, and in a shape with
> `..`. One emptied by a slice or `remove` keeps the type it carried. What carries nothing fits any
> type, and keeps carrying nothing in any typed place until an item enters.

> A value of a generic enum carries something for each type parameter by itself. What the line that
> made it writes for the parameter counts first, if that is in full and no size in it is `_`.
> Otherwise it is what the values of the fields that show the parameter carry. If no field shows it,
> as in `Option.None` or for the second parameter of `Result.Ok`, it is nothing. What carries
> nothing fits any type, and keeps carrying nothing in any typed place.

> Two fields may give one parameter different sizes only where the line's type says something for it
> other than `unknown`. The parameter then carries an open size.

> In both rules, the name of a struct or an enum without brackets counts as if its sizes were
> written as `_` and its type arguments as `unknown`. The name of a layer is always in full,
> although it never shows its sizes.

So what an empty container carries is decided when compiling, from the type that the line prints.
For an enum, the fields can matter too:

| Made by | Object | Node | Tag |
|---|---|---|---|
| `list.new : list[i64]` | Static, one for each type | `list[i64]` | 6 |
| `list.new : list[tensor[f32; _]]`, `: list[list[i64]]`, `: list[@S]`, `: list[@S[3]]`, and `: list[@L]` for a layer `L` | Static | The whole type | 0 |
| `list.new : list[T]`, `: list[tensor[E; 3]]`, `: list[tensor[f32; N]]`, `: list[@S[N]]`, `: list[tensor[f32; ..S]]`, `: list[list[T]]` | Static | `list` of a node of kind 1 | 255 |
| `list.new : list[@Box]`, where `Box` declares a type parameter, as in `struct Box[type T]` | Static | The same: the bare name leaves the parameter unknown. A `struct M[N]`, with sizes only, is in the second row | 255 |
| `list.new : unknown`, `: list[unknown]`, `: list[_]`, `: list[tensor[_; 3]]` | Static | The same | 255 |
| `list.new : list[tensor[f32]]`. **The rank is unknown, though the type prints no `_`** (run, also as a map's value, and in `Option` and an enum) | Static | The same | 255 |
| `[1, 2][0..0]`, `remove`, `pop` | On the heap | The operand's, unchanged | 6 |
| `enum.new @std.Option::None : @std.Option[i64]` | Static | `Option[i64]` | 1, the variant |
| The same with `Option[T]`, `Option[tensor[f32]]`, and with `Option[tensor[f32; _]]`, unlike a list | Static | `Option` of a node of kind 1 | 1 |
| The same with `Option[@M]` or `Option[list[@M]]`, where `struct M[N]` declares a size. The bare name leaves it open, as `M[_]` does, and the IR prints both alike. Unlike `list[@M]`, which is in the second row | Static | `Option` of a node of kind 1. `Option[@M[3]]` is written in full, so there the node is that type | 1 |
| The same with `Option[@L]` for a layer `L`, whatever sizes its parameters have. A layer's name is always in full | Static | `Option[L]` | 1 |
| `enum.new @E3::X : @E3[i64, T]`, with `enum E3[type A, type B] { X, … }` | Static | `E3` of `i64` and a node of kind 1 | 0 |
| `enum.new @std.Option::Some(t) : @std.Option[tensor[f32; 3]]` | On the heap | Static: the line says it | 0 |
| The same with `Option[tensor[f32; _]]`, `Option[tensor[f32]]`, `Option[T]` or `Option[unknown]` | On the heap | Made from `t`: `Option[tensor[f32; 3]]` if it has 3 numbers | 0 |
| `enum.new @std.Option::Some(m) : @std.Option[@M]` | On the heap | Made from `m`: `Option[M[3]]` if its size is 3 | 0 |
| `get` that finds nothing | The static one if the line's type is the one the map carries, else on the heap | `Option` of what the map carries | 1 |

- **An enum with fields** gets a static node if the line says every parameter. Otherwise the backend
  passes the runtime a node with kind 1 for each parameter that the line leaves open. The runtime
  looks only at those. It takes them from the nodes of the fields' values, wherever the declared
  type of a field shows the parameter. If two fields show different sizes, that size is -1 where the
  line says something for the parameter other than `unknown`, and an error where it doesn't (run). A field
  whose value carries nothing says nothing: `P2.One(l: [])` as `P2[T]`, with a list of the parameter
  in `l`, carries nothing.
- A named size doesn't count as written in full, even if it is a constant such as `let N = 3;`.
- A named size *inside a struct's own declaration* does no harm: with
  `struct S { a: tensor[f32; M]; }`, `list[S]` is written in full. Neither does a tensor without a
  rank there, as in `struct S { a: tensor[f32]; }` (run).
- A map is written in full only if both its key and its value are.

A typed place that receives an empty container changes nothing in it. So a variable of static type
`list[i64]` can hold a list with tag 255, and `push` must not trust the static type. That is why an
item enters with its code (P2): the first item fixes the tag and the node, from what the item itself
is. A static object has count 0, so the first `push` always copies it into a list on the heap.

## 6. Ownership

### Rules

1. Each home, field, item and key that has an object's address holds one count of it, **and so does each header for its
   type node.** So a copy adds a count for the node. A write that changes the carried type stores the new node and drops the
   old one. For a static node, whose count is 0, both do nothing (run in the model). **A global** holds one count of its
   object, from its initializer's result until the program ends. Only the first test net below drops it.
2. **An argument belongs to the function that is called.** It drops the argument or passes it on. A
   result belongs to the caller.
3. Every op *takes* or *borrows* each operand, by a fixed table. In the backend each op has a row of
   its own, and one without a row stops it, so a new op can't be forgotten. In short:

   | Taken | Borrowed |
   |---|---|
   | The container of `push`, `pop`, `insert`, `remove`, `index_set`, `field_set`; the left side of `add` and `concat` | Everything else: `len`, `index`, `eq`, `print`, `get`, `has`, `keys`, the right side of `add`, the list of a `for`, the value of a `match`, and `check.call`, which only looks at the arguments |
   | Whatever enters an object: the operands of `struct.new`, `enum.new`, `list.new`, `map.new`, `layer.new` and `array`; the new item, key, value or field of `push`, `insert`, `index_set`, `field_set` | |
   | The arguments of `call` and `call.method`, the operand of `local.set`, `yield` and `return`, and the variable of `local.get` | |
   | The key of `index_set` on an `unknown` value, always: only the running program knows whether it is a map (run in the model) | |

   **An op drops what it took and neither stores nor gives back.** It also drops what it replaces or
   takes out:

   | Op | What it drops |
   |---|---|
   | `field_set`, `index_set` | The part that it replaces, **unless that is 0** because it [moved out](#a-part-that-moved-out) |
   | `index_set` on a map that has the key already | Also the key that it took. The map keeps its own key, as in the seed |
   | `index_set` on an `unknown` value that is no map | The key that it took |
   | `map.new` with two equal keys, which only keys made at run time can be | The second key, and the value of the first (run) |
   | `pop`, `remove` | What it takes out. For a map, that is the value and the map's own key |
   | Every write to a shared container | Its count of the old container, once the copy is made |
   | `array` of tensors, and `index_set` on a tensor | A tensor that it took, once the numbers are copied |

4. **A last use moves.** If an op takes a value and no path ahead reads it, the address goes into
   the op: the home is empty, and no count changes. Otherwise the op gets a count of its own. An op
   that names a value in several taken places adds one count for each, less one if the last of them
   can move: it can't if the op also borrows the value, or if a path ahead reads it. So `f(x, x)`
   adds one count, not none. A variable follows the same rule: its last `local.get` moves the object
   out of it, and any other adds a count.
5. **What an op gives back has a count of its own.** If it is an object that exists already, the op
   adds one: `field`, `index`, `last` and `get` for the part they read, `global.get`, and `check`,
   `adapt`, `convert` to the same type, `reshape`, `expand`, and `round`, `floor` or `ceil` of whole numbers
   when they give back their operand. An item that is copied into a new object gets a count too: in `keys`, `values`, a
   slice, and the right side of `concat`.
6. **A value is dropped as soon as no path ahead reads it** (P3). The next part says where.

A runtime error ends the process, so nothing is ever unwound or cleaned up.

### Who holds what, at every op

The backend works out the **held set** of each point of a function: the parameters, values, bindings
and variables that a path from there still reads. One backward pass over the regions finds it. A
loop is passed over until nothing changes, because the next pass of the loop also reads. A `for`
reads its list on every pass, up to the last. So the loop holds the list, and a `push` to the
variable meanwhile makes a copy, as the language says. **A `for` over a range that has an object doesn't hold it:** it copies
the bounds and their codes into the frame before the first pass, and the object is dropped on the way into the body or past
the loop, like any operand. So `let mut r = 0..3; for i in r { r = 5..9; print(i); }` prints 0, 1 and 2. An `and_then` or `or_else` reads its left
value again after the region, because a tensor there is combined with what the region yields.

**One rule covers every way from one point to the next:**

> First, what this step defines gets its count. Then everything that is **still held,** and isn't in
> the held set of the point it leads to, is dropped. Still held is what was held before and hasn't
> moved into this step's op, and what was just defined.

| Step | Defines | So it drops, for example |
|---|---|---|
| Into the function | Its parameters | A parameter that nothing reads |
| From an op to the next | The op's result | An operand that was read for the last time and not taken; a result that nothing reads; a variable that is set and never read |
| Into a region of an `if` | Nothing | What only the other region reads |
| Into an arm of a `match` | The bindings | The matched value itself; a binding that nothing reads |
| Into the body of a `for` | The item | An item that nothing reads |
| `yield` | The result of the op around it, if that has one | What the point it leads to doesn't hold, and so the result too if nothing reads it |
| `condition`, the end of a pass | Nothing | What the point it leads to doesn't hold |
| Out of a loop | Nothing | The list of a `for`, and what only the body or the condition reads |
| Past the region of an `and_then` or `or_else`, if the left side decides | Nothing: the result is that `bool` | What only the region reads. This is the one step without a region of its own to print the drops in |
| `return` | Nothing | Nothing is left but the result, which moves out |
| `unreachable` | Nothing | Nothing: no way leads there, so nothing is held |

Four things follow:

- **No flag at run time says whether a home is full.** All ways into a point leave the same homes
  full: those in its held set. A variable that every way in has set belongs to it, also if it was
  empty before the branch.
- **The order inside a step matters.** In `match`, a binding loaded after the enum was dropped would
  be freed memory. And because the enum is dropped on the way into the arm, not after the `match`, a
  list bound there can have a count of 1 again and grow in place.
- **`return` inside loops and matches needs no list of its own.** What only the other ways read was
  dropped where this way left them. A `return x;` inside `for x in xs` drops `xs` after `x` got its
  count. The same drops are printed several times, which costs code size, never correctness.
- **The rule can be checked without knowing the held sets.** A checker reads only the steps that the
  backend chose, walks every way through a function, and stops at a read or a drop of an empty home,
  a store into a full one, two ways that meet with different homes full, and anything full at a
  `return`. It takes from the backend how each op passes its operands, and which types have a count.
  So it can't see an op in the wrong column of the table above, or a type wrongly taken as one
  without a count. Only a run with real counts shows those: the first net below. The checker becomes
  part of the backend's tests. A model of these rules went through it first
  ([section 13](#13-what-was-checked)).

**The result of `const` on a `str` needs no keep and no drop,** because its count of 0 never changes. Once it is in a variable, an
argument or a result, it is a `str` like any other, since nobody knows there that it was a constant.

A home whose value moved out or was dropped keeps its old bits. The held set says that nobody reads
them. A **field or item** that moved out holds 0, because its object is still there and may be freed
before it is refilled. What may meet this 0 stands [below](#a-part-that-moved-out).

### In-place updates

A write is in place if the count is exactly 1, and otherwise copies the object, not what is inside
it. So a loop is linear exactly if the value arrives with a count of 1. The seed's analysis
(`moves.rs`, read) also follows paths such as `st.xs` and `xs[i]`, and the backend repeats it, since
the IR text doesn't contain it. It needs nothing that the text doesn't print.

```text
  %0 = local.get $s : @St @5:17..5:18
  %1 = field %0.xs : list[i64] @5:17..5:21
  %2 = push %1, %v : list[i64] @5:12..5:25
  %3 = local.get $s : @St @5:5..5:6
  %4 = field_set %3.xs, %2 : @St @5:5..5:9
  local.set $s, %4 @5:5..5:26
```

This is `s.xs = push(s.xs, v)`. The path `$s.xs` isn't read again before it is written, so `%0` and
`%1` compile as **one place read**. If the struct in `$s` has a count of 1, the list's address is
taken out of its field, 0 is left there, and no count changes. The list has count 1 and grows in
place. `field_set` finds a struct with a count of 1, stores the new address, and has nothing to
drop, since the old one is 0.

**A place read happens at its last op,** and `$s` stays held until then. A path is one only if each value in it has the next
op of the path as its only reader, all its ops stand in the same region, and no op in between writes `$s`, has a region, or
takes an item that may be the same. Otherwise `local.get` and each `field` or `index` are ops of their own, each with a count.
Three programs need this: `rows[{ print(rows[0]); k }]`; `let w = p; p.a = "new"; print(w.a);`, which prints the old text; and
`x[{ x = ["c"]; 0 }]`, which reads the old list. (Run in two models. Without it the second and the third give the wrong text.)

**The part is taken only if every object on the way has a count of 1:** for `st.a.out` the struct in
`st` and the one in `a`, for `m[k]` the map. If one of them is shared, somebody else reads this
field too, and a 0 there would break their value. So the part then gets a count like any other read,
and the write that follows copies what is shared. The next pass of the loop finds counts of 1. The
same holds for a field of a value that isn't in a variable, such as the parameter in
`St(out: st.out + "x", n: st.n)`: nothing reads `st.out` again, but the caller may still hold `st`.

**A write further inside has a second read of its own.** This is `st.a.out = st.a.out + t`:

```text
  %9 = local.get $st : @St @7:20..7:22
  %10 = field %9.a : @In @7:20..7:24
  %11 = field %10.out : str @7:20..7:28        the first read: the text
  %13 = add %11, %12 : str @7:20..7:34
  %14 = local.get $st : @St @7:9..7:11
  %15 = field %14.a : @In @7:9..7:13           the second read: the struct around it
  %16 = field_set %15.out, %13 : @In @7:9..7:17
  %17 = field_set %14.a, %16 : @St @7:9..7:13
  local.set $st, %17 @7:9..7:35
```

`%15` is a field of a value that nothing reads again, so it may move out as well, and `$st` then has
a 0 in place of `a` until `%17`. **The analysis has to mark both reads.** If it marked only the
first, `a` would have a count of 2 at `%16`, which would copy it on each pass, with the 0 of `out` in
it. The result would stay right, but the loop wouldn't stay linear (run in the model). Whether a
marked read takes its part is still decided by the counts at run time, for each read by itself. With
`let w = st;` between the two, the first moves and the second shares (run in the model).

| Source | Linear, because |
|---|---|
| `xs = push(xs, v)`, `s = s + t` | The variable's last read moves |
| `st.xs = push(st.xs, v)`, `st.a.out = st.a.out + t` | The field moves out of the variable's struct |
| `xs[i] = push(xs[i], v)`, `m[k] = push(get_or(m, k, []), v)` | The item moves out, if the index is the same at both ends |
| `st.w[i] = v` | As for a field, then one store |
| `x = step(x)`, `St(out: st.out + "x", n: st.n)` | Arguments and fields of a value read once move |
| `s = match s { S.A(xs: xs) => S.A(xs: push(xs, v)), … }` | The binding gets its count, then the enum is dropped on the way into the arm and freed, so the list is back at 1 |
| `let a = p.a; let w = p; p.a = push(a, v)`, if of `w` only `w.b` is used | The part is out while the struct is shared. `field_set` copies the struct with a 0 in it, and the list isn't copied |
| `st.xs = push(st.xs, if c { 1 } else { 2 })`, also with a `return`, a `match`, a loop or an `and_then` in it | No way reads the field before it is written again |
| `st.out = if c { st.out + p } else { q }` | The field is out on one way only, and the write tests |
| `xs[0] = push(xs[0], if c { 1 } else { 2 })`, and `m["a"]` in the same way, if `xs` or `m` isn't read whole later | The key is a constant |
| `xs[j] = push(xs[j], if c { 1 } else { 2 })` with a computed `j` | **Not linear, in the seed neither:** the next pass may read the same item |
| `a[i].xs = push(a[i].xs, v)` | **Not linear, in the seed neither:** a path ends at its first index |

Moves change cost, never a result (decision 292), and never where a limit stops the program (F14,
section 9). So native code must be linear wherever the seed is, and needn't copy where the seed
copies. Until gradual code (increment 7), a read shares instead of moving if its struct, list or map
may still be checked whole before the part is back. A write to a `list[unknown]`, for example, may
convert the other items (read). Such code copies, and stays correct.

### A branch between the read and the write

A read takes its part if, on every way ahead, nothing reads the part, something around it or something inside it before the
part is written again. The analysis goes backward and keeps the paths that are still read. **One read around the part is
allowed:** one that serves only to replace a part of what it read, and goes back to the same place, as `%15` does above. It
reads only the other parts. But the container of the write must be there: `p.l[0] = v` reads `p.l` itself, so after
`let a = p.l;` that write makes `a` a counted read.

- **Where ways part,** it joins what each of them reads: both regions of an `if`, each arm of a `match`, and the ways through
  and past the region of an `and_then` or `or_else`.
- **The end of a loop's body** joins what the next pass reads, until nothing changes. A key that the loop computes names any
  item there, since the next pass computes another one.
- **A `return`** reads only its value.
- **Two keys are the same** if they are equal constants, one value, one variable without a write in between, or the same
  arithmetic of such. They differ only if both are constants and not equal. Anything else may be equal.
- **A write puts back exactly its path,** and on its own way only.

After a branch the part may be there or not, so the write tests, as [below](#a-part-that-moved-out).

**These go on sharing,** in the seed too:

- `xs[j]` and `m[j]` with a branch before the write, if `j` isn't a constant, and the loop goes on or another item is read later;
- `a[i].xs`, since a path ends at its first index;
- a part that some way still reads: a `return` of it, `print(len(st.xs))`, `w.xs` of a second holder, or a way around the
  write with a later read;
- a part of an old value that goes back into its variable;
- an item of a container that is read whole later, unless the next op on the variable refills it, with no region in between;
- a part whose value goes somewhere that isn't followed: a call, another object, another variable;
- until increment 7, a part of an object that a write in between may check or convert (read in `moves.rs`).

**A second checker** reads only the steps, forward, and knows nothing of the analysis. For each variable and value it keeps the
paths that may be 0. A read that takes adds its path, `local.get` and `local.set` copy them, a write to the same path removes
it, and where ways meet they are joined by union. Any op that could read such a path is an error. A key that differs between
two ways gets a new name where they meet, and that name is first forgotten in all paths.

### A part that moved out

From the read that takes a part to the write that puts one back, the object has a 0 in its place.
**Exactly three things may meet that 0, and each tests for it:**

1. **The write that replaces the part,** `field_set` or `index_set`. It stores the new part, and
   then drops the old one unless that is 0.
2. **The walk that frees the object,** if the object dies first: after
   `St(out: st.out + "x", n: st.n)`, at a `return` before the write, or if the whole variable is
   set.
3. **The copy that a write makes** because somebody else holds the struct, list, map or layer. It
   takes the 0 over as it is, and counts nothing.

A block that moves takes the 0 along without looking at it ([section 5](#5-layouts)).

The third comes up if somebody reads the whole object while the part is out, but uses only other
parts of it:

```text
let a = p.a;          // p has a count of 1, and nothing reads p.a again before the write: 0 is left
let w = p;            // a second holder. Of w only w.b is used
p.a = a + "x";        // the struct is shared now, so field_set copies it, and the 0 with it
print(p, w.b);
```

The new object then gets the new part. The old one keeps its 0, and **nobody reads that:** when the
part was taken, the variable was the only holder. So everybody who holds the object later has it
from a read of that variable, and the analysis follows what each such read is used for. If one of
them leads to `p.a`, or to a place that isn't followed, the part is shared, not taken. Such places
are a call, another object, another place in this one, another variable, **and the variable itself,
if an old value goes back into it.** The seed takes the part here too. A loop of these lines with a
`push`, 20,000, 40,000 and 80,000 times, took it 0.06, 0.10 and 0.14 s. With `w.a` in place of `w.b`
the first two took 0.33 and 0.69 s (run).

**An old value that goes back would bring its 0 with it:**

```text
let a = p.a;
let saved = p;
p.a = a + "x";        // a copy, as above. If a had been taken, `saved` would keep the 0
p = saved;            // and here p would get it
print(p);
```

`p = saved` makes nothing of the value, so an analysis that looks for uses of a part finds none. Two
rules close this:

- **Whole:** `p = w`, where `w` is what an earlier read of `p` gave and nothing in it is replaced,
  counts as a read of all of `p`.
- **Part:** `q.p = w`, where `w` is what an earlier read of `q.p` gave, counts as a read of all of
  `q.p`. The same holds for an item, as in `xs[0] = w`. The one exception is that the struct and the
  value come from one and the same `local.get`. That puts a part back where it is already and
  replaces nothing, so the first rule still looks at where the struct goes.

So `a` is shared in both cases, and the write drops the old part as always.

An old value in which only *another* part is replaced, such as `w` with a new `b`, would bring the 0
back as well. The compiler makes none: it reads the variable anew for each write, after the index
and the new value, also if one of them is an `if` that writes to the same variable (run, the IR of
four such programs). The rules rely on that order. A pass that moves a `local.get` over a write
would break them.

**The seed keeps both rules.** Up to d9fe969 it got the first one wrong (F19): the program above
printed `P(a: <moved>, b: "two")` with status 0, or ended with an internal error at `print(p.a)`. It
is [corrected](../implementations/2026-12-25-put-back.md), so for such programs too the seed is the
measure for the backend. The text `<moved>` is gone: if a part is ever missing where it is needed,
the seed ends with an internal error.

**The program has to test, because the backend can't know the answer.** Whether the part moved
depends on a count, and after a branch also on the way. In `st.out = if c { st.out + p } else { q }`
the old text is still there if `c` is false. So one write in a loop can meet a 0 on one pass and a
part to drop on the next.

This is `%4 = field_set %3.xs, %2` of the example above:

```asm
  mov rax, qword ptr [rbp - 40]        # %4 = field_set %3.xs, %2
  cmp dword ptr [rax], 1               # count
  je .L3
  mov qword ptr [rsp], rax             # somebody else holds the struct: write into a copy
  call rt.copy.struct
.L3:
  mov rdx, qword ptr [rbp - 32]
  mov rcx, qword ptr [rax + 16]        # the old part
  mov qword ptr [rax + 16], rdx        # the new one
  mov qword ptr [rbp - 48], rax
  test rcx, rcx                        # 0: it moved out, nothing to drop
  je .L4
  cmp dword ptr [rcx], 0               # count
  jle .L4
  sub dword ptr [rcx], 1               # count
  jne .L4
  mov qword ptr [rsp], rcx
  call rt.free.object                  # count
.L4:
```

It ran in a loop, with a struct that was held once and with one that became shared. Without the two
lines of the test, the program ended with an access violation, because `drop` reads a count at
address 0.

- **`keep`, `drop` and `drop_later` don't test.** Everywhere else an address of 0 is a mistake, which
  should stop the program. The test looks at a register, not at memory. So it stands before them, in
  the code of the write, and in the runtime as `if old != 0 { raw.drop(old); }`, and for a copy as
  `if part != 0 { raw.keep(part); }`.
- **A part of two words** (section 4) keeps its code when it moves out, and only its payload becomes
  0. So the write, the walk and the copy look at the code first. If it is an object's, a payload of
  0 means that the object moved out. With the code of a number, it is the number 0.
  The payload alone isn't enough: a number would be taken for an address. Neither is the code alone: that would drop
  address 0.
- **A part without a count,** such as a number, never moves out. It is read, and stays where it is.

### `push` in place, in full

```asm
fn.squares:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  lea rax, [rip + empty.0]             # %0 = list.new : list[i64]
  mov qword ptr [rbp - 16], rax        # local.set $xs, %0
  mov qword ptr [rbp - 24], 0          # %2 = range 0..%n: what comes next,
  mov rax, qword ptr [rbp + 16]        # and the end
  mov qword ptr [rbp - 32], rax
.L5:
  mov rax, qword ptr [rbp - 24]        # for %3 in %2
  cmp rax, qword ptr [rbp - 32]
  jge .L6
  mov qword ptr [rbp - 40], rax
  add rax, 1                           # can't overflow: it was below the end
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp - 16]        # %4 = local.get $xs, its last read: a move,
  mov qword ptr [rbp - 48], rax        # so no count changes and $xs holds nothing
  mov rax, qword ptr [rbp - 40]        # %5 = mul %3, %3
  imul rax, qword ptr [rbp - 40]
  jo .L7
  mov qword ptr [rbp - 56], rax
  mov rax, qword ptr [rbp - 48]        # %6 = push %4, %5, which takes %4
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6           # the item's code: 6 is i64
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp + 16], rax
  mov dword ptr [rbp - 4], 3           # place 3 is ex.efe:16:14
  call rt.list.push
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp - 64]        # local.set $xs, %6: nothing to drop
  mov qword ptr [rbp - 16], rax
  jmp .L5
.L6:
  mov rax, qword ptr [rbp - 16]        # %7 = local.get $xs, a move
  mov qword ptr [rbp - 72], rax
  mov rax, qword ptr [rbp - 72]        # return %7
  lea rsp, [rbp]
  pop rbp
  ret
.L7:
  mov dword ptr [rbp - 4], 4           # place 4 is ex.efe:16:23
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], rax
  call rt.fail.mul_i64
  int3
```

- `empty.0` is static, with count 0. So the first `push` copies it into a new list, and `$xs` never
  needs a special case.
- Each later one finds count 1 and room for the item, and stores 8 bytes. A full list moves to a
  block of the next power of two bytes (section 5).
- The range has no object. One that only a `for`, a `print`, a slice or a `match` with no pattern but `_` in the same function
  reads is two or three words in the frame ([section 7](#where-a-range-is)).

`rt.list.push` in the runtime, as Efe on `raw`:

```efe
/// `xs` with the item of code `c` and payload `p` at its end. Takes both.
pub fn push(xs: u64, c: u64, p: u64) -> u64 {
    let n = raw.load64(xs + 16);
    let tag = raw.load32(xs + 4);
    // A number of the type the list stores already, room for it, and nobody else holds the list.
    if tag == c && c >= 1 && c <= 16 && n < raw.load64(xs + 24) && raw.sole(xs) {
        let step = width(c);
        store(xs + 32 + n * step, step, p);
        raw.store64(xs + 16, n + 1);
        return xs;
    }
    // Copy or grow the list, join the carried types, convert weak numbers.
    push_slow(xs, n, tag, c, p)
}
```

A map's `index_set`, `insert` on lists, `field_set` and `+` on strings have the same shape: one test
with `sole`, the short way, and a call for the rest. `insert` moves items up over themselves, so it
uses `raw.copy_up`, which starts at the end.

**`rep movsb` must run upwards,** so the direction flag has to stay clear. It is clear when Windows
starts a program and after its calls of `WriteFile` and `VirtualAlloc` (run). The contract names
neither `std` nor `popfq`, the two instructions that could set it, so both are errors.

### One place for every change of a count

The place is one source file, **`compiler/backend/count.efe`**. Nothing else in the backend prints
an instruction that reads or writes offset 0 of an object. It has seven functions:

| Function | Prints | Meaning |
|---|---|---|
| `fresh` | `mov dword ptr [rax], 1`, with the tag and the node | A new object |
| `keep` | `cmp dword ptr [rax], 0`, `jle` past the next, `add dword ptr [rax], 1` | One more holder |
| `drop` | The same test, `sub dword ptr [rax], 1`, and at 0 a call of `rt.free.object` | One holder less, and the object is freed at 0 |
| `drop_later` | The same test and `sub`, and at 0 the object goes on the chain. It calls nothing | A drop inside `rt.free.object`, and nowhere else |
| `sole` | `cmp dword ptr [rax], 1` | May this be written in place? |
| `link`, `linked` | One 8-byte store and one load | The chain of dead objects, which reuses these bytes |

- **Generated code** calls them while it is printed.
- **The runtime's Efe code** writes `raw.keep(at)`, `raw.drop(at)`, `raw.sole(at)` and so on, which
  the backend replaces by printing the same functions.
- **The runtime's assembly**, `runtime/raw.s`, never touches a count. `copy` is only ever given the
  bytes after a header.

`sole` belongs here although it only reads, because threads change its meaning too. When they come,
`keep` and `drop` get a second way for negative counts, with `lock`, and this file is all that
changes.

**How a test finds a change made anywhere else.** Three nets, because each has holes:

1. **Another encoding.** A switch of the backend, for tests only, stores a count of `n` as
   `4 n + 1`, so `fresh` writes 5, `keep` adds 4 and `sole` compares with 5. Constants get -3.
   Before each change, the low two bits of the old value must be 01, and it can't be 1, which would
   be a count of 0. Otherwise the program stops with an internal error. At exit the globals are
   dropped, and then no object may be alive. The whole test suite runs this way too and must print
   the same. Code elsewhere that writes 1, adds 1 or subtracts 1 leaves a value that can't be, or an
   object that is never freed.
2. **A scan of the text,** of every test and of `raw.s`. A load or a store that could reach the
   first 4 bytes of an object is an error, whatever the instruction, unless the place is on the list
   below. So a count that is loaded into a register is found too, as in `mov eax, dword ptr [rax]`
   and then `cmp eax, 1`. An operand is harmless if

   - it adds a constant of at least 4 to its registers: `[rax + 16]`, `[rax + rcx*8 + 32]`. So
     `[rax]`, `[rax + 0]`, `[rax + 2]`, `[rax - 8]`, `[rax + rcx*8]` and `[rcx*8]` are errors;
   - or it is `rsp` or `rbp`, alone or with a constant, and no index: `[rsp]` and `[rbp - 16]` are
     fine, `[rsp + rax]` and `[rbp + rax*8]` are errors;
   - or it is `[rip + name]`, without an offset, and the name isn't an object's. The word of the
     label says that: `const`, `layout` (a layout table of section 5), `places`, `lines`, `files`,
     `text`, `global` and all of `rt.raw.…` aren't objects. `str`, `empty`, `none` and `type` (a type
     node) are, and only `lea` may name them. `__imp_…` is harmless only inside a function
     `rt.raw.…`, because the stubs there are all that calls Windows, and `ReadFile` can write over a
     count. **A word on neither list is an error,** so a new kind of label has to be put on one of
     them first. With an offset, as in `[rip + const.3 + 32]`, the operand could reach the object
     that comes next. So the second word of a global, such as `let N = 10;` of type `{integer}`,
     takes two instructions: `lea rax, [rip + global.N]`, and then `[rax + 8]`.

   **`rsp` and `rbp` are harmless only as long as no other address gets into them.** So they change
   in these ways and no other: `push rbp`, `mov rbp, rsp`, `sub rsp, N` with a number,
   `lea rsp, [rbp]`, and `pop rbp` right before `ret`. Section 11 asks the same of `raw.s`. Any other
   instruction with one of them outside of an address is an error, such as `mov rbp, rax`, and so is
   any other `push` or `pop`. **The prologue stands once in each function:** `push rbp` right after
   its label, `mov rbp, rsp` right after that, and at most one `sub rsp, N`. A second `push rbp` or
   `mov rbp, rsp` would make `ret` jump to a wrong address.

   **Every way through a function meets these lines in this order.** The other rules go by the order
   of the lines, and a jump could leave some of them out:

   ```text
     je .L2
     sub rsp, 48
   .L2:
     mov qword ptr [rsp + 8], rcx         # the return address, if the jump was taken
   ```

   So five things hold for each function, also in `raw.s`:

   - It starts with `push rbp` and `mov rbp, rsp`.
   - `N` is a multiple of 16. Between those and `sub rsp, N` stands exactly the stack probe that `N`
     needs, in the form of [section 8](#8-the-stack): nothing below 4,096, `N` / 4,096 stores up to
     36,848, and from 36,864 on the loop, whose `lea` has `N` rounded down to a multiple of 4,096. With
     an `N` of 4,095 and no probe, the next call could skip a page. Without a
     `sub rsp` everything after `mov rbp, rsp` is the body. `mov rcx, rbp` and the two lines that
     write in the loop stand nowhere else in the program's functions.
   - `ret` stands only right after `pop rbp`, with no label between.
   - The last line is `ret`, `int3` or a `jmp`. Otherwise the function would run into the next one,
     whose `ret` would take a home of this one for an address (run: `0xc0000005`).
   - A jump names a local label of the same function, and only the probe's own `jne` names the
     probe's. A `call` never names an `end.` label.

   **Another place gets an address in the frame only by one of these lines:**

   | Line | Where |
   |---|---|
   | `mov qword ptr [rip + rt.raw.top], rbp` | In `_start` |
   | `mov rcx, rbp` right after `mov rbp, rsp`, and `lea rax, [rbp - n]` right after that, with `N` rounded down to whole pages | The loop of stack probes ([section 8](#8-the-stack)) |
   | `mov rax, rbp` | In a function `rt.report.…`, printed for `raw.frame()`. So only that file may call it |
   | `lea r9, [rbp - 16]`, or another register and a number from 16 to `N` - 32, less 8 for each argument after the fourth. So the result lies above the words that the function of Windows uses | In `raw.s`, where a stub tells Windows where to put a result |

   Any other copy is an error, with `mov` as with `lea`. The scan doesn't follow registers: after
   `mov rax, rbp`, a store to `[rax + 8]` would look harmless and overwrite the return address.
   `rt.raw.top` holds such an address too. So of the names `rt.raw.…` the program's functions name
   only `rt.raw.calls` and `rt.raw.blocks` outside of a call, and `_start` also `rt.raw.top`.
   `rt.raw.blocks` may stand in three forms only: `cmp` with a number and then `jg`, `add` of a number right
   before the `call` of a function of the program, and `sub` of the same number right after it. The `jg` leads to the
   call of `rt.fail.blocks`.
   The expected text of a test that compiles `raw.frame()` in a function of its own isn't a program,
   and the scan leaves it out.

   **No operand touches the saved `rbp` or the return address,** the 16 bytes from `[rbp]` on. If a
   home were stored there, `pop rbp` would put an object's address into `rbp`, and the caller would
   look for its homes inside that object. So an operand that starts from `rbp` starts at `[rbp + 16]`
   or above, or lies within the `N` bytes below `[rbp]`, where `N` is that of the function's own
   `sub rsp, N`. One that starts from `rsp` lies within the same bytes. Without a `sub rsp` there are
   none. This holds for the stores of a stack probe too, which stand before it. **An operand from
   `[rbp + 16]` on is only read.** Those words are the caller's, and further up is the caller's own
   return address: with an `N` of 48 there, `mov qword ptr [rbp + 72], rdx` hits it (run). **An operand that starts
   from `rsp` stands only after the `sub rsp, N`, and the lines of the epilogue follow each other,**
   `lea rsp, [rbp]`, `pop rbp` and `ret`: before the one and after the other, `[rsp]` is the saved
   `rbp`. In a function without a `sub rsp` the `lea` may be missing. (`lea` touches nothing. A report reads the chain of frames from
   `rax`, with the mark `# plain`.)

   **Bytes in `.text` are an error,** because an instruction written with `.byte` has no operand to
   look at: `.byte 0x83, 0x38, 0x01` is `cmp dword ptr [rax], 1`. In `.text` the scan accepts
   labels, instructions and `.p2align`, and no other directive. The backend has no use for one,
   since its tables stand in `.rdata`, `.pdata` and `.xdata`. The assembler refuses them too (the
   contract, section 2), so this holds even for a text that the scan never saw.

   Three things have no such operand and are errors as well: `lea rdx, [rax - 16]`, after which
   `[rdx + 16]` would look harmless (a number is counted down with `sub rcx, 1`, since
   `lea rcx, [rcx - 1]` looks the same as an address); `rep movsb` and `rep stosb`; and a call from
   the program's code of any function in `raw.s` but `rt.raw.has_avx2`, the only one there that
   program code needs. `copy`, `copy_up`, `fill`, the kernels and the stubs for Windows are given
   addresses, so only the runtime calls them, where the third net looks. Other instructions that
   reach memory without naming an address are errors of the assembler, because the contract doesn't
   have them: the other string instructions, `xlatb` and `maskmovdqu`.

   **`rt.free.object` is named only by `call rt.free.object` with the mark `# count`,** since `drop`
   prints that call and nobody else needs it. Printed elsewhere, it would free an object that others
   still hold, and no operand would show that.

   | Allowed | Why |
   |---|---|
   | Lines that end with `# count`, printed by `count.efe` | They are the counts, and the call of `rt.free.object` when one reaches 0 |
   | In functions of the runtime: lines that end with `# plain`, printed for `raw.load…` and `raw.store…` | The third net has checked the address |
   | In the program's functions and `_start`: `# plain` on `mov dword ptr [rcx], eax` right after `sub rcx, 4096`, and nowhere else. Nothing stands between the two lines, not even a label: a jump to it could bring any address in `rcx` | The loop of stack probes ([section 8](#8-the-stack)), which writes below the stack |
   | In `raw.s`: `copy`, `copy_up`, `fill` and the kernels, each by its full name | They get addresses of bytes and elements, which the third net checks where Efe passes them on |

   A mark or a name on this list excuses a missing constant, and a name also `rep movsb` and
   `rep stosb`. Every other rule holds there too.

   **A mark that comes from another place is an error too,** but the scan can't see it, because a
   text doesn't say who printed a line. A test on the backend's source does it: `# count` stands only
   in `count.efe`, and `# plain` only in the file that replaces the calls of `raw` and in the one
   that prints the prologue. The second may print every other op too. So the scan looks itself where
   `# plain` stands in the program's code, which the same file prints. In `raw.s` it accepts no mark
   at all. A mark put together from pieces, as `"# " + "count"`, would pass the test on the source.

   **What the scan doesn't see:**

   - an address that another instruction has moved: `sub rax, 8` and then `[rax + 8]`, or
     `lea rdx, [rax + rcx]` and then `[rdx + 16]`. The same way leads past the end of a constant:
     `lea rdx, [rip + const.3]` and then `[rdx + 40]`;
   - an index that cancels the constant, as -4 does in `[rax + rcx*8 + 32]`. It can't pass a bounds
     check;
   - a read that is wider than the constant it names, so that it reaches the next one;
   - a write past the end of an object, as `mov dword ptr [rax + 32], 1` on one of 32 bytes, or 16
     bytes stored at `[rax + 24]`. It reaches the header of the object behind it;
   - what a call through a register reaches;
   - how much Windows writes to a result of a stub. More than 16 bytes at `[rbp - 16]` would reach the
     saved `rbp`. No function on the list of section 11 has such a result;
   - what `rcx` and `rax` hold after the loop of a stack probe. It is an address in the frame, so a
     store to `[rcx + 65544]` could reach the return address.

   If one of these changes a count, the first net still finds it. A read that way passes all three.
3. **A check of the runtime's IR,** each time the runtime is compiled. `raw.load32(xs) == 1` becomes
   a load and a comparison of registers, and a `raw.copy` of a whole object also copies its count.
   The first two nets don't see that, since the loads of `raw` are marked. So the check looks at
   every address that the runtime's Efe code gives to a function of `raw`.

   **Which parameters are addresses** stands in the check, with one row for each function of `raw`:
   the first of `load…`, `store…` and `fill`, both of `copy` and `copy_up`, every one that a kernel
   reads from or writes to, the bytes of `write_file`, `read_file` and `write_console`, and the texts
   and blocks given to other functions of Windows. `plain` takes any address, the functions of
   `count.efe` and `numbers` take the object itself, and the rest take none. **A function without a
   row is an error,** so a new one can't be forgotten.

   **What an address must be:** a sum that starts with the object and adds constants of at least 4 in
   all, such as `xs + 16` or `xs + 32 + n * step`. Anything else is an error of the backend:

   - The start is a parameter, a variable, or what `raw.load64` or a function gave. It can't be a
     product, a conversion, an `if` or a `wrapping_sub`, and no number either: it is `xs + 32`, not
     `32 + xs`. A variable is a `let mut`. A `let` is only a name for its expression, in the IR too.
   - Neither the start nor the chain of additions is a `-`: `(xs - 16) + 16` and `xs + 32 - 8` are
     errors. A term that is added may be one, or have one inside, as in `s + 32 + (n - 1)` and
     `xs + 32 + (n - 1) * 8`. A `u64` is never below 0 and `+` is checked, so what is added can't
     move the start back.
   - So a loop over the items writes `xs + 32 + i * 8` with a counter `i`, and the last byte of a
     text is at `s + 32 + (n - 1)`. An address that a loop moves on, `at = at + 8`, needs its
     constant at each use.
   - A function that starts an address with a parameter and adds no such constant, as
     `store(at, step, p)` and a hash over `at + i` do, puts the same demand on its callers. One that
     generated code calls may have no such parameter.

   **Memory without a header is marked:** `raw.load64(raw.plain(head))` or
   `raw.copy(raw.plain(buffer) + used, s + 32, n)`. `plain` prints nothing. A sum that starts with
   it needs no constant, as with `raw.state()`. Further back in a sum, `plain` lifts nothing:
   `xs + raw.plain(0)` is an error. So is a number as its argument. Only the runtime files that own
   such memory may call it: those for free blocks, the blocks of maps, output, Windows' texts, the
   chain of frames, and the tables of places, lines and files. **The files that copy, free, compare
   and print objects never need it.** A layout table starts with a 0 that nobody reads, so all its
   addresses add at least 4. Three things follow for the report of an error:

   - **The word before a frame,** which holds its place, is `raw.load32(raw.plain(f - 4))`. The other
     spelling, `raw.plain(f) - 4`, is an error, because the chain ends in a `-`.
   - **A frame is only read,** since a store could reach a return address. So `report.efe`, the only
     file that may call `raw.frame()`, calls only the loads and `plain` of all the functions of `raw`
     that are given an address or an object. `raw.keep(outer(frame))` would add 1 to a saved `rbp`. It
     writes through `output.efe`.
   - **`plain` holds only in the sum where it stands,** not over the result of a function. If
     `place_at(p)` gives `raw.places() + (p - 1) * 12`, its callers write `raw.plain(place_at(p))`.

   **A tensor's numbers** are reached through `raw.numbers(t)`, which loads the address at +24. A sum
   may start with it, as in `raw.numbers(t) + i * 4`. The same load written as `raw.load64(t + 24)`
   doesn't count. Only the files for tensors may call `numbers`: in a struct, +24 can be a field, and
   then `raw.load32(raw.numbers(xs))` is the count of the object in it.

   **Where the object itself is wanted,** by `keep`, `drop`, `drop_later`, `sole`, `fresh`, `link`,
   `linked` and `numbers`, the argument is a parameter, a variable, or what a function,
   `raw.load64`, `raw.linked`, `raw.node` or `raw.text` gave. A sum, a number, an `if` or a narrower
   load is an error: `raw.sole(xs + 16)` would look at the wrong word. **A function that gives its
   parameter to one of them puts the same demand on its callers.** With
   `fn release(p: u64) { raw.drop(p); }`, `release(xs + 16)` is an error, also through a second
   function. One that generated code calls may have such a parameter, since it is given the object.

   So a block that comes from one of two places, or from the middle of a chunk, goes to `fresh`
   through a function's result or a `let mut`:

   ```text
   let mut p = free;     // `let p = if free != 0 { free } else { grow(n) };` is refused as an `if`
   if free == 0 { p = grow(n); }
   raw.fresh(p, tag, node);
   ```

   Four of them also have their files. `fresh` stands only in the one that gives out blocks, in a
   function that makes a new object, and `link`, `linked` and `drop_later` only in the one with
   `rt.free.object`.

   **What this net doesn't see:**

   - an address that was moved back before it got here, with a `+ 16` after it: in a variable, as
     `let mut y = xs - 16`; as the result of a function, or as an argument; or stored and loaded
     again;
   - in the files that may call them, `plain` and `numbers` with the wrong thing: `raw.plain(xs)`, or
     `raw.numbers(xs)` for a struct. The same for `fresh`, `link` and the others on an object that
     is in use;
   - a number in place of an object, if it comes from an 8-byte load or a variable, as in
     `raw.keep(raw.load64(xs + 16))`, which is a length;
   - an address inside an object in place of the object, if a function or a variable gives it:
     `raw.sole(inner(xs))`, where `inner` returns `xs + 16`, or `let mut y = xs; y = y + 16;` and
     then `raw.sole(y)`. It is the price of the spelling with `let mut`;
   - bytes past the end of an object: `raw.copy(to + 32, s + 32, n + 8)`, a field that the object
     doesn't have, or an item at the capacity of a list. They are the next object's header;
   - a store into a frame in another file: to an address that `report.efe` gives it, or to
     `raw.load64(raw.state())`, which is the frame of `_start`;
   - an object that isn't the start of the sum. `raw.plain(n) + xs` looks like the right
     `raw.plain(buffer) + used`. In `raw.state() + (xs - raw.state())` and `n + (xs - 16) + 16` the
     `-` is in a term that is added.

   **Why a `-` isn't refused everywhere.** That would close the first of these. But lengths are `u64`
   as addresses are, and right code needs a `-` in variables and arguments:
   `raw.write_file(h, at + done, n - done)` in `write_all`, or `n - 1` in `pop`. What gets through
   isn't a `+ 16` that somebody forgot. It needs a `-` on an address, or the wrong start in one of a
   few files. If such an address changes a count, the first net finds it. A read passes all three.

Each net has a mutation: a list function that writes a count with `raw.store32` must make the first
one fail, a `mov eax, dword ptr [rax]` with a `cmp eax, 1`, printed by a function other than
`count.efe`'s, the second, and `raw.load32(xs) == 1` the third.

**A write past the end of an object needs tests of its own,** since the first net helps only if it
hits a count that is used later. Each function of the runtime that fills an object is tested at the
limit of every size of block it can get, with another object right behind it. The contents fill the
block to its last byte, and then have one byte or item more, which must lead to a larger block. The
other object's 16 bytes of header must be the same afterwards.

### Freeing, without recursion

An object whose count reaches 0 isn't walked at once. It goes on a chain of dead objects, and its
own first 8 bytes hold the link (P4):

```text
bits 63..20   the next dead object's address, divided by 16
bits 19..0    this object's own tag, which the walk still needs
```

`rt.free.object` puts the object on the chain, and then works until the chain is empty: take one,
`drop_later` each address inside it that isn't 0, as its node or layout says, and then its node, and
give the block back. Of a list these addresses are the items below its length, and of a map the entries without the
mark of a removed one. An object inside whose count reaches 0 goes on the same chain, so the function
never calls itself. No memory is needed for this, the stack stays flat, and the runtime's call graph
has no cycle ([section 8](#8-the-stack)). Heap addresses are multiples of 16 below 2^47, so 44 bits
are enough. An enum of more than 2^20 variants is refused by the backend.

A probe with this encoding freed a list of 1,000,000 nodes of 32 bytes, with every tag intact and
never more than one object on the chain (run, in C).

**Cycles can't arise.** A value is built from values that exist already, and a write in place needs
a count of 1. A value inside itself would have 2. So counts alone free everything.

## 7. Calls and frames

### Inside Efe

```text
[rbp + 16 + 8k]     word k of the arguments, in the caller's frame
[rbp + 8]           return address
[rbp]               the caller's rbp
[rbp - 4]           the place that is running, 4 bytes; 0 means none
[rbp - 8]           not used
[rbp - 16] …        homes, one or two words each
[rsp + 8k] …        words of arguments for the calls this function makes
```

- **Arguments** are words, one after another, in the order of the parameters, two for a two-word
  type.
- **Results:** one word in `rax`; two with the payload in `rax` and the code in `rdx`; none for
  `()`.
- **Registers:** a call keeps only `rsp` and `rbp`. Nothing else is saved, because no value lives in
  a register between two ops.
- **Frame:** `N` = 8 for the place, plus the homes, plus the largest call's arguments, rounded up to
  16. So `rsp` is a multiple of 16 at every call. Homes of regions that don't run together may share
  bytes.

A loop, with every value in its home. This is what the first version prints. (Local labels are
numbered through a whole program. The examples in this document come from several, so some numbers
repeat.)

```asm
fn.total:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0           # no place yet
  mov qword ptr [rbp - 16], 0          # $sum = 0
  mov qword ptr [rbp - 24], 0          # $i = 0
.L1:                                   # the condition region
  mov rax, qword ptr [rbp - 24]        # %2 = local.get $i
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp - 32]        # %3 = lt %2, %n
  cmp rax, qword ptr [rbp + 16]
  setl al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  mov rax, qword ptr [rbp - 40]        # condition %3
  test rax, rax
  je .L2
  mov rax, qword ptr [rbp - 16]        # %4 = local.get $sum
  mov qword ptr [rbp - 48], rax
  mov rax, qword ptr [rbp - 24]        # %5 = local.get $i
  mov qword ptr [rbp - 56], rax
  mov rax, qword ptr [rbp - 48]        # %6 = add %4, %5
  add rax, qword ptr [rbp - 56]
  jo .L3
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp - 64]        # local.set $sum, %6
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp - 24]        # %7 = local.get $i
  mov qword ptr [rbp - 72], rax
  mov rax, qword ptr [rbp - 72]        # %9 = add %7, 1
  add rax, 1
  jo .L4
  mov qword ptr [rbp - 80], rax
  mov rax, qword ptr [rbp - 80]        # local.set $i, %9
  mov qword ptr [rbp - 24], rax
  jmp .L1                              # yield
.L2:
  mov rax, qword ptr [rbp - 16]        # %10 = local.get $sum
  mov qword ptr [rbp - 88], rax
  mov rax, qword ptr [rbp - 88]        # return %10
  lea rsp, [rbp]
  pop rbp
  ret
.L3:                                   # %6 overflowed
  mov dword ptr [rbp - 4], 1           # place 1 is ex.efe:7:15
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
.L4:                                   # %9 overflowed
  mov dword ptr [rbp - 4], 2           # place 2 is ex.efe:8:13
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.add_i64
  int3
```

### A call with `unknown`

`count` has a typed `%n` and passes it to a parameter without a type. `twice` uses `%x` for both
sides of one `add`:

```text
fn @twice(%x: unknown) -> unknown @21:1..23:2 {
  %0 = add %x, %x : unknown @22:5..22:10
  return %0 @22:5..22:10
}
fn @count(%n: i64) -> unknown @25:1..27:2 {
  %0 = call @twice(%n) : unknown @26:5..26:13
  return %0 @26:5..26:13
}
```

```asm
fn.count:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rsp], 6               # %n becomes unknown: 6 is i64,
  mov rax, qword ptr [rbp + 16]        # and the payload is the number
  mov qword ptr [rsp + 8], rax
  mov dword ptr [rbp - 4], 6           # place 6 is ex.efe:26:5
  call fn.twice                        # %0 = call @twice(%n)
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  mov rdx, qword ptr [rbp - 24]        # return %0
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
```

```asm
fn.twice:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  mov rdx, qword ptr [rbp + 16]        # %x: its code,
  mov rax, qword ptr [rbp + 24]        # and its payload
  test rdx, rdx                        # keep: add takes its left side, and
  jne .L8                              # %x is read again as the right side
  cmp dword ptr [rax], 0               # count
  jle .L8
  add dword ptr [rax], 1               # count
.L8:
  mov qword ptr [rsp], rdx             # %0 = add %x, %x
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], rdx
  mov qword ptr [rsp + 24], rax
  mov dword ptr [rbp - 4], 5           # place 5 is ex.efe:22:5
  call rt.dyn.add
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  mov rdx, qword ptr [rbp + 16]        # %x is dead: drop it
  mov rax, qword ptr [rbp + 24]
  test rdx, rdx
  jne .L9
  cmp dword ptr [rax], 0               # count
  jle .L9
  sub dword ptr [rax], 1               # count
  jne .L9
  mov qword ptr [rsp], rax
  call rt.free.object                  # count
.L9:
  mov rdx, qword ptr [rbp - 24]        # return %0
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
```

- For an `i64` the two `test`s skip everything about counts.
- For `"ab"`, `keep` raises the count of a heap string from 1 to 2. So `rt.dyn.add`, which takes its
  left side, sees that it isn't alone and makes a new string. If it appended in place, the right
  side would change while it is read. In the run the string was a constant with count 0, which
  copies for the same reason.

`rt.dyn.add` compares the two codes and calls the typed operation, or reports the interpreter's
error.

### Loops over a range

These are decisions 297 and 298.

- **The variable's type holds every number of the bounds' types,** as the same type does, or an `i64` with a
  bound of type `u8`: nothing is checked. The loop compares the next number
  with the end, `jge` for signed types and `jae` for unsigned ones, as in `fn.squares`. Adding 1
  can't overflow, because the number was below the end. A missing start is 0.
- **Any other known type of the variable,** which lacks some of those numbers: before the first step, the bounds are compared exactly,
  by sign first, as in section 10. If the start isn't below the end, there is no step and no error.
  Otherwise the first number and the last, the end less 1, must fit the variable's type. If not, it
  is an error before the first step.
- **A variable of unknown type** takes the type of the bounds. Two typed bounds of different types
  are an error, also for an empty range. A weak bound takes the other's type, and two weak ones give
  `i64`. Then the check above follows.
- **A variable whose type is a type parameter** is one of the last two kinds, and only the running
  call knows which: it has the type that the parameter stands for in this call, or counts as unknown
  if nothing has bound it. The hidden home of the parameter says that (see below).

After such a check the loop runs up to and *including* the last number, and compares for equality
before it adds 1. `253..256` with a `u8` variable runs three times, and there is no `u8` after 255.

**The order of the checks is the seed's:** first a missing end. Then, if there is at least one number,
the first one and then the last one must fit. Only then does the first step open the block of the body
([section 9](#limits)). A loop without a step opens none. Each error stands at the `for`:

| Error (run) | Message |
|---|---|
| No end | `` a `for` loop needs a range with an end `` |
| The first number | `` this range starts at 18446744073709551600, which the loop's variable can't hold: it is of type `i64`, which holds -9223372036854775808 to 9223372036854775807 `` |
| The last number | `` this range goes to 18446744073709551614, which the loop's variable can't hold: it is of type `i64`, which holds … `` |

Typed code needs this too: with `let r = 0_u64..n;`, the variable of `for i in r` is an `i64`.

### Where a range is

**A range has no object if only a `for`, a `print`, a slice or a `match` with no pattern but `_` in the same
function reads it,** directly and not through a variable that can change. Its bounds are then in the frame, each with its code if it
is weak. **Every other range needs an object,** and comes with a later increment:

| The range | Increment |
|---|---|
| One in a variable that can change (`let mut`), one that an `if` or a `match` gives, and a global | 3, with the allocator |
| One that a **generic** function takes or gives back, as in `fn id[type T](x: T) -> T { x }` with `for i in id(0..2)`, and one in a field or a list | 4 |
| One that an **untyped** function takes or gives back, as in `fn f(r) -> _ { r }` with `for i in f(0..2)` | 7 |

Until then the backend refuses it, with its place. The interpreter runs all of these today. A range
can't be named in a signature, so no other function takes or gives one.

A `for` over a range that has an object reads it once, before the first pass: it copies the bounds and their codes into the
frame, since the variable may get another range in the body ([section 6](#who-holds-what-at-every-op)).

A fixed object in the frame for each `range` op wouldn't be safe: in a loop, `b = a; a = i..9;` would
let both variables point to the same one.

### Generic functions

One body serves every type (D7). A parameter of type `T` has two words, and `list[T]` one:

```text
fn @look(%m: map[str, i64], %k: str) -> i64 @9:1..11:2 {
  %0 = const 0 : i64 @10:18..10:19
  %1 = call @std.get_or(%m, %k, %0) : i64 @10:5..10:20
```

`get_or[type K, type V](m: map[K, V], k: K, d: V) -> V` has 1 + 2 + 2 = 5 words of arguments. The
caller passes the map, then code 0 and the string's address, then code 6 and 0. The result comes
back as code 6 in `rdx` and the number in `rax`, and the caller, whose line says `i64`, uses only
`rax`. Inside, reading the map's value makes a code and a payload from the map's tag.

What a body can't know from the text it finds in its arguments:

- **Sizes** such as `N` in `tensor[f32; N]`: one hidden home each, -1 until something binds it. No
  dimension is negative or above 2^63 - 1, and making a tensor with a larger one is an error, also
  an empty tensor (decision 300).
- **A size with arithmetic,** such as `4 * D + 1`, is computed in `i64` in its printed order,
  products before sums, with `jo` after every step. If a name in it isn't bound yet, it says
  nothing. If a step overflows, or a constant in it is past `i64`, no dimension has that size, and
  the comparison fails (decision 300). Every step counts, not only the result.
- **Type and rank variables,** where a `check` or an item needs them: one hidden home with the
  address of a node, 0 until bound.
- **Matching the arguments** happens at the function's entry, only for parameters whose types name
  such a variable or a size. An error there has the caller's place.

Code for one closed type can be added later as an optimization. The IR has generic bodies only, so
the backend would copy them itself.

### At Windows' boundary

Only the stubs in `runtime/raw.s` call Windows. A stub has the same prologue, loads its first four
words into `rcx`, `rdx`, `r8` and `r9`, puts any others at `[rsp + 32]` and up, leaves the 32 bytes
below them for the callee, and calls through the import slot:

```asm
rt.raw.write_file:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the file's handle
  mov rdx, qword ptr [rbp + 24]        # the address of the bytes
  mov r8, qword ptr [rbp + 32]         # how many, below 2^32
  lea r9, [rbp - 16]                   # where Windows puts how many it wrote
  mov qword ptr [rsp + 32], 0          # the fifth argument
  call qword ptr [rip + __imp_WriteFile]
  test eax, eax                        # a BOOL has 32 bits
  je .L1
  mov eax, dword ptr [rbp - 16]        # how many bytes were written, also if fewer than asked
.L2:
  lea rsp, [rbp]
  pop rbp
  ret
.L1:
  call qword ptr [rip + __imp_GetLastError]
  mov eax, eax
  not rax                              # -1 less the error code
  jmp .L2
```

**The number of bytes comes back,** because Windows can report success and have written fewer. A
failure comes back as -1 less Windows' error code, so one word says everything, and nothing has to
ask for the error later. `rt.raw.write_console` and `rt.raw.read_file` answer in the same way. Run:
13 bytes of text gave 13; a closed pipe -233, for error 232; a handle that isn't one -7, for error
6. **A full pipe that doesn't wait gave 0, with success.** A part of the bytes wasn't seen on this
machine, also not with pipes of 4,096 and 65,536 bytes and requests of 1,000 to 150,000.

**Windows never calls Efe code,** except `_start`, which never returns. There are no callbacks, no
window procedures and no exception handlers. That is why nothing saves `rbx`, `rsi`, `rdi`, `r12` to
`r15` or `xmm6` to `xmm15`, which Microsoft's convention asks of a function that Windows calls. A
callback would need a stub that saves them.

### Unwind tables

Each function has one entry of 12 bytes in `.pdata` and shares one record of 8 bytes in `.xdata`:

```asm
.section .pdata,"dr"
.p2align 2
pdata.0:
  .rva fn.total
  .rva end.0
  .rva unwind.0

.section .xdata,"dr"
.p2align 2
unwind.0:
  .byte 0x01, 0x04, 0x02, 0x05, 0x04, 0x03, 0x01, 0x50
```

| Bytes | Meaning |
|---|---|
| `01` | Version 1, no flags |
| `04` | The prologue is 4 bytes: `55` and `48 89 E5` |
| `02` | Two codes follow |
| `05` | The frame register is `rbp`, at offset 0 |
| `04 03` | After 4 bytes: `rbp` was set |
| `01 50` | After 1 byte: `rbp` was pushed |

- **One record serves every frame size,** because the prologue ends with `mov rbp, rsp`. The
  `sub rsp, N` after it, and the stack probes of section 8, belong to the body for Windows, which
  finds the caller from `rbp`.
- The epilogue is `lea rsp, [rbp]`, `pop rbp`, `ret`, one of the two forms that Microsoft documents.
  Windows found the right caller from every instruction of three functions, in the probes and in the
  epilogue too, 471 single steps (run by the independent checker). At any instruction in it, `rbp`
  or the recognized epilogue gives the right caller.
- Every function in the text has this prologue, `_start` and the stubs too. The second net allows no
  other (section 6), so one record is enough.
- The entries are in address order because they are printed with their functions. `end.<n>` is the
  label after a function's last instruction, before the padding.

`dumpbin /unwindinfo` reads the record as above (run). From a function 1,000 calls deep, Windows'
own `RtlCaptureStackBackTrace` returned 62 frames, the most it was asked for (run).

## 8. The stack

### How much

The limits make the stack's need a number that the backend knows:

The need is **`F` + `P` + `D` + 2^20** bytes:

| | |
|---|---|
| `F` | The frames of `_start` and of `main`, once, also if `main` is on a cycle. Before `main` runs, the initializer of a global stands in its place, and the largest need counts |
| `P` | The smaller of two bounds. The simple one is 1,001 × the largest frame of a function that is called, **`main` included if anything calls it.** The other is 1,001 × the largest frame on a cycle, plus the heaviest path of the walk below, where a function outside of cycles weighs its frame, and `main` nothing |
| `D` | The deepest path in the runtime |
| 2^20 | 1 MiB for Windows |

**The walk over the call graph,** here and for blocks (section 9). The graph has the functions that
the program reaches. Functions that can call each other, or themselves, form a cycle. **In the walk
each whole cycle is one node of weight 0,** and the walk looks for the heaviest path from `main`:
before, through and behind the cycles. So a function that a recursion calls in its base case counts
too. The cycles are paid for apart. **The path may stop at any function it reaches, also one that
calls others, and that last function adds its deepest block.** (Blocks matter in section 9 only. For
the stack, going on never makes a path lighter.)

- **Why it is enough:** a function outside of cycles is open at most once at a time, so the open
  ones lie on one path. All other open functions are on a cycle, and at most 1,000 calls and the
  refused one are open.
- **Checked** against the exact maximum over all chains of up to 12 calls, in 60,000 random call
  graphs of up to 7 functions: never too low (run). The plan's author made a model of their own,
  with the same result.
- **A `main` that is called again counts for `P` too.** A program may call `main`, directly or
  through another function, up to 1,000 calls (run). If `main` counted only once, the need would be
  too low in 5,857 of the 60,000. A `main` with 9,000 computed values that calls itself needs 72 MB,
  and must be refused. Such a program is a test.

A frame here is `N` + 16, with the pushed `rbp` and the return address. It is 1,001 and not 1,000,
because the call that is refused has its whole frame on the stack already: the check stands behind
`sub rsp` and the probes. The runtime's functions aren't counted by the limit, so its call graph
must have no cycle, which the backend checks, and its deepest path is a sum.

**Calls of `rt.fail.internal` are left out of that check.** Every function of the runtime with a
check of its own calls it, and it prints with such functions. Section 9 says how a second one ends.
So `D` is the deepest path without calls of it, plus twice the deepest path that starts with it:
once for its report, and once for a check that fails meanwhile.

- The executable reserves 64 MiB and commits 4 KiB. If the need is larger, the backend refuses the
  program and names the function (P7). That allows an `N` of 65,968 bytes, about 8,200 homes, and
  leaves 10,304 bytes for `_start`, `main` and the runtime.
- The IR reader's largest frame is 646 words, 5,184 bytes with the rest. 1,001 of them are 5.2 MB
  (measured on its IR).

The seed has one more error, `out of stack: the active calls and blocks need more than …`, for its
own stack. Native programs never print it. The refusal at compile time takes its place.

### Stack probes

Windows commits the stack as it is used. Below the committed part is a guard area, and touching it
commits more. An access that jumps **over** the guard area is an access violation, exit status
`0xc0000005`, without a message. So no code may touch a page unless the one above it was touched.

**When a function needs probes.** On entry, the lowest address touched so far is the return address,
at the old `rsp`. Then:

| Bytes below the return address | What |
|---|---|
| 8 | `push rbp`, touched at once: `[rbp]` |
| `N` | Homes and the arguments of the calls this function makes |
| 8 | The return address of the first call, at `rsp - 8` |

The next access after `[rbp]` can be the last of these, `N` + 8 bytes lower. The arguments *of* this
function are in the caller's frame, and its `N` counts them. Two accesses at most 4,096 bytes apart
never skip a page. So a function is safe without probes if `N` + 8 ≤ 4,096, and since `N` is a
multiple of 16:

> **A function with `N` ≥ 4,096 has probes. One with `N` ≤ 4,080 needs none.**

**Where, and what.** In the prologue, after `mov rbp, rsp` and before `sub rsp, N`: one store for
each whole page, from the top down.

```asm
fn.wide:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  mov dword ptr [rbp - 8192], eax
  sub rsp, 10016
```

The value stored doesn't matter. After the last store, at most 4,080 + 8 bytes are left. From nine
whole pages on, so from an `N` of 36,864, it is a loop, which may use `rax` and `rcx`, since arguments
are on the stack:

```asm
  mov rbp, rsp
  mov rcx, rbp
  lea rax, [rbp - 65536]
.L1:
  sub rcx, 4096
  mov dword ptr [rcx], eax             # plain
  cmp rcx, rax
  jne .L1
  sub rsp, 65968
```

- **The unwind record stays the same,** since the prologue it describes has already ended.
- The stores come **before** `sub rsp`, as in Microsoft's own `__chkstk`. Anything that used the
  thread's stack in between would start at `rsp`, right below touched memory.
- **The runtime's Efe code** is compiled the same way. **Its assembly** has no frame above 4,080
  bytes: large buffers are in `.bss`, and a test reads every `sub rsp` in `raw.s`.
- **Calls into Windows** follow the same rule: the stub's `N` holds the 32 bytes and the other
  arguments, and the return address is touched by the call. Windows' own functions probe their
  frames themselves. They need the stack to be reserved, which the 1 MiB is for (assumed to be
  enough).

**What a test must look like.** The guard area is documented as one page, but on this machine it was
three, 12,288 bytes (run, `VirtualQuery`). So without probes, 901 calls with frames of up to 12,400
bytes passed, and with 12,416 crashed. **A test with a frame of 5,000 bytes proves nothing.** The
test uses the largest frame, 65,968 bytes, at 900 calls, and must crash when the probes are taken
out. With probes, frames of 4,096, 10,016, 36,864 and 65,984 bytes all passed. **It doesn't notice a
loop that ends one or two pages too early** (run), because of the three pages. So the text of this
test goes through the scan of section 6, which does.

## 9. Errors and limits

### A check that fails

An op that can fail tests, and jumps to a cold block at the end of its function. The block stores
the place, passes the values for the message, and calls a function that never returns:

```asm
fn.at:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  mov rax, qword ptr [rbp + 16]        # %0 = index %xs[%i]
  mov rcx, qword ptr [rbp + 24]
  cmp rcx, qword ptr [rax + 16]        # without sign, so -1 is out of range too
  jae .L11
  mov rax, qword ptr [rax + rcx*8 + 32]
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp + 16]        # %xs is dead: drop it
  cmp dword ptr [rax], 0               # count
  jle .L10
  sub dword ptr [rax], 1               # count
  jne .L10
  mov qword ptr [rsp], rax
  call rt.free.object                  # count
.L10:
  mov rax, qword ptr [rbp - 16]        # return %0
  lea rsp, [rbp]
  pop rbp
  ret
.L11:
  mov dword ptr [rbp - 4], 7           # place 7 is ex.efe:30:5
  mov qword ptr [rsp], rcx
  mov rax, qword ptr [rax + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.list_index
  int3
```

For `at([10, 20], 2)` this printed what the interpreter prints, byte for byte, with exit status 3
(run):

```text
runtime error: index 2 is out of range for a list of length 2
  --> ex.efe:30:5
   |
30 |     xs[i]
   |     ^^^^^
   = note: called from ex.efe:47:11
```

### Places

**Every op that calls anything stores its place first,** and one that fails inline stores it in the
cold block. So when an error is reported, each open frame has the place of its running op in
`[rbp - 4]` (P5). The report follows the chain of `rbp` up to `_start`:

- A frame with place 0 is skipped. Runtime functions store 0 on entry and never anything else, so an
  error inside `rt.list.push` is reported at the `push`.
- The first place that isn't 0 is the error's. The next ten are `called from` notes, and the rest
  are counted: `and 990 more calls`, or `and 1 more call`.

An op that can't fail doesn't store a place, so a frame may hold an old one. That is harmless,
because no report can start or pass there without a newer store.

| Table, in `.rdata` | One entry |
|---|---|
| `places.0`, 12 bytes for each place, numbered from 1 | +0 the line's number in the next table, +4 column, +8 how many carets |
| `lines.0`, 16 bytes for each source line that an error can name | +0 offset in the text, +4 length in bytes, +8 line number, +12 file |
| `files.0`, 8 bytes each | The address of the path, as below, or of `std/prelude.efe` |
| `text.0` | The source lines, one after another |

**Paths are those that the seed shows on Windows,** byte for byte. The entry file is shown as the
user typed it. A module is shown as the entry's folder, then the parts of its name, with `\` before
each (run, 15 spellings):

| Entry, as typed | The module `geo.shapes` |
|---|---|
| `mod/main.efe`, `mod//main.efe`, `mod/./main.efe` | `mod\geo\shapes.efe` |
| `main.efe`, `./main.efe` | `.\geo\shapes.efe` |
| `../mod/main.efe` | `../mod\geo\shapes.efe` |
| `C:/x/mod/main.efe` | `C:/x/mod\geo\shapes.efe` |

The folder is what stands before the last separator, without separators and single dots at its end,
or `.` if nothing is left. Two cases are different:

- **A drive without a separator:** `C:main.efe` gives `C:geo\shapes.efe`. The folder is `C:`, and no
  `\` follows it (run).
- **A file in a root** keeps the root's separator as it was typed: `C:/main.efe` gives
  `C:/geo\shapes.efe`, and `/main.efe` gives `/geo\shapes.efe`. This is read, not run, from what the
  seed calls (`Path::parent` and `PathBuf::push`), since a test would need a file in the root.

The driver makes the same path on every system, because the program runs on Windows.

For the IR reader that is 2,748 places, 33 KB, and 1,633 lines, 26 KB with 81 KB of text (counted on
its IR). The executable contains those source lines, which the owner accepted with D8.

### The text

The seed builds messages in 232 places (counted), and the runtime repeats them. Two things need
care:

- **Exact values.** `9223372036854775807 * 3` as `i64` prints
  `` `*` overflows `i64`: 27670116110564327421 is outside … ``. So the first increment already needs
  the full product of two words, and the decimal text of 128 bits. Both are plain Efe on 32-bit
  parts, and run in the interpreter's tests too. A product past `i128` has another message,
  `` `18446744073709551615 * 18446744073709551615` overflows `u64`, which holds … `` (run).
- **Windows' own errors** for files come from Rust's library in the seed, such as `(os error 2)`.
  The native text uses `FormatMessageW` and is compared for the usual cases.

**A failed check inside the runtime itself** is an internal error with the runtime's own file and
line, and then the program's place as usual. The cold block passes the number of its place to
`rt.fail.internal` as an argument, and doesn't store it. So the frame keeps its 0. Its first line is
`runtime error: internal error in the native runtime, at runtime/output.efe:12`, and the status is
3.

**It can also happen in the middle of an ordinary report.** Then the second `runtime error:` starts on
a new line: the unfinished line of the first report is ended before it. If the first report stood at
the start of a line, no empty line comes between them (the owner, 2026-12-25).

`rt.fail.internal` prints with functions that can fail a check themselves. So it first sets a flag,
at +40 of the runtime's variables. If the flag is set already, it writes one constant text to stderr
with `raw.write_file`, past the buffer, and ends the program with status 3:
`internal error in the native runtime, while reporting another`. Nothing on that way can fail a
check. Without a text, nobody would know why the program ended.

### Limits

**Calls.** A function adds 1 to a counter on entry, and takes it off before it returns. `main`,
called by `_start`, isn't counted, so the counter starts at -1 for it. **Each global's initializer
is a function too,** and `_start` calls it in the same way. So a function that an initializer calls
has the same 1,000 calls as one that `main` calls, as in the seed: `down(999)` works in both, and
`down(1000)` in neither (run). The check comes before anything else, as in the seed: before the
arguments are matched.

```asm
fn.down:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L1
```

The callee's place is still 0, so the report skips its frame and names the call. With `down(999)`
and `down(1000)` the output, the error, its ten notes and `and 990 more calls` were those of the
interpreter, byte for byte (run).

**Blocks.** A block is a region of an `if`, a `match` arm, a loop's condition or body, or the right
side of `and_then` or `or_else`. How deep a block is *inside its function* is known when compiling.
So the counter `rt.raw.blocks` holds only the blocks of the functions further out:

- A call that is `d` blocks deep adds `d` before and takes it off after. For `d` = 0 nothing is
  printed.
- Entering a block at depth `d` compares the counter with 5,000 - `d`, and stops if it is larger.

**What opens a block:** an `if` without an `else` opens one either way, since the IR has both regions.
So does the condition of a `while` that is false at once, and `&&` or `||` whose left side already
decides, since they are an `if` in the IR. One comparison before the op is enough for `if`, `match` and
`while`, because all their regions are equally deep. **A `for` compares before its first step only,**
after the checks of its range ([section 7](#loops-over-a-range)), so one without a step opens none. A
plain block `{ … }` is no region and opens none.

The error stands at the op, and `rt.fail.blocks()` reports it:
`too deeply nested: more than 5000 blocks are open at once in the active calls`, with the hint
`a recursion this deep usually never ends; check its base case`. A call that breaks both limits reports
the calls, because their check comes first. All of this was run at exactly 5,000 open blocks.

**A `get_or` that moves** (F14). `m[k] = push(get_or(m, k, []), v)` reads the map's value in place,
and `get_or` is never called. It still counts as one call and one block, the arm of the `match` in
`get_or`, against both limits. Before the read, `d` blocks deep, the backend prints two comparisons:

- `rt.raw.calls` with 999: the call would be one too many if it is larger;
- `rt.raw.blocks` with 5,000 - `d` - 1: so would the block.

If either is, the code jumps to a cold block that makes the **ordinary call** of `fn.std.get_or`.
That call reaches its own check and reports the error, with the same text, place and notes. So
nothing about the error is written twice. The seed counts both too, in the same order (decision 303,
read).

**The read takes the default, as the call would. It borrows the key and the map:** the variable stays full, and a key that
nothing reads later is dropped after the read (run in the model: one object is left otherwise). If the key exists, it drops the default, and
otherwise the default is what it gives. `[]` is static, but in `m[k] = push(get_or(m, k, one(v)), v)`
every pass would leave a list behind (run in the model).

**When none of it is printed.** Without a cycle in the call graph, the deepest chain is known. (A
`get_or` that moves is a call in this graph too.) If it is below 1,000, calls aren't counted.

**Blocks aren't counted if the smaller of two bounds is at most 5,000:** `1,000 · c + B` and
`1,000 · m + b`.

| | |
|---|---|
| `c` | The depth of the deepest call **that stays on its cycle:** caller and callee are on the same one. 0 without a cycle |
| `B` | The heaviest path of the walk in section 8. **Every call on it that doesn't stay on a cycle weighs its depth:** the calls of functions outside of cycles, before and behind a recursion, and those that leave a cycle. The path may stop at any function it reaches, also one that calls others, and that last function adds its deepest block. If it is on a cycle, the deepest block of the whole cycle counts |
| `m`, `b` | The depth of the deepest call, and of the deepest block, of any function |

- **Why it is enough:** an open call keeps the blocks around it open, and at most 1,000 calls are
  open. All calls that don't stay on a cycle lie on one path, and each of them is open once. The
  blocks of the running function come last. Checked as in section 8: never too low, and without a
  cycle the first bound is exact (run). A separate run found the same in 527,000 graphs, and the
  independent checker in 6,000 graphs and 200 programs. The new `c` needs the new `B`: with a weight
  of 0 for the calls that leave a cycle, 1,337 of my 60,000 were too low.
- **An example that needs the path behind the cycle:** `f(990)`, whose own call is 4 deep, and whose
  base case leads through six functions with their calls 200 deep. The seed stops it (run
  separately). Here `c` is 4 and `B` is 1,200, so the first bound is 5,200.
- **An example that needs a path that stops early:** 24 functions with their calls 200 deep, then a
  last one that calls `small()` at depth 0 and has 201 nested blocks without a call. The seed stops
  it, and with 200 it runs (run separately). `B` is 5,001 and 5,000. A path that stopped
  only where nothing is called would end in `small`, and give 4,800. That reading is too low in
  4,873 of my 60,000 graphs. Both programs are tests of increment 1.
- **An example that passes:** a function that calls itself 1 block deep, and a helper 5 blocks deep.
  `c` is 1 and `B` is 5 or a little more. If `c` counted every call in the function, the program
  would have the counter without need, since the helper is open only once.

Counting and storing the place cost 1.5 to 1.8 ns a call (measured, indicative).

### Exit status

| Status | When |
|---|---|
| 0 | `main` returned, also with `Result.Ok` |
| 2 | stdout can't be written (section 11). Or the program can't start: no AVX2, or arguments for a `main` without a parameter (``error: `main` takes no program arguments``) |
| 3 | A runtime error |
| 4 | `main` returned `Result.Err`. Its value is on stderr. |

If stdout is closed early, as by `| head`, the program ends quietly with status 0, as in the seed
(run).

## 10. Numbers

### Integers

Every op computes the exact result first, and then compares it with the type of the result. Which
types stand on the two sides decides how the exact result is found:

| The two sides | The exact result |
|---|---|
| Both of at most 32 bits, also two different types | One word always holds it. A product of two `u32` is read without sign. |
| Both `i64`, or two weak integers of code 17 | One word, unless `jo` |
| Both `u64` | One word, unless `jb` after `add` and `sub`, or `jo` after `mul` |
| **Any other pair with a 64-bit type in it,** or a weak integer of code 18 | Two words, as below |

The last row isn't rare. A typed scalar beside a tensor of another integer type isn't converted
first, so `[2]` in `i8` times `9223372036854775807_i64` is 18446744073709551614, an error (run). In
one word it would be -2, which fits `i8`.

**Then the range.** For one word:

| Type | Does the word fit? |
|---|---|
| `i64` `u64` | Yes |
| `i8` `i16` `i32` | `movsx` or `movsxd` from the narrow part, `cmp`, `jne` |
| `u8` `u16` | `cmp` with the largest value without sign, `ja` |
| `u32` | `mov ecx, eax`, `cmp rcx, rax`, `jne` |
| `i4` | `cmp` with -8 and with 7 |

- **`neg`, `abs` and `/` need this check too.** `-a` with `a` = -128 in `i8` is 128, which 64 bits
  hold and `i8` doesn't. The same goes for `abs(a)` and `a / -1_i8` (run). For `i64`, `neg` sets the
  overflow flag. `abs` is `neg` for a negative number and nothing for the others. `neg` of a
  typed unsigned value is an error for any but 0. A weak one has [rules of its own](#integers).
- **Two words** are a number with 128 bits. Each side is widened by its own sign. `add` with `adc`,
  or `sub` with `sbb`, gives the exact result. A product multiplies the sizes without their signs,
  with `mul`, and puts the sign back. `/` and `%` divide the sizes without their signs, with `div`:
  a quotient is negative if the signs differ, and a remainder has the sign of the left side. So
  `[18446744073709551615]` in `u64`, `% -10_i64`, is `[5]` (run). `&`, `|` and `^` work on each
  word. Then the two words are compared with the range.
- **`&`, `|` and `^` stay in range** only if both sides have the same type. `[-1]` in `i8`,
  `& 255_u64`, is an error with the number 255 (run).
- **A comparison** of a signed and an unsigned side looks at the sign first: `-1` is below every
  `u64`.
- **Division:** a divisor of 0 is an error. `idiv` traps when the smallest `i64` is divided by -1,
  so -1 goes another way: `neg` and `jo` for `/`, and 0 for `%`, which is what the seed gives (run).
- **`!`** is `not` for a signed type, and `xor` with the largest value for an unsigned one.
- **Shifts:** one unsigned `cmp` of the count with the width covers negative counts too. `shl` keeps
  the low bits. The result has the type of the left side.
- **`pow`** multiplies the size of the left side step by step, as many times as the exponent says, and
  the sign follows from both sides. It compares only the final result with the type, because the
  message prints it: `10 ** 19` as `i64` says that 10000000000000000000 is outside. One word is enough
  for a result that fits. Only for the message is the power computed again in two words. If it needs more
  than a signed 128-bit number, so if it is 2^127 or more, or below -2^127, the error is the other form,
  `` `10 ** 40` overflows `i64`, which holds … `` (run). The numbers 0, 1 and -1, whose powers
  repeat, are answered at once. Any other size at least doubles with each step, so 128 steps are
  the most, however large the exponent is.

**Weak integers** have a range of their own, from increment 2 on, since `let a = 10;` makes a number
that stays weak until a use gives it a type:

| Op | The result |
|---|---|
| `+` `-` `*` `/` `%` `**` `&` `\|` `^` with two weak sides, `neg` and `abs` | Code 17 if it fits `i64`, else code 18 if it fits `u64`, else an error. It names `u64` if the number is above 0, and `i64` if it is below. A product past 2^127 - 1 names `i64` with its range, though it is above 0 (run) |
| `!` `<<` `>>` | Computed in the type of the operand, or of the left side: `i64` for code 17, `u64` for code 18. The code of the result comes from its value again |

**The value alone decides the code** (decision 313). Code 18 stands for a number above 2^63 - 1, and
for nothing else, whatever it was computed from. The compiler folds constants by the same rule. A
number that takes a type where it stands, as in `let x: i64 = -9223372036854775808;`, is a typed
`const` in the IR (run), and isn't meant here.

| With `a` = 2^63 - 1, `b` = 2^63, `m` = -2^63 | Result (run) |
|---|---|
| `a + 1`, `a * 2 + 1`, `0 - m`, `m / -1`, `10 ** 19`, `-m`, `abs(m)` | Fine, with code 18 |
| `0 - b`, `-b`, `b - b`, `b & 5` | Fine, with code 17 |
| `a * 2 + 2` | An error that names `u64` |
| `-1 ^ b`, `-(b + 1)` | An error that names `i64`: -9223372036854775809 |
| `1 << 63`, `b << 1`, `!1`, `!b` | -2^63, 0, -2, 2^63 - 1, all with code 17 |
| `!((a + 1) >> 60)` | -9. The 8 before it has code 17, although it came from one of code 18 |

**On tensors, in two rounds.** An elementwise op computes the exact result of *every* element first.
Four errors stop at their element: a division by zero, a negative power, a power past 128 bits, and
a product past 2^127 - 1. The last needs two numbers above `i64`, so `u64` or weak ones. `mul` shows
it by the top bit of `rdx`, and the message is the other one,
`` `A * B` overflows `u64`, which holds … ``. Only then is the first result that doesn't fit an
error. So `[-128, 1] / [-1, 0]` in `i8` reports `1 / 0`, and not the 128 before it, and
`[2^63, 2^64 - 1] .* [2, 2^64 - 1]` in `u64` reports its second product, not its first (run). A loop
therefore remembers the first element that doesn't fit, goes on to the end, and stops at once only
for those four. `neg`, `abs` and `!` have no such error, and on typed elements they can stop at the first.
A weak `neg` goes on to the end, since its error may name two elements ([section 4](#4-values)).

### Floats

- They compute in SSE registers, `f32` in `ss` instructions and `f64` in `sd`. The narrow types
  widen to `f32`, compute, and round once. The IR rounds every operation, so `a * b + c` stays a
  multiplication and an addition (D5).
- **No bit is lost by moving.** Homes, fields and items move floats as integers or with `movss` and
  `movsd`, which keep every NaN pattern. `convert` to the type a value has already prints nothing.
- `lt` and `le` compare with the operands swapped (`ucomisd` and `seta`, `setae`), so a NaN gives
  `false`. `eq` needs a second condition: `sete` and `setae`. `ne` has `setne` or `setb`.
- `neg` and `abs` change the sign bit in an integer register.
- A float becomes an integer after a range check in `f64`, with `cvttsd2si`. A `u64` of 2^63 or more
  has its own way. **The error,** which copies the interpreter's text: the number without its fraction is
  compared with the limits as `f64`s. The upper limits of `i64` and `u64` become 2^63 and 2^64 there. So
  exactly these two numbers fail one step later, and the error shows them without a point:
  `` can't convert 9223372036854775808 to `i64`, which holds … ``. Every other number is shown as an
  `f64`, as in `` can't convert 2147483648.0 to `i32`, which holds … ``. A NaN has a text of its own:
  `` can't convert NaN to `i32` `` (run).
- **Every conversion to a float rounds once** (F4):

  | From | To | How |
  |---|---|---|
  | `f64` | `f16` `bf16` `f8e4m3` `f8e5m2` | From its bits, with integers, as the seed's `round.rs` does. **Never through `f32`:** `f16(1.0004882812509095_f64)` has the bits 15361, and 15360 through `f32` (run) |
  | `f32` | the same | The same way, since it is an `f64` too. For whole tensors, K6 and K7 of section 12 |
  | An integer | `f32` `f64` | `cvtsi2ss` or `cvtsi2sd` from the 64-bit register. A `u64` of 2^63 or more is halved first, with the last bit set if a 1 was cut off, then converted and doubled |
  | An integer | `f16` `bf16` `f8e4m3` `f8e5m2` | It is cut to its 53 leading bits, with the last one set if anything but zeros was cut off. That is an `f64`, which is then rounded as above. The nearest `f64` would be wrong: it can land exactly halfway (decision 299) |

- **A scalar of another float type** beside a tensor is converted before an arithmetic op, to the
  type the op computes in: `f32`, or `f64` for an `f64` tensor. That holds for `maximum` and
  `minimum` as for `add` (F15). A weak scalar first takes the tensor's own type. **A comparison
  converts nothing** but a weak scalar, and is exact, in `f64`: `[0.1]` in `f32`, `== 0.1_f64`, is
  `[false]` (run).
- **Constants are printed as bits, rounded once by the parser of their own type:**
  `to_bits(parse_bf16(digits))` for a `bf16`, `to_bits(parse_f64(digits))` for an `f64` and for a
  weak `{float}`. A whole number with a float type, `const 1 : f32`, goes the same way. Efe has a
  parser for each of the six float types, and `to_bits` takes them all. **No type may borrow the
  parser of another:** the digits can lie so close to a halfway point that `f32` or `f64` lands on
  it, and the second rounding goes the wrong way. The table below has the tests.
- **A constant whose type is an element-type variable,** `const 0.1 : E`, has no type before the
  function runs. So the backend prints one word for each type that the bound of `E` allows, each
  from its own parser, and the code of `E` picks one. Where the type can't hold the constant, a mark
  stands instead, and the op reports, for example,
  ``the literal 70000.0 doesn't fit `f16`, whose largest finite value is 65504`` (run). This comes
  with increment 8.
- **A weak constant can round twice, on purpose.** `{float}` is the nearest `f64`, and `adapt`
  rounds that to the type it meets. The IR text asks for it.
- `exp`, `log`, `sin`, `cos`, `tanh` and float `pow` are the project's own functions, written in
  Efe. The interpreter uses the same ones, so their results are the same bits everywhere, with
  one fixed NaN pattern for each type. **All of them come with increment 8, `**` on floats too.** Both
  the functions and the interpreter's switch to them are done (rows 15 and 16 of
  [the order](compiler.md#the-order-of-the-pull-requests)). Until then the backend refuses `**` on
  floats, with its place: `4117.0_f32 ** 2.0` is halfway between two `f32`s, and the interpreter printed
  16949690.0 on Windows before row 16 (run), where the project's function gives 16949688.0.
- **NaN:** those functions return one fixed pattern for each type, and **`convert` keeps it fixed,**
  so `f16(exp(x))` has the same bits everywhere too (run: in the seed, and with `vcvtps2ph`,
  `cvtsd2ss` and the listing for `bf16` in section 12):

  | `f64` | `f32` | `f16` | `bf16` | `f8e4m3` | `f8e5m2` |
  |---|---|---|---|---|---|
  | `7ff8000000000000` | `7fc00000` | `7e00` | `7fc0` | `7f` | `7e` |

  For that, a conversion to a narrow type gives a quiet NaN and keeps the sign, as `round.rs` does.
  (`vcvtps2ph` also keeps other bits of a NaN that isn't the fixed one: `7fffffff` becomes `7fff`,
  and `7e00` in the seed.) Any other op may give any NaN: the processor's own from `0.0 / 0.0` has
  the sign bit set. Comparisons of native and interpreted results treat all NaNs as equal, unless
  both come from those functions.
- **The least numbers are never replaced by 0.** The control register MXCSR has two bits that would
  do it, "flush to zero" and "denormals are zeros". Microsoft's calling convention says that both
  are off when a program starts, with rounding to nearest, and that a function that changes them
  must set them back (read; run: a program without C's runtime starts with `1f80`). So Windows
  guarantees it, and `_start` sets nothing. Nothing here can change it, and that rests on two
  checks. Every instruction that neither section 6 of the contract nor the table "AVX2 and F16C"
  names is an error of the assembler, such as `ldmxcsr` (run separately), `vldmxcsr`,
  `fxrstor` and `xrstor`. And bytes in `.text`, which could spell one, are errors as well, for the
  assembler and for the scan of section 6. A test keeps it so: 2^-149 as an `f32` stays 2^-149 when
  it is multiplied by 1.0 and is 2^-148 when it is added to itself, and 2^-126 halved is 2^-127, in
  `ss` and in `ps` instructions.

**Constants beside a halfway point.** The digits lie just above 1 + 1/2 step, or just below 1 + 3/2
steps, of each type. The bits are what `to_bits` prints, and the next two columns are what another
parser on the way would give:

| Type | Digits | Bits | Through `f32` | Through `f64` | Increment |
|---|---|---|---|---|---|
| `f32` | `1.000000059604644775390625000001` | 1065353217 | right | 1065353216 | 2 |
| `f32` | `1.000000178813934326171874999999` | 1065353217 | right | 1065353218 | 2 |
| `f64` | `1.00000000000000011102230246251565404236316680908203125001` | 4607182418800017409 | 4607182418800017408 | right | 2 |
| `f64` | `1.00000000000000033306690738754696212708950042724609374999` | 4607182418800017409 | 4607182418800017408 | right | 2 |
| `f16` | `1.000488281250000000000000000001` | 15361 | 15360 | 15360 | 8 |
| `f16` | `1.001464843749999999999999999999` | 15361 | 15362 | 15362 | 8 |
| `bf16` | `1.003906250000000000000000000001` | 16257 | 16256 | 16256 | 8 |
| `bf16` | `1.011718749999999999999999999999` | 16257 | 16258 | 16258 | 8 |
| `f8e4m3` | `1.062500000000000000000000000001` | 57 | 56 | 56 | 8 |
| `f8e4m3` | `1.187499999999999999999999999999` | 57 | 58 | 58 | 8 |
| `f8e5m2` | `1.125000000000000000000000000001` | 61 | 60 | 60 | 8 |
| `f8e5m2` | `1.374999999999999999999999999999` | 61 | 62 | 62 | 8 |

Each is tested as a constant, in the increment above, and as the text given to `parse`, in increment
3 (section 12). In the seed both give these bits (run, with 18 more: exact halfway points, the
largest and the smallest numbers).

The other way round, `print` looks for the shortest digits that read back as the same number. For a
narrow type the seed reads each candidate through an `f64`. The runtime can use its own parser
there: both find the same text for all 64,631 positive numbers of the four narrow types (worked
out).

**How a number prints.** `print` shows a weak number in the type it would have alone: a weak integer by
its value, and a weak float as an `f32`, or as an `f64` if rounding it to `f32` would give infinity. So
`0.1 + 0.2` prints `0.3`, `1.0 / 3.0` prints `0.33333334`, and `1e39` prints `1e39`. A number too small
for `f32` prints as `0.0`, as `1e-46` does. **In an error, every float is shown as an `f64`:**
`i32(x)` for an `f32` of 3e10 names 30000001024.0 (all run).

**The text of a float** has the fewest digits that read back as the same number, and of those the
nearest ones, a tie going up. From 1e-4 up to, but not including, 1e16 it is written plainly, with at
least one digit after the point: `0.0001`, `1000000000000000.0`. Any other number has one digit before
the point and an exponent: `1e-5`, `1.234e-5`, `1e16`. The others are `0.0`, `-0.0`, `inf`, `-inf` and
`NaN`, which has no sign (run). [Section 11](#what-is-written-in-what) says how the digits are found.

**`round`, `floor` and `ceil` without SSE4.1.** `roundss` and `roundsd` don't exist in SSE2, so
programs without tensors use this, in Efe:

```efe
fn near(x: f64) -> f64 {
    let bits = to_bits(x);
    let sign = bits & 0x8000000000000000;
    let a = f64_from_bits(bits ^ sign);
    if !(a < 4503599627370496.0) { return x; }
    f64_from_bits(to_bits(a + 4503599627370496.0 - 4503599627370496.0) | sign)
}
```

- Below 2^52, adding 2^52 leaves no bits after the point, and the processor's own rounding, to
  nearest with ties to even, decides. Subtracting it again is exact. From 2^52 on, every number is
  whole already, and a NaN fails the comparison and is returned.
- `floor` is `near`, less 1 if that is above `x`. `ceil` is `near`, plus 1 if that is below, and
  takes the sign of `x` at the end, so `ceil(-0.5)` is `-0.0`. An `f32` goes through `f64`, which has every `f32`, so there is one
  version of each function.
- Run: for `f32`, all 4,278,190,082 numbers gave the bits of Rust's functions, in a Rust copy. For
  `f64`, the Efe code gave those of the interpreter's built-ins on 60,000 random and 14 special
  values.

### Exact integer sums

`sum` and `@` on integers are exact in the seed, and only the final result has to fit the type.
`sum([9223372036854775807, 1, -5])` is 9223372036854775803. So native code can't stop when a
partial sum leaves 64 bits.

> **Out of date for `@` and `unembed` on `i64`, `u64` and weak integers** (decision 315, after the
> review). The seed used to stop where a partial sum passed 128 bits. The last two rows of the second
> table, the listing and its check follow that old rule. Now a partial sum may pass 128 bits, and only
> the result counts. With `lo` = -2^63 and `hi` = 2^63 - 1,
> `[lo, lo, hi, hi, 1, 1] @ [lo, lo, lo, lo, lo, lo]` is 0, and `[lo, lo] @ [lo, lo]` is an error that
> names 170141183460469231731687303715884105728 (run).
>
> **What increment 8 has to meet:** the exact sum for each element, and its exact number in the error. A
> third word is enough: a product is below 2^128 and a dimension at most 2^63 - 1, so every sum fits 192
> bits with a sign. The kernel, and the decimal text of such a number, are designed again before that
> increment. `sum`, and `@` on narrower types, stay as they are here: two words hold all of them.

**One word is enough** if no partial sum can leave `i64`: with terms of size at most `M`, for up to
(2^63 - 1) / `M` terms.

| Type | `sum`: terms allowed | `@`: products allowed in one element | Accumulator |
|---|---|---|---|
| `i4` `i8` `u8` | over 10^16 | over 10^14 | One word. No tensor has that many. |
| `i16` | 281,474,976,710,655 | 8,589,934,591 | One word for `sum`. For `@`, compared with `k` once before the loop. |
| `u16` | 140,739,635,871,744 | 2,147,549,185 | The same |
| `i32` | 4,294,967,295 | 1 | `sum`: one word up to that count, else two. `@`: two |
| `u32` | 2,147,483,648 | 0 | The same |
| `i64` `u64` | | | Two words |

**Two words** are a low and a high register, with the carry between them:

| Term | Its two words | Added with |
|---|---|---|
| `i64` in `sum`, `i32` product | `rax`, then `cqo` for `rdx` | `add low, rax`, `adc high, rdx` |
| `u64` in `sum`, `u32` product | The word, and 0 | `add low, rax`, `adc high, 0` |
| `i64` product (old rule) | `imul rdx`, one operand: `rdx:rax` is exact | `add low, rax`, `adc high, rdx`, `jo` |
| `u64` product (old rule) | `mul rdx`: `rdx:rax` is exact, without sign | `test rdx, rdx` and `js` first, then as above |

One element of an `i64` matrix product, by the old rule:

```asm
rt.raw.dot_i64:
  push rbp
  mov rbp, rsp
  mov rcx, qword ptr [rbp + 16]        # the row of the left side, 8 bytes a step
  mov rsi, qword ptr [rbp + 24]        # the column of the right side
  mov rdi, qword ptr [rbp + 32]        # bytes from one row of it to the next
  mov r8, qword ptr [rbp + 40]         # how many products
  xor r9, r9                           # the sum, low word
  xor r10, r10                         # and high word
.L1:
  test r8, r8
  je .L2
  mov rax, qword ptr [rcx]
  mov rdx, qword ptr [rsi]
  imul rdx                             # rdx:rax, the exact product
  add r9, rax
  adc r10, rdx
  jo .L3                               # past i128: the old rule, see above
  add rcx, 8
  add rsi, rdi
  sub r8, 1
  jmp .L1
.L2:
  mov rax, r9                          # it fits i64 if the high word is
  sar rax, 63                          # nothing but copies of the low word's sign
  cmp rax, r10
  jne .L3
  mov rax, r9
  xor rdx, rdx
  pop rbp
  ret
.L3:
  mov edx, 1
  pop rbp
  ret
```

- **At the end,** the sum fits `i64` if the high word only repeats the low word's sign. It fits
  `u64` if the high word is 0. The narrower types compare the low word with their range too.
- **Where the old rule stopped.** `jo` here, and `js` for `u64`, stop when a sum passes 2^127 - 1. For
  `i64` that takes two products of -2^63 × -2^63, and for `u64` a single product can do it. `i32` and
  `u32` products can't get there, and neither can any `sum`, which would need 2^64 terms.
- **The error is at the `sum` or `matmul` op,** with the place of the whole expression. Its number
  is the exact value of the first element, in row order, that doesn't fit. For weak integers it goes by
  the three cases of [section 4](#4-values). An element past 128 bits is no longer reported before the
  others (run).

Run, with the old rule: this loop, assembled, gave the exact answer or the right stop for 3,003 rows of
up to 6 products, 2,262 of which must stop. It returns 1 in `rdx` for both kinds of stop.

`mean`, `norm` and `softmax` refuse integers. `max`, `min` and `argmax` need no accumulator.

### The order of additions

F11 leaves the order in which `@` and the reductions add to the interpreter. **This section is that
order,** and the owner decides about it again in increment 8. **If it ever changes, the interpreter
and native code change in the same PR.** Floats aren't associative, so any other order changes bits:
in a test, eight partial sums instead of one changed 3,213 of 4,000 sums of 100 numbers.

**Which numbers.** With `axis`, a tensor splits into *outer* × *n* × *inner*: the sizes before the
axis multiplied, the axis, the sizes after it. Each result (o, i) reduces the `n` elements x₀ … xₙ₋₁
that lie `inner` apart. Without `axis`, outer and inner are 1 and `n` is all elements, row after
row.

**In which type.** `f64` in `f64`. Every other float type in `f32`: each element is widened first,
which is exact, and the result is rounded once to the element type.

| Op | Rule |
|---|---|
| `sum` | s = **x₀**. For k = 1 … n-1: s = s + xₖ. With n = 0, s = 0.0 |
| `mean` | The same s, then s / n, with `n` first converted to the type of s. With n = 0 that is 0.0 / 0, so NaN |
| `norm` | pₖ = xₖ × xₖ, rounded. s = **p₀**. For k = 1 … n-1: s = s + pₖ. Then √s. With n = 0, s = 0.0 |
| `softmax` | m = the largest xₖ, passing over NaN, from -∞. s = exp(x₀ - m), then s = s + exp(xₖ - m) in order, from k = 1. yₖ = exp(xₖ - m) / s. With n = 0 there are no results |
| `cross_entropy` | For each row p, in order: m and s as above, l = (m + log(s)) - x at the target. The total starts from the first l, and the others are added in order. Then total / rows, as `f32`. No rows or no classes is an error |
| `matmul`, `unembed` | Each element (i, j): s = **+0.0**. For k = 0, 1, …: p = a(i, k) × b(k, j), rounded; s = s + p |
| `max`, `min` | In order. A number replaces the one kept only if it is larger, or smaller for `min`. So the first of equal ones wins, which shows only for `0.0` and `-0.0`. A NaN anywhere gives NaN |
| `argmax` | The index of the first NaN, or else of the first of the largest |
| `sample` | In `f64`: weights exp((xₖ - m) / t), their sum in order, from the first one on, then running sums from +0.0 |
| `norm` of a layer | No op of its own: the IR has a `sum` of squares for each parameter, `add`s in declared order, and one `sqrt` |

- **Where a sum starts** (F12). `sum`, `mean` and `norm` start from their first term. Nothing gives
  `0.0`, or NaN for `mean`, for an empty tensor and along an empty `axis`. Before decision 301 the
  seed started at `-0.0`, and **only an empty input shows the difference:** `-0.0 + x` is `x` for
  every x, so `sum([-0.0])` stays `-0.0`. In `softmax`, `cross_entropy` and `sample` nothing shows
  it: none of their terms is ever `-0.0`, `softmax` of nothing has no results, and the other two
  refuse an empty input. `@` and `unembed` start at `+0.0` as before, also over zero products. An
  integer sum of nothing is 0.
- Which zero is the largest number, m, never shows in these three either. It is only subtracted
  before `exp`, or added to log(s).
- The seed's code walks `@` row by row, and for each row over k and then j. Seen from one element,
  that is the rule above. Any loop order that keeps k rising for each element gives the same bits.
- Integers are exact, so their order is free.

**The order inside an element.** These ops give the seed's bits only with the seed's own steps, each
rounded (read in `builtins.rs` and `rng.rs`):

| Op | Steps |
|---|---|
| `gelu` | q = ((k × x) × x) × x, then (0.5 × x) × (1 + tanh(c × (x + q))), with k = 0.044715 |
| its c | √(2 / π), each step in the element's own type. In `f32` that is `0x3f4c4229`, one below the `f32` nearest to √(2/π). In `f64` it is `0x3fe9884533d43651`. |
| `sigmoid` | 1 / (1 + exp(-x)) |
| One draw of `normal`'s z | u = `unit`, v = `unit`. r = √(-2 × log(1 - u)), w = (2 × π) × v. It gives r × cos(w), and keeps r × sin(w), with its precision, for the next draw of `normal`. If that has the other precision, the kept number is lost: there is one place for it, not two. `uniform`, `randint` and `sample` leave it alone. All in `f64` |
| `unit` | The top 53 bits of the next random word × 2^-53 for a typed `f64`, else the top 24 × 2^-24. `sample` has its own rule |
| `normal`, `uniform` | mean + std × z, and low + (high - low) × u, in `f64`. Unless the type is a typed `f64`, that is rounded to `f32`, and then to the type |
| `sample` | The target is `unit` × the sum of the weights, one for each row, and **always with 53 bits,** also for logits in `f32`. The result is the first index whose running sum is above it. If rounding leaves none, it is the last index with a weight above 0 |

**Where the random words come from** (read in `rng.rs`). All sums and products here are modulo 2^64,
and `rotl` turns a word to the left:

- **The generator** is xoshiro256\*\*, with four words s₀ to s₃. A word is
  rotl(s₁ × 5, 7) × 9. Then t = s₁ << 17, and in this order s₂ ^= s₀, s₃ ^= s₁, s₁ ^= s₂, s₀ ^= s₃,
  s₂ ^= t, s₃ = rotl(s₃, 45).
- **The start** is four outputs of SplitMix64, s₀ first, whose state x begins as the seed, 0 without
  `--seed`. One output: x += `0x9E3779B97F4A7C15`, z = x, z = (z ^ (z >> 30)) ×
  `0xBF58476D1CE4E5B9`, z = (z ^ (z >> 27)) × `0x94D049BB133111EB`, and it gives z ^ (z >> 31).
- **`randint(low, high, n)`** uses Lemire's method. s = high - low, and m = the next word × s, in
  128 bits. While the low half of m is below (2^64 - s) mod s, the word is thrown away and the next
  one taken. The number is low + the high half of m. If s is 2^64, which only the whole range of
  `i64` has, it is low + the word itself.
- **There is one generator for the whole program,** and each op takes its words in the order in which
  the program runs.

Written again from these lines in Python, 50 numbers of `randint` are the interpreter's, from two
seeds and six ranges, with 14 words thrown away and the whole range of `i64` among them (run).

The other draws were written again too, in Python: 14 draws of `normal` and `uniform` in
mixed precision and 40 of `sample` are the seed's (run). With a kept number for each precision 11 of
the 14 differ, and with 24 bits 5 of the 40.

Grouping the powers of `gelu` as k × (x × x × x) changes x + q for 6,638 of 80,001 values of x
between -4 and 4 (run, in C).

**What vector code may do.** It must compute each result with its own additions, in order. So lanes
may run over *different results*, never over the terms of one:

| Case | Eight at once? |
|---|---|
| `@` with several columns | **Yes:** the lanes are the columns j, one number a(i, k) is spread over all of them |
| `@` with a vector on the right | Only with eight rows at once, which reads numbers that aren't side by side |
| A reduction along an axis that isn't the last | **Yes:** the lanes are the `inner` results |
| A reduction along the last axis | Only over eight rows at once, as above |
| **A reduction without `axis`, or of rank 1** | **No.** Each addition waits for the one before |
| The additions in `softmax` and `cross_entropy` along the last axis | As for the last axis. Their `exp`s are independent, so those can use lanes |

Run: `matmul` with eight columns at once gave the plain loop's bits in all 183,671 elements of 4,000
random products, and `sum` along the first axis in all 8,000. A fused multiply-add changed 42,081 of
the 183,671.

**What the "no" costs.** An addition takes about 4 cycles to finish (assumed), so a serial sum does
one number in 4 cycles, where 8 lanes with several sums could do 16 numbers in one. That is up to 64
times slower for a large `sum(x)` that is in the cache. In training, most of the work is `@` on
matrices, which keeps its lanes. Changing the order later changes results in the last bits and needs
no new IR version. The owner's condition is above: both sides change in the same PR.

One row of a matrix product, sixteen columns at once:

```asm
rt.raw.matmul_f32_16:
  push rbp
  mov rbp, rsp
  mov rcx, qword ptr [rbp + 16]        # the left side's row, k numbers
  mov rdx, qword ptr [rbp + 24]        # the right side, at column j
  mov r8, qword ptr [rbp + 32]         # k
  mov r10, qword ptr [rbp + 40]        # bytes from one row of it to the next
  mov r9, qword ptr [rbp + 48]         # where the 16 sums go
  vxorps ymm1, ymm1, ymm1              # every element starts at +0.0
  vxorps ymm2, ymm2, ymm2
.L4:
  test r8, r8
  je .L5
  vbroadcastss ymm0, dword ptr [rcx]   # one number of the left side
  vmulps ymm3, ymm0, ymmword ptr [rdx] # 8 products, each rounded
  vaddps ymm1, ymm1, ymm3              # then added, in the order of k
  vmulps ymm3, ymm0, ymmword ptr [rdx + 32]
  vaddps ymm2, ymm2, ymm3
  add rcx, 4
  add rdx, r10
  sub r8, 1
  jmp .L4
.L5:
  vmovups ymmword ptr [r9], ymm1
  vmovups ymmword ptr [r9 + 32], ymm2
  vzeroupper
  pop rbp
  ret
```

The multiplication and the addition stay two instructions, and `ymm1` receives the products for
rising k. Run against the plain loop: 32,000 elements, none different.

**`max`, `min`, `maximum` and `minimum`** (F13, F15). `maximum` and `minimum` convert their operands
as `add` does. Then the first of equal numbers wins: for `maximum(a, b)` and `minimum(a, b)` that is
`a`. `vmaxps` and `vminps` give their *last* operand when both are zeros or one is NaN, so the
number to keep stands last:

| | In lanes | One at a time |
|---|---|---|
| `maximum(a, b)` | `vmaxps d, b, a` | `b` if `ucomiss b, a` says above, else `a` |
| `minimum(a, b)` | `vminps d, b, a` | `b` if `ucomiss a, b` says above, else `a` |
| `max` along an axis | `vmaxps d, new, best` | As `maximum(best, new)` |
| `min` along an axis | `vminps d, new, best` | As `minimum(best, new)` |

**A NaN wins.** In lanes, `vcmpps` with predicate 3 finds it, and `vorps` sets every bit of that
lane. A reduction collects these masks in a second register. One at a time, `ucomiss` with the
operands exchanged says "above or equal" if `a` stays. If neither says so, one of the two is NaN,
and `addss a, b` gives a NaN. `f64` has the same forms with `pd` and `sd`.

Run with `0.0`, `-0.0`, NaN and five other values: every pair in every lane, and every row of one to
four numbers, in both types and both ways.

## 11. The runtime

### What is written in what

| Part | In | Tested |
|---|---|---|
| Decimal text of integers up to 128 bits (longer ones for the errors of `@`, with increment 8), the grammar and rounding of `parse` and format specs, UTF-8, the sizes of blocks, FNV-1a, the random generator, float `%`, narrow floats, `round` and its like, `exp` and its like | Efe on plain values | In the interpreter, against its built-ins, and natively |
| Allocator, freeing, strings, lists, maps, type nodes, comparing, printing, the digits of floats, also for `parse` and format specs, error reports, files | Efe on `raw`, where an address is a `u64` | Natively |
| `copy`, `copy_up`, `fill`, the processor check, one stub for each Windows function, the kernels of increment 8 | Assembly text, `runtime/raw.s` | Natively |
| `_start`, since it calls the program's initializers | Printed by the backend | Natively |
| Loads, stores and count changes | Printed in place | Natively |

- **Efe on `raw` uses numbers only:** no `str`, list, struct or tensor, because those would call the
  runtime again. The backend checks it from the types. The one exception is a text constant that
  only a call of `raw.text` or `raw.node` reads.
- **It is compiled in a mode of its own:** no call or block counts, place 0, and a failed check is
  an internal error. Its call graph has no cycle (section 8). Walking a value uses a work list on
  the heap.
- Only the runtime functions that a program reaches are printed.
- **The digits of a float come from exact integers,** without tables: four numbers of at most 36 digits
  of 32 bits each, in a fixed block of the runtime's variables. So this part is Efe on `raw`, and is
  tested natively. `parse` and format specs can use the same block. A prototype on lists gave the
  interpreter's text for all 8,320 numbers tried, with at most 34 such digits (run; the
  [record](../implementations/2026-12-26-increment-2-rules.md) says which).
- **Reading and formatting numbers** work on `raw` too, since exact digits need a block of memory. Only the grammar, the rounding, UTF-8 and the sizes of
  blocks are on plain values ([record](../implementations/2027-01-01-runtime-floats-and-texts.md)).
- **The text of a value,** from increment 3 on: `texts.begin()` sends the buffer to a new text, and `texts.end()` gives it back. Between the two, `str(x)`, an
  f-string and a format use the functions of `print`. A report of an error throws the unfinished text away. `type.str` is the type node of `str`, a
  constant object of kind 3. **The buffer has to be empty at `begin`, and the two never nest:** what is still in the buffer would get into the new text, and a second
  `begin` would lose the first text. So generated code computes all parts first, and only then calls `begin`.
- **Float `%`** needs no memory and no table. A prototype on `u64` gave the interpreter's bits in all
  120,289 cases tried, with all NaNs counted as equal (run).

### Constants of the runtime, from increment 8 on

The math functions have 34 globals such as `pub let FACT3: f64 = f64_from_bits(…);`, and nine tables of
type `tensor[u64; _]`. The runtime has no other globals and no tensors.

- **A global of the runtime is a constant.** Its body is a constant, or `from_bits` of one, and the
  backend prints the number where it is used. So no initializer of the runtime runs.
- **A table** is a global array of `u64` constants. It goes to `.rdata` as `const.<n>`, without a header.
  Only `math.parts.at` may take one, and the backend replaces its call with a load. Anything else is
  refused.

So the source of the math functions stays as it is, and the interpreter tests the same files.

### How `raw.s` joins the text

`raw.s` is a file in the assembly dialect, and the backend cuts it into functions, so that a program
holds only what it reaches.

- **A function is what the contract calls one:** all from its label `rt.raw.<name>:` to the next
  label that isn't local, or to a directive that leaves `.text`. An empty line doesn't end it.
- **The first statement after coming back to `.text` must be a label that isn't local.** Anything
  else is an error with its line. The contract would let a function go on there, and the backend
  would lose its second half.
- **It has the common prologue,** `push rbp` and `mov rbp, rsp`, then at most one `sub rsp, N`, with
  `N` a multiple of 16 up to 4,080. **A function that calls Windows has at least 48,** and 8 more
  for each argument after the fourth, rounded up to 16. The called function may write to the 32
  bytes from `[rsp]` on, the further arguments stand behind them, and then come 16 bytes for a
  result and the function's own place. With less these would overlap, or Windows could reach the
  saved `rbp`. Nothing else changes `rsp` or `rbp` but the epilogue. The backend checks that,
  because the one unwind record has to fit, and takes `N` for the stack's need.
- **The backend adds the rest,** as for its own functions: `.p2align 4, 0xcc`, the label
  `end.<number>`, and the entry in `.pdata`. The file may have none of these.
- **Names** are `rt.raw.<name>`, for functions, variables and constants. A `const.3` in the file
  could meet one of the backend's.
- **Local labels** are `.L1` to `.L999`, each once in the file. Those of generated code start at
  `.L1000`, since the contract allows each number once in a text. (The listings of this document
  count from 1, to be easy to read.)
- A function is printed if generated code, the runtime, or a printed function of `raw.s` calls it.
- What stands outside `.text` is copied whole: the variables, the buffer and a few constants.
- A mistake in the file stops the backend with the file's line. The scan of section 6 reads the
  whole file, not only what is printed.

**Constants in the runtime.** Its messages need texts, and the strings and results it makes need
type nodes. Two functions of `raw` give their addresses. Both lower with today's seed (run):

| In the runtime | Becomes |
|---|---|
| `raw.text(" overflows ")` | The address of that constant, a static `str` object. So a message is put together by the function that joins any two strings. |
| `raw.node("str")` | The address of a static node: `str`, `range`, `()`, nothing known, or a number, by its name |

The argument must be a constant in the call itself. The backend refuses the runtime otherwise, and
also for a name that it doesn't know. What depends on the program comes from the generated code
instead, as one more argument of the call:

- **An op that makes an enum** (`get`, `read_text`, `read_bytes`, `write_text`, `write_bytes` and so
  on) gets the static node of the line's type, or the layout table of the enum if that type isn't
  written in full. The runtime then makes a counted node from it and from what the operand carries.
- **The numbers of the variants** of `Option`, `Result` and `FileIoError` are constants in the
  runtime. The backend compares them, by name and fields, with the prelude's declarations in the
  program's IR, and refuses a program whose prelude differs.

### Memory

| Size of a block | From |
|---|---|
| Up to 512 bytes | One free list for each multiple of 16 |
| Up to 1 MiB | One free list for each of four steps between two powers of two: 640, 768, 896, 1,024, 1,280 and so on |
| More | `VirtualAlloc`, and back with `VirtualFree` |

- Empty lists are filled from chunks of 4 MiB. A small block has no header of its own, so a cons
  cell costs 32 bytes and nothing more. Its size follows from the object when it is freed.
- **Known weakness:** a freed small block serves its own size only. A program that fills the memory
  with 32-byte objects, frees them, and then needs 48-byte ones doesn't get them back.
- A free list took 7 ns for a pair of allocate and free, against 34 to 72 ns for `HeapAlloc`
  (measured, indicative).
- When Windows gives no memory, the op stops at its place. For a tensor it has the seed's message for one that is too large. A
  text has no shape to name, so its message is ``there isn't enough memory for a `str` of N bytes`` (decision 381).

### Writing to the last byte

Only one function of the runtime calls `raw.write_file`: `write_all(handle, at, n)` in `output.efe`,
for stdout, stderr and files. It asks for at most 1 GiB at once, since Windows takes the length in
32 bits, and goes on until everything is written:

| `write_file` gives | `write_all` |
|---|---|
| `n` | Is done |
| Fewer, but not 0 | Goes on with the rest |
| **0, though there was something to write** | Stops with an error that has no number from Windows. It doesn't try again, or the loop might never end |
| Less than 0 | Stops with Windows' error |

What its callers do with an error:

- **stdout, reader gone** (109 or 232): the program ends at once, quietly, with status 0, as in the
  seed.
- **stdout, no handle at all** (6): counts as written. The seed with a closed stdout gives status 0
  too (run).
- **stdout, anything else:** ``error: cannot write to stdout: …`` on stderr, and status 2, as in the
  seed (run for a full pipe). What follows is Windows' text for its error, or before increment 5 its
  number (section 12). After a 0 there is no number, and from increment 1 on the text is always
  `failed to write the buffered data`. That is what the seed says in the usual case: for
  `print("x")`, `print("x", 1)` and a line of 300 bytes. It says `failed to write whole buffer` for
  `print()`, for a line of 3,000 bytes, and for a text with a line end inside (all run). The native
  program doesn't follow it there, since the difference comes from how Rust's library buffers lines.
- **stderr:** nothing more can be said. The status stays.
- **A file:** the temporary file is deleted, the old one stays as it was, and the program gets
  `Result.Err` with `FileIoError.Write`.

**A known difference: a pipe that doesn't wait,** made with `PIPE_NOWAIT`. Windows takes a request
there as a whole or not at all. So one that is larger than the free space gives 0, unless a reader
is waiting already. Then both the seed and a native program stop with the error above. What differs
is the speed, and that the seed writes some `print`s in parts: a text of 3,000 bytes and its line end
one after the other, and a text with a line end inside in two parts (run). Measured with native
programs of increment 1, three runs each:

| | The seed | Native |
|---|---|---|
| 100,000 lines of 40 bytes, a pipe of 4,096 bytes, a reader that empties it all the time | One run finished, two stopped | All stopped |
| The same with 65,536 bytes | All finished | All finished |
| Nobody reads, 4,096 or 65,536 bytes | Stopped, after 4,080 and 65,520 bytes | The same |

It takes an unusual parent process to get there: Git Bash makes pipes that wait (run).

`write_all` writes bytes and never asks what its handle is. Letters for a console go through another
function, `write_letters` ([below](#startup-and-exit)).
`ReadFile` may give fewer bytes than asked too: reading goes on until it gives 0, which is the end
of the file.

### Startup and exit

`_start` does, in this order:

1. The common prologue. It stores its own `rbp` as the end of the chain, for reports.
2. If the text contains an AVX2 or F16C instruction, the processor check.
3. The runtime's variables, and the program's arguments, split from `GetCommandLineW` by the rules
   of Microsoft's C runtime. `CommandLineToArgvW` would need `shell32.dll`.
4. **The check of the arguments, before any global is computed.** One that isn't valid UTF-16 stops
   the program with `error: program arguments must be UTF-8` (read), and any argument for a `main`
   without a parameter with ``error: `main` takes no program arguments``. Both have status 2. So an
   initializer that prints or fails doesn't run (run). This comes with increment 5, and until then
   arguments are ignored.
5. The globals, in the order the IR prints them: one call of each initializer (section 9). Errors
   there have places too.
6. `fn.main`, then the exit status of section 9, and `ExitProcess`.

**Each `print` goes out at its end, in one write,** also with line ends inside. It collects in a
buffer of 65,536 bytes in `.bss`, so only a longer one takes more writes. **The owner decided this on
2026-12-25,** because the seed writes each line at once too. With a buffer that goes out only when it
is full, a program whose reader leaves after the first line, and which then fails, ended with 3 and
a report, and the seed with 0 (run). A program that is ended from outside lost what it had printed.
**What it costs:** a program that prints 100,000 lines of 40 bytes takes 351 ms instead of 11 into a
file, and 95 instead of 9 into a pipe. The seed takes 497 and 273 (measured, medians of 11 runs).

If a check of the runtime fails in the middle of a `print`, what it has so far goes out before the
report.

**A console gets UTF-16,** from increment 3 on, since it may not expect UTF-8. Until then everything
goes through `WriteFile`, and a console shows letters outside ASCII wrongly: with code page 437,
`ä é` became `├ñ ├⌐`, where the seed shows them right (run on a console without a window).

- **What is a console?** A handle for which `GetConsoleMode` answers other than 0. It gave 0 for a
  file, a pipe and `NUL` (run). `raw.is_console(handle)` asks it, and gives 1 or 0. `to_stdout` and
  `to_stderr` ask for the handle that they store at +24, and put the answer at +48 of the runtime's
  variables.
- **+48 speaks of the handle at +24 and of no other.** So only `flush` looks at it, and chooses
  between `write_all` and `write_letters`. Files always take `write_all`: `WriteConsoleW` on a file
  gives error 6 (run), so a program on a console couldn't write any file, and in the tests, which
  have pipes, it could.
- **`say` and `say_number` always take `write_all` too.** `rt.fail.internal` ends in `say`, and
  nothing on that way may fail a check (section 9). `write_letters` has checks: with a fault in it, the
  two called each other until the stack overflowed (run). Their texts are ASCII, which a console shows
  right as bytes. Only Windows' own text for an error, from increment 5 on, goes through
  `write_letters`, called by `no_stdout` if stderr is a console.
- **Only whole letters.** The buffer is cut between any two bytes when it is full, which would make
  two wrong letters of one. So `flush` writes up to the last whole letter for a console, and moves
  the rest, at most 3 bytes, to the front of the buffer. A `str` is always valid UTF-8, so nothing is
  left at the end of a `print`. `flush` leaves the number of kept bytes at +32, and `used` returns
  that. In increment 1 it returns 0, and the next bytes would overwrite the kept ones. **`flush` still
  puts 0 at +32 before it writes,** and the number of kept bytes only after it has moved them.
  Otherwise a check that fails while writing finds the old text in the buffer, and its report is lost
  (run). `to_stderr` sets +32 to 0 right after its first `flush`, before the line end for a second
  report, so no half letter gets into a report.
- **The way:** `write_letters(handle, at, n)` turns pieces of at most 8,192 bytes into UTF-16, each
  ending with a whole letter. They go into a second block in `.bss`, of 16,384 bytes, whose address
  `raw.letters()` gives: a byte never becomes more than one unit of 2 bytes.
  `rt.raw.write_console(handle, at, units)` gets the UTF-16 text. `write_letters` gives back what
  `write_all` does: 1, 0, or -1 less the error. A `print` of more than 8,192 bytes is more than one
  write then, which nobody can see.
- **If Windows takes fewer units than asked,** `write_letters` goes on with the rest in the block. A 0
  or an error ends it as in `write_all`. A pair of units that is cut there does no harm: written in
  two calls, it came out as one letter (run).
- **Tests:** one function on plain values turns the bytes of a letter into one or two units, and the
  interpreter tests it. The loop around it is Efe on `raw`, so only native programs test it.
- **A program never changes the console's code page,** as with `SetConsoleOutputCP`, also not before
  increment 3 (the owner, 2026-12-25). The setting belongs to the console and not to the program, so
  it would outlast it and change what other programs show there.
- **Reports take the same way,** since they show source lines, and those may have any letter.
- **A program started on a console can still write to a file.** That is a test in Cargo, from
  increment 3 on. It needs no `unsafe`: the test starts itself with `creation_flags(0x08000000)`,
  which gives it a console without a window, opens `CONOUT$` there as a file, and hands it to the
  program as its stdout. `is_terminal` says that it is a console (run). Three programs:

  | Stdout | The file | Way | From | Must fail with |
  |---|---|---|---|---|
  | The console | stderr, with the report of an error whose source line has `ä é €` | `flush` | Increment 3 | A `to_stderr` that doesn't ask again |
  | The console, opened only for reading, so that nothing can be written to it | stderr, with `error: cannot write to stdout: …` | `say` | Increment 3 | A `write_all` that converts whenever +48 is 1 |
  | The console | One that the program writes with `write_text`, with `ä é € 🦀` | `write_all` for files | Increment 5, which has `write_text` | The same |

  Each file must hold what the seed writes. Until increment 5 the second one has `Windows error 5` in
  place of the seed's `Access is denied. (os error 5)`, a known difference (section 12). The seed did
  all three, and a native program of increment 1 the first two. The first two mutations were found by
  the test in their row, and only there (run on a trial of this section).
- **What the console shows is checked by hand,** because reading it back takes calls of Windows, and
  the tests have no `unsafe`.
- **What increment 3 changes in the files of increment 1:** in `raw.s` the second block, and stubs for
  `WriteConsoleW` and `GetConsoleMode`; the new names `write_console`, `is_console`, `letters` and
  `store16` in `raw.efe`, in the table of `compiler/backend/calls.efe`, in section 3 and in the third
  net; and in `output.efe` `to_stdout`, `to_stderr`, `flush` and `used`. `start.efe`, `report.efe`,
  `say` and `say_number` stay.

A file is written to a temporary name and then renamed, as in the seed.

**The processor check** (P6). Every register is free here:

```asm
rt.raw.has_avx2:
  push rbp
  mov rbp, rsp
  mov eax, 0
  xor ecx, ecx
  cpuid
  cmp rax, 7                           # is there a leaf 7?
  jb .L1
  mov eax, 1
  xor ecx, ecx
  cpuid
  and rcx, 939524096                   # bits 27 to 29: OSXSAVE, AVX, F16C
  cmp rcx, 939524096
  jne .L1
  xor ecx, ecx
  xgetbv
  and rax, 6                           # Windows saves the xmm and ymm registers
  cmp rax, 6
  jne .L1
  mov eax, 7
  xor ecx, ecx
  cpuid
  and rbx, 32                          # bit 5: AVX2
  je .L1
  mov eax, 1
  pop rbp
  ret
.L1:
  xor eax, eax
  pop rbp
  ret
```

Without AVX2, the program prints `this program needs a processor with AVX2` on stderr and exits with
2.

**When it is printed.** The check is there if and only if the text contains an AVX2 or F16C
instruction. The owner confirmed this reading of "programs with tensors". Read literally, that would
include the compiler itself, which uses `u8` tensors of rank 1 to read files, but the operations of
D11 have no such instruction. So the compiler runs on every x86-64. A test looks for one without the
other.

**Windows functions,** all from `kernel32.dll` (names assumed): `ExitProcess`, `GetStdHandle`,
`WriteFile`, `WriteConsoleW`, `GetConsoleMode`, `GetCommandLineW`, `VirtualAlloc`, `VirtualFree`,
`CreateFileW`, `ReadFile`, `GetFileSizeEx`, `GetFileAttributesW`, `CloseHandle`, `MoveFileExW`,
`DeleteFileW`, `GetLastError`, `FormatMessageW`, `GetCurrentProcessId`.

## 12. Instructions and increments

### Up to increment 7

Section 6 of the [assembly contract](assembly.md) lists every instruction in this document
with the increment that needs it first. For AVX2 and F16C it refers to the table below. **What
neither of them names, an instruction or a form of one, is an error of the assembler.** `adc`, `sbb`
and `imul` with one operand are there for increment 2: results of two words, in `pow`, mixed signs
and exact sums. `cpuid` and `xgetbv` come with increment 8.

### What the text never contains

- **An address outside a name's section.** Where a name has an offset, `name + n` lies inside the
  same constant or variable, or at its end. A table is addressed from its first entry, so place `p`
  is entry `p - 1`, computed in a register, never `places.0 - 12`. An object's address is that of
  its header, so nothing lies before it. A loop that runs downwards compares a count, not an address
  before the first item.
- **An offset on an import slot.** Each slot is one word, used whole.
- **Code or a local label outside `.text`,** and a jump to anything but a local label of the same
  function. A jump table could come later, in `.rdata`: `.long .L5 - fn.f` gives the right numbers
  there without a relocation (run by the owner, Clang 22.1.8 on Linux). The contract would have to
  allow the use of a local label there first, and the second net a jump through a register.
- **Data in `.text`.** Every directive that makes data is an error there, even if it makes no bytes.
- **An instruction that the contract doesn't name.** Other sections rely on some of them being
  missing:

  | Missing | What relies on it |
  |---|---|
  | `std`, `popfq` | `rep movsb` and `rep stosb` run upwards (section 6) |
  | `ldmxcsr`, `vldmxcsr`, `fxrstor`, `xrstor` | The least numbers are never replaced by 0, and rounding is to nearest (section 10) |
  | Fused multiply-add | Every operation is rounded, as in the interpreter (section 10) |
  | String instructions other than `rep movsb` and `rep stosb`, also `xlatb` and `maskmovdqu` | They reach memory without naming an address, so the scan for counts wouldn't see them (section 6) |
  | `leave`, `enter` | They change `rsp` and `rbp` without naming them, and one unwind record fits all functions (section 7) |
- **A block of zeros near 2^31 bytes.** `.bss` holds the runtime's variables, the output buffer and
  the globals. Everything large comes from Windows while the program runs.

### AVX2 and F16C, increment 8

**This table is part of the contract:** its section 6 refers to it by this title, and a form that
isn't in it can't be used. So it changes only together with the contract.

`y` is a `ymm` register, `m` memory of the size shown in the example. K1 to K7 are the kernels that
need a row:

| | Kernel |
|---|---|
| K1 | `matmul`, `unembed` in `f32` and `f64`; the narrow types after widening |
| K2 | `add` `sub` `mul` `div` `sqrt` `neg` `abs` `relu`, with a scalar on either side |
| K3 | `round` `floor` `ceil` |
| K4 | `maximum` `minimum`, and `max` `min` along an axis that isn't the last |
| K5 | `sum` `mean` `norm` along an axis that isn't the last. It loads the first row, or its squares, and adds the others. An axis of size 0 never gets here: its results are filled with 0.0 or NaN |
| K6 | Loading and storing `f16` |
| K7 | Loading and storing `bf16` |

| Instructions | Forms | Example | Needed by |
|---|---|---|---|
| `vmovups` | `y,m` | `vmovups ymm1, ymmword ptr [rcx + rax*4]` | K1 to K5 |
| `vmovups` | `m,y` | `vmovups ymmword ptr [r9], ymm1` | K1 to K5 |
| `vmovups` | `m,x` | `vmovups xmmword ptr [rcx], xmm1` | K7 |
| `vbroadcastss` | `y,m` | `vbroadcastss ymm0, dword ptr [rcx]` | K1 to K5, K7 |
| `vbroadcastsd` | `y,m` | `vbroadcastsd ymm0, qword ptr [rcx]` | K1 to K5 |
| `vbroadcastss` | `y,m`, a constant | `vbroadcastss ymm5, dword ptr [rip + const.1]` | K2, K7 |
| `vbroadcastsd` | `y,m`, a constant | `vbroadcastsd ymm5, qword ptr [rip + const.2]` | K2 |
| `vaddps` `vaddpd` | `y,y,y` | `vaddps ymm1, ymm1, ymm3`<br>`vaddpd ymm1, ymm1, ymm3` | K1, K2, K5 |
| the same | `y,y,m` | `vaddps ymm1, ymm1, ymmword ptr [rdx + rax*4]`<br>`vaddpd ymm1, ymm1, ymmword ptr [rdx + rax*8]` | K2, K5 |
| `vsubps` `vsubpd` | `y,y,y` | `vsubps ymm1, ymm1, ymm3`<br>`vsubpd ymm1, ymm1, ymm3` | K2 |
| the same | `y,y,m` | `vsubps ymm1, ymm1, ymmword ptr [rdx + rax*4]`<br>`vsubpd ymm1, ymm1, ymmword ptr [rdx + rax*8]` | K2 |
| `vmulps` `vmulpd` | `y,y,y` | `vmulps ymm1, ymm1, ymm1`<br>`vmulpd ymm1, ymm1, ymm1` | K2, K5 |
| the same | `y,y,m` | `vmulps ymm3, ymm0, ymmword ptr [rdx + 32]`<br>`vmulpd ymm3, ymm0, ymmword ptr [rdx + 32]` | K1, K2 |
| `vdivps` `vdivpd` | `y,y,y` | `vdivps ymm1, ymm1, ymm3`<br>`vdivpd ymm1, ymm1, ymm3` | K2, K5 |
| the same | `y,y,m` | `vdivps ymm1, ymm1, ymmword ptr [rdx + rax*4]`<br>`vdivpd ymm1, ymm1, ymmword ptr [rdx + rax*8]` | K2 |
| `vsqrtps` `vsqrtpd` | `y,y` | `vsqrtps ymm1, ymm1`<br>`vsqrtpd ymm1, ymm1` | K2, K5 |
| `vroundps` `vroundpd` | `y,y,i` | `vroundps ymm1, ymm1, 8`<br>`vroundpd ymm1, ymm1, 9` | K3 |
| `vmaxps` `vmaxpd` | `y,y,y` | `vmaxps ymm1, ymm2, ymm1`<br>`vmaxpd ymm1, ymm2, ymm1` | K4 |
| `vminps` `vminpd` | `y,y,y` | `vminps ymm1, ymm2, ymm1`<br>`vminpd ymm1, ymm2, ymm1` | K4 |
| `vcmpps` `vcmppd` | `y,y,y,i` | `vcmpps ymm4, ymm1, ymm2, 3`<br>`vcmppd ymm4, ymm1, ymm2, 1` | K2, K4, K7 |
| `vandps` | `y,y,y` | `vandps ymm1, ymm1, ymm5` | K2, K7 |
| `vandnps` | `y,y,y` | `vandnps ymm1, ymm4, ymm1` | K2, K7 |
| `vorps` | `y,y,y` | `vorps ymm1, ymm1, ymm4` | K4, K7 |
| `vxorps` | `y,y,y` | `vxorps ymm1, ymm1, ymm1` | K1, K2 |
| `vcvtph2ps` | `y,m` | `vcvtph2ps ymm1, xmmword ptr [rcx + rax*2]` | K6 |
| `vcvtps2ph` | `m,y,i` | `vcvtps2ph xmmword ptr [r9 + rax*2], ymm1, 0` | K6 |
| `vpmovzxwd` | `y,m` | `vpmovzxwd ymm1, xmmword ptr [rcx + rax*2]` | K7 |
| `vpslld` | `y,y,i` | `vpslld ymm1, ymm1, 16` | K7 |
| `vpsrld` | `y,y,i` | `vpsrld ymm2, ymm1, 16` | K7 |
| `vpaddd` | `y,y,y` | `vpaddd ymm2, ymm2, ymm1` | K7 |
| `vpackusdw` | `y,y,y` | `vpackusdw ymm2, ymm2, ymm2` | K7 |
| `vpermq` | `y,y,i` | `vpermq ymm2, ymm2, 8` | K7 |
| `vzeroupper` |  | `vzeroupper` | K1 to K7 |
| `cpuid` |  | `cpuid` | The processor check |
| `xgetbv` |  | `xgetbv` | The processor check |
| `adc` | `r,r` | `adc r10, rdx` | Integer `sum` and `@` |
| `adc` | `r,i` | `adc r10, 0` | Integer `sum` and `@` |
| `imul` | `r` | `imul rdx` | Integer `@` |

- **No fused multiply-add,** and no instruction that contains one.
- **Registers:** a VEX instruction here names only `ymm0` to `ymm7` and `xmm0` to `xmm7`. **So no
  row needs `xmm8` or higher,** and LLVM's exchange of the two sources in a commutative operation
  can't happen. Addresses may use `r8` to `r11`, which needs the longer VEX prefix. The rows with
  `r9` show it. Constants are read with `[rip + name]`, which the two broadcasts show.
- **`vzeroupper` stands once in each kernel,** right before its epilogue. A kernel calls nothing. So
  the upper halves are zero whenever SSE code or Windows runs.
- **Memory needs no alignment:** `vmovups` is the only load and store of whole registers, for `f64`
  and integers too, since it moves bits.
- The last columns, fewer than 8, are computed one at a time with `mulss` and `addss` after
  `vzeroupper`, in the same order.
- `vcmpps` uses 1 (less, false for NaN) and 3 (either is NaN). `vroundps` uses 8 (nearest, ties to
  even), 9 (down) and 10 (up). `vcvtps2ph` uses 0 (nearest, ties to even).
- **`bf16` rounds with integers,** as below. Its three constants have 4 bytes each:
  `rt.raw.lowest_bit` is 1, `rt.raw.below_half` is `0x7fff`, and `rt.raw.quiet_bit` is `0x40`.
  Nothing is added to a NaN, since that could carry into its sign or make it an infinity. Its upper
  half stays, and 0x40 makes it quiet. So the fixed NaN `7fc00000` becomes `7fc0`, as section 10
  asks.
- **A scalar beside a tensor** is converted once, before the loop, also in `maximum` and `minimum`
  (F15, decision 304).

```asm
rt.raw.bf16_8:
  push rbp
  mov rbp, rsp
  mov rcx, qword ptr [rbp + 16]        # 8 numbers of f32
  mov rdx, qword ptr [rbp + 24]        # where 8 of bf16 go
  vbroadcastss ymm5, dword ptr [rip + rt.raw.lowest_bit]
  vbroadcastss ymm6, dword ptr [rip + rt.raw.below_half]
  vbroadcastss ymm7, dword ptr [rip + rt.raw.quiet_bit]
  vmovups ymm1, ymmword ptr [rcx]
  vcmpps ymm4, ymm1, ymm1, 3           # all bits where it is a NaN
  vpsrld ymm2, ymm1, 16
  vandps ymm2, ymm2, ymm5              # the lowest bit that stays
  vpaddd ymm2, ymm2, ymm6              # and 0x7fff: to nearest, ties to even
  vandnps ymm2, ymm4, ymm2             # but nothing is added to a NaN
  vpaddd ymm2, ymm2, ymm1
  vpsrld ymm2, ymm2, 16                # the upper half
  vandps ymm4, ymm4, ymm7
  vorps ymm2, ymm2, ymm4               # 0x40 makes a NaN quiet
  vpackusdw ymm2, ymm2, ymm2
  vpermq ymm2, ymm2, 8
  vmovups xmmword ptr [rdx], xmm2
  vzeroupper
  pop rbp
  ret
```

Integer tensors, `f8e4m3`, `f8e5m2`, conversions between `f32` and `f64`, and comparisons that give
`bool` tensors are scalar loops at first.

### The increments

Each increment is a set of ops, and every program in its tests must give the interpreter's stdout,
stderr, exit status and files, byte for byte.

| # | Adds | Compared on |
|---|---|---|
| 1 | **First executable.** `raw`, so the runtime is Efe from the start; `i64`, `u64`, `u8`, `bool`, and conversions between the first three; printing them and constant text; errors with places and notes; the call limit; stack probes; unwind tables | Constants, recursion, each overflow, 1,000 and 1,001 calls, a large frame |
| 2 | **Scalars and flow,** in [six steps](#what-increment-2-needs). The other scalars but the narrow floats; ranges without an object, `match`, globals, bits, conversions, weak numbers, `**` on integers; the block limit | Generated scalar programs, and each error at the edges of each type |
| 3 | **Memory and text.** The allocator, counts, moves, `str`, and ranges with an object ([section 7](#where-a-range-is)). **Text on a console:** `write_letters`, and what goes with it in section 11. `parse` and `to_bits` for all six float types, so that one function reads them all. The compiler's own source doesn't call those of the narrow floats today. A narrow number is only its bits until 8 | Appending 200,000 times takes twice as long as 100,000, not four times. A program started on a console can still write to a file |
| 4 | **Records and lists.** Structs, enums, lists, generic functions, `==` and printing of all of them | `examples/enums.efe`. A list of 1,000,000 nodes, built, compared, printed and freed, at 32 bytes a node |
| 5 | **Maps and files.** Also `main` with arguments and `Result`, and D11's tensor operations | **The IR reader, compiled natively, reprints every golden** |
| 6 | **Self-compilation.** What the backend's own source still needs, listed from its IR | The compiler compiled by itself gives its own bytes again |
| 7 | **Gradual code.** `unknown`, checks, methods by name | The untyped twins that the seed's fuzzer generates, without tensors and layers |
| 8 | **Tensors.** All shapes and types, the kernels, the narrow floats, sizes as variables; the math functions, also for single numbers, and `**` on floats | `examples/hello.efe`, and the rules of section 10 with special values |
| 9 | **Layers and random numbers** | The forward passes of both examples |

- **Before increment 3,** whatever the second independent check finds in section 6 is corrected (the
  owner's decision).
- **The model of section 6 covers parts that are taken out before a branch** and put back after it, since 2027-01-01
  ([record](../implementations/2027-01-01-check-of-the-count-rules.md)). The owner asked for that before increment 4. The
  backend takes a part only in the patterns of section 6. Everywhere else it shares the part, which copies and stays correct.
- `grad`, and functions marked `tape`, stop at their place until the compiler derives gradients at
  compile time, which is a later project.
- By their own ops and those they call, 134 of the IR reader's 201 bodies are covered after
  increment 4, and all after 5 (counted on its IR). It has no `check` and no `unknown`. That is why
  gradual code can come after self-compilation.

### What increment 1 needs

**The runtime may use only what its increment compiles,** since the same backend compiles it. So in
increment 1 it has `if`, `while`, `let mut`, calls, `+ - * / %`, comparisons and conversions between
`i64` and `u64`, and no `for`, `match`, shifts, `&`, `wrapping_mul` or globals. That is enough: the
upper half of a product comes from parts of 32 bits, made with `/` and `%`, and the decimal text of
two words from a long division by 10^19 (run in the seed, against Python).

**What generated code calls.** Arguments are words, as everywhere (section 7). A `u8` is passed as a
`u64`. An address is a `u64`, and "text" means the address of a constant `str` with its header. Its
label is `str.<number>`, for `raw.text` too. (`text.0` is something else: the table with the source
lines, which the scan of section 6 takes for no object.) Everything else in the runtime is internal,
and its names are free.

| Function | What |
|---|---|
| `rt.start.begin()` | Asks for the handle of stdout. `_start` calls it first |
| `rt.start.finish(status: u64)` | Ends the program. It writes the buffer first, which is empty after a `print` |
| `rt.print.int(v: i64)`, `rt.print.uint(v: u64)`, `rt.print.boolean(v: bool)` | One value. `uint` is also for `u8`. It isn't named `bool`, because in a file with such a function that name no longer means the type |
| `rt.print.text(s: u64)` | The bytes of a text, as they are, without quotes. Also for `()`, which a function without a result gives, and for the name of an argument: `print(n: 4_i64)` prints `n: 4`, and `print(s: "")` prints `s: ` with the space |
| `rt.print.space()`, `rt.print.line()` | Between two values, and at the end. `line` also writes the buffer (section 11) |
| `rt.fail.add_i64(a: i64, b: i64)`, `sub_i64`, `mul_i64` | An overflow. The function computes the exact result again for its message |
| `rt.fail.add_u64(a: u64, b: u64)`, `sub_u64`, `mul_u64`, `neg_u64(a: u64)` | The same |
| `rt.fail.edge_i64(op: u64)` | `-x` or `x / -1` of the smallest `i64`. `op` is the text `-` or `/` |
| `rt.fail.small(op: u64, v: i64, code: u64)` | An overflow of a type below 64 bits, whose exact result `v` is known. `code` is the type's (section 4) |
| `rt.fail.small_u64(op: u64, v: u64, code: u64)` | The same for a product of two `u32`, which can be above every `i64`. From increment 2 on, as the next two rows |
| `rt.fail.shift_i64(count: i64, code: u64)`, `shift_u64(count: u64, code: u64)` | A shift count that is out of range for the type `code`. Which one depends on the count's own type |
| `rt.power.signed(a: i64, b: i64, code: u64) -> i64`, `rt.power.unsigned(a: u64, b: u64, code: u64) -> u64` | `a ** b` for the type `code`. They report their three errors themselves |
| `rt.fail.zero_i64(op: u64, a: i64)`, `zero_u64(op: u64, a: u64)` | `a / 0` or `a % 0`, as `op` says |
| `rt.fail.convert_i64(v: i64, code: u64)`, `convert_u64(v: u64, code: u64)` | A conversion to the type `code` that doesn't fit |
| `rt.fail.calls()` | The limit of 1,000 calls |
| `rt.fail.internal(place: u64)` | A failed check in the runtime itself (section 9) |

**Increment 1 didn't count blocks, so it refused a program that needs it.** With 6 nested `if`s around the
call, a recursion stops at 5,000 blocks after fewer than 900 calls (run in the seed), and the program
must not run on silently. **Since step 2 of increment 2 no program is refused for its blocks:** one whose bound in
section 9 is above 5,000 has the counter. The runtime's own calls aren't counted, there or here.

No `rt.fail` function returns. The cold block ends with `int3` after the call, which is never
reached.

**What the runtime calls in `raw`:** `load8`, `load32`, `load64`, `store8`, `store32`, `store64`,
`text`, `plain`, `state`, `buffer`, `frame`, `places`, `lines`, `files`, `source`, and

| Function | What |
|---|---|
| `raw.copy(to: u64, from: u64, n: u64)` | `n` bytes, upwards |
| `raw.std_handle(which: i64) -> u64` | `GetStdHandle`: -11 is stdout, -12 stderr |
| `raw.write_file(handle: u64, at: u64, n: u64) -> i64` | Section 7 |
| `raw.exit(status: u64)` | `ExitProcess`. It doesn't return |

**The runtime's variables** are one block, `rt.raw.state`, in `.data`:

| Offset | Size | What |
|---|---|---|
| +0 | 8 | `rt.raw.top`: the `rbp` of `_start`, where the chain of frames ends |
| +8 | 4 | `rt.raw.calls`: the open calls, -1 before `main` |
| +12 | 4 | `rt.raw.blocks`, from increment 2 on |
| +16 | 8 | The handle of stdout, and 0 while an error is reported. Then `flush` says nothing if a write fails, and the status stays 3 |
| +24 | 8 | The handle that the buffer goes to now: stdout, or stderr while an error is reported |
| +32 | 8 | How many bytes the buffer holds |
| +40 | 8 | 1 while an internal error is reported (section 9) |
| +48 | 8 | From increment 3 on: 1 if the handle at +24 is a console (section 11) |
| +56 | 8 | 0 until an error is reported. Then 1 if what went out of the report ends a line, and 2 if it stands in the middle of one, so that a second report starts on a new line (section 9) |
| +64 | 576 | The digits of a float. Printing, `parse` and formats share them |
| +640 | 8 | From increment 3 on: 0, or the text that the buffer goes to, or 1 if there was no memory for it |

The buffer is `rt.raw.buffer`, 65,536 bytes in `.bss`. An error report first writes out what stdout
still has, which is something only if a `print` failed halfway. Then it collects its own text in the
same buffer, and writes that to stderr. From increment 3 on `.bss` also has `raw.letters`, 16,384 bytes
for UTF-16, and `raw.pool`, 624 bytes for the allocator's free blocks.

**`_start`** of a program without globals. It is a function like the others, with the common
prologue and an entry in `.pdata`:

```asm
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3
```

**A bare number is refused in `print` and in a conversion** until increment 2, as in `print(4)` or
`u8(300)`. It is an `{integer}` in the IR (run). `4_i64`, `let x: i64 = 300;` and an argument for an
`i64` have a type, and are fine.

**Every message of increment 1** (each run in the seed, with status 3). `V` is the exact result, and
`L` and `H` are the limits of the type:

| When | Message, after `runtime error: ` | Hint |
|---|---|---|
| `+ - * /` or `-x` outside the type | `` `+` overflows `i64`: V is outside L to H `` | as below |
| A product above 2^127 - 1, so only of two `u64` | `` `A * B` overflows `u64`, which holds L to H `` | `no integer type holds it …` |
| A divisor of 0 | `integer division by zero: 5 / 0`, `integer remainder by zero: 5 % 0` | none |
| `u8(x)` with an `i64` of 300, `u64(x)` with one of -1, `i64(x)` with a `u64` of 2^63 | `` can't convert 300 to `u8`, which holds 0 to 255 `` | none |
| The smallest `i64` `% -1` | None: it is 0. `idiv` would trap (section 10) | |
| A call too many | `too many nested calls: the limit is 1000` | `a recursion this deep usually never ends; check its base case` |

| Hint of an overflow | When |
|---|---|
| `` convert first to a type that holds it, as in `u64(x)` `` | An `i64` overflows and `u64` holds V, or the other way round, with `i64(x)` |
| `` convert to a wider type first, as in `i64(x)` `` | The type has less than 64 bits |
| `` no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable `` | Neither of the two |

**The shape of a report,** as `render` in `crates/efe_lexer/src/render.rs` makes it. `G` is as many
spaces as the line's number has digits:

```text
runtime error: MESSAGE
G--> PATH:LINE:COLUMN
G |
LINE | the source line, as it is
G | PADDING^^^
G = help: HINT
G = note: called from PATH:LINE:COLUMN
G = note: and 990 more calls
```

- The column counts characters, not bytes, from 1. A byte-order mark at the start of the file counts
  as none. The padding has one space for each character before it, but a tab stays a tab.
- There is one `^` for each character, at least one, and only up to the end of the first line if the
  expression goes on below. The backend counts them when it compiles (section 9).
- Ten notes at most, then the line with the rest. If only one is left, it is `and 1 more call`,
  without the `s` (run).

**Strings** in increment 1 are constants with count 0, so nothing counts them yet. Their +8, the
address of the type node, is 0 until increment 3, since nothing reads it before. `==` on them comes
with increment 3 as well.

**What comes later than one might think:**

- The first net of section 6, the other encoding of counts, comes with `count.efe` in increment 3.
  Before that no count changes. The second and the third net run in increment 1, and so does the
  test on the backend's source for marks.
- The prelude's text, for reports with a place in it, comes with increment 4. Each of its functions
  is a built-in, or takes lists, maps or tensors.
- A table of section 9 without an entry gets one of zeros, because the contract asks for bytes
  behind every label.

**Five known differences from the interpreter.** The first two end with increment 5, but for one part
of the second, the third with increment 3, and the last two stay for good:

1. Arguments for a `main` without a parameter are ignored, instead of status 2 (section 11).
2. An error of stdout is given by its number, `error: cannot write to stdout: Windows error 5`,
   since the text needs `FormatMessageW` and UTF-16. Only a write that gives 0 has no number. There
   the line is `error: cannot write to stdout: failed to write the buffered data`, now and later
   (section 11). For some `print`s the seed says `failed to write whole buffer` there, and that
   part stays for good. The status is 2 in both. The line goes to stderr with `write_all` directly.
   Through the buffer, a failed flush would call itself.
3. A console shows letters outside ASCII wrongly: `ä é` became `├ñ ├⌐` with code page 437, where the
   seed shows them right (run). In a file or a pipe the bytes are right. The way out is
   `WriteConsoleW` (section 11), and never another code page.
4. On a pipe that doesn't wait (`PIPE_NOWAIT`), a program stops with the error of point 2 if the
   reader is too slow. A native program is faster than the seed, and the seed writes some `print`s in
   parts, so one of them can stop where the other goes on (section 11). No increment changes that.
   Waiting until there is room would hang where the seed stops, if nobody reads. It takes an unusual
   parent process, and no test compares it.
5. If stderr can't be written, a program that stops with an error keeps its status, 3, or 2 if stdout
   can't be written either. The seed ends with 101 then, a panic (run).

**Done means,** for each program in the tests: the interpreter's stdout, stderr and status, byte for
byte; the same input gives the same assembly text; the second and the third net of section 6 find
nothing, and each finds its mutation; an op of a later increment stops the backend with its place.
The programs hold every message above, 1,000 and 1,001 calls from `main`, a `main` that calls
itself, and frames of 4,080, 4,096, 36,848, 36,864 and 65,968 bytes under calls, as section 8 asks.

**One option of the backend is for tests only.** It gives a function, by its name, a larger frame
than it needs, because one that really has 8,200 homes takes minutes in a debug build. A function
with 520 homes tests that the size is computed right, and one with 8,200 is run once by hand. If
`_start`, `main` and the runtime need more than the 10,304 bytes that 65,968 leaves, the test takes
the largest frame that the backend accepts.

### What increment 2 needs

**Six steps, each a pull request of its own** (decision 351), in this order. The SSE instructions that step 4
needs, row 8 of [the order](compiler.md#the-order-of-the-pull-requests), are done. So are step 1
([record](../implementations/2026-12-26-backend-whole-numbers.md)), step 2
([record](../implementations/2026-12-28-backend-match-for-blocks.md)), step 3
([record](../implementations/2026-12-29-backend-globals-weak-integers.md)), step 4
([record](../implementations/2026-12-29-backend-floats.md)) and step 5
([record](../implementations/2027-01-01-backend-float-text.md)).

| Step | What | Needs | Tests |
|---|---|---|---|
| **1. Whole numbers** | `i4` `i8` `i16` `i32` `u16` `u32`; conversions between all integers and `bool`; `&` `\|` `^` `<<` `>>` `!`; `abs`; `wrapping_…`; `to_bits` and `from_bits` of integers; integer `**`. **An untyped constant as a shift count** belongs here, since `x << 3` has one | Increment 1 | As increment 1's: each op and type at 0, 1, both limits and beside them, with results from Rust in 128 bits. Every pair of `i4`. `**` on both sides of 2^63, 2^64 and 2^127. Shift counts -1, 0, width - 1, width and the largest `u64`. Planted faults: a wrong width, `sar` for `shr`, a range check left out |
| **2. `match`, `for`, blocks** | Integer and `bool` patterns; loops; ranges without an object, also with untyped constants as bounds; the block counter. No program is refused for its blocks any more | Step 1, for the narrow types | Each kind of block of [section 9](#limits) at exactly 5,000 and at one more, and the empty `for`. The programs that increment 1 refused for their blocks now stop as in the seed. Loops to the last number of each type. The three range errors, and their order. Goldens show no counter where the bound is at most 5,000. A range that needs an object is refused with its place |
| **3. Globals and weak integers** | Two words, codes 17 and 18, both marks, `adapt`, `match` on a weak number; globals of all types so far | Steps 1 and 2 | The table of [section 10](#integers). Weak numbers out of an `if` in a global: into a type that holds them and one that doesn't, above `i64`, and by `/`. The order of initializers that print. Errors, 1,000 and 1,001 calls, and 5,000 and 5,001 blocks in one. The scan's rule for the second word of a global |
| **4. `f32` and `f64`** | Arithmetic, comparisons, `%`, conversions, constants, rounding, `sqrt`, weak floats. Left for step 5: `print` of a float, and every op whose error would show one. That is a float that becomes an integer, and a weak float that becomes an `f32` while the program runs | Step 3 and the SSE instructions | **Through `to_bits`, so it doesn't wait for printing.** Special values in every op, all NaNs counted as equal. The constants beside a halfway point. The largest integers into floats. The least numbers are kept. `round`, `floor`, `ceil` and `%` against the seed on random bits |
| **5. The text of floats** | `print` of `f32`, `f64` and weak floats, and the ops that step 4 left, with their errors | Step 4 | Every power of 2 of both types, the limits 1e-4 and 1e16, the smallest and largest numbers, random ones in each run, and 1,000,000 by hand in release |
| **6. Generated programs** | Increment 1's generator, with everything of increment 2 | Steps 1 to 5 | Two programs in every run, natively against the interpreter; each error below is dealt once; the list of covered forms against the table below; 100 and more by hand |

Each step also has goldens of its new forms, the scan and the third net of section 6 on all its texts,
planted faults, and the whole suite.

**What generated code calls,** beside the functions of increment 1. Steps 1 to 5 have settled their names, and those
of the later steps are a proposal that a step may change. The texts are the seed's, and may not differ (each run).
`rt.fail.small` is too narrow for the new types: `x * x` for a `u32` of 4294967295 is
18446744065119617025, which no `i64` holds, and `(-7)` as an `i8`, `** 30`, has more than 64 bits. So a
product of two `u32` has `small_u64`, and `**` is a function of the runtime that knows its result.

| Function | Message, after `runtime error: ` | Hint |
|---|---|---|
| `rt.fail.small`, `rt.fail.small_u64`, `rt.power.signed`, `rt.power.unsigned`. They share `outside(op, code, negative: bool, high: u64, low: u64)` inside the runtime | `` `op` overflows `T`: N is outside L to H ``, for any type and any N of up to 128 bits | One of the three below |
| `rt.power.signed`, `rt.power.unsigned`, for a power past 128 bits, and later a product past 2^127 - 1. They share `operands(…)` inside the runtime | `` `10 ** 40` overflows `i64`, which holds L to H ``. With two weak sides it names `i64` | The third below |
| `rt.power.signed` | `an integer can't be raised to a negative power: 2 ** -1` | `` convert to a float first, as in `f32(x) ** -1.0` `` |
| `rt.fail.shift_i64(count, code)`, `rt.fail.shift_u64(count, code)` | `` shift count 64 is out of range for `i64`, which has 64 bits: it must be 0 to 63 ``, or `a shift count can't be negative: -1` | None |
| `rt.fail.convert_i64(v, code)`, `rt.fail.convert_u64(v, code)`, for `convert`. For `adapt` and `global.get`, `rt.fail.convert(code, payload, to)` | `` can't convert 300 to `u8`, which holds 0 to 255 `` | None. With the mark of a bit operation: `` an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!u8(0x0F)` ``, with the name of the target type |
| `rt.fail.convert_float(bits, to)`. `bits` are always those of an `f64` | As in [section 10](#floats) | None |
| `rt.fail.adapt_float(bits, to)`, with `bits` as above | `` can't convert 1e300 to `f32`, whose largest finite value is 3.4028235e38 `` | None |
| `rt.fail.adapt_division(to)` | `` an integer computed with `/` can't become `f32`: integer division rounds toward zero `` | `` write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `f32(…)` ``, with the name of the target type |
| `rt.floats.near(x)`, `rt.floats.down(x)`, `rt.floats.up(x)`, `rt.floats.rem(x, y)`, for `round`, `floor`, `ceil` and `%`. All in `f64` | No error | |
| `rt.fail.range_open()`, `rt.fail.range_first_i64(v, code)`, `range_first_u64`, `range_last_i64`, `range_last_u64`. `code` is the type of the loop's variable | As in [section 7](#loops-over-a-range) | None |
| `rt.fail.blocks()` | As in [section 9](#limits) | There too |
| `rt.print.f32(bits)`, `rt.print.f64(bits)`, `rt.print.weak(code, payload)` | No error: they print as in [section 10](#floats) | |

**What step 2 settled:**

- A range has no home in the frame of its own. The backend reads its two bounds where they are, since a value never changes.
- A range that needs an object is refused where it is made. A `print` of a range is covered, also of one without a bound.
- The check for one more block of a `for` stands once, before the first step, behind the three checks of its range.

**What step 3 settled:**

- An initializer is a function of the program, and a root of the call graph beside `main`. Each limit is computed for each root by itself.
- The payload of a weak number is in `rax` and its code in `rdx`. In memory the code has the lower address.
- An op on weak numbers computes in two words in the generated code. Only `**` is a function of the runtime, `rt.power.weak(a_code, a, b_code, b)`.
- `rt.fail.weak(op, high, low)` reports every overflow but that of `*` past 2^127 - 1, which is `rt.fail.weak_product`. The other new reports are
  `weak_zero`, `weak_shift`, `weak_power`, `weak_negative_power`, `weak_first` and `weak_last`, all in `rt.fail`.
- An untyped constant that is less than -2^63 or more than 2^64 - 1 is refused with its place. Only IR written by hand has one.
- The mark of `/` is computed, but only a float looks at it, so no program could show it before step 4.

**What step 4 settled:**

- Between two ops a float is its bits in one word, in a home or in `rax`. An op computes in `xmm0` and `xmm1`, and no other `xmm` register is used.
- A float without a type is one word, like an `f64` (decision 372). A whole number becomes one only in a `global.get` or an `adapt`, and there the mark of
  `/` is an error. `convert` takes such a number.
- A constant without a type is rounded to an `f64` first, also where it becomes an `f32` (decision 370). The backend does that, so the program has only the result.
- Where a value that isn't a constant would do that, step 4 refused it. Step 5 compiles it, with a check.
- `round`, `floor` and `ceil` of a whole number are that number, with its marks.
- For a float without a type, the text of `rt.fail.adapt_division` has `` `a float` `` in place of a type, as the interpreter's has.

**What step 5 settled:**

- `rt.print.f32` gets the 32 bits with zeros above them. A float without a type goes to `rt.print.weak`, with code 19 and the bits of its `f64`.
- `rt.fail.convert_float` and `rt.fail.adapt_float` get the bits of an `f64`. The generated code widens an `f32` first.
- A float becomes a whole number with `cvttsd2si`, and the check comes after it. -2^63 as an `i64` is right only for the float with exactly
  those bits. For a `u64`, a first result below 0 is computed again from the number less 2^63.
- Only `adapt` and `global.get` check that a float without a type fits an `f32`.
- A constant that is no finite `f32` is converted while the program runs.

**The hint of an overflow** depends on the type T and the exact number N. These rules replace the table
of increment 1, and agree with it for its types:

| When | Hint |
|---|---|
| T has less than 64 bits, and N fits `i64` | `` convert to a wider type first, as in `i64(x)` `` |
| Otherwise, if `i64` or `u64` holds N | `` convert first to a type that holds it, as in `u64(x)` ``, or `i64(x)` for an N below 0 |
| Neither holds it | `` no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable `` |

### What increment 3 needs

**Five steps,** in this order, each with tests of its own. The functions of the runtime are written and tested
([record](../implementations/2027-01-01-runtime-floats-and-texts.md)), and sections 5, 6, 7 and 11 say what the code has to do.

| Step | What | Needs | Tests |
|---|---|---|---|
| **1. The runtime's objects** | `count.efe`, the one file that prints a change of a count; the allocator, joining, slices and the text of a value in the tables of `calls.efe`; the block for UTF-16 and the stubs for a console | Increment 2 | Everything of increments 1 and 2 as before. `primes.exe` grows, because each program then carries the allocator |
| **2. Who holds what** | The held set of each point; one row for each op that says what it takes and borrows, and an op without a row stops the backend; moves at a last use | Step 1 | The checker of [section 6](#who-holds-what-at-every-op), which doesn't know the held sets, on the IR of every test. No golden changes, since no program so far has an object |
| **3. Texts that live** | `str` in homes, variables, arguments, results and globals; `add`, `len`, `index`, slices, comparisons, string patterns; +8 of a constant text | Step 2 | The first net of section 6, on all tests. At exit no object is left. Appending 200,000 times takes about twice as long as 100,000. Two things change in goldens: +8 of a constant text, and functions that have a `str` which isn't a constant get the code that counts it, such as the drop of a parameter. The record lists each changed golden with its reason |
| **4. Making and reading text** | `format`, `convert` to `str`, `parse` for all types, `to_bits` of the narrow floats | Step 3 | Each form and each limit against the interpreter, and random ones in each run. A part of an f-string that calls a function with an f-string of its own |
| **5. Ranges with an object, and the console** | A `let mut` with a range, one that an `if` or a `match` gives, one in a global; `write_letters` and what goes with it | Step 3 | `let mut r = 0..3; for i in r { r = 5..9; print(i); }` prints 0, 1 and 2. The programs on a console of [section 11](#startup-and-exit) |

**A narrow float has no text yet** unless a precision is given, so `str(x)`, `print` and an f-string with one are refused with
their place, as narrow floats are everywhere before increment 8. `parse` and `to_bits` of them are covered.

### Every form of the IR, and its increment

| Increment | Ops | Built-ins | Constants, patterns, functions, types |
|---|---|---|---|
| 1 | `convert` between `i64`, `u64` and `u8`; `const` `call` `return` `if` `while` `condition` `yield` `local.get` `local.set` `unreachable` `print` `neg` `not` `add` `sub` `mul` `div` `rem` `eq` `ne` `lt` `gt` `le` `ge` | | Integer, `bool`, string (to print) and unit constants; item functions; known element types, `str`, `()`, `never` |
| 2 | `global.get` `convert` `adapt` `range`, one that has no object, `for` `match` `pow` on integers, `bitand` `bitor` `bitxor` `shl` `shr`. Without `f16`, `bf16`, `f8e4m3`, `f8e5m2` | `abs` `sqrt` `round` `floor` `ceil` `to_bits` `from_bits` `wrapping_add` `wrapping_sub` `wrapping_mul`, without the same four types | Float constants; patterns `a..b`, `a..`, `..b`, integers, `bool`, `_`; global initializers of the types so far, `str` and `()` too; `{integer}` `{float}`, `range` |
| 3 | `add`, `eq`, `ne`, `lt`, `gt`, `le` and `ge` on `str`, `index` of `str`, `convert` to `str`, ranges with an object | `len` `format` `parse`, `to_bits` of the narrow floats | String patterns |
| 4 | `list.new` `index` `index_set` `field` `field_set` `struct.new` `enum.new`, `for` over a list, slices of a list, `eq` and `ne` on lists, structs and enums with fields | `push` `pop` `insert` `remove` `last` `concat` `chars` | Variant patterns; struct, enum, list types, type variables; bounds `eq` and `key`; globals of these types |
| 5 | `map.new` `array`, and `index` `index_set` and slices of D11's tensors | `get` `has` `keys` `values` `read_text` `read_bytes` `write_text` `write_bytes` `bytes` `from_utf8` `from_utf8_lossy` `print_text` | Map types, also in globals; `u8` and `bool` tensors of rank 1, also in variables, parameters and `Result` |
| 6 | Nothing new is known | | |
| 7 | `check` `check.call` `call.method` `field %u.?f` `field_set %u.?f` `and_then` `or_else` | | `unknown`, unknown element types; reasons `annotation` `scalar_logic` `dropped_tail` `dropped_return` `field` `return` `item`; bounds `float` `int` `number` |
| 8 | `dim` `matmul` `and` `or`, `pow` on floats, and the forms of 2 for `f16`, `bf16`, `f8e4m3` and `f8e5m2` | `exp` `log` `sin` `cos` `tanh` `relu` `gelu` `sigmoid` `softmax` `sum` `mean` `max` `min` `norm` `argmax` `zeros_like` `ones_like` `finite` `transpose` `reshape` `zeros` `ones` `expand` `maximum` `minimum` `cross_entropy` `embed` `unembed` `load_idx` `load_bytes` | Option `axis`; all tensor types, element-type and rank variables, known, unknown and named sizes; reasons `loaded` `loaded_bytes` |
| 9 | `layer.new` `dim.unbound` | `normal` `uniform` `randint` `sample` `parameters` | Options `mean` `std` `low` `high` `temperature`; methods, member initializers; members `param` and `buffer`; layer and `own` types |
| Later | `grad` | | |

`argmax`, `len`, `eq` and `convert` on the small tensors of D11 come in 5, and on all others in 8.
**D11 in full,** as the compiler's own source uses it: `array`, `index`, a slice, `index_set`, `len`, `eq` with one `u8`, `convert` from
`bool` to `u8`, `argmax`, `bytes`, `from_utf8`, `read_bytes` and `write_bytes`. `index_set` has to write in place, also when the tensor goes
through a function and comes back: `pe/buffer.efe` makes the whole `.exe` that way, and a copy each time would be quadratic.
`and` and `or` stand only for `&&` and `||` between tensors. Between two `bool`s these are an `if`
in the IR (run separately).

### What self-compilation needs

Counted on 2027-01-01 from the IR of the compiler's own source at c584219, and read for what changed since. Nothing of it was compiled.

| After increment | IR reader, of 210 functions | Backend, of 511 | All that `efe build` runs, of 724 |
|---|---|---|---|
| 2 | 8 | 21 | 56 |
| 3 | 31 | 80 | 152 |
| 4 | 119 | 354 | 496 |
| 5, maps only | 195 | 495 | 688 |
| 5 | 210 | 511 | 713 |

Functions with everything that they call and every global that they read. The last 11 use `max`, `min`, `zeros` and `i64` tensors, in seven places of the
assembler and the `.exe` writer. Those places change in the source, so increment 6 doesn't wait for increment 8.

- **Maps come first in increment 5:** they alone hold back 76 functions of the IR reader.
- **A part that is written back has to move,** as in `st.x = f(st.x, …)`. Otherwise the backend copies the text of a function at each op.
- **Input.** `compiler/build.efe` gets the IR of the program and of the runtime as argument texts. A process of Windows can't be started with texts of that size: the
  compiler's own IR has 2.5 MB. So the compiled compiler needs an entry that reads files, as `backend_check.efe` has one. To be designed before
  increment 6.
- **Increment 6 has two steps:** the same bytes from IR to assembly text with `backend_check.efe`, and then the assembler and the `.exe` writer too.

## 13. What was checked

Everything ran on one machine: Windows 11 build 26300, x86-64 with AVX2, other work running beside
it. "The seed" is the release build of 17c4f1f, but of a24b0b4 in the rows for the model of section
6, for the third net, and for pipes, paths and `randint`, and in the last row of 20619d9,
whose source is that of `main` at d9fe969. **Not run anywhere:** Linux, macOS,
another processor, a debug build of the seed. The one exception is the model of 2027-01-01: the interpreter's output for it
comes from a release build of db1c45f on Linux, on GitHub.

**The assembly in this document.** A script copied it from the files that were run, changed its
syntax to Microsoft's (`ml64` 14.44), and linked it with a throwaway runtime in C. This shows what
the code does. It doesn't show that Efe's assembler or `llvm-mc` accept the listings, since `ml64`
reads another syntax and may choose other encodings.

| Checked | How | Result |
|---|---|---|
| `total`, `squares`, `twice`, `count`, `at` as one program | Run against `efe run` | stdout, stderr and exit status equal, and no object left alive |
| The call limit | `down(999)` and `down(1000)`, by hand, against `efe run` | Equal, with the notes |
| The unwind record | `dumpbin /unwindinfo`; a stack walk from 1,000 calls deep | As in section 7; 62 frames of the 62 asked for |
| Stack probes | Frames of 4,080 to 65,984 bytes, up to 901 calls, with and without probes | As in section 8 |
| The stub for `WriteFile` | Run with stdout, a pipe that doesn't wait, a full one, a closed one, a wrong handle, and 0 bytes | 13, 3,000, 0, -233, -7 and 0 |
| The processor check | Run | AVX2 found |
| The direction flag | Read when a program without C's runtime starts, after `WriteFile` and after `VirtualAlloc`; and once set by hand, to see that the probe notices | Clear, all three times |
| The chain of dead objects | C, 1,000,000 nodes | All freed, all tags right |
| **The rules of section 6**, as a model in Python that chooses the steps, and a checker that sees only the steps | Every way through the 780 functions of 79 IR files: the goldens, the IR reader and own programs, with 1,101 `return`s | Nothing left, dropped twice, or read when empty |
| The same model with real counts on a heap, against `efe run` | 31 programs; the IR reader itself, on six IR files; 1,600 random programs that share, change, branch, loop and return early, with map keys made at run time. In 1,000 of them the whole object is also read while a part is out, and in 500 of these an old value goes back into its variable, whole or in part, also in loops and behind an `if` (seeds 51 to 56, 71 to 75 and 82 to 86, 3,200 runs, with the seed of a24b0b4). Each with parts taken out of their places and without. Also the 45 programs of the fifth check that the seed gets wrong | The same output, and no object alive at exit. Where the seed is wrong (four of the 31, 103 of the random ones and the 45), the output with parts taken out is the same as without. Nothing but the three things of section 6 ever met the 0 of a part that moved out. The copy met it 1,093 times, all in the 1,000 programs. The reader's writes met it 26,011 times on one file of 31 KB |
| That the model can fail | Each rule of section 6 left out: values that nothing reads, `f(x, x)`, the left side of `and_then` deciding, a binding of `match` loaded after its enum was dropped, an enum dropped after the whole `match`, the list of a `for`, a part of a shared struct, an op that gives back its operand. And 90 planted mistakes: a wrong test for 0, a copy that keeps the 0, an old value that goes back whole or in part and counts as no read, a key without its count, one operand in the wrong column, a type taken as one without a count | A fault for each rule and for 88 of the mistakes. In the other two the value has no count: a `bool` in an untyped variable, and a constant text |
| That it notices a mistake with a part, a key or an operand | 76 mistakes, one at a time, in three programs: nine with parts and keys, such as a write that forgets the old part, or a `remove` that forgets the key; 61 operands of 30 ops in the wrong column of section 6's table; six kinds of types taken as ones without a count | The run faults or leaves objects each time. The checker of the steps sees none of the 76 |
| A write over a part that moved out | The listing of section 6 in assembly, six passes of a loop: a struct held once, one that becomes shared, and without the test for 0 | Right with no copy, right with one copy, and an access violation |
| The table of linear loops | Items copied by the model at 200 and 400 passes, for 16 loops | Linear as the table says. `a[i].xs` is not, and neither is `match` if the enum is dropped after it, nor `let w = p;` if `w.a` is used |
| **The model of 2027-01-01,** with parts taken out across branches, loops, `match`, `and_then` and `return`, with marked entries, blocks that move, and nodes with a count | 2,362 random programs, each with parts taken out and without, 8 written by hand, and the IR reader on 15 IR files, against `efe run`. The steps of 1,807 functions of the compiler's programs and 195 of the IR tests through both checkers | The same output, no object left, and nothing wrong in the steps. On an IR file of 49,620 bytes 44,801 parts moved out |
| Its loops | 46 loops at 200 and 400 passes | 36 linear and 10 not, exactly where the interpreter copies nothing |
| That it can fail | 29 planted mistakes, 13 in the analysis and 16 in what the ops do with counts, and 4 in the second checker | The run notices all 29. The second checker notices the 13 of the analysis, and can't see the other 16. With each of the 4 it misses a wrong program or refuses a right one |
| The design of 2027-01-01, by a second reader with a model of its own | 28 programs by hand and 8,300 random ones, 8,000 of them with 77,323 parts taken out, against plain values and not against `efe run`; 598 of them as IR text in the model above; five more planted mistakes in that model | No fault, nothing left and no difference. All five were noticed. It found what the text didn't say: when a path is no place read, and what a `for` keeps of a range with an object |
| The second net for counts | A script, on 204 ways to reach a count, to free an object, to change or copy `rsp` and `rbp`, to change what is saved at `[rbp]`, to store below the frame, to print a second prologue, to leave a line of it out by a jump, to run into the next function, to print another stack probe than `N` needs, to store above the frame, or to put bytes into `.text`; ten where a mark or a name excuses too much; 62 harmless pieces; the 397 lines of listings here, 2,303 lines of the files they come from, and from increment 1 as it stood on 2026-12-25 `raw.s`, two expected texts, and the whole text of a program with its runtime, 4,694 lines | All 214 found and nothing harmless. In the listings and in increment 1 only the places of the list. In the files also a test's own kernels, which aren't on the list, its calls of Windows and of the stub, and an older report that stored `rbp` in a variable. One more expected text of increment 1 has `raw.frame()` in a function of its own, which is found. The checker's 47 lines: 42 found. The other five are an address moved by another instruction, four times, and `call rax` |
| The ways through a function | 120,000 right functions with one to four random changes each. Those that the scan accepts were walked on every way, with the numbers of `rsp`, `rbp`, `rcx` and `rax` | 5,461 accepted, and none returns wrongly, writes outside of its frame or runs off its end. Before the last rules it was 392 of 8,930 |
| The test on the backend's source, for marks | The same script, on four small files made up for it, since there is no source yet | A mark in the wrong file found, four times. One put together from pieces isn't |
| The third net for counts | A script, on 42 right functions in Efe on `raw`: a `push`, an allocator, a hash, output, reading, `remove`, layout tables, a tensor's numbers, two kernels, the last byte of a text, the places of a report, a new object, also in a block from a free list or a chunk, a helper that calls `drop`, and a copy and a walk with a part that is 0. Also on the runtime of increment 1 as it stood on 2026-12-25 | All accepted, with `plain` and `numbers` each in its own files |
| The same with a mistake | The 14 earlier ones, 25 of the checker's and 49 more, each in a file that may call `plain`, `numbers`, `fresh` and `link`, and in one that may not | In the file that may: 14, 19 and 27 found. In the other: 14, 20 and 33. What passes is on the third net's list in section 6 |
| Pipes that don't wait, the path of a module, and `randint` | Six programs on a full pipe and 20,000 lines through three pipes with a reader, 300 lines with a reader that comes late, beside a program in C; 26 spellings of the entry's path; 50 numbers against a version in Python | As in sections 11, 9 and 10. An entry in a root was only read, and no native program was run on a pipe |
| The two-word accumulator | 3,003 rows against Python's integers | All right |
| The `matmul` kernel | 32,000 elements against a plain loop in C | Same bits |
| The vector forms for rounding to `f16` and `bf16`, and `relu` | The same operations from Rust, against the seed's `round.rs`, 16,524,288 values, and the rule for `relu` | None different |
| `max`, `min`, `maximum`, `minimum` as in section 10, `f32` and `f64` | In assembly against the rules in C: 64 pairs of special values, and 4,680 rows of one to four, in lanes; the pairs one at a time too | None different. With the operands of `minimum` exchanged, 128 were |
| Where a sum starts | Rust, `f32` and `f64`, 16,104 rows of one to four special values: from the first term, from `-0.0` and from `+0.0`, for `sum` and the terms of `norm`, `softmax` and `cross_entropy` | From `-0.0`, none different. From `+0.0`, only sums of nothing but `-0.0` |
| The kernel for `bf16` | The listing in assembly against the rule of `round.rs`, written by its definition in C: every `f32`, 4,294,967,296 values with all 16,777,214 NaNs, bit for bit. The program saves `xmm6` and `xmm7` around the kernel, which an earlier one didn't | None different |
| The fixed NaN and the least numbers | `convert` in the seed from `f32` and `f64` to each narrow type; `vcvtps2ph` and `cvtsd2ss` on this processor; MXCSR at the start of a program without C's runtime | As the table of section 10; `1f80` |
| The integer rules of section 10 | A model on 64-bit words against exact integers in Python: 8 ops for every pair of the nine types, `neg` and `abs`, at the edges, 243,040 results | None different. With the text of the first version, 11,819 were |
| Integers to `f32`, `f64` and `bf16` | The steps of section 10 in Rust, 3,001,927 integers with those beside every halfway point | None different. Through the nearest `f64`, 84 of the `bf16` ones were |
| Constants beside a halfway point, all six float types | 30 constants and `parse` of the same digits in the seed, against exact fractions in Python. What the way through `f32` or `f64` gives, also run | All right. Through another type, 18 of the 30 are wrong |
| The shortest text of a narrow number | All 64,631 positive finite numbers, each candidate read once and through `f64`, in Python | The same text |
| `near`, `floor`, `ceil` | Every `f32` in Rust; 60,014 `f64` in Efe | None different |
| The table of AVX2 and F16C forms | Each of its 51 example lines assembled with `ml64` and read back with `dumpbin`. **`llvm-mc` 22.1.2 in CI** ([#42](https://github.com/mertefesensoy/efe/pull/42), a probe that never merges, at commit 989dd7d), its bytes compared with those worked out from the processor manual | All accepted, all bytes equal |
| Powers, mixed integer types, weak integers, and which error of a tensor comes first | In the seed, each example that section 10 marks as run | As in section 10 |
| Empty containers | 16 programs in the seed that pass one, through untyped code, to a place of another item type. For enums and bare names, the second check ran about 50 and a separate run 27 more. For the names of structs, enums and layers, with and without brackets, another 168, with the seed of a24b0b4 | As in section 5 |
| The size of a list that grows | Worked out by a script, for items of 1, 8 and 16 bytes and five first lengths | 12,582,912 bytes at most for a million `i64`, and 1.05 items copied for each |
| `raw.text` and `raw.node` | Type-checked and lowered by the seed | As written |
| Map lookups through `unknown` | 31 one-line programs in the seed: numbers, weak numbers, lists, enums, ranges and empty maps as keys | A wrong key was found if the map held an equal number, which decision 305 has changed since. For F16, 198 pairs of map and key were run separately |
| Weak lists at typed places | Five kinds of place, in the seed | Converted at each |
| Every Efe example, and the IR quoted | Type-checked, run and lowered with the seed | |
| Layout sums, frame sizes, instructions against the tables, every IR form against the increments | A script, which was seen to fail for a wrong entry of each kind. It compares kinds of operands (register, memory, number), not their sizes, and for moves between register classes, conversions and jumps only the name. | |
| **After the review:** what sections 4, 5, 6 and 10 now say of large weak integers, `@` past 128 bits, map keys, two sizes for one parameter, and F19 | 61 small programs in the seed of 20619d9, each compared with what the text said | All as it said. F19 is corrected since. The checks above weren't repeated, and their figures belong to the seeds named there |

**What the model of section 6 leaves out.** It takes parts out where `moves.rs` does, except where
the seed moves with a check. It knows the test for a part of two words, not their layout. Its type nodes only tell lists,
maps, numbers, strings and declared types apart. It knows no limits and few conversions, and it stops where the seed reports a runtime error. **An earlier
version of the model** passed over a 0 wherever it met one, and its map keys were plain Python
values without a count. So it couldn't show that a write has to expect a 0, and has to drop a key
that the map has already. The second independent check found both. **The next version** shared a part
if the whole object was read before the write, so it never showed that a copy can meet the 0. The
fourth check found that with a model of its own, which also takes parts out before branches. **The
one after that** took `p = w` for no use of `w`, as the seed does, so it brought the 0 back. The
fifth check found it. This version takes the part if other parts are read or written in between, and
shares it if an old value goes back. **Most goldens were checked on their steps only,** because they
have no `main` or use tensors, layers, `grad` or conversions that the model doesn't run. Two
programs that it did run are left out of the 31, since their output differs for reasons without a
count in them: `int_floats.efe` needs whole-number constants rounded to `f32`, and a probe for F14
stops at the limit of 1,000 calls.

**Assumed:** Microsoft's documented forms of epilogues, the names of Windows functions, 1 MiB being
enough for Windows' own frames, 4 cycles for an addition, and that programs written this way are
fast enough before there is a register allocator. **The costs in nanoseconds** come from a small
Rust program on a busy machine and are good for comparing, not for planning.

**Where native programs differ from `efe run` on purpose:** the stack error of section 8 becomes a
refusal by the compiler; NaN patterns; the wording of rare Windows errors; and `--seed`, which is an
option of the compiler here ([section 14](#14-decided-questions-risks-and-where-to-look)). **Two more
are for good:** a pipe that doesn't wait, and a stderr that can't be written
([section 12](#12-instructions-and-increments)).

## 14. Decided questions, risks and where to look

### Questions the owner has decided

| Question | Decision | Reason |
|---|---|---|
| **How does a native program get its random seed?** `efe run --seed N` sets it, and the default is 0. | An option `--seed N` of the compiler, stored in the program. The default is 0. | The program's own arguments stay its own, and runs can be repeated |
| **What is the sum of nothing?** | `0.0`, and a sum starts from its first term (F12, section 10) | `-0.0` came from Rust's own `sum`. Only empty sums change |
| **Which of two equal numbers wins?** | The first, in `max`, `min`, `argmax`, `maximum` and `minimum` (F13, section 10). The seed gets an explicit comparison | Rust's `f32::max` doesn't promise which zero it gives, and on Linux it gave the other one |
| **Should `sum`, `mean` and `norm` without `axis` add in lanes?** The serial order can't use vectors. | Not now. Decided again in increment 8. If the order changes, the interpreter and native code change in the same PR | By then the cost can be measured |
| **Is a key of another type in a map an error if the map holds an equal number?** Only untyped code can ask | Yes, always. A lookup takes the keys that `index_set` could store (F16, section 5) | Otherwise it depends on what the map holds whether a program stops |
| **What may become a float when a weak integer came from a division?** | What `convert` makes of it, and what any op gives that isn't on the list of F18 (section 4). The seed stays | A program that runs today keeps running |
| **Is a user's own module `raw` refused?** | No, it is an ordinary module (section 3) | Refusing it later would break programs, and allowing it costs nothing |

### What increment 1 changed

The plan for increment 1 (`docs/implementations/2026-12-24-backend-increment-1.md`, which comes with it) departs from the
reviewed version of this document in 16 points, under these numbers. **The owner accepted all of
them on 2026-12-24,** and the text above has them. Eight change the design:

| | Before | Now | Why | Changing it later costs |
|---|---|---|---|---|
| **1** | The runtime's call graph has no cycle (sections 8, 9) | Calls of `rt.fail.internal` are left out of that check. A flag at +40 ends a second one, with a text of its own | Its report uses functions that have checks too, so the old rule can't be met | Low: one function |
| **2** | A module is shown as `geo/shapes.efe` (section 9) | `mod\geo\shapes.efe`, as the seed shows it on Windows | Reports are compared byte for byte | Low: the driver |
| **4, blocks** | Only calls more than 4 blocks deep in functions on a cycle are refused (section 12) | The smaller of `1,000 · c + B` and `1,000 · m + b` is at most 5,000, by one walk over the whole call graph (sections 9, 12) | A program that the seed stops would run on | Low. The refusal ended with increment 2, and the bound now says where the counter is left out |
| **4, stack** | `main`'s frame counts once, and the text leaves open what lies behind a recursion (section 8) | `F` + `P` + `D` + 2^20 by the same walk. `main`'s frame counts like any other if anything calls it | A `main` with 9,000 computed values that calls itself would be accepted and crash | Low |
| **6** | An op that isn't covered stops the backend anywhere (section 3) | Only in functions that the program reaches, and only those are printed. Types without an op, and any global in increment 1, are refused too | The others never run. A global always does | Low |
| **11** | Nothing | How the backend cuts `raw.s`, and which names and labels it may have (section 11) | Two files would use the same label, and nobody would print the unwind tables | Medium: every function in the file |
| **12** | One text, for an op that isn't covered (section 3) | The texts of the other refusals and of an internal error (sections 3, 9) | They were missing | Low |
| **13** | Nothing | An option for tests: a larger frame for a function, by its name (section 12) | A real frame of that size takes minutes to compile | None |
| **14** | Nothing | A table of section 9 without an entry gets one of zeros (section 12) | The contract asks for bytes behind every label | None |

The other eight say what comes later, or correct an error:

| | What | Where |
|---|---|---|
| **3** | +8 of a constant text is 0 until increment 3 | Section 12 |
| **5** | `and` and `or` aren't in increment 1, since they arise only between tensors. An error of this document | Section 12 |
| **7** | An error of stdout is given by its number until increment 5. **A known difference from the interpreter** | Section 12 |
| **8** | Arguments for a `main` without a parameter are ignored until increment 5. **A known difference from the interpreter** | Sections 11, 12 |
| **9** | The first net for counts comes with increment 3 | Section 12 |
| **10** | The prelude's text comes with increment 4 | Section 12 |
| **15** | A bare number in an example of increment 1, as in `print(n: 4)`, needs increment 2. An error of this document | Section 12 |
| **16** | `and 1 more call`, without the `s`. An error of this document | Sections 9, 12 |

**Three more known differences belong beside 7 and 8,** found after the plan: letters outside ASCII on
a console, until increment 3; and for good, a pipe that doesn't wait, and a stderr that can't be
written (sections 11 and 12).

### What `main` decided after the review

The review read this text as it stood at f41bc70. `main` has decided more since, up to the freeze of
`efe-ir 1` and, from 348 on, for increment 2. The numbers are those of `memory/MEMORY.md`.

| Decision | What it says | Here |
|---|---|---|
| 305 | A lookup takes the keys that a write could store | In [section 5](#5-layouts). The rule was here already, and the seed has it now |
| 308 | Types are compared at any depth, and without recursion | To work in with increment 7. The backend's own walks over types come from increment 4 on (layouts, `==`, printing, freeing). It runs in the interpreter first, with its 1,000 calls, so for deeper types they need a loop too |
| 309 | `matmul` and `unembed` add to `0.0` | Was here already ([section 10](#10-numbers)) |
| 310, 311 | `==` of two maps looks for all keys first. Then it compares the values in the left map's order, each one completely before the next. Keys compare by what they hold, not by the types they carry | To work in with increment 5 |
| 312 | `remove` of an `unknown` prints `unknown` and takes any key. A container of the wrong kind is a proper error | To work in with increment 7 |
| 313 | The value alone decides whether a weak integer is an `i64` or a `u64` | In sections [4](#4-values) and [10](#10-numbers), needed from increment 2 on |
| 314 | Weak arguments, and weak items of containers, settle an element type `E` together, and then have it | To work in with increments 7 and 8 |
| 315 | `@` on integers is exact, and its error names the exact number | **The rule here is out of date.** [Section 10](#exact-integer-sums) says what increment 8 has to meet |
| 348 | `**` on floats comes with increment 8, after the math functions and the interpreter's switch to them | In sections [10](#floats), [11](#constants-of-the-runtime-from-increment-8-on) and [12](#the-increments) |
| 349 | The SSE instructions of increment 2 come in a pull request of their own | In section 12 |
| 350 | A range that needs an object is refused until the increment that brings it | In [section 7](#where-a-range-is) |
| 351 | Increment 2 comes in six steps, and copies the interpreter where this text was silent | In sections 4, 7, 9, 10, 11 and [12](#what-increment-2-needs) |

### Risks

| Risk | What limits it |
|---|---|
| **A wrong held set** frees an object that is still used, or never frees one. It is the most likely serious bug. | The checker of section 6, on the steps of every function. The test build: no object may be alive at exit, on every program, and freed blocks are overwritten. A model of the rules has gone through both ([section 13](#13-what-was-checked)). |
| **The port of `moves.rs`** misses a case, and a loop becomes quadratic without any wrong result. | Each row of the table in section 6 is timed at two sizes. The count of copies is compared with the seed's own. |
| **The runtime is the largest part,** and its `raw` code can't run in the interpreter. | As much as possible is Efe on plain values. The rest has the test build, and the comparisons of each increment. |
| **232 error messages** drift from the seed's. | Each message gets a program that provokes it, run in both. A new `Fail::new` in the seed without one fails a count in the tests. |
| **Code size and speed.** Every value goes through memory, and an early `return` repeats drops. | Accepted until self-compilation. Then a register allocator, with this text as its reference. |
| **Self-compilation on the interpreter** may take long: reading and reprinting a 909 KB IR file took it 14 s. | It is needed once for each change of the backend. Increment 5 shows the real cost early. |
| **Memory that is freed serves one size only** (section 11). | Measured with increment 6. Blocks can be merged later without touching anything else. |
| **Threads** need counts that are atomic for shared objects, state for each thread, and another scheme for the dead chain. | `count.efe` is the one place for the first. The runtime's variables are reached through `raw.state()`. |

### Where a reviewer should look hardest

1. **Section 6, the table of taken operands and the rule for each step.** The model found no way
   that forgets an object or drops it twice, but it follows this table. Is an op in the wrong
   column? And is there a part that is taken out of its place, and then read before it is refilled,
   in code that isn't one straight piece?
2. **Section 4, P1 and the empty list:** typed code trusts its step only after the bounds check. Is
   there an op on a `list[i64]` that reads storage without one, when the list carries nothing or
   something else?
3. **Section 6, the tests for counts:** can a count be read or changed outside `count.efe` without
   any of the three nets seeing it, other than in the ways that section 6 names?
4. **Section 7, one unwind record for every frame.** This was tried at every instruction of three
   functions and held. Is there a shape of function that they don't have?
5. **Section 8, the threshold:** `N` + 8 ≤ 4,096, and whether the runtime's deepest path plus 1 MiB
   is a safe rest.
6. **Section 9, the block limit:** the claim that no program can have more than 5,000 blocks open if the
   smaller of `1,000 · c + B` and `1,000 · m + b` is at most 5,000, so that nothing need be counted.
7. **Section 10, the order of additions:** is any reduction missing, and does a lane anywhere touch
   two terms of one result?
8. **Section 10, exact sums:** the bounds for one word. How `@` adds past 128 bits isn't designed yet.
9. **D10:** arguments on the stack are simple and slower than registers. Is there a reason to regret
   it that a whole-program compiler can't fix later?

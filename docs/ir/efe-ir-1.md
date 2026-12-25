# `efe-ir 1`: the Efe IR text format

**Status:** frozen on 2026-12-25. A new, a removed or a changed form needs
`efe-ir 2`, and so does any changed meaning. In this file only the wording
may still get clearer ([section 13](#13-versions)).

`efe ir <file.efe>` prints a checked Efe program in this format. This
document is meant to be enough to write a reader without reading the Rust
seed. It covers every line form, the token and type grammar, the meaning
of each operation, the locations, and the facts a reader derives rather
than reads.

Every IR example is copied byte for byte from a golden under
`crates/efe_ir/tests/` (`programs/`, `modules/` or `snapshots/`), and
`crates/efe_ir/tests/spec.rs` checks that each one still is.
`crates/efe_ir/tests/inventory.rs` checks that every form has a golden and is
named here, and that types that differ print differently.

## 1. Notation

Grammars use ISO EBNF:

- `"x"` is literal text, `,` joins items, `|` separates alternatives,
  `[ … ]` is optional and `{ … }` repeats zero or more times;
- `SP` is exactly one space (U+0020), and `NL` is exactly one line feed
  (U+000A);
- `Nat` is one or more ASCII digits, with no leading zero unless it is `0`;
- `Digits` is one or more ASCII digits;
- `Ident`, `Name`, `Member`, `Value`, `Slot` and `Integer` are tokens of
  [section 4](#4-tokens). `Indent(d)` is 2 * d spaces, and `Regions(d)` is what the
  table of [section 8](#8-bodies) gives for the op;
- in a string, `Char` is a character that [section 10](#10-constants) doesn't
  escape, and `Hex` is lowercase hexadecimal digits with no leading zero.

Every number outside a constant and a pattern (a line, a column, a value's
number, a slot's suffix, a dimension, a coefficient with its sign) fits in an
`i64`.

The grammar describes the canonical text only, and section 2 makes that
the only accepted input.

## 2. Encoding and accepted input

A file is UTF-8 without a byte-order mark. Every line ends in `NL`,
including the last, and there is no carriage return, no tab, no trailing
space and no comment. Spaces appear exactly where the grammar puts `SP` or
indentation.

A reader accepts only these canonical bytes (decision 234). When input
breaks a rule, the reader's error names what it found (a byte-order mark,
UTF-16, a CR or CRLF, or a tab) and points to `efe ir <file> -o <out>`.

**Producing reader input.** Run `efe ir <file.efe> -o <out.ir>`. It writes
the exact bytes. Windows PowerShell 5.1's `>` re-encodes stdout as UTF-16
with a byte-order mark, so its output is not reader input. `-o` writes
through a temporary file beside `<out.ir>` and replaces `<out.ir>` only
after a successful write, so a failed check or write leaves an existing
file as it was (decision 237).

## 3. File structure

```ebnf
File    = Header, [ NL, Decls ] ;
Header  = "efe-ir 1", NL ;
Decls   = Layouts, { NL, Global }, { NL, Function }
        | Global, { NL, Global }, { NL, Function }
        | Function, { NL, Function } ;
Layouts = Layout, { Layout } ;
Layout  = Enum | Struct | Layer ;
```

- **Header.** The first line is always `efe-ir 1`. A reader rejects a file
  whose first line differs, naming a missing header or an unsupported
  version.
- **Empty module.** A module with no declarations is exactly
  `efe-ir 1` and `NL`: 9 bytes, with no blank line (decision 238).
- **Blank lines.** Otherwise one blank line follows the header. Layout
  lines follow each other with no blank lines between them. Each global and
  each function is preceded by exactly one blank line, except where it
  comes straight after the header's blank line. There are no other blank
  lines.
- **Order.** Layouts come first: the prelude's enums that the program uses, in
  the prelude's order, then structs, then the program's enums, then layers, each group in
  source order. Then globals in evaluation order, so dependencies come
  first. Then functions: the prelude's functions in the prelude's order,
  then the program's in source order. A global's initializer appears only
  inside its `global` block, never as a separate function. Where a program has
  modules, source order takes each file after the ones it imports, and the entry
  file last. The text doesn't list the imports, so a reader checks only the order
  of the groups.

```efe-ir
efe-ir 1

enum @std.Option[type T] { Some(v: T), None }
struct @Tagged[type T] where T: eq { tags: list[T], n: i64 }
struct @Names { xs: list[str] }

fn @same[type T](%a: T, %b: T) -> bool where T: eq @14:1..16:2 {
  %0 = eq %a, %b : bool @15:5..15:11
  return %0 @15:5..15:11
}
```

## 4. Tokens

| Token | Form | Examples |
|---|---|---|
| Item name | `@` then a name | `@same`, `@std.Option`, `@geo.shapes.Shape` |
| Member name | `@` then an item's name, then `::` and an identifier, once or twice | `@Lin::forward`, `@Lin::init::b`, `@std.Option::Some` |
| Value | `%` then a parameter's name, or `%` then `Nat` | `%xs`, `%self`, `%10` |
| Slot | `$` then a name, optionally `.` and `Nat` | `$x`, `$x.1` |
| Location | see section 5 | `@15:5..15:11`, `@std:186:12..186:18` |
| Integer | `[ "-" ], Nat`, but never `-0` | `0`, `-1`, `48` |
| Float | see section 10 | `0.1`, `1e-5`, `3.0` |
| String | `"` … `"` with escapes, see section 10 | `"step "`, `""` |
| Word | the fixed lowercase words of the grammar | `fn`, `const`, `own`, `where`, `type` |

**Names.** An item's name is one or more identifiers joined by `.`: the
parts of its module's path, if it isn't the entry file's, then the item. The
prelude's module is `std`. `::` comes before a member of an item (decision 250):

- `@Lin::forward` is method `forward` of layer `Lin`;
- `@Lin::init::b` is the initializer of its member `b`;
- `@Shape::Circle` is variant `Circle` of enum `Shape`.

A layer's line names each of its functions this way, and every function with a
`::` is one that its layer's line names.

So a layer `Lin` with a method `forward` and a module `Lin` with a function
`forward` have different names, `@Lin::forward` and `@Lin.forward`:

```efe-ir
  %14 = call @geo.shapes.Lin::forward(%12, %13) : f32 @9:11..9:36
  %15 = const 3.0 : f32 @9:50..9:53
  %16 = call @geo.shapes.Lin.forward(%15) : f32 @9:38..9:54
```

Identifiers are Efe's: a letter (Unicode Alphabetic, other than a superscript or subscript
letter), `_`, `∇` or `∂`, then any of those, ASCII digits, the subscript
digits `₀`–`₉` and subscript letters. A name ends at one of `SP`, `NL`, `(`,
`)`, `[`, `]`, `{`, `}`, `,`, `:` or `.`. A reader checks the ASCII characters
before that: letters, digits and `_`, and no digit first. It need not classify
the others, which would take Unicode's tables, but rejects a control character
and the invisible ones of [section 10](#10-constants).

**Distinct names.** No two layouts of a file have the same name, nor two globals,
nor two functions. The same holds for the fields of a struct or a variant, the
variants of an enum, the members of a layer, its methods, the parameters of a
function, and the variables in one pair of brackets. So a name stands for one
thing where it is used.

**`@` tokens.** An `@` begins either an item name or a location:

- `@` followed by a digit is an entry-file location;
- `@` followed by a name and then `:` and a digit is a labelled location;
- anything else is an item's or a member's name.

`global @G: …` is a name followed by `:` and a space, and `@Lin::forward` a
name followed by a second `:`. Neither is a digit.

**Value names.** A parameter's value is `%` and its name. Every other value
is `%` and a number. Values are numbered from 0 within each function, or global,
in the order the text defines them, counting op results, `for` variables and
match-arm bindings. An op with regions defines its value on its own line, so that
number is lower than those in its regions.

**Where a value can be used.** From the op after the one that defines it to the end
of the region it is defined in, the regions inside included. So an op's own regions
can't use its value. A parameter can be used in the whole body, a `for`'s variable
in the loop's region, and what a match arm binds in that arm's region.

**Slot names.** A slot is `$` and its variable's name. A second slot of
the same name is `$name.1`, a third `$name.2`, numbered in declaration
order. A function or global uses only the slots its body declares.

```efe-ir
  local $x: i64
  local $x.1: i64
  local $x.2: str
```

## 5. Locations

```ebnf
Location = "@", [ Label, ":" ], Pos, "..", Pos ;
Label    = "std" | Name ;
Pos      = Nat, ":", Nat ;   (* line, column *)
```

| In IR | Source looked up |
|---|---|
| `@line:col..line:col` | The entry file supplied with the program. |
| `@foo.bar:line:col..line:col` | `foo/bar.efe` under the entry file's directory, found with G4's case-exact lookup (decision 215). |
| `@std:line:col..line:col` | The toolchain's matching `std/prelude.efe`. |

**Coordinates.**

- Lines and columns are 1-based.
- A column counts Unicode scalar values, not bytes.
- The first position is the first character of the source range, and the
  second is the position just after its last character, so the end is
  exclusive.
- The label of a function's or global's location is its module's path, the part of
  its name before the last `.` that isn't after a `::`. Without one it has no label.
- An LF ends a line, a CR followed by LF ends a line once, and a lone CR
  ends a line.
- A byte-order mark at the start of a file is not counted.
- The first position isn't after the second. An op's location has the label
  of its function's or global's and lies inside it.
- When a source file is unavailable, a reader keeps the label and the
  coordinates, and can report the location without drawing a snippet.

```efe-ir
fn @std.contains[type T](%xs: list[T], %x: T) -> bool where T: eq @std:183:1..191:2 {
  for %0 : T in %xs @std:185:5..189:6 {
    %1 = eq %0, %x : bool @std:186:12..186:18
```

## 6. Types

```ebnf
Type    = Builtin | "()" | "str" | "range" | "never" | "unknown"
        | "{integer}" | "{float}" | "_"
        | "tensor[", Elem, "]"
        | "tensor[", Elem, ";", SP, Dims, "]"
        | "list[", Type, "]" | "map[", Type, ",", SP, Type, "]"
        | [ "own", SP ], "@", Name, [ "[", Args, "]" ]
        | Ident ;                                (* a variable *)
Elem    = Builtin | "{integer}" | "{float}" | "_" | Ident ;
Builtin = "bool" | "i4" | "i8" | "i16" | "i32" | "i64"
        | "u8" | "u16" | "u32" | "u64"
        | "f16" | "bf16" | "f32" | "f64" | "f8e4m3" | "f8e5m2" ;
Dims    = Dim, { ",", SP, Dim } ;
Dim     = "_" | ".." | "..", Ident | Size ;
Size    = [ "-" ], Term, { SP, ( "+" | "-" ), SP, Term } ;
Term    = Nat | [ Nat, SP, "*", SP ], Atom, { SP, "*", SP, Atom } ;
Atom    = Ident | "@", Name ;                    (* a variable, a constant *)
Args    = Arg, { ",", SP, Arg } ;
Arg     = "_" | Size | Type ;                    (* sizes, then types *)
```

What each form means:

- **Scalars and tensors.** A scalar is written as its element type: `f32`
  is a rank-0 `f32` tensor. `tensor[f32]` has an unknown rank.
  `tensor[bf16; B, _, D]` has rank 3 with an unknown middle dimension.
- **`_`** depends on where it is:

  | Position | Meaning |
  |---|---|
  | `Elem`: `tensor[_; 3]` | An unknown element type. |
  | `Dim`, or a struct's size argument: `tensor[f32; _]`, `@Q[_, i64]` | An unknown size. |
  | `Type`: `%1 : _`, `list[_]`, `@Pair[_]` | A scalar of unknown element type. It isn't "anything": a `str` or a tensor of rank 1 doesn't match it. |

  Each has one meaning (decisions 249 and 252). In a struct's brackets the
  layout says which arguments are sizes: as many as its bracket declares
  sizes, before the types.
- **`unknown`** is a value of any type, whole or as an argument:
  `list[unknown]` is a list of anything (decision 249).

  ```efe-ir
    %0 = check %u, annotation : list[unknown] @10:5..10:25
  ```

  ```efe-ir
    %2 = check %u, field : list[_] @15:13..15:32
  ```

- **`..`** is any number of dimensions, each of any size, and has no other
  meaning. `..S` is the rank variable `S`. A tensor with nothing else known
  about its shape is `tensor[f32]`, never `tensor[f32; ..]`. A shape has at most
  one of the two.
- **Variables.** A bare word in a type is one of the words quoted in the
  grammar above, or a variable, never both. No type variable is called like
  one of those words: the checker reserves them all (decision 256), and an
  element-type variable starts with a capital, or another uppercase letter. No
  variable is called `_`. A size variable can be called
  `own` or `unknown`, and its place in the type tells it apart:
  `tensor[f32; own]`. A variable is found in one of these places:
  - the brackets of its function or layout (section 7);
  - in a method or initializer of a layer, the brackets of that layer. In
    `@Lin::forward[R]` below, `R` is the method's own size, bound afresh at
    each call, and `I` and `O` are sizes of `Lin`.
- **Constants as sizes.** A size that names a global constant is `@N`, as in
  `global.get @N` (decision 251). Its value is that global's.

  ```efe-ir
  fn @pad[K](%x: tensor[f32; @N, K]) -> tensor[f32; @N + 1, K] @7:1..9:2 {
  ```

  ```efe-ir
  fn @geo.fill() -> tensor[f32; @geo.N] @geo:3:1..3:44 {
  ```

- **Declared types** (structs, enums and layers) always carry `@`
  (decision 248). A bare word is never a declared type. A program may
  declare `struct f32`; its type is then `@f32` and the built-in stays
  `f32`.

  ```efe-ir
    %2 = sum %1 : f32 @8:13..8:19
    %3 = const 1 : i64 @9:20..9:21
    %4 = struct.new @f32(%3) : @f32 @9:13..9:22
  ```

- **Bare `@Name` and arguments.** `@Name` without brackets means every
  size is unknown and every type argument is `unknown`, or that it has none.
  Otherwise `@Name[...]` lists all the struct's sizes in declared order, then all
  its type arguments, an unknown size as `_` and an unknown argument as
  `unknown`. A layer's type never has brackets, whatever sizes the layer has. `@Q[_]` for a `struct @Q[N]` doesn't occur: it is `@Q`.
- **`own @Lin`** is a layer seen from its own methods, `self`'s type
  there, where the layer's dimensions are fixed sizes. It can be an argument too,
  as in `list[own @Lin]`. Matching a value with `own @Lin` also matches each
  member with its declared type, in declared order, as in [members](#members). So
  a call of a method binds the layer's sizes from the members of `self`.
  `@Lin` is the outside view (decision 248).

  ```efe-ir
  fn @Lin::forward[R](%self: own @Lin, %x: tensor[f32; R, I]) -> tensor[f32; R, O] @11:5..13:6 {
  ```

- **Weak types.** `{integer}` and `{float}` are weak numbers: the type of
  an untyped constant, or an adaptive local's value, before a use gives
  it one (section 10).
- **What a printed type promises.** A value always fits the type printed for
  it: its kind, element type, rank and every size the type names. What
  nothing guarantees is printed as unknown (decision 269). Two exceptions:
  - an empty list or map may carry nothing for its items, and an enum for a type
    parameter. The two follow different rules: see [carried types](#carried-types)
    (decision 306);
  - a list, map or enum may leave open a size its type names, and so may a
    struct whose size only a container in it knows. An item read from it never
    does: see [items](#items) (decision 272).
- **Depth.** Types nest without limit: each line of `let a1 = [a0]; let a2 =
  [a1];` infers one that is a level deeper. A reader that recurses into them needs
  a limit of its own, or a stack.
- **The rest.** `()` is unit, `str` a string, `range` an integer range,
  and `never` the type of an `if` or `match`, used as a value, whose every
  branch leaves the function. Such an op defines no usable value and is
  followed by `unreachable`.

**Sizes.** A `Size` is a polynomial over size variables and constants with
integer coefficients, written in a canonical order:

- terms of higher degree come first, then terms in the order of their
  text without the coefficient, compared by code point (`@` comes before
  the letters);
- a term is a number, or a coefficient other than 1 and its variables and
  constants, also in code-point order;
- no two terms have the same variables and constants, no coefficient is 0, and
  1 is written only on its own;
- terms are joined by `SP + SP` or `SP - SP`, and a leading negative term
  starts with `-`;
- `0` is the zero polynomial.

Examples: `4 * @D`, `@T + 1`. A reader may keep a size as its text, with
each name resolved.

**The value of a size** (decision 300). Every dimension of a tensor is between 0 and
9223372036854775807, the largest `i64`, also when the tensor is empty. Making a tensor
with a larger one is a runtime error. When a size is compared with a dimension, it is one
of three things:

- **not known yet**, where it names a variable that nothing has bound. It says nothing,
  like `_`, whatever the rest of it is: `@A * D` with `@A` 0 and `D` not bound isn't 0;
- **a number**, computed in `i64` as the size is printed: from left to right, the products
  before the sums;
- **too large**, where a constant that it names, or any step of that, is outside `i64`. No
  dimension has such a size, so the comparison fails like one with another number.

The steps count and not only the result. With `@A` and `@B` both 2^40,
`@A * @A - @A * @B + 4` is too large, although the result would be 4. Terms that
cancel while the program is compiled are never printed, so nothing is left of them:
`N * N - N * N + 4` is printed as `4`.

### Which types fit

A value of type `A` fits a place of type `B` when, as far as the text tells,
nothing rules it out:

- `unknown` and a type parameter, on either side, fit anything, `never` included;
- `never` fits any type. But for those two, nothing else fits a place of type
  `never`;
- a tensor or scalar fits another if their element types are equal and so are
  their ranks, each compared only where both sides know it. A variable, `_`, a
  weak type and `..` count as not known;
- a struct, enum or layer fits one of the same declaration, a list a list, and a map
  a map. Their arguments aren't compared, nor `own`;
- `str`, `()` and `range` fit only themselves.

These must fit:

- a `yield`'s value and the type of its `if` or `match`;
- a `return`'s value and the function's or global's type;
- a `local.set`'s value and the slot's type;
- a `call`'s operands and the parameters' types;
- the condition of an `if` or a `condition`, and `bool`;
- a match arm's binding and the field's declared type.

Sizes aren't compared here. Where they matter, a run-time rule of
[section 9](#9-operations) says so.

## 7. Declarations

### Layouts

```ebnf
Enum    = "enum", SP, "@", Name, [ Params ], [ Where ], SP, "{", SP, [ Variant, { ",", SP, Variant } ], SP, "}", NL ;
Variant = Ident, [ "(", Field, { ",", SP, Field }, ")" ] ;
Struct  = "struct", SP, "@", Name, [ Params ], [ Where ], SP, "{", SP, [ Field, { ",", SP, Field } ], SP, "}", NL ;
Field   = Ident, ":", SP, Type ;
Params  = "[", Param, { ",", SP, Param }, "]" ;
Param   = Ident | "..", Ident | "dtype", SP, Ident | "type", SP, Ident ;
Where   = SP, "where", SP, Bound, { ",", SP, Bound } ;
Bound   = Ident, ":", SP, ( "eq" | "key" | "float" | "int" | "number" ) ;
Layer   = "layer", SP, "@", Name, [ "[", Ident, { ",", SP, Ident }, "]" ], SP, "{", NL,
          { "  ", ( "param" | "buffer" ), SP, Ident, ":", SP, Type, [ SP, "=", SP, "@", Member ], NL },
          { "  fn", SP, Ident, SP, "=", SP, "@", Member, NL },
          "}", NL ;
Member  = Name, "::", Ident, [ "::", Ident ] ;
```

- **An empty struct or enum** is `{`, two spaces and `}`.
- **Brackets.** A struct declares sizes, then type parameters (`type T`), an enum
  type parameters only, and a layer sizes only, each in source order.
- **Bounds.** `T: eq` says `==` compares `T`'s values, and `T: key` that they
  can be a map's keys. On a function's element-type variable, `E: float`
  says `E` is a float type, `E: int` an integer type, and `E: number` either,
  so not `bool` (decision 255). The bounds of element-type variables come
  first, then those of type variables, each in the order of the brackets. A
  variable has at most one.
- **Variants and fields** keep their declared order. A variant's index is
  its position, and a field's index is its position.
- **Prelude enums** are named `@std.Option`, `@std.Result`, `@std.FileIoError` and
  `@std.FileIoKind`. The prelude has no structs, layers, globals or modules. Every
  prelude item is `@std.<name>` in the IR (decision 241), and the `std`
  namespace is reserved (decision 215).
- **A layer member** with `= @F` is initialized by function `@F`. A
  `param` is trained; a `buffer` is state that is not trained.
  `fn m = @F` names the function that implements method `m`.

```efe-ir
layer @Lin[O] {
  param W: tensor[f32; _, O]
  param b: tensor[f32; O] = @Lin::init::b
  buffer m: tensor[bool; O] = @Lin::init::m
}
```

### Globals

```ebnf
Global = "global", SP, "@", Name, ":", SP, Type, [ SP, "untyped" ], SP, Location, SP, Body ;
```

A global's body computes its value once, in the global order, before `main`
starts. An
`untyped` global holds a weak value, so its type is `{integer}` or `{float}`, and each
`global.get` converts it to the use's type.

**No function that a global's body can reach reads that global or a later one**
(decision 295). So a backend can compute the globals in the printed order,
before `main`, without checking whether one it reads is there yet.

- **Reads.** A function reads a global with `global.get`, or by naming it as a
  size (`@N`) in a type in its text: a parameter's, its result's, a slot's or
  an op's. A type that names a struct, enum or layer also reads the globals its
  layout names, and those of the layouts that one names. A global's own type
  counts as its body's.
- **Reaches.** A body reaches the function of each `call` in it, and what that
  one reaches, in every region, whether or not it runs. The initializers of a
  layer's members are such calls, before its `layer.new`.
- **Methods found by name.** `call.method %b.m` reaches the method `m` of every
  layer that has one and that exists by then: some function that some global's
  body can reach has a `layer.new` of it. Where the value is held, as in a list
  or another global, makes no difference. A method reached this way can have a
  `layer.new` of another layer, whose methods then count too, so this is
  repeated until nothing new is found.

```efe-ir
global @A: {integer} untyped @3:1..3:15 {
  %0 = global.get @B : {integer} @3:9..3:10
  %1 = const 2 : {integer} @3:13..3:14
  %2 = mul %0, %1 : {integer} @3:9..3:14
  return %2 @3:9..3:14
}
```

### Functions

```ebnf
Function = "fn", SP, "@", ( Name | Member ), [ Params ], "(", [ FnParam, { ",", SP, FnParam } ], ")",
           [ SP, "->", SP, Type ], [ Where ], [ SP, "tape" ], SP, Location, SP, Body ;
FnParam  = "%", Ident, ":", SP, Type, [ SP, "size_of", SP, Ident ] ;
Body     = "{", NL, { "  local", SP, Slot, ":", SP, Type, NL }, Region(1), "}", NL ;
```

- **Brackets** declare the function's own variables (decision 242), bound
  afresh at each call from the arguments: element-type variables (`dtype E`)
  first, then size variables (`B`) and rank variables (`..S`) together, then type
  parameters (`type T`). Type parameters are in source order, and the others in the
  order the signature first names them.
- **`size_of O`** marks an initializer's parameter that carries the
  layer's size `O` (decision 240), an `i64`. No two parameters carry the same one.
- **No `->`** means the function returns `()`, which is never written `-> ()`.
- **`tape`** marks exactly the functions whose body contains a `grad`: a call
  records a tape. A global's body has none.

```efe-ir
fn @Lin::init::b[O](%O: i64 size_of O) -> tensor[f32; O] @7:5..7:40 {
  %0 = zeros %O : tensor[f32; O] @7:31..7:39
  return %0 @7:31..7:39
}
```

## 8. Bodies

```ebnf
Region(d) = { Line(d) } ;               (* indented 2 * d spaces *)
Line(d)   = Indent(d), ( Assign | Unit ), NL, [ Regions(d) ] ;
Assign    = Value, SP, "=", SP, OpText, SP, ":", SP, Type, SP, Location, [ SP, "{" ] ;
Unit      = OpText, SP, Location, [ SP, "{" ] ;
```

- **Lines.** Every op is one line. It defines a value and ends with
  `: type` and its location, unless its type is `()` and nothing reads its
  value. Then it omits `%n =` and the type, as `print`, `local.set`, `for`,
  `while`, the terminators and an unused unit `if` do. So an op written with the
  type `()` has a value that some op reads. A `const` without a type is
  `const ()`. `local.set`, `check.call`, `for`, `while`
  and the terminators never define a value. Only `const`, `global.get`, `local.get`,
  `index`, `field`, `call`, `call.method`, `check`, `print`, `print_text`, `last`, `if`
  and `match` can have the type `()`, so every other op always defines one.
- **Regions.** An op with regions ends its line with `{`. Its regions
  follow, one level deeper, separated and closed as below, and the last
  closing `}` is at the op's own depth.
- **Ends.** Every region ends in a terminator, and has none before its end:

  | Region | Ends in |
  |---|---|
  | Every one | `unreachable`, or `return`: without a value where the function returns `()`, and with one otherwise |
  | A function's or global's body | Only those |
  | An `if`'s and a match arm's | Also `yield`: without a value where the op's type is `()`, `never` or left out, and with one otherwise |
  | The right side of `and_then` or `or_else` | Also `yield` with a value |
  | A loop's body | Also `yield` without a value |
  | A `while`'s condition | Also `condition` |
- **Order.** Ops run in text order, and an op's operands are evaluated
  before the op.

| Op | Regions and separators |
|---|---|
| `if %c {` | then-region, `} else {`, else-region, `}` |
| `while {` | condition region (ends in `condition`), `} do {`, body region, `}` |
| `for %i : T in %r {` | body region, `}`. The header defines `%i`. |
| `match %v {` | one arm per line `pattern => {`, its region, `}` at the arm's depth, then `}` at the op's depth |
| `and_then %l {`, `or_else %l {` | right-hand region, `}` |

```efe-ir
  while @9:5..11:6 {
    %6 = const true : bool @9:11..9:15
    condition %6 @9:11..9:15
  } do {
    %7 = const 0 : i64 @10:20..10:21
    %8 = gt %limit, %7 : bool @10:12..10:21
    if %8 @10:9..10:56 {
      %9 = const -1 : i64 @10:31..10:33
      return %9 @10:24..10:34
    } else {
      %10 = const -2 : i64 @10:51..10:53
      return %10 @10:44..10:54
    }
    unreachable @10:9..10:56
  }
```

### Match arms

```ebnf
Arm     = Pattern, SP, "=>", SP, "{" ;
Pattern = "@", Name, "::", Ident, [ "(", Bind, { ",", SP, Bind }, ")" ]
        | Alt, { SP, "|", SP, Alt } ;
Bind    = Ident, ":", SP, Value, SP, ":", SP, Type ;   (* defines Value *)
Alt     = "@", Name, "::", Ident | Integer | Integer, "..", [ Integer ] | "..", Integer
        | "true" | "false" | String | "_" ;
```

- **Selection.** The first arm whose pattern matches runs. Arms are tried in order,
  and the alternatives of an arm from left to right. Nothing after the first one that
  matches is tried.
- **Kinds.** A `match` has at least one arm. Its patterns other than `_` are of one
  kind: variants of one enum, integers, `bool`s or strings. It is the kind of the
  value's type, where that is known: an enum, an integer scalar, a `bool` or a
  `str`. The kind of `unknown`, a type parameter, `never`, a scalar of unknown
  element type and any tensor that isn't surely a scalar is not known. On a value of
  any other type, every arm is `_`.
- **Every value is covered.** One arm has `_`, or the arms name every variant of the
  enum, every integer of the value's type, or both `bool`s. Integers whose type
  isn't known and strings always need `_`.
- **Variant patterns.** What is before `::` is the enum, and after it the
  variant. A variant arm binds the named fields, in field order,
  each as a new value with its type (decision 243).
- **Ranges** include their start and exclude their end. A missing bound
  is the matched type's own limit. No range is empty, and an integer or a bound
  is one that the value's type holds, or if that isn't known, one from the smallest
  `i64` to the largest `u64`. Where the value's type isn't known, trying a number that
  its type at run time can't hold is a runtime error. Trying a range tries each bound
  that it has. A weak number can be compared with any of them.
- **Values of other types.** A value of a type the arms don't cover can
  reach a `match` only in gradual code, and it is a runtime error.

```efe-ir
    @Shape::Rect(w: %5 : f32, h: %6 : f32) => {
      %7 = mul %5, %6 : f32 @22:36..22:45
      yield %7 @22:36..22:45
    }
```

## 9. Operations

`OpText` is the operation's name, then its operands. In the table, `%a`,
`%b` and `%i` are values. Where it says one operand per field, member or parameter,
there are exactly that many, and `%a, …` is at least one. A runtime error stops the
program and reports the op's location. [What the operations compute](#what-the-operations-compute)
has the details that don't fit in a row.

| Spelling | Result | Meaning |
|---|---|---|
| `const K` | the line's type | A constant; see section 10. |
| `global.get @G` | the line's type | Global `G`'s value. An untyped global's value is converted to the line's type, and a value that type can't hold is a runtime error. |
| `dim %t, N` | the line's type | The size of dimension `N` of tensor `%t` (negative counts from the end), as a number. |
| `dim.unbound S of L` | | A size `S` of layer `L` that nothing binds. `L` is written without `@`. It raises a runtime error naming it. It never occurs in a checked program. |
| `neg %a`, `not %a` | operand's | `-a`. `not` is logical on `bool` and bitwise on integers. |
| `add sub mul div rem pow matmul` | | Elementwise with trailing-dimension broadcasting, or `@` for `matmul`. Integer `div` truncates, and `rem` is the remainder of truncating division. Integer overflow and division by zero are runtime errors. |
| `eq ne lt gt le ge` | `bool` tensor | Comparisons, elementwise. |
| `and or` | `bool` tensor | `&&` and `||` on tensors: both sides evaluated, elementwise. |
| `bitand bitor bitxor shl shr` | | On two integers of one type. `shl` discards bits pushed out, and `shr` is arithmetic on signed integers; the shift count may have any integer type. |
| `convert %a` | the line's element type, or `str` | Converts element by element, keeping the shape, as `f32(x)` does. With type `str`, the text that `print` shows for the value, as `str(x)` gives. |
| `adapt %a` | the line's type | Gives an adaptive local's weak value the line's type, as `global.get` does for an untyped global. A value the type can't hold is a runtime error. |
| `array %a, …` | | Stacks equal-shaped items along a new first dimension. Where an operand isn't a tensor, which only gradual code can do, the result is a list of them, as `list.new` makes it. If every item is an `{integer}` and the line's type names no other element type, a value outside `i64` is a runtime error. |
| `list.new %a, …` | `list[T]` | A list of the items in order. With no operands it is `[]`. |
| `map.new %k: %v, …` | `map[K, V]` | A map of the pairs in order. With no operands it is `[:]`. |
| `range %a..%b` | `range` | Either bound may be absent. The end is exclusive. |
| `index %b[%i, …]` | | One integer per dropped dimension, or a range per sliced one. On a list, one integer gives the item, and a range gives the list of its items. On a map, a key; a missing key is a runtime error. An item is compared with the line's type: see [reading an item](#reading-an-item). |
| `index_set %b[%i, …], %v` | `%b`'s | The value form of `b[i] = v`: `%b` with that element replaced. A map gains or replaces the key. On a list or map, see [items](#items). |
| `field %b.f`, `field %b.?f` | | A struct field or layer member. `?f` means `%b`'s type is unknown, so the field is looked up by name at run time; there `T` on a tensor transposes. |
| `field_set %b.f, %v`, `field_set %b.?f, %v` | `%b`'s | The value form of `b.f = v`: `%b` with that field or member replaced, checked as [members](#members) says. |
| `struct.new @S(%a, …)`, `layer.new @L(%a, …)` | `@S…`, `@L…` | A value of that declaration, with one operand per field or member, in declared order, each checked against its declared type: see [members](#members). |
| `enum.new @E::V(%a, …)`, `enum.new @E::V` | `@E…` | Variant `V` of enum `E`, with its fields in declared order. |
| `call @f(%a, …)` | `f`'s return | A call, with one operand per parameter. Weak arguments take the type the call settles on: see [calls](#calls). The result may be an [item](#reading-an-item). |
| `call.method %b.m(label: %a, …)` | | A method call on a value of unknown type. The method is found by name at run time, and arguments are paired by position and label, positional ones first. No label is given twice, as in `print`. |
| built-in name, then `%a, …`, then `opt: %v, …` | | A built-in call; see the list below. |
| `print %a, …, label: %b, …` | `()` | Writes the arguments on one line, separated by single spaces, a labelled one as `label: value`, then a newline; positional arguments come first. With no operands it writes an empty line. Values are displayed as `efe run` displays them (a string without quotes). |
| `grad %loss, wrt: %x` | `%x`'s | The gradient of the scalar `%loss` with respect to a tensor or a layer. |
| `check %v, reason` | the line's type | `%v` checked against the line's type at run time; a mismatch is a runtime error whose message the reason selects. See [checks](#checks). |
| `check.call @f(%a, …)` | `()` | Checks the arguments of the following call to `@f` against its parameter types: one binding of `f`'s type variables serves every argument, and their bounds must hold. |
| `local.get $s`, `local.set $s, %v` | | Reads or writes a slot. A slot has one type, printed with it, and a `check %v, annotation` comes before a `local.set` of a value whose own type leaves something of that open (decision 261). |
| `if %c {…} else {…}` | the line's type, or none | `%c` is a scalar `bool`. Each region yields the value (or leaves the function). The line's type is what every region guarantees, here and in `match`: a part one of them leaves open is unknown (decision 262). |
| `match %v {…}` | the line's type, or none | Section 8. A binding is an [item](#reading-an-item) of the enum. |
| `for %i : T in %r {…}` | none | Runs the body for each integer of range `%r` (whose end must be set), or for each item of list `%r` as it was when the loop started. `%i`'s type is the range bounds' integer type or the list's element type (decision 244), and [loops](#loops) say what holds where the bounds have another type. An item of a list is compared with it: see [reading an item](#reading-an-item). |
| `while {…} do {…}` | none | Runs the condition region; while its `condition` holds, runs the body. |
| `and_then %l {…}`, `or_else %l {…}` | the line's type | `&&` and `||` where `%l`'s rank is unknown statically. A scalar `%l` short-circuits, and the right-hand region must then yield a scalar `bool`. A tensor `%l` runs the region and combines elementwise. |
| `yield [%v]` | | Ends an `if`, `match` arm or short-circuit region with its value, or a loop body with none. |
| `return [%v]` | | Leaves the function, from any depth. `%v` is matched with the function's return type: see [calls](#calls). |
| `condition %c` | | Ends a `while` condition region. |
| `unreachable` | | Ends a region whose end can't be reached. |

### Loops

What a `for %i : T in %r` over a range does (decisions 297 and 298):

- **`T` known.** `%i` is a `T` at each step. A type parameter counts as the type it stands
  for in this call, or as `unknown` if nothing has bound it. The bounds may have other
  integer types.
- **`T` is `unknown`.** `%i` has the type of the bounds. Two bounds that have a type must
  have the same one, or it is a runtime error, also for an empty range. A weak bound takes
  the other's type, and `%i` is an `i64` if both are weak. A range value keeps the types of
  its bounds, wherever it is held, so passing it through untyped code gives the same loop.
- **The integers** go from the start, 0 if there is none, up to and including the end minus
  one. If that is at least one integer, the first and the last must fit `%i`'s type.
  Otherwise it is a runtime error before the first step. An empty range is never an error
  because of its size, even if its bounds don't fit.

So with `T` = `u8`, `253..256` runs three times, and `253..257` not at all. The last step can
be the largest value of `T`, so a counter of type `T` must not be increased after it.

### Carried types

A list, a map and a value of a generic enum carry a type at run time: the
list its element type, the map its key and value types, the enum its type
arguments. A check compares that type and never looks at the items, so it
costs the same at any length. A backend must keep these types, because the
checks below read them.

- **What is in one.** A tensor's element type, rank and sizes; `str`,
  `()` and `range`; a struct with its sizes and type arguments; an enum with
  its type arguments; a layer, without its sizes; a list or map with what it
  carries. Any part may be unknown, and a size that is unknown is *open*,
  written `_`.
- **When a list or map is made.** `list.new` and `map.new` whose line's type is
  closed give the value that type. A closed type names no variable, constant
  size, `..`, `unknown`, unknown rank, unknown element type or weak number; an
  unknown size `_` may appear and is carried as unknown. Any other `list.new` or `map.new` joins
  the types of its operands, starting from unknown.

  An empty list or map carries its item type only if the line that made it writes
  that type in full: with no `unknown`, unknown rank, type parameter, element-type
  variable, named size or rank variable in it. Only a size may be `_`. The rank is
  unknown in `tensor[f32]`, and in a shape with `..`. One emptied by a slice
  or `remove` keeps the type it carried. What carries nothing fits any type, and
  keeps carrying nothing in any typed place until an item enters.
- **When an enum is made.** A value of a generic enum carries something for each
  type parameter by itself. What the line that made it writes for the parameter
  counts first, if that is in full and no size in it is `_`. Otherwise it is what
  the values of the fields that show the parameter carry. If no field shows it, as
  in `Option.None` or for the second parameter of `Result.Ok`, it is nothing. What
  carries nothing fits any type, and keeps carrying nothing in any typed place.

  Two fields may give one parameter different sizes only where the line's type says
  something for it other than `unknown`. The parameter then carries an open size.

  In both rules, the name of a struct or an enum without brackets counts as if its
  sizes were written as `_` and its type arguments as `unknown`. The name of a layer is
  always in full, although it never shows its sizes.
- **When it changes.** Adding or replacing an item joins the carried type
  with the item's. Where that gives weak numbers in the container a type, they
  are converted to it, and one that can't be is a runtime error. The item, key or
  value that a write replaces is converted with the others first, so with 300 in
  `l[0]`, writing the `u8` 1 to `l[0]` is an error too.
- **Joining.** An unknown part takes the other's. Two sizes that differ, or of
  which one is open, become open. A weak integer takes any number type, a weak float any
  float type, and a weak integer with a weak float is a weak float. Any
  other difference is a runtime error.

A value of another kind has the type its own contents give it. A tensor has its
element type and shape. A struct has a size by the first field declared with
that size alone: a tensor's shape, a struct's own size, or a size that a list,
map or enum in the field carries. If only containers could say and they leave
it open, it is open. A struct has a type argument by joining what its fields
declared with that parameter have.

### Calls

- **Weak arguments.** `call @f` settles each type variable and element-type
  variable of `f` from the arguments that have a type of their own, and
  converts the weak ones that meet it (decision 268): an integer to any
  number type, a float to a float type. One that can't become it is a runtime
  error that names the argument and the type. The order of the arguments
  doesn't matter. Where only weak arguments could settle a type variable `T`,
  they stay weak, and so do their items, as in `list[T]`.
- **Weak arguments alone.** Where no argument with a type of its own settles an
  element-type variable `E`, the weak arguments that meet it settle it together
  (decision 314):
  - If one of them is a float, `E` is `f32`. It is `f64` only if a finite value
    is beyond the finite range of `f32`, so that it doesn't round to a finite
    `f32`. Lost precision doesn't count, and neither do infinities and NaN.
  - If all are integers and `f` doesn't bound `E` by `float`, `E` is `i64`. It is
    `u64` only if one is above the range of `i64`. If another is negative, no type
    holds both, and that is a runtime error.
  - If all are integers and `f` bounds `E` by `float`, `E` is `f32`. If `f` bounds
    it by `int`, a float is a runtime error.
  - A weak integer that `div` gives can't become a float here either. Where `E` is
    a float type, it is a runtime error.

  Then every such argument has the element type `E`. The order of the arguments
  doesn't matter.
- **Weak items.** Weak items of a list, map, enum or struct count like weak
  arguments wherever the parameter's type names `E`. They help to settle `E`, and
  they then have that type. The order of the items doesn't matter.

  An empty container that carries no item type settles nothing; one that carries a
  type counts as its items would. If it carries a type such as `u8`, it counts like
  an argument with a type of its own: it settles `E`, and the weak arguments take
  that type. If it carries only a weak type, there is no value that could need more:
  a weak integer counts as one that fits `i64`, and a weak float as one that fits
  `f32`.
- **`check.call`** comes before a `call` when the static types of its
  arguments don't prove it: one leaves open what its parameter's type
  carries, two that meet one type variable leave an element type or a rank
  open, or one leaves open an element type that `f` bounds.
- **Entering `f`.** Each argument is matched with its parameter's type, with
  one binding of `f`'s variables for the call. A tensor binds the sizes, the
  rank and the element type its parameter names; so does what a list, map, enum
  or struct carries, where it isn't open. A mismatch is a runtime error.
- **Leaving `f`.** `return %v` matches `%v` with `f`'s return type, whatever type
  `%v` is printed with, as a member is matched in step 2 [below](#members), with the
  binding of the call: a size it names must be the one the arguments gave, and an
  unbound one is bound. A weak number takes the return type's element type. This
  includes the weak items of a list, map, enum or struct. A mismatch is a runtime
  error at the `return`. No `check` is printed for the kind, the element type or
  the sizes, only for what a value carries. Where the static types prove all of it,
  a backend can leave the comparison out. In a global's body a `check %v,
  annotation` does this instead.
- **A result only its context types.** `let n: i64 = cast(%u)` with `fn
  @cast[type T](%x: unknown) -> T` is a `call … : unknown` and then a `check
  …, annotation : i64`, since no argument says what `T` is.

```efe-ir
  %16 = call @cast(%15) : unknown @39:18..39:30
  %17 = check %16, annotation : str @39:18..39:30
```

### Checks

`check %v, reason : T` matches `%v` with `T` as a member is matched with its
declared type in step 2 [below](#members), with the function's own variables: a
bound one must agree, and an unbound one is bound for the rest of the call. An
open size passes.

A type parameter in `T` stands for what the call's arguments made of it: what
the arguments whose types name it carry, joined. The value's kind, element type
and rank must agree with that, and a weak number is converted to it. The sizes
aren't compared here, but the call's result is. A parameter no argument names
is what the first such check makes it.

A `check` converts the weak items of a list, map, enum or struct like a weak
number.

```efe
fn pick[type T](a: T, x) -> T { x }
```

`pick(1_i64, "s")` stops at the `check %x, return : T` in `pick`.

### Members

`struct.new` and `layer.new` check their operands against the declaration
(decision 253):

1. Start with none of the declaration's own sizes bound. The binding belongs
   to this one op: it isn't shared with another construction, nor with the
   function's variables of the same name.
2. Take the members in declared order. Match each operand to its member's
   declared type `D`, all with the same binding:
   - a tensor's element type and rank must be `D`'s; a weak number becomes
     `D`'s element type, and is an error if that can't hold it;
   - a size in `D` that is one unbound variable binds to the tensor's size
     there; a bound variable, a number or a constant must equal it; `_` and
     `..` match anything;
   - a size with arithmetic is compared once every member has been matched,
     if everything in it is bound by then;
   - a struct must be of `D`'s declaration. Its fields are matched to their
     own declared types with a new binding for that struct and `D`'s type
     arguments in place of its type parameters. Then the sizes that binding
     found are matched to the sizes `D` gives the struct;
   - a layer must be of `D`'s declaration, and its members aren't looked at
     again;
   - a list, map or enum must be of `D`'s kind or declaration, and the type
     it carries is matched to `D`'s arguments in the same way. A part of
     the carried type that is unknown matches anything. Apart from weak
     items, which a `check` or a `return` converts, the items aren't looked
     at;
   - `str`, `()`, `range` and `bool` must be the same type, and `unknown` or
     a type parameter matches any value.
3. A struct's type parameter must be one thing in all its members, as in
   `enum.new`: what the members declared with it have is joined, and a
   different kind, element type or rank is an error. Two sizes that differ
   aren't: the struct then has an open size there. A weak number takes the type
   the others fix.
4. Any mismatch is a runtime error at the op's location.

```efe-ir
  %2 = check %rows, field : list[tensor[f32; _]] @17:5..17:51
  %3 = struct.new @Batch(%2, %0, %1) : @Batch[N] @17:5..17:51
```

So a list that leaves the item size open passes. A list of structs carries their
sizes, and is held to them.

**The `where` clause.** Where the declaration of a struct or an enum has one,
`struct.new`, `enum.new` and `field_set` compare what the value now carries
for each bounded parameter with its bound (decision 263): `struct.new @S` of
`struct @S[type K] where K: key` with a float field `K` is a runtime error. A
parameter nothing in the value says, as in a variant without fields, holds.

`field_set` replaces one member. Its rule covers structs and layers alike:

- The value written isn't checked against the member's element type here. A
  `check %v, field` before the op does that where the value's own type
  leaves something open. That check names the sizes the struct's type
  knows: `tensor[f32; 2]` for a field declared `tensor[f32; N]` of a
  `@Q[2]`. With `.?f` there is no such check, and `field_set` itself matches
  the value to the member's declared type, with a binding of its own.
- If the member's declared type names one of the declaration's sizes and
  the line's type doesn't give that size, the result is matched as in steps
  1 to 3. The other members whose declared types name a size of the
  declaration come first, in declared order, and the value written comes
  last. Likewise a type parameter that the line's type leaves unknown is
  matched as in step 3. The line's type gives a size when it is a struct type with a known
  size in that place. A layer's type never gives one, and neither does
  `unknown`.
- Otherwise nothing more is checked.

```efe-ir
  %4 = check %mean, field : tensor[f32; 2] @24:5..24:13
  %5 = field_set %3.mean, %4 : @Batch[2] @24:5..24:13
```

### Items

A value that enters a list, a map or a generic enum is checked against the
item type the container's static type gives, where the value's own type
leaves something open (decisions 254 and 265). A `check %v, item` before the
op does it: the kind, the element type, the rank and every size the item type
names. Where the types already prove it, there is no check. It covers:

- `push` and `insert`: the item. `concat`: the second list as a whole;
- `index_set` on a list: the item. On a map: the key and the value;
- `list.new`: each item. `map.new`: each key and each value;
- `enum.new`: each field declared with one of the enum's type parameters.

```efe-ir
  %0 = check %x, item : tensor[f32; 2] @5:17..5:27
  %1 = push %l, %0 : list[tensor[f32; 2]] @5:17..5:27
```

The op then joins the item's type to the carried type. An item whose element
type, rank or kind doesn't join is a runtime error, also in a container of
unknown item type.

**A container may leave a size open.** The type a list, map or enum carries can
have `_` where its printed type names a size, and so can a struct whose size only
a container in it knows. `check`, `check.call` and the entry of a function let
it pass, since the items may all fit and nobody has looked. An empty list or map can go
further and carry nothing for its item type, and so can an enum for a type parameter
that no field shows, or whose fields carry nothing. An empty list or map keeps a `_` that
its line writes, but an enum doesn't take one: made as
`@std.Option[tensor[f32; _]]`, `@std.Option::None` carries nothing. See [carried
types](#carried-types). These are the only exceptions to the rule that a value fits its
printed type.

### Reading an item

An item never leaves a size open that its printed type names (decisions 272 and
273). The ops below match the value they read with the type the text prints for
it, as part of what they mean. No op or reason is printed for that.

| Op | The item | Compared with | Container |
|---|---|---|---|
| `index` | `%b[%i]` of a list; `%b[%k]` of a map | The line's type | `%b` |
| `for` | `%i`, at the start of each step, if it runs over a list | `%i`'s type | The list |
| `match` | Each field an arm binds, once the arm is chosen | The binding's type | The enum |
| `last` | The last item | The line's type | The list |
| `call` | The result, if `f`'s declared return type names a type parameter of `f`, or a size or rank variable of `f` that no parameter of tensor type has as a dimension of its own | The line's type | |
| `call.method` | Nothing: its type is `unknown` | | |

`call` covers the functions of the prelude that are written in Efe. Of those,
`@std.get_or` returns an item and `@std.reverse` a list as a whole. The others,
such as `@std.contains`, return no item. In their bodies an item's type is `T` or
`V`, which names no size.

**What is compared.** The item is matched with its printed type as a member is
with its declared type (step 2 of [members](#members)), with the function's own
variables:

- a tensor's sizes, and the rank and sizes `..S` stands for;
- a struct's sizes, and each of its fields with that field's type;
- a layer of type `own @L`, whose members must have the sizes of the layer whose
  method runs. A plain `@L` names no size;
- a list, map or enum by the type it carries. A size it leaves open passes, so
  reading a list out of a list is fine, and its items are compared when they are
  read in turn. A size that differs doesn't pass.

A size or rank variable that nothing has bound in this call takes the item's,
and later items must agree with it. In `fn f(%h: @Held[N])` with `struct @Held[N]
{ l: list[tensor[f32; N]] }`, only an item says what `N` is.

**A mismatch** is a runtime error at the op's location that names the type the
container carries, the item's type and the printed one. In `for`, it is an error
when the loop reaches the item, and in `match` before the arm's body runs.

**When it can be skipped.** Each of these gives the same result as comparing:

- the printed type names no size: neither a size nor a rank variable nor `own`
  anywhere in it. Reading a `list[i64]` compares nothing;
- the type the container carries has no open size in its item type (the key and
  value types of a map, the arguments of an enum). A layer always counts as
  open. The container was matched with its type where it was made or crossed a
  boundary, so its items fit. This doesn't hold for a `call`, whose arguments can
  hold an open container out of sight, such as one in a list.

```efe-ir
  %1 = index %grid[%0] : list[tensor[f32; 2]] @9:21..9:28
  %2 = const 0 : {integer} @9:29..9:30
  %3 = index %1[%2] : tensor[f32; 2] @9:21..9:31
```

`%1` may carry `list[tensor[f32; _]]`. `%3` has size 2, or the program stops at
`9:21`.

**Ops that take a container as a whole.** None of them gives an item, and none
compares a size:

| Op | What it gives |
|---|---|
| `index` of a list with a range, `push`, `pop`, `insert`, `remove`, `concat`, `index_set` | A list or map whose type is the operand's, joined with what enters. An open size stays open |
| `keys`, `values`, `get` | A list or an `@std.Option` that carries the map's key or value type |
| `list.new`, `map.new`, `enum.new` | The container, as under [carried types](#carried-types) |
| `len`, `has` | A number or a `bool` |
| `eq`, `ne` | A `bool`. Tensors with a rank can't be compared, so no size matters |
| `print`, `format` | Text, which shows each item as it is |

No op makes a tensor of a list. `array` takes its items as operands, each of
which has been read already. `field` gives a field of a struct or layer, which
was matched with its type as a whole.

### Reasons, built-ins and options

**Check reasons:**

- `annotation`: a `let` annotation, or the type of the variable assigned,
  more precise than the value. Also a call's result that only its context
  types;
- `scalar_logic`: the right side of `&&`/`||` must be a scalar `bool`;
- `loaded`: what `load_idx` read;
- `loaded_bytes`: what `load_bytes` read;
- `dropped_tail`: a body without `->` must end in `()`;
- `dropped_return`: a `return` in a function without `->`;
- `field`: a field's carried type;
- `return`: a return value's carried type;
- `item`: a value that enters a list, a map or a generic enum. The op that
  takes the checked value says what the message calls it: a key or a value for
  `map.new` and for `index_set` on a map, the field of an `enum.new`, the list
  of a `concat`, and an item otherwise.

**Built-ins.** Each is spelled as the function of the same name, with its
parameters as declared in `std/prelude.efe`:

- **Elementwise math:** `abs exp log sqrt round floor ceil sin cos tanh
  relu gelu sigmoid`;
- **Reductions and similar:** `softmax sum mean max min norm argmax`;
- **Shapes and constructors:** `zeros_like ones_like finite len transpose
  reshape zeros ones expand maximum minimum`;
- **Model:** `cross_entropy embed unembed parameters`;
- **Random:** `normal uniform randint sample`;
- **Files and text:** `load_idx load_bytes read_text read_bytes
  write_text write_bytes print_text bytes from_utf8 from_utf8_lossy`;
- **Lists and maps:** `push pop insert remove last concat chars get has
  keys values`;
- **Parsing:** `parse` (every `parse_<type>`; the line's type says which);
- **Bits and wrapping:** `to_bits from_bits wrapping_add wrapping_sub
  wrapping_mul`, described [below](#bits-and-wrapping);
- **Formatting:** `format %v, %spec` (one value of an f-string with its
  spec).

Options are labelled `axis`, `mean`, `std`, `low`, `high` and
`temperature`, after the positional operands. Each is given at most once, in the
order the source gives them:

```efe-ir
  %1 = normal %Q, %Q, std: %0 : tensor[f32; Q, Q] @11:41..11:63
```

Other spellings in context:

```efe-ir
  %1 = field %u.?field : unknown @6:13..6:20
```

```efe-ir
  %3 = call.method %u.go(%v, k: %2) : unknown @6:23..6:36
```

```efe-ir
  check.call @same(%4, %5) @44:17..44:36
  %6 = call @same(%4, %5) : bool @44:17..44:36
```

```efe-ir
  %2 = grad %1, wrt: %model : @Lin @11:13..11:35
```

### What the operations compute

**Operands of two types.** `add` and the other elementwise ops need one element type
on both sides, except:

- a weak number takes the other side's type before the op: an integer any number
  type, a float a float type. One that the type can't hold is a runtime error;
- two weak numbers give a weak one, a `{float}` if either is. They compute as `i64`
  (or `u64` for a result above it) and as `f64`;
- a typed scalar can stand beside a tensor with a rank where both are integers or
  both are floats, and the result has the tensor's element type. The scalar isn't
  converted to that type first. Arithmetic uses its value as described below, and
  only the result must fit. A comparison is exact: 0.1 as an `f64` doesn't equal
  0.1 as an `f32`.

Any other pair is a runtime error. Integers and floats never mix, and `bool` meets
only `bool`.

**The type of a weak integer.** Its value alone decides: it is an `i64` if that holds it,
and otherwise a `u64`, whatever it was computed from. A weak tensor is a `u64` one only if
an element needs it. `not`, `shl` and `shr` use the type of their first operand by that
rule. `index_set` into a weak tensor uses the tensor's type before the write, and a value
that this type can't hold is a runtime error. `neg`, `abs`, `sum`, `max`, `min` and
`matmul` of weak integers alone compute exactly, and one of the two types must hold the
whole result.

Only `convert` makes a float from a weak integer that `div` gives. Anywhere else, one
that would have to become a float is a runtime error. But the options `mean`, `std`,
`low`, `high` and `temperature` take a number of any type by its value. The same holds
for a weak integer that `add`, `sub`, `mul`, `div`, `rem`, `pow`, `bitand`, `bitor` or
`bitxor` computes with such a one on either side, `shl` or `shr` with one on the left,
or `neg`, `not`, `round`, `floor`, `ceil` or `reshape` from one. It also holds for a
tensor that was one before an `index_set`, whatever is written into it. One that is
only handed on, as by a variable, a call or an item of a list, stays what it is. What
any other operation gives, such as `abs`, `sum`, `maximum`, `matmul`, `array`, or
`index` on a tensor, may become a float.

**Broadcasting.** The shapes are equal, one side is a scalar, or the shape of lower
rank is the end of the other's. A size of 1 isn't stretched: `expand` does that.

**`matmul`** of `[…, n, k]` and `[…, k, m]` gives `[…, n, m]`. A left side of rank 1 is a
row and a right side of rank 1 a column, and the result doesn't have that dimension. The
dimensions before the last two are combined as in broadcasting, so a batch dimension of
size 1 isn't stretched. A scalar on either side is a runtime error.

**Floats** compute in `f32`, or in `f64` where the result is `f64`: each operand is
converted to that first, and each result is rounded once to
the element type, to nearest with ties to even. `matmul` and the reductions
accumulate in that wider type and round once. Each product is rounded to that type before
it is added, so no multiplication and addition are fused into one. `matmul` and `unembed`
add their products to `0.0`, so a result whose products are all `-0.0` is `0.0`.

**Special values.** For zeros, infinities, NaN and arguments outside the domain, `exp`,
`log`, `sqrt`, `sin`, `cos`, `tanh` and `pow` of floats give what Annex F of the C standard
says, in the `f32` or `f64` they compute in. The result is then rounded to the element type
like any other. So `pow(1, y)` and `pow(x, 0)` are 1 even when the other operand is a quiet
NaN, and `log(0)` is -infinity, which becomes -448 in `f8e4m3`.

**Integers** compute exactly, and a result outside the type is a runtime error, that of
`neg` too. So is a negative power. `shl` and `shr` need a count from 0 to the width
less one.

**Strings.** `add` joins two. The comparisons order them by code point. `index` with an
integer is a byte, a `u8`, and with a range the text between two byte offsets, which
must not be inside a character. `len` is the number of bytes.

**Comparing values with parts.** `eq` and `ne` of two structs, enums, lists or maps give one
`bool`. Structs are equal if their fields are, enums if they are the same variant with equal
fields, lists if they have the same length and equal items, and maps if they have the same
keys with equal values, in any order. Parts that are numbers compare as scalars do: a NaN
equals nothing, and `0.0` equals `-0.0`. The first difference decides, and what comes after it
isn't looked at. Lists and maps of different lengths differ before any item is looked at. Two
parts of different kinds, declarations or number types are a runtime error, if the comparison
reaches them. So are two parts that `eq` doesn't compare: tensors of rank 1 or more, ranges,
`()` and layers.

The keys of two maps are looked at before any value, and a key that only one of them has is a
difference. The values then follow in the left map's order, each one completely before the
next. Keys of different kinds, declarations or number types differ, which is no error. A weak
integer equals a typed one of the same value. `eq` compares what two keys hold, and not the
types they carry. So two empty lists, two `Option.None`, or `Result.Ok(v: 1)` of
`Result[i64, u8]` and of `Result[i64, str]` are equal, although a lookup of one in the other's
map is a runtime error.

**The keys of a map.** `index`, `get`, `has` and `remove` on a map take only the keys that
`index_set` could store in it. Any other key is a runtime error, whether or not the map
holds an equal number. The one exception is a weak integer that the map's key type can't
hold, also inside a key: the map doesn't have that key.

**The order of a map.** A map keeps its entries in the order their keys were first added, which
`keys`, `values` and `print` follow. Replacing a value keeps the key's place. Removing a key and
adding it again puts it at the end. In `map.new`, a key that comes twice keeps its first place
and its last value.

**Indices** count from 0 and must be in range, as must both ends of a slice, with the
start not after the end. None counts from the end. An `axis` and the number of a `dim`
do: -1 is the last.

**`convert`** between floats rounds to nearest with ties to even. What is too large
becomes infinity, or in `f8e4m3`, which has none, 448 with its sign. An integer becomes the
nearest value of a float type, rounded once, with ties to even. One that is too large becomes
infinity, or 448 in `f8e4m3`, with its sign. A float becomes an
integer by dropping its fraction. NaN, or a value outside the integer type, is a
runtime error, and so is an integer that a narrower type can't hold. `true` is 1, and
every number but 0 is `true`.

**Built-ins that the prelude doesn't declare.** The checker types these by rules of its
own. A size, an index, a count and an axis are integer scalars.

| Operands | Options | Result |
|---|---|---|
| `len %x` | `axis` | The size of a tensor's dimension `axis`, 0 without it; the length of a list, map or string |
| `transpose %x`, `transpose %x, %a, %b` | | `%x` with its last two dimensions, or `%a` and `%b`, swapped |
| `reshape %x, %d, …` | | The elements in the same order, with those sizes and as many elements |
| `expand %x, %d, …` | | `%x` stretched to those sizes: a size of 1 repeats, and dimensions may be added in front |
| `zeros %d, …`, `ones %d, …` | | A float tensor of those sizes |
| `normal %d, …` | `mean` (0), `std` (1) | Draws from a normal distribution |
| `uniform %d, …` | `low` (0), `high` (1) | Draws from `low` up to but not including `high` |
| `randint %low, %high, %n` | | `%n` `i64`s from `%low` up to but not including `%high` |
| `sample %logits` | `temperature` (1) | One index for each row of the last dimension, with probability `softmax(%logits / temperature)` |
| `maximum %a, %b`, `minimum %a, %b` | | Elementwise, with operands as for `add`; NaN if either is |
| `sum`, `mean`, `max`, `min`, `norm`, `argmax`, `softmax` of `%x` | `axis` | Without `axis`, as declared in the prelude. With it, along that dimension, which the result doesn't have, but for `softmax` |
| `remove %m, %k` of a map | | `%m` without the key `%k`; a missing key is a runtime error. The prelude declares only the list's form. On an operand of type `unknown`, the value decides which form it is: `%k` may have any type, and the line's type is `unknown` |
| `norm %layer` | | The square root of the sum of the squares of its `param`s, an `f32` |
| `load_idx %path` | | An IDX file as a tensor |
| `load_bytes %path` | | A file's bytes, a `tensor[u8; _]` |
| `print_text %x` | | Prints a `u8` scalar or row as `print` does its text, with U+FFFD for bytes that aren't UTF-8 |
| `parameters %layer, …` | | Always a runtime error, kept for an older form of `grad` |
| `parse %s` | | The value that the string `%s` writes, of the line's type; other text is a runtime error |
| `format %v, %spec` | | The text of `%v` by the spec: `[[fill] align] ["0"] [width] ["." precision] [type]`, with an `align` of `<`, `>` or `^` and a `type` of `x`, `X`, `b` or `o` |

`round` takes ties to even. `max`, `min` and `argmax`, with and without `axis`, take the
first of equal numbers, and `maximum` and `minimum` their first operand. So
`max([0.0, -0.0])` and `minimum(0.0, -0.0)` are 0.0. A NaN wins over every number.
`max`, `min` and `argmax` of nothing are runtime errors. `sum` of nothing is 0, or 0.0 for
floats, `norm` of nothing is 0.0, and `mean` of nothing is NaN, for an empty tensor and along
an empty `axis`. A `sum` of something starts from its first element, so `sum([-0.0])` is
-0.0. `gelu` is `0.5 x (1 + tanh(√(2/π)
(x + 0.044715 x³)))`.

**Random numbers.** Every draw comes from one stream, in program order: xoshiro256**
seeded through SplitMix64.

**Gradients.** `max` and `min` give the gradient to the first of ties, `maximum` and
`minimum` split it, and `relu` and `abs` have slope 0 at 0.

**Limits.** An implementation may limit how many calls and blocks are open at once, to no
fewer than 1,000 calls and 5,000 blocks. One more is a runtime error at that op. A block is a
region of an `if`, a `match` arm, a loop's condition or body, or the right side of `and_then` or
`or_else`. `main` isn't counted as a call, and neither is a global's body. The Rust
interpreter's limits are exactly these.

**The program.** It runs `main` after the globals. `main` has no parameter, or one of type
`list[str]`, the program's arguments, and returns `()` or a `@std.Result`. The exit
status is 0, also for a `Result.Ok` whatever it holds, 4 for a `Result.Err`, whose value
is printed on stderr, and 3 after a runtime error.

**Left to the reference interpreter.** This document doesn't fix the last bits of the
math functions, the order in which a reduction or `matmul` adds, the algorithm that turns the
stream into draws, how `print` lays out a value, or the text of an error. The Rust
interpreter defines them.

### Bits and wrapping

**`to_bits %a`** gives the bits of each element of `%a`, in the unsigned
integer type of its width, and keeps the shape:

| Element type of `%a` | Result |
|---|---|
| `f8e4m3`, `f8e5m2`, `i8`, `u8` | `u8` |
| `f16`, `bf16`, `i16`, `u16` | `u16` |
| `f32`, `i32`, `u32` | `u32` |
| `f64`, `i64`, `u64` | `u64` |

The bits of a signed integer are its two's complement, and an unsigned one is
unchanged. An `i4` or a `bool` is a runtime error, since no unsigned type has
its width. Where the element type of `%a` is a variable or unknown, so is the
result's: the line prints `_`, and the value has the type above for the
element type `%a` has as the program runs.

**`from_bits %a`** goes back. The line's type names the result's element type
`T`, and `%a` holds unsigned integers of `T`'s width. In source code there is
one function per type, and all of them become this one form: `f16_from_bits`,
`bf16_from_bits`, `f32_from_bits`, `f64_from_bits`, `f8e4m3_from_bits`,
`f8e5m2_from_bits`, `i8_from_bits`, `i16_from_bits`, `i32_from_bits` and
`i64_from_bits`. A weak integer takes the unsigned type and must fit it. An
operand of any other element type is a runtime error.

```efe-ir
  %0 = from_bits %w : f16 @16:15..16:31
  %1 = from_bits %w : bf16 @16:36..16:53
```

```efe-ir
  %0 = to_bits %x : tensor[_; ..S] @25:11..25:21
  %1 = to_bits %y : tensor[u32; 2] @25:23..25:33
```

**Every pattern is kept.** Both ops are exact for every bit pattern: the sign
of `-0.0`, the infinities, and every NaN with its sign, its payload and whether
it is quiet or signalling. So is everything that moves a float without
computing with it: slots, globals, calls and returns, region results, struct
fields, layer members and enum fields, lists and maps, `array`, `index`,
`index_set`, `reshape`, `transpose`, `expand`, and `convert` to the type a
value already has. An op that computes a float may give any NaN pattern when
its result is a NaN, and that includes `neg`, `abs` and `convert` to another
type.

**`wrapping_add %a, %b`, `wrapping_sub %a, %b` and `wrapping_mul %a, %b`** take
integers, `i4` included, and broadcast as `add` does. Each element is the exact
sum, difference or product modulo 2^w, where w is the type's width: the one
value of the type that differs from the exact result by a multiple of 2^w.
`add`, `sub` and `mul` still stop at an overflow.

Both operands must be values of one type before the operation. One of another
type is converted as for `add`: a weak integer takes the other side's type, and
a typed scalar beside a tensor of integers takes the tensor's. A value that type
can't hold is a runtime error and never wraps, so 300 beside a `u8` stops the
program.

**A number without a type.** `to_bits` of a weak value, and a wrapping
operation on two of them, is a runtime error, because the width decides the
answer. A checked program meets it only through a value of unknown type.

**Gradients.** `to_bits` of a value that is being followed for a gradient is a
runtime error, since no gradient passes through its bits. While a call of a
function marked `tape` runs, and no call of another such function encloses it,
these are followed, in it and in everything it calls:

- each float tensor or scalar it was given as an argument, alone or in the
  fields of a struct or the members of a layer (its buffers too), whether or
  not it is the target of the `grad`. An item of a list or map argument and a
  field of an enum argument aren't followed;
- each float result of an op with a followed operand, wherever it is kept,
  except that of `round`, `floor`, `ceil`, `zeros_like` or `ones_like`, which
  have a zero gradient, a draw of `normal` or `uniform`, and the result of
  `grad` itself. An integer or a text computed from a followed float isn't
  followed, and neither is a float made from it.

What that outermost call returns is no longer followed. No other type is followed, so
`from_bits` and the wrapping operations never raise this error.

## 10. Constants

```ebnf
Const   = Integer | Float | "true" | "false" | String | "()" ;
Float   = [ "-" ], Digits, ( ".", Digits, [ Exp ] | Exp ) ;
Exp     = ( "e" | "E" ), [ "+" | "-" ], Digits ;
String  = '"', { Char | Escape }, '"' ;
Escape  = "\\", ( '"' | "\\" | "n" | "t" | "r" | "0" | "u{", Hex, "}" ) ;
```

**Numbers.** The digits of a numeric constant are an exact decimal
value. An integer constant is a whole number, possibly negative, with no leading
zero, and zero is `0`, never `-0`. A float constant has a point or an exponent. It
is the source literal's text without underscores, with a leading `-` when the
source negated it, so `00.50` and `1E+5` stay as they are. The line's type says what the value
becomes. An integer constant can have a float type, from `1` where a float
is expected or from `1_f32`. It is that whole number, rounded as below:

```efe-ir
  %0 = const 1152921573326323713 : f32 @7:26..7:45
```

This is 2^60 + 2^36 + 1, just above the midpoint between two `f32`s, so it
is 1152921642045800448. Through `f64` it would be 1152921504606846976.

**Float meaning (decision 247).**

- **Concrete float type.** With a concrete float type, or an element-type
  variable bound when the function runs, a constant is its exact decimal
  rounded once, to nearest with ties to even, directly to that type,
  never through `f64`.
- **`{float}`.** A `{float}` constant's value is its decimal rounded once
  to `f64` when its `const` runs. `adapt` and `global.get` to another
  float type then convert that `f64`, to nearest with ties to even. A weak
  constant can therefore round twice, by design (decisions 128 and 136).
- **An integer where a float is wanted.** A whole number written without a
  point can have the type `{float}`: `const 1 : {float}` is the `f64` 1.0. An
  integer that has a value of its own first, such as a constant or a size, is
  an `adapt %a : {float}` (decision 267).

```efe-ir
fn @main() @8:1..23:2 {
  %0 = const 1.000000059604644775390625000001 : f32 @11:18..11:50
  %1 = const 1.000000059604644775390625000001 : {float} @15:13..15:45
  %2 = adapt %1 : f32 @16:18..16:19
  %3 = global.get @G : f32 @17:18..17:19
```

`%0` is greater than 1.0, while `%2` and `%3` are exactly 1.0: the `f64`
nearest the decimal is the midpoint between 1.0 and the next `f32`, and
that midpoint ties to even.

**Limits.** A checked program never holds a constant outside its type's
range:

- an integer must fit its type;
- a float must round to a finite value of its type;
- a `{float}` must round to a finite `f64` (decision 245).

**Strings.** A string holds the text with these characters escaped:

- `"` as `\"`, `\` as `\\`, LF as `\n`, tab as `\t`, CR as `\r`, and NUL
  as `\0`;
- every other Unicode control character, and every character in the
  ranges below, as `\u{h}`, where `h` is lowercase hexadecimal with no
  leading zeros.

Every other character appears as itself, and no character is escaped another way.

| Invisible ranges escaped as `\u{…}` |
|---|
| U+00AD, U+034F, U+061C, U+180B–U+180F, U+200B–U+200F, U+202A–U+202E, U+2060–U+2064, U+2066–U+206F, U+FE00–U+FE0F, U+FEFF, U+FFF9–U+FFFB, U+13430–U+1343F, U+1BCA0–U+1BCA3, U+1D173–U+1D17A, U+E0001, U+E0020–U+E007F, U+E0100–U+E01EF |

```efe-ir
  %0 = const "tab\there \"quoted\" back\\slash zero\u{200b}width" : str @15:5..15:57
```

## 11. What a reader checks, and facts it derives

**Checked.** A reader rejects a file that breaks a rule of sections 2 to 8, but those
listed below and where one says otherwise. Of sections 9 and 10 it checks the spelling, that every name
exists, the number of operands where a declaration fixes it, the options' names, and
that `struct.new`, `layer.new` and `enum.new` have the type they make.

**Not checked.** The rest of sections 9 and 10 also holds in every file that `efe ir`
writes, and a backend relies on it, but a reader need not check it:

- the type an op's result has, such as that of `call`, `field`, `local.get`,
  `global.get` or `eq`, and the types and the number of a built-in's operands;
- that a constant has a value of its type;
- where `check`, `check.call`, `adapt`, `.?f` and `call.method` are used, and that a
  range a `for` runs over has an end;
- that every branch of an `if` or `match` of type `never` leaves the function, and
  that `unreachable` follows it;
- where `own` is used, and the parameters that `size_of` marks;
- an uppercase first letter of an element-type variable;
- that a constant a type names as a size is an integer.

**Derived.**
These follow from the text by fixed rules, without scope reasoning:

- **Callees and globals.** A call's callee is the function of that name,
  and `global.get`'s global is the global of that name. In a file, no two
  functions, no two globals and no two layouts have the same name.
- **Entry point.** The entry is the function named exactly `main`. A function
  of another module has a `.` in its name, a method or initializer `::`, and
  global initializers are not printed as functions.
- **A function's kind.**
  - A method is one a layer lists as `fn m = @F`.
  - A member initializer is one a layer member names as `= @F`.
  - A global's initializer is its `global` block.
  - Any other function is an ordinary item.
- **Prelude.** A layout or function belongs to the prelude when its name
  starts with `std.`. A function's locations are then `@std:` locations. A
  program's own layer called `std` has members `@std::m`, which don't start
  with `std.`.
- **Indices.** A parameter's value is `%name`. A field's index, a known
  `field` or `field_set`'s index, and a variant's index all come from the
  name's position in the layout.
- **Elided ops.** A line without `%n =` and a type has type `()`.
- **Bare type names.** An `@Name` type without brackets has every size and
  type argument unknown.
- **Sizes of a layer.** A bare size in a layer's method or initializer that
  isn't in the function's brackets is that layer's.

## 12. Not in the text

These parts of the Rust seed's `Module` are internal and are not
printed:

- the source length;
- the declaration spans of structs, enums and layers;
- declaration identifiers;
- the known integer value a scalar's type may carry during checking. The
  seed's `push` compares static types to pick a faster path, so the value
  can change its speed, never its result.

The prelude's source offsets are printed as `@std:` locations instead.

## 13. Versions

`efe-ir 1` is frozen. The reader in Efe, `compiler/ir_check.efe`, reads every golden
and prints it back byte for byte.

A new form, a removed form and a changed form each need `efe-ir 2`: a new number in
the header and a new document, `efe-ir-2.md`. So does any change to what a form
means. In this document only the wording may still get clearer, where the meaning
stays the same.

`crates/efe_ir/tests/efe-ir-1/` holds what was frozen: a copy of the goldens, and a
list of every form with the grammar above. They change only with `efe-ir 2`. Tests
compare the list with the compiler and with this document, and the reader must read
every copy and print it back exactly. The compiler may still lower a program to
other ops of `efe-ir 1` than it does today.

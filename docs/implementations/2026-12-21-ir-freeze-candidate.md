# IR freeze candidate (`efe-ir 1`)

- **Date:** 2026-12-21
- **Status:** implemented; the owner's Linux review found one thing, fixed
  here (decision 256)
- **Scope:** `crates/efe_ir` (printer, lowering, verifier, goldens, inventory
  tests), `crates/efe_interp` (member checks, float literals),
  `crates/efe_resolve` (reserved type parameter names),
  `crates/efe_check` (literal range), `crates/efe_cli` (`efe ir -o`),
  `docs/ir/efe-ir-1.md`

## 1. Problem / Motivation

The Efe backend will read the text that `efe ir` prints. Today that text
has no version header and no written grammar, and nothing checks that it
carries every fact the in-memory `Module` holds. Some facts are missing.
For example, `@Lin.init.b(%O: i64)` does not show that `%O` binds the
layer's dimension (`Param::size_of`).

This is PR 4 of the five pre-freeze changes in
[the pre-freeze plan](../self-hosting/pre-freeze.md). PRs 1–3 (#31, #32 and
#33) have merged. PR 5, the Efe reader, declares `efe-ir 1` frozen once it
parses and reprints every golden byte for byte.

Acceptance, from the plan:

- the printer emits the candidate format, with `efe-ir 1` as its first
  line, and every golden is migrated;
- the grammar and the per-operation reference are written;
- every field of `Module`, `Function`, `Op` and their layouts is accounted
  for in the text.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_ir/src/lib.rs` | Adds `HEADER`, the `efe-ir 1` first line. |
| `crates/efe_ir/src/print.rs` | Frames the text as the header, one blank line and the declarations; an empty module prints the header line alone. Adds a unit test. |
| `crates/efe_interp/src/lib.rs` | Exposes decision 220's staged write as `write_file`, so `efe ir -o` shares it. |
| `crates/efe_cli/src/main.rs` | Adds `efe ir <file> -o <out>` (either order, once), which writes the exact bytes or leaves `<out>` untouched. |
| `crates/efe_cli/tests/cli.rs` | Tests `-o` bytes, a failed check, a failed write, a failed replace onto a directory, bad arguments and an empty program. |
| `crates/efe_ir/tests/programs/*.ir`, `crates/efe_ir/tests/snapshots/tiny_transformer.ir` | All 26 goldens gain the header. |
| `crates/efe_ir/src/print.rs` (spellings) | Prints `size_of` on initializer parameters (decision 240), every prelude enum and function as `std.<name>` in layouts, types, ops and calls (241), function variables in the declaration brackets with `..S` and `dtype E` markers (242), and ` : ty` after match-arm bindings and the `for` variable (243). |
| `crates/efe_ir/tests/constructs.rs` | The function-lookup helper also finds `fn @f[`, the form a function with variables now has. |
| Goldens (spellings) | 13 program goldens change on 53 lines and the transformer snapshot on 13; every changed line shows at least one of the five spellings above. |
| `crates/efe_ir/src/lower/func.rs` | A `for` variable gets the checker's type, the list's element type for a list loop, where it was always `i64` (decision 244). |
| `crates/efe_ir/tests/constructs.rs` (loops) | `every_loop_form_types_its_variable` pins the variable type of every loop form. |
| Goldens (loop types) | Three `for` headers change from `i64` to `T`, `str` and `str`. |
| `crates/efe_check/src/ty.rs` | `Names::layer_name(def, own)`, defaulting to the layer's name, so the checker's diagnostics are unchanged while the IR printer can mark the own view. |
| `crates/efe_ir/src/print.rs` (types) | Declared types are `@Name` in types, and an own layer is `own @Lin` (decision 248). |
| `crates/efe_ir/tests/programs/type_names.*` | Fixture: a program's `struct f32` (`@f32`) beside the built-in `f32`. |
| `crates/efe_ir/src/print.rs` (names) | `unknown` as a type argument, `::` before members, `@N` for constant sizes (decisions 249–251). |
| `crates/efe_check/src/ty.rs` (arguments) | `Names::any_argument`, `_` in diagnostics and `unknown` in the IR. |
| `crates/efe_ir/src/lower/{mod,func,expr}.rs`, `types.rs`, `verify.rs` | Match bindings' types, `settle` for variables left open, and the verifier's rule (decision 252). |
| `crates/efe_interp/src/interp.rs`, `interp/checks.rs` | One binding of a declaration's sizes per value built or written (decision 253). |
| `crates/efe_ir/tests/inventory.rs`, `tests/modules/`, 8 programs | The inventory and its fixtures. |
| `crates/efe_interp/tests/members.rs` | What building and writing check, their limits and their cost. |
| `docs/self-hosting/pre-freeze.md`, `HANDOFF.md` | PRs 4a and 4b before PR 5. |
| `crates/efe_resolve/src/{prelude,resolver}.rs` | `IR_TYPE_WORDS`, which no type parameter can be called (decision 256). |
| `crates/efe_resolve/tests/generics.rs`, `crates/efe_ir/tests/spec.rs` (words) | The names rejected on every kind of declaration and allowed as sizes; the guard on the specification's type grammar. |
| Goldens (type names) | 12 goldens change on 199 lines, each only by `@` before a declared type or `own ` before an own layer (7 lines), checked line by line with a script. |
| `docs/ir/efe-ir-1.md` | The specification: encoding and canonical input, file structure, tokens, locations, types, declarations, bodies, every operation, constants and float meaning, string escapes, the derivable facts and what is not printed (decision 233). |
| `crates/efe_ir/tests/spec.rs` | Checks that each of the specification's 16 `efe-ir` examples appears byte for byte in a golden. |

## 3. Implementation Approach

Planned work, each piece in its own commit:

1. **Header and `-o`.** Print `efe-ir 1` as the first line. Add
   `efe ir <file> -o <out>`, which writes the exact bytes (decision 234).
2. **Field audit.** Make one row per field of `Module`, `Function`, `Op`
   and their layouts. Classify each as printed, derivable, internal to
   Rust, or missing. Print every missing fact explicitly (decision 235).
3. **Specification.** Write `docs/ir/efe-ir-1.md` (decision 233), covering:
   - the encoding and canonical-only input (decision 234);
   - the lexical, module, type and body grammar;
   - the location rules;
   - the per-operation reference.
4. **Inventory tests.** Check that every golden starts with `efe-ir 1`,
   and add exhaustive matches over `OpKind` and the other enums, so a new
   variant does not compile until the reference covers it (decision 236).
5. **Goldens.** Migrate every golden. Add the overlapping-lines, Unicode
   column, CRLF and checkout-directory fixtures, and the G4 module and
   file-I/O fixtures.

The location rules already hold in the printer and only need writing down:

- imported modules print as `@module.path:` and the prelude as `@std:`;
- lines and columns are 1-based, columns count Unicode scalar values, and
  the end is exclusive;
- LF, CRLF and a lone CR each end a line, and a leading byte-order mark is
  skipped.

### Field audit

Every field of the in-memory IR (`crates/efe_ir/src/ir.rs` at `bbb6b22`),
with how `print.rs` writes it. Classes:

- **Printed:** the text carries it.
- **Derivable:** a reader recovers it by the stated rule, without scope reasoning.
- **Internal:** only the Rust seed uses it, and neither the interpreter nor a backend needs it.
- **Missing:** a reader needs it, and the text lacks it. Decision 235 requires a spelling, and these are listed after the tables.

Column `Uses` notes who reads an unprinted field (counted with `grep` in `crates/efe_interp/src` and `crates/efe_ir/src/verify.rs`).

#### `Module`

| Field | Printed as | Class |
|---|---|---|
| `functions` | One `fn @name… {…}` block each. Prelude functions come first, then the program's, both in `functions` order. A `GlobalInit` function is printed only inside its `global`. | Printed. `FuncId` is derivable: a call names its callee `@name`, and function names are unique. |
| `globals` | `global @name: ty [untyped] @span {body}`, in evaluation order. | Printed |
| `structs` | `struct @Name[dims, type T] where … { f: ty, … }`, in source order. | Printed |
| `enums` | `enum @Name[type T] where … { V(f: ty), … }`. Prelude enums come before the structs, and the program's after them. | Printed, except `prelude` (see `EnumLayout`). |
| `layers` | `layer @Name[dims] { param/buffer …; fn m = @F }` | Printed |
| `defs` | Not printed. Names appear wherever a declaration is referenced. | Derivable: a name in a type or an op resolves to the one layout, global or function of that name. Uses: interp reads `DefKind` 6 times to tell structs, enums and layers apart, which the layout's keyword gives. |
| `main` | Not printed. | Derivable: the function named exactly `main`. Methods and initializers carry a dotted name, and global inits are not printed as functions. Uses: interp, 3. |
| `source_len` | Not printed. | Internal: only the verifier's span bound uses it. |
| `prelude` (`PreludeSegment` `at`, `from`, `len`) | Not printed as segments. Every span inside one prints as `@std:line:col..line:col`. | Printed, as the `@std:` locations. |

#### Layouts

| Field | Printed as | Class |
|---|---|---|
| `Global.def` | Not printed. | Derivable from `name`. |
| `Global.name`, `ty`, `untyped`, `span` | `global @name: ty untyped @span` | Printed |
| `Global.init` | The body printed after the global's header. | Printed (inline) |
| `StructLayout.def` | Not printed. | Derivable from `name`. |
| `StructLayout.name`, `dims`, `type_params`, `bounds`, `fields` | `struct @Name[B, type T] where T: eq { f: ty }` | Printed |
| `StructLayout.span`, `EnumLayout.span`, `LayerLayout.span` | Not printed. | Internal: neither the interpreter nor the verifier reads them. |
| `FieldLayout.name`, `ty` | `name: ty` | Printed |
| `EnumLayout.def`, `VariantLayout.def` | Not printed. | Derivable from the names. |
| `EnumLayout.name`, `type_params`, `bounds`, `variants` | `enum @Name[type T] where … { V(f: ty), W }` | Printed |
| `EnumLayout.prelude` | Not printed. Prelude enums are only printed first, and a program enum can be named `Option` or `Result`. | **Missing.** Uses: the interpreter finds the standard `Option` for map `get` by this flag. |
| `VariantLayout.name`, `fields` | `V(f: ty)` or `V` | Printed |
| `LayerLayout.def` | Not printed. | Derivable from `name`. |
| `LayerLayout.name`, `dims`, `members`, `methods` | `layer @Name[dims] { … }` | Printed |
| `MemberLayout.name`, `role`, `ty`, `init` | `param name: ty = @Init` or `buffer …` | Printed |

#### `Function` and its parts

| Field | Printed as | Class |
|---|---|---|
| `name` | `fn @name` | Printed |
| `kind` (`FnKind`) | Not printed. | Derivable: `Method` and `Init` from the layout that lists the function (`fn m = @F`, `= @Init`), `GlobalInit` from its place inside a `global`, and `Item` otherwise. Uses: none in interp or verify. |
| `params` | `(%name: ty, …)` | Printed, except `Param.size_of`. |
| `Param.name`, `ty` | `%name: ty` | Printed |
| `Param.value` | Not printed. | Derivable: a parameter's value is `%name` in the body. |
| `Param.size_of` | Not printed. `@Lin.init.b(%O: i64)` does not say that `%O` carries `Lin`'s size `O`. | **Missing.** Uses: interp, 3, to bind sizes. |
| `ret` | ` -> ty`, omitted for `()`. | Printed (`()` when absent) |
| `vars` | Not printed. In `fn @Lin.forward(%self: Lin, %x: tensor[f32; R, I]) -> tensor[f32; R, O]`, `R` is the function's variable, while `I` and `O` are `Lin`'s dimensions. | **Missing.** Uses: none directly, but a reader cannot tell a fresh per-call variable from another name without scope reasoning. |
| `prelude` | Not printed as a flag. | Derivable: its span is `@std:`. |
| `type_params`, `bounds` | `[type T]`, ` where T: eq` | Printed |
| `slots` (`Slot.name`, `ty`) | `local $name: ty` (`$name.1` for a repeat) | Printed |
| `body` | The region between `{` and `}` | Printed |
| `values` (the type of every value) | `: ty` after each defined result. Parameters carry their declared type. An elided unit op is `()`. | Printed, except the values defined without an op line: match-arm bindings (`@Shape.Rect(w: %7, h: %8)`) and the `for` variable (`for %3 in %2`). Those are **missing.** Uses: interp, 15. |
| `tape` | ` tape` | Printed |
| `span` | `@line:col..line:col` | Printed |

#### `Op`, `MatchArm` and `ArmPattern`

| Field | Printed as | Class |
|---|---|---|
| `Op.result` | `%n =`, numbered in definition order. Omitted for an unused unit op. | Printed / derivable (numbering rule) |
| `Op.ty` | ` : ty`, omitted for an unused unit op. | Printed (`()` when omitted) |
| `Op.span` | `@line:col..line:col`, with a module label or `@std:` | Printed |
| `Op.kind` | The operation name (`OpKind::name`) and operands, per the table below. | Printed |
| `MatchArm.patterns` | Alternatives joined by ` \| ` | Printed |
| `MatchArm.binds` | `@E.V(field: %n, …)`, field names in place of field indices | Printed; the index is derivable from the field name. The bound values' types are missing (see `values`). |
| `MatchArm.body` | `pattern => { … }` | Printed |
| `ArmPattern::Variant`, `Int`, `Range`, `Bool`, `Str`, `Wild` | `@E.V`, `48`, `50..58` (bounds optional, end exclusive), `true`, `"fn"` (escaped), `_` | Printed |

#### `OpKind`

| Variant | Spelling | Class |
|---|---|---|
| `Const` | `const 1`, `const 3e-4`, `const true`, `const "s"`, `const ()` | Printed |
| `GlobalGet` | `global.get @name` | Printed; `GlobalId` is derivable by name. |
| `Dim` | `dim %v, axis` | Printed |
| `DimUnbound` | `dim.unbound name of Layer` (or just `name`) | Printed |
| `Unary` | `neg %a`, `not %a` | Printed |
| `Binary` | `add %a, %b` and the other 19 `BinOp` names | Printed |
| `Convert`, `Adapt` | `convert %a`, `adapt %a` | Printed |
| `Array`, `ListNew`, `MapNew` | `array %a, …`, `list.new %a, …`, `map.new %k: %v, …` | Printed |
| `Range` | `range %a..%b` (either side optional) | Printed |
| `Index`, `IndexSet` | `index %b[%i, …]`, `index_set %b[%i, …], %v` | Printed |
| `Field`, `FieldSet` | `field %b.name`, or `%b.?name` when the index is unknown; `field_set %b.name, %v` | Printed; a known index is derivable from the field name. |
| `StructNew`, `LayerNew` | `struct.new @S(%a, …)`, `layer.new @L(%a, …)` | Printed |
| `EnumNew` | `enum.new @E.V(%a, …)` or `@E.V` | Printed |
| `Call`, `CheckCall` | `call @f(%a, …)`, `check.call @f(%a, …)` | Printed |
| `CallMethod` | `call.method %b.name(label: %a, …)` | Printed |
| `Builtin` | the built-in's name (62 of them; every `parse_<type>` is `parse`, with the type the op's), then args and `axis: %v`-style options | Printed |
| `Print` | `print label: %a, …` | Printed |
| `Grad` | `grad %loss, wrt: %x` | Printed |
| `Check` | `check %v, reason` (8 reasons) | Printed |
| `LocalGet`, `LocalSet` | `local.get $s`, `local.set $s, %v` | Printed |
| `If` | `if %c {` … `} else {` … `}` | Printed |
| `Match` | `match %v {` arms `}` | Printed |
| `For` | `for %iv in %range {` … `}` | Printed, except the variable's type (missing). |
| `While` | `while {` cond `} do {` body `}` | Printed |
| `LogicThen` | `and_then %l {` … `}`, `or_else %l {` … `}` | Printed |
| `Yield`, `Return`, `Condition`, `Unreachable` | `yield [%v]`, `return [%v]`, `condition %c`, `unreachable` | Printed |

#### Missing facts

Four facts needed a spelling (decision 235). The owner chose them on 21 December 2026:

1. `Param.size_of`: which layer size an initializer's parameter carries. Spelled `%O: i64 size_of O` (decision 240).
2. `EnumLayout.prelude`: which enums are the standard library's. Every prelude item is named `@std.<name>` (decision 241), so the prefix marks it, and `Function.prelude` gets the same marker.
3. `Function.vars`: the dimension, rank and element-type variables a signature declares, bound afresh at each call. Declared in the brackets, as in `fn @f[B, ..S, dtype E, type T]` (decision 242).
4. The types of the values defined without an op line: match-arm bindings and the `for` variable. Written as ` : ty` after each value (decision 243).
5. `Ty::Layer.own`, found when auditing the type writer: `self` inside a layer's own methods, where the interpreter conforms every member when a value is checked against the type. Written `own @Lin` (decision 248).

The derivable rules above assume unique names: one function per name, one layout or global per name, and the entry as the one function named exactly `main`. The inventory tests (piece 4) will assert these over every golden, so the rules stay checked rather than assumed.

## 4. Mathematical / Statistical Details

None planned. This change is structural.

## 5. Design Decisions

**Owner decisions, 21 December 2026.** These are also in
`memory/MEMORY.md`.

233. **Where the IR specification lives.** The `efe-ir 1` grammar and
     per-operation reference live in `docs/ir/efe-ir-1.md`. After the
     freeze, that file changes only for wording that leaves the meaning
     alone. Anything else goes into `docs/ir/efe-ir-2.md`.
234. **Canonical input only, written with `-o`.** A reader accepts only the
     canonical bytes the printer writes. `efe ir <file> -o <out>` writes
     those exact bytes, because Windows PowerShell 5.1's `>` saves UTF-16
     with a byte-order mark. The specification documents `-o` as the way
     to produce reader input. Reader errors name what they found
     (byte-order mark, UTF-16, CRLF, tab) and point to `-o`.
     `.gitattributes` already keeps the goldens LF.
235. **Print every missing fact.** Every fact the field audit finds
     missing from the text, such as `Param::size_of`, is printed
     explicitly. Readers never recover meaning by scope reasoning.
236. **Inventory tests, no Rust parser.** Rust tests check that every
     golden starts with `efe-ir 1`, and exhaustive matches over `OpKind`
     and the other IR enums make a new variant fail to compile until the
     reference covers it. The Efe reader in PR 5 stays the first parser.
237. **`efe ir -o` writes like decision 220.** It stages a temporary file
     in the destination directory and replaces `<out>` only after a
     successful write. A compile error or a failed write leaves an
     existing `<out>` intact.
238. **Header, then a blank line.** The text starts with `efe-ir 1`, then
     an empty line, then the declarations. The grammar states exactly what
     a module with no declarations prints.
239. **Commits for PR 4.** Commit each planned piece locally once fmt,
     Clippy and its tests pass, starting with the record and decisions
     233–239. Ask before any push.
240. **Spell an initializer's size parameter `size_of`.** A parameter that
     carries a layer size prints its type and then the size:
     `fn @Lin.init.b(%O: i64 size_of O)`.
241. **Every prelude item is named `std.<name>` in the IR.** Prelude enums,
     structs and functions, and every use of them in types, ops and calls,
     always print as `@std.<name>` (`std.Option[i64]`,
     `enum.new @std.Option.None`, `call @std.contains(…)`). This replaces
     today's spelling, where a prelude enum prints as `@Option` unless the
     program declares its own `Option`. Imported modules are already
     qualified everywhere (`@geo.shapes.Shape`). Only IR names change:
     program output stays `Option.Some(v: 1)`. Because decision 215
     reserves `std`, the prefix also marks which layouts and functions
     are the standard library's.
242. **Function variables go in the declaration brackets.** A function
     declares its dimension, rank and element-type variables in the
     bracket that structs already use, before its type parameters:
     `fn @f[B, ..S, dtype E, type T](…)`.
243. **Type every value defined without an op line.** Match-arm bindings
     and the `for` variable carry ` : ty` right after the value:
     `@std.Option.Some(v: %3 : i64) => {`, `for %3 : i64 in %2 {`.
244. **Fix the list loop variable's type in PR 4, in its own commit.** A
     `for` variable has the type the checker gives it: a range literal's
     bounds' integer type, `i64` for a range value, a list's element type,
     and `unknown` for an `unknown` iterable. Until now lowering typed the
     variable of every loop over a list as `i64`. A test pins every loop
     form, and the record says which analyses read the type.
245. **Reject an untyped float literal past `f64` at compile time.** A
     weak or generic float literal beyond `f64`'s finite range fits no float
     type, so it is a compile error worded like the integer one: "float
     literal `1e400` is too large for any float type; the widest, `f64`,
     holds up to 1.7976931348623157e308" (or "too small", with "down to",
     for a negative one). Valid IR then never holds an unrepresentable
     `{float}` constant. The interpreter's runtime check stays only as a
     backstop.
246. **Exact rounding for the narrow float types gets its own PR before
     PR 5.** It changes no IR text. Until it lands, a typed `f16`, `bf16`,
     `f8e4m3` or `f8e5m2` constant rounds through `f64` (decimal to `f64`,
     then to the type), which is a known deviation from decision 247.
     - That PR adds one integer-only routine for every float type, `f32`
       and `f64` included, so Rust's own parse can check the shared path.
     - The interpreter and the checker's range check both use it.
     - Tests compare it against Rust's parse on `f32` and `f64`. For `f16`,
       `bf16` and the `f8` types, they run at every midpoint (just below,
       exactly at, just above), at each type's largest finite value and
       overflow threshold, and at the smallest subnormal.
247. **What a float constant means.** A float constant keeps its source
     text without underscores.
     - With a concrete float type, or a dtype variable bound when it runs,
       a constant is its exact decimal rounded once, to nearest-even,
       directly to that type, never through `f64`.
     - A `{float}` constant's value is its decimal rounded once to `f64`
       when its `const` runs. `adapt` and `global.get` to another float
       type convert that `f64` with round-to-nearest-even, so a weak
       constant can round twice, by design. Decisions 128 and 136 stand.
     - Decision 137's compile-time check for an adapted constant uses the
       same `f64`-then-convert path, so the check and the run agree at the
       overflow edge.
     - The `float_constants` fixture pins both cases:
       `let x: f32 = 1.000000059604644775390625000001;` is greater than
       1.0, while the same literal through `let c` and through a top-level
       `let G` gives exactly 1.0.
248. **Declared types are named with `@` in types, and an own layer is
     `own @Lin`.**
     - Every struct, enum and layer is written `@Name` wherever a type names
       it, as layouts, ops and calls already do: `%v: @f32`, `list[@Lin]`,
       `@std.Option[i64]`, `@geo.shapes.Shape`.
     - The view of a layer from its own methods, where its dimensions are
       fixed sizes, is `own @Lin`, as in `%self: own @Lin`.
     - A bare word in a type is then always a built-in, an IR word such as
       `own`, or a variable from the function's brackets.
     - Before this, a program's `struct f32` and the built-in `f32` printed
       the same. The `type_names` fixture pins the difference.
249. **Type arguments spell the two unknowns apart.** As a type argument,
     `unknown` is anything and `_` is a scalar of unknown element type, as
     both already are when they are a whole type: `list[unknown]`,
     `list[_]`. As a size or a tensor's element type, `_` is unknown, as
     before. The two behave differently in a run-time check, and both
     printed `list[_]`.
250. **`::` separates an item from its members.** `.` separates modules
     and the item; `::` comes before a layer's method (`@Lin::forward`),
     a member's initializer (`@Lin::init::b`) and an enum's variant
     (`@Shape::Circle`, `@std.Option::Some`), wherever they are named. A
     layer `Lin` and a module `Lin`, or an enum `Shape` and a module
     `Shape`, printed the same names before. Only IR text changes: program
     output and diagnostics stay `Option.Some(v: 1)`. The inventory test
     asserts that function names, and type names, are unique in a module's
     IR.
251. **A size that names a constant is `@N`.** `tensor[f32; @N]`, as in
     `global.get @N`, also when imported (`@geo.N`) and inside a size
     expression (`@N + 1`). A bare size is always a variable: from the
     function's or layout's brackets, or one of the function's own layer's
     sizes.
252. **Fix the two lowering leaks in PR 4, one commit each.**
     - (a) A match arm's bindings take the matched value's type arguments.
       They had the enum's own type variable.
     - (b) A size, rank or element type the checker inferred for one call
       and left open, or a callee's own variable, is written as unknown in
       the caller. A program that passed a later check only through the
       leak now fails it, as the annotated program does.
     - The verifier rejects any leftover inference variable, and any
       variable not declared in the function's or layout's brackets or by
       the function's own layer.
253. **A declaration's sizes hold across its members.** `struct.new` and
     `layer.new` check every member against its declared type, with one
     binding of the declaration's sizes made afresh for each value built.
     What a list, map or generic value carries counts, not only a plain
     tensor's shape.
     - A write to a field checks the value against the field's type with
       the sizes and arguments the struct's static type knows
       (`check %u, field : tensor[f32; 2]` for a `Q[2]`), whatever the
       field's type is. Before, a write from untyped code was checked only
       where the type carried something.
     - Where a size isn't known statically, `field_set` checks the
       resulting value with one fresh binding, as `struct.new` does. A
       layer's sizes are never in its type, so its writes always do.
     - The cost is one shape or carried-type comparison per member. A list
       or map is never scanned, so one that carries `_` for its items'
       size passes.
254. **Checks for items entering a list or map get their own PR before
     PR 5,** because they change what the IR contains. Today
     `l[0] = u`, `push(l, u)` and `m["b"] = u` accept a size-3 tensor into
     size-2 items, while an annotated literal rejects it.
     - Audit every way an item enters: `index_set`, `push`, map inserts,
       `get_or`'s default, and every other built-in or prelude function
       that stores one.
     - Lowering emits a check against the static item type where the
       value's own type leaves something open, and none where the types
       already prove it, so typed loops keep today's IR and speed.
     - Rerun the append and grouping scaling tests, the footprint gates
       and movefuzz.
     - Until then the specification says what these ops check today, and
       that it changes before the freeze.
255. **PR 4b also covers `where` constraints and containers that carry no
     item size.** Both decide what a backend can trust in the text, so both
     are settled before PR 5.
     - `where E: float` on an element-type variable is printed in the IR and
       checked at run time for untyped callers, as a commit of its own.
       Every other `where` constraint is audited the same way.
     - A list or map that doesn't carry its items' size passes for one that
       names it, and reading an item then gives a value of another size than
       the line's type says. How to fix it is **open**. The owner prefers a
       constant-time check when an item is read (indexing, loops, `get`,
       match bindings) and the container doesn't carry the size its static
       type claims. The options come with their cost on the hot loops.
     - Until then the specification says plainly that an item's static size
       isn't guaranteed in this case.
     - PRs 4a and 4b start only after PR 4 has been reviewed.
256. **A type parameter can't take a word that IR types write bare.**
     `range`, `never`, `unknown` and `own` are rejected on functions,
     methods, structs and enums, with the message and help line of `str` and
     `list`. In `fn g[type unknown](x: unknown, u)`, both parameters printed
     `unknown`, the first meaning the variable and the second any type.
     - The list comes from the bare words in the type grammar of
       `docs/ir/efe-ir-1.md`. A test fails if a word is added there that a
       type parameter can still take.
     - `own` always stands before an `@`, so it was never ambiguous. It is
       reserved for clarity.
     - A size variable may have any of these names, since its position tells
       it apart. An element-type variable starts with a capital.

## 6. Verification

### Linux review

By the owner, on `3c8d3f7`, with rustc 1.97.0:

| Check | Result |
|---|---|
| Release tests | 1,064 passed. Windows has one more, a Windows-only test in `crates/efe_cli/tests/file_io.rs`. |
| Movefuzz, 60,000 programs, seed 770135 | Passed |
| Boundaryfuzz, 100,000 programs, seed 918273 | Passed |
| An independent checker in Python, written from the specification | Accepts all 37 goldens |
| Instructions in a 3-step training run | 39,621,021,206 on `main`, 39,621,029,015 on the PR |

**Finding.** A type parameter could be called `unknown`, `range` or `never`,
on functions, structs and enums. `fn g[type unknown](x: unknown, u) -> unknown
{ x }` printed `%x: unknown, %u: unknown`, where the first is the variable
and the second any type, so section 6's rule for bare words failed.

**Fix (decision 256).** The resolver rejects those names and `own` as it
rejects `str` and `list`, once per declaration, however often the name is
used:

```text
error: `unknown` is already a built-in type
  = help: give the type parameter another name, such as `T`
```

- `no_type_parameter_is_a_word_of_the_type_grammar` reads the words out of
  the grammar in section 6 and tries each as a type parameter. It fails with
  `"blob[", Type, "]"` added to the grammar, and with `range` taken off the
  reserved list.
- Element-type variables can't collide: the parser takes only a capitalized
  name as one, and every word of the grammar is lowercase.
- No golden changed.

### Final checks

Windows 11, rustc 1.95.0, on the commit that reserves the names (decision
256):

| Check | Result |
|---|---|
| `cargo fmt --all --check`, `clippy --workspace --all-targets -D warnings`, `rustdoc -D warnings` | Clean |
| `cargo test --workspace` | 1,067 passed; `footprint` is ignored in debug by design |
| `cargo test --workspace --release` | 1,068 passed |
| `footprint` | Passed |

The long fuzz runs weren't repeated: the change only rejects names.

**Two timing tests failed on the first run,** one in each suite, with the
search indexer and other apps busy on the machine. The table is the second
run, of the same code.

| Test | First run | Repeated alone |
|---|---|---|
| `a_weak_list_converts_once_for_a_loop_of_calls` (debug) | 3.25 s for 100,000 calls against 0.28 s for 25,000 | 12 of 12 passed with the change, 12 of 12 on `3c8d3f7` |
| `every_shape_takes_linear_time` (release) | One shape at 8.1 times, where the bound is 8 and linear is 4 | 1 of 12 failed with the change, 2 of 12 on `3c8d3f7`, each on another shape. Later, alternating: 20 of 20 passed on `main` and 20 of 20 with the change |

They compare wall times, so a busy machine can fail them. Nothing here points
to the change or to this PR.

#### Before the review's fix


Windows 11, rustc 1.95.0, on `0696f3f`. The commits after it, up to
`3c8d3f7`, change only documents.

| Check | Result |
|---|---|
| `cargo fmt --all --check`, `clippy --workspace --all-targets -D warnings`, `rustdoc -D warnings` | Clean |
| `cargo test --workspace` | 1,064 passed; `footprint` is ignored in debug by design |
| `cargo test --workspace --release` | 1,065 passed |
| `footprint` | Cons: 64,000,000 live and 64,000,261 peak bytes. Ints: 8,388,688 live and 8,388,948 peak. |
| Movefuzz, 100,000 programs, seed 215544629 | All the same with moves on and off. 23,262 write at a loop variable's key; a write ran at a match binding's item in 6,741 and at the binding itself in 6,222. |
| Boundaryfuzz, 200,000 programs, seed 1622902172 | 121,480 fit and ran the same; 78,520 failed on the boundary's line in both forms |

CI's four jobs (Linux, Windows, macOS and Rust 1.85) passed on `3c8d3f7`. An
Efe reader of the text is PR 5.

The sections below are in the order the work was done, each with the numbers
of its own commit.

### Header and `efe ir -o`

Windows 11, rustc 1.95.0, run from the worktree root in Git Bash:

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` are clean.
- `cargo test --workspace` passes 1,035 tests (1,031 before this piece plus 4 new CLI tests); `footprint` is ignored in debug by design.
- The goldens were regenerated with `EFE_BLESS=1 cargo test -p efe_ir --test constructs --test sample`. Every one of the 26 diffs is a single hunk at line 1 that adds only `efe-ir 1` and, where the old text started with a layout, one blank line. 14 goldens already started with a blank line, so they gain 1 line; 12 gain 2.

`ir_o_onto_a_directory_fails_and_leaves_it_alone` exercises the failed-replace path: with `-o` naming an existing directory, the rename of the staged file fails, the command exits 2, the directory and its contents are unchanged, and no temporary file remains. The test checks only the exit code and the file state, because the operating system's reason differs by platform (Windows reported "Access is denied", os error 5, in a manual run). With it the `efe_cli` tests number 57.

Not covered: a write that fails part-way through the bytes, which the staged write leaves harmless by construction (decision 220) but no test provokes.

### Missing-fact spellings (decisions 240–243)

- fmt, `clippy -D warnings` clean; `cargo test --workspace` passes 1,036 tests.
- Goldens re-blessed: 66 changed lines in 14 golden files, counted with `git diff -U0` on this commit. In the 13 program goldens (53 lines): `std.` names on 27 lines, `size_of` on 4, a typed `for` variable on 7, typed match-arm bindings on 8 and bracketed function variables on 15. In the transformer snapshot (13 lines): a typed `for` variable on 7 and bracketed variables on 6, for example `fn @clip[dtype E, ..S]`. A line can show two spellings (an initializer's header has both `[O]` and `size_of O`), so the counts overlap. No changed line shows none of them.
- Finding: printing the `for` variable's type showed that lowering typed the variable of a loop over a list as `i64` (`for %0 : i64 in %xs` in the prelude's `contains`). The next commit fixes it in lowering (decision 244); in this commit the list loops in the goldens still show `i64`.

### Finding: the list loop variable's type (decision 244)

**What was wrong.** `loop_var` in `crates/efe_ir/src/lower/func.rs` typed
the variable of `for x in xs` over a list as `i64`, whatever the elements
were. This dates from G3b, which added list loops without updating it. Only
range loops were typed from their bounds. Printing the variable's type
(decision 243) exposed it. In the goldens, 3 of the 4 list loops were wrong:
the prelude's `contains` (`T`), and one `str` loop each in `lists` and
`maps`. The fourth iterates a `list[i64]`, where `i64` happened to be right.

**The fix.** Lowering now mirrors the checker's `loop_over`. A range literal
keeps its bounds' integer type, a range value is `i64`, a list gives its
element type, and an `unknown` iterable gives `unknown`. The goldens
changed on exactly those three `for` headers. No other op changed, so
lowering emits the same ops and the same `check` and `check.call` ops as
before.

**Who reads the type.** Counted in `crates/efe_interp/src` and
`crates/efe_ir/src/verify.rs`:

- **The interpreter's `for`:** the list path never reads it. The range path
  takes its counting dtype from it (`loop_bounds`). Range loops keep their
  type, and an `unknown` iterable falls back to `i64` there before and after
  the fix.
- **The move analysis (`moves.rs`)** reads value types in four places, and
  the fix changes what it sees for list loop variables:
  - `scalar_integer`, #31's repeated-integer-key matching: a `str` loop
    variable no longer looks like an integer key;
  - `is_list`, for index paths: a nested list's loop variable is now a list,
    so index paths through it are tracked;
  - the test that an index key is not a range;
  - `field_count`, for field paths: a `Point` from a struct-keyed map's
    keys now has fields.

  Moves never change what a program computes, and movefuzz checks that on
  100,000 programs.
- **Allocation sites (`interp/sites.rs`):** the `push` and `index_set` fast
  paths compare static element types. With `i64`, a `str` loop variable
  pushed onto a `list[str]` took the dynamic path; it now takes the typed
  one.
- **Boundary checks:** `interp/checks.rs` reads runtime values only, and
  lowering decides `check` and `check.call` from the checker's types at
  expression spans, not from `Function.values`. The golden diff confirms
  this, since no check op changed.
- **The verifier:** it only records the type when it defines the variable.

**Verification.** Windows 11, rustc 1.95.0. Everything ran on
`656d64b` plus this change (crates diff SHA-256 `104217e…`).

- `every_loop_form_types_its_variable` pins every form:
  - `list[T]` inside a generic: `T`;
  - `list[str]`: `str`;
  - nested lists: `list[i64]`, then `i64`;
  - `list[u8]`: `u8`;
  - `keys(m)` with string keys and with struct keys: `str` and `Point`;
  - `0..n` with `n: u8`: `u8`.

  With the old `loop_var` the test fails (`["i64"]` against `["T"]`).
- **Program output.** Release builds of `656d64b` and of this change ran
  `efe run` on all 25 golden programs, the transformer sample and the
  loop-form program. All 27 match in stdout, stderr and exit status.
  - 8 run to completion: `carried`, `enums`, `lets`, `lists`, `maps`,
    `patterns`, `type_params` and the loop-form program, which exercises
    every loop form at runtime.
  - 18 are lowering-only fixtures with no `fn main()`, and print the same
    error with exit 1.
  - The sample exits 3 in both, because it ran from a worktree without the
    `data/` directory. Its training is timed under decision 253 below.
- **Checks:**
  - fmt, `clippy -D warnings` and `rustdoc -D warnings` are clean;
  - `cargo test --workspace` passes 1,037 tests, and `--release` passes
    1,038;
  - the footprint gates pass (cons: 64,000,000 live and 64,000,261 peak
    bytes; ints: 8,388,688 live and 8,388,948 peak).
- **Fuzzers:**
  - `EFE_MOVEFUZZ=100000 EFE_MOVEFUZZ_SEED=69966411`: 100,000 programs,
    all with the same output with moves on and off;
  - `EFE_BOUNDARYFUZZ=200000 EFE_BOUNDARYFUZZ_SEED=84626307`: 121,102
    programs fit and ran the same, and 78,898 failed on the boundary's line
    in both forms.

The movefuzz run above only read loop variables, so it never reached the
path the fix changed. Movefuzz now also writes at a loop variable's key
(`for y in l { mg[y] = push(get_or(mg, y, []), a); }` and
`for q in keys(mg) { mg[q] = push(get_or(mg, q, []), b); }`), and its
summary counts the programs that do.
`EFE_MOVEFUZZ=100000 EFE_MOVEFUZZ_SEED=3091524970`: 100,000 programs, all
the same with moves on and off, 23,774 of them writing at a loop
variable's key.

Not covered: the copy counts the move analysis now gets for list loop
variables were not measured, only that output is unchanged.

### Type audit: `_`, `..` and `TensorTy::value`

The type writer gave `_` to seven things in memory and `..` to two, and left
out one field. "Valid IR" is what a program that checks clean lowers to, and
what the verifier now accepts. "Fast paths" are the interpreter's static
sites (`interp/sites.rs`) for `push`, `index_set`, `list.new`, `map.new` and
`enum.new`.

| In memory | Printed before | In valid IR? | Who reads it | Now |
|---|---|---|---|---|
| `Dt::Unknown` in a tensor | `tensor[_; 3]` | Yes | Interpreter: any element type passes. Moves: not an integer key. Fast paths: not closed, so the general path. Verifier: fits any. | `_` as an element type. Its only meaning there. |
| `Dt::Var`, an open element type | `_` | No: the checker gives each its default | Would be read as `Dt::Unknown` | The verifier rejects it. |
| `Dim::Unknown` | `_` | Yes | Interpreter: any size passes. A carried type keeps it as unknown. Moves: no. Fast paths: closed, with that size unknown. Verifier: only ranks. | `_` as a size. Its only meaning there. |
| `Atom::Fresh`, a size inferred for one call | `_`, or `_ + 1` in arithmetic | It was, through empty lists and `Option.None` | Interpreter: passes any size. Fast paths: not closed, so a list made there carried **nothing**, where `Dim::Unknown` carries the type. **Behaviour differed under the same text.** | Lowering makes it `Dim::Unknown`; the verifier rejects it (decision 252). |
| `Ty::Unknown` as a type argument | `list[_]` | Yes | Interpreter: anything passes. Fast paths: general path. | `list[unknown]` (decision 249). |
| A scalar with `Dt::Unknown`, as a type argument | `list[_]` | Yes, from `x[0]` of a `tensor[_; N]` | Interpreter: only a scalar passes. **Behaviour differed under the same text.** | `list[_]`, as `_` is when it is the whole type. |
| `Ty::Hole`, an open type argument | `_` | No: a compile error (decision 171) | Would be read as `Ty::Unknown` | The verifier rejects it. |
| `Rest::Unknown` | `..`, or `tensor[f32]` alone | Yes | Interpreter: any number of dimensions. Fast paths: general path. Verifier: any rank. | `..`. Its only meaning. |
| `Rest::Fresh`, a rank inferred for one call | `..` | It was, as `Atom::Fresh` | All treat it as `Rest::Unknown` | Lowering makes it `Rest::Unknown`; the verifier rejects it. |
| `TensorTy::value`, an integer scalar's value where checking knows it | Nothing | Yes, on most integer constants | Lowering, before the text exists. Fast paths: `push` compares the item's static type to the list's, so `push(xs, 3)` takes the general path where a type read from the text takes the fast one. Both give the same list. Interpreter, moves and verifier: no. | Not printed. |

A backend that reads only the text needs none of the lost differences: each
spelling left has one meaning in its position, every reader treats equal text
equally, and `value` picks between two paths with one result.

**Evidence for `value`.** Lowering with `value` removed from every type
printed the same IR. The IR, interpreter and CLI tests passed (356), and so
did 100,000 boundaryfuzz and 30,000 movefuzz programs, both on seed
20261222.

**Two more names a reader couldn't resolve** came out of the same audit:

- Function and variant names weren't unique. A layer `Lin` with a method
  `forward` and a module `Lin` with a function `forward` both printed
  `fn @Lin.forward`; an enum `Shape` with a variant `Pt` and a module `Shape`
  with a struct `Pt` both gave `@Shape.Pt`; a layer called `std` could
  print the prelude's names. Members now follow `::` (decision 250).
- A size naming a constant was a bare word that no bracket declares.
  It is now `@N` (decision 251).

### Finding: match bindings of a generic enum (decision 252 (a))

**What was wrong.** `arm_pattern` in `crates/efe_ir/src/lower/func.rs` gave
a binding its field's declared type. For a generic enum that is the enum's
own type variable: matching an `Option[list[i64]]` in `main` printed
`Some(v: %4 : T)`, and no `T` exists there. The checker had the right type
all along, so every program was checked correctly; only the lowered type
was wrong.

**The fix.** Lowering replaces the enum's type parameters by the matched
value's arguments, as the checker's `alternative` does. A value whose type
isn't known gives `unknown`. Inside a generic function, the caller's own
variable stays: `first[type K]` matching an `Option[list[K]]` binds a
`list[K]`. No op changes. One golden line does (`maps`, where `get_or`'s
binding is its own `V`).

**Who reads the type.** The same readers as for a loop variable (decision
244): the move analysis and the `push` and `index_set` fast paths. `get`'s
`i64` binding now counts as an integer key there.

**Tests.**

- `match_bindings_take_the_matched_value_s_types` covers `Option[list[T]]`,
  `Result`, a user enum with two generic fields, an untyped value, and
  matches inside generic functions, where it also checks that `T` is the
  function's own parameter and not `Option`'s. With the old code it fails
  (`["T", "T", "E", "list[T]", "Tree[T]"]`).
- Movefuzz writes at a match binding's item and at the binding itself, and
  counts the programs in which such a write ran.

### Spellings, fixtures and inventory (decisions 236 and 249–251)

- **Goldens.** 10 goldens changed on 383 lines: 104 with a `::`, 279 only by
  `@` before a constant size. A script undid both on each pair of lines and
  found no other difference.
- **New one-file fixtures.** `slots` (`$x.1`, `$x.2`), `int_floats` (integer
  text with a float type), `const_sizes`, `unknown_args`, `members`, and
  three for forms no golden had: `library` (the built-ins and options no golden had),
  `dtypes` (all 16 element types) and `rare`.
- **`int_floats`** uses 2^60 + 2^36 + 1 as an `f32`, from an annotation and
  from a suffix. Its run prints `true true false 1.1529216e18`: equal to
  1152921642045800448 (rounded once), not to 1152921504606846976 (through
  `f64`).
- **`tests/modules`** is a program of five files with both name collisions,
  an imported constant size, overlapping line numbers in every file and
  Unicode before reported columns. `efe ir` prints its golden from its own
  folder, from a copy elsewhere and from a CRLF copy.
- **`tests/inventory.rs`** walks the goldens' modules without a wildcard:
  - a new `OpKind`, type form, pattern, constant, option or struct field
    doesn't compile until it is listed, and fails until a golden has it;
  - forms no valid program has are listed with the reason, and fail if a
    golden has one;
  - function names, type names and global names are unique in each file,
    every callee exists, `main` is the entry, and `std.` marks exactly the
    prelude's;
  - more than 700 types that differ print differently;
  - the specification names every op, built-in, option, reason and element
    type.
- **What it found when first run:** no golden for tensor `and`,
  `parameters`, a field write by name, `never`, the unit constant and an enum
  bound; the specification missing `never`, and its grammar refusing an empty
  struct (`struct @E {  }`).
- **Mutations.** A new `OpKind` fails to compile. Printing `_` for `unknown`
  fails the type test, and `.` for `::` the name test.

### Finding: variables left open in a caller (decision 252 (b))

**What was wrong.** An empty list or an `Option.None` takes its type from
where it is used. Passed to a function with size, rank or element-type
variables, it kept the callee's side of the call:

| Program | Printed before | Now |
|---|---|---|
| `let e = []; sized(e, y)` | `list[tensor[f32; _]]`, but not the `_` an annotation gives | the same text, with that meaning |
| `grown(Option.None, y)`, declared `N + 1` | `@std.Option[tensor[f32; _ + 1]]` | `@std.Option[tensor[f32; _]]` |
| `ranked([], y)` | `list[tensor[f32; ..S]]`, the callee's `S` | `list[tensor[f32]]` |
| `sized([], y)` | `list[tensor[f32; N]]`, the callee's `N`, or a constant `N` of the caller's module to a reader | `list[tensor[f32; _]]` |
| `typed([], z)` | `list[tensor[E; 2]]`, the callee's `E` | `list[tensor[_; 2]]` |

**The fix.** `types::settle`, where the checker's types enter lowering
(`raw_ty_at`), makes unknown whatever names neither a variable the function
may use nor a constant. Lowering's own decisions, such as which boundaries to
check, then see what the text says. No golden changed.

**Behaviour change.** A list made at such a place carried nothing, so a
program could pass a later check only through the leak. It now fails that
check as the annotated program does:

```efe
let e = [];
print(sized(e, ones(3)));
print(want(id(e)));   // want(xs: list[str]): now a runtime error
```

**The verifier** rejects an open type argument, element type, size or rank,
the error type inside another type, and any variable outside the brackets of
its function or layout and outside its own layer's sizes, in every value,
slot, return, global and layout type. `Ty::Hole` and `Dt::Var` can't get past
the checker (it reports an open type argument and gives an open element type
its default), so `settle` leaves them for the verifier.

**Evidence.** Before the fix, an instrumented verifier over the test suite
and 20,000 boundaryfuzz programs (36,964 modules) found none of these
leaks: only programs written for them did. Movefuzz didn't run the verifier.
It now verifies every module it lowers, as the other suites do. The new
tests fail on the old code.

### Finding: sizes across a struct's or layer's members (decision 253)

**What was wrong.** For `struct Q[N] { a: list[tensor[f32; N]]; b: tensor[f32; N]; }`:

- Building `Q(a: u)` from untyped code printed
  `check %u, field : list[tensor[f32; N]]` in a function that has no `N`, or
  has its own. The text couldn't say which was meant.
- That check bound `Q`'s `N` in the calling function's frame. A function
  that built a `Q` of size 2 and then one of size 3 failed on the second, a
  valid program (the same on `062380d`).
- `struct.new` compared only plain tensors, so a size-2 list beside a size-3
  tensor passed.
- A write checked almost nothing: `p.b = u` put a size-3 tensor in a
  `Q[2]`, `p.k = u` put `"text"` in an `i64` field, and `l.b = ones(4)` left
  a layer whose sizes disagreed, even in typed code.

**The rule.** `struct.new` and `layer.new` match every member to its declared
type with one fresh binding, reading what lists, maps and generic values
carry. A field write emits a `check` with the sizes the static type knows
wherever the value's type leaves something open. Where a size isn't known
statically, `field_set` matches the members declared with sizes again. The
specification's "Members" section states it step by step, and "Carried
types" says what the checks read.

**Behaviour changes.** These programs used to run and now stop with a
runtime error, all at the construction or write that breaks a size or type:

- a construction or write whose sizes disagree through a list, map or
  generic argument;
- a write from untyped code of the wrong element type, rank or kind;
- a layer member of a size that disagrees with the others, from typed code
  too;
- resizing a layer, or a struct whose sizes its type doesn't know, one
  member at a time (`l.W = …; l.b = …;`). Build a new value instead. Typed
  code with known sizes already refused this at compile time.

One program that used to fail now runs: building the same struct with two
sizes in one function.

**Limits.** No check scans a list or map. These pass:

- a list built under a type with an unknown size (`list[tensor[f32; _]]`),
  or holding items of two sizes, because it carries `_`;
- a list whose type names a constant size, because that type isn't closed
  and the list carries what its items have joined to, which for an empty
  list is nothing;
- a list of structs, because a carried type has no struct sizes.

`a_list_that_carries_no_size_passes` pins the first and the last.

**Cost.** One shape or carried-type comparison per member. The scaling test
runs 5,000 and 20,000 steps of building a struct around a growing list,
writing the list back to its field, and growing a map in a field: linear, and
at most one copy each.

**Training time.** The tiny transformer's quick run (300 steps, seed 0, Tiny
Shakespeare), `a727c51` against this change, five A-B-B-A blocks each. Windows
11, rustc 1.95.0, the owner's apps open. Output is byte-identical.

| Measure | Before | After | After ÷ before, by block |
|---|---:|---:|---|
| Wall time, median of 10 | 26.996 s | 27.789 s | 1.011, 1.043, 1.064, 1.032, 1.016; median 1.032 |
| CPU time on one core, both built in one directory, median of 10 | 32.844 s | 33.219 s | 0.999, 1.000, 1.012, 1.018, 1.025; median 1.012 |
| Time inside struct and layer construction, one instrumented run | 23.4 ms | 9.1 ms | |

The totals are 1 to 3% higher, and the rule isn't why: the run builds 5,600
structs and layers and has no `field_set`, and building them takes 9 ms of
27 s. That is less than before, because the old code formatted a message for
every field whether or not it failed. What is left is most likely where the
compiler put the hot tensor loops, which this change doesn't touch; that
wasn't confirmed.

The owner counted instructions on Linux for a 3-step run: 39,621,021,206 on
`main` and 39,621,029,015 on this PR, 7,809 more (0.00002%). So the slowdown
isn't extra work.

**Tests.** `crates/efe_interp/tests/members.rs`. On `a727c51`, 7 of its 8
tests fail; the scaling test passes there too, so it guards what was linear
before.

### Specification

- `docs/ir/efe-ir-1.md` was written from `print.rs`, `ir.rs`, the type writer (`efe_check::ty`), the lexer's escape, number and identifier rules, and the goldens. Two runtime facts were checked by running programs: the layout `print` gives (`2 s loss: 3`, then an empty line for `print()`) and the error for a missing map key.
- `every_spec_example_appears_in_a_golden` passes on all 16 fenced examples. With one character changed in an example, it fails. Inline fragments outside the fences were checked by hand against the goldens, and six written from memory were replaced or removed.
- Limits: the specification describes the canonical text and runtime meaning as the Rust seed has them on 22 December 2026. No reader exists yet to test it as a whole; PR 5 is that test.

### Type names (decision 248)

- Re-blessed goldens: 199 changed lines in 12 goldens. A script paired
  every removed line with its replacement and checked that deleting
  `own @` and `@` makes them equal: 0 exceptions. `own` appears on 7
  lines, each a method's `%self`.
- Three construct tests that matched type text (`Pair[M]`, `Box[K]`,
  `Point`) now expect `@Pair[M]`, `@Box[K]` and `@Point`.
- fmt and `clippy -D warnings` are clean. The `efe_check`, `efe_ir`,
  `efe_cli` and `efe_interp` tests pass (592).

### Float constants (decisions 245–247)

- **Typed `f32` literals at the overflow edge.** The checker rounds a
  typed `f32` literal straight to `f32`. The interpreter rounded its value
  that way too, but decided overflow from an `f64` parse first. Just
  below `f32`'s overflow midpoint, that `f64` parse lands on the midpoint
  itself, which rounds up. So
  `let big: f32 = 340282356779733661637539395458142568447.9;` checked
  clean and then failed at run time with exit 3. `float_literal` now
  decides `f32` overflow from its own rounding (decision 247), and the
  fixture pins the value `3.4028235e38`.
- **The weak paths already agree.** An adapted `{float}` constant goes
  through `f64` both in decision 137's compile-time check
  (`value_overflows` on the constant's `f64` value) and at run time
  (`float_holds` on the same value). They differ only in how the narrow
  formats are written: a midpoint table in the checker, bit rounding in
  the interpreter. Both overflow past the midpoint and round half to even
  at it.
- **Known deviation (decision 246).** Typed `f16`, `bf16`, `f8e4m3` and
  `f8e5m2` constants still round through `f64`. With
  `let x: bf16 = 1.003906250000000000000000000001;` the result is 1.0;
  rounding once gives 1.0078125. `f16` behaves the same way. This is fixed
  in its own PR before PR 5.
- **Fixture.** `crates/efe_ir/tests/programs/float_constants.efe` and
  its golden show both spellings: `const … : f32`, and `const … : {float}`
  read through `adapt` and `global.get`. `float_constants_round_as_decision_247_says`
  runs it and expects `true true true 3.4028235e38`.

### TODOs

- **A list literal beside a struct's size.** `Q(a: [zeros(2)])` is a compile
  error ("the items of a list must have one type: `tensor[f32; N]` and
  `tensor[f32; 2]`"), while the same list through an annotated `let` works.
  A call has the same problem: with
  `fn g(y: tensor[f32; N], xs: list[tensor[f32; N]])`, `g(ones(3), [])` is
  rejected. `expect_call_args` gives a literal the callee's own size, rank
  and element-type variables; it erases only type parameters. Same on
  `062380d`. Not for this PR.
- **Bounds on element-type variables.** `where E: float` isn't in the IR and
  isn't checked at run time: with
  `fn f(x: tensor[E; 2]) -> tensor[E; 2] where E: float { x }`, an untyped
  caller passes a `tensor[i64; 2]`. A bound on a type parameter is printed
  and checked. Found by the inventory test. It changes what the IR contains,
  so PR 4b prints and checks it (decision 255).
- **Items whose size the container doesn't carry.** With
  `fn f(l: list[tensor[f32; 2]]) { for x in l { print(sum(x * 2)); } }`,
  passing a `list[tensor[f32; _]]` that holds `ones(3)` prints `6.0`. The
  specification says an item's static size isn't guaranteed there. The fix
  is an open decision for PR 4b, and `pre-freeze.md` has the cases tried on
  `0696f3f` and the options (decision 255).
- **Declared types with built-in names.** The checker rejects a type
  parameter named `f32` ("`f32` is already a built-in type"), but accepts
  a struct, an enum or a layer of that name. All three were checked with
  `efe check` on 22 December 2026. The IR keeps the two apart since
  decision 248, but source code that names `f32` in a type then refers to
  the declaration. Decide whether to reject such declarations.
- **Narrow float types** round through `f64` until decision 246's PR lands.

## 7. Related Docs

- [The `efe-ir 1` specification](../ir/efe-ir-1.md).
- [Pre-freeze plan](../self-hosting/pre-freeze.md), PR 4 and the location
  rules.
- [Compiler guide](../self-hosting/compiler.md), "Turn the IR text into a
  versioned contract".
- [Original IR record](2026-12-16-stage-3a-ir.md) and
  [G1a span changes](2026-12-17-g1a-ir-contract-and-str.md).

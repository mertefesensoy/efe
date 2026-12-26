# The Efe reader and the freeze of `efe-ir 1`

- **Date:** 2026-12-23
- **Status:** the reader is written and tested, and `efe-ir 1` is frozen
- **Scope:** a reader in Efe, its tests in Rust, `docs/ir/efe-ir-1.md`

This is PR 5 of [the pre-freeze plan](../self-hosting/pre-freeze.md). Its last commit
freezes `efe-ir 1`.

## 1. Problem / Motivation

`efe ir` prints a format that nothing read before. Rust tests check that the
specification names every form (decision 236), but only a reader written from it
shows that it is enough. The backend in Efe starts from the same reader, so its
data structures are the backend's input.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/ir/efe-ir-1.md` | States the rules a reader needs that were missing, and corrects the grammar of blank lines, numbers and floats. |
| `compiler/ir_check.efe` | The entry: reads, checks and reprints one IR file, and compares the text. |
| `compiler/ir/source.efe` | The bytes of a file, a position in them, and errors with line, column and byte. |
| `compiler/ir/token.efe` | Names, numbers of any length and strings, each in its canonical form only. |
| `compiler/ir/module.efe` | The tables, documented as the interface that a backend works on. |
| `compiler/ir/words.efe` | Each word of the format and its variant, both ways. |
| `compiler/ir/types.efe` | Types and sizes, each distinct one stored once, and which types fit. |
| `compiler/ir/parse.efe` | Declarations, then bodies, with explicit stacks for regions. |
| `compiler/ir/check.efe` | The rules that need a whole body: ends of regions, fitting types, `match`, `tape`. |
| `compiler/ir/order.efe` | The order of globals (decision 295), over the whole module. |
| `compiler/ir/print.efe` | The canonical text, from the tables alone. |
| `crates/efe_cli/tests/ir_reader.rs` | The gate, the invalid files, the changed fields, the mutations and the command. |
| `.github/workflows/ci.yml` | Runs these tests in the release step too, where the rule files are read (decision 318). |
| `crates/efe_cli/tests/ir_changes.efe` | Changes one stored field at a time, then prints. |
| `crates/efe_cli/tests/ir_files/` | Eight valid files, one invalid file per rule, and `errors.txt` with the error of each. |
| `crates/efe_interp/tests/common/mod.rs`, `movefuzz.rs`, `boundaryfuzz.rs`, `soundness.rs` | `EFE_IR_DUMP` writes the IR of every program they run, for the reader. `orderfuzz.rs` writes its programs with neighbouring globals swapped too. |
| `crates/efe_interp/tests/spec_text.rs` | New: each sentence on the other freeze points, with the programs that show it. |
| `crates/efe_interp/tests/common/swapped.rs`, `tests/efe/constants/` | Swaps two globals of a module, and a program for each way that a global can need another. |
| `crates/efe_ir/tests/efe-ir-1/` | From the freeze: copies of the 41 goldens, and `forms.md` with every form and the grammar. |
| `crates/efe_ir/tests/inventory.rs` | Compares the forms and the grammar with `forms.md`, and the names in its own lists with the printer's. |
| `README.md`, `docs/self-hosting/pre-freeze.md`, `docs/self-hosting/compiler.md`, `memory/MEMORY.md` | Describe the reader and its tests, the freeze, and what is left. |
| `HANDOFF.md` | Removed, in a commit of its own (decision 317). `README.md` has what was only there, and the links to it are changed. |
| `docs/implementations/2026-12-22-items-and-constraints.md`, `2026-12-23-moves-change-nothing.md` | The owner's Linux reviews of [#37](https://github.com/mertefesensoy/efe/pull/37) and [#39](https://github.com/mertefesensoy/efe/pull/39). |

## 3. Implementation Approach

### Steps

Each is a commit, once fmt, Clippy and its tests pass.

1. Fix what the specification leaves out (below).
2. Bytes, header and tokens. Errors name a byte-order mark, UTF-16, a CR or a
   tab, and point to `efe ir <file> -o <out>` (decision 234).
3. Types and declarations. All names are collected first, because a layout may
   name a later one, and `@Q[N, T]` splits into sizes and types only with `Q`'s
   layout.
4. Bodies: ops, regions, slots, patterns and locations.
5. The printer, and the byte comparison on every golden.
6. The checks, with one invalid file per rule.
7. The freeze and its guard, after the Linux review (decision 282).

### How the reader works

1. **Names.** A first pass finds each declaration's line and name, because a
   layout may name a later one.
2. **Headers.** Brackets, fields, variants, members, parameters and types.
3. **Bodies.** Each op's operands are looked up as they are read, and its value's
   number is recomputed and compared. Regions are a stack of frames, not calls.
4. **Checks** that need the finished body.
5. **Printing** from the tables. The entry program compares the result with the
   file, so a mistake in the reader is an error, never wrong output. No test may
   see that error.

The first error is carried in the reader's state, and every later step leaves it
alone. An error names the file, line, column and byte, and for a rule about an op
also the op's place in the Efe source.

### Each rule of the Rust verifier

Section numbers are the specification's. Each test file is in
`crates/efe_cli/tests/ir_files/`, breaks only its rule, and has its error in
`errors.txt`.

| The Rust verifier's rule | Specification | Reader | Test files |
|---|---|---|---|
| A function or op lies in its source, and starts before it ends | 5: the first position isn't after the second | `parse.location` | `location-backwards`. The source's length isn't in the text. |
| An op lies inside its function | 5: an op's location lies inside its function's | `parse.op_line` | `location-before-function`, `location-after-function` |
| A type names only variables its function, layout or layer declares, or a constant | 6: "A variable is found in one of these places" | `types.efe`, as the type is read | `type-variable-of-another-function`, `type-size-unknown-name`, `type-rank-unknown`, `type-size-global-unknown` |
| A `where` bounds variables of the brackets, in order, once, with a bound of their kind | 7: "Bounds" | `parse.bounds` | `bound-order`, `bound-twice`, `bound-unknown-variable`, `bound-kind`, `bound-kind-of-type` |
| A value is in the type table, defined once, with one type | 4: values are numbered in the order the text defines them | `parse.new_value` recomputes the number | `value-number`. The text prints a value's type once, so two types can't be written. |
| Every value of the table is defined | 4: the same | the same | `value-number`: a gap changes the next number. |
| A value is used only where it is visible | 4: "Where a value can be used" | `parse.value` | `value-undefined`, `value-in-its-own-op`, `value-in-its-own-region`, `value-out-of-its-region`, `value-loop-variable-outside`, `value-binding-in-another-arm` |
| `tape` marks exactly the functions with a `grad` | 7: "`tape`" | `check.check` | `tape-without-grad`, `grad-without-tape`, `grad-in-a-global` |
| A region isn't empty and ends in a terminator | 8: "Ends" | `parse.after_region` | `region-empty`, `region-without-terminator`, `body-without-terminator` |
| No terminator before a region's end | 8: "has none before its end" | `parse.ends` | `terminator-in-the-middle`, `terminator-in-the-middle-of-a-region` |
| No op has the error type | 6: the type grammar | `types.efe`: no such type can be written | `type-unknown-word` |
| Which regions `yield` ends, and when with a value | 8: the table of ends | `check.ends` | `end-yield-in-a-body`, `end-yield-in-a-condition`, `end-loop-yields-a-value`, `end-logic-yields-nothing`, `end-branch-yields-nothing`, `end-unit-branch-yields-a-value` |
| A `yield`'s value fits its op | 6: "Which types fit" | `check.ends` | `yield-type` |
| `return` has a value where the function returns one | 8: the table of ends | `check.operation` | `end-return-without-value`, `end-return-with-value` |
| A `return`'s value fits | 6: "Which types fit" | `check.operation` | `fits-element`, `error-in-a-module` |
| `condition` only in a `while`'s condition | 8: the table of ends | `check.ends` | `end-condition-outside-while` |
| A condition fits `bool` | 6: "Which types fit" | `check.truth` | `condition-of-if`, `condition-of-while`, `condition-rank` |
| A slot exists | 4: only the slots its body declares | `parse.slot` | `slot-undeclared` |
| A `local.set`'s value fits the slot | 6: "Which types fit" | `check.operation` | `slot-type`, `fits-rank`, `fits-layout`, `fits-list-and-map`, `fits-text-and-unit`, `fits-nothing-is-never` |
| `map.new` has pairs | 9: `map.new %k: %v` | `parse.operation` | `map-key-without-value` |
| A global exists | 4: names stand for one thing | `parse.operation` | `global-unknown` |
| No function that a global's body can reach reads that global or a later one | 7: "Globals" | `order.check` | `global-order-get`, `global-order-size`, `global-order-layout`, `global-order-call`, `global-order-method-first`, `global-order-method`, `global-order-method-repeat`; `valid-method-only-in-main` must be accepted |
| A called function exists | the same | `parse.call` | `function-unknown` |
| `call` and `check.call` have one argument per parameter | 9: "exactly that many" | `parse.expects` | `call-arguments`, `check-call-arguments` |
| A `call`'s arguments fit | 6: "Which types fit" | `check.operation` | `call-argument-type` |
| `struct.new` and `layer.new` make one of those, with every field | 9: "exactly that many" | `parse.construct`, `parse.expects` | `struct-new-of-an-enum`, `struct-fields`, `layer-new-of-a-struct`, `layer-members` |
| `enum.new` has a real variant, all its fields and the enum's type | 9: `enum.new` | `parse.construct`, `check.made` | `enum-new-of-a-struct`, `enum-variant-unknown`, `enum-fields`, `enum-new-type` |
| A field's index is in range | 9: `field` | `parse.member` looks the name up | `field-unknown`, `field-of-no-struct` |
| A `match` has an arm, and an arm a pattern | 8: "Kinds", and the grammar | `parse.after_region`, `parse.arm` | `match-without-arms`, `match-arm-without-a-pattern` |
| Only an arm of one variant binds | 8: the grammar of `Pattern` | `parse.arm` | `match-binds-in-alternatives` |
| Patterns are of the value's kind, and of one | 8: "Kinds" | `check.arms_of` | `match-kind-of-the-value`, `match-kinds`, `match-unknown-two-kinds`, `match-on-a-float` |
| A pattern names an enum and its variant | 8: "Variant patterns" | `parse.variant` | `match-enum-unknown`, `match-variant-unknown` |
| A bind names a field, in order, once, with its type | 8: "Variant patterns"; 6 | `parse.arm`, `check.binds_fit` | `match-bind-unknown-field`, `match-bind-order`, `match-bind-twice`, `match-bind-type` |
| An integer or a bound is one the type holds | 8: "Ranges" | `check.point`, `check.arms_of` | `match-pattern-outside-the-type`, `match-bound-outside-the-type`, `match-pattern-negative`, `match-i64-bound-too-large`, `match-unknown-pattern-too-large`, `match-unknown-pattern-too-small` |
| No range is empty | 8: "Ranges" | `check.arms_of` | `match-range-empty` |
| Every value is covered | 8: "Every value is covered" | `check.covers` | `match-variant-missing`, `match-integer-missing`, `match-bool-missing`, `match-string-without-any`, `match-i64-missing-one`, `match-u64-missing-the-largest`, `match-open-integer-without-any`, `match-unknown-integer-without-any` |
| A global's initializer exists | 3: a global's body is part of it | none needed | The text has the body inside the global, so it can't be missing. |

The other files there break the grammar, the canonical form of names, numbers,
strings, sizes and types, the order of declarations, or the names that must
differ. A script went through the reader's error messages: each has a file, but
those about encodings and the command, which have tests of their own.

**Rules the reader checks and the Rust verifier doesn't.** All are in the
specification, and the Rust printer keeps them by construction:

- the order of declarations, and that names differ;
- a global has no `grad`;
- `struct.new` and `layer.new` have the type of their declaration;
- each option of a built-in and each label is given at most once;
- the order of the kinds in brackets, no variable called `_`, and no type variable
  called like a word of the type grammar;
- the prelude has only enums and functions, and no modules;
- an `untyped` global is a scalar, and a range pattern has a bound;
- which ops may have no value or the type `()`, that a `const` without a type is
  `const ()`, and that nothing reads a value that isn't written.

### What Efe offers a reader

Nothing is missing that would need a language change first. Each row was tried.

| Need | Result |
|---|---|
| Parser state passed through functions | Linear: 5,000, 20,000 and 80,000 steps, each appending to a list and a text in the state. No copies build up. |
| Errors as values | Written with `match`. There is no `?`, `break` or tuple, so it is longer, but works. |
| Failing with a message | `main` returns `Result.Err`: the text goes to stderr and the exit status is 4. |
| Naming UTF-16 | `read_text` says only that byte 0 isn't UTF-8. A second look with `read_bytes` tells UTF-16 from other bad input. |
| `\u{h}` to a character | Built from its UTF-8 bytes with `from_utf8`. |
| Integers past `i64` | `parse_i64` stops the program when a number doesn't fit, so the reader compares digits before it converts. |

**Too slow today.** Appending to a list in a field of a list's item copies the list
each time, because a move path ends at an index (decision 190). What a copy costs
depends on the items. The first figures here, 0.40 s for 20,000 appends and 5.0 s for
80,000, were for `i64` items. The reader appends `OpId`s, and a list of structs costs far
more to copy:

| 80,000 appends of `rs[k].ops = push(rs[k].ops, x)` | Linux, the owner's review | Windows, beside other builds |
|---|---|---|
| `x` is an `i64` | 0.8 s | 7.5 s |
| `x` is an `OpId` | 29 s | 64 s |
| `OpId`, with the list taken out first | | 0.21 s |

So the reader takes the region's list out, appends, and puts it back, which is linear
(0.05 s for 20,000). The owner found this in the Linux review: a function of 80,000 ops
went from 73 s to 26 s there. The slow append itself is a TODO for after the freeze.
`rows[k] = push(rows[k], x)` was always linear, at 0.034 and 0.059 s.

### Depth

The interpreter stops at 1,000 nested calls.

- **Regions** nest up to 255 deep in valid IR (nested `while`; `if` and `&&`
  reach 251). A recursive reader with four calls per level wouldn't fit.
- **Types have no limit.** `let a1 = [a0]; let a2 = [a1]; …` infers a type one
  level deeper per line. 600 lines print a type 600 deep, though the source nests
  nothing.

So regions and types are read, checked and printed with explicit stacks.

### Time

Windows 11, rustc 1.95.0, at `7ee35f3`. **Another session's build ran at the same
time (23 to 33% load), so these are rough.** The probe splits the text into
tokens, takes each op line apart, looks up its operands, gives each distinct type
a number, and prints the text again. It doesn't parse types or check rules.

| Input | Build | Median |
|---|---|---|
| `tiny_transformer.ir`, the largest golden, 49,620 bytes | release | 360 ms of 7 runs (289 to 1,211) |
| The same | debug | 1.2 s of 3 runs |
| All 40 goldens joined, 124,492 bytes | release | 1.0 s of 5 runs |
| Four copies of the largest, 198,480 bytes | release | 1.1 s of 5 runs |

In single runs, 16 copies (793,920 bytes) took 5.1 s, against 1.4 s for four and
0.5 s for one, so the time grows in proportion. The full reader does more per
line. Two to three times the probe was the guess before it existed: about 1 s for
the largest golden in release, and 3 to 4 s in debug.

**The finished reader**, on the same machine and otherwise quiet, whole process
included:

| Input | Bytes | Build | Time |
|---|---|---|---|
| `tiny_transformer.ir`, the largest golden | 49,620 | release | 0.58 s, median of 11 (0.55 to 0.62) |
| The same | 49,620 | debug | 3.25 s, median of 5 (2.36 to 3.54) |
| 2,000 lines in one body | 156,749 | release | 1.95 s, median of 3 |
| 8,000 lines in one body | 648,749 | release | 9.7 s, median of 3 |
| The reader's own IR | 908,042 | release | 6.7 s, one run |

Four times the lines in one body took 5 times as long, which included the quadratic
append above. Those rows are from before it was fixed. A body of 80,010 lines (3.7 MB)
took 161 s before and 54 s after, one run each beside other builds, and the largest
golden 0.99 and 0.93 s, medians of 7. The tests take 26 s in debug, on 4 threads.

In CI the same tests vary by a factor of two between runs, with the machine they get. The
slowest job went over the owner's limit of about 60 s in four runs, in debug:

| Commit | Windows | Ubuntu | macOS |
|---|---|---|---|
| `c49e80b` | 34.8 s | 44.2 s | 51.9 s |
| `03d715c` | 55.7 s | 63.3 s | 41.5 s |
| `5dbc530` | 49.8 s | 29.6 s | 69.5 s |
| `08d8867` | 78.6 s | 44.2 s | 48.0 s |
| `cdecc7c` | 79.9 s | 29.9 s | 57.0 s |

So a normal run now changes 40 files at random and not 240 (decision 281: fewer mutations, never
fewer goldens). That takes 28% off the CPU time of these tests here: 208 s against 289, means of
3 runs each. The long run with 10,000 changed files stays as it was.

That wasn't enough. With 40 files these tests took 36.2 s on Windows at `dd7411a`, but 66.3 s at
`0622193`. Measured one test at a time in debug, they take about 98 s of CPU time:

| Test | CPU time |
|---|---|
| The 271 rule files | 62 s |
| The goldens and examples | 17 s |
| The order of globals | 11 s |
| The 40 files changed at random | 5 s |
| The rest | 3 s |

Most of a rule file's time is the reader working through about 3.5 KB to reach the one line that
breaks the rule, so fewer random changes don't help. CI now reads the rule files in its release step,
where they take 14 s of CPU time (decision 318). In debug the test shows as ignored, with the command
that runs it. It counts the files that it read and fails unless they are 271, so a run that finds none
can't pass. Here the tests now take 8.8 s in debug and 7.9 s in release.

The IR of a program is 3 to 4 times its source (`enums.efe`: 10,789 bytes to
31,526). A reader of about 60 KB would give roughly 200 KB of IR, which the
backend later reads.

An op stored as one enum variant per operation costs what an op with a name and a
list of operands does: 309 and 345 ms for 40,000 ops, one run each.

### What the specification left out

Found by going through the Rust verifier and printer with the specification beside
them. All were closed by wording: the printed IR doesn't change.

| Gap | Now |
|---|---|
| The grammar gave two blank lines after the header in a file without layouts. The text and the goldens have one. | Section 3: the blank lines are between declarations. |
| `@Q[_]` stood as an example of a struct with an unknown size, which prints as `@Q` | Section 6: `@Q[_, i64]`, and `@Q[_]` doesn't occur |
| Where a value may be used | Section 4 |
| That an op's value has a lower number than those in its regions | Section 4 |
| Which names must differ. The derived facts of section 11 depend on it for fields, variants, members and parameters too. | Section 4 |
| Which characters of a name a reader checks | Section 4 |
| Slots are declared by the body that uses them | Section 4 |
| An op's location lies inside its function's, and starts before it ends | Section 5 |
| Types nest without limit, and a shape has one `..` at most | Section 6 |
| Which types may meet | Section 6, "Which types fit" |
| A function is marked `tape` exactly when it has a `grad`, and a global has none | Section 7 |
| Which terminators end which region, and when a `yield` has a value | Section 8 |
| A `match` has patterns of one kind and covers every value; no range is empty | Section 8 |
| A write that gives untyped numbers in a list or map a type converts the one it replaces too (found in PR 4d; tried on a list's item, a map's value and a map's key) | Section 9, "Carried types" |
| `never` fits any type, but no other type fits `never` | Section 6, "Which types fit" |
| Integer patterns on a value of unknown type go from the smallest `i64` to the largest `u64` | Section 8 |
| Numbers outside constants and patterns fit in an `i64` | Section 1 |
| `-> ()` is never written | Section 7 |
| An op written with the type `()` has a value that some op reads, and which ops never define one | Section 8 |
| Which ops can have the type `()` at all, so may leave their value out | Section 8 |
| What a struct, an enum and a layer declare in brackets | Section 7 |
| A location's label is the module part of its function's name | Section 5 |
| A layer's line names each of its functions, and no other `::` functions exist | Section 4 |
| A size combines like terms, has no coefficient 0, and writes 1 only on its own | Section 6 |
| Integers have no leading zero and no `-0`; a float constant has a point or an exponent and may start with zeros | Sections 1 and 10 |

### What an independent review found

An agent that got only the specification, the reader and the prelude compared them,
and tried about a hundred files. Each finding below was confirmed by running it.

| Finding | Now |
|---|---|
| The reader refused a type parameter called `_T`, which `efe ir` prints | Fixed. No golden or fuzzer had such a name. `valid-names.ir` does, and so do two files from real programs with names such as `unknown`, `own` and `∂n`. |
| An element-type variable called `tr` got the number of the type `str`, and the reader reported its own bug | Fixed: keys have a separator that no name has |
| The order of variables in brackets was missing, and an example suggested another one | Section 7, and the reader checks it |
| `return` compares its value with the return type when it runs, and nothing said so | Section 9, "Calls" |
| Strings in `add`, comparisons, `index` and `len`; operands of two types; broadcasting; ranges of `convert` and shifts; indices; the 21 built-ins that the prelude doesn't declare; `main` and exit statuses | Section 9, "What the operations compute" |
| `never` was described in two ways that disagree | Section 6 |
| Which rules a reader checks and which a backend only relies on | Section 11 |
| `print` or a method call with one label twice | The specification says no, as the seed's checker does, and the reader refuses it |
| A global of type `{integer}` without `untyped` | Left as it is: the reader accepts it, and `untyped` alone says that a use converts it |
| An op with the type `()` that can't have it, `const 1` without a type, a pattern `..`, an untyped global with a rank, a variable named like a type, structs in the prelude | The specification says so, and the reader refuses them |

### Two bugs in the Rust seed

Both came out of the review and were older than this branch. A constant that read
another through a call could be computed first, and a constant of type `()` was an
internal error. [PR 4e](2026-12-24-constant-order.md) fixed both on `main` first, since
the first changes the printed order (decisions 293 to 296).

### The order of globals

The specification now says that no function a global's body can reach reads that global
or a later one (decision 295), and `order.efe` checks it as the Rust verifier does. The
bodies, layouts, types and method names are one graph. It is searched twice: to find the
layers that can exist before `main`, whose methods a call by name can run, and then from
each global in order. What an earlier global reached isn't searched again, so the time is
linear.

Testing the two against each other found one difference. The reader also counted the type of
a pattern's binding, which neither the specification nor the Rust verifier does, and refused a
file that the verifier accepts. `valid-pattern-binding` keeps that from coming back.

The parser used to refuse a `global.get` of a later global in a global's own body. That
is now one case of this rule, with the same check and message as the others.

Three things the text can't show, or the reader doesn't check:

- the verifier compares locations with the source's length, which isn't in the text;
- whether a float constant is finite in its type. The seed's checker makes sure;
- how many operands a built-in takes. The Rust verifier doesn't check it either.

### The other freeze points

Planning the backend and the runtime listed the meanings that the specification leaves open, F1
to F18. The owner approved each. [PR 4f](2026-12-24-large-integers.md) fixed the seed where
it was wrong (F2, F4 and F12 to F15), and [PR 4g](2026-12-24-map-keys.md) for F16. The text for F1
to F13 and F16 to F18 is here (decision 306), with programs for each sentence in
`crates/efe_interp/tests/spec_text.rs`. That test also checks that the
specification still has the sentence. F14 and F15 needed no new text, and have programs there
too. Decision 307 adds one more: an `array` of `{integer}` items that don't all fit an `i64` is a runtime error.

F1 is the owner's last wording, two paragraphs, word for word (F17 of the lists). An empty list
and an enum's type parameter follow different rules where a line leaves a size open:
`Option.None` made as `Option[tensor[f32; _]]` carries nothing, and `[]` made as
`list[tensor[f32; _]]` carries `tensor[f32; _]`.

A third paragraph, the owner's too, says what a name without brackets counts as in both rules. A
line may print `list[@M]` for a struct `M[N]`, and the text didn't say whether that writes the type
in full. The seed agreed in each of 20 programs: structs with a size, a type parameter and both, a
generic enum and a layer, in lists, maps and options.

F16, on the keys that a lookup takes, is the owner's wording too, as are the two sentences on keys
that differ in `==`. The seed agreed for each of 656 pairs of a map and a key: `index`, `get`, `has`
and `remove` give an error where `index_set` does, but for the exception. A number is weak there only
if it comes in untyped: `[1: 5]` is printed as `map[i64, i64]`.

Keys can hold the same and carry two types: two empty lists, for example. The seed finds them equal in
`==` of two maps, and the first text could be read either way. The owner kept the seed and gave the
sentence (decision 311): `==` compares what two keys hold, as it does for values outside maps, so a
backend needs no types there. The alternative was to compare the carried types too, as a lookup does.
Four pairs that are equal and three that differ are kept as tests, each with its lookup.

**Two bugs of the seed came out of testing these sentences.** The seed stopped comparing types past
256 levels, where the specification has no limit, and the values of two maps compared from last to
first. The owner chose to fix the seed for both (decisions 308 and 310). PR 4h did, and the sentence
on the order of the values is the owner's.

The sentence on what `matmul` and `unembed` add their products to is the owner's too (decision
309). It held in 567 checks of the sign of a zero: every float type, lengths from 0 to 64, every
shape, and the zeros on either side.

F18 is also the owner's wording, word for word. The seed agreed in each of 230 programs: every
operation the text names, on both sides, the implicit conversions, items of containers, folded
constants, and tensors that share their numbers. One of the owner's examples needs its tensor to
come in untyped: `let mut t = [1, 2];` makes `t` an `i64` tensor, so `t * 1.5` doesn't compile.

`remove` was described for a list only. Section 9 gives a built-in the parameters that
`std/prelude.efe` declares, and that file declares the list's `remove`, with an `i64`. The table of
built-ins that the prelude doesn't declare now has a row for the map's form. The row also says what
an operand of unknown type gives (decision 312). `ir_files/valid-remove-of-unknown.ir` keeps the
reader accepting that line. The row's wording is new. The owner reviewed it at `dd7411a` without a comment
on it.

**The review at `dd7411a` asked for two more.** The type of a weak integer (decision 313): its value
alone decides. The seed took the type in which it stored the number, which
[PR 4j](2026-12-25-weak-integers.md) fixes, and section 9 states the rule. And a tensor of unknown rank,
`tensor[f32]` or one with `..`, isn't written in full, so an empty container or an `Option.None` made with
such a type carries nothing. Such a type isn't closed either. The seed did both already: 30 programs, one
for each kind of container and ten types, agree. The sentence that says which types have an unknown rank
is new wording, and so is the paragraph on the type of a weak integer.

**Weak arguments** (decision 314). The text said that weak arguments stay weak where nothing else settles a
variable, and that their order doesn't matter. For the element type of a tensor parameter the seed did
neither, and [PR 4j](2026-12-25-weak-integers.md) changes it. The section on calls now has the owner's
rule: "they stay weak" speaks of a type variable `T` only, and two new points say how weak arguments alone
settle an element-type variable `E`, and that the items of a container count like them. The sentence on
empty containers is the owner's choice between two readings. Two short sentences, at "Leaving `f`" and
under "Checks", say that the weak items of a container are converted like a weak number there too: the
owner asked for them, and PR 4j makes the seed do it at every place. `weak_arguments`, `weak_items` and
`weak_items_in_a_body` in `spec_text.rs` run a program for each sentence. The owner also approved one in
"Members": apart from weak items, which a `check` or a `return` converts, the items of a member aren't
looked at (`items_of_a_member`). An integer `matmul` was exact in the text already
("**Integers** compute exactly"), and now it is in the seed (decision 315); `integer_products` checks it.

**The freeze** (decision 316). The pinned copies of the goldens bind the reader only. The compiler may lower
a program differently within `efe-ir 1`, and the normal goldens show that. The pinned copies and the pinned
inventory change only with `efe-ir 2`.

Of the others, these differ from the approved wording, because a program showed something else:

| Point | Approved | Now | The program |
|---|---|---|---|
| F5, keys | "Two parts of different kinds, declarations or number types are a runtime error" | Two keys that differ so are no error: the maps are unequal | `["a": 1] == [1: 1]` is `false` in untyped code |
| F5, order | "The first difference decides" | For maps, also: all keys first, and then the values in the left map's order, each one completely before the next (decision 310, the owner's wording) | `["a": [1], "b": [1]]` against `["a": ["x"], "b": ["x", "y"]]` is an error, and `false` with the two values of the second map swapped |
| F5, parts | Silent | Tensors of rank 1 or more, ranges, `()` and layers are a runtime error | Two lists of `ones(2)` |
| F8 | "Trying a range tries both of its bounds" | "each bound that it has" | `200..` has one |
| F9 | "`main` isn't counted as a call" | "and neither is a global's body" | `let G = down(999);` runs, and 1,000 doesn't |
| F13 | "`max` and `min` of nothing are runtime errors" | `argmax` too | `argmax(zeros(0))` |

### The freeze

`efe-ir 1` is frozen (decision 319), in a commit that changes only tests and documents. Two things in
`crates/efe_ir/tests/efe-ir-1/` hold what was frozen, and no code writes them, so `EFE_BLESS` can't.

- **The goldens.** Exact copies of the 41 goldens of the commit before. `every_frozen_golden_comes_back`
  in `ir_reader.rs` compares the folder with a list of their names, both ways, and with one hash of all
  their bytes (64-bit FNV-1a, against an edit to many `.ir` files at once). Then the reader reads each and
  prints it back. The compiler isn't compared with them (decision 316).
- **The forms.** `forms.md` has 209 forms, one a line, and the nine blocks of grammar. In `inventory.rs`,
  `the_forms_are_the_frozen_ones` compares both with what the code and the specification have now.

A list alone could go stale, so each part of it comes from the code:

| Part | Where it comes from | What a change does |
|---|---|---|
| Ops, operators, built-ins, options, reasons, bounds, element types, constants, patterns, functions, members | An exhaustive `match` for each enum, which also gives the list | A new variant doesn't compile until the list has it, and then the comparison fails |
| Their words | `every_name_is_the_printed_one` compares each label with `name()` or `as_str()`, and the length of each `ALL` with the list | A renamed word fails, and so does a variant that `ALL` misses |
| Types | One type of every form, printed by the real printer | Another spelling fails, and so does a form without a type here |
| Declarations | The first word of every top-level line in the programs' IR | A new field of `Module` has to be named in this test, which then asks for a golden, and its word fails |
| Grammar | The nine `ebnf` blocks of the specification, byte for byte | Any change fails, a comment in the grammar too |

The six forms that no module can print are left out: `Ty::Hole`, `Ty::Error`, `Dt::Var`, `Atom::Fresh`,
`Rest::Fresh` and the pattern `..` without bounds. They are the compiler's own matter, and freezing them
would make a change inside the compiler look like a new version of the format. `dim.unbound` is in the
list, although no checked program has it, because the specification has it.

If the compiler later lowers a program differently, `spec.rs` fails where the specification quotes the old
text, since it looks for each example in the normal goldens. The frozen copies still have it, so that test
should look there then, and the example can stay.

### Numbers as one-field structs

Decision 283 takes the structs.

Two programs build tables of ops with their types and one region, one with plain
`i64` and one with `TypeId`, `ValueId`, `OpId` and `RegionId` structs. Windows 11,
rustc 1.95.0, a quiet machine, medians of 10 runs each in alternating pairs. The
memory is the process's peak.

| Program | Plain `i64` | Structs | Time | Memory |
|---|---|---|---|---|
| Build 40,000 ops | 139 ms, 19 MiB | 194 ms, 32 MiB | 1.39 times | 1.66 times |
| Build 40,000 and walk them 5 times | 718 ms, 19 MiB | 822 ms, 32 MiB | 1.15 times | 1.66 times |
| Build 160,000 ops | 517 ms, 54 MiB | 803 ms, 106 MiB | 1.55 times | 1.95 times |

So a struct costs about 1.4 to 1.8 µs per op when the tables are built. Splitting
and parsing one line took the earlier probe roughly 300 µs, so in the whole reader
that is under 1%. The memory is about 340 bytes per op.

### What the plan after the freeze would need

Each row was tried on `7ee35f3`.

| Need | For | Today | Without a new form |
|---|---|---|---|
| Packed `list[u8]` | The assembler and executable writer | Only the storage changes | Nothing needed |
| Bytes of an integer | The same | `u8((x >> 8) & 255)` works, negative numbers included | Nothing needed |
| The bits of a float, and back | Float constants in an executable; `exp` and `log` if the runtime is written in Efe | No op. `u32(1.5)` is 1. | A loop of halvings gives the bits. It is exact on 1.5, -0.1 and 5e-324, but loses the sign of -0.0, and takes up to about 1,000 steps. |
| Arithmetic that wraps | The map's FNV hash and the random generator, if the runtime is written in Efe | `*` on `u64` stops at an overflow | Halves of 32 bits |
| Adding at repeated indices | The derivative of `embed` and of an index | No op, and a tensor can't index | A loop over the rows: `g[i] = g[i] + row` |
| Summing down to another tensor's shape | The derivative of broadcasting | `sum` with an axis, then `reshape` | Works where the rank is known. In a function over `..S` nothing gives the rank. |
| Choosing elementwise by a mask | The derivatives of `relu`, `abs`, `maximum` | Multiplying by the mask | Gives -0.0 for a negative input, and NaN for an infinite one |
| Calls into `kernel32.dll` | The runtime | Nothing | Not needed if the backend writes the runtime as assembly |
| Memory on a GPU, and threads | The speed stage | Nothing | No design yet |

The owner takes the bits of a float and wrapping arithmetic, in a PR of its own
that merges first (decision 284, in that PR's record), and leaves the derivative
operations to the autodiff stage.

A prelude function written in Efe isn't a new form: it is printed as an ordinary
function called `@std.…`. A new built-in is one.

## 4. Mathematical / Statistical Details

None beyond the canonical order of sizes, in section 6 of the specification.

## 5. Design Decisions

The owner's answers:

275. **The Efe reader lives in `compiler/` at the root.** `compiler/ir_check.efe`
     is its entry file and `compiler/ir/` holds its modules. The backend's
     entry file goes beside it later and imports the same modules.
276. **The reader's data are numbered tables, with one enum variant per op.**
     Types, values, ops and regions are numbers into tables, and each distinct
     type is stored once. One-field structs (`TypeId`, `ValueId`, `OpId`,
     `RegionId`) keep the kinds of number apart if their cost is acceptable:
     measure them against plain `i64` and show the owner before settling. Every
     op keeps its source location and its position in the IR file, since the
     backend's errors need both. The tables are documented as an interface:
     what each number means, which orders are guaranteed, and what a backend may
     rely on.
277. **The reader's printer rebuilds everything except names and constant
     digits.** Those two are checked against the grammar as they are read, so a
     spelling that isn't canonical is rejected, not copied through. Value
     numbers and slot suffixes are recomputed and compared with the text. The
     Rust test compares the bytes, not only the Efe program. A test shows that
     the gate isn't trivial: it changes one stored field at a time (a type, a
     size term, a location, an operand) before printing, and the comparison
     must fail.
278. **The reader stops at the first error, with exit status 4.** No input may
     cause a runtime error (3) or an internal error. Mutated goldens test it,
     with bytes and lines deleted, inserted, swapped and truncated and the seed
     recorded: each either prints a proper error or is a valid file that
     reprints exactly.
279. **The reader checks what the Rust verifier checks.** The record lists every
     verifier rule with its sentence in the specification, its check in the
     reader and its invalid test file. A rule missing one of the three is a
     finding. The reader also runs over the IR of the existing fuzzers'
     programs, and must accept and exactly reprint everything the Rust
     verifier accepts.
280. **The specification's gaps are fixed first, in PR 5.** The reader is
     written from the specification, not from the Rust printer, and every place
     where the specification isn't enough is a finding to fix there. A gap that
     only a change to the printed IR or its meaning can close goes to the owner.
281. **The reader runs in `cargo test --workspace`.** It adds less than about 60
     seconds in debug on the slowest CI job, and the owner gets the real
     figures. If it goes over, the normal run gets fewer mutations, never fewer
     goldens.
282. **What freezes `efe-ir 1`, and what guards it.** Files that `EFE_BLESS`
     can't touch pin a copy of the goldens and the inventory: every op,
     built-in, option, type form, check reason, bound and declaration form, and
     the specification's grammar blocks. A test fails if anything is added,
     removed or renamed. After the freeze wording may be clarified, but a new
     form, a removed form or a changed meaning goes into `efe-ir 2`. Before the
     freeze the owner gets a list of what the plan after it (packed `list[u8]`,
     the backend, compile-time autodiff) would need as a new op or type. The
     freeze is its own last commit, added only after the owner's Linux review of
     the draft PR and their confirmation.
283. **The reader's numbers are one-field structs** (`TypeId`, `ValueId`,
     `OpId`, `RegionId`). Measured, they cost 1.4 to 1.8 µs and about 340 bytes
     more per op when the tables are built, where reading a line of IR takes
     roughly 300 µs.
318. **CI reads the rule files in its release step**, not in debug, where they take
     62 of these tests' 98 CPU seconds. The test is ignored in debug, with the
     reason and the release command in its text, and fails unless it read all 271
     files. The 40 files of the random changes stay.
319. **`efe-ir 1` is frozen.** A new, a removed or a changed form needs `efe-ir 2`, and
     so does any changed meaning. After the freeze only the specification's wording
     may get clearer. `crates/efe_ir/tests/efe-ir-1/` holds exact copies of the 41
     goldens of the commit before, and the list of forms. A test compares the copies
     with a list of their names, so none can go missing, and one fails for an added,
     a removed or a renamed form. `EFE_BLESS` writes neither. The owner merges every
     PR themself.

## 6. Verification

```sh
cargo test -p efe_cli --test ir_reader
cargo test --release -p efe_cli --test ir_reader       # with the rule files
efe ir examples/enums.efe -o enums.ir
efe run compiler/ir_check.efe -- enums.ir > again.ir   # the same bytes
```

More mutations, and the programs of the fuzzers:

```sh
EFE_IRFUZZ=2500 EFE_IRFUZZ_SEED=7 cargo test --release -p efe_cli --test ir_reader a_mutated -- --nocapture
mkdir dump
EFE_IR_DUMP=$PWD/dump EFE_MOVEFUZZ=400 cargo test --release -p efe_interp --test movefuzz
EFE_IR_FILES=$PWD/dump cargo test --release -p efe_cli --test ir_reader the_named
```

Run on Windows 11 with rustc 1.95.0:

- **Goldens and examples.** All 41 goldens and the four other examples that compile
  come back byte for byte. So does the reader's own IR, 908,042 bytes.
- **Invalid files.** 263 files, each with the error that its rule should give. I read
  every line of `errors.txt`.
- **The gate isn't trivial.** 70 changes, one stored field each: every one shows in the
  text, and no two give the same text. Each op's position in the file is right.
- **Mutations.** 10,000 changed goldens of every size, seed 2593066781: 9,586 were
  refused with a place and a reason, 414 were valid and came back. An earlier run with
  seed 2704255230 had the same outcome.
- **Fuzzers.** The IR of 9,186 different programs from movefuzz, boundaryfuzz with its
  routes, the soundness test's expressions and sizes, and the interpreter's other
  tests: 6,121 with the default seeds and 3,065 with 95001 to 95005. All come back.
- **The order of globals, against the Rust verifier.** Every program of `orderfuzz` with
  each two neighbouring globals swapped, 3,268 files (600 programs, seed 99001): both
  refuse the same 637, and the 2,631 others come back exactly. The normal tests do the
  same with the programs in `tests/efe/constants/`.
- **Each route has a file that needs it.** Taking one route at a time out of `order.efe`
  (`global.get`, sizes, layouts, calls, methods by name, or going on when a method makes
  another layer) makes the reader accept that route's file. Counting every layer instead
  of those that can exist makes it refuse `valid-method-only-in-main`.
- **Again on the final reader**, at `0e500e2`: the files above, and the IR of 5,386 new
  programs (seeds 99101 to 99106), 17,203 files in all, come back exactly. Of the pairs of
  swapped globals, both refuse the same 812. The reader's own IR is now 958,392 bytes. Of 10,000
  changed goldens (seed 99110), 9,599 were refused with a place and a reason, and 401 came back.
  1,244 debug and 1,245 release tests pass.
- **The specification's sentences.** `spec_text.rs` finds each of them in the text and runs its
  programs.
- **With #44 merged in** (F16), at `62fa590`: 1,257 debug and 1,258 release tests pass, and 40,000
  generated programs with new seeds (100601 to 100606) give no finding.
- **With #45 merged in** (types at any depth, the order of map values), at `97e8394`: 1,267
  debug and 1,268 release tests pass, and 40,000 generated programs with new seeds (101001 to
  101006) give no finding. In the soundness mode `spec_text.rs` reports three values that don't
  fit their printed type. All come from `remove` of a value of unknown type, which PR 4i fixes.
- **With #47 merged in** (`remove` of a value of unknown type), at `04bc020`: those three are
  gone. 1,275 debug and 1,276 release tests pass, and 40,000 generated programs with new seeds
  (102001 to 102006) give no finding. Clippy and formatting are clean, the docs build, and it
  builds on Rust 1.85.
- **With PR 4j merged in** (the type of a weak integer), at `00f9ade`: 1,285 debug and 1,286 release
  tests pass, and the generated programs with new seeds (104001 to 104006) give no finding. In the
  soundness mode every value found is an empty container, one of the two exceptions that
  the specification lists. The reader, the goldens and the printed IR didn't change.
- **With all of PR 4j merged in** (untyped arguments and items, exact products) and `HANDOFF.md`
  gone, at `39e33ae`: 1,307 debug and 1,308 release tests pass, and the generated programs with new seeds
  (10901 to 10906) give no finding. The soundness mode finds only empty containers. Clippy, formatting,
  the docs and the build on Rust 1.85 are clean. All 210 relative links in the Markdown files work.
- **With #48 merged as `bfaf3aa`** and the sentence on a member's weak items, at `7769186`: 1,308 debug
  and 1,309 release tests pass, and the generated programs with new seeds (11001 to 11006) give no
  finding. The soundness mode finds only empty containers. Clippy, formatting, the docs and the build
  on Rust 1.85 are clean. The commits after it change only tests, CI and documents.
- **The outside Linux review** at `0622193` passed.
- **The guards of the freeze**, each with a change planted in the sources and undone after:

  | Planted | What failed |
  |---|---|
  | A new check reason in `ir.rs` | `inventory.rs` doesn't compile. With the reason in its list too, the comparison: `not in the frozen list: ["check reason: extra"]`, and `ALL` missed a variant until it had it |
  | The op `dim.unbound` removed from all of `efe_ir`, then from the test too | `inventory.rs` doesn't compile, and then `only in the frozen list: ["op: dim.unbound"]` |
  | The op `adapt` renamed in `ir.rs`, then in the test too | The comparison with the printer's names, and then the one with the frozen list |
  | The type `never` and the declaration `struct` renamed in the printer | The comparison with the frozen list |
  | One more element type in the specification's grammar | The comparison of the grammar |
  | A frozen golden missing, one too many, and one with an op's name changed | `every_frozen_golden_comes_back` |

  With `EFE_BLESS=1` the tests left the changed copy as it was, and it still failed. Another text for
  `bits.efe` changed only its normal golden after `EFE_BLESS=1`, and the tests of the freeze passed.
- **The owner's Linux review** at `dd7411a`: the tests pass. It asked for the type of a weak integer
  and for unknown rank, both above.
- **The owner's Linux review** at `a50191e` found nothing blocking: 1,198 release tests, 843
  other programs come back exactly, and 5,200 edited files give no internal error. It
  asked for the append above.

**Not checked.** Linux and macOS outside CI. The mutations change files at random, so
they rarely reach the rules that compare types; the invalid files cover those. The
fuzzers' programs come from the four generators that exist. The rules that section 11
of the specification lists as not checked have no test here. The descriptions of
operations were each tried once in the interpreter or taken from its code and the
README, not tested by a second implementation.

## 7. Related Docs

- [`efe-ir 1`](../ir/efe-ir-1.md)
- [The pre-freeze plan](../self-hosting/pre-freeze.md)
- [The compiler guide](../self-hosting/compiler.md), "Build the reader in Efe"
- [Items entering lists and maps, and constraints](2026-12-22-items-and-constraints.md)

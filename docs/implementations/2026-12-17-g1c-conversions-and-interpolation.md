# Stage G1c: conversions, the bytes bridge and interpolation

- **Date:** 2026-12-17
- **Status:** implemented; its 22 choices accepted (decision 127)
- **Scope:** `efe_lexer` (`f"…"` strings: `FStr`, `fstr_parts`,
  `unescape_fstr`, three errors), `efe_parser` (`ExprKind::Interp`),
  `efe_resolve` (`_` as a type; holes), `efe_check` (`str(x)`, any-`str`
  paths, `-> _`, holes and specs, `efe_check::fmt`), `efe_ir` (built-ins
  `bytes`, `from_utf8`, `from_utf8_lossy`, `parse`, `format`; two `check`
  reasons; f-string and dropped-value lowering), `efe_interp` (`parse`,
  formatting, the text built-ins, the two follow-ups), `std/prelude.efe`,
  `examples/strings.efe`, `examples/tiny_transformer.efe`, README,
  `memory/MEMORY.md`.

## 1. Problem / Motivation

The last of Stage G1's three pull requests (decision 94: a backend written
in Efe). With `str` and bit operations in place (G1a, G1b), a compiler
still needs four things:

- to turn numbers into text and back;
- to cross between text and bytes;
- to format messages, such as `"step {i} loss {l}"`;
- to read its input files by computed paths.

The owner settled the design in decisions 108–110, 112 and 119 (109
amended), and 123. Before any of it, G1b's review added two items to
G1c's head (decisions 125, 126):

1. **A hint for untyped bit results.** The runtime error for an untyped bit
   result that doesn't fit ("can't convert -16 to `u8`") had no hint, and
   the property behind it should be a test.
2. **A pre-existing bug.** `fn g(x) { x + 1 }` returned `()`, silently
   dropping the value, while the typed version is a compile error. The
   owner also asked whether `-> _` should declare an unknown return type,
   and answered yes.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/lexer.rs` | `f` right before `"` starts an f-string: `scan_fstring`, `scan_escape`, `scan_hole`, `check_hole`. |
| `crates/efe_lexer/src/fstr.rs` (new) | `fstr_parts` (text and holes by byte offset) and `unescape_fstr`, shared with the parser. |
| `crates/efe_lexer/src/token.rs`, `error.rs`, `lib.rs` | `TokenKind::FStr`; `UnclosedInterpolation`, `EmptyInterpolation`, `LoneCloseBrace`; exports. |
| `crates/efe_lexer/tests/strings.rs`, `common/mod.rs`, `fuzz.rs` | f-string tokens and every error; the invariant checker tiles a clean f-string by its parts; fuzz pieces. |
| `crates/efe_parser/src/ast.rs`, `lib.rs` | `ExprKind::Interp(Vec<InterpPart>)`: text and holes (an expression and an optional spec). |
| `crates/efe_parser/src/parser/exprs.rs` | `parse_fstring` and `parse_hole`: each hole parsed by a boxed parser of its own at the outer depth. |
| `crates/efe_parser/src/sexpr.rs` | `(fstr "text" (hole e :spec))`. |
| `crates/efe_parser/tests/exprs.rs`, `stack.rs`, `fuzz.rs`, `sample.rs`, `common/mod.rs` | Trees, a hole's errors, the nesting limit through a hole; a deep hole on 1 MiB. |
| `crates/efe_resolve/src/resolver.rs`, `tests/common/mod.rs` | `_` as a type is no name; names in holes resolve. |
| `crates/efe_resolve/src/prelude.rs` | Its test lists the library's 19 new functions. |
| `crates/efe_check/src/fmt.rs` (new) | Format specs: `parse`, `Spec::check` against a kind, `Spec::pad`; shared with the interpreter. |
| `crates/efe_check/src/expr.rs` | `str(x)` (`str_of`); holes and their specs (`interp`, `hole_spec`). |
| `crates/efe_check/src/checker.rs` | `_` as a type is unknown; `-> _` may end without a value; holes in the literal and name walks. |
| `crates/efe_check/src/builtins.rs` | `load_idx` and `load_bytes` take any `str`. |
| `crates/efe_check/tests/conversions.rs` (new), `check.rs`, `strings.rs`, `text.rs`, `layers.rs`, `stack.rs`, `fuzz.rs`, `common/mod.rs` | Every G1c rule and error; `_` as a type; any-`str` paths; a deep hole. |
| `crates/efe_ir/src/ir.rs` | `Builtin::{Bytes, FromUtf8, FromUtf8Lossy, Parse, Format}` (every `parse_<type>` is `Parse`); `CheckReason::{DroppedTail, DroppedReturn}`. |
| `crates/efe_ir/src/lower/expr.rs` | `interp` and `hole_text`: parts joined by `add`, holes through `format`. |
| `crates/efe_ir/src/lower/func.rs` | `unit_body` and `dropped`: a body without `->` checks a gradual value it drops; `-> _` with no value returns `()`. |
| `crates/efe_ir/src/print.rs` | The doc example's positions follow the sample, two lines shorter. |
| `crates/efe_ir/tests/programs/fstrings.efe`, `returns.efe` (new), `constructs.rs`, `stack.rs`, `sample.rs` | Goldens for the new ops and reasons; the reason test reads unit-typed `check` lines; a deep hole on 1 MiB. |
| `crates/efe_interp/src/value.rs` | `Tensor::bits` marks a weak bit result; `convert` adds the decision-125 hint when such a value doesn't fit an integer type. |
| `crates/efe_interp/src/ops.rs` | `& \| ^ << >> !` set `bits` on a weak result, and every op carries it from a weak operand. |
| `crates/efe_interp/src/parse.rs` (new) | `parse_<type>`: the grammar, the reading, the errors; exhaustive round-trip unit tests. |
| `crates/efe_interp/src/format.rs` | `str_of` (`str(x)`) and `interpolate` (a hole with its spec). |
| `crates/efe_interp/src/builtins.rs` | `bytes`, `from_utf8` (naming the bad byte), `from_utf8_lossy`, `parse`; `reshape` keeps `bits`. |
| `crates/efe_interp/src/interp.rs` | `convert` to `str`; `format`; `dropped`. |
| `crates/efe_interp/src/tape.rs`, `lib.rs` | The text built-ins aren't differentiable; the `parse` module. |
| `crates/efe_interp/tests/conversions.rs`, `returns.rs`, `untyped_bits.rs` (new) | Conversions, the bytes bridge, interpolation, the example's output; dropped values, partly known tails included; the differential test and the hint at every conversion. |
| `crates/efe_cli/tests/text.rs` | The config block's path is `let CORPUS = "PATH";`. |
| `std/prelude.efe` | `bytes`, `from_utf8`, `from_utf8_lossy`, 16 `parse_*`; `print_text` marked deprecated. |
| `examples/strings.efe` (new) | Word counts, a formatted table, characters against bytes, packing three fields into a `u32` and back. |
| `examples/tiny_transformer.efe` | `let CORPUS = "…";` replaces `fn corpus()`; `print(from_utf8_lossy(…))` replaces `print_text`. |
| `crates/*/tests/snapshots/tiny_transformer.*` | Re-blessed for the sample's change (section 6). |
| `README.md` | Text conversions, interpolation and specs, `-> _`, dropped values, the hint, deprecations, the lexer, tests, layout; the IR example refreshed. |
| `memory/MEMORY.md` | This stage's state. |

## 3. Implementation Approach

### The two follow-ups (decisions 125 and 126)

- **The hint goes with the value.** A `Tensor` has a `bits` flag: a weak
  value that a bit operator (`& | ^ << >> !`) computed, or that an op
  computed from such a value (`!0x0F + 1`). A weak value meets a type
  only through `convert` (directly, or through `adopt`): as an operand, an
  argument, an annotation, a return, a store, an array item, a built-in's
  argument or an explicit `u8(…)`. So when `convert` finds an integer out
  of the target's range and the value has `bits`, it adds "an untyped bit
  operation computes as an `i64`; write the type explicitly, as in
  `!u8(0x0F)`", naming the target type.
  - A first version found the operand by its IR value in the binary-op arm
    only. Probes showed nine other places without the hint (`k(!x)`,
    `let y: u8 = !x`, `-> u8`, `c[0] = !x`, `u8(!x)`, `maximum(x, !0x0F)`,
    `[x, !0x0F]`, among them), so the flag replaced it; a test runs all
    of them.
- **The differential test** (`untyped_bits.rs`) generates 400 random bit
  expressions over `x`, from a fixed seed. Each runs as
  `fn t(x: T) { print(e); }` and as `fn u(x) { print(e); }` called with a
  typed `x`, cycling through five types. Wherever the typed version checks
  and runs, the untyped one must print the same value or fail with the
  hint. Measured: 382 match, 15 fail with the hint, 3 don't check typed,
  and none differs.
- **Partly known tails.** A tail is checked whenever its type is gradual,
  which includes a tensor of unknown element type or rank (`x & 1`, `[x]`,
  `x[0]`, `-x`) and an unknown struct's field. Probes found no tail that
  drops a value silently; the known ones (`f32(x)`, `len(x)`, `str(x)`)
  are compile errors. A test runs eight such tails, a layer included.
- **Dropped values.** A body without `->` is lowered by `unit_body`. Its
  last expression, unless an `if` or a block (decision 41), is checked
  with `check %v, dropped_tail` when its type is gradual. A `return v`
  there gets `dropped_return`.
  - When the program runs, `dropped` accepts only `()`. Anything else stops
    the program with the compile error's words and the hint to write
    `-> _`.
  - **`_` as a type** resolves to nothing and checks as `Ty::Unknown`
    wherever it is written, so `-> _` returns any value. A `-> _` body with
    no final value returns `()`.

### `str(x)`, `parse_<type>` and the bytes bridge

- **`str(x)`** stays a call of the built-in type `str`. The checker's
  `str_of` accepts one value: any scalar, a `str`, or a value of unknown
  rank. A tensor of rank 1 or more is an error, with the hint
  `from_utf8(b)` for a `u8` row. Lowering emits `convert %x : str`. The
  interpreter's `format::str_of` gives `print`'s text, so the two agree by
  construction.
- **The library functions.** `parse_<type>` (16 of them), `bytes`,
  `from_utf8` and `from_utf8_lossy` are signatures in `std/prelude.efe`,
  now that `str` is a type. Lowering maps every `parse_<type>` to the one
  built-in `parse`, whose op type names the target.
- **`parse`** (`efe_interp::parse`) checks the grammar first, then reads:
  an integer through `i128` and its range, a float through the literal
  path. Errors name the text, quoted, escaped and cut at 40 characters,
  and the type.
- **`from_utf8`** reports `Utf8Error::valid_up_to` as the byte offset, with
  that byte's value and whether it is a bad byte or a cut-off character.
  `from_utf8_lossy` reuses `print_text`'s decoder.

### `f"…"` strings

- **Lexing.**
  - `scan_ident` sees `f` right before `"` and calls `scan_fstring`.
  - Text is scanned as a string's is (one line, the same escapes), with
    `{{` and `}}` kept as text and a lone `}` an error. Each `{` calls
    `scan_hole`.
  - `scan_hole` counts `(`, `[` and `{`. Its first `:` at depth 0 starts
    the spec, which runs to `}`. A `"` or a line break ends the f-string,
    so the hole is unclosed.
  - `check_hole` lexes the hole's expression on its own and places its
    errors in the line.
  - On any problem the whole literal is one `Error` token, as for strings
    (decision 2). A clean one is one `FStr(raw)` token.
- **`fstr_parts(raw)`** repeats the same splitting without errors, for the
  parser. The lexer tests' invariant checker asserts that the parts of
  every clean f-string tile its text.
- **Parsing.** `parse_fstring` enters one nesting level. `parse_hole`
  lexes a hole, moves its tokens' spans and columns into place, and parses
  them with a boxed parser of its own that starts at this depth. Errors
  and the measured height come back to the outer parser. A hole can't
  hold an f-string, so this is at most one level of parsers.
- **Checking.** A hole's expression is typed like an array item. A spec is
  read by `fmt::parse` and checked against the value's kind
  (`Spec::check`), at the spec's span. A tensor, struct or layer with a
  spec is an error; a value of unknown type waits for the program's run.
- **Lowering.**
  - Each text part becomes a `str` constant (`unescape_fstr`).
  - Each hole becomes its value, when that is a `str` without a spec, or
    `format %v, %spec` (with `""` when there is no spec).
  - The parts are joined left to right with `add`, so the text grows by
    in-place appends (decision 106): 1,000 loop appends of f-strings make
    no copy (tested).
- **Running.** `format::interpolate` with an empty spec is `print`'s text
  of any value. Otherwise it reads the spec, picks the value's kind
  (checking it again), writes the body (precision, radix) and pads it
  (`Spec::pad`).

### The sample, paths and `print_text`

- **Paths.** `load_idx` and `load_bytes` take any `str`, or a value of
  unknown type.
- **The sample.** `examples/tiny_transformer.efe`'s config block holds
  `let CORPUS = "data/tinyshakespeare.txt";`, which replaces decision
  101's one-line function now that paths needn't be literals. It prints
  with `print(from_utf8_lossy(…))`, which writes exactly what `print_text`
  did. The CI text test's block changed to match.
- **`print_text`** is marked deprecated in the README and the prelude's
  header, and still works.

## 4. Mathematical / Statistical Details

**Integers in a radix.** For an integer `v` of a type `w` bits wide, a
radix spec writes `u = v mod 2^w` (two's complement: the low `w` bits) in
base 16, 2 or 8. So `{-1_i8:x}` is `ff`, `{-1_i4:b}` is `1111`, and a weak
`-1` (an `i64`) is sixteen `f`s, as Rust writes `format!("{:x}", -1i8)`.

**Precision.** `{x:.N}` writes the float's exact binary value rounded to
`N` decimal places by Rust's `{:.N}` on `f64`. A narrower float converts to
`f64` exactly, so nothing rounds twice before the decimal rounding. Ties go
to even: `{-1.5:.0}` is `-2`, and `{0.1_bf16:.5}` is `0.10010` (the `bf16`
nearest 0.1 is 0.10009765625). NaN and infinities ignore the precision.

**Round trip.** `str` writes a float's shortest text that `parse_f64` (or
the literal path for narrow types) reads back to the same bits. So
`parse_t(str(x))` has `x`'s bits for every non-NaN `x` (a NaN reads back as
a NaN). The unit tests check:

- every value of `i4`, `i8`, `u8`, `i16`, `u16`, `f16`, `bf16`, `f8e4m3`
  and `f8e5m2`, exhaustively;
- 20,000 random bit patterns each of `i32`, `u32`, `i64`, `u64`, `f32` and
  `f64`, with their extremes;
- both `bool`s.

**Widths** count characters (Unicode scalar values), as Rust's do, so
`{"Şensoy":>8}` adds two spaces, though `Şensoy` is 7 bytes.

## 5. Design Decisions

The design is decisions 108–110, 112, 119, 123, 125 and 126. The choices
below were made while building; the owner accepted all 22 (decision 127):

1. **The hint is carried by the value** (`Tensor::bits`), set by a bit
   operator on a weak result and kept by any op computing a weak result
   from it, so it reaches every conversion. A weak value no bit operator
   touched (`x + 300` meeting a `u8`) keeps the plain message, and a float
   target never gets the hint (bit operators make integers). The flag
   should cost no memory: by the field sizes (a `Vec` 24 bytes, an `Rc` 8,
   `Option<Mark>` 12, two `bool`s), `Tensor` is 46 bytes of fields
   rounded to 48 at 8-byte alignment, as it was with one `bool`. Computed,
   not measured: `Tensor` isn't public.
2. **The differential test** uses a fixed seed, expressions at most 3
   operators deep over `x` and ten literals (decimal, hex, binary, octal),
   shift counts 0–7, and five types. It requires more than 150 matches and
   more than 10 hinted errors, so the generator keeps testing both
   outcomes.
3. **Two new `check` reasons,** `dropped_tail` and `dropped_return` (a
   `check` op of type `()`). An `if` or a block at the end keeps dropping
   its value (decision 41). The runtime message names a method by its
   source name (the part after `Layer.`) and a weak value's type as
   `{integer}`.
4. **`_` works wherever a type is written** (`x: _`, `let a: _`, a field),
   not only after `->`. A `-> _` body ending without a value returns `()`.
5. **`str(x)` is a `convert` to `str`,** with no new op kind. It accepts a
   `str` (unchanged), a `bool` and any number. A tensor of rank 1 or more
   is a compile error (a runtime error if its rank isn't known), with
   different hints for a `u8` row and other tensors.
6. **`parse_<type>`.**
   - Every `parse_<type>` is one IR built-in, `parse`, whose op type names
     the target.
   - The grammar is what `str` writes, plus a leading `+`. `NaN` takes no
     sign, `inf` takes either. `1E3` is accepted, since Rust reads it.
   - `"inf"` as `f8e4m3`, which has no infinity, is an error.
   - Messages quote the text escaped and cut after 40 characters.
7. **`bytes`, `from_utf8` and `from_utf8_lossy` are library signatures**
   over `tensor[u8; _]`. A `u8` scalar or a matrix is a compile error,
   and an unknown one a runtime error.
8. **An f-string is one `FStr` token,** checked whole by the lexer and
   split the same way by `fstr_parts`. The alternative, one token per part
   with lexer modes, would have needed a mode stack and errors outside an
   `Error` token. A `"` in a hole ends the string: the error is
   `UnclosedInterpolation`, whose hint says a string can't go inside `{…}`
   and to bind it to a `let`. Only `f` right before `"` starts one.
9. **A hole is parsed by a boxed sub-parser** at the outer depth, counted
   as one nesting level. It shares the limit and measured height, and
   its errors are merged. Leftover tokens are "expected `}` after the
   value", with the hint "a hole holds one expression".
10. **Specs.**
    - The grammar is `[[fill]align][0][width][.precision][x|X|b|o]`, with
      width and precision at most 65,535, as in Rust.
    - Numbers align right by default; text and `bool` align left.
    - `0` pads after the sign and overrides the alignment.
    - Errors point at the spec.
11. **A hole without a spec shows any value as `print` does**, tensors and
    structs included, while `str(t)` refuses a tensor. A spec, though,
    needs one value (decision 112).
12. **Lowering an f-string.** The parts are joined with `add`, left to
    right. A `str` hole without a spec is used as it is; any other hole is
    `format %v, %spec`. `format` can't be called by name.
13. **A path is any `str`, or a value of unknown type.** A number is an
    error: "`load_bytes` takes its path as a `str`, not `{integer}`".
14. **The sample's path is a constant** in the config block, superseding
    decision 101's function. The output is unchanged.
15. **`print_text` is deprecated in the docs only.** Efe has no warnings,
    and adding them is outside G1.
16. **`examples/strings.efe`** counts words with an ASCII word rule, makes
    its text lowercase through `bytes`, counts characters with
    `s[i] & 0xC0 != 0x80`, prints a table with f-string widths, and packs
    a 6-bit opcode, a 5-bit register and a 16-bit immediate into a `u32`.
    It reads the immediate back as signed with `(i64(x) << 48) >> 48`. A
    test pins its output.
17. **On the tape,** the text built-ins are "not a float" and `parse` "no
    input".
18. **A radix spec writes two's complement within the value's width,** as
    Rust does: `{-1_i8:x}` is `ff`, and a weak `-1`, computed as an `i64`,
    is sixteen `f`s. The alternative, a sign and the magnitude (`-1`), was
    ruled out because it isn't what Rust or C write, and a backend
    encoding instructions wants the bits.
19. **`.N` rounds the float's exact binary value, ties to even** (Rust's
    `{:.N}`): `{0.1_bf16:.5}` is `0.10010`, since that `bf16` is
    0.10009765625. NaN and infinities ignore the precision (`NaN`, `inf`).
20. **Widths count characters** (Unicode scalar values), as Rust's do, not
    bytes and not display columns: `{"Şensoy":>8}` adds two spaces, but a
    wide CJK character or a combining mark still misaligns a table.
21. **A spec on a value whose type is known only when the program runs** is
    checked then, with the compile error's words (`{x:.3}` in `fn f(x)`
    called with an integer fails when it runs).
22. **A tail of partly known type is checked when the program runs**
    (section 3), so `fn g(x) { x & 1 }` fails when called, not when
    checked.

**TODOs:** a warning channel for deprecations (choice 15); moves on last
use (G1d, decision 122).

## 6. Verification

Run on Windows 11 with rustc 1.95.0:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
```

All pass: **762 tests** (720 after G1b), the release depth-limit test (5
tests), and the parser, checker and IR stack suites in release.

| Crate | Tests | Change |
|-------|------:|--------|
| lexer | 150 | +4: an f-string token, its errors at their parts, `fstr_parts` and `unescape_fstr` (2 unit) |
| parser | 149 | +4: text and holes, one expression per hole, the nesting limit through a hole, a stack shape |
| resolver | 101 | unchanged |
| checker | 157 | +10: `fmt` (4 unit), `conversions.rs` (4), `_` as a type, a stack shape |
| IR | 40 | +1: a stack shape; the `fstrings` and `returns` goldens run in `constructs.rs` |
| interpreter | 136 | +23: `parse` (3 unit), `conversions.rs` (13, the example's output included), `returns.rs` (5), `untyped_bits.rs` (2) |
| CLI | 29 | unchanged |

**Snapshots.** The sample's three snapshots were re-blessed and read.
- **The parser's tree:** `fn corpus` became `const CORPUS`, the call
  became `load_bytes CORPUS`, and the two `print_text` calls became
  `print(from_utf8_lossy(…))`.
- **The checker's types:** one line was added, `CORPUS: str`.
- **The IR:** positions moved by the sample's two fewer lines. Ignoring
  them, the only differences are `@CORPUS` added, `@corpus` removed, and
  `main` renumbered by one `global.get`, with `from_utf8_lossy` before
  each `print`.

**Stack.** A hole holding 250 (parser: 10,000) nested parentheses runs on
1 MiB in the parser, checker and IR stack suites, in debug and release.

**Timing.** Release builds on this machine, 2026-12-17, with nothing else
running (3.9–4.1 GiB free). `main` before G1 (`cf22c31`) and G1c, each
with its own copy of the sample:

| Program | Stage record | `main` before G1 | G1c | Result |
|---------|-------------:|-----------------:|----:|--------|
| `mnist_mlp.efe` | 13.15 s (Stage 3c) | 7.75 s | 7.85 s | 94.95% on both |
| `tiny_transformer.efe` | 231.4 s (Stage 4) | 229.9 s | 230.4 s | 1.9564474 and 2.104634 on both |

- **MNIST, three series,** all release, alone:
  - 3 runs each in one script, interleaved with Shakespeare's runs to
    follow: `main` 8.3, 8.2, 8.7 s; G1c 16.3, 8.0, 9.4 s. The 16.3 s was
    G1c's first run, right after its build.
  - 13 alternating pairs: `main` 7.2–9.0 s, G1c 7.28–9.45 s. Over the last
    10 pairs G1c was 0.29 s slower on average (standard deviation 0.45 s,
    t ≈ 2.1, borderline).
  - 9 runs each with `main`, G1b and G1c in rotation, so none always ran
    first: medians 7.85 s, 7.66 s and 7.54 s; single runs 7.07–8.72 s.
  - The final build (with the hint carried by `Tensor::bits`): 12 runs
    each, alternating with `main`: medians 7.75 s (`main`) and 7.85 s
    (G1c), with one G1c run at 17.2 s. These are the table's figures.
  - **The slow runs.** A fresh copy of the binary took 1.35 s and 4.38 s
    on its first launch for `examples/strings.efe`, which takes 0.04 s on
    the second: the first launch of a new executable pays a one-time cost,
    likely Windows Defender's scan. Both 16–17 s runs came from freshly
    copied binaries, which fits, but which run of the series was the slow
    one wasn't logged.
  - **Conclusion:** no difference beyond run-to-run noise. The series
    disagree on which build is faster, by 0.1–0.3 s either way.
- **Tiny Shakespeare,** four runs, each output byte-identical to `main`'s,
  the generated passage included (`print(from_utf8_lossy(…))` writes what
  `print_text` did):
  - before the hint change, back to back, `main` first: `main` 247.2 s,
    G1c 232.7 s;
  - the final build alone: 252.1 s;
  - the final build and `main` back to back, G1c first: 230.4 s and
    229.9 s. These are the table's figures.
  - Single runs of the same code differ by up to 20 s (8%), so only the
    back-to-back pairs compare builds: one favours G1c by 14.5 s, the
    other `main` by 0.5 s.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

**CI** (pull request #18) was green on all four jobs: 767 tests on Linux,
Windows and macOS (the 762 above plus `limits.rs` in release), and a Rust
1.85.1 build. Recorded in G1d's first commit.

## 7. Related Docs

- `docs/implementations/2026-12-17-g1a-ir-contract-and-str.md` and
  `2026-12-17-g1b-bit-operations.md`: G1's first two PRs.
- `docs/implementations/2026-12-17-stage-4-text.md`: `print_text`,
  `load_bytes`, the sample's config block.
- `README.md`: the checker's rules (text, interpolation, `-> _`),
  "Built-ins", "What running does", "Strings", "Expressions".
- `memory/MEMORY.md`: decisions 108–112, 119, 123–126.

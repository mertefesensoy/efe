# Stage G1a: the IR contract fix and the `str` core

- **Date:** 2026-12-17
- **Status:** implemented; all 19 building choices accepted (decision 121)
- **Scope:** `efe_lexer` (the `\u{…}` escape, `escape`), `efe_parser` (one
  hint), `efe_resolve` (`str` in the built-in types), `efe_check` (`str` as a
  type, its operators, `len`, bytes and slices, `efe_check::text`), `efe_ir`
  (the text form: span ends, `check` reasons, escaped strings; the append
  lowering), `efe_interp` (string values, in-place appends, offsets), README,
  `memory/MEMORY.md`.

## 1. Problem / Motivation

By decision 94 Efe will self-host its backend, and `efe ir`'s text is the
contract between the Rust front end and that backend. Stage G1 (strings and
bit operations) is the first general-purpose stage: the minimum a compiler
written in Efe needs to read source text and encode instructions. The owner
split it into three pull requests; this is the first, **G1a: the IR contract
fix and the `str` core**.

Two gaps, from the owner's brief (decisions 105–111) and the answers before
any code (decisions 112–120, `memory/MEMORY.md`):

1. **The IR text couldn't reproduce runtime errors** (decision 111, the
   Stage 4 record's IR-contract TODO 1). A `check` op didn't print its
   reason, so a reader of the text couldn't pick the message; each op
   printed only where it starts (`@9:5`), while a runtime error underlines
   the whole span; and string constants were written with Rust's `{:?}`,
   whose output depends on the Rust version's Unicode tables, not on Efe.
2. **Efe had no text type.** String literals existed only as arguments to
   `print`, `load_idx` and `load_bytes`. A compiler needs text it can build,
   compare, measure and cut (decisions 105, 106, 113, 114): valid UTF-8,
   indexed by byte offsets, with value semantics and appends that stay
   linear in a loop.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/lexer.rs` | Scans `\u{…}` escapes (`scan_unicode_escape`): one to six hex digits naming a scalar value. |
| `crates/efe_lexer/src/error.rs` | `InvalidUnicodeEscape(UnicodeEscapeError)` with seven problems, each with a message and hint; `InvalidEscape`'s hint lists `\u{…}`. |
| `crates/efe_lexer/src/unescape.rs` | `unescape` processes `\u{…}`; new `escape`, its inverse, used for the IR text. |
| `crates/efe_lexer/src/lib.rs` | Exports `escape` and `UnicodeEscapeError`. |
| `crates/efe_lexer/tests/strings.rs`, `errors.rs` | Valid and bad `\u{…}` escapes, the open-string case, `escape` ∘ `unescape` over 600 characters; the all-kinds test gains the new kind. |
| `crates/efe_parser/src/parser/types.rs` | `tensor[str]` gets its own hint: `str` is not an element type. |
| `crates/efe_parser/tests/types.rs` | Tests that hint. |
| `crates/efe_resolve/src/prelude.rs` | `str` joins `TYPES`, after `bool` and the 15 dtypes. |
| `crates/efe_check/src/text.rs` (new) | The byte-offset rules and their messages (`byte_error`, `slice_error`), shared by the checker and the interpreter. |
| `crates/efe_check/src/checker.rs` | `str` names `Ty::Str`; constants holding text are remembered (`const_texts`); `s[i] = v` on a `str` is refused (`indexes_text`). |
| `crates/efe_check/src/expr.rs` | Indexing a `str` (`index_text`, `known_text`): a byte or a slice, checked when text and offsets are known; `str(x)` is an error until G1c. |
| `crates/efe_check/src/ops.rs` | `text_op`: `+` joins, comparisons give a `bool`, anything else (or a number) is an error. |
| `crates/efe_check/src/builtins.rs` | `len` counts a `str`'s bytes; `axis:` on it is an error. |
| `crates/efe_check/src/lib.rs` | Declares `pub mod text`. |
| `crates/efe_check/tests/strings.rs` (new) | Ten tests of every `str` rule and error. |
| `crates/efe_ir/src/ir.rs` | `CheckReason::ALL`, `name`, `from_name`. |
| `crates/efe_ir/src/print.rs` | Positions are `@line:col..line:col`; `check %v, reason`; string constants through `efe_lexer::escape`; module docs. |
| `crates/efe_ir/src/types.rs` | `str` in an annotation is `Ty::Str`. |
| `crates/efe_ir/src/lower/func.rs` | `append`: `s = s + e1 + … + en` evaluates the parts first, then reads `s` right before the adds; `holds_statements`. |
| `crates/efe_ir/src/lib.rs` | The doctest shows span ends. |
| `crates/efe_ir/tests/programs/strings.efe`, `.ir` (new) | A golden with escapes, the append lowering, bytes, slices, comparisons, and the `loaded` and `annotation` reasons. |
| `crates/efe_ir/tests/programs/*.ir`, `tests/snapshots/tiny_transformer.ir` | Re-blessed: span ends and `check` reasons only (verified line by line, section 6). |
| `crates/efe_ir/tests/constructs.rs` | Lists `strings`; tests that every reason's name reads back and appears in a golden, and that a string constant reads back through the lexer. |
| `crates/efe_interp/src/value.rs` | `Value::Str(Rc<String>)`, growable (was `Rc<str>`). |
| `crates/efe_interp/src/interp.rs` | `text_binary` (join in place or copy, byte-order comparisons), `text_index` (bytes and slices), the two in-place rules in `analyze`, a `str` buffer skipped by `grad`. |
| `crates/efe_interp/src/builtins.rs` | `len` of a `str`. |
| `crates/efe_interp/src/lib.rs` | `Stats::copies` documents `str` copies. |
| `crates/efe_interp/tests/strings.rs` (new) | Fourteen tests: values, offset errors with spans, value semantics, appends with no copy and in linear time, a 1,000-part append, gradual mismatches, `str` in a function with `grad`, a `str` buffer through `grad`, layer arithmetic and `norm`. |
| `crates/efe_ir/tests/stack.rs` | Two shapes on 1 MiB: a 1,000-part append and text in 250 parentheses. |
| `README.md` | `str` in the checker's rules and the runtime's values, the IR text as a contract (refreshed example), `\u{…}`, `escape`, tests, layout. |
| `memory/MEMORY.md` | Decisions 105–120 and this stage's state. |

## 3. Implementation Approach

### The IR text (decision 111)

- **Positions.** `Printer::pos` prints `@l:c..l2:c2`: where the span starts,
  and the position just after its last char, both from `LineIndex::position`
  (columns count chars, as the lexer's do). Every op, function header and
  global gets it, in the same full form even on one line, so the text has
  one position syntax.
- **`check` reasons.** `check %v, reason : type`, with the reason's
  `CheckReason::name()`: `annotation`, `scalar_logic`, `loaded`,
  `loaded_bytes`. `from_name` reads one back, so a backend can map the name
  to the interpreter's message (`check_op`'s `what` and hints).
- **String constants** go through `efe_lexer::escape`, the inverse of
  `unescape`: `"` `\` `\n` `\t` `\r` `\0` escaped, every other control or
  invisible character (the lexer's own table: `char::is_control`, the C0 and
  C1 controls, plus `chars::INVISIBLE`) as lowercase `\u{…}`, everything
  else as itself. Its output depends only on its input and on tables in this
  repository, never on the Rust version's Unicode data.

`escape`'s contract: for every `text`, `unescape(&escape(text)) == text`,
and `"` + `escape(text)` + `"` lexes as one `Str` token; it allocates only
when something needs escaping.

### The `\u{…}` escape

`scan_unicode_escape` runs after `\u`: it needs `{`, takes hex digits (the
value from the first six), and needs `}`. It stops where a problem is: before
a quote or line break (those end the string, which then reports itself), or
after any other wrong character. Its result is `None` or one of seven
`UnicodeEscapeError`s; the error spans the backslash to the cursor. The
string becomes one `Error` token, as with any bad escape (decision 2).
`unescape` accepts exactly what the lexer accepts and keeps anything else
verbatim; a test lexes 600 escaped strings to keep the two in step.

### `str` in the checker

- **The type.** `str` is the 17th entry of `prelude::TYPES`, so the
  resolver declares it as a built-in type (a file's own name shadows it).
  `named_ty` and the IR's `named` map it to `Ty::Str`, which already existed
  for literals.
- **Operators** (`text_op`, reached from `binary` when a side is `Ty::Str`):
  `+` gives `str`; `== != < <= > >=` give a scalar `bool`. A side whose type
  is unknown is taken to be a `str` (gradual typing; the interpreter
  checks). Any other operator, or a number on the other side, is a
  `WrongOperand` error naming both sides.
- **`len(s)`** is an untyped integer, like `len` of a tensor; `axis:` is an
  error.
- **Indexing** (`index_text`, reached from `index_apply` on a `Ty::Str`):
  one index is a `u8`, one range a `str`; more than one is an `Index` error.
  `IndexItem::At` now carries the index's compile-time value (`value_of`).
  When `known_text` finds the text (a literal, a constant in `const_texts`,
  or either in parentheses) and `fold` gives the offsets, `efe_check::text`
  decides, and its message becomes the compile error.
- **Writing** `s[i] = v` (or a slice) on a `str` is a `NotMutable` error.
  `indexes_text` runs after the target is typed and looks up each index
  base's recorded type.

`efe_check::text` is the one place the offset rules and messages live:

- `byte_error(text, i)`: negative, or `i >= len`;
- `slice_error(text, lo, hi)`: negative, past `len`, `lo > hi`, then a
  non-boundary, naming the character and its byte range (escaped when
  invisible), with the hint naming the two boundaries around it.

The interpreter calls the same functions, so a message is the same at
compile time and at runtime.

### In-place appends (decision 106)

The interpreter's C10 rule already moves a tensor out of its slot for
`local.get $x → index_set → local.set $x`. Appends reuse it in two parts.

**Lowering** (`append`, called first by `assign`). For `s = <chain>`:

1. The target is a plain name bound to a slot.
2. The value's left spine is `+`s (parentheses allowed), and its leaf is the
   same variable.
3. Every spine node and the leaf are typed `str`.
4. No part (`e1 … en`) holds statements (an `if` or a block, found by the
   work-list walker `holds_statements`).

When all four hold, it emits the parts in order, then `local.get $s`, an
`add` per part, and `local.set $s`, in a row. Otherwise it lowers as before.
Reading `s` after its parts is equivalent because a part can't assign `s`
unless it holds a statement. Rule 4 keeps the plain order for those parts,
even when they don't assign `s`.

**The interpreter** (`analyze`):

- **A `str` `add` takes its left operand** (`take_text`) when that operand
  is defined in the same region and read only there. Each run of the region
  defines it afresh, as for `take_set`.
- **`local.get $s` moves out of its slot** (`take_slot`) when it is followed
  by `add`s that each take the one before, and then by a `local.set $s` that
  takes the last.

`text_binary` then appends with `Rc::make_mut(&mut l).push_str(&r)`. That
writes in place when the text has one owner, and copies first (counting the
copy in `Stats::copies`) when something shares it: `let mut t = s; t = t +
"x"` leaves `s` as it was.

`Value::Str` became `Rc<String>`: an `Rc<str>` can't grow.

### Other runtime pieces

- **`text_index`** reads a byte, or slices after `slice_error` approves
  (both offsets are boundaries, so `get(lo..hi)` succeeds).
- **`len`** of a `str` returns its byte count.
- **Comparisons** compare `as_bytes()`.
- **A `str` buffer in a layer** is skipped by `grad_targets` (it has no
  gradient, like an integer buffer) and kept by `grad_value` and layer
  arithmetic. Without this fix, `grad` failed on such a layer at runtime.

## 4. Mathematical / Statistical Details

**UTF-8 boundaries.** A byte offset `i` into valid UTF-8 text of length `n`
is a character boundary iff `i = 0`, `i = n`, or byte `b_i` is not a
continuation byte, that is `b_i & 0xC0 ≠ 0x80` (Rust's
`str::is_char_boundary`). `"Şensoy"` is `C5 9E 65 6E 73 6F 79`: `n = 7`, and
offset 1 (`9E`) is the only non-boundary, inside `Ş` = bytes `0..2`.

**Byte order is code-point order.** UTF-8 encodes code points so that
comparing two encodings byte by byte, lexicographically, orders them as
their code-point sequences. A longer lead byte means a larger code point, and
continuation bytes compare as the code point's lower bits. So `<` on `str`
is code-point order (decision 114). It is not a locale's collation:
`ı` (U+0131, `C4 B1`) sorts after `z` (`7A`), and `İ` (U+0130) before `ı`.

**Appends are amortized linear.** A `String`'s buffer at least doubles when
it grows, so building a text of final length `L` by appends copies at most
`L + L/2 + L/4 + … < 2L` bytes in reallocations, O(L) in all. If every
append of a `k`-byte piece instead copied the whole text, `n` appends would
copy `k · (0 + 1 + … + (n−1)) = k·n(n−1)/2` bytes, which is O(n²).

**The timing test's bound.** With `T(n) = a·n` (linear) the ratio
`T(40,000)/T(10,000)` is 4; with `T(n) = a·n + c·n²` dominated by the square
it approaches 16. The test requires below 8, using the best of three runs of
each size. Measured on this machine: 0.28 s for the whole test in place; with
the slot move disabled, 6.0 s and 96.6 s, a ratio of 16.1, which fails.

## 5. Design Decisions

The decisions behind this PR are 105, 106, 109 (amended), 111, 113, 114,
118 and the accepted defaults of decision 120 (D1–D3 and D5–D11,
`memory/MEMORY.md`). The choices below were made while building; **the owner
accepted all 19** (decision 121):

1. **`escape` lives in `efe_lexer`, beside `unescape`.** It is the
   inverse, and one test keeps both in step with `scan_string`. It escapes
   by the lexer's own invisible-character table, in lowercase hex (`\u{200b}`,
   as Rust writes it). The alternative, a printer-private function in
   `efe_ir`, would have to duplicate the table.
2. **Span ends are exclusive and always in full** (`@4:21..4:24`, even on
   one line), on ops, function headers and globals alike. The shorter
   same-line form (`@4:21..24`) would give a reader of the text two syntaxes
   to parse.
3. **The `check` syntax is `check %v, reason`,** with the names in
   snake_case. `CheckReason::ALL`, `name` and `from_name` are public, for
   tests and for a backend.
4. **One new error kind, `InvalidUnicodeEscape`, carries a
   `UnicodeEscapeError`** with seven problems (no brace, empty, too long, a
   bad character, unclosed, a surrogate, too large), rather than seven new
   kinds. The scan stops at the problem, and the rest of the string is read
   as usual.
5. **`str` is a built-in type name, like `f32`,** not a keyword (the keyword
   list stays frozen), so a file can shadow it. `tensor[str]` gets its own
   parser hint.
6. **`str(…)` is an error until G1c:** "`str(…)` isn't supported yet",
   without a hint, since no hint could name code the checker accepts.
7. **Gradual typing:** a side of unknown type next to a `str` is taken to
   be a `str`; the interpreter reports a mismatch ("`+` needs two `str`
   values, not … and …").
8. **`s[i]` reads any byte,** even one inside a character. Only slices need
   boundaries, because only they make a `str`.
9. **Offsets are checked at compile time only for known text:** a literal,
   or a constant whose value is a literal (or another such constant), in
   parentheses or not. The offsets must fold to numbers (literals,
   constants, their arithmetic). Text from a call, a parameter or a field is
   checked when the program runs.
10. **One module holds the offset rules and messages** (`efe_check::text`).
    The interpreter already depends on `efe_check`, and the two can't drift
    apart.
11. **The messages:**
    - "byte offset 1 is inside the character `Ş` (bytes 0..2)", with the
      hint "slice at a character boundary: 0 or 2";
    - "byte offset 9 is out of range: the `str` has 7 bytes";
    - "a byte offset can't be negative: -1";
    - "the slice starts at byte 3, after its end, byte 1";
    - "a `str` takes one index or one range, not 2";
    - "a `str` can't be changed byte by byte", with the hint "build a new
      one: `s = s[..i] + t + s[i + 1..]`";
    - "`+` joins two `str` values, not `str` and `f32`";
    - "`<` compares two `str` values, not …";
    - "`len` of a `str` takes no `axis:`: it counts bytes".
12. **A whole `str` field can be replaced** (`p.name = "y"`); only byte
    writes are refused.
13. **The append lowering is conservative.** It applies to a plain variable
    target only, not to `p.name = p.name + "x"`, which copies. A part that
    holds an `if` or a block keeps the plain order even when it doesn't
    assign `s`. Exact detection would need a walk of the statements.
14. **Two in-place rules, not one.** The general rule (a `str` `add` takes
    a left operand that is defined in its region and read once) makes
    `a + b + c` copy `a` at most once, wherever it appears. The slot rule
    adds the move out of `s`'s slot. Both follow C10's "each run of the
    region defines it afresh" argument.
15. **`Stats::copies` counts `str` copies too.** A separate counter would
    say the same thing twice.
16. **The linearity proof is the copy count**, which is deterministic: zero
    copies for 100,000 appends. The timing test (40,000 against 10,000
    appends of 256 bytes, best of three, below 8×) is a second check that
    the owner asked for. Both fail when the slot move is disabled (section
    6).
17. **A `str` buffer in a layer rides through `grad`** unchanged. Before,
    it failed when the program ran. A `param` must still be a float tensor.
18. **The README's IR example was regenerated** from the sample's current
    `report` (its line numbers had drifted since Stage 4: `@152:1` is now
    `@173:1..183:2`).
19. **Appends are in place only for `s = s + …` on a local variable.** Two
    other natural shapes copy the whole text on every append, so building
    output with them is quadratic. Measured in a release build, appending a
    256-byte piece 10,000 and then 40,000 times:

    | Shape | 10,000 | 40,000 | Growth |
    |---|---:|---:|---|
    | `out = out + piece` (a local) | 0.07 s | 0.07 s | flat (mostly process start) |
    | `out = emit(out, piece)` (a function returning the text) | 5.7 s | 85.6 s | 15× |
    | `st.out = st.out + piece` (a struct field) | 5.5 s | 92.9 s | 17× |

    Decision 106 asks for the local loop, which is linear. A backend written
    in Efe would naturally use the other two shapes (an emitter state in a
    struct, helper functions).

    - A function's case needs the caller to move `out` into the call (as
      `local.get` → `call` → `local.set` of one slot) and the callee to
      take a parameter at its last use.
    - A field's case needs `local.get` → `field` → `add` → `field_set` →
      `local.set` to move through the struct, which is shared by `Rc`.

    Both fit C10's move analysis, but each is a larger change.

    **Accepted as is for G1a** (decision 121), and recorded as a **blocker
    before the backend stage**. The owner's own measurement: through a
    helper, 100k → 200k appends took 0.20 s → 0.71 s (quadratic), against
    0.024 s → 0.044 s for a local. A small **G1d**, after G1c, makes moves
    liveness-based, on a value's last use (decision 122). Its acceptance
    tests are these shapes: `out = emit(out, x)`, `st.out = st.out + p`,
    and tensors the same way.

**Left for G1b, G1c and G1d** (the owner's split):

- **G1b:** every bit operation and integer literal form.
- **G1c:** `str(x)` and the `parse_*` functions; `bytes(s)`, `from_utf8`
  and `from_utf8_lossy`; `print_text`'s deprecation; `load_idx` and
  `load_bytes` taking any `str` expression; the sample's `CORPUS` constant;
  interpolation, whose format test is `{mean(softmax(x, axis: 1)):.3}`
  (decision 123).
- **G1d:** moves on last use (decision 122).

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

All pass: **678 tests** (641 before G1a).

| Crate | Tests | Change |
|-------|------:|--------|
| lexer | 139 | +7: `escape` (2 unit, 1 doctest), 4 string tests |
| parser | 135 | +1: the `tensor[str]` hint |
| resolver | 100 | one test renamed for `str` |
| checker | 134 | +12: 2 unit tests of `text`, 10 in `strings.rs` |
| IR | 39 | +3: check reasons and string constants read back; a stack shape |
| interpreter | 102 | +14 in `strings.rs` |
| CLI | 29 | unchanged |

The release depth-limit test passes too.

**The golden diff was checked line by line.** A script compared all 1,656
lines of the 15 re-blessed IR goldens with their `main` versions. Every line
differs only by a span end (`@l:c` becomes `@l:c..l2:c2`, with the end never
before the start) and, on 3 lines, a `check` reason. Nothing else changed.
The new `strings.ir` was read by hand.

**The regression tests were shown to catch a regression.** With the slot
move disabled (`take_slot` never set for appends), `appends_in_a_loop_never_copy`
failed (100,000 copies against 0). `appends_take_linear_time` failed too:
96.6 s against 6.0 s, a ratio of 16.1 against the bound of 8. The code was
then restored, and both pass.

**Stack.** `append`, `text_binary` and `text_index` are `#[inline(never)]`
helpers. `simple` gained two calls, but it is a leaf: calls go through
`call_op`, so its frame is on the stack once, above the deepest call, not
once per level. `holds_statements` is a work list, and `known_text` looks
through parentheses in a loop. Two new shapes run on 1 MiB in
`efe_ir/tests/stack.rs`:

- a 1,000-part `s = s + t + …`, checked, lowered, verified and printed;
- an index of a string literal inside 250 parentheses.

The interpreter runs the 1,000-part append in `strings.rs`. The stack suites
and `limits.rs` (debug and release) pass. The shapes were not re-measured by
bisection.

**Probes turned into tests** (`strings.rs` in `efe_interp` and `efe_check`):

- a gradual mismatch names both types, even after the left side was taken
  from its frame slot (a first version printed `str` for it);
- every `str` op inside a function that takes `grad`;
- a `str` buffer through `norm(g)`, `-g`, `g / 2.0` and `g + g`;
- `["a", "b"]` and `[s]` are compile errors.

**The examples' results don't move.** On a G1a release build, MNIST reached
94.95% (8.6 s; 8.9 s on `main` the same day), and Tiny Shakespeare gave
training 1.9564474 and held-out 2.104634, exactly decision 103's figures.
That run took 287.3 s while the test suite ran beside it, so it is not a
speed measurement; G1c re-times both examples on their own.

**CI** (pull request #16) was green on all four jobs: 683 tests on Linux,
Windows and macOS (the 678 above plus `limits.rs` in release, which also
covers the timing test's margin there), and a Rust 1.85.1 build.

**Not verified:** a stack bisection of the new paths.

## 7. Related Docs

- `docs/implementations/2026-12-17-stage-4-text.md`: section 5's IR-contract
  TODO 1, which this resolves.
- `docs/implementations/2026-12-16-stage-3b-interpreter.md`: in-place writes
  (C10), which appends reuse.
- `docs/implementations/2026-12-16-stage-3a-ir.md`: the IR and its text.
- `docs/implementations/2026-12-15-lexer-v1.md`: strings and escapes.
- `README.md`: "Rules" (text), "What running does", "The IR", "Strings".
- `memory/MEMORY.md`: decisions 105–120.

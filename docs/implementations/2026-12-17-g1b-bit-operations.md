# Stage G1b: bit operations and integer literal forms

- **Date:** 2026-12-17
- **Status:** implemented; all 20 building choices accepted (decision 124)
- **Scope:** `efe_lexer` (five operator tokens, radix literals, `int_value`,
  `Dtype::is_float`), `efe_parser` (five binary operators and their
  precedence), `efe_check` (`efe_check::bits`, the operator rules, `!` on
  integers, deferred shift-count checks, literal values through
  `int_value`), `efe_ir` (five `BinOp`s), `efe_interp` (the operators per
  integer type), README, `memory/MEMORY.md`.

## 1. Problem / Motivation

The second of Stage G1's three pull requests (decision 94: Efe will
self-host its backend). A backend written in Efe has to encode machine
instructions: pack fields into words, mask and shift immediates, and write
constants in hex. Efe had none of that. A lone `&` or `|` was a lexer error,
`^` an unexpected character, `0x1F` an `IdentAfterNumber` error, and `!` on
an integer a type error.

The owner settled the design before any code:

- decision 107: Rust's symbols and precedence, `!` bitwise on integers, a
  checked shift count, arithmetic `>>`;
- decision 116: hex, binary and octal literals, with `017` staying decimal;
- decision 117: `<<` discards the bits it pushes out, and a count may be any
  integer type;
- decision 120: D1 (lifting the lexer freeze for G1), D2 (precedence against
  `..` and `|>`), D3 (`bool` and float errors with hints), D6 (integer
  suffixes only on radix literals).

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/token.rs` | `Amp`, `Pipe`, `Caret`, `LtLt`, `GtGt` (`FIXED` holds 49); `Dtype::is_float`; the `Int` payload keeps a radix prefix. |
| `crates/efe_lexer/src/lexer.rs` | The five operators by maximal munch; `scan_radix` for `0x`, `0o`, `0b`; an uppercase prefix is an error. |
| `crates/efe_lexer/src/error.rs` | `LonePipe` and `LoneAmpersand` removed; `MissingRadixDigits`, `InvalidDigit`, `RadixNotInteger`, `UppercaseRadixPrefix` added, each with a message and hint. |
| `crates/efe_lexer/src/number.rs` (new) | `int_value`: the value of an `Int` token's digits, in any base. |
| `crates/efe_lexer/src/lib.rs`, `render.rs` | Exports; the doctest and render tests no longer use the removed kinds. |
| `crates/efe_lexer/tests/operators.rs`, `numbers.rs`, `errors.rs`, `sample.rs` | Maximal munch among `\|`, `\|\|`, `\|>`, `&`, `&&`, `<<`, `>>`; radix literals and every error; the frozen fixture is exempt from the new operators. |
| `crates/efe_parser/src/ast.rs` | `BinaryOp::{BitOr, BitXor, BitAnd, Shl, Shr}`; `!`'s doc. |
| `crates/efe_parser/src/parser/exprs.rs` | Binding powers: `\|` 12, `^` 14, `&` 16, `<< >>` 18, `+ -` moved to 20 and `* / % @ .*` to 22; the operators are infix-only; `\|` and `&` where an operand should start get the closure and reference hints. |
| `crates/efe_parser/tests/exprs.rs`, `recovery.rs`, `stack.rs` | Each new level against its neighbours, the full ladder, missing operands; a ladder on 1 MiB. |
| `crates/efe_resolve/tests/stack.rs` | A ladder with the bit operators on 1 MiB. |
| `crates/efe_check/src/bits.rs` (new) | Integer widths, the shift-count rule and its messages, the `^` hint: shared with the interpreter. |
| `crates/efe_check/src/ops.rs` | `bitwise`, `integer_operand`, `fold_bits`. |
| `crates/efe_check/src/expr.rs` | `!` is bitwise on integers (`not`). |
| `crates/efe_check/src/checker.rs` | `shifts` and the `shift_counts` pass after inference; `untyped_init`; an untyped `int` constant stays untyped; literal values (and an integer literal of a float type) through `int_value`. |
| `crates/efe_check/tests/bits.rs` (new), `stack.rs` | Ten tests of every rule and error; a ladder on 1 MiB. |
| `crates/efe_ir/src/ir.rs`, `lower/expr.rs`, `types.rs` | `BinOp::{BitAnd, BitOr, BitXor, Shl, Shr}` (`bitand`, `bitor`, `bitxor`, `shl`, `shr`); literal and size values through `int_value`. |
| `crates/efe_ir/tests/programs/bits.efe`, `.ir` (new), `constructs.rs` | A golden: instruction packing, `!0`, a tensor shift. |
| `crates/efe_interp/src/ops.rs` | `& \| ^` through the integer path; `shift`; bitwise `!`; messages naming weak element types. |
| `crates/efe_interp/src/tape.rs` | The five operators are not differentiable. |
| `crates/efe_interp/tests/bits.rs` (new) | Eleven tests: every operator on every integer type against Rust's own types, counts out of range, shifting against overflowing arithmetic per type, widths from the context, the untyped exception, packing. |
| `crates/efe_lexer/tests/fuzz.rs`, `efe_parser`, `efe_resolve` and `efe_check` `tests/fuzz.rs` | The pools gain the five operators and radix literals; the checker's typed generator gains integer operands (`k: u8`, `t: tensor[i32; B, D]`). |
| `README.md` | Precedence table, tokens, radix literals, maximal munch, errors, the rules, "`<<` is not multiplication", tests, layout. |
| `memory/MEMORY.md` | This stage's state. |

## 3. Implementation Approach

### Lexing

- **Operators.** `'|'` gives `||`, then `|>`, then `|`; `'&'` gives `&&`,
  then `&`; `'<'` gives `<=`, then `<<`, then `<`; `'>'` likewise; `'^'` is
  `Caret`. Maximal munch reads `a | |> f` as `a`, `|`, `|>`, `f`, and
  `a||>f` as `a`, `||`, `>`, `f`, as before.
- **Radix literals.** After a `0`, a lowercase `x`, `o` or `b` starts
  `scan_radix`. It needs a digit of the base first, then takes digits and
  `_` separators, where an `_` counts only when a digit of the base follows
  it.
  - **Suffixes.** An `_` followed by a whole dtype suffix that ends the
    literal (`_u8`, `_f32`) is the suffix. It is checked before the separator
    rule, so in hex `_f32` is a (float, so wrong) suffix, not more digits.
  - **Fractions.** A `.` followed by a digit is a fraction, which is an
    error.
  - **Glued characters.** Letters glued on are an invalid digit (`0b12`,
    `0xFG`), or `IdentAfterNumber` (`0xFFθ`) after a valid suffix.

  On any problem the whole run is one `Error` token, as for decimal numbers.
  The `Int` token keeps the digits with their prefix.
- **`int_value(digits)`** reads any base with `u128::from_str_radix`, after
  removing `_`. It is the one reader of literal values: the checker's three
  readers and the IR's two now call it.

### Parsing

The operator loop is unchanged: it is a table of binding powers on a heap
stack, so the five new levels add no recursion. In the new table `||` is 2,
`&&` 4, comparisons 6, `..` 8, `|>` 10, `|` 12, `^` 14, `&` 16, `<< >>` 18,
`+ -` 20, `* / % @ .*` 22, then the prefix operators and `**`. A lexer
`Error` token between operands keeps `ADD`'s power.

### Checking

- **The operands** (`integer_operand`):
  - a `bool` or a float is an error naming the operator, with a hint: `&&`,
    `||` or `!=` for a `bool`, and `**` for `^` on floats;
  - a dtype variable needs `where E: int`;
  - an untyped number is unified with a fresh `int` variable, so `1.5 & 1`
    fails and `x & 0x0F` adapts.
- **The types** (`bitwise`):
  - `& | ^` combine element types as arithmetic does (`combine`, the same
    strictness);
  - a shift keeps its left side's type and accepts any integer count;
  - shapes broadcast as for `+`.
- **Values fold** through `fold_bits` only where the result is the value
  the program will compute:
  - `& | ^` and `>>` always, since they give the same value in every type
    that holds the operands;
  - `<<` only with the width it will have: a known integer type, or `i64`
    inside an untyped constant (which runs as an `i64`), signalled by
    `untyped_init`.

  An untyped `<<` in a body isn't folded: its literal may still become an
  `i4`. A constant whose value from bit operators is an untyped integer
  (kind `int`) stays untyped, as `63` does (decision 40), so `let MASK =
  (1 << 6) - 1;` adapts to a `u32` use.
- **Shift counts known while checking** (a literal, a constant, or their
  arithmetic) are queued with the left side's span. `shift_counts` runs
  after inference, beside the literal-range check, and judges each count
  against the left side's final type, weak meaning `i64`. That is how
  `let x: i4 = 1 << 5;` is caught: the `1` only becomes an `i4` at the
  `let`.
- **`!`** (`not`) is logical on a `bool` and bitwise on an integer, an `int`
  dtype variable, or an untyped number (which becomes an integer). It is an
  error on a float or another dtype variable.

### Running

- **`& | ^`** take `binary`'s integer path (`int_op`). Both operands are in
  range, so the result is too, with no overflow possible.
- **`shift`** takes the left side's type and width (64 for a weak `i64`)
  and checks every count with `efe_check::bits::shift_error`, the
  checker's message.
  - **`<<`** shifts the two's-complement bits as `u128`, keeps the low
    `width` bits, and reads them back as signed or unsigned.
  - **`>>`** is `i128`'s arithmetic shift of the in-range value, which is
    logical for an unsigned one.
- **Bitwise `!`** is `!x` for a signed type and `x ^ (2^w − 1)` for an
  unsigned one.
- **The tape** classifies the five as not differentiable: their results are
  integers.

## 4. Mathematical / Statistical Details

**Two's complement within a width.** An integer type has `w` bits (`i4`: 4;
`u64`: 64). The interpreter holds every value as an `i128` inside its type's
range. The low `w` bits of a value `v`, read in the type, are

```text
raw(v) = v mod 2^w            (the bits, 0 <= raw < 2^w)
read(v) = raw(v)              for an unsigned type
read(v) = raw(v) - 2^w        for a signed type when bit w-1 of raw(v) is 1
read(v) = raw(v)              otherwise
```

- **`& | ^` need no `read`.** A value `x` in a signed type's range is
  `x`'s two's-complement bits sign-extended to 128 bits. The bitwise
  operators act bit by bit on those extensions, and every bit from `w-1` up
  is the same in an operand, so it is the same in the result. The result is
  therefore again a sign extension, of a `w`-bit pattern, and in range. For
  unsigned values all upper bits are 0 on both sides, and stay 0.
- **`!x`** for a signed `x` is `−x − 1`, by the same extension argument.
  For an unsigned `x`, flipping all 128 bits would make it negative, so the
  interpreter flips only the low `w` bits: `x XOR (2^w − 1)`.
- **`x << c`** with `0 <= c < w` is `read(x · 2^c)`. The bits above `w`
  are dropped, which is why `1_i8 << 7` is −128 and `0x80_u8 << 1` is 0.
- **`x >> c`** is `floor(x / 2^c)`. For a signed `x` this is the arithmetic
  shift, copying the sign bit: `−1 >> c` is −1. For an unsigned `x` it is
  the logical shift.
- **The count rule** is `0 <= c <= w − 1`. Rust panics outside it in debug
  builds; Efe always reports it.

**The reference in the tests** computes each operator with Rust's own type
of the same width (`u8`, `i32`, …). It also computes the formulas above
through `read`, and asserts that the two agree. That gives an independent
expected value for the eight Rust types, and one for `i4` that is
cross-checked against the eight.

## 5. Design Decisions

Decisions 107, 116, 117 and 120 (D1–D3, D6) settled the design. The choices
below were made while building; **the owner accepted all 20** (decision
124). Choices 11, 17, 18, 19 and 20 came out of the review before the
commit; 3 differs from Rust (`0x_FF` is an error):

1. **Names.**
   - Tokens are named by spelling: `Amp`, `Pipe`, `Caret`, `LtLt`, `GtGt`
     (MEMORY's convention).
   - The AST and IR operators are named by meaning: `BitAnd`, `BitOr`,
     `BitXor`, `Shl`, `Shr`, since `And` and `Or` are `&&` and `||`.
   - The IR text uses `bitand`, `bitor`, `bitxor`, `shl` and `shr`.
     Bitwise `!` stays `not`; its type says which `not` it is.
2. **The frozen fixture is exempt from the new tokens.** The lexer's sample
   test requires every token kind in `examples/attention.efe`, which must
   not change. The five operators are excluded there and covered by
   `operators.rs`.
3. **An `_` in a radix literal goes only between digits**, as in decimal
   (`1_000`). `0x_FF` is a `MissingRadixDigits` error, while Rust allows
   it. One separator rule for every base.
4. **A float suffix ends a hex literal as an error**, by matching a whole
   suffix that ends the literal (decision 120's D6). `0x1_f3` stays
   `0x1F3`: `f3` isn't a suffix.
5. **A fraction on a radix literal is an error** (`0x1.5`), not `0x1`
   followed by a field. `0x1..4` is still a range, and `0b1.x` a field.
6. **Four new error kinds:** `MissingRadixDigits(base)`,
   `InvalidDigit { base, digit }`, `RadixNotInteger(base)` and
   `UppercaseRadixPrefix(c)`, each with a hint naming the base's digits or
   the conversion (`f32(0x3F)`).
7. **`int_value` lives in the lexer and returns `u128`.** The lexer owns
   the literal grammar. A value past `u128` gives the same errors as its
   decimal spelling (tested).
8. **A radix literal is a value, not a bit pattern.** `0xFF_i8` is out of
   range, as in Rust (decision 77's check, with the text as written). G1
   has no bit-pattern conversion between signed and unsigned types; masks
   and shifts cover instruction encoding (`(x << 56) >> 56` sign-extends).
   A `bits` conversion is a TODO if a backend needs it (done since, as
   `to_bits`: [record](2026-12-23-bits-and-wrapping.md)).
9. **An untyped number under a bit operator becomes an integer** (unified
   with an `int` variable), so `1.5 & 1` is an error at compile time and
   `!5` is −6.
10. **Shift counts are checked after inference,** against the left side's
    final type (`shift_counts`). Checking inside `bitwise` would see an
    unresolved literal. A weak left side counts as `i64`. Only a negative
    count is an error when the type stays unknown.
11. **Constants fold only to the value the program computes** (found in
    review: a first version folded `0x80_u8 << 1` to 256 where the program
    computes 0, so `"abc"[0x80_u8 << 1]` was a false compile error).
    - `& | ^` always fold, and `>>` with a count below 64.
    - `<<` folds with its left side's known width, or as an `i64` in an
      untyped constant, and not otherwise.

    `let K = 1 << 3;` is still a size of 8. `let K: u8 = 0x80 << 1;` has
    no compile-time value.
12. **`!` on a dtype variable needs `where E: int`.** Its hint says so. An
    unbounded `E` was an error before, and still is.
13. **`& | ^` on `bool` tensors are errors** with the `&&`/`||`/`!=` hints,
    since `&&` and `||` are already elementwise on tensors (decision 74).
14. **Runtime messages are the checker's** (`efe_check::bits`), and name a
    weak element type as `{integer}` or `{float}`, as other runtime messages
    do.
15. **The `^` hint shows code built from the operands' text**
    (`write x ** 2.0`), and the checker accepts that code (tested).
16. **The tests' reference is Rust's own types,** with a two's-complement
    reference for `i4` that must agree with Rust on the other eight.
    - Every operator runs on a value set per type: extremes, small values,
      and the `0x55…`/`0xAA…` patterns, all 16 values for `i4`.
    - Every shift count from 0 to the width minus one runs on each value.

17. **A constant built from bit operators stays untyped** (found in review:
    narrowing its literals to `int` made `let MASK = (1 << 6) - 1;` an
    `i64`, so `op & MASK` with a `u32` `op` failed). The untyped kinds are
    now `number`, `int` and `float`.
18. **Untyped code computes an untyped bit operand as an `i64`** (accepted;
    G1c adds a hint to its error, decision 125). With a `u8` `x`:
    - typed code reads `x & !0x0F` as `x & 0xF0`;
    - in untyped code `!0x0F` is the weak `i64` -16, which no `u8` holds,
      so it fails at runtime (as `1 << 7` meeting an `i8` does).

    The README's "untyped code computes what typed code computes" gains
    this exception and the workaround (`!u8(0x0F)`), and a test pins both
    behaviours. Matching typed code would need weak values that remember
    the operations applied to them, which is not proposed.
19. **The parser gives the hints the lexer gave for `|` and `&`:**
    `|x| x + 1` gets "closures are not supported", as `|| x` did, and `&x`
    gets "there are no references: values are passed as they are".
20. **The radix suffix lookahead reads at most 7 chars** (found in review:
    reading the whole run at every `_` was quadratic). A 100,000-separator
    literal lexes in one pass (tested).

**Follow-ups the owner set as G1c's first items** (decisions 125 and 126):

- **A hint for choice 18's error.** The runtime error for an untyped bit
  result that doesn't fit ("can't convert -16 to `u8`") gets the hint to
  write the type (`!u8(0x0F)`). The owner's differential test of 400 random
  expressions found 370 matches, 30 such errors without the hint, and no
  different values; G1c keeps that property as a test.
- **A pre-existing bug, also on `main`:** `fn g(x) { x + 1 }` returns `()`,
  silently dropping the value, while the typed version is a compile error.
  It becomes a runtime error worded like the compile error, and `-> _`
  declares an unknown return type.

**TODOs:**

- a bit-pattern conversion between signed and unsigned types (choice 8);
- `examples/strings.efe`'s packing routine and the README's worked example
  come in G1c, with the rest of the example.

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

All pass: **720 tests** (678 after G1a).

| Crate | Tests | Change |
|-------|------:|--------|
| lexer | 146 | +7: `int_value` (2 unit, 1 doctest), radix literals, a long literal, maximal munch |
| parser | 145 | +10: every new level against its neighbours, the ladder, missing operands and hints, a stack shape |
| resolver | 101 | +1: a stack shape |
| checker | 147 | +13: 2 unit tests of `bits`, 10 in `bits.rs`, a stack shape |
| IR | 39 | unchanged: the `bits` golden runs in `constructs.rs` |
| interpreter | 113 | +11 in `bits.rs` |
| CLI | 29 | unchanged |

The release depth-limit test passes too.

- **Every operator on every integer type** matches Rust's own types:
  - `& | ^` on every pair of the value set (256 pairs for `i4`, up to 121
    for the others);
  - `!` on every value;
  - `<<` and `>>` with every count. `i64` alone is 704 cases.
- **Stack.** The parser runs a 10,000-rung ladder including the bit
  operators down to its depth limit on 1 MiB, the resolver 80 rungs, and
  the checker 127 rungs typed as `i64`. All three pass in debug and release
  builds.
- **The examples' results don't move.** On a G1b release build:
  - MNIST reached 94.95% in 8.6 s (8.9 s on `main` the same day);
  - Tiny Shakespeare gave training 1.9564474 and held-out 2.104634,
    decision 103's figures exactly.

  The first Shakespeare attempt ran beside the test suite and stopped at
  step 2,200 with "memory allocation of 1048576 bytes failed". Run alone,
  it completed; its 384 s is not a speed figure. G1c re-times both examples
  against `main`'s binary, back to back.

  **The cause, measured afterwards.** Shakespeare itself peaks at 45.6 MiB
  (the owner's measurement, on Linux), and the test binaries peak at 258
  MiB committed at most (the interpreter's `errors`; the rest 76 MiB or
  less, each sampled every 20 ms). The suite, already built, added 0.30 GiB
  committed to the whole machine (sampled every 250 ms). Rebuilding first,
  which that run did, added 3.05 GiB, from several `rustc`s at once. That
  is on a machine at 22.5 GiB committed of a 30.6 GiB limit before any
  work. The rebuild, not the tests, ran the machine out of memory.

**CI** (pull request #17) was green on all four jobs: 725 tests on Linux,
Windows and macOS (the 720 above plus `limits.rs` in release), and a Rust
1.85.1 build.

**Not verified:** Shakespeare's speed on this build (see above), and a
stack bisection of the new paths.

## 7. Related Docs

- `docs/implementations/2026-12-17-g1a-ir-contract-and-str.md`: G1a, the
  first PR of the stage.
- `docs/implementations/2026-12-15-lexer-v1.md`: the lexer's number and
  operator rules this extends.
- `docs/implementations/2026-12-16-stage-3b-interpreter.md`: checked
  integer arithmetic (decision 67), the contrast to decision 117.
- `README.md`: "Expressions" (precedence), "Numbers", "Operators: maximal
  munch", the checker's rules, "What running does".
- `memory/MEMORY.md`: decisions 107, 116, 117 and 120.

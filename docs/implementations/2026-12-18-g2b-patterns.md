# Stage G2b: literal, range, constant and or-patterns

- **Date:** 2026-12-18
- **Status:** merged (PR #22, `45df68f`); the 20 choices in section 5 are
  accepted (decision 158)
- **Scope:** the parser (patterns), the resolver (names in patterns,
  or-patterns), the checker (`patterns.rs`: constants, kinds, coverage,
  unreachable alternatives), the IR (folded alternatives, the verifier), the
  interpreter (matching them), `examples/enums.efe`, tests in each, the
  fuzzers, the README and MEMORY.md

## 1. Problem / Motivation

G2a matched enums by variant only. A lexer written in Efe, the first
piece of the self-hosted front end (decision 94), matches bytes by range,
keywords by text, and flags by `bool`; until now it had to write those as
`if` chains that nothing checks for completeness or for dead branches. G2b
completes Stage G2 (decisions 143, 146, 147, 153–157):

- literal patterns (integers, `true`, `false`, texts), half-open integer
  ranges (`0x30..0x3A`, `0x80..`, `..0x30`), constants known while
  compiling (top-level and local, of every kind), and or-patterns;
- integer and `bool` coverage, so a `match` that covers its type needs no
  `_`;
- every arm or alternative that can never match is an error, including a
  `_` after everything is covered (decision 153, found in G2a's review);
- `examples/enums.efe`, a tiny front end (decision 157).

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_parser/src/ast.rs` | `PatternKind::Lit`, `Name`, `Range` and `Or`. |
| `crates/efe_parser/src/parser/exprs.rs` | Alternatives separated by `|`; literals with a folded `-`; names; ranges with at least one bound; hints for `..` alone and `||`. |
| `crates/efe_parser/src/sexpr.rs` | `(range 48 58)`, `(| A B)`, literals and names. |
| `crates/efe_parser/src/error.rs` | An f-string token is named "an f-string", not "invalid input" (choice 17). |
| `crates/efe_resolve/src/resolver.rs`, `error.rs` | Names in patterns and range bounds resolve as values, an unknown one with decision 147's hint; a binding inside an or-pattern is `OrPatternBinding`. |
| `crates/efe_check/src/patterns.rs` (new) | Known values (decision 154), each alternative's kind and range, folded values for the IR, coverage of enums, integers and `bool`s, and unreachable arms and alternatives. |
| `crates/efe_check/src/enums.rs` | G2a's variant-only `match` checking moves to `patterns.rs`; field binding is shared. |
| `crates/efe_check/src/checker.rs`, `lib.rs`, `error.rs` | The known-values table, filled for constants and immutable locals; `CheckOutput::patterns` and `pattern_at`; `NotConstant`. |
| `crates/efe_ir/src/ir.rs` | `ArmPattern::Int`, `Range`, `Bool`, `Str`; `MatchArm::patterns`, a list of alternatives. |
| `crates/efe_ir/src/lower/func.rs`, `print.rs` | Alternatives lowered from the checker's folded values and printed joined by ` | `. |
| `crates/efe_ir/src/verify.rs` | Alternatives of the value's kind, numbers and bounds within its type, binds only on a lone variant, and interval coverage. |
| `crates/efe_interp/src/interp.rs` | Each alternative tested in order; a value of another kind, or a pattern number its type can't hold, is a runtime error in untyped code. |
| `examples/enums.efe` (new) | The tiny front end. |
| `crates/efe_check/tests/patterns.rs` (new) and the `enums.rs` of the parser, resolver and interpreter | Each rule and error; the example's exact output. |
| `crates/efe_ir/tests/programs/patterns.efe`, `.ir` (new), `verify.rs`, `constructs.rs` | The golden IR of folded patterns; four broken-module tests. |
| `crates/efe_interp/tests/moves.rs`, `movefuzz.rs`, `crates/*/tests/fuzz.rs` | The example in the moves on/off test; pattern statements and snippets in the fuzzers. |
| `README.md`, `memory/MEMORY.md` | The rules, the grammar, the IR text, the example, the tests; decisions 152–157. |

## 3. Implementation Approach

**Parsing.** `parse_pattern` reads alternatives separated by `|`; each is
`_`, a variant (as in G2a), a bound (a literal, `-` allowed before a
number, or a name), or a range `[bound] .. [bound]` naming at least one.
Nothing nests, so the parser stays off the recursion path, and a pattern
of 10,000 alternatives is a loop.

**Names.** A name in a pattern (or a range's bound) resolves as a value.
Since a pattern never binds a bare name, one that resolves to nothing is
reported with the hint to write `_` (decision 147). A field bound inside an
or-pattern is an error at the binding, with the hint to write `name: _` or
`..`.

**Known values** (decision 154). `known_value` gives an expression's value
when it is known while compiling: a text (G1c's `known_text`), a `bool`
literal, a name of a known constant or local, or an integer constant
expression through G1e's evaluator. Every top-level constant and every
immutable local records its value there (`note_known`). The evaluator runs
only on a constant expression (`constant_expr`), as G1e runs it: that check
stops at the first operand that isn't one, in a small frame, so a long
chain of variables never reaches the evaluator's recursion (section 6).

**Checking a `match`** (`efe_check::patterns`). The value's type gives a
domain: an enum, integers of a type (or of one known only at run time),
`bool`, `str`, or something only `_` matches; a value of unknown type takes
its first pattern's kind. For each alternative, in order:

1. Its kind must fit the domain, a literal or typed constant must have the
   value's integer type, and a number or bound must fit that type (with the
   messages literals and constants get elsewhere). A float, a non-constant
   name, an empty range are errors. Its value is recorded for the IR.
2. It becomes a set: everything, a variant, an inclusive interval of
   integers, a `bool`, a text.
3. If what came before already covers that set, the alternative can never
   match: an error, whose hint names the one earlier pattern that covers it,
   or says the earlier ones together do, or (for `_`) that every variant,
   every value of the type, or both `bool`s are covered.

At the end, without `_`, the domain must be covered: every variant, the
type's whole integer range (the merged intervals), or both `bool`s; a gap is
named as the pattern that would fill it. A `str`, or an integer of unknown
type, needs `_`.

**IR.** An arm holds a list of alternatives. Literals, ranges and constants
arrive folded from the checker (`CheckOutput::pattern_at`), so the IR has
no constant names in patterns. Only an arm that is one variant binds. The
verifier repeats coverage with intervals and checks every number against
the value's type.

**Running.** The alternatives of each arm are tested in order. Each test
checks the value's kind: in untyped code a value of another kind is the
error typed code gets while compiling, and so is a pattern number the
value's type can't hold. A weak value (an untyped literal passed along) has
no type to hold to and matches by value.

## 4. Mathematical / Statistical Details

**Integer sets.** An alternative matches an inclusive interval `[a, b]`:
`n` gives `[n, n]`; a range `s..e` gives `[s, e − 1]`, a missing start the
type's minimum and a missing end its maximum plus one, so `[s, max]`. A
range with `s ≥ e` is empty. A bound must lie in `[min, max]` itself, so
`0x80..0x100` on a `u8` is an error and `0x80..` is how to reach 255
(decision 146).

**Coverage.** The intervals so far are sorted and merged (`[a, b]` and
`[c, d]` merge when `c ≤ b + 1`). An alternative `[a, b]` is covered when
one merged interval contains it; the type is covered when one merged
interval contains `[min, max]`. The gaps are the integers of `[min, max]`
outside every merged interval, each written as the pattern that fills it.
Checking `n` alternatives costs `O(n² log n)`: 5,000 alternatives check in
0.28 s in a release build.

**Equality of texts** is byte equality, so a text pattern matches exactly
the texts `==` calls equal.

## 5. Design Decisions

The design is decisions 143, 146, 147 and 153–157. These choices were made
while building, and all are accepted after the owner's review on Linux
(decision 158). Two became TODOs: arithmetic over typed known constants
(choice 4), and sorting coverage intervals once (choice 19: 20,000 integer
arms take 4.8 s to check on Linux, the owner's measurement):

1. **A bound is a literal or a name;** `-` may stand only before a number.
   `..` alone is an error (`_` matches everything), and `||` between
   alternatives gets the hint to write `|`.
2. **An unknown name in a pattern** is the resolver's "not defined" error,
   with decision 147's hint: `a pattern never binds a name: write `_` to
   match anything, or name a constant`.
3. **A binding inside an or-pattern** is the resolver's error at each
   binding (`OrPatternBinding`), and the name isn't bound.
4. **Known integers come from constant expressions only** (or a name of a
   known constant), as G1e computes them; a typed local whose value names a
   typed local through arithmetic isn't known. A typed constant must have
   the value's integer type; a weak one only has to fit it.
5. **Both bounds of a range must lie within the type,** and an empty range
   is an error (reported as unreachable).
6. **A suffixed literal must have the value's type** (`5_u16` against a
   `u8` is a mismatch).
7. **A value of unknown type takes its first pattern's kind;** an integer
   of unknown type, or the weak literal of `match 3 { … }`, needs `_`, with
   the hint that its range is known only when the program runs.
8. **Unreachable hints:** "`0x30..0x3A` at 26:9 already matches it" when one
   earlier pattern covers the alternative; "the patterns before it already
   match every value it does" when only several do; for `_`, "every
   variant of `Shape`", "every `u8`", or "`true` and `false`" "is/are
   already covered".
9. **Missing coverage is named as patterns** (`` this `match` doesn't cover
   `..48`, `58..65` and `66..` ``), up to three and a count, as variants
   are.
10. **A float value** may only be matched by `_`; a float pattern is "there
    are no float patterns", with the hint to compare in an `if`.
11. **Two new error kinds:** `NotConstant` (checker) and `OrPatternBinding`
    (resolver).
12. **IR:** `MatchArm::pattern` became `patterns`, a list (an API change of
    `efe_ir`); integers print in decimal, texts escaped as string constants
    are; constant names don't appear.
13. **The verifier's coverage message** is now "covers neither every value
    nor `_`" for enums too (it was "every variant").
14. **Untyped variants:** in G2a a value that wasn't the arms' enum fell
    through to a `_` arm silently; now testing a variant against it is the
    runtime error (`` this `match` matches a `Shape`, not `i64` ``), as typed
    code fails to compile. A `match` whose every pattern is `_` still takes
    anything.
15. **Untyped numbers:** a pattern number the value's type can't hold is a
    runtime error; a weak value matches by value.
16. **No arm matching** is an internal backstop only: coverage, checked twice,
    makes it unreachable.
17. **Parse errors name f-strings** ("found an f-string"); before, any
    misplaced f-string read "found invalid input" (an older gap, since
    G1c, in types as well).
18. **The moves fuzzer's distribution shifts again:** two new statements
    (46, 47) move the nested ones to 48–53.
19. **Coverage cost** is quadratic in an arm's alternatives (section 4).
20. **The example's tokens carry no offsets,** so a parse error names the
    token, not where it is; a byte or word error gives its offset.

**Alternatives not taken.** Lowering literal arms to `if` chains (decision
156 chose folded headers). Binding names in or-patterns when every
alternative binds the same ones (decision 143: not in G2). Treating a range
end of `max + 1` as "to the end" (decision 146 chose open-ended ranges).

## 6. Verification

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release -p efe_interp --test limits
cargo doc --workspace --no-deps
```

All pass on Windows 11 with rustc 1.95.0: **857 tests** (838 at G2a). The
release depth-limit and stack tests pass.

| Crate | Tests | Change from G2a |
|-------|------:|--------|
| lexer | 152 | unchanged |
| parser | 161 | +2: the new patterns, and their errors |
| resolver | 110 | +2: names in patterns, or-patterns binding none |
| checker | 185 | +8: `patterns.rs` |
| IR | 52 | +4: the verifier's new rules; the `patterns` golden inside the constructs test |
| interpreter | 168 | +3: patterns in order, untyped run-time checks, the example's output |
| CLI | 29 | unchanged |

**The fuzzers.** The parser, resolver and checker fuzz pools gained
pattern snippets and pass; the moves fuzzer, with literal, range, constant
and or-pattern statements, ran 400 programs by default and 20,000 in
release, every one lowering and printing the same with moves on and off.

**A stack regression caught, and an older gap found.** The first version
of `note_known` ran G1e's evaluator on every immutable `let`, and the
checker's stack test with a 760-term chain of variables inside 250 nested
`if`s overflowed 1 MiB in a debug build (833 KiB once fixed, by evaluating
only constant expressions, as G1e does). Measuring that, I found an older
gap, present on `main` as on G2b: a 760-term chain of *literals* in an
adaptive local inside 250 nested `if`s needs 1,730 KiB in a debug build,
because `constant_expr` and the evaluator (G1d, G1e) recurse down the
chain. No test covered that shape; it is not fixed here (section 7).

**Timing and results.** Release builds against `main` (`79036d5`, G2a
merged), each binary launched once first. Both examples give `main`'s
results exactly: MNIST 94.95%, and Tiny Shakespeare's output byte-identical
(losses 1.9564474 and 2.104634).

| Program | `main` | G2b |
|---------|-------:|----:|
| `mnist_mlp.efe`, median of 6 alternating | 7.60 s | 7.47 s |
| quick mode (300 steps), CPU median of 6 alternating | 28.51 s | 27.07 s |
| `tiny_transformer.efe`, G2b first | 263.2 s | 222.9 s |

G2b touches no path these programs run (it changes only how a `match`
tests its arms), and this time `main` was the slower: the series went the
other way from G2a's, where G2a looked 1–2% slower. Both fit the run-to-run
spread on this machine, so neither difference is G2a's or G2b's.

**Not verified here:** the Rust 1.85 build, and Linux and macOS (CI only).

## 7. Related Docs

- `docs/implementations/2026-12-18-g2a-enums-and-match.md`: the variant
  patterns, the `match` op and the stack measurements this builds on.
- `memory/MEMORY.md`: decisions 143, 146, 147 and 152–157; the older
  constant-chain stack gap, as a TODO.
- `README.md`: "Type and shape checking" (enums and `match`), "Grammar",
  "The IR", "What running does", "A tiny front end", "Testing".

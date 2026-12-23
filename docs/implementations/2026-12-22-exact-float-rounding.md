# Exact float rounding

- **Date:** 2026-12-22
- **Status:** implemented and merged
  ([#36](https://github.com/mertefesensoy/efe/pull/36), `70ba538`)
- **Scope:** `crates/efe_check` (the routine, the range check),
  `crates/efe_interp` (literals, `parse_<type>`, tests of linear time)

## 1. Problem / Motivation

A typed `f16`, `bf16`, `f8e4m3` or `f8e5m2` constant is rounded twice, from
its decimal to `f64` and then to its type, while `docs/ir/efe-ir-1.md` says
once (decisions 246 and 247). On `b6650ec`:

| Program | Prints | Rounded once |
|---|---|---|
| `let x: bf16 = 1.003906250000000000000000000001;` | `1.0` | 1.0078125 |
| `parse_bf16("1.003906250000000000000000000001")` | `1.0` | 1.0078125 |
| `let x: f16 = 65519.99999999999999999999999;` | "beyond the finite range of `f16`" | 65504 |

This is PR 4a of [the pre-freeze plan](../self-hosting/pre-freeze.md). It
changes no IR text.

Two tests also failed on a busy machine while PR 4 was being checked, because
they compare wall times: `every_shape_takes_linear_time` and
`a_weak_list_converts_once_for_a_loop_of_calls`.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_check/src/decimal.rs` | New: the routine. |
| `crates/efe_check/src/checker.rs` | The range check of literals uses it. |
| `crates/efe_interp/src/interp.rs`, `parse.rs` | Literals and `parse_<type>` use it, through one function that builds the scalar without a heap allocation. |
| `crates/efe_check/tests/check.rs`, `crates/efe_interp/tests/programs.rs` | Literals beside the overflow midpoints, and literals against parsed text. |
| `docs/ir/efe-ir-1.md` | The known deviation is gone. No IR text changes. |
| `crates/efe_interp/tests/allocations.rs` | New: the tests that count allocated bytes, with the second test allocator (decision 259). |
| `crates/efe_interp/src/work.rs` | New: a counter of comparisons, compiled into unit tests only, and the tests that use it (decision 260). |
| `crates/efe_interp/src/carried.rs`, `interp.rs`, `interp/checks.rs` | Call the counter, which is empty outside unit tests. |
| `crates/efe_interp/tests/{moves,strings,lists,carried,maps,members}.rs` | Their tests of linear time moved to those two files; `common/shapes.rs` holds the shapes `moves.rs` and `allocations.rs` share. |

## 3. Implementation Approach

The routine lives in `efe_check`, as the text-offset rules shared by the
checker and the interpreter do (`efe_check::text`), so the frozen lexer stays
as it is.

1. **Tests of linear time,** as a commit of its own.
2. **The routine,** with its own tests.
3. **Its users:** the checker's range check, the interpreter's literals and
   `parse_<type>`. The checker's midpoint table stays for decision 137, which
   converts an `f64` value.
4. **Measurements,** then the documents.

## 4. Mathematical / Statistical Details

A format has `m` mantissa bits and bias `b`. Its smallest normal exponent is
`1 - b`. The text is a sign and an exact value `D × 10^q`, with `D` an
integer.

1. **Digits.** Leading zeros are skipped and trailing zeros dropped. Every
   value the format holds, and every midpoint between two of them, is a
   multiple of `2^-(b + m)`, or an integer below `2^(b + 2)`. So its
   significant digits are at most `L = 7(b + m)/10 + (m + 2)/3 + 2` or
   `(b + 2)/3 + 2`, whichever is larger: 772 for `f64`, which needs 768, 115
   for `f32`, 98, 23, 14 and 10 for `bf16`, `f16`, `f8e5m2` and `f8e4m3`. `L` digits are kept. If a later one
   is nonzero, the value lies strictly between two neighbours of `L` digits
   with no midpoint between them, so one sticky flag says all that rounding
   needs.
2. **Exponent.** With `p` the place of the first digit, the value is in
   `[10^(p-1), 10^p)`. Since `10 > 2^3`, it overflows when
   `3(p - 1) >= b + 2`, and for `p <= 0` it is below half the smallest
   subnormal when `3p <= -(b + m)`. The plan said `b + 1`, which is wrong for
   `f8e4m3`: its largest exponent is `b + 1`, not `b`. Neither needs a big integer, and what is
   left has a bounded exponent.
3. **Quotient.** The first 64 bits `X` of the value, the exponent `e` of its
   first bit, and whether anything nonzero follows. On the short path, `D`
   has at most 19 digits and `|q| <= 19`, so `D × 10^q` or
   `(D << s) / 10^-q` fits in 128 bits. Otherwise a long division in big
   integers gives the same 64 bits.
4. **Rounding.** The format keeps `m + 1` bits, fewer for a subnormal. The
   dropped bits and the sticky flag are compared with one half: above rounds
   up, below down, exactly half to the even code. The code is
   `((max(e, 1 - b) + b - 1) << m) + kept`, where a carry raises the
   exponent by itself. A code past the largest finite one overflows.

## 5. Design Decisions

The owner's answers of 22 December 2026, as numbered in `memory/MEMORY.md`:

257. **`parse_<type>` rounds once too, and its work is bounded.** `parse_f16`,
     `parse_bf16`, `parse_f8e4m3` and `parse_f8e5m2` use the routine of
     decision 246, so text and literals read the same. Because they read
     outside text:
     - overflow and underflow are decided from the decimal exponent before
       any big integer is built, and the exponent saturates while it is read;
     - only as many significant digits are kept as the type can need, plus a
       sticky flag for any nonzero digit after them. Leading and trailing
       zeros don't defeat this.
     - Tests: `1e1000000000`, `1e-1000000000`, `0e1000000000`, a million
       digits, `0.` with a million zeros and a digit, a halfway case decided
       only by its last, very distant digit, and negative zero.
258. **One integer-only routine with a short path.** When the digits and the
     power of ten fit, the routine divides in 128-bit integers, otherwise in
     big integers. Both end in the same rounding step. Tests force both paths
     on the same inputs, the exact boundary where the short path stops
     included, and compare `f32` and `f64` with Rust's parse on random inputs
     from a recorded seed. Loop and training costs are reported before and
     after. If a common literal such as `0.1` or `1e-5` gets clearly slower,
     the owner hears of it before the push.
259. **Tests of linear time count allocated bytes, not seconds.** Decision
     208's exception grows by one test binary with its own counting
     allocator. It counts per thread, because tests in one binary run in
     parallel, and counts `realloc` as well as `alloc`. Library crates keep
     `#![forbid(unsafe_code)]`.
260. **A test that guards against scanning counts comparisons.** A scan
     allocates nothing, so allocated bytes can't see it. The loop test in
     `members.rs` counts the type comparisons the check makes, through a
     counter that isn't public, and so does any other test of this kind.
     - Every converted test is shown to fail with the quadratic behaviour
       it was written for put back; for `members.rs` that is an item scan.
     - The string, list and map tests of the same pattern change in the same
       commit. The map-insert overhead test and the lexer's 5-second limit
       measure something else and keep their clocks.

## 6. Verification

### Tests of linear time (decisions 259 and 260)

Each program runs with `n` and `4n` steps. A linear one does about 4 times the
work, a quadratic one about 16.

**Allocated bytes,** `tests/allocations.rs`. Every linear program stays at or
below 4.00 times, and the bound is 4.5. The counts are the same in debug and
release and from run to run, which is what allows a bound that close. The
first bound tried, 6, would have let one shape through: copying one of 100
lists per step gives only 4.94 times at these sizes.

**Comparisons,** `src/work.rs`: 3.99 to 4.00 times, with a bound of 5. Each of
its programs may copy at most once. Two tests guard against scanning: the loop
test of `members.rs`, and the typed push of `carried.rs`, which already
asserted zero copies and wasn't on the list the owner was shown.

Each was run with the behaviour it guards against put back into the
interpreter:

| Put back | Fails | Growth |
|---|---|---|
| Every append copies (moves off) | `every_shape_takes_linear_time`, `appends_take_linear_time`, `reverse_…`, `concat_…` | 16.0 |
| A loop copies its list at each step | `contains_…`, `pushing_what_a_loop_walks_…` | 16.0 |
| A weak list is converted at each call | `a_weak_list_converts_once_for_a_loop_of_calls` | 16.0 |
| A weak map is converted at each call | `a_weak_map_converts_once_for_a_loop_of_calls` | 16.0 |
| `struct.new` and `field_set` walk the items | The three tests of building and writing members | 15.3 to 15.7 |
| A typed `push` walks the items | `a_typed_push_costs_the_same_at_any_length` | 15.8 |

`without_moves_the_growing_shapes_are_quadratic` keeps the first row as a
test: each shape whose value grows must pass the bound with moves off.

**Limits.**

- The counting shapes (`c[w] = c[w] + 1`) and the tensor keep one size, so
  copying them costs the same at each step and never was quadratic. The old
  test couldn't fail on them either. `moves.rs` counts their copies.
- Allocated bytes don't show a scan, and the comparison counter shows one only
  if it goes through `of_value`, `add`, `fit` or `conform`.
- `typed_inserts_cost_what_inserts_cost`, the lexer's 5-second limit and the
  move analysis's 10-second limit still use a clock.

### The routine (decisions 246, 257 and 258)

- **Narrow types.** `every_value_and_midpoint_of_the_narrow_types` takes every
  finite value of `bf16`, `f16`, `f8e5m2` and `f8e4m3` and every midpoint
  above one: at it, just below and just above, and its negative.
- **Edges.** The largest finite value, the midpoint above it and a hair on
  either side, and half the smallest subnormal, for all six types. Those of
  `f32` and `f64` are compared with Rust's parse too.
- **Both paths.** Every test runs both on inputs the short path takes and
  compares all 64 bits, the exponent and the sticky flag.
  `the_short_path_stops_where_64_bits_do` walks 1 to 22 digits and powers of
  -24 to 24, asserts that the short path ends at exactly 19 of each, and
  compares with Rust.
- **Against Rust's parse,** `f32` and `f64`: 20,000 random decimals in each
  test run (seed 246), and 3,000,000 once (seed 3451056362, 609,205 of them on
  both paths). They are random digits up to 800 long, shortest texts of random
  values, and midpoints with a hair on either side.
  `EFE_DECIMALS=n EFE_DECIMALS_SEED=s cargo test --release -p efe_check --lib decimal -- --nocapture`
- **Outside text.** `outside_text_has_bounded_work` and
  `a_distant_digit_decides_a_tie` have the owner's cases for all six types,
  and assert how many digits are kept.
- **Mutations.** Nine were tried, and each fails a test: digits past the limit
  forgotten, ties up, ties without the sticky flag, the short path's
  remainder ignored, the short path one power off, overflow and underflow
  decided too early, too few digits kept, and an exponent that doesn't
  saturate.

**Behaviour changes.** Literals of `f16`, `bf16`, `f8e4m3` and `f8e5m2`, and
`parse_<type>` for those and `f32`, within a hair of a midpoint:

- A narrow value just past a midpoint no longer ties to even.
- Near the overflow point, what is accepted changes. "Just" is less than half
  a unit in the last place of the `f64` there. On `b6650ec` and here:

  | Type | Overflow point | Just below it | At it | Just above it |
  |---|---|---|---|---|
  | `f16` | 65520 | Refused, now 65504 | Refused | Refused |
  | `f8e5m2` | 61440 | Refused, now 57344 | Refused | Refused |
  | `bf16` | 339617752923046005526922703901628039168 | Refused, now the largest finite value | Refused | Refused |
  | `f8e4m3` | 464 | 448 | 448 (a tie) | 448, now refused |
  | `f32`, `parse_f32` only | 340282356779733661637539395458142568448 | Refused, now the largest finite value | Refused | Refused |

  `f32` literals have been exact since decision 247. `f64` doesn't change.

An adapted `{float}` constant still goes through `f64`, by design (decision
247).

### Cost (decision 258)

Windows 11, rustc 1.95.0, `b6650ec` against `c52d940`, both built in one
directory. CPU time on one core, five A-B-B-A blocks, 8,000,000 steps for the
literals and 2,000,000 for `parse_<type>`. The clock ticks every 15.6 ms,
which is 2 ns per literal step and 8 ns per parse. Other apps were open.

```text
case                         before ms  after ms  ns/step before   after
control: no constant               414       398               0       0
f32 0.1                            820       742              51      43
f32 1e-5                           844       734              54      42
f32 1.0                            656       578              30      22
f32 0.00390625                    1172      1383              95     123
bf16 0.1                          1922      1172             188      97
bf16 1e-5                          961       602              68      25
bf16 1.0                           906       547              62      19
bf16 0.00390625                    906       672              62      34
f64 0.1                            742       609              41      26
f64 1e-5                           734       562              40      21
f64 1.0                            734       562              40      21
f64 0.00390625                     773       719              45      40
f32 1e-30 (long path)              672      3516              32     390
f64 1e-30 (long path)              781      3586              46     398
parse_f64 0.12345678901234567       477       500             187     200
parse_f64 1.2345e-3                461       438             179     169
parse_f64 1.2345678901234567e-10       500      1250             198     575
parse_f64 3.4028235e38             469      1328             183     614
parse_f32 0.1                      453       414             175     157
parse_bf16 0.1                     492       406             194     153
```

- **Common literals** cost the same or less. In that run `f32 0.00390625`
  looked slower, so it was repeated beside its neighbours, comparing the best
  of ten runs: 35 ns before and 39 after, with `0.1` at 33 and 29, and `3e-4`
  at 33 and 25.
- **The long path is slower than Rust's parse was:** about 400 ns against 30
  to 50 for a literal such as `1e-30`, and about 600 ns against 200 for
  `parse_f64` of a text such as `1.2345678901234567e-10`. A decimal takes it
  when it has more than 19 digits, or when its last digit's place is beyond
  10^19 or 10^-19.
- **Training.** The tiny transformer's quick run takes 33.711 s before and
  33.031 s after (medians of 10; by block 0.923, 1.016, 1.020, 0.971 and
  0.961). The blocks differ more than the medians do, so this shows no
  slowdown and no speedup. The output is byte-identical.

### Final checks

Windows 11, rustc 1.95.0, on `54d77ba`:

| Check | Result |
|---|---|
| `cargo fmt --all --check`, `clippy --workspace --all-targets -D warnings` | Clean |
| `rustdoc -D warnings` | Failed on two links to private items in `decimal.rs`. The next commit fixes them, in comments only, and fmt, clippy and rustdoc are clean there. |
| `cargo test --workspace` | 1,085 passed; `footprint` is ignored in debug by design |
| `cargo test --workspace --release` | 1,086 passed |
| `footprint` | Cons: 64,000,000 live and 64,000,261 peak bytes. Ints: 8,388,688 live and 8,388,948 peak. |
| Movefuzz, 100,000 programs, seed 3277039362 | All the same with moves on and off. 23,131 write at a loop variable's key; a write ran at a match binding's item in 6,580 and at the binding itself in 6,225. |
| Boundaryfuzz, 200,000 programs, seed 2197945491 | 121,266 fit and ran the same; 78,734 failed on the boundary's line in both forms |

CI's four jobs (Linux, Windows, macOS and Rust 1.85) passed on `f3d7026`.

The edges of `f64` and `parse_f32`'s case above were added after that run, as
tests only. They pass, with fmt, clippy, rustdoc and the tests of `efe_check`
and `efe_interp`.

### Linux review

By the owner, on `f3d7026`, with rustc 1.97.0. It found nothing to fix.

| Check | Result |
|---|---|
| Release tests | 1,085 passed. Windows has one more, a Windows-only test in `crates/efe_cli/tests/file_io.rs`. |
| Movefuzz, 40,000 programs, seed 551203 | Passed |
| Boundaryfuzz, 60,000 programs, seed 662204 | Passed |
| An independent check in Python with exact fractions, over `f16`, `bf16`, `f8e5m2`, `f8e4m3` and `f32`, mostly at and beside midpoints | 60,000 texts and 52,009 literals, none wrong; 450 values too large, all rejected. It didn't cover `f64`. |
| Instructions in a 3-step training run | 39,619,987,795, against 39,621,029,015 on `3c8d3f7`: 1,041,220 fewer |

### TODOs

- **For the speed stage: a faster exact path for 16 to 19 digits with small
  exponents.** Decimals such as `1.2345678901234567e-10` are common in data
  files. Their last digit's place is beyond 10^-19, so they take the
  big-integer path, and `parse_f64` costs about 600 ns where Rust's parse took
  200. The faster path has to stay integer-only and fall back to big integers
  whenever it can't be sure of the rounding. Not for this PR.

## 7. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md)
- [The `efe-ir 1` specification](../ir/efe-ir-1.md), section 10
- [IR freeze candidate](2026-12-21-ir-freeze-candidate.md)

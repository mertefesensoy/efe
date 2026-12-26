# The native backend, increment 2, step 1: whole numbers

- **Date:** 2026-12-26
- **Status:** planned
- **Scope:** `compiler/backend/`, `runtime/`, `crates/efe_cli/tests/backend*`, `docs/self-hosting/backend.md` (section 12, two places, and `**` in section 10)

## 1. Problem / Motivation

Increment 1 compiles `i64`, `u64`, `u8` and `bool`. A program with any other whole number is refused, and so are bit operations,
shifts, `**`, `abs`, `wrapping_…` and the bits of a number. This is the first of the six steps of increment 2
([What increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)).

**New:** the types `i4` `i8` `i16` `i32` `u16` `u32`; conversions between the nine whole types and `bool`, both ways; `&` `|` `^` `<<`
`>>` `**`; `abs`, `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `to_bits`, `i8_from_bits` to `i64_from_bits`. An untyped constant may
stand in a conversion, `i32(300)`, and as a shift count, `x << 3`.

**Still refused, with its place:** every other use of an untyped number (step 3), `match` and `for` (step 2), floats (steps 4 and 5), and an op with two
sides of different types, which only hand-written IR has.

## 2. What Changed

| File | Change |
|------|--------|
| `compiler/backend/number.efe` | New. What the files below share: the code of an op with its checks, a table of the types, whether a word fits a type, and the low bits of a word as a number of a type |
| `compiler/backend/scalar.efe` | Arithmetic for every width, bit operations, shifts, `abs`, `wrapping_…` |
| `compiler/backend/convert.efe` | New. Conversions, `to_bits` and `from_bits` |
| `compiler/backend/facts.efe` | The new ops and types, beside those of increment 1; two sides of one type; where an untyped constant may stand |
| `compiler/backend/body.efe` | The built-ins, `**` as a call, `print` by sign |
| `compiler/backend/calls.efe` | The new functions of the runtime |
| `runtime/fail.efe` | All ten type names, the three hints, shifts and powers |
| `runtime/power.efe`, `runtime/wide.efe` | `**`, and a power of two words |
| `crates/efe_cli/tests/backend*` | The tests of section 6 |
| `docs/self-hosting/backend.md` | The names of the runtime's functions, and `**` by steps |

## 3. Implementation Approach

**A number is a whole word:** a signed one with its sign in all 64 bits, an unsigned one with zeros above it. Every op may rely on that and leaves it so.

**First the exact result, then the range.** For a type of at most 32 bits, one word holds the exact result of each op. Only a product of two `u32`
needs the word without a sign. The checks:

| Type | A word fits if |
|---|---|
| `i8` `i16` `i32` | `movsx` or `movsxd` of its low part gives the same word |
| `u8` `u16` | it isn't above the largest value, compared without a sign |
| `u32` | `mov ecx, eax` gives the same word |
| `i4` | it is -8 to 7, two comparisons |

**Four places where the obvious code is wrong.** Each has a test and a planted fault:

1. **From `u64` into a signed type.** 18446744071562067968 has the bits of -2147483648, so the check with `movsxd` lets it through. A number of an
   unsigned type is compared with the largest value of the target instead, without a sign.
2. **`!` on `u32`.** `xor rax, 4294967295` doesn't exist. So it is `not`, and then `mov eax, eax`.
3. **`<<`** drops the bits that it pushes out, and the rest is read as the type: `1_i8 << 7` is -128. For `i4` that is `shl` and `sar` by 60.
4. **`-128_i8 / -1`.** In 64 bits `idiv` doesn't trap, and gives 128. The range check finds it.

**An untyped constant in a conversion** is checked while compiling. If its value is in the target type, the result is a constant like any other, and `bool` gives 0 or 1.
If not, the code at that place jumps straight to the report. The program is compiled all the same, so `i8(300)` gives its error when the running program gets there, after all that
it printed before, and nothing if it never does. **An untyped shift count** is an `i64` if it is below 0, and else a `u64`, and goes through the check of any other count.
A constant whose uses aren't all of these two kinds is refused at its own place, as before.

**`**`** is a function of the runtime. A negative exponent is an error, also for a base of 1. The bases 0, 1 and -1 are answered at once. For all others the size
is multiplied step by step in one word. If the result doesn't fit, `rt.fail.power` computes it again in two words, up to 2^127, for the message.

**The runtime's new functions:** `rt.fail.small_u64(op, v, code)`; `rt.fail.shift_i64` and `shift_u64(count, code)`; `rt.power.signed` and `unsigned(a, b, code)`,
which report their own errors.

**Order of work:**

1. `number.efe` and `convert.efe`, the types, increment 1's ops for them, untyped constants in conversions, and two sides of one type.
2. Bit operations, shifts, `abs`, `wrapping_…`, the bits of a number, untyped shift counts.
3. `power.efe` and `**`, and the corrections to `backend.md`.
4. Planted faults, the times, and this record.

## 4. Mathematical / Statistical Details

**Why one word is enough.** For types of at most 32 bits, a size is at most 2^32 - 1. A sum is below 2^33. A product of two `i32` is at most 2^62, and one of
two `u32` at most (2^32 - 1)^2, which is below 2^64 but can be above 2^63.

**The steps of a power.** For a base of size 2 or more, 2^127 is passed after at most 127 steps, so the loop ends whatever the exponent is. The interpreter
computes in 128 bits with a sign. So -2^127 is the last number that it shows, and from +2^127 on it shows the two operands.

**The hint** of an overflow goes by the type T and the exact number N, as in `backend.md`: T has less than 64 bits and `i64` holds N; else `i64` or `u64` holds
N; else none does.

## 5. Design Decisions

- **backend-31. One more file than planned, `number.efe`: a departure from the plan.** `scalar.efe` needs the low bits of a word after `<<`, `convert.efe` needs them for `from_bits`, and both make
  code with checks. Two files that import each other don't exist in Efe. *The other choice* was one file for everything, too long to check by reading.
- **backend-32. An untyped constant in a conversion is checked while compiling** (the owner), and only the error is left to the program. The digits are compared with the limits of the type in
  `number.efe`, which the checks in the program use too. *The first version* (dd5933a) left the whole check to the program. The count of a shift still does that. The checker
  refuses most constant counts that are out of range, but lets pass one above every `i64`, and -2^63 (run): `x << 9223372036854775808` stops when it runs.
- **backend-33. An untyped constant is refused where it stands,** and not where it is used, so the messages of increment 1 stay.
- **backend-34. The list of increment 1 stays by itself in `facts.efe`,** because the generator of random programs is compared with it.
- **backend-35. A power in one word first,** and in two only for an error. The design squares. Steps are easier to check, and there are at most 127.

## 6. Verification

Planned, for each part:

- **Every op and type at its edges,** natively against the interpreter, with Rust's 128 bits saying what fits: 0, 1, both limits and the numbers beside them. What fits runs in
  one program, and each error in a run of its own. For `i4`, every pair.
- **Conversions** from each of the ten types to each, at the edges of both.
- **Untyped constants:** in a branch that runs, in one that doesn't, in a function that is never called, and behind a `print`, whose output comes first; for each type
  both limits and one beyond, 2^63 - 1, 2^63, 2^64 - 1, and `bool(300)`.
- **Shifts** by -1, 0, width - 1, width and the largest `u64`, with counts of every type.
- **Powers** on both sides of 2^63, 2^64 and 2^127, with exponents 0, -1, 127, 128, 2^32 and the largest of the type. `runtime/power.efe` also runs in the interpreter, on every system,
  against `i128`.
- **`powers_past_128_bits`** compares the hint of such a power for types of less than 64 bits. **It fails** until the interpreter is corrected.
- The goldens of new forms, and the scan on every text. No golden of increment 1 changes.
- **Refused:** what the later steps bring, and two sides of different types.
- **Planted faults,** one at a time: `sar` and `shr` exchanged, a wrong width, each range check left out, a check with a sign on a `u64`, the sign of a `u32` product, `!` without its
  second line, a count without its check, a wrong hint.
- `cargo test` on Windows may take a minute longer at most. What is above that goes into the step for the large tests.

## 7. Related Docs

- [The backend's design](../self-hosting/backend.md), above all sections 4, 10 and 12
- The records of [increment 1](2026-12-24-backend-increment-1.md) and of [the rules for increment 2](2026-12-26-increment-2-rules.md)

# The rules that the backend's increment 2 needs

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/increment-2-rules`, from `main` at `3128113`, with `ace6ebe` merged in.
  Documents only.
- **Scope:** `docs/self-hosting/backend.md`, `docs/self-hosting/compiler.md`, `memory/MEMORY.md`, and this
  record. No code, no test, no golden and no sentence of `efe-ir-1.md` changes. Decisions 348 to 351.

## 1. Problem / Motivation

Increment 2 of the native backend brings the other scalars, ranges, `match`, globals and weak
numbers. Its design was checked against `main` before anyone writes code for it. That found three
things:

- **Rules that the text didn't have,** such as what opens a block, in which order a loop reports its
  errors, or how a float prints. The backend is compared with the interpreter byte for byte, so each
  has to be the interpreter's.
- **Two gaps in the order of the pull requests.** Nothing brought the 22 SSE instructions that the
  assembler merges without. And `**` on floats couldn't be compared at all: the interpreter takes it
  from the system's C library, which rounds `4117.0_f32 ** 2.0` differently on Windows than the
  project's own function. On Linux the interpreter prints 16949688.0 for it, as the outside reviewer
  saw, and on Windows 16949690.0. So its output already differs between systems, and row 16 of the
  order ends that.
- **No split.** Increment 2 is too large for one review.

Decision 313, on large weak integers, was worked in already. Its table was run again and needs no
change.

## 2. What Changed

| File | Change |
|---|---|
| `docs/self-hosting/backend.md` | Sections 4, 7, 9, 10, 11 and 12 get the rules W1 to W11 of section 3 below. Section 12 gets "What increment 2 needs": the six steps, the functions that generated code calls, and the hints of an overflow. Section 14 names decisions 348 to 351, and its list for reviewers has the block limit of section 9 instead of the old one |
| `docs/self-hosting/compiler.md` | The order: row 8 is now the SSE instructions, 9 to 14 the six steps, 15 the math functions, and 16 the interpreter's switch to them, with what happens to expected results |
| `memory/MEMORY.md` | Decisions 348 to 351, and the next free number |
| `docs/implementations/2026-12-26-increment-2-rules.md` | This record |

## 3. Implementation Approach

Each rule that decides behaviour stands here with small programs and what `efe run main.efe` prints
for them, with the release build of `main` at `3128113` on Windows. **How to read an output:** first
stdout, in full. If the program stops, three parts of the report on stderr follow: its first line,
its place, and its hint if it has one. The source line and the notes are left out. A program that
stops ends with status 3, one that the checker refuses with 1, and the others with 0.

| Rule | In `backend.md` | Its programs |
|---|---|---|
| W1 | The status, and section 14 | None: it says which `main` the text fits |
| W2 | Section 7, "Where a range is" | [Below](#w2-where-a-range-is) |
| W3 | Section 7, "Loops over a range" | [Below](#w3-the-order-of-a-loops-errors) |
| W4 | Section 9, "Limits" | [Below](#w4-what-opens-a-block) |
| W5 | Section 4, "Codes" | [Below](#w5-marks-in-typed-code) |
| W6 | Section 10, "Floats" | [Below](#w6-how-a-number-prints) |
| W7 | Section 11, "What is written in what" | [Below](#w7-the-digits-of-a-float-and-its-remainder) |
| W8 | Section 10, "Floats" | [Below](#w8-a-float-that-becomes-an-integer) |
| W9 | Section 12, "What increment 2 needs" | [Below](#w9-the-other-errors) |
| W10 | Section 12, the two tables of increments | None: it says when a form comes |
| W11 | Section 11, "Constants of the runtime" | None: a rule for increment 8 |

### W2: where a range is

> A range has no object if only a `for`, a `print` or a slice of the same function reads it,
> directly and not through a variable that can change.

Increment 2 compiles this:

```efe
fn main() {
    for i in 0..2 { print(i); }
    let r = 0..2;
    for i in r { print(i); }
    print(r);
}
```

```text
0
1
0
1
0..2
```

> One in a variable that can change (`let mut`), one that an `if` or a `match` gives, and a global:
> increment 3.

```efe
let R = 0..3;
fn f(c: bool) {
    let mut z = 0..2;
    print(z);
    z = 3..4;
    let q = if c { 1..3 } else { 2..4 };
    let m = match c { true => 5..6, false => 7..8 };
    print(z, q, m, R);
}
fn main() { f(true); }
```

```text
0..2
3..4 1..3 5..6 0..3
```

> One that a generic function takes or gives back, and one in a field or a list: increment 4.

```efe
struct S[type T] { r: T; }
fn id[type T](x: T) -> T { x }
fn main() {
    for i in id(0..2) { print(i); }
    let s = S(r: 1..4);
    print(s.r, push([], 0..2));
}
```

```text
0
1
1..4 [0..2]
```

> One that an untyped function takes or gives back: increment 7.

```efe
fn f(r) -> _ { r }
fn main() {
    for i in f(0..2) { print(i); }
}
```

```text
0
1
```

> A range can't be named in a signature.

```efe
fn f(r: range) { print(r); }
fn main() { f(0..2); }
```

```text
error: type `range` is not defined
--> main.efe:1:9
```

> A fixed object in the frame for each `range` op wouldn't be safe.

With one object for `i..9`, `b` would change with `a`:

```efe
fn main() {
    let mut a = 0..1;
    let mut b = 0..1;
    for i in 0..3 { b = a; a = i..9; print(a, b); }
}
```

```text
0..9 0..1
1..9 0..9
2..9 1..9
```

### W3: the order of a loop's errors

> First a missing end. Each error stands at the `for`.

The start doesn't fit an `i64` either, and isn't reported:

```efe
fn main() {
    let r = 18446744073709551600_u64..;
    for i in r { print(i); }
}
```

```text
runtime error: a `for` loop needs a range with an end
--> main.efe:3:5
```

> Then, if there is at least one number, the first one and then the last one must fit.

Here neither fits, and the first is reported:

```efe
fn main() {
    let r = 18446744073709551600_u64..18446744073709551615_u64;
    for i in r { print(i); }
}
```

```text
runtime error: this range starts at 18446744073709551600, which the loop's variable can't hold: it is of type `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:3:5
```

Here only the last doesn't fit, and the loop takes no step before that:

```efe
fn main() {
    let r = 0_u64..18446744073709551615_u64;
    for i in r { print(i); }
}
```

```text
runtime error: this range goes to 18446744073709551614, which the loop's variable can't hold: it is of type `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:3:5
```

Without a number there is no error:

```efe
fn main() {
    let r = 18446744073709551615_u64..18446744073709551600_u64;
    for i in r { print(i); }
    print("no step");
}
```

```text
no step
```

### W4: what opens a block

> An `if` without an `else` opens one either way. So does the condition of a `while` that is false
> at once, and `&&` or `||` whose left side already decides. A `for` compares before its first step
> only, after the checks of its range. A plain block `{ … }` opens none.

This program has exactly 5,000 blocks open at `STATEMENTS`: 4 in `main`, 5 in each of 998 calls of
`f`, 1 for the last `else`, and 5 in `base`. Put each line of the table in its place:

```efe
// The frame: replace STATEMENTS
fn base() {
    if true { if true { if true { if true { if true { STATEMENTS } } } } }
}
fn f(n: i64) {
    if n > 0 { if true { if true { if true { if true { f(n - 1); } } } } } else { base(); }
}
fn main() { if true { if true { if true { if true { f(998); } } } } }
```

| `STATEMENTS` | Result |
|---|---|
| `print("in");` | Runs |
| `let c = 1_i64 > 2; if c { print("x"); }` | Stops |
| `let c = 1_i64 > 2; while c { print("x"); }` | Stops |
| `let c = 1_i64 > 2; print(c && c);` | Stops |
| `let c = 1_i64 < 2; print(c \|\| c);` | Stops |
| `let k = 1_i64; match k { 1 => print("one"), _ => print("x") }` | Stops |
| `let e = 2_i64; for i in 0..e { print(i); }` | Stops |
| `let e = 0_i64; for i in 0..e { print(i); }` | Runs |
| `let a = { let b = 1_i64; b }; print(a);` | Runs |
| `let r = 0..; for i in r { print(i); }` | Stops: runtime error: a `for` loop needs a range with an end |

"Stops" is this error, at the op:

```efe
fn f(n: i64) {
    if true { if true { if true { if true { if true { if true { f(n + 1); } } } } } }
}
fn main() { f(0); }
```

```text
runtime error: too deeply nested: more than 5000 blocks are open at once in the active calls
--> main.efe:2:25
help: a recursion this deep usually never ends; check its base case
```

> A call that breaks both limits reports the calls, because their check comes first.

Each call here is 5 blocks deep, so 5,000 blocks are open when `f` is called for the 1,001st time.
That call is one too many, and it would also open the 5,001st block. With 6 blocks, as in the
program above, the blocks run out first:

```efe
fn f(n: i64) {
    if true { if true { if true { if true { if true { f(n + 1); } } } } }
}
fn main() { f(0); }
```

```text
runtime error: too many nested calls: the limit is 1000
--> main.efe:2:55
help: a recursion this deep usually never ends; check its base case
```

### W5: marks in typed code

> A use of `H` as an `f32` is an error only if the first arm ran.

```efe
fn f(x: i64) -> bool { x == 1 }
let H = if f(1) { 7 / 2 } else { 8 };
fn main() {
    let x: f32 = 1.5;
    print(x * H);
}
```

```text
runtime error: an integer computed with `/` can't become `f32`: integer division rounds toward zero
--> main.efe:5:15
help: write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `f32(…)`
```

With an `f64`, the message and the hint name that type:

```efe
fn f(x: i64) -> bool { x == 1 }
let H = if f(1) { 7 / 2 } else { 8 };
fn main() {
    let x: f64 = 1.5;
    print(x * H);
}
```

```text
runtime error: an integer computed with `/` can't become `f64`: integer division rounds toward zero
--> main.efe:5:15
help: write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `f64(…)`
```

With the other arm, and with an explicit conversion, it runs:

```efe
fn f(x: i64) -> bool { x == 1 }
let H = if f(1) { 7 / 2 } else { 8 };
let G = if f(2) { 7 / 2 } else { 8 };
fn main() {
    let x: f32 = 1.5;
    print(x * G, f32(H));
}
```

```text
12.0 3.0
```

> `u8(!a)` for a weak `a` of 15 has the hint about untyped bit operations.

```efe
fn main() {
    let a = 15;
    print(u8(!a));
}
```

```text
runtime error: can't convert -16 to `u8`, which holds 0 to 255
--> main.efe:3:11
help: an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!u8(0x0F)`
```

### W6: how a number prints

> A weak integer by its value, and a weak float as an `f32`, or as an `f64` if rounding it to `f32`
> would give infinity. A number too small for `f32` prints as `0.0`.

The number in the third line rounds to the largest `f32`. The next one is the first that rounds to
infinity:

```efe
fn main() {
    print(9223372036854775807 + 1, -5);
    print(0.1 + 0.2, 1.0 / 3.0, 16777217.0);
    print(3.4028235677973362e38);
    print(3.4028235677973366e38);
    print(1e39, 1e-45, 1e-46, -1e-46);
}
```

```text
9223372036854775808 -5
0.3 0.33333334 16777216.0
3.4028235e38
3.4028235677973366e38
1e39 1e-45 0.0 -0.0
```

> In an error, every float is shown as an `f64`.

```efe
fn f(x: f32) { print(i32(x)); }
fn main() { f(3e10); }
```

```text
runtime error: can't convert 30000001024.0 to `i32`, which holds -2147483648 to 2147483647
--> main.efe:1:22
```

> The fewest digits that read back as the same number, and of those the nearest ones, a tie going
> up. From 1e-4 up to, but not including, 1e16 it is written plainly.

2^-12 is 0.000244140625, halfway between the two `f32` texts with 8 digits, and gets the upper one.
The last line has the numbers without digits:

```efe
fn main() {
    print(0.000244140625_f32, 0.1_f32, 0.1_f64, 1.0_f64 / 3.0);
    print(1e-4_f64, 1e-5_f64, 1.234e-5_f64, 1e15_f64, 1e16_f64, 5e-324_f64);
    let z = 0.0_f64;
    print(z, -z, 1.0 / z, -1.0 / z, z / z, -(z / z));
}
```

```text
0.00024414063 0.1 0.1 0.3333333333333333
0.0001 1e-5 1.234e-5 1000000000000000.0 1e16 5e-324
0.0 -0.0 inf -inf NaN NaN
```

### W7: the digits of a float, and its remainder

> The digits of a float come from exact integers.

This decides how the runtime is written, and not what it prints, which W6 says. The method is in
section 4.

> Float `%` needs no memory and no table.

```efe
fn main() {
    let z = 0.0_f64;
    print(7.5_f64 % -2.0, -7.5_f64 % 2.0, -4.0_f64 % 2.0, 1e300_f64 % 3.0);
    print(5.0_f64 % z, 5.0_f64 % (1.0 / z), (1.0 / z) % 2.0);
}
```

```text
1.5 -1.5 -0.0 0.0
NaN 5.0 NaN
```

### W8: a float that becomes an integer

> Exactly 2^63 and 2^64 are shown without a point.

```efe
fn f(x: f64) { print(i64(x)); }
fn main() {
    f(9223372036854774784.0);
    f(9223372036854775808.0);
}
```

```text
9223372036854774784
runtime error: can't convert 9223372036854775808 to `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:1:22
```

```efe
fn f(x: f64) { print(u64(x)); }
fn main() {
    f(-0.99);
    f(18446744073709551616.0);
}
```

```text
0
runtime error: can't convert 18446744073709551616 to `u64`, which holds 0 to 18446744073709551615
--> main.efe:1:22
```

> Every other number is shown as an `f64`.

The next `f64` after 2^63, and 2^31 for an `i32`:

```efe
fn f(x: f64) { print(i64(x)); }
fn main() { f(9223372036854777856.0); }
```

```text
runtime error: can't convert 9.223372036854778e18 to `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:1:22
```

```efe
fn f(x: f64) { print(i32(x)); }
fn main() {
    f(2147483647.9);
    f(2147483648.0);
}
```

```text
2147483647
runtime error: can't convert 2147483648.0 to `i32`, which holds -2147483648 to 2147483647
--> main.efe:1:22
```

> A NaN has a text of its own.

```efe
fn f(x: f64) { print(i32(x / x)); }
fn main() { f(0.0); }
```

```text
runtime error: can't convert NaN to `i32`
--> main.efe:1:22
```

### W9: the other errors

**`rt.fail.outside`,** with each of the three hints. The type has less than 64 bits, and an `i64`
holds the number:

```efe
fn f(a: u8, b: u8) -> u8 { a - b }
fn main() { print(f(0, 1)); }
```

```text
runtime error: `-` overflows `u8`: -1 is outside 0 to 255
--> main.efe:1:28
help: convert to a wider type first, as in `i64(x)`
```

Only a `u64` holds it, also for a narrow type:

```efe
fn f(a: u32, b: u32) -> u32 { a * b }
fn main() { print(f(4294967295, 4294967295)); }
```

```text
runtime error: `*` overflows `u32`: 18446744065119617025 is outside 0 to 4294967295
--> main.efe:1:31
help: convert first to a type that holds it, as in `u64(x)`
```

A `u64` overflows below 0, and an `i64` holds it:

```efe
fn f(a: u64, b: u64) -> u64 { a - b }
fn main() { print(f(1, 9223372036854775809)); }
```

```text
runtime error: `-` overflows `u64`: -9223372036854775808 is outside 0 to 18446744073709551615
--> main.efe:1:31
help: convert first to a type that holds it, as in `i64(x)`
```

No type holds it:

```efe
fn f(a: i8, b: i8) -> i8 { a ** b }
fn main() {
    print(f(3, 4));
    print(f(-7, 30));
}
```

```text
81
runtime error: `**` overflows `i8`: 22539340290692258087863249 is outside -128 to 127
--> main.efe:1:28
help: no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable
```

**`rt.fail.operands`,** for a power past 128 bits, and for a product past 2^127 - 1 of two weak
numbers and of two `u64`:

```efe
fn f(a: i64, b: i64) -> i64 { a ** b }
fn main() { print(f(10, 40)); }
```

```text
runtime error: `10 ** 40` overflows `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:1:31
help: no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable
```

```efe
fn main() {
    let a = 18446744073709551615;
    print(a * a);
}
```

```text
runtime error: `18446744073709551615 * 18446744073709551615` overflows `i64`, which holds -9223372036854775808 to 9223372036854775807
--> main.efe:3:11
help: no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable
```

```efe
fn f(a: u64) -> u64 { a * a }
fn main() { print(f(18446744073709551615)); }
```

```text
runtime error: `18446744073709551615 * 18446744073709551615` overflows `u64`, which holds 0 to 18446744073709551615
--> main.efe:1:23
help: no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable
```

**`rt.fail.negative_power`,** also for a base of 1:

```efe
fn f(a: i64, b: i64) -> i64 { a ** b }
fn main() {
    print(f(0, 0), f(-1, 9223372036854775807));
    print(f(1, -1));
}
```

```text
1 -1
runtime error: an integer can't be raised to a negative power: 1 ** -1
--> main.efe:1:31
help: convert to a float first, as in `f32(x) ** -1.0`
```

**`rt.fail.shift`:**

```efe
fn f(a: i4, n: u8) -> i4 { a << n }
fn main() {
    print(f(5, 3));
    print(f(5, 4));
}
```

```text
-8
runtime error: shift count 4 is out of range for `i4`, which has 4 bits: it must be 0 to 3
--> main.efe:1:28
```

```efe
fn f(a: i32, n: i8) -> i32 { a >> n }
fn main() { print(f(5, -1)); }
```

```text
runtime error: a shift count can't be negative: -1
--> main.efe:1:30
```

**`rt.fail.convert`,** without the mark. With it, see W5:

```efe
fn main() {
    let a = 300;
    print(u8(a));
}
```

```text
runtime error: can't convert 300 to `u8`, which holds 0 to 255
--> main.efe:3:11
```

**`rt.fail.adapt_float`:**

```efe
let G = abs(1e300);
fn main() {
    let x: f32 = 1.5;
    print(x * G);
}
```

```text
runtime error: can't convert 1e300 to `f32`, whose largest finite value is 3.4028235e38
--> main.efe:4:15
```

`rt.fail.adapt_division` is the first program of W5, `convert_float` is W8, the three for ranges are
W3, and `blocks` is W4.

## 4. Mathematical / Statistical Details

**The text of a float** (W6, W7). Let the number be `m · 2^e`. The digits must stay closer to it
than half a step to each neighbour. All of this is written with integers: `r / s` is the number,
scaled by a power of 10, and `up / s` and `down / s` are the half steps. Below a power of 2 the step
is half as large, so `down` is half of `up` there. Each round multiplies `r`, `up` and `down` by 10
and takes one digit, `r / s`. It ends when what is left of `r` is below `down`, or `r + up` is above
`s`, and for an even `m` also when they are equal, because the number then reads back by the rule
for ties. If both hold, the nearer digit is taken, and the upper one of two equally near.

- **How long the numbers get:** the smallest `f64` needs `s` = 4 · 2^1074 = 2^1076, and `r` stays
  below 10 · `s`, so below 2^1080. That is 34 digits of 32 bits. The rule allows 36.
- **What was tried,** with a prototype on lists in the interpreter: 3,000 random bit patterns each
  of `f64` and `f32`, every power of 2 in the normal range of both types, and 19 special numbers.
  All 8,320 texts were those of `str`.

**Float `%`** (W7). With both numbers as whole mantissas `a`, `b` and exponents, `a` is replaced by
`a % b`, and then for each 11 steps of the difference of the exponents by `(a · 2^11) % b`. `b` is
below 2^53, so the product stays below 2^64. Every step is exact, and the result has the sign of the
left side. An `f32` goes through `f64`, since the exact remainder of two `f32`s is an `f32`. Tried
on 289 pairs of special values and 60,000 random pairs of each type, 120,289 in all, with all NaNs
counted as equal.

**The outside reviewer** ran W2 to W6, W8 and W9 on Linux at `3128113`: 47 small programs, 15,375
floats against the rule of W6, and seven kinds of block at the limit. All were as written. Then
they ran the 37 programs and the 10 rows of this record at `ee2b0df`, also on Linux, with the same
output.

## 5. Design Decisions

- **`**` on floats comes with increment 8** (decision 348). In increment 2 it would have needed the
  math functions and the interpreter's switch first, and a place in the runtime for their tables.
  Nothing in the compiler uses it. `examples/tiny_transformer.efe` does, but that needs tensors and
  layers anyway.
- **The switch is a pull request of its own,** since it changes printed results on some systems.
  `compiler.md` says how its expected results are handled: no golden changes, and every other
  expected number that does is listed and checked.
- **The SSE instructions are a pull request of their own** (decision 349). In #55 they would have
  come without the check against `llvm-mc`, and in the step with floats the review would have
  covered the assembler and the backend at once.
- **A range that needs an object is refused for now** (decision 350). The alternative, three or four
  words wherever a range is held, would be replaced by the object in increment 3.
- **The text at 2^63 is copied** (decision 351), though every other float has its `.0`. It is only a
  text, and changing it would change the interpreter for no other reason.
- **The digits of floats without a table.** The usual fast methods need about 600 stored powers of
  10. This one needs none, and is probably slower. Its speed hasn't been measured.
- **Constants of the runtime** (W11). Without them, the tables of the math functions would need
  tensors in the runtime, or a `match` for each. This way the source stays as it is.

## 6. Verification

1. Take a build of `main` at `3128113`. Put any program of section 3 into `main.efe`, run
   `efe run main.efe`, and compare as section 3 describes.
2. Follow the links that this change adds.
3. `git diff --stat ace6ebe` names four files, all of them documents.

**Checked here,** with a script that isn't in the repository: it reads this file, runs every program
of section 3 again, and puts each line of the table of W4 into its program. All 37 outputs and all
10 rows are the interpreter's.

**Not checked:**

- Nothing was compiled natively. The rules say what the backend has to do, and no code for increment
  2 exists.
- The programs here ran on Windows and on Linux, and not on macOS.
- That a function without `unknown` never gets a weak number from an `if` or a `match` rests on
  tries and on 434 IR texts, not on a proof.
- The digits of floats were tried with a prototype on lists. The version in a block of memory isn't
  written.
- The names and arguments of the new `rt.fail` and `rt.print` functions are a proposal.
- That no golden holds a computed result was read from the kinds of files: trees, types and IR
  texts.

## 7. Related Docs

- [The backend's design](../self-hosting/backend.md) and [the order of the pull
  requests](../self-hosting/compiler.md#the-order-of-the-pull-requests)
- [The record of the design](2026-12-24-backend-design.md) and [of the toolchain's
  documents](2026-12-25-toolchain-documents.md)
- [Decision 313, on large weak integers](2026-12-25-weak-integers.md)

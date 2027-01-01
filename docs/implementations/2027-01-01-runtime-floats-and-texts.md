# The native runtime: the text of floats, reading numbers, formats, and texts in memory

- **Date:** 2027-01-01
- **Status:** the text of floats is in use. Generated code doesn't call the rest yet. What ran where is in section 6
- **Scope:** `runtime/`, the list of its files in `crates/efe_cli/src/toolchain.rs`, tests

## 1. Problem / Motivation

A native program can't show a float, read a number from a text, apply a format, or make a text while it runs. All of that is work of the
[runtime](../self-hosting/backend.md#11-the-runtime), which is written in Efe and a little assembly. The results have to be those of `efe run`, byte for byte.

## 2. What Changed

| File | Change |
|---|---|
| `runtime/shortest.efe` | New: the shortest digits of an `f32` and an `f64`, and how `print` shows them |
| `runtime/print.efe` | `f32`, `f64`, and a float without a type in `weak` |
| `runtime/fail.efe` | The reports about floats that don't fit, texts that are no number, offsets into a text, and memory |
| `runtime/report.efe` | `finish_between`: a hint that ends with two numbers |
| `runtime/decimals.efe` | New, plain numbers: the grammar of a number, and the last rounding to a float of any type |
| `runtime/tens.efe` | New: one number in digits of 10^9 |
| `runtime/parse.efe` | New: `parse_bool`, and `parse_…` for every whole type and every float type |
| `runtime/letters.efe` | New, plain numbers: UTF-8, UTF-16, and what a literal has to escape |
| `runtime/strings.efe` | New: compare texts, go through their letters, and show one as a literal |
| `runtime/format.efe` | New: a format spec, the value it asks for, and its width |
| `runtime/offsets.efe` | New: `s[i]`, and the checks of `s[a..b]` |
| `runtime/sizes.efe`, `memory.efe`, `free.efe` | New: the sizes of blocks, which are plain numbers, the allocator, and what happens to an object that nobody holds |
| `runtime/joined.efe`, `texts.efe` | New: make a text, `a + b`, `s[a..b]`, the text of a value, and a width |
| `runtime/output.efe` | `based` and `letter`. `digits` is public |
| `runtime/raw.s` | 576 bytes for the digits of a float |
| `runtime/runtime.efe`, `crates/efe_cli/src/toolchain.rs` | Import and list the files that can be compiled today |
| `crates/efe_cli/tests/backend_run_digits.rs`, `backend_run_texts.rs`, `backend_run_objects.rs`, `backend_text_letters.rs` | New: the tests |
| `crates/efe_cli/tests/backend_common/objects.rs`, `lines.rs` | New: the missing lines of the backend, and a comparison of many lines |
| `crates/efe_cli/tests/build.rs` | `primes.exe` has 1,024 bytes more: 512 since the digits of a float stand in `.data`, and 512 with the two numbers that a hint can end with |

## 3. Implementation Approach

**Two layers.** `decimals.efe`, `letters.efe` and `sizes.efe` work on plain numbers, so the interpreter runs them too. All others work on `raw`, so only a native
program can test them.

**Digits.** All work on exact numbers stands in one block of 576 bytes. `shortest.efe` has four numbers there, each in up to 36 digits of 32 bits, and `tens.efe` one number in up to 144 digits of 10^9, for reading and for formats. No two of them run at
the same time. None needs memory from Windows, so an error report can
show a float in any state of the program.

**What isn't in the runtime yet.** `memory`, `free`, `joined` and `texts` call `raw.fresh`, `raw.drop`, `raw.sole` and others, which the tables in `compiler/backend/` don't have. `runtime.efe`
doesn't import these files, so no program has them. `backend_common/objects.rs` holds every line that is missing, in the backend, in `raw.efe`, in `raw.s` and in `output.efe`.
The tests put them in and build native programs. So the lines are known to work before they move to their files.

**The text of a value.** `output.collect()` sends the buffer to a new text, and `output.collected()` gives it back. Between the two, `str(x)`, an f-string and a format use the same functions
as `print`. So there is one way to show a value and not two. An error report ends it, and the unfinished text is lost, as in the interpreter.

**No memory.** `memory.object`, `joined.make` and `joined.grow` give 0 and report nothing, because a report goes through the buffer, which may be growing a text just then. `texts.efe` turns the 0 into an error.

**A console** gets UTF-16 as section 11 of `backend.md` describes it. Only whole letters go out, up to 3 bytes wait in the buffer, and the units stand in a block of their own.

**The largest sizes.**

| Function | Takes | Past it |
|---|---|---|
| `sizes.class` | 1 to 2^20 bytes | `memory` asks Windows for more than that, and never calls it with 0: a header has 16 bytes |
| `sizes.room`, `sizes.grown` | 2^48 bytes | Their callers have refused more than 2^47 bytes before |
| `memory.object` | Any number but 0 | 0 above 2^47 bytes, which is all the address space that a program has |
| `joined.make` | Any length | 0 above 2^47. Only then does it add the 32 bytes of the header |
| `joined.grow` | Any length to add | 0 if both lengths together are above 2^47. The check subtracts, so nothing overflows before it |
| `texts.join`, `texts.slice` | Texts that exist, so each is below 2^47 | |
| `output.bytes`, `raw.copy` | The length of bytes that exist | |
| `raw.write_console` | 2^32 units. It gets at most 8,192 | |
| `tens.…` | 144 digits. `parse` uses at most 123, and `format` at most 122 | No caller can ask for more, see section 4 |
| `shortest.…` | Four numbers of 36 digits. An exponent of an `f64` needs at most 36, which the comment of `find` derives | |
| `format.read` | A width and a precision up to 65,535 each | The checker refuses more |

## 4. Mathematical / Statistical Details

**Shortest digits.** A float is `m * 2^e`. Every number between the two points halfway to its neighbours is read back as this float. The points themselves belong to it if `m` is even. The
algorithm is the one of Steele and White, and of Dragon4, on exact whole numbers: it gives out one decimal digit after another until what is left is smaller than the distance to one of the two
points. Then it takes the nearer of the last two candidates, and the higher of two that are equally near, as Rust does.

**Reading a float.** The digits of the text make an exact number `N`. It is scaled by powers of 2 until its whole part `v` has 56 to 64 bits, and whether anything was cut off is kept as one bit,
`more`. `decimals.nearest` then rounds `v * 2^up / 2^down` once, to the nearest float and to the even one of two that are equally near. **Why 123 digits are enough:** a point halfway between
two floats has at most 1,075 decimal places, and 120 digits of 10^9 behind the point are 1,080. Whatever the text has further on only says whether the number lies above such a point, and that is `more`. From 10^18 on,
every float and every such point is a whole number, so there only the digits before the point are kept, at most 35.

**A float with `p` decimal places.** `m / 2^k` has exactly `k` decimal places. So `2 + (k + 8) / 9` digits hold it without an error, at most 122 for `k` = 1,074. It is rounded once at the place `p`, to the nearest, and to the even digit in a tie.

**Sizes of blocks.** With `u` a power of 2 from 128 on, the sizes above 512 are `5u`, `6u`, `7u` and `8u`. So less than a fifth of a block is lost, apart from the multiples of 16. An object that grows gets the next power
of 2, so `n` bytes added one by one are copied fewer than `2n` times in all.

## 5. Design Decisions

- **Exact whole numbers, and no tables.** Ryu and Eisel-Lemire are faster, but need tables of up to 10 KB or a second way for hard cases. What that costs is measured in section 6. A faster way for ordinary numbers
  comes after increment 6, with this exact version as its reference, unless a test gets too slow because of it before then.
- **The digits stand in `.data`.** In `.bss` they would cost no bytes of the file, but need one more function of `raw`. That can change with the next block there.
- **`parse_i64("+-5")` is -5,** as in the interpreter, though the grammar in `crates/efe_interp/src/parse.rs` allows one sign. The native result follows the interpreter. One branch in `parse.whole` does that. Both were corrected afterwards ([record](2027-01-01-one-sign.md)).
- **`raw.pool()`** is a new name that `backend.md` doesn't have. It is the block with the free lists, in `.bss`.
- **The message without memory** is ``there isn't enough memory for a `str` of N bytes``. Section 11 of `backend.md` asks for the interpreter's message about a tensor, which would name a shape that a text
  doesn't have. The interpreter has no message of its own for a text: there, the process ends.
- **Reading and formatting numbers use `raw`.** Section 11 speaks of plain values. But the exact digits need a block of memory, so only the grammar, the rounding, UTF-8 and the sizes are on plain numbers.
- **A narrow float type without a precision** has no text in the runtime yet. `format.float` stops with an internal error for one, so a wrong text can't get out.
- **Stubs in the list and not in `raw.s`.** Tests of the backend change `raw.s` by its text and expect each line once. One of them has to name its line more exactly when the stubs move there.

## 6. Verification

`bash .github/native-tests.sh 1 1` on Windows runs the native tests, and `cargo test --release -p efe_cli --test backend_text_letters` the others.

**Against the interpreter, on GitHub's Windows runner, in each run of `quick`:**

| What | Compared |
|---|---|
| The text of floats | All powers of 2 and of 10 with their neighbours, numbers at random, and the messages of 92 conversions that fail |
| `parse_…` | The points halfway between two floats of each of the six types, and just above and below them; every form of the grammar for all 16 types; texts at random; the messages and hints of every fifth one that fails |
| Formats | Whole numbers of every type in every base, floats with up to 60 places, numbers without a type, widths and fills |
| UTF-8 and UTF-16 | Every letter there is, and every sequence of bytes that decides whether a text is valid. Without Windows, in the interpreter |
| Texts in memory | Joins, slices, widths and the text of a value, with 16 texts from 0 to 1,000 bytes; blocks filled to the last byte in 74 sizes; 300,000 texts made and freed without new memory; 2,000 blocks from Windows; a text with two holders; no memory |
| A console | The units for 61,000 letters, with a stand-in of `WriteConsoleW` that writes them to a file |

A longer run with other seeds passed once: 30 seeds with 10,000 rounds of 8 floats each, which are 2,400,000 floats, and 20 seeds for `parse` and for formats
([run 53141407556](https://github.com/mertefesensoy/efe/actions/runs/53141407556)).

**Planted faults.** 62 faults, one at a time, in `parse`, formats, UTF-8, sizes, the allocator, offsets and the console. The tests found 58
([run 53141401123](https://github.com/mertefesensoy/efe/actions/runs/53141401123)). The other four:

- Two forgot what `parse` cuts off a large whole number. The test only went above a halfway point behind the decimal point. Now it also reads whole numbers that are 1 above.
- One changed a text with two holders in place. No test had such a text. Now one has, with `raw.keep`.
- One put blocks of 512 bytes on the other way through `sizes.class`, which gives the same number. So no test can find it. One with 640 bytes stands in its place.

These four, one in `raw.keep` and two others for counts then ran again with the new tests, and all seven were found
([run 53145520084](https://github.com/mertefesensoy/efe/actions/runs/53145520084)). The other 56 didn't run a second time.

**The text of floats in an outside review,** on Linux, with real `.exe` files in a loader of its own, at e59ce08: 413,660 values of `f32` and `f64` against Python and NumPy,
with all powers of 2 and of 10 and their neighbours. No text was wrong, and the `.exe` printed the same as `efe run`. 456 ties go up, as in the interpreter.

**Speed.** 200,000 lines with a number each, in seconds, the `.exe` against `efe run`. Both measurements are of e59ce08. The code that makes the digits hasn't changed since.

| Numbers | Review's loader on Linux: `.exe` | `efe run` | Windows Server 2025: `.exe` | `efe run` |
|---|---|---|---|---|
| Whole numbers | 0.1 to 0.2 | 0.4 | 0.39 | 0.91 |
| `f32` | 1.1 | 0.4 | 1.86 | 0.95 |
| `f64` | 2.4 | 0.4 to 0.5 | 4.15 | 1.01 |
| `f64` near 1e-300 | 21 | 1.1 | 26.35 | 1.81 |

The numbers for Windows are medians of 7 runs each, with the `.exe` and `efe run` in turn on one of GitHub's runners (AMD64 Family 25, 4 threads), in a release build, from the start of the process to
its end, with stdout in a file. The lines were `i * 7919 + 1000003`, `f32(i) / 7.0`, `f64(i) / 7.0` and `f64(i + 1) / 7.0 * 1e-300` for `i` from 0 to 199,999, and both files
were the same byte for byte ([run 53144670684](https://github.com/mertefesensoy/efe/actions/runs/53144670684)). The lines of the review may have had other numbers. So on Windows an `f32` takes twice as long as in the interpreter, an `f64` 4 times, and a very
small one 15 times. In the review on Linux these were about 3, 5 to 6 and 19 times.

**With the missing lines in their files,** the whole `quick` run passes on both systems, apart from the size and the hash of `primes.exe`, which have to be taken over
([run 53146362494](https://github.com/mertefesensoy/efe/actions/runs/53146362494)). That program grows from 27,648 to 39,936 bytes, because the allocator and the way to a console are then part of every
program. Three tests need a line changed for that: which marks a text may have (`backend_common/scan.rs`, `backend_text.rs`), and which `GetLastError` a fault replaces (`backend_run.rs`).

**An independent check** by an agent that wrote none of it. No program read or wrote memory that wasn't its own.

- **In Python,** with the runtime's own files translated and each sum, product and address checked: every size of a block up to 2^21, 662 runs of the allocator, also while Windows gives no memory, 3.36 million texts
  for `parse` and 700,000 formats against exact fractions, and 8,611 texts and slices. None was wrong.
- **Natively on Windows:** `backend_run_check.rs` compares 3,928 values and over 1,000 errors of `parse`, 1,976 formats and 713 widths with the interpreter. The values also have to be those in `backend_files/check/`, which come from Python's
  exact fractions. They were made once, and the files themselves are the reference.
- **Planted faults:** 25. The tests above noticed 15, and those of the check 7 more, among them two that used memory wrongly. Three stay unnoticed natively: the rest of a chunk is lost, which wastes memory; a text isn't dropped
  when its length would pass 2^47, which no real text reaches; and one that changes nothing.
- **It found one thing to correct before the missing lines go into their files:** `raw.is_console` compares 64 bits of an answer of which Windows promises only 32.

**Not checked:** what a console shows, by eye. Rust 1.85 and a debug build, which `quick` doesn't have. `raw.write_console` with more than one process on
the console. The speed of `parse`, formats and the allocator.

**What is left:**

- The lines of `backend_common/objects.rs` move into their files, and generated code calls these functions.
- The text of the narrow float types without a precision.
- A faster way for ordinary floats, after increment 6.

## 7. Related Docs

- [`backend.md`](../self-hosting/backend.md), sections 3, 6, 11 and 12
- `2027-01-01-backend-float-text.md`, the same step in the code generator

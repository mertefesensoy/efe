# The native backend, increment 1: the first executable

- **Date:** 2026-12-24
- **Status:** planned. No backend code exists yet
- **Scope:** `compiler/backend/`, `compiler/backend_check.efe`, `runtime/` without `runtime/math/`,
  tests `crates/efe_cli/tests/backend*`

The design is [`docs/self-hosting/backend.md`](../self-hosting/backend.md) on `track/backend-design`,
planned against here at commit e8f7a4b. "Section 7" and the like mean its sections. This page says what
is built in which order, what later work can rely on, and how it is tested. It doesn't repeat the
design. **Every place where it departs from the design is listed in [section 5](#5-design-decisions).**
Decisions are called `backend-1`, `backend-2` and so on.

## 1. Problem / Motivation

Efe programs run only in the interpreter. The IR reader, the assembler and the executable writer exist,
but nothing turns IR into assembly text. Increment 1 closes that gap for a small part of the language:
`i64`, `u64`, `u8`, `bool` and constant text, with `if`, `while`, functions and recursion. Such a program
has to print what the interpreter prints, byte for byte, its errors included, and end with the same
status.

The first piece is a slice through everything, because the largest risk is between the parts and not
inside one of them.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-backend-increment-1.md` | This record, with the plan. |

Planned, and not written yet:

| File | What it will do | Side |
|---|---|---|
| `compiler/backend_check.efe` | The driver: files in, the assembly text or one error out | Generator |
| `compiler/backend/program.efe` | `compile`: roles, the order of the text, `_start`, unwind tables | Generator |
| `compiler/backend/facts.efe` | What isn't covered yet, which functions are reached, cycles, and the bounds for blocks and stack | Generator |
| `compiler/backend/body.efe` | One function: frame, regions, calls, cold blocks | Generator |
| `compiler/backend/scalar.efe` | Arithmetic, comparisons and conversions of numbers | Generator |
| `compiler/backend/calls.efe` | The table of runtime functions, and what replaces a call of `raw` | **The line between both sides** |
| `compiler/backend/addresses.efe` | The third net for counts: the addresses that runtime code gives to `raw` | Generator |
| `compiler/backend/data.efe` | Constant texts, places, source lines, files | Generator |
| `compiler/backend/names.efe` | An IR name as a name of the assembly text | Generator |
| `compiler/backend/count.efe` | From increment 3 on: the only place that prints a change of a count | Generator |
| `runtime/runtime.efe` | Imports the other modules, so that one `efe ir` lowers them all | Runtime |
| `runtime/raw.efe` | The functions that the backend replaces | **The line** |
| `runtime/raw.s` | `copy` and the stubs for Windows, the runtime's variables | Runtime |
| `runtime/start.efe` `output.efe` `print.efe` `fail.efe` `report.efe` `wide.efe` | Start and end, the buffer, printing, messages, reports, numbers of 128 bits | Runtime |
| `crates/efe_cli/tests/backend_common/mod.rs` | Runs the chain, starts programs, compares | Both |
| `crates/efe_cli/tests/backend_text.rs` | What every system can check | Both |
| `crates/efe_cli/tests/backend_run.rs` | What runs an `.exe`, so for Windows only | Both |
| `crates/efe_cli/tests/backend_files/` | Programs, and goldens of assembly text | Both |

## 3. Implementation Approach

### The first piece: a slice through everything

The program of the slice, `slice.efe`. "Tests" below explains `which()`:

```efe
fn add(a: i64, b: i64) -> i64 {
    a + b
}

fn which() -> i64 { 0 }

fn main() {
    print("sum:", add(2, 3));
    if which() == 1 { print("last", x: add(9223372036854775807, 1)); }
}
```

It prints `sum: 5` and ends with 0. With 1 in place of 0 it then stops with status 3 and this on stderr
(both run in the seed, release 17c4f1f):

```text
runtime error: `+` overflows `i64`: 9223372036854775808 is outside -9223372036854775808 to 9223372036854775807
 --> slice.efe:2:5
  |
2 |     a + b
  |     ^^^^^
  = help: convert first to a type that holds it, as in `u64(x)`
  = note: called from slice.efe:9:40
```

**The slice is thin for programs, but not for the generator,** because the same generator compiles the
runtime. Printing one number and reporting one error already need, in the runtime's code: `u64` with
`+ - * / %`, comparisons, `!`, `if`, `while`, variables, calls, constant texts, conversions and the
internal error. So the slice compiles all of these **in the runtime**, and **in a program** only what
`slice.efe` has. Any other op of a program stops the backend at its place, even where the generator could
print it, until a test compares it with the interpreter.

**Four things are no op, so a check of the ops alone would miss them.** Each has a refusal of its own, with a test in the
slice:

- **A global, until increment 2.** The seed computes every global before `main`, also one that nothing uses: `let G = noisy();`
  prints, and `let G = big() + 1;` ends with status 3 before `main` starts. An imported module's global runs too (all run). So a program with any
  global is refused at the global's place, whether something uses it or not. A global in the runtime is refused as well.
- **A type that isn't covered in a function's signature or variables.** No op shows it if nothing uses it. In
  `fn main(args: list[str]) { print("ran"); }` only the signature has the list (seen in the IR). A function with type
  parameters or sizes of its own is refused too.
- **Recursion, or a chain of 1,000 calls, until calls are counted (G2).** `add`, `==`, `if` and `call` are enough for
  `fn f(n: i64) -> i64 { if n == 2000 { 0 } else { f(n + 1) + 1 } }`. The seed stops it at 1,000 calls (run), and the slice would
  run on.
- **A frame of 4,096 bytes or more, until there are stack probes (G3),** also in the runtime.

| Step | What | It is done when |
|---|---|---|
| S1 | `names`, `data`, `body` for `fn.add`, and every refusal | The golden text of `add`, one refused op of each kind, and the four refusals above. For globals: one that prints, one that overflows, one that nothing uses, and one in a module. All on every system |
| S2 | Regions, variables, calls, cold blocks, what replaces `raw` | The golden text of a function with `if` and `while`. The whole text goes through `assemble` |
| S3 | `raw.s`, `_start`, unwind tables, `rt.start`, `rt.print.text` | A program prints constant text and ends with 0 |
| S4 | `rt.print.int`, `rt.fail.add_i64`, the report | Both cases of `slice.efe` equal the interpreter's stdout, stderr and status |
| S5 | The harness as described below, and the planted faults | The slice's tests pass, and every fault is noticed |

### What the slice fixes for everybody after it

**The function everything goes through.** It is pure: no file access, no clock, no randomness.

```efe
// compiler/backend/program.efe
pub struct File { label: str; path: str; text: str; }
pub struct Input {
    program: m.Module;
    runtime: m.Module;
    raw: str;             // the text of runtime/raw.s
    files: list[File];    // the program's source files. The entry file's label is ""
    options: Options;     // for tests only: see "The large frame"
}
pub fn compile(i: Input) -> Result[str, Problem]
```

- It takes modules that `check.check` has accepted, and relies on what `module.efe` promises then.
- The result is one text in the assembly dialect. The same input gives the same text.
- A `Problem` is one line, `main.efe:12:5: why`, as in section 3.
- **What isn't covered is found first, by a pass of its own** in `facts.efe`. It goes through the globals, and then through the signature,
  the variables and the ops of each reached function, in the text's order. It gives a list, and `compile` reports the first entry. So
  nothing is printed for a program that is refused, and one place says what is covered.
- A program without `main` is refused: ``main.efe: this program has no `fn main()` ``. `efe run` refuses it too.

**Roles.** A module's role comes from the field of `Input` it stands in. It is passed on as an argument,
`Role.Program` or `Role.Runtime`, to the two places that need it: `names`, for the prefix, and `calls`,
which looks up a replacement for `raw` only in the runtime's role. Nothing in an IR file can set it, and no
name is compared to find it. The driver goes by the position of its arguments:

```text
efe run compiler/backend_check.efe -- <main.efe> <main.ir> <runtime.ir> <raw.s> <app.s>
```

**The order of the text.** `_start`, then the program's functions, the runtime's Efe functions, the
functions of `raw.s`, then `.pdata`, `.xdata`, `.rdata`, `.data` and `.bss`. Only functions that `_start`
reaches are printed, each group in the order of its file. Texts, places and labels are numbered in the
order of first use. Since the program comes first, **its part of the text doesn't change when the runtime
does.** Goldens hold only that part.

**Runtime functions.** Their names, signatures and meaning are the tables in section 12, "What increment 1
needs". The slice has `rt.start.begin`, `rt.start.finish`, `rt.print.int`, `text`, `space` and `line`,
`rt.fail.add_i64` and `rt.fail.internal`.

- `calls.efe` holds them as a table: the name, the words of the arguments and of the result, which
  arguments it takes, and whether it returns. **`compile` first compares each row with the runtime's IR.** So a
  signature that differs is an error on every system, and not a crash on Windows.
- An op of a program whose `rt.fail` function isn't in the table yet is refused, like one of a later
  increment. So the runtime can't be behind the generator without a message.
- **Ownership:** every text of increment 1 is a constant with count 0. A `str` can be a parameter, a variable,
  a result and the value of an `if`, and nothing has to be counted. This ends with increment 3. The table
  already says what is taken: nothing, since printing borrows.

**Counts.** No code of increment 1 reads or writes the first 4 bytes of an object. `count.efe` comes with
increment 3, and is then the only file that prints such an instruction. The second net of section 6, the
scan of the text, runs from the slice on. The third, on the runtime's IR, comes with piece G4, and the
runtime's code uses `raw.plain` from the start, as it asks. The first net needs a count to change, so it
comes with `count.efe`.

**Places** are those of section 9. `data.place(label, loc)` makes one, and equal ones only once.

- `places.0`, 12 bytes: the line's index, the column in characters, the number of carets.
- `lines.0`, 16 bytes: offset and length of its text, the line's number, the file's index.
- `files.0`, 8 bytes: the address of the path.
- `text.0`: the source lines, without line ends and without a byte-order mark.
- The carets go to the end of the expression, or of its first line if it goes on below. There is at least one.
- A place in the runtime has a line with number and file, but no text.
- A table without an entry gets one of zeros, because a label needs bytes in its section.

**Paths.** The seed shows a module's path with Windows' separators, after the entry file's folder as the user
typed it:

| `efe run` with | It shows the module `geo.shapes` as (run) |
|---|---|
| `mod/main.efe` | `mod\geo\shapes.efe` |
| `main.efe` or `./main.efe` | `.\geo\shapes.efe` |
| `C:/x/mod/main.efe` | `C:/x/mod\geo\shapes.efe` |

The driver makes the same path on every system, because the program runs on Windows.

**Values.** Each value and each variable has a home of its own, and no two share one. A constant has none: it
is an immediate where it is used, a `movabs` if it needs more than 32 bits, or the `lea` of its text, as in the
listings of section 7. A constant divisor is no special case. Parameters stay where the caller put them.

**`raw.s`** holds functions and variables, and the backend cuts it into functions:

- A function goes from its label to the next empty line. It has the common prologue. The backend adds the
  padding, the label `end.<n>` and the entry in `.pdata`, as for its own functions.
- One that isn't reached isn't printed. A `call rt.…` inside one reaches that function too.
- Its frame is the number in its one `sub rsp`, at most 4,080. The backend reads it there, for the stack's need.
- `.text` holds only labels, instructions and `.p2align`, here and in generated code, and no data.
- Its local labels are `.L1` to `.L999`, each once in the file. The backend's own start at `.L1000`.
- What stands outside `.text` is copied whole.

### Tests

**On every system** (`backend_text.rs`):

- goldens of the program's part of the text, and the same text twice in one process;
- refusals, each with its exact message;
- the scan for counts on every text;
- one whole text through `assemble`: no error, nothing from `object.broken`, and one entry in `.pdata` for each
  function;
- `wide.efe` in the interpreter, against Rust's `u128`;
- every IR golden of `crates/efe_ir/tests` through `compile`. It must give a text or a refusal, and never stop the interpreter. Only 22
  of the 41 have a `main`, and 10 have a global (counted), so `compile` alone would look at few ops. Therefore the test also asks
  the pass above for its whole list, with every function counted as reached.

**On Windows** (`backend_run.rs`): the program's stdout, stderr and status against those of the `efe` command that
Cargo built (`CARGO_BIN_EXE_efe run`). Nothing expected is written down by hand, **with three exceptions,** where the interpreter has
another text or none: the two [known differences](#known-differences-from-the-interpreter), and an internal error of the runtime.

**One program, many cases.** An error ends a process, so 60 errors would need 60 programs, which is slow twice:

| | Rough time |
|---|---|
| 4,000 lines of assembly through assembler and writer, debug build | 10 s |
| First start of an `.exe` that Windows hasn't seen, 40 programs one after another | 1.8 s on average, 9 s at worst |
| The same, eight at once | 0.3 s for each |
| Any later start of the same file | 14 ms |

So all errors are cases of one program. It calls `fn which() -> i64 { 0 }`, and before assembling, the test
replaces the body of `fn.which` in the text by a few lines that read the environment variable `EFE_CASE`. The
interpreter gets the same source with the number in place of 0. A probe with such a function ended with 0, 7
and 113 as asked (run). **What this doesn't show:** the replaced function isn't the backend's. Its line is the only
one that differs between the two sides, and no report shows it.

**The chain runs in one process for each `.exe`.** A small Efe program in the test takes one program from IR to `.exe` and
hands the `Object` straight to the writer. The object's text form isn't needed. Each `.exe` is a test of its own, so Cargo
runs them side by side. Each then reads the runtime's IR again, which costs processor time and saves waiting.

**The large frame.** 65,968 bytes are about 8,200 homes: some 25,000 lines of IR and at least 8,200 of assembly, so
minutes in a debug build. Therefore `Options` can give a function, by name, a larger frame than it needs. One
program then has frames of 4,080, 4,096 and 65,968 bytes. This shows that the probes are right for such a frame. It
doesn't show that the size itself is computed right. A function that really has 520 homes tests that, and once,
by hand in a release build, one with 8,200.

### How long it takes

**Rough numbers:** other tracks were running, and runs of the same work differed by a third or more. Processor time
in seconds, one run each, Windows 11 build 26300, 20 logical processors. "Release" is `_lead\bin\efe.exe` of
17c4f1f. "Debug" is the build on `track/asm`, whose seed is the same.

| What | Size | Release | Debug |
|---|---|---|---|
| Read, check and reprint IR | The slice, 0.5 KB | 0.3 | 1.4 |
| | `strings.efe`, 16 KB | 0.9 | 3.8 |
| | `enums.efe`, 32 KB | 1.1 | 4.7 |
| | A throwaway runtime, 47 KB | 1.4 | 6.7 |
| | The executable writer, 204 KB | 5.7 | 19.6 |
| Assemble, and write the object as text | 345 lines | 0.3 | 1.6 |
| | 1,335 lines | 0.9 | 4.2 |
| | 3,975 lines | 2.6 | 8.7 |
| Assemble and write the `.exe`, in one process | 3,975 lines | 2.4 | 10.2 to 11.6 |
| The shared example `hello.s`: assembler, then writer | 17 lines | 0.2 + 0.1 | 0.7 + 0.3 |

The assembled text was the loop of section 7, repeated, with unwind tables. Each figure includes about 0.2 s
(release) or 0.8 s (debug) to compile the tool itself. A debug process needed 25 MB at most.

- **The runtime decides the time.** A throwaway runtime for all of increment 1 has 63 functions and 1,273 lines of IR
  (counted), which would be about 4,700 lines of assembly (estimated). The contracts have no way to join two objects, so
  every program assembles it again.
- **The backend's own time isn't in the table,** since it doesn't exist. If it needs as long as the assembler, a program
  costs about 25 s of processor time in a debug build and 6 s in a release build, and 7 s or 1.4 s more to read the
  runtime's IR.
- **So the slice has one `.exe`, and all of increment 1 has five:** `values` (everything that passes), `stops` (every
  error), `calls` (1,000 and 1,001 calls, the stack walk), `modules` (several files, a user's own `raw`) and `frames`. That
  is about 160 s of processor time in a debug build: 35 s or so of waiting on this machine, and perhaps a minute with four
  processors.
- If `cargo test -p efe_cli --test backend_run` then takes more than a minute on Windows, I report it with a proposal:
  the larger programs in CI's release step, which only the lead can change.

### The split afterwards

**It works after the slice, and not before.** Before it, the runtime's author has no generator to run the code with.
The interpreter can't stand in, because Efe has no variable that a `store` of `raw` could change.

The line is `calls.efe` with its table, `raw.efe`, and the tables in section 12 of the design. Neither side changes
them alone: a change goes through the lead, and the comparison in `compile` finds one that didn't.

| | Generator | Runtime |
|---|---|---|
| Files | `compiler/backend/`, the driver | `runtime/` |
| Shared | `calls.efe`, `raw.efe`, `backend_common/` | |
| Left after the slice (estimated) | 400 to 500 lines of Efe | 200 to 250 lines of Efe, 50 of assembly |
| Tests | `values`, `calls`, `frames`, generated programs | `stops`, writing, `wide.efe` |

**Is it worth it? Only a little in increment 1.** What is left is small on both sides, and an error needs both halves
for its test: its cold block and its message. From increment 3 on the runtime's side is large (allocator, strings, 232
messages), and there the split pays. **I recommend one agent for increment 1, in the order below, and the split from
increment 3 on.** If it should happen now, R1 to R4 go to the second agent.

### The rest of increment 1

| Piece | What | Tests |
|---|---|---|
| G1 | `i64`, `u64`, `u8`: `+ - * / %`, `neg`, `not`, comparisons, conversions among the three. `bool`: `==`, `!=`, `!` | `values`: each op for each type at 0, 1, the edges and beside them. Goldens: one function for each op and type |
| R1 | `uint`, `bool`, `()`, labels, an empty `print`, text with quotes, tabs, NUL and letters outside ASCII | `values` |
| R2 | Every message of section 12's table, with its hint | `stops`: each op and type on both sides of each limit. For products also both sides of 2^127, and the largest one |
| R3 | The report: tabs, wide letters, an expression over several lines, CRLF, a lone CR, a byte-order mark, gutters of one to three digits, modules, 0, 1, 10, 11 and 12 notes. An internal error, from a runtime with a fault put in for the test, also inside `rt.fail.internal` itself | `stops`, `modules`, `calls` |
| R4 | Writing: more than the buffer holds, a closed pipe, no stdout, one that can't be written, a report after output that is still in the buffer | `values` and `stops`, with the handles that the test gives them |
| G2 | The call limit, and when it isn't counted. The refusals for blocks and for the stack, both with the one walk over the call graph that section 4 describes | `calls`: `down(999)`, `down(1000)`, two functions that call each other, a `main` that is called again. "Blocks and stack" below |
| G3 | Stack probes, up to eight pages and as a loop | Text for `N` of 4,080, 4,096, 32,768 and 36,864. `frames`: 65,968 bytes at 900 calls, as section 8 asks. Without the probes it must crash. Every `sub rsp` in `raw.s` is at most 4,080 |
| G4 | The third net for counts | The accepted and the refused functions that the design's author used, and the real runtime |
| G5 | Unwind tables under load, and generated programs | A stack walk with `RtlCaptureStackBackTrace` from 60 calls deep names the right functions. Random programs, as cases of one `.exe`, against the interpreter, and more of them by hand in release through `heavy.sh` |

**Blocks and stack,** on both sides of the refusals:

| Program | The seed (run) | The backend must |
|---|---|---|
| A recursion with its call 4 blocks deep, and one 5 deep | 1,000 calls; 1,000 calls | Accept it, up to the call limit; refuse it |
| A call 5 deep without a cycle, and one 5 deep in `main` to a recursion with its call 4 deep | Run, the second up to 1,000 calls | Accept both |
| Six functions with their calls 200 deep, and **then** a recursion `f(990)` with its call 4 deep | Stops at 5,000 blocks | Refuse it |
| **The mirror:** `f(990)` with its call 4 deep, whose base case calls six functions with calls 200 deep | Stops at 5,000 blocks | Refuse it. With `f(900)`, which the seed runs, as well: the backend doesn't know `n` |
| The mirror with five such functions, so a bound of exactly 5,000. One of them 201 deep, so 5,001 | Run; runs | Accept it; refuse it |
| 25 functions without a cycle, with 5,000 blocks and with 5,001 | Runs; stops | Accept it; refuse it |
| Large frames before a recursion, inside it, and behind its base case, each just below and above 64 MiB | It has no such limit | Accept it; refuse it |

The programs with 1,000 and more `if`s have thousands of lines of IR, up to minutes in a debug build. So the walk takes a small description
of the call graph: for each function its frame, its deepest block, and the depth and target of each call. The tests in Cargo give it these
numbers directly, and small real programs check that the numbers are read off the IR correctly. The large programs run once by hand, in
release.

**For G3, to be checked first:** a frame of 65,968 bytes leaves 10,304 bytes for `main` and the runtime. Without shared homes, and with
the path of `rt.fail.internal` added (question 1), the runtime has to stay below that, or the backend refuses its own test.

The design's tests for `raw` in section 3 are in `modules` and in `backend_text.rs`. At the end of each piece: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, the backend's tests, the planted faults, and this record. At the end
of the increment also `cargo test --workspace`, through `heavy.sh`.

**Faults to plant in the slice,** one at a time, on committed code:

- in the generator: the `jo` left out; the first operand passed twice to `rt.fail.add_i64`; two homes that overlap; `N` not
  rounded to 16; `setb` for `setl`; a local label used twice; `raw` looked up without the role; a signature in `calls.efe`
  with a word too many; a function without its entry in `.pdata`; a `mov eax, dword ptr [rax]` without a mark;
- in the refusals: globals not looked at; only globals that something uses looked at; the signature not looked at; a cycle through two
  functions not seen;
- in places: no place stored in the cold block; places numbered from 0; a place other than 0 in a runtime frame; carets
  counted in bytes;
- in the runtime: status 0 after an error; no flush before the report; a tab in the padding as a space; the help line after
  the notes; the buffer's last byte lost.

In G2 also: the walk ends at the recursion; a cycle weighs something in the walk; `main` on a cycle isn't counted once more; 1,000 in place
of 1,001 for the stack.

### What stops the backend in increment 1

An op is covered for certain types: `eq` on `i64` is, `eq` on `str` isn't before increment 3. So the check is by op *and*
type. Some things that look simple belong to a later increment:

- **A variable without a type of its own holds a weak number.** `let k = 10; print(k);` is an `{integer}`, and
  `let a = 3; f(a)` has an `adapt`. Both are increment 2. So test programs and the runtime write `let k = 10_i64;` or an
  annotation. `let mut i = 0; while i < n` with an `i64` `n` is an `i64`, and fine (all three seen in the IR).
- **`&&` and `||` on `bool`s are `if`s in the IR.** The ops `and` and `or` arise only where the left side is a tensor (read
  in `lower/expr.rs`).
- `bool(n)` and `i64(b)` for a `bool` `b` are increment 2.
- **Any global,** and a `main` with a parameter: see "Four things are no op" above.
- **A program that could open more than 5,000 blocks,** since blocks aren't counted before increment 2 (section 12).

## 4. Mathematical / Statistical Details

**Overflow.** For two `i64`, `add`, `sub`, `imul` and `neg` set the overflow flag exactly when the result isn't one. For two
`u64`, `add` and `sub` set the carry flag and `mul` the overflow flag, and `neg` is an error for all but 0. Two `u8` give an
exact result in 64 bits. It is compared with 255 without sign, so a negative one is too large as well. `idiv` can't
divide -2^63 by -1, so a divisor of -1 goes through `neg`, and `%` by it is 0.

**The exact result, for the message,** is a sign and a size of 128 bits in two words. The runtime has only checked
arithmetic, so no step may pass 2^64 - 1. With `a = ah·h + al`, `b = bh·h + bl` and `h = 2^32`:

- `m = ah·bl + ⌊al·bl / h⌋` and `n = al·bh + (m mod h)` are each at most (2^32 - 1)² + 2^32 - 1 = 2^64 - 2^32;
- the upper word is `ah·bh + ⌊m / h⌋ + ⌊n / h⌋`. It fits, since it is the upper word of a product of two words;
- the lower word is `(n mod h)·h + (al·bl mod h)`.

**Decimal text.** The four parts of 32 bits are divided by 10^9, from the top. A remainder is below 10^9 < 2^30, so `r·h` plus
the next part is below 2^62. Five rounds give 45 digits, and 2^128 has 39. The design's long division by 10^19 gives the
same text. The runtime will use one of the two.

A probe in Efe with these formulas, using only ops of increment 1, gave Python's result for 1,756 products: 256 pairs of edge
values and 1,500 random ones (release 17c4f1f).

**One walk over the call graph, for blocks and stack.** The graph has the functions that `main` reaches. Functions that can call each other,
or themselves, form a cycle. **In the walk each whole cycle is one node of weight 0.** The walk looks for the heaviest path **from `main` to any
end of this graph, before, through and behind the cycles.** So a deep function that a recursion calls in its base case counts like one that
leads to the recursion. The cycles themselves are paid for apart, as if every open call were their most expensive one.

*Blocks.* An open call keeps the blocks around it open.

- `B` is the heaviest path. A function outside of cycles weighs as much as its call on the path is deep. The path's last node adds its
  deepest block, also if it is a cycle.
- `c` is the depth of the deepest call in a function on a cycle, or 0 without a cycle. `m` is the depth of the deepest call anywhere, and `b`
  the deepest block anywhere.
- At most 1,000 calls are open besides `main`. So at most `1,000 · c + B` blocks are, and also at most `1,000 · m + b`. **If the smaller of the
  two is at most 5,000, the program is accepted.** Otherwise it could need the counter, and is refused until increment 2.
- The second bound with `m` = 4 and `b` = 1,000 is section 9's rule. So whatever section 9 accepts is accepted here. Without a cycle, the first is
  the exact number.

*Stack.* The need is `F + P + D + 2^20` bytes, at most 2^26.

- `F` is the frames of `_start` and `main`, once, also if `main` is on a cycle. `D` is the deepest path in the runtime. It is a sum only if the
  runtime's calls have no cycle: see question 1.
- `P` is the smaller of two bounds, as section 8 says. The simple one is 1,001 times the largest other frame, `N` + 16. The other is 1,001 times
  the largest frame on a cycle, plus the heaviest path of the walk, where a function outside of cycles weighs its frame.
- It is 1,001 because the call that is refused has its frame already.

Both are upper bounds. They can refuse a program that would just fit, but never accept one that wouldn't. **Checked with a model** in Python (`walk.py`):
60,000 random call graphs of up to 6 functions, with a limit of 7 to 30 calls, against the maximum over all chains of calls. No bound was too low, and
for the 35,333 without a cycle both were exact. With the path only up to the recursion, 2,838 were too low. The model shows that the
definitions are right, not that the backend follows them.

## 5. Design Decisions

- **backend-1. The slice has the real runtime, in Efe,** and not a small one in assembly to be thrown away. That makes the
  generator's part larger. But the places, frames, roles and `raw` are only tested when the runtime's own code goes through
  the generator.
- **backend-2. An op of a program is accepted when a test compares it with the interpreter,** not when the generator could
  print it. The other choice gives wrong programs without a message.
- **backend-3. The table of runtime functions is compared with the runtime's IR in every run.** A comment would do too, but
  both sides could forget it.
- **backend-4. Only reached functions are printed, and the program's part comes first.** With another order every change of the
  runtime would change every golden, and printing everything would cost each test program the time to assemble it. "Reached" starts at
  `_start`, which runs every global. So a global is never "not reached".
- **backend-5. The backend cuts `raw.s`** instead of copying it whole. So a program holds only the kernels it uses, which the
  rule for the processor check needs in increment 8, and nobody writes unwind tables by hand. In return, the file has to
  keep to a simple form.
- **backend-6. One program for all errors, chosen by an environment variable.** Changing a constant in the finished `.exe` was the
  first idea. But that makes a new file for each case, and Windows took almost two seconds for the first start of each. A
  program gets arguments only in increment 5.
- **backend-7. Goldens hold the program's part only,** for a few small programs. Nobody would read a golden of over 4,000
  lines.
- **backend-8. No optimization,** not even for a constant divisor, which would save about 6% of the runtime's lines (estimated).
- **backend-9. The harness compares with the `efe` command,** not with the interpreter as a library, because the status and stderr
  are the command's.

### Where the plan departs from the design

Compared with `backend.md` at e8f7a4b, and not accepted yet. **None changes the language or a calling convention.** The numbers stay as they were
first reported, and 11 is new in the list.

**Changes of the design:**

| | The design says | The plan does | Why | Can be seen in |
|---|---|---|---|---|
| 1 | The runtime's call graph has no cycle, and the backend checks it (sections 6, 8, 11) | The check leaves out calls of `rt.fail.internal`. The stack's need adds its deepest path once more, and `rt.raw.state` gets a flag at +40 | The text can't be followed: question 1 | Which programs need too much stack |
| 2 | A module's path is shown as `geo/shapes.efe` (section 9) | `mod\geo\shapes.efe`, as the seed does | Byte for byte: question 2 | Every report from a module |
| 4 | With a cycle, a call more than 4 blocks deep is refused if it is *in a function on a cycle* (section 12) | Every call on a path counts, before and behind the cycle, with the sum in section 4 above | Otherwise a program runs on where the seed stops: question 5 | Which programs are refused |
| 6 | An op that isn't covered stops the backend at its place (section 3) | Not if it is in a function that `main` never reaches. A global always stops it | backend-4. Such a function never runs | Which programs are refused |
| 11 | Nothing on how `raw.s` joins the generated text (sections 7 and 11) | The backend cuts it into functions, adds padding, `end.<n>` and `.pdata`, and leaves out what isn't reached. `raw.s` has `.L1` to `.L999`, the backend `.L1000` and up | backend-5, question 3 | The form of `runtime/raw.s` |

**Postponed, with a visible difference** until increment 5:

| | The design says | The plan does | Why | Can be seen in |
|---|---|---|---|---|
| 7 | `error: cannot write to stdout: …` as in the seed (section 11) | Windows' error number in place of its text | Question 7 | stderr, after a failed write |
| 8 | Arguments for a `main` without a parameter: status 2 (section 9) | They are ignored | Question 8. The design has said so itself since ef51169 | The status and stderr |

**Postponed, without a visible difference:**

| | The design says | The plan does | Why |
|---|---|---|---|
| 3 | +8 of every object is the address of its type node (section 4) | 0 in constant texts until increment 3 | Question 4 |
| 9 | Done means that all three nets find nothing (section 12) | The second and the third. The first comes with increment 3 | It changes how counts are stored, and there are none to change |
| 10 | The backend gets the prelude's text (section 3) | From increment 4 on | Each function of the prelude is a built-in, or takes lists, maps or tensors |

**An error in the document:**

| | The design says | The plan does | Why |
|---|---|---|---|
| 5 | `and` and `or` are in increment 1 (section 12) | They are refused, like all tensors | They arise only for tensors |

### Known differences from the interpreter

Until increment 5, a native program differs from `efe run` in two ways:

1. **stdout can't be written** (departure 7), for example to a handle that may only be read. `efe run` ends its line with Windows' text, and a native
   program with the number: `error: cannot write to stdout: Windows error 5`. Both give status 2. The test has this line written down.
2. **Arguments for a `main` without a parameter** (departure 8). `efe run` stops with ``error: `main` takes no program arguments`` and status 2 (run). A
   native program ignores them. A test pins that too, so that it must be changed when increment 5 comes.

**What section 12 lacks,** and the plan proposes:

- the texts of an internal error and of refusals that aren't about one op (question 6);
- the flag at +40 of `rt.raw.state` (question 1);
- what a table without an entry looks like: one entry of zeros;
- the order of the functions in the text, and that numbers go by first use from the program's part on;
- a program without `main`: a refusal;
- refusals of what is no op: a global, and a type in a signature or a variable;
- an option for tests: a larger frame for a function. So the test with 65,968 bytes under calls has a frame that was enlarged, not one
  with 8,200 homes.

The plan touches none of the points that are still being corrected in the design: `sample`, `normal`, the types that enums
carry, and a write over a part that moved out.

### Questions about the design

For its author, through the lead. **Questions 1 to 4 have to be answered before the slice,** the others before their piece.

1. **The runtime's calls have a cycle.** A failed check in any runtime function calls `rt.fail.internal`. That prints with
   functions that have checks of their own: 16 of the 20 it reaches in the throwaway runtime (counted). Without those calls that
   runtime has no cycle.
   **Recommended:** departure 1. `rt.fail.internal` sets the flag first, and if it is set already, the process ends with 3 at
   once. *Or:* write it in assembly, without file and line.
2. **The path of a module.** **Recommended:** the entry's folder as typed, then `\` between the parts, on every system. *Or:* `/`
   everywhere, and a comparison that forgives the difference, which would hide real ones.
3. **How `raw.s` joins the text.** `.L1` in `rt.raw.write_file` would meet a `.L1` of the backend's, and each may be used once in a file.
   And nobody prints the stubs' `end.<n>` and `.pdata` entries. **Recommended:** departure 11, with the rules under "`raw.s`" above. *Or:* the
   file is copied whole, with its own labels and unwind entries written by hand.
4. **The type node of a constant text.** A node has flags whose numbers the design doesn't give, and nothing reads either before
   increment 3. **Recommended:** `.quad 0` until then. *Or:* the numbers of the flags now.
5. **Blocks: section 12 is narrower than section 9** (G2). Section 9 leaves the counter out if *no* call is more than 4 blocks deep.
   Section 12 looks only at calls in functions on a cycle, and says that it is the same rule. Two programs pass section 12 and stop in the seed with
   `too deeply nested: more than 5000 blocks`, after fewer than 1,000 calls (run): six functions with calls 200 deep before a recursion whose own call is
   4 deep, and the same six behind its base case. **Recommended:** the bound in section 4 above, with each cycle as one node of
   weight 0. *Or:* section 9's words, which also refuse a `main` that calls a small recursion from 5 blocks deep.
   Section 8's sentence on the call graph has the same two readings, and should say it for the stack too.
6. **Texts that are missing** (S1, S4, G1, G2). **Recommended:**
   - ``main.efe:3:5: the native backend can't compile `eq` on `str` yet``;
   - `main.efe:2:1: the native backend can't compile a global yet`, at the global's place;
   - ``main.efe:1:1: the native backend can't compile `list[str]` yet``, at the function's place, for its signature or a variable;
   - `main.efe:3:5: the native backend can't compile a call that could reach the limit of 1000 calls yet`, in the slice only;
   - `main.efe:3:5: this program could open more than 5000 blocks, and the native backend can't count them yet`;
   - ``main.efe:3:1: this program could need 70 MiB of stack, and a native program has 64 MiB: a call of `f` takes 72000 bytes``;
   - `runtime error: internal error in the native runtime, at runtime/output.efe:12`, then the program's place and notes as usual, status 3.
7. **Windows' text for an error of stdout** needs `FormatMessageW` and UTF-16 (R4). **Recommended:** the number until increment 5, as in
   `error: cannot write to stdout: Windows error 5`. What prints it can't go through the buffer's flush, or there is another cycle.
8. **Arguments of a program without a parameter for them** (R4). **Recommended:** increment 5.

There is no question for the owner.

## 6. Verification

Nothing is built, so only the plan's own figures could be checked. The probes are throwaway files in
`_lead\probes\backend\`: `cpu.py` (time), `gen_asm.py` (text to assemble), `rt\` (the throwaway runtime), `lines.py` (the estimate
of lines), `many.py` and `again.py` (starts), `which.s` (cases), `hole.py` and `mirror\` (blocks), `walk.py` (the bounds), `repeat.py` (all runs of the seed).

**Run in the seed,** always release 17c4f1f: the messages of 27 overflows, divisions by zero and conversions that don't fit, the reports of `down(1000)` and
of two functions that call each other, places with tabs, a byte-order mark, a lone CR and letters outside ASCII, the paths, globals, and the programs for
blocks. They agree with the design, but for the paths and question 5.

**To be repeated with a24b0b4.** That build wasn't there yet (`_lead\bin43\` is empty). `python repeat.py <efe.exe> <out.txt>` does all 83 runs and writes
one text. The one for 17c4f1f is `repeat-17c4f1f.txt`, so the two can be compared line by line. This comes before the slice.

**Not checked:** the design's listings, which its author ran; Linux and macOS; any timing on a quiet machine. The estimate of 4,700
lines counts the lines that the design's listings take for each op. The throwaway runtime was type-checked and lowered, and only its
arithmetic was run. It follows an earlier list of functions, not section 12's.

When the slice is there:

```powershell
cargo test -p efe_cli --test backend_text
cargo test -p efe_cli --test backend_run
```

## 7. Related Docs

- [The compiler's design](../self-hosting/compiler.md) and [the runtime](../self-hosting/runtime.md)
- `docs/self-hosting/backend.md` on `track/backend-design`, and its record, `2026-12-24-backend-design.md`
- The records of the assembler and the executable writer, `2026-12-24-assembler.md` on `track/asm` and
  `2026-12-24-pe-writer.md` on `track/pe`
- The contracts `assembly.md` and `object.md`, draft 7. The copies of the assembler and the writer on this branch are older
- `efe-ir 1`: `docs/ir/efe-ir-1.md` in PR 40

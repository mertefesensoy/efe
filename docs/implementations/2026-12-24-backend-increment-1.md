# The native backend, increment 1: the first executable

- **Date:** 2026-12-24
- **Status:** the plan and all 16 departures from the design are accepted by the owner. **The slice, S1 to S5, is built,** and an independent agent has
  checked it. Its findings are [worked in](#after-the-independent-check). The owner's outside review has passed the code up to 9f3a43e, so G1, R1 to R4,
  [G2](#g2) and [G3](#g3) as well. **[G4](#g4) and [G5](#g5) are built, and wait for the outside review.** With them, increment 1 is complete, but for [what is still open](#still-open-for-increment-1)
- **Scope:** `compiler/backend/`, `compiler/backend_check.efe`, `runtime/` without `runtime/math/`,
  tests `crates/efe_cli/tests/backend*`

The design is [`docs/self-hosting/backend.md`](../self-hosting/backend.md). It stood on `track/backend-design` while this was built, and is on `main` since PR 49. This was
planned against here at commit e8f7a4b, and built from 7a4ab81, which has this plan's changes too. **The version followed since the outside review is a4faeac** (before that, a5a481e and 394db8e), and for G2 and G3 it is 2aa2b39.
From there the scan for counts and the report's reads of `raw` are taken. Its rules for `# count` and for the functions of `count.efe` begin with increment 3. "Section 7" and the like mean its sections. This page
says what is built in which order, what later work can rely on, and how it is tested. It doesn't repeat the
design. **Every place where it departs from the design is in [one list](#where-the-plan-departs-from-the-design).**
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
| `compiler/backend_check.efe` | The driver: files in, the assembly text or one error out (S1). |
| `compiler/backend/names.efe`, `data.efe` | Names of the assembly text; constant texts, places, source lines, files, and the path of a module (S1). |
| `compiler/backend/facts.efe` | What isn't covered (S1). Its walk over the calls is replaced by `graph.efe`. |
| `compiler/backend/graph.efe` | The graph of calls and its cycles: which functions are reached, whether calls are counted, and the bounds for blocks and stack (G2). |
| `compiler/backend/body.efe`, `calls.efe`, `cut.efe`, `program.efe`, `runtime/fail.efe` | The counter and its error; the frame of each function; the need of stack, and its refusal (G2). |
| `compiler/backend/body.efe`, `scalar.efe` | One function: frame, ops, calls, `print`, `if`, cold blocks; `+` and `==` on `i64` (S1). |
| `compiler/backend/body.efe`, `scalar.efe` | Loops, variables, conversions, `!`, numbers of `u64`, and the runtime's own way to fail. Only the runtime's role has them (S2). |
| `compiler/backend/calls.efe`, `runtime/raw.efe` | The table of runtime functions, and what replaces a call of `raw` (S2). |
| `compiler/backend/program.efe` | `compile`: the program's functions (S1), then `_start`, what the program needs of the runtime, the unwind tables and the sections (S3). |
| `compiler/backend/cut.efe` | Cuts `raw.s` into functions, and checks its rules line by line (S3). Since the check also that Windows gets its 32 bytes. |
| `runtime/raw.s` | `copy`, three stubs for Windows, the runtime's variables and the buffer (S3). |
| `runtime/runtime.efe`, `start.efe`, `output.efe`, `print.efe` | Start and end, the buffer, printing (S3). |
| `runtime/report.efe` | The report of an error: frames, places, the source line, carets, help and notes (S4). |
| `runtime/wide.efe` | Exact sums of two words, and their decimal digits, in plain Efe (S4). |
| `runtime/fail.efe` | The message of `+` on `i64`, and internal errors (S4). |
| `compiler/backend/scalar.efe`, `body.efe`, `facts.efe` | All ops of increment 1 on `i64`, `u64`, `u8` and `bool`, each with its checks and reports in one table. `print` by type, `unreachable`, `str` as a value (G1). |
| `runtime/fail.efe`, `print.efe`, `wide.efe`, `compiler/backend/calls.efe` | The messages of all these checks, `u64`, `bool` and exact products (G1, for R1 and R2). |
| `crates/efe_cli/tests/backend_files/` | `ops.efe` and `flow.efe` with their goldens, and `numbers.efe`, every op on every pair of edges (G1, R1, R2). |
| `crates/efe_cli/tests/backend_common/mod.rs`, `backend_text.rs` | Lowers programs, runs the backend, the assembler and the writer in this process, and the tests for every system (S1 to S5): 26, and 30 since G1. Since the check: the eight bytes of the unwind record. |
| `crates/efe_cli/tests/backend_common/scan.rs`, `planted.rs` | The scan for counts, and its planted cases (S3). Its rules on `rsp` and `rbp` are those of a5a481e since the check. Since the outside review it also follows the ways through a function, and has all rules of a4faeac. |
| `crates/efe_cli/tests/backend_run.rs` | Runs programs on Windows, and compares them with the `efe` command: 13 tests (S3 to S5), and since the check three more, `reports_from_two_files`, `stdout_goes_out_after_each_print` and `writes_each_print_at_once`. 18 since G1. Each program has a limit of time, which is the 19th. |
| `crates/efe_cli/tests/backend_common/blocks.rs`, `backend_files/limits.efe`, `counts.s`, `tools/walk.efe`, `stack.efe` | Programs on both sides of 5,000 blocks and of 1,000 calls, a golden of a program that counts, and two tools for the bounds (G2). A third, `need.efe`, is part of `compile.efe` since G3. |
| `compiler/backend/body.efe`, `program.efe`, `backend_check.efe` | The stack probe, and `Input.options` with the frames that a test asks for (G3). |
| `crates/efe_cli/tests/backend_common/scan.rs`, `planted.rs`, `mod.rs` | Two rules more, on `N` and on the addresses that Windows gets, with their planted cases. A program of a test can have larger frames (G3). |
| `crates/efe_cli/tests/backend_text.rs`, `backend_run.rs`, `backend_files/frames.efe`, `probes.s`, `tools/compile.efe` | The tests of G3: see [there](#g3). |
| `compiler/backend/addresses.efe`, `program.efe` | The third net for counts: the addresses and objects that the runtime gives to `raw`, in every `compile` (G4). |
| `compiler/backend/read.efe`, `backend_check.efe`, `calls.efe` | Broken IR is shown with its place in the IR and in the source. A wrong or missing function of the runtime has a place too (G4). |
| `crates/efe_cli/tests/backend_text.rs`, `backend_files/addresses/`, `tools/addresses.efe`, `tools/compile.efe` | The tests of G4: see [there](#g4). |
| `compiler/backend/facts.efe` | `const` on `()` is covered. It was forgotten in G1, and G5 found it. |
| `crates/efe_cli/tests/backend_common/random.rs`, `mod.rs`, `backend_files/tools/ops.efe`, `backend_text.rs`, `backend_run.rs` | Random programs, and the stack walk (G5): see [there](#g5). |
| `crates/efe_cli/tests/backend_files/` | The slice's program, three goldens, and nine small tools in Efe for the tests (S1 to S4). |

Planned, in the order of the steps. What the table above has is written:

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

The last refusal existed only until G2. Another one, for large frames, was there until G3 brought the stack probes.

| Step | What | It is done when |
|---|---|---|
| S1 | `names`, `data`, `body` for `fn.add`, and every refusal | The golden text of `add`, one refused op of each kind, `print(4)`, and the four refusals above. For globals: one that prints, one that overflows, one that nothing uses, and one in a module. All on every system |
| S2 | Regions, variables, calls, cold blocks, what replaces `raw` | The golden text of a function with `if` and `while`. The whole text goes through `assemble` |
| S3 | `raw.s`, `_start`, unwind tables, `rt.start`, `rt.print.text` | A program prints constant text and ends with 0 |
| S4 | `rt.print.int`, `rt.fail.add_i64`, the report | Both cases of `slice.efe` equal the interpreter's stdout, stderr and status |
| S5 | The harness as described below, and the planted faults | The slice's tests pass, and every fault is noticed |

**After S5 the work stops.** A second agent checks the slice, and the owner has it reviewed in a draft PR. G1 and everything after it
wait for that.

### What the slice fixes for everybody after it

**The function everything goes through.** It is pure: no file access, no clock, no randomness.

```efe
// compiler/backend/data.efe
pub struct File { label: str; path: str; text: str; }

// compiler/backend/program.efe
pub struct Input {
    program: m.Module;
    runtime: m.Module;
    raw: str;                  // the text of runtime/raw.s
    files: list[data.File];    // the program's source files. The entry file's label is ""
    options: Options;          // for the tests. The driver gives `no_options()`
}
pub struct Options { frames: map[str, i64]; }   // the least `N` of functions of the program (backend-25)
pub struct Output { text: str; stack: i64; }    // `stack` is for the tests (backend-24)
pub fn compile(i: Input) -> Result[Output, str]
```

**This is what the code has.** For `options`, see "The large frame" below.

- It takes modules that `check.check` has accepted, and relies on what `module.efe` promises then.
- The result is one text in the assembly dialect. The same input gives the same text. With it comes the most bytes of stack that the program can need.
- An error is one line of text, `main.efe:12:5: why`, as in section 3 (backend-12).
- **What isn't covered is found first, by a pass of its own** in `facts.efe`. It goes through the globals, and then through the signature,
  the variables and the ops of each reached function, in the text's order. It gives a list, and `compile` reports the first entry. So
  nothing is printed for a program that is refused, and one place says what is covered. *Since G2 one refusal comes later:* the need of stack is known only when every
  frame is, so after all functions. The driver still writes no text then.
- A program without `main` is refused: ``main.efe: this program has no `fn main()` ``. `efe run` refuses it too.

**Roles.** A module's role comes from the field of `Input` it stands in. It is passed on as an argument,
`Role.Program` or `Role.Runtime`: to `names` for the prefix, to `calls`, which looks up a replacement for `raw` only in the
runtime's role, to `facts` for what is covered, and to `data` and `body` for places. Nothing in an IR file can set it, and no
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

- `calls.efe` holds them as a table, `CALLED`. A `Row` has the name, the types of the arguments and the type of the result, as the IR
  has them. **`compile` first compares each row with the runtime's IR.** So a signature that differs is an error on every system, and
  not a crash on Windows.
- **The table doesn't say which arguments a function takes, or whether it returns.** No function takes one so far, as a comment above the table says. *Planned
  with increment 3:* a column for it, together with the first function that takes an argument. That no `rt.fail.…` returns is known in `body.efe`,
  which prints an `int3` after the call.
- An op of a program whose `rt.fail` function isn't in the table yet is refused, like one of a later
  increment. So the runtime can't be behind the generator without a message.
- **Ownership:** every text of increment 1 is a constant with count 0. A `str` can be a parameter, a variable,
  a result and the value of an `if`, and nothing has to be counted. This ends with increment 3. **In the slice a program has a text only as an
  argument of `print`.** The other four are planned with G1.

**Counts.** No code of increment 1 reads or writes the first 4 bytes of an object. `count.efe` comes with
increment 3, and is then the only file that prints such an instruction. The second net of section 6, the
scan of the text, runs from the slice on, in the tests. The third, on the runtime's IR, is `addresses.efe` (piece G4), and the
runtime's code uses `raw.plain` from the start, as it asks. The first net needs a count to change, so it
comes with `count.efe`.

**Places** are those of section 9. `data.place(d, role, label, loc)` makes one, and equal ones only once.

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

- **A function is what the contract calls one:** all from its label `rt.raw.<name>:` to the next label that isn't local, or to where the
  file leaves `.text`. **After coming back to `.text`, the first statement must be a label that isn't local.** Anything else is an error with
  its line, because the contract would let the old function go on there. A test has a file for each case: an instruction, a local label, and a new
  function.
- It has the common prologue, then at most one `sub rsp, N`, with `N` a multiple of 16 up to 4,080. The backend checks that.
  *Planned with G2:* `cut.efe` gives the `N` of each function along, for the stack's need.
- **A function that calls Windows has an `N` of at least 48:** Windows may write to the 32 bytes from `rsp` on, and the function's place stands above them. No
  instruction but those of the prologue and the epilogue names `rsp` or `rbp` outside of an address, and a `jmp` goes only to a label `.L…`. All three are checked as well (backend-20). A
  `lea` that takes a wrong address in the frame passes here, and the scan finds it.
- The backend adds the padding, the label `end.<n>` and the entry in `.pdata`, as for its own functions. The file has none of them.
- One that isn't reached isn't printed. One of them may call another, and that reaches it too. It may call no function in Efe (backend-14).
- Functions, variables and constants are all called `rt.raw.<name>`, since a `const.3` could meet one of the backend's.
- Its local labels are `.L1` to `.L999`, each once in the file. The backend's own start at `.L1000`.
- What stands outside `.text` is copied whole. `.text` holds no data, here and in generated code.
- A mistake in the file stops the backend with the file's line. The scan for counts reads all of it, not only what is printed.

### Tests

**On every system** (`backend_text.rs`):

- goldens of the program's part of the text, and the same text twice in one process;
- refusals, each with its exact message;
- the scan for counts, with the ways through each function, on `raw.s`, on the whole text of `slice.efe`, and on the goldens `slice.s` and `calls.s`. On Windows also on the whole text of each
  program that a test runs, before the test changes it. **Not on `regions.s`:** it has `raw.frame()` in a function of the test's own, so it isn't the text of a program;
- one whole text through `assemble`: no error, nothing from `object.broken`, one entry in `.pdata` for each
  function, from its label to its own `end.<n>`, and the eight bytes of the record in `.xdata`. **Only this test can notice** a function without an entry, an
  entry that ends too early, or a record that names another register: the writer refuses broken records, but can't know which functions there are or what they do;
- `wide.efe` in the interpreter, against Rust's `u128`;
- every IR golden of `crates/efe_ir/tests` through `compile`. It must give a text or a refusal, and never stop the interpreter. Only 22
  of the 41 have a `main`, and 10 have a global (counted), so `compile` alone would look at few ops. Therefore the test also asks
  the pass above for its whole list, with every function counted as reached.

**On Windows** (`backend_run.rs`): the program's stdout, stderr and status against those of the `efe` command that
Cargo built (`CARGO_BIN_EXE_efe run`). Nothing expected is written down by hand, **but for these results,** where the interpreter has
another one or none:

- the [known differences](#known-differences-from-the-interpreter): the text of an error of stdout, arguments that `main` doesn't take, the status when stderr can't be
  written, with and without a stdout, and the status after a reader has gone;
- the three internal errors of a runtime with a fault put in;
- the four tests whose stub in `raw.s` is changed, so that Windows seems to answer something else: `writes_in_small_parts`, `stops_if_nothing_is_written`,
  `runs_without_stdout` and `ends_quietly_without_a_reader`.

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
minutes in a debug build. Therefore an option can give a function, by name, a larger frame than it needs. One
program then has frames of 4,080, 4,096, 36,848, 36,864 and 65,968 bytes. This shows that the probes are right for such a frame. It
doesn't show that the size itself is computed right. A function that really has more than 500 homes tests that, and in
release two programs that really need 65,968 and 65,904 bytes, by a call with thousands of arguments. If `_start`, `main` and the runtime need more than what 65,968 bytes leave, the
test takes the largest frame that the backend accepts.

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
| G1 | `i64`, `u64`, `u8`: `+ - * / %`, `neg`, `not`, comparisons, conversions among the three. `bool`: `==`, `!=`, `!`. What so far only the runtime has: `while`, variables, and an `if` with a value. `str` as a parameter, a variable, a result and the value of an `if`. **`unreachable`,** which stands behind an `if` whose arms both return, and with it an `if` on `never`: the slice refuses it with ``can't compile `if` on `never` yet`` | `values`: each op for each type at 0, 1, the edges and beside them. Goldens: one function for each op and type. For `unreachable`: both arms return, one of them returns, and the same inside another `if` and at the end of a loop |
| R1 | `uint`, `bool`, `()`, labels, an empty `print` (the slice refuses it with ``can't compile `print` without a value yet``), text with quotes, tabs, NUL and letters outside ASCII | `values` |
| R2 | Every message of section 12's table, with its hint | `stops`: each op and type on both sides of each limit. For products also both sides of 2^127, and the largest one |
| R3 | The report, where `reports` and `reports_from_two_files` don't have it yet: tabs, wide letters, an expression over several lines, CRLF, a lone CR, a byte-order mark, gutters of one to three digits, modules, 0, 1, 10, 11 and 12 callers. With 11 the last line is `= note: and 1 more call`, without the `s`, and with 12 `and 2 more calls` (run). An internal error, from a runtime with a fault put in for the test, and a second one while the first is reported | `stops`, `modules`, `calls` |
| R4 | Writing: more than the buffer holds, a closed pipe, no stdout, one that can't be written | `values` and `stops`, with the handles that the test gives them |
| G2 | The call limit, and when it isn't counted. The refusals for blocks and for the stack, for which `cut.efe` gives the `N` of each function in `raw.s` along, both with the one walk over the call graph that section 4 describes | `calls`: `down(999)`, `down(1000)`, two functions that call each other, `main` calling itself, directly and through another function. "Blocks and stack" below |
| G3 | Stack probes, up to eight pages and as a loop. The field `options` of `Input`, by which a test gives a function a larger frame | The owner's list of 2026-12-25: the scan refuses an `N` that isn't a multiple of 16, and one or two missing pages; the text of the largest frame goes through the scan; `N` of 4,080, 4,096, 36,848, 36,864 and 65,968 under 900 and more calls; real programs just under and just over 64 MiB. Without the probes it must crash. Every `sub rsp` in `raw.s` is at most 4,080 |
| G4 | The third net for counts | The accepted and the refused functions that the design's author used, and the real runtime |
| G5 | Unwind tables under load, and generated programs | A stack walk with `RtlCaptureStackBackTrace` from 60 calls deep names the right functions. Random programs, as cases of one `.exe`, against the interpreter, and more of them by hand in release through `heavy.sh` |

**G4 in detail** (written before its code):

- **A file of its own, `addresses.efe`** (backend-26). It has one row for each function of `raw` in the design, with the parameters that are addresses, whether the first one is the object itself, and
  whether the result may be an object. **The rows of later increments are there already,** because the design's cases use them. That lets none of them in: `calls.efe` still refuses a function that it doesn't know.
- **It gives all refusals, each with its place,** in the order of the text, and `compile` shows the first. So the cases can be functions of one module, one in a line.
- **How it judges an address:** the start is the leftmost term of the chain of `+`. A number or a `-` there is refused, and so is any op but a variable, `raw.load64` and a call of a function that is no load. The constants of
  the chain are added up, and 4 or more counts as 4, so no `u64` is too large for it. If they are less and the start is a parameter, that parameter becomes an address of this function, and its callers are
  looked at again. That goes on until nothing is added. The object itself works the same way.
- **What starts neither with a parameter nor with an op's result,** such as the number of a `for` loop, is refused as a start and as an object. The design's text allows neither, and its model lets the first pass.
- **When it runs:** in each `compile`, over the whole runtime and not only what the program reaches. **The order of errors:** the program's IR as the reader sees it, the runtime's as the reader sees it, what the program has that isn't covered,
  `raw.s`, the runtime's signatures, the third net, what the runtime has that isn't covered, and last the program's stack, which needs the runtime. So a program's own error comes before any of the runtime's, except for the stack.
- **A place for every refusal of the runtime.** A wrong signature and an unknown function of `raw` have none today. They get the function's line. A function that isn't there gets its file.
- **What the reader refuses:** the driver shows the place in the IR file, and on a second line where that comes from, as in `runtime/output.efe:20:31`, for both files. It reads it off the end of the IR's line, because after a parse error there is
  no module to ask. A line without a place, such as `yield`'s without one or the end of the file, has only the first.
- **Tests, on every system:** the design's right files and its 89 planted cases with the message of each, in a file that may not call `plain`, `numbers`, `fresh` and `link`, and in one that may; its 17 uses of `raw.frame()`; the real runtime, which
  passes; and faults in the real runtime's files, through `compile`, because the lists of files there are not those of the cases. The driver with a broken program, a broken runtime, and both.
- The design's model (`net.py`) accepts today's runtime with today's list of entries (run before this was written). Without `output` in the list for `plain` it refuses four functions.

**G5 in detail** (written before its code):

- **The generator is Rust, `backend_common/random.rs`.** It has its own random numbers, computes only with `u64`, and has no map, no time and no path. Each number in a program has its type written down, and none is a literal of 2^63.
- **A program** has functions with random parameters and results, in the entry file and in a module. A function can call only earlier ones, except for one cycle of one to three functions. Most operands are first
  brought to a range where nothing fails, and some are not. `main` picks one case by number, as in the tests so far. **The errors are dealt, not hoped for:** each kind gets its case, with random operands and a random place.
- **Kinds of errors:** `+`, `-` and `*` on `i64`, `u64` and `u8`, `-x` on the three, `/` of the smallest `i64` by -1, `/` and `%` by zero on the three, the four conversions that can fail, and the limit of calls: 24.
- **The recursion** opens a number of calls that the generator knows. Two cases go to exactly 1,000 and to 1,001. A function on the cycle has a call with over 500 arguments, so its frame is a real one above a page.
- **On every system** (`backend_text`): the source of each fixed seed has a checked-in hash. The interpreter runs every case in this process, and each kind of error has to occur, and both sides of the limit. The ops in what `main` reaches have to be all of the
  list in `facts.efe`, which is compared with section 12 once by hand. `unreachable` can only be printed, not run. The backend compiles the programs, and the scan finds nothing.
- **On Windows** (`backend_run`): every case, natively against `efe run`. The programs are not compiled and scanned twice there.
- **A failure prints the seed and the program,** whatever fails: lowering, the backend, the scan, the assembler, a case or the time limit. `EFE_SEEDS=100..140` runs others in place of the fixed ones. So there is no new ignored test, and CI's step for the large
  tests stays as it is.
- **The stack walk:** `fn walk()` becomes a function that calls `RtlCaptureStackBackTrace` and writes the addresses out. The test finds each one's function in the `.pdata` of the `.exe` and compares the names with the calls that are open.
- **Time:** at most 25 s more here in debug, for both files together.

**G1, R1 and R2 in detail** (written before their tests):

- `scalar.efe` gives for each op a `Code`: the lines, and for each check that can fail the report and what goes to it. `body.efe` adds the cold blocks from that list.
  So which report belongs to which op stands in one table, and `can_fail`, which finds the runtime's own calls, asks the same table.
- The code that G1 prints calls the reports of R2 and the printing of R1, and `calls.efe` refuses a runtime without them. So the functions of the runtime come with G1, and
  R1 and R2 are their tests.
- **One program for all numbers,** `numbers.efe`, and so one `.exe` instead of the planned two (`values` and `stops`). It has a list of edges for each type.
  Case 0 prints each result that fits, for each op and each pair of edges. Every other case computes one result that doesn't fit. The program itself decides what fits, with
  the same ops. Rust computes it in 128 bits, counts the lines of case 0, and gives the numbers of the other cases. So no pair can be left out unseen.
- `ops.efe` is the golden with one function for each op and type, `flow.efe` the one for `unreachable`, `if` and `while`, variables and `str`. `numbers.efe` runs `flow.efe` too.
- The words of a product are checked against 128 bits in `wide_numbers`, on every system.

**G2 in detail** (written before its code):

- **A file of its own, `graph.efe`** (backend-23), has the call graph, its cycles, and the three bounds: whether calls are counted, blocks, and stack. `facts.efe` keeps what is
  covered. The cycles come from two searches (Kosaraju's way), so a call always goes to a group with the same number or a higher one, and one pass from the last group to the first
  finds the heaviest path. The old walk, which refused each cycle, goes away.
- **The counter:** `add`, `cmp` and `jg` behind the prologue of each function of the program, and `sub` before each `ret`. The cold block calls `rt.fail.calls()`, which is new in
  `fail.efe`. A program without a cycle and with no chain of 1,000 calls has none of that, so the five goldens so far may not change by a byte.
- **The stack:** `body.add` notes the `N` of each function, and `cut.efe` that of each function in `raw.s`. The need is computed when all of them are printed. The runtime is one
  more graph, and its functions weigh their frames.
- **The stack's refusal can only be tested with numbers in G2.** Without stack probes, 1,001 frames are at most 4.1 MB, and no real
  program comes near 64 MiB. Programs with a wide `main` or large frames come with G3.
- **Tests on every system:** the bounds on graphs given as numbers, with the table below on both sides; random graphs against the exact maximum over all chains of up to 1,000 calls
  (1,001 frames), which Rust computes call by call; the depths read off real programs; one golden of a program that counts.
- **Native tests:** `limits.efe`, with 999 and 1,000 calls below `main` in each way to recurse, a call given back on each way out of a function, and errors at 500, 999 and 1,000 open
  calls. Of the table below, programs on both sides for a recursion with its call 4 and 5 deep, for exactly 5,000 blocks along a chain, and for a path that stops early. The accepted
  ones run in both, the refused ones run in the interpreter and are refused by the backend.
- `fn.which` of the native tests is replaced by a function that reads the case. It has to count itself if the one it replaces did.

**G3 in detail** (written before its code):

- **The probe** is one function in `body.efe`, `probe(n, label)`, printed between `mov rbp, rsp` and `sub rsp, N`: nothing below 4,096, one store for each whole page up to 36,848, and
  from 36,864 on the loop. The runtime's functions in Efe go the same way.
- **`options` in `Input`** has one field, `frames`: the least `N` of a function of the program, by its name (backend-25). The driver gives none.
- **The scan** gets two rules: `N` is a multiple of 16; and a stub gives Windows only an address above the words that it passes on the stack, so `[rbp - n]` with `n` from 16 to `N` less 32,
  and less 8 more for each argument after the fourth. The second is the design's table in section 6.
- **Text, on every system:** the lines before `sub rsp, N` for `N` of 4,080, 4,096, 8,192, 32,768, 36,848, 36,864 and 65,968. The whole text of the native test, through the scan, and then with
  a fault planted in it: an `N` that isn't a multiple of 16, a loop with one page missing and with two.
- **Native, in every run:** `frames`, five recursions with an `N` of 4,080, 4,096, 36,848, 36,864 and 65,968, each with 1,000 calls open, and the report of the 1,001st from each. The same program
  without its probes has to crash. A program that needs exactly 2^26 bytes runs down to the report of its 1,001st call. With 16 more it is refused.
- **The stack's refusal, from the source to the message:** one large frame before the recursion, on it, and behind it, and a wide `main` that calls itself and one that calls it through `again`.
- **Real programs,** whose frames are that large without the option, in one more ignored test, `real_frames`. **A call with thousands of arguments makes them cheap:** they stand in the caller's frame, and each
  is two lines of code, where a home for a sum is about ten. CI's release step runs that test by itself.
- **Is there room?** By G2's numbers the runtime needs 2,016 bytes and twice 1,696, together 5,408. 65,968 leaves 10,304 for that, `_start` and `main`. So 65,968 should be accepted.

**Blocks and stack,** on both sides of the refusals:

| Program | The seed (run) | The backend must |
|---|---|---|
| A recursion with its call 4 blocks deep, and one 5 deep | 1,000 calls; 1,000 calls | Accept it, up to the call limit; refuse it |
| A call 5 deep without a cycle, and one 5 deep in `main` to a recursion with its call 4 deep | Run, the second up to 1,000 calls | Accept both |
| Six functions with their calls 200 deep, and **then** a recursion `f(990)` with its call 4 deep | Stops at 5,000 blocks | Refuse it |
| **The mirror:** `f(990)` with its call 4 deep, whose base case calls six functions with calls 200 deep | Stops at 5,000 blocks | Refuse it. With `f(900)`, which the seed runs, as well: the backend doesn't know `n` |
| **A helper that is called from 5 blocks deep** in `f`, whose own recursive call is 1 deep | Runs: `f(990)` | Accept it: the bound is 1,005 |
| The mirror with five such functions, so a bound of exactly 5,000. One of them 201 deep, so 5,001 | Run; runs | Accept it; refuse it |
| 25 functions without a cycle, with 5,000 blocks and with 5,001 | Runs; stops | Accept it; refuse it |
| **The deepest block behind the last call:** 24 functions with their calls 200 deep, then a last one that calls `small()` at depth 0 and has 200 nested blocks without a call, and the same with 201 | Runs; stops at 5,000 blocks | Accept it; refuse it |
| Large frames before a recursion, inside it, and behind its base case, each just below and above 64 MiB | It has no such limit | Accept it; refuse it |
| **A wide `main` that calls itself,** with a frame of 65,888 bytes, and with 66,000 | Stops at 1,000 calls | Accept it, and the program ends with the seed's report and status 3; refuse it |
| **A wide `main` that calls `again`, which calls `main`,** with the same two frames | Stops at 1,000 calls | The same |

**How `main` gets its frame.** In Cargo by the option for tests, since both sizes take minutes in a debug build. Once by hand, in release, as real programs: a
`main` with 8,200 values, which is accepted, and one with 9,000, which is refused, each calling itself directly and through `again`. All four stop at 1,000
calls in the seed (run, `wide\`). **Their values have to be computed,** as in `let v1 = v0 + 1;`. A `let v1 = 1_i64;` is only a `const` in the IR, which has no
home, so 9,000 of them give a small frame, and accepting that program is right. 65,888 leaves 24,448 bytes for the runtime, and 66,000 is
too much with any runtime. The exact edge, 2^26 bytes and 16 more, is tested with numbers.

The programs with 1,000 and more `if`s have thousands of lines of IR, up to minutes in a debug build. So the walk takes a small description
of the call graph: for each function its frame, its deepest block, and the depth and target of each call. The tests in Cargo give it these
numbers directly, and small real programs check that the numbers are read off the IR correctly. The large programs run once by hand, in
release.

**For G3, from the check of a4faeac** (`_lead\reviews\backend-70000e2.md`, which found the rules on stack probes right). All of it is in [G3](#g3):

1. **`N` is a multiple of 16,** as a rule of the scan, with 4,095, 8,191 and 40 as planted cases. Before, it took `sub rsp, 4095` without a probe, and then the next call can
   skip a page. The backend rounds `N` up, so it never prints one.
2. **No store below 4,096, `N` / 4,096 stores up to 36,848, and from 36,864 on the loop.** Both of the last numbers are in the texts and in the frames that the tests use.
3. **The native test doesn't notice a loop that ends one or two pages early,** because the guard area has three pages (run by the checker). So the text of that test goes through
   the scan as well, and the planted fault "one page too few" has to be caught there.
4. **A stub that calls Windows:** `N` is at least 48, and 8 more for each argument after the fourth, rounded up to 16. The `n` in `lea rX, [rbp - n]` is from 16 to `N` - 32, less
   8 for each argument after the fourth. So the result lies above every word at `[rsp + n]`. `write_file` has 64 and is right. Before, the scan took `[rbp - 64]` with an `N` of 64.

5. **Planted faults for the scan** (from the owner): an `N` that isn't a multiple of 16; and the largest frame with one page missing, and with two, each as a whole text made
   from that of the native test with 65,968 bytes.

G2 and G3 are reviewed one by one, so the commits of G2 hold nothing of G3.

**For G3, to be checked first:** a frame of 65,968 bytes leaves 10,304 bytes for `_start`, `main` and the runtime. Homes aren't shared, and the path of
`rt.fail.internal` counts twice, so the runtime may need more. Then the test takes the largest frame that is accepted. *(It fits: 65,968 is accepted.)*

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
- in the cutting of `raw.s`: an instruction after coming back to `.text` is taken without a word;
- in the runtime: status 0 after an error; no flush before the report; a tab in the padding as a space; the help line after
  the notes; the buffer's last byte lost.

In G2 also: the walk ends at the recursion; the path stops only where nothing is called; a call that leaves a cycle weighs nothing; a call that leaves a cycle counts for `c`; the simple bound
for the stack leaves out `main`; `F` leaves it out; 1,000 in place of 1,001.

### What stops the backend in increment 1

An op is covered for certain types: `eq` on `i64` is, `eq` on `str` isn't before increment 3. So the check is by op *and*
type. Some things that look simple belong to a later increment:

- **A variable without a type of its own holds a weak number.** `let k = 10; print(k);` is an `{integer}`, and
  `let a = 3; f(a)` has an `adapt`. Both are increment 2. So test programs and the runtime write `let k = 10_i64;` or an
  annotation. `let mut i = 0; while i < n` with an `i64` `n` is an `i64`, and fine (all three seen in the IR).
- **So is a bare number in `print` or in a conversion:** `print(4)`, `print(n: 4)`, `u8(300)` and `u64(-1)` are refused (seen in the IR). Tests write
  `print(4_i64)`, and `let x: i64 = 300; u8(x)`, which gives the same message (run). One test checks that `print(4)` is refused.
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
or themselves, are on one cycle, and two cycles that share a function are one. **In the walk each whole cycle is one node.** The walk looks for
the heaviest path from `main`: before, through and behind the cycles. **The path may stop at any function it reaches, also one that calls others, and
that last function adds its deepest block.**

*Blocks.* An open call keeps the blocks around it open. A call **stays on a cycle** if caller and callee are on the same one.

- `c` is the depth of the deepest call that stays on its cycle, or 0 without one.
- `B` is the heaviest path. **Every call on it that doesn't stay on a cycle weighs its depth:** the calls of functions outside of cycles, before and
  behind a recursion, and those that leave a cycle. The last function adds its deepest block. If the path stops at a cycle, that is the deepest block of
  any function on it.
- `m` is the depth of the deepest call anywhere, and `b` the deepest block anywhere.
- **The program is accepted if the smaller of `1,000 · c + B` and `1,000 · m + b` is at most 5,000.** Otherwise it could need the counter, and is
  refused until increment 2.

Why that is enough: at most 1,000 calls are open besides `main`. A call that doesn't stay on a cycle is open at most once, and all the open ones of
that kind lie on one path, so `B` has them. Each of the others is at most `c` deep. The second bound with `m` = 4 and `b` = 1,000 is section 9's rule,
so whatever section 9 accepts is accepted here. Without a cycle, the first is the exact number.

*The stack probe.* Windows gives the stack page by page, when the area just below what it has given is touched. An access far below that ends the program. The rule here is the strict one: no step is longer than a page of 4,096 bytes. With `p = ⌊N / 4096⌋`, the probe touches `rbp - 4096·k` for `k` from 1 to `p`. `push rbp` has touched
`[rbp]`, so each step is exactly one page. Below the last store, `N - 4096·p` is at most 4,080, since `N` is a multiple of 16, and the next `call` writes 8 bytes below `rsp`. So no step is longer than 4,088 bytes there,
and a frame without a probe has the same bound. With an `N` of 4,095, the next `call` would write 4,103 bytes below `rbp`, more than a page. That is why the scan wants the multiple of 16.

*Stack.* The need is `F + P + D + 2^20` bytes, at most 2^26. A frame is `N` + 16 here.

- `F` is the frames of `_start` and `main`, once, for the call from `_start`.
- `P` is the smaller of two bounds:
  - 1,001 times the largest frame of any function **that is called, `main` included if anything calls it;**
  - 1,001 times the largest frame on a cycle, plus the heaviest path, where a function outside of cycles weighs its frame, and `main` nothing. No
    block is added here.
- `D` is the runtime: its deepest path without calls of `rt.fail.internal`, plus twice the deepest path that starts with it. See departure 1.
- It is 1,001 because the call that is refused has its frame already.

Both are upper bounds. They can refuse a program that would just fit, but never accept one that wouldn't.

**Checked with a model** in Python (`walk.py`), now written from these words: 60,000 random call graphs of up to 6 functions, with a limit of 7 to 30
calls, against the maximum over all chains of calls. `main` was on a cycle in 19,538.

| Words | Blocks too low | Stack too low |
|---|---|---|
| **These** | **0** | **0** |
| This plan at 6a4814f, with "the largest *other* frame" | 0 | 11,048 |
| The new `c`, but a call that leaves a cycle weighs nothing | 865 | 0 |
| The path only up to the recursion | 2,305 | 2,370 |
| The path stops only where nothing is called | 4,127 | 0 |

- Without a cycle, both were exact in all 35,194 graphs.
- The new `c` lowers the needless refusals for blocks from 3,890 to 2,850, of 48,068 graphs that fit.
- **The model of 6a4814f didn't show the second row.** It counted a `main` that is called, but the text didn't, so it checked something else than
  what was written. The owner and the checker found that.
- The coordinator's model (527,000 graphs) and the checker's agree. All of them show that the definitions are right, not that the backend
  follows them.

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

**Decisions while the slice was built:**

- **backend-10. The backend has a list of what it covers, for each role, by op and type,** and refuses the rest before it prints anything. An op that is
  on the list but has no code is an error of its own, "bug in the native backend", so it can't vanish from the text.
- **backend-11. The bound for blocks is in the slice already,** for call graphs without a cycle: the heaviest path, which may end at any function. The plan had
  it in G2. Without it, the slice would accept 25 functions with calls 200 deep and run on where the interpreter stops. G2 adds the cycles.
- **backend-12. `compile` gives the text or one line of error text,** not a struct with a place. Nobody needs the place by itself.
- **backend-13. `facts.type_texts` gets the text of every type from the reader's printer,** by printing one function with a parameter of each type. The
  printer keeps its own function private, and that file isn't ours to change. *Better:* make `type_texts` in `compiler/ir/print.efe` public.
- **backend-14. `cut.efe` is a file of its own,** and strict: it wants the prologue and the epilogue spelled in one way, takes only calls of Windows and of `raw.s`
  itself, and stops at the first line that breaks a rule. A `call rt.…` of a function in Efe, which the plan allowed, is refused: no stub needs it, and the check for a cycle in the
  runtime doesn't see such a call.
- **backend-15. When stdout goes out is decided in one function,** `line` in `output.efe`: at the end of each `print`, in one write if it fits the buffer. The owner
  decided that on 2026-12-25. Before, it went out when the buffer was full, before a report, and at the end. Why, and what it costs, is under
  [Each `print` goes out at once](#each-print-goes-out-at-once).
- **backend-16. While an error is reported, the handle of stdout in the runtime's variables is 0.** That tells `flush` that nothing more can be said if
  stderr can't be written. A comparison of both handles wouldn't do, since a parent process can give one handle for both.
- **backend-17. An exact result has a sign and 128 bits,** as two words and nine digits at a time (`wide.efe`). A sum of two `i64`s needs 65 bits: -2^63 - 2^63 is -2^64.
  G1 will need the full width for products, and the test compares it with Rust's `u128` already.
- **backend-18. One `.exe` serves all cases of a program.** After the scan and the check of the unwind entries, the test replaces `fn.which` with a body that reads the case's number from the
  environment. That body is the only code in a native test that the backend didn't print.

**Decisions after the independent check:**

- **backend-19. The scan asks two things about the stack that section 6 doesn't spell out.** An operand from `rsp` stands only behind the `sub rsp, N`, because before
  it `[rsp]` is the saved `rbp`. And the lines of the epilogue stand together, `lea rsp, [rbp]`, `pop rbp` and `ret`, without the first only in a function without an `N`: after
  the `lea`, `[rsp]` is the saved `rbp` again. Section 6 says that an operand from `rsp` lies within the function's `N` bytes, so this follows from it. But the model of
  the design's author takes `mov qword ptr [rsp], rax` in both places (run, `rsp_hole.py`).
- **backend-20. `cut.efe` refuses what a stub could do wrong without a test noticing:** less than 48 bytes in a function that calls Windows, a copy of `rsp` or
  `rbp` by `mov`, and a `jmp` to anything but a local label, by which a stub could reach Windows without a call. It doesn't look inside an address, so `lea rax, [rbp + 8]` is left to the scan. *The other choice* for the 48 bytes was a rule of the scan. But the
  scan is a test, and `cut.efe` runs whenever the backend does.
- **backend-21. One table has an op's code, its checks, and their reports** (`Code` in `scalar.efe`). `body.efe` adds the cold blocks from it, and `can_fail`, which finds the calls of
  `rt.fail.internal`, asks it too. *Instead of* a second list of ops that can fail, which could differ from the first.
- **backend-30. The stack walk replaces `fn.walk` in the finished text,** as the cases do with `fn.which`. So the backend needs no option for it, and the walk stands in a frame like any other. *The other choice* was a stub in `raw.s` that only a test
  calls.
- **backend-29. The random programs are made in Rust, from fixed seeds, with a checked-in hash of each,** and `EFE_SEEDS` gives other seeds. *Instead of* checked-in programs: git may change a line end or a byte-order mark, and both are in the programs on purpose.
  *Instead of* one more ignored test: CI's step for the large tests would have run it by itself, for minutes.
- **backend-28. The place behind an error in IR is read off the end of the IR's line** (`read.efe`). After a parse error there is no module that could be asked. A line that has no place gives only the first line of the message.
- **backend-27. The third net refuses more than the design's model in two cases.** An address that starts with the variable of a loop or of a pattern, and an object that is one: the design's text allows neither, and its model lets the first pass. And a function of `raw`
  without a row is refused where it is declared, not only where something calls it.
- **backend-26. `addresses.efe` is a file of its own, and has the rows of later increments already.** The design's cases use them, so they could be taken over unchanged. No program gets them by this: `calls.efe` still refuses a function that it doesn't know.
- **backend-25. `Input.options.frames` gives a function of the program a larger frame than it needs,** by its name. It is a struct with one field, because the owner accepted "options for tests"
  as departure 13, and the driver passes an empty one. It can only make a frame larger, so no option can break a program.
- **backend-24. `compile` gives the need of stack along with the text.** Only a test reads it. *The other choice:* nothing, and then a wrong frame in the runtime's part would stay
  unseen until G3, because no program before that comes near the limit.
- **backend-23. The call graph is a file of its own, `graph.efe`.** `facts.efe` had it, together with what is covered. The two share nothing but the module, and the graph is also used
  for the runtime's stack, whose functions partly come from `raw.s` and not from a module.
- **backend-22. `rt.print.boolean`, not `rt.print.bool`.** In a file with a function `bool`, the name no longer means the type, so its own parameter couldn't have it.

### Where the plan departs from the design

**The complete list, compared with `backend.md` at e8f7a4b,** the text that the outside review and its five changes stand on. **The owner accepted
all 16 on 2026-12-24,** without a further outside review. Nothing here changes the language or a calling convention. The numbers 1 to 11 are those of earlier versions.

**Changes of the design**

| | The design says | The plan does | Why | What a user can see |
|---|---|---|---|---|
| 1 | The runtime's call graph has no cycle, and the backend checks it (sections 6, 8, 11) | The check leaves out calls of `rt.fail.internal`. A flag at +40 of `rt.raw.state` marks that one is being reported. A second one writes one constant text to stderr and ends with status 3. The stack's need counts the path of `rt.fail.internal` twice | It prints with functions that have checks too, so no runtime could meet the rule | Only a fault in the runtime itself: a report, and always an end with status 3 |
| 2 | A module is shown as `geo/shapes.efe` (section 9) | `mod\geo\shapes.efe`: the entry's folder as typed, then `\` between the parts, on every system | Reports are compared byte for byte, and the interpreter prints that on Windows | The path in every report from a module, now as in the interpreter |
| 4, blocks | Without a counter, no call may be more than 4 blocks deep (section 9), or none in a function on a cycle (section 12) | The walk of section 4 above: accepted if the smaller of `1,000 · c + B` and `1,000 · m + b` is at most 5,000 | By section 12, `f(990)` with its call 4 deep, followed by six functions with calls 200 deep, runs on where the interpreter stops | Which programs are refused until increment 2. A few of them would have run. None runs on in silence |
| 4, stack | The largest frame of `main`, plus 1,001 times the largest *other* frame, or a sum by the call graph (section 8) | The same walk, with `_start`, with `main` among the functions that are called if anything calls it, and with the path behind a cycle | A `main` with 9,000 computed values that calls itself needs 72 MB. By the design's words it is accepted with about 1.2 MB, and then crashes. The checker saw that with such a frame, written by hand | Such a program is refused when it is compiled, and doesn't crash without a message |
| 6 | An op or a type that isn't covered stops the backend at its place, wherever it stands (section 3) | Only in functions that `main` reaches, and only those are printed: first `_start`, then the program, the runtime and `raw.s`. Two things that no op shows are refused too: **any global,** and a type in the signature or a variable of a reached function, which includes type parameters and sizes of its own | The other functions never run. A global always runs before `main`, also an unused one, so skipping it would give a wrong program | A program compiles although a function that it never calls isn't covered. One with a global is refused until increment 2 |
| 11 | Nothing on how `raw.s` joins the text | The backend cuts it into functions, as under "`raw.s`" in section 3 above: names `rt.raw.<name>`, labels `.L1` to `.L999` there and from `.L1000` on in generated code, padding and unwind entries added, unreached functions left out. A function ends at the next label that isn't local, or where the file leaves `.text`. It has the common prologue and at most one `sub rsp, N`, up to 4,080, and the backend checks that | Both files would use the same labels, and nobody would print the unwind entries | Nothing |
| 12 | One text, for an op that isn't covered (section 3), and none for an internal error | The texts right below this table | They were missing | These texts |
| 13 | Nothing on the backend's options for tests | One option that gives a function, by name, a larger frame than it needs. So the tests with 65,968 bytes, and with a wide `main`, have enlarged frames. Real ones run once by hand | A real frame of that size takes minutes in a debug build | Nothing. The driver doesn't offer it |
| 14 | Nothing on a table of places, lines or files without an entry | It gets one entry of zeros | The contract asks for bytes behind every label | Nothing |

`c`, `B`, `m` and `b` of departure 4, and `F`, `P` and `D`, are defined under "One walk over the call graph" in [section 4](#4-mathematical--statistical-details).
Those definitions belong to this list.

**The texts of departure 12:**

- ``main.efe:3:5: the native backend can't compile `eq` on `str` yet``. For `print(4)` it is `const` on `{integer}`;
- ``main.efe:1:1: the native backend can't compile `list[str]` yet``, at the function's place, for its signature or a variable;
- `main.efe:2:1: the native backend can't compile a global yet`, at the global's place;
- ``main.efe: this program has no `fn main()` ``;
- `main.efe:3:5: this program could open more than 5000 blocks, and the native backend can't count them yet`;
- ``main.efe:3:1: this program could need 70 MiB of stack, and a native program has 64 MiB: a call of `f` takes 72000 bytes``;
- `runtime error: internal error in the native runtime, at runtime/output.efe:12`, then the program's place and notes as usual, status 3;
- `internal error in the native runtime, while reporting another`, status 3;
- only while increment 1 was being built: `… can't compile a call that could reach the limit of 1000 calls yet` (gone since G2).

**Postponed, with a visible difference** until increment 5

| | The design says | The plan does | Why | What a user can see |
|---|---|---|---|---|
| 7 | `error: cannot write to stdout: …` as in the interpreter (section 11) | Windows' error number in place of its text | The text needs `FormatMessageW` and UTF-16 | `error: cannot write to stdout: Windows error 5`. The status is 2 in both |
| 8 | Arguments for a `main` without a parameter: status 2 (section 9) | They are ignored | The command line comes with increment 5 | The program runs, where the interpreter stops with status 2 |

**Postponed, without a visible difference**

| | The design says | The plan does | Why | What a user can see |
|---|---|---|---|---|
| 3 | +8 of every object is the address of its type node (section 4) | 0 in constant texts until increment 3 | Nothing reads it before, and the numbers of a node's flags aren't settled | Nothing |
| 9 | Done means that all three nets for counts find nothing (section 12) | The second and the third. The first comes with increment 3 | It changes how counts are stored, and there are none to change | Nothing |
| 10 | The backend gets the prelude's text (section 3) | From increment 4 on | Each function of the prelude is a built-in, or takes lists, maps or tensors | Nothing |

**Errors in the document**

| | The design says | The plan does | Why | What a user can see |
|---|---|---|---|---|
| 5 | `and` and `or` are in increment 1 (section 12) | They are refused | They arise only between tensors. For `bool`s the IR has an `if` | Nothing: tensors are refused until increment 8 anyway |
| 15 | Examples of increment 1 are `print(n: 4)`, `u8(300)` and `u64(-1)` (section 12) | They are refused until increment 2, as the design's own table of forms says | A bare number is an `{integer}`, which comes with increment 2 | `print(4)` is refused, and `print(4_i64)` isn't |
| 16 | After ten notes: `and N more calls` (section 12) | `and 1 more call` for exactly 11 callers | The interpreter prints it that way (run) | The same line as in the interpreter |

The plan doesn't touch what a division leaves behind in weak integers (F18), nor what a write over a part that moved out does, which is still open.

### Known differences from the interpreter

**Departures 7 and 8, until increment 5.** For 7, `efe run` ends its line with Windows' text, for example for a handle that may only be read. The test has the
native line written down. After a write that gives 0 there is no number, and the line is always `error: cannot write to stdout: failed to write the buffered data`. For 8, `efe run` stops with ``error: `main` takes no program arguments`` (run). A test pins that a native program
ignores them, so it has to be changed when increment 5 comes.

**A third one stays for good:** on a pipe that doesn't wait (`PIPE_NOWAIT`), a program stops with the line above if the reader is too slow. The
native program is faster, and the interpreter writes some `print`s in parts, so one can stop where the other goes on (section 11). It takes an unusual parent process, and no test compares it.

**Until increment 3, a console shows letters outside ASCII wrongly** (sections 11 and 12). The program writes UTF-8 through `WriteFile`, and `WriteConsoleW` comes later.
With code page 437, `ä é` became `├ñ ├⌐`, where the interpreter shows it right (run by the lead, on a console without a window, `_lead\probes\lead\console`). In a pipe or a file the
bytes are right. **A program never changes the console's code page,** because that would outlast it (the owner).

**A fourth one was found in S5: if stderr can't be written, `efe run` ends with status 101 after an error,** because `eprint!` panics. With handles that may only be read (run, `late.py`):

| Can't be written | `efe run` | Native |
|---|---|---|
| Stderr, and the program stops with an error | 101 | 3, as section 11 says |
| Stdout and stderr | 101 | 2, the status for an error of stdout |

The test `streams` pins 3 and 2. For the first it also compares stdout. The first row was reported with the slice, the second came with the independent check.

### Questions about the design

All eight are settled with the list above. Track E had answered them in `backend.md` at 02fb03f. They stay here because that text names them by number.

1. **The cycle through `rt.fail.internal`:** departure 1. In the throwaway runtime, 16 of the 20 functions that it reaches have a check of their own (counted).
   *The other choice:* write it in assembly, without file and line.
2. **The path of a module:** departure 2. *The other choice:* `/` everywhere, and a comparison that forgives the difference, which would hide real
   ones.
3. **How `raw.s` joins the text:** departure 11. *The other choice:* it is copied whole, with labels and unwind entries written by hand.
4. **The type node of a constant text:** departure 3. *The other choice:* settle the numbers of the flags now.
5. **Blocks and stack:** departure 4. *The other choice for blocks:* section 9's words alone. They are safe too, but refuse a `main` that calls a small
   recursion from 5 blocks deep.
6. **The missing texts:** departure 12, with the texts below that table.
7. **Windows' text for an error of stdout:** departure 7. The line goes to stderr past the buffer. Through it, a failed flush would call itself.
8. **Arguments for a `main` without a parameter:** departure 8.

There is no other question for the owner.

## 6. Verification

**The plan's own figures,** checked before anything was built. The probes are throwaway files in
`_lead\probes\backend\`: `cpu.py` (time), `gen_asm.py` (text to assemble), `rt\` (the throwaway runtime), `lines.py` (the estimate
of lines), `many.py` and `again.py` (starts), `which.s` (cases), `hole.py` and `mirror\` (blocks), `wide\` (a wide `main`, bare numbers, 11 callers), `walk.py` (the bounds), `repeat.py` (all runs of the seed).

**Run in the seed,** always release 17c4f1f: the messages of 27 overflows, divisions by zero and conversions that don't fit, the reports of `down(1000)` and
of two functions that call each other, places with tabs, a byte-order mark, a lone CR and letters outside ASCII, the paths, globals, and the programs for
blocks and for a wide `main`. They agree with the design at e8f7a4b, but for departures 2, 4, 15 and 16.

**Repeated with a24b0b4** by the coordinator before the first line of code: all 102 runs of `python repeat.py <efe.exe> <out.txt>` gave the same text as with
17c4f1f (`repeat-a24b0b4.txt`, `repeat-17c4f1f.txt`).

**Not checked:** the design's listings, which its author ran; Linux and macOS; any timing on a quiet machine. The estimate of 4,700
lines counts the lines that the design's listings take for each op. The throwaway runtime was type-checked and lowered, and only its
arithmetic was run. It follows an earlier list of functions, not section 12's.

**The slice:**

```powershell
cargo test -p efe_cli --test backend_text
cargo test -p efe_cli --test backend_run
```

**S1.** The 14 tests of `backend_text` pass on Windows in 8 to 30 s (debug build, other tracks running). Both goldens were read line by line. The walk is
compared with a search of every chain of calls on 400 random graphs, of which over 40 each have a cycle, too many blocks, or neither. The paths are
those that `efe run` of a24b0b4 showed for 26 spellings of the entry's path. The test has 20 of them, one more with a folder of its own,
and three in the root of a drive, which are only read off the seed's source. **Not checked in S1:** the text hasn't been assembled, because the
functions of the runtime that it calls don't exist yet.

**S2.** A third golden, `regions.s`, has every kind of op that only the runtime's role has: a loop with two conditions, variables, an `if` with a value, `return`
inside a region, conversions, `raw`, and the cold blocks of a failed check. It was read line by line, and the assembler takes it together with its tables.
Since S4 the runtime's list has no `!` and no `unreachable`, because the runtime uses neither. `body.efe` keeps the code for both. The golden shows that of `!`, and nothing tests that of `unreachable`, which no module can reach yet.
**Not checked in S2:** nothing has run yet. `!=`, `<=` and `>=` have no line in the golden.

**S3.** The first programs run: constant texts, and output that fills the buffer to its last byte, goes on, and has a text larger than the whole buffer. Stdout, stderr
and status are those of `efe run`. On every system, the whole text of `slice.efe` goes through `assemble`, and the entries in `.pdata` are compared with the functions
that the lines of `.text` have, each from its label to its own end. The scan for counts finds nothing in that text and in `raw.s`, and finds all 85 planted lines.
It has the two rules of the design's fourth check already: `__imp_…` only inside `rt.raw.…`, and `# plain` in the program's code only on the line of a stack probe. **It reads the text
as the backend printed it,** before any test puts a function of its own in. 26 wrong versions of `raw.s` and eight of the runtime are refused, each with its message, and five right ones are not. The model of the third net
(`net.py`), started by hand on the runtime's IR, refuses nothing. The Windows tests take 5.3 to 5.7 s (five runs, debug build, 8 GB of memory free). With 3.6 GB free
and other tracks building, they took up to 126 s, and one of eight runs ended without a result. Its output wasn't kept, so the cause isn't known. **Not checked in S3:** a check that
fails, and what happens when stdout can't be written.

**S4.** Both cases of `slice.efe`, and nine of a second program, give the interpreter's stdout, stderr and status, byte for byte. The second one has a byte-order mark, a line that ends
with a carriage return, tabs and a character of two bytes before the carets, a gutter of two digits, an expression over two lines, another file, -2^63 as a printed value, results that need 64 and 65 bits, both hints, and
10, 11 and 12 calls on the way to the error. `wide.efe` is compared with `u128` on 625 pairs of words and with `unsigned_abs` on 106 numbers, on every system. Three faults put into the
runtime show an internal error with a place of the program, one while another is reported, and one after `main` has ended.
The scan has the rules that `backend.md` got with 14f51a4 too: nothing touches the 16 bytes from `[rbp]` on, or lies outside of the frame from `rsp`; the probe's mark needs `sub rcx, 4096` before it; no
mark in `raw.s`. It finds all 106 planted lines, and none of 36 right ones. The runtime's list of ops lost seven that it doesn't use. Dropping any other one stops the
runtime (tried by hand, one at a time). **Not checked in S4:** an error of stdout, and reports with a line of 100 or more.

**S5.** Stdout and stderr that can't be written, a reader that goes away, one file for both, short writes, no stdout at all, the driver through the `efe` command, the same text twice in one process, and
constants on both sides of 32 bits.

**51 faults were planted,** one at a time in the committed sources, with both test files after each (`_lead\probes\backend\s5\plant.py`, results in `plant.log` and `plant2.log` to `plant4.log`). They are all of the plan's list for the
slice, the one for blocks, and 26 more. **Five weren't noticed at first,** and each has a test now:

| Fault | Why nothing noticed | Now |
|---|---|---|
| The blanks under a line counted in bytes | They are as many either way. Only a tab after a character of two bytes shows it | `reports` has such a line |
| Error 109 of Windows taken for an error | A pipe whose reader is gone gives 232 here | `ends_quietly_without_a_reader` |
| Error 6 taken for an error | With the handle 0, `flush` never asks: 0 also means that an error is being reported | `runs_without_stdout` has the handle -1 too |
| `_start` doesn't store the end of the chain of frames | Windows starts a program with 0 in `rbp`, so the chain ends all the same | `the_whole_text` has the text of `_start` |
| No caret for an empty place | `efe ir` gives no op an empty place | `marks_at_least_one_character` |

Two were planted wrongly the first time, so that the backend refused its own runtime or didn't compile. Both were repeated. The path for blocks that stops only where nothing is called was noticed by one case at
first. The random graphs find it too since their deepest blocks can be deeper than the calls. Without its flag, a second internal error ran for over 5 minutes, and the script ended it.
Nothing was planted for "the same text twice": Efe has no variable that outlives a call, so I know no fault that it would notice.

**36 random programs** with 24 functions and 40 cases each gave the interpreter's stdout, stderr and status in all 1,440 cases, 485 of them with an overflow (`rand.py 100 36`, by hand, in release, with a copy of
109c2a8, whose backend and runtime are those of the slice's end). They have `+`, `==`, `if`, `return`, calls with up to 6 arguments, labels, and names outside ASCII. They aren't in Cargo.

**The whole suite:** `cargo test --workspace` at e5d1538, a debug build on Windows: 1,262 passed, none failed, 1 ignored, which isn't one of the backend's. In it, `backend_text` took 26 s and `backend_run` 18 s. After
that commit only this record and the first comment of `regions.efe` changed. **The slice has 14 `.exe` files and not one,** as the plan said, because each fault in the runtime needs a file of its own.

**How large it became,** in lines of files, with comments: 2,047 in `compiler/backend/` and the driver, 558 in `runtime/*.efe`, 93 in `raw.s`, and about 2,500 for tests. The text of `slice.efe` has 4,395 lines of assembly, 3,623 of them
from the runtime. The plan estimated 4,700 for all of increment 1, with a throwaway runtime of 63 functions and 1,273 lines of IR. The slice's runtime has 49 and 19 of `raw`, and 1,155 lines. So increment 1 will become
larger than estimated.

**Not checked in the slice:** any run on another machine, Linux and macOS (only CI will show them), a console as stdout (the tests have pipes and files), a pipe that doesn't wait, and any timing on a quiet machine.

### After the independent check

The check of 3045607 found no program that is compiled wrongly, and none that the backend crashes on. This is what came of its findings:

| Finding | Now |
|---|---|
| 1. The late stdout | First a fifth known difference with a test. Then the owner decided it: see [below](#each-print-goes-out-at-once) |
| 2. This page described an interface that wasn't built | Corrected above, each row of the review's table, and what is only planned has its piece. Two more statements of the same kind were found on the way: that the backend takes `N` from `raw.s`, and that a program may have a `str` anywhere |
| 3. No test looked at the unwind record | `well_formed` compares its eight bytes, in every text that a native test runs and in that of `slice.efe` |
| 4. Four wrong reports that no test noticed | `reports_from_two_files` |
| 5. The 32 bytes for Windows | `cut.efe`, with six wrong versions of `raw.s` more (backend-20) |
| 6. Small things | `print()` has a message of its own, G1 has `unreachable`, the long lines are shorter. **The comment on `()` was right:** `fn s(x: (), y: i64)` isn't Efe, the parser wants a type there (run with a24b0b4, and in the checker's own `t6.txt`). An untyped parameter and one of type `T` are refused. Only IR written by hand can have one, and then both sides count a word for it (run). The comment says so now |
| 7. The scan | It follows a5a481e, with backend-19 |

**The scan's cases:** 162 wrong pieces, 6 that need a mark, 34 right ones, and 9 that the design says it can't see. Each wrong piece has exactly one line that is found, and `EFE_SHOW=1` prints why. I read that list once: the reasons are the right ones, but for two
lines with `# plain` in the program's code. The rule on where that mark may stand finds them before the rule they were planted for, which has cases of its own. 30,000 random pieces with three sets of marks each went through this scan and the author's model (`scan2\diff2.py`, a copy of the checker's script with whole
prologues, epilogues and copies added). With both marks allowed, the model alone found something only in lines with `rt.free.object` (641), whose rule begins with increment 3.
With `plain` alone it found 574 more, and with no mark 1,123. All of these are a `mov rbp, rsp` or a second `sub rsp, N` behind a line that this scan refuses already for its mark, so but for `rt.free.object` no piece passes here that the model refuses
(`scan2\diff3.py`). This scan alone found something
in 1,972 pieces. By kind these are operands from `rsp` and `rbp` where the function has no `sub rsp` or it comes later, epilogues that aren't whole, and a few lines behind one that is
wrong already. It also finds nothing in the 397 lines of the design's listings but for those that are cut out of a function, and the three kernels, which `BYTES` doesn't have yet.

**39 faults were planted,** one at a time in the committed sources (`_lead\probes\backend\s5\plant3.py`, results in `plant5.log`). First the nine of the review that nothing had
noticed: all are now. Then five in `cut.efe` and `facts.efe`, with both test files after each, and 25 in the scan itself, with the six tests that use it. Among those are rules made too strict as well as too
loose. One wasn't noticed at first: a function without a `sub rsp` that takes the `N` of the next one. It has a planted case now, and was planted again. The review's two faults without an effect weren't repeated.

**The whole suite** at 22fc482, a debug build on Windows, through `heavy.sh`: 1,264 passed, none failed, and 1 ignored, which isn't one of the backend's. In it, `backend_text` took 23 s with 26 tests, and
`backend_run` 18 s with 15. `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` find nothing. After that commit only this record changed. The native tests make 16 `.exe` files now.

**Not checked:** the 51 earlier faults and the 36 random programs weren't repeated, since the backend prints the same as before: the whole text of `slice.efe`, with the runtime, is byte for
byte that of 3045607 (compared), and the goldens didn't change. Nothing was run on
Linux, macOS, another Windows or a console.

### Each `print` goes out at once

**Why.** The check found that stdout went out late: when 65,536 bytes were full, before a report, and at the end. The interpreter writes each line at once. A user could see it
in two ways, both without an unusual parent process:

| What happens | `efe run` | Native, before | Native, now |
|---|---|---|---|
| **Another exit status.** A program prints a line, computes, prints another line and stops with an error. Its reader closes the pipe after the first line, as `head -n 1` does (5 runs each) | 0, no report | 3 and the report: both lines went out together, while the reader was still there | 0, no report |
| **Lost output.** A program prints a line, computes for some seconds and is ended from outside meanwhile (native 5 runs each, the interpreter 3) | Stdout has the first line | Stdout was empty | Stdout has the first line |

**The owner decided on 2026-12-25: as the interpreter does.** `line` in `runtime/output.efe` calls `flush` after the line end. So each `print` is one write, also with line ends inside.
Only one that is longer than the buffer takes more. The interpreter needs two for a text with a line end inside, and for one of 3,000 bytes (seen in a pipe that keeps the writes apart,
`_lead\probes\lead\lines\pieces.py`).

*The other choice* was to keep the buffer, which is faster for very many lines.

**What it costs.** 100,000 lines of 40 bytes, from start to exit. Medians of 11 runs that took turns, with the shortest and the longest:

| | Into a file | Into a pipe that is read all the time |
|---|---|---|
| Native, before | 10.8 ms (10.0 to 13.5) | 9.0 ms (8.6 to 12.5) |
| **Native, now** | **350.9 ms** (328.5 to 398.7) | **95.1 ms** (86.8 to 128.5) |
| `efe run` | 497.4 ms (459.3 to 665.4) | 273.4 ms (269.2 to 280.4) |
| A native program that prints nothing | 7.7 ms (7.3 to 9.6) | 7.0 ms (6.6 to 9.6) |

So a line costs about 3.4 µs more into a file, and 0.9 µs into a pipe. The slice has no loops, so five functions call the next one ten times each. Windows 11, an i7-13650HX, Defender on, no other
build or test running, the interpreter a release build of a24b0b4 (`time.py` in the same folder, with a reader in Python).

**Tests.** `stdout_goes_out_after_each_print` was `stdout_goes_out_late`, and now expects 0 on both sides. In `writes_each_print_at_once` Windows takes only writes of 4 bytes, so a `print` in parts would stop
the program, and so would two together. Two tests needed a change, because they relied on what stays in the buffer: `prints_more_than_the_buffer_holds` fills it
with a single `print` now, and `reports_an_internal_error` looks at stdout by itself.

**11 faults were planted,** one at a time (`plant.py` in the same folder), with 11 of the native tests after each. All were noticed: no write after a `print`; the line end, each value, or each line in a text by itself; no
write before a report; a full buffer thrown away, filled with one byte too many (the program then runs forever), written without its last byte, or not emptied. The eleventh, no write in `rt.start.finish`, has no effect on
a right program, since the buffer is empty there. It was noticed only because a test puts its own fault in that line. The call stays, so that nothing else depends on when `line` writes.

**The whole suite** on the final code, a debug build on Windows, through `heavy.sh`: 1,265 passed, none failed, and 1 ignored, which isn't one of the backend's. `cargo fmt --all --check` and
`cargo clippy --workspace --all-targets -- -D warnings` find nothing.

**Not checked:** a console, Linux and macOS, where these tests don't run, and the times on another machine. The 51 and 39 earlier faults weren't planted again. The change was made by
the lead, not by the slice's author, and nobody else has checked it yet.

### After the outside review

The owner's review of PR 46 passed at be928f9, with two small things to do first. **It covers the branch up to 9f3a43e since,** so G1, R1 to R4, G2 and G3: see [G2](#g2) and [G3](#g3). The first is the scan's missing rules, and the design's
seventh check added some more. All are in `scan.rs` now, as in a4faeac:

- **`ways` looks at whole functions:** the prologue; before `sub rsp, N` exactly the stack probe that `N` needs, and its lines nowhere else in the
  program's code; `ret` right after `pop rbp`; a last line that can't run into the next function; jumps only to local labels of the function, and none into the probe.
  It is a function of its own, so a test's fragment simply doesn't go through it. Where the author's script has a switch, this has two functions.
- **`scan`:** the program's code names only `rt.raw.calls` and `rt.raw.blocks`, and `_start` also `rt.raw.top`. The arguments, from `[rbp + 16]` on, are only
  read. A stub gives Windows only an address within its own bytes.

**The cases:** 178 wrong pieces, 6 that need a mark, 42 right ones, and 9 that the design says it can't see; 51 functions with a wrong way, each with the
numbers of the lines that say so, and 17 right ones, with frames on both sides of each limit of the probe.

**How it was checked** (Windows, by itself with `rustc`, and `backend_text` in a debug build):

- 45 faults in the scan, one at a time in a copy (`rest\plant_scan.py`). At first four in the probe weren't noticed, and got cases. All 45 are now.
- 80,000 random texts of one or two functions with up to four changes each, against the author's script (`rest\cmp.py`). What that refuses, this refuses too. This
  one refuses 2,025 more: code before the first label, but for one text with a `.text` between two lines of the probe.
- **The three programs that crashed with `0xc0000005`** in that check (`_lead\probes\backend-check7\a`) are a group of their own, `CRASHED`, at the owner's wish. Their
  functions go through the same call as the text of every program, `scan::program`. Each gives exactly one line, that of the rule made for it. Without the rule the test fails
  (tried in a copy, for each of the three).
- An empty line or a comment between `fn.f:` and `push rbp` doesn't hide the function's `N`. Two wrong cases and two right ones say so.

**The second: a second `runtime error:` starts on a new line,** if a check of the runtime fails in the middle of an ordinary report (section 9, 5bdfcf5). A
variable at +56 of the runtime's says whether a report has begun, and whether what went out of it ended a line. `flush` sets it, because the buffer is empty after that.
`to_stderr` ends the line, and writes it out at once. So nothing depends on +16, which is 0 without a stdout too. +48 is left for the console (section 12). *The other
choice* was to compare the handles at +16 and +24, but stdout and stderr can be one and the same.

The test `a_second_report_starts_on_a_new_line` plants a fault in the runtime in six ways: in the middle of a line and at the start of one, each with the text still in the buffer, and after it
went out with no stdout; in the middle of a `print` without a stdout; and with a third error, which now stands on a line of its own.

**What stays, and isn't changed here:** the text for a third error can still land in the middle of a line, but only if the second report has filled the buffer of 65,536 bytes
by then, so with a source line about that long. Its unfinished line is out, and the text goes past the buffer.

### G1 and R1 to R4

**What is in:** every op of increment 1 on `i64`, `u64`, `u8` and `bool`, with its errors; `print` for these, for `()` and without a value; `while`, variables, `str` as a value, and
`unreachable`. One table in `scalar.efe` says for each op its lines, its checks, and what each report gets.

**Different from the plan:**

- One program, `numbers.efe`, in place of `values` and `stops`. Its case 0 also runs `flow.efe`.
- G1, R1 and R2 are one commit, because the code of G1 calls the functions of the other two.
- `rt.print.bool` is called `rt.print.boolean`. In a file with a function `bool`, the type `bool` has no name any more.
- R4 was nearly all in the slice already (`streams` and the tests with a changed stub). New are a number that goes over the end of the buffer, and a report whose source line is
  longer than the buffer.
- R3 got four cases in `reports`: an error in `main` itself, characters of three and four bytes before the carets and a tab among them, and errors in the conditions of an `if` and a `while`.

**How it was checked** (Windows, `efe` of this branch):

- 14, 12 and 9 edges for `i64`, `u64` and `u8`, each with each: whatever fits, in one run, and each of the errors in a run of its own, with stdout, stderr and status of the
  interpreter. Rust computes in 128 bits how many results have to fit, so the program can't leave one out. Products are on both sides of 2^63, 2^64 and 2^127.
- Both goldens were read, `ops.s` one function for each op and type.
- 37 faults in the generator and the runtime, one at a time on ba7d655, in release (`rest\f_g1.py`). 36 are noticed by the test that was meant to. The other one, a check on a `u8` that can't
  fail, changes no result, and only the golden sees it.

- 10 faults in the report, the output and the places, one at a time on b70d821 (`rest\f_r34.py`). Nine are noticed. The tenth takes a character of three or four bytes for no
  character. It changed nothing, because the search for a tab only went on into the marked text, and stopped before the tab there. Case 10 has more such characters since, and
  notices it. One of the nine made the program run without an end, and
  the test failed only when I stopped that program by hand after seven minutes. No native test had a limit of time then. **Now one program may run for 60 s.** After that the
  test ends this one process and fails, with the program's name, its case, and what it had printed (`Started` in `backend_run.rs`). A program that never ends shows it, with a
  limit of 0.3 s, while a second one of the same file runs on. If a test fails for another
  reason, the program that it started is ended as well. The limit is for `.exe` files and for `efe run`, not for what a test interprets in its own process.
- **No program that a test runs natively has an untyped number,** at 2^63 or anywhere: the backend refuses a `const` on `{integer}` and an `adapt`. The IR of the runtime, of `ops.efe`
  and of 14 programs in the folders of the native tests has neither (seen). These numbers at the edge get their type only from where they stand: in `reports`,
  `prints_numbers`, and in `edge_…`, `fits_…` and `constants` of `numbers.efe`.
- `cargo test --workspace` on b70d821: 1,271 passed, 1 ignored (Windows, debug, through `heavy.sh`). After it, only case 10 of `reports` and this record changed.

**Time:** `backend_run` took 60 s in that run, and 53 s by itself before. That is the minute from which I wanted to propose something. `numbers` has about 550 errors, each with a
native run and one of the interpreter, about 0.14 s together. In release the whole file takes 23 s (one run). *Proposal:* leave
it so, and look at the Windows job of CI. If that is too slow, the file could run in CI's release step, which only the lead can set up.

**Not checked:** operands between the edges (random programs are G5).

### G2

**What is in** (a20ac0d; its plan is 58b90b6):

- A program counts its calls if it has a cycle or a chain of 1,000 calls. Otherwise its text has no line about it, and the goldens so far didn't change by a byte.
- A program that could open more than 5,000 blocks is refused, and so is one that could need more than 64 MiB of stack, both by the bounds of section 4.
- `… can't compile a call that could reach the limit of 1000 calls yet` is gone.

**Which side of each limit is checked, and how** (Windows; the tests of the third column run on every system):

| Limit | In the seed and natively, compared byte for byte | Only with numbers |
|---|---|---|
| **1,000 calls** | `limits.efe`: 1,000 calls run and one more stops, for a function that calls itself, one whose own call is 4 blocks deep, and one that calls another at the end, and two that call each other. `main` that calls itself, and through another function: only the stop. Other errors with 500 and with 999 calls open. 500 rounds of calls that come back from inside two loops or early. A chain of 1,001 functions without a cycle: 1,000 calls run, 1,001 stop | That a chain of 999 calls isn't counted and one of 1,000 is |
| **5,000 blocks** | In the normal suite only the *bound* is 5,000: `f(900)` with its call 4 deep, and 1,000 blocks behind it, the last 99 behind the last call. It opens 4,600. **Exactly 5,000 open blocks run only in release, by an ignored test:** 25 functions with calls 200 deep, and the owner's case, 24 functions with 200 blocks behind the last call | 25 functions and the owner's case, as in the ignored tests, on every system. A recursion with blocks before it, behind it and in it, each part of the bound by itself |
| **5,001 blocks** | *Nothing runs natively, since the backend refuses it.* The seed stops these: 999 calls 5 deep and 6 blocks; 25 functions; the owner's case with 201 blocks; six functions before or behind `f(990)`. All but the first are refused as real programs only by an ignored test, though the seed runs them all in the normal one. The seed doesn't stop these, and refusing them is only caution: six functions behind `f(900)`, and the row above with one block more | The same |
| **64 MiB of stack** | **Nothing in G2,** because no frame was large enough. [G3](#g3) has it. The seed has no such limit | Exactly 2^26 bytes and one more, with `_start` and the runtime, `main`, a function before the recursion, or one behind it as the part that grows. 1,001 frames of 65,984 bytes, and of 66,000. A wide `main` that something calls |

- **The bounds against the exact maximum:** 600 random graphs of up to 7 functions. Rust computes the most blocks over all chains of up to 1,000 calls and the most bytes over
  1,001, one call after the other. No bound is lower, and without a cycle both are equal. The generator of the graphs is new, so this doesn't rest on `walk.py`.
- **The need of stack of real programs** is `Output.stack`, a second result of `compile` that only a test reads. Without it no test would notice a wrong frame before G3. The test
  computes the number once more from the `sub rsp` and the `call` lines of the printed text. The runtime needs 2,016 bytes, and twice 1,696 for internal errors.
- **The depths:** `if` in `reads_calls_and_blocks` and in all of these programs. A `while` is one block in the seed too, for its body and for its condition (5,000 run and 5,001
  stop, by hand in release).
- **32 faults,** one at a time on a20ac0d, in release (`rest\f_g2.py`), those that the plan names among them. Each is noticed. **Three of them only by the native tests, so only on Windows:** the runtime counts too, `main` is the first call, and the help is missing. "The path stops only where nothing is called" is noticed
  by the random graphs, by the numbers, and by a real program.
- **The time limit of the native tests** (576ff7e, 305ebe6): three faults, all noticed: a late program is fine, its name lacks the case, and a dropped program runs on.

**Different from the plan:**

- The native test and its program are called `limits`, not `calls`, because `calls.s` is a golden already.
- **The large programs of the table are two ignored tests,** `refuses_more_blocks` and `more_blocks`, and not a run by hand. A program with 5,000 `if`s has up to 5 MB of IR, and the backend
  needs 34 s in release to compile and assemble two of them, with all runs. **CI runs them in release on each system since 6ffcb49:** 116 s on Windows, 41 s on Linux, 54 s on macOS. In Cargo a recursion does most of the 5,000, so a fifth of the `if`s is enough.
- `rt.fail.internal`'s path isn't part of "the deepest path without it", as section 4 says. My first draft had it there, which was safe and too high.

**Found on the way:** `raw.efe` declares the functions of `raw.s` too, so the first version had them twice in the runtime's graph. The tests stopped at once.

**Whole suite:** `cargo test --workspace` on 7ac59dd: 1,278 passed, none failed, 3 ignored (Windows, debug, through `heavy.sh`). After it, only this record changed. The three are `footprint` in
`crates/efe_interp/tests/footprint.rs`, a memory measurement that is ignored in debug builds only, and the two of G2 above. On 305ebe6, before G2, it was 1,272 passed and
`footprint` ignored.

**Checked by others** (their numbers, not run again here):

- The outside review, on Linux, through a loader of its own: 320 random programs with every op of G1 and with recursions equal the interpreter; 6,012 results on edge values equal
  Python's integers; the bounds for blocks and stack were never too low on 3,000 random call graphs; 1,256 tests passed in a release build, and the one large test that Linux has.
- The lead: 50 programs close to the two limits. 45 were accepted, and 213 runs of them equal the interpreter. 5 were refused because of their blocks, and the seed stops 3 of those too.

**Time in debug,** each file twice with and without G2's tests, one after the other: `backend_text` 41 and 57 s against 38 and 39, `backend_run` 83 and 87 s against 59 and 59. So G2 adds
3 to 18 s on every system and 24 to 28 s on Windows, about 30 to 45 s together. Which test costs how much isn't measured.

**Not checked in G2:** a native program near 64 MiB, and a program refused for its stack from its source to the message ([G3](#g3) has both); the block bound on random programs
(G5); anything of this on another processor or an older Windows.

### G3

**What is in** (35fc92d, 0a446ad and 9d00b42; its plan is 0ae5601):

- A function with an `N` of 4,096 bytes or more has a stack probe: a store for each whole page up to 36,848, and from 36,864 on a loop. No older golden changed by a byte.
- The refusal of large frames is gone, in the program and in the runtime. `raw.s` keeps its limit of 4,080 bytes, which `cut.efe` checks, because nobody writes probes there.
- **The scan refuses an `N` that is no multiple of 16,** and an address for Windows that lies in the words of its call (section 6 of the design). It also refuses a call of Windows from a frame below 48 bytes, and 8 more for each argument after the fourth (section 11).
  `cut.efe` demands the 48 as well, but not the 8 more. The scan takes the number of arguments from the highest `[rsp + n]` in the function, because the text doesn't say how many the called function has. Its rule on the probe itself was there already.

**The owner's five points** (Windows, debug, except where it says release):

| Point | How |
|---|---|
| **1. The scan** refuses an `N` that isn't a multiple of 16, and one and two missing pages | **Text.** Planted in the whole text of the native test: 65,960 and 65,976; a loop that ends at 61,440 and at 57,344; of the stores of 36,848, one and two missing. Each is one finding, on the right line. 4,095, 8,191 and 40 are planted cases too |
| **2. The text of the largest frame** goes through the scan | **Text,** and again in the native test before it is assembled |
| **3. `N` of 4,080, 4,096, 36,848, 36,864 and 65,968** | **Native,** each with 1,000 calls open and then the report of the 1,001st, equal to the interpreter's. 65,968 is accepted, so no smaller one was needed. The sizes come from the test's option. Without the probes, the last three crash with 0xC0000005 |
| **4. The limit of 64 MiB** | **Native, with real frames,** in release: a recursion with an `N` of 65,968, by a call with 8,240 arguments. It runs with 1,000 calls open, and reports the 1,001st from down there, once as a call of `f` and once of the function with the 8,240. With 8,241 arguments `N` is 65,984. That is refused, and the message names `f`. The same for a `main` with 65,904 that calls itself, directly and through another function, though there only the stop is reached, not a return; 65,920 is refused, with `main` in the message. **Native, with the option:** a program that needs exactly 2^26 bytes. **Only text:** exactly 2^26 bytes are accepted and 16 more refused, with the frame that grows before the recursion, behind it, and in `main` |
| **5. The old refusal** | Nothing in the backend or the tests has it any more. The record names it once, as history |

The rows with text are tests for every system. When this was written they had run only on Windows. **CI at 9f3a43e passed on all three systems.** Its step for the large tests ran four on
Windows in 95 s, and one each on Linux (51 s) and on macOS (41 s).

**Checked by others** (their numbers, not run again here):

- The outside review, at 9f3a43e, on Linux through a loader that gives the stack one page at a time: 34 frame sizes from 64 to 65,968 bytes with 1,000 and 1,001 open calls, 9 programs with
  real frames up to 34,480 bytes and 60 random programs, all equal to the interpreter. The computed stack was never below what was used. 1,259 tests passed in a release build.
- The lead: 61 programs with real wide frames. 60 were accepted, with frames from 1,360 to 66,128 bytes, and 360 runs of them equal the interpreter. One was refused, because it could need 65 MiB.

**For the increment that adds a stub with more than five arguments:** `cut.efe` demands 48 bytes of each stub that calls Windows, but not the 8 more for each argument after the fourth. Today only the
scan checks those, which is a test. With 48 bytes a fifth argument fits, and no stub has a sixth yet. So the check goes into `cut.efe` together with the first such stub (the lead's decision).

**What a run alone notices.** The native tests put each text through the scan first, so a planted fault stops there. With the scan switched off (by hand, release):

| Fault | A run alone |
|---|---|
| No probe; three or four pages missing in the loop; the stores from the bottom up | Crashes |
| One or two pages missing in the loop; one store missing | **Runs.** Only the scan and the golden notice it |
| The probe after `sub rsp` | **Runs** too. `frames` still fails, but only in its second half: it takes out what stands before `sub rsp`, so nothing is taken out and nothing crashes |

- **Real programs at the limit don't show that the bound is exact.** 1 MiB of the 64 is kept for Windows, so a need that is computed too low by less than that wouldn't crash either. That the number is right
  rests on G2's tests, and on `needs_the_stack_of_the_text`, which counts it once more from the printed text.
- **24 faults,** one at a time (`rest\f_g3.py`): 22 on 35fc92d in release, and two for the call of Windows on 9d00b42 in debug. One wasn't noticed: the option could make a frame smaller. 0a446ad has the test for it, and there it is noticed.
  Each is noticed by a test in `backend_text.rs`, so none needs a native run.

**Different from the plan:**

- **There are two real programs, `real_frames_of_a_recursion` and `real_frames_of_main`,** and the first has another shape. With thousands of parameters on the recursion itself, `main` has to pass them too. Then its frame
  is as large, and `f` only gets 65,904. Now `f` has one parameter, and calls the function with 8,240 at its deepest point.
- `marks_stand_in_one_file` is `marks_stand_in_their_files` now: `body.efe` may have `# plain` on the one line of the loop, as section 6 says.

**Whole suite:** `cargo test --workspace` on 9d00b42: 1,283 passed, none failed, 5 ignored (Windows, debug, through `heavy.sh`, 611 s with the build). After it, only this record changed. The five are `footprint`, the two of G2, and the two real programs.
The four ignored ones of the backend passed in release on the same commit: 39 s for the three in `backend_run`, 41 s for the one in `backend_text`, 90 s with the build. The two new ones alone took 20 s on an earlier commit. **CI's release step will run them by itself on Windows.**

**Time:** in debug, each file with and without G3's tests, one after the other. `backend_text`: 45 and 46 s against 43 and 38. `backend_run`: 95, 171 and 148 s against 89, 177 and 103. Other sessions were building
meanwhile, so the numbers for `backend_run` are rough. On `backend_text`, which every system runs, G3 adds 3 to 8 s here. On Windows the native file took 5 s more in the quietest pair. In the other two the difference was -6 and +45 s, so there the load hides it.

**Not checked:**

- The native tests of G3 anywhere but on Windows, since they don't exist elsewhere. Nothing here ran on an older Windows either.
- **A function of the runtime with a frame of 4,096 bytes or more.** None has one, and the test's option reaches only the program. That it would get a probe is read: the same code prints both.
- The real programs in a debug build.

### G4

**What is in** (20f03b2, and the tests of 3878a19 and 25c11bf; its plan is 404fc27):

- **The third net,** `addresses.efe`: which file of the runtime may call which function of `raw`, and what it may give as an address or as an object. It looks at the whole runtime in every `compile`, not only at what the program reaches.
- **Every refusal of the runtime has its place** in the runtime's file. Broken IR has two: `runtime.ir:41:3: why`, and on a second line where that comes from, as in `runtime/output.efe:20:5`.

**The owner's two points** (all on text, for every system; run here on Windows):

| Point | How |
|---|---|
| **1. A runtime whose IR breaks a rule is refused with its place** | **What the reader refuses:** `refuses_broken_ir_with_both_places` has IR that doesn't parse and IR that breaks a rule, each with both places, and `the_driver` does it with files. **The third net:** the 89 planted functions of the design's author and 30 of my own, each with the whole message, in a file that may call `plain`, `numbers`, `fresh` and `link` and in one that may not (`the_third_net`). Its nine right files pass. 17 uses of `raw.frame()` in a file that may call it and in one that may not. Five faults in real files of the runtime, each with its line (`the_third_net_on_the_runtime`). **The real runtime passes unchanged** |
| **2. The program's own IR still gets its own errors** | The same tests with a broken program, with a broken runtime, and with both: then the program's comes first, with the program's place |

**The order of errors:** the program's IR as the reader sees it; the runtime's; what the program has that isn't covered; `raw.s`; a function of the runtime that is missing or has another signature; the third net; what the runtime has that isn't covered; the program's stack.
**So the program's own error comes before any of the runtime's, except for the stack:** that sum needs the frames of the runtime.

**Two rules of the owner's list** are among the cases: only `report.efe` may call `raw.frame()`, and it only reads (nothing but the loads and `plain`); and a function of `raw` without a row is an error.

**Different from the design:** the two cases of backend-27, both stricter. **From the plan:** the design has 89 planted cases, not 87.

**Compared with the design's model:** the same verdict on all 119 cases, but for those two. The model also accepts today's runtime (96 functions).

**42 faults,** one at a time (`rest\f_g4.py`, release). 41 were noticed at once. The other one looked at the objects of a caller in one round only: 25c11bf has a test for it, and there it is noticed.

**Time:** one `compile` of a small program took 0.95 s of processor time with the net and 0.90 s without (release, the median of six pairs, other work running beside it).

**Not checked:** functions of later increments beyond the design's cases. The net has their rows, and nothing in the runtime uses them.

### G5

**What is in** (bf64893, ceec66a, b27b1da and 45f567b; its plan is 404fc27):

- **Random programs,** `backend_common/random.rs`. Each has functions in the entry file and in a module, and `main` runs one of 18 or 19 cases by its number: one that can't fail, half of the errors, the recursion with 1,000 calls, with 1,001, and with an error while 1,000 are
  open, and three where anything may happen. Two of them run in every `cargo test`, seeds 1 and 2.
- **A stack walk** by Windows, `walks_the_stack`.
- **A gap from G1 is closed:** `let u = { };` and `print({ })` are a `const` on `()` in the IR. Section 12 has it in increment 1 ("unit constants"), but the list in `facts.efe` didn't, so the backend refused it as not covered yet. Only that entry was missing. No other
  form of the row is (compared by hand).

**The owner's points:**

| Point | How |
|---|---|
| **1. Every op of increment 1** | **Every system.** A tool in Efe lists the ops and types in the functions that `main` reaches, and which entry of the list in `facts.efe` is missing. None is, in the two programs together. `unreachable` is only printed: nothing gets there |
| **2. Near the limit of calls, and frames above a page** | **Every system,** in the interpreter: the case with exactly 1,000 open calls ends well, and the one with 1,001 stops with the limit. **Native:** the same. A function of the recursion has a call with 505 to 564 arguments, so its frame is a real one above 4,096 bytes, which the test asks of the text |
| **3. Every kind of error** | **Every system:** 23 kinds, by op and type, are dealt to the two programs, and the limit of calls is the 24th. In the interpreter each case has to stop with its own error. The test finds the kind by the op at the error's place, and not by the message, and counts that none is left |
| **4. A failure shows the seed and the program** | A test on every system makes a check fail and looks for the seed and both files in the message. The native test does it with a real case, compared with the output of another. Seen as well (run): programs that didn't lower while the generator was written, and a case that differs under a planted fault (`<` on `u64` as if it had a sign: seed 16, case 16, with both outputs). That a refusal of the backend, the scan, the assembler and the time limit go the same way is read |
| **5. The same program on every system** | The hash of each of the two is checked in, over both files. The generator has only `u64`, and no map, time or path. **Seen only on Windows until CI runs it** |
| **6. Time** | **Here in debug, alone: `random_programs` takes 24 s** with the tools in Efe that it shares with other tests, so twice as slow is still under a minute. In the whole file it adds less, because the others run beside it: on four threads (CI's number is assumed) 10 s in `backend_run` with the walk (109 s against 98) and 2 s in `backend_text` (63 against 61), one pair of runs each. On 20 threads about 3 s and 2 s. Linux and macOS have only `backend_text`, and there the two programs are compiled and scanned as well: 11 s alone in debug, measured on Windows |
| **7. More by hand, in release** | **120 programs, seeds 3 to 122, with 2,220 cases, natively and in `efe run`: all equal,** in 512 s |

**Others:** `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run random_programs`. No test is ignored for this, so CI's step for the large tests stays as it is.

**The stack walk:** three functions in a circle, with frames of less than a page, of 8,192 bytes with stores, and of 40,000 with the loop. 60 calls are open below `main`. `RtlCaptureStackBackTrace` finds 64 frames: all 60 in the right function by the table that Windows reads
in the `.exe`, then `main`, `_start`, and two outside of the program. The larger frames come from the test's option.

**22 faults** on 45f567b, one at a time (`rest\f_g5.py`, release):

| Where | Noticed |
|---|---|
| Seven in the backend | **Four by the two fixed programs. Three not:** `<` on `u64` as if it had a sign, a check for `u8` that lets 256 through, and `!` on a `u8` that leaves the top bit. `numbers` finds these three, with every pair of edges, and so do other seeds: from 3 on, the first is seed 16, seed 8 and seed 3 |
| Thirteen in the generator and its message | All. **Four of them only by the hash,** which notices any change: another way to an error of the same kind, one source of `const ()` less while another is left, a number of the process in the seed, and functions called `f64`, which no fixed seed has. A missing op, a missing kind of error, another kind than the dealt one, and one call too many or too few are noticed by `random_programs_have_everything` itself |
| Two in the unwind tables | Both by the walk |

**So the two programs in CI show that everything is there and fits together. They don't replace the tests with edges.**

**Different from the plan:** the errors are dealt over two programs, half to each. The assembler needs most of the time, and it grows with the text. The stack walk has 60 calls and asks for 64 frames, not 62, so that `_start` and Windows' two are among them.

**Whole suite:** `cargo test --workspace` on a42c98d, whose code is that of 45f567b: 1,295 passed, none failed, 5 ignored (Windows, debug, through `heavy.sh`, 6 minutes with clippy and the build). The five are those of G3. The four of the backend passed in release: 30 s for the three in
`backend_run`, 35 s for the one in `backend_text`. After that, only this record changed.

**Not checked in G5:**

- The hashes, and compiling these programs, on Linux and macOS. CI will show it. `random_programs_compile` does its work there. On Windows it returns at once, because `backend_run` compiles and scans the same programs.
- The stack walk on another Windows. It expects exactly two frames behind `_start`, and those are Windows' own, not ours. If CI finds another number there, that is no fault of the tables.
- The bound for blocks near 5,000: the recursion opens one or two blocks in each call, so a random program stays at about 2,000 (read). `blocks` in G2 has both sides.
- That a random program is refused where it should be. All are accepted.
- `==` between texts, weak numbers and everything else of later increments: the programs don't have them. Every number has its type written down, and none is a literal of 2^63.

### After `main` came in

On 2026-12-26 `main` came in once (ace6ebe), with the frozen IR text, the changed checker, packed `list[u8]`, the
executable writer and the assembler. **The copies are gone:** `compiler/ir/`, `compiler/asm/`, `compiler/pe/`, `object.efe` and their three
drivers are exactly the files of `main`. 22 of the 26 copies were the same already, and the other four (`operand.efe`, `text.efe`,
`functions.efe`, `write.efe`) were older versions from the history of `main`, so nothing of this branch was lost.

**The backend needed no change.** No golden file changed, and only a comment did in the tests. On Windows 11, with the merged tree:

- `backend_text` and `backend_run` pass in a debug build: 46 and 26 tests, with the hashes of the random programs as before.
- The four large tests pass in a release build.
- 12 more random programs (`EFE_SEEDS=6000..6012`, release) equal the interpreter.

The rule of PR 48 for untyped integers doesn't touch increment 1: the backend refuses a program with an untyped number.

### Still open for increment 1

Nothing is left to build. What remains:

- The outside review of G4 and G5, and CI on the three systems, after the push.
- **Known differences** that later increments change: [the list above](#known-differences-from-the-interpreter).
- **For the increment that adds a stub with more than five arguments:** the 8 bytes more in `cut.efe` (see [G3](#g3)).
- **For increment 2:** counting blocks. Until then a program that could open more than 5,000 is refused.
- **For increment 3:** `used()` in `output.efe` gives a 0 after `flush()`, which has to change with the console, and text on a console.
- Never run here: another processor and an older Windows. No test has a console as stdout.

## 7. Related Docs

- [The compiler's design](../self-hosting/compiler.md) and [the runtime](../self-hosting/runtime.md)
- [The backend's design](../self-hosting/backend.md) and [its record](2026-12-24-backend-design.md)
- The records of [the assembler](2026-12-24-assembler.md) and [the executable writer](2026-12-24-pe-writer.md)
- The contracts [`assembly.md`](../self-hosting/assembly.md) and [`object.md`](../self-hosting/object.md)
- [`efe-ir 1`](../ir/efe-ir-1.md)

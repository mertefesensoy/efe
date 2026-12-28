# An x86-64 assembler in Efe

- **Date:** 2026-12-24
- **Status:** the integer instructions, whole files and the driver are done; the parser has
  [its own record](2026-12-24-assembler-parser.md). The SSE, AVX2 and F16C instructions aren't written yet (section 6)
- **Scope:** `compiler/asm/`, `compiler/object.efe`, `compiler/asm_check.efe`, tests in `efe_cli`

The assembler of the independent toolchain (decision 232): from the backend's assembly text
to the machine code, symbols, relocations and imports that the executable writer needs.
Decisions in this record are called `asm-1`, `asm-2` and so on. The owner's own have the project's
numbers: 232, 237 and 320 to 322 in [`memory/MEMORY.md`](../../memory/MEMORY.md).

## 1. Problem / Motivation

Efe ships no LLVM tool, so the text that the backend writes needs an assembler of its own,
written in Efe. A wrong byte here is a wrong program without a message. So the bytes have
to equal those of LLVM's `llvm-mc` for every supported instruction and operand form, on
generated input too, and bad input has to give an error with its line.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-assembler.md` | This record, with the plan. |
| `docs/self-hosting/assembly.md` | Section 6 lists what the assembler doesn't have yet. No rule changes. |
| `compiler/asm/inst.efe` | New: one statement, between the parser and the encoder, and who reports which error. |
| `crates/efe_cli/tests/asm_common/mod.rs` | New: compiles an Efe program that imports modules from `compiler/`, and runs it in the test's process. |
| `compiler/asm/table.efe` | New: the integer instructions, 87 mnemonics in 378 rows. |
| `compiler/asm/encode.efe` | New: one instruction to its bytes, and the errors where no row fits. |
| `crates/efe_cli/tests/asm_encode.rs` | New: every file in `compiler/asm/` compiles; the integer instructions, their errors, and what is noted for names and jumps. |
| `crates/efe_cli/tests/asm_files/integers.txt` | New: 1,905 instructions with their bytes and relocations. |
| `compiler/asm/jumps.efe` | New: which jumps of a function are long, and its code with them. |
| `compiler/asm/assemble.efe` | New: a whole file to an `object.Object`: sections, labels, names, padding, relocations, imports. |
| `compiler/asm_check.efe` | New: the driver, from an assembly file to the object's text form. |
| `crates/efe_cli/tests/asm_assemble.rs` | New: whole objects, functions, the worst chain of jumps, offsets, refused files, changed files, and the driver. |
| `crates/efe_cli/tests/asm_files/functions.txt` | New: 100 texts with the bytes and relocations of their `.text`. |
| `crates/efe_cli/tests/asm_files/whole/` | New: a file with every section and its object, and the refused files with their errors. |
| `crates/efe_cli/tests/asm_forms.rs`, `asm_files/forms.txt` | New: the contract's list of forms against the table, in both directions, and what isn't written yet. |

## 3. Implementation Approach

The dialect and the object are two contracts, `assembly.md` and `object.md`, accepted
by the owner. The code follows draft 8 of the text's, and `compiler/object.efe` came with the executable
writer. This page doesn't repeat them.

```text
text --text.efe, operand.efe--> inst.Line --encode.efe--> bytes --jumps.efe--> object.Object
                                    |            |
                                    |        table.efe
                                    +--- one statement at a time, by assemble.efe
```

**Files and who writes them.** Two agents work at the same time, on either side of
`inst.efe`.

| File | What it does | Side |
|---|---|---|
| `compiler/object.efe` | The object, which the executable writer reads | shared |
| `compiler/asm/inst.efe` | One statement: what the parser produces and the encoder reads | fixed first |
| `compiler/asm/text.efe` | Lines, words, numbers, names, labels, directives | parser |
| `compiler/asm/operand.efe` | Registers, addresses, immediates | parser |
| `compiler/asm_check.efe` | The driver: a file in, `object.text` or an error out | encoder |
| `compiler/asm/table.efe` | The instructions: one row per form | encoder |
| `compiler/asm/encode.efe` | REX, ModRM, SIB, displacement, immediate | encoder |
| `compiler/asm/jumps.efe` | The sizes of a function's jumps | encoder |
| `compiler/asm/assemble.efe` | Sections, labels, symbols, relocations, imports | encoder |
| `crates/efe_cli/tests/asm_common/mod.rs` | Compiles and runs an Efe program that imports the modules | encoder |
| `crates/efe_cli/tests/asm_text.rs` | Tests of the parser | parser |
| `crates/efe_cli/tests/asm_encode.rs` | Tests of the table and the encoder | encoder |
| `crates/efe_cli/tests/asm_assemble.rs` | Tests of whole files and of the driver | encoder |

**The table is data and the encoder is code.** One row per form: mnemonic, kinds of operands,
sizes, prefix, opcode, `/r` or `/digit`, kind of immediate. The first row that fits wins, so
LLVM's preferences among several valid encodings are the order of the rows, in one place.

**Finding the row.** `add` alone has 19 rows and `mov` 15. So a map leads from the mnemonic with
the kinds and sizes of its arguments, packed into one number, to the one to three rows that can fit.
Only a row that takes one register or some numbers then looks at the arguments. An operand that may
be a register or an address is one row with two entries in the map.

**What waits.** The encoder knows no addresses. For a name it writes what is added to the distance,
less the bytes of the immediate after the field, because the processor counts from the
instruction's end. It notes the place in `fixups`, with the addend as the text has it and the number of
bytes after the field, each by itself. A jump is written short, with a zero byte, and noted in
`jumps`. `assemble.efe` and `jumps.efe` finish both.

**A whole file goes through once.** The code of the function at hand is kept by itself, with short jumps.
At the next label with a name, at `.p2align` or at the end of the file, `jumps.efe` finds the sizes, and
the code goes to `.text` with `concat`, which appends in place. The fields of names that stand after a
long jump move with it. Names wait for the end of the file. Then a field whose name is in `.text` too
gets its distance, and every other one becomes a relocation.

**Errors that only the end shows** (undefined names, offsets that leave their section, `call` of
something that isn't code, labels in an empty section) are collected, and the one with the smallest line
is reported. A jump without its label is reported at the end of its function.

**What a call costs.** The interpreter checks a struct field by field when a function takes it and when it
returns it: 1.6 µs for a list, 5 for `encode.Code` with 4 fields, 12 for the assembler's `State` with 15 and for
the parser's `Cursor`, 17.5 for its `Reader` (release, processor time, Windows 11, on a busy machine). So
the encoder's inner functions take the bytes and numbers, and `assemble` deals with instructions in its
own loop. That took `assemble` without the parser from about 300 to 120 µs a line.

**Errors.** Where no row fits, the rows that agree with the line for the longest say which argument
is wrong and what could stand there. So a message can't disagree with the table, and a new row
needs no text: `expected a number from 0 to 63 or `cl`, but found 64`.

### Plan

| # | What | Side | Tested by |
|---|---|---|---|
| 1 | The structure between the two sides, `inst.efe` | both | The shared example built by hand in it, and written back |
| 2 | Lines, words, numbers, names, directives, operands, and their errors | parser | One bad file per kind of error, with its exact message; files with random changes never stop the interpreter |
| 3 | The table and the encoder, integers | encoder | Every form against rules checked by code; by hand against LLVM and `dumpbin` |
| 4 | Labels, jumps, sections, data, relocations, imports | encoder | The shared example gives exactly the shared object; jumps at distances -129 to 128; the worst chain |
| 5 | Floats (SSE2) | encoder | As 3 |
| 6 | The driver, and whole files | encoder | The shared example from the command line |
| 7 | Comparison with `llvm-mc` in CI, on generated input too, and goldens | encoder | [A test and a workflow of its own](2026-12-26-llvm-mc-check.md) |
| 8 | AVX2 and F16C for programs with tensors | encoder | As 3 and 7, when `backend.md` has their list |

## 4. Mathematical / Statistical Details

**Sizes of jumps.** A jump takes 2 bytes if its distance, from the jump's end to its label, is
from -128 to 127, and else 5 (`jmp`) or 6 (`jcc`). A distance depends on the sizes of the
jumps in between. Every jump starts short, and one that doesn't reach its label becomes long,
until nothing changes. Within a function there is no padding, so making a jump longer never
brings another closer to its label. Therefore a jump that is too short with these sizes is
too short in every solution, and the result is the one smallest solution, in whatever
order the jumps are looked at. Each round but the last makes at least one of `n` jumps long,
so there are at most `n + 1` rounds.

**Immediates.** An operand of `b` bits holds the numbers from `-2^(b-1)` to `2^b - 1`: each has one
pattern of `b` bits, and a number `v` of at least `2^(b-1)` has the same one as `v - 2^b`. The form
with one byte and a sign fits if that number with a sign is from -128 to 127. So `add eax,
0xffffffff` takes the byte `FF`, for -1. In a 64-bit instruction the four bytes are extended with
their sign, so `v` has to be from `-2^31` to `2^31 - 1`, and nothing is subtracted.

## 5. Design Decisions

- **asm-1. A statement at a time.** `text.next` reads one statement, and `assemble` deals with it
  before the next. A list of tokens or of lines would hold the whole file in memory once more.
- **asm-2. An instruction has a list of arguments**, not four fixed fields. So there is no operand
  that means "none", and the number of operands is the list's length. Speed didn't decide it: over
  four alternating pairs (80,000 instructions built and read, processor time, release, Windows 11, on a
  busy machine) the list took 3.2 s on average and the fields 3.8 s, with single runs from 1.7 to 5.0 s. An
  earlier version of this page claimed a factor of two, which an independent check couldn't reproduce.
- **asm-3. Each error has one owner.** The parser reports what a line shows by itself, the encoder
  what one instruction needs, and `assemble` what takes more than one line. The head of
  `inst.efe` has the list.
- **asm-4. The words of the instructions come from the table.** The parser gets them as a map, so
  an unknown word is its error, and yet they are listed once.
- **asm-5. A width in bits also tells the kind of register**: 8 to 64 are the general registers, 128
  and 256 the vector ones. So a register and a size in front of an address compare as numbers.
- **asm-6. Byte goldens only after the outside review** of the two contracts, as the owner decided. It
  has passed, and the owner allowed them on 2026-12-24. The bytes in `asm_files/` are the encoder's own,
  written with `EFE_BLESS=1` and then compared with LLVM's by hand, or they come from the cases
  that the CI job confirmed. Nothing that `dumpbin` or the LLVM inside `rustc` wrote is in the repository.
- **asm-7. The file's last line ends in LF too.** The contract asks for LF line ends, and a missing
  one usually means that the text was cut off.
- **asm-8. The texts of the cases don't come from the table.** A script outside the repository wrote
  them from the contract's list of forms. If the table made them, a form missing there would be missing
  in the test too. The other direction is a test: each row of the table is used by some case.
- **asm-9. Cases in the format of the CI job** (`.github/llvm-mc/cases.txt`): bytes, relocations, text. So
  that job's script can read `integers.txt` as it is, once it is allowed to.
- **asm-10. A fixup keeps the addend as the text has it**, and the number of bytes after the field beside
  it. The field needs only their difference. But draft 6 limits the text's number: `name + n` stays inside
  the name's section or points at its end.
- **asm-11. An addend that doesn't fit in 32 bits is refused at its line**, by the parser, and by the encoder
  where the immediate's bytes are taken off. Draft 6 has `assemble` report offsets after the last line, when
  it knows the sizes. A section has at most 2^30 bytes, so these are wrong whatever the sizes are, and
  refusing them early keeps every later sum small. Only which of several errors comes first can differ.

- **asm-12. The sizes of jumps by passes in the order of the text.** Each pass looks at every jump once, so the
  worst chain of `n` jumps takes `n * (n + 1)` looks. A function would need thousands of jumps that each wait
  for the next one before that matters. A queue of the jumps that a change can reach would avoid it, and
  can replace `jumps.growth` without touching anything else.
- **asm-13. A file with nothing but `.intel_syntax noprefix`** gives an object without sections. The writer
  refuses it, because it has no `_start`.

**From draft 7 of the contract**, which the owner accepted on 2026-12-24, and which the code follows: `mov` with 8
and 16 bits in all its forms, `imul` with an immediate only with three operands, and asm-11.

## 6. Verification

Before the code, throwaway probes (release, Windows 11, on a busy machine):

- a small assembler for 19 mnemonics was linear: 167 to 314 µs a line for 10,182 lines, and 152 to 302 for 40,022;
- `dumpbin` read 54,715 generated instructions back as they were written. That shows that the
  bytes mean the text, not that LLVM chooses the same ones.

**Increment 1** (Windows 11, rustc 1.95.0):

- A throwaway program built the 19 statements of the shared example `hello.s` and `End` by hand in the types
  of `inst.efe`. Written back as text, they were the file, byte for byte, and all 19 operands and the
  4 names in them stood at the columns given (release `efe.exe` of 17c4f1f). This covers the
  statements and operands that the example has. `Local`, `Data`, `Address`, `Zero`, `Code`, `big`,
  registers of 8, 16, 128 and 256 bits, an `add` other than 0, and addresses with an index or without a
  base were only type-checked then.
- `cargo test -p efe_cli --test asm_encode` passes in a debug build, and fails when a file in
  `compiler/asm/` has a type error (tried with one).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.

**Increment 3, integers** (Windows 11, rustc 1.95.0, debug build unless it says otherwise):

- `integers.txt` has 1,905 cases: every form of the contract's section 6 for integers with every size, all 16
  registers on both sides, every base and every index with the kinds of displacement, the edges of the
  immediates, and names. All 378 rows are used. Each case is encoded alone, and then all in one piece
  of code, where the bytes have to be the same and the offsets shifted.
- **What the bytes rest on: `llvm-mc` itself.** Version 22.1.2 on `ubuntu-26.04` gives the same bytes and
  relocations for all 1,905 cases (draft PR 42, commit a89cc47, with the file of 209d6e3). Before that they
  had been compared by hand with the LLVM 22.1.2 inside `rustc` 1.95.0 on Windows. Eight cases are
  another spelling of one that is there, such as `0xffffffff` for 4294967295.
- By hand, 45,000 random instructions from a generator that doesn't know the table (seeds 1 to 3)
  gave the bytes and relocations of the same LLVM, without a difference.
- 90 bad instructions give the expected text and column: the number (up to 8), kinds and sizes of the operands,
  addresses with and without a size, and one step beyond the immediates' ranges and the counts.
- **How far `name + n` may go is tested without LLVM.** Inside one section LLVM refuses a number that the
  field can't hold, but for a name in another section it writes the low 32 bits (the owner saw it with
  Clang 22.1.8). With 0, 1, 2 and 4 bytes after the field, the
  numbers around both limits, -2^31 plus those bytes and 2^31 - 1, give the bytes worked out in the test, or
  the exact error and its line.
- The encoder was broken on purpose in 21 places, one at a time. The tests failed for 20. The last, `>`
  for `>=` where a number gets its sign, changes nothing while only rows of 16 bits and more ask for a
  byte with a sign: there `2^(b-1)` is none with either sign. With 8 bits, 128 is the byte -128, so a row
  of 8 bits would need a test of its own.
- An independent check of 209d6e3 compared about 300,000 more instructions with the LLVM inside `rustc` and
  with `dumpbin`, and found no wrong byte. It found two checks without a test (counts above 15 and 31, and
  numbers above 2^63 - 1 for operands below 64 bits) and a hint with the wrong size. They have tests now.
- The test helper took modules that import each other, which `efe` refuses. An independent check
  suspected it, and two temporary modules showed it. Now the helper fails with the cycle's names.
- Time grows with the input: 10,000, 40,000 and 160,000 instructions in one piece of code took 1.8, 7.5 and
  26.6 s, 165 to 190 µs each (one run each, release `efe.exe` of 17c4f1f, on a busy machine).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- `cargo test --workspace` passed at commit 2300f7c (debug, Windows): 97 groups, 1,208 tests, none
  failed, 1 ignored. After it came only the one-operand `imul` with the changed error for a wrong number of
  operands ("1 to 3"), `object.efe` of draft 6, comments and test lines, and of the tests only `asm_encode`
  was run again.
- Not checked here: vector registers, and that the encoder gets what the parser really makes, because
  these tests build the operands with a small reader of their own. The next ones go through the parser.

**Increment 4, whole files** (Windows 11, rustc 1.95.0, debug build unless it says otherwise). These tests go through
the parser, `assemble` and `object.text`, and `object.broken` finds nothing in any object:

- **`hello.s` gives exactly `hello.obj.txt`**: `hello_s_gives_exactly_hello_obj_txt` runs the driver and compares all
  712 bytes of the file, without trimming anything. It has nothing that depends on the system, but only
  Windows has run it so far. A second file has every section in another order
  than the object's, comes back to `.text`, and uses names before they are defined.
- Three programs of the executable writer's tests give the objects that its author made by hand from the
  same texts (`dumpbin` had read those back). One of them, `pointers`, names `ws2_32.dll` and `ntdll.dll` for two
  imports, to test the writer with several DLLs. A text can't say that: every import is in
  `kernel32.dll`. So the test puts that name in their place, and everything else is equal.
- `functions.txt` has 100 texts. 12 come from the CI job's `cases.txt`, among them its six jumps at the limits,
  127 and 128 bytes forward, 128 and 129 backward. The others are pairs of jumps where one byte decides
  about both, all 16 conditions short and long, what moves behind a long jump, and 70 random texts.
- 150 jumps that each wait for the next one, the most passes possible, against bytes worked out in the test.
- **Offsets, without LLVM**, which accepts them all: `lea`, `.quad` and `.rva` with names in `.text`, `.rdata` and
  `.bss`, on both sides of each end of the section. The five texts that wrap back into 32 bits are among
  the refused files: the parser refuses four of them and the encoder one. Two more that pass both are
  refused at the end.
- 63 refused files, at least one for each rule that takes more than a line, with the exact place and text. The
  limit of 1 GiB is tested without making the bytes, and with exactly 1 GiB in `.bss`, which is accepted.
- **Each refusal that drafts 6 and 7 added has a case of its own**, 27 in all, in `refusals_of_drafts_6_and_7`:
  `imul` with a number missing, with one operand too many, and with a register as the third; offsets of 2^31 and
  -2^31 - 1, and -2^31 before an immediate, each reported at its line although the next line has an error too;
  offsets one byte outside the section on both sides; offsets on import slots; instructions and local labels
  in other sections; and sections of 2^30 + 1 bytes. By hand, the LLVM inside `rustc` accepts 15 of the 25
  that don't need a gigabyte. It reads `imul rax, rbx, rcx` as an APX instruction (`62 F4 FC 18 AF D9`), which
  most processors can't run.
- 400 files changed at random: none stops the interpreter. Files with a gigabyte of zeros are left out. In
  `.data` the contract allows them, but the interpreter ran out of memory at 8 GiB for one: a `list[u8]`
  takes at least 8 bytes for each until it is packed (decision 223).
- **By hand, against the LLVM inside `rustc`** (sections, symbols and relocations of the whole object): the 98
  texts, all five objects, 38 random files of 60 functions (46,526 lines and 12,203 jumps), chains of
  150 and 400 jumps, and 29 of 150 randomly changed files, all that were accepted. No difference. So
  LLVM accepted each file that `assemble` accepted. `functions.txt` still needs its run in CI.
- The driver, through the `efe` command: the shared example and the three programs of the writer from file to
  file; one error each from the parser, the encoder, the end of a function and the end of the file; a
  character outside ASCII, a byte that isn't UTF-8, a missing file, and a missing argument. After an error the
  old object is still there.
- Processor time of `assemble` on text like a backend's (release `efe.exe` of 17c4f1f, on a busy machine): 10,023
  lines 5.4 to 5.6 s, 20,023 lines 12.9 s, 40,023 lines 18.3 s, so 460 to 640 µs a line. **The parser takes
  about 420 of them**, encoding about 60 and `assemble` about 60. 800 jumps in a chain take 6.0 s.
- Not checked: a `.text` that passes 1 GiB because its jumps grow, where the line reported is the one that
  ends the function; and running the code.

**Draft 8 of the contract.** Data in `.text` is refused, an instruction whose two addresses once stopped the
assembler gives an error, and the contract's list of forms is a test. After it `cargo test --workspace` passed at
0885a82 (debug, Windows, rustc 1.95.0): 1,233 tests, none failed, 1 ignored.

### On `main` (2026-12-26)

`main` at `3995373` came in without a conflict. `compiler/object.efe` is the same file on both sides. The tests read
the executable writer's files in `pe_files/` now, so the copies are gone. The checker's rule 347, that an operation
comes after the line that settles its type, changed nothing here.

**What isn't written yet** stands at the end of section 6 of `assembly.md`: 28 SSE instructions with 60 forms, and the
table of AVX2 and F16C in `backend.md` with 46 examples. `what_is_not_built_yet_is_refused` puts each of the 106 in
a file, and each gives an error with its line and column. The owner decided that the assembler merges without
them (decision 321).

**The independent check of the parser** is finished; its results are in [the parser's record](2026-12-24-assembler-parser.md). It
also planted ten forms in the table, such as `movss` with two registers only, and the tests of the contract's list
noticed each. **Two things to keep in mind when the missing instructions come:** `EFE_BLESS` writes the encoder's own bytes,
so the cases of a new form need LLVM's or a hand's. And an AVX2 example that is built has to move to a test that it is
accepted, or nothing reports a form of it that is missing.

The 45,000 random instructions of increment 3 ran again on `main`'s checker and interpreter: the bytes and
relocations are still those of the LLVM inside `rustc`.

## 7. Related Docs

- [The Efe compiler and its two fixed points](../self-hosting/compiler.md)
- [The Efe runtime](../self-hosting/runtime.md)
- The contracts: [the assembly text](../self-hosting/assembly.md) and [the object](../self-hosting/object.md)
- [The executable writer](2026-12-24-pe-writer.md)

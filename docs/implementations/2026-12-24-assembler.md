# An x86-64 assembler in Efe

- **Date:** 2026-12-24
- **Status:** in progress: increments 1 and 3 are done, 2 is the parser's
- **Scope:** `compiler/asm/`, `compiler/object.efe`, `compiler/asm_check.efe`, tests in `efe_cli`

The assembler of the independent toolchain (decision 232): from the backend's assembly text
to the machine code, symbols, relocations and imports that the executable writer needs.
Decisions here are called `asm-1`, `asm-2` and so on, until they get the project's numbers
after the freeze of `efe-ir 1`.

## 1. Problem / Motivation

Efe ships no LLVM tool, so the text that the backend writes needs an assembler of its own,
written in Efe. A wrong byte here is a wrong program without a message. So the bytes have
to equal those of LLVM's `llvm-mc` for every supported instruction and operand form, on
generated input too, and bad input has to give an error with its line.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-assembler.md` | This record, with the plan. |
| `compiler/object.efe` | New: the object, byte for byte the contract's. |
| `compiler/asm/inst.efe` | New: one statement, between the parser and the encoder, and who reports which error. |
| `crates/efe_cli/tests/asm_common/mod.rs` | New: compiles an Efe program that imports modules from `compiler/`, and runs it in the test's process. |
| `compiler/asm/table.efe` | New: the integer instructions, 87 mnemonics in 378 rows. |
| `compiler/asm/encode.efe` | New: one instruction to its bytes, and the errors where no row fits. |
| `crates/efe_cli/tests/asm_encode.rs` | New: every file in `compiler/asm/` compiles; the integer instructions, their errors, and what is noted for names and jumps. |
| `crates/efe_cli/tests/asm_files/integers.txt` | New: 1,905 instructions with their bytes and relocations. |

## 3. Implementation Approach

The dialect and the object are two contracts, `assembly.md` and `object.md`, written by the
lead and accepted by the owner. The code follows draft 6. This page doesn't repeat them.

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
| `compiler/object.efe` | The object: a copy of the contract's | the lead's |
| `compiler/asm/inst.efe` | One statement: what the parser produces and the encoder reads | fixed first |
| `compiler/asm/text.efe` | Lines, words, numbers, names, labels, directives | parser |
| `compiler/asm/operand.efe` | Registers, addresses, immediates | parser |
| `compiler/asm_check.efe` | The driver: a file in, `object.text` or an error out | parser |
| `compiler/asm/table.efe` | The instructions: one row per form | encoder |
| `compiler/asm/encode.efe` | REX, ModRM, SIB, displacement, immediate | encoder |
| `compiler/asm/jumps.efe` | The sizes of a function's jumps | encoder |
| `compiler/asm/assemble.efe` | Sections, labels, symbols, relocations, imports | encoder |
| `crates/efe_cli/tests/asm_common/mod.rs` | Compiles and runs an Efe program that imports the modules | encoder |
| `crates/efe_cli/tests/asm_text.rs` | Tests of the parser and the driver | parser |
| `crates/efe_cli/tests/asm_encode.rs` | Tests of the encoder and of whole files, and later the comparison with LLVM | encoder |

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
| 6 | The driver, and whole files | parser | The shared example from the command line |
| 7 | Comparison with `llvm-mc` in CI, on generated input too, and goldens | encoder | After the outside review of the contracts |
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

**Left for `assemble.efe`, from draft 6:** offsets that leave the section, offsets on an import slot,
sections of more than 2^30 bytes, and instructions and local labels outside `.text`. LLVM accepts these
texts, so each needs a test of its own.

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
- Not checked here: whether a name exists and where, the sizes of jumps, and `call` to an import, which are
  `assemble.efe`'s and `jumps.efe`'s; vector registers; and that the encoder gets what the parser
  really makes, because these tests build the operands with a small reader of their own.

## 7. Related Docs

- [The Efe compiler and its two fixed points](../self-hosting/compiler.md)
- [The Efe runtime](../self-hosting/runtime.md)
- The contracts `docs/self-hosting/assembly.md` and `docs/self-hosting/object.md`, which the lead adds

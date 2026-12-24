# An x86-64 assembler in Efe

- **Date:** 2026-12-24
- **Status:** in progress: increment 1 is done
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
| `crates/efe_cli/tests/asm_encode.rs` | New: every file in `compiler/asm/` compiles. |

## 3. Implementation Approach

The dialect and the object are two contracts, `assembly.md` and `object.md`, written by the
lead and accepted by the owner as drafts. This page doesn't repeat them.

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

## 5. Design Decisions

- **asm-1. A statement at a time.** `text.next` reads one statement, and `assemble` deals with it
  before the next. A list of tokens or of lines would hold the whole file in memory once more.
- **asm-2. An instruction has a list of arguments.** With four fixed fields instead, building
  and reading 80,000 instructions took 9.1 to 20.3 s, and with a list 2.6 to 8.4 s (three runs
  each, release, Windows 11, on a busy machine: the ratio counts, not the times).
- **asm-3. Each error has one owner.** The parser reports what a line shows by itself, the encoder
  what one instruction needs, and `assemble` what takes more than one line. The head of
  `inst.efe` has the list.
- **asm-4. The words of the instructions come from the table.** The parser gets them as a map, so
  an unknown word is its error, and yet they are listed once.
- **asm-5. A width in bits also tells the kind of register**: 8 to 64 are the general registers, 128
  and 256 the vector ones. So a register and a size in front of an address compare as numbers.
- **asm-6. No byte goldens before the outside review** of the two contracts, as the owner decided.
  Draft 5 of the contracts, from the same day, says that it has passed. The tests of increment 1 use
  none. Comparisons with Microsoft's `dumpbin` and with the LLVM 22.1.2 inside `rustc` are made by hand
  and described here. Nothing from either is in the repository.
- **asm-7. The file's last line ends in LF too.** The contract asks for LF line ends, and a missing
  one usually means that the text was cut off.

## 6. Verification

Before the code, throwaway probes (release, Windows 11, on a busy machine):

- a small assembler for 19 mnemonics was linear, with 160 to 200 µs a line for 10,182 and 40,022 lines;
- `dumpbin` read 54,715 generated instructions back as they were written. That shows that the
  bytes mean the text, not that LLVM chooses the same ones.

**Increment 1** (Windows 11, rustc 1.95.0):

- A throwaway program built the 20 statements of the shared example `hello.s` by hand in the types
  of `inst.efe`. Written back as text, they were the file, byte for byte, and all 19 operands and the
  4 names in them stood at the columns given (release `efe.exe` of 17c4f1f). This covers the
  statements and operands that the example has. `Local`, `Data`, `Address`, `Zero`, `Code` and
  addresses with an index have only been type-checked.
- `cargo test -p efe_cli --test asm_encode` passes in a debug build, and fails when a file in
  `compiler/asm/` has a type error (tried with one).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.

## 7. Related Docs

- [The Efe compiler and its two fixed points](../self-hosting/compiler.md)
- [The Efe runtime](../self-hosting/runtime.md)
- The contracts `docs/self-hosting/assembly.md` and `docs/self-hosting/object.md`, which the lead adds

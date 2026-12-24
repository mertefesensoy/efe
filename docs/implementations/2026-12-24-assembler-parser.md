# The assembler's text parser

- **Date:** 2026-12-24
- **Status:** planned
- **Scope:** `compiler/asm/text.efe`, `compiler/asm/operand.efe`, `crates/efe_cli/tests/asm_text.rs`

Increment 2 of [the assembler in Efe](2026-12-24-assembler.md): from the text of an assembly
file to the statements of `compiler/asm/inst.efe`. Decisions here are called `asm-text-1`,
`asm-text-2` and so on, until they get the project's numbers.

## 1. Problem / Motivation

The assembler reads text that the backend writes and that people write for the runtime. A
misread number or address becomes a wrong program without a message, and an error without a
place costs whoever wrote the line their time. So the parser has to

- read exactly the dialect of the contract `assembly.md`, sections 1 to 4, and nothing more: what
  it accepts by mistake, `llvm-mc` may refuse or read in another way;
- name the line, the column and what it expected, for every kind of bad input;
- never stop the interpreter, whatever the text is;
- take time linear in the text.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/implementations/2026-12-24-assembler-parser.md` | This record, with the plan. |

## 3. Implementation Approach

### Plan

| # | What | Tested by |
|---|---|---|
| 1 | `operand.efe`: the place in the text, errors, words, numbers, names, then registers, immediates and addresses | Through 2 |
| 2 | `text.efe`: `start` and `next`, lines, labels, directives, strings | `hello.s` and a file with every form, written back and compared with the source by code that shares nothing with the parser |
| 3 | Every kind of bad input that belongs to the parser | A table of texts, each with its exact line, column and message |
| 4 | Limits of numbers | A table around 2^63, 2^64, each directive's range, displacements and scales |
| 5 | Mutated text, from a generator with a fixed seed | No runtime error; verdict and meaning equal to those of a second, small recognizer in Rust |
| 6 | Linear time | Copies counted by the interpreter don't grow with the text; times for 10,000 and 40,000 lines, by hand |

The driver `compiler/asm_check.efe` needs the encoder's `assemble.efe` and comes later.

### How it reads

One pass over the bytes from left to right, without a list of tokens or lines. Every function
takes the place in the text and returns the next one. The first error is kept, and from then
on nothing moves, so the error reported is the leftmost one of the first bad line.

## 4. Mathematical / Statistical Details

**Numbers.** A number is from -2^63 to 2^64 - 1. Arithmetic in Efe stops at an overflow, so the
size is decided before the value is computed: a decimal number by its count of digits and, with
20 digits, by comparing them as text with those of 2^64 - 1, which is the same as comparing the
numbers since both have the same length and no leading zero. A hexadecimal number fits if it has
at most 16 digits after its leading zeros. The value is kept as its 64 bits: `m` for a number
without a sign, and `0 - m` modulo 2^64 for one with it.

## 5. Design Decisions

- **asm-text-1. What stands inside a line is in `operand.efe`,** also words, numbers and errors, and
  `text.efe` has the lines and statements. Imports can't form a cycle: `text.efe` calls the
  operands' code, so what both need has to be in the lower file.
- **asm-text-2. Blanks may stand between any two tokens, and nowhere else.** `[rbp-8]`, `a.b :` and
  `rep  movsb` are read as LLVM reads them. The sign of a number is part of it, so `mov eax, - 5`
  is an error, though LLVM takes it: the contract has "a number with an optional `-`".
- **asm-text-3. A control character is an error everywhere, also in a comment.** The contract only
  says ASCII. A carriage return is the case that matters: LLVM ends a comment there, so
  `# x<CR>mov eax, 1` is an instruction for it (tried with the LLVM 22.1.2 inside rustc 1.95.0).
- **asm-text-4. An address with only a displacement is `[16]` or `[-16]`.** The contract writes a
  displacement as `+ n` or `- n` and doesn't say how it looks when it stands alone. The case
  `[16]` is in the CI comparison. The LLVM inside rustc accepts `[-16]` and refuses `[+16]`.
- **asm-text-5. A number counts by its value,** wherever the contract names one: the fill byte
  `0xcc` may be written `0xCC` or `204`, the scale 8 as `0x8`, and `-0` is 0.
- **asm-text-6. The leftmost error wins,** also over a last line without its end. A file that ends in
  the middle of a statement gets the error of that statement.

## 6. Verification

Nothing yet beyond the probes named above.

## 7. Related Docs

- [The assembler in Efe](2026-12-24-assembler.md), the record of the whole track
- The contract `docs/self-hosting/assembly.md`, which the lead adds

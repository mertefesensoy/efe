# The assembler's text parser

- **Date:** 2026-12-24
- **Status:** implemented
- **Scope:** `compiler/asm/text.efe`, `compiler/asm/operand.efe`, `crates/efe_cli/tests/asm_text.rs`

Increment 2 of [the assembler in Efe](2026-12-24-assembler.md): from the text of an assembly
file to the statements of `compiler/asm/inst.efe`. Decisions in this record are called
`asm-text-1`, `asm-text-2` and so on.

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
| `docs/implementations/2026-12-24-assembler-parser.md` | This record. |
| `compiler/asm/operand.efe` | New: the place in the text and its first error, words, numbers, names, registers and addresses. |
| `compiler/asm/text.efe` | New: `start` and `next`, lines, labels, instructions, directives and strings. |
| `crates/efe_cli/tests/asm_text.rs` | New: the tests, with a second reader of the dialect in Rust. |
| `crates/efe_cli/tests/asm_files/text/write.efe` | New: writes back what the parser read. |
| `crates/efe_cli/tests/asm_files/text/hello.s` | New: the contract's example. |
| `crates/efe_cli/tests/asm_files/text/forms.s` | New: every form of the dialect that the parser tells apart. |
| `crates/efe_cli/tests/asm_files/text/errors.txt` | New: 319 refused texts, each with the place and message of its error. |

## 3. Implementation Approach

**One pass, one statement at a time.** `text.next(r)` goes past empty lines and comments, reads one
statement into `r.got`, and stops at the start of the next line. There is no list of tokens or
lines. At the end of the file it gives `End`, however often it is called, and after an error it does
nothing.

**A cursor that keeps the first error.** Every reading function takes a `Cursor` and returns the next
one. It goes past the blanks before what it reads. An error is kept with its byte offset, and later
ones change nothing. So straight code needs no check after each step, and only loops and uses of
what was read look at `ok`. The pattern is that of the IR reader (`compiler/ir/source.efe`).

**What keeps every text from stopping the program.** The interpreter stops at a slice inside a
character, an index outside a list, and an overflow. Therefore

- `byte(src, i)` answers -1 outside the text, and looking ahead only uses it;
- slices are only taken between offsets that a scan over ASCII found;
- a number's size is decided before its value is computed (section 4), and its sign belongs to it
  from the start, so nothing is negated afterwards: -2^63 has no opposite in an `i64`.

**Messages** are "expected X, but found Y", at the byte that is wrong. A remark follows where the
reason isn't obvious: `` expected a name, but found `.L3`: only a jump takes a local label ``.
Characters outside ASCII, control characters and a byte-order mark are named by their code point,
also when they break a word in the middle. **A remark says what helps at that place.** `words are lowercase`
stands only behind a word that has a meaning there in small letters, such as `MOV` or `[RAX]`: whoever wrote
`call WriteFile` would only write `writefile`. Behind `call`, the remark on any other word is how a label looks,
and behind a jump that it takes a local one, such as `.L3`.

**Limits stand in one place each**: `OFFSET_MIN` and `OFFSET_MAX`, for what is added to a register or a
name, `LOCAL_MAX` and `ZERO_MAX`.

## 4. Mathematical / Statistical Details

**Numbers.** A number is from -2^63 to 2^64 - 1. Arithmetic in Efe stops at an overflow, so the
size is decided before the value is computed: a decimal number by its count of digits and, with
20 digits, by comparing them as text with those of 2^64 - 1, which is the same as comparing the
numbers since both have the same length and no leading zero. A hexadecimal number fits if it has
at most 16 digits after its leading zeros. The value is kept as its 64 bits: `m` for a number
without a sign, and `0 - m` modulo 2^64 for one with it, where `m` is at most 2^63. Every other range
is checked on this value together with `big`, which says that the number is above 2^63 - 1. Without
`big`, 2^64 - 1 would look like -1 and pass as a `.byte`.

**Strings.** The escape `\abc` is the byte `64a + 8b + c`, and `a` is at most 3, so it is at most 255.

**Time.** Each byte is looked at a bounded number of times: a word is scanned to find its end, to check
a name, and for the byte behind it, and a label's name a second time. Lists grow in a local variable that
alone holds them, so a push takes constant time on average.

## 5. Design Decisions

- **asm-text-1. What stands inside a line is in `operand.efe`,** also words, numbers and errors, and
  `text.efe` has the lines and statements. Imports can't form a cycle: `text.efe` calls the
  operands' code, so what both need has to be in the lower file. A third file would be the
  alternative, and can still be cut out without changing a function.
- **asm-text-2. Blanks may stand between any two tokens, and nowhere else.** `[rbp-8]`, `a.b :` and
  `rep  movsb` are read as LLVM reads them. The sign of a number is part of it, so `mov eax, - 5`
  is an error, though LLVM takes it: the contract has "a number with an optional `-`".
- **asm-text-3. A control character is an error everywhere, also in a comment.** The contract
  has this rule now. A carriage return is the case that matters: LLVM ends a comment there, so
  `# x<CR>mov eax, 1` is an instruction for it (tried with the LLVM 22.1.2 inside rustc 1.95.0).
- **asm-text-4. An address with only a displacement is `[16]` or `[-16]`.** The contract
  says so now. The case
  `[16]` is in the CI comparison. The LLVM inside rustc accepts `[-16]` and refuses `[+16]`.
- **asm-text-5. A number counts by its value,** wherever the contract names one: the fill byte
  `0xcc` may be written `0xCC` or `204`, the scale 8 as `0x8`, and `-0` is 0.
- **asm-text-6. The leftmost error wins,** also over a last line without its end. A file that ends in
  the middle of a statement gets the error of that statement.
- **asm-text-7. The limits of draft 6.** `.zero` takes 0 to 1073741824, and `.L<n>` 0 to 2^63 - 1. What is
  added to a name has 32 bits with its sign, since no section holds more. Whether it stays inside the
  name's section is known after the last line, so `assemble` checks that. `__imp_` alone isn't a name.
  Instructions and local labels outside `.text`, and an offset on an import slot, are `assemble`'s errors.
- **asm-text-8. Loops over bytes are `for` with a `return`.** 40,000 scans of a word of 26 letters took 0.7
  to 0.9 s that way, and 2.5 to 2.7 s with a `while` and a counter (two runs each, start-up of 0.3 s
  included, release).
- **asm-text-9. The tests have a second reader.** Writing back and reading again only shows that the
  parser agrees with itself. So the module `reference` in `asm_text.rs` reads the dialect in another
  way, by cutting a line into tokens and matching patterns, and shares no code or table with it. The
  same author wrote both, so a misreading of the contract could be in both. The comparison with LLVM in
  section 6 covers a part of that.
- **Decision 339, the owner's (2026-12-26): three sentences for the contract.** The independent check found
  three places where the parser was right and the contract unclear or silent. The number of a local label "is
  decimal, without a leading zero, because it is a part of the name", though a number counts by its value
  elsewhere: `.L3` and `.L03` are two labels for LLVM. "As in `disp`, `n` itself has no sign" now also holds
  for an offset behind a name, so `.quad a.b + -8` is refused, which LLVM reads as `a.b - 8`. And "the last line
  ends in LF too". The parser didn't change.

## 6. Verification

Windows 11, rustc 1.95.0. `cargo test -p efe_cli --test asm_text` runs all tests in a debug build, in
6 to 10 s:

| Test | What it shows |
|---|---|
| `files_are_written_back` | `hello.s` and `forms.s`, without their comments, come back byte for byte |
| `spellings_are_read` | Other spellings of blanks, comments, numbers, escapes and names, and what is left to the encoder's side |
| `registers_have_their_numbers` | The writer's tables are in the processor's order, and `forms.s` has all 96 registers |
| `errors_have_their_place_and_message` | 319 refused texts, each with its exact line, column and message |
| `the_rules_of_decision_339` | The three sentences of decision 339, with 11 refused texts and 5 that are fine. With each refusal taken out of the parser, one at a time, it fails |
| `numbers_end_where_they_should` | 14 places for a number, each with 16 values around its limits, 2^63, 2^64 and 2^100, in decimal and in hexadecimal |
| `changed_text_is_read_or_refused` | 6,000 changed texts from a fixed seed never stop the interpreter. The parser and the second reader accept the same ones, with the same statements and columns, and refuse the others in the same line |
| `nothing_is_copied_twice` | Four times the text makes no more copies of lists or strings, for 9 shapes of text |

**The tests can fail.** The final code (97db1ff) was broken on purpose in 31 ways, one at a time, and each
made at least one test fail. For each test, one that it noticed:

| Test | The code was changed so that |
|---|---|
| `files_are_written_back` | `rdx` and `rbx` were swapped |
| `spellings_are_read` | a tab wasn't a blank |
| `registers_have_their_numbers` | the writer's table had `dil` before `sil`; `forms.s` lacked `r15b` |
| `errors_have_their_place_and_message` | a carriage return could stand in a comment; `rsp` could be an index |
| `numbers_end_where_they_should` | a range didn't look at `big`, which only this test noticed |
| `changed_text_is_read_or_refused` | `\400` was accepted; `next` read on after an error |
| `nothing_is_copied_twice` | a second variable held the list of numbers, operands or bytes, which only this test noticed |

**The whole workspace.** On the final code, all on Windows:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | nothing to change |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warning |
| `cargo test --workspace` | 1,210 tests passed, none failed, 1 is ignored (`footprint`, which was so before) |
| `EFE_ASMTEXT_MUTANTS=150000 EFE_ASMTEXT_SEED=77 cargo test -p efe_cli --test asm_text changed_text -- --nocapture` | passed: 24,402 of 150,000 changed texts were accepted, and the two readers agree on all of them. The number belongs to the refused texts of that time, since the changes start from them |

Two faults were found by the tests while writing, and both would have stopped the interpreter:
negating a refused 2^63, and a slice that ended before it began, in the message on a fill byte.

**By hand, with the LLVM 22.1.2 inside rustc,** by throwaway scripts that nothing in the repository needs:

- LLVM takes `forms.s` as it is.
- The whole of `forms.s` was respelled eight times at random (blanks, comments, empty lines, hexadecimal, the
  fill byte). LLVM gave the same object for each as for what the parser wrote back, byte for byte.
- Single instructions and data lines of `forms.s`, without labels, jumps and the directives at the start of a line,
  were respelled in the same way, and characters in them changed: 12,418 texts from six seeds. The parser
  accepted 4,150. LLVM refused 118 of those. All 118 were read, and each has operands that its instruction doesn't
  take, such as `mov sp, bpl` or `mov` alone, which is the encoder's to report. For the other 4,032 LLVM gave the
  same object for the text as spelled and as written back.

**Time** (release `efe.exe` of 17c4f1f, the least of 3 runs, counted as cycles and CPU time of the process
because other jobs were running, so the figures are indicative):

| Text such as the backend writes | At 1f01edc | Final code, on a busier machine |
|---|---|---|
| 10,000 lines, 228 KB | 502,000 cycles a line, 178 µs | 1,452,000 cycles a line, 511 µs |
| 20,000 lines | 640,000, 231 µs | 1,307,000, 462 µs |
| 40,000 lines, 921 KB | 491,000, 174 µs | 1,426,000, 516 µs |
| 80,000 lines | 597,000, 213 µs | not finished |

There is no trend in either column, so the time is linear. The difference between them is the machine: run in
turn five times on 10,000 lines, the code of 1f01edc took 13.8 to 15.9 billion cycles, the final code 12.8 to
15.5, and the plan's probe, which leaves out most of the checks, 6.2 to 8.1. So the parser needs about
twice as long as that probe. A single line with four times as many numbers, operands, characters of
a string, of a name or of a comment took 3.4 to 4.6 times the cycles, and four times as many empty lines
4.2 times. What doesn't depend on the machine's load is `nothing_is_copied_twice`.

**An independent check** by somebody who wrote none of it (2026-12-24 and 2026-12-26; Windows 11, release) found no wrong
result. It has its own reader of the dialect, written before it read the parser:

- 559,640 texts (beginnings of lines, rows of tokens, lines from the grammar, changed files, one edit in a line, and 150,000 texts
  of the test's kind) are accepted or refused alike, with the same statements and the same line of the error.
- **Two findings of its first part,** both corrected: `words are lowercase` stood behind names such as `WriteFile`, and three
  planted breaks in strings went unseen (`\a` and `\b` as escapes, and the byte 0x7F). The refused texts have them now. Each
  was planted again, and two tests noticed each.
- **Its second part** went over the corrected parser. The first form of the new remark told somebody who wrote `jmp L3` how
  a name looks, though no jump takes one. It names `.L3` now. That last change was made after the check, and only the tests
  went over it.
- **549 changes of one token,** each against all the assembler's tests: 6 don't compile, 483 were noticed, and 60 weren't. Of the
  60, four changed a result: `r16` as a register, `G` and `:` as hexadecimal digits, and a capital `A` that is none. Each has a
  case now, was planted again, and was noticed. 19 change only the column or the text of an error. For the other 37 no
  text showed a difference. Strings, register names and whole statements weren't changed.

**Not checked:** memory use; the time on a quiet machine; Linux and
macOS; and, apart from `[16]`, the spellings of section 5 with `llvm-mc` itself, in CI.

## 7. Related Docs

- [The assembler in Efe](2026-12-24-assembler.md), the record of the whole track
- The contracts: [the assembly text](../self-hosting/assembly.md) and [the object](../self-hosting/object.md)

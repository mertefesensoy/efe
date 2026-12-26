# The assembler against LLVM's `llvm-mc`

- **Date:** 2026-12-26
- **Status:** implemented
- **Scope:** `crates/efe_cli/tests/`, `.github/workflows/llvm-mc.yml`

## 1. Problem / Motivation

[The assembler in Efe](2026-12-24-assembler.md) has to give the same bytes as LLVM's `llvm-mc` for every
instruction and form that it has, also on generated input. Until now that rested on a probe
([#42](https://github.com/mertefesensoy/efe/pull/42)) and on comparisons by hand. A probe ends with its pull request, and
nobody repeats a comparison by hand after each change. So the check has to run in CI for good.

LLVM is only a reference, and only in CI (decision 232). The owner's order (decision 321) says how: a Rust test without
Python, which a normal run leaves out and which gives its reason, and a workflow of its own. It never skips
silently.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_cli/tests/asm_llvm.rs` | New: the comparison, and the generator of random files |
| `crates/efe_cli/tests/asm_files/not_built.txt` | New: 68 cases for the instructions that aren't built yet, from #42 |
| `crates/efe_cli/tests/asm_common/mod.rs`, `asm_forms.rs` | The contract's list of forms is read in the shared part. Each AVX2 and F16C example of `backend.md` needs its case in `not_built.txt`, and the assembler refuses every case there |
| `.github/workflows/llvm-mc.yml` | New: installs Ubuntu's `llvm-22`, and runs the four tests that need it |
| `README.md` and the documents in `docs/self-hosting/` | They say that the check exists. No rule of the contracts changed |
| `compiler/asm/text.efe` | Only the remark behind `jmp` with something unknown: "a jump to a name takes a local label", since `jmp` also takes a register or an address |

## 3. Implementation Approach

Four tests need `llvm-mc`. `EFE_LLVM_MC` names it.

| Test | What it compares |
|---|---|
| `cases_have_the_bytes_of_llvm` | The bytes and relocations in `integers.txt`, `functions.txt` and `not_built.txt` with LLVM's. The ordinary tests compare the first two files with Efe's assembler, on every system |
| `whole_files_are_equal` | Both assemblers on the shared example, the writer's three programs, and the texts of `functions.txt`. Also on files with every section, unusual spellings and all kinds of data, an import in each place that takes one, each alignment from 1 to 4,096 in each section, and jumps and calls across 70,000 bytes of code |
| `random_files_are_equal` | Both assemblers on 40 generated files with about 31,000 lines. Each file has all of the assembler's forms once |
| `a_difference_is_noticed` | That the comparison can fail: LLVM gets a text in which one thing has changed, for 14 changes |

**What is compared.** `asm_llvm.rs` reads LLVM's COFF object itself, and the text form of Efe's. Of both it takes each
section's alignment, size and bytes, the names with their section and offset, the names that are only used, and each
relocation's place, kind and name. An empty section doesn't count. LLVM aligns `.text`, `.data` and `.bss` to 4 at
least, and Efe's object says what the file asks for, so there the larger of that and 4 is expected. That would hide a wrong 1 or 2, so the test also works out each section's alignment
from the `.p2align` lines of the text, and holds Efe's object to it.

**The random files.** The generator takes the forms from `forms.txt`, which was written from the contract and not from
the assembler's table. Registers, addresses and numbers are random, with the ends of each range and the places where
an encoding changes more often. Local labels stand anywhere in their function, so jumps are short and long. Names in
code and data have offsets that stay inside their section. The same seed gives the same file on every system. A
failure names the seed of its file, the place, and the bytes of both.

**It can't pass without comparing.** The tests fail if `EFE_LLVM_MC` isn't set, if the program doesn't start, if its
version isn't 22.1.2, and if there is nothing to compare. A run in which no test ran would pass too, so the workflow
wants all four. Each side has to give an object for each text.

## 4. Mathematical / Statistical Details

How often a random file has a jump at the very limit of one byte: with that limit off by one in `jumps.efe`,
2 of the 40 files differ, on each side. The fixed cases in `functions.txt` have those jumps every time.

## 5. Design Decisions

- **llvm-check-1. The version is a constant of the test,** and the workflow only installs the package. So there is one
  place to change, and an update of Ubuntu's package shows up as a wrong version, not as changed bytes.
- **llvm-check-2. A failure where LLVM is missing.** The alternative, to pass with a note, is what decision 321
  forbids. In a normal run the tests are listed as ignored, with the reason.
- **llvm-check-3. Each case of a file goes to `llvm-mc` alone,** as in the probe. In one common file a wrong case could
  move the others. It takes about 2,100 starts of the program.
- **llvm-check-4. A second generator, in Rust.** The ones used by hand are Python and stay outside the repository. This one
  shares no code with the assembler.
- **llvm-check-5. The cases of what isn't built come along.** #42 closes, and its bytes for the AVX2 and F16C examples
  were worked out from the processor manual. When an instruction gets built, the test in `asm_forms.rs` fails until its cases
  have moved to the encoder's file.
- **llvm-check-6. A workflow of its own,** so `ci.yml` installs nothing but Rust, and a problem with
  Ubuntu's package doesn't turn the other jobs red.

## 6. Verification

Where LLVM 22.1.2 is installed:

```text
EFE_LLVM_MC=/usr/lib/llvm-22/bin/llvm-mc cargo test -p efe_cli --test asm_llvm -- --ignored --nocapture
```

`EFE_ASM_SEED` and `EFE_ASM_FILES` give other random files.

**By hand, on Windows 11, debug build.** `llvm-mc` itself runs only in CI. In its place stood a small program outside the
repository that gives each text to the LLVM 22.1.2 inside `rustc` 1.95.0 and returns the object:

- All four tests pass: 2,073 cases, 109 whole files, and the 40 random files with 31,280 lines.
- 750 more random files from three other seeds, with 586,515 lines, are equal.
- **Faults planted in the assembler,** one at a time, each noticed by the random files alone: `cmovcc` with the condition of its
  neighbour, both limits of a short jump off by one, a small immediate or displacement up to 126 instead of 127, and
  sections without their alignment.
- **An independent check** by somebody who wrote none of it, on commit 85d8a8b. They read the objects with a reader of their own, and
  compared 29 files of their own, 150 more random files, and files with 65,533 to 65,536 relocations in a section: all
  equal. The assembler was right everywhere. The check lacked input: four faults in large alignments and in distances above 32 KiB
  went unseen by every test. It also couldn't tell alignments below 4 apart in three sections, would have dropped objects
  that LLVM's side lacked, and was satisfied with one passed test. All of that is closed. Eleven of their
  faults, six in the assembler and five in the comparison, were planted again, and each is noticed.
- **The check fails** without `EFE_LLVM_MC`, with a path that has no program, and with a program that isn't
  LLVM. The workflow's last line refuses a run of 0 tests.

**In CI:** the first run of the workflow comes with this pull request.

**Not checked:** `llvm-mc` itself, until CI runs. The probe compared only the bytes and relocations of `.text` with it, so the other
sections, the alignments and the names meet it for the first time there. Whether `rustup` is on GitHub's Ubuntu 26.04 machine
shows up there too. That LLVM and the assembler refuse the same texts, which they don't on purpose. The random files have
no `.pdata` and `.xdata`, no alignment above 64 and no distance above 16 bits inside `.text`: only the fixed files do.

## 7. Related Docs

- [The order of the pull requests](../self-hosting/compiler.md#the-order-of-the-pull-requests), row 6
- [`assembly.md`](../self-hosting/assembly.md), the contract
- [The assembler in Efe](2026-12-24-assembler.md) and [its text parser](2026-12-24-assembler-parser.md)

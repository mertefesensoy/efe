# A CI job that asks LLVM's assembler

## Problem / Motivation

The assembler that track C writes in Efe has to give the same bytes as `llvm-mc`. The contract for
the assembly dialect, `assembly.md`, rests on expectations about which of several encodings LLVM
picks. If one is wrong, the table, the goldens and the backend would all be built on it. LLVM's tools run only
in CI (the owner's rule), so the check is a job there, and it comes before the encoder.

The job is a probe on a branch of its own. It isn't meant to merge as it is: track C's own test
replaces `cases.txt` and `check.py` once it exists.

## What Changed

| File | Change |
|---|---|
| `.github/workflows/llvm-mc.yml` | New: on each pull request, installs Ubuntu's `llvm-22`, checks that it is 22.1.2, and compares |
| `.github/llvm-mc/cases.txt` | New: 215 cases, each with the bytes and relocations that the contract expects |
| `.github/llvm-mc/integers.txt` | New: 1,905 cases of the encoder's integer instructions, a copy of track C's test file at 209d6e3 |
| `.github/llvm-mc/check.py` | New: assembles each case alone and compares `.text` and its relocations |

## Implementation Approach

Each case is a file of its own with `.intel_syntax noprefix` and `.text` in front, so one wrong case
can't move another. `check.py` reads the COFF object itself: the section's bytes, and for each relocation
its offset, kind and symbol. It prints every case, right or wrong, and fails if one differs or if there are
none.

The expected bytes were worked out by hand from the processor manual's tables, not taken from LLVM.

## Design Decisions

- **llvm-mc-1. Pinned to `ubuntu-26.04` and 22.1.2.** That is the version of Ubuntu's package (read on its
  package page) and of the LLVM inside rustc 1.95.0. The job fails when the version changes, so an update shows up as
  that and not as changed bytes.
- **llvm-mc-2. A workflow of its own,** so `ci.yml` still installs nothing but Rust, and a problem with the
  package doesn't turn the tests red.
- **llvm-mc-3. Python for the probe.** It is on the runner, and the file doesn't stay. A Rust test in
  the workspace would have to be written twice, since track C brings its own.

## Verification

- **In CI:** draft PR 42, commit a89cc47, on `ubuntu-26.04` with `Ubuntu LLVM version 22.1.2` in the log:
  189 cases of `cases.txt` and 1,905 of `integers.txt`, 0 wrong. The first run, commit 3f0e310, had 134 and took
  13 seconds. 49 of the 189 are the example lines of the AVX2 and F16C table in `backend.md`, so each of its rows has
  a case. Six spellings came with commit bff94f1 (195 cases, 0 wrong),
  and `imul` with an immediate and the small forms of `mov`, for draft 7 of the contract, with the next commit.
- **By hand, on Windows 11:** the first 189 cases through the LLVM 22.1.2 inside rustc 1.95.0
  (`global_asm!`), all equal. Two needed a second run, because rustc had failed to load `core` while
  memory was short. The script for this isn't in the repository.
- **The comparison can fail:** a case with another valid encoding of `sub rcx, rdx` (`48 2B CA`) gives
  `WRONG` and exit status 1, and so does a file without cases.
- **The version check can fail:** its lines, run on `22.1.20`, `22.1.8` and a text without a version, refuse all
  three. In CI only the right version has been there.
- **Where the bytes of the 49 come from:** a script that knows the manual's encoding columns (prefix, map, W, opcode) and
  builds VEX, ModRM, SIB and displacement from them, without LLVM. It isn't in the repository.
- **Not checked:** forms of the dialect that have no case here. `xmm8` and higher in a VEX instruction is one:
  `backend.md` doesn't use them, and LLVM then exchanges operands to get a shorter prefix.

To run it where LLVM is installed:

```text
python3 .github/llvm-mc/check.py /usr/lib/llvm-22/bin/llvm-mc .github/llvm-mc/cases.txt
```

## Related Docs

- `docs/self-hosting/compiler.md`, for the toolchain without dependencies
- `docs/self-hosting/assembly.md`, once the contract is committed

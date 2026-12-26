# The release workflow of version 0.1.0

- **Date:** 2026-12-26
- **Status:** planned. The first step, a trial of the static Linux build, is written and hasn't run yet.
- **Scope:** `.github/`, and later `START.txt` and `CHANGELOG.md`

## 1. Problem / Motivation

Version 0.1.0 is a preview for people who have no Rust (decision 352). They need a file that they can download,
unpack and start. The owner chose the design from question cards (decisions 357 to 360).

The riskiest part comes first. Nobody has built `efe` as a static Linux program yet. It brings its own C library,
musl, with its own `exp`, `log`, `sin`, `cos`, `tanh` and `pow`, so the last digits of a result can differ from
those of the normal build. Its memory management is another one too, and Efe's interpreter allocates a lot.

## 2. What Changed

| File | Change |
|------|--------|
| `.github/workflows/static-linux.yml` | The trial, in every pull request. It goes away before the merge, and the release workflow takes over what stays. |
| `.github/static-linux/digits.efe` | Prints 28,000 results of the seven math functions, in `f32` and `f64`. |
| `.github/static-linux/compare.sh` | Counts the lines that differ between two builds, and times both on the slowest examples. |
| `.github/static-linux/start.sh` | Starts the finished file on another system. |
| `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md`, `docs/self-hosting/compiler.md` | Decisions 357 to 360, the next action and the order. |

## 3. Implementation Approach

The trial has three parts:

- **All tests,** in a release build, once with the static build and once with the normal one. A test that fails only
  with the static build is the finding that matters. The run lists the names and stays red. No test is loosened, and
  no expected digit changes: the owner decides.
- **Digits and speed,** with both builds on one machine. The digits are compared line by line, and a difference doesn't
  fail the run. The speed is the median of five runs each, one build after the other.
- **Starting the finished file** on Ubuntu 22.04, and in an Alpine container, which has no glibc. The normal
  build runs there as well, only to show the difference.

The two training examples read files that aren't in the repository. Both builds get the same made-up files of the same
size, so nothing is downloaded. The losses mean nothing there, only the time does. One epoch and 20 steps are enough for it.

The later steps, as the owner decided them:

- **Four zips** (357), each with `START.txt`, the examples and the licences (358), and one file with the SHA-256 of all four.
- **Each zip is tested after unpacking,** on its own system, in a folder outside the repository whose name has a space
  and a letter that isn't English. `efe` must still be executable on Linux and macOS. The Windows one builds
  `primes.efe`, and the `.exe` runs.
- **The tag starts it** (359). Every job only reads, but for the one that makes the draft. That one never runs for a
  pull request, and stops if a release for the tag exists.

## 4. Mathematical / Statistical Details

The points are x = 0.012006·i − 12.0017 for i from 0 to 1,999. `log`, `pow` and `sqrt` take |x| + 0.001, so that they
are defined. `pow` has the exponent 1.7. Efe prints a float with the fewest digits that name it, so two lines are equal
exactly if the results are the same float. `sqrt` is a check of the check: its result is fixed by IEEE 754, so it may
never differ.

## 5. Design Decisions

- **A workflow of its own for the trial,** and not a job in `ci.yml`: it is temporary, and `ci.yml` stays as it is.
- **Both builds run the tests.** The normal one passes them in a debug build in every CI run. Without its release build
  beside it, a failure could come from the release build and not from musl.
- **Digits are reported and don't fail the run.** Two C libraries may round differently, and Efe's tests allow for that
  between Windows, Linux and macOS already. Only a failing test shows that Efe promises something that no longer holds.
- **The Windows build was tried before the cards:** with its C runtime inside it is 3% larger, needs only files that
  belong to Windows, and printed the same as the normal one.

## 6. Verification

Run here, on Windows, from the repository's root:

```sh
bash .github/static-linux/compare.sh <normal efe> <other efe>
```

- With the normal Windows build and the one with its C runtime inside, no line of 28,000 differs, and nine programs
  print the same.
- With a build whose output was changed on purpose, 83 lines of `exp f32` are reported.

**Not checked yet:** everything about the static Linux build, because nothing has run on Linux. That is what the
trial is for.

## 7. Related Docs

- [Version 0.1.0](../self-hosting/compiler.md#version-010) and its order
- [`efe build`](2026-12-26-efe-build.md)
- `memory/MEMORY.md`, decisions 352 and 357 to 360

# Room for parallel work on the backend

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** `.github/`, `compiler/backend/`, the tests of `crates/efe_cli`, documents

## 1. Problem / Motivation

Several parts of the native backend are about to be built at the same time. Three things were in the way. All code of ops was in
one file, `body.efe`, and all lists of what is covered in another, so two changes would always have met. The tests of the
backend were two files whose helpers no third one could use. And the checks ran only for pull requests, and took more than
20 minutes on Windows, one step after the other.

## 2. What Changed

| File | Change |
|------|--------|
| `.github/workflows/quick.yml` | New: a quick check of each push to `lane/**` and `wave/**`, which keeps `efe.exe`, and a patch of the expected files if a test fails |
| `.github/native-tests.sh` | New: lists the tests that start a real `.exe`, and runs every second one |
| `.github/workflows/ci.yml` | The job `test` is three jobs now: `lint`, `debug`, `release`. It finds `backend_run*` and `backend_text*` by their names |
| `.github/workflows/llvm-mc.yml` | Runs on `lane/**` and `wave/**` too |
| `compiler/backend/body.efe` | Has only functions and the list of ops |
| `compiler/backend/state.efe` | New: what the code of all ops shares, such as where a value is, loads, stores and the code of a failed check |
| `compiler/backend/flow.efe`, `numbers.efe`, `printing.efe` | New: `match` and loops; constants, conversions and powers; `print` |
| `compiler/backend/covered.efe` | New: the lists of what is covered, one for each group of ops, which were in `facts.efe` |
| `compiler/backend/facts.efe`, `program.efe` | Use the new files |
| `crates/efe_cli/src/toolchain.rs`, `native.rs`, `tests/backend_files/tools/` | Name the new files |
| `crates/efe_cli/tests/backend_common/native.rs`, `texts.rs` | New: the helpers that were in `backend_run.rs` and `backend_text.rs` |
| `docs/reference.md`, `docs/roadmap.md`, `docs/self-hosting/compiler.md` | Say how the checks run, that items 7 and 8 come first now, and that 1 to 12 of the order are done |

## 3. Implementation Approach

**Code only moved.** No rule, no text of the backend and no expected file changed. A new group of ops gets a file beside `flow.efe`, and a
list of its own in `covered.efe`.

**A new test file is found by its name.** `backend_run_<name>.rs` starts programs, on Windows only. `backend_text_<name>.rs` looks at the
text, on every system. Nobody has to add it to a workflow.

**`native-tests.sh` can't forget a test.** It asks Cargo for the list, gives each job every second name, and fails if fewer tests ran than it
asked for, or if the list is suspiciously short.

## 4. Mathematical / Statistical Details

None. The change is purely structural.

## 5. Design Decisions

- **`quick.yml` doesn't replace `ci.yml`.** It has no debug tests, no macOS and no Rust 1.85, so a pull request still needs the whole.
- **Three jobs, not more.** Each job builds the project for itself, so a further split saves less than it costs.
- **The patch of expected files** is made only after a failure, by the way that exists already (`EFE_BLESS`). It is a proposal, and never applied by
  itself.
- **The lists of what is covered stay literal**, so the test that compares them with the table in `backend.md` still reads them from the source.

## 6. Verification

- A script compared the files before and after: each line of code of `body.efe` is in one of the four files, and the lists in `covered.efe` have
  the same 382 entries.
- The tests in a release build with overflow checks on Linux, and those that start a program on Windows: see `quick` on the branch.
- **The new `ci.yml` runs for the first time with the pull request of this work.** There the number of tests on each system is compared with the
  last run on `main` before it.
- Not checked: nothing was built or run on a developer's machine.

## 7. Related Docs

- [Reference: continuous integration](../reference.md#continuous-integration)
- [The native backend](../self-hosting/backend.md)

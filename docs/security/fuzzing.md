# Fuzzing the parser

Each night GitHub gives the lexer and the parser random texts for an hour. The tool, `cargo fuzz`, sees which code each text reaches and goes on from those
that reach something new. The normal tests have random texts too, but they are always the same and learn nothing.

## What is fuzzed, and what may not be

**Only the lexer and the parser.** What counts as a fault:

- a panic, more than 10 seconds for one text, or more than 2 GB of memory;
- a broken rule of the normal tests: each position lies inside the text, the errors stand in order, every error can be shown, and so on. They are in
  `crates/efe_lexer/tests/common/mod.rs` and `crates/efe_parser/tests/common/syntax.rs`, and both kinds of test use the same files.

**The log of a run and everything that it keeps are public.** For the parser that is fine: it has no `unsafe` code, so its faults are panics, and a panic is no danger to
anybody. **Nothing that handles memory or the files of strangers may be fuzzed here before it is settled how a serious finding stays private.** That
means the interpreter, `load_idx`, the runtime, the backend and finished programs. Before the checker is added, somebody has to think about it again too.

`crates/efe_cli/tests/fuzz_folder.rs` holds this: another package of Efe in `fuzz/Cargo.lock`, or another file in `fuzz/fuzz_targets/`, is an error.

## Why it is no part of Efe

- **`fuzz/` is a workspace of its own** with its own `Cargo.lock`. The `Cargo.toml` of the repository doesn't name it, so no command for Efe builds it.
- **Its seven packages from crates.io** are `libfuzzer-sys`, and `arbitrary`, `cc`, `find-msvc-tools`, `jobserver`, `libc` and `shlex`, which it needs. The lock file has the hash
  of each. Efe's own `Cargo.lock` still has only `efe_*`. The same test holds both lists.
- **`cargo-fuzz` and the nightly compiler have exact versions,** and nothing that anybody downloads is built with them. `cargo-fuzz` is named by its version and not by a hash: crates.io
  never changes a version that is out, and we trust that here.
- **The workflow `fuzz.yml` may only read the repository.** It starts by the clock or by hand, never for a pull request.
- **It keeps its inputs in GitHub's cache,** and drops those that add nothing at the end of each run. No other workflow may use the cache or name `fuzz`, so nothing from there gets into a release. `workflows.rs` checks that.

## When a night is red

1. Open the run. The step **Fuzz** shows the panic with its line, or the broken rule. If it is about the time or the memory, it says so.
2. Take the input: the artifact `parser-findings` has the text as it was found, and a smaller one whose name begins with `minimized-from-`. They stay for 90 days. The log of
   **Make the finding small** shows both too, with `\n` and other special characters as `od -c` writes them. Making it small can fail. Then only the first one is there.
3. Write a normal test with the smaller text: to `crates/efe_parser/tests/recovery.rs`, or to the file about that part of the language. Call `common::parsed(src)`, which checks every rule, and say which errors
   the text has to give. For a fault of the lexer, use `common::checked(src)` in `crates/efe_lexer/tests/`. See that the test fails.
   Put the smaller text into `fuzz/found/` as well, with a name that says what it is. Each night starts with the texts there, and a normal test of the parser reads all of them.
4. Fix the fault, and see that the test passes. Test and fix go into one pull request.
5. Start the workflow by hand on `main` when it is merged.

Until the fix is on `main`, each night probably stops at the same fault after a short time, because a run ends with its first finding.

**If a finding is more than a panic,** or if you aren't sure, write no test and no issue. Report it [in private](../../SECURITY.md).

## Run it yourself

It needs Linux or macOS, a C++ compiler, and the nightly that `fuzz.yml` names:

```sh
rustup toolchain install nightly-2026-12-15 --profile minimal
cargo +nightly-2026-12-15 install cargo-fuzz --version =0.13.2 --locked
mkdir -p fuzz/corpus/parser
cargo +nightly-2026-12-15 fuzz run --sanitizer none parser fuzz/corpus/parser examples fuzz/found -- -max_total_time=60 -timeout=10 -max_len=8192 -dict=fuzz/efe.dict
```

Put the name of a file in place of the three folders, and it tries only this text. `--sanitizer none` is there because the parser has no `unsafe` code, and because a sanitizer needs more of the stack
than Efe has.

## Raise a version

- **A package:** change `fuzz/Cargo.toml` or run `cargo update --manifest-path fuzz/Cargo.toml -p <package> --precise <version>`, which builds nothing. Then change the list in `fuzz_folder.rs`.
  Prefer a version that has been out for some weeks: a bad one is mostly found in the first days.
- **The nightly and `cargo-fuzz`:** change them in `fuzz.yml` and on this page, and start the workflow by hand.
- **Efe itself:** a new version number of Efe has to go into `fuzz/Cargo.lock` too, at `efe_lexer` and `efe_parser`. `fuzz_folder.rs` says so.

## What it can't find

- **A wrong tree.** It sees panics, hangs and broken rules, and not that a text was read with another meaning.
- **A fault behind several exact letters, or behind many repetitions.** A planted panic for a name of three certain letters wasn't found in 40 minutes, and one at the eighth bound of a `where` wasn't found in 25.
- **Anything behind the parser,** and anything that happens only on Windows or macOS.
- **That there is nothing.** Quiet nights say only that this way finds nothing more.
- **A parser that changed its interface:** no normal run builds `fuzz/`. If a change breaks it, the next night is red in the step **Fuzz**, without a finding.

GitHub switches the clock off when the repository has had no activity for 60 days. The page of the workflow under **Actions** says so, and has the button to switch it on again.

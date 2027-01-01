# Threat model

Who could attack Efe, the people who use it, the programs that it makes and its releases. For each: what protects today, and what doesn't.

- **State:** 2027-01-01, the tree that this file came with. It describes what is there, and promises nothing.
- **What counts as checked:** each line of the tables says how. *Read* means that somebody read the code and didn't run it. *Test* names a test
  that runs in CI. *Run* means tried once, in [the record](../implementations/2027-01-01-release-trust.md). *Asked* means
  that GitHub's interface gave the answer on that day.
- **A serious hole that isn't fixed yet doesn't stand here.** Whoever finds one [reports it in private](../../SECURITY.md), and it becomes
  public with its fix.

## What is worth protecting

1. The computer and the files of somebody who uses Efe.
2. The source: what is on `main` is what the next release is built from.
3. The files of a release: many people run them without reading the source.
4. The meaning of a program: an `.exe` has to do what its source says.

## Where the borders are

**A program that you run is not held back.** `efe run` and a finished `.exe` have all rights of the person who starts them: they read and
write any file that this person can. There is no sandbox, and no rule in this page changes that. So the line that matters is between *looking at*
a file and *running* it:

| Command | What a stranger's file may do with it |
|---|---|
| `efe check`, `efe ir` | Be read, and make errors appear. It must never run, and never write but for the file after `-o` |
| `efe build` | The same, and the program goes to one file. `--keep` adds two. The program doesn't run |
| `efe run`, a finished `.exe` | Everything that you can do |

`efe check`, `efe ir` and `efe build` don't run the program. They only work out constant numbers where a size or a pattern needs them
(read: `main.rs`, `native.rs`, and `fold` in `efe_check`).

## 1. The source and its build

**Who:** somebody who gets into the owner's account, who makes a pull request with something hidden in it, or who changes an action, a
tool or a library that the build uses.

| Protects today | How it was checked |
|---|---|
| No library from anywhere else. `Cargo.lock` has seven packages, all in this repository | Read |
| Every action is named by a commit hash. Each job has only the rights that it needs, and no checkout leaves a token behind ([the list](workflows.md)) | Test `workflows.rs`, and 15 planted faults |
| A pull request from a copy of the repository can only read, and there are no secrets that it could take. Whoever contributes for the first time needs an approval before anything runs | Asked: no secrets, no variables, no self-hosted machines, approval for first-time contributors |
| No build takes files from a cache, so an earlier run can't leave something for a release | Read: no cache in any workflow. Asked: no cache exists |
| GitHub looks for passwords and keys in commits, and blocks a push with one | Asked: both are on. Not tried with a real key |
| Only the owner can write to the repository. There are no deploy keys | Asked |
| `main` can't be deleted or overwritten, and changes only through a pull request. No account is excepted, the owner's neither | Asked: an active rule without a bypass. Not tried |

| Doesn't protect | |
|---|---|
| **The owner's account is the one key to everything.** No second person has to agree to a pull request, and the account can switch the rules for `main` and the tags off again | Asked: no approval is required. How the account itself is protected wasn't checked |
| The owner's commits and tags aren't signed, so the name in them proves nothing. Only a merge on GitHub's page has GitHub's signature | Asked, for the last 30 commits on `main`: 5 are signed. Checked for the tag `v0.1.0` |
| Rust, the machines of GitHub and their tools are trusted. Rust is pinned to a version and not to a hash | Read |
| A hidden change that everybody reads over. Every change is public, but that helps only if somebody looks | |

## 2. Somebody who uses Efe

### A hostile `.efe` file

| Protects today | How it was checked |
|---|---|
| The lexer, parser, resolver, checker, IR and interpreter have no `unsafe` code. Rust then stops a wrong index instead of reading other memory | Read: `#![forbid(unsafe_code)]` in all seven crates. The compiler enforces it |
| The source has no code that uses the network or starts another program | Read: a search for `std::net` and `Command` in `crates/*/src` finds nothing. An Efe program has no operation for it either |
| Deep nesting gives an error and doesn't use up the stack: 256 levels, and 1,024 for an expression | Tests `stack.rs`, `limits.rs` |
| Random and damaged text gives errors, and no panic and no endless loop | Tests `fuzz.rs` of four crates, with fixed inputs. They aren't guided by what an input reaches |
| Text from a program can't become an instruction. The texts that it prints reach the assembler in plain ASCII between quotes, with every other byte, `"` and `\` as a number. Names reach it with only letters, digits, `_`, `.` and `$` | Read: `ascii` in `compiler/backend/data.efe`, `spelled` in `names.efe` |

| Doesn't protect | |
|---|---|
| **Nothing limits time and memory.** A small file can keep `efe check`, `efe build` or `efe run` busy for very long, or take all memory. One `grad` has a limit of 2 GiB for its tape, and nothing else has one | Read. No worst case was looked for |
| An error shows the line of the source as it is. A comment or a text in it can hold control characters, and then the terminal gets them: they can change colours, or hide and fake what stands on the screen. With a file that you don't trust, send the errors to a file first | Read: `render.rs` of the lexer. Not tried |
| A panic ends the command with a message from Rust. That is a fault to report, but no danger to other memory | |

### A hostile IR file

**No command of `efe` takes an IR file.** `efe build` makes the IR itself and hands it over inside the process. Only
`compiler/ir_check.efe`, a tool for work on Efe, reads one from outside.

| Protects today | How it was checked |
|---|---|
| The reader runs in the interpreter, so a wrong index is an error there too | Read |
| Every rule of the format has a file that breaks it, and its error | Test `ir_reader.rs`, `each_rule_s_file_gets_its_error` |
| Randomly changed files give an error, or come back unchanged | Test `ir_reader.rs`, `a_mutated_file_is_an_error_or_comes_back` |

| Doesn't protect | |
|---|---|
| Nobody has checked what the backend makes of an IR file that passes the reader and that our own compiler would never write | |
| When the reader runs as an `.exe` later, these checks have to hold without the interpreter under them | |

### A hostile data file

| Protects today | How it was checked |
|---|---|
| `load_idx` compares the sizes in the header with the length of the file before it makes the tensor. A header that lies is an error | Read `idx.rs`. Test `idx.rs` of `efe_interp` |
| `read_text` refuses bytes that aren't UTF-8, and says where. `load_bytes` and `read_bytes` take any bytes | Read `file_io.rs`, `text.rs` |
| Nothing in a data file is ever run: there is no format that holds code | Read |

| Doesn't protect | |
|---|---|
| A whole file goes into memory, however large it is. A file without an end, such as `/dev/zero`, is read until the memory is full | Read |
| What the program does with the data is the program's own business. Printed text goes to the terminal as it is | Read |

### A hostile folder

| Protects today | How it was checked |
|---|---|
| An import names only letters, digits, `_` and dots, so it can't say `..` or an absolute path. It starts at the folder of the first file | Read `modules.rs` |
| `efe` reads no settings from the folder, and runs nothing that lies there | Read |
| A file is written beside its destination under a new name and then renamed, so an interrupted write leaves the old file. A file with that name is never opened | Read `file_io.rs`. Test `file_io.rs`, `failed_replacement_cleans_up_and_keeps_the_destination` |
| `efe build` never writes over a source file of the program | Test `build.rs`, `a_file_that_must_stay_is_never_written` |

| Doesn't protect | |
|---|---|
| **An import follows a link.** If `part.efe` in the folder is a link to a file somewhere else, that file is read | Run on Linux |
| **`efe build app.efe` replaces an `app.exe`** in the current folder without asking | Run on Linux |
| Windows looks for a program in the current folder first in some shells. So starting `efe` by its name inside a stranger's folder may start the stranger's `efe.exe`. Efe can't prevent that | Not tried |

## 3. The `.exe` files that Efe makes

**Who:** somebody who gives a finished program hostile input. Today a native program reads no file and no argument, only its own code: `efe build`
covers numbers, functions, loops and printing. So there is little to attack yet, and the protections matter for what comes.

| Protects today | How it was checked |
|---|---|
| **Windows loads the program at a random address,** also above 4 GiB (`DYNAMIC_BASE` and `HIGH_ENTROPY_VA`) | Read `compiler/pe/write.efe`: the field is `0x8160`. Run: the header of a built program. Test `pe_writer.rs` requires that Windows moved its programs |
| **Data can't run as code** (`NX_COMPAT`), and no section can be both written and run: code is read and run, constants are read, variables are read and written | The same |
| Whole numbers that overflow and a division by 0 end the program with an error. Lists and tensors, where an index could be wrong, aren't covered by `efe build` yet | The tests `backend_run*.rs`, which compare with the interpreter |
| The stack has a known limit: a program that could need more than 64 MiB isn't built | Tests `backend_text.rs`. The design is in [backend.md](../self-hosting/backend.md#8-the-stack) |
| A program uses only `kernel32.dll`. It is on Windows' list of libraries that always come from its own folder (`KnownDLLs`), so a file of that name beside the program isn't loaded | Run: the import table of a built program. Read: the list on one Windows 11. Not tried with such a file |

| Doesn't protect | |
|---|---|
| **There is no Control Flow Guard.** With it, Windows checks each call through an address in a register before it happens. The bit for it, `0x4000`, isn't set, and the tables for it aren't written. Today the backend prints no such call in its own code: the only calls through an address are those of Windows' functions, over the import table. That changes with increment 7, and it is decided then whether Efe gets it | Read |
| No shadow stack is asked for, and no secret value guards a return address | Read: the writer makes no debug directory, which would hold the mark for it |
| The file isn't signed. Windows may warn about it | Run: the header has no signature |
| The fields above were checked on Windows 11 only | |

`efe.exe` itself is a program from Rust's compiler, and not from Efe's. In the files that the release workflow makes, `efe.exe`
has the same three protections and no Control Flow Guard either, and needs only libraries of Windows itself. On Linux and macOS `efe` is
loaded at a random address too, and on Linux its stack can't run as code (run: the headers of all four, from the rehearsal).

## 4. The releases

**Who:** somebody who wants people to download another file than the one that was built, or who wants to change what is built.

| Protects today | How it was checked |
|---|---|
| From the next release on, each file has a proof of its workflow, commit and tag, and [anybody can check it](check-a-download.md). A draft is made only if all proofs are right | Read. Everything but the signing was run: see below |
| The tag has to fit the version, and its commit has to be on `main` | Read `release.yml`. It ran for 0.1.0 |
| The build has no write access, and the job with write access runs nothing from the repository | Test `workflows.rs` |
| The Linux file is built in a container that is pinned by its digest | Read `old-linux.sh` |
| The program that `efe build` makes of `primes.efe` has to have the same bytes on all four systems, or there is no release | Run |
| A draft is public only after the owner has pressed the button | Read |
| A tag that starts with `v` can't be moved, overwritten or deleted, so it keeps naming the commit that was released | Asked: an active rule without a bypass. Not tried |
| The files of a release can't be changed or replaced once it is published, from the next release on | Asked: immutable releases are on. Not tried |

| Doesn't protect | |
|---|---|
| **The files of 0.1.0 have no proof,** and get none | Asked, for all five files |
| **The signing itself has never run.** It writes into a public log that nobody can delete from, so it wasn't tried. Its first run is the next release | |
| **No file is signed for Windows or macOS.** That needs a certificate, which Efe doesn't have | Read |
| **The files of 0.1.0 can still be replaced** by whoever has the owner's account. It was published before releases were locked, and the checksums beside the files wouldn't show it | Asked: GitHub doesn't call this release immutable |
| A build isn't repeatable: nobody has shown that the same commit gives the same `efe` twice | Not tried |
| The compiler of Efe will be built by itself later. A hidden fault in one version could then pass to the next | Not relevant yet |

## What Efe doesn't try to stop

- A program that you run on purpose, and that does harm.
- Somebody who already has your account on your computer, or the owner's account at GitHub.
- Guesses about secrets from the time that a program takes. Efe has nothing for writing cryptography.

## When to change this page

With each new way in: a command that reads a new kind of file, a native program that reads files or arguments, a call through a register, a
new action or right, a new place to download Efe from.

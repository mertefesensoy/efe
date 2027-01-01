# Errors show hidden characters, and a stranger's folder can't hang `efe check`

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** `crates/efe_lexer`, `crates/efe_interp` (`error.rs`, `value.rs`, two calls), `crates/efe_cli`, `runtime/report.efe`,
  `runtime/fail.efe`, `docs/security/threat-model.md`

## 1. Problem / Motivation

Three gaps, the first two from the threat model:

1. **An error printed a line of the source, a name or a path as it was.** A terminal obeys control characters, so a stranger's file
   could change colours, or hide and fake what stands on the screen. A character such as U+202E turns the direction of writing round, so
   a line looks different from what it is.
2. **A stranger's folder could stop `efe check`.** With an import that is a pipe it waited for ever, and with one that leads to `/dev/zero`
   it read until the memory was full. And `efe ir own.efe -o own.efe` replaced the source with its IR.
3. **One message named a type that doesn't exist.** A whole number made by `/` that met a float without a type got
   ``can't become `a float` `` and the hint `a float(…)`, which nobody can write.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_lexer/src/visible.rs` | New. The one rule in Rust: which characters are hidden, and their visible form |
| `crates/efe_lexer/src/lib.rs` | Exports `visible` |
| `crates/efe_lexer/src/render.rs` | Message, label, hint and source line are visible. Padding and carets count the width of the visible form |
| `crates/efe_interp/src/error.rs` | The path in `-->` and in `called from` is visible |
| `crates/efe_interp/src/value.rs`, `interp.rs`, `ops.rs` | `idiv_as_float` takes a type or none, with words for none |
| `crates/efe_lexer/src/quote.rs` | New. `one_line`: a quoted piece of the source on one line |
| `crates/efe_check/src/` (six files), `crates/efe_parser/src/parser/exprs.rs` | Messages and hints quote the source through `one_line` |
| `compiler/ir_check.efe` | The name and the text of an IR file are visible in its errors |
| `crates/efe_cli/src/main.rs` | `shown` for every printed path. `source_at`: an output that is a source file |
| `crates/efe_cli/src/modules.rs` | Visible names and paths. `read_module` refuses an import that isn't an ordinary file or has more than 64 MiB. `path_of`: the real path of a module |
| `crates/efe_cli/src/native.rs` | Visible paths, options and reasons. The question about source files is now that of `main.rs` |
| `runtime/report.efe` | The same rule for native programs, with the widths |
| `runtime/fail.efe` | The words and the hint for a division without a type |
| `crates/efe_cli/tests/hidden.rs`, `backend_run_hidden.rs`, `strangers_folder.rs` | New tests |
| `crates/efe_cli/tests/hidden_places.rs`, `backend_run_hidden_places.rs`, `strangers_paths.rs` | New tests, from an independent check of this work |
| `crates/efe_cli/tests/ir_reader.rs` | A file name with hidden characters |
| `.github/workflows/ci.yml`, `.github/native-tests.sh` | The files about names and paths, `hidden*` and `strangers_*`, run with their slow tests, and on Windows with each push |
| `crates/efe_cli/tests/backend_run.rs`, `build.rs` | The new words, and the new size and hash of `primes.exe` |
| `docs/security/threat-model.md` | Three holes became protections |

## 3. Implementation Approach

**One rule.** `is_hidden` in `visible.rs` decides. `visible(text)` gives the text with each hidden character as `\u{…}` in lowercase hex. It
borrows the text if there is nothing to show, so errors without such characters stay byte for byte the same. A tab in a source
line stays, because the caret line has one in the same place. In a path, a name or a message a tab and a line end are shown by number.

| Hidden | What it is |
|---|---|
| U+0000 to U+001F, U+007F to U+009F | Control characters |
| U+061C, U+200E, U+200F | Marks of direction |
| U+202A to U+202E, U+2066 to U+2069 | Turning the direction, and its end |

**Pieces of the source in a hint.** Some hints quote an expression, as in ``keep it: `a = push(a, 2)` ``. If it goes over several lines, its line
ends and tabs are nothing that somebody has hidden. So `one_line` puts the piece on one line before it goes into the words. A piece with a comment, or
with more than 60 characters after that, becomes `…`. A hidden character in the piece stays, and the renderer shows it. The checker has one
function, `text`, that quotes, and it always goes through `one_line`.

**Paths stay data until they are printed.** The same path is opened, compared and given to the build tool. So it is made visible only in the
message.

**Native programs** have the source lines and paths in their tables as they are. `report.efe` decodes them letter by letter and prints the visible form.
Nothing there can fail a check or call itself: every read is below the length of the text, and a letter that is cut at the end counts
with the bytes that there are. The tables and the backend didn't change.

**What an import may be.** `read_module` asks `std::fs::metadata` before it opens the file. That follows links. What is neither a file nor a folder
is refused, and so is a file about which the system gives no answer. The question has to come first, since opening a pipe already waits. Then it reads at
most 64 MiB and one page. It doesn't trust the size that the system names, because files in `/proc` have none. A missing file and a folder keep their
own messages. Only imports are asked. The file that the command names is read as in 0.1.0.

**An output that is a source.** `source_at` compares real paths, after following links, of the output and of each file of the program. `efe ir`
and `efe build` share it. Before, `efe build` compared with the text of a path. In a folder whose name isn't valid UTF-8 that isn't the real path, so
it would have found nothing. That old behaviour was read in the code, and not run.

## 4. Mathematical / Statistical Details

The width `w(c)` of a character in a source line is 1, or for a hidden one the length of `\u{h}`: 4 and the number of hex digits of `c`, so 5 to
8. For a place at column `k` (from 1) with `m` marked characters in the line `c1 c2 …`, the padding is the sum of `w(ci)` over `i < k`, with a tab for a
tab, and there are `max(1, sum of w(ci) for k <= i < k + m)` carets. Columns in `LINE:COLUMN` still count characters of the source. In the native report, a
position behind the end of the line has the width 1.

## 5. Design Decisions

- **In the lexer's crate,** because the renderer of all stages is there and every other crate depends on it.
- **In the runtime and not in the tables.** If the backend stored the visible text, the runtime couldn't tell a hidden character from
  the letters `\u{1b}` that really stand in a source, and the carets would be wrong. So the rule stands twice, in Rust and in Efe. The
  native tests compare both for every hidden character that a line can have, and for the neighbours of each range.
- **`\` stays as it is.** The form is for reading, and can't be turned back. To double every `\` would change errors that have
  nothing hidden in them.
- **The first file may be a pipe or a device.** `efe run /dev/stdin` and `efe run <(…)` of a shell work in 0.1.0, and whoever types the
  command names the file. An earlier state of this branch refused them too, and was changed back.
- **Not in `visible`:** a line end in a path or in a text at run time is something that nobody expects, so there it is still shown as `\u{a}`. Only
  the places that quote the source know that a line end is harmless.
- **64 MiB for an import** is far more than anybody writes by hand, and small enough to fit into memory. Programs that write Efe can go over it, and
  then the message says so.
- **`ir_check.efe` uses the longer list** of invisible characters that the IR reader already has, and not a third list.
- **Not changed:** what a program prints, and the text of an `Err` that `main` returns. Programs put line ends into it on purpose.

## 6. Verification

```bash
cargo test --release -p efe_lexer --lib
cargo test --release -p efe_cli --test hidden --test hidden_places --test strangers_folder --test strangers_paths -- --include-ignored
cargo test --release -p efe_cli --test 'backend_run_hidden*' -- --include-ignored   # on Windows
cargo test --release -p efe_cli --test backend_run a_division_becomes_no_float   # on Windows
```

- `primes.exe` grows from **27,648 to 31,232 bytes**, since every program that can fail has the new part of the report.
- **Planted faults,** each alone, on a branch that is never merged: single ranges left out or too wide, single places left out, wrong carets, a cut
  letter, the files that are read and replaced, and the words of the division. The first time, 60 of 62 were noticed
  ([run 53173059057](https://github.com/mertefesensoy/efe/actions/runs/53173059057)). One of the two others changed nothing, because the renderer makes that text visible too, so the double
  call is gone. For the other, the path of a program without `main` that `efe build` refuses, a test was missing. With that test it
  is noticed, and so is a new fault about an output whose name isn't valid UTF-8 ([run 53174675195](https://github.com/mertefesensoy/efe/actions/runs/53174675195)). After the change for the first file,
  three faults about pipes and links were planted again or new, and all were noticed ([run 53175173514](https://github.com/mertefesensoy/efe/actions/runs/53175173514)).
- Eleven faults in the code for quoted pieces, the limit of an import and `ir_check.efe` were all noticed ([run 53189040813](https://github.com/mertefesensoy/efe/actions/runs/53189040813)).
  None of them is about a file that the system can't answer for, and no test is. On Linux and macOS, reading such a file fails too. On Windows a test with a
  link to `NUL` could tell the two apart: a small script got no answer for it, and could still read it.
- All tests passed once on Windows and macOS, each in debug and in release ([run 53189035713](https://github.com/mertefesensoy/efe/actions/runs/53189035713)).
- The tests with a pipe or `/dev/zero` have 10 seconds, and 4 GiB of address space on Linux.

**Not covered:**

- Errors when a thread can't start, findings of the IR verifier, a folder that can't be listed, and the compiler's internal errors also get the visible
  form, but no test reaches them.
- A panic of Rust prints its own text, past all of this.
- The old behaviour of `efe build` in a folder whose name isn't valid UTF-8, as said above, was only read.
- On Windows, that the system gives no answer for `NUL` was seen with a small script, and that Efe then refuses it was only read. `CON` was only read.
- A file that the system calls ordinary can still wait while it is read, such as `/proc/kmsg` on Linux. This was only read.
- On macOS, `efe ir /dev/stdin -o app.efe < app.efe` still replaces the source. It was seen in a run of the independent check. By reading, `efe build` does the same.
- The first file can still be a pipe that nobody writes to, or `/dev/zero`. No test tries that, since the command would not end.

## 7. Related Docs

- [`docs/security/threat-model.md`](../security/threat-model.md)
- [`docs/self-hosting/backend.md`](../self-hosting/backend.md), section 9
- [The floats of the backend](2026-12-29-backend-floats.md), which noted the third gap

# The parser is fuzzed each night

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** `fuzz/`, `.github/workflows/fuzz.yml`, tests of `efe_cli` and `efe_parser`, two repairs in `efe_lexer` and `efe_parser`, `docs/security/`

## 1. Problem / Motivation

The random tests of the lexer and the parser have about 47,000 inputs, always the same. They don't see which code an input reaches, so they can miss a fault that only
a rare text shows. Item 8 of the [roadmap](../roadmap.md) asks for fuzzing that learns from that.

## 2. What Changed

| File | Change |
|------|--------|
| `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, `fuzz/.gitignore` | A workspace of its own for `cargo fuzz`, with seven packages from crates.io |
| `fuzz/fuzz_targets/parser.rs` | The one target: any UTF-8 text through the lexer and the parser, with the rules of the normal tests |
| `fuzz/efe.dict` | Efe's words and signs, so that the fuzzer needn't guess them |
| `.github/workflows/fuzz.yml` | One hour each night, and by hand |
| `fuzz/found/` | What the fuzzing found once. Each night starts there, and a normal test reads every file |
| `crates/efe_lexer/src/lexer.rs`, `lib.rs` | A hole of an `f"…"` that holds only a comment is empty. `lex_part` reads a part of a file, and a hole is read with it |
| `crates/efe_parser/src/parser/` | The parser of a hole knows where it begins, and reads it with `lex_part` |
| `crates/efe_parser/tests/common/syntax.rs` | The rules that need only the lexer and the parser, moved here from `mod.rs` and `fuzz.rs`, and a new one: the parts of an `f"…"` stand one behind the other |
| `crates/efe_parser/tests/common/mod.rs`, `tests/fuzz.rs` | Use them from there. `fuzz.rs` also reads `fuzz/found` |
| `crates/efe_lexer/tests/strings.rs`, `positions.rs`, `crates/efe_parser/tests/exprs.rs` | Tests for the two repairs |
| `crates/efe_cli/tests/fuzz_folder.rs` | Holds both lock files, and that only the parser is fuzzed |
| `crates/efe_cli/tests/workflows.rs` | Allows the clock, the start by hand, the cache and `github.run_id` in `fuzz.yml` alone |
| `docs/security/fuzzing.md` | What is fuzzed, what may not be, and how a finding becomes a test |
| `docs/security/workflows.md`, `threat-model.md` | The new workflow, the cache and the new packages |

## 3. Implementation Approach

- **The target** refuses a text that isn't UTF-8, as `efe` does, and then checks every rule with `lexer::checked`, `check_syntax` and `tokens_agree`. A broken rule is a panic, and
  libFuzzer keeps the input.
- **The rules had to be split.** `check_invariants` also lowers each program that checks clean. With it the resolver, the checker and the lowering would have been fuzzed too, and
  `efe_ir` would have come into `fuzz/`.
- **The inputs of a night** go into GitHub's cache under the number of the run. The next run takes the newest. The `.efe` files of the repository up to 8 KiB join them each time.
- **`cargo fuzz` has no `--locked`.** So the workflow first runs `cargo fetch --locked`, and everything after it works without the network.
- **After a finding** `cargo fuzz tmin` makes the input small, both go into an artifact, and the run is red. What was reached until then is kept too.

### The first finding

**Run [53156759432](https://github.com/mertefesensoy/efe/actions/runs/53156759432), 2027-01-01, after 8 minutes and 18 seconds and 461,819 texts.** Made small, the text was `fn s({f"{//}"`.

- **What was wrong:** in `f"{//x}"` the placeholder for the missing value got the position 0, the start of the file. So it lay outside its parent, which breaks a rule of the tests. Efe itself
  didn't panic and showed a normal error, so nobody could be harmed by it.
- **Why:** the lexer called a hole empty only when it had nothing but spaces. The parser of the hole then had no token, and "the end of the last token" was 0.
- **The same position came from holes that start with something that no value starts with,** such as `;`, `,`, `)` or `let`, and from a hole with only a doc comment. The fuzzing hadn't
  shown that. Reading every use of `prev_end()` did.
- **The repair has two parts.** The lexer reports a hole with only a comment as empty. And the parser of a hole starts at its own place instead of 0. The second part alone would put all positions right, and the
  first gives the better message.
- **Nowhere else, by reading:** the only other parser is the one for a file, and everything in it that asks for the last token has read one before.

| `print(f"a {//x} b");` | Message of `efe check`, `efe run` and `efe ir`, exit status 1 each time |
|---|---|
| Before | ``expected an expression, found the end of the file``, at the `}` |
| Now | ``` `{}` holds no value ```, under the whole `{//x}`, with the help for an empty hole |

### The second finding

**Run [53178775691](https://github.com/mertefesensoy/efe/actions/runs/53178775691), 2027-01-01, job `letters`, after about 14 minutes and 546,944 texts.** Made small, the text was `f"{<U+FEFF>?}\n` in 10 bytes. U+FEFF is the
byte order mark, which some editors write at the start of a file.

- **What was wrong:** the column of an error behind the mark was one too small. And from the same cause Efe accepted `f"{<U+FEFF>x}"`, although the [reference](../reference.md) allows the mark only at the start of a file.
  Nobody could be harmed by either.
- **Why:** the lexer reads each hole on its own, and it skips a mark at offset 0. In a hole that is the start of the hole and not of the file.
- **The repair:** `lex_part` reads a part of a file and has no exception for the mark. `lex` still has it. The mark in a hole now gets the error that it has everywhere else, at its own place.
- **It refuses a program that passed before.** Such a program has an invisible character in the middle of a line, and the error names it.

| Who else reads a part of a source | Can the text begin with the mark without being the start of a file? |
|---|---|
| `check_hole` in `efe_lexer/src/lexer.rs` | Yes. Repaired |
| `parse_hole` in `efe_parser/src/parser/exprs.rs` | Yes, by its text. The lexer refuses such a hole first, so only tokens made by hand get there. Repaired too, so that both read a hole in the same way |
| `parse_region` in `efe_parser/src/lib.rs` | No. Its text is a whole file, in a program of several files too, and there the mark is allowed. The functions of Efe's own library that are put behind a program are a region too, and they begin with two line breaks |
| `is_number` in `efe_check/src/checker.rs` | No. It calls the lexer only if the text begins with a digit, or with `-` and a digit |
| Two unit tests, in `efe_parser/src/parser/mod.rs` and `efe_resolve/src/lines.rs` | No. Their texts are fixed |

Nothing else in `crates/*/src` calls the lexer, by a search.

**Contracts:** `efe_problems(lock)` and `fuzz_problems(lock, version)` take the text of a lock file and give one line for each difference from the lists.
`action_problem(file, …)` refuses an action that only another workflow may use.

## 4. Mathematical / Statistical Details

None. libFuzzer counts for each text which branches it reached and about how often (in steps of 1, 2, 3, 4, 8, 16, 32 and 128), and keeps a text that adds a new pair.

## 5. Design Decisions

- **No sanitizer.** The lexer and the parser have `#![forbid(unsafe_code)]`, so the one for memory would find nothing of ours. It would also make each frame larger, and deep nesting would
  overflow a stack that is large enough in Efe. Overflow checks and debug assertions are on.
- **Texts up to 8 KiB.** The limits for nesting (256) and for an expression (1,024) need about 1 to 4 KB, and short texts run faster.
- **The cache and not an artifact** for the inputs. To read the artifact of another run a job needs the right `actions: read`, and the cache needs none.
- **Each night ends with `cargo fuzz cmin`.** A run adds thousands of files: one of 20 minutes made 12,306 out of 3,986, and the next one 23,255. All of them are read again at the start of the next night. `cmin` keeps only those that
  reach something which no other one does.
- **`cc` and `jobserver` are older versions on purpose.** The newest `cc` was some hours old, and a newer `jobserver` brings three more packages.
- **The lock file is held by names and versions in a test too.** So another package needs a second change, and somebody has to think about it. It also stops the checker from being
  fuzzed by accident.
- **No normal run builds `fuzz/`,** because it needs packages that aren't ours. A change of the parser's interface that breaks it shows up only at night. The rules themselves are built by the normal tests.
- **The word `fuzz` is forbidden in all other workflows and in the scripts of a release,** and not only the folder `fuzz/`, because `cd fuzz` would pass otherwise.

## 6. Verification

Nothing was built on the laptop. All of this ran on GitHub's machines.

**The tests:** `cargo test --release --workspace` in `quick.yml`, run [53169827491](https://github.com/mertefesensoy/efe/actions/runs/53169827491) on `e0448f3`, before the second repair: 1,560 tests passed on
Linux and none failed. The native tests on Windows passed too, 62 and 62. Run 53184087685 had the second repair, and its tests of `efe_parser` passed.

**The fuzzing,** with the steps of `fuzz.yml`, started by a push on a branch that isn't merged:

| Run | What | Result |
|---|---|---|
| 53156759432 | The parser before the repair | The first finding, after 8 minutes and 18 seconds. It was made small and kept |
| 53169891711 | 20 minutes, the repaired parser | 1,070,975 texts and no finding. It began with the 3,986 inputs that the run before had kept |
| 53173508668 | 40 minutes, with a planted panic for a name `qz7` after `where`, which no file of the repository has | **Not found** in 1,771,193 texts |
| 53178775691, `bounds` | 25 minutes, with a planted panic at the eighth bound of one `where` | **Not found** in 2,287,320 texts |
| 53178775691, `letters` | The panic for `qz7` again, with `-use_value_profile=1`, which also learns from how close a comparison came | No result. After 546,944 texts it stopped at the second finding |

**So no planted panic was found.** That the whole way works, from the find to the small text that is kept, is shown by the real findings and not by a planted one. A fault that needs several exact
letters in a row, or the same thing eight times, can stay hidden for many nights.

**What the inputs reach:** `cargo fuzz coverage` in run 53178775691, with the 23,255 inputs of the runs before and 160 `.efe` files: 94.4% of the lines of `efe_lexer` and `efe_parser` together (4,630 of 4,906).
In `lexer.rs` it is 99.8%, in `parser/items.rs` 99.7%, in `parser/stmts.rs` 100%, in `parser/exprs.rs` 97.5% and in `parser/types.rs` 96.1%. A line that was reached can still have a fault.

**Dropping the inputs that add nothing:** in the same run 35,075 files became 5,929, in 46 seconds.

The command of [the page](../security/fuzzing.md) ran there for a minute too, as it stands on the page.

**Before and after the first repair:** run 53169881346 built `13db4cd` and the repaired version, and ran `efe check`, `efe run` and `efe ir` on `f"a {//x} b"`, on `f"a {;} b"` and on the text of the finding. Both versions
refuse all three. Only the message for a hole with a comment changed.

**Before and after the second repair:** run 53184087685 built `c74b6a8` and the repaired version, and ran `efe check`, `efe run` and `efe ir` on five programs:

| Where the mark stands | Before | Now |
|---|---|---|
| Right after the `{`, in the first or the second hole | Accepted, and `efe run` printed the values | ``unexpected character `\u{feff}` (U+FEFF)``, under the mark, exit status 1 |
| In a hole behind a space | The same error | The same error |
| At the start of the file | Accepted | Accepted |
| At the start of the file, with a wrong `$` in a hole | The `$` is at column 35 | The same |

**Planted faults,** one at a time, runs 53169881346, 53170833745 and 53184087685: 38 in all.

- **36 gave the expected error.** Among them: the clock and the start by hand in each of the four other workflows, the cache in `ci.yml` and `release.yml`, `contents: write` in `fuzz.yml`, the checker in the lock file
  of `fuzz/`, a package without its hash, each half of the first repair taken back, and the second repair taken back in the lexer and in the parser.
- **One was found by another test than the one that it was for:** a wrong column in `position_of`. A unit test of that function failed, and the rules of `syntax.rs` didn't notice.
- **One wasn't found:** the placeholder for a missing value, one character too early. It still lies inside its parent, and no test looks at its exact position. That was so before.

**What nobody checked:**

- **That the clock starts `fuzz.yml`, and that the start by hand works.** GitHub allows both only when the file is on `main`.
- A whole hour. The longest run had 40 minutes.
- Whether the first night, which has no kept inputs yet, gets as far as these runs.
- Fuzzing on macOS, and by hand on any computer.
- A finding about time or memory.

## 7. Related Docs

- [Fuzzing the parser](../security/fuzzing.md), [the workflows](../security/workflows.md), [the threat model](../security/threat-model.md)
- [The proof of origin and the rights of the workflows](2027-01-01-release-trust.md)
- [Roadmap](../roadmap.md), item 8

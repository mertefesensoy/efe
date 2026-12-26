# The README in Turkish and Chinese

**Date:** 2026-12-26 · **Decision:** 352, version 0.1.0 · **Builds on:** [the README and the guide](2026-12-26-readme-and-guide.md)

## 1. Problem / Motivation

The README is the first page that a new user sees, and it was only in English. The owner asked for it in Turkish, Simplified
Chinese and Traditional Chinese. A translation that nobody updates soon tells its readers something wrong, so a test has to
notice when the English README moves on without the others.

## 2. What Changed

| File | Change |
|---|---|
| `README.md` | Its language links are real links, and its section on the licence names the copyright holder |
| `README.tr.md`, `README.zh-CN.md`, `README.zh-TW.md` | New: the translations |
| `crates/efe_cli/tests/docs.rs` | A new test, `each_translation_follows_the_readme` |
| `CONTRIBUTING.md` | A section on the translations, also for somebody who can't write the languages |
| `docs/reference.md` | The test and the files, in the list of tests and the layout |
| `docs/self-hosting/compiler.md`, `docs/self-hosting/pre-freeze.md`, `memory/MEMORY.md` | The next action |

## 3. Implementation Approach

**The text.** The translations give the meaning and not the words. Code, commands, names and Efe's messages stay in English, and
so do terms that programmers of a language use in English, such as `linker`, `closure` and `pull request` in Turkish. The
Traditional Chinese one was written with Taiwan's words and not converted: 程式, 函式, 型別, 檔案, 執行 and 指令, where the
Simplified one has 程序, 函数, 类型, 文件, 运行 and 命令.

**The top of each translation** names the version of the English README that it follows, as a link to that commit, and says that
the English one counts if they differ and that corrections are welcome. Both Chinese ones also say that no native speaker has
checked them yet.

**The test** compares each translation with `README.md`:

- the headings, by number and level
- every fenced block, by its language and its exact text
- the names in the table of examples
- the language links at the top of all four

It also fails if there is a `README.<language>.md` that it doesn't know. It runs no program again, because the blocks are the
same as in `README.md`, whose programs run in the same file's other test.

## 4. Mathematical / Statistical Details

None.

## 5. Design Decisions

- **The test doesn't notice a changed sentence.** It could, for example with a checksum of the English text in each translation.
  Then every corrected comma would turn CI red until somebody has touched three files in languages that they may not know.
  `CONTRIBUTING.md` asks for a note in the pull request instead.
- **English text may stand in a translation.** Somebody who adds a section and can't translate it puts the English text there. A
  reader of the translation then still sees that the section exists.
- **Punctuation stands outside the bold text in Chinese.** Markdown doesn't end bold text after a full stop that a character
  follows directly, and shows the two asterisks.

## 6. Verification

```sh
cargo test -p efe_cli --test docs
```

- All five tests pass on Windows.
- Thirteen planted mistakes, in the English README and in the translations, are each noticed: a changed command, output and
  program, a new and a missing section, a heading of another level, a new block, a block of another language, a missing and a
  wrong example, two missing language links, and a translation that the test doesn't know.
- Every link in the Markdown files leads to a file and a section that exist.
- No native speaker has read the Chinese translations.

## 7. Related Docs

- [The README and the guide](2026-12-26-readme-and-guide.md)
- [The order of version 0.1.0](../self-hosting/compiler.md#version-010)

# "Get started" with the downloads of 0.1.0

- **Date:** 2026-12-26
- **Decision:** 360

## 1. Problem / Motivation

The four READMEs say that Efe has no downloads. With version 0.1.0 it has four. The links must never lead to files that don't exist, so
this change is merged right after the owner has published the release, and not before.

## 2. What Changed

| File | Change |
|---|---|
| `README.md` | "Get started" begins with the four zips. Building from the source is a part of its own below. The examples run from the folder that has `examples` in it, which is right for the zip and for the source |
| `README.tr.md`, `README.zh-CN.md`, `README.zh-TW.md` | The same, and the version of `README.md` that they follow |
| `docs/examples.md` | The same sentence about the folder |
| `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md`, `docs/self-hosting/compiler.md` | What holds once the release is public |

## 3. Implementation Approach

The first example is `hello.efe`, because it is in the zip and needs nothing else. The page then goes on with a program of the
reader's own, as before.

## 5. Design Decisions

- **`efe` in the text, one sentence about the zip.** With the zip, the command is `.\efe.exe` or `./efe`. The page says so once. Writing
  both forms at each command would double every block of the page and the guide.
- **The warnings of Windows and macOS** are only in `START.txt`, since each zip has the one for its system.
- **`START.txt` and the changelog aren't affected.** For a build from the source, they link to `README.md` at the tag `v0.1.0`, which
  comes before this change.

## 6. Verification

- `cargo test -p efe_cli --test docs`: the translations have the same blocks and sections as `README.md`, and its programs print what it shows.
- **Before the merge,** each link to a file of the release is opened. That can't be done before the release is public.

## 7. Related Docs

- [The README's translations](2026-12-26-readme-translations.md)
- [Version 0.1.0](../self-hosting/compiler.md#version-010)

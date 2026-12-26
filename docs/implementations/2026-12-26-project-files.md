# The project files

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/project-files`
- **Scope:** files at the top of the repository and in `.github/`, and the licence in every `Cargo.toml`. No code

## 1. Problem / Motivation

Efe had no licence, so nobody else was allowed to use it, and nothing said how to report a bug or a security problem. The owner
wants both before [version 0.1.0](../self-hosting/compiler.md#version-010) (decision 352).

## 2. What Changed

| File | Change |
|------|--------|
| `LICENSE` | The Apache License 2.0, byte for byte as apache.org has it |
| `NOTICE` | The name and the copyright line |
| `Cargo.toml`, `crates/*/Cargo.toml` | `license = "Apache-2.0"`, once in the workspace and taken over by each crate |
| `SECURITY.md` | GitHub's private reports first, email second; only the newest version gets fixes |
| `CODE_OF_CONDUCT.md` | The Contributor Covenant 2.1 with the contact filled in |
| `CONTRIBUTING.md` | How to build, test and report a bug, and what a pull request needs |
| `.github/ISSUE_TEMPLATE/`, `.github/pull_request_template.md` | Forms for a bug and for an idea, and the text that a pull request starts with |
| `README.md`, `memory/MEMORY.md`, `docs/self-hosting/pre-freeze.md` | The new files in the layout, and the next action |

## 3. Implementation Approach

The licence and the covenant come from GitHub's copies. The covenant's only change is the contact. `CONTRIBUTING.md` links to the
README for the full checks and the advice on the code, so that each rule stands in one place.

## 4. Mathematical / Statistical Details

None: there are only texts and settings here.

## 5. Design Decisions

- **Version 2.1 of the covenant,** not 3.0. In 2.1 only the contact has to be filled in.
- **`SECURITY.md` says that there is no sandbox.** `efe run` runs a program with the rights of whoever starts it.
- **An empty issue stays possible,** for questions that fit neither form.

## 6. Verification

- The SHA-256 of `LICENSE` is `cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30`, as for `LICENSE-2.0.txt` on
  apache.org.
- `cargo metadata --no-deps` gives `Apache-2.0` for all seven crates.
- The commands of `CONTRIBUTING.md` for building and for the example were run on Windows.
- Every relative link and section in the Markdown files was checked.

**Not covered:** GitHub shows the forms, and any mistake in them, only once they are on `main`. Private reports have to be switched
on in the repository's settings before the first way in `SECURITY.md` works.

## 7. Related Docs

- [The order for version 0.1.0](../self-hosting/compiler.md#version-010)

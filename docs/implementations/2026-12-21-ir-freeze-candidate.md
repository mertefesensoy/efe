# IR freeze candidate (`efe-ir 1`)

- **Date:** 2026-12-21
- **Status:** planned
- **Scope:** `crates/efe_ir` (printer, goldens, inventory tests), `crates/efe_cli` (`efe ir -o`), `docs/ir/efe-ir-1.md`

## 1. Problem / Motivation

The Efe backend will read the text that `efe ir` prints. Today that text
has no version header and no written grammar, and nothing checks that it
carries every fact the in-memory `Module` holds. Some facts are missing.
For example, `@Lin.init.b(%O: i64)` does not show that `%O` binds the
layer's dimension (`Param::size_of`).

This is PR 4 of the five pre-freeze changes in
[the pre-freeze plan](../self-hosting/pre-freeze.md). PRs 1–3 (#31, #32 and
#33) have merged. PR 5, the Efe reader, declares `efe-ir 1` frozen once it
parses and reprints every golden byte for byte.

Acceptance, from the plan:

- the printer emits the candidate format, with `efe-ir 1` as its first
  line, and every golden is migrated;
- the grammar and the per-operation reference are written;
- every field of `Module`, `Function`, `Op` and their layouts is accounted
  for in the text.

## 2. What Changed

| File | Change |
|------|--------|
| `crates/efe_ir/src/lib.rs` | Adds `HEADER`, the `efe-ir 1` first line. |
| `crates/efe_ir/src/print.rs` | Frames the text as the header, one blank line and the declarations; an empty module prints the header line alone. Adds a unit test. |
| `crates/efe_interp/src/lib.rs` | Exposes decision 220's staged write as `write_file`, so `efe ir -o` shares it. |
| `crates/efe_cli/src/main.rs` | Adds `efe ir <file> -o <out>` (either order, once), which writes the exact bytes or leaves `<out>` untouched. |
| `crates/efe_cli/tests/cli.rs` | Tests `-o` bytes, a failed check, a failed write, a failed replace onto a directory, bad arguments and an empty program. |
| `crates/efe_ir/tests/programs/*.ir`, `crates/efe_ir/tests/snapshots/tiny_transformer.ir` | All 26 goldens gain the header. |

## 3. Implementation Approach

Planned work, each piece in its own commit:

1. **Header and `-o`.** Print `efe-ir 1` as the first line. Add
   `efe ir <file> -o <out>`, which writes the exact bytes (decision 234).
2. **Field audit.** Make one row per field of `Module`, `Function`, `Op`
   and their layouts. Classify each as printed, derivable, internal to
   Rust, or missing. Print every missing fact explicitly (decision 235).
3. **Specification.** Write `docs/ir/efe-ir-1.md` (decision 233), covering:
   - the encoding and canonical-only input (decision 234);
   - the lexical, module, type and body grammar;
   - the location rules;
   - the per-operation reference.
4. **Inventory tests.** Check that every golden starts with `efe-ir 1`,
   and add exhaustive matches over `OpKind` and the other enums, so a new
   variant does not compile until the reference covers it (decision 236).
5. **Goldens.** Migrate every golden. Add the overlapping-lines, Unicode
   column, CRLF and checkout-directory fixtures, and the G4 module and
   file-I/O fixtures.

The location rules already hold in the printer and only need writing down:

- imported modules print as `@module.path:` and the prelude as `@std:`;
- lines and columns are 1-based, columns count Unicode scalar values, and
  the end is exclusive;
- LF, CRLF and a lone CR each end a line, and a leading byte-order mark is
  skipped.

## 4. Mathematical / Statistical Details

None planned. This change is structural.

## 5. Design Decisions

**Owner decisions, 21 December 2026.** These are also in
`memory/MEMORY.md`.

233. **Where the IR specification lives.** The `efe-ir 1` grammar and
     per-operation reference live in `docs/ir/efe-ir-1.md`. After the
     freeze, that file changes only for wording that leaves the meaning
     alone. Anything else goes into `docs/ir/efe-ir-2.md`.
234. **Canonical input only, written with `-o`.** A reader accepts only the
     canonical bytes the printer writes. `efe ir <file> -o <out>` writes
     those exact bytes, because Windows PowerShell 5.1's `>` saves UTF-16
     with a byte-order mark. The specification documents `-o` as the way
     to produce reader input. Reader errors name what they found
     (byte-order mark, UTF-16, CRLF, tab) and point to `-o`.
     `.gitattributes` already keeps the goldens LF.
235. **Print every missing fact.** Every fact the field audit finds
     missing from the text, such as `Param::size_of`, is printed
     explicitly. Readers never recover meaning by scope reasoning.
236. **Inventory tests, no Rust parser.** Rust tests check that every
     golden starts with `efe-ir 1`, and exhaustive matches over `OpKind`
     and the other IR enums make a new variant fail to compile until the
     reference covers it. The Efe reader in PR 5 stays the first parser.
237. **`efe ir -o` writes like decision 220.** It stages a temporary file
     in the destination directory and replaces `<out>` only after a
     successful write. A compile error or a failed write leaves an
     existing `<out>` intact.
238. **Header, then a blank line.** The text starts with `efe-ir 1`, then
     an empty line, then the declarations. The grammar states exactly what
     a module with no declarations prints.
239. **Commits for PR 4.** Commit each planned piece locally once fmt,
     Clippy and its tests pass, starting with the record and decisions
     233–239. Ask before any push.

## 6. Verification

### Header and `efe ir -o`

Windows 11, rustc 1.95.0, run from the worktree root in Git Bash:

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` are clean.
- `cargo test --workspace` passes 1,035 tests (1,031 before this piece plus 4 new CLI tests); `footprint` is ignored in debug by design.
- The goldens were regenerated with `EFE_BLESS=1 cargo test -p efe_ir --test constructs --test sample`. Every one of the 26 diffs is a single hunk at line 1 that adds only `efe-ir 1` and, where the old text started with a layout, one blank line. 14 goldens already started with a blank line, so they gain 1 line; 12 gain 2.

`ir_o_onto_a_directory_fails_and_leaves_it_alone` exercises the failed-replace path: with `-o` naming an existing directory, the rename of the staged file fails (on Windows, "Access is denied", os error 5), the command exits 2, the directory and its contents are unchanged, and no temporary file remains. With it the `efe_cli` tests number 57.

Not covered: a write that fails part-way through the bytes, which the staged write leaves harmless by construction (decision 220) but no test provokes.

## 7. Related Docs

- [Pre-freeze plan](../self-hosting/pre-freeze.md), PR 4 and the location
  rules.
- [Compiler guide](../self-hosting/compiler.md), "Turn the IR text into a
  versioned contract".
- [Original IR record](2026-12-16-stage-3a-ir.md) and
  [G1a span changes](2026-12-17-g1a-ir-contract-and-str.md).

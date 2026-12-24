# The design of the native backend

- **Date:** 2026-12-24
- **Status:** planned
- **Scope:** `docs/self-hosting/backend.md` (new), this record. No code.

## 1. Problem / Motivation

Efe programs run only in the Rust interpreter. The self-hosting plan
([`compiler.md`](../self-hosting/compiler.md)) needs a backend that turns the IR text
(`efe-ir 1`) into x86-64 assembly for Windows. That backend decides how every value sits
in memory, who frees it, and how a call works. Those choices are expensive to change once a runtime
is written on them, so the owner wants them written down and reviewed by someone outside
the project before anyone writes backend code.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/self-hosting/backend.md` | New: the whole design |
| `docs/implementations/2026-12-24-backend-design.md` | This record |

## 3. Implementation Approach

The document is written for a reader who knows compilers and has never seen Efe. Planned
sections, in order:

1. What Efe is, in one page, and the terms used
2. The decisions, each with its reason and what changing it costs
3. From source to executable, and how the program and the runtime become one text
4. Values: words by static type, codes, the header, type nodes, what a container stores
5. Layouts with offsets, for each type
6. Ownership: who holds a count, moves, in-place updates, freeing, the one place that
   changes counts
7. Calls: frames, arguments, results, unwind tables, Windows' boundary, generic
   functions, limits, the stack
8. Errors: places, the text, what is embedded
9. Numbers: integers, floats, rounding without SSE4.1, the order of additions
10. The runtime: Efe or assembly, `raw`, allocation, startup and exit
11. Instructions for the assembler, with the AVX2 and F16C table
12. Increments, and how each is compared with the interpreter
13. Open questions, risks, and where the reviewer should look

Worked assembly: a loop, a `push` in place, a call with `unknown`, a check that fails.

## 4. Mathematical / Statistical Details

The document states two numeric rules that must be auditable: how `round`, `floor` and
`ceil` work with SSE2 only, and in which order `matmul` and the reductions add.

## 5. Design Decisions

The owner answered the questions of the investigation on 2026-12-24. The document gives them as
decisions. They get names here (`backend-design-1` and on) and the project's numbers after
the freeze.

## 6. Verification

Planned, and reported here when done:

- The Efe examples are type-checked, run and lowered with the release `efe.exe` built from
  `main` 17c4f1f, and the IR in the document is copied from that output.
- The assembly examples are taken out of the document by a script, assembled with
  Microsoft's `ml64` after a mechanical change of syntax, linked with a small throwaway
  runtime, and run. Their output is compared with `efe run`.
- A script checks that every layout adds up, that every instruction in the document is in its
  instruction table, and that every form of `crates/efe_ir/tests/inventory.rs` has an
  increment.

## 7. Related Docs

- [`compiler.md`](../self-hosting/compiler.md), [`runtime.md`](../self-hosting/runtime.md),
  [`pre-freeze.md`](../self-hosting/pre-freeze.md)

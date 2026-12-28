# The toolchain's documents come to `main`

- **Date:** 2026-12-25
- **Status:** implemented, waits for the outside review
- **Scope:** `docs/self-hosting/`, two records, `memory/MEMORY.md`. No code, no golden and no sentence of
  `docs/ir/efe-ir-1.md` changes.

## 1. Problem / Motivation

The assembler, the executable writer and the backend were written on branches of their own, against two
contracts and a design that weren't on `main`. The owner wants the documents to merge before the code that
follows them, and wants the order of all these pull requests written down (decision 321).

## 2. What Changed

| File | Change |
|------|--------|
| `docs/self-hosting/assembly.md` | New: the assembly dialect, from the backend to the assembler. Draft 8 as the owner accepted it, without the wording of the working papers |
| `docs/self-hosting/object.md` | New: the object structure, from the assembler to the executable writer. The same |
| `docs/self-hosting/backend.md` | New: the backend's design, brought up to date with `main` at d9fe969 |
| `docs/implementations/2026-12-24-backend-design.md` | New: the design's record, without notes for handing work over and paths outside the repository. Its decisions have their numbers |
| `docs/self-hosting/compiler.md` | The order of the pull requests with what each one needs, where the open choices for Windows are settled, and that debug information is still open |
| `docs/self-hosting/pre-freeze.md` | The next action, and PR 5 in the table of merges |
| `docs/self-hosting/runtime.md` | One sentence names the new order |
| `memory/MEMORY.md` | The next action, decisions 320 to 334, and two TODOs |

## 3. Implementation Approach

The first commit has the two contracts byte for byte as accepted, and the design as its branch had it. The
commits after it hold every edit, so git shows what changed.

### Every sentence of the contracts that changed

No rule of either contract changed. Two sentences say who may change a contract, and they now name the owner.
A script replaces exactly the sentences below in draft 8 and gets the text of this pull request, apart from
line breaks. So the list is complete.

**`assembly.md`**

| Place | Draft 8 | Now | Why the rule stays the same |
|---|---|---|---|
| Status | Draft 6 refuses more (its eight changes → proposed-draft-6.md), draft 7 settles nine points → proposed-draft-7.md that draft 6 left open, and draft 8 names every form and keeps data out of `.text` (its two sentences → proposed-draft-8.md). | Draft 6 refuses more, draft 7 settles nine points that draft 6 left open, and draft 8 names every form and keeps data out of `.text`. The text below has all of it. | History, not a rule. The three linked files are working papers outside the repository, and their accepted wording is already in the text. |
| Status | Only the lead changes the contract, and tells both tracks. | A rule changes only with the owner's decision, for the backend and the assembler together. | No rule of the dialect. **It does change who decides:** "the lead" was a role between the tracks. The owner accepted every draft, so the sentence now names the owner. |
| How a form is known, *(CI)* | (draft PR 42, commit 54549f7) | ([#42](https://github.com/mertefesensoy/efe/pull/42), a probe that never merges, at commit 54549f7) | Evidence, not a rule. The same run and the same cases. |
| 5, first paragraph | It is what I expect of LLVM: *(CI)* | It is what LLVM is expected to use: *(CI)* | The rule is the sentence before it, "this one is used", and it is untouched. Only the "I" of the draft's author is gone. |
| 6, before the table | Track E's list, by the increment of the backend that first needs a form. | The backend's list, by its increment that first needs a form. | Track E is the backend. The table is the same. |
| 6, before the table | Track C orders its work by it. | The work on the assembler follows that order. | Track C is the assembler. It says in which order the work is done, not what a form means. |
| 7 | `hello.s` → hello.s, with its object in `object_example.efe` → object_example.efe. | `hello.s`, the example that both contracts share. Its object is in [`object.md`](../self-hosting/object.md#the-text-form-for-tests). ```text (the listing)``` | The same example, now in the text itself, byte for byte. The two linked files don't exist under these paths on any branch. |

**`object.md`**

| Place | Draft 8 | Now | Why the rule stays the same |
|---|---|---|---|
| Status | Draft 6 refuses more (its eight changes → proposed-draft-6.md), draft 7 adds two errors of the writer (points 4 and 5 of the proposal → proposed-draft-7.md), and draft 8 a third, for broken unwind records (its wording → proposed-object-draft-8.md). | Draft 6 refuses more, draft 7 adds two errors of the writer, and draft 8 a third, for broken unwind records. The text below has all of it. | As in `assembly.md`: history, and links to working papers whose wording is in the text. |
| Status | Only the lead changes it, and tells both tracks. | A rule changes only with the owner's decision, for the assembler and the writer together. | As in `assembly.md`: no rule of the format, but **it now names the owner as the one who decides.** |
| Status | The structure itself is `object.efe` → object.efe, which type-checks; this page says why it is so and what each side does. `object.efe` is the same as in draft 6. | The structure itself is `compiler/object.efe`, which type-checks and comes with the executable writer; this page says why it is so and what each side does. | The same file, named by its place in the repository. It isn't on `main` before the writer's PR, so there is no link. That draft 6 had the same file is history. |
| Where it lives, the table | File \| Owner | File \| What it is | The column named who owns a file between the tracks. That means nothing in the repository. |
| Where it lives, the table | The lead. Tracks C and D commit identical copies, which merge without a conflict. | The structure. The pull requests of the writer and the assembler bring identical copies, which merge without a conflict. | The same file, path, import name and rule on identical copies. |
| Where it lives, the table | `docs/self-hosting/assembly.md` \| The lead | `docs/self-hosting/assembly.md` \| The two contracts | As the column. |
| Where it lives, the drivers | so each track also has one driver in `compiler/`, outside its own folder: `compiler/asm_check.efe` for C and `compiler/pe_check.efe` for D. | so each side also has one driver in `compiler/`, outside its own folder: `compiler/asm_check.efe` for the assembler and `compiler/pe_check.efe` for the writer. | C is the assembler and D the writer. The same two drivers in the same places. |
| The text form | Track C compares it with goldens, and track D reads it back in `compiler/pe/read.efe`, so neither needs a new Efe program for each test. | The assembler's tests compare it with goldens, and the writer's read it back in `compiler/pe/read.efe`, so neither needs a new Efe program for each test. | The same use on both sides. "Tests" repeats what the heading says. |
| The text form | `hello.obj.txt` → hello.obj.txt is the shared example: | `hello.obj.txt` is the shared example: | Only the link to a file outside the repository goes. |
| The text form, the listing | (an excerpt of `hello.obj.txt`) | (the whole file `hello.obj.txt`) | The excerpt becomes the whole file, byte for byte. Each line of the excerpt is in it, in the same order. |
| The shared example | `hello.s` → hello.s is the text and `object_example.efe` → object_example.efe the object: 63 bytes | `hello.s` is the text, in [`assembly.md`](../self-hosting/assembly.md#7-example), and the listing above its object: 63 bytes | The same text and the same object with the same sizes. `object_example.efe` built this object in Efe and is on no branch. |
| The shared example | Track C must produce exactly this object from the text. | The assembler must produce exactly this object from the text. | The same duty for the same side. |
| The shared example | Track D must turn it into a program that does that, without track C. | The writer must turn it into a program that does that, without the assembler. | The same duty for the same side. |
| The shared example | Track D's probe linker already did, twice | A probe of the writer already did, twice | The same evidence. |
| Costs to know | Until track A lands, `list[u8]` takes one whole value per byte in the interpreter. | Until `list[u8]` is packed (decision 223), it takes one whole value per byte in the interpreter. | Track A is the packed lists. The same fact. The packed lists' PR corrects this item. |
| Costs to know | Neither side depends on track A for its results, only for memory. | Neither side depends on that for its results, only for memory. | The same promise. |

### What changed in the design

The outside review read `backend.md` as it stood at f41bc70, on the branch `track/backend-design`.
`git diff f41bc70 HEAD -- docs/self-hosting/backend.md` shows everything since. Almost all of it is there because `main` has
decided more:

| Section | Change | Because of |
|---|---|---|
| Status, 2 | The review has passed, and the IR is frozen | |
| 4, weak tensors | Typed code has them too, until something gives them a type. The elements alone decide the type. The ops that go by the type look at the elements first if the code is 18. `sum`, `@`, `max`, `min`, `abs` and `neg` are exact, and there are three cases of the error | Decision 313. **This changes a rule of the design,** which kept the code of the operand |
| 5, map keys | The seed follows the rule now, so the table has one column | Decision 305 |
| 5, empty containers | The specification's words, which had gained two sentences since. Two sizes for one parameter are an error where the line says nothing for it | F1 and F17 as frozen |
| 6 | F19 is still in the seed | Run at d9fe969 |
| 10, integers | "`neg` of an unsigned value is an error" means a typed one | Decision 313 |
| 10, weak integers | `neg` and `abs` are exact, and `!`, `<<` and `>>` get the code of the result from its value | Decision 313. **This changes a rule too** |
| 10, exact integer sums | Marked as out of date for `@` on `i64`, `u64` and weak integers, with what increment 8 has to meet | Decision 315. **It is a gap in the design:** the kernel has to be designed again |
| 11 | `rt.print.bool` is `rt.print.boolean`, since the name `bool` would hide the type in its file (2aa2b39) | Increment 1 |
| 12, 13, 14 | #42 is named as a probe that never merges. "Run by the coordinator" says "run separately" | |
| 13 | What was run again, and where older figures come from | |
| 14 | What `main` decided after the review, by increment. Item 8 for reviewers says that `@` past 128 bits isn't designed | Decisions 305 to 315 |

## 4. Mathematical / Statistical Details

**How wide the sum of `@` can get.** A product of two `u64` is below 2^128, one of two `i64` at most 2^126, and a
dimension is at most 2^63 - 1. So every sum is below 2^191 in size, and 192 bits with a sign hold it: a third word is
enough. With `i32` and `u32` the products are below 2^64 and the sums below 2^127, so two words still do.

## 5. Design Decisions

- **Decision 320:** a pull request that changes `docs/ir/efe-ir-1.md` says for each changed sentence why its meaning
  stays the same. This one doesn't change it, and does the same for the two contracts.
- **Decision 321:** the order of the pull requests, in [`compiler.md`](../self-hosting/compiler.md#the-order-of-the-pull-requests).
  *The other choice* was to merge packed lists last, since the tracks don't need them for their results.
  Decisions 223 and 232 had put them first, and the owner kept that. The fix of F19 comes before them, in a pull
  request of its own. The owner also confirmed that a rule of the two contracts changes only with their decision.
- **Decisions 322 to 334** are the design's own. They get their numbers here, since the design comes to `main` here.
- **The shared example stands in the contracts' text.** *The other choice* was a link to the tests' files, which
  aren't on `main` before the assembler and the writer are.
- **The kernel for `@` isn't designed again here.** It belongs to increment 8, and a change of the design needs its own
  review.
- **The list of instructions that aren't written yet comes with the assembler,** together with the test that shows their errors.

## 6. Verification

- The first commit's contracts have the SHA-256 of the accepted drafts, `fdbb1bcd…` for `assembly.md` and `a6bf037e…`
  for `object.md`.
- The script for the list above finds each of its 23 entries once, and its result is the new text.
- 61 small programs show what the design now says of the seed: large weak integers, `@` past 128 bits, map keys, two
  sizes for one parameter, and F19. All agree. They ran on Windows 11 with the release build of 20619d9, whose source is
  `main`'s at d9fe969.
- The quotes of F1, F17 and F18 are the specification's words. A script compared them, apart from line breaks.
- Every link and anchor in the changed documents leads somewhere.
- The README's checks before a pull request ran too, although no code changed. On
  Windows 11, `fmt`, `clippy` and `doc` are clean. `cargo test --workspace` has 1,310 tests that pass, none that fails,
  and the 2 that debug always ignores (the reader's rule files and `footprint`). The release command has 22 of 22, with
  the rule files.

**Not covered:** the design's listings and models weren't run again, and their figures belong to the older seeds that
section 13 names. The whole design wasn't compared with decisions 305 to 315 line by line. The places above were found by
a search and by two readers. Compared were weak tensors in section 4, map keys and empty containers in section 5, "Integers"
and "Exact integer sums" in section 10, and the table in section 14. These parts weren't:

- sections 1, 2, 3, 7, 8, 9 and 11 as a whole
- section 4 but for weak tensors: the words, the codes, the header, the type nodes and what a container stores
- section 5 but for map keys and empty containers: the layouts of every other value
- section 6 but for F19: who holds what, updates in place, `push`, and how a value is freed
- section 10 but for integers: the floats, and the order of additions (of it, only that `matmul` adds to `0.0`,
  decision 309, was looked up)
- section 12: the instructions, and what each increment needs (the table in section 14 names the increments)

No system but Windows was used here.

## 7. Related Docs

- [`assembly.md`](../self-hosting/assembly.md), [`object.md`](../self-hosting/object.md),
  [`backend.md`](../self-hosting/backend.md), [`compiler.md`](../self-hosting/compiler.md),
  [`pre-freeze.md`](../self-hosting/pre-freeze.md)
- [The design's record](2026-12-24-backend-design.md)

# The design of the native backend

- **Date:** 2026-12-24
- **Status:** the design is complete and waits for its outside review. No backend code exists.
- **Scope:** `docs/self-hosting/backend.md` (new), this record

## 1. Problem / Motivation

Efe programs run only in the Rust interpreter. The self-hosting plan
([`compiler.md`](../self-hosting/compiler.md)) needs a backend that turns the IR text
(`efe-ir 1`) into x86-64 assembly for Windows. That backend decides how every value sits
in memory, who frees it, and how a call works. Those choices are expensive to change once a
runtime is written on them, so the owner wants them written down and reviewed by someone outside
the project before anyone writes backend code.

## 2. What Changed

| File | Change |
|------|--------|
| `docs/self-hosting/backend.md` | New: the whole design |
| `docs/implementations/2026-12-24-backend-design.md` | This record |

## 3. Implementation Approach

The document is written for a reader who knows compilers and has never seen Efe. It goes from
values and layouts (sections 4 and 5) to ownership, calls, the stack and errors (6 to 9), numbers
(10), the runtime (11), and the instructions and increments (12). It ends with what was checked, the
open questions, the risks, and nine places where a reviewer should look hardest.

The assembly in it wasn't typed into the document. A script copies it from files that were assembled, linked
with a throwaway runtime and run, so the text and the tested code are the same. The probes stay
outside the repository.

## 4. Mathematical / Statistical Details

- **Rounding with SSE2 only.** For |x| < 2^52, adding 2^52 leaves no bits after the point, so the
  processor's rounding to nearest, ties to even, gives the nearest whole number, and
  subtracting 2^52 is exact. `floor` and `ceil` correct that by 1. For `f32` the constant is 2^23.
- **Exact integer sums.** With terms of size at most M, a 64-bit sum of n terms can't overflow while
  n × M ≤ 2^63 - 1. Beyond that the sum has two words. The seed's own limit is 2^127 - 1.
- **The order of additions** is stated for each reduction and for `@`, because float addition isn't
  associative. A lane of a vector may hold one result, never some of the terms of one.

## 5. Design Decisions

The owner's answers of 2026-12-24 are D1 to D11 in the document. These follow from them and were made
here:

| Name | Decision | Instead of |
|---|---|---|
| backend-design-1 | A container stores items by the type it carries, with the storage in its own tag | By the static type, which breaks when a list passes through untyped code |
| backend-design-2 | Container ops take an item as a code and a payload | The item's static type, which is wrong for an empty list that carries nothing (F1) |
| backend-design-3 | Values are dropped where the paths ahead stop reading them, decided when compiling | Flags at run time that say whether a home is full |
| backend-design-4 | Dead objects form a chain through their own headers | Recursion, or a list that needs memory while freeing it |
| backend-design-5 | The running place is a number in the frame | A table of return addresses, which the dialect can't express |
| backend-design-6 | The AVX2 check is printed only where the text has an AVX2 or F16C instruction | In every program that has a tensor, which would include the compiler |
| backend-design-7 | The backend refuses a program that could need more than 64 MiB of stack | A handler for stack overflow |
| backend-design-8 | All count sequences come from one file, and the tests run with a second encoding of the count | A scan of the text alone, which misses stores through `raw` |
| backend-design-9 | The prologue ends with `mov rbp, rsp`, so one unwind record serves every frame | One record for each frame size |
| backend-design-10 | Probes from 4,096 bytes of frame on, before `sub rsp` | Relying on the guard area being larger than one page, as it is on this machine |

**The owner's answers after the first version** (2026-12-24): a sum starts from its first term, and the sum
of nothing is `0.0` (F12); the first of equal numbers wins (F13); the order of additions stays, is decided
again in increment 8, and changes in the interpreter and native code in the same PR if it ever does;
`--seed N` is an option of the compiler; a user's own module `raw` is ordinary; backend-design-6 is
confirmed; and both contracts are at draft 6. The document has the reasons in section 14.

**What changed against the plan of the investigation:** the storage tag moved into the list; `push` takes a
code, not a type node; map entries use whole words; `adc`, `sbb` and the one-operand `imul` are needed from increment 2
on; the epilogue uses `lea rsp, [rbp]`; unwind tables are in; a test for stack probes needs a frame
far above 4 KiB.

## 6. Verification

[Section 13](../self-hosting/backend.md#13-what-was-checked) of the document lists every check with its result
and limits. In short, on one Windows 11 machine with the release `efe.exe` of 17c4f1f:

- The five example functions, run as one program, gave the interpreter's stdout, stderr and exit
  status. So did a program that stops at the limit of 1,000 calls.
- Frames up to 65,984 bytes ran with probes, and crashed without them above about 12 KiB.
- A script checks the document: every instruction is in a listed form and none is fused, frames and
  layouts add up, every form of `crates/efe_ir/tests/inventory.rs` has an increment, and no name has an offset.
  It failed for a planted mistake of each kind. It compares kinds of operands, not their sizes, and for some
  instructions only the name.
- Links and anchors were checked too, but three targets aren't on this branch yet: `assembly.md` and `object.md`
  come with the assembler's and the writer's tracks, and `../ir/efe-ir-1.md` with the freeze.

- `llvm-mc` 22.1.2 in CI (draft PR 42, commit 989dd7d) gave the expected bytes for all 51 example lines of the
  table of AVX2 and F16C forms.
- The rules F12 and F13 were tried with `0.0`, `-0.0` and NaN in every position, in lanes and one at a time.
  The seed itself doesn't have them yet.

**Not covered:** the listings in `llvm-mc`, and Efe's own assembler, since `ml64` reads another syntax. Linux, macOS,
another processor. Any figure for the speed of whole programs. Increments 7 to 9 (gradual code,
tensors, layers) are designed on paper, but for the kernels and layouts named in section 13.

No Rust or Efe code in the repository changed, so the test suite wasn't run.

## 7. Related Docs

- [`backend.md`](../self-hosting/backend.md), [`compiler.md`](../self-hosting/compiler.md),
  [`runtime.md`](../self-hosting/runtime.md), [`pre-freeze.md`](../self-hosting/pre-freeze.md)

**Still to do in files this track doesn't edit,** after the freeze: `compiler.md` should link to
`backend.md`, name the small `u8` and `bool` tensors before self-compilation, and drop the open
choices that are decided now. `memory/MEMORY.md` and `HANDOFF.md` need the decisions with their real numbers.

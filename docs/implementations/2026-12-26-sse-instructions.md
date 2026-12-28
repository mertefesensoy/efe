# The assembler's SSE instructions for one `f32` or `f64`

- **Date:** 2026-12-26
- **Status:** implemented, on `codex/sse-instructions`, with `main` at `593b7d5`
- **Scope:** `compiler/asm/table.efe`, one error text in `compiler/asm/encode.efe`, tests and documents

## 1. Problem / Motivation

The step of the backend's increment 2 with `f32` and `f64` needs 22 SSE instructions, with 46 forms. The assembler
merged without them. This is row 8 of [the order](../self-hosting/compiler.md#the-order-of-the-pull-requests), a pull
request of its own (decision 349).

## 2. What Changed

| File | Change |
|---|---|
| `compiler/asm/table.efe` | `floats`: the rows of the 22 instructions, once for `f32` and once for `f64` |
| `compiler/asm/encode.efe` | An error that offers an `xmm` register beside others names it as such, no longer as "128 bits" |
| `crates/efe_cli/tests/asm_files/floats.txt` | New: 884 cases with their bytes |
| `crates/efe_cli/tests/asm_encode.rs` | Reads both files of cases, and wants every row of the table used. 32 more bad instructions |
| `crates/efe_cli/tests/asm_forms.rs` | 6 instructions with 14 forms are left as not built. 5 more words that must stay unknown |
| `crates/efe_cli/tests/asm_common/mod.rs` | `NOT_BUILT`, the list of these 6 |
| `crates/efe_cli/tests/asm_files/not_built.txt` | The 19 cases of the 22 instructions are gone. They stand in `floats.txt` |
| `crates/efe_cli/tests/asm_llvm.rs` | `llvm-mc` also compares `floats.txt`. The random files write the new forms, with each `xmm` register in every place |
| `docs/self-hosting/assembly.md` | Only the list "Not written yet" is shorter. No rule changed |
| `docs/self-hosting/compiler.md` | Row 5 says that its count was that of its time, and row 8 is done |

## 3. Implementation Approach

The parser already knew `xmm0` to `xmm15`, and the encoder already wrote the prefix, then REX, then the opcode, and
carried registers above 7 into REX. So an instruction is a row of the table: its prefix, whether REX.W is set, its
opcode, which operand stands in `reg`, and the operands.

| Instructions | Prefix for `f32`, `f64` | Opcode | Operands |
|---|---|---|---|
| `movd`, `movq` | `66`, `66` with REX.W | `0F 6E`, back `0F 7E` | An `xmm` register and a general one |
| `movss`, `movsd` | `F3`, `F2` | `0F 10`, to memory `0F 11` | `x,x` `x,m` `m,x` |
| `sqrt` `add` `mul` `sub` `div` | `F3`, `F2` | `0F 51` `58` `59` `5C` `5E` | `x,x` `x,m` |
| `ucomi` | none, `66` | `0F 2E` | `x,x` `x,m` |
| `cvtss2sd`, `cvtsd2ss` | `F3`, `F2` | `0F 5A` | `x,x` `x,m` |
| `cvtsi2` | `F3`, `F2` | `0F 2A` | `x` from `r32`, or from `r64` with REX.W |
| `cvtt…2si` | `F3`, `F2` | `0F 2C` | `r32`, or `r64` with REX.W, from `x` |

## 4. Mathematical / Statistical Details

The register of an operand in a random file is `(k * s + c) mod 16`. `s` is the file's seed, `k` is 1 for the first operand and 3
for the second, and `c` is the same for the 16 seeds from a multiple of 16 on. `k` is odd, so these 16 files give each register
once. Any 31 seeds in a row hold 16 such, and CI has 40.

## 5. Design Decisions

- **Only the contract's forms.** LLVM also takes `movq xmm0, xmm1`, `movd` with an address, and the conversions from and to an
  integer with an address. Each stays an error with its column, because `assembly.md` doesn't list it.
- **Between two registers `movss` and `movsd` take the opcode that loads,** as LLVM does. The row that stores accepts only
  memory, so no pair of registers can reach it.
- **The bytes of the cases don't come from the encoder.** A script outside the repository worked them out from the processor
  manual's tables, and shares nothing with `compiler/asm/`.
- **The random files deal the `xmm` registers instead of drawing them.** Drawn by chance, 40 files left some out, such as `xmm2` as
  the first operand of `addsd`. Now each 16 files have all of them in every place of every form, and a test without LLVM
  wants that of the 40 files that CI compares.
- **One error text changed.** For `movd rax, xmm0` the encoder would have said "a register of 128 or 32 bits". It
  now says "an `xmm` register or a 32-bit register". No instruction could reach the old text before.

## 6. Verification

```text
cargo test -p efe_cli --test asm_encode --test asm_forms
```

**The bytes, against the LLVM 22.1.2 inside `rustc` 1.95.0,** by hand on Windows, from `global_asm!` with the same texts:

- All 884 cases of `floats.txt` have LLVM's bytes, and its 54 relocations.
- So do 16,996 more, outside the repository, with 324 relocations: every form with all 256 pairs of registers, and with every
  base, index, scale and size of displacement. The encoder gives the same bytes for them (`EFE_ASM_CASES`).
- One wrong byte put into the file is reported, so the comparison does compare.

`floats.txt` has every register on each side of every form, with a high one on neither side, one or both, every kind of
address for every form with memory, and names with an offset. Every base and every index stands there with `movsd`, and in the
cases outside the repository with every form. 19 of its cases are from the file of the
[check against `llvm-mc`](https://github.com/mertefesensoy/efe/pull/57), where the real `llvm-mc` had confirmed them.

**The four tests that need `llvm-mc`,** with a small program in its place that gives each text to the same LLVM inside `rustc`: 2,938
cases (884 of them in `floats.txt`), 109 whole files and the 40 random files are equal, and
so are 160 more random files with 134,540 lines. With REX.W taken from `cvttsd2si rax, xmm0`, all 40 random files differ.

**Faults planted in a copy, one at a time.** Each fails at least one ordinary test. "Bytes" is `every_form_has_its_bytes`,
"forms" is `the_forms_of_the_contract`, and "errors" is `bad_instructions`:

| Fault | Noticed by |
|---|---|
| REX before the prefix | bytes |
| `F2` and `F3` swapped | bytes |
| The opcodes of `movss` that load and store swapped | bytes |
| `movss` between two registers takes the opcode that stores | bytes |
| REX.W missing in `movq xmm0, rax`, or in `cvttsd2si rax, xmm0` | bytes |
| REX.W follows the float's size in `cvtsi2` | bytes |
| The two sides swapped in `movd eax, xmm0`, or in `addss` | bytes |
| `sub` and `div` swapped | bytes |
| `66` missing in `ucomisd` | bytes |
| `xmm8` to `xmm15` without their bit in REX | bytes |
| `dword` and `qword` swapped | bytes, forms, errors |
| `cvtss2sd` and `cvtsd2ss` swapped | bytes, forms, errors |
| A form missing: the one that stores | bytes, forms, errors |
| A form too many: `movq xmm0, xmm1` | bytes, forms, errors |
| A form too many: `cvtsi2sd` from an address | forms, errors |
| An instruction too many: `movaps` | bytes, forms, `what_is_not_built_yet_is_refused` |
| The old text "a register of 128 or 32 bits" | errors |

**Not covered:**

- `llvm-mc` itself compares the new cases and forms for the first time in the CI of this pull request.
- No program has run with these instructions. The backend that writes them doesn't exist yet.

## 7. Related Docs

- [`assembly.md`](../self-hosting/assembly.md), the contract
- [The assembler](2026-12-24-assembler.md)
- [What the backend's increment 2 needs](../self-hosting/backend.md#what-increment-2-needs)

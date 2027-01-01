# The assembler's SSE instructions for 128 bits, AVX2 and F16C

- **Date:** 2027-01-01
- **Status:** implemented
- **Scope:** `compiler/asm/table.efe`, `compiler/asm/encode.efe`, and the tests `asm_*`

## 1. Problem / Motivation

The assembler refused the last forms that the [contract](../self-hosting/assembly.md) names: 6 SSE instructions with
14 forms, and the table "AVX2 and F16C" in section 12 of [`backend.md`](../self-hosting/backend.md), with 46
examples of 44 forms. The kernels of increment 8 need them. Built early, each form can be compared with `llvm-mc`
long before a kernel uses it.

## 2. What Changed

| File | Change |
|---|---|
| `compiler/asm/table.efe` | `packed`: the SSE instructions for 128 bits. `vectors`: the table of AVX2 and F16C. `Want.Low` and `Want.Near` are the operands that an instruction with VEX takes, and `Slots.Vex` says where they go |
| `compiler/asm/encode.efe` | `vex` writes the prefix, the opcode and the address. An error names the register if only its number is wrong |
| `crates/efe_cli/tests/asm_files/vectors.txt` | New: 914 cases with their bytes |
| `crates/efe_cli/tests/asm_files/not_built.txt` | Gone. All its cases are in `vectors.txt` |
| `crates/efe_cli/tests/asm_files/forms.txt` | The 44 forms of the table |
| `crates/efe_cli/tests/asm_common/mod.rs` | `NOT_BUILT` is gone. `kernel` takes the kernel that `backend.md` shows out of that document |
| `crates/efe_cli/tests/asm_encode.rs` | Reads the new cases. 69 more bad instructions |
| `crates/efe_cli/tests/asm_forms.rs` | The examples in `backend.md` against `forms.txt`, in both directions. Every register and address that VEX doesn't take. More words and forms that must stay errors |
| `crates/efe_cli/tests/asm_llvm.rs` | `llvm-mc` also compares the new cases and the kernel. The random files write all forms of the contract |

## 3. Implementation Approach

Each form stays one row of the table, and an error is still made from the rows. For VEX a row has the same fields
as before: `prefix` is the manual's `66`, `wide` its `W1`, and the opcode has the manual's `0F`, `0F38` or `0F3A`
in front. `Slots.Vex(bits, reg, inside, rm)` adds the length and the numbers of the arguments in ModRM's `reg`, in
VEX itself and in `r/m`. So no other instruction pays for it.

`vzeroupper` has no operands, and its prefix is always `C5 F8`. It is a row with the opcode `C5 F8 77`.

**What an instruction with VEX takes:**

| Operand | Allowed | Else, for example |
|---|---|---|
| `xmm`, `ymm` | 0 to 7 | ``expected `ymm0` to `ymm7`, but found `ymm8` `` |
| An address | All shapes of section 4 of the contract, without `r12` to `r15` | ``… but found an address with `r12`, and it can't have `r12` to `r15` here`` |
| The count of `vpslld` and `vpsrld` | 0 to 31 | `expected a number from 0 to 31, but found 32` |
| Any other number | One byte, with or without a sign: -128 to 255 | `expected a number from -128 to 255, but found 256` |

An SSE instruction still takes `xmm0` to `xmm15` and every address.

## 4. Mathematical / Statistical Details

With `v` as the register inside VEX, or 0 if there is none, the last byte of the prefix is

```text
W * 128 + (15 - v) * 8 + L * 4 + pp        L is 1 for 256 bits, pp is 1 for the prefix 66
```

The long prefix is `C4`, then `R X B` inverted in the three high bits with the map (1 for `0F`, 2 for `0F38`, 3 for
`0F3A`) below them, then that byte. The short one is `C5` and that byte, with R inverted in place of W. It is used if
X and B aren't needed, W is 0 and the map is 1. `reg` is 0 to 7, so R is never needed, and its inverted bit is
always 1. X comes from an index and B from a base of `r8` to `r11`.

In the random files the register of an operand is `(k * s + c) mod 8` for VEX, with `s` the file's seed, `k` 1, 3 or 5
for the three places, and `c` fixed for 16 seeds. `k` is odd, so 16 files have each register twice in every place.

## 5. Design Decisions

- **The limits are parts of the rows, not a check after them.** So the first wrong operand of a line is reported,
  whatever is wrong with it, and the text can't disagree with what is accepted.
- **`r12` to `r15` are errors in an address with VEX.** `backend.md` says that addresses may use `r8` to `r11`. If a
  kernel needs more, the limits for the base and the index in `encode.takes` change, the text in `instead`, and the contract with them.
- **A name can stand in every address,** also where the table's example has none. Section 4 of the contract says what
  an address is, and the table gives only its size.
- **The numbers are not held to those that the kernels use,** such as 8, 9 and 10 for `vroundps`. The table has `i`
  there, and the contract's rule on immediates says what fits.
- **LLVM's two special choices for VEX never come up.** It swaps the sources of some operations for `xmm8` and up, and
  takes a reversed opcode for some moves between registers. Neither the registers nor the moves are allowed.
- **The bytes of the cases don't come from the encoder.** A script outside the repository worked them out from the
  notation of Intel's manual. It gives the 49 older cases, typed by hand, the same bytes.

## 6. Verification

```text
cargo test -p efe_cli --test asm_encode --test asm_forms --test asm_llvm
```

Everything below ran on GitHub, on Linux.

- **`llvm-mc` 22.1.2:** all 914 cases of `vectors.txt` are equal, and so are the kernel of `backend.md` and the 40
  random files, each with all 621 forms. 1,600 more random files from the seed 20270101, with 1,468,039 lines, are
  equal too ([run](https://github.com/mertefesensoy/efe/actions/runs/53136713958)).
- **The time of the interpreter,** before and after in turn, as the median of 21 runs in the same job: 53,280
  instructions take 6,879 ms before and 6,867 ms after. A file with one instruction takes 43.4 ms before and 48.1 ms
  after, because the table has more rows to build.
- **Planted faults:** 212, one at a time, each against the ordinary tests of the command above without LLVM. 211 are
  found ([run](https://github.com/mertefesensoy/efe/actions/runs/53136708907)):

  | Fault | Number | Found |
  |---|---|---|
  | A field of VEX: R, X, B, the map, W, `vvvv`, L, `pp`, and the choice between two bytes and three | 27 | 26 |
  | ModRM, and which operand goes where | 5 | 5 |
  | A register, an address or a number too many or too few, and the register that an error names | 17 | 17 |
  | A form or an instruction too many, such as `vfmadd231ps`, and `vzeroall` for `vzeroupper` | 5 | 5 |
  | Each of the 39 rows that `add` makes in `packed` and `vectors`: the next opcode, another prefix, W, no row | 156 | 156 |
  | The digit of a shift | 2 | 2 |

  The one that no test finds changes nothing: without its condition on W the encoder would write two bytes for a form
  with W and the map `0F`, and the contract has none.

- **An independent check** by somebody who wrote none of it ([run](https://github.com/mertefesensoy/efe/actions/runs/53143291638)). A second
  encoder, written from the manual's rules, agrees with this one and with `llvm-mc` on 29,400 random lines. All 44 forms with VEX ran on Windows, on one
  machine, and gave the results worked out in Python, and so did the kernel of `backend.md`. Of its 17 planted faults the tests found 16. The one
  they missed, `r13` allowed as a base with VEX, has a case in `the_registers_of_avx` now.

**Not covered:**

- Of the 14 SSE forms, only 6 have run in a program. The bytes of all of them are LLVM's. What the kernels compute is a matter of the increment
  that writes them.
- `vmovups [rcx], ymm9` is refused, but its error asks for `xmmword ptr […]` where `ymmword ptr […]` would fit.
- The processor check at startup isn't here. It belongs to the backend and its runtime.

## 7. Related Docs

- [`assembly.md`](../self-hosting/assembly.md), the contract, and the table in section 12 of
  [`backend.md`](../self-hosting/backend.md)
- [The SSE instructions for one `f32` or `f64`](2026-12-26-sse-instructions.md)
- [The check against `llvm-mc`](2026-12-26-llvm-mc-check.md)

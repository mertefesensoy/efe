# Contract: the assembly dialect (backend to assembler)

**Status:** draft 8, 2026-12-24, **accepted by the owner**. Draft 5 passed an outside review, which was tested with
Clang 22.1.8 on Linux. Draft 6 refuses more, draft 7 settles nine points that draft 6 left open, and draft 8
names every form and keeps data out of `.text`. On 2026-12-26 the owner added three sentences, which say what
the parser already did: how the number of a local label is spelled, that the `n` of an offset has no sign, and
that the last line ends in LF (decision 339). The text below has all of it. Goldens may be committed. A
rule changes only with the owner's decision, for the backend and the assembler together.

**LLVM accepts most of what this dialect refuses.** So a comparison with `llvm-mc` can't show that a
refusal works: each one has a test of its own.

**The rule everything follows from:** every accepted file is also accepted by
`llvm-mc`, unmodified, with the same bytes. So the dialect is a subset, and wherever
LLVM could read a text in two ways, the dialect leaves that text out.

Reference command, in CI only:

```text
llvm-mc --triple=x86_64-pc-windows-msvc --filetype=obj app.s -o app.obj
```

CI has the last word, with LLVM 22.1.2, the version in Ubuntu 26.04. Locally, bytes are
compared with Microsoft's `dumpbin`, and by hand with the LLVM inside `rustc`; nothing from
either enters the repository.

**The check runs in CI for good:** [`asm_llvm.rs`](../../crates/efe_cli/tests/asm_llvm.rs) compares the assembler with `llvm-mc` on files of
cases, on whole files and on random ones ([record](../implementations/2026-12-26-llvm-mc-check.md)).

**Before that a probe ran in CI:** 215 cases, all equal, with Ubuntu's `llvm-mc` 22.1.2 on `ubuntu-26.04`
([#42](https://github.com/mertefesensoy/efe/pull/42), a probe that never merges, at commit 54549f7), and 1,905 more of the encoder's. They have an example of every row of section 5
and of every AVX2 and F16C row of `backend.md`. An operand from `xmm8` up in a VEX instruction is not among them. Two marks say what a claim rested on before that run:

- *(source)*: read in LLVM's own source or its tests, at tag `llvmorg-22.1.2` or on the
  main branch of 2026-12-24;
- *(CI)*: from documentation or memory only.

## 1. The file

- ASCII, with LF line ends. The last line ends in LF too. A tab counts as a space, in comments too. **Any other control character is
  an error, in comments too:** LLVM ends a comment at a carriage return and reads what follows as code.
- Blanks may stand between any two tokens, but not between a number and its sign: `rep  movsb` is fine,
  `mov eax, - 5` is an error.
- `#` starts a comment, up to the
  end of the line.
- The first line that isn't empty or a comment is `.intel_syntax noprefix`.
- One label, instruction or directive per line. Words are lowercase, except in names
  and hexadecimal digits.
- A number is decimal or `0x` and hexadecimal digits, with an optional `-`. A decimal
  number has no leading zero, because LLVM reads `010` as 8 *(source)*. A number counts by its
  value, however it is spelled: `.p2align 4, 204` is `.p2align 4, 0xcc`, and `rcx*0x8` is a scale.
- The second statement is a section directive, so nothing stands outside a section.
- The first error stops the assembler: `app.s:12:9: why`.

## 2. Names

| Name | What it is |
|---|---|
| `_start` | Where the program starts |
| `fn.<name>` | A function of the program or the prelude |
| `global.<name>` | A global's place in `.data` or `.bss` |
| `rt.<module>.<item>` | A function of the runtime that is written in Efe, spelled as for `fn.` |
| `rt.raw.<item>` | A function or variable of the runtime that is written in assembly |
| `<word>.<number>`, such as `str.12` | Constants and tables of the backend |
| `end.<number>` | The end of a function, for `.pdata`. It is a label like any other, so nothing jumps past it. |
| `__imp_<Name>` | The import slot of a `kernel32.dll` function |
| `.L<number>` | A local label. The number is from 0 to 2^63 - 1, and each is used once in the whole file. The number is decimal, without a leading zero, because it is a part of the name. |

- A name is `[A-Za-z_][A-Za-z0-9_.$]*`, and **contains a `.` or starts with `_`**.
  No register and no operator does, so none can be misread, and the assembler needs no list
  of LLVM's words. `__imp_` with nothing after it isn't a name. The prefix also keeps a function and a global with one name apart.
- **An IR name becomes `<name>`** like this: letters, digits and `_` stay, `.` stays,
  `::` becomes `..`, and any other character becomes its code point in hexadecimal
  between two `$`. No two names give the same result, since an Efe identifier has
  neither `.` nor `$` and is never empty.

  | IR | Assembly |
  |---|---|
  | `@main` | `fn.main` |
  | `@geo.shapes.Lin::forward` | `fn.geo.shapes.Lin..forward` |
  | `@Lin::init::b` | `fn.Lin..init..b` |
  | `@α_max` | `fn.$3b1$_max` |

  LLVM reads `.` and `$` inside a name as part of it. It splits a name at a dot only in
  MASM mode and in inline assembly *(source)*. Names outside ASCII can't start a symbol
  *(source)*.
- **A function** is what stands in `.text` from one label that isn't local to the next,
  also where the text leaves `.text` in between and comes back. Before the first such
  label, `.text` holds only `.p2align`. Instructions stand only in `.text`.
- **`.text` holds only labels, instructions and `.p2align`.** Every directive that makes data is an error
  there, with its line, even if it would make no bytes. LLVM accepts them, and such bytes could be an
  instruction that this dialect doesn't have.
- **Local labels** are the targets of `jmp` and `jcc` in the same function, and nothing
  else: not in a memory operand and not in data. So there are no jump tables. A table
  could come later in `.rdata`, as `.long .L5 - fn.f`: there it gives the right numbers without a relocation, for
  short and long jumps (the owner, Clang 22.1.8 on Linux). Local labels stand only in `.text`.
- **A label needs bytes in its section.** A label in a section that stays empty is an
  error, because an empty section isn't in the object.

## 3. Directives

| Directive | Meaning |
|---|---|
| `.text`, `.data`, `.bss`, `.section .rdata,"dr"`, `.section .pdata,"dr"`, `.section .xdata,"dr"` | Continue that section |
| `.p2align n, 0xcc` in `.text`, `.p2align n` elsewhere, `n` from 0 to 12 | Pad to a multiple of 2^n, with `int3` in code and zeros in data. Giving the fill byte avoids LLVM's choice among long `nop`s. |
| `.byte`, `.short`, `.long`, `.quad`, then numbers | 1, 2, 4 or 8 bytes each, little-endian, from the smallest signed to the largest unsigned value |
| `.quad name`, `.quad name + n`, `.quad name - n` | An address (`Addr64`). For `n`, the rule on offsets in section 4 holds. |
| `.rva name`, `.rva name + n`, `.rva name - n` | An address relative to the program's start (`Rva32`) *(source)*. For `n`, the same rule holds. |
| `.ascii "…"` | Bytes. `\"`, `\\`, `\n`, `\t`, `\r` and three octal digits (`\303`) are the only escapes. A byte outside 0x20 to 0x7E is escaped. |
| `.zero n` | `n` zero bytes, `n` from 0 to 1073741824, and the only directive that makes bytes in `.bss` |

After `.p2align`, in any section, the next line that isn't empty or a comment is a label
that isn't local. So no jump crosses padding, and the shortest sizes of a function's jumps
are unique. A section's alignment is its largest `.p2align`, or 1.

A section holds at most 1073741824 bytes (1 GiB). The assembler reports the line that goes past it.

Unwind tables are data like any other, written with `.rva` and `.byte`. The dialect needs
no `.seh_` directives. **Each unwind record in `.xdata` needs `.p2align 2` before its label**,
since Windows expects it at a multiple of 4:

```text
.section .xdata,"dr"
.p2align 2
unwind.0:
  .byte 0x01, 0x04, 0x02, 0x05, 0x04, 0x03, 0x01, 0x50
```

## 4. Operands

- **Registers:** `rax rbx rcx rdx rsi rdi rbp rsp r8`…`r15`; `eax`…`esp`, `r8d`…`r15d`;
  `ax`…`sp`, `r8w`…`r15w`; `al bl cl dl sil dil bpl spl r8b`…`r15b`; `xmm0`…`xmm15`; later
  `ymm0`…`ymm15`. `ah`, `bh`, `ch` and `dh` are left out.
- **Memory:** a size, then an address:

  ```text
  <size> ptr [base + index*scale + disp]     any part may be missing, but not all
  <size> ptr [rip + name + n]                `+ n` and `- n` are optional
  ```

  The size is `byte`, `word`, `dword`, `qword`, `xmmword` or `ymmword`, and is always
  written, even where a register shows it. Only `lea` has none: `lea rax, [rsp + 8]`.
  The order is fixed. `scale` is 2, 4 or 8, and isn't written for 1. `rsp` is never
  the index. `disp` is `+ n` or `- n`, where `n` itself has no sign, and fits in 32 bits
  with its sign. A displacement that stands alone is a number: `[16]` or `[-16]`, not `[+16]`.
- **Offsets:** `name + n` stays inside the section that holds the name, or points at its end. With
  the name at offset `o` of a section of `s` bytes, `o + n` is from 0 to `s`. As in `disp`, `n` itself has
  no sign. An import slot takes no offset. The assembler reports anything else with its line, after the last line, when it knows the
  sizes. Across sections LLVM wraps an offset that doesn't fit, without an error, so comparing with it
  can't test this rule. An offset that doesn't fit in 32 signed bits is an error at once, because no
  section is that large.
- **Immediates:** a number that the operand holds with or without a sign. In a 64-bit
  instruction, one that fits in 32 bits with its sign. `movabs` takes any 64 bits. A
  shift's count is from 0 to the width less one.
- **Code targets:** `call name`, where the name is in `.text`, `jmp .L3`, `jne .L3`. An
  import is called through its slot. `call __imp_WriteFile` is an error, since it would run
  the import table.

## 5. Which encoding

Where the processor has several encodings, this one is used. It is what LLVM is expected
to use: *(CI)* for every row without another mark.

| Case | Encoding |
|---|---|
| Two registers, where both directions exist: `mov add sub and or xor cmp adc sbb test` | First operand in `r/m`: `add rax, rbx` is `48 01 D8`, not `48 03 C3` *(source for the opcode, CI for the order)* |
| Two registers, where only one does: `imul movzx movsx movsxd cmovcc` | Destination in `reg`: `imul rax, rbx` is `48 0F AF C3` |
| Two registers, SSE moves: `movaps xmm0, xmm1` | Destination in `reg`: `0F 28 C1` |
| Arithmetic with an immediate, 8 bits | `al` has the short form: `add al, 1` is `04 01` *(source)*. Others: `80 /n ib` |
| The same, 16 to 64 bits, from -128 to 127 | Sign-extended byte, for `rax` too: `add rax, 1` is `48 83 C0 01` *(source)*. `0xffffffff` with a 32-bit register is -1. |
| The same, larger | `ax`, `eax` and `rax` have the short form: `add eax, 1000` is `05 E8 03 00 00` *(source for `rax`)*. Others: `81 /n` |
| `test` with an immediate | No sign-extended byte exists: `test eax, 1` is `A9 01 00 00 00`, and others are `F6 /0` and `F7 /0` *(source)* |
| `mov r, n` | 8 bits `B0+r`, 16 bits `66 B8+r`, 32 bits `B8+r`. 64 bits `48 C7 C0 id` *(source)*, and an error if `n` needs 64 bits: write `movabs` |
| `mov m, n` | `C6 /0 ib` or `C7 /0`. No sign-extended byte exists. |
| `imul r, r, n` and `imul r, m, n`, 16 to 64 bits | `6B /r ib` with a sign-extended byte where `n` is from -128 to 127, else `69 /r` with two bytes for 16 bits and four for 32 and 64. `imul rax, rbx, 5` is `48 6B C3 05`, and `imul rax, rbx, 1000` is `48 69 C3 E8 03 00 00`. As elsewhere, `0xffffffff` with 32 bits is -1. |
| Shift by 1 | `D1` or `D0`, without an immediate *(source)* |
| Displacement | None where it is 0 and the base isn't `rbp` or `r13`; else one byte if it fits; else four. With a name, always four. Without a base, a SIB byte and four bytes. The base and the index are never swapped *(source)*. |
| `[rip + name]` | No relocation if the name is in the same section, as for `call` *(source)*. `.quad` and `.rva` always give one. |
| `jmp`, `jcc` | One byte if it fits, else four. Every jump starts short, and grows until all fit. |
| `call name` | Always four bytes. No relocation if the target is in the same section *(source; it holds because the dialect has no `.def`, which would mark the name as a function)*. |
| VEX | Two bytes where possible. To get there, LLVM swaps the sources of a commutative operation if only the second one is `xmm8` or higher, and uses the reversed opcode for some moves *(source)*. The table for this comes with AVX. |

## 6. Instructions

**Processors.** Every program may use SSE2. A program with tensors may also use AVX2 and F16C,
and checks at startup that the processor has them. **Fused multiply-add never appears**: no
`vfmadd…`, `vfmsub…`, `vfnmadd…` or `vfnmsub…` is in the dialect, because it rounds once
where the interpreter rounds twice.

The backend's list, by its increment that first needs a form. `r` is a
register, `m` memory, `i` an immediate, `x` an `xmm` register. The work on the assembler follows
that order. New rows may be added, and the meaning of a row stays.

**An instruction, or a form of one, that neither this section nor the AVX2 and F16C table in
[`backend.md`](backend.md) names is an error, with its line.**

| Instructions | Forms | Bits | Needed in |
|---|---|---|---|
| `mov` | `r,r` `r,m` `m,r` `r,i` `m,i` | 64, 32 | 1 |
| `mov` | `m,r` | 8; 16 | 1; 3 |
| `movabs` | `r,i` | 64 | 1 |
| `lea` | `r,[…]` | 64 | 1 |
| `push` `pop` | `r` | 64 | 1 |
| `movzx` | `r32` from `r8` `m8` | | 1 |
| `movzx` `movsx` | `r32` `r64` from `r8` `m8` `r16` `m16` | | 2 |
| `movsxd` | `r64` from `r32` `m32` | | 2 |
| `add` `sub` `cmp` `xor` | `r,r` `r,m` `r,i` | 64 | 1 |
| the same | `r,r` `m,i` | 32 | 1 |
| `and` `or` | `r,r` `r,m` `r,i` | 64 | 2 |
| `test` | `r,r` | 64 | 1 |
| `neg` `mul` `div` `idiv` | `r` | 64 | 1 |
| `imul` | `r`, one operand | 64 | 2 |
| `adc` | `r,r` `r,i` | 64 | 2 |
| `sbb` | `r,r` | 64 | 2 |
| `imul` | `r,r` `r,m` | 64 | 1 |
| `cqo` | | | 1 |
| `not` | `r` | 64 | 2 |
| `shl` `shr` `sar` | `r,i` `r,cl` | 64 | 2 |
| `jmp` | `.L` | | 1 |
| `jcc`, `setcc` | `.L`; `r8` | `o b ae e ne be a s l ge le g` | 1 |
| the same | | `p np` | 2 |
| the same | | `no ns` | last |
| `call` | name, `m64` | | 1 |
| `call` | `r64` | | 7 |
| `ret` `int3` | | | 1 |
| `movd` `movq` | between `x` and `r32`, `r64` | | 2 |
| `movss` `movsd` | `x,x` `x,m` `m,x` | | 2 |
| `add` `sub` `mul` `div` `sqrt` `ucomi`, each with `ss` and `sd` | `x,x` `x,m` | | 2 |
| `cvtsi2ss` `cvtsi2sd` | `x` from `r32` `r64` | | 2 |
| `cvttss2si` `cvttsd2si` | `r32` `r64` from `x` | | 2 |
| `cvtss2sd` `cvtsd2ss` | `x,x` `x,m` | | 2 |
| `rep movsb` `rep stosb` | | | 3 |
| `cpuid` `xgetbv` | | | 8 |
| Packed AVX2 and F16C operations | The table in section 12 of [`backend.md`](backend.md) | | 8 |

**Allowed, and supported last,** since no increment needs them yet. A row here also repeats the forms that the table
above has already.

| Instructions | Forms | Bits |
|---|---|---|
| `mov` | `r,r` `r,m` `r,i` `m,i` | 8, 16 |
| `add` `sub` `and` `or` `xor` `cmp` `adc` `sbb` | `r,r` `r,m` `m,r` `r,i` `m,i` | 8, 16, 32, 64 |
| `test` | `r,r` `m,r` `r,i` `m,i` | 8, 16, 32, 64 |
| `neg` `not` `mul` `imul` `div` `idiv` | `r` `m`, one operand | 8, 16, 32, 64 |
| `imul` | `r,r` `r,m`, and with an immediate always three operands: `r,r,i` `r,m,i` | 16, 32, 64 |
| `shl` `shr` `sar` `rol` `ror` | `r,i` `r,cl` `m,i` `m,cl` | 8, 16, 32, 64 |
| `cmovcc` | `r,r` `r,m` | 16, 32, 64 |
| `setcc` | `m8` | |
| `jmp` | `r64` `m64` | |
| `ud2` `cdq` | | |
| `movaps` `movups` | `x,x` `x,m` `m,x` | 128 |
| `xorps` `andps` `andnps` `orps` | `x,x` `x,m` | 128 |

All operands of a line have the size under "Bits", but for the count of a shift. Memory is `dword` for an instruction that reads
or writes one `f32`, `qword` for one `f64`, and `xmmword` for 128 bits.

Conditions are spelled `o no b ae e ne be a s ns p np l ge le g`, and in no other way.

**Not written yet.** `compiler/asm/` doesn't have these forms, and each is an error with its line and column until it
does:

- **28 SSE instructions, 60 forms:** `movd` `movq` `movss` `movsd`, the twelve of `add` `sub` `mul` `div` `sqrt` `ucomi` with `ss`
  and `sd`, `cvtsi2ss` `cvtsi2sd` `cvttss2si` `cvttsd2si` `cvtss2sd` `cvtsd2ss`, and `movaps` `movups` `xorps` `andps`
  `andnps` `orps`. The two tables above say when the backend needs them.
- **The AVX2 and F16C table** in `backend.md`, but for its rows of `cpuid`, `xgetbv`, `adc` and `imul`: 46 examples. The
  backend needs them from increment 8 on.

## 7. Example

`hello.s`, the example that both contracts share. Its object is in
[`object.md`](object.md#the-text-form-for-tests).

```text
.intel_syntax noprefix
.text
.p2align 4, 0xcc
_start:
  sub rsp, 56
  mov ecx, -11
  call qword ptr [rip + __imp_GetStdHandle]
  mov rcx, rax
  lea rdx, [rip + str.0]
  mov r8d, 13
  lea r9, [rsp + 48]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  mov ecx, 42
  call qword ptr [rip + __imp_ExitProcess]
  int3

.section .rdata,"dr"
str.0:
  .ascii "Hello, Efe!\r\n"
```

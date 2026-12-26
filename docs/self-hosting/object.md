# Contract: the object structure (assembler to executable writer)

**Status:** draft 9, **decided by the owner on 2026-12-25**. Draft 5 passed an outside review, which was tested with
Clang 22.1.8 on Linux. Draft 6 refuses more, draft 7 adds two errors of the writer, and draft 8 a third, for
broken unwind records. Draft 9 refuses more of those: an `Addr64` in `.xdata`, another frame register than
`rbp`, and a record with a frame register that isn't in the form of point 8 below. A program with such a
record can crash or never end. The text below has all of it. Goldens may be committed. A rule changes only with the
owner's decision, for the assembler and the writer together. The structure itself is `compiler/object.efe`,
which type-checks and comes with the executable writer; this page says why it is so and what each
side does.

```text
assembly text --asm--> Object --pe--> tensor[u8; _] --write_bytes--> app.exe
```

One `Object` is one program. The backend compiles a whole program at once, and the
runtime's assembly is part of the same text, so nothing links several objects.
Several would later be a function that joins two `Object`s; the structure stays.

## Where it lives

| File | What it is |
|---|---|
| `compiler/object.efe`, imported as `object` | The structure. The pull requests of the writer and the assembler bring identical copies, which merge without a conflict. |
| `docs/self-hosting/object.md`, `docs/self-hosting/assembly.md` | The two contracts |

Imports are rooted at the entry file, so each side also has one driver in
`compiler/`, outside its own folder: `compiler/asm_check.efe` for the assembler and
`compiler/pe_check.efe` for the writer.

## The two functions

```efe
// compiler/asm/assemble.efe
pub fn assemble(src: str) -> Result[object.Object, object.Problem]
// compiler/pe/write.efe
pub fn write(o: object.Object, t: object.Target) -> Result[tensor[u8; _], object.Problem]
```

The writer knows every size before the first byte, so it fills one tensor in place, and
`write_bytes` takes a tensor. Both are pure: no file access, no clock, no randomness. The drivers read and write.

## Choices

1. **COFF's meaning, with the addend in the bytes.** A field holds its addend, and
   `Rel32` is `S + A - (P + 4)`. So the section's bytes equal the raw data in the
   `.obj` that `llvm-mc` writes for the same text, and the relocations compare one to
   one. With a separate addend, the tests would first have to convert.

   | Text | Bytes | Field at | Addend |
   |---|---|---|---|
   | `call qword ptr [rip + __imp_WriteFile]` | `FF 15` `00 00 00 00` | 2 | 0 |
   | `mov rax, qword ptr [rip + str.1 + 8]` | `48 8B 05` `08 00 00 00` | 3 | 8 |
   | `cmp dword ptr [rip + str.1], 5` | `83 3D` `FF FF FF FF` `05` | 2 | -1 |

   The last one has a byte after the field, and the processor counts from the end of
   the instruction. LLVM's writer has no `REL32_1` to `REL32_5` at all: it always uses
   the plain `REL32` and adjusts the field (read in its source, main branch on
   2026-12-24). CI confirms the -1.
2. **Three relocations.** `Rel32` for code, `Addr64` for a pointer in data, `Rva32`
   for unwind tables, and for data that should stay free of base relocations.
3. **The object is closed.** The assembler reports an undefined name, with its line. A
   name `__imp_F` that isn't defined is the import slot of `F` in `kernel32.dll`
   (decision 232). `Import.dll` is there so that another DLL needs no new structure.
4. **No import thunks.** Code calls through the slot. `call WriteFile` is an error.
5. **Six kinds of section, each at most once.** The writer adds what only it can know:
   the import tables and `.reloc`. The object's own `.rdata` bytes stay first and the
   import tables follow them. Without an `.rdata`, the writer makes one after `.text`.
   An empty section isn't in the object: Windows refuses a program with one.
6. **`.pdata` and `.xdata` are in the structure from the start**, and may be absent. Where `.pdata`
   is there, the exception directory points at it. The writer checks that its entries
   are in the order of their addresses, and doesn't sort them, since the text already is
   in that order and sorting would hide a mistake of the backend.
7. **Lines, not files.** Each symbol and relocation has its line in the assembly text,
   so the writer's errors can name it. Places in Efe source are data that the backend
   puts in `.rdata`; the object knows nothing of them.
8. **An unwind record is a header of 4 bytes and then its steps, 2 bytes each.** The writer reads the finished
   bytes, once for each entry of `.pdata`. The header's first byte is 1: version 1, without a handler and
   without a chain. The second is the length of the prologue, and the third the number of steps. The lower four
   bits of the fourth name the frame register: 5 for `rbp`, or 0 for none. Its upper four bits are the record's
   offset from `rsp` to the frame register, in units of 16 bytes. After an odd number of steps come 2 more bytes, which lie inside
   `.xdata` too.
   **No `Addr64` stands in `.xdata`.** Windows adds the distance to it when it moves the program, so the record in
   memory would be another one than the writer has read. An `Rva32` or a `Rel32` doesn't change then.
   A step's first byte is its offset: where its instruction ends in the prologue. **The steps stand from the last
   to the first,** so no offset is larger than the one before it. The lower four bits of its second byte are its
   kind: 0 pushes a register, 2 makes the frame up to 128 bytes larger, and 3 sets the frame register. **These are the
   kinds that take a single step.** The others take more than one, or belong to code that this compiler
   doesn't make. A kind can be added when it is needed. With a frame register, the step of kind 3 is what finds the
   caller, so each needs the other.
   **A record with a frame register has the offset 0, its last two steps are one of kind 3 and a push of register 5,
   and no other step is a push.** "Last" is meant in the record. It lists its steps from the last to the first of the
   prologue, so its last two steps come first in the code: `push rbp`, then `mov rbp, rsp`. Windows undoes the
   steps in the record's order. With another form it can take the caller's `rbp` or the return address from
   a wrong place.
   **What the writer can't catch** is a record that fits another function, above all a record without a frame register
   for a function that has one. The same record is right for a function without a frame, and the writer doesn't
   compare records with code. The backend's own test covers that case: every function that pushes `rbp` points
   at the record with the frame register.

## Who reports what

| Error | Reported by |
|---|---|
| Syntax, unknown instruction, operand out of range, undefined or repeated name | Assembler, with line and column |
| A jump out of its function, a local label used from another section | Assembler |
| An offset that leaves its section, or an offset on an import slot | Assembler, with the line |
| A section above 2^30 bytes | Assembler, with the line that goes past it |
| `Rel32` or `Rva32` that doesn't fit. The writer computes `S + A - (P + 4)` in 64 bits. | Writer, with the relocation's line and symbol |
| A label in a section without bytes, `call` of a name outside `.text`, an instruction or a local label outside `.text` | Assembler |
| No entry symbol, or one that isn't inside `.text` | Writer |
| `.pdata` out of order, overlapping, or not a multiple of 12 bytes | Writer, with the relocation's line |
| A `.pdata` entry whose third field doesn't point at a multiple of 4 in `.xdata` | Writer, with the relocation's line |
| A broken unwind record: its header or one of its steps doesn't lie inside `.xdata`, its first byte isn't 1, its prologue is longer than the function, a step has another kind than 0, 2 or 3, a step's offset is larger than the prologue, or larger than that of the step before it, it names another frame register than 5, it names a frame register without a step of kind 3, or has such a step without a frame register, or it has a frame register and not the form that point 8 above gives | Writer, with the line of the entry's third relocation |
| An `Addr64` in `.xdata` | Writer, with the relocation's line |
| A `.pdata` entry whose first field doesn't point into `.text`, or whose second doesn't point into `.text` or at its end, or whose first doesn't lie before its second: a function has at least one byte | Writer, with the relocation's line |
| A field of a `.pdata` entry without its `Rva32` relocation | Writer, with the line of another relocation of the entry, or the entry's number where it has none |
| An `Addr64` whose sum isn't from 0 to 2^63 - 1 | Writer, with the relocation's line |
| A broken `Object` (`object.broken`) | Writer, as an internal error |
| A symbol whose name the dialect doesn't allow, or a slot of the import `F` that isn't named `__imp_F` | `object.broken`, as above |

## Order, so that the same text gives the same bytes

- `sections` in the order of `Kind`; `relocs` by section and offset.
- A section's `align` is the largest `.p2align` in it, or 1. LLVM starts some sections
  with an alignment of its own, so a test compares it only where the text asks for more.
- `symbols` in the order the text first names them, whether it defines or uses them.
  `.L` labels aren't symbols: the assembler resolves them.
- `imports` in the order the text first uses them. Each has exactly one symbol.

## The text form, for tests

`object.text(o)` writes an object as text, and equal objects have equal texts. The assembler's
tests compare it with goldens, and the writer's read it back in `compiler/pe/read.efe`, so neither
needs a new Efe program for each test. `hello.obj.txt` is the shared example:

```text
object 1
section .text align 16 size 63
  48 83 ec 38 b9 f5 ff ff ff ff 15 00 00 00 00 48
  89 c1 48 8d 15 00 00 00 00 41 b8 0d 00 00 00 4c
  8d 4c 24 30 48 c7 44 24 20 00 00 00 00 ff 15 00
  00 00 00 b9 2a 00 00 00 ff 15 00 00 00 00 cc
section .rdata align 1 size 13
  48 65 6c 6c 6f 2c 20 45 66 65 21 0d 0a
symbol _start .text 0 line 4
import __imp_GetStdHandle kernel32.dll GetStdHandle line 7
symbol str.0 .rdata 0 line 19
import __imp_WriteFile kernel32.dll WriteFile line 13
import __imp_ExitProcess kernel32.dll ExitProcess line 15
reloc .text 11 rel32 __imp_GetStdHandle line 7
reloc .text 21 rel32 str.0 line 9
reloc .text 47 rel32 __imp_WriteFile line 13
reloc .text 58 rel32 __imp_ExitProcess line 15
```

Sections, then symbols and imports in the order of `symbols`, then relocations. Sixteen
bytes per line, and none for `.bss`.

## The shared example

`hello.s` is the text, in [`assembly.md`](assembly.md#7-example), and the listing above its
object: 63 bytes of code, 13 of data, 4 relocations and 3 imports. The program prints
`Hello, Efe!` and exits with 42. The assembler must produce exactly this object from the
text. The writer must turn it into a program that does that, without the assembler. A probe
of the writer already did, twice with the same 1,536 bytes (Windows 11 build 26300).

## The target

`Target` is `_start` with 64 MiB of stack reserved and 4 KiB committed. The backend
checks that no program needs more at the interpreter's limits of 1,000 calls and 5,000 blocks,
which native programs keep. So the text needn't carry sizes.

## Costs to know

- `sections[k].data = push(sections[k].data, b)` copies on every push. Grow bytes in a
  local or in a direct field of a struct, and build the sections at the end.
- `list[u8]` takes one byte per item in the interpreter (decision 223), with room to grow
  after `push`. A list of numbers without a type yet takes 16 on the 64-bit runtime, so give a
  list of bytes its type where it is made. Neither side depends on that for its results, only
  for memory.

## Not in this version

Debug information (CodeView, DWARF), several objects, exports, resources, thread-local
storage, delay-loaded imports, and ARM64. Each can be added as a new `Kind`, `How` or
table without changing what is here.

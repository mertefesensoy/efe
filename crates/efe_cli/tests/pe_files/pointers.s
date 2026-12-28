# Finds everything through absolute addresses: prints the lines of a table in `.data`
# with a function whose address is in `.data` too, and counts the bytes in `.bss`.
# The exit code is the CRC-32 of the text (ntdll.dll), with its lowest 16 bits changed
# by the count, its two bytes swapped by htons (ws2_32.dll).
.intel_syntax noprefix
.text
.p2align 4, 0xcc
_start:
  sub rsp, 56
  mov ecx, -11                         # STD_OUTPUT_HANDLE
  call qword ptr [rip + __imp_GetStdHandle]
  mov qword ptr [rip + global.out], rax
  mov rsi, qword ptr [rip + global.lines]
.L1:                                   # rsi is at a line's address and length
  mov rcx, qword ptr [rsi]
  test rcx, rcx
  je .L2
  mov rdx, qword ptr [rsi + 8]
  call qword ptr [rip + global.print]
  add rsi, 16
  jmp .L1
.L2:
  movzx ecx, byte ptr [rip + global.count]
  call qword ptr [rip + __imp_htons]
  movzx ebx, ax
  xor ecx, ecx
  mov rdx, qword ptr [rip + type.0 + 8]
  mov r8d, 14
  call qword ptr [rip + __imp_RtlComputeCrc32]
  mov ecx, eax
  xor ecx, ebx
  call qword ptr [rip + __imp_ExitProcess]
  int3
.p2align 4, 0xcc
fn.print:                              # rcx: a text's address, rdx: its length
  sub rsp, 56
  add qword ptr [rip + global.count], rdx
  mov r8, rdx
  mov rdx, rcx
  mov rcx, qword ptr [rip + global.out]
  lea r9, [rsp + 40]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  add rsp, 56
  ret
.section .rdata,"dr"
str.0:
  .ascii "one\ntwo\nthree\n"
.p2align 3
type.0:
  .quad type.0
  .quad str.0
.data
.p2align 3
global.lines:
  .quad table.0
global.print:
  .quad fn.print
table.0:
  .quad str.0
  .quad 4
  .quad str.0 + 4
  .quad 4
  .quad str.0 + 8
  .quad 6
  .quad 0
.bss
.p2align 3
global.out:
  .zero 8
global.count:
  .zero 8

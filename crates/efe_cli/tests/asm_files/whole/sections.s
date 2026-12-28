.intel_syntax noprefix
# Every section, in another order than the object's, and names used before and after they are defined.
.section .xdata,"dr"
.p2align 2
unwind.0:
  .byte 0x01, 0x04, 0x02, 0x05, 0x04, 0x03, 0x01, 0x50

.bss
.p2align 4
global.buffer:
  .zero 100
.p2align 3
global.count:
  .zero 8

.text
.p2align 4, 0xcc
_start:
  push rbp
  call fn.main
  mov ecx, eax
  call qword ptr [rip + __imp_ExitProcess]
  int3
end.0:

.data
global.table:
  .quad fn.main
  .quad global.buffer + 108
  .quad -7
  .quad __imp_WriteFile
.text
.p2align 4, 0xcc
fn.main:
  mov rax, qword ptr [rip + global.count]
  cmp dword ptr [rip + str.0 + 4], 1000
  jne .L0
  call qword ptr [rip + __imp_WriteFile]
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
  movabs rax, 0x1122334455667788
.L0:
  lea rdx, [rip + global.table + 32]
  jmp .L0
end.1:

.section .rdata,"dr"
str.0:
  .ascii "eight by"
str.1:
  .byte 1, 255, -1
  .short -2
  .long 0xffffffff
  .quad -1, 18446744073709551615
  .ascii "a\\\"\303\t"
  .zero 0
  .zero 3
.section .pdata,"dr"
.p2align 2
pdata.0:
  .rva _start
  .rva end.0
  .rva unwind.0
  .rva fn.main
  .rva end.1
  .rva unwind.0

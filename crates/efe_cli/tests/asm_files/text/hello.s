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

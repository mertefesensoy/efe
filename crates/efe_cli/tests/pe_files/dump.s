# Writes the address of `_start`, and then the program's own memory from there on.
# The test sets the number of bytes and adds sections, so that it sees every byte as
# Windows loaded it. Nothing here changes that memory: the variables are on the stack.
.intel_syntax noprefix
.text
.p2align 4, 0xcc
_start:
  sub rsp, 56
  lea rax, [rip + _start]
  mov qword ptr [rsp + 40], rax
  mov ecx, -11                         # STD_OUTPUT_HANDLE
  call qword ptr [rip + __imp_GetStdHandle]
  mov rbx, rax
  mov rcx, rbx
  lea rdx, [rsp + 40]
  mov r8d, 8
  lea r9, [rsp + 48]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  mov rcx, rbx
  lea rdx, [rip + _start]
  mov r8d, 0                           # the number of bytes
  lea r9, [rsp + 48]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  mov ecx, 42
  call qword ptr [rip + __imp_ExitProcess]
  int3

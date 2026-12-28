# Lets Windows walk the stack with the unwind tables: once from the innermost of 25
# frames, and once more from the filter that Windows calls after a fault there. Each
# time it writes 65 words of 8 bytes: the address of `_start`, that of the fault or 0,
# how many addresses the walk found, and up to 62 of them. It exits with 7.
# All its functions share one unwind record, whatever the size of their frames.
.intel_syntax noprefix
.text
.p2align 4, 0xcc
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov ecx, 3                           # no error boxes, if it does crash
  call qword ptr [rip + __imp_SetErrorMode]
  mov ecx, -11                         # STD_OUTPUT_HANDLE
  call qword ptr [rip + __imp_GetStdHandle]
  mov qword ptr [rip + global.out], rax
  lea rax, [rip + _start]
  mov qword ptr [rip + global.start], rax
  mov rcx, qword ptr [rip + global.filter]
  call qword ptr [rip + __imp_SetUnhandledExceptionFilter]
  mov qword ptr [rsp], 20
  call fn.outer
  int3
end.0:
.p2align 4, 0xcc
fn.outer:                              # a small frame
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call fn.deep
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.deep:                               # calls itself as often as its argument says
  push rbp
  mov rbp, rsp
  sub rsp, 208
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  je .L1
  sub rax, 1
  mov qword ptr [rsp], rax
  call fn.deep
  jmp .L2
.L1:
  call fn.last
.L2:
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.last:                               # a frame of two pages, touched before use
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  mov dword ptr [rbp - 8192], eax
  sub rsp, 8192
  call fn.trace
  xor eax, eax
  mov rax, qword ptr [rax]             # the fault
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.trace:                              # walks the stack, and writes what it found
  push rbp
  mov rbp, rsp
  sub rsp, 48
  xor ecx, ecx
  mov edx, dword ptr [rip + const.0]
  lea r8, [rip + global.trace]
  xor r9d, r9d
  call qword ptr [rip + __imp_RtlCaptureStackBackTrace]
  movzx eax, ax
  mov qword ptr [rip + global.count], rax
  mov rcx, qword ptr [rip + global.out]
  lea rdx, [rip + global.start]
  mov r8d, 520
  lea r9, [rbp - 8]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.filter:                             # rcx: the addresses of the record and the context
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov rax, qword ptr [rcx]
  mov rax, qword ptr [rax + 16]        # where the fault was
  mov qword ptr [rip + global.fault], rax
  call fn.trace
  mov ecx, 7
  call qword ptr [rip + __imp_ExitProcess]
  int3
end.5:
.section .rdata,"dr"
.p2align 2
const.0:                               # as many addresses as `global.trace` holds
  .long 62
.data
.p2align 3
global.filter:
  .quad fn.filter
.bss
.p2align 3
global.out:
  .zero 8
global.start:                          # from here on in one piece, 520 bytes
  .zero 8
global.fault:
  .zero 8
global.count:
  .zero 8
global.trace:
  .zero 496
.section .pdata,"dr"
.p2align 2
pdata.0:
  .rva _start
  .rva end.0
  .rva unwind.0
  .rva fn.outer
  .rva end.1
  .rva unwind.0
  .rva fn.deep
  .rva end.2
  .rva unwind.0
  .rva fn.last
  .rva end.3
  .rva unwind.0
  .rva fn.trace
  .rva end.4
  .rva unwind.0
  .rva fn.filter
  .rva end.5
  .rva unwind.0
.section .xdata,"dr"
.p2align 2
unwind.0:                              # push rbp; mov rbp, rsp
  .byte 1, 4, 2, 5, 4, 3, 1, 80

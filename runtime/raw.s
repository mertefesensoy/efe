.intel_syntax noprefix

# The part of the runtime that Efe can't say: calls of Windows, and copying bytes. The
# backend cuts this file into functions (`compiler/backend/cut.efe`), prints those that a
# program reaches, and adds the padding and the unwind entries. So this file has
#
# - only names `rt.raw.…`, and local labels from `.L1` to `.L999`, each once in the file;
# - for each function the common prologue, then at most one `sub rsp, N`, with N a multiple
#   of 16 up to 4080. Nothing but the epilogue changes `rsp` or `rbp` after that, and nothing
#   copies them, but for an address like `lea r9, [rbp - 16]` that Windows gets;
# - in a function that calls Windows an N of at least 48: see below;
# - no data between the functions.
#
# Argument k is at [rbp + 16 + 8k], and the result goes to rax. `runtime/raw.efe` says what
# each function means.

.text

rt.raw.copy:
  push rbp
  mov rbp, rsp
  mov rdi, qword ptr [rbp + 16]        # to
  mov rsi, qword ptr [rbp + 24]        # from
  mov rcx, qword ptr [rbp + 32]        # how many
  rep movsb                            # upwards: nothing here ever sets the direction flag
  lea rsp, [rbp]
  pop rbp
  ret

# A stub gives Windows its first four arguments in rcx, rdx, r8 and r9, the others from
# [rsp + 32] on, and leaves it the 32 bytes below them. Windows may write there. So its N is
# at least 48: with less, these bytes would hold the function's place, at [rbp - 4], the
# saved rbp or the return address.

rt.raw.std_handle:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # Windows reads the lower 32 bits
  call qword ptr [rip + __imp_GetStdHandle]
  lea rsp, [rbp]
  pop rbp
  ret

rt.raw.write_file:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the file's handle
  mov rdx, qword ptr [rbp + 24]        # the address of the bytes
  mov r8, qword ptr [rbp + 32]         # how many, below 2^32
  lea r9, [rbp - 16]                   # where Windows puts how many it wrote
  mov qword ptr [rsp + 32], 0          # the fifth argument
  call qword ptr [rip + __imp_WriteFile]
  test eax, eax                        # a BOOL has 32 bits
  je .L1
  mov eax, dword ptr [rbp - 16]        # how many bytes were written, also if fewer than asked
.L2:
  lea rsp, [rbp]
  pop rbp
  ret
.L1:
  call qword ptr [rip + __imp_GetLastError]
  mov eax, eax
  not rax                              # -1 less the error code
  jmp .L2

rt.raw.exit:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # Windows reads the lower 32 bits
  call qword ptr [rip + __imp_ExitProcess]
  int3

# The runtime's variables (`backend.md`, section 12).
.data
.p2align 3
rt.raw.state:
rt.raw.top:
  .quad 0                              # +0: the rbp of _start, where the chain of frames ends
rt.raw.calls:
  .long 0                              # +8: the open calls, from increment 1's calls on
rt.raw.blocks:
  .long 0                              # +12: the open blocks, from increment 2 on
  .quad 0                              # +16: the handle of stdout, and 0 while an error is reported
  .quad 0                              # +24: the handle that the buffer goes to now
  .quad 0                              # +32: how many bytes the buffer holds
  .quad 0                              # +40: 1 while an internal error is reported
  .quad 0                              # +48: from increment 3 on, 1 if the handle at +24 is a console
  .quad 0                              # +56: whether a report stands in the middle of a line
  .zero 576                            # +64: four numbers of 36 digits, for the text of a float

.bss
.p2align 4
rt.raw.buffer:
  .zero 65536

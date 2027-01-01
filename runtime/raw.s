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

# The same for bytes that move up over themselves: eight at a time from the end, and then the rest.
rt.raw.copy_up:
  push rbp
  mov rbp, rsp
  mov rdi, qword ptr [rbp + 16]        # to
  mov rsi, qword ptr [rbp + 24]        # from
  mov rcx, qword ptr [rbp + 32]        # how many
.L14:
  cmp rcx, 8
  jb .L15
  sub rcx, 8
  mov rax, qword ptr [rsi + rcx]
  mov qword ptr [rdi + rcx], rax
  jmp .L14
.L15:
  test rcx, rcx
  je .L16
  sub rcx, 1
  movzx eax, byte ptr [rsi + rcx]
  mov byte ptr [rdi + rcx], al
  jmp .L15
.L16:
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

# Memory from Windows, in whole pages that are all 0, or 0 if there is none.
rt.raw.virtual_alloc:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  xor ecx, ecx                         # anywhere
  mov rdx, qword ptr [rbp + 16]        # how many bytes
  mov r8d, 12288                       # MEM_RESERVE and MEM_COMMIT
  mov r9d, 4                           # PAGE_READWRITE: it never holds code
  call qword ptr [rip + __imp_VirtualAlloc]
  lea rsp, [rbp]
  pop rbp
  ret

rt.raw.virtual_free:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the address that virtual_alloc gave
  xor edx, edx                         # all of it
  mov r8d, 32768                       # MEM_RELEASE
  call qword ptr [rip + __imp_VirtualFree]
  lea rsp, [rbp]
  pop rbp
  ret

# 1 if the handle is a console, and else 0.
rt.raw.is_console:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the handle
  lea rdx, [rbp - 16]                  # where Windows puts the console's mode
  call qword ptr [rip + __imp_GetConsoleMode]
  cmp eax, 0                           # a BOOL has 32 bits
  je .L11
  mov eax, 1
.L11:
  mov eax, eax                         # Windows says nothing of the upper half of rax
  lea rsp, [rbp]
  pop rbp
  ret

# Like write_file, for units of UTF-16 and a console.
rt.raw.write_console:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  mov rcx, qword ptr [rbp + 16]        # the console's handle
  mov rdx, qword ptr [rbp + 24]        # the address of the units
  mov r8, qword ptr [rbp + 32]         # how many, below 2^32
  lea r9, [rbp - 24]                   # where Windows puts how many it wrote
  mov qword ptr [rsp + 32], 0          # the fifth argument
  call qword ptr [rip + __imp_WriteConsoleW]
  cmp eax, 0
  je .L12
  mov eax, dword ptr [rbp - 24]
.L13:
  lea rsp, [rbp]
  pop rbp
  ret
.L12:
  call qword ptr [rip + __imp_GetLastError]
  mov eax, eax
  not rax                              # -1 less the error code
  jmp .L13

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
  .quad 0                              # +48: 1 if the handle at +24 is a console
  .quad 0                              # +56: whether a report stands in the middle of a line
  .zero 576                            # +64: 144 digits, for a float and its text
  .quad 0                              # +640: the text that the buffer goes to, or 0

.bss
.p2align 4
rt.raw.buffer:
  .zero 65536
rt.raw.letters:
  .zero 16384                          # letters in UTF-16, for a console
rt.raw.pool:
  .zero 624                            # the free blocks (`memory.efe`)

.p2align 4, 0xcc
fn.signed:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 4:27 match
  mov rax, qword ptr [rbp + 16]
  cmp rax, -128
  je .L1000
  cmp rax, -7
  jl .L1006
  cmp rax, 0
  jl .L1001
.L1006:
  cmp rax, 5
  je .L1001
  cmp rax, -100
  jl .L1002
  cmp rax, 100
  jge .L1003
  jmp .L1004
  int3
.L1000:
  # 4:45 const
  # 4:45 yield
  mov rax, 1
  mov qword ptr [rbp - 16], rax
  jmp .L1005
.L1001:
  # 4:61 const
  # 4:61 yield
  mov rax, 2
  mov qword ptr [rbp - 16], rax
  jmp .L1005
.L1002:
  # 4:74 const
  # 4:74 yield
  mov rax, 3
  mov qword ptr [rbp - 16], rax
  jmp .L1005
.L1003:
  # 4:86 const
  # 4:86 yield
  mov rax, 4
  mov qword ptr [rbp - 16], rax
  jmp .L1005
.L1004:
  # 4:94 const
  # 4:94 yield
  mov rax, 5
  mov qword ptr [rbp - 16], rax
  jmp .L1005
.L1005:
  # 4:27 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.unsigned:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 5:30 match
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  jb .L1011
  cmp rax, 7
  jb .L1007
.L1011:
  movabs rcx, 4294967295
  cmp rax, rcx
  je .L1008
  cmp rax, 7
  jb .L1012
  movabs rcx, 2147483648
  cmp rax, rcx
  jb .L1009
.L1012:
  movabs rcx, 2147483648
  cmp rax, rcx
  jb .L1013
  movabs rcx, 4294967295
  cmp rax, rcx
  jb .L1009
.L1013:
  int3
.L1007:
  # 5:48 const
  # 5:48 yield
  lea rax, [rip + str.0]
  mov qword ptr [rbp - 16], rax
  jmp .L1010
.L1008:
  # 5:69 const
  # 5:69 yield
  lea rax, [rip + str.1]
  mov qword ptr [rbp - 16], rax
  jmp .L1010
.L1009:
  # 5:119 const
  # 5:119 yield
  lea rax, [rip + str.2]
  mov qword ptr [rbp - 16], rax
  jmp .L1010
.L1010:
  # 5:30 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.wide:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 6:27 match
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 9223372036854775808
  cmp rax, rcx
  jb .L1014
  movabs rcx, 9223372036854775808
  cmp rax, rcx
  jae .L1015
  int3
.L1014:
  # 6:62 const
  # 6:62 yield
  mov rax, 0
  mov qword ptr [rbp - 16], rax
  jmp .L1016
.L1015:
  # 6:94 const
  # 6:94 yield
  mov rax, 1
  mov qword ptr [rbp - 16], rax
  jmp .L1016
.L1016:
  # 6:27 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.choice:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 7:22 match
  mov rax, qword ptr [rbp + 16]
  cmp rax, 1
  je .L1017
  cmp rax, 0
  je .L1018
  int3
.L1017:
  # 7:48 const
  # 7:42 print
  mov dword ptr [rbp - 4], 1
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  # 7:40 yield
  jmp .L1019
.L1018:
  # 7:67 yield
  jmp .L1019
.L1019:
  # 7:22 return
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.leaves:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 8:29 match
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  je .L1020
  jmp .L1021
  int3
.L1020:
  # 8:57 const
  # 8:50 return
  mov rax, 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1021:
  # 8:76 const
  # 8:69 return
  mov rax, 2
  lea rsp, [rbp]
  pop rbp
  ret
.L1022:
  # 8:29 unreachable
  int3
end.5:
.p2align 4, 0xcc
fn.nothing:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 9:22 match
  jmp .L1023
  int3
.L1023:
  # 9:39 print
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1025
  sub dword ptr [rax], 1   # count
  jne .L1025
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1025:
  # 9:37 yield
  jmp .L1024
.L1024:
  # 9:22 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 12:18 const
  # 12:11 call
  mov dword ptr [rbp - 4], 3
  mov qword ptr [rsp], 1
  call fn.signed
  mov qword ptr [rbp - 16], rax
  # 12:31 const
  # 12:22 call
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp], 1
  call fn.unsigned
  mov qword ptr [rbp - 24], rax
  # 12:40 const
  # 12:35 call
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp], 1
  call fn.wide
  mov qword ptr [rbp - 32], rax
  # 12:51 const
  # 12:44 call
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp], 1
  call fn.leaves
  mov qword ptr [rbp - 40], rax
  # 12:5 print
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1026
  sub dword ptr [rax], 1   # count
  jne .L1026
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1026:
  # 13:12 const
  # 13:5 call
  mov dword ptr [rbp - 4], 8
  mov qword ptr [rsp], 1
  call fn.choice
  # 14:13 const
  # 14:5 call
  mov dword ptr [rbp - 4], 9
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  call fn.nothing
  # 11:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:

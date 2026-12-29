.p2align 4, 0xcc
fn.plain:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 4:35 range
  # 4:26 for
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  jge .L1002
.L1000:
  mov qword ptr [rbp - 16], rax
  # 4:42 print
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 4:40 yield
  jmp .L1001
.L1001:
  mov rax, qword ptr [rbp - 16]
  add rax, 1
  cmp rax, qword ptr [rbp + 24]
  jl .L1000
.L1002:
  # 4:24 return
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.unsigned:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 5:32 range
  # 5:23 for
  mov rax, 0
  cmp rax, qword ptr [rbp + 16]
  jae .L1005
.L1003:
  mov qword ptr [rbp - 16], rax
  # 5:38 print
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 5:36 yield
  jmp .L1004
.L1004:
  mov rax, qword ptr [rbp - 16]
  add rax, 1
  cmp rax, qword ptr [rbp + 16]
  jb .L1003
.L1005:
  # 5:21 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.wider:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 6:35 range
  # 6:41 for
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  jge .L1008
.L1006:
  mov qword ptr [rbp - 16], rax
  # 6:54 print
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 6:52 yield
  jmp .L1007
.L1007:
  mov rax, qword ptr [rbp - 16]
  add rax, 1
  cmp rax, qword ptr [rbp + 24]
  jl .L1006
.L1008:
  # 6:25 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.large:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 7:29 const
  # 7:29 range
  # 7:20 for
  movabs rax, 9223372036854775808
  cmp rax, qword ptr [rbp + 16]
  jae .L1011
.L1009:
  mov qword ptr [rbp - 16], rax
  # 7:54 print
  mov dword ptr [rbp - 4], 4
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 7:52 yield
  jmp .L1010
.L1010:
  mov rax, qword ptr [rbp - 16]
  add rax, 1
  cmp rax, qword ptr [rbp + 16]
  jb .L1009
.L1011:
  # 7:18 return
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.first:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 8:36 range
  # 8:42 for
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  js .L1014
  cmp rax, rcx
  jae .L1014
.L1015:
  test rax, rax
  js .L1017
  mov rax, qword ptr [rbp + 24]
  sub rax, 1
.L1016:
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
.L1012:
  mov qword ptr [rbp - 16], rax
  # 8:55 print
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 8:53 yield
  jmp .L1013
.L1013:
  mov rax, qword ptr [rbp - 16]
  cmp rax, qword ptr [rbp - 24]
  je .L1014
  add rax, 1
  jmp .L1012
.L1014:
  # 8:26 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1017:
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.range_first_u64
  int3
end.5:
.p2align 4, 0xcc
fn.last:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 9:34 range
  # 9:40 for
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rax, rax
  js .L1021
  cmp rax, rcx
  jae .L1020
.L1021:
  mov rax, qword ptr [rbp + 24]
  sub rax, 1
  jb .L1022
  test rax, rax
  js .L1023
.L1022:
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
.L1018:
  mov qword ptr [rbp - 16], rax
  # 9:53 print
  mov dword ptr [rbp - 4], 8
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 9:51 yield
  jmp .L1019
.L1019:
  mov rax, qword ptr [rbp - 16]
  cmp rax, qword ptr [rbp - 24]
  je .L1020
  add rax, 1
  jmp .L1018
.L1020:
  # 9:24 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1023:
  mov dword ptr [rbp - 4], 7
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.range_last_u64
  int3
end.6:
.p2align 4, 0xcc
fn.both:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 10:35 range
  # 10:41 for
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  cmp rax, rcx
  jae .L1026
.L1027:
  test rax, rax
  js .L1029
  mov rax, qword ptr [rbp + 24]
  sub rax, 1
  test rax, rax
  js .L1030
.L1028:
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
.L1024:
  mov qword ptr [rbp - 16], rax
  # 10:54 print
  mov dword ptr [rbp - 4], 10
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 10:52 yield
  jmp .L1025
.L1025:
  mov rax, qword ptr [rbp - 16]
  cmp rax, qword ptr [rbp - 24]
  je .L1026
  add rax, 1
  jmp .L1024
.L1026:
  # 10:25 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1029:
  mov dword ptr [rbp - 4], 9
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.range_first_u64
  int3
.L1030:
  mov dword ptr [rbp - 4], 9
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.range_last_u64
  int3
end.7:
.p2align 4, 0xcc
fn.open:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 11:28 range
  # 11:19 for
  jmp .L1031
  # 11:52 const
  # 11:46 print
  mov dword ptr [rbp - 4], 12
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  # 11:17 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1031:
  mov dword ptr [rbp - 4], 11
  call rt.fail.range_open
  int3
end.8:
.p2align 4, 0xcc
fn.shown:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 12:33 range
  # 12:39 range
  # 12:48 range
  # 12:60 const
  # 12:60 range
  # 12:27 print
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.print.text
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, -3
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  # 12:25 return
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 15:11 const
  # 15:14 const
  # 15:5 call
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.plain
  # 16:14 const
  # 16:5 call
  mov dword ptr [rbp - 4], 15
  mov qword ptr [rsp], 2
  call fn.unsigned
  # 17:11 const
  # 17:14 const
  # 17:5 call
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.wider
  # 18:11 const
  # 18:5 call
  mov dword ptr [rbp - 4], 17
  movabs rax, 9223372036854775810
  mov qword ptr [rsp], rax
  call fn.large
  # 19:11 const
  # 19:14 const
  # 19:5 call
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.first
  # 20:10 const
  # 20:13 const
  # 20:5 call
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.last
  # 21:10 const
  # 21:13 const
  # 21:5 call
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.both
  # 22:11 const
  # 22:14 const
  # 22:5 call
  mov dword ptr [rbp - 4], 21
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 3
  call fn.shown
  # 23:10 const
  # 23:5 call
  mov dword ptr [rbp - 4], 22
  mov qword ptr [rsp], 1
  call fn.open
  # 14:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.10:

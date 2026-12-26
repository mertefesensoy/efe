.p2align 4, 0xcc
rt.fail.internal:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 1:29 return
  lea rsp, [rbp]
  pop rbp
  ret
end.0:
.p2align 4, 0xcc
rt.digits:
  push rbp
  mov rbp, rsp
  sub rsp, 176
  mov dword ptr [rbp - 4], 0
  # 8:22 const
  # 8:5 local.set
  mov rax, 1
  mov qword ptr [rbp - 16], rax
  # 9:24 const
  # 9:20 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, 10
  test rcx, rcx
  je .L1000
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 32], rax
  # 9:5 local.set
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 24], rax
  # 10:5 while
.L1001:
  # 10:11 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 40], rax
  # 10:18 const
  # 10:11 gt
  mov rax, qword ptr [rbp - 40]
  cmp rax, 0
  seta al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 10:11 if
  mov rax, qword ptr [rbp - 48]
  test rax, rax
  je .L1003
  # 10:23 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 64], rax
  # 10:27 const
  # 10:23 lt
  mov rax, qword ptr [rbp - 64]
  cmp rax, 20
  setb al
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 10:23 yield
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rbp - 56], rax
  jmp .L1004
.L1003:
  # 10:11 const
  # 10:11 yield
  mov rax, 0
  mov qword ptr [rbp - 56], rax
  jmp .L1004
.L1004:
  # 10:11 condition
  mov rax, qword ptr [rbp - 56]
  test rax, rax
  je .L1002
  # 11:12 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 80], rax
  # 11:17 const
  # 11:12 eq
  mov rax, qword ptr [rbp - 80]
  cmp rax, 7
  sete al
  movzx eax, al
  mov qword ptr [rbp - 88], rax
  # 11:9 if
  mov rax, qword ptr [rbp - 88]
  test rax, rax
  je .L1005
  # 12:24 call
  lea rax, [rip + rt.raw.state]
  mov qword ptr [rbp - 96], rax
  # 12:38 const
  # 12:24 add
  mov rax, qword ptr [rbp - 96]
  add rax, 8
  jb .L1007
  mov qword ptr [rbp - 104], rax
  # 12:41 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 112], rax
  # 12:48 const
  # 12:41 rem
  mov rax, qword ptr [rbp - 112]
  mov rcx, 10
  test rcx, rcx
  je .L1008
  xor edx, edx
  div rcx
  mov rax, rdx
  mov qword ptr [rbp - 120], rax
  # 12:13 call
  mov rax, qword ptr [rbp - 104]
  mov rcx, qword ptr [rbp - 120]
  mov byte ptr [rax], cl   # plain
  # 11:19 yield
  jmp .L1006
.L1005:
  # 11:9 yield
  jmp .L1006
.L1006:
  # 14:13 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 128], rax
  # 14:17 const
  # 14:13 add
  mov rax, qword ptr [rbp - 128]
  add rax, 1
  jb .L1009
  mov qword ptr [rbp - 136], rax
  # 14:9 local.set
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rbp - 16], rax
  # 15:16 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 144], rax
  # 15:23 const
  # 15:16 div
  mov rax, qword ptr [rbp - 144]
  mov rcx, 10
  test rcx, rcx
  je .L1010
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 152], rax
  # 15:9 local.set
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rbp - 24], rax
  # 10:30 yield
  jmp .L1001
.L1002:
  # 17:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 160], rax
  # 17:5 return
  mov rax, qword ptr [rbp - 160]
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov qword ptr [rsp], 1
  call rt.fail.internal
  int3
.L1007:
  mov qword ptr [rsp], 2
  call rt.fail.internal
  int3
.L1008:
  mov qword ptr [rsp], 3
  call rt.fail.internal
  int3
.L1009:
  mov qword ptr [rsp], 4
  call rt.fail.internal
  int3
.L1010:
  mov qword ptr [rsp], 5
  call rt.fail.internal
  int3
end.1:
.p2align 4, 0xcc
rt.sign:
  push rbp
  mov rbp, rsp
  sub rsp, 128
  mov dword ptr [rbp - 4], 0
  # 22:13 const
  # 22:8 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 22:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1011
  # 23:16 const
  # 23:9 return
  mov rax, 0
  lea rsp, [rbp]
  pop rbp
  ret
.L1011:
  # 22:5 yield
  jmp .L1012
.L1012:
  # 25:23 const
  # 25:19 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  setl al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 25:16 if
  mov rax, qword ptr [rbp - 24]
  test rax, rax
  je .L1013
  # 25:31 const
  # 25:31 sub
  mov rax, -1
  sub rax, qword ptr [rbp + 16]
  jo .L1015
  mov qword ptr [rbp - 40], rax
  # 25:27 convert
  mov rax, qword ptr [rbp - 40]
  test rax, rax
  js .L1016
  mov qword ptr [rbp - 48], rax
  # 25:41 const
  # 25:27 add
  mov rax, qword ptr [rbp - 48]
  add rax, 1
  jb .L1017
  mov qword ptr [rbp - 56], rax
  # 25:25 yield
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rbp - 32], rax
  jmp .L1014
.L1013:
  # 25:52 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1018
  mov qword ptr [rbp - 64], rax
  # 25:50 yield
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rbp - 32], rax
  jmp .L1014
.L1014:
  # 26:8 not
  mov rax, qword ptr [rbp + 24]
  xor rax, 1
  mov qword ptr [rbp - 72], rax
  # 26:5 if
  mov rax, qword ptr [rbp - 72]
  test rax, rax
  je .L1019
  # 27:27 const
  # 27:20 sub
  mov rax, qword ptr [rbp - 32]
  sub rax, 1
  jb .L1021
  mov qword ptr [rbp - 88], rax
  # 27:16 convert
  mov rax, qword ptr [rbp - 88]
  test rax, rax
  js .L1022
  mov qword ptr [rbp - 96], rax
  # 27:9 return
  mov rax, qword ptr [rbp - 96]
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  # 29:27 const
  # 29:20 mul
  mov rax, qword ptr [rbp - 32]
  movabs rcx, 18446744073709551615
  mul rcx
  jo .L1023
  mov qword ptr [rbp - 104], rax
  # 29:16 convert
  mov rax, qword ptr [rbp - 104]
  test rax, rax
  js .L1024
  mov qword ptr [rbp - 112], rax
  # 29:9 return
  mov rax, qword ptr [rbp - 112]
  lea rsp, [rbp]
  pop rbp
  ret
.L1020:
  # 26:5 unreachable
  int3
.L1015:
  mov qword ptr [rsp], 6
  call rt.fail.internal
  int3
.L1016:
  mov qword ptr [rsp], 7
  call rt.fail.internal
  int3
.L1017:
  mov qword ptr [rsp], 8
  call rt.fail.internal
  int3
.L1018:
  mov qword ptr [rsp], 9
  call rt.fail.internal
  int3
.L1021:
  mov qword ptr [rsp], 10
  call rt.fail.internal
  int3
.L1022:
  mov qword ptr [rsp], 11
  call rt.fail.internal
  int3
.L1023:
  mov qword ptr [rsp], 12
  call rt.fail.internal
  int3
.L1024:
  mov qword ptr [rsp], 13
  call rt.fail.internal
  int3
end.2:
.p2align 4, 0xcc
rt.main:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 34:26 const
  # 34:17 call
  lea rax, [rip + str.1]
  mov qword ptr [rbp - 16], rax
  # 34:54 call
  mov rax, rbp
  mov qword ptr [rbp - 24], rax
  # 34:44 call
  mov rax, qword ptr [rbp - 24]
  movzx eax, byte ptr [rax]   # plain
  mov qword ptr [rbp - 32], rax
  # 34:37 call
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.digits
  mov qword ptr [rbp - 40], rax
  # 34:5 call
  mov rax, qword ptr [rbp - 16]
  mov rcx, qword ptr [rbp - 40]
  mov qword ptr [rax], rcx   # plain
  # 35:28 const
  # 35:32 const
  # 35:23 call
  mov qword ptr [rsp], -5
  mov qword ptr [rsp + 8], 1
  call rt.sign
  mov qword ptr [rbp - 48], rax
  # 35:19 convert
  mov rax, qword ptr [rbp - 48]
  test rax, rax
  js .L1025
  mov qword ptr [rbp - 56], rax
  # 35:5 call
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.fail.internal
  # 33:11 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1025:
  mov qword ptr [rsp], 14
  call rt.fail.internal
  int3
end.3:

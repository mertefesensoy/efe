.p2align 4, 0xcc
fn.flow.both:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 5:12 const
  # 5:8 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 1
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 5:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1000
  # 5:23 const
  # 5:16 return
  mov rax, 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  # 5:42 const
  # 5:35 return
  mov rax, 2
  lea rsp, [rbp]
  pop rbp
  ret
.L1001:
  # 5:5 unreachable
  int3
end.1:
.p2align 4, 0xcc
fn.flow.one:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 10:20 const
  # 10:16 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 1
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 10:13 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1002
  # 10:31 const
  # 10:24 return
  mov rax, 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  # 10:43 const
  # 10:41 yield
  mov rax, 7
  mov qword ptr [rbp - 24], rax
  jmp .L1003
.L1003:
  # 11:9 const
  # 11:5 add
  mov rax, qword ptr [rbp - 24]
  add rax, 1
  jo .L1004
  mov qword ptr [rbp - 32], rax
  # 11:5 return
  mov rax, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
.L1004:
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.add_i64
  int3
end.2:
.p2align 4, 0xcc
fn.flow.inside:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 16:12 const
  # 16:8 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 1
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 16:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1005
  # 17:16 const
  # 17:12 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 2
  setg al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 17:9 if
  mov rax, qword ptr [rbp - 32]
  test rax, rax
  je .L1007
  # 17:27 const
  # 17:20 return
  mov rax, 5
  lea rsp, [rbp]
  pop rbp
  ret
.L1007:
  # 17:46 const
  # 17:39 return
  mov rax, 6
  lea rsp, [rbp]
  pop rbp
  ret
.L1008:
  # 17:9 unreachable
  int3
.L1005:
  # 19:9 const
  # 18:12 yield
  mov rax, 3
  mov qword ptr [rbp - 24], rax
  jmp .L1006
.L1006:
  # 16:5 return
  mov rax, qword ptr [rbp - 24]
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.flow.at_the_end:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 25:5 local.set
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 26:5 while
.L1009:
  # 26:11 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 24], rax
  # 26:15 const
  # 26:11 gt
  mov rax, qword ptr [rbp - 24]
  cmp rax, 0
  setg al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 26:11 condition
  mov rax, qword ptr [rbp - 32]
  test rax, rax
  je .L1010
  # 27:13 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 40], rax
  # 27:17 const
  # 27:13 sub
  mov rax, qword ptr [rbp - 40]
  sub rax, 1
  jo .L1011
  mov qword ptr [rbp - 48], rax
  # 27:9 local.set
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rbp - 16], rax
  # 28:12 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 56], rax
  # 28:17 const
  # 28:12 eq
  mov rax, qword ptr [rbp - 56]
  cmp rax, 3
  sete al
  movzx eax, al
  mov qword ptr [rbp - 64], rax
  # 28:9 if
  mov rax, qword ptr [rbp - 64]
  test rax, rax
  je .L1012
  # 28:28 const
  # 28:21 return
  mov rax, 33
  lea rsp, [rbp]
  pop rbp
  ret
.L1012:
  # 28:48 const
  # 28:41 return
  mov rax, 44
  lea rsp, [rbp]
  pop rbp
  ret
.L1013:
  # 28:9 unreachable
  int3
.L1010:
  # 30:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 72], rax
  # 30:5 return
  mov rax, qword ptr [rbp - 72]
  lea rsp, [rbp]
  pop rbp
  ret
.L1011:
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.sub_i64
  int3
end.4:
.p2align 4, 0xcc
fn.flow.in_a_condition:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 35:5 while
.L1014:
  # 35:18 const
  # 35:14 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 35:11 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1016
  # 35:29 const
  # 35:22 return
  mov rax, 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1016:
  # 35:48 const
  # 35:41 return
  mov rax, 2
  lea rsp, [rbp]
  pop rbp
  ret
.L1017:
  # 35:11 unreachable
  int3
  # 36:15 const
  # 36:9 print
  mov dword ptr [rbp - 4], 3
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  # 35:53 yield
  jmp .L1014
.L1015:
  # 38:5 const
  # 38:5 return
  mov rax, 5
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.flow.behind:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 43:12 const
  # 43:8 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 1
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 43:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1018
  # 43:23 const
  # 43:16 return
  mov rax, 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1018:
  # 43:42 const
  # 43:35 return
  mov rax, 2
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  # 43:5 unreachable
  int3
end.6:
.p2align 4, 0xcc
fn.flow.loops:
  push rbp
  mov rbp, rsp
  sub rsp, 208
  mov dword ptr [rbp - 4], 0
  # 50:24 const
  # 50:5 local.set
  mov rax, 0
  mov qword ptr [rbp - 16], rax
  # 51:22 const
  # 51:5 local.set
  mov rax, 0
  mov qword ptr [rbp - 24], rax
  # 52:5 while
.L1020:
  # 52:11 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 40], rax
  # 52:11 lt
  mov rax, qword ptr [rbp - 40]
  cmp rax, qword ptr [rbp + 16]
  setb al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 52:11 if
  mov rax, qword ptr [rbp - 48]
  test rax, rax
  je .L1022
  # 52:20 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 64], rax
  # 52:26 const
  # 52:20 lt
  mov rax, qword ptr [rbp - 64]
  cmp rax, 1000
  setb al
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 52:20 yield
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rbp - 56], rax
  jmp .L1023
.L1022:
  # 52:11 const
  # 52:11 yield
  mov rax, 0
  mov qword ptr [rbp - 56], rax
  jmp .L1023
.L1023:
  # 52:11 condition
  mov rax, qword ptr [rbp - 56]
  test rax, rax
  je .L1021
  # 53:25 const
  # 53:9 local.set
  mov rax, 0
  mov qword ptr [rbp - 32], rax
  # 54:9 while
.L1024:
  # 54:15 local.get
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 80], rax
  # 54:19 const
  # 54:15 lt
  mov rax, qword ptr [rbp - 80]
  cmp rax, 3
  setb al
  movzx eax, al
  mov qword ptr [rbp - 88], rax
  # 54:15 condition
  mov rax, qword ptr [rbp - 88]
  test rax, rax
  je .L1025
  # 55:19 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 96], rax
  # 55:25 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 104], rax
  # 55:33 local.get
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 112], rax
  # 55:29 convert
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rbp - 120], rax
  # 55:25 mul
  mov rax, qword ptr [rbp - 104]
  mov rcx, qword ptr [rbp - 120]
  mul rcx
  jo .L1026
  mov qword ptr [rbp - 128], rax
  # 55:19 add
  mov rax, qword ptr [rbp - 96]
  add rax, qword ptr [rbp - 128]
  jb .L1027
  mov qword ptr [rbp - 136], rax
  # 55:13 local.set
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rbp - 16], rax
  # 56:17 local.get
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 144], rax
  # 56:21 const
  # 56:17 add
  mov rax, qword ptr [rbp - 144]
  add rax, 1
  cmp rax, 255
  ja .L1028
  mov qword ptr [rbp - 152], rax
  # 56:13 local.set
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rbp - 32], rax
  # 54:21 yield
  jmp .L1024
.L1025:
  # 58:13 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 160], rax
  # 58:17 const
  # 58:13 add
  mov rax, qword ptr [rbp - 160]
  add rax, 1
  jb .L1029
  mov qword ptr [rbp - 168], rax
  # 58:9 local.set
  mov rax, qword ptr [rbp - 168]
  mov qword ptr [rbp - 24], rax
  # 52:31 yield
  jmp .L1020
.L1021:
  # 60:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 176], rax
  # 60:5 return
  mov rax, qword ptr [rbp - 176]
  lea rsp, [rbp]
  pop rbp
  ret
.L1026:
  mov dword ptr [rbp - 4], 4
  mov rax, qword ptr [rbp - 104]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp + 8], rax
  call rt.fail.mul_u64
  int3
.L1027:
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_u64
  int3
.L1028:
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
.L1029:
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp - 160]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.add_u64
  int3
end.7:
.p2align 4, 0xcc
fn.flow.text:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 65:17 if
  mov rax, qword ptr [rbp + 24]
  test rax, rax
  je .L1030
  # 65:27 const
  # 65:25 yield
  lea rax, [rip + str.3]
  mov qword ptr [rbp - 24], rax
  jmp .L1031
.L1030:
  # 65:50 yield
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1032
  add dword ptr [rax], 1   # count
.L1032:
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 24], rax
  jmp .L1031
.L1031:
  # 65:5 local.set
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 16], rax
  # 66:20 not
  mov rax, qword ptr [rbp + 24]
  xor rax, 1
  mov qword ptr [rbp - 32], rax
  # 66:8 call
  mov dword ptr [rbp - 4], 8
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call fn.flow.t_is_wanted
  mov qword ptr [rbp - 40], rax
  # 66:5 if
  mov rax, qword ptr [rbp - 40]
  test rax, rax
  je .L1033
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1035
  sub dword ptr [rax], 1   # count
  jne .L1035
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1035:
  # 67:9 local.set
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 66:27 yield
  jmp .L1034
.L1033:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1036
  sub dword ptr [rax], 1   # count
  jne .L1036
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1036:
  # 66:5 yield
  jmp .L1034
.L1034:
  # 69:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 48], rax
  # 69:5 return
  mov rax, qword ptr [rbp - 48]
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.flow.t_is_wanted:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 73:5 if
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  je .L1037
  # 73:10 const
  # 73:10 yield
  mov rax, 1
  mov qword ptr [rbp - 16], rax
  jmp .L1038
.L1037:
  # 73:5 const
  # 73:5 yield
  mov rax, 0
  mov qword ptr [rbp - 16], rax
  jmp .L1038
.L1038:
  # 73:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1039
  # 73:5 const
  # 73:5 yield
  mov rax, 1
  mov qword ptr [rbp - 24], rax
  jmp .L1040
.L1039:
  # 73:18 const
  # 73:18 yield
  mov rax, 0
  mov qword ptr [rbp - 24], rax
  jmp .L1040
.L1040:
  # 73:5 return
  mov rax, qword ptr [rbp - 24]
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.flow.variables:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 78:5 local.set
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 79:5 local.set
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 24], rax
  # 80:9 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 32], rax
  # 80:13 const
  # 80:9 add
  mov rax, qword ptr [rbp - 32]
  add rax, 1
  cmp rax, 255
  ja .L1041
  mov qword ptr [rbp - 40], rax
  # 80:5 local.set
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rbp - 16], rax
  # 81:10 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 48], rax
  # 81:9 not
  mov rax, qword ptr [rbp - 48]
  xor rax, 1
  mov qword ptr [rbp - 56], rax
  # 81:5 local.set
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rbp - 24], rax
  # 82:8 local.get
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 64], rax
  # 82:5 if
  mov rax, qword ptr [rbp - 64]
  test rax, rax
  je .L1042
  # 82:12 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 80], rax
  # 82:10 yield
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rbp - 72], rax
  jmp .L1043
.L1042:
  # 82:21 yield
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 72], rax
  jmp .L1043
.L1043:
  # 82:5 return
  mov rax, qword ptr [rbp - 72]
  lea rsp, [rbp]
  pop rbp
  ret
.L1041:
  mov dword ptr [rbp - 4], 9
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.10:
.p2align 4, 0xcc
fn.flow.nothing:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 85:14 return
  lea rsp, [rbp]
  pop rbp
  ret
end.11:
.p2align 4, 0xcc
fn.flow.show:
  push rbp
  mov rbp, rsp
  sub rsp, 208
  mov dword ptr [rbp - 4], 0
  # 88:16 const
  # 88:11 call
  mov dword ptr [rbp - 4], 10
  mov qword ptr [rsp], 1
  call fn.flow.both
  mov qword ptr [rbp - 16], rax
  # 88:25 const
  # 88:20 call
  mov dword ptr [rbp - 4], 11
  mov qword ptr [rsp], 2
  call fn.flow.both
  mov qword ptr [rbp - 24], rax
  # 88:33 const
  # 88:29 call
  mov dword ptr [rbp - 4], 12
  mov qword ptr [rsp], 1
  call fn.flow.one
  mov qword ptr [rbp - 32], rax
  # 88:41 const
  # 88:37 call
  mov dword ptr [rbp - 4], 13
  mov qword ptr [rsp], 2
  call fn.flow.one
  mov qword ptr [rbp - 40], rax
  # 88:52 const
  # 88:45 call
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp], 1
  call fn.flow.inside
  mov qword ptr [rbp - 48], rax
  # 88:63 const
  # 88:56 call
  mov dword ptr [rbp - 4], 15
  mov qword ptr [rsp], 2
  call fn.flow.inside
  mov qword ptr [rbp - 56], rax
  # 88:74 const
  # 88:67 call
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp], 3
  call fn.flow.inside
  mov qword ptr [rbp - 64], rax
  # 88:5 print
  mov dword ptr [rbp - 4], 17
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 89:22 const
  # 89:11 call
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp], 0
  call fn.flow.at_the_end
  mov qword ptr [rbp - 72], rax
  # 89:37 const
  # 89:26 call
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp], 3
  call fn.flow.at_the_end
  mov qword ptr [rbp - 80], rax
  # 89:52 const
  # 89:41 call
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp], 4
  call fn.flow.at_the_end
  mov qword ptr [rbp - 88], rax
  # 89:71 const
  # 89:56 call
  mov dword ptr [rbp - 4], 21
  mov qword ptr [rsp], 0
  call fn.flow.in_a_condition
  mov qword ptr [rbp - 96], rax
  # 89:90 const
  # 89:75 call
  mov dword ptr [rbp - 4], 22
  mov qword ptr [rsp], 1
  call fn.flow.in_a_condition
  mov qword ptr [rbp - 104], rax
  # 89:101 const
  # 89:94 call
  mov dword ptr [rbp - 4], 23
  mov qword ptr [rsp], 1
  call fn.flow.behind
  mov qword ptr [rbp - 112], rax
  # 89:112 const
  # 89:105 call
  mov dword ptr [rbp - 4], 24
  mov qword ptr [rsp], 2
  call fn.flow.behind
  mov qword ptr [rbp - 120], rax
  # 89:5 print
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 104]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 90:17 const
  # 90:11 call
  mov dword ptr [rbp - 4], 26
  mov qword ptr [rsp], 0
  call fn.flow.loops
  mov qword ptr [rbp - 128], rax
  # 90:27 const
  # 90:21 call
  mov dword ptr [rbp - 4], 27
  mov qword ptr [rsp], 5
  call fn.flow.loops
  mov qword ptr [rbp - 136], rax
  # 90:37 const
  # 90:31 call
  mov dword ptr [rbp - 4], 28
  mov qword ptr [rsp], 1000
  call fn.flow.loops
  mov qword ptr [rbp - 144], rax
  # 90:5 print
  mov dword ptr [rbp - 4], 29
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 144]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 91:16 const
  # 91:25 const
  # 91:11 call
  mov dword ptr [rbp - 4], 30
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call fn.flow.text
  mov qword ptr [rbp - 152], rax
  # 91:37 const
  # 91:46 const
  # 91:32 call
  mov dword ptr [rbp - 4], 31
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 0
  call fn.flow.text
  mov qword ptr [rbp - 160], rax
  # 91:59 const
  # 91:63 const
  # 91:54 call
  mov dword ptr [rbp - 4], 32
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 0
  call fn.flow.text
  mov qword ptr [rbp - 168], rax
  # 91:5 print
  mov dword ptr [rbp - 4], 33
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 160]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 168]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 152]
  cmp dword ptr [rax], 0   # count
  jle .L1044
  sub dword ptr [rax], 1   # count
  jne .L1044
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1044:
  mov rax, qword ptr [rbp - 160]
  cmp dword ptr [rax], 0   # count
  jle .L1045
  sub dword ptr [rax], 1   # count
  jne .L1045
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1045:
  mov rax, qword ptr [rbp - 168]
  cmp dword ptr [rax], 0   # count
  jle .L1046
  sub dword ptr [rax], 1   # count
  jne .L1046
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1046:
  # 92:21 const
  # 92:24 const
  # 92:11 call
  mov dword ptr [rbp - 4], 34
  mov qword ptr [rsp], 7
  mov qword ptr [rsp + 8], 1
  call fn.flow.variables
  mov qword ptr [rbp - 176], rax
  # 92:41 const
  # 92:44 const
  # 92:31 call
  mov dword ptr [rbp - 4], 35
  mov qword ptr [rsp], 7
  mov qword ptr [rsp + 8], 0
  call fn.flow.variables
  mov qword ptr [rbp - 184], rax
  # 92:5 print
  mov dword ptr [rbp - 4], 36
  mov rax, qword ptr [rbp - 176]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 184]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 93:13 call
  mov dword ptr [rbp - 4], 37
  call fn.flow.nothing
  # 94:5 print
  mov dword ptr [rbp - 4], 38
  call rt.print.line
  # 95:25 const
  # 95:35 const
  # 95:50 const
  # 95:71 const
  # 95:45 call
  mov dword ptr [rbp - 4], 39
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 0
  call fn.flow.text
  mov qword ptr [rbp - 192], rax
  # 95:5 print
  mov dword ptr [rbp - 4], 40
  lea rax, [rip + str.7]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.8]
  mov qword ptr [rsp], rax
  call rt.print.text
  lea rax, [rip + str.7]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.9]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov qword ptr [rsp], 1
  call rt.print.boolean
  call rt.print.space
  lea rax, [rip + str.10]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov qword ptr [rsp], 0
  call rt.print.boolean
  call rt.print.space
  lea rax, [rip + str.11]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp - 192]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 192]
  cmp dword ptr [rax], 0   # count
  jle .L1047
  sub dword ptr [rax], 1   # count
  jne .L1047
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1047:
  # 87:15 return
  lea rsp, [rbp]
  pop rbp
  ret
end.12:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 2:13 call
  mov dword ptr [rbp - 4], 41
  call fn.flow.show
  # 2:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.13:

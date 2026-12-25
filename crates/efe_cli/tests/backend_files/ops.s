.p2align 4, 0xcc
fn.add_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 4:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  jo .L1000
  mov qword ptr [rbp - 16], rax
  # 4:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
end.1:
.p2align 4, 0xcc
fn.sub_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 5:37 sub
  mov rax, qword ptr [rbp + 16]
  sub rax, qword ptr [rbp + 24]
  jo .L1001
  mov qword ptr [rbp - 16], rax
  # 5:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1001:
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.sub_i64
  int3
end.2:
.p2align 4, 0xcc
fn.mul_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 6:37 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  imul rax, rcx
  jo .L1002
  mov qword ptr [rbp - 16], rax
  # 6:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.mul_i64
  int3
end.3:
.p2align 4, 0xcc
fn.div_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 7:37 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1003
  cmp rcx, -1
  je .L1005
  cqo
  idiv rcx
  jmp .L1006
.L1005:
  neg rax
  jo .L1004
.L1006:
  mov qword ptr [rbp - 16], rax
  # 7:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1003:
  mov dword ptr [rbp - 4], 4
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
.L1004:
  mov dword ptr [rbp - 4], 4
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.fail.edge_i64
  int3
end.4:
.p2align 4, 0xcc
fn.rem_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 8:37 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1007
  cmp rcx, -1
  je .L1008
  cqo
  idiv rcx
  mov rax, rdx
  jmp .L1009
.L1008:
  mov rax, 0
.L1009:
  mov qword ptr [rbp - 16], rax
  # 8:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1007:
  mov dword ptr [rbp - 4], 5
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
end.5:
.p2align 4, 0xcc
fn.neg_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 9:29 neg
  mov rax, qword ptr [rbp + 16]
  neg rax
  jo .L1010
  mov qword ptr [rbp - 16], rax
  # 9:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1010:
  mov dword ptr [rbp - 4], 6
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.fail.edge_i64
  int3
end.6:
.p2align 4, 0xcc
fn.not_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 10:29 not
  mov rax, qword ptr [rbp + 16]
  not rax
  mov qword ptr [rbp - 16], rax
  # 10:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.compare_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 11:40 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 11:48 ne
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setne al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 11:56 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setl al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 11:63 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setg al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 11:70 le
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setle al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 11:78 ge
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setge al
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 11:34 print
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 11:32 return
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.i64_of_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 12:32 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 12:32 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.u64_of_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 13:32 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1011
  mov qword ptr [rbp - 16], rax
  # 13:32 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1011:
  mov dword ptr [rbp - 4], 8
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 10
  call rt.fail.convert_i64
  int3
end.10:
.p2align 4, 0xcc
fn.u8_of_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 14:30 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 255
  ja .L1012
  mov qword ptr [rbp - 16], rax
  # 14:30 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1012:
  mov dword ptr [rbp - 4], 9
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call rt.fail.convert_i64
  int3
end.11:
.p2align 4, 0xcc
fn.add_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 16:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  jb .L1013
  mov qword ptr [rbp - 16], rax
  # 16:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1013:
  mov dword ptr [rbp - 4], 10
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_u64
  int3
end.12:
.p2align 4, 0xcc
fn.sub_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 17:37 sub
  mov rax, qword ptr [rbp + 16]
  sub rax, qword ptr [rbp + 24]
  jb .L1014
  mov qword ptr [rbp - 16], rax
  # 17:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1014:
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.sub_u64
  int3
end.13:
.p2align 4, 0xcc
fn.mul_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 18:37 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  mul rcx
  jo .L1015
  mov qword ptr [rbp - 16], rax
  # 18:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1015:
  mov dword ptr [rbp - 4], 12
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.mul_u64
  int3
end.14:
.p2align 4, 0xcc
fn.div_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 19:37 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1016
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 16], rax
  # 19:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1016:
  mov dword ptr [rbp - 4], 13
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.15:
.p2align 4, 0xcc
fn.rem_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 20:37 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1017
  xor edx, edx
  div rcx
  mov rax, rdx
  mov qword ptr [rbp - 16], rax
  # 20:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1017:
  mov dword ptr [rbp - 4], 14
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.16:
.p2align 4, 0xcc
fn.neg_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 21:29 neg
  mov rax, qword ptr [rbp + 16]
  neg rax
  jb .L1018
  mov qword ptr [rbp - 16], rax
  # 21:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1018:
  mov dword ptr [rbp - 4], 15
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.fail.neg_u64
  int3
end.17:
.p2align 4, 0xcc
fn.not_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 22:29 not
  mov rax, qword ptr [rbp + 16]
  not rax
  mov qword ptr [rbp - 16], rax
  # 22:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.18:
.p2align 4, 0xcc
fn.compare_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 23:40 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 23:48 ne
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setne al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 23:56 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setb al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 23:63 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  seta al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 23:70 le
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setbe al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 23:78 ge
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setae al
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 23:34 print
  mov dword ptr [rbp - 4], 16
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 23:32 return
  lea rsp, [rbp]
  pop rbp
  ret
end.19:
.p2align 4, 0xcc
fn.i64_of_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 24:32 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1019
  mov qword ptr [rbp - 16], rax
  # 24:32 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  mov dword ptr [rbp - 4], 17
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.convert_u64
  int3
end.20:
.p2align 4, 0xcc
fn.u64_of_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 25:32 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 25:32 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.21:
.p2align 4, 0xcc
fn.u8_of_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 26:30 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 255
  ja .L1020
  mov qword ptr [rbp - 16], rax
  # 26:30 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1020:
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call rt.fail.convert_u64
  int3
end.22:
.p2align 4, 0xcc
fn.add_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 28:33 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  cmp rax, 255
  ja .L1021
  mov qword ptr [rbp - 16], rax
  # 28:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1021:
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.23:
.p2align 4, 0xcc
fn.sub_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 29:33 sub
  mov rax, qword ptr [rbp + 16]
  sub rax, qword ptr [rbp + 24]
  cmp rax, 255
  ja .L1022
  mov qword ptr [rbp - 16], rax
  # 29:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1022:
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.24:
.p2align 4, 0xcc
fn.mul_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 30:33 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  imul rax, rcx
  cmp rax, 255
  ja .L1023
  mov qword ptr [rbp - 16], rax
  # 30:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1023:
  mov dword ptr [rbp - 4], 21
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.25:
.p2align 4, 0xcc
fn.div_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 31:33 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1024
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 16], rax
  # 31:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1024:
  mov dword ptr [rbp - 4], 22
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.26:
.p2align 4, 0xcc
fn.rem_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 32:33 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1025
  xor edx, edx
  div rcx
  mov rax, rdx
  mov qword ptr [rbp - 16], rax
  # 32:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1025:
  mov dword ptr [rbp - 4], 23
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.27:
.p2align 4, 0xcc
fn.neg_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 33:26 neg
  mov rax, qword ptr [rbp + 16]
  neg rax
  cmp rax, 255
  ja .L1026
  mov qword ptr [rbp - 16], rax
  # 33:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1026:
  mov dword ptr [rbp - 4], 24
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.28:
.p2align 4, 0xcc
fn.not_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 34:26 not
  mov rax, qword ptr [rbp + 16]
  xor rax, 255
  mov qword ptr [rbp - 16], rax
  # 34:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.29:
.p2align 4, 0xcc
fn.compare_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 35:37 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 35:45 ne
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setne al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 35:53 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setb al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 35:60 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  seta al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 35:67 le
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setbe al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 35:75 ge
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setae al
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 35:31 print
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 35:29 return
  lea rsp, [rbp]
  pop rbp
  ret
end.30:
.p2align 4, 0xcc
fn.i64_of_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 36:30 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 36:30 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.31:
.p2align 4, 0xcc
fn.u64_of_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 37:30 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 37:30 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.32:
.p2align 4, 0xcc
fn.u8_of_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 38:28 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 38:28 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.33:
.p2align 4, 0xcc
fn.not_bool:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 40:32 not
  mov rax, qword ptr [rbp + 16]
  xor rax, 1
  mov qword ptr [rbp - 16], rax
  # 40:32 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.34:
.p2align 4, 0xcc
fn.compare_bool:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 41:43 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 41:51 ne
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setne al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 41:37 print
  mov dword ptr [rbp - 4], 26
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 41:35 return
  lea rsp, [rbp]
  pop rbp
  ret
end.35:
.p2align 4, 0xcc
fn.numbers_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 44:36 const
  # 44:32 add
  mov rax, qword ptr [rbp + 16]
  add rax, 2147483647
  jo .L1027
  mov qword ptr [rbp - 16], rax
  # 44:52 const
  # 44:48 add
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 2147483648
  add rax, rcx
  jo .L1028
  mov qword ptr [rbp - 24], rax
  # 44:68 const
  # 44:64 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, -2147483648
  imul rax, rcx
  jo .L1029
  mov qword ptr [rbp - 32], rax
  # 44:85 const
  # 44:81 mul
  mov rax, qword ptr [rbp + 16]
  movabs rcx, -2147483649
  imul rax, rcx
  jo .L1030
  mov qword ptr [rbp - 40], rax
  # 44:102 const
  # 44:98 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, 7
  test rcx, rcx
  je .L1031
  cmp rcx, -1
  je .L1033
  cqo
  idiv rcx
  jmp .L1034
.L1033:
  neg rax
  jo .L1032
.L1034:
  mov qword ptr [rbp - 48], rax
  # 44:109 const
  # 44:105 rem
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 5000000000
  test rcx, rcx
  je .L1035
  cmp rcx, -1
  je .L1036
  cqo
  idiv rcx
  mov rax, rdx
  jmp .L1037
.L1036:
  mov rax, 0
.L1037:
  mov qword ptr [rbp - 56], rax
  # 44:121 const
  # 44:121 sub
  mov rax, 5
  sub rax, qword ptr [rbp + 16]
  jo .L1038
  mov qword ptr [rbp - 64], rax
  # 44:132 const
  # 44:128 lt
  mov rax, qword ptr [rbp + 16]
  movabs rcx, -5000000000
  cmp rax, rcx
  setl al
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 44:26 print
  mov dword ptr [rbp - 4], 34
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
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 44:24 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1027:
  mov dword ptr [rbp - 4], 27
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2147483647
  call rt.fail.add_i64
  int3
.L1028:
  mov dword ptr [rbp - 4], 28
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  movabs rax, 2147483648
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
.L1029:
  mov dword ptr [rbp - 4], 29
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], -2147483648
  call rt.fail.mul_i64
  int3
.L1030:
  mov dword ptr [rbp - 4], 30
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  movabs rax, -2147483649
  mov qword ptr [rsp + 8], rax
  call rt.fail.mul_i64
  int3
.L1031:
  mov dword ptr [rbp - 4], 31
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
.L1032:
  mov dword ptr [rbp - 4], 31
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.fail.edge_i64
  int3
.L1035:
  mov dword ptr [rbp - 4], 32
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
.L1038:
  mov dword ptr [rbp - 4], 33
  mov qword ptr [rsp], 5
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.sub_i64
  int3
end.36:
.p2align 4, 0xcc
fn.numbers_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 45:36 const
  # 45:32 add
  mov rax, qword ptr [rbp + 16]
  add rax, 2147483647
  jb .L1039
  mov qword ptr [rbp - 16], rax
  # 45:52 const
  # 45:48 add
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 2147483648
  add rax, rcx
  jb .L1040
  mov qword ptr [rbp - 24], rax
  # 45:68 const
  # 45:64 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, 3
  mul rcx
  jo .L1041
  mov qword ptr [rbp - 32], rax
  # 45:75 const
  # 45:71 div
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 18446744073709551615
  test rcx, rcx
  je .L1042
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 40], rax
  # 45:101 const
  # 45:97 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, 7
  test rcx, rcx
  je .L1043
  xor edx, edx
  div rcx
  mov rax, rdx
  mov qword ptr [rbp - 48], rax
  # 45:104 const
  # 45:104 sub
  movabs rax, 18446744073709551615
  sub rax, qword ptr [rbp + 16]
  jb .L1044
  mov qword ptr [rbp - 56], rax
  # 45:134 const
  # 45:130 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 5
  setb al
  movzx eax, al
  mov qword ptr [rbp - 64], rax
  # 45:26 print
  mov dword ptr [rbp - 4], 41
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 45:24 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1039:
  mov dword ptr [rbp - 4], 35
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2147483647
  call rt.fail.add_u64
  int3
.L1040:
  mov dword ptr [rbp - 4], 36
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  movabs rax, 2147483648
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_u64
  int3
.L1041:
  mov dword ptr [rbp - 4], 37
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 3
  call rt.fail.mul_u64
  int3
.L1042:
  mov dword ptr [rbp - 4], 38
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
.L1043:
  mov dword ptr [rbp - 4], 39
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
.L1044:
  mov dword ptr [rbp - 4], 40
  movabs rax, 18446744073709551615
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.sub_u64
  int3
end.37:
.p2align 4, 0xcc
fn.numbers_u8:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 46:34 const
  # 46:30 add
  mov rax, qword ptr [rbp + 16]
  add rax, 5
  cmp rax, 255
  ja .L1045
  mov qword ptr [rbp - 16], rax
  # 46:41 const
  # 46:37 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, 3
  imul rax, rcx
  cmp rax, 255
  ja .L1046
  mov qword ptr [rbp - 24], rax
  # 46:48 const
  # 46:44 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, 7
  test rcx, rcx
  je .L1047
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 32], rax
  # 46:55 const
  # 46:51 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, 7
  test rcx, rcx
  je .L1048
  xor edx, edx
  div rcx
  mov rax, rdx
  mov qword ptr [rbp - 40], rax
  # 46:58 const
  # 46:58 sub
  mov rax, 255
  sub rax, qword ptr [rbp + 16]
  cmp rax, 255
  ja .L1049
  mov qword ptr [rbp - 48], rax
  # 46:71 const
  # 46:67 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 5
  setb al
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 46:24 print
  mov dword ptr [rbp - 4], 47
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 46:22 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1045:
  mov dword ptr [rbp - 4], 42
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
.L1046:
  mov dword ptr [rbp - 4], 43
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
.L1047:
  mov dword ptr [rbp - 4], 44
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
.L1048:
  mov dword ptr [rbp - 4], 45
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
.L1049:
  mov dword ptr [rbp - 4], 46
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
end.38:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 272
  mov dword ptr [rbp - 4], 0
  # 49:13 const
  # 49:16 const
  # 49:5 call
  mov dword ptr [rbp - 4], 48
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_i64
  mov qword ptr [rbp - 16], rax
  # 50:13 const
  # 50:16 const
  # 50:5 call
  mov dword ptr [rbp - 4], 49
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.sub_i64
  mov qword ptr [rbp - 24], rax
  # 51:13 const
  # 51:16 const
  # 51:5 call
  mov dword ptr [rbp - 4], 50
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.mul_i64
  mov qword ptr [rbp - 32], rax
  # 52:13 const
  # 52:16 const
  # 52:5 call
  mov dword ptr [rbp - 4], 51
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.div_i64
  mov qword ptr [rbp - 40], rax
  # 53:13 const
  # 53:16 const
  # 53:5 call
  mov dword ptr [rbp - 4], 52
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.rem_i64
  mov qword ptr [rbp - 48], rax
  # 54:13 const
  # 54:5 call
  mov dword ptr [rbp - 4], 53
  mov qword ptr [rsp], 0
  call fn.neg_i64
  mov qword ptr [rbp - 56], rax
  # 55:13 const
  # 55:5 call
  mov dword ptr [rbp - 4], 54
  mov qword ptr [rsp], 0
  call fn.not_i64
  mov qword ptr [rbp - 64], rax
  # 56:17 const
  # 56:20 const
  # 56:5 call
  mov dword ptr [rbp - 4], 55
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  call fn.compare_i64
  # 57:16 const
  # 57:5 call
  mov dword ptr [rbp - 4], 56
  mov qword ptr [rsp], 1
  call fn.i64_of_i64
  mov qword ptr [rbp - 72], rax
  # 58:16 const
  # 58:5 call
  mov dword ptr [rbp - 4], 57
  mov qword ptr [rsp], 1
  call fn.u64_of_i64
  mov qword ptr [rbp - 80], rax
  # 59:15 const
  # 59:5 call
  mov dword ptr [rbp - 4], 58
  mov qword ptr [rsp], 1
  call fn.u8_of_i64
  mov qword ptr [rbp - 88], rax
  # 60:13 const
  # 60:16 const
  # 60:5 call
  mov dword ptr [rbp - 4], 59
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_u64
  mov qword ptr [rbp - 96], rax
  # 61:13 const
  # 61:16 const
  # 61:5 call
  mov dword ptr [rbp - 4], 60
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.sub_u64
  mov qword ptr [rbp - 104], rax
  # 62:13 const
  # 62:16 const
  # 62:5 call
  mov dword ptr [rbp - 4], 61
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.mul_u64
  mov qword ptr [rbp - 112], rax
  # 63:13 const
  # 63:16 const
  # 63:5 call
  mov dword ptr [rbp - 4], 62
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.div_u64
  mov qword ptr [rbp - 120], rax
  # 64:13 const
  # 64:16 const
  # 64:5 call
  mov dword ptr [rbp - 4], 63
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.rem_u64
  mov qword ptr [rbp - 128], rax
  # 65:13 const
  # 65:5 call
  mov dword ptr [rbp - 4], 64
  mov qword ptr [rsp], 0
  call fn.neg_u64
  mov qword ptr [rbp - 136], rax
  # 66:13 const
  # 66:5 call
  mov dword ptr [rbp - 4], 65
  mov qword ptr [rsp], 0
  call fn.not_u64
  mov qword ptr [rbp - 144], rax
  # 67:17 const
  # 67:20 const
  # 67:5 call
  mov dword ptr [rbp - 4], 66
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  call fn.compare_u64
  # 68:16 const
  # 68:5 call
  mov dword ptr [rbp - 4], 67
  mov qword ptr [rsp], 1
  call fn.i64_of_u64
  mov qword ptr [rbp - 152], rax
  # 69:16 const
  # 69:5 call
  mov dword ptr [rbp - 4], 68
  mov qword ptr [rsp], 1
  call fn.u64_of_u64
  mov qword ptr [rbp - 160], rax
  # 70:15 const
  # 70:5 call
  mov dword ptr [rbp - 4], 69
  mov qword ptr [rsp], 1
  call fn.u8_of_u64
  mov qword ptr [rbp - 168], rax
  # 71:12 const
  # 71:15 const
  # 71:5 call
  mov dword ptr [rbp - 4], 70
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_u8
  mov qword ptr [rbp - 176], rax
  # 72:12 const
  # 72:15 const
  # 72:5 call
  mov dword ptr [rbp - 4], 71
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.sub_u8
  mov qword ptr [rbp - 184], rax
  # 73:12 const
  # 73:15 const
  # 73:5 call
  mov dword ptr [rbp - 4], 72
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.mul_u8
  mov qword ptr [rbp - 192], rax
  # 74:12 const
  # 74:15 const
  # 74:5 call
  mov dword ptr [rbp - 4], 73
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.div_u8
  mov qword ptr [rbp - 200], rax
  # 75:12 const
  # 75:15 const
  # 75:5 call
  mov dword ptr [rbp - 4], 74
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.rem_u8
  mov qword ptr [rbp - 208], rax
  # 76:12 const
  # 76:5 call
  mov dword ptr [rbp - 4], 75
  mov qword ptr [rsp], 0
  call fn.neg_u8
  mov qword ptr [rbp - 216], rax
  # 77:12 const
  # 77:5 call
  mov dword ptr [rbp - 4], 76
  mov qword ptr [rsp], 0
  call fn.not_u8
  mov qword ptr [rbp - 224], rax
  # 78:16 const
  # 78:19 const
  # 78:5 call
  mov dword ptr [rbp - 4], 77
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  call fn.compare_u8
  # 79:15 const
  # 79:5 call
  mov dword ptr [rbp - 4], 78
  mov qword ptr [rsp], 1
  call fn.i64_of_u8
  mov qword ptr [rbp - 232], rax
  # 80:15 const
  # 80:5 call
  mov dword ptr [rbp - 4], 79
  mov qword ptr [rsp], 1
  call fn.u64_of_u8
  mov qword ptr [rbp - 240], rax
  # 81:14 const
  # 81:5 call
  mov dword ptr [rbp - 4], 80
  mov qword ptr [rsp], 1
  call fn.u8_of_u8
  mov qword ptr [rbp - 248], rax
  # 82:14 const
  # 82:5 call
  mov dword ptr [rbp - 4], 81
  mov qword ptr [rsp], 1
  call fn.not_bool
  mov qword ptr [rbp - 256], rax
  # 83:18 const
  # 83:24 const
  # 83:5 call
  mov dword ptr [rbp - 4], 82
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 0
  call fn.compare_bool
  # 84:17 const
  # 84:5 call
  mov dword ptr [rbp - 4], 83
  mov qword ptr [rsp], 1
  call fn.numbers_i64
  # 85:17 const
  # 85:5 call
  mov dword ptr [rbp - 4], 84
  mov qword ptr [rsp], 1
  call fn.numbers_u64
  # 86:16 const
  # 86:5 call
  mov dword ptr [rbp - 4], 85
  mov qword ptr [rsp], 1
  call fn.numbers_u8
  # 48:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.39:

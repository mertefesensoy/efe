.p2align 4, 0xcc
fn.add_i4:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 5:33 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  cmp rax, -8
  jl .L1000
  cmp rax, 7
  jg .L1000
  mov qword ptr [rbp - 16], rax
  # 5:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov dword ptr [rbp - 4], 1
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 2
  call rt.fail.small
  int3
end.1:
.p2align 4, 0xcc
fn.add_i8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 6:33 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  movsx rcx, al
  cmp rcx, rax
  jne .L1001
  mov qword ptr [rbp - 16], rax
  # 6:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1001:
  mov dword ptr [rbp - 4], 2
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.small
  int3
end.2:
.p2align 4, 0xcc
fn.add_i16:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 7:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  movsx rcx, ax
  cmp rcx, rax
  jne .L1002
  mov qword ptr [rbp - 16], rax
  # 7:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  mov dword ptr [rbp - 4], 3
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 4
  call rt.fail.small
  int3
end.3:
.p2align 4, 0xcc
fn.add_i32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 8:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1003
  mov qword ptr [rbp - 16], rax
  # 8:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1003:
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 5
  call rt.fail.small
  int3
end.4:
.p2align 4, 0xcc
fn.add_u16:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 9:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  cmp rax, 65535
  ja .L1004
  mov qword ptr [rbp - 16], rax
  # 9:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1004:
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 8
  call rt.fail.small
  int3
end.5:
.p2align 4, 0xcc
fn.add_u32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 10:37 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  mov ecx, eax
  cmp rcx, rax
  jne .L1005
  mov qword ptr [rbp - 16], rax
  # 10:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1005:
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small
  int3
end.6:
.p2align 4, 0xcc
fn.sub_u32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 12:37 sub
  mov rax, qword ptr [rbp + 16]
  sub rax, qword ptr [rbp + 24]
  mov ecx, eax
  cmp rcx, rax
  jne .L1006
  mov qword ptr [rbp - 16], rax
  # 12:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1006:
  mov dword ptr [rbp - 4], 7
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small
  int3
end.7:
.p2align 4, 0xcc
fn.mul_i32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 13:37 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  imul rax, rcx
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1007
  mov qword ptr [rbp - 16], rax
  # 13:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1007:
  mov dword ptr [rbp - 4], 8
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 5
  call rt.fail.small
  int3
end.8:
.p2align 4, 0xcc
fn.mul_u32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 14:37 mul
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  imul rax, rcx
  mov ecx, eax
  cmp rcx, rax
  jne .L1008
  mov qword ptr [rbp - 16], rax
  # 14:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1008:
  mov dword ptr [rbp - 4], 9
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small_u64
  int3
end.9:
.p2align 4, 0xcc
fn.div_i8:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 15:33 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1009
  cqo
  idiv rcx
  movsx rcx, al
  cmp rcx, rax
  jne .L1010
  mov qword ptr [rbp - 16], rax
  # 15:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1009:
  mov dword ptr [rbp - 4], 10
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
.L1010:
  mov dword ptr [rbp - 4], 10
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.small
  int3
end.10:
.p2align 4, 0xcc
fn.rem_i8:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 16:33 rem
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1011
  cqo
  idiv rcx
  mov rax, rdx
  mov qword ptr [rbp - 16], rax
  # 16:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1011:
  mov dword ptr [rbp - 4], 11
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
end.11:
.p2align 4, 0xcc
fn.div_u16:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 17:37 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 24]
  test rcx, rcx
  je .L1012
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 16], rax
  # 17:37 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1012:
  mov dword ptr [rbp - 4], 12
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.12:
.p2align 4, 0xcc
fn.neg_i4:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 18:26 neg
  mov rax, qword ptr [rbp + 16]
  neg rax
  cmp rax, -8
  jl .L1013
  cmp rax, 7
  jg .L1013
  mov qword ptr [rbp - 16], rax
  # 18:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1013:
  mov dword ptr [rbp - 4], 13
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 2
  call rt.fail.small
  int3
end.13:
.p2align 4, 0xcc
fn.neg_u32:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 19:29 neg
  mov rax, qword ptr [rbp + 16]
  neg rax
  mov ecx, eax
  cmp rcx, rax
  jne .L1014
  mov qword ptr [rbp - 16], rax
  # 19:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1014:
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small
  int3
end.14:
.p2align 4, 0xcc
fn.not_i4:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 20:26 not
  mov rax, qword ptr [rbp + 16]
  not rax
  mov qword ptr [rbp - 16], rax
  # 20:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.15:
.p2align 4, 0xcc
fn.not_u16:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 21:29 not
  mov rax, qword ptr [rbp + 16]
  xor rax, 65535
  mov qword ptr [rbp - 16], rax
  # 21:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.16:
.p2align 4, 0xcc
fn.not_u32:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 22:29 not
  mov rax, qword ptr [rbp + 16]
  not rax
  mov eax, eax
  mov qword ptr [rbp - 16], rax
  # 22:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.17:
.p2align 4, 0xcc
fn.compare:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 23:50 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 23:58 lt
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setl al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 23:65 ge
  mov rax, qword ptr [rbp + 16]
  cmp rax, qword ptr [rbp + 24]
  setge al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 23:73 ne
  mov rax, qword ptr [rbp + 32]
  cmp rax, qword ptr [rbp + 40]
  setne al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 23:81 lt
  mov rax, qword ptr [rbp + 32]
  cmp rax, qword ptr [rbp + 40]
  setb al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 23:88 ge
  mov rax, qword ptr [rbp + 32]
  cmp rax, qword ptr [rbp + 40]
  setae al
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 23:44 print
  mov dword ptr [rbp - 4], 15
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
  # 23:42 return
  lea rsp, [rbp]
  pop rbp
  ret
end.18:
.p2align 4, 0xcc
fn.numbers:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 24:39 const
  # 24:35 add
  mov rax, qword ptr [rbp + 16]
  add rax, 5
  movsx rcx, al
  cmp rcx, rax
  jne .L1015
  mov qword ptr [rbp - 16], rax
  # 24:46 const
  # 24:42 div
  mov rax, qword ptr [rbp + 16]
  mov rcx, -1
  test rcx, rcx
  je .L1016
  cqo
  idiv rcx
  movsx rcx, al
  cmp rcx, rax
  jne .L1017
  mov qword ptr [rbp - 24], rax
  # 24:54 const
  # 24:50 mul
  mov rax, qword ptr [rbp + 24]
  mov rcx, 3
  imul rax, rcx
  mov ecx, eax
  cmp rcx, rax
  jne .L1018
  mov qword ptr [rbp - 32], rax
  # 24:61 const
  # 24:57 add
  mov rax, qword ptr [rbp + 24]
  movabs rcx, 4294967295
  add rax, rcx
  mov ecx, eax
  cmp rcx, rax
  jne .L1019
  mov qword ptr [rbp - 40], rax
  # 24:77 const
  # 24:73 div
  mov rax, qword ptr [rbp + 24]
  mov rcx, 7
  test rcx, rcx
  je .L1020
  xor edx, edx
  div rcx
  mov qword ptr [rbp - 48], rax
  # 24:29 print
  mov dword ptr [rbp - 4], 21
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 24:27 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1015:
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.small
  int3
.L1016:
  mov dword ptr [rbp - 4], 17
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_i64
  int3
.L1017:
  mov dword ptr [rbp - 4], 17
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.small
  int3
.L1018:
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small_u64
  int3
.L1019:
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 9
  call rt.fail.small
  int3
.L1020:
  mov dword ptr [rbp - 4], 20
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.fail.zero_u64
  int3
end.19:
.p2align 4, 0xcc
fn.wider:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 27:41 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 27:49 convert
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 24], rax
  # 27:57 convert
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 32], rax
  # 27:65 convert
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 40], rax
  # 27:73 convert
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rbp - 48], rax
  # 27:35 print
  mov dword ptr [rbp - 4], 22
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 27:33 return
  lea rsp, [rbp]
  pop rbp
  ret
end.20:
.p2align 4, 0xcc
fn.from_u64:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 28:29 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 7
  ja .L1021
  mov qword ptr [rbp - 16], rax
  # 28:36 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 127
  ja .L1022
  mov qword ptr [rbp - 24], rax
  # 28:43 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 32767
  ja .L1023
  mov qword ptr [rbp - 32], rax
  # 28:51 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 2147483647
  ja .L1024
  mov qword ptr [rbp - 40], rax
  # 28:59 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1025
  mov qword ptr [rbp - 48], rax
  # 28:67 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 65535
  ja .L1026
  mov qword ptr [rbp - 56], rax
  # 28:75 convert
  mov rax, qword ptr [rbp + 16]
  mov ecx, eax
  cmp rcx, rax
  jne .L1027
  mov qword ptr [rbp - 64], rax
  # 28:23 print
  mov dword ptr [rbp - 4], 30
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 28:21 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1021:
  mov dword ptr [rbp - 4], 23
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2
  call rt.fail.convert_u64
  int3
.L1022:
  mov dword ptr [rbp - 4], 24
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 3
  call rt.fail.convert_u64
  int3
.L1023:
  mov dword ptr [rbp - 4], 25
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 4
  call rt.fail.convert_u64
  int3
.L1024:
  mov dword ptr [rbp - 4], 26
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 5
  call rt.fail.convert_u64
  int3
.L1025:
  mov dword ptr [rbp - 4], 27
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.convert_u64
  int3
.L1026:
  mov dword ptr [rbp - 4], 28
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 8
  call rt.fail.convert_u64
  int3
.L1027:
  mov dword ptr [rbp - 4], 29
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 9
  call rt.fail.convert_u64
  int3
end.21:
.p2align 4, 0xcc
fn.from_i64:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 29:29 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, -8
  jl .L1028
  cmp rax, 7
  jg .L1028
  mov qword ptr [rbp - 16], rax
  # 29:36 convert
  mov rax, qword ptr [rbp + 16]
  movsx rcx, al
  cmp rcx, rax
  jne .L1029
  mov qword ptr [rbp - 24], rax
  # 29:43 convert
  mov rax, qword ptr [rbp + 16]
  movsx rcx, ax
  cmp rcx, rax
  jne .L1030
  mov qword ptr [rbp - 32], rax
  # 29:51 convert
  mov rax, qword ptr [rbp + 16]
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1031
  mov qword ptr [rbp - 40], rax
  # 29:59 convert
  mov rax, qword ptr [rbp + 16]
  cmp rax, 65535
  ja .L1032
  mov qword ptr [rbp - 48], rax
  # 29:67 convert
  mov rax, qword ptr [rbp + 16]
  mov ecx, eax
  cmp rcx, rax
  jne .L1033
  mov qword ptr [rbp - 56], rax
  # 29:75 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1034
  mov qword ptr [rbp - 64], rax
  # 29:23 print
  mov dword ptr [rbp - 4], 38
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 29:21 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1028:
  mov dword ptr [rbp - 4], 31
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2
  call rt.fail.convert_i64
  int3
.L1029:
  mov dword ptr [rbp - 4], 32
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 3
  call rt.fail.convert_i64
  int3
.L1030:
  mov dword ptr [rbp - 4], 33
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 4
  call rt.fail.convert_i64
  int3
.L1031:
  mov dword ptr [rbp - 4], 34
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 5
  call rt.fail.convert_i64
  int3
.L1032:
  mov dword ptr [rbp - 4], 35
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 8
  call rt.fail.convert_i64
  int3
.L1033:
  mov dword ptr [rbp - 4], 36
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 9
  call rt.fail.convert_i64
  int3
.L1034:
  mov dword ptr [rbp - 4], 37
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 10
  call rt.fail.convert_i64
  int3
end.22:
.p2align 4, 0xcc
fn.same_width:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 30:39 convert
  mov rax, qword ptr [rbp + 16]
  mov ecx, eax
  cmp rcx, rax
  jne .L1035
  mov qword ptr [rbp - 16], rax
  # 30:47 convert
  mov rax, qword ptr [rbp + 24]
  cmp rax, 2147483647
  ja .L1036
  mov qword ptr [rbp - 24], rax
  # 30:55 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  js .L1037
  mov qword ptr [rbp - 32], rax
  # 30:33 print
  mov dword ptr [rbp - 4], 42
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 30:31 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1035:
  mov dword ptr [rbp - 4], 39
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 9
  call rt.fail.convert_i64
  int3
.L1036:
  mov dword ptr [rbp - 4], 40
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 5
  call rt.fail.convert_u64
  int3
.L1037:
  mov dword ptr [rbp - 4], 41
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 10
  call rt.fail.convert_i64
  int3
end.23:
.p2align 4, 0xcc
fn.truth:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 31:35 convert
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 31:44 convert
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 24], rax
  # 31:51 convert
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 32], rax
  # 31:59 convert
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 40], rax
  # 31:29 print
  mov dword ptr [rbp - 4], 43
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 31:27 return
  lea rsp, [rbp]
  pop rbp
  ret
end.24:
.p2align 4, 0xcc
fn.and_or:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 33:49 bitand
  mov rax, qword ptr [rbp + 16]
  and rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 16], rax
  # 33:56 bitor
  mov rax, qword ptr [rbp + 16]
  or rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 24], rax
  # 33:63 bitxor
  mov rax, qword ptr [rbp + 16]
  xor rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 32], rax
  # 33:74 const
  # 33:70 bitand
  mov rax, qword ptr [rbp + 32]
  and rax, 255
  mov qword ptr [rbp - 40], rax
  # 33:79 bitor
  mov rax, qword ptr [rbp + 40]
  or rax, qword ptr [rbp + 32]
  mov qword ptr [rbp - 48], rax
  # 33:90 const
  # 33:86 bitxor
  mov rax, qword ptr [rbp + 32]
  movabs rcx, 4294967295
  xor rax, rcx
  mov qword ptr [rbp - 56], rax
  # 33:43 print
  mov dword ptr [rbp - 4], 44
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 33:41 return
  lea rsp, [rbp]
  pop rbp
  ret
end.25:
.p2align 4, 0xcc
fn.left_signed:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 34:69 shl
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 56]
  cmp rcx, 4
  jae .L1038
  shl rax, cl
  shl rax, 60
  sar rax, 60
  mov qword ptr [rbp - 16], rax
  # 34:77 shl
  mov rax, qword ptr [rbp + 24]
  mov rcx, qword ptr [rbp + 56]
  cmp rcx, 8
  jae .L1039
  shl rax, cl
  movsx rax, al
  mov qword ptr [rbp - 24], rax
  # 34:85 shl
  mov rax, qword ptr [rbp + 32]
  mov rcx, qword ptr [rbp + 56]
  cmp rcx, 16
  jae .L1040
  shl rax, cl
  movsx rax, ax
  mov qword ptr [rbp - 32], rax
  # 34:93 shl
  mov rax, qword ptr [rbp + 40]
  mov rcx, qword ptr [rbp + 56]
  cmp rcx, 32
  jae .L1041
  shl rax, cl
  movsxd rax, eax
  mov qword ptr [rbp - 40], rax
  # 34:101 shl
  mov rax, qword ptr [rbp + 48]
  mov rcx, qword ptr [rbp + 56]
  cmp rcx, 64
  jae .L1042
  shl rax, cl
  mov qword ptr [rbp - 48], rax
  # 34:63 print
  mov dword ptr [rbp - 4], 50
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
  call rt.print.line
  # 34:61 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1038:
  mov dword ptr [rbp - 4], 45
  mov rax, qword ptr [rbp + 56]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2
  call rt.fail.shift_u64
  int3
.L1039:
  mov dword ptr [rbp - 4], 46
  mov rax, qword ptr [rbp + 56]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 3
  call rt.fail.shift_u64
  int3
.L1040:
  mov dword ptr [rbp - 4], 47
  mov rax, qword ptr [rbp + 56]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 4
  call rt.fail.shift_u64
  int3
.L1041:
  mov dword ptr [rbp - 4], 48
  mov rax, qword ptr [rbp + 56]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 5
  call rt.fail.shift_u64
  int3
.L1042:
  mov dword ptr [rbp - 4], 49
  mov rax, qword ptr [rbp + 56]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.shift_u64
  int3
end.26:
.p2align 4, 0xcc
fn.left_unsigned:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 35:64 shl
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 8
  jae .L1043
  shl rax, cl
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 35:72 shl
  mov rax, qword ptr [rbp + 24]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 16
  jae .L1044
  shl rax, cl
  movzx eax, ax
  mov qword ptr [rbp - 24], rax
  # 35:80 shl
  mov rax, qword ptr [rbp + 32]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 32
  jae .L1045
  shl rax, cl
  mov eax, eax
  mov qword ptr [rbp - 32], rax
  # 35:88 shl
  mov rax, qword ptr [rbp + 40]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 64
  jae .L1046
  shl rax, cl
  mov qword ptr [rbp - 40], rax
  # 35:58 print
  mov dword ptr [rbp - 4], 55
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
  call rt.print.line
  # 35:56 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1043:
  mov dword ptr [rbp - 4], 51
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call rt.fail.shift_i64
  int3
.L1044:
  mov dword ptr [rbp - 4], 52
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 8
  call rt.fail.shift_i64
  int3
.L1045:
  mov dword ptr [rbp - 4], 53
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 9
  call rt.fail.shift_i64
  int3
.L1046:
  mov dword ptr [rbp - 4], 54
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 10
  call rt.fail.shift_i64
  int3
end.27:
.p2align 4, 0xcc
fn.right:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 36:56 shr
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 4
  jae .L1047
  sar rax, cl
  mov qword ptr [rbp - 16], rax
  # 36:64 shr
  mov rax, qword ptr [rbp + 24]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 8
  jae .L1048
  shr rax, cl
  mov qword ptr [rbp - 24], rax
  # 36:72 shr
  mov rax, qword ptr [rbp + 32]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 64
  jae .L1049
  sar rax, cl
  mov qword ptr [rbp - 32], rax
  # 36:80 shr
  mov rax, qword ptr [rbp + 40]
  mov rcx, qword ptr [rbp + 48]
  cmp rcx, 64
  jae .L1050
  shr rax, cl
  mov qword ptr [rbp - 40], rax
  # 36:50 print
  mov dword ptr [rbp - 4], 60
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 36:48 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1047:
  mov dword ptr [rbp - 4], 56
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2
  call rt.fail.shift_i64
  int3
.L1048:
  mov dword ptr [rbp - 4], 57
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call rt.fail.shift_i64
  int3
.L1049:
  mov dword ptr [rbp - 4], 58
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.fail.shift_i64
  int3
.L1050:
  mov dword ptr [rbp - 4], 59
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 10
  call rt.fail.shift_i64
  int3
end.28:
.p2align 4, 0xcc
fn.by_constants:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 37:46 const
  # 37:41 shl
  mov rax, qword ptr [rbp + 16]
  mov rcx, 3
  cmp rcx, 32
  jae .L1051
  shl rax, cl
  movsxd rax, eax
  mov qword ptr [rbp - 16], rax
  # 37:54 const
  # 37:49 shr
  mov rax, qword ptr [rbp + 16]
  mov rcx, 31
  cmp rcx, 32
  jae .L1052
  sar rax, cl
  mov qword ptr [rbp - 24], rax
  # 37:63 const
  # 37:58 shl
  mov rax, qword ptr [rbp + 24]
  mov rcx, 63
  cmp rcx, 64
  jae .L1053
  shl rax, cl
  mov qword ptr [rbp - 32], rax
  # 37:72 const
  # 37:67 shr
  mov rax, qword ptr [rbp + 24]
  mov rcx, 0
  cmp rcx, 64
  jae .L1054
  shr rax, cl
  mov qword ptr [rbp - 40], rax
  # 37:35 print
  mov dword ptr [rbp - 4], 65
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 37:33 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1051:
  mov dword ptr [rbp - 4], 61
  mov qword ptr [rsp], 3
  mov qword ptr [rsp + 8], 5
  call rt.fail.shift_u64
  int3
.L1052:
  mov dword ptr [rbp - 4], 62
  mov qword ptr [rsp], 31
  mov qword ptr [rsp + 8], 5
  call rt.fail.shift_u64
  int3
.L1053:
  mov dword ptr [rbp - 4], 63
  mov qword ptr [rsp], 63
  mov qword ptr [rsp + 8], 10
  call rt.fail.shift_u64
  int3
.L1054:
  mov dword ptr [rbp - 4], 64
  mov qword ptr [rsp], 0
  mov qword ptr [rsp + 8], 10
  call rt.fail.shift_u64
  int3
end.29:
.p2align 4, 0xcc
fn.size:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 38:48 abs
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  jge .L1056
  neg rax
  cmp rax, -8
  jl .L1055
  cmp rax, 7
  jg .L1055
.L1056:
  mov qword ptr [rbp - 16], rax
  # 38:56 abs
  mov rax, qword ptr [rbp + 24]
  cmp rax, 0
  jge .L1058
  neg rax
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1057
.L1058:
  mov qword ptr [rbp - 24], rax
  # 38:64 abs
  mov rax, qword ptr [rbp + 32]
  cmp rax, 0
  jge .L1060
  neg rax
  jo .L1059
.L1060:
  mov qword ptr [rbp - 32], rax
  # 38:72 abs
  mov rax, qword ptr [rbp + 40]
  mov qword ptr [rbp - 40], rax
  # 38:42 print
  mov dword ptr [rbp - 4], 69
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
  call rt.print.uint
  call rt.print.line
  # 38:40 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1055:
  mov dword ptr [rbp - 4], 66
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 2
  call rt.fail.small
  int3
.L1057:
  mov dword ptr [rbp - 4], 67
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 5
  call rt.fail.small
  int3
.L1059:
  mov dword ptr [rbp - 4], 68
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  call rt.fail.edge_i64
  int3
end.30:
.p2align 4, 0xcc
fn.wrap:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 39:47 wrapping_add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  movsx rax, al
  mov qword ptr [rbp - 16], rax
  # 39:67 wrapping_sub
  mov rax, qword ptr [rbp + 16]
  sub rax, qword ptr [rbp + 24]
  movsx rax, al
  mov qword ptr [rbp - 24], rax
  # 39:87 wrapping_mul
  mov rax, qword ptr [rbp + 32]
  mov rcx, qword ptr [rbp + 32]
  imul rax, rcx
  mov eax, eax
  mov qword ptr [rbp - 32], rax
  # 39:123 const
  # 39:107 wrapping_mul
  mov rax, qword ptr [rbp + 40]
  movabs rcx, 5000000000
  imul rax, rcx
  mov qword ptr [rbp - 40], rax
  # 39:41 print
  mov dword ptr [rbp - 4], 70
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
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 39:39 return
  lea rsp, [rbp]
  pop rbp
  ret
end.31:
.p2align 4, 0xcc
fn.bits:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 40:55 to_bits
  mov rax, qword ptr [rbp + 16]
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 40:67 from_bits
  mov rax, qword ptr [rbp + 24]
  movsx rax, al
  mov qword ptr [rbp - 24], rax
  # 40:84 to_bits
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 32], rax
  # 40:96 to_bits
  mov rax, qword ptr [rbp + 32]
  mov eax, eax
  mov qword ptr [rbp - 40], rax
  # 40:108 to_bits
  mov rax, qword ptr [rbp + 40]
  mov qword ptr [rbp - 48], rax
  # 40:120 from_bits
  mov rax, qword ptr [rbp + 48]
  mov qword ptr [rbp - 56], rax
  # 40:49 print
  mov dword ptr [rbp - 4], 71
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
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
  call rt.print.int
  call rt.print.line
  # 40:47 return
  lea rsp, [rbp]
  pop rbp
  ret
end.32:
.p2align 4, 0xcc
fn.powers:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 41:49 pow
  mov dword ptr [rbp - 4], 72
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 3
  call rt.power.signed
  mov qword ptr [rbp - 16], rax
  # 41:57 pow
  mov dword ptr [rbp - 4], 73
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 40]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 10
  call rt.power.unsigned
  mov qword ptr [rbp - 24], rax
  # 41:70 const
  # 41:65 pow
  mov dword ptr [rbp - 4], 74
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 2
  mov qword ptr [rsp + 16], 3
  call rt.power.signed
  mov qword ptr [rbp - 32], rax
  # 41:43 print
  mov dword ptr [rbp - 4], 75
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 41:41 return
  lea rsp, [rbp]
  pop rbp
  ret
end.33:
.p2align 4, 0xcc
fn.untyped:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 45:15 const
  # 45:11 convert
  # 45:24 const
  # 45:21 convert
  # 45:33 const
  # 45:30 convert
  # 45:42 const
  # 45:38 convert
  # 45:70 const
  # 45:65 convert
  # 45:5 print
  mov dword ptr [rbp - 4], 76
  mov qword ptr [rsp], 300
  call rt.print.int
  call rt.print.space
  mov qword ptr [rsp], 255
  call rt.print.uint
  call rt.print.space
  mov qword ptr [rsp], -8
  call rt.print.int
  call rt.print.space
  movabs rax, 18446744073709551615
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov qword ptr [rsp], 1
  call rt.print.boolean
  call rt.print.line
  # 46:5 if
  mov rax, qword ptr [rbp + 16]
  test rax, rax
  je .L1061
  # 46:21 const
  # 46:18 convert
  jmp .L1063
  mov qword ptr [rbp - 16], rax
  # 46:12 print
  mov dword ptr [rbp - 4], 78
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 46:10 yield
  jmp .L1062
.L1061:
  # 46:5 yield
  jmp .L1062
.L1062:
  # 46:5 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1063:
  mov dword ptr [rbp - 4], 77
  mov qword ptr [rsp], 300
  mov qword ptr [rsp + 8], 3
  call rt.fail.convert_u64
  int3
end.34:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 192
  mov dword ptr [rbp - 4], 0
  # 50:12 const
  # 50:15 const
  # 50:5 call
  mov dword ptr [rbp - 4], 79
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_i4
  mov qword ptr [rbp - 16], rax
  # 51:12 const
  # 51:15 const
  # 51:5 call
  mov dword ptr [rbp - 4], 80
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_i8
  mov qword ptr [rbp - 24], rax
  # 52:13 const
  # 52:16 const
  # 52:5 call
  mov dword ptr [rbp - 4], 81
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_i16
  mov qword ptr [rbp - 32], rax
  # 53:13 const
  # 53:16 const
  # 53:5 call
  mov dword ptr [rbp - 4], 82
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_i32
  mov qword ptr [rbp - 40], rax
  # 54:13 const
  # 54:16 const
  # 54:5 call
  mov dword ptr [rbp - 4], 83
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_u16
  mov qword ptr [rbp - 48], rax
  # 55:13 const
  # 55:16 const
  # 55:5 call
  mov dword ptr [rbp - 4], 84
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.add_u32
  mov qword ptr [rbp - 56], rax
  # 56:13 const
  # 56:16 const
  # 56:5 call
  mov dword ptr [rbp - 4], 85
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.sub_u32
  mov qword ptr [rbp - 64], rax
  # 57:13 const
  # 57:16 const
  # 57:5 call
  mov dword ptr [rbp - 4], 86
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.mul_i32
  mov qword ptr [rbp - 72], rax
  # 58:13 const
  # 58:16 const
  # 58:5 call
  mov dword ptr [rbp - 4], 87
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.mul_u32
  mov qword ptr [rbp - 80], rax
  # 59:12 const
  # 59:15 const
  # 59:5 call
  mov dword ptr [rbp - 4], 88
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.div_i8
  mov qword ptr [rbp - 88], rax
  # 60:12 const
  # 60:15 const
  # 60:5 call
  mov dword ptr [rbp - 4], 89
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.rem_i8
  mov qword ptr [rbp - 96], rax
  # 61:13 const
  # 61:16 const
  # 61:5 call
  mov dword ptr [rbp - 4], 90
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.div_u16
  mov qword ptr [rbp - 104], rax
  # 62:12 const
  # 62:5 call
  mov dword ptr [rbp - 4], 91
  mov qword ptr [rsp], 1
  call fn.neg_i4
  mov qword ptr [rbp - 112], rax
  # 63:13 const
  # 63:5 call
  mov dword ptr [rbp - 4], 92
  mov qword ptr [rsp], 0
  call fn.neg_u32
  mov qword ptr [rbp - 120], rax
  # 64:12 const
  # 64:5 call
  mov dword ptr [rbp - 4], 93
  mov qword ptr [rsp], 1
  call fn.not_i4
  mov qword ptr [rbp - 128], rax
  # 65:13 const
  # 65:5 call
  mov dword ptr [rbp - 4], 94
  mov qword ptr [rsp], 1
  call fn.not_u16
  mov qword ptr [rbp - 136], rax
  # 66:13 const
  # 66:5 call
  mov dword ptr [rbp - 4], 95
  mov qword ptr [rsp], 1
  call fn.not_u32
  mov qword ptr [rbp - 144], rax
  # 67:13 const
  # 67:16 const
  # 67:19 const
  # 67:22 const
  # 67:5 call
  mov dword ptr [rbp - 4], 96
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  mov qword ptr [rsp + 16], 3
  mov qword ptr [rsp + 24], 4
  call fn.compare
  # 68:13 const
  # 68:16 const
  # 68:5 call
  mov dword ptr [rbp - 4], 97
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 0
  call fn.numbers
  # 69:11 const
  # 69:14 const
  # 69:17 const
  # 69:5 call
  mov dword ptr [rbp - 4], 98
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  mov qword ptr [rsp + 16], 3
  call fn.wider
  # 70:14 const
  # 70:5 call
  mov dword ptr [rbp - 4], 99
  mov qword ptr [rsp], 1
  call fn.from_u64
  # 71:14 const
  # 71:5 call
  mov dword ptr [rbp - 4], 100
  mov qword ptr [rsp], 1
  call fn.from_i64
  # 72:16 const
  # 72:19 const
  # 72:5 call
  mov dword ptr [rbp - 4], 101
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  call fn.same_width
  # 73:11 const
  # 73:14 const
  # 73:5 call
  mov dword ptr [rbp - 4], 102
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.truth
  # 74:12 const
  # 74:15 const
  # 74:18 const
  # 74:21 const
  # 74:5 call
  mov dword ptr [rbp - 4], 103
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 2
  mov qword ptr [rsp + 16], 3
  mov qword ptr [rsp + 24], 4
  call fn.and_or
  # 75:17 const
  # 75:20 const
  # 75:23 const
  # 75:26 const
  # 75:29 const
  # 75:32 const
  # 75:5 call
  mov dword ptr [rbp - 4], 104
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  mov qword ptr [rsp + 16], 1
  mov qword ptr [rsp + 24], 1
  mov qword ptr [rsp + 32], 1
  mov qword ptr [rsp + 40], 3
  call fn.left_signed
  # 76:19 const
  # 76:22 const
  # 76:25 const
  # 76:28 const
  # 76:31 const
  # 76:5 call
  mov dword ptr [rbp - 4], 105
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  mov qword ptr [rsp + 16], 1
  mov qword ptr [rsp + 24], 1
  mov qword ptr [rsp + 32], 7
  call fn.left_unsigned
  # 77:11 const
  # 77:15 const
  # 77:20 const
  # 77:24 const
  # 77:27 const
  # 77:5 call
  mov dword ptr [rbp - 4], 106
  mov qword ptr [rsp], -8
  mov qword ptr [rsp + 8], 255
  mov qword ptr [rsp + 16], -1
  mov qword ptr [rsp + 24], 1
  mov qword ptr [rsp + 32], 1
  call fn.right
  # 78:18 const
  # 78:21 const
  # 78:5 call
  mov dword ptr [rbp - 4], 107
  mov qword ptr [rsp], 1
  mov qword ptr [rsp + 8], 1
  call fn.by_constants
  # 79:10 const
  # 79:14 const
  # 79:18 const
  # 79:22 const
  # 79:5 call
  mov dword ptr [rbp - 4], 108
  mov qword ptr [rsp], -1
  mov qword ptr [rsp + 8], -1
  mov qword ptr [rsp + 16], -1
  mov qword ptr [rsp + 24], 1
  call fn.size
  # 80:10 const
  # 80:15 const
  # 80:18 const
  # 80:30 const
  # 80:5 call
  mov dword ptr [rbp - 4], 109
  mov qword ptr [rsp], 127
  mov qword ptr [rsp + 8], 1
  movabs rax, 4294967295
  mov qword ptr [rsp + 16], rax
  mov qword ptr [rsp + 24], 3
  call fn.wrap
  # 81:10 const
  # 81:14 const
  # 81:19 const
  # 81:23 const
  # 81:27 const
  # 81:5 call
  mov dword ptr [rbp - 4], 110
  mov qword ptr [rsp], -1
  mov qword ptr [rsp + 8], 255
  mov qword ptr [rsp + 16], -1
  mov qword ptr [rsp + 24], -1
  mov qword ptr [rsp + 32], 1
  call fn.bits
  # 82:12 const
  # 82:16 const
  # 82:19 const
  # 82:23 const
  # 82:5 call
  mov dword ptr [rbp - 4], 111
  mov qword ptr [rsp], -2
  mov qword ptr [rsp + 8], 7
  mov qword ptr [rsp + 16], 10
  mov qword ptr [rsp + 24], 19
  call fn.powers
  # 83:13 const
  # 83:5 call
  mov dword ptr [rbp - 4], 112
  mov qword ptr [rsp], 0
  call fn.untyped
  # 49:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.35:

.p2align 4, 0xcc
fn.yes:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 4:30 const
  # 4:26 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 4:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.sums:
  push rbp
  mov rbp, rsp
  sub rsp, 176
  mov dword ptr [rbp - 4], 0
  # 9:19 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 9:23 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 9:19 add
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 32]
  mov r8, qword ptr [rbp - 40]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 24]
  or r9, qword ptr [rbp - 40]
  and r9, 96
  add rax, rcx
  adc rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1001
  test rdx, rdx
  jne .L1000
  add r9, 1
.L1001:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  # 9:26 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 72], rdx
  mov qword ptr [rbp - 64], rax
  # 9:30 const
  # 9:26 sub
  mov rax, qword ptr [rbp - 64]
  mov rdx, qword ptr [rbp - 72]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, 1
  mov r8, 0
  mov r9, qword ptr [rbp - 72]
  and r9, 96
  sub rax, rcx
  sbb rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1003
  test rdx, rdx
  jne .L1002
  add r9, 1
.L1003:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 9:34 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 9:33 neg
  mov rax, qword ptr [rbp - 96]
  mov rdx, qword ptr [rbp - 104]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov r9, qword ptr [rbp - 104]
  and r9, 96
  neg rax
  adc rdx, 0
  neg rdx
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1005
  test rdx, rdx
  jne .L1004
  add r9, 1
.L1005:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 120], rdx
  mov qword ptr [rbp - 112], rax
  # 9:41 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 136], rdx
  mov qword ptr [rbp - 128], rax
  # 9:37 abs
  mov rax, qword ptr [rbp - 128]
  mov rdx, qword ptr [rbp - 136]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  xor rax, rdx
  sub rax, rdx
  mov rdx, 0
  mov r9, 0
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1006
  add r9, 1
.L1006:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 152], rdx
  mov qword ptr [rbp - 144], rax
  # 9:13 print
  mov dword ptr [rbp - 4], 4
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 144]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 9:11 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov dword ptr [rbp - 4], 1
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1002:
  mov dword ptr [rbp - 4], 2
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1004:
  mov dword ptr [rbp - 4], 3
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
end.2:
.p2align 4, 0xcc
fn.products:
  push rbp
  mov rbp, rsp
  sub rsp, 224
  mov dword ptr [rbp - 4], 0
  # 10:23 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 10:27 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 10:23 mul
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 32]
  mov r8, qword ptr [rbp - 40]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 24]
  or r9, qword ptr [rbp - 40]
  and r9, 96
  mov r10, rdx
  and r10, rcx
  mov r11, r8
  and r11, rax
  add r10, r11
  mov r11, rdx
  or r11, r8
  mul rcx
  sub rdx, r10
  not r11
  and r11, rdx
  js .L1008
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1009
  test rdx, rdx
  jne .L1007
  add r9, 1
.L1009:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  # 10:30 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 72], rdx
  mov qword ptr [rbp - 64], rax
  # 10:34 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 10:30 div
  mov rax, qword ptr [rbp - 64]
  mov rdx, qword ptr [rbp - 72]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 80]
  mov r8, qword ptr [rbp - 88]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 72]
  or r9, qword ptr [rbp - 88]
  and r9, 96
  or r9, 32
  test rcx, rcx
  je .L1010
  mov r11, rdx
  xor rax, rdx
  sub rax, rdx
  xor rcx, r8
  sub rcx, r8
  xor edx, edx
  div rcx
  xor r11, r8
  mov rdx, r11
  xor rax, r11
  sub rax, r11
  sbb rdx, r11
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1012
  test rdx, rdx
  jne .L1011
  add r9, 1
.L1012:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 10:37 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 120], rdx
  mov qword ptr [rbp - 112], rax
  # 10:41 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 136], rdx
  mov qword ptr [rbp - 128], rax
  # 10:37 rem
  mov rax, qword ptr [rbp - 112]
  mov rdx, qword ptr [rbp - 120]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 128]
  mov r8, qword ptr [rbp - 136]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 120]
  or r9, qword ptr [rbp - 136]
  and r9, 96
  test rcx, rcx
  je .L1013
  mov r11, rdx
  xor rax, rdx
  sub rax, rdx
  xor rcx, r8
  sub rcx, r8
  xor edx, edx
  div rcx
  mov rax, rdx
  mov rdx, r11
  xor rax, r11
  sub rax, r11
  sbb rdx, r11
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1014
  add r9, 1
.L1014:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 152], rdx
  mov qword ptr [rbp - 144], rax
  # 10:44 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 168], rdx
  mov qword ptr [rbp - 160], rax
  # 10:49 const
  # 10:44 pow
  mov dword ptr [rbp - 4], 8
  mov rax, qword ptr [rbp - 168]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 160]
  mov qword ptr [rsp + 8], rax
  mov rax, 17
  mov qword ptr [rsp + 16], rax
  mov rax, 3
  mov qword ptr [rsp + 24], rax
  call rt.power.weak
  mov r9, qword ptr [rbp - 168]
  and r9, 96
  mov r10, qword ptr [rbp - 160]
  shr r10, 63
  and r10, qword ptr [rbp - 168]
  mov rcx, 3
  and r10, rcx
  xor r10, 1
  mov rdx, rax
  shr rdx, 63
  and rdx, r10
  add rdx, 17
  add rdx, r9
  mov qword ptr [rbp - 184], rdx
  mov qword ptr [rbp - 176], rax
  # 10:17 print
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 104]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 144]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 184]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 176]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 10:15 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1007:
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1008:
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.fail.weak_product
  int3
.L1010:
  mov dword ptr [rbp - 4], 6
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp + 16], rax
  call rt.fail.weak_zero
  int3
.L1011:
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1013:
  mov dword ptr [rbp - 4], 7
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp + 16], rax
  call rt.fail.weak_zero
  int3
end.3:
.p2align 4, 0xcc
fn.bits:
  push rbp
  mov rbp, rsp
  sub rsp, 192
  mov dword ptr [rbp - 4], 0
  # 11:19 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 11:23 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 11:19 bitand
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 32]
  mov r8, qword ptr [rbp - 40]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 24]
  or r9, qword ptr [rbp - 40]
  and r9, 96
  or r9, 64
  and rax, rcx
  and rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1015
  add r9, 1
.L1015:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  # 11:26 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 72], rdx
  mov qword ptr [rbp - 64], rax
  # 11:30 const
  # 11:26 bitor
  mov rax, qword ptr [rbp - 64]
  mov rdx, qword ptr [rbp - 72]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, 1
  mov r8, 0
  mov r9, qword ptr [rbp - 72]
  and r9, 96
  or r9, 64
  or rax, rcx
  or rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1016
  add r9, 1
.L1016:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 11:33 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 11:37 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 120], rdx
  mov qword ptr [rbp - 112], rax
  # 11:33 bitxor
  mov rax, qword ptr [rbp - 96]
  mov rdx, qword ptr [rbp - 104]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 112]
  mov r8, qword ptr [rbp - 120]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 104]
  or r9, qword ptr [rbp - 120]
  and r9, 96
  or r9, 64
  xor rax, rcx
  xor rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1018
  test rdx, rdx
  jne .L1017
  add r9, 1
.L1018:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 136], rdx
  mov qword ptr [rbp - 128], rax
  # 11:41 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 152], rdx
  mov qword ptr [rbp - 144], rax
  # 11:40 not
  mov r9, qword ptr [rbp - 152]
  and r9, 96
  or r9, 64
  mov rax, qword ptr [rbp - 144]
  not rax
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 168], rdx
  mov qword ptr [rbp - 160], rax
  # 11:13 print
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 168]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 160]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 11:11 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1017:
  mov dword ptr [rbp - 4], 10
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
end.4:
.p2align 4, 0xcc
fn.shifts:
  push rbp
  mov rbp, rsp
  sub rsp, 160
  mov dword ptr [rbp - 4], 0
  # 12:26 const
  # 12:26 shl
  mov r9, 64
  mov rcx, qword ptr [rbp + 16]
  cmp rcx, 64
  jae .L1019
  mov rax, 1
  shl rax, cl
  mov rdx, 17
  not rdx
  and rdx, 1
  mov r10, rax
  shr r10, 63
  and rdx, r10
  add rdx, 17
  add rdx, r9
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 12:34 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 12:39 const
  # 12:34 shr
  mov r9, qword ptr [rbp - 40]
  and r9, 96
  or r9, 64
  mov rcx, 4
  mov rax, qword ptr [rbp - 32]
  mov rdx, qword ptr [rbp - 40]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  xor rax, rdx
  shr rax, cl
  xor rax, rdx
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1020
  add r9, 1
.L1020:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  # 12:47 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 72], rdx
  mov qword ptr [rbp - 64], rax
  # 12:51 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 12:47 mul
  mov rax, qword ptr [rbp - 64]
  mov rdx, qword ptr [rbp - 72]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 80]
  mov r8, qword ptr [rbp - 88]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  mov r9, qword ptr [rbp - 72]
  or r9, qword ptr [rbp - 88]
  and r9, 96
  mov r10, rdx
  and r10, rcx
  mov r11, r8
  and r11, rax
  add r10, r11
  mov r11, rdx
  or r11, r8
  mul rcx
  sub rdx, r10
  not r11
  and r11, rdx
  js .L1022
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1023
  test rdx, rdx
  jne .L1021
  add r9, 1
.L1023:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 12:55 const
  # 12:47 sub
  mov rax, qword ptr [rbp - 96]
  mov rdx, qword ptr [rbp - 104]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, 48
  mov r8, 0
  mov r9, qword ptr [rbp - 104]
  and r9, 96
  sub rax, rcx
  sbb rdx, r8
  mov r10, rax
  sar r10, 63
  cmp r10, rdx
  je .L1025
  test rdx, rdx
  jne .L1024
  add r9, 1
.L1025:
  add r9, 17
  mov rdx, r9
  mov qword ptr [rbp - 120], rdx
  mov qword ptr [rbp - 112], rax
  # 12:42 shl
  mov rax, qword ptr [rbp + 16]
  mov rcx, qword ptr [rbp - 112]
  cmp rcx, 8
  jae .L1026
  shl rax, cl
  movsx rax, al
  mov qword ptr [rbp - 128], rax
  # 12:20 print
  mov dword ptr [rbp - 4], 16
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 12:18 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  mov dword ptr [rbp - 4], 12
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  mov rax, 17
  mov qword ptr [rsp + 16], rax
  call rt.fail.weak_shift
  int3
.L1021:
  mov dword ptr [rbp - 4], 13
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1022:
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp + 8], rax
  call rt.fail.weak_product
  int3
.L1024:
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp + 8], rdx
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.fail.weak
  int3
.L1026:
  mov dword ptr [rbp - 4], 15
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.weak_shift
  int3
end.5:
.p2align 4, 0xcc
fn.compares:
  push rbp
  mov rbp, rsp
  sub rsp, 128
  mov dword ptr [rbp - 4], 0
  # 13:23 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 13:28 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 13:23 eq
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 32]
  mov r8, qword ptr [rbp - 40]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  xor rax, rcx
  xor rdx, r8
  or rax, rdx
  sete al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 13:31 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 64], rdx
  mov qword ptr [rbp - 56], rax
  # 13:35 const
  # 13:31 lt
  mov rax, qword ptr [rbp - 56]
  mov rdx, qword ptr [rbp - 64]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  movabs rcx, 5000000000
  mov r8, 0
  cmp rax, rcx
  sbb rdx, r8
  setl al
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 13:47 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 13:52 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 13:47 ge
  mov rax, qword ptr [rbp - 80]
  mov rdx, qword ptr [rbp - 88]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp - 96]
  mov r8, qword ptr [rbp - 104]
  and r8, 1
  neg r8
  mov r10, rcx
  sar r10, 63
  and r8, r10
  cmp rax, rcx
  sbb rdx, r8
  setge al
  movzx eax, al
  mov qword ptr [rbp - 112], rax
  # 13:17 print
  mov dword ptr [rbp - 4], 17
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 13:15 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.patterns:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 14:29 global.get
  mov rdx, qword ptr [rip + global.A]
  lea rax, [rip + global.A]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 14:23 match
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  cmp rax, -7
  jne .L1031
  cmp rdx, -1
  je .L1027
.L1031:
  movabs rcx, 5000000000
  cmp rax, rcx
  mov r10, rdx
  sbb r10, 0
  jl .L1032
  movabs rcx, 18446744073709551615
  cmp rax, rcx
  mov r10, rdx
  sbb r10, 0
  jl .L1028
.L1032:
  jmp .L1029
  int3
.L1027:
  # 14:39 const
  # 14:39 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  jmp .L1030
.L1028:
  # 14:78 const
  # 14:78 yield
  mov rax, 2
  mov rdx, 17
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  jmp .L1030
.L1029:
  # 14:86 const
  # 14:86 yield
  mov rax, 3
  mov rdx, 17
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  jmp .L1030
.L1030:
  # 14:17 print
  mov dword ptr [rbp - 4], 18
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 14:15 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.loops:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 16:13 global.get
  mov rdx, qword ptr [rip + global.B]
  lea rax, [rip + global.B]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 16:13 range
  # 17:5 for
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  and rdx, 1
  neg rdx
  mov r10, rax
  sar r10, 63
  and rdx, r10
  mov rcx, qword ptr [rbp + 16]
  mov r8, 0
  cmp rax, rcx
  sbb rdx, r8
  jge .L1035
  mov rax, qword ptr [rbp - 16]
  mov rdx, qword ptr [rbp - 24]
  mov rcx, rdx
  and rcx, 1
  je .L1038
  mov rax, qword ptr [rbp + 16]
  sub rax, 1
  jb .L1037
.L1037:
  mov qword ptr [rbp - 40], rax
  mov rax, qword ptr [rbp - 16]
.L1033:
  mov qword ptr [rbp - 32], rax
  # 17:18 print
  mov dword ptr [rbp - 4], 20
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 17:16 yield
  jmp .L1034
.L1034:
  mov rax, qword ptr [rbp - 32]
  cmp rax, qword ptr [rbp - 40]
  je .L1035
  add rax, 1
  jmp .L1033
.L1035:
  # 15:17 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1038:
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 6
  call rt.fail.weak_first
  int3
end.8:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 21:5 call
  mov dword ptr [rbp - 4], 21
  call fn.sums
  # 22:5 call
  mov dword ptr [rbp - 4], 22
  call fn.products
  # 23:5 call
  mov dword ptr [rbp - 4], 23
  call fn.bits
  # 24:12 const
  # 24:5 call
  mov dword ptr [rbp - 4], 24
  mov qword ptr [rsp], 1
  call fn.shifts
  # 25:5 call
  mov dword ptr [rbp - 4], 25
  call fn.compares
  # 26:5 call
  mov dword ptr [rbp - 4], 26
  call fn.patterns
  # 27:11 const
  # 27:5 call
  mov dword ptr [rbp - 4], 27
  mov qword ptr [rsp], 1
  call fn.loops
  # 20:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.A$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 6:16 const
  # 6:12 call
  mov dword ptr [rbp - 4], 28
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 6:9 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1039
  # 6:21 const
  # 6:19 yield
  movabs rax, 18446744073709551615
  mov rdx, 18
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1040
.L1039:
  # 6:51 const
  # 6:49 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1040
.L1040:
  # 6:9 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.10:
.p2align 4, 0xcc
fn.B$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 7:16 const
  # 7:12 call
  mov dword ptr [rbp - 4], 29
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 7:9 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1041
  # 7:21 const
  # 7:19 yield
  mov rax, -7
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1042
.L1041:
  # 7:33 const
  # 7:31 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1042
.L1042:
  # 7:9 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.11:
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.A$20$init
  mov qword ptr [rip + global.A], rdx
  lea rcx, [rip + global.A]
  mov qword ptr [rcx + 8], rax
  call fn.B$20$init
  mov qword ptr [rip + global.B], rdx
  lea rcx, [rip + global.B]
  mov qword ptr [rcx + 8], rax
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.A:
  .zero 16
global.B:
  .zero 16

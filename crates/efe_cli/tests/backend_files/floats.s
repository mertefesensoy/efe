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
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 12:45 const
  # 12:41 add
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  mov rcx, 1056964608
  movd xmm1, ecx
  addss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 16], rax
  # 12:51 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 24], rax
  # 12:41 sub
  mov rax, qword ptr [rbp - 16]
  movd xmm0, eax
  mov rcx, qword ptr [rbp - 24]
  movd xmm1, ecx
  subss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 32], rax
  # 12:33 to_bits
  mov rax, qword ptr [rbp - 32]
  mov eax, eax
  mov qword ptr [rbp - 40], rax
  # 12:63 const
  # 12:63 mul
  movabs rax, 4611686018427387904
  movq xmm0, rax
  mov rcx, qword ptr [rbp + 24]
  movq xmm1, rcx
  mulsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 48], rax
  # 12:73 global.get
  mov rax, qword ptr [rip + global.Q]
  mov qword ptr [rbp - 56], rax
  # 12:63 div
  mov rax, qword ptr [rbp - 48]
  movq xmm0, rax
  mov rcx, qword ptr [rbp - 56]
  movq xmm1, rcx
  divsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 64], rax
  # 12:55 to_bits
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rbp - 72], rax
  # 12:27 print
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 12:25 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.rests:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 13:46 const
  # 13:42 rem
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rsp], rax
  mov rax, 1061158912
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rsp + 8], rax
  call rt.floats.rem
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 16], rax
  # 13:34 to_bits
  mov rax, qword ptr [rbp - 16]
  mov eax, eax
  mov qword ptr [rbp - 24], rax
  # 13:65 call
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call fn.a_wide
  mov qword ptr [rbp - 32], rax
  # 13:61 rem
  mov dword ptr [rbp - 4], 4
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.floats.rem
  mov qword ptr [rbp - 40], rax
  # 13:53 to_bits
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rbp - 48], rax
  # 13:28 print
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 13:26 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.a_wide:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 14:28 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rbp - 16], rax
  # 14:28 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.signs:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 15:42 neg
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 2147483648
  xor rax, rcx
  mov qword ptr [rbp - 16], rax
  # 15:34 to_bits
  mov rax, qword ptr [rbp - 16]
  mov eax, eax
  mov qword ptr [rbp - 24], rax
  # 15:55 abs
  mov rax, qword ptr [rbp + 24]
  movabs rcx, 9223372036854775807
  and rax, rcx
  mov qword ptr [rbp - 32], rax
  # 15:47 to_bits
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 40], rax
  # 15:28 print
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 15:26 return
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.whole:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 16:49 round
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rsp], rax
  call rt.floats.near
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 16], rax
  # 16:41 to_bits
  mov rax, qword ptr [rbp - 16]
  mov eax, eax
  mov qword ptr [rbp - 24], rax
  # 16:68 floor
  mov dword ptr [rbp - 4], 8
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.floats.down
  mov qword ptr [rbp - 32], rax
  # 16:60 to_bits
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rbp - 40], rax
  # 16:92 sqrt
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  sqrtss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 48], rax
  # 16:87 ceil
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp - 48]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rsp], rax
  call rt.floats.up
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 56], rax
  # 16:79 to_bits
  mov rax, qword ptr [rbp - 56]
  mov eax, eax
  mov qword ptr [rbp - 64], rax
  # 16:103 round
  # 16:35 print
  mov dword ptr [rbp - 4], 10
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 16:33 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.compares:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 17:41 const
  # 17:37 lt
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  mov rcx, 1065353216
  movd xmm1, ecx
  ucomiss xmm1, xmm0
  seta al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 17:51 const
  # 17:46 ge
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  mov rcx, 1065353216
  movd xmm1, ecx
  ucomiss xmm0, xmm1
  setae al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 17:61 global.get
  mov rax, qword ptr [rip + global.Q]
  mov qword ptr [rbp - 32], rax
  # 17:56 eq
  mov rax, qword ptr [rbp + 24]
  movq xmm0, rax
  mov rcx, qword ptr [rbp - 32]
  movq xmm1, rcx
  ucomisd xmm0, xmm1
  sete al
  setae cl
  movzx eax, al
  movzx ecx, cl
  and rax, rcx
  mov qword ptr [rbp - 40], rax
  # 17:69 global.get
  mov rax, qword ptr [rip + global.Q]
  mov qword ptr [rbp - 48], rax
  # 17:64 ne
  mov rax, qword ptr [rbp + 24]
  movq xmm0, rax
  mov rcx, qword ptr [rbp - 48]
  movq xmm1, rcx
  ucomisd xmm0, xmm1
  setne al
  setb cl
  movzx eax, al
  movzx ecx, cl
  or rax, rcx
  mov qword ptr [rbp - 56], rax
  # 17:77 const
  # 17:72 le
  mov rax, qword ptr [rbp + 24]
  movabs rcx, 4611686018427387904
  movq xmm0, rax
  movq xmm1, rcx
  ucomisd xmm1, xmm0
  setae al
  movzx eax, al
  mov qword ptr [rbp - 64], rax
  # 17:86 const
  # 17:82 gt
  mov rax, qword ptr [rbp + 24]
  movabs rcx, 4611686018427387904
  movq xmm0, rax
  movq xmm1, rcx
  ucomisd xmm0, xmm1
  seta al
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 17:31 print
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.line
  # 17:29 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.conversions:
  push rbp
  mov rbp, rsp
  sub rsp, 128
  mov dword ptr [rbp - 4], 0
  # 19:19 convert
  mov rax, qword ptr [rbp + 24]
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 16], rax
  # 19:11 to_bits
  mov rax, qword ptr [rbp - 16]
  mov eax, eax
  mov qword ptr [rbp - 24], rax
  # 19:28 convert
  mov rax, qword ptr [rbp + 16]
  and rax, 2147483647
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 19:37 convert
  mov rax, qword ptr [rbp + 24]
  shl rax, 1
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 19:54 convert
  mov rax, qword ptr [rbp + 32]
  cvtsi2ss xmm0, rax
  movd eax, xmm0
  mov qword ptr [rbp - 48], rax
  # 19:46 to_bits
  mov rax, qword ptr [rbp - 48]
  mov eax, eax
  mov qword ptr [rbp - 56], rax
  # 19:71 convert
  mov rax, qword ptr [rbp + 40]
  test rax, rax
  js .L1000
  cvtsi2sd xmm0, rax
  jmp .L1001
.L1000:
  mov rcx, rax
  shr rcx, 1
  and rax, 1
  or rax, rcx
  cvtsi2sd xmm0, rax
  addsd xmm0, xmm0
.L1001:
  movq rax, xmm0
  mov qword ptr [rbp - 64], rax
  # 19:63 to_bits
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rbp - 72], rax
  # 19:92 call
  mov dword ptr [rbp - 4], 12
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp], rax
  call fn.yes
  mov qword ptr [rbp - 80], rax
  # 19:88 convert
  mov rax, qword ptr [rbp - 80]
  cvtsi2ss xmm0, rax
  movd eax, xmm0
  mov qword ptr [rbp - 88], rax
  # 19:80 to_bits
  mov rax, qword ptr [rbp - 88]
  mov eax, eax
  mov qword ptr [rbp - 96], rax
  # 19:124 const
  # 19:110 from_bits
  mov rax, 7
  mov eax, eax
  mov qword ptr [rbp - 104], rax
  # 19:102 to_bits
  mov rax, qword ptr [rbp - 104]
  mov eax, eax
  mov qword ptr [rbp - 112], rax
  # 19:5 print
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 18:48 return
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.untyped:
  push rbp
  mov rbp, rsp
  sub rsp, 160
  mov dword ptr [rbp - 4], 0
  # 21:22 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 16], rax
  # 21:26 global.get
  mov rax, qword ptr [rip + global.S]
  mov qword ptr [rbp - 24], rax
  # 21:22 lt
  mov rax, qword ptr [rbp - 16]
  movq xmm0, rax
  mov rcx, qword ptr [rbp - 24]
  movq xmm1, rcx
  ucomisd xmm1, xmm0
  seta al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 21:34 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 40], rax
  # 21:29 convert
  mov rax, qword ptr [rbp - 40]
  shl rax, 1
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 21:50 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 56], rax
  # 21:54 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 64], rax
  # 21:50 mul
  mov rax, qword ptr [rbp - 56]
  movq xmm0, rax
  mov rcx, qword ptr [rbp - 64]
  movq xmm1, rcx
  mulsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 72], rax
  # 21:46 convert
  mov rax, qword ptr [rbp - 72]
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 80], rax
  # 21:38 to_bits
  mov rax, qword ptr [rbp - 80]
  mov eax, eax
  mov qword ptr [rbp - 88], rax
  # 21:71 global.get
  mov rdx, qword ptr [rip + global.I]
  lea rax, [rip + global.I]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 104], rdx
  mov qword ptr [rbp - 96], rax
  # 21:67 convert
  mov rax, qword ptr [rbp - 96]
  mov rdx, qword ptr [rbp - 104]
  mov rcx, rdx
  and rcx, 1
  je .L1002
  cvtsi2sd xmm0, rax
  jmp .L1003
.L1002:
  mov rcx, rax
  shr rcx, 1
  and rax, 1
  or rax, rcx
  cvtsi2sd xmm0, rax
  addsd xmm0, xmm0
.L1003:
  movq rax, xmm0
  mov qword ptr [rbp - 112], rax
  # 21:59 to_bits
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rbp - 120], rax
  # 21:88 global.get
  mov rdx, qword ptr [rip + global.I]
  lea rax, [rip + global.I]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 32
  jne .L1004
  mov rcx, rdx
  and rcx, 1
  je .L1005
  cvtsi2sd xmm0, rax
  jmp .L1006
.L1005:
  mov rcx, rax
  shr rcx, 1
  and rax, 1
  or rax, rcx
  cvtsi2sd xmm0, rax
  addsd xmm0, xmm0
.L1006:
  movq rax, xmm0
  mov qword ptr [rbp - 128], rax
  # 21:92 const
  # 21:88 add
  mov rax, qword ptr [rbp - 128]
  movabs rcx, 4602678819172646912
  movq xmm0, rax
  movq xmm1, rcx
  addsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 136], rax
  # 21:84 convert
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rbp - 144], rax
  # 21:76 to_bits
  mov rax, qword ptr [rbp - 144]
  mov qword ptr [rbp - 152], rax
  # 21:16 print
  mov dword ptr [rbp - 4], 15
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 21:14 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1004:
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp], 19
  call rt.fail.adapt_division
  int3
end.9:
.p2align 4, 0xcc
fn.steps:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 23:17 const
  # 23:5 local.set
  mov rax, 1065353216
  mov qword ptr [rbp - 16], rax
  # 24:14 const
  # 24:14 range
  # 24:5 for
  mov rax, 0
  cmp rax, qword ptr [rbp + 16]
  jge .L1009
.L1007:
  mov qword ptr [rbp - 24], rax
  # 24:28 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 32], rax
  # 24:32 const
  # 24:28 gt
  mov rax, qword ptr [rbp - 32]
  movd xmm0, eax
  mov rcx, 1073741824
  movd xmm1, ecx
  ucomiss xmm0, xmm1
  seta al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 24:25 if
  mov rax, qword ptr [rbp - 40]
  test rax, rax
  je .L1010
  # 24:38 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 56], rax
  # 24:42 const
  # 24:38 div
  mov rax, qword ptr [rbp - 56]
  movd xmm0, eax
  mov rcx, 1077936128
  movd xmm1, ecx
  divss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 64], rax
  # 24:36 yield
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rbp - 48], rax
  jmp .L1011
.L1010:
  # 24:53 match
  mov rax, qword ptr [rbp - 24]
  cmp rax, 0
  je .L1012
  jmp .L1013
  int3
.L1012:
  # 24:68 const
  # 24:68 yield
  mov rax, 1084227584
  mov qword ptr [rbp - 72], rax
  jmp .L1014
.L1013:
  # 24:78 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 80], rax
  # 24:82 const
  # 24:78 add
  mov rax, qword ptr [rbp - 80]
  movd xmm0, eax
  mov rcx, 1065353216
  movd xmm1, ecx
  addss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 88], rax
  # 24:78 yield
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rbp - 72], rax
  jmp .L1014
.L1014:
  # 24:51 yield
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rbp - 48], rax
  jmp .L1011
.L1011:
  # 24:21 local.set
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rbp - 16], rax
  # 24:19 yield
  jmp .L1008
.L1008:
  mov rax, qword ptr [rbp - 24]
  add rax, 1
  cmp rax, qword ptr [rbp + 16]
  jl .L1007
.L1009:
  # 25:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 96], rax
  # 25:5 return
  mov rax, qword ptr [rbp - 96]
  lea rsp, [rbp]
  pop rbp
  ret
end.10:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 29:10 const
  # 29:16 const
  # 29:5 call
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp], 1067450368
  movabs rax, 4613937818241073152
  mov qword ptr [rsp + 8], rax
  call fn.sums
  # 30:11 const
  # 30:17 const
  # 30:5 call
  mov dword ptr [rbp - 4], 17
  movabs rax, 3223322624
  mov qword ptr [rsp], rax
  movabs rax, 4756540486875873280
  mov qword ptr [rsp + 8], rax
  call fn.rests
  # 31:11 const
  # 31:16 const
  # 31:5 call
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp], 0
  movabs rax, 9223372036854775808
  mov qword ptr [rsp + 8], rax
  call fn.signs
  # 32:11 const
  # 32:16 const
  # 32:22 const
  # 32:5 call
  mov dword ptr [rbp - 4], 19
  mov qword ptr [rsp], 1075838976
  movabs rax, 13826050856027422720
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 4
  call fn.whole
  # 33:14 const
  # 33:19 const
  # 33:5 call
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp], 1065353216
  movabs rax, 4619567317775286272
  mov qword ptr [rsp + 8], rax
  call fn.compares
  # 34:17 const
  # 34:22 const
  # 34:29 const
  # 34:33 const
  # 34:5 call
  mov dword ptr [rbp - 4], 21
  mov qword ptr [rsp], 0
  movabs rax, 9094988921128908188
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], -3
  movabs rax, 18446744073709551615
  mov qword ptr [rsp + 24], rax
  call fn.conversions
  # 35:5 call
  mov dword ptr [rbp - 4], 22
  call fn.untyped
  # 36:25 const
  # 36:19 call
  mov dword ptr [rbp - 4], 23
  mov qword ptr [rsp], 5
  call fn.steps
  mov qword ptr [rbp - 16], rax
  # 36:11 to_bits
  mov rax, qword ptr [rbp - 16]
  mov eax, eax
  mov qword ptr [rbp - 24], rax
  # 36:5 print
  mov dword ptr [rbp - 4], 24
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 37:13 const
  # 38:13 const
  # 39:19 adapt
  # 39:23 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 32], rax
  # 39:19 add
  mov rax, 1065353216
  movd xmm0, eax
  mov rcx, qword ptr [rbp - 32]
  movd xmm1, ecx
  addss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 40], rax
  # 39:11 to_bits
  mov rax, qword ptr [rbp - 40]
  mov eax, eax
  mov qword ptr [rbp - 48], rax
  # 39:35 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 56], rax
  # 39:39 adapt
  # 39:35 mul
  mov rax, qword ptr [rbp - 56]
  movd xmm0, eax
  mov rcx, 1077936128
  movd xmm1, ecx
  mulss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 64], rax
  # 39:27 to_bits
  mov rax, qword ptr [rbp - 64]
  mov eax, eax
  mov qword ptr [rbp - 72], rax
  # 39:5 print
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 28:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.11:
.p2align 4, 0xcc
fn.A$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 6:16 const
  # 6:12 call
  mov dword ptr [rbp - 4], 26
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 6:9 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1015
  # 6:21 const
  # 6:19 yield
  movabs rax, 4609434218613702656
  mov qword ptr [rbp - 24], rax
  jmp .L1016
.L1015:
  # 6:34 const
  # 6:32 yield
  movabs rax, 4611686018427387904
  mov qword ptr [rbp - 24], rax
  jmp .L1016
.L1016:
  # 6:9 return
  mov rax, qword ptr [rbp - 24]
  lea rsp, [rbp]
  pop rbp
  ret
end.12:
.p2align 4, 0xcc
fn.I$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 7:16 const
  # 7:12 call
  mov dword ptr [rbp - 4], 27
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 7:9 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1017
  # 7:21 const
  # 7:19 yield
  mov rax, 7
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1018
.L1017:
  # 7:32 const
  # 7:30 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1018
.L1018:
  # 7:9 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.13:
.p2align 4, 0xcc
fn.P$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 8:14 const
  # 8:14 return
  mov rax, 1036831949
  lea rsp, [rbp]
  pop rbp
  ret
end.14:
.p2align 4, 0xcc
fn.Q$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 9:14 global.get
  mov rdx, qword ptr [rip + global.I]
  lea rax, [rip + global.I]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 32
  jne .L1019
  mov rcx, rdx
  and rcx, 1
  je .L1020
  cvtsi2sd xmm0, rax
  jmp .L1021
.L1020:
  mov rcx, rax
  shr rcx, 1
  and rax, 1
  or rax, rcx
  cvtsi2sd xmm0, rax
  addsd xmm0, xmm0
.L1021:
  movq rax, xmm0
  mov qword ptr [rbp - 16], rax
  # 9:14 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  mov dword ptr [rbp - 4], 28
  mov qword ptr [rsp], 14
  call rt.fail.adapt_division
  int3
end.15:
.p2align 4, 0xcc
fn.S$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 10:15 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 16], rax
  # 10:10 sqrt
  mov rax, qword ptr [rbp - 16]
  movq xmm0, rax
  sqrtsd xmm0, xmm0
  movq rax, xmm0
  mov qword ptr [rbp - 24], rax
  # 10:9 neg
  mov rax, qword ptr [rbp - 24]
  movabs rcx, 9223372036854775808
  xor rax, rcx
  mov qword ptr [rbp - 32], rax
  # 10:9 return
  mov rax, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.16:
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.A$20$init
  mov qword ptr [rip + global.A], rax
  call fn.I$20$init
  mov qword ptr [rip + global.I], rdx
  lea rcx, [rip + global.I]
  mov qword ptr [rcx + 8], rax
  call fn.P$20$init
  mov qword ptr [rip + global.P], rax
  call fn.Q$20$init
  mov qword ptr [rip + global.Q], rax
  call fn.S$20$init
  mov qword ptr [rip + global.S], rax
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.A:
  .zero 8
global.I:
  .zero 16
global.P:
  .zero 8
global.Q:
  .zero 8
global.S:
  .zero 8

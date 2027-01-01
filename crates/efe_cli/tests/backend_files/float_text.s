.p2align 4, 0xcc
fn.yes:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 3:30 const
  # 3:26 gt
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  setg al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 3:26 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.constants:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 9:24 const
  # 9:29 const
  # 9:39 const
  # 9:18 print
  mov dword ptr [rbp - 4], 1
  mov qword ptr [rsp], 19
  movabs rax, 4602678819172646912
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  movabs rax, 3223322624
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  movabs rax, 4846369599423283200
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.print.line
  # 9:16 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.parameters:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 10:33 print
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.print.line
  # 10:31 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.labels:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 11:35 const
  # 11:58 const
  # 11:29 print
  mov dword ptr [rbp - 4], 3
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.print.space
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, 3
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 11:27 return
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.globals:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 12:22 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 16], rax
  # 12:25 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 24], rax
  # 12:28 global.get
  mov rax, qword ptr [rip + global.Q]
  mov qword ptr [rbp - 32], rax
  # 12:16 print
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp], 19
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.print.line
  # 12:14 return
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.computed:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 13:41 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 16], rax
  # 13:37 add
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  mov rcx, qword ptr [rbp - 16]
  movd xmm1, ecx
  addss xmm0, xmm1
  movd eax, xmm0
  mov qword ptr [rbp - 24], rax
  # 13:48 const
  # 13:44 mul
  mov rax, qword ptr [rbp + 24]
  movabs rcx, 4611686018427387904
  movq xmm0, rax
  movq xmm1, rcx
  mulsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 32], rax
  # 13:60 const
  # 13:56 gt
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  mov rcx, 1065353216
  movd xmm1, ecx
  ucomiss xmm0, xmm1
  seta al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 13:53 if
  mov rax, qword ptr [rbp - 40]
  test rax, rax
  je .L1000
  # 13:64 yield
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 48], rax
  jmp .L1001
.L1000:
  # 13:77 global.get
  mov rax, qword ptr [rip + global.P]
  mov qword ptr [rbp - 56], rax
  # 13:75 yield
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rbp - 48], rax
  jmp .L1001
.L1001:
  # 13:82 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 64], rax
  # 13:86 const
  # 13:82 mul
  mov rax, qword ptr [rbp - 64]
  movabs rcx, 4611686018427387904
  movq xmm0, rax
  movq xmm1, rcx
  mulsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 72], rax
  # 13:31 print
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov qword ptr [rsp], 19
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 13:29 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.same:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 14:26 return
  mov rax, qword ptr [rbp + 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.meets:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 16:13 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 16], rax
  # 16:17 const
  # 16:13 div
  mov rax, qword ptr [rbp - 16]
  movabs rcx, 4613937818241073152
  movq xmm0, rax
  movq xmm1, rcx
  divsd xmm0, xmm1
  movq rax, xmm0
  mov qword ptr [rbp - 24], rax
  # 17:16 global.get
  mov rax, qword ptr [rip + global.A]
  mov rdx, rax
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov rcx, rax
  and rcx, 2147483647
  cmp rcx, 2139095040
  jne .L1003
  mov rcx, rdx
  shr rcx, 52
  and rcx, 2047
  cmp rcx, 2047
  jne .L1002
.L1003:
  mov qword ptr [rbp - 32], rax
  # 17:11 call
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call fn.same
  mov qword ptr [rbp - 40], rax
  # 17:25 adapt
  mov rax, qword ptr [rbp - 24]
  mov rdx, rax
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov rcx, rax
  and rcx, 2147483647
  cmp rcx, 2139095040
  jne .L1005
  mov rcx, rdx
  shr rcx, 52
  and rcx, 2047
  cmp rcx, 2047
  jne .L1004
.L1005:
  mov qword ptr [rbp - 48], rax
  # 17:20 call
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call fn.same
  mov qword ptr [rbp - 56], rax
  # 17:34 convert
  mov rax, qword ptr [rbp - 24]
  movq xmm0, rax
  cvtsd2ss xmm0, xmm0
  movd eax, xmm0
  mov qword ptr [rbp - 64], rax
  # 17:29 call
  mov dword ptr [rbp - 4], 10
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  call fn.same
  mov qword ptr [rbp - 72], rax
  # 17:5 print
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.f32
  call rt.print.space
  mov qword ptr [rsp], 19
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 15:12 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 13
  call rt.fail.adapt_float
  int3
.L1004:
  mov dword ptr [rbp - 4], 8
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 13
  call rt.fail.adapt_float
  int3
end.8:
.p2align 4, 0xcc
fn.narrow:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 19:35 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  cmp rax, -8
  jl .L1006
  cmp rax, 7
  jg .L1006
  mov qword ptr [rbp - 16], rax
  # 19:42 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movsx rcx, al
  cmp rcx, rax
  jne .L1007
  mov qword ptr [rbp - 24], rax
  # 19:49 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movsx rcx, ax
  cmp rcx, rax
  jne .L1008
  mov qword ptr [rbp - 32], rax
  # 19:57 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1009
  mov qword ptr [rbp - 40], rax
  # 19:65 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  cmp rax, 255
  ja .L1010
  mov qword ptr [rbp - 48], rax
  # 19:72 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  cmp rax, 65535
  ja .L1011
  mov qword ptr [rbp - 56], rax
  # 19:80 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  mov ecx, eax
  cmp rcx, rax
  jne .L1012
  mov qword ptr [rbp - 64], rax
  # 19:29 print
  mov dword ptr [rbp - 4], 19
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
  # 19:27 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1006:
  mov dword ptr [rbp - 4], 12
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 2
  call rt.fail.convert_float
  int3
.L1007:
  mov dword ptr [rbp - 4], 13
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 3
  call rt.fail.convert_float
  int3
.L1008:
  mov dword ptr [rbp - 4], 14
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 4
  call rt.fail.convert_float
  int3
.L1009:
  mov dword ptr [rbp - 4], 15
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 5
  call rt.fail.convert_float
  int3
.L1010:
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 7
  call rt.fail.convert_float
  int3
.L1011:
  mov dword ptr [rbp - 4], 17
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 8
  call rt.fail.convert_float
  int3
.L1012:
  mov dword ptr [rbp - 4], 18
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 9
  call rt.fail.convert_float
  int3
end.9:
.p2align 4, 0xcc
fn.wide:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 20:33 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movabs rcx, 9223372036854775808
  cmp rax, rcx
  jne .L1014
  movabs rcx, 14114281232179134464
  cmp rdx, rcx
  jne .L1013
.L1014:
  mov qword ptr [rbp - 16], rax
  # 20:41 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movabs rcx, 9223372036854775808
  cmp rax, rcx
  jne .L1016
  movabs rcx, 14114281232179134464
  cmp rdx, rcx
  jne .L1015
.L1016:
  mov qword ptr [rbp - 24], rax
  # 20:49 convert
  mov rax, qword ptr [rbp + 16]
  movd xmm0, eax
  cvtss2sd xmm0, xmm0
  movq rax, xmm0
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  test rax, rax
  js .L1018
  jmp .L1019
.L1018:
  movabs rcx, 4890909195324358656
  movq xmm1, rcx
  subsd xmm0, xmm1
  cvttsd2si rax, xmm0
  test rax, rax
  js .L1017
  movabs rcx, 9223372036854775808
  xor rax, rcx
.L1019:
  mov qword ptr [rbp - 32], rax
  # 20:57 convert
  mov rax, qword ptr [rbp + 24]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  test rax, rax
  js .L1021
  jmp .L1022
.L1021:
  movabs rcx, 4890909195324358656
  movq xmm1, rcx
  subsd xmm0, xmm1
  cvttsd2si rax, xmm0
  test rax, rax
  js .L1020
  movabs rcx, 9223372036854775808
  xor rax, rcx
.L1022:
  mov qword ptr [rbp - 40], rax
  # 20:27 print
  mov dword ptr [rbp - 4], 24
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
  # 20:25 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1013:
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 6
  call rt.fail.convert_float
  int3
.L1015:
  mov dword ptr [rbp - 4], 21
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 6
  call rt.fail.convert_float
  int3
.L1017:
  mov dword ptr [rbp - 4], 22
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 10
  call rt.fail.convert_float
  int3
.L1020:
  mov dword ptr [rbp - 4], 23
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 10
  call rt.fail.convert_float
  int3
end.10:
.p2align 4, 0xcc
fn.untyped:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 21:26 global.get
  mov rax, qword ptr [rip + global.A]
  mov qword ptr [rbp - 16], rax
  # 21:22 convert
  mov rax, qword ptr [rbp - 16]
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  movsxd rcx, eax
  cmp rcx, rax
  jne .L1023
  mov qword ptr [rbp - 24], rax
  # 21:33 const
  # 21:30 convert
  movabs rax, 4612811918334230528
  mov rdx, rax
  movq xmm0, rax
  cvttsd2si rax, xmm0
  cmp rax, 255
  ja .L1024
  mov qword ptr [rbp - 32], rax
  # 21:16 print
  mov dword ptr [rbp - 4], 27
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 21:14 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1023:
  mov dword ptr [rbp - 4], 25
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 5
  call rt.fail.convert_float
  int3
.L1024:
  mov dword ptr [rbp - 4], 26
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], 7
  call rt.fail.convert_float
  int3
end.11:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 24:5 call
  mov dword ptr [rbp - 4], 28
  call fn.constants
  # 25:16 const
  # 25:21 const
  # 25:5 call
  mov dword ptr [rbp - 4], 29
  mov qword ptr [rsp], 1036831949
  movabs rax, 4591870180066957722
  mov qword ptr [rsp + 8], rax
  call fn.parameters
  # 26:12 const
  # 26:17 const
  # 26:5 call
  mov dword ptr [rbp - 4], 30
  mov qword ptr [rsp], 1065353216
  movabs rax, 9223372036854775808
  mov qword ptr [rsp + 8], rax
  call fn.labels
  # 27:5 call
  mov dword ptr [rbp - 4], 31
  call fn.globals
  # 28:14 const
  # 28:19 const
  # 28:5 call
  mov dword ptr [rbp - 4], 32
  mov qword ptr [rsp], 1069547520
  movabs rax, 4502148214488346440
  mov qword ptr [rsp + 8], rax
  call fn.computed
  # 29:5 call
  mov dword ptr [rbp - 4], 33
  call fn.meets
  # 30:12 const
  # 30:18 const
  # 30:5 call
  mov dword ptr [rbp - 4], 34
  movabs rax, 3236954112
  mov qword ptr [rsp], rax
  movabs rax, 4641272556916886733
  mov qword ptr [rsp + 8], rax
  call fn.narrow
  # 31:10 const
  # 31:15 const
  # 31:5 call
  mov dword ptr [rbp - 4], 35
  mov qword ptr [rsp], 1328730206
  movabs rax, 4845873199050653696
  mov qword ptr [rsp + 8], rax
  call fn.wide
  # 32:5 call
  mov dword ptr [rbp - 4], 36
  call fn.untyped
  # 23:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.12:
.p2align 4, 0xcc
fn.A$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 5:16 const
  # 5:12 call
  mov dword ptr [rbp - 4], 37
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 5:9 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1025
  # 5:21 const
  # 5:19 yield
  movabs rax, 4609434218613702656
  mov qword ptr [rbp - 24], rax
  jmp .L1026
.L1025:
  # 5:34 const
  # 5:32 yield
  movabs rax, 4611686018427387904
  mov qword ptr [rbp - 24], rax
  jmp .L1026
.L1026:
  # 5:9 return
  mov rax, qword ptr [rbp - 24]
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
  # 6:14 const
  # 6:14 return
  mov rax, 1036831949
  lea rsp, [rbp]
  pop rbp
  ret
end.14:
.p2align 4, 0xcc
fn.Q$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 7:14 const
  # 7:14 return
  movabs rax, 9094988921128908188
  lea rsp, [rbp]
  pop rbp
  ret
end.15:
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
  call fn.P$20$init
  mov qword ptr [rip + global.P], rax
  call fn.Q$20$init
  mov qword ptr [rip + global.Q], rax
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.A:
  .zero 8
global.P:
  .zero 8
global.Q:
  .zero 8

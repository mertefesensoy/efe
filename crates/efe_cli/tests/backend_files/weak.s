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
fn.which:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 4:21 const
  # 4:21 return
  mov rax, 0
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.byte:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 18:19 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 1
  je .L1000
  cmp rax, 255
  ja .L1000
  mov qword ptr [rbp - 16], rax
  # 18:19 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov dword ptr [rbp - 4], 1
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.convert
  int3
end.3:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 672
  mov dword ptr [rbp - 4], 0
  # 21:11 global.get
  mov rdx, qword ptr [rip + global.K]
  lea rax, [rip + global.K]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 24], rdx
  mov qword ptr [rbp - 16], rax
  # 21:14 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 40], rdx
  mov qword ptr [rbp - 32], rax
  # 21:21 global.get
  mov rdx, qword ptr [rip + global.LOW]
  lea rax, [rip + global.LOW]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  # 21:26 global.get
  mov rdx, qword ptr [rip + global.AGAIN]
  lea rax, [rip + global.AGAIN]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 72], rdx
  mov qword ptr [rbp - 64], rax
  # 21:33 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 88], rdx
  mov qword ptr [rbp - 80], rax
  # 21:36 global.get
  mov rax, qword ptr [rip + global.C]
  mov qword ptr [rbp - 96], rax
  # 21:39 global.get
  mov rax, qword ptr [rip + global.T]
  mov qword ptr [rbp - 104], rax
  # 21:42 global.get
  mov rax, qword ptr [rip + global.D]
  mov qword ptr [rbp - 112], rax
  # 21:5 print
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 104]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 22:11 const
  # 22:14 const
  # 22:18 const
  # 22:43 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 128], rdx
  mov qword ptr [rbp - 120], rax
  # 22:53 const
  # 22:5 print
  mov dword ptr [rbp - 4], 3
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, 4
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, -5
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, 18
  mov qword ptr [rsp], rax
  movabs rax, 18446744073709551615
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, 9
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 23:15 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 144], rdx
  mov qword ptr [rbp - 136], rax
  # 23:11 convert
  mov rax, qword ptr [rbp - 136]
  mov rdx, qword ptr [rbp - 144]
  mov rcx, rdx
  and rcx, 1
  je .L1001
  movsx rcx, ax
  cmp rcx, rax
  jne .L1001
  mov qword ptr [rbp - 152], rax
  # 23:23 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 168], rdx
  mov qword ptr [rbp - 160], rax
  # 23:19 convert
  mov rax, qword ptr [rbp - 160]
  mov rdx, qword ptr [rbp - 168]
  mov rcx, rdx
  and rcx, 1
  je .L1002
  mov qword ptr [rbp - 176], rax
  # 23:31 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 192], rdx
  mov qword ptr [rbp - 184], rax
  # 23:27 convert
  mov rax, qword ptr [rbp - 184]
  mov rdx, qword ptr [rbp - 192]
  mov rcx, rdx
  and rcx, 1
  neg rcx
  and rcx, rax
  js .L1003
  mov qword ptr [rbp - 200], rax
  # 23:43 global.get
  mov rdx, qword ptr [rip + global.LOW]
  lea rax, [rip + global.LOW]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 216], rdx
  mov qword ptr [rbp - 208], rax
  # 23:39 convert
  mov rax, qword ptr [rbp - 208]
  mov rdx, qword ptr [rbp - 216]
  mov rcx, rdx
  and rcx, 1
  je .L1004
  mov qword ptr [rbp - 224], rax
  # 23:54 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 240], rdx
  mov qword ptr [rbp - 232], rax
  # 23:49 convert
  mov rax, qword ptr [rbp - 232]
  mov rdx, qword ptr [rbp - 240]
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 248], rax
  # 23:63 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 264], rdx
  mov qword ptr [rbp - 256], rax
  # 23:58 convert
  mov rax, qword ptr [rbp - 256]
  mov rdx, qword ptr [rbp - 264]
  test rax, rax
  setne al
  movzx eax, al
  mov qword ptr [rbp - 272], rax
  # 23:74 global.get
  mov rdx, qword ptr [rip + global.K]
  lea rax, [rip + global.K]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 288], rdx
  mov qword ptr [rbp - 280], rax
  # 23:71 convert
  mov rax, qword ptr [rbp - 280]
  mov rdx, qword ptr [rbp - 288]
  mov rcx, rdx
  and rcx, 1
  je .L1005
  cmp rax, 255
  ja .L1005
  mov qword ptr [rbp - 296], rax
  # 23:5 print
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 176]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 200]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 224]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 248]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 272]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 296]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 24:18 const
  # 24:14 call
  mov dword ptr [rbp - 4], 10
  mov qword ptr [rsp], 0
  call fn.yes
  mov qword ptr [rbp - 304], rax
  # 24:11 if
  mov rax, qword ptr [rbp - 304]
  test rax, rax
  je .L1006
  # 24:23 const
  # 24:21 yield
  mov rax, 8
  mov rdx, 17
  mov qword ptr [rbp - 320], rdx
  mov qword ptr [rbp - 312], rax
  jmp .L1007
.L1006:
  # 24:39 const
  # 24:35 call
  mov dword ptr [rbp - 4], 11
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 328], rax
  # 24:32 if
  mov rax, qword ptr [rbp - 328]
  test rax, rax
  je .L1008
  # 24:44 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 360], rdx
  mov qword ptr [rbp - 352], rax
  # 24:42 yield
  mov rax, qword ptr [rbp - 352]
  mov rdx, qword ptr [rbp - 360]
  mov qword ptr [rbp - 344], rdx
  mov qword ptr [rbp - 336], rax
  jmp .L1009
.L1008:
  # 24:59 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 376], rdx
  mov qword ptr [rbp - 368], rax
  # 24:57 yield
  mov rax, qword ptr [rbp - 368]
  mov rdx, qword ptr [rbp - 376]
  mov qword ptr [rbp - 344], rdx
  mov qword ptr [rbp - 336], rax
  jmp .L1009
.L1009:
  # 24:32 yield
  mov rax, qword ptr [rbp - 336]
  mov rdx, qword ptr [rbp - 344]
  mov qword ptr [rbp - 320], rdx
  mov qword ptr [rbp - 312], rax
  jmp .L1007
.L1007:
  # 24:64 global.get
  mov rax, qword ptr [rip + global.C]
  mov qword ptr [rbp - 384], rax
  # 24:68 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 1
  je .L1010
  cmp rax, 255
  ja .L1010
  mov qword ptr [rbp - 392], rax
  # 24:64 add
  mov rax, qword ptr [rbp - 384]
  add rax, qword ptr [rbp - 392]
  cmp rax, 255
  ja .L1011
  mov qword ptr [rbp - 400], rax
  # 24:71 call
  mov dword ptr [rbp - 4], 14
  call fn.byte
  mov qword ptr [rbp - 408], rax
  # 24:5 print
  mov dword ptr [rbp - 4], 15
  mov rax, qword ptr [rbp - 320]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 312]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.space
  mov rax, qword ptr [rbp - 400]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 408]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 26:24 const
  # 26:20 call
  mov dword ptr [rbp - 4], 16
  mov qword ptr [rsp], 2
  call fn.yes
  mov qword ptr [rbp - 416], rax
  # 26:17 if
  mov rax, qword ptr [rbp - 416]
  test rax, rax
  je .L1012
  # 26:29 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 1
  je .L1014
  mov qword ptr [rbp - 432], rax
  # 26:27 yield
  mov rax, qword ptr [rbp - 432]
  mov qword ptr [rbp - 424], rax
  jmp .L1013
.L1012:
  # 26:40 const
  # 26:38 yield
  mov rax, 7
  mov qword ptr [rbp - 424], rax
  jmp .L1013
.L1013:
  # 27:26 const
  # 27:18 add
  mov rax, qword ptr [rbp - 424]
  movabs rcx, 9223372036854775700
  add rax, rcx
  jo .L1015
  mov qword ptr [rbp - 440], rax
  # 27:5 print
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp - 424]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 440]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 28:18 const
  # 28:14 call
  mov dword ptr [rbp - 4], 20
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 448], rax
  # 28:11 if
  mov rax, qword ptr [rbp - 448]
  test rax, rax
  je .L1016
  # 28:23 global.get
  mov rdx, qword ptr [rip + global.LOW]
  lea rax, [rip + global.LOW]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 480], rdx
  mov qword ptr [rbp - 472], rax
  # 28:21 yield
  mov rax, qword ptr [rbp - 472]
  mov rdx, qword ptr [rbp - 480]
  mov qword ptr [rbp - 464], rdx
  mov qword ptr [rbp - 456], rax
  jmp .L1017
.L1016:
  # 28:36 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 496], rdx
  mov qword ptr [rbp - 488], rax
  # 28:34 yield
  mov rax, qword ptr [rbp - 488]
  mov rdx, qword ptr [rbp - 496]
  mov qword ptr [rbp - 464], rdx
  mov qword ptr [rbp - 456], rax
  jmp .L1017
.L1017:
  # 28:5 print
  mov dword ptr [rbp - 4], 21
  mov rax, qword ptr [rbp - 464]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 456]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 29:8 call
  mov dword ptr [rbp - 4], 22
  call fn.which
  mov qword ptr [rbp - 504], rax
  # 29:19 const
  # 29:8 eq
  mov rax, qword ptr [rbp - 504]
  cmp rax, 4
  sete al
  movzx eax, al
  mov qword ptr [rbp - 512], rax
  # 29:5 if
  mov rax, qword ptr [rbp - 512]
  test rax, rax
  je .L1018
  # 29:40 const
  # 29:36 call
  mov dword ptr [rbp - 4], 23
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 520], rax
  # 29:33 if
  mov rax, qword ptr [rbp - 520]
  test rax, rax
  je .L1020
  # 29:45 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 552], rdx
  mov qword ptr [rbp - 544], rax
  # 29:43 yield
  mov rax, qword ptr [rbp - 544]
  mov rdx, qword ptr [rbp - 552]
  mov qword ptr [rbp - 536], rdx
  mov qword ptr [rbp - 528], rax
  jmp .L1021
.L1020:
  # 29:60 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 568], rdx
  mov qword ptr [rbp - 560], rax
  # 29:58 yield
  mov rax, qword ptr [rbp - 560]
  mov rdx, qword ptr [rbp - 568]
  mov qword ptr [rbp - 536], rdx
  mov qword ptr [rbp - 528], rax
  jmp .L1021
.L1021:
  # 29:29 convert
  mov rax, qword ptr [rbp - 528]
  mov rdx, qword ptr [rbp - 536]
  mov rcx, rdx
  and rcx, 1
  je .L1022
  mov qword ptr [rbp - 576], rax
  # 29:23 print
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 576]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 29:21 yield
  jmp .L1019
.L1018:
  # 29:5 yield
  jmp .L1019
.L1019:
  # 30:8 call
  mov dword ptr [rbp - 4], 26
  call fn.which
  mov qword ptr [rbp - 584], rax
  # 30:19 const
  # 30:8 eq
  mov rax, qword ptr [rbp - 584]
  cmp rax, 5
  sete al
  movzx eax, al
  mov qword ptr [rbp - 592], rax
  # 30:5 if
  mov rax, qword ptr [rbp - 592]
  test rax, rax
  je .L1023
  # 30:33 global.get
  mov rdx, qword ptr [rip + global.LOW]
  lea rax, [rip + global.LOW]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 608], rdx
  mov qword ptr [rbp - 600], rax
  # 30:29 convert
  mov rax, qword ptr [rbp - 600]
  mov rdx, qword ptr [rbp - 608]
  mov rcx, rdx
  and rcx, 1
  neg rcx
  and rcx, rax
  js .L1025
  mov qword ptr [rbp - 616], rax
  # 30:23 print
  mov dword ptr [rbp - 4], 28
  mov rax, qword ptr [rbp - 616]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 30:21 yield
  jmp .L1024
.L1023:
  # 30:5 yield
  jmp .L1024
.L1024:
  # 31:14 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 632], rdx
  mov qword ptr [rbp - 624], rax
  # 31:11 convert
  mov rax, qword ptr [rbp - 624]
  mov rdx, qword ptr [rbp - 632]
  mov rcx, rdx
  and rcx, 1
  je .L1026
  movsx rcx, al
  cmp rcx, rax
  jne .L1026
  mov qword ptr [rbp - 640], rax
  # 31:18 const
  # 31:5 print
  mov dword ptr [rbp - 4], 30
  mov rax, qword ptr [rbp - 640]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  # 20:11 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1001:
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 4
  call rt.fail.convert
  int3
.L1002:
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 6
  call rt.fail.convert
  int3
.L1003:
  mov dword ptr [rbp - 4], 6
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 10
  call rt.fail.convert
  int3
.L1004:
  mov dword ptr [rbp - 4], 7
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 6
  call rt.fail.convert
  int3
.L1005:
  mov dword ptr [rbp - 4], 8
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.convert
  int3
.L1010:
  mov dword ptr [rbp - 4], 12
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.convert
  int3
.L1011:
  mov dword ptr [rbp - 4], 13
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 16], 7
  call rt.fail.small
  int3
.L1014:
  mov dword ptr [rbp - 4], 17
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 6
  call rt.fail.convert
  int3
.L1015:
  mov dword ptr [rbp - 4], 18
  mov rax, qword ptr [rbp - 424]
  mov qword ptr [rsp], rax
  movabs rax, 9223372036854775700
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
.L1022:
  mov dword ptr [rbp - 4], 24
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 6
  call rt.fail.convert
  int3
.L1025:
  mov dword ptr [rbp - 4], 27
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 10
  call rt.fail.convert
  int3
.L1026:
  mov dword ptr [rbp - 4], 29
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.convert
  int3
end.4:
.p2align 4, 0xcc
fn.K$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 7:9 const
  # 7:9 return
  mov rax, 12
  mov rdx, 17
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.LARGE$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 8:20 const
  # 8:16 call
  mov dword ptr [rbp - 4], 31
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 8:13 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1027
  # 8:25 const
  # 8:23 yield
  movabs rax, 18446744073709551615
  mov rdx, 18
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1028
.L1027:
  # 8:55 const
  # 8:53 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1028
.L1028:
  # 8:13 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.LOW$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 9:18 const
  # 9:14 call
  mov dword ptr [rbp - 4], 32
  mov qword ptr [rsp], 1
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 9:11 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1029
  # 9:23 const
  # 9:21 yield
  movabs rax, -9223372036854775808
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1030
.L1029:
  # 9:53 const
  # 9:51 yield
  mov rax, 1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1030
.L1030:
  # 9:11 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.AGAIN$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 10:20 const
  # 10:16 call
  mov dword ptr [rbp - 4], 33
  mov qword ptr [rsp], 0
  call fn.yes
  mov qword ptr [rbp - 16], rax
  # 10:13 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1031
  # 10:25 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 48], rdx
  mov qword ptr [rbp - 40], rax
  # 10:23 yield
  mov rax, qword ptr [rbp - 40]
  mov rdx, qword ptr [rbp - 48]
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1032
.L1031:
  # 10:40 global.get
  mov rdx, qword ptr [rip + global.LOW]
  lea rax, [rip + global.LOW]
  mov rax, qword ptr [rax + 8]
  mov qword ptr [rbp - 64], rdx
  mov qword ptr [rbp - 56], rax
  # 10:38 yield
  mov rax, qword ptr [rbp - 56]
  mov rdx, qword ptr [rbp - 64]
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1032
.L1032:
  # 10:13 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.S$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 11:15 call
  mov dword ptr [rbp - 4], 34
  call fn.which
  mov qword ptr [rbp - 16], rax
  # 11:9 match
  mov rax, qword ptr [rbp - 16]
  cmp rax, 1
  je .L1033
  cmp rax, 2
  je .L1033
  cmp rax, 3
  je .L1034
  jmp .L1035
  int3
.L1033:
  # 11:34 const
  # 11:34 yield
  mov rax, 200
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1036
.L1034:
  # 11:44 const
  # 11:44 yield
  mov rax, -1
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1036
.L1035:
  # 11:53 const
  # 11:53 yield
  mov rax, 100
  mov rdx, 17
  mov qword ptr [rbp - 32], rdx
  mov qword ptr [rbp - 24], rax
  jmp .L1036
.L1036:
  # 11:9 return
  mov rax, qword ptr [rbp - 24]
  mov rdx, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.C$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 14:13 const
  # 14:13 return
  mov rax, 7
  lea rsp, [rbp]
  pop rbp
  ret
end.10:
.p2align 4, 0xcc
fn.T$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 15:14 global.get
  mov rdx, qword ptr [rip + global.LARGE]
  lea rax, [rip + global.LARGE]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 1
  neg rcx
  and rcx, rax
  js .L1037
  mov qword ptr [rbp - 16], rax
  # 15:14 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1037:
  mov dword ptr [rbp - 4], 35
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 10
  call rt.fail.convert
  int3
end.11:
.p2align 4, 0xcc
fn.D$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 16:13 global.get
  mov rdx, qword ptr [rip + global.S]
  lea rax, [rip + global.S]
  mov rax, qword ptr [rax + 8]
  mov rcx, rdx
  and rcx, 1
  je .L1038
  movsx rcx, al
  cmp rcx, rax
  jne .L1038
  mov qword ptr [rbp - 16], rax
  # 16:13 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1038:
  mov dword ptr [rbp - 4], 36
  mov qword ptr [rsp], rdx
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 3
  call rt.fail.convert
  int3
end.12:
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.K$20$init
  mov qword ptr [rip + global.K], rdx
  lea rcx, [rip + global.K]
  mov qword ptr [rcx + 8], rax
  call fn.LARGE$20$init
  mov qword ptr [rip + global.LARGE], rdx
  lea rcx, [rip + global.LARGE]
  mov qword ptr [rcx + 8], rax
  call fn.LOW$20$init
  mov qword ptr [rip + global.LOW], rdx
  lea rcx, [rip + global.LOW]
  mov qword ptr [rcx + 8], rax
  call fn.AGAIN$20$init
  mov qword ptr [rip + global.AGAIN], rdx
  lea rcx, [rip + global.AGAIN]
  mov qword ptr [rcx + 8], rax
  call fn.S$20$init
  mov qword ptr [rip + global.S], rdx
  lea rcx, [rip + global.S]
  mov qword ptr [rcx + 8], rax
  call fn.C$20$init
  mov qword ptr [rip + global.C], rax
  call fn.T$20$init
  mov qword ptr [rip + global.T], rax
  call fn.D$20$init
  mov qword ptr [rip + global.D], rax
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.K:
  .zero 16
global.LARGE:
  .zero 16
global.LOW:
  .zero 16
global.AGAIN:
  .zero 16
global.S:
  .zero 16
global.C:
  .zero 8
global.T:
  .zero 8
global.D:
  .zero 8

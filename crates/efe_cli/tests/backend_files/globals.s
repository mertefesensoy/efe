.p2align 4, 0xcc
fn.seven:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 3:30 print
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1000
  sub dword ptr [rax], 1   # count
  jne .L1000
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1000:
  # 3:43 const
  # 3:43 return
  mov rax, 7
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.print_all:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 11:33 global.get
  mov rax, qword ptr [rip + global.FIRST]
  mov qword ptr [rbp - 16], rax
  # 11:40 global.get
  mov rax, qword ptr [rip + global.$3b1$]
  mov qword ptr [rbp - 24], rax
  # 11:43 global.get
  mov rax, qword ptr [rip + global.BIG]
  mov qword ptr [rbp - 32], rax
  # 11:24 print
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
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
  call rt.print.boolean
  call rt.print.line
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1001
  sub dword ptr [rax], 1   # count
  jne .L1001
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1001:
  # 11:22 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 14:19 global.get
  # 15:20 global.get
  mov rax, qword ptr [rip + global.FIRST]
  mov qword ptr [rbp - 16], rax
  # 15:28 const
  # 15:20 add
  mov rax, qword ptr [rbp - 16]
  add rax, 1
  jo .L1002
  mov qword ptr [rbp - 24], rax
  # 15:35 global.get
  mov rax, qword ptr [rip + global.NAME]
  cmp dword ptr [rax], 0   # count
  jle .L1003
  add dword ptr [rax], 1   # count
.L1003:
  mov qword ptr [rbp - 32], rax
  # 15:5 print
  mov dword ptr [rbp - 4], 4
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1004
  sub dword ptr [rax], 1   # count
  jne .L1004
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1004:
  # 13:11 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.add_i64
  int3
end.3:
.p2align 4, 0xcc
fn.FIRST$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 5:19 const
  # 5:13 call
  mov dword ptr [rbp - 4], 5
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call fn.seven
  mov qword ptr [rbp - 16], rax
  # 5:13 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.$3b1$$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 6:13 const
  # 6:13 return
  mov rax, 200
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.BIG$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 7:11 global.get
  mov rax, qword ptr [rip + global.FIRST]
  mov qword ptr [rbp - 16], rax
  # 7:19 const
  # 7:11 gt
  mov rax, qword ptr [rbp - 16]
  cmp rax, 3
  setg al
  movzx eax, al
  mov qword ptr [rbp - 24], rax
  # 7:11 if
  mov rax, qword ptr [rbp - 24]
  test rax, rax
  je .L1005
  # 7:24 global.get
  mov rax, qword ptr [rip + global.$3b1$]
  mov qword ptr [rbp - 40], rax
  # 7:29 const
  # 7:24 eq
  mov rax, qword ptr [rbp - 40]
  cmp rax, 200
  sete al
  movzx eax, al
  mov qword ptr [rbp - 48], rax
  # 7:24 yield
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rbp - 32], rax
  jmp .L1006
.L1005:
  # 7:11 const
  # 7:11 yield
  mov rax, 0
  mov qword ptr [rbp - 32], rax
  jmp .L1006
.L1006:
  # 7:11 return
  mov rax, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.NAME$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 8:12 const
  # 8:12 return
  lea rax, [rip + str.3]
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.NOTHING$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 9:25 global.get
  mov rax, qword ptr [rip + global.NAME]
  cmp dword ptr [rax], 0   # count
  jle .L1007
  add dword ptr [rax], 1   # count
.L1007:
  mov qword ptr [rbp - 16], rax
  # 9:15 call
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call fn.print_all
  # 9:15 return
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
_start:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov qword ptr [rip + rt.raw.top], rbp
  mov dword ptr [rip + rt.raw.calls], -1
  call rt.start.begin
  call fn.FIRST$20$init
  mov qword ptr [rip + global.FIRST], rax
  call fn.$3b1$$20$init
  mov qword ptr [rip + global.$3b1$], rax
  call fn.BIG$20$init
  mov qword ptr [rip + global.BIG], rax
  call fn.NAME$20$init
  mov qword ptr [rip + global.NAME], rax
  call fn.NOTHING$20$init
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.FIRST:
  .zero 8
global.$3b1$:
  .zero 8
global.BIG:
  .zero 8
global.NAME:
  .zero 8

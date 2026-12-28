.p2align 4, 0xcc
fn.add:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 2:5 add
  mov rax, qword ptr [rbp + 16]
  add rax, qword ptr [rbp + 24]
  jo .L1000
  mov qword ptr [rbp - 16], rax
  # 2:5 return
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
fn.which:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 5:21 const
  # 5:21 return
  mov rax, 0
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 8:11 const
  # 8:23 const
  # 8:26 const
  # 8:19 call
  mov dword ptr [rbp - 4], 2
  mov qword ptr [rsp], 2
  mov qword ptr [rsp + 8], 3
  call fn.add
  mov qword ptr [rbp - 16], rax
  # 8:5 print
  mov dword ptr [rbp - 4], 3
  lea rax, [rip + str.1]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 9:8 call
  mov dword ptr [rbp - 4], 4
  call fn.which
  mov qword ptr [rbp - 24], rax
  # 9:19 const
  # 9:8 eq
  mov rax, qword ptr [rbp - 24]
  cmp rax, 1
  sete al
  movzx eax, al
  mov qword ptr [rbp - 32], rax
  # 9:5 if
  mov rax, qword ptr [rbp - 32]
  test rax, rax
  je .L1001
  # 9:29 const
  # 9:44 const
  # 9:65 const
  # 9:40 call
  mov dword ptr [rbp - 4], 5
  movabs rax, 9223372036854775807
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call fn.add
  mov qword ptr [rbp - 40], rax
  # 9:23 print
  mov dword ptr [rbp - 4], 6
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.3]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 9:21 yield
  jmp .L1002
.L1001:
  # 9:5 yield
  jmp .L1002
.L1002:
  # 9:5 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:

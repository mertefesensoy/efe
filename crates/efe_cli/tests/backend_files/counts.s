.p2align 4, 0xcc
fn.nothing:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L1000
  # 1:14 return
  sub dword ptr [rip + rt.raw.calls], 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  call rt.fail.calls
  int3
end.1:
.p2align 4, 0xcc
fn.down:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L1001
  # 4:13 const
  # 4:8 eq
  mov rax, qword ptr [rbp + 16]
  cmp rax, 0
  sete al
  movzx eax, al
  mov qword ptr [rbp - 16], rax
  # 4:5 if
  mov rax, qword ptr [rbp - 16]
  test rax, rax
  je .L1002
  # 5:16 const
  # 5:9 return
  mov rax, 7
  sub dword ptr [rip + rt.raw.calls], 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1002:
  # 4:5 yield
  jmp .L1003
.L1003:
  # 7:14 const
  # 7:10 sub
  mov rax, qword ptr [rbp + 16]
  sub rax, 1
  jo .L1004
  mov qword ptr [rbp - 24], rax
  # 7:5 call
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call fn.down
  mov qword ptr [rbp - 32], rax
  # 7:5 return
  mov rax, qword ptr [rbp - 32]
  sub dword ptr [rip + rt.raw.calls], 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1001:
  call rt.fail.calls
  int3
.L1004:
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.sub_i64
  int3
end.2:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L1005
  # 11:5 call
  mov dword ptr [rbp - 4], 3
  call fn.nothing
  # 12:16 const
  # 12:11 call
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp], 3
  call fn.down
  mov qword ptr [rbp - 16], rax
  # 12:5 print
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 10:11 return
  sub dword ptr [rip + rt.raw.calls], 1
  lea rsp, [rbp]
  pop rbp
  ret
.L1005:
  call rt.fail.calls
  int3
end.3:

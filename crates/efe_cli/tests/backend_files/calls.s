.p2align 4, 0xcc
fn.geo.shapes.area:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 1:40 const
  # 1:33 add
  mov rax, qword ptr [rbp + 16]
  movabs rcx, 2147483648
  add rax, rcx
  jo .L1000
  mov qword ptr [rbp - 16], rax
  # 1:33 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
.L1000:
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  movabs rax, 2147483648
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
end.0:
.p2align 4, 0xcc
fn.nothing:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 3:14 return
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.gr$f6$$df$e:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 5:35 return
  mov rax, qword ptr [rbp + 24]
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
  # 8:5 call
  mov dword ptr [rbp - 4], 2
  call fn.nothing
  # 9:11 const
  # 9:23 const
  # 9:5 call
  mov dword ptr [rbp - 4], 3
  mov qword ptr [rsp], 2147483647
  movabs rax, 2147483648
  mov qword ptr [rsp + 8], rax
  call fn.gr$f6$$df$e
  mov qword ptr [rbp - 16], rax
  # 10:11 const
  # 10:24 const
  # 10:5 call
  mov dword ptr [rbp - 4], 4
  mov qword ptr [rsp], -2147483648
  movabs rax, -2147483649
  mov qword ptr [rsp + 8], rax
  call fn.gr$f6$$df$e
  mov qword ptr [rbp - 24], rax
  # 11:23 const
  # 11:11 call
  mov dword ptr [rbp - 4], 5
  mov qword ptr [rsp], 7
  call fn.geo.shapes.area
  mov qword ptr [rbp - 32], rax
  # 11:5 print
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 7:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:

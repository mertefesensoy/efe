.p2align 4, 0xcc
fn.f4080:
  push rbp
  mov rbp, rsp
  sub rsp, 4080
  mov dword ptr [rbp - 4], 0
  # 1:12 return
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.f4081:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  sub rsp, 4096
  mov dword ptr [rbp - 4], 0
  # 2:12 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.f4096:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  sub rsp, 4096
  mov dword ptr [rbp - 4], 0
  # 3:12 return
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.f8176:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  sub rsp, 8176
  mov dword ptr [rbp - 4], 0
  # 4:12 return
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.f8192:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  mov dword ptr [rbp - 8192], eax
  sub rsp, 8192
  mov dword ptr [rbp - 4], 0
  # 5:12 return
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.f32768:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  mov dword ptr [rbp - 8192], eax
  mov dword ptr [rbp - 12288], eax
  mov dword ptr [rbp - 16384], eax
  mov dword ptr [rbp - 20480], eax
  mov dword ptr [rbp - 24576], eax
  mov dword ptr [rbp - 28672], eax
  mov dword ptr [rbp - 32768], eax
  sub rsp, 32768
  mov dword ptr [rbp - 4], 0
  # 6:13 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.f36848:
  push rbp
  mov rbp, rsp
  mov dword ptr [rbp - 4096], eax
  mov dword ptr [rbp - 8192], eax
  mov dword ptr [rbp - 12288], eax
  mov dword ptr [rbp - 16384], eax
  mov dword ptr [rbp - 20480], eax
  mov dword ptr [rbp - 24576], eax
  mov dword ptr [rbp - 28672], eax
  mov dword ptr [rbp - 32768], eax
  sub rsp, 36848
  mov dword ptr [rbp - 4], 0
  # 7:13 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.f36864:
  push rbp
  mov rbp, rsp
  mov rcx, rbp
  lea rax, [rbp - 36864]
.L1000:
  sub rcx, 4096
  mov dword ptr [rcx], eax   # plain
  cmp rcx, rax
  jne .L1000
  sub rsp, 36864
  mov dword ptr [rbp - 4], 0
  # 8:13 return
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.f65968:
  push rbp
  mov rbp, rsp
  mov rcx, rbp
  lea rax, [rbp - 65536]
.L1001:
  sub rcx, 4096
  mov dword ptr [rcx], eax   # plain
  cmp rcx, rax
  jne .L1001
  sub rsp, 65968
  mov dword ptr [rbp - 4], 0
  # 9:13 return
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 10:13 call
  mov dword ptr [rbp - 4], 1
  call fn.f4080
  # 10:22 call
  mov dword ptr [rbp - 4], 2
  call fn.f4081
  # 10:31 call
  mov dword ptr [rbp - 4], 3
  call fn.f4096
  # 10:40 call
  mov dword ptr [rbp - 4], 4
  call fn.f8176
  # 10:49 call
  mov dword ptr [rbp - 4], 5
  call fn.f8192
  # 10:58 call
  mov dword ptr [rbp - 4], 6
  call fn.f32768
  # 10:68 call
  mov dword ptr [rbp - 4], 7
  call fn.f36848
  # 10:78 call
  mov dword ptr [rbp - 4], 8
  call fn.f36864
  # 10:88 call
  mov dword ptr [rbp - 4], 9
  call fn.f65968
  # 10:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.10:

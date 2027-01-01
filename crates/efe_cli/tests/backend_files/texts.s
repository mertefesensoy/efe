.p2align 4, 0xcc
fn.joined:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 7:36 add
  mov dword ptr [rbp - 4], 1
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp + 24]
  cmp dword ptr [rax], 0   # count
  jle .L1000
  sub dword ptr [rax], 1   # count
  jne .L1000
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1000:
  # 7:36 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.doubled:
  push rbp
  mov rbp, rsp
  sub rsp, 32
  mov dword ptr [rbp - 4], 0
  # 10:29 add
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1001
  add dword ptr [rax], 1   # count
.L1001:
  mov dword ptr [rbp - 4], 2
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1002
  sub dword ptr [rax], 1   # count
  jne .L1002
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1002:
  # 10:29 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.first:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  mov rax, qword ptr [rbp + 24]
  cmp dword ptr [rax], 0   # count
  jle .L1003
  sub dword ptr [rax], 1   # count
  jne .L1003
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1003:
  # 13:35 return
  mov rax, qword ptr [rbp + 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.sizes:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 16:13 len
  mov rax, qword ptr [rbp + 16]
  mov rax, qword ptr [rax + 16]
  mov qword ptr [rbp - 16], rax
  # 17:14 len
  mov rax, qword ptr [rbp + 16]
  mov rax, qword ptr [rax + 16]
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1004
  sub dword ptr [rax], 1   # count
  jne .L1004
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1004:
  # 17:23 const
  # 17:14 add
  mov rax, qword ptr [rbp - 24]
  add rax, 1
  jo .L1005
  mov qword ptr [rbp - 32], rax
  # 17:34 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1006
  add dword ptr [rax], 1   # count
.L1006:
  mov qword ptr [rbp - 40], rax
  # 17:30 len
  mov rax, qword ptr [rbp - 40]
  mov rax, qword ptr [rax + 16]
  mov rdx, 17
  mov qword ptr [rbp - 56], rdx
  mov qword ptr [rbp - 48], rax
  mov rax, qword ptr [rbp - 40]
  cmp dword ptr [rax], 0   # count
  jle .L1007
  sub dword ptr [rax], 1   # count
  jne .L1007
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1007:
  # 17:5 print
  mov dword ptr [rbp - 4], 4
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.print.line
  # 15:18 return
  lea rsp, [rbp]
  pop rbp
  ret
.L1005:
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  call rt.fail.add_i64
  int3
end.4:
.p2align 4, 0xcc
fn.bytes:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 20:42 index
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 5
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 16], rax
  call rt.offsets.byte
  mov qword ptr [rbp - 16], rax
  # 20:48 index
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 10
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp + 16], rax
  call rt.offsets.byte
  mov qword ptr [rbp - 24], rax
  # 20:56 const
  # 20:54 index
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 17
  mov qword ptr [rsp + 8], rax
  mov rax, 0
  mov qword ptr [rsp + 16], rax
  call rt.offsets.byte
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1008
  sub dword ptr [rax], 1   # count
  jne .L1008
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1008:
  # 20:36 print
  mov dword ptr [rbp - 4], 8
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
  call rt.print.line
  # 20:34 return
  lea rsp, [rbp]
  pop rbp
  ret
end.5:
.p2align 4, 0xcc
fn.slices:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 23:44 range
  # 23:42 index
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 7
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 16], rax
  mov rax, 6
  mov qword ptr [rsp + 24], rax
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp + 32], rax
  call rt.texts.slice
  mov qword ptr [rbp - 16], rax
  # 23:53 range
  # 23:51 index
  mov dword ptr [rbp - 4], 10
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 6
  mov qword ptr [rsp + 8], rax
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp + 16], rax
  mov rax, 0
  mov qword ptr [rsp + 24], rax
  mov rax, 0
  mov qword ptr [rsp + 32], rax
  call rt.texts.slice
  mov qword ptr [rbp - 24], rax
  # 23:61 range
  # 23:59 index
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 0
  mov qword ptr [rsp + 8], rax
  mov rax, 0
  mov qword ptr [rsp + 16], rax
  mov rax, 7
  mov qword ptr [rsp + 24], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 32], rax
  call rt.texts.slice
  mov qword ptr [rbp - 32], rax
  # 23:69 const
  # 23:72 const
  # 23:69 range
  # 23:67 index
  mov dword ptr [rbp - 4], 12
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 17
  mov qword ptr [rsp + 8], rax
  mov rax, 1
  mov qword ptr [rsp + 16], rax
  mov rax, 17
  mov qword ptr [rsp + 24], rax
  mov rax, 3
  mov qword ptr [rsp + 32], rax
  call rt.texts.slice
  mov qword ptr [rbp - 40], rax
  # 23:78 range
  # 23:76 index
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, 0
  mov qword ptr [rsp + 8], rax
  mov rax, 0
  mov qword ptr [rsp + 16], rax
  mov rax, 0
  mov qword ptr [rsp + 24], rax
  mov rax, 0
  mov qword ptr [rsp + 32], rax
  call rt.texts.slice
  mov qword ptr [rbp - 48], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1009
  sub dword ptr [rax], 1   # count
  jne .L1009
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1009:
  # 23:36 print
  mov dword ptr [rbp - 4], 14
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1010
  sub dword ptr [rax], 1   # count
  jne .L1010
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1010:
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1011
  sub dword ptr [rax], 1   # count
  jne .L1011
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1011:
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1012
  sub dword ptr [rax], 1   # count
  jne .L1012
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1012:
  mov rax, qword ptr [rbp - 40]
  cmp dword ptr [rax], 0   # count
  jle .L1013
  sub dword ptr [rax], 1   # count
  jne .L1013
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1013:
  mov rax, qword ptr [rbp - 48]
  cmp dword ptr [rax], 0   # count
  jle .L1014
  sub dword ptr [rax], 1   # count
  jne .L1014
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1014:
  # 23:34 return
  lea rsp, [rbp]
  pop rbp
  ret
end.6:
.p2align 4, 0xcc
fn.compared:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 25:37 eq
  mov dword ptr [rbp - 4], 15
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  mov qword ptr [rbp - 16], rax
  # 25:45 ne
  mov dword ptr [rbp - 4], 16
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  xor rax, 1
  mov qword ptr [rbp - 24], rax
  # 25:53 lt
  mov dword ptr [rbp - 4], 17
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.strings.less
  mov qword ptr [rbp - 32], rax
  # 25:60 le
  mov dword ptr [rbp - 4], 18
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.strings.less
  xor rax, 1
  mov qword ptr [rbp - 40], rax
  # 25:68 gt
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.strings.less
  mov qword ptr [rbp - 48], rax
  # 25:75 ge
  mov dword ptr [rbp - 4], 20
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.strings.less
  xor rax, 1
  mov qword ptr [rbp - 56], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1015
  sub dword ptr [rax], 1   # count
  jne .L1015
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1015:
  mov rax, qword ptr [rbp + 24]
  cmp dword ptr [rax], 0   # count
  jle .L1016
  sub dword ptr [rax], 1   # count
  jne .L1016
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1016:
  # 25:31 print
  mov dword ptr [rbp - 4], 21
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
  # 25:29 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.number:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 28:5 match
  mov dword ptr [rbp - 4], 22
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.1]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  test rax, rax
  jne .L1017
  mov dword ptr [rbp - 4], 22
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.2]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  test rax, rax
  jne .L1017
  mov dword ptr [rbp - 4], 22
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  test rax, rax
  jne .L1018
  mov dword ptr [rbp - 4], 22
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp + 8], rax
  call rt.strings.equal
  test rax, rax
  jne .L1019
  jmp .L1020
  int3
.L1017:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1022
  sub dword ptr [rax], 1   # count
  jne .L1022
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1022:
  # 29:27 const
  # 29:27 yield
  mov rax, 1
  mov qword ptr [rbp - 16], rax
  jmp .L1021
.L1018:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1023
  sub dword ptr [rax], 1   # count
  jne .L1023
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1023:
  # 30:18 const
  # 30:18 yield
  mov rax, 2
  mov qword ptr [rbp - 16], rax
  jmp .L1021
.L1019:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1024
  sub dword ptr [rax], 1   # count
  jne .L1024
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1024:
  # 31:15 const
  # 31:15 yield
  mov rax, 0
  mov qword ptr [rbp - 16], rax
  jmp .L1021
.L1020:
  # 32:14 len
  mov rax, qword ptr [rbp + 16]
  mov rax, qword ptr [rax + 16]
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1025
  sub dword ptr [rax], 1   # count
  jne .L1025
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1025:
  # 32:14 yield
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 16], rax
  jmp .L1021
.L1021:
  # 28:5 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.8:
.p2align 4, 0xcc
fn.either:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 37:45 if
  mov rax, qword ptr [rbp + 32]
  test rax, rax
  je .L1026
  mov rax, qword ptr [rbp + 24]
  cmp dword ptr [rax], 0   # count
  jle .L1028
  sub dword ptr [rax], 1   # count
  jne .L1028
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1028:
  # 37:50 yield
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  jmp .L1027
.L1026:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1029
  sub dword ptr [rax], 1   # count
  jne .L1029
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1029:
  # 37:63 const
  # 37:63 add
  mov dword ptr [rbp - 4], 23
  lea rax, [rip + str.5]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 24]
  cmp dword ptr [rax], 0   # count
  jle .L1030
  sub dword ptr [rax], 1   # count
  jne .L1030
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1030:
  # 37:61 yield
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 16], rax
  jmp .L1027
.L1027:
  # 37:45 return
  mov rax, qword ptr [rbp - 16]
  lea rsp, [rbp]
  pop rbp
  ret
end.9:
.p2align 4, 0xcc
fn.until:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 41:5 local.set
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1031
  add dword ptr [rax], 1   # count
.L1031:
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  # 42:5 while
.L1032:
  # 42:15 local.get
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1034
  add dword ptr [rax], 1   # count
.L1034:
  mov qword ptr [rbp - 24], rax
  # 42:11 len
  mov rax, qword ptr [rbp - 24]
  mov rax, qword ptr [rax + 16]
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1035
  sub dword ptr [rax], 1   # count
  jne .L1035
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1035:
  # 42:11 lt
  mov rax, qword ptr [rbp - 32]
  cmp rax, qword ptr [rbp + 24]
  setl al
  movzx eax, al
  mov qword ptr [rbp - 40], rax
  # 42:11 condition
  mov rax, qword ptr [rbp - 40]
  test rax, rax
  je .L1033
  # 43:12 local.get
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1036
  add dword ptr [rax], 1   # count
.L1036:
  mov qword ptr [rbp - 48], rax
  # 43:14 const
  # 43:12 index
  mov dword ptr [rbp - 4], 24
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  mov rax, 17
  mov qword ptr [rsp + 8], rax
  mov rax, 0
  mov qword ptr [rsp + 16], rax
  call rt.offsets.byte
  mov qword ptr [rbp - 56], rax
  mov rax, qword ptr [rbp - 48]
  cmp dword ptr [rax], 0   # count
  jle .L1037
  sub dword ptr [rax], 1   # count
  jne .L1037
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1037:
  # 43:20 const
  # 43:12 eq
  mov rax, qword ptr [rbp - 56]
  cmp rax, 120
  sete al
  movzx eax, al
  mov qword ptr [rbp - 64], rax
  # 43:9 if
  mov rax, qword ptr [rbp - 64]
  test rax, rax
  je .L1038
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1040
  sub dword ptr [rax], 1   # count
  jne .L1040
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1040:
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1041
  sub dword ptr [rax], 1   # count
  jne .L1041
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1041:
  # 44:20 const
  # 44:13 return
  lea rax, [rip + str.6]
  lea rsp, [rbp]
  pop rbp
  ret
.L1038:
  # 43:9 yield
  jmp .L1039
.L1039:
  # 46:13 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 72], rax
  # 46:13 add
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 80], rax
  # 46:9 local.set
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rbp - 16], rax
  # 42:25 yield
  jmp .L1032
.L1033:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1042
  sub dword ptr [rax], 1   # count
  jne .L1042
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1042:
  # 48:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 88], rax
  # 48:5 return
  mov rax, qword ptr [rbp - 88]
  lea rsp, [rbp]
  pop rbp
  ret
end.10:
.p2align 4, 0xcc
fn.repeated:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 52:19 const
  # 52:5 local.set
  lea rax, [rip + str.4]
  mov qword ptr [rbp - 16], rax
  # 53:14 const
  # 53:14 range
  # 53:5 for
  mov rax, 0
  cmp rax, qword ptr [rbp + 24]
  jge .L1045
.L1043:
  mov qword ptr [rbp - 24], rax
  # 54:15 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 32], rax
  # 54:15 add
  mov dword ptr [rbp - 4], 26
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 40], rax
  # 54:9 local.set
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rbp - 16], rax
  # 53:19 yield
  jmp .L1044
.L1044:
  mov rax, qword ptr [rbp - 24]
  add rax, 1
  cmp rax, qword ptr [rbp + 24]
  jl .L1043
.L1045:
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1046
  sub dword ptr [rax], 1   # count
  jne .L1046
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1046:
  # 56:5 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 48], rax
  # 56:5 return
  mov rax, qword ptr [rbp - 48]
  lea rsp, [rbp]
  pop rbp
  ret
end.11:
.p2align 4, 0xcc
fn.overwritten:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 61:5 local.set
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1047
  sub dword ptr [rax], 1   # count
  jne .L1047
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1047:
  # 62:5 local.set
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rbp - 16], rax
  # 63:13 local.get
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 24], rax
  # 63:17 const
  # 63:13 add
  mov dword ptr [rbp - 4], 27
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.7]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 32], rax
  # 64:13 const
  # 64:9 add
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1048
  add dword ptr [rax], 1   # count
.L1048:
  mov dword ptr [rbp - 4], 28
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.8]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 40], rax
  # 64:5 local.set
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rbp - 16], rax
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1049
  sub dword ptr [rax], 1   # count
  jne .L1049
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1049:
  # 65:5 return
  mov rax, qword ptr [rbp - 32]
  lea rsp, [rbp]
  pop rbp
  ret
end.12:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 272
  mov dword ptr [rbp - 4], 0
  # 69:11 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1050
  add dword ptr [rax], 1   # count
.L1050:
  mov qword ptr [rbp - 16], rax
  # 69:24 const
  # 69:30 const
  # 69:17 call
  mov dword ptr [rbp - 4], 29
  lea rax, [rip + str.9]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.10]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 24], rax
  # 69:45 const
  # 69:37 call
  mov dword ptr [rbp - 4], 30
  lea rax, [rip + str.11]
  mov qword ptr [rsp], rax
  call fn.doubled
  mov qword ptr [rbp - 32], rax
  # 69:58 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1051
  add dword ptr [rax], 1   # count
.L1051:
  mov qword ptr [rbp - 40], rax
  # 69:72 const
  # 69:64 call
  mov dword ptr [rbp - 4], 31
  lea rax, [rip + str.6]
  mov qword ptr [rsp], rax
  call fn.doubled
  mov qword ptr [rbp - 48], rax
  # 69:52 call
  mov dword ptr [rbp - 4], 32
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call fn.first
  mov qword ptr [rbp - 56], rax
  # 69:5 print
  mov dword ptr [rbp - 4], 33
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1052
  sub dword ptr [rax], 1   # count
  jne .L1052
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1052:
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1053
  sub dword ptr [rax], 1   # count
  jne .L1053
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1053:
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1054
  sub dword ptr [rax], 1   # count
  jne .L1054
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1054:
  mov rax, qword ptr [rbp - 56]
  cmp dword ptr [rax], 0   # count
  jle .L1055
  sub dword ptr [rax], 1   # count
  jne .L1055
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1055:
  # 70:11 const
  # 70:30 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1056
  add dword ptr [rax], 1   # count
.L1056:
  mov qword ptr [rbp - 64], rax
  # 70:36 global.get
  mov rax, qword ptr [rip + global.START]
  cmp dword ptr [rax], 0   # count
  jle .L1057
  add dword ptr [rax], 1   # count
.L1057:
  mov qword ptr [rbp - 72], rax
  # 70:23 call
  mov dword ptr [rbp - 4], 34
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 80], rax
  # 70:5 print
  mov dword ptr [rbp - 4], 35
  lea rax, [rip + str.12]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  lea rax, [rip + str.13]
  mov qword ptr [rsp], rax
  call rt.print.text
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 80]
  cmp dword ptr [rax], 0   # count
  jle .L1058
  sub dword ptr [rax], 1   # count
  jne .L1058
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1058:
  # 71:11 const
  # 71:5 call
  mov dword ptr [rbp - 4], 36
  lea rax, [rip + str.14]
  mov qword ptr [rsp], rax
  call fn.sizes
  # 72:11 const
  # 72:20 const
  # 72:23 const
  # 72:5 call
  mov dword ptr [rbp - 4], 37
  lea rax, [rip + str.15]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  mov qword ptr [rsp + 16], 4
  call fn.bytes
  # 73:12 const
  # 73:21 const
  # 73:24 const
  # 73:5 call
  mov dword ptr [rbp - 4], 38
  lea rax, [rip + str.15]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 1
  mov qword ptr [rsp + 16], 4
  call fn.slices
  # 74:14 const
  # 74:21 const
  # 74:5 call
  mov dword ptr [rbp - 4], 39
  lea rax, [rip + str.16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.17]
  mov qword ptr [rsp + 8], rax
  call fn.compared
  # 75:21 const
  # 75:27 const
  # 75:14 call
  mov dword ptr [rbp - 4], 40
  lea rax, [rip + str.9]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.18]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 88], rax
  # 75:33 const
  # 75:5 call
  mov dword ptr [rbp - 4], 41
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.16]
  mov qword ptr [rsp + 8], rax
  call fn.compared
  # 76:18 const
  # 76:11 call
  mov dword ptr [rbp - 4], 42
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call fn.number
  mov qword ptr [rbp - 96], rax
  # 76:41 const
  # 76:47 const
  # 76:34 call
  mov dword ptr [rbp - 4], 43
  lea rax, [rip + str.19]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.20]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 104], rax
  # 76:27 call
  mov dword ptr [rbp - 4], 44
  mov rax, qword ptr [rbp - 104]
  mov qword ptr [rsp], rax
  call fn.number
  mov qword ptr [rbp - 112], rax
  # 76:61 const
  # 76:54 call
  mov dword ptr [rbp - 4], 45
  lea rax, [rip + str.4]
  mov qword ptr [rsp], rax
  call fn.number
  mov qword ptr [rbp - 120], rax
  # 76:73 const
  # 76:66 call
  mov dword ptr [rbp - 4], 46
  lea rax, [rip + str.21]
  mov qword ptr [rsp], rax
  call fn.number
  mov qword ptr [rbp - 128], rax
  # 76:5 print
  mov dword ptr [rbp - 4], 47
  mov rax, qword ptr [rbp - 96]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 112]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 120]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 128]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.line
  # 77:18 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1059
  add dword ptr [rax], 1   # count
.L1059:
  mov qword ptr [rbp - 136], rax
  # 77:24 const
  # 77:29 const
  # 77:11 call
  mov dword ptr [rbp - 4], 48
  mov rax, qword ptr [rbp - 136]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.22]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 1
  call fn.either
  mov qword ptr [rbp - 144], rax
  # 77:43 const
  # 77:48 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1060
  add dword ptr [rax], 1   # count
.L1060:
  mov qword ptr [rbp - 152], rax
  # 77:54 const
  # 77:36 call
  mov dword ptr [rbp - 4], 49
  lea rax, [rip + str.23]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 152]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 0
  call fn.either
  mov qword ptr [rbp - 160], rax
  # 77:5 print
  mov dword ptr [rbp - 4], 50
  mov rax, qword ptr [rbp - 144]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 160]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 144]
  cmp dword ptr [rax], 0   # count
  jle .L1061
  sub dword ptr [rax], 1   # count
  jne .L1061
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1061:
  mov rax, qword ptr [rbp - 160]
  cmp dword ptr [rax], 0   # count
  jle .L1062
  sub dword ptr [rax], 1   # count
  jne .L1062
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1062:
  # 78:17 const
  # 78:23 const
  # 78:11 call
  mov dword ptr [rbp - 4], 51
  lea rax, [rip + str.9]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call fn.until
  mov qword ptr [rbp - 168], rax
  # 78:33 const
  # 78:39 const
  # 78:27 call
  mov dword ptr [rbp - 4], 52
  lea rax, [rip + str.24]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call fn.until
  mov qword ptr [rbp - 176], rax
  # 78:52 const
  # 78:58 const
  # 78:43 call
  mov dword ptr [rbp - 4], 53
  lea rax, [rip + str.9]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 3
  call fn.repeated
  mov qword ptr [rbp - 184], rax
  # 78:71 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1063
  add dword ptr [rax], 1   # count
.L1063:
  mov qword ptr [rbp - 192], rax
  # 78:77 const
  # 78:62 call
  mov dword ptr [rbp - 4], 54
  mov rax, qword ptr [rbp - 192]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 0
  call fn.repeated
  mov qword ptr [rbp - 200], rax
  # 78:5 print
  mov dword ptr [rbp - 4], 55
  mov rax, qword ptr [rbp - 168]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 176]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 184]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 200]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 168]
  cmp dword ptr [rax], 0   # count
  jle .L1064
  sub dword ptr [rax], 1   # count
  jne .L1064
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1064:
  mov rax, qword ptr [rbp - 176]
  cmp dword ptr [rax], 0   # count
  jle .L1065
  sub dword ptr [rax], 1   # count
  jne .L1065
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1065:
  mov rax, qword ptr [rbp - 184]
  cmp dword ptr [rax], 0   # count
  jle .L1066
  sub dword ptr [rax], 1   # count
  jne .L1066
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1066:
  mov rax, qword ptr [rbp - 200]
  cmp dword ptr [rax], 0   # count
  jle .L1067
  sub dword ptr [rax], 1   # count
  jne .L1067
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1067:
  # 79:23 const
  # 79:35 const
  # 79:40 const
  # 79:28 call
  mov dword ptr [rbp - 4], 56
  lea rax, [rip + str.22]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.18]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 208], rax
  # 79:11 call
  mov dword ptr [rbp - 4], 57
  lea rax, [rip + str.23]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 208]
  mov qword ptr [rsp + 8], rax
  call fn.overwritten
  mov qword ptr [rbp - 216], rax
  # 79:47 global.get
  mov rax, qword ptr [rip + global.MADE]
  cmp dword ptr [rax], 0   # count
  jle .L1068
  add dword ptr [rax], 1   # count
.L1068:
  mov qword ptr [rbp - 224], rax
  # 79:53 global.get
  mov rax, qword ptr [rip + global.START]
  cmp dword ptr [rax], 0   # count
  jle .L1069
  add dword ptr [rax], 1   # count
.L1069:
  mov qword ptr [rbp - 232], rax
  # 79:5 print
  mov dword ptr [rbp - 4], 58
  mov rax, qword ptr [rbp - 216]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 224]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 232]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 216]
  cmp dword ptr [rax], 0   # count
  jle .L1070
  sub dword ptr [rax], 1   # count
  jne .L1070
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1070:
  mov rax, qword ptr [rbp - 224]
  cmp dword ptr [rax], 0   # count
  jle .L1071
  sub dword ptr [rax], 1   # count
  jne .L1071
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1071:
  mov rax, qword ptr [rbp - 232]
  cmp dword ptr [rax], 0   # count
  jle .L1072
  sub dword ptr [rax], 1   # count
  jne .L1072
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1072:
  # 80:12 const
  # 80:22 const
  # 80:5 call
  mov dword ptr [rbp - 4], 59
  lea rax, [rip + str.25]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.26]
  mov qword ptr [rsp + 8], rax
  call fn.joined
  mov qword ptr [rbp - 240], rax
  mov rax, qword ptr [rbp - 240]
  cmp dword ptr [rax], 0   # count
  jle .L1073
  sub dword ptr [rax], 1   # count
  jne .L1073
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1073:
  # 68:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.13:
.p2align 4, 0xcc
fn.START$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 3:13 const
  # 3:13 return
  lea rax, [rip + str.27]
  lea rsp, [rbp]
  pop rbp
  ret
end.14:
.p2align 4, 0xcc
fn.MADE$20$init:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov dword ptr [rbp - 4], 0
  # 4:12 global.get
  mov rax, qword ptr [rip + global.START]
  cmp dword ptr [rax], 0   # count
  jle .L1074
  add dword ptr [rax], 1   # count
.L1074:
  mov qword ptr [rbp - 16], rax
  # 4:20 const
  # 4:12 add
  mov dword ptr [rbp - 4], 60
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.28]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 24], rax
  # 4:12 return
  mov rax, qword ptr [rbp - 24]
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
  call fn.START$20$init
  mov qword ptr [rip + global.START], rax
  call fn.MADE$20$init
  mov qword ptr [rip + global.MADE], rax
  call fn.main
  mov qword ptr [rsp], 0
  call rt.start.finish
  int3

.bss
.p2align 3
global.START:
  .zero 8
global.MADE:
  .zero 8

.p2align 4, 0xcc
fn.shown:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 3:52 convert
  mov dword ptr [rbp - 4], 1
  call rt.texts.begin
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.texts.end
  mov qword ptr [rbp - 16], rax
  # 3:61 convert
  mov dword ptr [rbp - 4], 2
  call rt.texts.begin
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.texts.end
  mov qword ptr [rbp - 24], rax
  # 3:52 add
  mov dword ptr [rbp - 4], 3
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1000
  sub dword ptr [rax], 1   # count
  jne .L1000
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1000:
  # 3:70 convert
  mov dword ptr [rbp - 4], 4
  call rt.texts.begin
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp], rax
  call rt.print.f64
  call rt.texts.end
  mov qword ptr [rbp - 40], rax
  # 3:52 add
  mov dword ptr [rbp - 4], 5
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 48], rax
  mov rax, qword ptr [rbp - 40]
  cmp dword ptr [rax], 0   # count
  jle .L1001
  sub dword ptr [rax], 1   # count
  jne .L1001
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1001:
  # 3:79 convert
  mov dword ptr [rbp - 4], 6
  mov rax, qword ptr [rbp + 40]
  cmp dword ptr [rax], 0   # count
  jle .L1002
  add dword ptr [rax], 1   # count
.L1002:
  mov qword ptr [rbp - 56], rax
  mov rax, qword ptr [rbp + 40]
  cmp dword ptr [rax], 0   # count
  jle .L1003
  sub dword ptr [rax], 1   # count
  jne .L1003
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1003:
  # 3:52 add
  mov dword ptr [rbp - 4], 7
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp - 56]
  cmp dword ptr [rax], 0   # count
  jle .L1004
  sub dword ptr [rax], 1   # count
  jne .L1004
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1004:
  # 3:92 const
  # 3:88 convert
  mov dword ptr [rbp - 4], 8
  call rt.texts.begin
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, 7
  mov qword ptr [rsp + 8], rax
  call rt.print.weak
  call rt.texts.end
  mov qword ptr [rbp - 72], rax
  # 3:52 add
  mov dword ptr [rbp - 4], 9
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 80], rax
  mov rax, qword ptr [rbp - 72]
  cmp dword ptr [rax], 0   # count
  jle .L1005
  sub dword ptr [rax], 1   # count
  jne .L1005
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1005:
  # 3:100 call
  mov dword ptr [rbp - 4], 10
  call fn.nothing
  # 3:100 const
  # 3:100 format
  mov dword ptr [rbp - 4], 10
  call rt.texts.begin
  lea rax, [rip + str.2]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.texts.end
  mov qword ptr [rbp - 88], rax
  # 3:52 add
  mov dword ptr [rbp - 4], 11
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 88]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 96], rax
  mov rax, qword ptr [rbp - 88]
  cmp dword ptr [rax], 0   # count
  jle .L1006
  sub dword ptr [rax], 1   # count
  jne .L1006
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1006:
  # 3:52 return
  mov rax, qword ptr [rbp - 96]
  lea rsp, [rbp]
  pop rbp
  ret
end.1:
.p2align 4, 0xcc
fn.nothing:
  push rbp
  mov rbp, rsp
  sub rsp, 16
  mov dword ptr [rbp - 4], 0
  # 5:14 return
  lea rsp, [rbp]
  pop rbp
  ret
end.2:
.p2align 4, 0xcc
fn.in_a_base:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 8:43 const
  # 8:43 format
  mov dword ptr [rbp - 4], 12
  call rt.texts.begin
  mov rax, 7
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.3]
  mov qword ptr [rsp + 16], rax
  call rt.format.whole
  call rt.texts.end
  mov qword ptr [rbp - 16], rax
  # 8:45 const
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 24], rax
  # 8:49 const
  # 8:49 format
  mov dword ptr [rbp - 4], 14
  call rt.texts.begin
  mov rax, 13
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.5]
  mov qword ptr [rsp + 16], rax
  call rt.format.float
  call rt.texts.end
  mov qword ptr [rbp - 32], rax
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 40], rax
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1007
  sub dword ptr [rax], 1   # count
  jne .L1007
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1007:
  # 8:52 const
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 48], rax
  # 8:54 const
  # 8:58 const
  # 8:58 format
  mov dword ptr [rbp - 4], 15
  call rt.texts.begin
  mov rax, 19
  mov qword ptr [rsp], rax
  movabs rax, 4609434218613702656
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.6]
  mov qword ptr [rsp + 16], rax
  call rt.format.float
  call rt.texts.end
  mov qword ptr [rbp - 56], rax
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp - 56]
  cmp dword ptr [rax], 0   # count
  jle .L1008
  sub dword ptr [rax], 1   # count
  jne .L1008
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1008:
  # 8:61 const
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  lea rax, [rip + str.4]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 72], rax
  # 8:63 const
  # 8:67 const
  # 8:67 format
  mov dword ptr [rbp - 4], 16
  call rt.texts.begin
  mov rax, 17
  mov qword ptr [rsp], rax
  mov rax, 255
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.7]
  mov qword ptr [rsp + 16], rax
  call rt.format.whole
  call rt.texts.end
  mov qword ptr [rbp - 80], rax
  # 8:38 add
  mov dword ptr [rbp - 4], 13
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 80]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 88], rax
  mov rax, qword ptr [rbp - 80]
  cmp dword ptr [rax], 0   # count
  jle .L1009
  sub dword ptr [rax], 1   # count
  jne .L1009
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1009:
  # 8:38 return
  mov rax, qword ptr [rbp - 88]
  lea rsp, [rbp]
  pop rbp
  ret
end.3:
.p2align 4, 0xcc
fn.wide:
  push rbp
  mov rbp, rsp
  sub rsp, 112
  mov dword ptr [rbp - 4], 0
  # 11:56 const
  # 11:56 format
  mov dword ptr [rbp - 4], 17
  call rt.texts.begin
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.texts.end
  mov qword ptr [rsp], rax
  lea rax, [rip + str.8]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 1
  call rt.texts.padded
  mov qword ptr [rbp - 16], rax
  # 11:62 const
  # 11:62 format
  mov dword ptr [rbp - 4], 18
  call rt.texts.begin
  mov rax, 6
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.9]
  mov qword ptr [rsp + 16], rax
  call rt.format.whole
  call rt.texts.end
  mov qword ptr [rsp], rax
  lea rax, [rip + str.9]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 1
  call rt.texts.padded
  mov qword ptr [rbp - 24], rax
  # 11:51 add
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1010
  sub dword ptr [rax], 1   # count
  jne .L1010
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1010:
  # 11:69 const
  # 11:69 format
  mov dword ptr [rbp - 4], 20
  call rt.texts.begin
  mov rax, qword ptr [rbp + 24]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.texts.end
  mov qword ptr [rsp], rax
  lea rax, [rip + str.10]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 0
  call rt.texts.padded
  mov qword ptr [rbp - 40], rax
  # 11:51 add
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 48], rax
  mov rax, qword ptr [rbp - 40]
  cmp dword ptr [rax], 0   # count
  jle .L1011
  sub dword ptr [rax], 1   # count
  jne .L1011
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1011:
  # 11:75 const
  # 11:75 format
  mov dword ptr [rbp - 4], 21
  call rt.texts.begin
  mov rax, 14
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp + 32]
  mov qword ptr [rsp + 8], rax
  lea rax, [rip + str.11]
  mov qword ptr [rsp + 16], rax
  call rt.format.float
  call rt.texts.end
  mov qword ptr [rsp], rax
  lea rax, [rip + str.11]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 1
  call rt.texts.padded
  mov qword ptr [rbp - 56], rax
  # 11:51 add
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp - 56]
  cmp dword ptr [rax], 0   # count
  jle .L1012
  sub dword ptr [rax], 1   # count
  jne .L1012
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1012:
  # 11:83 const
  # 11:83 format
  mov dword ptr [rbp - 4], 22
  mov rax, qword ptr [rbp + 40]
  cmp dword ptr [rax], 0   # count
  jle .L1013
  add dword ptr [rax], 1   # count
.L1013:
  mov qword ptr [rsp], rax
  lea rax, [rip + str.12]
  mov qword ptr [rsp + 8], rax
  mov qword ptr [rsp + 16], 0
  call rt.texts.padded
  mov qword ptr [rbp - 72], rax
  mov rax, qword ptr [rbp + 40]
  cmp dword ptr [rax], 0   # count
  jle .L1014
  sub dword ptr [rax], 1   # count
  jne .L1014
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1014:
  # 11:51 add
  mov dword ptr [rbp - 4], 19
  mov rax, qword ptr [rbp - 64]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp + 8], rax
  call rt.texts.join
  mov qword ptr [rbp - 80], rax
  mov rax, qword ptr [rbp - 72]
  cmp dword ptr [rax], 0   # count
  jle .L1015
  sub dword ptr [rax], 1   # count
  jne .L1015
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1015:
  # 11:51 return
  mov rax, qword ptr [rbp - 80]
  lea rsp, [rbp]
  pop rbp
  ret
end.4:
.p2align 4, 0xcc
fn.read:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
  # 13:26 parse
  mov dword ptr [rbp - 4], 23
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 6
  call rt.parse.whole
  mov qword ptr [rbp - 16], rax
  # 13:45 parse
  mov dword ptr [rbp - 4], 24
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 7
  call rt.parse.whole
  mov qword ptr [rbp - 24], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1016
  sub dword ptr [rax], 1   # count
  jne .L1016
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1016:
  # 13:41 convert
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rbp - 32], rax
  # 13:26 add
  mov rax, qword ptr [rbp - 16]
  add rax, qword ptr [rbp - 32]
  jo .L1017
  mov qword ptr [rbp - 40], rax
  # 13:26 return
  mov rax, qword ptr [rbp - 40]
  lea rsp, [rbp]
  pop rbp
  ret
.L1017:
  mov dword ptr [rbp - 4], 25
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_i64
  int3
end.5:
.p2align 4, 0xcc
fn.floats:
  push rbp
  mov rbp, rsp
  sub rsp, 80
  mov dword ptr [rbp - 4], 0
  # 15:36 parse
  mov dword ptr [rbp - 4], 26
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 14
  call rt.parse.float
  mov qword ptr [rbp - 16], rax
  # 15:28 to_bits
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rbp - 24], rax
  # 15:64 parse
  mov dword ptr [rbp - 4], 27
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 13
  call rt.parse.float
  mov qword ptr [rbp - 32], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1018
  sub dword ptr [rax], 1   # count
  jne .L1018
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1018:
  # 15:56 to_bits
  mov rax, qword ptr [rbp - 32]
  mov eax, eax
  mov qword ptr [rbp - 40], rax
  # 15:52 convert
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rbp - 48], rax
  # 15:28 add
  mov rax, qword ptr [rbp - 24]
  add rax, qword ptr [rbp - 48]
  jb .L1019
  mov qword ptr [rbp - 56], rax
  # 15:28 return
  mov rax, qword ptr [rbp - 56]
  lea rsp, [rbp]
  pop rbp
  ret
.L1019:
  mov dword ptr [rbp - 4], 28
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp + 8], rax
  call rt.fail.add_u64
  int3
end.6:
.p2align 4, 0xcc
fn.narrow:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 18:35 parse
  mov dword ptr [rbp - 4], 29
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 11
  call rt.parse.float
  mov qword ptr [rbp - 16], rax
  # 18:27 to_bits
  mov rax, qword ptr [rbp - 16]
  movzx eax, ax
  mov qword ptr [rbp - 24], rax
  # 18:58 parse
  mov dword ptr [rbp - 4], 30
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 12
  call rt.parse.float
  mov qword ptr [rbp - 32], rax
  # 18:50 to_bits
  mov rax, qword ptr [rbp - 32]
  movzx eax, ax
  mov qword ptr [rbp - 40], rax
  # 18:82 parse
  mov dword ptr [rbp - 4], 31
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 15
  call rt.parse.float
  mov qword ptr [rbp - 48], rax
  # 18:74 to_bits
  mov rax, qword ptr [rbp - 48]
  movzx eax, al
  mov qword ptr [rbp - 56], rax
  # 18:108 parse
  mov dword ptr [rbp - 4], 32
  mov rax, qword ptr [rbp + 16]
  mov qword ptr [rsp], rax
  mov qword ptr [rsp + 8], 16
  call rt.parse.float
  mov qword ptr [rbp - 64], rax
  mov rax, qword ptr [rbp + 16]
  cmp dword ptr [rax], 0   # count
  jle .L1020
  sub dword ptr [rax], 1   # count
  jne .L1020
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1020:
  # 18:100 to_bits
  mov rax, qword ptr [rbp - 64]
  movzx eax, al
  mov qword ptr [rbp - 72], rax
  # 18:21 print
  mov dword ptr [rbp - 4], 33
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.space
  mov rax, qword ptr [rbp - 72]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 18:19 return
  lea rsp, [rbp]
  pop rbp
  ret
end.7:
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 96
  mov dword ptr [rbp - 4], 0
  # 21:17 const
  # 21:21 const
  # 21:27 const
  # 21:32 const
  # 21:11 call
  mov dword ptr [rbp - 4], 34
  mov qword ptr [rsp], -5
  mov qword ptr [rsp + 8], 1
  movabs rax, 4591870180066957722
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.13]
  mov qword ptr [rsp + 24], rax
  call fn.shown
  mov qword ptr [rbp - 16], rax
  # 21:5 print
  mov dword ptr [rbp - 4], 35
  mov rax, qword ptr [rbp - 16]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 16]
  cmp dword ptr [rax], 0   # count
  jle .L1021
  sub dword ptr [rax], 1   # count
  jne .L1021
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1021:
  # 22:21 const
  # 22:26 const
  # 22:11 call
  mov dword ptr [rbp - 4], 36
  mov qword ptr [rsp], 200
  mov qword ptr [rsp + 8], 1040187392
  call fn.in_a_base
  mov qword ptr [rbp - 24], rax
  # 22:39 const
  # 22:43 const
  # 22:50 const
  # 22:55 const
  # 22:34 call
  mov dword ptr [rbp - 4], 37
  mov qword ptr [rsp], -3
  mov qword ptr [rsp + 8], 0
  movabs rax, 4612811918334230528
  mov qword ptr [rsp + 16], rax
  lea rax, [rip + str.14]
  mov qword ptr [rsp + 24], rax
  call fn.wide
  mov qword ptr [rbp - 32], rax
  # 22:5 print
  mov dword ptr [rbp - 4], 38
  mov rax, qword ptr [rbp - 24]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.space
  mov rax, qword ptr [rbp - 32]
  mov qword ptr [rsp], rax
  call rt.print.text
  call rt.print.line
  mov rax, qword ptr [rbp - 24]
  cmp dword ptr [rax], 0   # count
  jle .L1022
  sub dword ptr [rax], 1   # count
  jne .L1022
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1022:
  mov rax, qword ptr [rbp - 32]
  cmp dword ptr [rax], 0   # count
  jle .L1023
  sub dword ptr [rax], 1   # count
  jne .L1023
  mov qword ptr [rsp], rax
  call rt.free.object   # count
.L1023:
  # 23:16 const
  # 23:11 call
  mov dword ptr [rbp - 4], 39
  lea rax, [rip + str.15]
  mov qword ptr [rsp], rax
  call fn.read
  mov qword ptr [rbp - 40], rax
  # 23:34 const
  # 23:23 parse
  mov dword ptr [rbp - 4], 40
  lea rax, [rip + str.16]
  mov qword ptr [rsp], rax
  call rt.parse.boolean
  mov qword ptr [rbp - 48], rax
  # 23:50 const
  # 23:43 call
  mov dword ptr [rbp - 4], 41
  lea rax, [rip + str.17]
  mov qword ptr [rsp], rax
  call fn.floats
  mov qword ptr [rbp - 56], rax
  # 23:5 print
  mov dword ptr [rbp - 4], 42
  mov rax, qword ptr [rbp - 40]
  mov qword ptr [rsp], rax
  call rt.print.int
  call rt.print.space
  mov rax, qword ptr [rbp - 48]
  mov qword ptr [rsp], rax
  call rt.print.boolean
  call rt.print.space
  mov rax, qword ptr [rbp - 56]
  mov qword ptr [rsp], rax
  call rt.print.uint
  call rt.print.line
  # 24:12 const
  # 24:5 call
  mov dword ptr [rbp - 4], 43
  lea rax, [rip + str.17]
  mov qword ptr [rsp], rax
  call fn.narrow
  # 20:11 return
  lea rsp, [rbp]
  pop rbp
  ret
end.8:

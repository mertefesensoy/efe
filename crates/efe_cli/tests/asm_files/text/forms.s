# Every form of the dialect that the parser tells apart, each spelled in the one way that
# `write.efe` spells it. The instructions exist, so LLVM takes this file too.
.intel_syntax noprefix

# Sections and padding.
.text
.p2align 4, 0xcc
_start:

# Every register.
  mov rax, rcx
  mov rdx, rbx
  mov rsp, rbp
  mov rsi, rdi
  mov r8, r9
  mov r10, r11
  mov r12, r13
  mov r14, r15
  mov eax, ecx
  mov edx, ebx
  mov esp, ebp
  mov esi, edi
  mov r8d, r9d
  mov r10d, r11d
  mov r12d, r13d
  mov r14d, r15d
  mov ax, cx
  mov dx, bx
  mov sp, bp
  mov si, di
  mov r8w, r9w
  mov r10w, r11w
  mov r12w, r13w
  mov r14w, r15w
  mov al, cl
  mov dl, bl
  mov spl, bpl
  mov sil, dil
  mov r8b, r9b
  mov r10b, r11b
  mov r12b, r13b
  mov r14b, r15b
  movaps xmm0, xmm1
  movaps xmm2, xmm3
  movaps xmm4, xmm5
  movaps xmm6, xmm7
  movaps xmm8, xmm9
  movaps xmm10, xmm11
  movaps xmm12, xmm13
  movaps xmm14, xmm15
  vmovaps ymm0, ymm1
  vmovaps ymm2, ymm3
  vmovaps ymm4, ymm5
  vmovaps ymm6, ymm7
  vmovaps ymm8, ymm9
  vmovaps ymm10, ymm11
  vmovaps ymm12, ymm13
  vmovaps ymm14, ymm15

# Every size.
  mov byte ptr [rax], al
  mov word ptr [rax], ax
  mov dword ptr [rax], eax
  mov qword ptr [rax], rax
  movaps xmmword ptr [rax], xmm0
  vmovaps ymmword ptr [rax], ymm0
  lea rax, [rax]

# Every shape of an address.
  mov rax, qword ptr [16]
  mov rax, qword ptr [-16]
  mov rax, qword ptr [0]
  mov rax, qword ptr [2147483647]
  mov rax, qword ptr [-2147483648]
  mov rax, qword ptr [rbx + 8]
  mov rax, qword ptr [rbx - 8]
  mov rax, qword ptr [rbx + 2147483647]
  mov rax, qword ptr [rbx - 2147483648]
  mov rax, qword ptr [rbx + rcx]
  mov rax, qword ptr [rbx + rcx + 8]
  mov rax, qword ptr [rbx + rcx - 8]
  mov rax, qword ptr [rbx + rcx*2]
  mov rax, qword ptr [rbx + rcx*4]
  mov rax, qword ptr [rbx + rcx*8]
  mov rax, qword ptr [rbx + r12*8 + 8]
  mov rax, qword ptr [rbx + rcx*8 - 8]
  mov rax, qword ptr [rcx*2]
  mov rax, qword ptr [rcx*4]
  mov rax, qword ptr [rcx*8]
  mov rax, qword ptr [rcx*8 + 8]
  mov rax, qword ptr [rcx*8 - 8]
  mov rax, qword ptr [rsp]
  mov rax, qword ptr [rsp + rbp]
  mov rax, qword ptr [rbp + rbp*2]
  mov rax, qword ptr [r12 + r13*4 + 128]
  mov rax, qword ptr [rip + str.0]
  mov rax, qword ptr [rip + str.0 + 8]
  mov rax, qword ptr [rip + str.0 - 8]
  mov rax, qword ptr [rip + str.0 + 2147483647]
  mov rax, qword ptr [rip + str.0 - 2147483648]
  lea rax, [rip + str.0]
  mov dword ptr [rip + global.x + 4], 5

# Immediates.
  mov eax, 0
  mov eax, -1
  mov eax, 4294967295
  movabs rax, 9223372036854775807
  movabs rax, 9223372036854775808
  movabs rax, 18446744073709551615
  movabs rax, -9223372036854775808

# Instructions without operands and with a prefix.
  ret
  int3
  rep movsb
  rep stosb

# Labels and their uses.
.L0:
  jmp .L0
  jne .L9223372036854775807
.L9223372036854775807:
  call _start
  call fn.geo.shapes.Lin..forward
  call qword ptr [rip + __imp_WriteFile]
.p2align 0, 0xcc
fn.geo.shapes.Lin..forward:
  ret
.p2align 12, 0xcc
fn.$3b1$_max:
  ret
end.0:
  int3
_:
  ret

.data
.p2align 3
global.x:
  .byte 0
  .byte -128, 255
  .short -32768, 65535, 1
  .long -2147483648, 4294967295
  .quad -9223372036854775808, -1, 9223372036854775807
  .quad str.0
  .quad str.0 + 8
  .quad str.0 - 8
  .quad str.0 + 2147483647
  .quad str.0 - 2147483648

.bss
global.Y_2:
  .zero 0
  .zero 4096

.section .rdata,"dr"
.p2align 0
str.0:
  .ascii ""
  .ascii " !#$%&'()*+,-./0123456789:;<=>?@AZ[]^_`az{|}~"
  .ascii "\"\\\n\t\r"
  .ascii "\000\001\037\177\200\303\377"
  .ascii "1\0002\\3"

.section .xdata,"dr"
.p2align 2
unwind.0:
  .byte 1, 4, 2, 5, 4, 3, 1, 80

.section .pdata,"dr"
pdata.0:
  .rva _start
  .rva end.0 + 1
  .rva unwind.0
  .rva unwind.0 - 4

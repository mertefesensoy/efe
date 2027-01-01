//! The planted cases of the scan for counts: all those of the model that the design was
//! checked with, up to its seventh check, and some more.
//!
//! A piece that starts with a label stands by itself. Any other is put into `BODY`.

/// A function of the program with 64 bytes of its own, up to where a piece follows.
pub const BODY: &str = "fn.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n";

/// Pieces in which the scan has to find one line each.
pub const PLANTED: [&str; 179] = [
    "mov eax, dword ptr [rax]",
    "mov eax, dword ptr [rax + 0]",
    "mov eax, dword ptr [rax - 0]",
    "mov rax, qword ptr [rax]",
    "movzx eax, byte ptr [rax]",
    "movzx eax, word ptr [rax + 2]",
    "mov eax, dword ptr [rax + rcx]",
    "mov eax, dword ptr [rax + rcx*8]",
    "mov eax, dword ptr [rcx*8]",
    "mov eax, dword ptr [rax - 16]",
    "mov rax, qword ptr [rax - 4]",
    "cmp dword ptr [rax], 1",
    "cmp ecx, dword ptr [rax]",
    "mov dword ptr [rax], ecx",
    "xchg dword ptr [rax], ecx",
    "push qword ptr [rax]",
    "movups xmm0, xmmword ptr [rax]",
    "mov eax, dword ptr [rip + empty.0]",
    "mov eax, dword ptr [rip + str.12 + 0]",
    "lea rdx, [rax - 16]",
    "lea rdx, [rip + str.12 - 16]",
    "rep movsb",
    "call rt.raw.copy",
    "mov eax, dword ptr [rax]   # plain",
    "mov eax, dword ptr [rax]   # count",
    ".byte 0x0f, 0xae, 0x14, 0x24",
    ".byte 0x83, 0x38, 0x01",
    ".long 0x24140fae",
    ".zero 4",
    ".ascii \"\\203\\070\\001\"",
    ".quad fn.main",
    ".rva fn.main",
    "mov rsp, rax",
    "mov rbp, rax",
    "mov ebp, eax",
    "lea rsp, [rax + 0]",
    "lea rbp, [rax + 16]",
    "lea rsp, [rbp + 8]",
    "add rsp, 8",
    "and rsp, -16",
    "sub rsp, rax",
    "sub rsp, -64",
    "xchg rax, rbp",
    "xchg rbp, rax",
    "cmovne rbp, rax",
    "pop rsp",
    "pop rcx",
    "push rax",
    "pop rbp",
    "cmp dword ptr [rbp], 1",
    "mov rbp, qword ptr [rcx + 16]",
    "mov eax, dword ptr [rsp + rax]",
    "cmp dword ptr [rbp + rax*8 + 0], 1",
    "mov eax, dword ptr [rax + rbp + 16]",
    "mov eax, dword ptr [rcx + rbp*8 + 16]",
    "mov ecx, dword ptr [rip + list.3]",
    "lea rcx, [rip + struct.3]",
    "mov ecx, dword ptr [rip + const.3 + 32]",
    "mov ecx, dword ptr [rip + const.3 - 24]",
    "lea rdx, [rip + const.3 + 16]",
    "mov ecx, dword ptr [rip + rt.raw.state + 8]",
    "mov ecx, dword ptr [16]",
    "call rt.raw.copy_up",
    // Only `drop` frees an object.
    "call rt.free.object",
    "rt.list.push:\n  call rt.free.object",
    "call rt.raw.fill",
    "call rt.raw.dot_f32_8",
    "call rt.raw.matmul_f32_16",
    "call rt.raw.write_file",
    "call rt.raw.read_file",
    "call rt.raw.write_console",
    "_start:\n  call rt.raw.write_file",
    // What is saved at [rbp], and what isn't the function's own below [rsp].
    "mov qword ptr [rbp], rax",
    "mov qword ptr [rbp + 8], rax",
    "mov dword ptr [rbp + 12], eax",
    "mov qword ptr [rbp - 4], rax",
    "mov rax, qword ptr [rbp]",
    "mov qword ptr [rsp + 64], rax",
    "mov qword ptr [rsp + 60], rax",
    "movups xmmword ptr [rsp + 56], xmm0",
    "mov qword ptr [rsp - 8], rax",
    // The runtime's names: `rt.raw.top` holds an address in the stack.
    "mov rax, qword ptr [rip + rt.raw.top]",
    "mov qword ptr [rip + rt.raw.top], rcx",
    "lea rax, [rip + rt.raw.state]",
    "lea rax, [rip + rt.raw.copy]\n  call rax",
    "_start:\n  mov rax, qword ptr [rip + rt.raw.state + 16]",
    "_start:\n  lea rax, [rip + rt.raw.buffer]",
    // The arguments are only read.
    "mov qword ptr [rbp + 72], rdx",
    "mov qword ptr [rbp + 16], 0",
    "add dword ptr [rbp + 24], 1",
    "sete byte ptr [rbp + 16]",
    "neg qword ptr [rbp + 16]",
    "rt.raw.write_file:\n  movsd qword ptr [rbp + 16], xmm0",
    // Where Windows would write past the function's own bytes.
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 80]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea rdx, [rbp - 8]",
    // A call of Windows without its 32 bytes and 16 more, and with a fifth or a sixth argument.
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 32\n  call qword ptr [rip + __imp_Sleep]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 48\n  mov qword ptr [rsp + 32], 0\n  call qword ptr [rip + __imp_ReadFile]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 48\n  mov qword ptr [rsp + 40], 0\n  call qword ptr [rip + __imp_ReadFile]",
    // Where the called function has its 32 bytes, or its fifth argument.
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 64]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 40]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 32]\n  mov qword ptr [rsp + 32], 0",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 80\n  lea r9, [rbp - 40]\n  mov qword ptr [rsp + 40], 0",
    // An empty line or a comment doesn't hide which function it is.
    "fn.f:\n\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rsp + 8], rax",
    "fn.f:\n  # here\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rbp - 4000], rax",
    // The same without a `sub rsp`, before it, and after the epilogue has begun.
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rsp], rax",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rsp], rax\n  sub rsp, 32",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rsp - 8], rax\n  sub rsp, 32",
    "lea rsp, [rbp]\n  mov qword ptr [rsp], rax",
    "lea rsp, [rbp]\n.L1:\n  mov qword ptr [rsp + 8], rax",
    // Below the N bytes of the function, also before its `sub rsp, N`.
    "mov qword ptr [rbp - 4000], rax",
    "mov qword ptr [rbp - 72], rax",
    "mov rax, qword ptr [rbp - 65]",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rbp - 8], rax",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov dword ptr [rbp - 36], eax\n  sub rsp, 32",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 32\n  lea rsp, [rbp]\n  pop rbp\n  ret\n\
     end.0:\nfn.g:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rbp - 32], rax\n  sub rsp, 16",
    "rt.raw.write_file:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rbp - 24], rax\n  sub rsp, 16",
    // Its own N is 0, and that of the next function doesn't count.
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rbp - 8], rax\n  int3\n\
     end.0:\nfn.g:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 32",
    // A second prologue, or one in another place. An epilogue that leaves something out.
    "push rbp",
    "mov rbp, rsp",
    "sub rsp, 64",
    "sub rsp, 48",
    "fn.f:\n  nop\n  push rbp",
    "fn.f:\n.L1:\n  push rbp",
    "fn.f:\n  mov rbp, rsp",
    "fn.f:\n  push rbp\n  nop\n  mov rbp, rsp",
    "fn.f:\n  push rbp\n.L1:\n  mov rbp, rsp",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov rbp, rsp",
    "rt.raw.copy:\n  mov rax, qword ptr [rbp + 16]\n  push rbp",
    "pop rbp\n  ret",
    "lea rsp, [rbp]\n  ret",
    // An address in the frame, in another place.
    "mov rax, rbp",
    "mov rax, rsp",
    "mov rcx, rbp",
    "mov ecx, ebp",
    "movq xmm0, rbp",
    "mov qword ptr [rbp - 16], rbp",
    "mov qword ptr [rbp - 16], rsp",
    "mov qword ptr [rip + rt.raw.top], rbp",
    "lea rax, [rbp]",
    "lea rax, [rbp - 16]",
    "lea rax, [rbp - 65536]",
    "lea rax, [rbp + 16]",
    "lea rax, [rsp + 8]",
    "_start:\n  mov rax, rbp",
    "_start:\n  mov qword ptr [rip + rt.raw.top], rsp",
    "_start:\n  mov qword ptr [rip + rt.raw.state], rbp",
    "rt.list.push:\n  mov rax, rbp",
    "rt.list.push:\n  mov qword ptr [rip + rt.raw.top], rbp",
    "rt.report.finish:\n  mov rcx, rbp",
    "rt.report.finish:\n  mov rax, rsp",
    "rt.report.finish:\n  lea rax, [rbp - 16]",
    "rt.raw.write_file:\n  mov rax, rbp",
    "rt.raw.write_file:\n  lea r9, [rbp]",
    "rt.raw.write_file:\n  lea r9, [rbp + 8]",
    "rt.raw.write_file:\n  lea r9, [rsp + 32]",
    "rt.raw.write_file:\n  lea rbp, [rbp - 16]",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov rcx, rbp\n  lea rdx, [rbp - 65536]",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n.L1:\n  mov rcx, rbp",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  nop\n  mov rcx, rbp",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov rcx, rbp\n  nop\n  lea rax, [rbp - 65536]",
    // The counter of blocks: only a comparison before `jg`, and an `add` and a `sub` right around a
    // call of the program.
    "sub dword ptr [rip + rt.raw.blocks], 2",
    "add dword ptr [rip + rt.raw.blocks], 2",
    "add dword ptr [rip + rt.raw.blocks], 0\n  call fn.g",
    "add dword ptr [rip + rt.raw.blocks], -1\n  call fn.g",
    "add dword ptr [rip + rt.raw.blocks], eax\n  call fn.g",
    "add dword ptr [rip + rt.raw.blocks], 2\n  call rt.print.line",
    "add dword ptr [rip + rt.raw.blocks], 2\n  mov rax, 1\n  call fn.g",
    "call rt.print.line\n  sub dword ptr [rip + rt.raw.blocks], 2",
    "call fn.g\n  mov qword ptr [rbp - 8], rax\n  sub dword ptr [rip + rt.raw.blocks], 2",
    "add dword ptr [rip + rt.raw.blocks], 2\n  .L1:\n  call fn.g",
    "cmp dword ptr [rip + rt.raw.blocks], 4990",
    "cmp dword ptr [rip + rt.raw.blocks], 4990\n  jl .L1",
    "cmp dword ptr [rip + rt.raw.blocks], eax\n  jg .L1",
    "mov dword ptr [rip + rt.raw.blocks], 0",
    "lea rax, [rip + rt.raw.blocks]",
    "mov eax, dword ptr [rip + rt.raw.blocks]",
    "add qword ptr [rip + rt.raw.blocks], 2\n  call fn.g",
    "_start:\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1",
    "rt.print.line:\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1",
];

/// Lines that a mark or the name of a function doesn't excuse: the label before them, the
/// line, and the marks that the text may have.
pub const UNEXCUSED: [(&str, &str, &[&str]); 29] = [
    ("rt.raw.copy_count:", "add dword ptr [rcx], 1", &[]),
    ("rt.raw.copy:", "mov rbp, rax", &[]),
    ("rt.raw.dot_i64:", "mov eax, dword ptr [rip + str.3]", &[]),
    (
        "rt.raw.copy:\n  ret\nend.1:",
        "mov eax, dword ptr [rcx]",
        &[],
    ),
    ("fn.f:", "mov rbp, rax   # count", &["count"]),
    ("fn.f:", "call rt.raw.copy   # plain", &["plain"]),
    ("rt.list.push:", "call rt.free.object   # plain", &["plain"]),
    (
        "rt.list.push:",
        "lea rax, [rip + rt.free.object]   # count",
        &["count"],
    ),
    (
        "fn.f:",
        "mov eax, dword ptr [rip + list.3]   # count",
        &["count"],
    ),
    (
        "fn.f:",
        "mov eax, dword ptr [rsp + rax]   # plain",
        &["plain"],
    ),
    ("rt.raw.write_file:", "mov eax, dword ptr [rcx]", &[]),
    ("rt.list.push:", "rep movsb   # plain", &["plain"]),
    ("fn.f:", "call qword ptr [rip + __imp_WriteFile]", &[]),
    ("_start:", "call qword ptr [rip + __imp_ExitProcess]", &[]),
    (
        "rt.list.push:",
        "call qword ptr [rip + __imp_ReadFile]",
        &[],
    ),
    ("fn.f:", "mov dword ptr [rax], ecx   # plain", &["plain"]),
    ("fn.f:", "mov eax, dword ptr [rax]   # plain", &["plain"]),
    ("_start:", "mov dword ptr [rcx], ecx   # plain", &["plain"]),
    // The right line for a probe, and nothing before it that makes it one.
    ("fn.f:", "mov dword ptr [rcx], eax   # plain", &["plain"]),
    (
        "fn.f:\n  sub rcx, 4096",
        "mov dword ptr [rcx], edx   # plain",
        &["plain"],
    ),
    (
        "fn.f:\n  sub rcx, 8192",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    // Something between the two lines.
    (
        "fn.f:\n  sub rcx, 4096\n.L2:",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    (
        "_start:\n  sub rcx, 4096\n.L2:   # here",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    (
        "fn.f:\n  sub rcx, 4096\n  .p2align 4",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    (
        "fn.f:\n  sub rcx, 4096\n  nop",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    (
        "fn.f:\n  sub rcx, 4096\n.data\n.text",
        "mov dword ptr [rcx], eax   # plain",
        &["plain"],
    ),
    ("_start:", "lea rax, [rip + __imp_ReadFile]", &[]),
    (
        "rt.raw.copy:",
        "sub dword ptr [rcx], 1   # count",
        &["count"],
    ),
    (
        "rt.raw.write_file:",
        "mov eax, dword ptr [rcx + 8]   # plain",
        &["plain"],
    ),
];

/// Pieces that are right.
pub const FINE: [&str; 47] = [
    "mov eax, dword ptr [rax + 4]",
    "mov rax, qword ptr [rax + rcx*8 + 32]",
    "mov rax, qword ptr [rbp - 8]",
    "mov qword ptr [rsp], rax",
    "lea rax, [rip + empty.0]",
    "lea rdx, [rax + 32]",
    "add dword ptr [rip + rt.raw.calls], 1",
    "add dword ptr [rip + rt.raw.blocks], 2\n  call fn.g\n  sub dword ptr [rip + rt.raw.blocks], 2",
    "cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1",
    "cmp dword ptr [rip + rt.raw.blocks], -3\n  jg .L1",
    "rt.output.flush:\n  lea rax, [rip + rt.raw.state]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 48\n  call qword ptr [rip + __imp_Sleep]",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  mov qword ptr [rsp + 40], 0\n  call qword ptr [rip + __imp_ReadFile]",
    "mov qword ptr [rsp], 7",
    "mulsd xmm0, qword ptr [rip + const.3]",
    "mov rax, qword ptr [rip + global.main.G]",
    ".p2align 4, 0xcc",
    ".section .rdata,\"dr\"\n  .long 1",
    ".data\n  .quad 0",
    "lea rsp, [rbp]\n  pop rbp\n  ret",
    "lea rcx, [rip + layout.3]",
    "call rt.raw.has_avx2",
    "rt.list.push:\n  call rt.raw.copy",
    "rt.raw.fill:\n  rep stosb",
    "rt.raw.copy:\n  mov al, byte ptr [rcx]",
    "mov rax, qword ptr [rbp + 16]",
    "mov byte ptr [rbp - 1], al",
    // The N bytes of the function, from both ends, also before its `sub rsp, N`.
    "mov qword ptr [rsp + 56], rax",
    "mov qword ptr [rbp - 64], rax",
    "movups xmmword ptr [rbp - 16], xmm0",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  sub rsp, 10016",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 16\n  lea rsp, [rbp]\n  pop rbp\n  ret\n\
     end.0:\nfn.g:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 32\n  mov qword ptr [rbp - 32], rax",
    // Two ends of one function, and one without bytes of its own.
    "lea rsp, [rbp]\n  pop rbp\n  ret\n.L1:\n  mov qword ptr [rsp], rax\n  lea rsp, [rbp]\n  pop rbp\n  ret",
    "rt.raw.copy:\n  push rbp\n  mov rbp, rsp\n  pop rbp\n  ret",
    // The four copies of an address in the frame.
    "_start:\n  push rbp\n  mov rbp, rsp\n  mov qword ptr [rip + rt.raw.top], rbp",
    "fn.f:\n  push rbp\n  mov rbp, rsp\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 65968",
    "rt.report.finish:\n  mov rax, rbp",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 24]\n  mov qword ptr [rsp + 32], 0",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 80\n  lea r9, [rbp - 32]\n  mov qword ptr [rsp + 40], 0",
    "rt.raw.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 64\n  lea r9, [rbp - 16]\n  lea r8, [rbp - 32]",
    // What only reads an argument.
    "cmp qword ptr [rbp + 16], 5",
    "test byte ptr [rbp + 16], 1",
    "mul qword ptr [rbp + 24]",
    "add rax, qword ptr [rbp + 24]",
    "call qword ptr [rbp + 16]",
    "fn.f:\n\n  push rbp\n  # here\n\n  mov rbp, rsp\n  sub rsp, 32\n  mov qword ptr [rbp - 32], rax",
    "fn.f:\n  # here\n  push rbp\n  mov rbp, rsp\n\n  sub rsp, 32\n  mov qword ptr [rsp + 24], rax",
];

/// The same, with the marks that they need.
pub const MARKED: [&str; 7] = [
    "fn.f:\n.L1:\n  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain",
    "_start:\n  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain",
    "fn.f:\n  sub rcx, 4096   # one page\n\n  # Touch it.\n  mov dword ptr [rcx], eax   # plain",
    "rt.heap.alloc:\n  mov rax, qword ptr [rax]   # plain",
    "fn.f:\n  cmp dword ptr [rax], 1   # count",
    "rt.list.push:\n  cmp dword ptr [rax], 1   # count",
    "fn.f:\n  call rt.free.object   # count",
];

/// What the scan can't see (section 6). If it finds one of these one day, the design says too little.
pub const MISSED: [&str; 9] = [
    "sub rax, 8\n  mov eax, dword ptr [rax + 8]",
    "mov rcx, -4\n  mov eax, dword ptr [rax + rcx*8 + 32]",
    "shr rax, 3\n  mov ecx, dword ptr [rax*8 + 8]",
    "lea rdx, [rax + rcx]\n  mov ecx, dword ptr [rdx + 16]",
    "lea rdx, [rip + const.3]\n  mov ecx, dword ptr [rdx + 40]",
    "movups xmm0, xmmword ptr [rip + const.3]",
    "mov rax, qword ptr [rbp - 8]\n  call rax",
    "mov rax, qword ptr [rbp - 16]\n  mov dword ptr [rax + 32], 1",
    "mov rcx, qword ptr [rax + 24]\n  cmp dword ptr [rax + rcx*8 + 32], 1",
];

/// The parts that `WAYS` and `RIGHT` are made of: `P` is the prologue, `S` a `sub rsp`, `X` the
/// epilogue, `L` the loop of stack probes with its `sub rsp`, and `G` the next function.
pub const PARTS: [(&str, &str); 5] = [
    ("P", "fn.f:\n  push rbp\n  mov rbp, rsp\n"),
    ("S", "  sub rsp, 48\n"),
    ("X", "  lea rsp, [rbp]\n  pop rbp\n  ret\n"),
    (
        "L",
        "  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax   # plain\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 65968\n",
    ),
    ("G", "fn.g:\n  push rbp\n  mov rbp, rsp\n"),
];

/// Whole functions with a way that leaves something out, and the lines that say so. A line of
/// one letter stands for its part.
pub const WAYS: [(&str, &[usize]); 61] = [
    // A way that leaves the `sub rsp` out, one through it twice, and one around the epilogue.
    (
        "P\n  test rcx, rcx\n  je .L2\nS\n.L2:\n  mov qword ptr [rsp + 8], rcx\nX",
        &[6],
    ),
    ("P\n.L1:\nS\n  sub rax, 1\n  jne .L1\nX", &[5, 7]),
    ("P\nS\n  mov qword ptr [rsp], rax\n  ret", &[6]),
    ("P\nS\n  je .L2\n  ret\n.L2:\nX", &[6]),
    (
        "P\nS\n  je .L2\n  lea rsp, [rbp]\n  pop rbp\n.L2:\n  ret",
        &[9],
    ),
    // No prologue, or not at the start.
    ("fn.f:\nS\n  mov qword ptr [rsp], rax\nX", &[1, 2]),
    ("fn.f:\n  push rbp\nS\nX", &[1, 3]),
    ("fn.f:\n  ret", &[1, 2]),
    ("fn.f:\n.L1:\n  push rbp\n  mov rbp, rsp\nX", &[1]),
    ("  nop\nP\nX", &[1, 1]),
    ("  nop\n  push rbp\n  mov rbp, rsp\nX", &[1]),
    ("P\nS\nX\nend.0:\n  int3", &[8]),
    ("  ret\nP\nX", &[1, 1]),
    // Something else before the `sub rsp`, or a second one.
    ("P\n  mov qword ptr [rbp - 16], rax\nS\nX", &[5]),
    ("P\n  call fn.g\nS\nX", &[5]),
    ("P\nS\nS\nX", &[5]),
    // A jump out of the function, or to no label at all.
    (
        "P\nS\n  jmp .L9\nX\nG\n  sub rsp, 480\n.L9:\n  mov qword ptr [rbp - 400], rax\nX",
        &[5],
    ),
    ("P\nS\n  jmp fn.g", &[5]),
    ("P\nS\n  jmp fn.f", &[5]),
    ("P\nS\n  jmp rax", &[5]),
    ("P\nS\n  jmp qword ptr [rax + 16]", &[5]),
    ("P\nS\n  call end.0\nX", &[5]),
    // A function that runs into the next one.
    ("P\nS\n  mov rax, rdx\n  call fn.g", &[6]),
    ("P\nS\n  je .L1\nX\n.L1:", &[9]),
    ("P\nS\nX\n.L1:\n  mov rax, 1\n  jne .L1", &[10]),
    ("P\nS\n  call fn.g\nend.0:\nG\nX", &[5]),
    // The loop of probes, with one line that is another one.
    ("P\nL\n  jmp .L1\nX", &[12]),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  nop\n  jne .L1\n  sub rsp, 65968\nX",
        &[12],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n.L1:\n  jne .L1\n  sub rsp, 65968\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx + 8], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 65968\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rdx\n  jne .L1\n  sub rsp, 65968\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L2:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 65968\n.L1:\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65000]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 65968\nX",
        &[11],
    ),
    // Its store once more after the loop, or without one. That writes below the frame.
    (
        "P\nL\n  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain\nX",
        &[13],
    ),
    (
        "P\nS\n  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain\nX",
        &[6],
    ),
    (
        "_start:\n  push rbp\n  mov rbp, rsp\nS\n  sub rcx, 4096\n  mov dword ptr [rcx], eax\nX",
        &[6],
    ),
    // A probe that isn't the one for this N.
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\nX",
        &[4, 8],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 32\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 65536]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 69632\nX",
        &[11],
    ),
    (
        "P\n  mov rcx, rbp\n  lea rax, [rbp - 32768]\n.L1:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax\n  cmp rcx, rax\n  jne .L1\n  sub rsp, 32768\nX",
        &[11],
    ),
    ("P\n  mov rcx, rbp\n  mov qword ptr [rcx + 8], rdx\nX", &[4]),
    ("P\nS\n  mov rcx, rbp\nX", &[5]),
    ("P\n  sub rsp, 65968\nX", &[4]),
    // An N that is no multiple of 16: without a probe, with the right one, and a small one.
    ("P\n  sub rsp, 4095\nX", &[4]),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 8191\nX",
        &[5],
    ),
    ("P\n  sub rsp, 40\nX", &[4]),
    ("P\n  sub rsp, 4096\nX", &[4]),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 65968\nX",
        &[5],
    ),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 4080\nX",
        &[5],
    ),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 8192\nX",
        &[5],
    ),
    (
        "P\n  mov dword ptr [rbp - 8192], eax\n  sub rsp, 8192\nX",
        &[5],
    ),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 8192\nX",
        &[6],
    ),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  sub rsp, 4096\nX",
        &[6],
    ),
    (
        "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  mov dword ptr [rbp - 12288], eax\n  mov dword ptr [rbp - 16384], eax\n  mov dword ptr [rbp - 20480], eax\n  mov dword ptr [rbp - 24576], eax\n  mov dword ptr [rbp - 28672], eax\n  mov dword ptr [rbp - 32768], eax\n  mov dword ptr [rbp - 36864], eax\n  sub rsp, 36864\nX",
        &[13],
    ),
    // The blocks around a call: another number, none taken off, none added, and a way past it.
    (
        "P\nS\n  add dword ptr [rip + rt.raw.blocks], 2\n  call fn.g\n  sub dword ptr [rip + rt.raw.blocks], 3\nX",
        &[5],
    ),
    (
        "P\nS\n  add dword ptr [rip + rt.raw.blocks], 2\n  call fn.g\nX",
        &[5],
    ),
    (
        "P\nS\n  call fn.g\n  sub dword ptr [rip + rt.raw.blocks], 2\nX",
        &[6],
    ),
    (
        "P\nS\n  add dword ptr [rip + rt.raw.blocks], 2\n  call fn.g\n  jne .L1\n  sub dword ptr [rip + rt.raw.blocks], 2\n.L1:\nX",
        &[5, 8],
    ),
    // Too many blocks: the report of the calls, no report, and one that comes too late.
    (
        "P\nS\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1\nX\n.L1:\n  mov dword ptr [rbp - 4], 3\n  call rt.fail.calls\n  int3",
        &[6],
    ),
    (
        "P\nS\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1\n.L1:\nX",
        &[6],
    ),
    (
        "P\nS\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1\nX\n.L1:\n  mov dword ptr [rbp - 4], 3\n  call fn.g\n  call rt.fail.blocks\n  int3",
        &[6],
    ),
];

/// Whole functions that are right.
pub const RIGHT: [&str; 19] = [
    "P\nS\nX",
    "P\nX",
    "P\n  pop rbp\n  ret",
    "P\nL\nX",
    "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  sub rsp, 10016\nX",
    "P\nS\n  je .L9\nX\n.L9:\n  mov eax, 1\nX",
    "P\nS\n.L1:\n  sub rcx, 1\n  jne .L1\nX",
    "P\nS\n  call rt.fail.internal\n  int3",
    "P\nS\nX\nend.0:\n.p2align 4\nG\nX",
    // The runtime may subtract and store there.
    "rt.heap.f:\n  push rbp\n  mov rbp, rsp\nS\n  sub rcx, 4096\n  mov dword ptr [rcx], eax   # plain\nX",
    "P\nS\n.L1:\n  sub rcx, 1\n  jne .L1\n  jmp .L1",
    // The same store, but no probe.
    "P\nS\n  mov dword ptr [rcx], eax   # count\nX",
    // The sizes on both sides of each limit.
    "P\n  sub rsp, 4080\nX",
    "P\n  mov dword ptr [rbp - 4096], eax\n  sub rsp, 4096\nX",
    "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  mov dword ptr [rbp - 12288], eax\n  mov dword ptr [rbp - 16384], eax\n  mov dword ptr [rbp - 20480], eax\n  mov dword ptr [rbp - 24576], eax\n  mov dword ptr [rbp - 28672], eax\n  mov dword ptr [rbp - 32768], eax\n  sub rsp, 32768\nX",
    "P\n  mov dword ptr [rbp - 4096], eax\n  mov dword ptr [rbp - 8192], eax\n  mov dword ptr [rbp - 12288], eax\n  mov dword ptr [rbp - 16384], eax\n  mov dword ptr [rbp - 20480], eax\n  mov dword ptr [rbp - 24576], eax\n  mov dword ptr [rbp - 28672], eax\n  mov dword ptr [rbp - 32768], eax\n  sub rsp, 36848\nX",
    "P\n  mov rcx, rbp\n  lea rax, [rbp - 36864]\n.L7:\n  sub rcx, 4096\n  \
         mov dword ptr [rcx], eax   # plain\n  cmp rcx, rax\n  jne .L7\n  sub rsp, 36864\nX",
    "P\nS\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1\n  add dword ptr [rip + rt.raw.blocks], 2\n  call fn.g\n  sub dword ptr [rip + rt.raw.blocks], 2\nX\n.L1:\n  call rt.fail.blocks\n  int3",
    "P\nS\n  cmp dword ptr [rip + rt.raw.blocks], 4990\n  jg .L1\nX\n.L1:\n  mov dword ptr [rbp - 4], 3\n  call rt.fail.blocks\n  int3",
];

/// **Crashed with 0xc0000005 in a native program:** the three that the design's seventh check
/// ran, each with the one line that the scan has to say. The first copies `rbp` without a stack
/// probe and overwrites its own return address. The second overwrites the one of `fn.main`,
/// above its own frame. The third runs into `fn.g`, whose `ret` takes a home for an address.
///
/// These are all functions of each program but its `_start`, which called Windows itself. The
/// scan refuses that as well, and here it would hide the line that matters.
pub const CRASHED: [(&str, &str); 3] = [
    (
        "17: mov rcx, rbp: a copy of `rbp` without a stack probe",
        "\
.intel_syntax noprefix
.text
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  xor edx, edx
  call fn.f
  lea rsp, [rbp]
  pop rbp
  ret
.p2align 4, 0xcc
fn.f:
  push rbp
  mov rbp, rsp
  mov rcx, rbp
  mov qword ptr [rcx + 8], rdx
  lea rsp, [rbp]
  pop rbp
  ret
",
    ),
    (
        "18: mov qword ptr [rbp + 72], rdx: a store above the function's frame",
        "\
.intel_syntax noprefix
.text
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  xor edx, edx
  call fn.f
  lea rsp, [rbp]
  pop rbp
  ret
.p2align 4, 0xcc
fn.f:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov qword ptr [rbp + 72], rdx
  lea rsp, [rbp]
  pop rbp
  ret
",
    ),
    (
        "19: call fn.g: a function that runs into the next one",
        "\
.intel_syntax noprefix
.text
.p2align 4, 0xcc
fn.main:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  xor edx, edx
  call fn.f
  lea rsp, [rbp]
  pop rbp
  ret
.p2align 4, 0xcc
fn.f:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  mov rax, rdx
  call fn.g
.p2align 4, 0xcc
fn.g:
  push rbp
  mov rbp, rsp
  sub rsp, 48
  lea rsp, [rbp]
  pop rbp
  ret
",
    ),
];

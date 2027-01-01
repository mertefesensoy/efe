"""python fault.py N: plants fault N in the backend or the runtime. Without N it checks that each one can be planted."""
import sys
B, R = "compiler/backend/", "runtime/"
FAULTS = [
 # Whole numbers.
 ("a u16 keeps 15 bits", B+"number.efe", '"  movzx eax, ax\\n"', '"  movzx eax, ax\\n  and rax, 32767\\n"'),
 ("an i8 is cut without its sign", B+"number.efe", '"  movsx rax, al\\n"', '"  movzx eax, al\\n"'),
 ("an i4 is cut without its sign", B+"number.efe", '  shl rax, 60\\n  sar rax, 60\\n', '  shl rax, 60\\n  shr rax, 60\\n'),
 ("an i32 is cut without its sign", B+"number.efe", '"  movsxd rax, eax\\n"', '"  mov eax, eax\\n"'),
 ("the upper half of a u32 stays", B+"number.efe", 'm.Elem.U32 => "  mov eax, eax\\n"', 'm.Elem.U32 => ""'),
 (">> on a signed number brings in zeros", B+"scalar.efe", '"  sar rax, cl\\n"', '"  shr rax, cl\\n"'),
 ("a shift may be one too wide", B+"scalar.efe", '  jae .L{first}\\n";\n    number.one(in_rcx(right) + check', '  ja .L{first}\\n";\n    number.one(in_rcx(right) + check'),
 ("no check of i4", B+"number.efe", '  cmp rax, -8\\n  jl {fail}\\n  cmp rax, 7\\n  jg {fail}\\n', '  cmp rax, -8\\n  jl {fail}\\n  cmp rax, 8\\n  jg {fail}\\n'),
 ("u16 holds 65536", B+"number.efe", 'm.Elem.U16 => "65535",\n        m.Elem.U32', 'm.Elem.U16 => "65536",\n        m.Elem.U32'),
 ("no check of an i32", B+"number.efe", 'm.Elem.I32 => f"  movsxd rcx, eax\\n  cmp rcx, rax\\n  jne {fail}\\n"', 'm.Elem.I32 => f""'),
 ("unsigned numbers are compared with a sign", B+"scalar.efe", 'compare(right, if signed { "l" } else { "b" })', 'compare(right, "l")'),
 ("signed numbers are compared without one", B+"scalar.efe", 'compare(right, if signed { "ge" } else { "ae" })', 'compare(right, "ae")'),
 ("a u32 product is reported with a sign", B+"scalar.efe", '"rt.fail.small_u64", outside("*", of)', '"rt.fail.small", outside("*", of)'),
 ("the error of abs names `-`", B+"scalar.efe", 'args: outside("abs", of)', 'args: outside("-", of)'),
 ("the error of a shift names the type of the count", B+"scalar.efe", '[number.Arg.Right, number.Arg.Code(n: number.code_of(of))]', '[number.Arg.Right, number.Arg.Code(n: number.code_of(count))]'),
 ("!u16 turns only 8 bits", B+"scalar.efe", "xor rax, 65535", "xor rax, 255"),
 ("u64 as i64 has no check", B+"convert.efe", 'f"  test rax, rax\\n  js {fail}\\n"', 'f"  test rax, rax\\n"'),
 ("a large u64 is an i32", B+"convert.efe", 'number.at_most(number.largest(to), fail)', 'number.fits(to, fail)'),
 # match and for.
 ("a pattern compares unsigned numbers with a sign", B+"flow.efe", 'let below = if signed { "jl" } else { "jb" };\n    let from', 'let below = "jl";\n    let from'),
 ("a loop over unsigned numbers compares with a sign", B+"flow.efe", 'let from = if signed { "jge" } else { "jae" };\n        let below', 'let from = "jge";\n        let below'),
 ("the end of a pattern's range is in the range", B+"flow.efe", 'against(end, untyped) + f"  {below} {arm}\\n{next}', 'against(end, untyped) + f"  jle {arm}\\n{next}'),
 ("the last number of a mixed loop isn't checked", B+"flow.efe", '        s.code = s.code + f"  jb {fits}\\n";', '        s.code = s.code + f"  jmp {fits}\\n";'),
 ("a loop runs once more", B+"flow.efe", 'let below = if signed { "jl" } else { "jb" };\n        s.code', 'let below = if signed { "jle" } else { "jbe" };\n        s.code'),
 # Numbers without a type.
 ("the code of a large number is 17", B+"weak.efe", '{check}  add r9, 1\\n{free}', '{check}  add r9, 0\\n{free}'),
 ("`/` leaves no mark", B+"weak.efe", "let DIVIDED = 32;", "let DIVIDED = 0;"),
 ("a bit operation leaves no mark", B+"weak.efe", "let BITS = 64;", "let BITS = 0;"),
 ("the marks of the sides are lost", B+"weak.efe", 'out + "  and r9, 96\\n"', 'out + "  and r9, 0\\n"'),
 ("a product loses its correction", B+"weak.efe", "  mul rcx\\n  sub rdx, r10\\n", "  mul rcx\\n"),
 ("a product of 2^127 is an ordinary one", B+"weak.efe", 'f"  not r11\\n  and r11, rdx\\n  js .L{first + 1}\\n"', 'f""'),
 (">> without the turn of the bits", B+"weak.efe", '"  xor rax, rdx\\n  shr rax, cl\\n  xor rax, rdx\\n"', '"  shr rax, cl\\n"'),
 ("a number of code 18 becomes an i64", B+"weak.efe", 'f"  mov rcx, rdx\\n  and rcx, 1\\n  je {fail}\\n"', 'f""'),
 ("one below 0 becomes a u64", B+"weak.efe", "  and rcx, rax\\n  js {fail}\\n", "  and rcx, rax\\n"),
 ("the code of a power is always 17", B+"weak.efe", "  shr rdx, 63\\n  and rdx, r10\\n  add rdx, 17\\n  add rdx, r9\\n\"\n}", "  shr rdx, 63\\n  and rdx, 0\\n  add rdx, 17\\n  add rdx, r9\\n\"\n}"),
 # Floats.
 ("NaN == NaN", B+"floats.efe", '  setae cl\\n  movzx eax, al\\n  movzx ecx, cl\\n  and rax, rcx\\n', '  setae cl\\n  movzx eax, al\\n'),
 ("< on floats is also true for a NaN", B+"floats.efe", 'm.BinOp.Lt => number.plain(sides + f"  ucomi{end(of)} xmm1, xmm0\\n  seta al', 'm.BinOp.Lt => number.plain(sides + f"  ucomi{end(of)} xmm0, xmm1\\n  setb al'),
 ("2^63 is an i64", B+"floats.efe", '  cmp rdx, rcx\\n  jne {fail}\\n', '  cmp rdx, rcx\\n'),
 ("2^64 is a u64", B+"floats.efe", 'test rax, rax\\n  js {fail}\\n', 'test rax, rax\\n'),
 ("-(0.0) is 0.0", B+"floats.efe", 'else { "9223372036854775808" }) + "  xor rax, rcx\\n"', 'else { "9223372036854775808" }) + "  xor rax, rcx\\n  mov rcx, rax\\n  shl rcx, 1\\n  cmp rcx, 1\\n  sbb rcx, rcx\\n  not rcx\\n  and rax, rcx\\n"'),
 ("a large u64 as a float is rounded twice", B+"floats.efe", "  shr rcx, 1\\n  and rax, 1\\n  or rax, rcx\\n", "  shr rcx, 1\\n  mov rax, rcx\\n"),
 ("a float too large for an f32 becomes an infinity", B+"floats.efe", "cmp rcx, 2047\\n  jne .L{first}\\n", "cmp rcx, 2047\\n"),
 ("an f32 is printed as an f64", B+"printing.efe", 'm.Elem.F32 => "rt.print.f32"', 'm.Elem.F32 => "rt.print.f64"'),
 ("the number after `/` may become a float", B+"numbers.efe", 'facts.op_name(o.kind) != "convert");\n    }\n    s.code', 'false);\n    }\n    s.code'),
 # The runtime.
 ("round takes the larger of two", R+"floats.efe", "return with_sign(a + 4503599627370496.0 - 4503599627370496.0, sign_of(x));", "let r = a + 4503599627370496.0 - 4503599627370496.0;\n        return with_sign(if a - r == 0.5 { r + 1.0 } else { r }, sign_of(x));"),
 ("ceil(-0.5) is 0.0", R+"floats.efe", "return with_sign(n + 1.0, sign_of(x));", "return n + 1.0;"),
 ("% on floats loses a step", R+"floats.efe", "left = left - 11;", "left = if left == 22 { left - 12 } else { left - 11 };"),
 ("% on floats takes too small a step", R+"floats.efe", "r = r * 2048 % of;", "r = r * 1024 % of;"),
 ("a float without a type shows all its digits", R+"shortest.efe", "        single(near);", "        double(bits);"),
 ("the largest i16 is 32766 for a power", R+"power.efe", "return 32767;", "return 32766;"),
 ("-2 ** 7 is no i8", R+"power.efe", "largest(code) + 1 }", "largest(code) }"),
 ("0 ** 0 is 0", R+"power.efe", "if n == 0 || base == 1 {", "if n == 0 && base > 0 || base == 1 {"),
 ("a limit of 999 calls", B+"graph.efe", "pub let CALLS = 1000;", "pub let CALLS = 999;"),
 ("a limit of 4,999 blocks", B+"graph.efe", "pub let BLOCKS = 5000;", "pub let BLOCKS = 4999;"),
 ("a limit of 5,001 blocks", B+"graph.efe", "pub let BLOCKS = 5000;", "pub let BLOCKS = 5001;"),
]
FAULTS = [f for f in FAULTS if f[2]]
def plant(k):
    what, name, a, b = FAULTS[k - 1]
    s = open(name, encoding="utf8", newline="").read()
    assert s.count(a) == 1, (k, what, s.count(a))
    s = s.replace(a, b)
    if "down2" in b: s += "\nfn down2(x: f64) -> f64 { let n = x + 4503599627370496.0 - 4503599627370496.0; if n > x { n - 1.0 } else { n } }\n"
    return name, s, what
if len(sys.argv) > 1:
    path, s, what = plant(int(sys.argv[1]))
    open(path, "w", encoding="utf8", newline="").write(s)
    print(what)
else:
    for k in range(1, len(FAULTS) + 1):
        try: plant(k)
        except AssertionError as e: print(e)
    print(len(FAULTS))

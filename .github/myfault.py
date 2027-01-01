"""python myfault.py N: plants fault N of the check. Without N it tries them all."""
import sys
B, A, R = "compiler/backend/", "compiler/asm/", "runtime/"
FAULTS = [
 ("u64 + asks the overflow flag and not the carry", B+"scalar.efe", 'add rax, {right}\\n  jb {fail}', 'add rax, {right}\\n  jo {fail}'),
 ("wrapping_sub has its sides swapped", B+"scalar.efe", 'WrappingSub => f"  sub rax, {right}\\n"', 'WrappingSub => f"  sub rax, {right}\\n  neg rax\\n"'),
 ("-8 is no i4", B+"number.efe", 'f"  cmp rax, -8\\n  jl {fail}', 'f"  cmp rax, -7\\n  jl {fail}'),
 ("the largest u8 and u16 are refused", B+"number.efe", '{most}\\n  ja {fail}', '{most}\\n  jae {fail}'),
 ("a NaN isn't != to anything", B+"floats.efe", '  setne al\\n  setb cl\\n  movzx eax, al\\n  movzx ecx, cl\\n  or rax, rcx\\n', '  setne al\\n  movzx eax, al\\n'),
 ("weak - loses the borrow", B+"weak.efe", '"  sub rax, rcx\\n  sbb rdx, r8\\n"', '"  sub rax, rcx\\n  sub rdx, r8\\n"'),
 ("weak <= is >=", B+"weak.efe", 'Le => below(swapped', 'Le => below(both'),
 ("a jump over 128 bytes is short", A+"jumps.efe", 'distance > 127', 'distance > 128'),
 ("a jump over -129 bytes is short", A+"jumps.efe", 'distance < -128', 'distance < -129'),
 ("a home at -136 has one byte", A+"encode.efe", 'v >= -128 && v <= 127', 'v >= -136 && v <= 127'),
 ("% on floats has no sign", R+"floats.efe", '+ r | sign_of(x))', '+ r)'),
 ("a loop to a u64 end of 0 is checked", B+"flow.efe", 's.code = s.code + f"  jb {fits}\\n";', 's.code = s.code + "";'),
 ("1e16 is printed in full", R+"shortest.efe", 'first > 1015', 'first > 1016'),
 ("1e-4 has an exponent", R+"shortest.efe", 'first < 996', 'first < 997'),
 ("u64 > has a sign", B+"scalar.efe", '"g" } else { "a" }', '"g" } else { "g" }'),
 ("u64 <= has a sign", B+"scalar.efe", '"le" } else { "be" }', '"le" } else { "le" }'),
 ("an i16 is cut to 8 bits", B+"number.efe", '"  movsx rax, ax\\n"', '"  movsx rax, al\\n"'),
 ("u64 * has a sign", B+"scalar.efe", '"  mul rcx\\n  jo {fail}\\n"', '"  imul rax, rcx\\n  jo {fail}\\n"'),
 ("a whole number becomes an f32 by way of an f64", B+"floats.efe", 'f"  cvtsi2{end(to)} xmm0, rax\\n"', 'if width(to) == 32 { "  cvtsi2sd xmm0, rax\\n  cvtsd2ss xmm0, xmm0\\n" } else { "  cvtsi2sd xmm0, rax\\n" }'),
 ("a divisor from 2^63 on is a zero", B+"scalar.efe", 'je {fail}\\n  xor edx, edx', 'jle {fail}\\n  xor edx, edx'),
 ("the remainder of an i64 has the sign of both sides", B+"scalar.efe", '  cqo\\n  idiv rcx\\n  mov rax, rdx\\n  jmp', '  cqo\\n  idiv rcx\\n  mov rax, rdx\\n  sar rcx, 63\\n  xor rax, rcx\\n  sub rax, rcx\\n  jmp'),
 ("round takes 2^51 for the limit", R+"floats.efe", 'if a < 4503599627370496.0', 'if a < 2251799813685248.0'),
 ("a weak number above 2^63 becomes a float with a sign", B+"floats.efe", 'and rcx, 1\\n" + either("je"', 'and rcx, 3\\n" + either("je"'),
 ("i64 * reads 32 bits of its left side", B+"scalar.efe", 'imul rax, rcx\\n  jo {fail}\\n", "rt.fail.mul_i64"', 'movsxd rax, eax\\n  imul rax, rcx\\n  jo {fail}\\n", "rt.fail.mul_i64"'),
 ("the fourth argument is the third", B+"state.efe", 'pass(k, s.values[args[k].n])', 'pass(k, s.values[args[if k == 3 { 2 } else { k }].n])'),
 ("the second word of a result is lost at the end of a function", B+"body.efe", 'count + "  lea rsp, [rbp]', 'count + "  xor edx, edx\\n  lea rsp, [rbp]'),
 ("the last digit of a float ignores that a tie is even", R+"shortest.efe", 'let even = m % 2 == 0;', 'let even = true;'),
 ("weak >> doesn't check its count", B+"weak.efe", '"  cmp rcx, 64\\n  jae .L{first}\\n"', '"  cmp rcx, 64\\n  ja .L{first}\\n"'),
]
def plant(k):
    what, name, a, b = FAULTS[k - 1]
    s = open(name, encoding="utf8", newline="").read()
    assert s.count(a) == 1, (k, what, s.count(a))
    return name, s.replace(a, b), what
if len(sys.argv) > 1:
    for k in sys.argv[1:]:
        path, s, what = plant(int(k))
        open(path, "w", encoding="utf8", newline="").write(s)
        print(k, what)
else:
    for k in range(1, len(FAULTS) + 1):
        try: plant(k)
        except AssertionError as e: print(e)
    print(len(FAULTS))

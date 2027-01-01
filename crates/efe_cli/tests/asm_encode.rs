//! The assembler written in Efe (`compiler/asm/`): the instruction table, the
//! encoder, jumps, and whole files. The parser's tests are in `asm_text.rs`.
//!
//! More than the default runs with environment variables:
//!
//! - `EFE_ASM_CASES` names a file of more cases, written as `asm_files/integers.txt`;
//! - `EFE_BLESS=1` writes the bytes in `asm_files/` anew. **They are the encoder's own
//!   then**, and need a comparison with LLVM's before they are committed.

mod asm_common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use asm_common::{bless, cases, compile, compiler, golden, on_stack, run};
use efe_ir::Module;

/// Every file in `compiler/asm/` type-checks and lowers, also one that no driver
/// imports yet.
#[test]
fn every_module_compiles() {
    let mut names: Vec<String> = std::fs::read_dir(compiler().join("asm"))
        .expect("read compiler/asm")
        .map(|e| {
            let path = e.expect("an entry").path();
            assert_eq!(path.extension(), Some("efe".as_ref()), "{}", path.display());
            path.file_stem()
                .expect("a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert!(names.contains(&"inst".to_owned()), "{names:?}");
    let mut entry = String::from("import object;\n");
    for (i, name) in names.iter().enumerate() {
        entry.push_str(&format!("import asm.{name} as m{i};\n"));
    }
    entry.push_str("fn main() { print(\"ok\"); }\n");
    let program = compile(&entry);
    assert_eq!(on_stack(|| run(&program, &[])), Ok("ok\n".to_owned()));
}

// ----- One instruction at a time -----

/// Encodes each instruction of its first argument alone. A line has the mnemonic and
/// each argument as `Arg::wire` writes it, with `|` between them. For each the output
/// has the row of the table, the bytes, and the fixups and jumps, or the error. The
/// last line has all of them encoded one after the other.
const ENCODE: &str = r#"
import asm.encode;
import asm.inst;
import asm.table;

/// The parts of `s` between bytes `sep`.
fn split(s: str, sep: u8) -> list[str] {
    let mut out: list[str] = [];
    let mut from = 0;
    for i in 0..len(s) {
        if s[i] == sep {
            out = push(out, s[from..i]);
            from = i + 1;
        }
    }
    push(out, s[from..])
}

fn arg(s: str) -> inst.Arg {
    let p = split(s, 32);
    let col = parse_i64(p[1]);
    let a = parse_i64(p[2]);
    let is = match p[0] {
        "reg" => inst.Operand.Reg(bits: a, n: parse_i64(p[3])),
        "imm" => inst.Operand.Imm(v: a, big: p[3] == "true"),
        "mem" => inst.Operand.Mem(bits: a, at: inst.Place(base: parse_i64(p[3]), index: parse_i64(p[4]), scale: parse_i64(p[5]), disp: parse_i64(p[6]))),
        "rip" => inst.Operand.Rip(bits: a, to: inst.Name(text: p[3], add: parse_i64(p[4]), col: parse_i64(p[5]))),
        "code" => inst.Operand.Code(to: inst.Name(text: p[3], add: 0, col: col)),
        _ => inst.Operand.Local(n: a),
    };
    inst.Arg(col: col, is: is)
}

fn code(c: encode.Code) -> str {
    let mut out = "";
    for b in c.bytes {
        out = out + f"{b:02X} ";
    }
    out = out + "|";
    for f in c.fixups {
        let kind = if f.call { "call" } else { "rip" };
        out = out + f" {f.at}:{kind}:{f.name}:{f.add}:{f.after}:{f.line}:{f.col}";
    }
    for j in c.jumps {
        out = out + f" {j.at}:{j.op}:L{j.to}:{j.line}:{j.col}";
    }
    out
}

fn main(args: list[str]) {
    let words = table.words();
    let mut all = encode.start();
    for s in split(args[0], 10) {
        let p = split(s, 124);
        let mut a: list[inst.Arg] = [];
        for i in 1..len(p) {
            a = push(a, arg(p[i]));
        }
        let op = words[p[0]];
        let c = encode.instruction(encode.start(), op, a, 7, 3);
        print(f"{encode.find(op, a)}|{code(c)}|{c.problem.line}:{c.problem.col}: {c.problem.why}");
        all = encode.instruction(all, op, a, 7, 3);
    }
    print(code(all));
}
"#;

fn encoder() -> &'static Module {
    static ENCODER: OnceLock<Module> = OnceLock::new();
    ENCODER.get_or_init(|| compile(ENCODE))
}

/// What the encoder makes of one instruction.
struct Encoded {
    /// The number of the row that fits, or -1.
    row: i64,
    bytes: String,
    /// The fixups and jumps, as `ENCODE` prints them.
    later: String,
    /// `line:column: why`, or `0:0: `.
    error: String,
}

/// A register's size in bits and its number, by the names in the contract.
fn register(name: &str) -> Option<(u32, usize)> {
    const LOW: [(u32, [&str; 8]); 4] = [
        (8, ["al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil"]),
        (16, ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"]),
        (32, ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi"]),
        (64, ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi"]),
    ];
    for (bits, names) in LOW {
        if let Some(n) = names.iter().position(|&n| n == name) {
            return Some((bits, n));
        }
    }
    for (bits, start) in [(128, "xmm"), (256, "ymm")] {
        if let Some(n) = name.strip_prefix(start) {
            return Some((bits, n.parse().ok()?));
        }
    }
    let rest = name.strip_prefix('r')?;
    let digits = rest.trim_end_matches(['b', 'w', 'd']);
    let bits = match &rest[digits.len()..] {
        "" => 64,
        "d" => 32,
        "w" => 16,
        "b" => 8,
        _ => return None,
    };
    let n = digits.parse().ok()?;
    (8..16).contains(&n).then_some((bits, n))
}

fn number(s: &str) -> Option<i128> {
    let (sign, s) = s.strip_prefix('-').map_or((1, s), |rest| (-1, rest));
    let value = match s.strip_prefix("0x") {
        Some(hex) => i128::from_str_radix(hex, 16),
        None => s.parse(),
    };
    Some(sign * value.ok()?)
}

/// One argument, which begins at column `col`, in the form that `ENCODE` reads. This
/// reads correct text only. The parser written in Efe is tested in `asm_text.rs`.
fn wire(s: &str, col: usize) -> String {
    if let Some((bits, n)) = register(s) {
        return format!("reg {col} {bits} {n}");
    }
    if let Some(v) = number(s) {
        let low = v as u64 as i64; // The low 64 bits.
        return format!("imm {col} {low} {}", v > i128::from(i64::MAX));
    }
    if let Some(n) = s.strip_prefix(".L") {
        return format!("local {col} {n}");
    }
    let Some(open) = s.find('[') else {
        return format!("code {col} 0 {s}");
    };
    let bits = match s[..open].trim_end().trim_end_matches(" ptr") {
        "" => 0,
        "byte" => 8,
        "word" => 16,
        "dword" => 32,
        "qword" => 64,
        "xmmword" => 128,
        "ymmword" => 256,
        other => panic!("the size {other} in {s}"),
    };
    let inside = s[open + 1..].strip_suffix(']').expect("a closing `]`");
    // `a + b - 3` in parts with their signs.
    let parts: Vec<(i64, &str)> = inside
        .split(" + ")
        .flat_map(|p| {
            let mut minus = p.split(" - ");
            let first = (1, minus.next().expect("a part"));
            std::iter::once(first).chain(minus.map(|m| (-1, m)))
        })
        .collect();
    let (mut base, mut index, mut scale, mut add, mut name) = (-1, -1, 1, 0, None);
    for (sign, part) in parts {
        if let Some(n) = number(part) {
            add = sign * i64::try_from(n).expect("a displacement");
        } else if let Some((r, by)) = part.split_once('*') {
            index = register(r).expect("an index").1 as i64;
            scale = by.parse().expect("a scale");
        } else if part == "rip" {
        } else if let Some((64, n)) = register(part) {
            if base < 0 && index < 0 {
                base = n as i64;
            } else {
                index = n as i64;
            }
        } else {
            name = Some(part);
        }
    }
    match name {
        Some(name) => {
            let at = col + s.find(name).expect("the name");
            format!("rip {col} {bits} {name} {add} {at}")
        }
        None => format!("mem {col} {bits} {base} {index} {scale} {add}"),
    }
}

/// Encodes each line of assembly alone. A line's second part after `\n`, a label, is
/// left out: it is there for LLVM. The mnemonic is taken to stand at column 3.
fn encode(lines: &[String]) -> Vec<Encoded> {
    if lines.is_empty() {
        return Vec::new();
    }
    let wired: Vec<String> = lines
        .iter()
        .map(|line| {
            let line = line.split("\\n").next().expect("a line");
            let words = if line.starts_with("rep ") { 2 } else { 1 };
            let end = line
                .match_indices(' ')
                .nth(words - 1)
                .map_or(line.len(), |(at, _)| at);
            let mut out = line[..end].to_owned();
            let mut at = end + 1;
            if at < line.len() {
                for arg in line[at..].split(", ") {
                    out.push('|');
                    out.push_str(&wire(arg, 3 + at));
                    at += arg.len() + 2;
                }
            }
            out
        })
        .collect();
    let out = on_stack(|| run(encoder(), &[&wired.join("\n")])).expect("it prints");
    let mut out: Vec<&str> = out.lines().collect();
    let together = out.pop().expect("the last line");
    let got: Vec<Encoded> = out
        .iter()
        .map(|line| {
            let mut parts = line.splitn(4, '|').map(|p| p.trim_end().to_owned());
            let mut next = || parts.next().expect("four parts");
            Encoded {
                row: next().parse().expect("a row"),
                bytes: next(),
                later: next().trim_start().to_owned(),
                error: next(),
            }
        })
        .collect();
    assert_eq!(got.len(), lines.len());
    if got.iter().all(|e| e.row >= 0) {
        assert_eq!(together, one_after_another(&got));
    }
    got
}

/// What `ENCODE` prints for the instructions in one piece of code: the bytes joined,
/// and each offset counted from the start. The jumps come after the fixups.
fn one_after_another(all: &[Encoded]) -> String {
    let (mut bytes, mut fixups, mut jumps) = (String::new(), String::new(), String::new());
    let mut start = 0;
    for e in all {
        for one in e.later.split(' ').filter(|f| !f.is_empty()) {
            let (at, rest) = one.split_once(':').expect("an offset");
            let at: usize = at.parse().expect("an offset");
            let to = if rest.starts_with("call:") || rest.starts_with("rip:") {
                &mut fixups
            } else {
                &mut jumps
            };
            to.push_str(&format!(" {}:{rest}", start + at));
        }
        bytes.push_str(&format!("{} ", e.bytes));
        start += e.bytes.split(' ').count();
    }
    format!("{bytes}|{fixups}{jumps}")
}

/// The relocations that LLVM writes for the instruction's names. The names aren't
/// defined, so each gives one, and its addend is in the bytes.
fn relocations(later: &str) -> String {
    later
        .split(' ')
        .filter(|f| f.contains(":rip:") || f.contains(":call:"))
        .map(|f| {
            let p: Vec<&str> = f.split(':').collect();
            format!("{}:REL32:{}", p[0], p[2])
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Compares the encoder with a file of cases. Returns the rows of the table used.
fn compare(path: &Path) -> BTreeSet<i64> {
    let cases = cases(path);
    let lines: Vec<String> = cases.iter().map(|c| c.2.clone()).collect();
    let got = encode(&lines);
    let mut wrong = String::new();
    for ((bytes, relocs, text), got) in cases.iter().zip(&got) {
        if got.row < 0 || (&got.bytes, &relocations(&got.later)) != (bytes, relocs) {
            wrong.push_str(&format!(
                "{text}\n  expected {bytes} {relocs}\n  got      {} {} {}\n",
                got.bytes,
                relocations(&got.later),
                got.error
            ));
        }
    }
    let count = wrong.lines().count() / 3;
    assert!(
        wrong.is_empty(),
        "{count} of {} wrong:\n{wrong}",
        cases.len()
    );
    got.iter().map(|g| g.row).collect()
}

/// The number of rows in the table, and the mnemonics in its order.
fn table() -> (i64, Vec<String>) {
    let entry = "import asm.table;\nfn main() {\n    print(len(table.TABLE.rows));\n    \
                 for name in table.TABLE.names { print(name); }\n}\n";
    let out = on_stack(|| run(&compile(entry), &[])).expect("it prints");
    let mut lines = out.lines().map(str::to_owned);
    let rows = lines.next().expect("the count").parse().expect("a count");
    (rows, lines.collect())
}

/// The files with a case for every form: the integers, one float, and several at once.
const FORMS: [&str; 3] = ["integers.txt", "floats.txt", "vectors.txt"];

/// Every form of every instruction, with every register, size and kind of address, and the
/// edges of the immediates. Every row of the table is used.
#[test]
fn every_form_has_its_bytes() {
    let mut used = BTreeSet::new();
    for file in FORMS {
        let path = golden(file);
        if std::env::var_os("EFE_BLESS").is_some() {
            bless(&path, |lines| {
                encode(lines)
                    .into_iter()
                    .zip(lines)
                    .map(|(e, line)| {
                        assert!(e.row >= 0, "{line}: {}", e.error);
                        (e.bytes, relocations(&e.later))
                    })
                    .collect()
            });
        }
        used.append(&mut compare(&path));
    }
    let (rows, names) = table();
    assert!(names.len() < 0x200, "see the shapes in table.efe");
    let unused: Vec<i64> = (0..rows).filter(|r| !used.contains(r)).collect();
    assert!(unused.is_empty(), "no case for the rows {unused:?}");
}

/// Cases from outside the repository, if `EFE_ASM_CASES` names a file of them.
#[test]
fn more_cases() {
    if let Some(path) = std::env::var_os("EFE_ASM_CASES") {
        let path = PathBuf::from(path);
        println!("{} cases", cases(&path).len());
        compare(&path);
    }
}

/// Bad instructions, each with the column of its error, counted from a mnemonic at
/// column 3, and the text.
const BAD: &str = "\
ret rax
    7: `ret` takes no operands, but has 1 operand
ret rax, rax, rax, rax, rax
    7: `ret` takes no operands, but has 5 operands
mov rax, rbx, rcx, rdx, rsi, rdi
    17: `mov` takes 2 operands, but has 6 operands
imul rax, rbx, 3, 4, 5, 6, 7, 8
    21: `imul` takes 1 to 3 operands, but has 8 operands
cqo 1
    7: `cqo` takes no operands, but has 1 operand
push
    3: `push` takes 1 operand, but has no operands
push eax
    8: expected a 64-bit register, but found a 32-bit register
push qword ptr [rax]
    8: expected a 64-bit register, but found `qword ptr […]`
push 5
    8: expected a 64-bit register, but found 5
mov rax
    3: `mov` takes 2 operands, but has 1 operand
mov rax, rbx, rcx
    17: `mov` takes 2 operands, but has 3 operands
mov rax, ebx
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found a 32-bit register
mov eax, qword ptr [rax]
    12: expected a 32-bit register, `dword ptr […]` or a number from -2147483648 to 4294967295, but found `qword ptr […]`
mov eax, [rax]
    12: an address needs its size here, as in `dword ptr […]`
mov [rax], eax
    7: an address needs its size here, as in `dword ptr […]`
add [rax], bl
    7: an address needs its size here, as in `byte ptr […]`
mov [rax], 5
    7: an address needs its size here, as in `qword ptr […]`
mov dword ptr [rax], dword ptr [rbx]
    24: expected a 32-bit register or a number from -2147483648 to 4294967295, but found `dword ptr […]`
mov qword ptr [rax], [rip + str.1]
    24: expected a 64-bit register or a number from -2147483648 to 2147483647, but found an address without a size
mov [rax], [rbx]
    7: an address needs its size here, as in `qword ptr […]`
mov 5, rax
    7: expected a register of 8, 16, 32 or 64 bits or an address with its size, but found 5
mov al, 256
    11: expected an 8-bit register, `byte ptr […]` or a number from -128 to 255, but found 256
mov al, -129
    11: expected an 8-bit register, `byte ptr […]` or a number from -128 to 255, but found -129
mov ax, 65536
    11: expected a 16-bit register, `word ptr […]` or a number from -32768 to 65535, but found 65536
mov ax, -32769
    11: expected a 16-bit register, `word ptr […]` or a number from -32768 to 65535, but found -32769
mov eax, 4294967296
    12: expected a 32-bit register, `dword ptr […]` or a number from -2147483648 to 4294967295, but found 4294967296
mov eax, 18446744073709551615
    12: expected a 32-bit register, `dword ptr […]` or a number from -2147483648 to 4294967295, but found 18446744073709551615
add bl, 18446744073709551615
    11: expected an 8-bit register, `byte ptr […]` or a number from -128 to 255, but found 18446744073709551615
mov eax, -2147483649
    12: expected a 32-bit register, `dword ptr […]` or a number from -2147483648 to 4294967295, but found -2147483649
mov rax, 2147483648
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found 2147483648: `movabs` takes any 64 bits
mov rax, 18446744073709551615
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found 18446744073709551615: `movabs` takes any 64 bits
mov qword ptr [rax], 2147483648
    24: expected a 64-bit register or a number from -2147483648 to 2147483647, but found 2147483648
add rax, 2147483648
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found 2147483648
add al, 256
    11: expected an 8-bit register, `byte ptr […]` or a number from -128 to 255, but found 256
add rax, fn.f
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found the name `fn.f`
imul
    3: `imul` takes 1 to 3 operands, but has no operands
imul 5
    8: expected a register of 8, 16, 32 or 64 bits or an address with its size, but found 5
imul al, bl
    8: expected a register of 16, 32 or 64 bits, but found an 8-bit register
imul al, bl, 3
    8: expected a register of 16, 32 or 64 bits, but found an 8-bit register
imul rax, 5
    13: expected a 64-bit register or `qword ptr […]`, but found 5
imul rax, rbx, 2147483648
    18: expected a number from -2147483648 to 2147483647, but found 2147483648
imul rax, 5, 3
    13: expected a 64-bit register or `qword ptr […]`, but found 5
test rax, qword ptr [rbx]
    13: expected a 64-bit register or a number from -2147483648 to 2147483647, but found `qword ptr […]`
shl rax, 64
    12: expected a number from 0 to 63 or `cl`, but found 64
shl ax, 16
    11: expected a number from 0 to 15 or `cl`, but found 16
shl eax, 32
    12: expected a number from 0 to 31 or `cl`, but found 32
shl al, 8
    11: expected a number from 0 to 7 or `cl`, but found 8
shl rax, -1
    12: expected a number from 0 to 63 or `cl`, but found -1
shl rax, rcx
    12: expected a number from 0 to 63 or `cl`, but found a 64-bit register
shl rax, ecx
    12: expected a number from 0 to 63 or `cl`, but found a 32-bit register
shl rax, dl
    12: expected a number from 0 to 63 or `cl`, but found an 8-bit register
shl eax, cx
    12: expected a number from 0 to 31 or `cl`, but found a 16-bit register
shl [rax], 1
    7: an address needs its size here, as in `qword ptr […]`
movzx rax, ebx
    14: expected a register of 8 or 16 bits or an address with its size, but found a 32-bit register
movzx rax, [rbx]
    14: an address needs its size here, as in `word ptr […]`
movzx ax, bl
    9: expected a register of 32 or 64 bits, but found a 16-bit register
movzx rax, dword ptr [rbx]
    14: expected a register of 8 or 16 bits or an address with its size, but found `dword ptr […]`
movsxd rax, rbx
    15: expected a 32-bit register or `dword ptr […]`, but found a 64-bit register
movsxd eax, ebx
    10: expected a 64-bit register, but found a 32-bit register
movabs rax, rbx
    15: expected a number, but found a 64-bit register
movabs eax, 5
    10: expected a 64-bit register, but found a 32-bit register
lea rax, qword ptr [rbx]
    12: expected an address without a size, but found `qword ptr […]`
lea eax, [rbx]
    7: expected a 64-bit register, but found a 32-bit register
lea rax, rbx
    12: expected an address without a size, but found a 64-bit register
call eax
    8: expected a 64-bit register, `qword ptr […]` or the name of a function, but found a 32-bit register
call 5
    8: expected a 64-bit register, `qword ptr […]` or the name of a function, but found 5
call .L1
    8: expected a 64-bit register, `qword ptr […]` or the name of a function, but found the local label `.L1`
call dword ptr [rax]
    8: expected a 64-bit register, `qword ptr […]` or the name of a function, but found `dword ptr […]`
call [rax]
    8: an address needs its size here, as in `qword ptr […]`
jmp fn.f
    7: expected a 64-bit register, `qword ptr […]` or a local label, but found the name `fn.f`
jmp eax
    7: expected a 64-bit register, `qword ptr […]` or a local label, but found a 32-bit register
je fn.f
    6: expected a local label, but found the name `fn.f`
je rax
    6: expected a local label, but found a 64-bit register
sete eax
    8: expected an 8-bit register or `byte ptr […]`, but found a 32-bit register
sete dword ptr [rax]
    8: expected an 8-bit register or `byte ptr […]`, but found `dword ptr […]`
cmove al, bl
    9: expected a register of 16, 32 or 64 bits, but found an 8-bit register
cmove rax, ebx
    14: expected a 64-bit register or `qword ptr […]`, but found a 32-bit register
not 5
    7: expected a register of 8, 16, 32 or 64 bits or an address with its size, but found 5
neg
    3: `neg` takes 1 operand, but has no operands
xgetbv rax
    10: `xgetbv` takes no operands, but has 1 operand
rep movsb rax
    13: `rep movsb` takes no operands, but has 1 operand
mov rax, xmm0
    12: expected a 64-bit register, `qword ptr […]` or a number from -2147483648 to 2147483647, but found an `xmm` register
mov xmm0, rax
    7: expected a register of 8, 16, 32 or 64 bits or an address with its size, but found an `xmm` register
mov xmmword ptr [rax], xmm1
    7: expected a register of 8, 16, 32 or 64 bits or an address with its size, but found `xmmword ptr […]`
push [rax]
    8: expected a 64-bit register, but found an address without a size
movabs rax, [rbx]
    15: expected a number, but found an address without a size
add [rip + global.x], 1
    7: an address needs its size here, as in `qword ptr […]`
call [rip + __imp_X]
    8: an address needs its size here, as in `qword ptr […]`
jmp [rax]
    7: an address needs its size here, as in `qword ptr […]`
movsx ecx, [rax]
    14: an address needs its size here, as in `word ptr […]`
imul ecx, [rax], 3
    13: an address needs its size here, as in `dword ptr […]`
addss xmm0
    3: `addss` takes 2 operands, but has 1 operand
addsd xmm0, xmm1, xmm2
    21: `addsd` takes 2 operands, but has 3 operands
addss xmm0, eax
    15: expected an `xmm` register or `dword ptr […]`, but found a 32-bit register
addss xmm0, qword ptr [rax]
    15: expected an `xmm` register or `dword ptr […]`, but found `qword ptr […]`
addsd xmm0, dword ptr [rax]
    15: expected an `xmm` register or `qword ptr […]`, but found `dword ptr […]`
addsd xmm0, xmmword ptr [rax]
    15: expected an `xmm` register or `qword ptr […]`, but found `xmmword ptr […]`
sqrtsd xmm0, [rax]
    16: an address needs its size here, as in `qword ptr […]`
ucomiss dword ptr [rax], xmm0
    11: expected an `xmm` register, but found `dword ptr […]`
ucomisd xmm0, 0
    17: expected an `xmm` register or `qword ptr […]`, but found 0
movss qword ptr [rax], xmm0
    9: expected an `xmm` register or `dword ptr […]`, but found `qword ptr […]`
movsd [rax], xmm0
    9: an address needs its size here, as in `qword ptr […]`
movsd xmm0, [rip + const.1]
    15: an address needs its size here, as in `qword ptr […]`
movsd [rax], qword ptr [rbx]
    9: expected an `xmm` register, but found an address without a size
movsd qword ptr [rax], qword ptr [rbx]
    26: expected an `xmm` register, but found `qword ptr […]`
movsd qword ptr [rax], rbx
    26: expected an `xmm` register, but found a 64-bit register
movss rax, xmm0
    9: expected an `xmm` register or `dword ptr […]`, but found a 64-bit register
movd 5, eax
    8: expected an `xmm` register or a 32-bit register, but found 5
movd rax, xmm0
    8: expected an `xmm` register or a 32-bit register, but found a 64-bit register
movd xmm0, rax
    14: expected a 32-bit register, but found a 64-bit register
movd xmm0, dword ptr [rax]
    14: expected a 32-bit register, but found `dword ptr […]`
movd eax, ebx
    13: expected an `xmm` register, but found a 32-bit register
movq xmm0, xmm1
    14: expected a 64-bit register, but found an `xmm` register
movq xmm0, qword ptr [rax]
    14: expected a 64-bit register, but found `qword ptr […]`
movq qword ptr [rax], xmm0
    8: expected an `xmm` register or a 64-bit register, but found `qword ptr […]`
movq xmm0, eax
    14: expected a 64-bit register, but found a 32-bit register
cvtsi2ss xmm0, xmm1
    18: expected a register of 32 or 64 bits, but found an `xmm` register
cvtsi2sd xmm0, dword ptr [rax]
    18: expected a register of 32 or 64 bits, but found `dword ptr […]`
cvtsi2sd eax, xmm0
    12: expected an `xmm` register, but found a 32-bit register
cvttss2si ax, xmm0
    13: expected a register of 32 or 64 bits, but found a 16-bit register
cvttsd2si rax, qword ptr [rax]
    18: expected an `xmm` register, but found `qword ptr […]`
cvtss2sd xmm0, qword ptr [rax]
    18: expected an `xmm` register or `dword ptr […]`, but found `qword ptr […]`
cvtsd2ss xmm0, dword ptr [rax]
    18: expected an `xmm` register or `qword ptr […]`, but found `dword ptr […]`
movaps
    3: `movaps` takes 2 operands, but has no operands
andps xmm0
    3: `andps` takes 2 operands, but has 1 operand
orps xmm0, xmm1, xmm2
    20: `orps` takes 2 operands, but has 3 operands
movaps ymm0, ymm1
    10: expected an `xmm` register or `xmmword ptr […]`, but found a `ymm` register
movaps xmm0, ymm1
    16: expected an `xmm` register or `xmmword ptr […]`, but found a `ymm` register
movaps xmm0, [rax]
    16: an address needs its size here, as in `xmmword ptr […]`
movups xmm0, ymmword ptr [rax]
    16: expected an `xmm` register or `xmmword ptr […]`, but found `ymmword ptr […]`
movups xmm0, qword ptr [rax]
    16: expected an `xmm` register or `xmmword ptr […]`, but found `qword ptr […]`
movups [rax], xmm0
    10: an address needs its size here, as in `xmmword ptr […]`
movups xmmword ptr [rax], xmmword ptr [rbx]
    29: expected an `xmm` register, but found `xmmword ptr […]`
movups xmmword ptr [rax], rbx
    29: expected an `xmm` register, but found a 64-bit register
xorps xmmword ptr [rax], xmm0
    9: expected an `xmm` register, but found `xmmword ptr […]`
andnps xmm0, dword ptr [rax]
    16: expected an `xmm` register or `xmmword ptr […]`, but found `dword ptr […]`
xorps xmm0, 0
    15: expected an `xmm` register or `xmmword ptr […]`, but found 0
vaddps
    3: `vaddps` takes 3 operands, but has no operands
vaddps ymm1, ymm2
    3: `vaddps` takes 3 operands, but has 2 operands
vaddps ymm1, ymm2, ymm3, ymm4
    28: `vaddps` takes 3 operands, but has 4 operands
vaddps ymm8, ymm1, ymm2
    10: expected `ymm0` to `ymm7`, but found `ymm8`
vaddps ymm1, ymm15, ymm2
    16: expected `ymm0` to `ymm7`, but found `ymm15`
vaddps ymm1, ymm2, ymm9
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found `ymm9`
vaddps ymm8, ymm9, rax
    10: expected `ymm0` to `ymm7`, but found `ymm8`
vaddps xmm1, xmm2, xmm3
    10: expected `ymm0` to `ymm7`, but found an `xmm` register
vaddps ymm1, ymm2, xmm3
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found an `xmm` register
vaddps ymm1, ymmword ptr [rax], ymm2
    16: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`
vaddps ymm1, ymm2, xmmword ptr [rax]
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found `xmmword ptr […]`
vaddps ymm1, ymm2, xmmword ptr [r12]
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found `xmmword ptr […]`
vaddps ymm1, ymm2, [rax]
    22: an address needs its size here, as in `ymmword ptr […]`
vaddps ymm1, ymm2, ymmword ptr [r12]
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found an address with `r12`, and it can't have `r12` to `r15` here
vaddps ymm1, ymm2, ymmword ptr [rax + r13]
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found an address with `r13`, and it can't have `r12` to `r15` here
vaddps ymm1, ymm2, 5
    22: expected `ymm0` to `ymm7` or `ymmword ptr […]`, but found 5
vmaxpd ymm1, ymm2, ymmword ptr [rax]
    22: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`
vsqrtps ymm1, ymmword ptr [rax]
    17: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`
vmovups ymm1, ymm2
    17: expected `ymmword ptr […]`, but found a `ymm` register
vmovups ymm8, ymmword ptr [rax]
    11: expected `ymm0` to `ymm7` or an address with its size, but found `ymm8`
vmovups xmm1, xmmword ptr [rcx]
    11: expected `ymm0` to `ymm7` or an address with its size, but found an `xmm` register
vmovups ymmword ptr [rcx], xmm1
    30: expected `ymm0` to `ymm7`, but found an `xmm` register
vmovups xmmword ptr [rcx], ymm1
    30: expected `xmm0` to `xmm7`, but found a `ymm` register
vmovups xmmword ptr [rcx], xmm8
    30: expected `xmm0` to `xmm7`, but found `xmm8`
vmovups [rcx], xmm1
    11: an address needs its size here, as in `xmmword ptr […]`
vmovups [rcx], ymm1
    11: an address needs its size here, as in `ymmword ptr […]`
vmovups ymm1, [rip + const.1]
    17: an address needs its size here, as in `ymmword ptr […]`
vmovups ymmword ptr [rax + r14*2], ymm1
    11: expected `ymm0` to `ymm7` or an address with its size, but found an address with `r14`, and it can't have `r12` to `r15` here
vmovups dword ptr [rax], ymm1
    11: expected `ymm0` to `ymm7` or an address with its size, but found `dword ptr […]`
vmovups ymmword ptr [rax], ymmword ptr [rbx]
    30: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`
vbroadcastss ymm0, xmm1
    22: expected `dword ptr […]`, but found an `xmm` register
vbroadcastss ymm0, qword ptr [rcx]
    22: expected `dword ptr […]`, but found `qword ptr […]`
vbroadcastsd ymm0, dword ptr [rcx]
    22: expected `qword ptr […]`, but found `dword ptr […]`
vbroadcastsd ymm0, qword ptr [r15]
    22: expected `qword ptr […]`, but found an address with `r15`, and it can't have `r12` to `r15` here
vroundps ymm1, ymm1
    3: `vroundps` takes 3 operands, but has 2 operands
vroundps ymm1, ymm1, 256
    24: expected a number from -128 to 255, but found 256
vroundpd ymm1, ymm1, -129
    24: expected a number from -128 to 255, but found -129
vroundpd ymm1, ymm1, 18446744073709551615
    24: expected a number from -128 to 255, but found 18446744073709551615
vcmpps ymm1, ymm2, ymm3
    3: `vcmpps` takes 4 operands, but has 3 operands
vcmpps ymm1, ymm2, ymm3, ymm4
    28: expected a number from -128 to 255, but found a `ymm` register
vcmppd ymm1, ymm2, ymm8, 1
    22: expected `ymm0` to `ymm7`, but found `ymm8`
vcmppd ymm1, ymm2, ymm3, 256
    28: expected a number from -128 to 255, but found 256
vcmppd ymm1, ymm2, ymm3, 1, 2
    31: `vcmppd` takes 4 operands, but has 5 operands
vpslld ymm1, ymm1, 32
    22: expected a number from 0 to 31, but found 32
vpsrld ymm1, ymm1, -1
    22: expected a number from 0 to 31, but found -1
vpsrld ymm1, ymm1, xmm2
    22: expected a number from 0 to 31, but found an `xmm` register
vpermq ymm1, ymm2, 300
    22: expected a number from -128 to 255, but found 300
vcvtph2ps ymm1, xmm2
    19: expected `xmmword ptr […]`, but found an `xmm` register
vcvtph2ps ymm1, ymmword ptr [rcx]
    19: expected `xmmword ptr […]`, but found `ymmword ptr […]`
vcvtps2ph xmm1, ymm1, 0
    13: expected `xmmword ptr […]`, but found an `xmm` register
vcvtps2ph xmmword ptr [r9], ymm1
    3: `vcvtps2ph` takes 3 operands, but has 2 operands
vcvtps2ph xmmword ptr [r9], ymm8, 0
    31: expected `ymm0` to `ymm7`, but found `ymm8`
vcvtps2ph xmmword ptr [r9], ymm1, 256
    37: expected a number from -128 to 255, but found 256
vpmovzxwd ymm1, xmmword ptr [rcx + r12*2]
    19: expected `xmmword ptr […]`, but found an address with `r12`, and it can't have `r12` to `r15` here
vzeroupper ymm1
    14: `vzeroupper` takes no operands, but has 1 operand
";

/// The number and the kinds of the operands, their sizes, addresses with and without a
/// size, and one step beyond the range of each immediate and count.
#[test]
fn bad_instructions() {
    let (mut lines, mut errors) = (Vec::new(), Vec::new());
    for (i, line) in BAD.lines().enumerate() {
        if i % 2 == 0 {
            lines.push(line.to_owned());
        } else {
            errors.push(format!("7:{}", line.trim_start()));
        }
    }
    let got: Vec<String> = encode(&lines).into_iter().map(|e| e.error).collect();
    assert!(errors.len() > 60);
    assert_eq!(got, errors);
}

/// Two addresses, the first one without a size. No form has both, so what is missing is a
/// register. This once stopped the assembler.
#[test]
fn two_addresses() {
    const SIZES: [(&str, &str); 4] = [
        ("an 8-bit register", "byte"),
        ("a 16-bit register", "word"),
        ("a 32-bit register", "dword"),
        ("a 64-bit register", "qword"),
    ];
    let (mut lines, mut errors) = (Vec::new(), Vec::new());
    for name in ["mov", "add", "or", "adc", "sbb", "and", "sub", "xor", "cmp"] {
        for (register, size) in SIZES {
            for first in ["[rdx]", "[rip + global.x]"] {
                lines.push(format!("{name} {first}, {size} ptr [rdx]"));
                errors.push(format!(
                    "7:{}: expected {register}, but found an address without a size",
                    4 + name.len()
                ));
            }
        }
    }
    let got: Vec<String> = encode(&lines).into_iter().map(|e| e.error).collect();
    assert_eq!(got, errors);
}

/// What is noted for a name or a jump: `offset:kind:name:addend:after:line:column`,
/// where `after` counts the bytes after the field, and `offset:opcode:label:line:column`.
#[test]
fn names_and_jumps() {
    let expected = [
        ("call fn.f", "1:call:fn.f:0:0:7:8"),
        (
            "mov rax, qword ptr [rip + str.1 - 8]",
            "3:rip:str.1:-8:0:7:29",
        ),
        (
            "cmp dword ptr [rip + global.x + 4], 5",
            "2:rip:global.x:4:1:7:24",
        ),
        (
            "imul rax, qword ptr [rip + rt.x], 1000",
            "3:rip:rt.x:0:4:7:30",
        ),
        (
            "mov word ptr [rip + global.x], 7",
            "3:rip:global.x:0:2:7:23",
        ),
        (
            "vbroadcastss ymm5, dword ptr [rip + const.1]",
            "5:rip:const.1:0:0:7:39",
        ),
        (
            "vcvtps2ph xmmword ptr [rip + global.x + 4], ymm1, 0",
            "5:rip:global.x:4:1:7:32",
        ),
        ("jmp .L3", "0:235:L3:7:7"),
        ("jne .L12", "0:117:L12:7:7"),
        ("mov rax, qword ptr [rbx + 8]", ""),
    ];
    let lines: Vec<String> = expected.iter().map(|e| e.0.to_owned()).collect();
    let got = encode(&lines);
    for ((line, later), got) in expected.iter().zip(&got) {
        assert_eq!((&*got.later, &*got.error), (*later, "0:0:"), "{line}");
    }
}

/// How far `name + n` may go, for each number of bytes after the field. LLVM is no
/// reference here: for a name in another section, where the field can't hold the number,
/// it writes the low 32 bits without a word. So the expected bytes are worked out here.
#[test]
fn far_from_a_name() {
    const FORMS: [(&str, &str, &str, i64); 7] = [
        ("mov rax, qword ptr [", "]", "48 8B 05", 0),
        ("lea rax, [", "]", "48 8D 05", 0),
        ("cmp dword ptr [", "], 5", "83 3D", 1),
        ("mov word ptr [", "], 5", "66 C7 05", 2),
        ("mov dword ptr [", "], 5", "C7 05", 4),
        ("vmulps ymm1, ymm2, ymmword ptr [", "]", "C5 EC 59 0D", 0),
        ("vcvtps2ph xmmword ptr [", "], ymm1, 5", "C4 E3 7D 1D 0D", 1),
    ];
    let (mut lines, mut expected) = (Vec::new(), Vec::new());
    for (start, end, code, after) in FORMS {
        let first = -(1_i64 << 31) + after;
        let last = (1_i64 << 31) - 1;
        for n in [first - 1, first, first + 1, last - 1, last, last + 1] {
            let sign = if n < 0 { '-' } else { '+' };
            lines.push(format!("{start}rip + str.1 {sign} {}{end}", n.abs()));
            expected.push(if n < first || n > last {
                let column = 3 + start.len() + "rip + ".len();
                format!("7:{column}: expected `str.1` with a number from {first} to {last}, but found {n}")
            } else {
                let mut bytes = code.to_owned();
                let field = i32::try_from(n - after).expect("four bytes");
                let immediate = &5_u32.to_le_bytes()[..usize::try_from(after).expect("a count")];
                for b in field.to_le_bytes().iter().chain(immediate) {
                    bytes.push_str(&format!(" {b:02X}"));
                }
                bytes
            });
        }
    }
    let got: Vec<String> = encode(&lines)
        .into_iter()
        .map(|e| if e.error == "0:0:" { e.bytes } else { e.error })
        .collect();
    assert_eq!(got, expected);
}

//! The instructions of the assembler written in Efe against the list in section 6 of the
//! contract, which `asm_files/forms.txt` repeats. What the list doesn't name is an error.

mod asm_common;

use std::collections::BTreeSet;

use asm_common::{
    assemble, backend, cases, compile, forms, golden, is_vex, kernel, on_stack, run, text,
};

/// Prints `mnemonic | form` for all that the table takes, with the forms as in
/// `forms.txt`. An instruction whose shape isn't in the table is refused (`encode.find`),
/// so going over the shapes is enough. A shape doesn't show whether any register or number
/// will do, so each is tried: first with `rbx` or `bl` and 5. If those don't fit, others
/// take their place one at a time, and have names of their own, such as `cl`.
const FORMS: &str = r##"
import asm.encode;
import asm.inst;
import asm.table;

struct Choice { name: str; is: inst.Operand; }

/// The operands for one part of a shape, the usual one first.
fn choices(part: i64) -> list[Choice] {
    let bits = part & 511;
    let at = inst.Place(base: 2, index: -1, scale: 1, disp: 0);
    match part >> 9 {
        1 => {
            let usual = match bits { 128 => "x", 256 => "y", _ => f"r{bits}" };
            [
                Choice(name: usual, is: inst.Operand.Reg(bits: bits, n: 3)),
                Choice(name: if bits == 8 { "cl" } else { usual + "#1" }, is: inst.Operand.Reg(bits: bits, n: 1)),
                Choice(name: usual + "#0", is: inst.Operand.Reg(bits: bits, n: 0)),
            ]
        }
        2 => [Choice(name: if bits == 0 { "[]" } else { f"m{bits}" }, is: inst.Operand.Mem(bits: bits, at: at))],
        3 => [
            Choice(name: "i", is: inst.Operand.Imm(v: 5, big: false)),
            Choice(name: "1", is: inst.Operand.Imm(v: 1, big: false)),
        ],
        4 => [Choice(name: "name", is: inst.Operand.Code(to: inst.Name(text: "fn.a", add: 0, col: 1)))],
        _ => [Choice(name: ".L", is: inst.Operand.Local(n: 1))],
    }
}

/// The form if the encoder takes it, or "". The part `other` has its choice `k`, and the
/// rest their first one.
fn taken(op: inst.OpId, parts: list[i64], other: i64, k: i64, key: i64) -> str {
    let mut name = "";
    let mut args: list[inst.Arg] = [];
    for i in 0..len(parts) {
        let one = choices(parts[i])[if i == other { k } else { 0 }];
        name = name + (if i > 0 { "," } else { "" }) + one.name;
        args = push(args, inst.Arg(col: 1, is: one.is));
    }
    if table.shape(op, args) != key {
        return "a shape that this test can't read";
    }
    let c = encode.instruction(encode.start(), op, args, 1, 1);
    if c.problem.why != "" { "" } else if name == "" { "-" } else { name }
}

fn main() {
    for key in keys(table.TABLE.shapes) {
        // The mnemonic stands in the highest bits, and is below every part.
        let mut parts: list[i64] = [];
        let mut rest = key;
        while rest & 4095 >= 512 {
            parts = concat([rest & 4095], parts);
            rest = rest >> 12;
        }
        let op = inst.OpId(n: rest);
        let usual = taken(op, parts, -1, 0, key);
        if usual != "" {
            print(f"{table.TABLE.names[op.n]} | {usual}");
        } else {
            for i in 0..len(parts) {
                for k in 1..len(choices(parts[i])) {
                    let form = taken(op, parts, i, k, key);
                    if form != "" {
                        print(f"{table.TABLE.names[op.n]} | {form}");
                    }
                }
            }
        }
    }
}
"##;

/// The contract's list and the table, in both directions, over all kinds, sizes and
/// numbers of operands.
#[test]
fn the_forms_of_the_contract() {
    let named = forms(&text(&golden("forms.txt")));
    let out = on_stack(|| run(&compile(FORMS), &[])).expect("it prints");
    let taken: BTreeSet<String> = out.lines().map(str::to_owned).collect();
    assert_eq!(taken.len(), out.lines().count(), "a form is there twice");
    let extra: Vec<&String> = taken.difference(&named).collect();
    assert!(extra.is_empty(), "accepted, but not named: {extra:?}");
    let missing: Vec<&String> = named.difference(&taken).collect();
    assert!(missing.is_empty(), "named, but refused: {missing:?}");
}

/// An instruction of the form `form`, as text.
fn line(form: &str) -> String {
    let (name, operands) = form.split_once(" | ").expect("two parts");
    let operands: Vec<&str> = operands
        .split(',')
        .map(|o| match o {
            "-" => "",
            "r8" => "bl",
            "r16" => "bx",
            "r32" => "ebx",
            "r64" => "rbx",
            "x" => "xmm3",
            "y" => "ymm3",
            "m8" => "byte ptr [rdx]",
            "m16" => "word ptr [rdx]",
            "m32" => "dword ptr [rdx]",
            "m64" => "qword ptr [rdx]",
            "m128" => "xmmword ptr [rdx]",
            "m256" => "ymmword ptr [rdx]",
            "[]" => "[rdx]",
            "i" => "5",
            "cl" => "cl",
            "name" => "fn.a",
            ".L" => ".L1",
            _ => panic!("the operand {o}"),
        })
        .collect();
    format!("{name} {}", operands.join(", "))
}

/// One line of text for each form that is accepted, through the whole assembler.
#[test]
fn a_line_of_each_form() {
    let mut source = ".intel_syntax noprefix\n.text\nfn.a:\n.L1:\n".to_owned();
    let mut count = 0;
    for form in forms(&text(&golden("forms.txt"))) {
        source.push_str(&line(&form));
        source.push('\n');
        count += 1;
    }
    let got = &assemble(&[&source])[0];
    assert!(got.starts_with("object 1\n"), "{got}\n{source}");
    assert_eq!(count, 621);
}

/// The examples in the table of AVX2 and F16C forms in `backend.md`, which is a part of the
/// contract: all of its rows but those of the integer instructions.
fn avx_examples() -> Vec<String> {
    let document = backend();
    let (_, table) = document
        .split_once("\n### AVX2 and F16C, increment 8\n")
        .expect("the heading");
    let (_, table) = table
        .split_once("\n| Instructions | Forms | Example | Needed by |\n")
        .expect("the table");
    table
        .lines()
        // The line under the headings.
        .skip(1)
        .take_while(|row| row.starts_with('|'))
        .filter_map(|row| row.split('|').nth(3))
        .flat_map(|examples| examples.split("<br>"))
        .map(|example| example.trim().trim_matches('`').to_owned())
        .filter(|example| {
            let word = example.split(' ').next().expect("a word");
            !["adc", "cpuid", "imul", "xgetbv"].contains(&word)
        })
        .collect()
}

/// The form of an example: `vmovups | y,m256` of `vmovups ymm1, ymmword ptr [rcx]`.
fn form_of(example: &str) -> String {
    let Some((name, operands)) = example.split_once(' ') else {
        return format!("{example} | -");
    };
    let kinds: Vec<&str> = operands
        .split(", ")
        .map(|o| match o.split_once(" ptr ") {
            Some(("dword", _)) => "m32",
            Some(("qword", _)) => "m64",
            Some(("xmmword", _)) => "m128",
            Some(("ymmword", _)) => "m256",
            Some(_) => panic!("the size of {o}"),
            None if o.starts_with("xmm") => "x",
            None if o.starts_with("ymm") => "y",
            None => {
                assert!(o.parse::<u8>().is_ok(), "{o} in {example}");
                "i"
            }
        })
        .collect();
    format!("{name} | {}", kinds.join(","))
}

/// The table of AVX2 and F16C in `backend.md` and the forms in `forms.txt`, in both
/// directions. Each example is accepted, and stands in the file of cases, whose bytes
/// `asm_llvm.rs` compares with LLVM's. The kernel below the table is accepted too.
#[test]
fn the_table_of_avx() {
    let examples = avx_examples();
    assert_eq!(examples.len(), 46);
    let named: BTreeSet<String> = forms(&text(&golden("forms.txt")))
        .into_iter()
        .filter(|f| is_vex(f))
        .collect();
    let shown: BTreeSet<String> = examples.iter().map(|e| form_of(e)).collect();
    // Two of the examples show an address with a name, and no form of their own.
    assert_eq!(named.len(), 44);
    assert_eq!(shown, named);
    let cases: BTreeSet<String> = cases(&golden("vectors.txt"))
        .into_iter()
        .map(|c| c.2.split("\\n").next().expect("a line").to_owned())
        .collect();
    let without: Vec<&String> = examples.iter().filter(|e| !cases.contains(*e)).collect();
    assert!(without.is_empty(), "no case for {without:?}");
    let source = format!(
        ".intel_syntax noprefix\n.text\nfn.a:\n{}\n.data\nconst.1:\n.long 0\nconst.2:\n.quad 0\n",
        examples.join("\n")
    );
    for source in [source, kernel()] {
        let got = &assemble(&[&source])[0];
        assert!(got.starts_with("object 1\n"), "{got}\n{source}");
    }
}

/// In every AVX2 and F16C form, each vector register from 8 up and each address with one of
/// `r12` to `r15` is an error at its operand. LLVM takes them, and would swap the sources of
/// some. The same registers are fine in an SSE instruction.
#[test]
fn the_registers_of_avx() {
    const FAR: [(&str, u32); 5] = [
        ("[r12]", 12),
        ("[r13]", 13),
        ("[rax + r13*4]", 13),
        ("[r14 + rcx + 8]", 14),
        ("[r15*8]", 15),
    ];
    let source = |line: &str| format!(".intel_syntax noprefix\n.text\nfn.a:\nret\n  {line}\n");
    let (mut sources, mut ends) = (Vec::new(), Vec::new());
    let (mut vectors, mut addresses) = (0, 0);
    for form in forms(&text(&golden("forms.txt"))) {
        let good = line(&form);
        if !is_vex(&form) {
            if ["movaps", "movups", "xorps"]
                .iter()
                .any(|n| form.starts_with(n))
            {
                sources.push(source(&good.replace("xmm3", "xmm15").replace("rdx", "r12")));
                ends.push(None);
            }
            continue;
        }
        for (at, _) in good.match_indices("mm3") {
            vectors += 1;
            let kind = &good[at - 1..at];
            for n in 8..16 {
                let bad = format!("{}{n}{}", &good[..at + 2], &good[at + 3..]);
                sources.push(source(&bad));
                // The line begins at column 3, and `at` is one behind the register's start.
                let found = format!("but found `{kind}mm{n}`");
                ends.push(Some((format!("5:{}: expected ", at + 2), found)));
            }
        }
        if let Some(at) = good.find("[rdx]") {
            addresses += 1;
            let size = good[..at].strip_suffix(" ptr ").expect("a size");
            let start = size.rfind(' ').expect("the instruction") + 1;
            for (address, n) in FAR {
                sources.push(source(&good.replace("[rdx]", address)));
                let found = format!(
                    "but found an address with `r{n}`, and it can't have `r12` to `r15` here"
                );
                ends.push(Some((format!("5:{}: expected ", start + 3), found)));
            }
        }
    }
    // Of the 44 forms, one has no operand and 16 have an address.
    assert_eq!((vectors, addresses), (98, 16));
    for ((source, want), got) in sources.iter().zip(&ends).zip(assemble(&sources)) {
        match want {
            None => assert!(got.starts_with("object 1\n"), "{got}\n{source}"),
            Some((start, end)) => assert!(
                got.starts_with(start) && got.ends_with(end),
                "{got}\n{source}"
            ),
        }
    }
}

/// Instructions and forms that the contract doesn't name, and LLVM accepts. `std` matters
/// most: `rep movsb` has to run upwards. Others change how floats are computed, or round once
/// where the interpreter rounds twice. `cvtsd2si` rounds as the processor is set, where
/// `cvttsd2si` cuts off.
#[test]
fn what_is_not_named_is_refused() {
    const UNKNOWN: [&str; 27] = [
        "comisd xmm0, xmm1",
        "cvtsd2si eax, xmm0",
        "maxsd xmm0, xmm1",
        "roundsd xmm0, xmm1, 3",
        "xorpd xmm0, xmm1",
        "std",
        "cld",
        "ldmxcsr dword ptr [rsp]",
        "vldmxcsr dword ptr [rsp]",
        "fxrstor [rsp]",
        "xrstor [rsp]",
        "vfmadd231ps ymm0, ymm1, ymm2",
        "vfmadd231ss xmm0, xmm1, xmm2",
        "vfmadd132pd ymm0, ymm1, ymmword ptr [rax]",
        "vfmsub213ps ymm0, ymm1, ymm2",
        "vfnmadd231pd ymm0, ymm1, ymm2",
        "vfnmsub132sd xmm0, xmm1, xmm2",
        "vaddss xmm0, xmm1, xmm2",
        "vaddsubps ymm0, ymm1, ymm2",
        "vmovaps ymm0, ymmword ptr [rax]",
        "vmovupd ymm0, ymmword ptr [rax]",
        "vandpd ymm0, ymm1, ymm2",
        "vcmpltps ymm0, ymm1, ymm2",
        "vpaddq ymm0, ymm1, ymm2",
        "vzeroall",
        "andpd xmm0, xmm1",
        "movsb",
    ];
    const FORMS: [(&str, &str); 11] = [
        (
            "rep std",
            "5:7: expected an instruction that `rep` repeats, but found `std`",
        ),
        (
            "push qword ptr [rax]",
            "5:8: expected a 64-bit register, but found `qword ptr […]`",
        ),
        (
            "test rax, qword ptr [rdx]",
            "5:13: expected a 64-bit register or a number from -2147483648 to 2147483647, but \
             found `qword ptr […]`",
        ),
        (
            "imul rax, 5",
            "5:13: expected a 64-bit register or `qword ptr […]`, but found 5",
        ),
        (
            "lea eax, [rdx]",
            "5:7: expected a 64-bit register, but found a 32-bit register",
        ),
        (
            "vaddps xmm0, xmm1, xmm2",
            "5:10: expected `ymm0` to `ymm7`, but found an `xmm` register",
        ),
        (
            "vmovups ymm0, ymm1",
            "5:17: expected `ymmword ptr […]`, but found a `ymm` register",
        ),
        (
            "vbroadcastss ymm0, xmm1",
            "5:22: expected `dword ptr […]`, but found an `xmm` register",
        ),
        (
            "vsqrtps ymm0, ymmword ptr [rax]",
            "5:17: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`",
        ),
        (
            "vpslld ymm0, ymm1, 32",
            "5:22: expected a number from 0 to 31, but found 32",
        ),
        (
            "vcmpps ymm0, ymm1, ymmword ptr [rax], 1",
            "5:22: expected `ymm0` to `ymm7`, but found `ymmword ptr […]`",
        ),
    ];
    let source =
        |line: &str| format!(".intel_syntax noprefix\n.text\nfn.a:\nret\n  {line}\npush eax\n");
    let (mut sources, mut expected) = (Vec::new(), Vec::new());
    for line in UNKNOWN {
        sources.push(source(line));
        let word = line.split(' ').next().expect("a word");
        expected.push(format!("5:3: expected an instruction, but found `{word}`"));
    }
    for (line, error) in FORMS {
        sources.push(source(line));
        expected.push(error.to_owned());
    }
    assert_eq!(assemble(&sources), expected);
}

/// Encodes instructions of the table's names with no, one and two operands of every kind
/// and size, and with three and four where a form has as many. Prints how many were taken and refused, and each that
/// is refused without a reason and a place. Of the instructions that take the same shapes,
/// such as `add` and `sub`, only the first is tried, and `mov`, which has an error of its own.
const SWEEP: &str = r##"
import asm.encode;
import asm.inst;
import asm.table;

fn main() {
    let at = inst.Place(base: 2, index: -1, scale: 1, disp: 0);
    let name = inst.Name(text: "fn.a", add: 0, col: 1);
    let mut kinds: list[inst.Operand] = [
        inst.Operand.Reg(bits: 8, n: 1), inst.Operand.Imm(v: 5, big: false),
        inst.Operand.Imm(v: -1, big: true), inst.Operand.Code(to: name), inst.Operand.Local(n: 1),
    ];
    for bits in [8, 16, 32, 64, 128, 256] {
        kinds = push(kinds, inst.Operand.Reg(bits: bits, n: 3));
    }
    for bits in [0, 8, 16, 32, 64, 128, 256] {
        kinds = push(kinds, inst.Operand.Mem(bits: bits, at: at));
    }
    for bits in [0, 64] {
        kinds = push(kinds, inst.Operand.Rip(bits: bits, to: name));
    }
    let mut ones: list[list[inst.Arg]] = [];
    let mut twos: list[list[inst.Arg]] = [];
    for a in kinds {
        ones = push(ones, [inst.Arg(col: 2, is: a)]);
        for b in kinds {
            twos = push(twos, [inst.Arg(col: 2, is: a), inst.Arg(col: 3, is: b)]);
        }
    }
    // The shapes of each instruction, one after the other.
    let mut shapes: map[i64, str] = [:];
    let mut most: map[i64, i64] = [:];
    for key in keys(table.TABLE.shapes) {
        let mut rest = key;
        let mut shape = "";
        let mut count = 0;
        while rest & 4095 >= 512 {
            shape = f"{rest & 4095} {shape}";
            rest = rest >> 12;
            count = count + 1;
        }
        most[rest] = max([get_or(most, rest, 0), count]);
        shapes[rest] = get_or(shapes, rest, "") + shape + "|";
    }
    let mut seen: map[str, bool] = [:];
    let mut taken = 0;
    let mut refused = 0;
    let mut n = -1;
    for word in table.TABLE.names {
        n = n + 1;
        let mut lines = push(concat(ones, twos), []);
        if most[n] > 2 {
            for a in twos {
                for k in [kinds[0], kinds[1], kinds[2], kinds[7], kinds[10], kinds[11], kinds[15], kinds[17]] {
                    lines = push(lines, push(a, inst.Arg(col: 4, is: k)));
                    if most[n] > 3 {
                        for last in [kinds[1], kinds[10], kinds[17]] {
                            lines = push(lines, [a[0], a[1], inst.Arg(col: 4, is: k), inst.Arg(col: 5, is: last)]);
                        }
                    }
                }
            }
        }
        if has(seen, shapes[n]) && word != "mov" {
            lines = [];
        }
        seen[shapes[n]] = true;
        for args in lines {
            let c = encode.instruction(encode.start(), inst.OpId(n: n), args, 7, 1);
            if c.problem.why == "" {
                taken = taken + 1;
            } else if c.problem.line == 7 && c.problem.col >= 1 && c.problem.col <= 5 {
                refused = refused + 1;
            } else {
                print(f"{word} with {len(args)} operands: {c.problem.line}:{c.problem.col}: {c.problem.why}");
            }
        }
    }
    print(f"{taken} taken, {refused} refused");
}
"##;

/// No combination of operands stops the encoder. `mov [rdx], qword ptr [rdx]` once did.
#[test]
fn any_operands_are_taken_or_refused() {
    let out = on_stack(|| run(&compile(SWEEP), &[])).expect("it prints");
    print!("{out}");
    assert!(
        out.lines().count() == 1 && out.contains(" taken, "),
        "{out}"
    );
}

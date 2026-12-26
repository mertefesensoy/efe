//! The instructions of the assembler written in Efe against the list in section 6 of the
//! contract, which `asm_files/forms.txt` repeats. What the list doesn't name is an error.

mod asm_common;

use std::collections::BTreeSet;

use asm_common::{assemble, compile, golden, on_stack, run, text};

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

/// The forms of rows as in `forms.txt`, one by one: `mov | r64,r64`.
fn forms(rows: &str) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for row in rows.lines() {
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = row.split('|').map(str::trim).collect();
        let [names, forms, bits] = parts[..] else {
            panic!("three parts in `{row}`");
        };
        for name in names.split(", ") {
            for form in forms.split(' ') {
                let sized = form.split(',').any(|p| p == "r" || p == "m");
                assert_eq!(sized, !bits.is_empty(), "{row}");
                for size in if sized { bits } else { "-" }.split(' ') {
                    let form: Vec<String> = form
                        .split(',')
                        .map(|p| match p {
                            "r" | "m" => format!("{p}{size}"),
                            _ => p.to_owned(),
                        })
                        .collect();
                    all.insert(format!("{name} | {}", form.join(",")));
                }
            }
        }
    }
    all
}

/// Instructions that the contract names and the table doesn't have yet.
const NOT_BUILT: [&str; 28] = [
    "movd",
    "movq",
    "movss",
    "movsd",
    "addss",
    "addsd",
    "subss",
    "subsd",
    "mulss",
    "mulsd",
    "divss",
    "divsd",
    "sqrtss",
    "sqrtsd",
    "ucomiss",
    "ucomisd",
    "cvtsi2ss",
    "cvtsi2sd",
    "cvttss2si",
    "cvttsd2si",
    "cvtss2sd",
    "cvtsd2ss",
    "movaps",
    "movups",
    "xorps",
    "andps",
    "andnps",
    "orps",
];

fn mnemonic(form: &str) -> &str {
    form.split(" | ").next().expect("a mnemonic")
}

/// The contract's list and the table, in both directions, over all kinds, sizes and
/// numbers of operands. The only difference is what `NOT_BUILT` has, and all of that is
/// still one.
#[test]
fn the_forms_of_the_contract() {
    let named = forms(&text(&golden("forms.txt")));
    let out = on_stack(|| run(&compile(FORMS), &[])).expect("it prints");
    let taken: BTreeSet<String> = out.lines().map(str::to_owned).collect();
    assert_eq!(taken.len(), out.lines().count(), "a form is there twice");
    let extra: Vec<&String> = taken.difference(&named).collect();
    assert!(extra.is_empty(), "accepted, but not named: {extra:?}");
    let missing: Vec<&String> = named.difference(&taken).collect();
    let later: Vec<&String> = named
        .iter()
        .filter(|f| NOT_BUILT.contains(&mnemonic(f)))
        .collect();
    assert_eq!(missing, later, "named, but refused");
    for name in NOT_BUILT {
        assert!(later.iter().any(|f| mnemonic(f) == name), "{name}");
    }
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
            "m8" => "byte ptr [rdx]",
            "m16" => "word ptr [rdx]",
            "m32" => "dword ptr [rdx]",
            "m64" => "qword ptr [rdx]",
            "m128" => "xmmword ptr [rdx]",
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
        if NOT_BUILT.contains(&mnemonic(&form)) {
            continue;
        }
        source.push_str(&line(&form));
        source.push('\n');
        count += 1;
    }
    let got = &assemble(&[&source])[0];
    assert!(got.starts_with("object 1\n"), "{got}\n{source}");
    assert!(count > 510, "{count}");
}

/// The examples in the table of AVX2 and F16C forms in `backend.md`, which is a part of the
/// contract: all of its rows but those of the integer instructions.
fn avx_examples() -> Vec<String> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/self-hosting/backend.md");
    let document = text(&path);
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

/// What the contract names and the assembler doesn't have yet: `assembly.md` lists it at the
/// end of its section 6. Each form is an error with its place, and never other bytes. An
/// example that gets built moves to a test that it is accepted, so none is ever in neither.
#[test]
fn what_is_not_built_yet_is_refused() {
    let named = forms(&text(&golden("forms.txt")));
    let sse: Vec<String> = named
        .iter()
        .filter(|f| NOT_BUILT.contains(&mnemonic(f)))
        .map(|f| line(f))
        .collect();
    let avx = avx_examples();
    // The counts in `assembly.md`.
    assert_eq!((sse.len(), avx.len()), (60, 46));
    let lines: Vec<String> = sse.into_iter().chain(avx).collect();
    let sources: Vec<String> = lines
        .iter()
        .map(|l| format!(".intel_syntax noprefix\n.text\nfn.a:\nret\n  {l}\npush eax\n"))
        .collect();
    for (line, got) in lines.iter().zip(assemble(&sources)) {
        let word = line.split(' ').next().expect("a word");
        assert_eq!(
            got,
            format!("5:3: expected an instruction, but found `{word}`"),
            "{line}"
        );
    }
}

/// Instructions and forms that the contract doesn't name, and LLVM accepts. `std` matters
/// most: `rep movsb` has to run upwards. Others change how floats are computed, or round once
/// where the interpreter rounds twice.
#[test]
fn what_is_not_named_is_refused() {
    const UNKNOWN: [&str; 9] = [
        "std",
        "cld",
        "ldmxcsr dword ptr [rsp]",
        "vldmxcsr dword ptr [rsp]",
        "fxrstor [rsp]",
        "xrstor [rsp]",
        "vfmadd231ps ymm0, ymm1, ymm2",
        "vfmadd231ss xmm0, xmm1, xmm2",
        "movsb",
    ];
    const FORMS: [(&str, &str); 5] = [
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
/// and size, and `imul` with three. Prints how many were taken and refused, and each that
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
    for key in keys(table.TABLE.shapes) {
        let mut rest = key;
        let mut shape = "";
        while rest & 4095 >= 512 {
            shape = f"{rest & 4095} {shape}";
            rest = rest >> 12;
        }
        shapes[rest] = get_or(shapes, rest, "") + shape + "|";
    }
    let mut seen: map[str, bool] = [:];
    let mut taken = 0;
    let mut refused = 0;
    let mut n = -1;
    for word in table.TABLE.names {
        n = n + 1;
        let mut lines = push(concat(ones, twos), []);
        if word == "imul" {
            for a in twos {
                for k in [kinds[0], kinds[1], kinds[2], kinds[7], kinds[11], kinds[15]] {
                    lines = push(lines, push(a, inst.Arg(col: 4, is: k)));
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
            } else if c.problem.line == 7 && c.problem.col >= 1 && c.problem.col <= 4 {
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

//! Whole files through the assembler written in Efe (`compiler/asm/assemble.efe` and
//! `jumps.efe`): sections, labels, jumps, names, relocations and imports.
//!
//! `EFE_BLESS=1` writes the expected results in `asm_files/` anew. **They are the
//! assembler's own then**, and need a comparison with LLVM's before they are committed.

mod asm_common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use asm_common::{
    Random, bless, cases, compile, compile_changed, compiler, golden, on_stack, run, setting, text,
};
use efe_ir::Module;

/// Prints, for each argument, the object of that file as `object.text` writes it, or
/// the error, and then a line `--`.
const ASSEMBLE: &str = r#"
import asm.assemble;
import object;

fn main(args: list[str]) {
    for src in args {
        match assemble.assemble(src) {
            Result.Ok(v) => {
                let broken = object.broken(v);
                print(if broken == "" { object.text(v) } else { "broken: " + broken });
            }
            Result.Err(e) => { print(f"{e.line}:{e.col}: {e.why}"); }
        }
        print("--");
    }
}
"#;

/// The object of each file, or its error. No file stops the interpreter.
fn assemble<S: AsRef<str>>(sources: &[S]) -> Vec<String> {
    static ASSEMBLER: OnceLock<Module> = OnceLock::new();
    assemble_with(ASSEMBLER.get_or_init(|| compile(ASSEMBLE)), sources)
}

fn assemble_with<S: AsRef<str>>(program: &Module, sources: &[S]) -> Vec<String> {
    let args: Vec<&str> = sources.iter().map(AsRef::as_ref).collect();
    let out = on_stack(|| run(program, &args)).expect("it prints");
    let mut got: Vec<String> = out.split("--\n").map(|o| o.trim_end().to_owned()).collect();
    assert_eq!(got.pop().as_deref(), Some(""));
    assert_eq!(got.len(), sources.len());
    got
}

/// What stands before each text of `functions.txt`, and before each piece of code here.
const HEAD: &str = ".intel_syntax noprefix\n.text\n";

/// `n` bytes of code, in as few lines as these have.
fn code_of(n: usize) -> String {
    const CODE: [(usize, &str); 10] = [
        (10, "movabs rax, 0\n"),
        (9, "cmp qword ptr [rsp + 1000], 5\n"),
        (8, "mov rax, qword ptr [rsp + 1000]\n"),
        (7, "mov rax, 1\n"),
        (6, "add rax, 1000\n"),
        (5, "mov eax, 1\n"),
        (4, "add rax, 1\n"),
        (3, "mov rax, rbx\n"),
        (2, "xor eax, eax\n"),
        (1, "int3\n"),
    ];
    let (mut out, mut left) = (String::new(), n);
    for (size, line) in CODE {
        out.push_str(&line.repeat(left / size));
        left %= size;
    }
    out
}

/// `.text` of an object: its bytes as in a file of cases, and its relocations there.
fn code(object: &str) -> (String, String) {
    assert!(object.starts_with("object 1\n"), "{object}");
    let (mut bytes, mut relocs, mut inside) = (Vec::new(), Vec::new(), false);
    for line in object.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if line.starts_with("  ") {
            if inside {
                bytes.extend(words.iter().map(|b| b.to_uppercase()));
            }
        } else {
            inside = line.starts_with("section .text ");
            if let ["reloc", ".text", at, how, name, ..] = words[..] {
                let how = match how {
                    "rel32" => "REL32",
                    "addr64" => "ADDR64",
                    _ => "ADDR32NB",
                };
                relocs.push(format!("{at}:{how}:{name}"));
            }
        }
    }
    (bytes.join(" "), relocs.join(" "))
}

/// The object of the example that both contracts share, exactly, and one of a file
/// that has every section, comes back to `.text`, and uses names before they are
/// defined.
#[test]
fn whole_objects() {
    let files = [
        ("text/hello.s", "whole/hello.obj.txt"),
        ("whole/sections.s", "whole/sections.obj.txt"),
    ];
    let got = assemble(&files.map(|f| text(&golden(f.0))));
    for ((source, object), got) in files.iter().zip(got) {
        if std::env::var_os("EFE_BLESS").is_some() {
            std::fs::write(golden(object), format!("{got}\n")).expect("write the object");
        }
        assert_eq!(got, text(&golden(object)).trim_end(), "{source}");
    }
    // The writer refuses this one, since it has no `_start`.
    assert_eq!(assemble(&[".intel_syntax noprefix\n"]), ["object 1"]);
}

/// `object` with every import in `kernel32.dll`. A text can't say which DLL a function is
/// in, so it is always that one. The object of `pointers.s` names two others, so that
/// the writer is tested with several.
fn only_kernel32(object: &str) -> String {
    object
        .replace(" ws2_32.dll ", " kernel32.dll ")
        .replace(" ntdll.dll ", " kernel32.dll ")
}

/// The programs that the executable writer is tested with: their objects were made by
/// hand from the same texts. `asm_files/pe/` has copies of them.
#[test]
fn objects_of_the_writer() {
    let names = ["pointers", "dump", "frames"];
    let got = assemble(&names.map(|n| text(&golden(&format!("pe/{n}.s")))));
    for (name, got) in names.iter().zip(got) {
        let object = only_kernel32(&text(&golden(&format!("pe/{name}.obj.txt"))));
        assert_eq!(got, object.trim_end(), "{name}");
    }
}

/// Functions with their jumps, and names in the same section and in others.
#[test]
fn functions() {
    let path = golden("functions.txt");
    let sources = |texts: &[String]| -> Vec<String> {
        texts
            .iter()
            .map(|t| format!("{HEAD}{}\n", t.replace("\\n", "\n")))
            .collect()
    };
    if std::env::var_os("EFE_BLESS").is_some() {
        bless(&path, |texts| {
            assemble(&sources(texts)).iter().map(|o| code(o)).collect()
        });
    }
    let cases = cases(&path);
    let texts: Vec<String> = cases.iter().map(|c| c.2.clone()).collect();
    for ((bytes, relocs, text), got) in cases.iter().zip(assemble(&sources(&texts))) {
        assert_eq!(code(&got), (bytes.clone(), relocs.clone()), "{text}");
    }
}

/// The most passes that jumps can take: each one just reaches its label until the next
/// one becomes long, and the last one doesn't reach its own.
#[test]
fn every_jump_waits_for_the_next() {
    const N: usize = 150;
    let mut source = format!("{HEAD}fn.a:\n");
    for i in 0..N {
        // 100 bytes for each jump, and 127 from its end to its label.
        source.push_str(&format!("jne .L{i}\n{}", code_of(27)));
        if i > 0 {
            source.push_str(&format!(".L{}:\n", i - 1));
        }
        source.push_str(&code_of(71));
    }
    source.push_str(&format!("{}.L{}:\n", code_of(30), N - 1));
    let alone = |n| format!("{HEAD}fn.a:\n{}", code_of(n));
    let got: Vec<(Vec<u8>, String)> = assemble(&[source, alone(27), alone(71), alone(30)])
        .iter()
        .map(|object| {
            let (bytes, relocs) = code(object);
            let byte = |b| u8::from_str_radix(b, 16).expect("a byte");
            (bytes.split(' ').map(byte).collect(), relocs)
        })
        .collect();
    // All are long, so there are 104 bytes for each, and 131 to each label.
    let mut expected = Vec::new();
    for i in 0..N {
        expected.extend([0x0F, 0x85, if i < N - 1 { 131 } else { 128 }, 0, 0, 0]);
        expected.extend(&got[1].0);
        expected.extend(&got[2].0);
    }
    expected.extend(&got[3].0);
    assert_eq!(expected.len(), 104 * N + 30);
    assert!(got[0].0 == expected && got[0].1.is_empty());
}

/// `name + n` stays inside the name's section or points at its end. LLVM accepts all of
/// these texts, so it is no reference here.
#[test]
fn offsets_stay_inside_the_section() {
    // `fn.b` is at 8 of 28 bytes, `str.1` at 5 of 13, `global.b` at 8 of 24.
    const REST: &str = "fn.b:\nmovabs rax, 0\nmovabs rax, 0\n.section .rdata,\"dr\"\nstr.0:\n.zero 5\nstr.1:\n\
                        .zero 8\n.bss\nglobal.a:\n.zero 8\nglobal.b:\n.zero 16\n.data\nglobal.c:\n";
    let mut sources = Vec::new();
    let mut expected = Vec::new();
    for (name, first, last) in [("fn.b", -8, 20), ("str.1", -5, 8), ("global.b", -8, 16)] {
        for n in [first - 1, first, -1, 0, 1, last, last + 1] {
            let sign = if n < 0 { '-' } else { '+' };
            let to = format!("{name} {sign} {}", i64::abs(n));
            let error = |at: &str| {
                format!(
                    "{at}: expected `{name}` with a number from {first} to {last}, inside its \
                     section, but found {n}"
                )
            };
            // Seven bytes of code each, and an address of eight or four bytes.
            for (code, data, at) in [
                (
                    format!("lea rax, [rip + {to}]\n"),
                    ".quad 0".to_owned(),
                    "4:17",
                ),
                (code_of(7), format!(".quad {to}"), "21:7"),
                (code_of(7), format!(".rva {to}"), "21:6"),
            ] {
                sources.push(format!("{HEAD}fn.a:\n{code}ret\n{REST}{data}\n"));
                expected.push(if n < first || n > last {
                    error(at)
                } else {
                    String::new()
                });
            }
        }
    }
    let got = assemble(&sources);
    for ((source, expected), got) in sources.iter().zip(expected).zip(got) {
        let error = if got.starts_with("object 1\n") {
            ""
        } else {
            &*got
        };
        assert_eq!(error, expected, "{source}");
    }
}

/// The files of `whole/errors.txt`, each with its error. Comments and empty lines
/// between two files belong to neither.
fn refused() -> Vec<(String, String)> {
    let (mut files, mut source) = (Vec::new(), String::new());
    for line in text(&golden("whole/errors.txt")).lines() {
        if let Some(error) = line.strip_prefix("=> ") {
            files.push((std::mem::take(&mut source), error.to_owned()));
        } else if !source.is_empty() || !(line.is_empty() || line.starts_with("# ")) {
            source.push_str(line);
            source.push('\n');
        }
    }
    files
}

/// One refused file for each rule that takes more than a line, and more for the rule on
/// offsets, with the error's place and text.
#[test]
fn refused_files() {
    let files = refused();
    let sources: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    let got = assemble(&sources);
    if std::env::var_os("EFE_BLESS").is_some() {
        let (path, mut got) = (golden("whole/errors.txt"), got.iter());
        let mut out = String::new();
        for line in text(&path).lines() {
            match line.strip_prefix("=> ") {
                Some(_) => out.push_str(&format!("=> {}", got.next().expect("a result"))),
                None => out.push_str(line),
            }
            out.push('\n');
        }
        std::fs::write(&path, out).expect("write the errors");
        return;
    }
    assert!(files.len() > 60);
    for ((source, error), got) in files.iter().zip(&got) {
        assert_eq!(got, error, "{source}");
    }
}

/// What drafts 6 and 7 of the contract refuse and earlier ones didn't, as far as it is
/// found here and not by the parser alone: the rule, the text after `HEAD`, and the error.
/// LLVM accepts most of these texts, so nothing else would notice a missing check.
const REFUSALS: [(&str, &str, &str); 26] = [
    (
        "imul r, n",
        "fn.a:\nimul rax, 5\n",
        "4:11: expected a 64-bit register or `qword ptr […]`, but found 5",
    ),
    (
        "imul m, n",
        "fn.a:\nimul qword ptr [rcx], 5\n",
        "4:6: expected a register of 16, 32 or 64 bits, but found `qword ptr […]`",
    ),
    (
        "imul r, r, and no number",
        "fn.a:\nimul rax, rbx,\n",
        "4:15: expected a register, a number, an address or a label, but found the end of the line",
    ),
    (
        "imul r, m, and no number",
        "fn.a:\nimul rax, qword ptr [rcx],\n",
        "4:27: expected a register, a number, an address or a label, but found the end of the line",
    ),
    (
        "imul r, r, r",
        "fn.a:\nimul rax, rbx, rcx\n",
        "4:16: expected a number from -2147483648 to 2147483647, but found a 64-bit register",
    ),
    (
        "imul r, r, n, n",
        "fn.a:\nimul rax, rbx, 5, 6\n",
        "4:19: `imul` takes 1 to 3 operands, but has 4 operands",
    ),
    (
        "imul r, m, n, n",
        "fn.a:\nimul rax, qword ptr [rcx], 5, 6\n",
        "4:31: `imul` takes 1 to 3 operands, but has 4 operands",
    ),
    // An offset that no section holds is an error at once. `push eax` is one too, and
    // would come first if the offset waited for the end of the file.
    (
        "+ 2^31, code",
        "fn.a:\nlea rax, [rip + fn.a + 2147483648]\npush eax\n",
        "4:24: expected a number from 0 to 2147483647, but found `2147483648`",
    ),
    (
        "- 2^31 - 1, code",
        "fn.a:\nlea rax, [rip + fn.a - 2147483649]\npush eax\n",
        "4:24: expected a number from 0 to 2147483648, but found `2147483649`",
    ),
    (
        "- 2^31 before a number",
        "fn.a:\ncmp dword ptr [rip + fn.a - 2147483648], 5\npush eax\n",
        "4:22: expected `fn.a` with a number from -2147483647 to 2147483647, but found -2147483648",
    ),
    (
        "+ 2^31, .quad",
        ".data\nglobal.x:\n.quad global.x + 2147483648\npush eax\n",
        "5:18: expected a number from 0 to 2147483647, but found `2147483648`",
    ),
    (
        "- 2^31 - 1, .quad",
        ".data\nglobal.x:\n.quad global.x - 2147483649\npush eax\n",
        "5:18: expected a number from 0 to 2147483648, but found `2147483649`",
    ),
    (
        "+ 2^31, .rva",
        ".data\nglobal.x:\n.rva global.x + 2147483648\npush eax\n",
        "5:17: expected a number from 0 to 2147483647, but found `2147483648`",
    ),
    (
        "- 2^31 - 1, .rva",
        ".data\nglobal.x:\n.rva global.x - 2147483649\npush eax\n",
        "5:17: expected a number from 0 to 2147483648, but found `2147483649`",
    ),
    // `str.1` is at 2 of 5 bytes.
    (
        "one byte past the section",
        "fn.a:\nlea rax, [rip + str.1 + 4]\n.section .rdata,\"dr\"\nstr.0:\n.zero 2\nstr.1:\n.zero 3\n",
        "4:17: expected `str.1` with a number from -2 to 3, inside its section, but found 4",
    ),
    (
        "one byte before the section",
        "fn.a:\nlea rax, [rip + str.1 - 3]\n.section .rdata,\"dr\"\nstr.0:\n.zero 2\nstr.1:\n.zero 3\n",
        "4:17: expected `str.1` with a number from -2 to 3, inside its section, but found -3",
    ),
    (
        "import slot + 1",
        "fn.a:\nlea rax, [rip + __imp_F + 1]\n",
        "4:17: an import slot takes no offset, but `__imp_F` has 1",
    ),
    (
        "import slot - 1, .quad",
        ".data\nglobal.x:\n.quad __imp_F - 1\n",
        "5:7: an import slot takes no offset, but `__imp_F` has -1",
    ),
    (
        "import slot without a function",
        "fn.a:\ncall qword ptr [rip + __imp_]\n",
        "4:23: expected a name, but found `__imp_`: an import slot has the name of its function behind `__imp_`",
    ),
    (
        "instruction in .data",
        ".data\nglobal.x:\nret\n",
        "5:1: instructions stand only in `.text`",
    ),
    (
        "instruction in .rdata",
        ".section .rdata,\"dr\"\nstr.0:\nmov eax, 1\n",
        "5:1: instructions stand only in `.text`",
    ),
    (
        "instruction in .bss",
        ".bss\nglobal.x:\nret\n",
        "5:1: instructions stand only in `.text`",
    ),
    (
        "local label in .data",
        ".data\nglobal.x:\n.byte 1\n.L1:\n.byte 2\n",
        "6:1: local labels stand only in `.text`",
    ),
    (
        "local label in .bss",
        ".bss\nglobal.x:\n.zero 1\n.L1:\n.zero 1\n",
        "6:1: local labels stand only in `.text`",
    ),
    (
        "2^30 + 1 bytes in .bss",
        ".bss\nglobal.x:\n.zero 1073741824\n.zero 1\n",
        "6:1: `.bss` would have more than 1073741824 bytes",
    ),
    (
        "2^30 + 1 bytes in .data",
        ".data\nglobal.x:\n.byte 1\n.zero 1073741824\n",
        "6:1: `.data` would have more than 1073741824 bytes",
    ),
];

/// Each refusal by itself. All that are wrong are named.
#[test]
fn refusals_of_drafts_6_and_7() {
    let sources = REFUSALS.map(|r| format!("{HEAD}{}", r.1));
    let mut wrong = String::new();
    for ((rule, _, error), got) in REFUSALS.iter().zip(assemble(&sources)) {
        if got != *error {
            let first = got.lines().next().unwrap_or_default();
            wrong.push_str(&format!("{rule}: {first}\n"));
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// Every directive that makes data, in a function and before the first one, also where it
/// makes no bytes. LLVM accepts them all in a function. The next line has another error, so
/// each is reported at once.
#[test]
fn no_data_in_text() {
    const DATA: [&str; 11] = [
        ".byte 1",
        ".byte 0x0f, 0xae, 0x14, 0x24", // `ldmxcsr dword ptr [rsp]`
        ".short 1",
        ".long 1",
        ".quad 1",
        ".quad fn.a",
        ".rva fn.a",
        ".ascii \"a\"",
        ".zero 1",
        ".zero 0",
        ".ascii \"\"",
    ];
    let (mut sources, mut expected) = (Vec::new(), Vec::new());
    for data in DATA {
        for (before, place) in [("fn.a:\nret\n", "5:3"), ("", "3:3")] {
            sources.push(format!("{HEAD}{before}  {data}\npush eax\n"));
            expected.push(format!(
                "{place}: `.text` holds only labels, instructions and `.p2align`: data stands \
                 in another section"
            ));
        }
    }
    assert_eq!(assemble(&sources), expected);
}

/// The most bytes in `.text`. A gigabyte of instructions is too much for a test, so the
/// limit is 140 bytes here. What can pass it is an instruction, padding, and a jump that
/// becomes long, which is found at the end of its function.
#[test]
fn largest_text() {
    let program = compile_changed(
        ASSEMBLE,
        "asm/assemble.efe",
        "let MOST = 1073741824;",
        "let MOST = 140;",
    );
    let jump = |n| format!("jmp .L1\n{}.L1:\n{}", code_of(128), code_of(n));
    let files = [
        (code_of(139) + "ret\n", ""),
        (code_of(140) + "  ret\n", "18:3"),
        (code_of(135) + ".p2align 2, 0xcc\nfn.b:\nret\n", ""),
        (code_of(135) + ".p2align 4, 0xcc\nfn.b:\n", "18:1"),
        // 140 and 141 bytes, 3 of them because the jump is long.
        (jump(7) + "fn.b:\n", ""),
        (jump(8) + "fn.b:\n", "20:1"),
    ];
    let sources: Vec<String> = files
        .iter()
        .map(|f| format!("{HEAD}fn.a:\n{}", f.0))
        .collect();
    for ((source, place), got) in files.iter().zip(assemble_with(&program, &sources)) {
        if place.is_empty() {
            assert!(got.starts_with("object 1\n"), "{got}\n{source}");
        } else {
            let error = format!("{place}: `.text` would have more than 140 bytes");
            assert_eq!(got, error, "{source}");
        }
    }
}

/// `source` with one to three lines taken out, doubled elsewhere, exchanged, or put in
/// from `pool`.
fn mutant(r: &mut Random, source: &str, pool: &[&str]) -> String {
    let mut lines: Vec<&str> = source.lines().collect();
    for _ in 0..=r.below(3) {
        let (i, j) = (r.below(lines.len()), r.below(lines.len()));
        match r.below(4) {
            0 if lines.len() > 1 => {
                lines.remove(i);
            }
            1 => lines.insert(i, lines[j]),
            2 => lines.swap(i, j),
            _ => lines.insert(i, r.pick(pool)),
        }
    }
    lines.join("\n") + "\n"
}

/// Changed files never stop the interpreter, and an accepted one gives an object that
/// breaks none of the contract's rules. `EFE_ASMFILE_MUTANTS` and `EFE_ASMFILE_SEED` give
/// other files.
#[test]
fn changed_files() {
    let count = setting("EFE_ASMFILE_MUTANTS", 400);
    let seed = setting("EFE_ASMFILE_SEED", 20_261_224);
    let mut good: Vec<String> = cases(&golden("functions.txt"))
        .iter()
        .map(|c| format!("{HEAD}{}\n", c.2.replace("\\n", "\n")))
        .collect();
    good.push(text(&golden("text/hello.s")));
    good.push(text(&golden("whole/sections.s")));
    // Not those with a gigabyte of zeros: a change may bring them into a section whose
    // bytes are kept, and the interpreter needs many times that.
    good.extend(
        refused()
            .into_iter()
            .map(|f| f.0)
            .filter(|s| !s.is_empty() && !s.contains(".zero 10737418")),
    );
    let pool: Vec<&str> = good.iter().flat_map(|s| s.lines()).collect();
    let accepted: u64 = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|k| {
                let (good, pool) = (&good, &pool);
                scope.spawn(move || {
                    let mut r = Random::new(seed + k);
                    let sources: Vec<String> = (0..count.div_ceil(4))
                        .map(|_| {
                            let source = &good[r.below(good.len())];
                            mutant(&mut r, source, pool)
                        })
                        .collect();
                    let mut accepted = 0;
                    for (source, got) in sources.iter().zip(assemble(&sources)) {
                        assert!(!got.starts_with("broken"), "{got}\n{source}");
                        accepted += u64::from(got.starts_with("object 1"));
                    }
                    accepted
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .sum()
    });
    println!("{accepted} of {count} changed files were accepted");
    assert!(
        accepted > count / 20 && accepted < count / 2,
        "{accepted} of {count}"
    );
}

// ----- The driver, `compiler/asm_check.efe` -----

/// A folder of its own for one test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("make a folder");
    folder
}

/// Runs `asm_check.efe` with `efe` in `folder`: the exit status and what it says.
fn check(folder: &Path, args: &[&str]) -> (Option<i32>, String) {
    let driver = compiler().canonicalize().expect("the folder compiler/");
    let done = Command::new(env!("CARGO_BIN_EXE_efe"))
        .current_dir(folder)
        .arg("run")
        .arg(driver.join("asm_check.efe"))
        .arg("--")
        .args(args)
        .output()
        .expect("run efe");
    assert!(done.stdout.is_empty(), "{done:?}");
    let error = String::from_utf8(done.stderr).expect("it is text");
    (done.status.code(), error.replace("\r\n", "\n"))
}

/// The shared example of the contracts, through the parser, the encoder and `assemble`:
/// `hello.s` gives exactly `hello.obj.txt`, every byte of the file, on every system.
/// Nothing is trimmed and no line end is changed on either side.
#[test]
fn hello_s_gives_exactly_hello_obj_txt() {
    let folder = folder("asm_check_hello");
    let source = golden("text/hello.s").canonicalize().expect("hello.s");
    let source = source.to_str().expect("a path");
    let done = check(&folder, &[source, "hello.obj.txt"]);
    assert_eq!(done, (Some(0), String::new()));
    let expected = std::fs::read(golden("whole/hello.obj.txt")).expect("the shared object");
    let got = std::fs::read(folder.join("hello.obj.txt")).expect("the object");
    assert_eq!(expected.len(), 712);
    assert!(got == expected, "{}", String::from_utf8_lossy(&got));
}

/// From a file to a file: the shared example and the writer's three programs.
#[test]
fn from_file_to_file() {
    let folder = folder("asm_check_good");
    let programs = [
        ("text/hello.s", "whole/hello.obj.txt"),
        ("pe/dump.s", "pe/dump.obj.txt"),
        ("pe/frames.s", "pe/frames.obj.txt"),
        ("pe/pointers.s", "pe/pointers.obj.txt"),
    ];
    for (source, object) in programs {
        std::fs::write(folder.join("app.s"), text(&golden(source))).expect("write the text");
        let done = check(&folder, &["app.s", "app.obj.txt"]);
        assert_eq!(done, (Some(0), String::new()), "{source}");
        let expected = only_kernel32(&text(&golden(object)));
        assert_eq!(text(&folder.join("app.obj.txt")), expected, "{source}");
    }
}

/// One error from each stage, and files that aren't there or aren't text: one line that
/// says where, exit status 4, and the object that was there stays.
#[test]
fn errors_of_the_driver() {
    let folder = folder("asm_check_bad");
    let head = b".intel_syntax noprefix\n.text\n_start:\n";
    let cases: [(&[u8], &str); 6] = [
        // The parser, the encoder, the end of a function, and the end of the file.
        (
            b"  mov rax, [rbx\n",
            "4:16: expected `+`, `-` or `]`, but found the end of the line",
        ),
        (
            b"  ret\n  push eax\n",
            "5:8: expected a 64-bit register, but found a 32-bit register",
        ),
        (b"  jmp .L1\n", "4:7: `.L1` isn't in this function"),
        (b"  call fn.f\n  ret\n", "4:8: `fn.f` isn't defined"),
        // Text, but not ASCII, and no text at all.
        (
            b"  ret # \xC3\xA9\n",
            "4:9: expected the rest of the comment, but found the character U+00E9: the file is ASCII",
        ),
        (
            b"  ret\n  \xFF\n",
            "5:3: expected ASCII text, but found the byte 0xff",
        ),
    ];
    std::fs::write(folder.join("old.txt"), "old").expect("write the object");
    for (source, error) in cases {
        std::fs::write(folder.join("app.s"), [head, source].concat()).expect("write the text");
        let done = check(&folder, &["app.s", "old.txt"]);
        assert_eq!(done, (Some(4), format!("app.s:{error}\n")));
    }
    let (status, error) = check(&folder, &["missing.s", "old.txt"]);
    assert!(
        status == Some(4) && error.starts_with("missing.s: "),
        "{error}"
    );
    let (status, error) = check(&folder, &["app.s"]);
    assert!(status == Some(4) && error.starts_with("usage: "), "{error}");
    assert_eq!(text(&folder.join("old.txt")), "old");
}

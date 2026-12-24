//! Whole files through the assembler written in Efe (`compiler/asm/assemble.efe` and
//! `jumps.efe`): sections, labels, jumps, names, relocations and imports.
//!
//! `EFE_BLESS=1` writes the expected results in `asm_files/` anew. **They are the
//! assembler's own then**, and need a comparison with LLVM's before they are committed.

mod asm_common;

use std::sync::OnceLock;

use asm_common::{Random, bless, cases, compile, golden, on_stack, run, setting, text};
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
    let program = ASSEMBLER.get_or_init(|| compile(ASSEMBLE));
    let args: Vec<&str> = sources.iter().map(AsRef::as_ref).collect();
    let out = on_stack(|| run(program, &args)).expect("it prints");
    let mut got: Vec<String> = out.split("--\n").map(|o| o.trim_end().to_owned()).collect();
    assert_eq!(got.pop().as_deref(), Some(""));
    assert_eq!(got.len(), sources.len());
    got
}

/// What stands before each text of `functions.txt`, and before each piece of code here.
const HEAD: &str = ".intel_syntax noprefix\n.text\n";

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

/// The programs that the executable writer is tested with: their objects were made by
/// hand from the same texts. `asm_files/pe/` has copies of them.
#[test]
fn objects_of_the_writer() {
    let names = ["pointers", "dump", "frames"];
    let got = assemble(&names.map(|n| text(&golden(&format!("pe/{n}.s")))));
    for (name, got) in names.iter().zip(got) {
        // A text can't say which DLL a function is in: it is always `kernel32.dll`.
        // This object names two others, so that the writer is tested with several.
        let object = text(&golden(&format!("pe/{name}.obj.txt")))
            .replace(" ws2_32.dll ", " kernel32.dll ")
            .replace(" ntdll.dll ", " kernel32.dll ");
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
        source.push_str(&format!("jne .L{i}\n.zero 27\n"));
        if i > 0 {
            source.push_str(&format!(".L{}:\n", i - 1));
        }
        source.push_str(".zero 71\n");
    }
    source.push_str(&format!(".zero 30\n.L{}:\n", N - 1));
    let (bytes, relocs) = code(&assemble(&[source])[0]);
    // All are long, so there are 104 bytes for each, and 131 to each label.
    let mut expected = Vec::new();
    for i in 0..N {
        expected.extend([0x0F, 0x85, if i < N - 1 { 131 } else { 128 }, 0, 0, 0]);
        expected.resize(104 * (i + 1), 0_u8);
    }
    expected.resize(104 * N + 30, 0);
    let bytes: Vec<u8> = bytes
        .split(' ')
        .map(|b| u8::from_str_radix(b, 16).expect("a byte"))
        .collect();
    assert!(bytes == expected && relocs.is_empty());
}

/// `name + n` stays inside the name's section or points at its end. LLVM accepts all of
/// these texts, so it is no reference here.
#[test]
fn offsets_stay_inside_the_section() {
    // `fn.b` is at 1 of 21 bytes or more, `str.1` at 5 of 13, `global.b` at 8 of 24.
    const REST: &str = "fn.b:\n.zero 20\n.section .rdata,\"dr\"\nstr.0:\n.zero 5\nstr.1:\n\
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
                    format!("lea rax, [rip + {to}]"),
                    ".quad 0".to_owned(),
                    "4:17",
                ),
                (".zero 7".to_owned(), format!(".quad {to}"), "20:7"),
                (".zero 7".to_owned(), format!(".rva {to}"), "20:6"),
            ] {
                sources.push(format!("{HEAD}fn.a:\n{code}\nret\n{REST}{data}\n"));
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

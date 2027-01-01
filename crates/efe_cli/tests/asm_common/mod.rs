//! For the tests of the assembler written in Efe: compiles a small Efe program
//! that imports modules from `compiler/`, and runs it in this process.
//!
//! A module is found through the imports, so a new file in `compiler/asm/` needs
//! no entry in any list here.

#![allow(dead_code)] // Each test file uses a part of this.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use efe_interp::{Options, Stop};
use efe_ir::Module;
use efe_resolve::Sources;

/// The folder `compiler/`, where every import starts.
pub fn compiler() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../compiler")
}

/// The text of a file, with LF line ends on every system.
pub fn text(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// Adds the modules that `src` imports, each after the ones it imports itself. `read`
/// gives the text of a file in `compiler/`. `open` has the modules from the entry down to `src`. Importing one of them is a cycle,
/// which `efe` refuses too, before it calls the parts used here.
fn add_imports(
    sources: &mut Sources,
    seen: &mut HashSet<String>,
    open: &mut Vec<String>,
    src: &str,
    read: &dyn Fn(&str) -> String,
) {
    for import in &efe_parser::parse(src).file.imports {
        let name = import.module_name();
        assert!(
            !open.contains(&name),
            "import cycle: {} -> {name}",
            open.join(" -> ")
        );
        if seen.insert(name.clone()) {
            let path = format!("{}.efe", name.replace('.', "/"));
            let module = read(&path);
            open.push(name.clone());
            add_imports(sources, seen, open, &module, read);
            open.pop();
            sources.push(Some(name), path, &module);
        }
    }
}

/// The program `entry`, as if it stood in `compiler/`. Any diagnostic fails the test.
pub fn compile(entry: &str) -> Module {
    compile_from(entry, &|path| text(&compiler().join(path)))
}

/// `compile` with `to` in place of `from` in the file `path` of `compiler/`. With it a
/// test reaches a limit that is too far away for one.
pub fn compile_changed(entry: &str, path: &str, from: &str, to: &str) -> Module {
    let before = text(&compiler().join(path));
    assert_eq!(before.matches(from).count(), 1, "`{from}` in {path}");
    compile_from(entry, &|p| {
        let module = text(&compiler().join(p));
        if p == path {
            module.replace(from, to)
        } else {
            module
        }
    })
}

fn compile_from(entry: &str, read: &dyn Fn(&str) -> String) -> Module {
    let mut sources = Sources::default();
    add_imports(
        &mut sources,
        &mut HashSet::new(),
        &mut Vec::new(),
        entry,
        read,
    );
    sources.push(None, "entry.efe".to_owned(), entry);
    let parsed = sources.parse();
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, &sources, None);
    assert!(!resolved.has_errors(), "{:#?}", resolved.diagnostics);
    let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, &sources);
    assert!(!checked.has_errors(), "{:#?}", checked.diagnostics);
    let module =
        efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked).expect("it lowers");
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}");
    module
}

/// Runs `f` on a thread with the stack that `efe run` has.
pub fn on_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn a thread");
        match worker.join() {
            Ok(value) => value,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// What `program` prints, or the error that its `main` returns. Call it inside
/// `on_stack`. An argument can hold a whole assembly file, so no test needs one on
/// disk. If the interpreter stops the program, the test fails: no input may do that.
pub fn run(program: &Module, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let mut out = Vec::new();
    match efe_interp::run_with_args(program, &args, &mut out, &Options::default()) {
        Ok(end) => match end.error {
            None => Ok(String::from_utf8(out).expect("the output is UTF-8")),
            Some(e) => Err(e),
        },
        Err(Stop::Error(e)) => panic!("the program stopped: {}\nwith {args:?}", e.message),
        Err(other) => panic!("the program stopped: {other:?}"),
    }
}

// ----- The assembler -----

/// Prints, for each argument, the object of that file as `object.text` writes it, or
/// the error, and then a line `--`.
pub const ASSEMBLE: &str = r#"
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
pub fn assemble<S: AsRef<str>>(sources: &[S]) -> Vec<String> {
    static ASSEMBLER: OnceLock<Module> = OnceLock::new();
    assemble_with(ASSEMBLER.get_or_init(|| compile(ASSEMBLE)), sources)
}

pub fn assemble_with<S: AsRef<str>>(program: &Module, sources: &[S]) -> Vec<String> {
    let args: Vec<&str> = sources.iter().map(AsRef::as_ref).collect();
    let out = on_stack(|| run(program, &args)).expect("it prints");
    let mut got: Vec<String> = out.split("--\n").map(|o| o.trim_end().to_owned()).collect();
    assert_eq!(got.pop().as_deref(), Some(""));
    assert_eq!(got.len(), sources.len());
    got
}

// ----- Files of expected results -----

/// A file in `asm_files/`.
pub fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/asm_files")
        .join(name)
}

/// One of the executable writer's test files, which its own tests read too.
pub fn writers(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/pe_files")
        .join(name)
}

/// The lines of a file of cases: `bytes | relocations | text`. The check against
/// `llvm-mc` reads the same format.
pub fn cases(path: &Path) -> Vec<(String, String, String)> {
    text(path)
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.splitn(3, '|').map(|p| p.trim().to_owned());
            let mut next = || parts.next().expect("three parts");
            (next(), next(), next())
        })
        .collect()
}

/// Writes the bytes and relocations of a file of cases anew, as `assemble` gives them
/// for its texts, and keeps the rest.
pub fn bless(path: &Path, assemble: impl FnOnce(&[String]) -> Vec<(String, String)>) {
    let lines: Vec<String> = cases(path).into_iter().map(|c| c.2).collect();
    let mut got = assemble(&lines).into_iter().zip(&lines);
    let mut out = String::new();
    for line in text(path).lines() {
        if line.is_empty() || line.starts_with('#') {
            out.push_str(line);
        } else {
            let ((bytes, relocs), text) = got.next().expect("a result");
            let gap = if relocs.is_empty() { "" } else { " " };
            out.push_str(&format!("{bytes} |{gap}{relocs} | {text}"));
        }
        out.push('\n');
    }
    std::fs::write(path, out).expect("write the cases");
}

/// `backend.md`, whose section 12 has the table of AVX2 and F16C.
pub fn backend() -> String {
    text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/self-hosting/backend.md"))
}

/// The kernel that `backend.md` shows, as a whole file: eight `f32` rounded to `bf16`.
pub fn kernel() -> String {
    let document = backend();
    let (_, code) = document
        .split_once("\n```asm\nrt.raw.bf16_8:\n")
        .expect("the kernel");
    let (code, _) = code.split_once("```\n").expect("its end");
    format!(
        ".intel_syntax noprefix\n.text\nrt.raw.bf16_8:\n{code}.section .rdata,\"dr\"\n\
         rt.raw.lowest_bit:\n.long 1\nrt.raw.below_half:\n.long 0x7fff\n\
         rt.raw.quiet_bit:\n.long 0x40\n"
    )
}

// ----- The contract's list of forms -----

/// The forms of rows as in `forms.txt`, one by one: `mov | r64,r64`.
pub fn forms(rows: &str) -> BTreeSet<String> {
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

/// True for a form of AVX2 or F16C, of `mov | r64,r64` and the like. Each of these instructions
/// has a VEX prefix, and no other one begins with `v`.
pub fn is_vex(form: &str) -> bool {
    form.starts_with('v')
}

// ----- Random input -----

/// The number in an environment variable, or `default`.
pub fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |v| v.parse().expect("a number"))
}

/// Random numbers from a seed: xorshift64*.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let high = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32;
        usize::try_from(high).expect("32 bits") % n
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

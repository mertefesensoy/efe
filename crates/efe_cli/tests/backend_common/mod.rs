//! For the tests of the native backend: lowers Efe programs to IR, and runs the backend,
//! which is written in Efe, in this process.
//!
//! `compile_tool` to `run` are like those of the assembler's tests (`asm_common`). These also
//! read tools from other folders, and give the sources back that a report quotes.

#![allow(dead_code)] // Each test file uses a part of this.

pub mod blocks;
pub mod containers;
pub mod float_text;
pub mod floats;
pub mod flow;
pub mod held;
#[cfg(windows)]
pub mod lines;
#[cfg(windows)]
pub mod native;
pub mod nested;
pub mod planted;
pub mod random;
pub mod scan;
pub mod steps;
pub mod texts;
pub mod weak;
pub mod whole;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use efe_interp::{Options, Stop};
use efe_ir::Module;
use efe_resolve::Sources;

/// The top folder of the repository.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A file in `backend_files/`.
pub fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/backend_files")
        .join(name)
}

/// The text of a file.
pub fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

// ----- Efe programs -----

/// Adds the modules that `src` imports, each after the ones it imports itself. `read`
/// gives the text of a file next to the entry, and `open` has the modules from the entry
/// down to `src`.
fn add_imports(
    sources: &mut Sources,
    seen: &mut HashSet<String>,
    open: &mut Vec<String>,
    src: &str,
    read: &dyn Fn(&str) -> String,
) {
    for import in &efe_parser::parse(src).file.imports {
        let name = import.module_name();
        assert!(!open.contains(&name), "import cycle: {open:?} -> {name}");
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

/// Parses, checks and lowers a program. Any diagnostic fails the test.
fn lower(entry: &str, read: &dyn Fn(&str) -> String) -> (Module, Sources) {
    let mut sources = Sources::default();
    add_imports(
        &mut sources,
        &mut HashSet::new(),
        &mut Vec::new(),
        entry,
        read,
    );
    sources.push(None, "entry.efe".to_owned(), entry);
    let module = {
        let parsed = sources.parse();
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let resolved = efe_resolve::resolve_sources(sources.text(), &parsed.file, &sources, None);
        assert!(!resolved.has_errors(), "{:#?}", resolved.diagnostics);
        let checked = efe_check::check_sources(sources.text(), &parsed.file, &resolved, &sources);
        assert!(!checked.has_errors(), "{:#?}", checked.diagnostics);
        efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked).expect("it lowers")
    };
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}");
    (module, sources)
}

/// A tool written in Efe, as if it stood in `compiler/`.
pub fn compile_tool(entry: &str) -> Module {
    compile_tool_in("compiler", entry)
}

/// The same for another folder of the repository.
pub fn compile_tool_in(folder: &str, entry: &str) -> Module {
    lower(entry, &|path| text(&repository().join(folder).join(path))).0
}

/// A tool on the runtime, whose `raw.exit` stops the interpreter. In `raw.efe` it does nothing, so
/// a check that refuses would go on, and what comes after could still be right.
pub fn compile_tool_that_exits(entry: &str) -> Module {
    let read = |path: &str| {
        let mut out = text(&repository().join("runtime").join(path));
        if path == "raw.efe" {
            for (old, new) in [
                (
                    "exit(status: u64) { }",
                    "exit(status: u64) { parse_i64(f\"exit {status}\"); }",
                ),
                (
                    "at: u64, n: u64) -> i64 { 0 }",
                    "at: u64, n: u64) -> i64 { i64(n) }",
                ),
            ] {
                assert_eq!(out.matches(old).count(), 1, "{old}");
                out = out.replace(old, new);
            }
        }
        out
    };
    lower(entry, &read).0
}

/// Why such a tool stops.
pub fn stops(tool: &Module, args: &[String]) -> String {
    let mut out = Vec::new();
    match efe_interp::run_with_args(tool, args, &mut out, &Options::default()) {
        Err(Stop::Error(e)) => e.message,
        Ok(_) => format!("it printed {}", String::from_utf8_lossy(&out)),
        Err(other) => format!("{other:?}"),
    }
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

/// What the tool prints. It never returns an error, and if the interpreter stops it, the
/// test fails: no input may do that.
pub fn run(tool: &Module, args: &[String]) -> String {
    let mut out = Vec::new();
    match efe_interp::run_with_args(tool, args, &mut out, &Options::default()) {
        Ok(end) => assert_eq!(end.error, None),
        Err(Stop::Error(e)) => panic!("the tool stopped: {}", e.message),
        Err(other) => panic!("the tool stopped: {other:?}"),
    }
    String::from_utf8(out).expect("the output is UTF-8")
}

/// What the tool prints, cut at the lines `--`. It writes one after each result.
pub fn results(tool: &Module, args: &[String]) -> Vec<String> {
    let out = on_stack(|| run(tool, args));
    let mut got: Vec<String> = out.split("--\n").map(str::to_owned).collect();
    assert_eq!(got.pop().as_deref(), Some(""));
    got
}

// ----- The backend -----

/// A program as the backend gets it.
#[derive(Clone)]
pub struct Program {
    /// The entry file's path as the user typed it.
    pub path: String,
    pub ir: String,
    /// The label and the text of each source file, the entry's first, with the label "".
    pub files: Vec<(String, String)>,
    /// The least `N` of some functions, as in `f:4096 main:64`, and `#counts:1` for the other encoding
    /// of counts.
    pub frames: String,
}

impl Program {
    /// The same program with larger frames.
    pub fn with_frames(mut self, frames: &str) -> Self {
        self.frames = frames.to_owned();
        self
    }

    /// The same program with the other encoding of counts (`compiler/backend/count.efe`). A change of a count
    /// that `count.efe` didn't print ends it with the status 97, and an object that is left with 98.
    pub fn with_other_counts(mut self) -> Self {
        self.frames += " #counts:1";
        self
    }
}

/// The frames that `frames.efe` gets.
pub const FRAMES: &str = "f4080:4080 f4096:4096 f36848:36848 f36864:36864 f65968:65968";

/// A program of one file, `main.efe`.
pub fn program(src: &str) -> Program {
    modules("main.efe", src, &[])
}

/// A program whose entry file is called `path`, with its modules and their texts.
pub fn modules(path: &str, src: &str, others: &[(&str, &str)]) -> Program {
    lower_modules(path, src, others).1
}

/// The same, and what the interpreter runs.
fn lower_modules(path: &str, src: &str, others: &[(&str, &str)]) -> (Module, Program) {
    let (module, sources) = lower(src, &|path| {
        let name = path.trim_end_matches(".efe").replace('/', ".");
        let other = others.iter().find(|o| o.0 == name);
        other
            .unwrap_or_else(|| panic!("no module {name}"))
            .1
            .to_owned()
    });
    let mut files = vec![(String::new(), src.to_owned())];
    files.extend(others.iter().map(|o| (o.0.to_owned(), o.1.to_owned())));
    let program = Program {
        path: path.to_owned(),
        ir: efe_ir::print_sources(&module, &sources),
        files,
        frames: String::new(),
    };
    (module, program)
}

/// The text of `runtime/raw.s`.
pub fn raw() -> String {
    text(&repository().join("runtime/raw.s"))
}

/// The runtime's IR. `change` gets the path and the text of each of its files, and gives
/// the text to use.
pub fn runtime(change: &dyn Fn(&str, String) -> String) -> String {
    let read = |path: &str| change(path, text(&repository().join("runtime").join(path)));
    ir(&read("runtime.efe"), &read)
}

/// The IR of a program. `read` gives the text of a file next to the entry.
pub fn ir(entry: &str, read: &dyn Fn(&str) -> String) -> String {
    let (module, sources) = lower(entry, read);
    efe_ir::print_sources(&module, &sources)
}

/// The number of the line in a file of the runtime that `part` starts on. It stands there
/// once.
pub fn runtime_line(file: &str, part: &str) -> usize {
    let text = text(&repository().join("runtime").join(file));
    assert_eq!(text.matches(part).count(), 1, "{part}");
    text[..text.find(part).expect("it is there")]
        .matches('\n')
        .count()
        + 1
}

/// The runtime's IR as it is.
pub fn real_runtime() -> &'static str {
    static IR: OnceLock<String> = OnceLock::new();
    IR.get_or_init(|| runtime(&|_, text| text))
}

/// For each program its assembly text, or `error: ` and the line that says why there is
/// none.
pub fn compile(programs: &[Program]) -> Vec<String> {
    compile_with(real_runtime(), &raw(), programs)
}

/// The same with another runtime.
pub fn compile_with(runtime: &str, raw: &str, programs: &[Program]) -> Vec<String> {
    let got = compile_all(runtime, raw, programs);
    got.into_iter().map(|g| g.1).collect()
}

/// For each program the most bytes of stack that it can need, and its text. An error has 0.
pub fn compile_all(runtime: &str, raw: &str, programs: &[Program]) -> Vec<(u64, String)> {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| compile_tool(&text(&file("tools/compile.efe"))));
    let mut args = vec![runtime.to_owned(), raw.to_owned()];
    // `EFE_COUNTS=other cargo test …` runs every native test with the other encoding.
    let all_other = std::env::var_os("EFE_COUNTS").is_some_and(|v| v == "other");
    for p in programs {
        let frames = if all_other {
            p.clone().with_other_counts().frames
        } else {
            p.frames.clone()
        };
        args.extend([p.path.clone(), p.ir.clone(), frames]);
        args.push(p.files.len().to_string());
        for (label, text) in &p.files {
            args.extend([label.clone(), text.clone()]);
        }
    }
    let got = results(tool, &args);
    assert_eq!(got.len(), programs.len());
    // `print` ends the last line once more.
    got.into_iter()
        .map(|g| {
            let g = g.strip_suffix('\n').expect("a line");
            if g.starts_with("error: ") {
                return (0, g.to_owned());
            }
            let (stack, text) = g.split_once('\n').expect("a number and a text");
            (stack.parse().expect("a number"), text.to_owned())
        })
        .collect()
}

/// Assembles a text. Without a path, it says what is wrong with it, or nothing. With one,
/// it also writes the program there.
pub fn assemble(text_of: &str, exe: Option<&Path>) -> String {
    static TOOL: OnceLock<Module> = OnceLock::new();
    let tool = TOOL.get_or_init(|| compile_tool(&text(&file("tools/assemble.efe"))));
    let exe = exe.map_or("", |e| e.to_str().expect("a path in UTF-8"));
    let out = on_stack(|| run(tool, &[text_of.to_owned(), exe.to_owned()]));
    out.trim_end().to_owned()
}

/// The functions of an assembly text, with the label of the end of each, as the lines of
/// `.text` have them. A function is what stands from one label that isn't local to the
/// next, so nothing may follow the label of an end but the next function.
pub fn functions(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = None;
    for st in statements(text, ".text") {
        if st.starts_with(".p2align ") || st.starts_with(".L") {
            continue;
        }
        match (st.strip_suffix(':'), open.take()) {
            (Some(end), Some(name)) if end.starts_with("end.") => out.push((name, end.to_owned())),
            (Some(name), None) if !name.starts_with("end.") => open = Some(name.to_owned()),
            (None, Some(name)) => open = Some(name),
            (_, open) => panic!("`{st}` stands in no function, or in {open:?} without an end"),
        }
    }
    assert_eq!(open, None, "a function without an end");
    out
}

/// The entries of `.pdata`: three names each.
pub fn unwind_entries(text: &str) -> Vec<[String; 3]> {
    let names: Vec<String> = statements(text, ".section .pdata,\"dr\"")
        .iter()
        .filter_map(|st| st.strip_prefix(".rva ").map(str::to_owned))
        .collect();
    assert!(names.len() % 3 == 0, "{names:?}");
    names
        .chunks(3)
        .map(|e| [e[0].clone(), e[1].clone(), e[2].clone()])
        .collect()
}

/// The statements of one section, with one space for each run of blanks.
fn statements(text: &str, section: &str) -> Vec<String> {
    let mut here = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let st = words(line.split('#').next().unwrap_or(""));
        if [".text", ".data", ".bss", ".section"].contains(&st.split(' ').next().unwrap_or("")) {
            here = st == section;
        } else if here && !st.is_empty() {
            out.push(st);
        }
    }
    out
}

/// Checks what every text of the backend must keep to, and what nothing later can notice:
/// each function has an unwind entry from its label to its own end, and starts with the
/// prologue that this entry describes, byte by byte. No access could touch a count, and every frame has
/// the stack probe that it needs. The names come from the lines of `.text`, and not from the
/// backend.
#[track_caller]
pub fn well_formed(text: &str) {
    let want: Vec<[String; 3]> = functions(text)
        .iter()
        .map(|(name, end)| [name.clone(), end.clone(), "unwind.0".to_owned()])
        .collect();
    assert_eq!(unwind_entries(text), want);
    // The record that all entries share: version 1, a prologue of 4 bytes, 2 codes, and `rbp` as
    // the frame register, at `rsp` + 0. The codes, the last first: after 4 bytes `rbp` was set
    // (3), after 1 byte register 5, which is `rbp`, was pushed (0).
    assert_eq!(
        statements(text, ".section .xdata,\"dr\""),
        [
            ".p2align 2",
            "unwind.0:",
            ".byte 0x01, 0x04, 0x02, 0x05, 0x04, 0x03, 0x01, 0x50"
        ]
    );
    let code = statements(text, ".text");
    for (name, _) in functions(text) {
        let label = format!("{name}:");
        let at = code.iter().position(|st| *st == label).expect("its label");
        assert_eq!(code[at + 1..at + 3], ["push rbp", "mov rbp, rsp"], "{name}");
    }
    // The checks of the other encoding look at counts and call Windows, so that text isn't for the scan.
    if !text.contains("\nrt.raw.alive:\n") {
        assert_eq!(scan::program(text), Vec::<String>::new());
    }
}

/// The words of a line, with one space between two.
pub fn words(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The functions of the program in an assembly text, from the first `fn.` to the last.
/// They don't depend on the runtime.
pub fn program_part(text: &str) -> String {
    const HEAD: &str = ".p2align 4, 0xcc\n";
    assert!(text.contains("\nfn.main:\n"), "{text}");
    text.split_inclusive(HEAD)
        .filter(|f| f.starts_with("fn."))
        .map(|f| format!("{HEAD}{}", f.strip_suffix(HEAD).unwrap_or(f)))
        .collect()
}

/// Compares `got` with a file in `backend_files/`. `EFE_BLESS=1` writes it anew, and then
/// it has to be read before it is committed.
pub fn golden(name: &str, got: &str) {
    let path = file(name);
    if std::env::var_os("EFE_BLESS").is_some() {
        std::fs::write(&path, got).expect("write the golden");
    }
    assert!(got == text(&path), "{name} differs. Now it is:\n{got}");
}

/// Numbers that look random, and are the same in every run (xorshift).
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

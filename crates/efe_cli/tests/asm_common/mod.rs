//! For the tests of the assembler written in Efe: compiles a small Efe program
//! that imports modules from `compiler/`, and runs it in this process.
//!
//! A module is found through the imports, so a new file in `compiler/asm/` needs
//! no entry in any list here.

#![allow(dead_code)] // Each test file uses a part of this.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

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

/// Adds the modules that `src` imports, each after the ones it imports itself. `open`
/// has the modules from the entry down to `src`. Importing one of them is a cycle,
/// which `efe` refuses too, before it calls the parts used here.
fn add_imports(
    sources: &mut Sources,
    seen: &mut HashSet<String>,
    open: &mut Vec<String>,
    src: &str,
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
            let module = text(&compiler().join(&path));
            open.push(name.clone());
            add_imports(sources, seen, open, &module);
            open.pop();
            sources.push(Some(name), path, &module);
        }
    }
}

/// The program `entry`, as if it stood in `compiler/`. Any diagnostic fails the test.
pub fn compile(entry: &str) -> Module {
    let mut sources = Sources::default();
    add_imports(&mut sources, &mut HashSet::new(), &mut Vec::new(), entry);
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

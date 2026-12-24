//! Runs what the native backend makes, and compares it with the interpreter: stdout, stderr
//! and the exit status, byte for byte. Nothing expected is written down here.
#![cfg(windows)]

mod backend_common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use backend_common::{Program, assemble, compile, modules, program};

/// An empty folder for one test.
fn folder(test: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("backend")
        .join(test);
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove the old folder");
    }
    std::fs::create_dir_all(&path).expect("make a folder");
    path
}

/// Compiles `program` to `<folder>/<name>.exe`. `change` gets the assembly text first.
fn build(
    folder: &Path,
    name: &str,
    program: &Program,
    change: &dyn Fn(String) -> String,
) -> PathBuf {
    let got = compile(std::slice::from_ref(program)).remove(0);
    assert!(!got.starts_with("error: "), "{got}");
    let exe = folder.join(format!("{name}.exe"));
    assert_eq!(assemble(&change(got), Some(&exe)), "");
    exe
}

/// What the interpreter does with the program, whose files it finds in `folder`.
fn interpret(folder: &Path, program: &Program) -> Output {
    for (label, text) in &program.files {
        let path = if label.is_empty() {
            program.path.clone()
        } else {
            format!("{}.efe", label.replace('.', "/"))
        };
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        std::fs::write(path, text).expect("write a source file");
    }
    Command::new(env!("CARGO_BIN_EXE_efe"))
        .current_dir(folder)
        .args(["run", &program.path])
        .output()
        .expect("run the interpreter")
}

#[track_caller]
fn same(native: &Output, want: &Output, what: &str) {
    let show = |o: &Output| {
        format!(
            "status {:?}\n{}{}",
            o.status.code(),
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    };
    let equal = native.status.code() == want.status.code()
        && native.stdout == want.stdout
        && native.stderr == want.stderr;
    assert!(
        equal,
        "{what}: native {}\nthe interpreter {}",
        show(native),
        show(want)
    );
}

/// Compiles and runs a program, and compares it with the interpreter.
#[track_caller]
fn agrees(test: &str, program: &Program) -> Output {
    let folder = folder(test);
    let want = interpret(&folder, program);
    let native = Command::new(build(&folder, "main", program, &|text| text))
        .output()
        .expect("run the program");
    same(&native, &want, test);
    native
}

/// Constant texts, and an end with status 0.
#[test]
fn prints_texts() {
    let src = "fn main() {\n    print(\"a text\", \"\\t and \\\"more\\\": é 🦀\\n\");\n    \
        print(\"\");\n    print(größe: \"last\", b: \"\");\n}\n";
    let got = agrees("texts", &modules("main.efe", src, &[]));
    assert_eq!(got.status.code(), Some(0));
    assert!(!got.stdout.is_empty());
}

/// The buffer has 65,536 bytes. This fills it with the last byte of a line, writes on, has a
/// text that is cut at its end, and one that is larger than the whole buffer.
#[test]
fn prints_more_than_the_buffer_holds() {
    let letters = |n: usize| -> String { ('a'..='z').cycle().take(n).collect() };
    let src = format!(
        "fn line() {{ print(\"{}\"); }}\n\
         fn eight() {{ line(); line(); line(); line(); line(); line(); line(); line(); }}\n\
         fn all() {{ eight(); eight(); eight(); eight(); eight(); eight(); eight(); eight(); }}\n\
         fn main() {{ all(); print(\"x\"); all(); print(\"{}\", \"y\"); }}\n",
        letters(1023),
        letters(66_000),
    );
    let got = agrees("buffer", &program(&src));
    assert_eq!(got.stdout.len(), 65_536 + 2 + 65_536 + 66_003);
}

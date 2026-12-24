//! Runs what the native backend makes, and compares it with the interpreter: stdout, stderr
//! and the exit status, byte for byte. Nothing expected is written down here, except where the
//! interpreter has another text or none: an error of stdout, and a fault in the runtime.
#![cfg(windows)]

mod backend_common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use backend_common::{
    Program, assemble, compile, compile_with, file, modules, program, raw, runtime, runtime_line,
    text, well_formed,
};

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

/// Checks an assembly text of the backend, and makes a program of it. `change` gets the text
/// after the check, because a test may put a function of its own into it.
fn build(folder: &Path, got: &str, change: &dyn Fn(&str) -> String) -> PathBuf {
    assert!(!got.starts_with("error: "), "{got}");
    well_formed(got);
    let exe = folder.join("main.exe");
    assert_eq!(assemble(&change(got), Some(&exe)), "");
    exe
}

/// Writes the program's source files to `folder`.
fn write(folder: &Path, program: &Program) {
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
}

/// `efe run` for the program whose files `write` put into `folder`.
fn interpreter(folder: &Path, program: &Program) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_efe"));
    command.current_dir(folder).args(["run", &program.path]);
    command
}

fn output(command: &mut Command) -> Output {
    command.output().expect("run a program")
}

fn show(o: &Output) -> String {
    let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
    format!(
        "status {:?}\n{}{}",
        o.status.code(),
        text(&o.stdout),
        text(&o.stderr)
    )
}

#[track_caller]
fn same(native: &Output, want: &Output, what: &str) {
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
    write(&folder, program);
    let want = output(&mut interpreter(&folder, program));
    let got = compile(std::slice::from_ref(program)).remove(0);
    let native = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
    same(&native, &want, test);
    native
}

// ----- One program, many cases -----

/// The line that each program with cases has once. An error ends a program, so each case is
/// a run of its own. The interpreter gets the case's number in place of the 0.
const WHICH: &str = "fn which() -> i64 { 0 }\n";

/// The code of `fn.which` in the native program: the number in the variable `EFE_CASE`. So
/// one file serves all cases, and Windows looks at a new file only once.
const FROM_ENVIRONMENT: &str = "\
fn.which:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  lea rcx, [rip + case.0]
  lea rdx, [rbp - 16]
  mov r8d, 16
  call qword ptr [rip + __imp_GetEnvironmentVariableA]
  xor r9, r9
  xor rax, rax
.L900001:
  movzx ecx, byte ptr [rbp + r9 - 16]
  test rcx, rcx
  je .L900002
  mov rdx, 10
  imul rax, rdx
  add rax, rcx
  sub rax, 48
  add r9, 1
  jmp .L900001
.L900002:
  lea rsp, [rbp]
  pop rbp
  ret
";

fn from_environment(text: &str) -> String {
    let start = text.find("fn.which:\n").expect("fn.which");
    let end = start + text[start..].find("end.").expect("its end");
    format!(
        "{}{FROM_ENVIRONMENT}{}\n.section .rdata,\"dr\"\ncase.0:\n  .ascii \"EFE_CASE\\000\"\n",
        &text[..start],
        &text[end..]
    )
}

/// Runs each case of a program natively and in the interpreter, and compares them. Gives the
/// native outputs.
#[track_caller]
fn cases_agree(test: &str, source: &dyn Fn(&str) -> Program, count: usize) -> Vec<Output> {
    let folder = folder(test);
    let got = compile(&[source(WHICH)]).remove(0);
    let exe = build(&folder, &got, &from_environment);
    (0..count)
        .map(|case| {
            let program = source(&WHICH.replace('0', &case.to_string()));
            write(&folder, &program);
            let want = output(&mut interpreter(&folder, &program));
            let native = output(Command::new(&exe).env("EFE_CASE", case.to_string()));
            same(&native, &want, &format!("{test}, case {case}"));
            native
        })
        .collect()
}

/// The program of the slice: a sum, and a sum that no `i64` holds.
#[test]
fn slice() {
    let src = text(&file("slice.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let got = cases_agree("slice", &|which| program(&src.replace(WHICH, which)), 2);
    assert_eq!(got[0].status.code(), Some(0));
    assert_eq!(got[1].status.code(), Some(3));
    assert_eq!(got[1].stdout, b"sum: 5\n");
}

/// Reports of every shape that `+` alone can give. The file starts with a byte-order mark,
/// and a carriage return ends one of its lines.
#[test]
fn reports() {
    let source = |which: &str| {
        let main = format!(
            "\u{FEFF}fn sum(a: i64, b: i64) -> i64 {{ a + b }}\n\
             // This line ends with a carriage return.\r\
             fn twice(größe: i64) -> i64 {{\n\
             \t \tlet é = \"é\"; größe + größe\n\
             }}\n\
             import geo.shapes;\n\
             {which}\
             fn c1(n: i64) -> i64 {{ shapes.grow(n) }} fn c2(n: i64) -> i64 {{ c1(n) }} fn c3(n: i64) -> i64 {{ c2(n) }}\n\
             fn c4(n: i64) -> i64 {{ c3(n) }} fn c5(n: i64) -> i64 {{ c4(n) }} fn c6(n: i64) -> i64 {{ c5(n) }}\n\
             fn c7(n: i64) -> i64 {{ c6(n) }} fn c8(n: i64) -> i64 {{ c7(n) }} fn c9(n: i64) -> i64 {{ c8(n) }}\n\
             fn c10(n: i64) -> i64 {{ c9(n) }} fn c11(n: i64) -> i64 {{ c10(n) }}\n\
             fn main() {{\n    \
                 print(sum(-5, 3), sum(-9223372036854775807, -1), sum(0, 0), sum(9223372036854775806, 1), x: sum(99, 1));\n    \
                 if which() == 1 {{ sum(9223372036854775807, 9223372036854775807); }}\n    \
                 if which() == 2 {{ sum(-9223372036854775808, -1); }}\n    \
                 if which() == 3 {{ twice(-9223372036854775808); }}\n    \
                 if which() == 4 {{ sum(sum(9223372036854775806, 1) + 1, 1); }}\n    \
                 if which() == 5 {{ shapes.grow(9223372036854775807); }}\n    \
                 if which() == 6 {{ c9(5000000000000000000); }}\n    \
                 if which() == 7 {{ c10(5000000000000000000); }}\n    \
                 if which() == 8 {{ c11(5000000000000000000); }}\n\
             }}\n"
        );
        let shapes = "pub fn grow(\n    n: i64) -> i64 {\n    let größer = n +\n        \
            5000000000000000000; größer\n}\n";
        modules("main.efe", &main, &[("geo.shapes", shapes)])
    };
    let got = cases_agree("reports", &source, 9);
    assert_eq!(got[0].status.code(), Some(0));
    for (case, got) in got.iter().enumerate().skip(1) {
        assert_eq!(got.status.code(), Some(3), "case {case}");
    }
}

// ----- What the interpreter doesn't have -----

/// Runs a program with a runtime that has a fault: `new` in place of `old` in each file.
fn with_fault(test: &str, faults: &[(&str, &str, &str)]) -> String {
    let change = |path: &str, text: String| {
        faults.iter().filter(|f| f.0 == path).fold(text, |text, f| {
            assert_eq!(text.matches(f.1).count(), 1, "{}", f.1);
            text.replace(f.1, f.2)
        })
    };
    let src = "fn f() {\n    print(\"a\", \"b\");\n}\n\nfn main() { f(); }\n";
    let got = compile_with(&runtime(&change), &raw(), &[program(src)]).remove(0);
    let exe = build(&folder(test), &got, &str::to_owned);
    show(&output(&mut Command::new(exe)))
}

/// The report starts with the line of `runtime/<file>` that has `part`.
fn internal(file: &str, part: &str) -> String {
    let line = runtime_line(file, part);
    format!("runtime error: internal error in the native runtime, at runtime/{file}:{line}\n")
}

/// A check in the runtime itself that fails says where, and then where the program was.
#[test]
fn reports_an_internal_error() {
    let space = ("print.efe", "output.byte(32);", "output.byte(32 - 33);");
    let want = "status Some(3)\na".to_owned()
        + &internal(space.0, space.1)
        + " --> main.efe:2:5\n  |\n2 |     print(\"a\", \"b\");\n  |     ^^^^^^^^^^^^^^^\n"
        + "  = note: called from main.efe:5:13\n";
    assert_eq!(with_fault("internal", &[space]), want);
}

/// One that fails while another is reported ends the program all the same.
#[test]
fn reports_a_second_internal_error() {
    let space = ("print.efe", "output.byte(32);", "output.byte(32 - 33);");
    let digits = (
        "report.efe",
        "let mut left = n / 10;",
        "let mut left = n / 0;",
    );
    let want = "status Some(3)\nainternal error in the native runtime, while reporting another\n";
    assert_eq!(with_fault("internal-twice", &[space, digits]), want);
}

/// Without a place, there is only the first line.
#[test]
fn reports_an_internal_error_at_the_end() {
    let finish = (
        "start.efe",
        "    output.flush();",
        "    output.byte(0 - 1);",
    );
    let want = "status Some(3)\na b\n".to_owned() + &internal(finish.0, "output.flush();");
    assert_eq!(with_fault("internal-end", &[finish]), want);
}

// ----- Printing -----

/// Constant texts, and an end with status 0.
#[test]
fn prints_texts() {
    let src = "fn main() {\n    print(\"a text\", \"\\t and \\\"more\\\": é 🦀\\n\");\n    \
        print(\"\");\n    print(größe: \"last\", b: \"\");\n}\n";
    let got = agrees("texts", &program(src));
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

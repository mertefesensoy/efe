//! Runs what the native backend makes, and compares it with the interpreter: stdout, stderr
//! and the exit status, byte for byte. Nothing expected is written down here, except where the
//! interpreter has another text or none: an error of stdout, and a fault in the runtime.
//!
//! A debug build runs only a few of these tests, because the backend and the assembler run in the
//! interpreter, which is slow there. CI runs all of them in a release build with Rust's overflow
//! checks on, so an overflow in the interpreter still shows (decision 343).
#![cfg(windows)]

mod backend_common;

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use backend_common::blocks::Seed;
use backend_common::floats::{self, plain};
use backend_common::flow;
use backend_common::nested;
use backend_common::random::{self, Sample, compile_samples, sample, seeds};
use backend_common::weak;
use backend_common::whole::{self, Stop};
use backend_common::{
    FRAMES, Program, assemble, compile, compile_all, compile_with, file, functions, modules,
    program, raw, real_runtime, runtime, runtime_line, text, well_formed,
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

// ----- One program, for a limited time -----

/// How long one program may run. None needs more than a second or two, but the machine may be
/// slow and busy.
const LIMIT: Duration = Duration::from_secs(60);

/// A program that a test has started, and what to call it if it doesn't end.
struct Started {
    child: Child,
    name: String,
}

/// Starts a program. Its stdout and stderr go where `command` says.
fn start(command: &mut Command) -> Started {
    let case = command.get_envs().find(|e| e.0 == "EFE_CASE");
    let case = case
        .and_then(|e| e.1)
        .map(|v| format!(", case {}", v.to_string_lossy()));
    let folder = command
        .get_current_dir()
        .map(|d| format!(" in {}", d.display()));
    Started {
        name: format!(
            "{}{}{}",
            Path::new(command.get_program()).display(),
            case.unwrap_or_default(),
            folder.unwrap_or_default()
        ),
        child: command.stdin(Stdio::null()).spawn().expect("run a program"),
    }
}

impl Started {
    /// Waits until the program ends, and reads what goes to its pipes. After `limit` it ends
    /// this one program, and says so.
    fn finish(mut self, limit: Duration) -> Result<Output, String> {
        fn read(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
            std::thread::spawn(move || {
                let mut out = Vec::new();
                if let Some(mut pipe) = pipe {
                    pipe.read_to_end(&mut out).expect("read a pipe");
                }
                out
            })
        }
        let begin = Instant::now();
        let stdout = read(self.child.stdout.take());
        let stderr = read(self.child.stderr.take());
        let mut late = false;
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("ask for the program") {
                break status;
            }
            if !late && begin.elapsed() >= limit {
                late = true;
                self.child.kill().expect("end the program");
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        let output = Output {
            status,
            stdout: stdout.join().expect("stdout"),
            stderr: stderr.join().expect("stderr"),
        };
        if late {
            return Err(format!(
                "{} didn't end within {limit:?}, so the test ended it. Until then: {}",
                self.name,
                show(&output)
            ));
        }
        Ok(output)
    }

    fn end(self) -> Output {
        self.finish(LIMIT).unwrap_or_else(|why| panic!("{why}"))
    }
}

/// Also if the test fails before the program ends. Else that one would run on, and hold the
/// output of the test.
impl Drop for Started {
    fn drop(&mut self) {
        // After the program has ended by itself, this does nothing.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs a program, and keeps its stdout and stderr.
fn output(command: &mut Command) -> Output {
    start(command.stdout(Stdio::piped()).stderr(Stdio::piped())).end()
}

/// A program that never ends is ended after its time, with its name. Another one of the same
/// file runs on.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn ends_a_program_that_never_ends() {
    let src = "fn main() {\n    print(\"started\");\n    while true { }\n}\n";
    let folder = folder("endless");
    let got = compile(&[program(src)]).remove(0);
    let exe = build(&folder, &got, &str::to_owned);
    let run = |case: &str| {
        let mut command = Command::new(&exe);
        command.env("EFE_CASE", case).stdout(Stdio::piped());
        start(&mut command)
    };
    let (first, mut second) = (run("1"), run("2"));
    let why = first.finish(Duration::from_millis(300)).unwrap_err();
    assert!(
        why.contains("main.exe, case 1 didn't end within 300ms"),
        "{why}"
    );
    let running = second.child.try_wait().expect("ask for the program");
    assert_eq!(running, None);
    drop(second);
    // Windows keeps the file of a program that still runs. A virus scanner may hold it too,
    // but only for a moment.
    let begin = Instant::now();
    while std::fs::remove_file(&exe).is_err() {
        assert!(begin.elapsed() < LIMIT / 4, "a program still runs");
        std::thread::sleep(Duration::from_millis(50));
    }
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
    agrees_as(test, program, &compile(std::slice::from_ref(program))[0])
}

/// The same with the text that the backend gave for it.
#[track_caller]
fn agrees_as(test: &str, program: &Program, got: &str) -> Output {
    let folder = folder(test);
    write(&folder, program);
    let want = output(&mut interpreter(&folder, program));
    let native = output(&mut Command::new(build(&folder, got, &str::to_owned)));
    same(&native, &want, test);
    native
}

// ----- One program, many cases -----

/// The line that each program with cases has once. An error ends a program, so each case is
/// a run of its own. The interpreter gets the case's number in place of the 0.
const WHICH: &str = random::WHICH;

/// The code of `fn.which` in the native program: the number in the variable `EFE_CASE`. So
/// one file serves all cases, and Windows looks at a new file only once.
const FROM_ENVIRONMENT: &str = "\
fn.which:
  push rbp
  mov rbp, rsp
  sub rsp, 64
  mov dword ptr [rbp - 4], 0
COUNT  lea rcx, [rip + case.0]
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
GIVE BACK  lea rsp, [rbp]
  pop rbp
  ret
";

/// What a function has in place of `COUNT` and `GIVE BACK` if the program counts its calls,
/// and what stands behind it then.
const COUNT: &str = "  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L900003
";
const GIVE_BACK: &str = "  sub dword ptr [rip + rt.raw.calls], 1\n";
const ONE_TOO_MANY: &str = ".L900003:\n  call rt.fail.calls\n  int3\n";

fn from_environment(text: &str) -> String {
    let start = text.find("fn.which:\n").expect("fn.which");
    let end = start + text[start..].find("end.").expect("its end");
    let counts = text[start..end].contains("rt.raw.calls");
    let [count, back, behind] = if counts {
        [COUNT, GIVE_BACK, ONE_TOO_MANY]
    } else {
        [""; 3]
    };
    let which = FROM_ENVIRONMENT
        .replace("COUNT", count)
        .replace("GIVE BACK", back);
    format!(
        "{}{which}{behind}{}\n.section .rdata,\"dr\"\ncase.0:\n  .ascii \"EFE_CASE\\000\"\n",
        &text[..start],
        &text[end..]
    )
}

/// A program with cases: the native one, and its source for the interpreter.
struct Cases<'a> {
    folder: PathBuf,
    exe: PathBuf,
    source: &'a (dyn Fn(&str) -> Program + Sync),
}

impl<'a> Cases<'a> {
    /// `source` gives the program with this line in place of `WHICH`.
    #[track_caller]
    fn new(test: &str, source: &'a (dyn Fn(&str) -> Program + Sync)) -> Self {
        Self::of(test, &compile(&[source(WHICH)])[0], source)
    }

    /// The same with the text that the backend gave for it.
    #[track_caller]
    fn of(test: &str, got: &str, source: &'a (dyn Fn(&str) -> Program + Sync)) -> Self {
        let folder = folder(test);
        let exe = build(&folder, got, &from_environment);
        Self {
            folder,
            exe,
            source,
        }
    }

    fn native(&self, case: usize) -> Command {
        let mut command = Command::new(&self.exe);
        command.env("EFE_CASE", case.to_string());
        command
    }

    /// Each case has a folder of its own for its source files.
    fn interpreter(&self, case: usize) -> Command {
        let program = (self.source)(&WHICH.replace('0', &case.to_string()));
        let folder = self.folder.join(format!("case{case}"));
        write(&folder, &program);
        interpreter(&folder, &program)
    }

    /// Runs a case natively and in the interpreter, and compares them.
    #[track_caller]
    fn agree(&self, case: usize) -> Output {
        let native = output(&mut self.native(case));
        same(
            &native,
            &output(&mut self.interpreter(case)),
            // The folder has the name of the test, and the seed of a random program.
            &format!("{}, case {case}", self.folder.display()),
        );
        native
    }
}

/// The program of the slice: a sum, and a sum that no `i64` holds.
#[test]
fn slice() {
    let src = text(&file("slice.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| program(&src.replace(WHICH, which));
    let cases = Cases::new("slice", &source);
    assert_eq!(cases.agree(0).status.code(), Some(0));
    let stopped = cases.agree(1);
    assert_eq!(stopped.status.code(), Some(3));
    assert_eq!(stopped.stdout, b"sum: 5\n");

    // Until increment 5, arguments that `main` doesn't take are ignored. `efe run` refuses them.
    let native = output(cases.native(0).args(["one", "two"]));
    assert_eq!(show(&native), "status Some(0)\nsum: 5\n");
}

// ----- Limits -----

/// The limit of 1,000 calls, on both sides, in each way to get there.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn limits() {
    let src = text(&file("limits.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| program(&src.replace(WHICH, which));
    let cases = Cases::new("limits", &source);
    let all = cases.agree(0);
    assert_eq!(show(&all), "status Some(0)\n999 false true 0 5\n999\n");
    for case in 1..=10 {
        let stopped = cases.agree(case);
        assert_eq!(stopped.status.code(), Some(3), "case {case}");
        // The errors with 500 and with 999 calls open are others.
        let limit = String::from_utf8_lossy(&stopped.stderr)
            .starts_with("runtime error: too many nested calls: the limit is 1000\n");
        assert_eq!(limit, case != 7 && case != 8, "case {case}");
    }
}

/// A chain of 1,000 calls without a cycle, and one of 1,001. Both are in one program, so it
/// counts.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_long_chain() {
    let source = |which: &str| {
        let mut src = which.to_owned();
        for n in 1..=1000 {
            src += &format!("fn f{n}() {{ f{}(); }}\n", n + 1);
        }
        src += "fn f1001() { print(\"the end\"); }\n\
            fn main() { if which() == 0 { f2(); } else { f1(); } }\n";
        program(&src)
    };
    let cases = Cases::new("chain", &source);
    assert_eq!(show(&cases.agree(0)), "status Some(0)\nthe end\n");
    assert_eq!(cases.agree(1).status.code(), Some(3));
}

/// The programs of the table "Blocks and stack". The interpreter runs each of them, and the
/// ones that the backend accepts run natively too, but for the large ones. `backend_text.rs`
/// has the refusals.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn blocks() {
    run_blocks("blocks", false);
}

/// The large ones:
/// `cargo test --release -p efe_cli --test backend_run -- --ignored more_blocks`
#[test]
#[ignore = "takes minutes in a debug build"]
fn more_blocks() {
    run_blocks("more_blocks", true);
}

fn run_blocks(test: &str, large: bool) {
    let folder = folder(test);
    for (n, case) in backend_common::blocks::cases().iter().enumerate() {
        let program = program(&case.src);
        let folder = folder.join(n.to_string());
        write(&folder, &program);
        let want = output(&mut interpreter(&folder, &program));
        let errors = String::from_utf8_lossy(&want.stderr);
        let seed = if errors.starts_with("runtime error: too many nested calls") {
            Seed::Calls
        } else if errors.starts_with("runtime error: too deeply nested: more than 5000 blocks") {
            Seed::Blocks
        } else {
            assert_eq!(want.status.code(), Some(0), "{}", case.name);
            assert!(want.stdout.ends_with(b"end\n"), "{}", case.name);
            Seed::Runs
        };
        assert_eq!(seed, case.seed, "{}", case.name);
        if case.is_large() == large {
            let got = compile(&[program]).remove(0);
            let native = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
            same(&native, &want, case.name);
        }
    }
}

/// Each kind of block with exactly 5,000 open and with one more. A call that breaks both limits is an
/// error of calls: `blocks.rs` has that too, in its table.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn blocks_of_each_kind() {
    let all = backend_common::blocks::kinds();
    let source = |which: &str| program(&format!("{}{which}", all.src));
    let cases = Cases::new("blocks_of_each_kind", &source);
    let together = cases.agree(0);
    assert_eq!(together.status.code(), Some(0), "{}", show(&together));
    for (k, kind) in all.kinds.iter().enumerate() {
        for case in [2 * k, 2 * k + 1] {
            if case == 0 {
                continue;
            }
            let got = cases.agree(case);
            let runs = kind.more.is_empty() || kind.runs() && case % 2 == 0;
            let want = if runs { "" } else { kind.more };
            let errors = String::from_utf8_lossy(&got.stderr).into_owned();
            let said = errors.strip_prefix("runtime error: ").unwrap_or(&errors);
            assert!(
                said.starts_with(want),
                "{}, case {case}: {errors}",
                kind.name
            );
            let status = if runs { 0 } else { 3 };
            assert_eq!(
                got.status.code(),
                Some(status),
                "{}, case {case}",
                kind.name
            );
        }
    }
}

// ----- Large frames -----

/// Windows' status for an access to memory that isn't there.
const ACCESS_VIOLATION: i32 = 0xC000_0005_u32 as i32;

/// Frames on both sides of each limit of the stack probes, each with 1,000 calls open, and the
/// report of the 1,001st. Without the probes it crashes. `backend_text.rs` looks at this text
/// too, because a probe that is one or two pages short makes no difference here.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn frames() {
    let src = text(&file("frames.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| program(&src.replace(WHICH, which)).with_frames(FRAMES);
    let got = compile(&[source(WHICH)]).remove(0);
    for n in [4080, 4096, 36848, 36864, 65968] {
        assert_eq!(got.matches(&format!("  sub rsp, {n}\n")).count(), 1);
    }
    let cases = Cases::of("frames", &got, &source);
    let all = cases.agree(0);
    assert_eq!(show(&all), "status Some(0)\n1000 1001 1002 1003 1004\n");
    for case in 1..=5 {
        assert_eq!(cases.agree(case).status.code(), Some(3), "case {case}");
    }

    // The same text, but nothing stands between the prologue and `sub rsp`.
    let mut kept = String::new();
    let (mut program, mut probe) = (false, false);
    for line in got.split_inclusive('\n') {
        if line.ends_with(":\n") && !line.starts_with('.') {
            program = line.starts_with("fn.");
        }
        probe = probe && !line.starts_with("  sub rsp, ");
        if !probe {
            kept += line;
        }
        probe = probe || program && line == "  mov rbp, rsp\n";
    }
    let exe = folder("frames_without").join("main.exe");
    assert_eq!(assemble(&from_environment(&kept), Some(&exe)), "");
    for case in 3..=5 {
        let status = output(Command::new(&exe).env("EFE_CASE", case.to_string())).status;
        assert_eq!(status.code(), Some(ACCESS_VIOLATION), "case {case}");
    }
}

/// A program that can need exactly the 64 MiB that it has, down to the report of its 1,001st
/// call.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn needs_all_of_the_stack() {
    let src = "fn f(n: i64) -> i64 {\n    if n == 0 { 0 } else { f(n - 1) + 1 }\n}\n\n\
        fn main() {\n    print(f(999));\n    print(f(1000));\n}\n";
    let sized = |main: u64| program(src).with_frames(&format!("f:65968 main:{main}"));
    let compiled = |p: &Program| {
        let all = compile_all(real_runtime(), &raw(), std::slice::from_ref(p));
        all.into_iter().next().expect("one")
    };
    let left = (64 << 20) - compiled(&sized(64)).0;
    let full = sized(64 + left);
    let (need, text) = compiled(&full);
    assert_eq!(need, 64 << 20);
    let got = agrees_as("all_of_the_stack", &full, &text);
    assert_eq!(got.status.code(), Some(3));
    assert_eq!(got.stdout, b"999\n");
}

/// `count` arguments `item`, twenty in a line.
fn many(count: usize, item: impl Fn(usize) -> String) -> String {
    let all: Vec<String> = (0..count).map(item).collect();
    let lines: Vec<String> = all.chunks(20).map(|c| c.join(", ")).collect();
    lines.join(",\n        ")
}

/// Real programs with such frames: they call a function with thousands of arguments, which stand
/// in the caller's frame. With one argument more they are refused. Here a recursion does so at
/// its deepest point, with 1,000 calls open. Then the 1,001st is that call, and then its own.
///
/// `cargo test --release -p efe_cli --test backend_run -- --ignored real_`
#[test]
#[ignore = "takes minutes in a debug build"]
fn real_frames_of_a_recursion() {
    let source = |which: &str, count: usize| {
        let params = many(count, |n| format!("a{n}: i64"));
        let last = count - 1;
        let given = many(count, |n| if n == last { "7" } else { "n" }.to_owned());
        program(&format!(
            "{which}fn wide({params}) -> i64 {{ a0 * 100 + a{last} }}\n\n\
             fn f(n: i64) -> i64 {{\n    if n == 0 {{ return wide({given}); }}\n    \
             f(n - 1) + 1\n}}\n\n\
             fn main() {{ print(f(998 + which())); }}\n"
        ))
    };
    let got = compile(&[source(WHICH, 8240), source(WHICH, 8241)]);
    assert!(got[0].contains("\n  sub rsp, 65968\n"));
    assert!(got[1].starts_with("error: main.efe:"), "no refusal");
    assert!(
        got[1].ends_with(
            ": this program could need 65 MiB of stack, and a native program has 64 MiB: \
             a call of `f` takes 66000 bytes"
        ),
        "{}",
        got[1]
    );
    let under = |which: &str| source(which, 8240);
    let cases = Cases::of("real_recursion", &got[0], &under);
    assert_eq!(show(&cases.agree(0)), "status Some(0)\n1005\n");
    assert_eq!(cases.agree(1).status.code(), Some(3));
    assert_eq!(cases.agree(2).status.code(), Some(3));
}

/// The same with a `main` that calls itself, and one that another function calls.
#[test]
#[ignore = "takes minutes in a debug build"]
fn real_frames_of_main() {
    let source = |which: &str, count: usize| {
        let params = many(count, |n| format!("a{n}: i64"));
        let given = many(count, |_| "x".to_owned());
        program(&format!(
            "{which}fn wide({params}) {{ }}\n\
             fn again() {{ main(); }}\n\
             fn main() {{\n    let x = which();\n    wide({given});\n    \
             if x == 1 {{ main(); }}\n    if x == 2 {{ again(); }}\n    print(\"end\");\n}}\n"
        ))
    };
    let got = compile(&[source(WHICH, 8233), source(WHICH, 8235)]);
    assert!(got[0].contains("\n  sub rsp, 65904\n"));
    assert!(got[1].starts_with("error: main.efe:"), "no refusal");
    assert!(
        got[1].ends_with(
            ": this program could need 65 MiB of stack, and a native program has 64 MiB: \
             a call of `main` takes 65936 bytes"
        ),
        "{}",
        got[1]
    );
    let under = |which: &str| source(which, 8233);
    let cases = Cases::of("real_main", &got[0], &under);
    assert_eq!(show(&cases.agree(0)), "status Some(0)\nend\n");
    assert_eq!(cases.agree(1).status.code(), Some(3));
    assert_eq!(cases.agree(2).status.code(), Some(3));
}

// ----- Numbers -----

/// The edges in `numbers.efe`, for `i64`, `u64` and `u8`.
const EDGES: [&[i128]; 3] = [
    &[
        -MIDDLE,
        -MIDDLE + 1,
        -3037000500,
        -2147483648,
        -1,
        0,
        1,
        7,
        255,
        256,
        3037000500,
        4294967296,
        MIDDLE - 2,
        MIDDLE - 1,
    ],
    &[
        0,
        1,
        2,
        255,
        256,
        4294967295,
        4294967296,
        MIDDLE - 1,
        MIDDLE,
        MIDDLE + 1,
        2 * MIDDLE - 2,
        2 * MIDDLE - 1,
    ],
    &[0, 1, 2, 15, 16, 17, 127, 128, 255],
];
/// The smallest number and the largest one of each type.
const RANGES: [(i128, i128); 3] = [(-MIDDLE, MIDDLE - 1), (0, 2 * MIDDLE - 1), (0, 255)];
const MIDDLE: i128 = 1 << 63;

/// Whether the result of an op of `numbers.efe` fits. Its operands have the type `of`.
fn fits(op: usize, of: usize, a: i128, b: i128) -> bool {
    let (result, range) = match op {
        0 => (Some(a + b), RANGES[of]),
        1 => (Some(a - b), RANGES[of]),
        // From 2^127 on there is no result, and that doesn't fit either.
        2 => (a.checked_mul(b), RANGES[of]),
        3 => (a.checked_div(b), RANGES[of]),
        4 => (a.checked_rem(b), RANGES[of]),
        5 => (Some(-a), RANGES[of]),
        _ => (Some(a), RANGES[op - 6]),
    };
    result.is_some_and(|r| range.0 <= r && r <= range.1)
}

/// Every op on every pair of edges: what fits in one run, and each error in a run of its own.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn numbers() {
    let src = text(&file("numbers.efe"));
    let flow = text(&file("flow.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| modules("main.efe", &src.replace(WHICH, which), &[("flow", &flow)]);
    let cases = Cases::new("edges", &source);

    let (mut fit, mut stops) = (0, Vec::new());
    for (of, edges) in EDGES.iter().enumerate() {
        for op in 0..9 {
            for (i, &a) in edges.iter().enumerate() {
                let right = if op < 5 { *edges } else { &[0] };
                for (j, &b) in right.iter().enumerate() {
                    if fits(op, of, a, b) {
                        fit += 1;
                    } else {
                        stops.push(i * 10000 + j * 100 + op * 10 + of + 1);
                    }
                }
            }
        }
    }
    let all = cases.agree(0);
    assert_eq!(all.status.code(), Some(0));
    let all = String::from_utf8(all.stdout).expect("UTF-8");
    assert_eq!(all.lines().filter(|l| l.contains(" = ")).count(), fit);

    assert!(stops.len() > 300, "only {} errors", stops.len());
    let cases = &cases;
    std::thread::scope(|scope| {
        for part in stops.chunks(stops.len().div_ceil(6)) {
            scope.spawn(move || {
                for &case in part {
                    assert_eq!(cases.agree(case).status.code(), Some(3), "case {case}");
                }
            });
        }
    });
}

// ----- The whole types of increment 2 -----

/// Runs the cases of `whole.rs`: everything that fits, and then each error in a run of its own,
/// a few of each kind or all of them. Rust and the interpreter both say what has to come.
fn whole_cases(test: &str, parts: &[whole::Cases], every: bool) {
    // The last digit of a case says which module has it.
    let mut main = String::new();
    for (k, part) in parts.iter().enumerate() {
        let name = part.name;
        main += &format!("    if n == 0 || n % 10 == {k} {{ {name}.run(n / 10); }}\n");
        main.insert_str(0, &format!("import {name};\n"));
    }
    let main = main.replacen("    if", "fn main() {\n    let n = which();\n    if", 1) + "}\n";
    let others: Vec<(&str, &str)> = parts.iter().map(|p| (p.name, &*p.source)).collect();
    // The modules that a case doesn't call are empty for the interpreter: it reads and checks the
    // program anew for each case, and a report says nothing of them.
    let source = |which: &str| {
        let mut others = others.clone();
        if which != WHICH {
            let digit = which.find(" }").expect("the end of `which`") - 1;
            let module: usize = which[digit..=digit].parse().expect("a digit");
            for (_, text) in others.iter_mut().enumerate().filter(|o| o.0 != module) {
                text.1 = "pub fn run(n: i64) { }\n";
            }
        }
        modules("main.efe", &format!("{main}{which}\n"), &others)
    };
    let cases = Cases::new(test, &source);
    let all = cases.agree(0);
    assert_eq!(all.status.code(), Some(0));
    let all = String::from_utf8(all.stdout).expect("UTF-8");
    let want: String = parts.iter().map(|p| &*p.fits).collect();
    for (n, (got, want)) in all.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {} of {test}", n + 1);
    }
    assert_eq!(all, want);

    let mut stops = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let some: Vec<&Stop> = if every {
            part.stops.iter().collect()
        } else {
            part.few()
        };
        println!(
            "{}: {} lines, {} errors",
            part.name,
            part.fits.lines().count(),
            some.len()
        );
        stops.extend(some.into_iter().map(|s| (s.case * 10 + k, s)));
    }
    let cases = &cases;
    std::thread::scope(|scope| {
        for part in stops.chunks(stops.len().div_ceil(6).max(1)) {
            scope.spawn(move || {
                for (case, stop) in part {
                    let got = cases.agree(*case);
                    let (why, hint) = stop.why.split_once('|').expect("a line");
                    let got = String::from_utf8(got.stderr).expect("UTF-8");
                    let help = got.lines().find_map(|l| l.trim().strip_prefix("= help: "));
                    assert_eq!(got.lines().next(), Some(&*format!("runtime error: {why}")));
                    assert_eq!(help.unwrap_or(""), hint, "{why}");
                }
            });
        }
    });
}

// Whole numbers, on one type of each kind. These are among the longest tests, and their names let
// them start early. The `every_` ones run all nine types and every error:
// `cargo test --release -p efe_cli --test backend_run -- --ignored every_`

/// `+ - * / %`, comparisons, `-` and `!`, and constants without a type.
#[test]
fn all_arithmetic() {
    whole_cases(
        "all_arithmetic",
        &[whole::arithmetic(&whole::FEW), whole::untyped()],
        false,
    );
}

/// `& | ^`, the shifts, `abs`, `wrapping_…` and the bits of a number.
#[test]
fn all_bits() {
    whole_cases("all_bits", &[whole::bits(&whole::FEW)], false);
}

/// Each type into each, and a few values of the types that aren't in `FEW`.
#[test]
fn all_conversions() {
    whole_cases(
        "all_conversions",
        &[whole::conversions(&whole::FEW), whole::beside(&whole::FEW)],
        false,
    );
}

/// `**`.
#[test]
fn all_powers() {
    whole_cases("all_powers", &[whole::powers(&whole::FEW)], false);
}

#[test]
#[ignore = "takes minutes in a debug build"]
fn every_arithmetic() {
    whole_cases(
        "every_arithmetic",
        &[whole::arithmetic(&whole::TYPES[..9]), whole::untyped()],
        true,
    );
}

#[test]
#[ignore = "takes minutes in a debug build"]
fn every_bits() {
    whole_cases("every_bits", &[whole::bits(&whole::TYPES[..9])], true);
}

#[test]
#[ignore = "takes minutes in a debug build"]
fn every_conversions() {
    whole_cases(
        "every_conversions",
        &[whole::conversions(&whole::TYPES[..9])],
        true,
    );
}

#[test]
#[ignore = "takes minutes in a debug build"]
fn every_powers() {
    whole_cases("every_powers", &[whole::powers(&whole::TYPES[..9])], true);
}

// ----- `match`, `for` and blocks -----

/// `match` on one type of each kind, and `for` over ranges whose bounds have each two of four types.
#[test]
fn all_flow() {
    let parts = [
        flow::matches(&whole::FEW),
        flow::loops(&flow::FOUR, whole::TYPES[6]),
    ];
    whole_cases("all_flow", &parts, false);
}

/// The same on all nine types, and with every error.
#[test]
#[ignore = "takes minutes in a debug build"]
fn every_flow() {
    let types = &whole::TYPES[..9];
    let parts = [flow::matches(types), flow::loops(types, whole::TYPES[6])];
    whole_cases("every_flow", &parts, true);
}

/// Loops whose variable has another type than the bounds, and isn't an `i64`, as in `253..256` with a
/// `u8`. No checked program has one, but the IR allows it. The interpreter reads no IR, so here only
/// Rust says what has to come.
fn other_items(test: &str, types: &[whole::Type], items: &[whole::Type]) {
    let parts: Vec<whole::Cases> = items.iter().map(|&t| flow::loops(types, t)).collect();
    let programs = parts.iter().zip(items).map(|(part, item)| {
        let mut p = program(&format!(
            "{}\nfn main() {{ run(which()); }}\n{WHICH}\n",
            part.source
        ));
        let to = format!(" : {} in %", item.name);
        assert!(p.ir.contains(" : i64 in %"));
        p.ir = p.ir.replace(" : i64 in %", &to);
        p
    });
    let texts = compile(&programs.collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for ((part, item), got) in parts.iter().zip(items).zip(&texts) {
            scope.spawn(move || {
                let name = item.name;
                let folder = folder(&format!("{test}_{name}"));
                let exe = build(&folder, got, &from_environment);
                let run =
                    |case: usize| output(Command::new(&exe).env("EFE_CASE", case.to_string()));
                assert_eq!(
                    show(&run(0)),
                    format!("status Some(0)\n{}", part.fits),
                    "{name}"
                );
                let some = part.few();
                println!(
                    "{name}: {} lines, {} errors",
                    part.fits.lines().count(),
                    some.len()
                );
                for stop in some {
                    let got = run(stop.case);
                    assert_eq!(got.status.code(), Some(3), "{name}, case {}", stop.case);
                    let text = String::from_utf8(got.stderr).expect("UTF-8");
                    let why = stop.why.strip_suffix('|').expect("no hint");
                    let first = text.lines().next().unwrap_or("");
                    assert_eq!(first, format!("runtime error: {why}"), "{name}");
                    assert!(!text.contains("= help"), "{text}");
                }
            });
        }
    });
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn loops_with_another_variable() {
    other_items(
        "loops_with_another_variable",
        &flow::FOUR,
        &whole::TYPES[..9],
    );
}

/// What the tables of `loops` don't have: a range without an end, before any other error, and one
/// that a second loop and a `print` read too, also inside the first loop.
#[test]
fn loops_and_ranges() {
    let src = text(&file("loops.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| program(&src.replace(WHICH, which));
    let cases = Cases::new("loops_and_ranges", &source);
    let all = cases.agree(0);
    assert_eq!(all.status.code(), Some(0));
    for case in 1..=5 {
        let got = cases.agree(case);
        assert_eq!(got.status.code(), Some(3), "case {case}");
        let text = String::from_utf8_lossy(&got.stderr).into_owned();
        let open = text.starts_with("runtime error: a `for` loop needs a range with an end\n");
        assert_eq!(open, case <= 3, "case {case}: {text}");
    }
}

/// Random programs with `match`, `for`, `while` and `if` inside each other, and recursions that
/// open 4,999, 5,000 and 5,001 blocks through random kinds of them (`nested.rs`).
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run nested_programs` runs
/// others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn nested_programs() {
    let seeds = if std::env::var_os("EFE_SEEDS").is_some() {
        seeds()
    } else {
        (1..=8).collect()
    };
    // How the cases ended: the first line of each error up to a number or a quote.
    let ends = Mutex::new(std::collections::BTreeMap::new());
    for few in seeds.chunks(4) {
        std::thread::scope(|scope| {
            for &seed in few {
                let ends = &ends;
                scope.spawn(move || {
                    let src = nested::source(seed);
                    let source = |which: &str| program(&format!("{src}{which}"));
                    let cases = Cases::new(&format!("nested{seed}"), &source);
                    for case in 0..nested::CASES {
                        let got = cases.agree(case);
                        let said = String::from_utf8(got.stderr).expect("UTF-8");
                        let first = said.lines().next().unwrap_or("no error");
                        let why = first.trim_start_matches("runtime error: ");
                        let kind = why.split(['`', '0', '1', '-']).find(|s| !s.is_empty());
                        // The last case of a recursion has one block too many.
                        if case >= nested::FLOWS {
                            let stops = (case - nested::FLOWS) % 3 == 2;
                            let blocks = why.starts_with("too deeply nested: more than 5000");
                            assert_eq!(blocks, stops, "seed {seed}, case {case}: {said}");
                            assert_eq!(got.status.code(), Some(if stops { 3 } else { 0 }));
                        }
                        let mut ends = ends.lock().expect("no panic");
                        *ends.entry(kind.unwrap_or("").to_owned()).or_insert(0) += 1;
                    }
                });
            }
        });
    }
    let ends = ends.into_inner().expect("no panic");
    println!("{ends:?}");
    if std::env::var_os("EFE_SEEDS").is_none() {
        for part in [
            "no error",
            "overflows",
            "this range starts",
            "this range goes",
        ] {
            assert!(
                ends.keys().any(|k| k.contains(part)),
                "no case with: {part}"
            );
        }
    }
}

/// Constant shift counts that are out of range. The checker refuses them in a program, but IR that
/// somebody wrote may have them. The interpreter reads no IR, so the text that has to come stands
/// here.
#[test]
fn untyped_counts() {
    const LARGE: &str = "is out of range for `u64`, which has 64 bits: it must be 0 to 63";
    let counts = [
        (
            "a << 10",
            "32",
            "shift count 32 is out of range for `i32`, which has 32 bits: it must be 0 to 31"
                .to_owned(),
        ),
        (
            "a >> 11",
            "-1",
            "a shift count can't be negative: -1".to_owned(),
        ),
        (
            "b << 12",
            "9223372036854775808",
            format!("shift count 9223372036854775808 {LARGE}"),
        ),
        (
            "b >> 13",
            "18446744073709551615",
            format!("shift count 18446744073709551615 {LARGE}"),
        ),
    ];
    let mut src = "fn f(n: i64, a: i32, b: u64) {\n".to_owned();
    for (k, (shift, ..)) in counts.iter().enumerate() {
        src += &format!("    if n == {k} {{ print({shift}); }}\n");
    }
    src += &format!("}}\n\nfn main() {{ f(which(), 1, 1); }}\n{WHICH}\n");
    let mut wrong = program(&src);
    for (k, (_, count, _)) in counts.iter().enumerate() {
        let from = format!("const 1{k} : {{integer}}");
        assert_eq!(wrong.ir.matches(&from).count(), 1);
        wrong.ir = wrong
            .ir
            .replace(&from, &format!("const {count} : {{integer}}"));
    }
    let folder = folder("untyped_counts");
    let exe = build(&folder, &compile(&[wrong])[0], &from_environment);
    for (k, (shift, _, why)) in counts.iter().enumerate() {
        let line = k + 2;
        let want = format!(
            "status Some(3)\nruntime error: {why}\n --> main.efe:{line}:23\n  |\n{line} |     if n == {k} {{ print({shift}); }}\n  |                       ^^^^^^^\n  = note: called from main.efe:8:13\n"
        );
        let got = output(Command::new(&exe).env("EFE_CASE", k.to_string()));
        assert_eq!(show(&got), want);
    }
}

/// Numbers without a type: globals of them, and errors where one gets a type.
#[test]
fn weak_numbers() {
    let src = text(&file("weak.efe"));
    assert_eq!(src.matches(WHICH).count(), 1);
    let source = |which: &str| program(&src.replace(WHICH, which));
    let cases = Cases::new("weak_numbers", &source);
    assert_eq!(cases.agree(0).status.code(), Some(0));
    // In an initializer, for a global of the type `i8`.
    for case in [1, 2] {
        let text = show(&cases.agree(case));
        let want = "status Some(3)\nruntime error: can't convert 200 to `i8`, which holds -128 to 127\n  --> main.efe:16:13\n";
        assert!(text.starts_with(want), "{text}");
    }
    // In a function whose result has a type, called by `main`.
    for (case, line) in [(3, 24), (4, 29), (5, 30)] {
        let text = show(&cases.agree(case));
        assert!(text.starts_with("status Some(3)\n12 "), "{text}");
        assert!(text.contains(&format!("--> main.efe:{line}:")), "{text}");
    }
}

/// The program of the golden `weak_ops.s`.
#[test]
fn weak_ops() {
    let ran = agrees("weak_ops", &program(&text(&file("weak_ops.efe"))));
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
}

/// Into each type, from both sides of its limits.
#[test]
fn weak_conversions() {
    whole_cases("weak_conversions", &[weak::conversions()], false);
}

/// The table of the weak ops in section 10 of `backend.md`: every op on every pair of edges.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn weak_arithmetic() {
    whole_cases("weak_arithmetic", &[weak::arithmetic()], false);
}

/// `match` on them, and ranges with one or two of them.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn weak_flow() {
    whole_cases("weak_flow", &[weak::flow(&flow::FOUR)], false);
}

#[test]
#[ignore = "takes minutes in a debug build"]
fn every_weak_op() {
    whole_cases(
        "every_weak_op",
        &[
            weak::arithmetic(),
            weak::conversions(),
            weak::flow(&flow::FOUR),
        ],
        true,
    );
}

/// Random programs with numbers without a type (`weak.rs`). Only the interpreter says what has to come.
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run weak_programs` runs others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn weak_programs() {
    let chosen = std::env::var_os("EFE_SEEDS").is_some();
    let seeds = if chosen { seeds() } else { (1..=12).collect() };
    let ends = Mutex::new(std::collections::BTreeMap::new());
    for few in seeds.chunks(4) {
        std::thread::scope(|scope| {
            for &seed in few {
                let ends = &ends;
                scope.spawn(move || {
                    let src = weak::source(seed);
                    let source = |which: &str| program(&format!("{src}{which}"));
                    let cases = Cases::new(&format!("weak{seed}"), &source);
                    for case in 0..weak::RANDOM_CASES {
                        let got = cases.agree(case);
                        let said = String::from_utf8(got.stderr).expect("UTF-8");
                        let first = said.lines().next().unwrap_or("no error");
                        // The words of the message, without the numbers.
                        let kind: Vec<&str> = first
                            .split_whitespace()
                            .filter(|w| w.chars().all(|c| c.is_alphabetic() || c == '\''))
                            .take(5)
                            .collect();
                        let mut ends = ends.lock().expect("no panic");
                        *ends.entry(kind.join(" ")).or_insert(0) += 1;
                    }
                });
            }
        });
    }
    let ends = ends.into_inner().expect("no panic");
    println!("{ends:?}");
    if !chosen {
        for part in [
            "no error",
            "overflows",
            "convert",
            "integer division",
            "shift count",
        ] {
            assert!(
                ends.keys().any(|k| k.contains(part)),
                "no case with: {part}: {ends:?}"
            );
        }
    }
}

// ----- Floats -----

/// Runs a program natively and in the interpreter, and compares both with what Rust says and with each other,
/// with all NaNs counted as equal.
#[track_caller]
fn float_table(test: &str, table: &floats::Table) {
    let program = program(&table.source);
    let folder = folder(test);
    write(&folder, &program);
    let want = output(&mut interpreter(&folder, &program));
    let got = compile(std::slice::from_ref(&program)).remove(0);
    let native = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
    let right = plain(&table.want);
    for (who, out) in [("native", &native), ("the interpreter", &want)] {
        assert_eq!(out.status.code(), Some(0), "{test}, {who}: {}", show(out));
        assert!(out.stderr.is_empty(), "{test}, {who}: {}", show(out));
        let said = plain(&String::from_utf8_lossy(&out.stdout));
        for (n, (got, right)) in said.lines().zip(right.lines()).enumerate() {
            assert_eq!(got, right, "{test}, {who}, line {}", n + 1);
        }
        assert_eq!(said.lines().count(), right.lines().count(), "{test}, {who}");
    }
}

/// Every op on every pair of special values, and each comparison also in an `if` and a `while`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn float_ops() {
    float_table("float_ops", &floats::ops());
}

/// `round`, `floor`, `ceil`, `%` and the others on random bits.
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run float_bits` runs others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn float_bits() {
    let chosen = std::env::var_os("EFE_SEEDS").is_some();
    for seed in if chosen { seeds() } else { vec![1] } {
        let first = (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        float_table(
            &format!("float_bits{seed}"),
            &floats::random_bits(first, 1000),
        );
    }
}

/// Whole numbers beside 2^24, 2^53, 2^63 and 2^64, from every type and without one.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn float_from_whole() {
    float_table("float_from_whole", &floats::from_whole());
}

/// Constants beside a halfway point and at the limits, and the least numbers.
#[test]
fn float_constants() {
    float_table("float_constants", &floats::constants());
}

/// Floats without a type.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn untyped_floats() {
    float_table("untyped_floats", &floats::untyped());
}

/// The program of the golden `floats.s`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn each_float_form() {
    let ran = agrees("each_float_form", &program(&text(&file("floats.efe"))));
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
}

/// A whole number that `/` has made can't become a float, except with `f32(…)` or `f64(…)`.
#[test]
fn a_division_becomes_no_float() {
    let source = |which: &str| program(&floats::divided(which));
    let cases = Cases::new("a_division_becomes_no_float", &source);
    assert_eq!(cases.agree(0).status.code(), Some(0));
    let own = [("let F", "a float"), ("let R", "a float")];
    for (k, (_, to)) in floats::DIVIDED.iter().chain(&own).enumerate() {
        let got = show(&cases.agree(k + 1));
        let why = format!(
            "runtime error: an integer computed with `/` can't become `{to}`: integer division rounds toward zero\n"
        );
        assert!(got.contains(&why), "case {}: {got}", k + 1);
        let hint = format!(
            "= help: write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `{to}(…)`\n"
        );
        assert!(got.contains(&hint), "case {}: {got}", k + 1);
    }
}

/// Random programs with floats of both types and without one. Only the interpreter says what has to come.
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run float_programs` runs others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn float_programs() {
    let chosen = std::env::var_os("EFE_SEEDS").is_some();
    let seeds = if chosen { seeds() } else { (1..=12).collect() };
    for few in seeds.chunks(4) {
        std::thread::scope(|scope| {
            for &seed in few {
                scope.spawn(move || {
                    let program = program(&floats::source(seed as u64));
                    let folder = folder(&format!("float{seed}"));
                    write(&folder, &program);
                    let want = output(&mut interpreter(&folder, &program));
                    let got = compile(std::slice::from_ref(&program)).remove(0);
                    let native = output(&mut Command::new(build(&folder, &got, &str::to_owned)));
                    assert_eq!(want.status.code(), Some(0), "seed {seed}: {}", show(&want));
                    assert_eq!(
                        native.status.code(),
                        Some(0),
                        "seed {seed}: {}",
                        show(&native)
                    );
                    let said = |o: &Output| plain(&String::from_utf8_lossy(&o.stdout));
                    assert_eq!(said(&native), said(&want), "seed {seed}");
                });
            }
        });
    }
}

/// A bit operation changes the hint of a later error. So an error shows whether an op handed the mark
/// on: each does from both sides, but a shift only sets its own, and `abs` drops it.
#[test]
fn marks_of_a_bit_operation() {
    let kept = [
        "M",
        "!0 - 9",
        "-M",
        "M + 0",
        "0 + M",
        "M - 0",
        "0 - M",
        "M * 1",
        "1 * M",
        "M / 1",
        "9000 / N",
        "M % 5000",
        "9000 % (M + 1)",
        "M ** 1",
        "(300 + S) ** N",
        "M & 511",
        "M | 1",
        "1 ^ M",
        "(300 + S) << 0",
        "(300 + S) >> 0",
        "if S == 0 { M } else { 0 }",
        "300 + S & 511",
    ];
    let dropped = [
        "abs(M)",
        "300 + S",
        "(300 + S) / 1",
        "if S == 1 { M } else { 300 }",
        "abs(-M)",
    ];
    let mut src = format!(
        "{WHICH}let S = if which() < 0 {{ 1 }} else {{ 0 }};\nlet M = if S == 0 {{ 300 ^ S }} else {{ 1 }};\nlet N = M / 300;\nfn main() {{\n"
    );
    let all: Vec<&str> = kept.into_iter().chain(dropped).collect();
    for (k, op) in all.iter().enumerate() {
        src += &format!("    if which() == {k} {{ print(u8({op})); }}\n");
    }
    src += "}\n";
    let source = |which: &str| program(&src.replace(WHICH, which));
    let cases = Cases::new("marks_of_a_bit_operation", &source);
    for (k, op) in all.iter().enumerate() {
        let got = show(&cases.agree(k));
        assert!(got.contains("can't convert "), "{op}: {got}");
        let hint = got.contains("= help: an untyped bit operation works on 64 bits");
        assert_eq!(hint, k < kept.len(), "{op}: {got}");
    }
}

/// A program shows the mark of `/` only where the number becomes a float. So here the runtime prints the
/// code itself. What has to come is from section 4 of `backend.md`.
#[test]
fn codes_with_marks() {
    let cases = [
        ("7", 17),
        ("S", 17),
        ("LARGE", 18),
        ("D", 17 + 32),
        ("LARGE / 1", 18 + 32),
        ("B", 17 + 64),
        ("LARGE ^ 0", 18 + 64),
        ("D + B", 17 + 96),
        ("B - D", 17 + 96),
        ("D * 1", 17 + 32),
        ("1 * D", 17 + 32),
        ("S % D", 17 + 32),
        ("D ** 1", 17 + 32),
        ("2 ** D", 17 + 32),
        ("2 ** (D + 60)", 18 + 32),
        ("-D", 17 + 32),
        ("!D", 17 + 96),
        ("!S", 17 + 64),
        ("D & S", 17 + 96),
        ("S | D", 17 + 96),
        // The count of a shift gives no mark.
        ("D << S", 17 + 96),
        ("S << D", 17 + 64),
        ("S >> D", 17 + 64),
        ("D >> S", 17 + 96),
        ("LARGE >> D", 17 + 64),
        ("LARGE << (D - D)", 18 + 64),
        ("abs(D)", 17),
        ("abs(-B)", 17),
        ("abs(LARGE / 1)", 18),
        ("if S == 0 { D } else { S }", 17 + 32),
        ("D - D", 17 + 32),
    ];
    let values: Vec<&str> = cases.iter().map(|c| c.0).collect();
    let src = format!(
        "fn yes(n: i64) -> bool {{ n > 0 }}\nlet S = if yes(1) {{ 0 }} else {{ 1 }};\nlet LARGE = if yes(1) {{ 18446744073709551615 }} else {{ 1 }};\nlet D = if yes(1) {{ (S + 7) / 2 }} else {{ 1 }};\nlet B = if yes(1) {{ S ^ 5 }} else {{ 1 }};\nfn main() {{ print({}); }}\n",
        values.join(", ")
    );
    let shown = "output.number(wide.size_of(code, payload));";
    let got = run_with_fault(
        "codes_with_marks",
        &src,
        &[("print.efe", shown, "output.number(code);")],
    );
    let got = show(&got);
    let got: Vec<&str> = got
        .split_whitespace()
        .skip(2)
        .map(|w| w.trim_start_matches('-'))
        .collect();
    let want: Vec<String> = cases.iter().map(|c| c.1.to_string()).collect();
    for ((op, want), got) in cases.iter().zip(&want).zip(&got) {
        assert_eq!(want, got, "{}", op.0);
    }
    assert_eq!(got.len(), want.len());
}

/// Reports of every shape that `+` alone can give. The file starts with a byte-order mark,
/// and a carriage return ends one of its lines. A tab follows a character of two bytes,
/// because the blanks under a line would else be right even if they were counted in bytes.
/// The module's error stands in line 1003. Case 9 stops in `main` itself, so nothing called it.
/// In case 10, characters of three and four bytes stand before the error, and a tab inside it:
/// blanks for too many characters would go on to that tab, and copy it.
/// The last two are errors in a condition, one of them in a later round of a loop.
#[test]
fn reports() {
    let source = |which: &str| {
        let main = format!(
            "\u{FEFF}fn sum(a: i64, b: i64) -> i64 {{ a + b }}\n\
             // This line ends with a carriage return.\r\
             fn twice(größe: i64) -> i64 {{\n\
             \t \tlet é = \"é\";\tgröße + größe\n\
             }}\n\
             import geo.shapes;\n\
             {which}\
             fn c1(n: i64) -> i64 {{ shapes.grow(n) }} fn c2(n: i64) -> i64 {{ c1(n) }} fn c3(n: i64) -> i64 {{ c2(n) }}\n\
             fn c4(n: i64) -> i64 {{ c3(n) }} fn c5(n: i64) -> i64 {{ c4(n) }} fn c6(n: i64) -> i64 {{ c5(n) }}\n\
             fn c7(n: i64) -> i64 {{ c6(n) }} fn c8(n: i64) -> i64 {{ c7(n) }} fn c9(n: i64) -> i64 {{ c8(n) }}\n\
             fn c10(n: i64) -> i64 {{ c9(n) }} fn c11(n: i64) -> i64 {{ c10(n) }}\n\
             fn wide(n: i64) -> i64 {{ let s = \"漢🙂漢🙂é漢\"; n +\t5000000000000000000 }}\n\
             fn round(n: i64) {{\n    let mut i = n;\n    while 6 / i > 0 {{\n        i = i - 1;\n    }}\n}}\n\
             fn chosen(n: i64) {{\n    if n == 0 {{\n        print(\"no\");\n    }} else if 6 % (n - 1) == 0 {{\n        print(\"no\");\n    }}\n}}\n\
             fn main() {{\n    \
                 print(sum(-5, 3), sum(-9223372036854775807, -1), sum(0, 0), sum(9223372036854775806, 1), x: sum(99, 1));\n    \
                 if which() == 1 {{ sum(9223372036854775807, 9223372036854775807); }}\n    \
                 if which() == 2 {{ sum(-9223372036854775808, -1); }}\n    \
                 if which() == 3 {{ twice(-9223372036854775808); }}\n    \
                 if which() == 4 {{ sum(sum(9223372036854775806, 1) + 1, 1); }}\n    \
                 if which() == 5 {{ shapes.grow(9223372036854775807); }}\n    \
                 if which() == 6 {{ c9(5000000000000000000); }}\n    \
                 if which() == 7 {{ c10(5000000000000000000); }}\n    \
                 if which() == 8 {{ c11(5000000000000000000); }}\n    \
                 if which() == 9 {{ print(\"in main\", x: 7 % which() / (which() - 9)); }}\n    \
                 if which() == 10 {{ wide(5000000000000000000); }}\n    \
                 if which() == 11 {{ round(2); }}\n    \
                 if which() == 12 {{ chosen(1); }}\n\
             }}\n"
        );
        let shapes = "\n".repeat(1000)
            + "pub fn grow(\n    n: i64) -> i64 {\n    let größer = n +\n        \
            5000000000000000000; größer\n}\n";
        modules("main.efe", &main, &[("geo.shapes", &shapes)])
    };
    let cases = Cases::new("reports", &source);
    assert_eq!(cases.agree(0).status.code(), Some(0));
    for case in 1..=12 {
        assert_eq!(cases.agree(case).status.code(), Some(3), "case {case}");
    }
}

/// What a report has to get right about files. CR LF ends the lines of `main.efe`, and its
/// error goes over two of them. In `geo.efe` the error stands in the last line, which has no
/// line end, and the function that calls the failing one is in a module too. Both calls on
/// the way there stand in line 11, each of its own file.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn reports_from_two_files() {
    let source = |which: &str| {
        let main = format!(
            "import geo;\n\
             {which}\
             fn own(n: i64) -> i64 {{\n    \
                 n +\n        \
                 9223372036854775807\n\
             }}\n\
             \n\
             fn main() {{\n    \
                 print(\"ran\");\n    \
                 if which() == 1 {{ own(1); }}\n    \
                 if which() == 2 {{ geo.up(1); }}\n\
             }}\n"
        );
        let geo = "\n".repeat(10)
            + "pub fn up(größe: i64) -> i64 { last(größe) }\n\
               fn last(n: i64) -> i64 { n + 9223372036854775807 }";
        modules("main.efe", &main.replace('\n', "\r\n"), &[("geo", &geo)])
    };
    let cases = Cases::new("files", &source);
    assert_eq!(cases.agree(0).status.code(), Some(0));
    assert_eq!(cases.agree(1).status.code(), Some(3));
    let stopped = cases.agree(2);
    assert_eq!(stopped.status.code(), Some(3));
    // The program is what this comment says it is.
    let report = String::from_utf8(stopped.stderr).expect("UTF-8");
    for place in [
        "--> .\\geo.efe:12:",
        "from .\\geo.efe:11:",
        "from main.efe:11:",
    ] {
        assert!(report.contains(place), "no {place} in\n{report}");
    }
}

// ----- Globals -----

/// Every global is computed before `main`, in the order of the text, also one that nothing uses. An
/// error in one ends the program, and what was printed before stays.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn globals() {
    let ran = agrees("globals", &program(&text(&file("globals.efe"))));
    assert_eq!(
        show(&ran),
        "status Some(0)\nfirst\na text 7 200 true\n() 8 a text\n"
    );

    // Each type, at the limits of its numbers.
    let mut src = String::new();
    let mut all = Vec::new();
    for t in whole::TYPES[..9].iter() {
        for (k, n) in [t.low, t.high].into_iter().enumerate() {
            let name = format!("{}_{k}", t.name.to_uppercase());
            src += &format!("let {name}: {} = id_{}({n});\n", t.name, t.name);
            all.push(name);
        }
        src += &format!("fn id_{0}(n: {0}) -> {0} {{ n }}\n", t.name);
    }
    src += &format!(
        "let SUM = I64_1 - 1_i64 + i64(U8_1 / 255_u8);\nfn main() {{ print({}, SUM); }}\n",
        all.join(", ")
    );
    let ran = agrees("globals_of_each_type", &program(&src));
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
}

/// An error in the initializer of another module, below a call, after both modules have printed.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_global_of_another_module_fails() {
    let main = "import geo;\n\nfn say(n: i64) -> i64 { print(\"main\", n); n }\nlet A = say(1);\nlet B = say(geo.LAST);\nfn main() { print(\"never\", A, B); }\n";
    let geo = "fn grow(n: i64) -> i64 {\n    print(\"geo\", n);\n    n + 9223372036854775800\n}\n\npub let FIRST = grow(1);\npub let LAST = grow(FIRST);\n";
    let stopped = agrees(
        "a_global_fails",
        &modules("main.efe", main, &[("geo", geo)]),
    );
    assert_eq!(stopped.status.code(), Some(3));
    let report = String::from_utf8(stopped.stderr).expect("UTF-8");
    for place in ["--> .\\geo.efe:3:", "from .\\geo.efe:7:"] {
        assert!(report.contains(place), "no {place} in\n{report}");
    }
    assert!(!report.contains("main.efe:"), "{report}");
}

/// The limits hold for each initializer as they do for `main`, and nothing of one is left for the next:
/// 1,000 calls and one more, and 5,000 blocks and one more. One initializer calls `main`, which counts as
/// a call there.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn limits_of_globals() {
    let blocks = |n: usize, inside: &str| "if b { ".repeat(n) + inside + &" }".repeat(n);
    // Each of the 24 calls of `deep` is 200 blocks deep, and the last one has a block of its own. So with
    // 199 blocks around it that is 5,000. The initializer has one more block than `blocks` says.
    let around = |n: usize| format!("let b = B; {} 0", blocks(n, "deep(24, b);"));
    let source = |which: &str| {
        program(&format!(
            "{which}\
             fn yes() -> bool {{ true }}\n\
             let B = yes();\n\
             fn f(n: i64) -> i64 {{ if n > 0 {{ f(n - 1) + 1 }} else {{ 0 }} }}\n\
             fn deep(n: i64, b: bool) {{ if n > 0 {{ {} }} else {{ }} }}\n\
             fn from_main(n: i64) -> i64 {{ if n > 0 {{ from_main(n - 1); }} else {{ main(); }} n }}\n\
             let ONE: i64 = f(if which() == 1 {{ 1000 }} else {{ 999 }});\n\
             let TWO: i64 = f(if which() == 2 {{ 1000 }} else {{ 999 }});\n\
             let THREE: i64 = if which() == 3 {{ {} }} else {{ {} }};\n\
             let FOUR: i64 = if which() == 4 {{ {} }} else {{ {} }};\n\
             let FIVE: i64 = from_main(if which() == 5 {{ 997 }} else {{ 996 }});\n\
             fn main() {{ print(\"main\", f(1)); }}\n",
            blocks(199, "deep(n - 1, b);"),
            around(199),
            around(198),
            around(199),
            around(198),
        ))
    };
    let cases = Cases::new("limits_of_globals", &source);
    let all = cases.agree(0);
    assert_eq!(show(&all), "status Some(0)\nmain 1\nmain 1\n");
    for case in 1..=5 {
        let stopped = cases.agree(case);
        assert_eq!(stopped.status.code(), Some(3), "case {case}");
        let report = String::from_utf8_lossy(&stopped.stderr).into_owned();
        let want = if case == 3 || case == 4 {
            "too deeply nested: more than 5000 blocks"
        } else {
            "too many nested calls: the limit is 1000"
        };
        assert!(report.contains(want), "case {case}: {report}");
    }
}

// ----- What the interpreter doesn't have -----

const A_B: &str = "fn f() {\n    print(\"a\", \"b\");\n}\n\nfn main() { f(); }\n";

fn with_fault(test: &str, faults: &[(&str, &str, &str)]) -> String {
    show(&run_with_fault(test, A_B, faults))
}

/// Runs a program with a runtime that has a fault: `new` in place of `old` in each file.
fn run_with_fault(test: &str, src: &str, faults: &[(&str, &str, &str)]) -> Output {
    let change = |path: &str, text: String| {
        faults.iter().filter(|f| f.0 == path).fold(text, |text, f| {
            assert_eq!(text.matches(f.1).count(), 1, "{}", f.1);
            text.replace(f.1, f.2)
        })
    };
    let raw = change("raw.s", raw());
    let got = compile_with(&runtime(&change), &raw, &[program(src)]).remove(0);
    let exe = build(&folder(test), &got, &str::to_owned);
    output(&mut Command::new(exe))
}

/// The report starts with the line of `runtime/<file>` that has `part`.
fn internal(file: &str, part: &str) -> String {
    let line = runtime_line(file, part);
    format!("runtime error: internal error in the native runtime, at runtime/{file}:{line}\n")
}

/// A check in the runtime itself that fails says where, and then where the program was. What
/// the `print` had by then goes to stdout, and not to stderr with the report.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn reports_an_internal_error() {
    let space = ("print.efe", "output.byte(32);", "output.byte(32 - 33);");
    let want = "status Some(3)\na".to_owned()
        + &internal(space.0, space.1)
        + " --> main.efe:2:5\n  |\n2 |     print(\"a\", \"b\");\n  |     ^^^^^^^^^^^^^^^\n"
        + "  = note: called from main.efe:5:13\n";
    let got = run_with_fault("internal", A_B, &[space]);
    assert_eq!(show(&got), want);
    assert_eq!(got.stdout, b"a");
}

/// A check can also fail in the middle of an ordinary report. The second report starts on a new
/// line, and no line is empty. What a `print` has left on stdout doesn't count, and neither
/// does it matter whether there is a stdout, or whether the buffer went out just before.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_second_report_starts_on_a_new_line() {
    let src = "fn add(a: i64, b: i64) -> i64 { a + b }\n\nfn main() {\n    \
        print(\"a\", \"line\");\n    add(-9223372036854775807, -2);\n}\n";
    let place = " --> main.efe:1:33\n  |\n1 | fn add(a: i64, b: i64) -> i64 { a + b }\n  |                                 ^^^^^\n";
    let note = "  = note: called from main.efe:5:5\n";
    let message = "runtime error: `+` overflows `i64`: ";
    let range = " is outside -9223372036854775808 to 9223372036854775807\n";
    // Right before the sign of the sum, and at the start of the line with the help. An
    // internal error comes to neither.
    let sign = |new| ("fail.efe", "output.byte(45);", new);
    let help = |new| ("report.efe", "    if hint != 0 {\n", new);
    let middle = internal("fail.efe", "output.byte(45);");
    let middle = format!("{message}\n{middle}{place}{note}");
    let start = internal("report.efe", "if hint != 0 {");
    let start = format!("{message}-9223372036854775809{range}{place}{start}{place}{note}");
    let no_stdout = ("start.efe", "raw.std_handle(-11)", "0");
    // The one of a `print`, which was in the middle of a line too.
    let space = ("print.efe", "output.byte(32);", "output.byte(32 - 33);");
    let print = internal(space.0, space.1)
        + " --> main.efe:4:5\n  |\n4 |     print(\"a\", \"line\");\n  |     ^^^^^^^^^^^^^^^^^^\n";
    let digits = (
        "report.efe",
        "let mut left = n / 10;",
        "let mut left = n / 0;",
    );
    let third =
        format!("{message}\ninternal error in the native runtime, while reporting another\n");
    let cases = [
        (vec![sign("output.byte(45 - 46);")], "a line\n", &middle),
        (
            vec![sign("output.flush(); output.byte(45 - 46);"), no_stdout],
            "",
            &middle,
        ),
        (
            vec![help("    if hint != 0 { output.byte(0 - 1);\n")],
            "a line\n",
            &start,
        ),
        (
            vec![
                help("    output.flush(); if hint != 0 { output.byte(0 - 1);\n"),
                no_stdout,
            ],
            "",
            &start,
        ),
        (vec![space, no_stdout], "", &print),
        // The line has gone out by the time that a third check fails.
        (
            vec![sign("output.byte(45 - 46);"), digits],
            "a line\n",
            &third,
        ),
    ];
    // Each has a runtime of its own, and compiling that takes seconds.
    std::thread::scope(|all| {
        for (i, (faults, stdout, stderr)) in cases.iter().enumerate() {
            all.spawn(move || {
                let got = run_with_fault(&format!("new-line-{i}"), src, faults);
                let want = format!("status Some(3)\n{stdout}{stderr}");
                assert_eq!(show(&got), want, "case {i}");
            });
        }
    });
}

/// One that fails while another is reported ends the program all the same.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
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
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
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

/// Constants on both sides of what an instruction can hold, as an argument, as an operand of
/// `+`, and in a comparison.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_numbers() {
    let numbers = [
        "0",
        "-1",
        "2147483647",
        "2147483648",
        "4294967295",
        "4294967296",
        "9223372036854775807",
        "-2147483648",
        "-2147483649",
        "-4294967296",
        "-4294967297",
        "-9223372036854775808",
    ];
    let mut src = String::from("fn same(n: i64) -> i64 { n }\n");
    for (i, n) in numbers.iter().enumerate() {
        src += &format!(
            "fn f{i}(n: i64) {{\n    print(\"{n}\", n, {n}_i64, same({n}), zero: same(0) + {n});\n    \
             if n == {n} {{ print(\"equal\"); }} else {{ print(\"not equal\"); }}\n}}\n"
        );
    }
    src += "fn main() {\n";
    for (i, n) in numbers.iter().enumerate() {
        src += &format!("    f{i}({n});\n    f{i}(1);\n");
    }
    src += "}\n";
    let got = agrees("numbers", &program(&src));
    assert_eq!(got.status.code(), Some(0));
}

/// Constant texts, and an end with status 0.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_texts() {
    let src = "fn main() {\n    print(\"a text\", \"\\t and \\\"more\\\": é 🦀\\n\");\n    \
        print(\"\");\n    print(größe: \"last\", b: \"\");\n}\n";
    let got = agrees("texts", &program(src));
    assert_eq!(got.status.code(), Some(0));
    assert!(!got.stdout.is_empty());
}

/// The buffer has 65,536 bytes, and each `print` starts with an empty one. Here its last byte
/// is a line end, then a space, so that a text and a line end find it full. Then a text is cut
/// at its end, and one is larger than the whole buffer.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn prints_more_than_the_buffer_holds() {
    let letters = |n: usize| -> String { ('a'..='z').cycle().take(n).collect() };
    let src = format!(
        "fn long(n: i64) -> i64 {{ print(\"{1}\"); n + 9223372036854775807 }}\n\
         fn main() {{\n    print(\"{0}\");\n    print(\"{0}\", \"yz\");\n    \
             print(\"{0}\", \"\");\n    print(\"x\", \"{0}\");\n    \
             print(\"{1}\", \"y\");\n    \
             print(\"{2}\", 18446744073709551615_u64, -5_i64, true);\n    \
             long(1);\n}}\n",
        letters(65_535),
        letters(66_000),
        letters(65_530),
    );
    let got = agrees("buffer", &program(&src));
    let lines = [65_536, 65_539, 65_537, 65_538, 66_003, 65_560, 66_001];
    assert_eq!(got.stdout.len(), lines.iter().sum::<usize>());
    assert_eq!(got.status.code(), Some(3));
    // The line of the source, and as many blanks under it.
    assert!(got.stderr.len() > 132_000);
}

// ----- Where the output goes -----

/// Case 0 prints a line, case 1 a line before an error, and case 2 more than a pipe holds.
fn some_output(which: &str) -> Program {
    let long = "0123456789abcdef".repeat(64);
    program(&format!(
        "fn add(a: i64, b: i64) -> i64 {{ a + b }}\n{which}\
         fn line() {{ print(\"{long}\"); }}\n\
         fn eight() {{ line(); line(); line(); line(); line(); line(); line(); line(); }}\n\
         fn all() {{ eight(); eight(); eight(); eight(); eight(); eight(); eight(); eight(); }}\n\
         fn main() {{\n    print(\"a line\");\n    \
             if which() == 1 {{ add(9223372036854775807, 1); }}\n    \
             if which() == 2 {{ all(); all(); all(); }}\n}}\n"
    ))
}

/// Stdout or stderr that can't be written, and one file for both.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn streams() {
    let cases = Cases::new("streams", &some_output);
    let note = cases.folder.join("read-only.txt");
    std::fs::write(&note, "").expect("write a file");
    // A file that is open for reading only, so every write to it fails.
    let closed = || std::fs::File::open(&note).expect("open a file");

    // The reader goes away, as with `| head`. That is no error.
    let gone = |command: &mut Command| {
        let mut started = start(command.stdout(Stdio::piped()).stderr(Stdio::piped()));
        drop(started.child.stdout.take());
        started.end()
    };
    let native = gone(&mut cases.native(2));
    assert_eq!(show(&native), "status Some(0)\n");
    same(
        &native,
        &gone(&mut cases.interpreter(2)),
        "without a reader",
    );

    // Both say what is wrong, but only the interpreter knows Windows' words for it.
    for case in [0, 1] {
        let native = start(cases.native(case).stdout(closed()).stderr(Stdio::piped())).end();
        let want = "status Some(2)\nerror: cannot write to stdout: Windows error 5\n";
        assert_eq!(show(&native), want, "case {case}");
        let mut other = cases.interpreter(case);
        let other = show(&start(other.stdout(closed()).stderr(Stdio::piped())).end());
        let start = "status Some(2)\nerror: cannot write to stdout: ";
        assert!(other.starts_with(start), "case {case}: {other}");
    }

    // The status says that there was an error, even if nothing can be said about it. The
    // interpreter ends with 101 here, a panic in Rust, so only stdout is compared.
    let native = start(cases.native(1).stdout(Stdio::piped()).stderr(closed())).end();
    assert_eq!(show(&native), "status Some(3)\na line\n");
    let mut other = cases.interpreter(1);
    let other = start(other.stdout(Stdio::piped()).stderr(closed())).end();
    assert_eq!(native.stdout, other.stdout);

    // Nor if neither can be written. The interpreter ends with 101 here too.
    for case in [0, 1] {
        let native = start(cases.native(case).stdout(closed()).stderr(closed())).end();
        assert_eq!(show(&native), "status Some(2)\n", "case {case}");
    }

    // What was printed stands before the report.
    let both = |command: &mut Command| {
        let path = cases.folder.join("both.txt");
        let to = std::fs::File::create(&path).expect("create a file");
        let other = to.try_clone().expect("the same file again");
        let end = start(command.stdout(to).stderr(other)).end();
        (end.status.code(), text(&path))
    };
    let native = both(&mut cases.native(1));
    assert!(
        native.1.starts_with("a line\nruntime error: "),
        "{native:?}"
    );
    assert_eq!(native, both(&mut cases.interpreter(1)));
}

/// A program that prints a line, computes for about a second, prints another line and stops
/// with an error. Its reader closes the pipe after the first line, as `head -n 1` does. The
/// status says how it ended, and stderr whether there is a report.
///
/// Each line goes out at once. So the second one meets a reader that is gone, and the program
/// ends quietly. If both went out together before the report, the reader would still be there,
/// and the status would be 3.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn stdout_goes_out_after_each_print() {
    const QUIET: (Option<i32>, bool) = (Some(0), false);

    // Each function calls the next one twice.
    let source = |levels: usize| {
        let mut src = String::from("fn add(a: i64, b: i64) -> i64 { a + b }\n");
        for n in 0..levels {
            src += &format!("fn f{n}() {{ f{}(); f{}(); }}\n", n + 1, n + 1);
        }
        program(&format!(
            "{src}fn f{levels}() {{ }}\n\
             fn main() {{ print(\"one\"); f0(); print(\"two\"); add(9223372036854775807, 1); }}\n"
        ))
    };
    let end = |mut command: Command| {
        let mut started = start(command.stdout(Stdio::piped()).stderr(Stdio::piped()));
        let pipe = started.child.stdout.take().expect("a pipe");
        let first = std::thread::spawn(|| {
            let mut first = String::new();
            BufReader::new(pipe)
                .read_line(&mut first)
                .expect("read a line"); // This also closes the pipe.
            first
        });
        let end = started.end();
        assert_eq!(first.join().expect("a line"), "one\n");
        (end.status.code(), !end.stderr.is_empty())
    };

    let folder = folder("late");
    let slow = source(20);
    write(&folder, &slow);
    assert_eq!(end(interpreter(&folder, &slow)), QUIET);
    let got = compile(&[source(29)]).remove(0);
    let exe = build(&folder, &got, &str::to_owned);
    assert_eq!(end(Command::new(exe)), QUIET);
}

/// Each `print` is one write, also with a line end inside. Here Windows takes only writes of 4
/// bytes, so one in parts would stop the program, and so would two prints together.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn writes_each_print_at_once() {
    let four = (
        "raw.s",
        "  lea r9, [rbp - 16] ",
        "  cmp r8, 4\n  je .L3\n  mov r8d, 0\n.L3:\n  lea r9, [rbp - 16] ",
    );
    let src = "fn main() {\n    print(\"a\", \"b\");\n    print(\"c\\nd\");\n}\n";
    let got = run_with_fault("one-write", src, &[four]);
    assert_eq!(show(&got), "status Some(0)\na b\nc\nd\n");
}

/// Windows may take fewer bytes than asked.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn writes_in_small_parts() {
    let few = (
        "raw.s",
        "  lea r9, [rbp - 16] ",
        "  cmp r8, 3\n  jbe .L3\n  mov r8d, 3\n.L3:\n  lea r9, [rbp - 16] ",
    );
    assert_eq!(with_fault("small", &[few]), "status Some(0)\na b\n");
}

/// Windows says that it took no byte, and gives no reason. The bytes are there all the same,
/// because here only the answer is wrong.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn stops_if_nothing_is_written() {
    let none = ("raw.s", "  mov eax, dword ptr [rbp - 16]", "  mov eax, 0");
    assert_eq!(
        with_fault("nothing", &[none]),
        "status Some(2)\na b\nerror: cannot write to stdout: failed to write the buffered data\n"
    );
}

/// A program without a stdout: Windows gives it no handle, or one that it doesn't accept
/// itself, which is error 6. What it prints is lost, and that is no error.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn runs_without_stdout() {
    for (test, line) in [("handle-0", "  mov eax, 0"), ("handle-1", "  mov rax, -1")] {
        let old = "  call qword ptr [rip + __imp_GetStdHandle]";
        let none = ("raw.s", old, &*format!("{old}\n{line}"));
        assert_eq!(with_fault(test, &[none]), "status Some(0)\n", "{test}");
    }
}

/// Windows has two numbers for a reader that is gone. The pipe of `streams` gives 232, and
/// this one 109. The bytes are there all the same, because here only the answer is wrong.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn ends_quietly_without_a_reader() {
    let failed = (
        "raw.s",
        "  test eax, eax ",
        "  mov eax, 0\n  test eax, eax ",
    );
    let why = (
        "raw.s",
        "  call qword ptr [rip + __imp_GetLastError]",
        "  mov eax, 109",
    );
    let got = with_fault("error-109", &[failed, why]);
    assert_eq!(got, "status Some(0)\na b\n");
}

// ----- The unwind tables -----

/// The code of `fn.walk` in the native program. It writes three things to stdout, each in words
/// of 8 bytes: its own address, how many frames Windows finds above this one, and for each of
/// up to 64 the address it returns to.
const WALK: &str = "\
fn.walk:
  push rbp
  mov rbp, rsp
  sub rsp, 608
  mov dword ptr [rbp - 4], 0
  lea rax, [rip + fn.walk]
  mov qword ptr [rbp - 544], rax
  mov rcx, 0
  mov rdx, 64
  lea r8, [rbp - 528]
  mov r9, 0
  call qword ptr [rip + __imp_RtlCaptureStackBackTrace]
  mov qword ptr [rbp - 536], rax
  mov rcx, -11
  call qword ptr [rip + __imp_GetStdHandle]
  mov rcx, rax
  lea rdx, [rbp - 544]
  mov r8, 528
  lea r9, [rbp - 16]
  mov qword ptr [rsp + 32], 0
  call qword ptr [rip + __imp_WriteFile]
  lea rsp, [rbp]
  pop rbp
  ret
";

/// Windows finds its way through 60 open calls with the tables alone, as it does for an exception
/// or a debugger: every function in its place, below `main` and `_start`, and then the two of
/// Windows that started the thread. The frames are of each kind: less than a page, with a probe,
/// and with the loop of probes.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn walks_the_stack() {
    let src = "fn walk() { }\n\n\
        fn small(n: i64) -> i64 {\n    if n == 0_i64 { walk(); 0_i64 } else { page(n - 1_i64) + 1_i64 }\n}\n\n\
        fn page(n: i64) -> i64 {\n    if n == 0_i64 { walk(); 0_i64 } else { large(n - 1_i64) + 1_i64 }\n}\n\n\
        fn large(n: i64) -> i64 {\n    if n == 0_i64 { walk(); 0_i64 } else { small(n - 1_i64) + 1_i64 }\n}\n\n\
        fn main() { print(small(58_i64)); }\n";
    let program = program(src).with_frames("page:8192 large:40000");
    let got = compile(&[program]).remove(0);
    let walks = |text: &str| {
        let start = text.find("fn.walk:\n").expect("fn.walk");
        let end = start + text[start..].find("end.").expect("its end");
        format!("{}{WALK}{}", &text[..start], &text[end..])
    };
    let exe = build(&folder("walk"), &got, &walks);
    let out = output(&mut Command::new(&exe));
    assert_eq!(out.status.code(), Some(0), "{}", show(&out));
    let (found, printed) = out.stdout.split_at(528);
    assert_eq!(printed, b"58\n");
    let found: Vec<u64> = found
        .chunks(8)
        .map(|w| u64::from_le_bytes(w.try_into().expect("8 bytes")))
        .collect();

    // The tables as Windows reads them, with the names from the text.
    let table = exception_table(&std::fs::read(&exe).expect("read the program"));
    let names: Vec<String> = functions(&got).into_iter().map(|f| f.0).collect();
    assert_eq!(table.len(), names.len());
    let walk = names.iter().position(|n| n == "fn.walk").expect("fn.walk");
    let base = found[0] - table[walk].0;
    let calls: Vec<&str> = found[2..2 + found[1] as usize]
        .iter()
        .map(|&at| {
            let of = |e: &(u64, u64)| (base + e.0..base + e.1).contains(&at);
            let entry = table.iter().position(of);
            entry.map_or("another file", |n| names[n].as_str())
        })
        .collect();
    let mut want = vec!["fn.walk"];
    want.extend((0..59).map(|n| ["fn.page", "fn.small", "fn.large"][n % 3]));
    want.extend(["fn.main", "_start", "another file", "another file"]);
    assert_eq!(calls, want);
}

/// Where each entry of a program's exception table starts and ends, from the start of the
/// program in memory. The header says where the table is.
fn exception_table(exe: &[u8]) -> Vec<(u64, u64)> {
    let word = |at: usize| {
        let bytes = exe[at..at + 4].try_into().expect("4 bytes");
        u32::from_le_bytes(bytes) as usize
    };
    let header = word(0x3c);
    let sections = word(header + 6) & 0xffff;
    let optional = word(header + 20) & 0xffff;
    // The fourth directory. The first one stands 112 bytes behind the optional header's start.
    let [start, size] = [0, 4].map(|n| word(header + 24 + 112 + 3 * 8 + n));
    let section = (0..sections)
        .map(|n| header + 24 + optional + 40 * n)
        .find(|&s| (word(s + 12)..word(s + 12) + word(s + 16)).contains(&start))
        .expect("a section with the table");
    let at = start - word(section + 12) + word(section + 20);
    (0..size / 12)
        .map(|n| (word(at + 12 * n) as u64, word(at + 12 * n + 4) as u64))
        .collect()
}

// ----- Random programs -----

/// Every case of the random programs, natively and in the interpreter. That each case ends as it
/// has to, and that together they have every op and every error, is checked in `backend_text`.
///
/// `EFE_SEEDS=100..140 cargo test --release -p efe_cli --test backend_run random_programs` runs
/// others.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_programs() {
    let samples: Vec<Sample> = seeds().into_iter().map(sample).collect();
    // Two at once. The assembler needs most of the time.
    for two in samples.chunks(2) {
        let texts = compile_samples(two);
        std::thread::scope(|scope| {
            for (sample, got) in two.iter().zip(&texts) {
                scope.spawn(|| sample.guard(|| random_program(sample, got)));
            }
        });
    }
}

fn random_program(sample: &Sample, got: &str) {
    sample.frame(got);
    let source = |which: &str| sample.files(which);
    let cases = Cases::of(&format!("random{}", sample.seed), got, &source);
    for case in 0..sample.cases.len() {
        cases.agree(case);
    }
    // What if one differs? The first case ends well, and the second one doesn't.
    let why = sample.shown(|| {
        let other = output(&mut cases.interpreter(0));
        same(&output(&mut cases.native(1)), &other, "case 1");
    });
    assert!(why.contains(": case 1: native status Some(3)\n"), "{why}");
}

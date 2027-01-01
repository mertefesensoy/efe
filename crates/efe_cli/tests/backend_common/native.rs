//! For the tests that start native programs, which only Windows can (`backend_run*.rs`): makes the
//! program, runs it for a limited time, and compares it with the interpreter.
//!
//! The name of a test is also the name of its folder, so no two tests have the same one.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::whole::{self, Stop};
use super::{Program, assemble, compile, modules, random, well_formed};

/// An empty folder for one test.
pub fn folder(test: &str) -> PathBuf {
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
pub fn build(folder: &Path, got: &str, change: &dyn Fn(&str) -> String) -> PathBuf {
    assert!(!got.starts_with("error: "), "{got}");
    well_formed(got);
    let exe = folder.join("main.exe");
    assert_eq!(assemble(&change(got), Some(&exe)), "");
    exe
}

/// Writes the program's source files to `folder`.
pub fn write(folder: &Path, program: &Program) {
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
pub fn interpreter(folder: &Path, program: &Program) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_efe"));
    command.current_dir(folder).args(["run", &program.path]);
    command
}

// ----- One program, for a limited time -----

/// How long one program may run. None needs more than a second or two, but the machine may be
/// slow and busy.
pub const LIMIT: Duration = Duration::from_secs(60);

/// A program that a test has started, and what to call it if it doesn't end.
pub struct Started {
    pub child: Child,
    pub name: String,
}

/// Starts a program. Its stdout and stderr go where `command` says.
pub fn start(command: &mut Command) -> Started {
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
    pub fn finish(mut self, limit: Duration) -> Result<Output, String> {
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

    pub fn end(self) -> Output {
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
pub fn output(command: &mut Command) -> Output {
    start(command.stdout(Stdio::piped()).stderr(Stdio::piped())).end()
}

pub fn show(o: &Output) -> String {
    let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
    format!(
        "status {:?}\n{}{}",
        o.status.code(),
        text(&o.stdout),
        text(&o.stderr)
    )
}

#[track_caller]
pub fn same(native: &Output, want: &Output, what: &str) {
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
pub fn agrees(test: &str, program: &Program) -> Output {
    agrees_as(test, program, &compile(std::slice::from_ref(program))[0])
}

/// The same with the text that the backend gave for it.
#[track_caller]
pub fn agrees_as(test: &str, program: &Program, got: &str) -> Output {
    let folder = folder(test);
    write(&folder, program);
    let want = output(&mut interpreter(&folder, program));
    let native = output(&mut Command::new(build(&folder, got, &str::to_owned)));
    same(&native, &want, test);
    native
}

/// Runs a program with both encodings of counts, and compares it with the interpreter.
#[track_caller]
pub fn agrees_twice(test: &str, program: &Program) {
    let got = agrees(test, program);
    let other = agrees(
        &format!("{test}_other"),
        &program.clone().with_other_counts(),
    );
    same(&other, &got, test);
}

// ----- One program, many cases -----

/// The line that each program with cases has once. An error ends a program, so each case is
/// a run of its own. The interpreter gets the case's number in place of the 0.
pub const WHICH: &str = random::WHICH;

/// The code of `fn.which` in the native program: the number in the variable `EFE_CASE`. So
/// one file serves all cases, and Windows looks at a new file only once.
pub const FROM_ENVIRONMENT: &str = "\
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
pub const COUNT: &str = "  add dword ptr [rip + rt.raw.calls], 1
  cmp dword ptr [rip + rt.raw.calls], 1000
  jg .L900003
";
pub const GIVE_BACK: &str = "  sub dword ptr [rip + rt.raw.calls], 1\n";
pub const ONE_TOO_MANY: &str = ".L900003:\n  call rt.fail.calls\n  int3\n";

pub fn from_environment(text: &str) -> String {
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
pub struct Cases<'a> {
    pub folder: PathBuf,
    pub exe: PathBuf,
    pub source: &'a (dyn Fn(&str) -> Program + Sync),
}

impl<'a> Cases<'a> {
    /// `source` gives the program with this line in place of `WHICH`.
    #[track_caller]
    pub fn new(test: &str, source: &'a (dyn Fn(&str) -> Program + Sync)) -> Self {
        Self::of(test, &compile(&[source(WHICH)])[0], source)
    }

    /// The same with the text that the backend gave for it.
    #[track_caller]
    pub fn of(test: &str, got: &str, source: &'a (dyn Fn(&str) -> Program + Sync)) -> Self {
        let folder = folder(test);
        let exe = build(&folder, got, &from_environment);
        Self {
            folder,
            exe,
            source,
        }
    }

    pub fn native(&self, case: usize) -> Command {
        let mut command = Command::new(&self.exe);
        command.env("EFE_CASE", case.to_string());
        command
    }

    /// Each case has a folder of its own for its source files.
    pub fn interpreter(&self, case: usize) -> Command {
        let program = (self.source)(&WHICH.replace('0', &case.to_string()));
        let folder = self.folder.join(format!("case{case}"));
        write(&folder, &program);
        interpreter(&folder, &program)
    }

    /// Runs a case natively and in the interpreter, and compares them.
    #[track_caller]
    pub fn agree(&self, case: usize) -> Output {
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

// ----- The cases of a module -----

/// Runs the cases of `whole.rs`: everything that fits, and then each error in a run of its own,
/// a few of each kind or all of them. Rust and the interpreter both say what has to come.
pub fn whole_cases(test: &str, parts: &[whole::Cases], every: bool) {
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

//! G4 driver, exact bytes, staged writes, and file effects through the CLI.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project {
    root: PathBuf,
    cwd: PathBuf,
}

impl Project {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("efe_file_io_{}_{tag}", std::process::id()));
        let cwd = root.join("work");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&cwd).unwrap();
        Self { root, cwd }
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn invoke(&self, command: &str, entry: &Path, args: &[&OsStr], status: i32) -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_efe"))
            .current_dir(&self.cwd)
            .arg(command)
            .arg(entry)
            .args(args)
            .output()
            .expect("run efe");
        assert_eq!(out.status.code(), Some(status), "{}", stderr(&out));
        out
    }

    fn run(&self, entry: &Path, args: &[&str], status: i32) -> Output {
        let args: Vec<_> = args.iter().map(OsStr::new).collect();
        self.invoke("run", entry, &args, status)
    }

    fn no_temporary_files(&self) {
        for entry in fs::read_dir(&self.cwd).unwrap() {
            let name = entry.unwrap().file_name();
            assert!(
                !name.to_string_lossy().starts_with(".efe-write-"),
                "{name:?}"
            );
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const TEXT_COPY: &str = r#"
pub fn copy(input: str, output: str) -> Result[u64, FileIoError] {
    match read_text(input) {
        Result.Ok(v) => write_text(output, v),
        Result.Err(e) => Result.Err(e: e),
    }
}
"#;

#[test]
fn two_module_driver_checks_lowers_and_copies_exact_text_from_another_directory() {
    let p = Project::new("text");
    p.file("copy.efe", TEXT_COPY);
    let entry = p.file(
        "driver.efe",
        r#"
import copy;
fn main(args: list[str]) -> Result[u64, FileIoError] {
    copy.copy(args[0], args[1])
}
"#,
    );
    p.invoke("check", &entry, &[], 0);
    let out = p.invoke("ir", &entry, &[], 0);
    let ir = String::from_utf8(out.stdout).unwrap();
    assert!(
        ir.contains("read_text") && ir.contains("write_text"),
        "{ir}"
    );

    let golden = include_bytes!("../../efe_ir/tests/programs/lists.ir");
    for input in [golden.as_slice(), b"", "\u{feff}α\r\nb\rfin\n\0".as_bytes()] {
        fs::write(p.cwd.join("girdi-ş.efeir"), input).unwrap();
        fs::write(p.cwd.join("çıktı.efeir"), b"old output").unwrap();
        let out = p.run(
            &entry,
            &["--seed", "7", "--", "girdi-ş.efeir", "çıktı.efeir"],
            0,
        );
        assert!(out.stderr.is_empty(), "{}", stderr(&out));
        assert_eq!(fs::read(p.cwd.join("çıktı.efeir")).unwrap(), input);
        p.no_temporary_files();
    }

    fs::write(p.cwd.join("invalid.txt"), b"\xc3\xa7\r\n\xffabc").unwrap();
    for (input, expected) in [
        ("invalid.txt", "FileIoError.InvalidUtf8"),
        ("missing", "FileIoError.Read"),
    ] {
        fs::write(p.cwd.join("out"), b"keep").unwrap();
        let out = p.run(&entry, &["--", input, "out"], 4);
        let err = stderr(&out);
        assert!(err.starts_with(expected) && err.contains(input), "{err}");
        if input == "invalid.txt" {
            assert!(err.contains("offset: 4"), "{err}");
        }
        assert!(out.stdout.is_empty());
        assert_eq!(fs::read(p.cwd.join("out")).unwrap(), b"keep");
        p.no_temporary_files();
    }
}

#[test]
fn bytes_round_trip_empty_and_embedded_zeros_and_report_the_write_length() {
    let p = Project::new("bytes");
    let entry = p.file(
        "driver.efe",
        r#"
fn main(args: list[str]) -> Result[u64, FileIoError] {
    match read_bytes(args[0]) {
        Result.Ok(v) => {
            let result = write_bytes(args[1], v);
            match result {
                Result.Ok(v: n) => print(n),
                Result.Err(..) => {},
            }
            result
        }
        Result.Err(e) => Result.Err(e: e),
    }
}
"#,
    );
    for (input, shown) in [
        (b"".as_slice(), b"0\n"),
        (b"\0\x80\xff\0\r\n".as_slice(), b"6\n"),
    ] {
        fs::write(p.cwd.join("input"), input).unwrap();
        fs::write(p.cwd.join("output"), b"longer old data").unwrap();
        let out = p.run(&entry, &["--", "input", "output"], 0);
        assert_eq!(out.stdout, shown);
        assert_eq!(fs::read(p.cwd.join("output")).unwrap(), input);
        p.no_temporary_files();
    }
}

#[test]
fn byte_helpers_compare_lengths_and_round_trip_all_byte_values() {
    let p = Project::new("helpers");
    let entry = p.file(
        "helpers.efe",
        r#"
fn main() {
    print(same_bytes(bytes("abc"), bytes("ab")), same_bytes(bytes("ab"), bytes("abc")));
    print(same_bytes(bytes(""), bytes("")), same_bytes(bytes("abc"), bytes("abc")));
    print(same_bytes(bytes("abc"), bytes("acc")));
    let empty: list[u8] = [];
    print(same_bytes(list_to_bytes(empty), bytes("")), bytes_to_list(bytes("")) == empty);
    let all: list[u8] = [0, 128, 255, 0];
    let row: tensor[u8; 4] = [0, 128, 255, 0];
    print(bytes_to_list(list_to_bytes(all)) == all);
    print(same_bytes(list_to_bytes(bytes_to_list(row)), row));
    let mut every: list[u8] = [];
    for i in 0..256 { every = push(every, u8(i)); }
    print(bytes_to_list(list_to_bytes(every)) == every);
}
"#,
    );
    assert_eq!(
        p.run(&entry, &[], 0).stdout,
        b"false false\ntrue true\nfalse\ntrue true\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn driver_passes_only_args_after_separator_and_prints_the_result_error() {
    let p = Project::new("driver");
    let entry = p.file(
        "driver.efe",
        r#"
fn main(args: list[str]) -> Result[bool, str] {
    print(args);
    if len(args) == 0 { Result.Err(e: "need arguments") } else { Result.Ok(v: true) }
}
"#,
    );
    let out = p.run(&entry, &["--seed", "8"], 4);
    assert_eq!(out.stdout, b"[]\n");
    assert_eq!(out.stderr, b"need arguments\n");
    let out = p.run(
        &entry,
        &["--seed", "8", "--", "--seed", "9", "--", "", "ş"],
        0,
    );
    assert_eq!(
        out.stdout,
        "[\"--seed\", \"9\", \"--\", \"\", \"ş\"]\n".as_bytes()
    );
    assert!(out.stderr.is_empty());
    let zero = p.file("zero.efe", "fn main() { print(1); }");
    let out = p.run(&zero, &["--", "unexpected"], 2);
    assert!(out.stdout.is_empty());
    assert!(stderr(&out).contains("takes no program arguments"));
    let invalid = p.file("invalid.efe", "fn main(xs: list[i64]) {}");
    assert!(stderr(&p.run(&invalid, &[], 1)).contains("`list[str]`"));
}

#[cfg(any(unix, windows))]
#[test]
fn non_utf8_program_arguments_are_a_usage_error() {
    let p = Project::new("os-args");
    let entry = p.file("driver.efe", "fn main(xs: list[str]) { print(xs); }");
    #[cfg(unix)]
    let invalid = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![0xff])
    };
    #[cfg(windows)]
    let invalid = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xd800])
    };
    let out = p.invoke("run", &entry, &[OsStr::new("--"), &invalid], 2);
    assert!(out.stdout.is_empty());
    assert!(stderr(&out).contains("program arguments must be UTF-8"));
}

#[test]
fn failed_replacement_cleans_up_and_keeps_the_destination() {
    let p = Project::new("failed-write");
    let entry = p.file(
        "write.efe",
        r#"fn main() -> Result[u64, FileIoError] { write_text("held", "new") }"#,
    );
    let target = p.cwd.join("held");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("original"), b"original").unwrap();
    let out = p.run(&entry, &[], 4);
    assert!(
        stderr(&out).contains("kind: FileIoKind.IsDirectory"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(target.join("original")).unwrap(), b"original");
    p.no_temporary_files();
}

#[test]
fn programs_can_match_a_portable_file_error_kind() {
    let p = Project::new("io-kind");
    let entry = p.file(
        "kind.efe",
        r#"
fn kind(result: Result[str, FileIoError]) -> FileIoKind {
    match result {
        Result.Err(e) => match e {
            FileIoError.Read(kind: k, ..) => k,
            _ => FileIoKind.Other,
        },
        Result.Ok(..) => FileIoKind.Other,
    }
}
fn main() {
    print(kind(read_text("missing")) == FileIoKind.NotFound);
    print(kind(read_text("directory")) == FileIoKind.IsDirectory);
}
"#,
    );
    fs::create_dir(p.cwd.join("directory")).unwrap();
    assert_eq!(p.run(&entry, &[], 0).stdout, b"true\ntrue\n");
}

#[cfg(windows)]
#[test]
fn refused_replacement_of_a_held_open_windows_file_keeps_its_bytes() {
    use std::os::windows::fs::OpenOptionsExt;

    let p = Project::new("held-open");
    let entry = p.file(
        "write.efe",
        r#"fn main() -> Result[u64, FileIoError] { write_text("held", "replacement") }"#,
    );
    let target = p.cwd.join("held");
    fs::write(&target, b"original").unwrap();
    // Grant sharing for reads, with no FILE_SHARE_DELETE.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&target)
        .unwrap();
    let out = p.run(&entry, &[], 4);
    assert!(
        stderr(&out).starts_with("FileIoError.Write(path: \"held\""),
        "{}",
        stderr(&out)
    );
    drop(held);
    assert_eq!(fs::read(target).unwrap(), b"original");
    p.no_temporary_files();
}

#[test]
fn file_effects_follow_static_helpers_and_guard_unresolved_calls() {
    let p = Project::new("effects");
    fs::write(p.cwd.join("sentinel"), b"keep").unwrap();
    p.file(
        "helper.efe",
        r#"
pub fn send() -> f32 { write_text("sentinel", "changed"); 2.0 }
pub fn bridge() -> f32 { send() }
"#,
    );
    let declarations = r#"
layer Writer {
    buffer marker: f32 = 0.0;
    fn send(self) -> f32 { write_text("sentinel", "changed"); self.marker }
}
fn indirect() -> f32 {
    let writer = Writer();
    writer.send()
}
"#;
    for (context, static_src, dynamic_src) in [
        (
            "in a module initializer",
            "import helper;\nlet X = helper.bridge();\nfn main() {}",
            "let X = indirect();\nfn main() {}",
        ),
        (
            "during differentiated execution",
            "import helper;\nfn step(x: f32) -> f32 { let b = helper.bridge(); let g = grad(x * b, wrt: x); helper.bridge(); g }\nfn main() { print(step(1.0)); }",
            "fn step(x: f32) -> f32 { let b = indirect(); grad(x * b, wrt: x) }\nfn main() { print(step(1.0)); }",
        ),
    ] {
        let entry = p.file("static.efe", static_src);
        let err = stderr(&p.invoke("check", &entry, &[], 1));
        let message = format!("file I/O is not allowed {context}");
        assert!(err.contains(&format!("error: {message}\n")), "{err}");
        if context == "during differentiated execution" {
            assert_eq!(
                err.matches("= help: do the file operation in the caller")
                    .count(),
                2,
                "{err}"
            );
        }
        let entry = p.file("dynamic.efe", &format!("{declarations}\n{dynamic_src}"));
        p.invoke("check", &entry, &[], 0);
        let err = stderr(&p.run(&entry, &[], 3));
        assert!(
            err.contains(&format!("runtime error: {message}\n")),
            "{err}"
        );
        if context == "during differentiated execution" {
            assert!(
                err.contains("= help: do the file operation in the caller"),
                "{err}"
            );
        }
        assert_eq!(fs::read(p.cwd.join("sentinel")).unwrap(), b"keep");
        p.no_temporary_files();
    }
    let entry = p.file(
        "ordinary.efe",
        "import helper;\nfn main() { print(helper.bridge()); }",
    );
    assert_eq!(p.run(&entry, &[], 0).stdout, b"2.0\n");
    assert_eq!(fs::read(p.cwd.join("sentinel")).unwrap(), b"changed");
    let entry = p.file(
        "layer-default.efe",
        r#"
import helper;
layer Writer { buffer marker: f32 = helper.bridge(); }
let WRITER = Writer();
fn main() {}
"#,
    );
    let err = stderr(&p.invoke("check", &entry, &[], 1));
    assert!(
        err.contains("file I/O is not allowed in a module initializer"),
        "{err}"
    );
}

#[test]
fn file_errors_keep_the_prelude_type_when_a_program_shadows_it() {
    let p = Project::new("shadow");
    let entry = p.file(
        "shadow.efe",
        r#"
enum FileIoError { Local }
enum FileIoKind { Local }
enum Result { Local }
fn main() { print(read_text("missing")); }
"#,
    );
    let out = p.run(&entry, &[], 0);
    let shown = String::from_utf8(out.stdout).unwrap();
    assert!(
        shown.starts_with("std.Result.Err(e: std.FileIoError.Read(path: \"missing\", kind: std.FileIoKind.NotFound"),
        "{shown}"
    );
}

//! Runs the built `efe` binary end to end: exit codes, output format, and deep
//! input that needs the 8 MiB checking thread.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Runs `efe` with `args` and returns its output.
fn efe(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_efe"))
        .args(args)
        .output()
        .expect("run the efe binary")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A scratch file under the system temp folder, removed when dropped. The name
/// includes the process id and a per-test tag, so parallel tests never share one.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str, contents: &[u8]) -> Self {
        if let Ok(src) = std::str::from_utf8(contents) {
            lowers(src);
        }
        let path = std::env::temp_dir().join(format!("efe_cli_{}_{tag}.efe", std::process::id()));
        std::fs::write(&path, contents).expect("write a scratch file");
        Self(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().expect("temp paths are UTF-8 here")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn sample() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/tiny_transformer.efe")
        .to_str()
        .expect("UTF-8 path")
        .to_owned();
    lowers(&std::fs::read_to_string(&path).expect("read the sample"));
    path
}

#[test]
fn a_clean_file_is_ok_and_exits_0() {
    let path = sample();
    let out = efe(&["check", &path]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stderr(&out), format!("{path}: ok\n"));
    assert!(stdout(&out).is_empty());
}

#[test]
fn diagnostics_carry_the_path_and_the_exit_code_is_1() {
    let file = Scratch::new("missing_semi", b"fn f() {\n    let a = 1\n    a\n}\n");
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let path = file.path();
    assert_eq!(
        stderr(&out),
        format!(
            "error: expected `;`\n --> {path}:2:14\n  |\n2 |     let a = 1\n  |              ^\n\n{path}: 1 error\n"
        )
    );
}

#[test]
fn lexing_and_parse_errors_are_both_reported() {
    let file = Scratch::new("mixed", b"let x = $;\nlet y = a < b < c;\n");
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("error: unexpected character `$`"), "{err}");
    assert!(
        err.contains("error: comparison operators cannot be chained"),
        "{err}"
    );
    assert!(err.contains("= help: use a < b && b < c"), "{err}");
    assert!(
        err.ends_with(&format!("{}: 2 errors\n", file.path())),
        "{err}"
    );
}

#[test]
fn name_errors_are_reported_with_hints() {
    let file = Scratch::new(
        "names",
        b"layer L {\n    param W_q: f32;\n    fn forward(self, x) { x @ self.Wq + softmx(x) }\n}\n",
    );
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let path = file.path();
    assert_eq!(
        stderr(&out),
        format!(
            "error: layer `L` has no member `Wq`
 --> {path}:3:36
  |
3 |     fn forward(self, x) {{ x @ self.Wq + softmx(x) }}
  |                                    ^^
  = help: did you mean `self.W_q`?

error: `softmx` is not defined
 --> {path}:3:41
  |
3 |     fn forward(self, x) {{ x @ self.Wq + softmx(x) }}
  |                                         ^^^^^^
  = help: did you mean `softmax`?

{path}: 2 errors
"
        )
    );
}

#[test]
fn name_resolution_waits_for_a_clean_parse() {
    // A syntax error and an undefined name: only the syntax error is reported,
    // since a declaration lost to it could make its uses look undefined.
    let file = Scratch::new("parse_first", b"let a = (1;\nlet b = undefined_name;\n");
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("error: unclosed `(`"), "{err}");
    assert!(!err.contains("undefined_name"), "{err}");
    assert!(
        err.ends_with(&format!("{}: 1 error\n", file.path())),
        "{err}"
    );
}

#[test]
fn shape_errors_show_the_shapes_after_the_carets() {
    // The owner's example, exactly: the label after the carets and the hint.
    let file = Scratch::new(
        "matmul",
        b"fn logits(h: tensor[f16; B, T, D], W_out: tensor[f16; V, D]) -> tensor[f16; B, T, V] {\n    let logits = h @ W_out;\n    logits\n}\n",
    );
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let path = file.path();
    assert_eq!(
        stderr(&out),
        format!(
            "error: matmul inner dimensions don't match\n --> {path}:2:18\n  |\n2 |     let logits = h @ W_out;\n  |                  ^^^^^^^^^ [B, T, D] @ [V, D]: D ≠ V\n  = help: did you mean `h @ W_out.T`?\n\n{path}: 1 error\n"
        )
    );
}

#[test]
fn type_checking_waits_for_a_clean_resolve() {
    // An undefined name and a type error: only the name is reported, since it
    // would cascade into type errors.
    let file = Scratch::new(
        "resolve_first",
        b"fn f(a: f32, b: i64) -> f32 { a + b + undefined_name }\n",
    );
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("`undefined_name` is not defined"), "{err}");
    assert!(!err.contains("element type"), "{err}");
    assert!(
        err.ends_with(&format!("{}: 1 error\n", file.path())),
        "{err}"
    );
}

#[test]
fn several_files_are_checked_in_order() {
    let bad = Scratch::new("several_bad", b"let x = ;\n");
    let good = sample();
    let out = efe(&["check", bad.path(), &good]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    let bad_at = err
        .find(&format!("{}: 1 error", bad.path()))
        .expect("bad summary");
    let good_at = err.find(&format!("{good}: ok")).expect("good summary");
    assert!(bad_at < good_at, "{err}");
}

#[test]
fn deep_nesting_is_one_error_not_a_crash() {
    // 10,000 calls deep, each holding a full precedence ladder: the parser's
    // worst shape for stack use. It runs on the 8 MiB checking thread.
    let n = 10_000;
    let src = format!(
        "let x = {}x{};\n",
        "f(a || a && a == a..a |> a + a * ".repeat(n),
        ")".repeat(n)
    );
    let file = Scratch::new("deep", src.as_bytes());
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let err = stderr(&out);
    assert_eq!(err.matches("error: nesting too deep").count(), 1, "{err}");
}

#[test]
fn unreadable_files_exit_2_and_win_over_1() {
    let missing = std::env::temp_dir().join("efe_cli_no_such_file.efe");
    let missing = missing.to_str().expect("UTF-8 path");
    let bad = Scratch::new("with_unreadable", b"let x = ;\n");
    let out = efe(&["check", bad.path(), missing]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr(&out);
    assert!(
        err.contains(&format!("error: cannot read {missing}")),
        "{err}"
    );
    assert!(err.contains(&format!("{}: 1 error", bad.path())), "{err}");
}

#[test]
fn non_utf8_files_exit_2() {
    let file = Scratch::new("latin1", b"let s = \"caf\xE9\";\n");
    let out = efe(&["check", file.path()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("is not valid UTF-8 (bad byte at offset 12)"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn usage_errors_exit_2() {
    for args in [&[][..], &["check"][..], &["compile", "x.efe"][..]] {
        let out = efe(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&out).contains("usage: efe check <file.efe>..."),
            "{args:?}"
        );
    }
    assert!(stderr(&efe(&["compile"])).starts_with("error: unknown command `compile`"));
}

#[test]
fn help_and_version() {
    for flag in ["--help", "-h", "help"] {
        let out = efe(&[flag]);
        assert_eq!(out.status.code(), Some(0));
        assert!(stdout(&out).starts_with("usage: efe check"), "{flag}");
    }
    for flag in ["--version", "-V"] {
        let out = efe(&[flag]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(stdout(&out), format!("efe {}\n", env!("CARGO_PKG_VERSION")));
    }
}

/// Stage 3a (decision 75): every program that checks clean also lowers to
/// the IR, the IR passes the verifier, and it prints. A program with errors
/// at any stage is skipped. And no clean program needs `dim.unbound`: every
/// size it reads has a source (decision 80).
fn lowers(src: &str) {
    if let Some(module) = efe_ir::lower_source(src) {
        let broken = efe_ir::verify(&module);
        assert!(
            broken.is_empty(),
            "the IR of {src:?} breaks the verifier's rules: {broken:#?}"
        );
        let text = efe_ir::print(&module, src);
        assert!(
            !text.contains(" = dim.unbound "),
            "a size with no source in the IR of {src:?}:\n{text}"
        );
    }
}

// ----- `efe ir` -----

#[test]
fn ir_prints_the_lowered_module_on_stdout() {
    let path = sample();
    let out = efe(&["ir", &path]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stderr(&out).is_empty(), "{}", stderr(&out));
    let text = stdout(&out);
    // The same text as the golden snapshot `efe_ir`'s tests keep.
    let golden = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests/snapshots/tiny_transformer.ir"),
    )
    .expect("read the IR snapshot")
    .replace("\r\n", "\n");
    assert_eq!(text, golden);
}

/// Decision 94: `efe ir`'s text will be the contract between the Rust front
/// end and a backend written in Efe, so it must not depend on anything but
/// the file. Each process gets its own random hash seed, so a printer that
/// iterated a hash map would differ between runs; every program the IR's
/// tests keep, and the sample, print the same text five times.
#[test]
fn ir_text_is_the_same_in_every_process() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests/programs");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .expect("read the IR's test programs")
        .filter_map(|e| {
            let p = e.ok()?.path();
            (p.extension()? == "efe").then(|| p.to_str().map(str::to_owned))?
        })
        .collect();
    files.sort();
    files.push(sample());
    assert!(files.len() > 10, "{files:?}");
    for file in &files {
        let first = stdout(&efe(&["ir", file]));
        assert!(!first.is_empty(), "{file}");
        for _ in 0..4 {
            assert_eq!(stdout(&efe(&["ir", file])), first, "{file}");
        }
    }
}

#[test]
fn ir_of_a_file_with_errors_prints_them_and_exits_1() {
    let file = Scratch::new("ir_bad", b"fn f(a: f32, b: i64) -> f32 { a + b }\n");
    let out = efe(&["ir", file.path()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).is_empty());
    let err = stderr(&out);
    assert!(
        err.contains("error: `+` needs one element type on both sides"),
        "{err}"
    );
    assert!(
        err.ends_with(&format!("{}: 1 error\n", file.path())),
        "{err}"
    );
}

#[test]
fn ir_takes_exactly_one_readable_file() {
    for args in [&["ir"][..], &["ir", "a.efe", "b.efe"][..]] {
        let out = efe(args);
        assert_eq!(out.status.code(), Some(2));
        assert!(stderr(&out).contains("`efe ir` needs exactly one file"));
    }
    let out = efe(&["ir", "no/such/file.efe"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).starts_with("error: cannot read no/such/file.efe"));
}

/// A folder under the system temp folder, removed when dropped.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_cli_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).expect("create a scratch folder");
        Self(path)
    }

    /// The names in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .expect("read the scratch folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Decisions 234 and 237: `-o` writes the exact canonical bytes, the same as
/// stdout, whichever side of the file it is on.
#[test]
fn ir_o_writes_the_exact_bytes() {
    let path = sample();
    let dir = ScratchDir::new("ir_o_bytes");
    let printed = efe(&["ir", &path]).stdout;
    let golden = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests/snapshots/tiny_transformer.ir"),
    )
    .expect("read the IR snapshot");
    assert!(golden.starts_with(b"efe-ir 1\n\n"));
    for (name, args) in [("after.ir", 0), ("before.ir", 1)] {
        let out_path = dir.0.join(name);
        let out_arg = out_path.to_str().expect("UTF-8 path");
        let args: Vec<&str> = if args == 0 {
            vec!["ir", &path, "-o", out_arg]
        } else {
            vec!["ir", "-o", out_arg, &path]
        };
        let out = efe(&args);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert!(
            out.stdout.is_empty() && out.stderr.is_empty(),
            "{}",
            stderr(&out)
        );
        let written = std::fs::read(&out_path).expect("read the written IR");
        assert_eq!(written, printed, "{name}");
        assert_eq!(written, golden, "{name}");
        assert!(!written.contains(&b'\r') && !written.starts_with(&[0xEF, 0xBB, 0xBF]));
    }
    assert_eq!(dir.names(), ["after.ir", "before.ir"]);
}

/// Decision 237: a failed check writes nothing, so an existing file stays as
/// it was and no temporary file is left beside it.
#[test]
fn ir_o_leaves_the_file_alone_when_the_check_fails() {
    let bad = Scratch::new("ir_o_bad", b"fn f(a: f32, b: i64) -> f32 { a + b }\n");
    let dir = ScratchDir::new("ir_o_keep");
    let out_path = dir.0.join("out.ir");
    std::fs::write(&out_path, b"keep me\n").expect("write the old output");
    let out = efe(&[
        "ir",
        bad.path(),
        "-o",
        out_path.to_str().expect("UTF-8 path"),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read(&out_path).expect("read"), b"keep me\n");
    assert_eq!(dir.names(), ["out.ir"]);
}

#[test]
fn ir_o_reports_a_failed_write_and_bad_arguments() {
    let path = sample();
    let dir = ScratchDir::new("ir_o_fail");
    let missing = dir.0.join("no_such_folder").join("out.ir");
    let out = efe(&["ir", &path, "-o", missing.to_str().expect("UTF-8 path")]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).starts_with("error: cannot write "),
        "{}",
        stderr(&out)
    );
    assert!(out.stdout.is_empty());
    for (args, message) in [
        (&["ir", "a.efe", "-o"][..], "`-o` needs a file to write"),
        (
            &["ir", "a.efe", "-o", "x.ir", "-o", "y.ir"][..],
            "`efe ir` takes `-o` once",
        ),
        (&["ir", "-o", "x.ir"][..], "`efe ir` needs exactly one file"),
    ] {
        let out = efe(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains(message), "{}", stderr(&out));
    }
}

/// Decision 237: when the staged file cannot replace `<out>` (here an
/// existing directory), the command fails with 2, the directory and its
/// contents stay as they were, and the temporary file is removed.
#[test]
fn ir_o_onto_a_directory_fails_and_leaves_it_alone() {
    let path = sample();
    let dir = ScratchDir::new("ir_o_dir");
    let target = dir.0.join("target");
    std::fs::create_dir(&target).expect("create the target folder");
    std::fs::write(target.join("inner.txt"), b"inside\n").expect("write inside it");
    let out = efe(&["ir", &path, "-o", target.to_str().expect("UTF-8 path")]);
    // Only the exit code and the file state: the operating system's own
    // reason for refusing the replace differs between platforms.
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(target.is_dir());
    assert_eq!(
        std::fs::read(target.join("inner.txt")).expect("read inside"),
        b"inside\n"
    );
    let inner: Vec<_> = std::fs::read_dir(&target)
        .expect("read the target")
        .collect();
    assert_eq!(inner.len(), 1);
    assert_eq!(dir.names(), ["target"]);
}

/// Decision 247: a constant of a concrete float type rounds once, directly
/// to it; a `{float}` constant rounds to `f64` first, then converts. The
/// program's comments say why each value is what it is.
#[test]
fn float_constants_round_as_decision_247_says() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests/programs/float_constants.efe");
    let out = efe(&["run", path.to_str().expect("UTF-8 path")]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stdout(&out), "true true true 3.4028235e38\n");
}

/// Decision 238: with no declarations the text is the header line alone.
#[test]
fn ir_of_an_empty_file_is_the_header_line() {
    let file = Scratch::new("ir_empty", b"");
    let out = efe(&["ir", file.path()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(out.stdout, b"efe-ir 1\n");
}

// ----- `efe run` -----

#[test]
fn run_prints_the_program_s_output_and_exits_0() {
    let file = Scratch::new(
        "run_ok",
        b"fn main() {\n    let x = [1.0, 2.0];\n    print(\"sum\", sum(x), max: max(x));\n}\n",
    );
    let out = efe(&["run", file.path()]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stdout(&out), "sum 3.0 max: 2.0\n");
    assert!(stderr(&out).is_empty(), "{}", stderr(&out));
}

#[test]
fn the_quick_start_example_runs() {
    // The reference's quick start runs `examples/hello.efe`; its output is exact.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/hello.efe")
        .to_str()
        .expect("UTF-8 path")
        .to_owned();
    let out = efe(&["run", &path]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "y [[1.25, 0.5], [0.0, 1.5]]\nsum 3.25 mean: 0.8125 positive: 3\n"
    );
}

#[test]
fn run_s_seed_fixes_the_random_numbers() {
    let file = Scratch::new("run_seed", b"fn main() {\n    print(uniform(4));\n}\n");
    let at = |seed: &str| stdout(&efe(&["run", file.path(), "--seed", seed]));
    assert_eq!(at("7"), at("7"));
    assert_ne!(at("7"), at("8"));
    // The seed may come first; without one it is 0.
    let first = stdout(&efe(&["run", "--seed", "0", file.path()]));
    assert_eq!(first, stdout(&efe(&["run", file.path()])));
    let bad = efe(&["run", file.path(), "--seed", "minus one"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(stderr(&bad).starts_with("error: `--seed` needs a whole number"));
}

#[test]
fn run_s_exit_codes_follow_decision_65() {
    // 1: errors before running, and a missing or wrong `main`.
    let bad = Scratch::new(
        "run_bad",
        b"fn main() {\n    let a: f32 = 1;\n    let b: i64 = 2;\n    print(a + b);\n}\n",
    );
    let out = efe(&["run", bad.path()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).ends_with(&format!("{}: 1 error\n", bad.path())),
        "{}",
        stderr(&out)
    );
    let no_main = Scratch::new("run_no_main", b"fn f() -> i64 {\n    1\n}\n");
    let out = efe(&["run", no_main.path()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("has no `fn main()` to run"),
        "{}",
        stderr(&out)
    );
    let wrong = Scratch::new("run_wrong_main", b"fn main() -> i64 {\n    1\n}\n");
    let out = efe(&["run", wrong.path()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).starts_with("error: `main` must take no parameters or one `list[str]`"),
        "{}",
        stderr(&out)
    );
    // 3: a runtime error, rendered with the path.
    let boom = Scratch::new(
        "run_boom",
        b"fn main() {\n    let a: u8 = 200;\n    print(a + a);\n}\n",
    );
    let out = efe(&["run", boom.path()]);
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        stderr(&out),
        format!(
            "runtime error: `+` overflows `u8`: 400 is outside 0 to 255\n --> {}:3:11\n  |\n3 |     print(a + a);\n  |           ^^^^^\n  = help: convert to a wider type first, as in `i64(x)`\n",
            boom.path()
        )
    );
    // 2: usage and unreadable files.
    assert_eq!(efe(&["run"]).status.code(), Some(2));
    assert_eq!(efe(&["run", "a.efe", "b.efe"]).status.code(), Some(2));
    assert_eq!(efe(&["run", "no/such/file.efe"]).status.code(), Some(2));
}

/// Decision 82: a reader that goes away early (`efe ir big.efe | head -1`)
/// ends the command quietly with status 0, not a panic (status 101).
#[test]
fn a_closed_pipe_ends_the_command_quietly() {
    // An IR far larger than any pipe's buffer, and a program that prints
    // until the pipe closes.
    let mut big = String::new();
    for i in 0..3000 {
        big.push_str(&format!(
            "fn f{i}(x: tensor[f32; N]) -> tensor[f32; N] {{ relu(x) * 2.0 + x }}\n"
        ));
    }
    let big = Scratch::new("pipe_big", big.as_bytes());
    let loud = Scratch::new(
        "pipe_loud",
        b"fn main() {\n    for i in 0..10_000_000 {\n        print(\"line\", i);\n    }\n}\n",
    );
    for args in [&["ir", big.path()][..], &["run", loud.path()][..]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the efe binary");
        let mut first = [0u8; 16];
        let mut out = child.stdout.take().expect("stdout is piped");
        out.read_exact(&mut first)
            .expect("the command starts printing");
        // Close the read end, as `head` does once it has its line.
        drop(out);
        let done = child.wait_with_output().expect("wait for efe");
        let err = String::from_utf8_lossy(&done.stderr);
        assert_eq!(done.status.code(), Some(0), "{args:?}: {err}");
        assert!(err.is_empty(), "{args:?}: {err}");
    }
}

/// Decision 187: the prelude's text is compiled into the binary, so a
/// program using one of its Efe functions runs, and an error inside one
/// renders, from a directory with no `std/` folder.
#[test]
fn prelude_functions_work_from_any_directory() {
    let dir = std::env::temp_dir().join(format!("efe_cli_{}_no_std", std::process::id()));
    std::fs::create_dir_all(&dir).expect("make a scratch folder");
    assert!(!dir.join("std").exists());
    let ok = dir.join("ok.efe");
    std::fs::write(
        &ok,
        "fn main() {\n    print(contains([\"a\", \"b\"], \"b\"), reverse([\"x\", \"y\"]));\n}\n",
    )
    .expect("write a program");
    let bad = dir.join("bad.efe");
    std::fs::write(&bad, stops_inside_contains()).expect("write a program");
    let run = |file: &str| {
        Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(["run", file])
            .current_dir(&dir)
            .output()
            .expect("run the efe binary")
    };
    let out = run("ok.efe");
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stdout(&out), "true [\"y\", \"x\"]\n");
    let out = run("bad.efe");
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("--> std/prelude.efe:"), "{err}");
    assert!(err.contains("if y == x {"), "{err}");
    assert!(err.contains("= note: called from bad.efe:5:"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program whose run stops inside the prelude's `contains`: it opens
/// 4,998 blocks (19 calls of 250 nested `if`s, then 248 more) before the
/// call, so the block `contains` opens where `y == x` is the 5,001st, past
/// the default limit. Since Stage G3b2 nothing a value can do fails inside
/// `contains`: every type and range error stops at the call (decisions 195
/// and 197).
fn stops_inside_contains() -> String {
    let open = |k: usize| "if n >= 0 { ".repeat(k);
    let close = |k: usize| "} ".repeat(k);
    format!(
        "fn burn(n, xs) -> _ {{\n    if n > 0 {{\n        {}return burn(n - 1, xs); {}\n    }} else {{\n        {}return contains(xs, \"b\"); {}\n    }}\n    false\n}}\n\nfn main() {{\n    print(burn(19, [\"a\", \"b\"]));\n}}\n",
        open(249),
        close(249),
        open(248),
        close(248)
    )
}

/// The program of several files prints its golden through the real loader:
/// from its own folder, from a copy elsewhere, and with CRLF line endings,
/// whose positions are the same.
#[test]
fn ir_of_a_program_of_several_files_is_its_golden() {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests/modules");
    let golden = std::fs::read(from.join("app.ir")).expect("read the golden");
    let here = from.join("app.efe");
    let out = efe(&["ir", here.to_str().expect("UTF-8 path")]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(out.stdout, golden, "in place");
    for (tag, crlf) in [("modules_lf", false), ("modules_crlf", true)] {
        let dir = ScratchDir::new(tag);
        for file in [
            "app.efe",
            "geo.efe",
            "geo/shapes.efe",
            "geo/shapes/Lin.efe",
            "geo/shapes/Kind.efe",
        ] {
            let text = std::fs::read_to_string(from.join(file)).expect("read a module");
            assert!(!text.contains('\r'), "{file} is LF in the repository");
            let text = if crlf {
                text.replace('\n', "\r\n")
            } else {
                text
            };
            let to = dir.0.join(file);
            std::fs::create_dir_all(to.parent().expect("a folder")).expect("create a folder");
            std::fs::write(to, text).expect("write a module");
        }
        let entry = dir.0.join("app.efe");
        let out = efe(&["ir", entry.to_str().expect("UTF-8 path")]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert_eq!(out.stdout, golden, "{tag}");
    }
}

/// What the newer fixtures print: their comments say why. Program output
/// keeps `.` before a variant, whatever the IR writes (decision 250).
#[test]
fn the_ir_fixtures_run() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../efe_ir/tests");
    for (file, want) in [
        // 2^60 + 2^36 + 1 as an `f32` rounds up; through `f64`, down.
        ("programs/int_floats.efe", "true true false 1.1529216e18\n"),
        ("programs/slots.efe", "inner!\n21\n"),
        ("programs/const_sizes.efe", "Row(x: [1.0, 1.0, 1.0]) 4\n"),
        ("programs/unknown_args.efe", "2 1 1\n"),
        ("programs/dtypes.efe", "true true true\ntrue\n"),
        (
            "programs/rare.efe",
            "[true, true] -1\nCounter(n: 2)\n()\nSlot.Full(k: 1)\n",
        ),
        (
            "programs/members.efe",
            "Batch(rows: [[1.0, 1.0]], mean: [0.0, 0.0], step: 3) Batch(rows: [[1.0, 1.0]], mean: [0.0, 0.0], step: 0)\n[1.0, 1.0]\n",
        ),
        (
            "modules/app.efe",
            "é→ş 4\n1.0 true [1.0, 1.0, 1.0]\n6.0 103.0\ngeo.shapes.Kind.Pt geo.shapes.Kind.Pt(x: 7)\n2.0\n",
        ),
    ] {
        let path = tests.join(file);
        let out = efe(&["run", path.to_str().expect("UTF-8 path")]);
        assert_eq!(out.status.code(), Some(0), "{file}: {}", stderr(&out));
        assert_eq!(stdout(&out), want, "{file}");
    }
}

//! Runs the built `efe` binary end to end: exit codes, output format, and deep
//! input that needs the 8 MiB checking thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
    for args in [&[][..], &["check"][..], &["build", "x.efe"][..]] {
        let out = efe(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&out).contains("usage: efe check <file.efe>..."),
            "{args:?}"
        );
    }
    assert!(stderr(&efe(&["build"])).starts_with("error: unknown command `build`"));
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

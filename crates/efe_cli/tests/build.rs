//! `efe build` (decisions 353 to 356): the program that it writes, and what it says.
//!
//! The backend's own tests (`backend_run.rs`, `backend_text.rs`) are about what a native
//! program does. These are about the command.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The size and the hash of `primes.exe`. They are the same on every system.
///
/// They change with the backend, the assembler, the `.exe` writer, the runtime and the
/// example. Then take the numbers that the failed test shows, but only if the tests of
/// that part pass.
const PRIMES: (usize, u64) = (27_136, 0xd089_f7ff_75eb_7dc4);

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// FNV-1a with 64 bits.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A folder of its own for one test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_build_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        std::fs::write(path, text).expect("write a file");
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"))
    }

    fn efe(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run the efe binary")
    }

    /// `efe build` with `args`: its status and what it says, all of it on stderr.
    fn build(&self, args: &[&str]) -> (Option<i32>, String) {
        let mut all = vec!["build"];
        all.extend(args);
        let out = self.efe(&all);
        assert!(out.stdout.is_empty(), "stdout: {:?}", out.stdout);
        let said = String::from_utf8(out.stderr).expect("UTF-8 errors");
        (out.status.code(), said)
    }

    /// The names in the folder.
    fn names(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.0).expect("read the folder");
        let mut out: Vec<String> = entries
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .collect();
        out.sort();
        out
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The end of the last line on a system that can't run the program.
const ELSEWHERE: &str = if cfg!(windows) {
    ""
} else {
    ", a program for Windows on x86-64"
};

#[test]
fn the_example_has_the_same_bytes_on_every_system_and_runs_on_windows() {
    let folder = Folder::new("primes");
    let source = std::fs::read_to_string(root().join("examples/primes.efe")).expect("the example");
    folder.write("primes.efe", &source);
    folder.write("primes.exe", "an older program");
    let (status, said) = folder.build(&["primes.efe", "--keep"]);
    let line =
        format!("primes.exe: built (experimental){ELSEWHERE}, with primes.ir and primes.s\n");
    assert_eq!((status, said), (Some(0), line));
    let names = ["primes.efe", "primes.exe", "primes.ir", "primes.s"];
    assert_eq!(folder.names(), names);

    let ir = folder.efe(&["ir", "primes.efe"]);
    assert_eq!(folder.read("primes.ir"), ir.stdout, "the IR of `efe ir`");
    assert!(
        folder
            .read("primes.s")
            .starts_with(b".intel_syntax noprefix\n")
    );
    let exe = folder.read("primes.exe");
    let got = (exe.len(), hash(&exe));
    assert_eq!(
        got, PRIMES,
        "the program has {} bytes, hash {:#x}",
        got.0, got.1
    );

    if cfg!(windows) {
        let native = Command::new(folder.0.join("primes.exe"))
            .output()
            .expect("run the program");
        let interpreted = folder.efe(&["run", "primes.efe"]);
        assert_eq!(native.status.code(), Some(0));
        assert_eq!(native.stderr, b"");
        assert!(!native.stdout.is_empty());
        assert_eq!(native.stdout, interpreted.stdout, "the output of `efe run`");
    }
}

#[test]
fn what_is_not_covered_yet_is_shown_in_plain_words() {
    let folder = Folder::new("refused");
    folder.write("app.exe", "an older program");
    folder.write(
        "app.efe",
        "import parts.sum;\n\nfn main() {\n    print(sum.of(1_i64, 2_i64));\n}\n",
    );
    folder.write(
        "parts/sum.efe",
        "// Adds.\n\npub fn of(a: i64, b: i64) -> i64 {\n    print(\"ü\", len(\"abc\"));\n    a + b\n}\n",
    );
    let (status, said) = folder.build(&["app.efe", "--keep"]);
    let path = Path::new(".").join("parts").join("sum.efe");
    let want = format!(
        "error: `efe build` can't compile this yet\n \
         --> {}:4:16\n  \
           |\n\
         4 |     print(\"ü\", len(\"abc\"));\n  \
           |                ^^^^^^^^^^\n  \
           = help: `efe run app.efe` runs this program. `efe build` is experimental, and only covers \
         whole numbers of every type, `f32`, `f64`, `bool`, constants outside functions, functions, `if`, `match`, `while` loops, \
         `for` loops over a range and printing so far. It can't print decimal numbers yet\n  \
           = note: for a bug report: the native backend can't compile `len` yet\n",
        path.display()
    );
    assert_eq!((status, said), (Some(1), want));
    // Nothing is written, and the older program is still there.
    assert_eq!(folder.names(), ["app.efe", "app.exe", "parts"]);
    assert_eq!(folder.read("app.exe"), b"an older program");
}

/// Somebody who has read one page of the guide can build its program.
#[test]
fn the_first_program_of_the_guide_builds() {
    let page = std::fs::read_to_string(root().join("docs/guide/first-program.md"))
        .expect("the guide")
        .replace("\r\n", "\n");
    let (_, rest) = page.split_once("```efe\n").expect("a program");
    let (source, _) = rest.split_once("```").expect("its end");
    let folder = Folder::new("first");
    folder.write("first.efe", source);
    let (status, said) = folder.build(&["first.efe"]);
    assert_eq!(status, Some(0), "{said}");
    if cfg!(windows) {
        let native = Command::new(folder.0.join("first.exe"))
            .output()
            .expect("run the program");
        let run = folder.efe(&["run", "first.efe"]);
        assert_eq!(native.stdout, run.stdout, "the output of `efe run`");
        assert!(native.stdout.ends_with(b" 5\n"), "{:?}", native.stdout);
    }
}

/// A number without a type gets the one that the program needs.
#[test]
fn a_number_for_an_i16_builds() {
    let folder = Folder::new("narrow");
    let source =
        "fn f(a: i16) -> i16 { a * 100 }\n\nfn main() {\n    let n = 5;\n    print(f(n));\n}\n";
    folder.write("app.efe", source);
    let (status, said) = folder.build(&["app.efe"]);
    assert_eq!(status, Some(0), "{said}");
    if cfg!(windows) {
        let native = Command::new(folder.0.join("app.exe"))
            .output()
            .expect("run the program");
        assert_eq!(native.status.code(), Some(0));
        assert_eq!(native.stdout, b"500\n");
    }
}

/// A number without a type is covered, so nothing asks for one, also if the program is refused.
#[test]
fn a_number_needs_no_type() {
    let folder = Folder::new("helps");
    for (src, place) in [
        (
            "fn main() {\n    print(2 + 3);\n    print([1.0, 2.0]);\n}\n",
            "app.efe:3:11",
        ),
        (
            "fn main() {\n    match 3 { 3 => { } _ => { } }\n    for x in [1_i64, 2] { print(x); }\n}\n",
            "app.efe:3:14",
        ),
    ] {
        folder.write("app.efe", src);
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(1), "{said}");
        assert!(said.contains(&format!("--> {place}\n")), "{said}");
        assert!(!said.contains("has no type yet"), "{said}");
    }
    let weak = "fn f(a: u8) -> u8 { a }\n\nfn main() {\n    let n = 5;\n    for i in 0..n { print(f(n), i, n); }\n}\n";
    folder.write("app.efe", weak);
    let (status, said) = folder.build(&["app.efe"]);
    assert_eq!(status, Some(0), "{said}");
}

/// What isn't covered about decimal numbers yet has a note of its own.
#[test]
fn a_decimal_number_is_explained() {
    let folder = Folder::new("decimal");
    let said = |src: &str, place: &str| {
        folder.write("app.efe", src);
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(1), "{src}\n{said}");
        assert!(said.contains(&format!("--> app.efe:{place}\n")), "{said}");
        assert!(!said.contains("no type yet"), "{said}");
        said
    };
    let types = "= note: of the types for decimal numbers, only `f32` and `f64` are covered yet\n";
    let print = "= note: printing a decimal number isn't covered yet, but computing with one is\n";
    let whole = "= note: a decimal number that becomes a whole number isn't covered yet\n";
    let power = "= note: `**` on decimal numbers isn't covered yet\n";
    for (src, place, note) in [
        ("let F: f16 = 1.5;\n\nfn main() { }\n", "1:1", types),
        ("fn main() { print(bf16(3) > 1); }\n", "1:19", types),
        ("fn main() { print(f8e4m3(3) > 1); }\n", "1:19", types),
        ("fn main() { print(f8e5m2(3) > 1); }\n", "1:19", types),
        ("fn f(a: f16) { }\n\nfn main() { f(1.5); }\n", "1:1", types),
        // A type doesn't help here.
        ("fn main() { print(1.5); }\n", "1:13", print),
        (
            "let F: f64 = 1.5;\n\nfn main() { print(F); }\n",
            "3:13",
            print,
        ),
        (
            "let F = 1.5;\n\nfn main() { print(i64(F)); }\n",
            "3:19",
            whole,
        ),
        (
            "fn main() { let x: f32 = 1; print(u8(x)); }\n",
            "1:35",
            whole,
        ),
        (
            "fn main() { let x: f32 = 2; print(x ** 2 > 3); }\n",
            "1:35",
            power,
        ),
    ] {
        let said = said(src, place);
        assert!(said.contains(note), "{said}");
    }
    // What isn't covered here isn't a decimal number.
    for (src, place) in [
        ("let L = [1_i64, 2];\n\nfn main() { }\n", "1:1"),
        ("fn f(a: list[f32]) { }\n\nfn main() { f([]); }\n", "1:1"),
    ] {
        let said = said(src, place);
        for note in [types, print, whole, power] {
            assert!(!said.contains(note), "{said}");
        }
    }
}

/// A number without a type that becomes an `f32` while the program runs gets the advice to write `f32(…)`,
/// and with that the program builds.
#[test]
fn a_number_that_becomes_an_f32_gets_a_hint() {
    let folder = Folder::new("hint");
    let half = "fn half(a: f32) -> u32 { to_bits(a / 2.0) }\n\n";
    let hint = "= note: this number has no type yet, and becomes an `f32` here. Write `";
    let refused = |src: &str, place: &str, note: &str| {
        folder.write("app.efe", src);
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(1), "{said}");
        assert!(said.contains(&format!("--> app.efe:{place}\n")), "{said}");
        assert!(said.contains(note), "{said}");
        assert!(!said.contains("decimal number that"), "{said}");
    };
    let global = format!("{half}let F = 1.5;\n\nfn main() {{ print(half(F)); }}\n");
    refused(&global, "5:24", &format!("{hint}f32(F)`\n"));
    let both = format!(
        "{half}let F = 1.5;\n\nfn main() {{ print(half(F * 2.0), to_bits(1_f64 + F)); }}\n"
    );
    refused(&both, "5:24", &format!("{hint}f32(F)`\n"));
    let local = format!(
        "{half}fn main() {{\n    let a = 1.0;\n    let b = a / 3.0;\n    print(half(b), b > 0.1);\n}}\n"
    );
    refused(&local, "6:16", &format!("{hint}f32(b)`\n"));
    // Something else is missing too.
    let more =
        format!("{half}let F = 1.5;\n\nfn main() {{ print(half(F)); print(len(\"a\")); }}\n");
    refused(
        &more,
        "5:24",
        &format!(
            "{hint}f32(F)`. That isn't enough here: other parts of the program aren't covered either\n"
        ),
    );
    for (src, old, new) in [
        (&global, "half(F)", "half(f32(F))"),
        (&both, "half(F ", "half(f32(F) "),
        (&local, "half(b)", "half(f32(b))"),
    ] {
        folder.write("app.efe", &src.replace(old, new));
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(0), "{said}");
        if cfg!(windows) {
            let native = Command::new(folder.0.join("app.exe"))
                .output()
                .expect("run the program");
            folder.write("app.efe", src);
            assert_eq!(
                native.stdout,
                folder.efe(&["run", "app.efe"]).stdout,
                "{src}"
            );
        }
    }
    // A plain constant is converted while compiling.
    folder.write(
        "app.efe",
        &format!(
            "{half}fn main() {{\n    let n = 1.5;\n    print(half(n), to_bits(1_f64 + n));\n}}\n"
        ),
    );
    let (status, said) = folder.build(&["app.efe"]);
    assert_eq!(status, Some(0), "{said}");
}

/// `efe build` covers `for` over a range, but not every range. The note says why it stops there.
#[test]
fn a_range_that_is_not_covered_is_explained() {
    let folder = Folder::new("ranges");
    let said = |body: &str| {
        folder.write("app.efe", &format!("fn main() {{\n    {body}\n}}\n"));
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(1), "{said}");
        said
    };
    let note = "= note: a range is used here in a way that isn't covered, for example in a variable that can change (`let mut`). A `for` loop or a `print` can take one directly, or from a `let` without `mut`\n";
    for (body, place) in [
        ("let mut r = 0..2; for i in r { print(i); }", "app.efe:2:17"),
        (
            "let r = if true { 0..2 } else { 1..3 }; for i in r { print(i); }",
            "app.efe:2:13",
        ),
        (
            "let b = true; let r = match b { true => 0..2, false => 1..3 }; print(r);",
            "app.efe:2:27",
        ),
        ("print(f\"{0..2}\");", "app.efe:2:14"),
    ] {
        let said = said(body);
        assert!(said.contains(note), "{said}");
        assert!(said.contains(&format!("--> {place}\n")), "{said}");
    }
    // The range of a slice is fine. What isn't covered is the slice.
    let slice = said("let s = \"hello\"; print(s[1..3]);");
    assert!(!slice.contains(note), "{slice}");
    assert!(slice.contains("can't compile `index` yet\n"), "{slice}");
}

/// A place in the library says nothing to a user, so the message shows the call. And the
/// IR has no place for a variable's type, so the message says what the function has.
#[test]
fn a_place_that_a_user_does_not_know_is_explained() {
    let folder = Folder::new("explained");
    // Line 10, so that the notes have to move with the help.
    let blank = "\n".repeat(8);
    folder.write(
        "library.efe",
        &format!("fn main() {{{blank}\n    print(get_or([\"a\": 1_i64], \"a\", 2_i64));\n}}\n"),
    );
    folder.write(
        "variable.efe",
        "struct Book { pages: i64; }\n\nfn main() {\n    let mut b = Book(pages: 3);\n    b.pages = 4;\n}\n",
    );
    let (status, said) = folder.build(&["library.efe"]);
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("\n  --> library.efe:10:11\n"), "{said}");
    let note = "\n   = note: `get_or` itself is written in Efe, and uses something that isn't covered\n   = note: for a bug report: ";
    assert!(said.contains(note), "{said}");

    let (status, said) = folder.build(&["variable.efe"]);
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains(" --> variable.efe:3:1\n"), "{said}");
    let note = "\n  = note: a parameter, the result or a variable of this function has a type that isn't covered\n";
    assert!(said.contains(note), "{said}");
}

#[test]
fn a_mistake_in_the_program_looks_as_in_efe_check() {
    let folder = Folder::new("mistake");
    folder.write(
        "types.efe",
        "fn main() {\n    let a: i64 = \"one\";\n    print(b);\n}\n",
    );
    folder.write("syntax.efe", "fn main() {\n    print(1;\n}\n");
    folder.write(
        "module.efe",
        "import types;\n\nfn main() { print(1.5 + \"a\"); }\n",
    );
    for name in ["types.efe", "syntax.efe", "module.efe"] {
        let check = folder.efe(&["check", name]);
        assert_eq!(check.status.code(), Some(1), "{name}");
        let want = String::from_utf8(check.stderr).expect("UTF-8 errors");
        assert!(want.starts_with("error: "), "{name}: {want}");
        assert_eq!(folder.build(&[name]), (Some(1), want), "{name}");
    }
    // `efe check` accepts a file without `main`, so this is the message of `efe run`.
    folder.write("none.efe", "fn helper() {}\n");
    folder.write("wrong.efe", "fn main(a: i64) {}\n");
    for name in ["none.efe", "wrong.efe"] {
        let run = folder.efe(&["run", name]);
        let want = String::from_utf8(run.stderr).expect("UTF-8 errors");
        assert_eq!(folder.build(&[name]), (Some(1), want), "{name}");
    }
}

#[test]
fn a_file_that_must_stay_is_never_written() {
    let folder = Folder::new("paths");
    let app = "import part;\n\nfn main() { part.hello(); }\n";
    let part = "pub fn hello() { print(\"hello\"); }\n";
    folder.write("app.efe", app);
    folder.write("part.efe", part);
    let refuses = |args: &[&str], why: &str| {
        let (status, said) = folder.build(args);
        assert_eq!(status, Some(2), "{args:?}: {said}");
        assert!(
            said.starts_with(&format!("error: {why}")),
            "{args:?}: {said}"
        );
    };
    refuses(
        &["app.efe", "-o", "app.efe"],
        "`efe build` won't write app.efe, ",
    );
    refuses(
        &["app.efe", "-o", "part.efe"],
        "`efe build` won't write part.efe, ",
    );
    refuses(
        &["app.efe", "-o", "app.s", "--keep"],
        "`--keep` writes app.s too, ",
    );
    refuses(
        &["app.efe", "-o", "app.IR", "--keep"],
        "`--keep` writes app.ir too, ",
    );
    refuses(
        &["app.efe", "-o", "no/app.exe"],
        "cannot write no/app.exe: ",
    );
    refuses(&["gone.efe"], "cannot read gone.efe: ");
    refuses(&[], "`efe build` needs a file\nusage: ");
    refuses(
        &["app.efe", "part.efe"],
        "`efe build` takes one file\nusage: ",
    );
    refuses(&["app.efe", "-o"], "`-o` needs a file to write\nusage: ");
    refuses(
        &["app.efe", "-o", "a", "-o", "b"],
        "`efe build` takes `-o` once\nusage: ",
    );
    refuses(
        &["app.efe", "--fast"],
        "`efe build` has no option `--fast`\nusage: ",
    );
    assert_eq!(folder.names(), ["app.efe", "part.efe"]);
    assert_eq!(folder.read("app.efe"), app.as_bytes());
    assert_eq!(folder.read("part.efe"), part.as_bytes());

    // With another name it works, also from a module and into another folder.
    std::fs::create_dir(folder.0.join("out")).expect("make a folder");
    let (status, said) = folder.build(&["-o", "out/tool.exe", "app.efe"]);
    let line = format!("out/tool.exe: built (experimental){ELSEWHERE}\n");
    assert_eq!((status, said), (Some(0), line));
    assert!(folder.read("out/tool.exe").starts_with(b"MZ"));
    assert_eq!(folder.names(), ["app.efe", "out", "part.efe"]);
}

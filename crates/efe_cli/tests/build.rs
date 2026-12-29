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
const PRIMES: (usize, u64) = (26_624, 0x0a70_8cc1_6775_91e9);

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
        "// Adds.\n\npub fn of(a: i64, b: i64) -> i64 {\n    print(\"ü\", 2 + 3);\n    a + b\n}\n",
    );
    let (status, said) = folder.build(&["app.efe", "--keep"]);
    let path = Path::new(".").join("parts").join("sum.efe");
    let want = format!(
        "error: `efe build` can't compile this yet\n \
         --> {}:4:16\n  \
           |\n\
         4 |     print(\"ü\", 2 + 3);\n  \
           |                ^\n  \
           = help: `efe run app.efe` runs this program. `efe build` is experimental, and only covers \
         whole numbers of every type, `bool`, functions, `if`, `match`, `while` loops, `for` loops over a range and printing so far\n  \
           = note: this number has no type yet. Write `2_i64`, or give the variable a type, as in `let x: i64 = 5`\n  \
           = note: for a bug report: the native backend can't compile `const` on `{{integer}}` yet\n",
        path.display()
    );
    assert_eq!((status, said), (Some(1), want));
    // Nothing is written, and the older program is still there.
    assert_eq!(folder.names(), ["app.efe", "app.exe", "parts"]);
    assert_eq!(folder.read("app.exe"), b"an older program");
}

/// The code that a note suggests, as in "Write `2_i64`".
fn suggested(said: &str) -> &str {
    let (_, rest) = said
        .split_once("= note: this number has no type yet. Write `")
        .unwrap_or_else(|| panic!("no suggestion: {said}"));
    rest.split('`').next().expect("the code")
}

/// Somebody who has read one page of the guide can build its program by doing what the
/// message says.
#[test]
fn the_first_program_of_the_guide_builds_after_the_change_that_the_note_suggests() {
    let page = std::fs::read_to_string(root().join("docs/guide/first-program.md"))
        .expect("the guide")
        .replace("\r\n", "\n");
    let (_, rest) = page.split_once("```efe\n").expect("a program");
    let (source, _) = rest.split_once("```").expect("its end");
    let folder = Folder::new("first");
    folder.write("first.efe", source);
    let (status, said) = folder.build(&["first.efe"]);
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("as in `let x: i64 = 5`\n"), "{said}");

    // The mark says which number to change.
    let place = said
        .lines()
        .find_map(|l| l.trim().strip_prefix("--> first.efe:"));
    let (line, col) = place.and_then(|p| p.split_once(':')).expect("a place");
    let (line, col): (usize, usize) = (line.parse().unwrap(), col.parse().unwrap());
    let number = suggested(&said);
    let (old, _) = number.split_once('_').expect("a type");
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let changed = &mut lines[line - 1];
    assert!(changed[col - 1..].starts_with(old), "{said}");
    changed.replace_range(col - 1..col - 1 + old.len(), number);
    folder.write("first.efe", &(lines.join("\n") + "\n"));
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

/// The suggestion goes by the type that the program needs, and the program builds with it.
#[test]
fn a_number_for_an_i16_gets_that_type_and_builds() {
    let folder = Folder::new("narrow");
    let source =
        "fn f(a: i16) -> i16 { a * 100 }\n\nfn main() {\n    let n = 5;\n    print(f(n));\n}\n";
    folder.write("app.efe", source);
    let (status, said) = folder.build(&["app.efe"]);
    assert_eq!(status, Some(1), "{said}");
    assert_eq!(suggested(&said), "5_i16", "{said}");
    folder.write("app.efe", &source.replace("n = 5;", "n = 5_i16;"));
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

/// A suggestion that doesn't help is worse than none.
#[test]
fn a_note_suggests_only_what_helps() {
    let folder = Folder::new("helps");
    let said = |src: &str| {
        folder.write("app.efe", src);
        let (status, said) = folder.build(&["app.efe"]);
        assert_eq!(status, Some(1), "{said}");
        said
    };
    // `5_i64` wouldn't fit the parameter.
    let byte =
        said("fn f(a: u8) -> u8 { a }\n\nfn main() {\n    let n = 5;\n    print(f(n));\n}\n");
    assert_eq!(suggested(&byte), "5_u8", "{byte}");
    // The tensor stays, whatever type the number gets.
    let tensor = said("fn main() {\n    print(2);\n    print([1.0, 2.0]);\n}\n");
    let note = "= note: this number has no type yet, and `efe build` needs one. That isn't enough here: other parts of the program aren't covered either\n";
    assert!(tensor.contains(note), "{tensor}");
    // `n` gets its type where the loop uses it, which is refused too. It goes away with the first one.
    let weak = said("fn main() {\n    let n = 3;\n    for i in 0..n { print(i, n); }\n}\n");
    assert_eq!(suggested(&weak), "3_i64", "{weak}");
    // A type for the number wouldn't help the other loop.
    let list = said("fn main() {\n    print(2);\n    for x in [1_i64, 2] { print(x); }\n}\n");
    assert!(list.contains(note), "{list}");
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

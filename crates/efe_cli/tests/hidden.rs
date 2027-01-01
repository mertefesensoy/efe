//! Errors show control characters, and the invisible ones that change the direction of text, as
//! `\u{…}`. These tests run the command, and look at every place where something from outside gets to
//! stderr. `backend_run_hidden.rs` does the same for native programs.
//!
//! **How they compare:** each command runs a second time with harmless text in the same place. Apart from that
//! text, both have to say the same.

use std::path::PathBuf;
use std::process::{Command, Output};

/// The ranges, written down here on their own.
fn is_hidden(c: char) -> bool {
    let ranges = [
        ('\0', '\u{1f}'),
        ('\u{7f}', '\u{9f}'),
        ('\u{61c}', '\u{61c}'),
        ('\u{200e}', '\u{200f}'),
        ('\u{202a}', '\u{202e}'),
        ('\u{2066}', '\u{2069}'),
    ];
    ranges.iter().any(|r| (r.0..=r.1).contains(&c))
}

fn visible(text: &str) -> String {
    text.chars()
        .map(|c| match is_hidden(c) {
            true => format!("\\u{{{:x}}}", u32::from(c)),
            false => c.to_string(),
        })
        .collect()
}

/// Every hidden character that can stand in a line, and the characters beside each range.
fn all() -> String {
    let hidden = ('\0'..='\u{2100}').filter(|&c| is_hidden(c) && !"\t\r\n".contains(c));
    let beside = " ~\u{a0}\u{61b}\u{61d}\u{200d}\u{2010}\u{2029}\u{202f}\u{2065}\u{206a}";
    hidden.chain(beside.chars()).collect()
}

/// A part of a file name with hidden characters. Windows has no names with a character below U+0020.
const NAME: &str = if cfg!(windows) {
    "a\u{202e}b\u{9b}c"
} else {
    "a\u{202e}b\u{1b}[31m\nc"
};

/// A folder for one test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_hidden_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
        std::fs::write(path, text).expect("write a file");
    }

    fn efe(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_efe"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run the efe binary")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("UTF-8")
}

/// Nothing hidden but the ends of the lines.
#[track_caller]
fn clean(said: &str) {
    let hidden = said.chars().find(|&c| c != '\n' && is_hidden(c));
    assert_eq!(hidden, None, "{said:?}");
}

/// An error of each stage, with the characters before and behind the place that it shows. The other program
/// has their visible form in the source, so its line looks the same. Only its columns are larger.
#[test]
fn the_source_line_of_every_stage() {
    let folder = Folder::new("lines");
    for (command, src) in [
        ("check", "fn main() { let s = \"H\"; $ } // H"),
        ("check", "fn main() { let s = \"H\"; let a = ; } // H"),
        ("check", "fn main() { let s = \"H\"; nope(s); } // H"),
        ("check", "fn main() { let s = \"H\"; let a: i64 = s; } // H"),
        (
            "check",
            "fn main() { let s = \"H\"; let a = [1.0] @ [1.0, 2.0]; } // H",
        ),
        (
            "run",
            "fn main() { let s = \"H\"; let xs = [1_i64]; print(xs[len(s)]); } // H",
        ),
        ("run", "fn main(s: i64) { } // H"),
        (
            "build",
            "fn main() { let s = \"H\"; print(len([1.0])); } // H",
        ),
    ] {
        let [hidden, harmless] = [all(), visible(&all())].map(|text| {
            folder.write("app.efe", src.replace('H', &text));
            let out = folder.efe(&[command, "app.efe"]);
            assert!(!out.status.success(), "{src}");
            stderr(&out)
        });
        clean(&hidden);
        let without_columns = |said: &str| {
            let lines = said.lines().map(|l| match l.contains("--> app.efe:1:") {
                true => "the place",
                false => l,
            });
            lines.map(str::to_owned).collect::<Vec<_>>()
        };
        let (got, want) = (without_columns(&hidden), without_columns(&harmless));
        assert!(got.iter().any(|l| l == "the place"), "{hidden}");
        assert!(got.iter().any(|l| l.contains("\\u{1b}")), "{hidden}");
        assert_eq!(got, want, "{src}");
    }
}

/// A hidden character counts as one column, and the carets cover its visible form.
#[test]
fn the_columns_stay_those_of_the_source() {
    let folder = Folder::new("columns");
    folder.write("app.efe", "fn main() {\n\tlet \u{202e}a = \"\u{1b}\";\n}\n");
    let out = folder.efe(&["check", "app.efe"]);
    let want = " --> app.efe:2:6\n  |\n2 | \tlet \\u{202e}a = \"\\u{1b}\";\n  | \t    ^^^^^^^^\n";
    assert!(stderr(&out).contains(want), "{}", stderr(&out));
}

/// Texts of the program in the message and in the hint of an error.
#[test]
fn texts_in_the_words_of_an_error() {
    let folder = Folder::new("words");
    // Windows has no names with a character below U+0020, and says so and not that there is no such file.
    let missing = if cfg!(windows) {
        (
            "load_bytes(\"no\\u{9b}[2J\\u{202e}\")",
            "error: `load_bytes` can't find `no\\u{9b}[2J\\u{202e}`\n --> ",
        )
    } else {
        (
            "load_bytes(\"no\\u{1b}[2J\\u{202e}\\n\\t\")",
            "error: `load_bytes` can't find `no\\u{1b}[2J\\u{202e}\\u{a}\\u{9}`\n --> ",
        )
    };
    for (body, want) in [
        missing,
        (
            "load_idx(\"no\\u{9b}\\u{2066}.gz\")",
            "and `no\\u{9b}\\u{2066}.gz` is gzip-compressed\n --> ",
        ),
        (
            "load_idx(\"no\\u{9b}\\u{2066}.gz\")",
            "without `.gz` (`no\\u{9b}\\u{2066}`); ",
        ),
        ("parse_i64(\"\\u{1b}\\u{61c}\")", "\\u{1b}\\u{61c}"),
        ("tail(\"a\\u{200f}\")", "inside the character `\\u{200f}`"),
    ] {
        folder.write(
            "app.efe",
            format!("fn main() {{\n    print({body});\n}}\nfn tail(s: str) -> str {{ s[2..] }}\n"),
        );
        let out = folder.efe(&["run", "app.efe"]);
        let said = stderr(&out);
        assert_eq!(out.status.code(), Some(3), "{body}: {said}");
        clean(&said);
        assert!(said.contains(want), "{body}: {said}");
    }
}

/// Messages and hints that quote a piece of the source over several lines. A line end and a tab there are nothing
/// that somebody has hidden, so the piece stands on one line. A hidden character in it is still shown.
#[test]
fn pieces_of_the_source_over_several_lines() {
    let folder = Folder::new("pieces");
    let mut bad = Vec::new();
    for (body, want) in [
        (
            "let a = [\"x\"]; push(a,|\"y\");",
            "keep it: `a = push(a, \"y\")`\n",
        ),
        (
            "let a = [\"x\"]; push(a,|\"H\");",
            "keep it: `a = push(a, \"\\u{202e}\")`\n",
        ),
        (
            "let a = [\"x\"]; push(a, // why|\"y\");",
            "keep it: `a = …`\n",
        ),
        (
            "let a = [|\"x\"|] + [\"b\"];",
            "join them with `concat([\"x\"], [\"b\"])`\n",
        ),
        (
            "let a = ones(2,|3); let b = a @ ones(4,|3);",
            "did you mean `a @ ones(4, 3).T`?\n",
        ),
        (
            "let a = 1 + (true &&|false);",
            "as in `f32((true && false))`\n",
        ),
        (
            "let a: tensor[i64; 2] = zeros(|2|);",
            "convert it: `i64(zeros(2))`\n",
        ),
        (
            "for k in [\"a\":|1] { }",
            "as in `for k in keys([\"a\": 1])`",
        ),
        (
            "let a = 1.5_f32 + (2_i64 *|3_i64);",
            "convert the integer: `f32(2_i64 * 3_i64)`\n",
        ),
        (
            "let a = (1 <|2) && (ones(2) > 0.0);",
            "put the tensor on the left: `(ones(2) > 0.0) && (1 < 2)`",
        ),
        (
            "let a = ones(|2)[0, 0];",
            "error: `ones(2)` has 1 dimension, but 2 indices were given\n",
        ),
        (
            "let a = len(\t\"x\") < 2 < 3;",
            "use len( \"x\") < 2 && 2 < 3\n",
        ),
    ] {
        for end in ["\n\t", "\r\n    ", "\r", "\n\n \t"] {
            let src = format!("fn main() {{ {body} }}\n").replace('|', end);
            folder.write("app.efe", src.replace('H', "\u{202e}"));
            let out = folder.efe(&["check", "app.efe"]);
            let said = stderr(&out);
            assert_eq!(out.status.code(), Some(1), "{body}: {said}");
            clean(&said.replace('\t', " "));
            let shown = said.contains("\\u{") && !body.contains('H');
            if !said.contains(want) || shown {
                bad.push(format!("{body} {end:?}: {want}{said}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Runs a command with `NAME` and with a harmless name in place of each `N`, in the files and in the arguments.
#[track_caller]
fn same_but_for_the_name(tag: &str, files: &[(&str, &[u8])], args: &[&str], status: i32) {
    let [hidden, harmless] = [NAME, "harmless"].map(|name| {
        let folder = Folder::new(tag);
        for (path, text) in files {
            folder.write(&path.replace('N', name), text);
        }
        let args: Vec<String> = args.iter().map(|a| a.replace('N', name)).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = folder.efe(&args);
        assert_eq!(
            out.status.code(),
            Some(status),
            "{args:?}: {}",
            stderr(&out)
        );
        stderr(&out)
    });
    clean(&hidden);
    assert!(harmless.contains("harmless"), "{args:?}: {harmless}");
    assert_eq!(
        hidden,
        harmless.replace("harmless", &visible(NAME)),
        "{args:?}"
    );
}

const FINE: &[u8] = b"fn main() { print(1); }\n";

#[test]
fn file_names_and_arguments() {
    let same = |files: &[(&str, &[u8])], args: &[&str], status| {
        same_but_for_the_name("names", files, args, status);
    };
    same(&[("N.efe", FINE)], &["check", "N.efe"], 0);
    same(&[], &["check", "N.efe"], 2);
    same(&[("N.efe", b"\xff")], &["check", "N.efe"], 2);
    for stage in ["$", "let a = ;", "nope();", "let a: i64 = 1.5;"] {
        let src = format!("fn main() {{ {stage} }}\n");
        for command in ["check", "ir", "run"] {
            same(&[("N.efe", src.as_bytes())], &[command, "N.efe"], 1);
        }
    }
    same(&[], &["ir", "N.efe"], 2);
    same(&[("app.efe", FINE)], &["ir", "app.efe", "-o", "no/N.ir"], 2);
    same(&[], &["run", "N.efe"], 2);
    same(&[("N.efe", b"fn f() { }\n")], &["run", "N.efe"], 1);
    same(&[("N.efe", b"fn main(a: i64) { }\n")], &["run", "N.efe"], 1);
    // The place of an error, and of each call.
    let fails =
        b"fn f(n: i64) -> i64 { 1 / n }\nfn g() -> i64 { f(0) }\nfn main() { print(g()); }\n";
    same(&[("N.efe", fails)], &["run", "N.efe"], 3);
    same(&[], &["N"], 2);
}

/// Names of folders, in an import.
#[test]
fn file_names_of_modules() {
    let same = |files: &[(&str, &[u8])], args: &[&str], status| {
        same_but_for_the_name("modules", files, args, status);
    };
    let app: &[u8] = b"import part;\nfn main() { print(part.f(0)); }\n";
    let in_folder = ["run", "N/app.efe"];
    same(&[("N/app.efe", app)], &in_folder, 1);
    for (part, status) in [
        ("pub fn f(n: i64) -> i64 { 1 / n }\n", 3),
        ("pub fn f(n: i64) -> i64 { let }\n", 1),
        ("pub fn f(n: i64) -> i64 { nope }\n", 1),
        ("pub fn f(n: i64) -> i64 { 1.5 }\n", 1),
        ("import app;\npub fn f(n: i64) -> i64 { n }\n", 1),
        ("import gone;\npub fn f(n: i64) -> i64 { n }\n", 1),
        ("import sub.gone;\npub fn f(n: i64) -> i64 { n }\n", 1),
    ] {
        let files = [("N/app.efe", app), ("N/part.efe", part.as_bytes())];
        same(&files, &in_folder, status);
    }
    same(
        &[("N/app.efe", app), ("N/part.efe", b"\xff")],
        &in_folder,
        1,
    );
    same(
        &[
            ("N/app.efe", app),
            (
                "N/part.efe",
                b"import other;\npub fn f(n: i64) -> i64 { n }\n",
            ),
            ("N/other.efe", b"import part;\n"),
        ],
        &in_folder,
        1,
    );
}

/// A cycle names the file where it starts. An import can't say such a name, but it can lead to the file.
#[cfg(unix)]
#[test]
fn a_cycle_through_a_link() {
    let folder = Folder::new("cycle");
    let first = format!("{NAME}.efe");
    folder.write(&first, "import part;\nfn main() { }\n");
    folder.write("part.efe", "import link;\n");
    std::os::unix::fs::symlink(&first, folder.0.join("link.efe")).expect("make a link");
    let out = folder.efe(&["check", &first]);
    let (said, name) = (stderr(&out), visible(NAME));
    assert_eq!(out.status.code(), Some(1), "{said}");
    clean(&said);
    for want in [
        format!("error: import cycle: {name} -> part -> {name}\n"),
        format!("  = note: {name} imports part at {name}.efe:1:1\n"),
        format!("  = note: part imports {name} at ./part.efe:1:1\n"),
    ] {
        assert!(said.contains(&want), "{want}{said}");
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn what_efe_build_says() {
    let same = |files: &[(&str, &[u8])], args: &[&str], status| {
        same_but_for_the_name("build", files, args, status);
    };
    same(&[("N.efe", FINE)], &["build", "N.efe", "--keep"], 0);
    same(&[], &["build", "N.efe"], 2);
    same(&[], &["build", "-N"], 2);
    same(&[("N.efe", FINE)], &["build", "N.efe", "-o", "N.efe"], 2);
    same(
        &[("N.efe", FINE)],
        &["build", "N.efe", "-o", "N.ir", "--keep"],
        2,
    );
    same(
        &[("app.efe", FINE)],
        &["build", "app.efe", "-o", "no/N.exe"],
        2,
    );
    for refused in [
        "fn main() { print([1.0]); }",
        "fn f() { }",
        "fn main(a: i64) { }",
    ] {
        same(&[("N.efe", refused.as_bytes())], &["build", "N.efe"], 1);
    }
    let part = b"pub fn f() { print([1.0]); }\n";
    same(
        &[
            ("N/app.efe", b"import part;\nfn main() { part.f(); }\n"),
            ("N/part.efe", part),
        ],
        &["build", "N/app.efe"],
        1,
    );
}

/// The build gives paths as text to a tool, so it refuses one that isn't valid UTF-8, and shows it. macOS has no
/// such names.
#[cfg(target_os = "linux")]
#[test]
fn an_output_whose_name_is_not_text() {
    use std::os::unix::ffi::OsStrExt;

    let folder = Folder::new("bytes");
    folder.write("app.efe", FINE);
    let out = Command::new(env!("CARGO_BIN_EXE_efe"))
        .args(["build", "app.efe", "-o"])
        .arg(std::ffi::OsStr::from_bytes(b"a\xff\x1b[2J.exe"))
        .current_dir(&folder.0)
        .output()
        .expect("run the efe binary");
    let want = "error: a\u{fffd}\\u{1b}[2J.exe is not valid UTF-8\n";
    assert_eq!((stderr(&out).as_str(), out.status.code()), (want, Some(2)));
}

/// What a program prints is its own business, and so is the text that `main` returns as an error.
#[test]
fn the_program_s_own_text_stays() {
    let folder = Folder::new("own");
    let text = all() + "\t\r\n";
    let literal = visible(&text);
    folder.write(
        "app.efe",
        format!("fn main() -> Result[i64, str] {{\n    print(\"{literal}\");\n    Result.Err(e: \"{literal}\")\n}}\n"),
    );
    let out = folder.efe(&["run", "app.efe"]);
    assert_eq!(out.status.code(), Some(4), "{}", stderr(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{text}\n"));
    assert_eq!(stderr(&out), format!("{text}\n"));
}

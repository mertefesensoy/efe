//! More places where something from outside gets into an error: parts of the source that a message or a hint
//! quotes, program arguments, keys of a map and damaged files. `hidden.rs` has the others.
//!
//! **How they check:** no character of the list may stand in stderr as it is, and its number has to.

use std::path::PathBuf;
use std::process::{Command, Output};

/// One of each kind, and the controls that a terminal obeys.
const CHARS: [char; 8] = [
    '\u{1b}', '\r', '\u{85}', '\u{9b}', '\u{7f}', '\u{61c}', '\u{202e}', '\u{2066}',
];

struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("efe_places_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&path).expect("make a folder");
        Self(path)
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(name), text).expect("write a file");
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

/// Why `said` isn't a report with `c` in its visible form only, if it isn't one.
fn wrong(said: &str, c: char) -> Option<String> {
    let raw = CHARS.iter().any(|&c| said.contains(c));
    let shown = said.contains(&format!("\\u{{{:x}}}", u32::from(c)));
    (raw || !shown).then(|| format!("U+{:04X}: {said:?}", u32::from(c)))
}

/// Errors whose message or hint quotes the source itself. `H` stands in a text or a comment there.
#[test]
fn parts_of_the_source_in_the_words() {
    let folder = Folder::new("source");
    let mut bad = Vec::new();
    for (src, quotes) in [
        ("fn main() { let a = [\"H\"] + [\"b\"]; }", "concat("),
        (
            "fn main() { let mut a = [\"b\"]; push(a, \"H\"); }",
            "keep it",
        ),
        (
            "fn main() { match 1 { _ => return \"H\", } }",
            "put it in a block",
        ),
        (
            "struct P { s: str; }\nfn main() { let p = P { s: \"H\" }; }",
            "use P(",
        ),
        ("fn main() { let s = \"\\H\"; }", "invalid escape"),
        ("fn main() { let s = \"\\u{H}\"; }", "in a unicode escape"),
        (
            "fn main() { let a = H; }",
            "invisible character|invalid whitespace",
        ),
        ("fn main() { let s = \"H; }", "unterminated"),
        ("fn main() { let s = f\"H{\"; }", "never\n|close it with"),
        ("fn main() { let s = f\"H{nope}\"; }", "nope"),
    ] {
        for c in CHARS.into_iter().filter(|c| *c != '\r') {
            folder.write("app.efe", src.replace('H', &c.to_string()));
            let out = folder.efe(&["check", "app.efe"]);
            let said = stderr(&out);
            assert_eq!(out.status.code(), Some(1), "{src}: {said}");
            assert!(quotes.split('|').any(|q| said.contains(q)), "{src}: {said}");
            bad.extend(wrong(&said, c));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Arguments of the program, in the errors of a run.
#[test]
fn arguments_in_the_words() {
    let folder = Folder::new("arguments");
    let mut bad = Vec::new();
    for body in [
        "print(parse_i64(a));",
        "print(parse_f32(a));",
        "print(parse_bool(a));",
        "print(a[..len(a) - 1]);",
        "let m = [\"k\": 1]; print(m[a]);",
        "print(load_bytes(a));",
        "print(load_idx(a));",
    ] {
        let src = format!("fn main(args: list[str]) {{\n    let a = args[0];\n    {body}\n}}\n");
        folder.write("app.efe", src);
        for c in CHARS {
            // The character is the last one, so that a slice can cut it.
            let out = folder.efe(&["run", "app.efe", "--", &format!("x{c}")]);
            let said = stderr(&out);
            // U+001B and the others of one byte can't be cut.
            if out.status.code() == Some(0) && body.contains("..") && c.len_utf8() == 1 {
                continue;
            }
            assert_eq!(out.status.code(), Some(3), "{body}: {said}");
            // A literal has a short form for this one.
            if c == '\r' && said.contains("\\r") && !said.contains('\r') {
                continue;
            }
            bad.extend(wrong(&said, c));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Files that are there and damaged, under a name with the character. Windows has no names with a control
/// character below U+0020.
#[test]
fn names_of_damaged_files() {
    let folder = Folder::new("damaged");
    for c in CHARS.into_iter().filter(|c| cfg!(unix) || *c >= ' ') {
        let name = format!("a{c}b");
        folder.write(
            "app.efe",
            "fn main(args: list[str]) { print(load_idx(args[0])); }\n",
        );
        for bytes in [
            &b""[..],
            b"\0\0\x08\x01\0\0\0\x05a",
            b"not an idx file at all",
            b"\0\0\x08\x01\0\0\0\x01abc",
        ] {
            folder.write(&name, bytes);
            let out = folder.efe(&["run", "app.efe", "--", &name]);
            assert_eq!(out.status.code(), Some(3));
            assert_eq!(wrong(&stderr(&out), c), None);
        }
    }
}

/// A line end inside an expression isn't hostile. A hint that quotes such an expression has to stay readable,
/// and without a visible form of something that nobody has hidden.
#[test]
fn an_expression_over_several_lines_in_a_hint() {
    let folder = Folder::new("lines");
    for end in ["\n", "\r\n"] {
        let mut bad = Vec::new();
        for src in [
            "fn main() {\n    let mut a = [\"x\"];\n    push(a,\n\t\"y\");\n}\n",
            "fn main() {\n    let a = [\n        \"x\",\n    ] + [\"b\"];\n}\n",
            "fn main() {\n    let a = ones(2,\n        3);\n    let b = a @ ones(4,\n        3);\n}\n",
            "fn main() {\n    let a = 1 + (true &&\n        false);\n}\n",
        ] {
            folder.write("app.efe", src.replace('\n', end));
            let out = folder.efe(&["check", "app.efe"]);
            assert_eq!(out.status.code(), Some(1), "{src}: {}", stderr(&out));
            if stderr(&out).contains("\\u{") {
                bad.push(stderr(&out));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

/// Every way to the error about a whole number that `/` has made and that becomes a float without a type.
#[test]
fn each_way_to_a_division_that_becomes_a_float() {
    let folder = Folder::new("division");
    let mut bad = Vec::new();
    for body in [
        "print(q + 0.5);",
        "print(0.5 + q);",
        "print(q * 1.5);",
        "print(1.5 - q);",
        "print(q / 1.5);",
        "print(1.5 / q);",
        "print(q % 1.5);",
        "print(q ** 0.5);",
        "print(0.5 ** q);",
        "print(q > 1.5);",
        "print(1.5 > q);",
        "print(q == 1.5);",
        "print(-q + 0.5);",
        "print(u([7, 9]) / 2 + 0.5);",
        "print(u([0.5, 1.5]) + q);",
    ] {
        let src =
            format!("fn u(x) -> _ {{ x }}\nfn main() {{\n    let q = u(7) / 2;\n    {body}\n}}\n");
        folder.write("app.efe", src);
        let out = folder.efe(&["run", "app.efe"]);
        let said = stderr(&out);
        let first = "runtime error: an integer computed with `/` can't become a float: integer division rounds toward zero\n";
        let last = "= help: write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `f64(…)`\n";
        if out.status.code() != Some(3) || !said.starts_with(first) || !said.ends_with(last) {
            bad.push(format!(
                "{body} {:?} {said}{}",
                out.status.code(),
                String::from_utf8_lossy(&out.stdout)
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

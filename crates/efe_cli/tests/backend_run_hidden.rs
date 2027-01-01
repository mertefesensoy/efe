//! Native programs show control characters, and the invisible ones that change the direction of text, as `\u{…}` in
//! their errors, and say exactly what `efe run` says. `hidden.rs` has the same for the command itself.
#![cfg(windows)]

mod backend_common;

use std::process::{Command, Output};

use backend_common::native::{agrees, build, folder, output, same, show};
use backend_common::{compile, program};

/// Every hidden character that a line can have, by the ranges as they stand in the decision.
fn hidden() -> String {
    let ranges = [
        ('\0', '\u{8}'),
        ('\u{b}', '\u{c}'),
        ('\u{e}', '\u{1f}'),
        ('\u{7f}', '\u{9f}'),
        ('\u{61c}', '\u{61c}'),
        ('\u{200e}', '\u{200f}'),
        ('\u{202a}', '\u{202e}'),
        ('\u{2066}', '\u{2069}'),
    ];
    ranges.into_iter().flat_map(|(a, b)| a..=b).collect()
}

/// The characters just outside of each range, and some more that stay as they are.
const BESIDE: &str =
    " ~\u{a0}\u{61b}\u{61d}\u{200d}\u{2010}\u{2029}\u{202f}\u{2065}\u{206a}\u{200b}\u{feff}éß€🦀";

/// How a source line shows the text. A tab stays.
fn visible(text: &str) -> String {
    let hidden = hidden();
    text.chars()
        .map(|c| match hidden.contains(c) {
            true => format!("\\u{{{:x}}}", u32::from(c)),
            false => c.to_string(),
        })
        .collect()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("UTF-8")
}

/// Runs a program whose second line is `before`, `marked` and `after`, and stops at a division by 0 there, with
/// `marked` as its place. Natively and in the interpreter the report has to be the same, and the one that
/// stands here.
#[track_caller]
fn shows(test: &str, before: &str, marked: &str, after: &str) -> Output {
    let src = format!(
        "fn f(a: i64, b: i64) -> i64 {{\n{before}{marked}{after}\n}}\nfn main() {{ f(1, 0); }}\n"
    );
    let out = agrees(test, &program(&src));
    assert_eq!(out.status.code(), Some(3), "{}", show(&out));
    let under: String = before
        .chars()
        .map(|c| match c {
            '\t' => "\t".to_owned(),
            _ => " ".repeat(visible(&c.to_string()).chars().count()),
        })
        .collect();
    let want = format!(
        "runtime error: integer division by zero: 1 / 0\n --> main.efe:2:{}\n  |\n2 | {}\n  | {under}{}\n  = note: called from main.efe:4:13\n",
        before.chars().count() + 1,
        visible(&format!("{before}{marked}{after}")),
        "^".repeat(visible(marked).chars().count()),
    );
    let said = stderr(&out);
    for (n, (got, want)) in said.lines().zip(want.lines()).enumerate() {
        assert!(got == want, "{test}, line {}: {got:?}\n{want:?}", n + 1);
    }
    assert_eq!(said.len(), want.len());
    out
}

/// All of them before the carets, under them and behind them. The program prints them too, and there they stay.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_characters_of_every_range() {
    let all = hidden() + BESIDE;
    let out = shows(
        "hidden_characters_of_every_range",
        &format!("\tprint(\"{all}\"); "),
        &format!("a / {{ print(\"{all}\"); b }}"),
        &format!(" // {all}"),
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{all}\n{all}\n")
    );
}

/// A hidden character at the end of the line, tabs beside some, and the letters `\u{1b}` in the source itself.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_characters_at_the_end_and_beside_tabs() {
    for (n, last) in ["\u{1b}", "\u{9f}", "\u{61c}", "\u{2069}"]
        .iter()
        .enumerate()
    {
        shows(
            &format!("hidden_characters_at_the_end_and_beside_tabs{n}"),
            &format!("\t\tprint(\"\t{last}\t\\u{{1b}}{last}\"); "),
            &format!("a\t/ {{ print(\"{last}\t\"); b }}"),
            &format!("\t//{last}"),
        );
    }
}

/// Lines that are longer than the buffer of 65,536 bytes, so that it goes out in the middle of them: in the
/// line itself, in the space before the carets, and in the carets.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_characters_in_a_line_longer_than_the_buffer() {
    let many = "\u{202e}".repeat(9_000);
    let mixed = "é\u{1b}€x".repeat(9_000);
    shows(
        "hidden_characters_in_a_line_longer_than_the_buffer",
        &format!("print(\"{many}x{mixed}\"); "),
        &format!("a / {{ print(\"{many}\"); b }}"),
        &format!(" // {mixed}{many}"),
    );
}

/// What a line of the table could only hold by a fault: a hidden character alone, and letters that are cut.
/// The report goes to its end, and reads nothing behind the line.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_characters_alone_and_cut() {
    const TEST: &str = "hidden_characters_alone_and_cut";
    for (n, (last, bytes, want)) in [
        ("\u{202e}", 3, "\\u{202e}"),
        ("\u{1b}", 1, "\\u{1b}"),
        ("\u{202e}", 2, "\\u{80}"),
        ("\u{202e}", 1, "\\u{2}"),
        ("é", 1, "\\u{3}"),
        ("🦀", 1, "\\u{0}"),
        ("é", 0, ""),
    ]
    .into_iter()
    .enumerate()
    {
        let start = "    1 / a // ";
        let src = format!("fn f(a: i64) -> i64 {{\n{start}{last}\n}}\nfn main() {{ f(0); }}\n");
        let got = compile(&[program(&src)]).remove(0);
        let change = |text: &str| {
            // The line's entry, and then its place, which is to start at the line's first letter.
            let table = text.find("\nlines.0:\n").expect("the table") + 10;
            let mut entries = text[table..].lines().enumerate();
            let entry = entries.find(|e| e.1.ends_with(", 2, 0")).expect("line 2");
            let numbers = entry.1.trim().strip_prefix(".long ").expect("numbers");
            let mut numbers = numbers.split(", ").map(|n| n.parse().expect("a number"));
            let (offset, size): (usize, usize) = (numbers.next().unwrap(), numbers.next().unwrap());
            assert_eq!(size, start.len() + last.len());
            let place = format!("\n  .long {}, 5, 5\n", entry.0);
            let line = format!("\n{}\n", entry.1);
            assert_eq!(text.matches(&place).count(), 1, "{place}");
            assert_eq!(text.matches(&line).count(), 1, "{line}");
            text.replace(&place, &format!("\n  .long {}, 1, 1\n", entry.0))
                .replace(
                    &line,
                    &format!("\n  .long {}, {bytes}, 2, 0\n", offset + start.len()),
                )
        };
        let exe = build(&folder(&format!("{TEST}{n}")), &got, &change);
        let out = output(&mut Command::new(exe));
        let carets = "^".repeat(want.len().max(1));
        assert_eq!(
            show(&out),
            format!(
                "status Some(3)\nruntime error: integer division by zero: 1 / 0\n --> main.efe:2:1\n  |\n2 | {want}\n  | {carets}\n  = note: called from main.efe:4:13\n"
            ),
            "{bytes} bytes of {last:?}"
        );
    }
}

/// The names of a folder and of a file, in the place of the error and in those of the calls, through `efe build`.
/// Windows has no names with a character below U+0020.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_characters_in_paths() {
    let folder = folder("hidden_characters_in_paths");
    let inside = folder.join("a\u{202e}b\u{9b}");
    std::fs::create_dir_all(&inside).expect("make a folder");
    let app = "import part;\nfn main() { part.f(0); }\n";
    std::fs::write(inside.join("app\u{2066}\u{7f}.efe"), app).expect("write a file");
    let part = "pub fn f(a: i64) -> i64 { 1 / a }\n";
    std::fs::write(inside.join("part.efe"), part).expect("write a file");
    let efe = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_efe"));
        output(command.current_dir(&folder).args(args))
    };
    let path = "a\u{202e}b\u{9b}/app\u{2066}\u{7f}.efe";
    let built = efe(&["build", path, "-o", "main.exe"]);
    assert_eq!(built.status.code(), Some(0), "{}", show(&built));
    let native = output(&mut Command::new(folder.join("main.exe")));
    same(&native, &efe(&["run", path]), "the paths");
    assert_eq!(
        stderr(&native),
        "runtime error: integer division by zero: 1 / 0\n --> a\\u{202e}b\\u{9b}\\part.efe:1:27\n  |\n1 | pub fn f(a: i64) -> i64 { 1 / a }\n  |                           ^^^^^\n  = note: called from a\\u{202e}b\\u{9b}/app\\u{2066}\\u{7f}.efe:2:13\n"
    );
}

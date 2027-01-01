//! More lines with hidden characters in the errors of native programs, against `efe run`: files with other line
//! ends and with the mark of a byte order, places over several lines, and a buffer that ends at each byte of a
//! visible form. `backend_run_hidden.rs` has the plain ones.
#![cfg(windows)]

mod backend_common;

use backend_common::native::{Cases, agrees, show};
use backend_common::program;
use std::process::Output;

const CHARS: [char; 7] = [
    '\u{1b}', '\u{85}', '\u{9b}', '\u{7f}', '\u{61c}', '\u{202e}', '\u{2066}',
];

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("UTF-8")
}

/// Hidden characters, and a CR, that reached stderr as they are.
#[track_caller]
fn clean(out: &Output) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(3), "{}", show(out));
    let raw = said.chars().find(|c| CHARS.contains(c) || *c == '\r');
    assert_eq!(raw, None, "{said:?}");
}

/// Line ends of each kind, the mark at the start of the file, and a place that goes over several lines: the
/// carets end with its first line.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_places_over_several_lines() {
    let all: String = CHARS.iter().collect();
    for (n, end) in ["\n", "\r\n", "\r"].iter().enumerate() {
        for (k, mark) in ["", "\u{feff}"].iter().enumerate() {
            let src = format!(
                "{mark}fn f(a: i64) -> i64 {{ let s = \"{all}\"; 7 / {{ print(\"{all}\"); //\t{all}\n\t a\n}} }} // {all}\nfn main() {{ print(\"{all}\"); f(0); }}\n"
            );
            let out = agrees(
                &format!("hidden_places_over_several_lines{n}{k}"),
                &program(&src.replace('\n', end)),
            );
            clean(&out);
            let said = stderr(&out);
            assert!(said.contains(" --> main.efe:1:"), "{said}");
            assert!(said.contains("//\t\\u{1b}"), "{said}");
            assert!(said.contains("= note: called from main.efe:4:"), "{said}");
        }
    }
}

/// The buffer of 65,536 bytes ends inside the visible form of a character, at each of its bytes, and inside a
/// letter of several bytes that stays.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_places_at_the_end_of_the_buffer() {
    let source = |which: &str| {
        let mut src = which.to_owned();
        let mut main = String::new();
        for k in 0..12 {
            // In front of the line stand the message, the place and two gutters, which is about 70 bytes.
            let long = "-".repeat(65_440 + k * 8);
            let marks = "\u{202e}é\u{9}€\u{1b}🦀\u{85}".repeat(6);
            src += &format!("fn f{k}(a: i64) -> i64 {{ 1 / a }} // {long}{marks}\n");
            main += &format!("    if which() == {} {{ f{k}(0); }}\n", k + 1);
        }
        program(&format!("{src}fn main() {{\n{main}}}\n"))
    };
    let cases = Cases::new("hidden_places_at_the_end_of_the_buffer", &source);
    for case in 1..=12 {
        let out = cases.agree(case);
        clean(&out);
        assert!(out.stderr.len() > 65_536);
    }
}

/// Each way to a whole number made by `/` that becomes a float without a type, as far as the backend has it.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn hidden_places_each_way_to_a_division() {
    let ways = [
        "q + 0.5", "0.5 + q", "q * 1.5", "1.5 - q", "q / 1.5", "1.5 / q", "q > 1.5", "1.5 > q",
        "q == 1.5", "1.5 != q", "-q + 0.5",
    ];
    let source = |which: &str| {
        let mut src =
            format!("{which}let q = if which() < 100 {{ 7 / 2 }} else {{ 2 }};\nfn main() {{\n");
        for (k, way) in ways.iter().enumerate() {
            src += &format!("    if which() == {} {{ print({way}); }}\n", k + 1);
        }
        program(&(src + "}\n"))
    };
    let cases = Cases::new("hidden_places_each_way_to_a_division", &source);
    for (k, way) in ways.iter().enumerate() {
        let said = stderr(&cases.agree(k + 1));
        assert!(
            said.starts_with("runtime error: an integer computed with `/` can't become a float: integer division rounds toward zero\n"),
            "{way}: {said}"
        );
        assert!(
            said.ends_with("= help: write the division with floats, as in `7.0 / 2.0`, or convert it explicitly with `f64(…)`\n"),
            "{way}: {said}"
        );
    }
}

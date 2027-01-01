//! Many lines that print something, natively and in the interpreter, for functions of the runtime that no op of
//! the IR reaches yet. The native line calls them in a way of its own, so the two aren't the same.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::native::{folder, interpreter, output, show, write};
use super::{Program, program};

/// Runs lines natively and in the interpreter: what stands for a line in each, and how to name it. Lines that
/// fit one program of the backend go together.
#[track_caller]
pub fn same_lines(
    test: &str,
    lines: &[(String, String)],
    compiled: &dyn Fn(&[Program]) -> Vec<String>,
    build: &dyn Fn(&Path, &str) -> PathBuf,
) {
    let mut programs = Vec::new();
    for part in lines.chunks(400) {
        for native in [true, false] {
            let mut source = String::from("fn main() {\n");
            for line in part {
                writeln!(source, "    {}", if native { &line.0 } else { &line.1 }).unwrap();
            }
            programs.push(program(&format!("{source}}}\n")));
        }
    }
    let (native, want): (Vec<_>, Vec<_>) = programs
        .into_iter()
        .enumerate()
        .partition(|(n, _)| n % 2 == 0);
    let native: Vec<Program> = native.into_iter().map(|p| p.1).collect();
    for ((n, got), (_, want)) in compiled(&native).iter().enumerate().zip(&want) {
        let folder = folder(&format!("{test}{n}"));
        write(&folder, want);
        let want = output(&mut interpreter(&folder, want));
        assert_eq!(want.status.code(), Some(0), "{}", show(&want));
        let ran = output(&mut Command::new(build(&folder, got)));
        let texts = [&want, &ran].map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let [want, got] = &texts;
        for (k, (got, want)) in got.lines().zip(want.lines()).enumerate() {
            assert_eq!(got, want, "{test}: {}", lines[n * 400 + k].1);
        }
        assert_eq!(got.lines().count(), want.lines().count(), "{}", show(&ran));
        assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
        assert!(ran.stderr.is_empty(), "{}", show(&ran));
    }
}

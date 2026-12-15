//! Parses a `.efe` file and prints its syntax tree and diagnostics.
//!
//! ```text
//! cargo run --example parse_dump -- examples/tiny_transformer.efe
//! ```
//!
//! Output: the tree as an S-expression (see `efe_parser::to_sexpr`), a blank
//! line, a count, then every diagnostic rendered with a caret line under it.
//!
//! Exit status: 0 if the file parsed cleanly, 1 if it had lexing or parse
//! errors, 2 if it could not be read or is not UTF-8.

use std::path::PathBuf;
use std::process::ExitCode;

use efe_parser::{parse, render_diagnostic, to_sexpr};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(arg), None) = (args.next(), args.next()) else {
        eprintln!("usage: parse_dump <file.efe>");
        return ExitCode::from(2);
    };
    let path = PathBuf::from(arg);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("error: cannot read {}: {err}", path.display());
            return ExitCode::from(2);
        }
    };
    // The lexer and parser work on `&str`, so invalid UTF-8 is rejected here.
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            let offset = err.utf8_error().valid_up_to();
            eprintln!(
                "error: {} is not valid UTF-8 (bad byte at offset {offset})",
                path.display()
            );
            return ExitCode::from(2);
        }
    };

    let src: &str = &text;
    let out = parse(src);
    println!("{}", to_sexpr(&out.file));
    println!();
    println!("{} diagnostics", out.diagnostics.len());
    for diagnostic in &out.diagnostics {
        println!();
        print!("{}", render_diagnostic(src, diagnostic));
    }

    if out.diagnostics.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

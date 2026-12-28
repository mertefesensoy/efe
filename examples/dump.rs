//! Prints the tokens and errors of a `.efe` file.
//!
//! ```text
//! cargo run --example dump -- crates/efe_lexer/tests/fixtures/attention.efe
//! ```
//!
//! Output: one token per line (`line:col`, kind, lexeme, newline flag), then a
//! count, then every error rendered with a caret line under it.
//!
//! Exit status: 0 if the file lexed cleanly, 1 if it had lexing errors, 2 if it
//! could not be read or is not UTF-8.

use std::path::PathBuf;
use std::process::ExitCode;

use efe_lexer::{TokenKind, lex, render_error};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(arg), None) = (args.next(), args.next()) else {
        eprintln!("usage: dump <file.efe>");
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
    // The lexer works on `&str`, so invalid UTF-8 is rejected here, at the boundary.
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

    // Spans index `str`, not `String`, so lex and slice through a `&str`.
    let src: &str = &text;
    let out = lex(src);
    println!("{:<9} {:<14} {:<32} NL", "LINE:COL", "KIND", "LEXEME");
    for tok in &out.tokens {
        let position = format!("{}:{}", tok.line, tok.col);
        let kind = match tok.kind {
            TokenKind::Int {
                suffix: Some(dtype),
                ..
            }
            | TokenKind::Float {
                suffix: Some(dtype),
                ..
            } => {
                format!("{}({dtype})", tok.kind.name())
            }
            other => other.name().to_owned(),
        };
        let lexeme = format!("{:?}", &src[tok.span]);
        let newline = if tok.preceded_by_newline { "nl" } else { "-" };
        println!("{position:<9} {kind:<14} {lexeme:<32} {newline}");
    }

    println!();
    println!("{} tokens, {} errors", out.tokens.len(), out.errors.len());
    for err in &out.errors {
        println!();
        print!("{}", render_error(src, err));
    }

    if out.errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

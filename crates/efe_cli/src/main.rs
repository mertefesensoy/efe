//! `efe`: the command-line tool of the toolchain for the language.
//!
//! ```text
//! efe check <file.efe>...   lex, parse, resolve and type-check each file; print every diagnostic
//! efe ir <file.efe>         check a file, then print its intermediate representation
//! efe --help                print usage
//! efe --version             print the version
//! ```
//!
//! `efe check` is where each stage of the toolchain plugs in. `efe ir` runs
//! the same checks, then lowers the file to the IR (`efe_ir`) and prints its
//! text form on stdout.
//!
//! - **Today** it runs the lexer, the parser, name resolution and the type and
//!   shape checker. Each stage runs only when the ones before it were clean: a
//!   declaration lost to a syntax error would otherwise make all its uses look
//!   undefined, and an undefined name would cascade into type errors.
//! - **Later stages** add their diagnostics to the same report.
//!
//! # Output
//!
//! Diagnostics go to stderr in the lexer's caret format, with the file's path in
//! the `-->` line, as rustc prints them. Each file then gets one summary line:
//! `path: ok`, or `path: N errors`.
//!
//! # Exit status
//!
//! - 0 if every file is clean;
//! - 1 if any file has errors: lexing, parsing, names, or types and shapes
//!   (for `efe ir`, also a module that fails the IR verifier, which is a bug
//!   in the toolchain);
//! - 2 for a usage error, or a file that cannot be read or is not UTF-8. This
//!   wins over 1.
//!
//! # Stack
//!
//! Each file is checked on a thread with an 8 MiB stack. The parser's recursion
//! is bounded (256 nesting levels), but at that limit an unoptimized build needs
//! close to 1 MiB of stack, which is all a Windows main thread has; resolving
//! and type-checking stay within that. The 8 MiB thread gives the
//! tool ample margin in every build; the libraries themselves spawn no threads.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

/// Stack size of the thread that checks each file.
const CHECK_STACK: usize = 8 * 1024 * 1024;

const USAGE: &str = "\
usage: efe check <file.efe>...
       efe ir <file.efe>
       efe --help
       efe --version

commands:
  check    lex, parse, resolve and type-check each file; print every diagnostic
  ir       check a file, then print its intermediate representation
";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(command) = args.next() else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    match command.to_str() {
        Some("check") => {
            let files: Vec<OsString> = args.collect();
            if files.is_empty() {
                eprintln!("error: `efe check` needs at least one file");
                eprint!("{USAGE}");
                return ExitCode::from(2);
            }
            check_files(&files)
        }
        Some("ir") => {
            let files: Vec<OsString> = args.collect();
            if files.len() != 1 {
                eprintln!("error: `efe ir` needs exactly one file");
                eprint!("{USAGE}");
                return ExitCode::from(2);
            }
            ir_file(&files[0])
        }
        Some("--help" | "-h" | "help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("efe {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("error: unknown command `{}`", command.to_string_lossy());
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Checks every file in order and returns the combined exit status.
fn check_files(files: &[OsString]) -> ExitCode {
    let mut status = 0u8;
    for file in files {
        let path = Path::new(file);
        let shown = path.display().to_string();
        let text = match read_source(path) {
            Ok(text) => text,
            Err(message) => {
                eprintln!("error: {message}");
                status = 2;
                continue;
            }
        };
        let checked = on_big_stack(|| check_source(&shown, &text));
        let (report, errors) = match checked {
            Ok(result) => result,
            Err(err) => {
                eprintln!("error: cannot start a thread to check {shown}: {err}");
                status = 2;
                continue;
            }
        };
        eprint!("{report}");
        if errors == 0 {
            eprintln!("{shown}: ok");
        } else {
            eprintln!(
                "{shown}: {errors} error{}",
                if errors == 1 { "" } else { "s" }
            );
            status = status.max(1);
        }
    }
    ExitCode::from(status)
}

/// Checks one file and prints its IR on stdout; diagnostics go to stderr as
/// for `efe check`.
fn ir_file(file: &OsString) -> ExitCode {
    let path = Path::new(file);
    let shown = path.display().to_string();
    let text = match read_source(path) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    let result = on_big_stack(|| ir_source(&shown, &text));
    match result {
        Ok(Ok(ir)) => {
            print!("{ir}");
            ExitCode::SUCCESS
        }
        Ok(Err(report)) => {
            eprint!("{report}");
            ExitCode::from(1)
        }
        Err(err) => {
            eprintln!("error: cannot start a thread to check {shown}: {err}");
            ExitCode::from(2)
        }
    }
}

/// The IR text of `src`, or the report to print instead: every diagnostic
/// and the summary line, or the verifier's findings.
fn ir_source(path: &str, src: &str) -> Result<String, String> {
    let (report, errors) = check_source(path, src);
    if errors > 0 {
        let s = if errors == 1 { "" } else { "s" };
        return Err(format!("{report}{path}: {errors} error{s}\n"));
    }
    let Some(module) = efe_ir::lower_source(src) else {
        return Err(format!(
            "error: internal: {path} checked clean but didn't lower\n"
        ));
    };
    let broken = efe_ir::verify(&module);
    if !broken.is_empty() {
        let mut out = format!("error: internal: the IR of {path} breaks the verifier's rules\n");
        for b in &broken {
            out.push_str(&format!("  {b}\n"));
        }
        return Err(out);
    }
    Ok(efe_ir::print(&module, src))
}

/// Reads a file as UTF-8 text. The lexer works on `&str`, so invalid UTF-8 is
/// rejected here, at the boundary, with the offset of the first bad byte.
fn read_source(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    String::from_utf8(bytes).map_err(|err| {
        let offset = err.utf8_error().valid_up_to();
        format!(
            "{} is not valid UTF-8 (bad byte at offset {offset})",
            path.display()
        )
    })
}

/// Runs every stage on `src` and returns every diagnostic rendered (each
/// followed by a blank line), in source order, and how many there were.
///
/// Each stage after the parser runs only if everything before it was clean, and
/// adds its diagnostics to `found`. A new stage plugs in here.
fn check_source(path: &str, src: &str) -> (String, usize) {
    // (start offset, rendered) for every diagnostic, sorted at the end.
    let mut found: Vec<(usize, String)> = Vec::new();

    let parsed = efe_parser::parse(src);
    for diagnostic in &parsed.diagnostics {
        let rendered = efe_parser::render_diagnostic(src, diagnostic);
        found.push((diagnostic.span().start, rendered));
    }

    if found.is_empty() {
        let resolved = efe_resolve::resolve(src, &parsed.file);
        for err in &resolved.diagnostics {
            found.push((err.span.start, efe_resolve::render_resolve_error(src, err)));
        }
        // Type and shape checking runs only on a file that also resolved
        // cleanly: an undefined name would otherwise cascade into type errors.
        if found.is_empty() {
            let checked = efe_check::check(src, &parsed.file, &resolved);
            for err in &checked.diagnostics {
                found.push((err.span.start, efe_check::render_check_error(src, err)));
            }
        }
    }

    // A stable sort keeps each stage's own order at equal positions.
    found.sort_by_key(|(start, _)| *start);
    let mut report = String::new();
    for (_, rendered) in &found {
        report.push_str(&with_path(rendered, path));
        report.push('\n');
    }
    (report, found.len())
}

/// Puts `path` into a rendered diagnostic's `-->` line: ` --> 2:14` becomes
/// ` --> file.efe:2:14`. Only that line is touched (the line after the message,
/// made of the gutter, `-->` and the position), so a message that happens to
/// contain `-->` is left alone.
fn with_path(rendered: &str, path: &str) -> String {
    let mut out = String::with_capacity(rendered.len() + path.len() + 1);
    let mut lines = rendered.split_inclusive('\n');
    if let Some(message) = lines.next() {
        out.push_str(message);
    }
    if let Some(location) = lines.next() {
        match location.split_once("--> ") {
            Some((gutter, position)) if gutter.trim().is_empty() => {
                out.push_str(gutter);
                out.push_str("--> ");
                out.push_str(path);
                out.push(':');
                out.push_str(position);
            }
            _ => out.push_str(location),
        }
    }
    for line in lines {
        out.push_str(line);
    }
    out
}

/// Runs `f` on a new thread with a [`CHECK_STACK`]-byte stack and returns its
/// result. A panic in `f` is passed on to the caller unchanged.
fn on_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("efe-check".to_owned())
            .stack_size(CHECK_STACK)
            .spawn_scoped(scope, f)?;
        match handle.join() {
            Ok(value) => Ok(value),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_path_puts_the_path_in_the_location_line() {
        let rendered =
            "error: expected `;`\n --> 2:14\n  |\n2 |     let a = 1\n  |              ^\n";
        assert_eq!(
            with_path(rendered, "dir/bad.efe"),
            "error: expected `;`\n --> dir/bad.efe:2:14\n  |\n2 |     let a = 1\n  |              ^\n"
        );
        // A wider gutter (line 120) is kept as it is.
        let wide = "error: x\n   --> 120:1\n    |\n";
        assert_eq!(
            with_path(wide, "a.efe"),
            "error: x\n   --> a.efe:120:1\n    |\n"
        );
    }

    #[test]
    fn with_path_leaves_the_message_alone() {
        let rendered = "error: found `-->` here\n --> 1:1\n";
        assert_eq!(
            with_path(rendered, "a.efe"),
            "error: found `-->` here\n --> a.efe:1:1\n"
        );
    }

    #[test]
    fn check_source_counts_and_renders_every_diagnostic() {
        let (report, errors) = check_source("t.efe", "let a = 1\nlet b = $;\n");
        assert_eq!(errors, 2);
        assert!(report.contains(" --> t.efe:1:10\n"), "{report}");
        assert!(report.contains(" --> t.efe:2:9\n"), "{report}");
        let (report, errors) = check_source("t.efe", "let a = 1;\n");
        assert_eq!((report.as_str(), errors), ("", 0));
    }

    #[test]
    fn on_big_stack_returns_the_result() {
        assert_eq!(on_big_stack(|| 6 * 7).unwrap(), 42);
    }
}

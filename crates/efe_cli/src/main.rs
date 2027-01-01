//! `efe`: the command-line tool of the toolchain for Efe.
//!
//! ```text
//! efe check <file.efe>...   lex, parse, resolve and type-check each file; print every diagnostic
//! efe ir <file.efe> [-o <out.ir>]
//!                           check a file, then print its intermediate representation,
//!                           or write its exact bytes to <out.ir>
//! efe run <file.efe> [--seed N] [-- <args>...]
//!                           check a file, then run its `fn main()`
//! efe build <file.efe> [-o <out.exe>] [--keep]
//!                           check a file, then make a Windows program of it (experimental)
//! efe --help                print usage
//! efe --version             print the version
//! ```
//!
//! `efe check` is where each stage of the toolchain plugs in. `efe ir` runs
//! the same checks, then lowers the file to the IR (`efe_ir`) and prints its
//! text form on stdout. `efe run` lowers it too, then interprets `main`
//! (`efe_interp`); what the program prints goes to stdout. `efe build` gives the
//! IR to the native compiler, which is written in Efe (`native`, `toolchain`).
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
//! Whatever comes from outside, such as a path or an argument, goes through
//! [`visible`] on its way to stderr, so a terminal gets no control character
//! from it. A path is changed only there: the real one opens the file.
//!
//! # Exit status
//!
//! - 0 if every file is clean;
//! - 1 if any file has errors: lexing, parsing, names, or types and shapes
//!   (for `efe ir`, also a module that fails the IR verifier, which is a bug
//!   in the toolchain);
//! - 2 for a usage error, or a file that cannot be read or is not UTF-8. This
//!   wins over 1.
//! - for `efe run`, 3 for a runtime error (decision 65) and 4 when the
//!   entry returns `Err(e)` (decision 218). A missing or invalid entry is 1.
//!
//! # Standard output
//!
//! Everything a command prints on stdout (usage, the version, the IR, a
//! program's `print`s) goes through one writer (decision 82). When the
//! reader goes away (`efe ir big.efe | head -1`), the command stops quietly
//! with status 0, as a Unix filter does, instead of panicking.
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
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use efe_lexer::visible;

mod modules;
mod native;
mod toolchain;

/// Stack size of the thread that checks each file (`efe check`, `efe ir`).
const CHECK_STACK: usize = 8 * 1024 * 1024;

/// Stack size of the thread that checks, lowers and runs a file (`efe run`):
/// the interpreter's own requirement, which its counted depth limits fit
/// with a wide margin (C21).
const RUN_STACK: usize = efe_interp::STACK_SIZE;

const USAGE: &str = "\
usage: efe check <file.efe>...
       efe ir <file.efe> [-o <out.ir>]
       efe run <file.efe> [--seed N] [-- <args>...]
       efe build <file.efe> [-o <out.exe>] [--keep]
       efe --help
       efe --version

commands:
  check    lex, parse, resolve and type-check each file; print every diagnostic
  ir       check a file, then print its intermediate representation;
           -o writes its exact bytes to a file, the input an IR reader accepts
  run      check a file, then run its `fn main()`; --seed N seeds `normal` and `uniform`
  build    check a file, then make a Windows program of it, on any system;
           experimental: it covers only a small part of Efe so far.
           Without -o, app.efe gives app.exe in the current folder.
           --keep also writes the IR and the assembly text, as app.ir and app.s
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
        Some("ir") => match ir_args(args) {
            Ok((file, out)) => ir_file(&file, out.as_deref()),
            Err(message) => {
                eprintln!("error: {message}");
                eprint!("{USAGE}");
                ExitCode::from(2)
            }
        },
        Some("run") => run_file(args.collect()),
        Some("build") => native::build(args),
        Some("--help" | "-h" | "help") => write_stdout(USAGE),
        Some("--version" | "-V") => write_stdout(&format!("efe {}\n", env!("CARGO_PKG_VERSION"))),
        _ => {
            eprintln!(
                "error: unknown command `{}`",
                visible(&command.to_string_lossy())
            );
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
        let shown = shown(path);
        let text = match read_source(path) {
            Ok(text) => text,
            Err(message) => {
                eprintln!("error: {message}");
                status = 2;
                continue;
            }
        };
        let checked = on_big_stack(CHECK_STACK, || {
            let parsed = efe_parser::parse(&text);
            match modules::load(path, &text, &parsed) {
                Ok(Some(sources)) => modules::compile(&sources, false).err().unwrap_or_default(),
                Ok(None) => check_source(&shown, &text, &parsed),
                Err(report) => report,
            }
        });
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

/// The arguments of `efe ir`: exactly one file and at most one `-o <out>`,
/// in either order.
fn ir_args(args: impl Iterator<Item = OsString>) -> Result<(OsString, Option<OsString>), String> {
    let mut args = args;
    let mut files = Vec::new();
    let mut out = None;
    while let Some(arg) = args.next() {
        if arg == "-o" {
            let Some(path) = args.next() else {
                return Err("`-o` needs a file to write".to_owned());
            };
            if out.replace(path).is_some() {
                return Err("`efe ir` takes `-o` once".to_owned());
            }
        } else {
            files.push(arg);
        }
    }
    match <[OsString; 1]>::try_from(files) {
        Ok([file]) => Ok((file, out)),
        Err(_) => Err("`efe ir` needs exactly one file".to_owned()),
    }
}

/// Checks one file and prints its IR on stdout, or with `-o` writes exactly
/// its bytes to `out` (decisions 234 and 237): the canonical text an IR
/// reader accepts, whatever the shell would do to stdout. Diagnostics go to
/// stderr as for `efe check`, and a failed check writes nothing. A source file of
/// the program is never written over.
fn ir_file(file: &OsString, out: Option<&std::ffi::OsStr>) -> ExitCode {
    let path = Path::new(file);
    let shown = shown(path);
    let text = match read_source(path) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    let result = on_big_stack(CHECK_STACK, || ir_source(path, &shown, &text));
    match result {
        Ok(Ok((ir, sources))) => match out.map(Path::new) {
            None => write_stdout(&ir),
            Some(out) => {
                let write = || {
                    efe_interp::write_file(out, ir.as_bytes())
                        .map_err(|e| format!("cannot write {}: {e}", crate::shown(out)))
                };
                let refused = source_at(out, path, sources.as_ref(), "ir");
                match refused.map_or_else(write, Err) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(message) => {
                        eprintln!("error: {message}");
                        ExitCode::from(2)
                    }
                }
            }
        },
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

/// The IR text of `src` with the program's files, if there is more than one, or
/// the report to print instead: every diagnostic and the summary line, or the
/// verifier's findings.
fn ir_source(
    entry: &Path,
    path: &str,
    src: &str,
) -> Result<(String, Option<efe_resolve::Sources>), String> {
    let (module, sources) = compile_path(entry, path, src)?;
    let broken = efe_ir::verify(&module);
    if !broken.is_empty() {
        let mut out = format!("error: internal: the IR of {path} breaks the verifier's rules\n");
        for b in &broken {
            out.push_str(&format!("  {}\n", visible(&b.to_string())));
        }
        return Err(out);
    }
    let ir = match &sources {
        Some(sources) => efe_ir::print_sources(&module, sources),
        None => efe_ir::print(&module, src),
    };
    Ok((ir, sources))
}

fn compile_path(
    entry: &Path,
    path: &str,
    src: &str,
) -> Result<(efe_ir::Module, Option<efe_resolve::Sources>), String> {
    let summary = |(report, errors)| {
        let s = if errors == 1 { "" } else { "s" };
        format!("{report}{path}: {errors} error{s}\n")
    };
    let parsed = efe_parser::parse(src);
    let sources = modules::load(entry, src, &parsed).map_err(summary)?;
    let lowered = if let Some(sources) = &sources {
        modules::compile(sources, true).map_err(summary)?
    } else {
        let result = check_source(path, src, &parsed);
        if result.1 > 0 {
            return Err(summary(result));
        }
        efe_ir::lower_source(src)
    };
    lowered
        .map(|module| (module, sources))
        .ok_or_else(|| format!("error: internal: {path} checked clean but didn't lower\n"))
}

// ----- Standard output (decision 82) -----

/// Standard output, as every command writes it: through here, so a closed
/// pipe is never a panic.
struct Stdout;

impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        io::stdout().lock().write(buf)
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        io::stdout().lock().write_all(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stdout().lock().flush()
    }
}

/// Writes `text` to stdout and gives the command's status: 0 when written,
/// and also 0 when the reader went away (a broken pipe, as with `| head`);
/// 2, with a message, when writing failed for another reason.
fn write_stdout(text: &str) -> ExitCode {
    let mut out = Stdout;
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => output_failed(&e),
    }
}

/// The status for a failed write to stdout: 0 for a broken pipe (the reader
/// is gone; stop quietly), 2 otherwise.
fn output_failed(e: &io::Error) -> ExitCode {
    if e.kind() == io::ErrorKind::BrokenPipe {
        ExitCode::SUCCESS
    } else {
        eprintln!("error: cannot write to stdout: {e}");
        ExitCode::from(2)
    }
}

// ----- `efe run` -----

/// Driver options in any order before `--`, followed by program arguments.
fn run_file(args: Vec<OsString>) -> ExitCode {
    let mut file: Option<OsString> = None;
    let mut seed = 0u64;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        if arg == "--seed" {
            let value = args.next();
            match value
                .as_ref()
                .and_then(|v| v.to_str())
                .and_then(|v| v.parse::<u64>().ok())
            {
                Some(n) => seed = n,
                None => {
                    eprintln!(
                        "error: `--seed` needs a whole number from 0 to {}",
                        u64::MAX
                    );
                    eprint!("{USAGE}");
                    return ExitCode::from(2);
                }
            }
        } else if file.is_none() {
            file = Some(arg);
        } else {
            eprintln!("error: `efe run` takes one file");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    let Some(file) = file else {
        eprintln!("error: `efe run` needs a file");
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let program_args: Vec<String> = match args.map(OsString::into_string).collect() {
        Ok(args) => args,
        Err(_) => {
            eprintln!("error: program arguments must be UTF-8");
            return ExitCode::from(2);
        }
    };
    let path = Path::new(&file);
    let shown = shown(path);
    let text = match read_source(path) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    match on_big_stack(RUN_STACK, || {
        run_source(path, &shown, &text, seed, &program_args)
    }) {
        Ok(status) => status,
        Err(err) => {
            eprintln!("error: cannot start a thread to run {shown}: {err}");
            ExitCode::from(2)
        }
    }
}

/// Checks, lowers and runs `src`; prints what fails on stderr and gives the
/// exit status (decision 65).
fn run_source(entry: &Path, path: &str, src: &str, seed: u64, args: &[String]) -> ExitCode {
    let (module, sources) = match compile_path(entry, path, src) {
        Ok(compiled) => compiled,
        Err(report) => {
            eprint!("{report}");
            return ExitCode::from(1);
        }
    };
    let broken = efe_ir::verify(&module);
    if let Some(b) = broken.first() {
        let b = b.to_string();
        let b = visible(&b);
        eprintln!("error: internal: the IR of {path} breaks the verifier's rules: {b}");
        return ExitCode::from(1);
    }
    let takes_args = match entry_args(&module, sources.as_ref(), path, src) {
        Ok(takes_args) => takes_args,
        Err(report) => {
            eprint!("{report}");
            return ExitCode::from(1);
        }
    };
    if !takes_args && !args.is_empty() {
        eprintln!("error: `main` takes no program arguments");
        return ExitCode::from(2);
    }
    let options = efe_interp::Options {
        seed,
        ..efe_interp::Options::default()
    };
    finish(interpret(
        path,
        src,
        sources.as_ref(),
        &module,
        args,
        &options,
        &mut Stdout,
    ))
}

/// Whether `main` takes the program's arguments, or the report to print if there is no `main`
/// that can be run.
fn entry_args(
    module: &efe_ir::Module,
    sources: Option<&efe_resolve::Sources>,
    path: &str,
    src: &str,
) -> Result<bool, String> {
    let Some(main) = module.main else {
        return Err(format!(
            "error: {path} has no `fn main()` to run\n  = help: add one: `fn main() {{ … }}`\n"
        ));
    };
    if let Some(takes_args) = module.main_accepts_args() {
        return Ok(takes_args);
    }
    let f = module.function(main);
    let (src, span) = sources
        .and_then(|sources| {
            sources
                .location(f.span)
                .map(|(id, span)| (sources.file_text(id), span))
        })
        .unwrap_or((src, f.span));
    let (line, col) = efe_resolve::LineIndex::new(src).position(span.start);
    let report = efe_lexer::render_report(
        src,
        span,
        line,
        col,
        "`main` must take no parameters or one `list[str]`, and return nothing or a `Result`",
        Some("write `fn main() { … }` or `fn main(args: list[str]) { … }`"),
    );
    Err(with_path(&report, path))
}

/// The exit status of a run, after printing a runtime error's report to
/// stderr (decision 65).
fn finish(ended: Result<(), Ended>) -> ExitCode {
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(Ended::Runtime(report)) => {
            eprint!("{report}");
            ExitCode::from(Ended::RUNTIME)
        }
        Err(Ended::MainError(error)) => {
            eprintln!("{error}");
            ExitCode::from(4)
        }
        Err(Ended::Output(e)) => output_failed(&e),
    }
}

/// How a run that didn't finish ended.
#[derive(Debug)]
enum Ended {
    /// A runtime error, rendered: exit [`Ended::RUNTIME`].
    Runtime(String),
    /// The payload of an explicit `Result.Err` from the entry.
    MainError(String),
    /// Stdout failed in a way other than a closed pipe.
    Output(io::Error),
}

impl Ended {
    /// The exit status of a runtime error (decision 65).
    const RUNTIME: u8 = 3;
}

/// Runs a checked, lowered module's `main` with `options`, printing to
/// `out`. A closed pipe counts as finishing (decision 82).
fn interpret(
    path: &str,
    src: &str,
    sources: Option<&efe_resolve::Sources>,
    module: &efe_ir::Module,
    args: &[String],
    options: &efe_interp::Options,
    out: &mut dyn Write,
) -> Result<(), Ended> {
    match efe_interp::run_with_args(module, args, out, options) {
        Ok(outcome) => outcome.error.map_or(Ok(()), |e| Err(Ended::MainError(e))),
        Err(efe_interp::Stop::OutputClosed) => Ok(()),
        Err(efe_interp::Stop::Error(e)) => Err(Ended::Runtime(match sources {
            Some(sources) => efe_interp::render_sources(sources, path, &e),
            None => efe_interp::render(src, path, &e),
        })),
        Err(efe_interp::Stop::Output(e)) => Err(Ended::Output(e)),
    }
}

/// A path as messages show it.
fn shown(path: &Path) -> String {
    visible(&path.display().to_string()).into_owned()
}

/// Why a command can't write `out`: it is one of the program's source files, also under another
/// name. `None` if it may. `entry` is the file that the command got.
fn source_at(
    out: &Path,
    entry: &Path,
    sources: Option<&efe_resolve::Sources>,
    command: &str,
) -> Option<String> {
    let modules = sources.into_iter().flat_map(efe_resolve::Sources::files);
    let modules = modules.filter_map(|file| Some(modules::path_of(entry, file.module.as_ref()?)));
    let source = std::iter::once(entry.to_owned())
        .chain(modules)
        .find(|source| same_file(source, out))?;
    Some(format!(
        "`efe {command}` won't write {}, because it is the source file {}",
        shown(out),
        shown(&source)
    ))
}

/// Whether both paths lead to one file that exists.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Reads a file as UTF-8 text. The lexer works on `&str`, so invalid UTF-8 is
/// rejected here, at the boundary, with the offset of the first bad byte.
///
/// Only an ordinary file is read, after following links. A pipe in a stranger's
/// folder would let the command wait for ever, and a device such as `/dev/zero`
/// has no end. The question comes before the file is opened, because opening a
/// pipe already waits. What can't be asked, and a folder, get the error of
/// reading them.
fn read_source(path: &Path) -> Result<String, String> {
    if std::fs::metadata(path).is_ok_and(|m| !m.is_file() && !m.is_dir()) {
        return Err(format!(
            "cannot read {}: it isn't an ordinary file",
            shown(path)
        ));
    }
    let bytes = std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", shown(path)))?;
    String::from_utf8(bytes).map_err(|err| {
        let offset = err.utf8_error().valid_up_to();
        format!(
            "{} is not valid UTF-8 (bad byte at offset {offset})",
            shown(path)
        )
    })
}

/// Runs every stage on `src` and returns every diagnostic rendered (each
/// followed by a blank line), in source order, and how many there were.
///
/// Each stage after the parser runs only if everything before it was clean, and
/// adds its diagnostics to `found`. A new stage plugs in here.
fn check_source(path: &str, src: &str, parsed: &efe_parser::ParseOutput<'_>) -> (String, usize) {
    // (start offset, rendered) for every diagnostic, sorted at the end.
    let mut found: Vec<(usize, String)> = Vec::new();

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
/// contain `-->` is left alone. The path is made [`visible`] here.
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
                out.push_str(&visible(path));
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

/// Runs `f` on a new thread with a `size`-byte stack ([`CHECK_STACK`] or
/// [`RUN_STACK`]) and returns its result. A panic in `f` is passed on to the
/// caller unchanged. The stack is reserved, not committed: a thread only
/// uses the memory its calls touch.
fn on_big_stack<T: Send>(size: usize, f: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("efe-check".to_owned())
            .stack_size(size)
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
        let src = "let a = 1\nlet b = $;\n";
        let (report, errors) = check_source("t.efe", src, &efe_parser::parse(src));
        assert_eq!(errors, 2);
        assert!(report.contains(" --> t.efe:1:10\n"), "{report}");
        assert!(report.contains(" --> t.efe:2:9\n"), "{report}");
        let src = "let a = 1;\n";
        let (report, errors) = check_source("t.efe", src, &efe_parser::parse(src));
        assert_eq!((report.as_str(), errors), ("", 0));
    }

    /// Choice 28: the byte backstop, reached on purpose through the public
    /// option, ends a run as a runtime error (exit 3), on `efe run`'s own
    /// thread. With the default budget no program reaches it.
    #[test]
    fn the_stack_backstop_is_a_runtime_error() {
        let src = "fn down(n: i64) -> i64 {\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\n\nfn main() {\n    print(down(999));\n}\n";
        let module = efe_ir::lower_source(src).expect("checks clean");
        let tiny = efe_interp::Options {
            stack_budget: 256 * 1024,
            ..efe_interp::Options::default()
        };
        let (ended, printed) = on_big_stack(RUN_STACK, || {
            let mut out = Vec::new();
            (
                interpret("t.efe", src, None, &module, &[], &tiny, &mut out),
                out,
            )
        })
        .expect("spawn the run's thread");
        assert!(printed.is_empty());
        let Err(Ended::Runtime(report)) = ended else {
            panic!("expected a runtime error, got {ended:?}");
        };
        assert!(
            report.starts_with(
                "runtime error: out of stack: the active calls and blocks need more than 256 KiB\n"
            ),
            "{report}"
        );
        assert!(report.contains(" --> t.efe:"), "{report}");
        // The status `efe run` exits with for it.
        assert_eq!(finish(Err(Ended::Runtime(report))), ExitCode::from(3));
        // The same program runs with the default budget.
        let (ended, printed) = on_big_stack(RUN_STACK, || {
            let mut out = Vec::new();
            let r = interpret(
                "t.efe",
                src,
                None,
                &module,
                &[],
                &efe_interp::Options::default(),
                &mut out,
            );
            (r, out)
        })
        .expect("spawn the run's thread");
        assert!(ended.is_ok(), "{ended:?}");
        assert_eq!(printed, b"999\n");
    }

    #[test]
    fn on_big_stack_returns_the_result() {
        assert_eq!(on_big_stack(CHECK_STACK, || 6 * 7).unwrap(), 42);
        assert_eq!(on_big_stack(RUN_STACK, || 6 * 7).unwrap(), 42);
    }
}

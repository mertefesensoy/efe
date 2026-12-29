//! `efe build`: a Windows program from an Efe program (decisions 353 to 356).
//!
//! This part checks the program and lowers it to IR. `compiler/build.efe`, which is written in
//! Efe and built into this command, makes the program from the IR, and the interpreter runs it.
//!
//! # What it prints
//!
//! Everything goes to stderr. A mistake in the program looks exactly as in `efe check`. A part
//! of the language that the backend doesn't cover yet has its own message ([`refused`]), with
//! the place in the program. A build that worked ends with one line.
//!
//! # Exit status
//!
//! - 0: the program is written.
//! - 1: a mistake in the program, or something that can't be compiled yet.
//! - 2: wrong arguments, or a file that can't be read or written.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use efe_ir::Module;
use efe_parser::Span;
use efe_resolve::{LineIndex, Sources};

use crate::{
    RUN_STACK, USAGE, check_source, compile_path, entry_args, modules, on_big_stack, read_source,
    toolchain, with_path,
};

/// How the backend starts the message for a part of the language that it doesn't cover.
const NOT_COVERED: &str = "the native backend can't compile ";

/// How it ends for a whole number whose type nothing says. No program gets this any more. The note for
/// it stays because step 4 of increment 2 needs one for numbers like `1.5`. What has to change for that
/// is in section 5 of `docs/implementations/2026-12-29-decimal-numbers-message.md`.
const ON_UNTYPED: &str = " on `{integer}` yet";

/// The types of decimal numbers, the first one for a number that has no type.
const DECIMAL: [&str; 7] = ["{float}", "f32", "f64", "f16", "bf16", "f8e4m3", "f8e5m2"];

/// How its text ends for a range that is used in a way that isn't covered, at the range or at what
/// gives it.
const ON_RANGE: [&str; 2] = ["a `range` that needs an object yet", " on `range` yet"];

/// What the backend covers, for somebody who has read the guide and not the IR. A test
/// compares it with the exact lists in `compiler/backend/facts.efe`.
const COVERED: &str = "whole numbers of every type, `bool`, constants outside functions, \
                       functions, `if`, `match`, `while` loops, `for` loops over a range and \
                       printing";

/// The types that a number without one can get, in the order in which a note tries them. The
/// widest come first, because a program that needs none of them does best with `i64`.
const WHOLE: [&str; 9] = ["i64", "u64", "i32", "u32", "i16", "u16", "i8", "u8", "i4"];

/// What the command line asks for.
#[derive(Debug, PartialEq)]
struct Request {
    file: OsString,
    out: Option<OsString>,
    keep: bool,
}

fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Request, String> {
    let mut args = args;
    let (mut file, mut out, mut keep) = (None, None, false);
    while let Some(arg) = args.next() {
        if arg == "-o" {
            let path = args.next().ok_or("`-o` needs a file to write")?;
            if out.replace(path).is_some() {
                return Err("`efe build` takes `-o` once".to_owned());
            }
        } else if arg == "--keep" {
            keep = true;
        } else if arg.to_string_lossy().starts_with('-') {
            let arg = arg.to_string_lossy();
            return Err(format!("`efe build` has no option `{arg}`"));
        } else if file.replace(arg).is_some() {
            return Err("`efe build` takes one file".to_owned());
        }
    }
    let file = file.ok_or("`efe build` needs a file")?;
    Ok(Request { file, out, keep })
}

/// The files that a build writes.
struct Outputs {
    exe: PathBuf,
    /// The IR and the assembly text, for `--keep`.
    kept: Option<(PathBuf, PathBuf)>,
}

impl Outputs {
    /// Without `-o`, `dir/app.efe` gives `app.exe` in the current folder.
    fn new(request: &Request) -> Self {
        let exe = match &request.out {
            Some(out) => PathBuf::from(out),
            None => {
                let mut name = Path::new(&request.file)
                    .file_stem()
                    .unwrap_or_default()
                    .to_owned();
                name.push(".exe");
                PathBuf::from(name)
            }
        };
        let kept = request
            .keep
            .then(|| (exe.with_extension("ir"), exe.with_extension("s")));
        Self { exe, kept }
    }

    fn all(&self) -> Vec<&Path> {
        let kept = self.kept.iter().flat_map(|(ir, s)| [ir, s]);
        std::iter::once(&self.exe)
            .chain(kept)
            .map(PathBuf::as_path)
            .collect()
    }

    /// Why these files can't be written, if one is a source file of the program or two are
    /// the same.
    fn conflict(&self, sources: &[&Path]) -> Option<String> {
        let all = self.all();
        for (i, path) in all.iter().enumerate() {
            let shown = path.display();
            if let Some(source) = sources.iter().find(|s| same_file(s, path)) {
                let source = source.display();
                return Some(format!(
                    "`efe build` won't write {shown}, because it is the source file {source}"
                ));
            }
            // Some systems take `app.IR` and `app.ir` for one file.
            let same = |p: &&Path| p.as_os_str().eq_ignore_ascii_case(path);
            if all[..i].iter().any(same) {
                return Some(format!(
                    "`--keep` writes {shown} too, so `-o` needs another name"
                ));
            }
        }
        None
    }
}

/// Whether both paths lead to one file that exists.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// A source file of the program: its module (`""` for the entry file), its path and its text.
struct Source {
    module: String,
    path: String,
    text: String,
}

/// The program's files, the entry file first.
fn source_files(entry: &str, src: &str, sources: Option<&Sources>) -> Vec<Source> {
    let mut out = vec![Source {
        module: String::new(),
        path: entry.to_owned(),
        text: src.to_owned(),
    }];
    if let Some(sources) = sources {
        for (i, file) in sources.files().iter().enumerate() {
            if let Some(module) = &file.module {
                out.push(Source {
                    module: module.clone(),
                    path: file.path.clone(),
                    text: sources.file_text(efe_resolve::SourceId(i)).to_owned(),
                });
            }
        }
    }
    out
}

/// Why there is no program: what goes to stderr, and the exit status.
struct Failed(String, u8);

/// The command.
pub(super) fn build(args: impl Iterator<Item = OsString>) -> ExitCode {
    let request = match parse_args(args) {
        Ok(request) => request,
        Err(message) => {
            eprint!("error: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let done = on_big_stack(RUN_STACK, || run(&request)).unwrap_or_else(|e| {
        let message = format!("error: cannot start a thread to build a program: {e}\n");
        Err(Failed(message, 2))
    });
    match done {
        Ok(line) => {
            eprintln!("{line}");
            ExitCode::SUCCESS
        }
        Err(Failed(message, status)) => {
            eprint!("{message}");
            ExitCode::from(status)
        }
    }
}

/// Builds the program, and gives the line that says so.
fn run(request: &Request) -> Result<String, Failed> {
    let refuse = |message: String| Failed(format!("error: {message}\n"), 2);
    let entry = Path::new(&request.file);
    let shown = entry.display().to_string();
    let text = read_source(entry).map_err(refuse)?;
    let (module, sources) =
        compile_path(entry, &shown, &text).map_err(|report| Failed(report, 1))?;
    if let Some(b) = efe_ir::verify(&module).first() {
        let why = format!("the IR of {shown} breaks the verifier's rules: {b}");
        return Err(internal(&why));
    }
    entry_args(&module, sources.as_ref(), &shown, &text).map_err(|report| Failed(report, 1))?;

    let files = source_files(&shown, &text, sources.as_ref());
    let outputs = Outputs::new(request);
    let paths: Vec<&Path> = files.iter().map(|f| Path::new(&f.path)).collect();
    if let Some(message) = outputs.conflict(&paths) {
        return Err(refuse(message));
    }
    let ir = match &sources {
        Some(sources) => efe_ir::print_sources(&module, sources),
        None => efe_ir::print(&module, &text),
    };
    let args = tool_args(&shown, ir, &outputs, &files).map_err(|e| match e {
        ToolArgs::Path(path) => refuse(format!("{path} is not valid UTF-8")),
        ToolArgs::Internal(why) => internal(&why),
    })?;
    let builder = toolchain::builder().map_err(|why| internal(&why))?;
    let said = run_tool(&builder, &args)?;
    let clean = |module: &str, text: &str| still_checks(&shown, sources.as_ref(), module, text);
    ended(&said, &shown, &outputs, &files, &clean)
}

/// Why the build program can't be started.
enum ToolArgs {
    /// A path that isn't text.
    Path(String),
    Internal(String),
}

/// Whether the program is still right if the file of a module has another text.
type Clean<'a> = &'a dyn Fn(&str, &str) -> bool;

fn still_checks(entry: &str, sources: Option<&Sources>, module: &str, text: &str) -> bool {
    let Some(sources) = sources else {
        return check_source(entry, text, &efe_parser::parse(text)).1 == 0;
    };
    let mut changed = Sources::default();
    for (i, file) in sources.files().iter().enumerate() {
        let same = sources.file_text(efe_resolve::SourceId(i));
        let here = file.module.as_deref().unwrap_or("") == module;
        let text = if here { text } else { same };
        changed.push(file.module.clone(), file.path.clone(), text);
    }
    !changed.parse().has_errors() && modules::compile(&changed, false).is_ok()
}

/// The arguments of `compiler/build.efe`.
fn tool_args(
    entry: &str,
    ir: String,
    outputs: &Outputs,
    files: &[Source],
) -> Result<Vec<String>, ToolArgs> {
    let path = |p: &Path| {
        p.to_str()
            .map(str::to_owned)
            .ok_or_else(|| ToolArgs::Path(p.display().to_string()))
    };
    let (kept_ir, kept_text) = match &outputs.kept {
        Some((ir, text)) => (path(ir)?, path(text)?),
        None => (String::new(), String::new()),
    };
    let runtime = toolchain::runtime().map_err(ToolArgs::Internal)?;
    let mut args = vec![
        entry.to_owned(),
        ir,
        runtime,
        toolchain::RAW.to_owned(),
        path(&outputs.exe)?,
        kept_ir,
        kept_text,
    ];
    for file in files {
        args.extend([file.module.clone(), file.text.clone()]);
    }
    Ok(args)
}

/// Runs the build program, and gives what it printed.
fn run_tool(builder: &Module, args: &[String]) -> Result<String, Failed> {
    let mut out = Vec::new();
    let options = efe_interp::Options::default();
    match efe_interp::run_with_args(builder, args, &mut out, &options) {
        Ok(_) => String::from_utf8(out).map_err(|e| internal(&e.to_string())),
        Err(efe_interp::Stop::Error(e)) => {
            Err(internal(&format!("the compiler stopped: {}", e.message)))
        }
        Err(other) => Err(internal(&format!("the compiler stopped: {other:?}"))),
    }
}

/// What the build program's words mean. The head of `compiler/build.efe` has them.
fn ended(
    said: &str,
    entry: &str,
    outputs: &Outputs,
    files: &[Source],
    clean: Clean<'_>,
) -> Result<String, Failed> {
    let said = said.strip_suffix('\n').unwrap_or(said);
    let (word, rest) = said.split_once('\n').unwrap_or((said, ""));
    match word {
        "built" => Ok(built(outputs, cfg!(windows))),
        "refused" => {
            Err(refused(rest, entry, files, clean).map_or_else(|| internal(said), |r| Failed(r, 1)))
        }
        "unwritten" => {
            let (path, why) = rest.split_once('\n').unwrap_or((rest, ""));
            let mut message = format!("error: cannot write {path}: {why}\n");
            if Path::new(path).is_file() {
                message.push_str("  = help: if this program is still running, end it first\n");
            }
            Err(Failed(message, 2))
        }
        _ => Err(internal(rest)),
    }
}

/// The line after a build that worked.
fn built(outputs: &Outputs, on_windows: bool) -> String {
    let mut line = format!("{}: built (experimental)", outputs.exe.display());
    if !on_windows {
        line.push_str(", a program for Windows on x86-64");
    }
    if let Some((ir, text)) = &outputs.kept {
        line.push_str(&format!(", with {} and {}", ir.display(), text.display()));
    }
    line
}

/// The report for a place that the backend refuses, or `None` if `told` isn't one. Its first
/// lines are for somebody who only knows the guide. The backend's own words come last, for a
/// bug report.
fn refused(told: &str, entry: &str, files: &[Source], clean: Clean<'_>) -> Option<String> {
    let mut parts = told.splitn(5, '\n');
    let (module, place) = (parts.next()?, parts.next()?);
    let (library, simple, why) = (parts.next()?, parts.next()? == "simple", parts.next()?);
    let file = files.iter().find(|f| f.module == module)?;
    let numbers: Vec<u32> = place
        .split(':')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let [line, col, end_line, end_col] = numbers[..] else {
        return None;
    };
    let start = offset(&file.text, line, col)?;
    let end = offset(&file.text, end_line, end_col).unwrap_or(start);
    let span = Span::new(start, end.max(start));
    let covered = why.starts_with(NOT_COVERED);
    let so_far = if covered {
        format!("only covers {COVERED} so far")
    } else {
        // The program could need too much while it runs.
        "has a limit here so far".to_owned()
    };
    let help =
        format!("`efe run {entry}` runs this program. `efe build` is experimental, and {so_far}");
    let message = "`efe build` can't compile this yet";
    let report = efe_lexer::render_report(&file.text, span, line, col, message, Some(&help));
    let mut report = with_path(&report, &file.path);
    // The notes stand under the help, which is the last line.
    let last = report.lines().last()?;
    let gutter = " ".repeat(last.len() - last.trim_start().len());
    let mut note = |text: &str| report.push_str(&format!("{gutter}= note: {text}\n"));
    if !library.is_empty() {
        note(&format!(
            "`{library}` itself is written in Efe, and uses something that isn't covered"
        ));
    } else if covered && is_function(&file.text[start..]) {
        note(
            "a parameter, the result or a variable of this function has a type that isn't covered",
        );
    }
    if covered && why.ends_with(ON_UNTYPED) {
        note(&untyped_number(&file.text, start..end, simple, |text| {
            clean(module, text)
        }));
    }
    if library.is_empty() && covered && is_decimal(why) {
        note(
            "decimal numbers aren't covered yet: `f32`, `f64` and the other float types, and numbers \
             without a type such as `1.5`",
        );
    }
    if library.is_empty() && covered && ON_RANGE.iter().any(|end| why.ends_with(end)) {
        note(
            "a range is used here in a way that isn't covered, for example in a variable that can \
             change (`let mut`). A `for` loop or a `print` can take one directly, or from a `let` \
             without `mut`",
        );
    }
    note(&format!("for a bug report: {why}"));
    Some(report)
}

/// Whether the backend's reason `why` ends with the type of a decimal number, as in
/// ``can't compile `const` on `f32` yet``. A `list[f32]` isn't one.
fn is_decimal(why: &str) -> bool {
    DECIMAL
        .iter()
        .any(|ty| why.ends_with(&format!("`{ty}` yet")))
}

/// The note for a number without a type at `mark`. It suggests a type only if that helps: the
/// program is still right with it, and nothing else is missing that the user can't change
/// (`simple`). `clean` says whether the file is still right with another text.
fn untyped_number(
    src: &str,
    mark: std::ops::Range<usize>,
    simple: bool,
    clean: impl Fn(&str) -> bool,
) -> String {
    let what = "this number has no type yet";
    if !simple {
        return format!(
            "{what}, and `efe build` needs one. That isn't enough here: other parts of the \
             program aren't covered either"
        );
    }
    let number = &src[mark.clone()];
    if !is_number(number) {
        return format!("{what}. Give the variable a type, as in `let x: i64 = 5`");
    }
    let typed = |ty: &&str| {
        let (before, after) = src.split_at(mark.end);
        clean(&format!("{before}_{ty}{after}"))
    };
    match WHOLE.into_iter().find(typed) {
        Some(ty) => format!(
            "{what}. Write `{number}_{ty}`, or give the variable a type, as in `let x: {ty} = 5`"
        ),
        None => format!("{what}, and `efe build` needs one"),
    }
}

/// Whether `text` is one number, such as `2`, `-4` or `0xFF`.
fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.starts_with(|c: char| c.is_ascii_digit())
        && digits
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether a declaration of a function starts here. The backend gives this place for the
/// types of a function's variables, because the IR has no other for them.
fn is_function(src: &str) -> bool {
    src.starts_with("fn ") || src.starts_with("pub fn ")
}

/// The byte offset of a line and a column.
fn offset(src: &str, line: u32, col: u32) -> Option<usize> {
    let lines = LineIndex::new(src);
    let mut offsets = src.char_indices().map(|(i, _)| i).chain([src.len()]);
    offsets.rfind(|&i| lines.position(i) == (line, col))
}

fn internal(why: &str) -> Failed {
    let why = why.trim_end();
    let message =
        format!("error: internal: {why}\n  = help: this is a fault in Efe. Please report it\n");
    Failed(message, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The backend's lists of what it covers: the types, and the ops with their types. The
    /// backend puts them together from parts, so a program prints them.
    fn covered() -> (Vec<String>, Vec<String>) {
        let show = "import backend.facts;\n\nfn main() {\n    for t in facts.PROGRAM_TYPES { print(t); }\n    print(\"\");\n    for o in facts.PROGRAM_OPS { print(o); }\n}\n";
        let module = toolchain::beside_the_compiler(show);
        let mut out = Vec::new();
        let options = efe_interp::Options::default();
        if let Err(e) = efe_interp::run_with_args(&module, &[], &mut out, &options) {
            panic!("{e:?}");
        }
        let out = String::from_utf8(out).expect("UTF-8");
        let (types, ops) = out.split_once("\n\n").expect("both lists");
        let lines = |s: &str| s.lines().map(str::to_owned).collect();
        (lines(types), lines(ops))
    }

    /// If this fails, the backend covers more than the message says. Change [`COVERED`], and
    /// the sentence in `docs/reference.md`.
    #[test]
    fn the_message_says_what_the_backend_covers() {
        let (mut types, ops) = covered();
        types.sort_unstable();
        let mut all = [&WHOLE[..], &["()", "bool", "str"]].concat();
        all.sort_unstable();
        assert_eq!(types, all);
        let mut known: Vec<&str> = Vec::new();
        for op in ops.iter().filter_map(|op| op.split(' ').next()) {
            if !known.contains(&op) {
                known.push(op);
            }
        }
        let ops = "const neg not add sub mul div rem eq ne lt gt le ge convert local.get \
                   local.set call print if while condition yield return unreachable match range \
                   for pow bitand bitor bitxor shl shr abs wrapping_add wrapping_sub wrapping_mul to_bits \
                   from_bits global.get adapt";
        assert_eq!(known.join(" "), ops);
        let reference = include_str!("../../../docs/reference.md");
        let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            words(reference).contains(&words(COVERED)),
            "docs/reference.md"
        );
    }

    #[test]
    fn a_number_gets_the_first_type_that_fits() {
        let note = |src: &str, number: &str, simple, fits: &str| {
            let start = src.find(number).expect("the number");
            let mark = start..start + number.len();
            untyped_number(src, mark, simple, |text| text.contains(fits))
        };
        let src = "let n = -4;";
        let with = |ty: &str| {
            format!(
                "this number has no type yet. Write `-4_{ty}`, or give the variable a type, \
                 as in `let x: {ty} = 5`"
            )
        };
        assert_eq!(note(src, "-4", true, "= -4_"), with("i64"));
        assert_eq!(note(src, "-4", true, "= -4_u8;"), with("u8"));
        let none = "this number has no type yet, and `efe build` needs one";
        assert_eq!(note(src, "-4", true, "= -4_f32;"), none);
        assert!(note(src, "-4", false, "").starts_with(&format!("{none}. That isn't enough")));
        // The mark isn't on a number.
        let other = "this number has no type yet. Give the variable a type, as in `let x: i64 = 5`";
        assert_eq!(note("let n = a + b;", "a + b", true, ""), other);
        for (text, is) in [
            ("0xFF", true),
            ("1_000", true),
            ("-", false),
            ("n", false),
            ("2 + 3", false),
        ] {
            assert_eq!(is_number(text), is, "{text}");
        }
    }

    /// Each type is suggested if only that one fits, by the checker itself.
    #[test]
    fn a_number_gets_the_type_of_the_parameter() {
        for ty in WHOLE {
            let src =
                format!("fn f(a: {ty}) {{ }}\n\nfn main() {{\n    let n = 5;\n    f(n);\n}}\n");
            let start = src.find("5;").expect("the number");
            let clean = |text: &str| still_checks("app.efe", None, "", text);
            let note = untyped_number(&src, start..start + 1, true, clean);
            assert!(note.contains(&format!("Write `5_{ty}`")), "{ty}: {note}");
        }
    }

    #[test]
    fn the_last_line_names_the_system_only_elsewhere() {
        let request = |keep| Request {
            file: "dir/app.efe".into(),
            out: None,
            keep,
        };
        let line = |keep, windows| built(&Outputs::new(&request(keep)), windows);
        assert_eq!(line(false, true), "app.exe: built (experimental)");
        assert_eq!(
            line(true, false),
            "app.exe: built (experimental), a program for Windows on x86-64, with app.ir and app.s"
        );
    }
}

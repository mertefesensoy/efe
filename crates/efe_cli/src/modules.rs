//! Source discovery for G4. Each command starts a new graph at its entry file.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use efe_parser::{ParseOutput, Span};
use efe_resolve::{LineIndex, Sources};

use crate::{read_source, with_path};

type Report = (String, usize);

struct Import {
    module: String,
    span: Span,
}

struct File {
    module: Option<String>,
    path: PathBuf,
    text: String,
    imports: std::vec::IntoIter<Import>,
    /// The import in the previous stack frame that opened this file.
    from: Option<Span>,
}

/// Loads the reachable graph in dependency order. A standalone entry can use
/// the existing single-source pipeline.
pub(super) fn load(
    entry: &Path,
    text: &str,
    parsed: &ParseOutput<'_>,
) -> Result<Option<Sources>, Report> {
    let imports = imports(entry, text, parsed)?;
    if imports.is_empty() {
        return Ok(None);
    }
    let root = entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let entry_identity = entry.canonicalize().ok();
    let mut stack = vec![File {
        module: None,
        path: entry.to_owned(),
        text: text.to_owned(),
        imports: imports.into_iter(),
        from: None,
    }];
    let mut active = HashMap::new();
    let mut loaded = HashSet::new();
    let mut sources = Sources::default();
    while let Some(file) = stack.last_mut() {
        if let Some(import) = file.imports.next() {
            if loaded.contains(&import.module) {
                continue;
            }
            if let Some(&start) = active.get(&import.module) {
                return Err(cycle(&stack, start, import.span));
            }
            let path = find_module(root, &import.module)
                .map_err(|message| import_error(file, import.span, &message))?;
            if entry_identity
                .as_ref()
                .is_some_and(|entry| path.canonicalize().as_ref().is_ok_and(|p| p == entry))
            {
                return Err(cycle(&stack, 0, import.span));
            }
            let text =
                read_source(&path).map_err(|message| import_error(file, import.span, &message))?;
            let nested = self::imports(&path, &text, &efe_parser::parse(&text))?;
            active.insert(import.module.clone(), stack.len());
            stack.push(File {
                module: Some(import.module),
                path,
                text,
                imports: nested.into_iter(),
                from: Some(import.span),
            });
        } else if let Some(file) = stack.pop() {
            if let Some(name) = &file.module {
                active.remove(name);
                loaded.insert(name.clone());
            }
            sources.push(file.module, file.path.display().to_string(), &file.text);
        }
    }
    Ok(Some(sources))
}

fn imports(path: &Path, text: &str, parsed: &ParseOutput<'_>) -> Result<Vec<Import>, Report> {
    if parsed.has_errors() {
        let path = path.display().to_string();
        let mut report = String::new();
        for diagnostic in &parsed.diagnostics {
            report.push_str(&with_path(
                &efe_parser::render_diagnostic(text, diagnostic),
                &path,
            ));
            report.push('\n');
        }
        return Err((report, parsed.diagnostics.len()));
    }
    Ok(parsed
        .file
        .imports
        .iter()
        .map(|import| Import {
            module: import.module_name(),
            span: import.span,
        })
        .collect())
}

fn find_module(root: &Path, module: &str) -> Result<PathBuf, String> {
    let mut components = module.split('.').peekable();
    if components.peek() == Some(&"std") {
        return Err(format!("`{module}` is in the reserved `std` namespace"));
    }
    let mut path = root.to_owned();
    while let Some(part) = components.next() {
        let name = if components.peek().is_none() {
            format!("{part}.efe")
        } else {
            part.to_owned()
        };
        // On case-insensitive filesystems opening the constructed path would
        // also find differently cased entries. Match the stored names first.
        let entries = std::fs::read_dir(&path)
            .map_err(|err| format!("cannot find module `{module}` in {}: {err}", path.display()))?;
        let mut found = false;
        for entry in entries {
            let entry = entry.map_err(|err| format!("cannot read {}: {err}", path.display()))?;
            if entry.file_name() == OsStr::new(&name) {
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!(
                "cannot find module `{module}`: expected exact on-disk name `{name}` in {}",
                path.display()
            ));
        }
        path.push(name);
    }
    Ok(path)
}

fn import_error(file: &File, span: Span, message: &str) -> Report {
    let (line, col) = LineIndex::new(&file.text).position(span.start);
    let report = efe_lexer::render_report(&file.text, span, line, col, message, None);
    (
        format!("{}\n", with_path(&report, &file.path.display().to_string())),
        1,
    )
}

fn cycle(stack: &[File], start: usize, closing: Span) -> Report {
    fn name(file: &File) -> &str {
        file.module.as_deref().unwrap_or_else(|| {
            file.path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("<entry>")
        })
    }
    let files = &stack[start..];
    let last = &files[files.len() - 1];
    let chain = files
        .iter()
        .map(name)
        .chain(std::iter::once(name(&files[0])))
        .collect::<Vec<_>>()
        .join(" -> ");
    let (report, count) = import_error(last, closing, &format!("import cycle: {chain}"));
    let mut report = report.trim_end_matches('\n').to_owned();
    report.push('\n');
    for (i, file) in files.iter().enumerate() {
        let next = files.get(i + 1);
        let at = next.and_then(|file| file.from).unwrap_or(closing);
        let (line, col) = LineIndex::new(&file.text).position(at.start);
        let target = next.unwrap_or(&files[0]);
        let _ = writeln!(
            report,
            "  = note: {} imports {} at {}:{line}:{col}",
            name(file),
            name(target),
            file.path.display()
        );
    }
    report.push('\n');
    (report, count)
}

/// Checks every file and optionally lowers the graph.
pub(super) fn compile(sources: &Sources, lower: bool) -> Result<Option<efe_ir::Module>, Report> {
    let src = sources.text();
    let parsed = sources.parse();
    debug_assert!(
        !parsed.has_errors(),
        "source discovery already parsed each file"
    );
    let resolved = efe_resolve::resolve_sources(src, &parsed.file, sources, None);
    if resolved.has_errors() {
        return Err(diagnostics(resolved.diagnostics, |mut err| {
            let at = err.span.start;
            let (text, path, span) = locate(sources, err.span);
            err.span = span;
            (
                at,
                with_path(&efe_resolve::render_resolve_error(text, &err), path),
            )
        }));
    }
    let checked = efe_check::check_sources(src, &parsed.file, &resolved, sources);
    if checked.has_errors() {
        return Err(diagnostics(checked.diagnostics, |mut err| {
            let at = err.span.start;
            let (text, path, span) = locate(sources, err.span);
            err.span = span;
            (
                at,
                with_path(&efe_check::render_check_error(text, &err), path),
            )
        }));
    }
    Ok(lower
        .then(|| efe_ir::lower_sources(sources, &parsed.file, &resolved, &checked))
        .flatten())
}

fn locate(sources: &Sources, span: Span) -> (&str, &str, Span) {
    if let Some((id, local)) = sources.location(span) {
        (sources.file_text(id), &sources.files()[id.0].path, local)
    } else {
        (
            sources.text(),
            &sources.files()[sources.files().len() - 1].path,
            span,
        )
    }
}

fn diagnostics<T>(errors: Vec<T>, render: impl Fn(T) -> (usize, String)) -> Report {
    let mut rendered: Vec<_> = errors.into_iter().map(render).collect();
    rendered.sort_by_key(|(at, _)| *at);
    let count = rendered.len();
    let mut report = String::new();
    for (_, error) in rendered {
        report.push_str(&error);
        report.push('\n');
    }
    (report, count)
}

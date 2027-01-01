//! Source discovery for G4. Each command starts a new graph at its entry file.

use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use efe_lexer::visible;
use efe_parser::{ParseOutput, Span};
use efe_resolve::{LineIndex, Sources};

use crate::{shown, source_text, with_path};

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

/// The exact on-disk names of one directory.
#[derive(Default)]
struct DirectoryListing {
    names: HashSet<OsString>,
    /// A name found before a traversal error is still usable.
    error: Option<io::Error>,
}

impl DirectoryListing {
    fn read(path: &Path) -> io::Result<Self> {
        let mut listing = Self::default();
        for entry in std::fs::read_dir(path)? {
            match entry {
                Ok(entry) => {
                    listing.names.insert(entry.file_name());
                }
                Err(err) => {
                    listing.error = Some(err);
                    break;
                }
            }
        }
        Ok(listing)
    }
}

/// The directory listings one load has read, keyed by the path built from
/// the entry file's directory and the module path components.
#[derive(Default)]
struct Directories {
    listings: HashMap<PathBuf, DirectoryListing>,
    /// Calls to `std::fs::read_dir` made by this load. A path is read at most
    /// once, so after a successful load this equals `listings.len()`. A failed
    /// read ends the load, which can add one read without a listing.
    reads: usize,
}

impl Directories {
    /// Returns the listing for `path`, reading the directory on first use.
    fn listing(&mut self, path: &Path) -> io::Result<&DirectoryListing> {
        match self.listings.entry(path.to_owned()) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                self.reads += 1;
                Ok(entry.insert(DirectoryListing::read(path)?))
            }
        }
    }
}

/// Loads the reachable graph in dependency order. A standalone entry can use
/// the existing single-source pipeline.
pub(super) fn load(
    entry: &Path,
    text: &str,
    parsed: &ParseOutput<'_>,
) -> Result<Option<Sources>, Report> {
    load_with(entry, text, parsed, &mut Directories::default())
}

/// [`load`] with a caller-owned directory cache, so tests can count reads.
/// Each entry file needs a fresh cache.
fn load_with(
    entry: &Path,
    text: &str,
    parsed: &ParseOutput<'_>,
    directories: &mut Directories,
) -> Result<Option<Sources>, Report> {
    let imports = imports(entry, text, parsed)?;
    if imports.is_empty() {
        return Ok(None);
    }
    let root = root(entry);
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
            let path = find_module(root, &import.module, directories)
                .map_err(|message| import_error(file, import.span, &message))?;
            if entry_identity
                .as_ref()
                .is_some_and(|entry| path.canonicalize().as_ref().is_ok_and(|p| p == entry))
            {
                return Err(cycle(&stack, 0, import.span));
            }
            let text =
                read_module(&path).map_err(|message| import_error(file, import.span, &message))?;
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

/// The folder where the imports of a program start: that of its entry file.
fn root(entry: &Path) -> &Path {
    entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// The file of a module that [`load`] has found. The path in [`Sources`] is a text for messages.
pub(super) fn path_of(entry: &Path, module: &str) -> PathBuf {
    let mut path = root(entry).to_owned();
    path.extend(module.split('.'));
    path.as_mut_os_string().push(".efe");
    path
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

/// The most bytes that the file of an import may have: 64 MiB, far more than anybody writes.
const LARGEST_IMPORT: u64 = 64 * 1024 * 1024;

/// Reads the file of an import. Nobody has typed its name, so it can be anything that a stranger has put
/// into the folder:
///
/// - Only an ordinary file is read, after following links. A pipe would let the command wait for ever, and a
///   device such as `/dev/zero` has no end. The question comes before the file is opened, because opening a
///   pipe already waits. If the system has no answer, the file isn't opened either.
/// - Reading stops behind [`LARGEST_IMPORT`]. What the system says about the size isn't asked, because some
///   files in `/proc` have none and still go on for a very long time. It stops a whole page behind and not one
///   byte, because some of them only give whole pieces.
///
/// A folder gets the error of reading it.
fn read_module(path: &Path) -> Result<String, String> {
    let cannot = |why: &dyn std::fmt::Display| format!("cannot read {}: {why}", path.display());
    let meta = std::fs::metadata(path).map_err(|err| cannot(&err))?;
    if !meta.is_file() && !meta.is_dir() {
        return Err(cannot(&"it isn't an ordinary file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(LARGEST_IMPORT + 4096).read_to_end(&mut bytes))
        .map_err(|err| cannot(&err))?;
    if bytes.len() as u64 > LARGEST_IMPORT {
        return Err(cannot(
            &"it is larger than 64 MiB, the most that an import may have",
        ));
    }
    source_text(path, bytes)
}

fn find_module(
    root: &Path,
    module: &str,
    directories: &mut Directories,
) -> Result<PathBuf, String> {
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
        let listing = directories
            .listing(&path)
            .map_err(|err| format!("cannot find module `{module}` in {}: {err}", path.display()))?;
        if !listing.names.contains(OsStr::new(&name)) {
            if let Some(err) = &listing.error {
                return Err(format!("cannot read {}: {err}", path.display()));
            }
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
            visible(name(file)),
            visible(name(target)),
            shown(&file.path)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A temporary directory removed on drop. Tests in one process run in
    /// parallel, so each test passes its own name.
    struct Fixture(PathBuf);

    impl Fixture {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir().join(format!("efe_{test}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn file(&self, relative: &str, text: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_load_reads_each_distinct_directory_once() {
        let fixture = Fixture::new("directory_reads");
        const SIBLINGS: usize = 50;
        let mut app = String::new();
        for i in 0..SIBLINGS {
            fixture.file(&format!("group/m{i:02}.efe"), "pub fn get() -> i64 { 1 }\n");
            app.push_str(&format!("import group.m{i:02};\n"));
        }
        // Every sibling lookup passes through the entry directory and `group`.
        // Modules found from nested files (`y` from `x`, `top` from `side`)
        // reuse listings that earlier lookups read. Imports of modules that
        // are already loaded skip the lookup. `unused` is never imported, so
        // it is never read.
        app.push_str("import shared.deep.x;\nimport shared.side;\nimport top;\n");
        app.push_str("fn main() {}\n");
        fixture.file("app.efe", &app);
        fixture.file(
            "shared/deep/x.efe",
            "import group.m07;\nimport shared.deep.y;\npub fn get() -> i64 { 1 }\n",
        );
        fixture.file("shared/deep/y.efe", "pub fn get() -> i64 { 1 }\n");
        fixture.file(
            "shared/side.efe",
            "import shared.deep.y;\nimport top;\npub fn get() -> i64 { 1 }\n",
        );
        fixture.file("top.efe", "import group.m49;\npub fn get() -> i64 { 1 }\n");
        fixture.file("unused/z.efe", "pub fn get() -> i64 { 1 }\n");

        let entry = fixture.0.join("app.efe");
        let parsed = efe_parser::parse(&app);
        let mut directories = Directories::default();
        let sources = load_with(&entry, &app, &parsed, &mut directories)
            .unwrap_or_else(|(report, _)| panic!("{report}"))
            .expect("the entry imports modules");

        // The entry, 50 siblings, x, y, side and top.
        assert_eq!(sources.files().len(), 1 + SIBLINGS + 4);
        let root = &fixture.0;
        let distinct = [
            root.clone(),
            root.join("group"),
            root.join("shared"),
            root.join("shared").join("deep"),
        ];
        assert_eq!(directories.reads, distinct.len());
        assert_eq!(directories.listings.len(), distinct.len());
        for dir in &distinct {
            assert!(directories.listings.contains_key(dir), "{}", dir.display());
        }
    }

    #[test]
    fn repeated_lookups_reuse_one_listing_per_directory_path() {
        let fixture = Fixture::new("directory_listings");
        let root = &fixture.0;
        let shared = root.join("shared");
        let deep = shared.join("deep");
        fs::create_dir_all(&deep).unwrap();
        for relative in [
            "sibling.efe",
            "shared/side.efe",
            "shared/deep/a.efe",
            "shared/deep/b.efe",
        ] {
            fs::write(root.join(relative), "").unwrap();
        }

        let mut directories = Directories::default();
        assert_eq!(
            find_module(root, "shared.deep.a", &mut directories).unwrap(),
            deep.join("a.efe")
        );
        assert_eq!(directories.reads, 3);
        assert_eq!(directories.listings.len(), 3);
        assert!(directories.listings.contains_key(root));
        assert!(directories.listings.contains_key(&shared));
        assert!(directories.listings.contains_key(&deep));

        // Files added after the first lookup are only seen by a fresh load.
        // This also detects a lookup that enumerates a cached path again.
        for dir in [root, &shared, &deep] {
            fs::write(dir.join("late.efe"), "").unwrap();
        }
        for module in ["sibling", "shared.side", "shared.deep.b"] {
            find_module(root, module, &mut directories).unwrap();
        }
        let mut fresh = Directories::default();
        for module in ["late", "shared.late", "shared.deep.late"] {
            let error = find_module(root, module, &mut directories).unwrap_err();
            assert!(
                error.contains("expected exact on-disk name `late.efe`"),
                "{error}"
            );
            find_module(root, module, &mut fresh).unwrap();
        }
        assert_eq!(directories.reads, 3);
        assert_eq!(directories.listings.len(), 3);
        assert_eq!(fresh.reads, 3);
        assert_eq!(fresh.listings.len(), 3);
    }
}

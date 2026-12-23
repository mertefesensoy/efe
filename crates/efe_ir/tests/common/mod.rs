//! Helpers shared by `efe_ir`'s integration tests.

#![allow(dead_code)] // each test crate uses a different subset

use std::path::{Path, PathBuf};

use efe_ir::Module;

/// Lowers `src`, which must check clean, and asserts that the module passes
/// the verifier.
pub fn lowered(src: &str) -> Module {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| {
        let parsed = efe_parser::parse(src);
        let resolved = efe_resolve::resolve(src, &parsed.file);
        let checked = efe_check::check(src, &parsed.file, &resolved);
        panic!(
            "test input must check clean: {:#?} {:#?} {:#?}",
            parsed.diagnostics, resolved.diagnostics, checked.diagnostics
        )
    });
    let broken = efe_ir::verify(&module);
    assert!(broken.is_empty(), "{broken:#?}");
    // Decision 80: a program that checks clean never needs `dim.unbound`.
    let text = efe_ir::print(&module, src);
    assert!(!text.contains(" = dim.unbound "), "{text}");
    module
}

/// The IR text of `src`, which must check clean.
pub fn ir(src: &str) -> String {
    efe_ir::print(&lowered(src), src)
}

/// The workspace root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Compares `got` with the golden file at `path`, or rewrites it when
/// `EFE_BLESS` is set. Line endings are normalized, since git may check text
/// files out with `\r\n`.
pub fn golden(path: &Path, got: &str) {
    if std::env::var_os("EFE_BLESS").is_some() {
        std::fs::write(path, got).expect("write the golden file");
        return;
    }
    let want = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}; bless it with EFE_BLESS=1", path.display()))
        .replace("\r\n", "\n");
    if want != got {
        let first = want
            .lines()
            .zip(got.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| want.lines().count().min(got.lines().count()));
        panic!(
            "{} differs from the IR, first at line {}:\n  want: {:?}\n  got:  {:?}\nrerun with EFE_BLESS=1 after checking the change",
            path.display(),
            first + 1,
            want.lines().nth(first),
            got.lines().nth(first)
        );
    }
}

/// The one-file programs in `tests/programs`, so that a missing file fails
/// instead of being skipped.
pub const PROGRAMS: &[&str] = &[
    "bit_functions",
    "bits",
    "builtins",
    "carried",
    "const_sizes",
    "constants",
    "dtypes",
    "early_return",
    "enums",
    "float_constants",
    "fstrings",
    "generics",
    "grad",
    "gradual",
    "int_floats",
    "items",
    "layers",
    "lets",
    "library",
    "lists",
    "maps",
    "members",
    "named_args",
    "patterns",
    "pipes",
    "places",
    "rare",
    "reads",
    "returns",
    "short_circuit",
    "sizes",
    "slots",
    "strings",
    "text",
    "type_names",
    "type_params",
    "unknown_args",
    "untyped",
    "values",
];

/// The files of the module program, each after what it imports, as the
/// loader orders them; the last is the entry.
const MODULES: &[(Option<&str>, &str)] = &[
    (Some("geo"), "geo.efe"),
    (Some("geo.shapes"), "geo/shapes.efe"),
    (Some("geo.shapes.Lin"), "geo/shapes/Lin.efe"),
    (Some("geo.shapes.Kind"), "geo/shapes/Kind.efe"),
    (None, "app.efe"),
];

fn source(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// Every one-file program with a golden, and the transformer: its name, its
/// module and its IR text.
pub fn programs() -> Vec<(String, Module, String)> {
    let dir = root().join("crates/efe_ir/tests/programs");
    PROGRAMS
        .iter()
        .map(|n| ((*n).to_owned(), dir.join(format!("{n}.efe"))))
        .chain([(
            "tiny_transformer".to_owned(),
            root().join("examples/tiny_transformer.efe"),
        )])
        .map(|(name, path)| {
            let src = source(&path);
            let m = lowered(&src);
            let text = efe_ir::print(&m, &src);
            (name, m, text)
        })
        .collect()
}

/// The program of several files in `tests/modules`.
pub fn module_program() -> (String, Module, String) {
    let dir = root().join("crates/efe_ir/tests/modules");
    let mut sources = efe_resolve::Sources::default();
    for (module, file) in MODULES {
        sources.push(
            module.map(str::to_owned),
            (*file).to_owned(),
            &source(&dir.join(file)),
        );
    }
    let parsed = sources.parse();
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let text = sources.text();
    let resolved = efe_resolve::resolve_sources(text, &parsed.file, &sources, None);
    assert!(!resolved.has_errors(), "{:#?}", resolved.diagnostics);
    let checked = efe_check::check_sources(text, &parsed.file, &resolved, &sources);
    assert!(!checked.has_errors(), "{:#?}", checked.diagnostics);
    let m = efe_ir::lower_sources(&sources, &parsed.file, &resolved, &checked)
        .expect("the modules lower");
    let broken = efe_ir::verify(&m);
    assert!(broken.is_empty(), "{broken:#?}");
    let text = efe_ir::print_sources(&m, &sources);
    ("modules/app".to_owned(), m, text)
}

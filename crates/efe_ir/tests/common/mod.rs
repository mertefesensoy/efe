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

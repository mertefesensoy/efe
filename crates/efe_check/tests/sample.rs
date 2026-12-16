//! The sample program checks cleanly, and the type of every `let` and
//! constant matches a golden snapshot. While the built-ins are checked loosely
//! (until the library gives them signatures), many of those types are
//! `unknown`; the snapshot shows them shrinking as the library arrives.
//!
//! To update the snapshot after an intended change, run
//! `EFE_BLESS=1 cargo test -p efe_check --test sample` and review the diff.

mod common;

use common::{checked, lets};

const SAMPLE: &str = include_str!("../../../examples/tiny_transformer.efe");
const SNAPSHOT: &str = "tests/snapshots/tiny_transformer.types";

#[test]
fn the_sample_checks_cleanly() {
    let (_, _, out) = checked(SAMPLE);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
}

#[test]
fn the_sample_types_match_the_snapshot() {
    let (parsed, resolved, out) = checked(SAMPLE);
    let got = lets(SAMPLE, &parsed.file, &resolved, &out) + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("EFE_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing snapshot {SNAPSHOT}; run with EFE_BLESS=1"))
        .replace("\r\n", "\n");
    assert_eq!(
        got, want,
        "the sample's types changed; rerun with EFE_BLESS=1 and review the diff"
    );
}

//! `docs/ir/efe-ir-1.md` copies every IR example from a golden: each fenced
//! `efe-ir` block must appear byte for byte in one of the goldens, so the
//! specification can't drift from what the printer writes.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The text of every fenced `efe-ir` block, with the fence's own
/// indentation (a block inside a list item) taken off each line, and each
/// line ending in `\n`.
fn examples(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = spec.lines();
    while let Some(line) = lines.next() {
        let indent = line.len() - line.trim_start().len();
        if line.trim_start() != "```efe-ir" {
            continue;
        }
        let pad = &line[..indent];
        let mut block = String::new();
        for body in lines.by_ref() {
            if body.trim_start() == "```" && body.len() - body.trim_start().len() == indent {
                break;
            }
            let text = body.strip_prefix(pad).unwrap_or_else(|| {
                panic!("a line of an indented example lacks its indent: {body:?}")
            });
            block.push_str(text);
            block.push('\n');
        }
        out.push(block);
    }
    out
}

fn goldens() -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for dir in [
        "crates/efe_ir/tests/programs",
        "crates/efe_ir/tests/modules",
        "crates/efe_ir/tests/snapshots",
    ] {
        for entry in std::fs::read_dir(root().join(dir)).expect("read a golden folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                let text = std::fs::read_to_string(&path).expect("read a golden");
                out.push((path, text.replace("\r\n", "\n")));
            }
        }
    }
    out
}

#[test]
fn every_spec_example_appears_in_a_golden() {
    let spec = std::fs::read_to_string(root().join("docs/ir/efe-ir-1.md"))
        .expect("read the specification")
        .replace("\r\n", "\n");
    let examples = examples(&spec);
    assert!(
        examples.len() >= 15,
        "only {} examples found",
        examples.len()
    );
    let goldens = goldens();
    for example in &examples {
        assert!(
            goldens
                .iter()
                .any(|(_, text)| text.contains(example.as_str())),
            "no golden contains this example from docs/ir/efe-ir-1.md:\n{example}"
        );
    }
}

/// The extraction itself: an indented fence keeps its lines' relative
/// indentation, and a block ends only at a closing fence of its own indent.
#[test]
fn examples_are_extracted_with_their_indentation() {
    let spec = "text\n```efe-ir\nfn @a() @1:1..1:2 {\n```\n- item\n\n  ```efe-ir\n    %0 = const 1 : i64 @1:1..1:2\n  ```\n";
    assert_eq!(
        examples(spec),
        ["fn @a() @1:1..1:2 {\n", "  %0 = const 1 : i64 @1:1..1:2\n"]
    );
}

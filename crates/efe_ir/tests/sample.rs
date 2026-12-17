//! The sample programs: the golden IR of `examples/tiny_transformer.efe`,
//! and every `.efe` file in `examples/` that checks clean lowers and passes
//! the verifier.
//!
//! To update the snapshot after an intended change, predict the diff, run
//! `EFE_BLESS=1 cargo test -p efe_ir --test sample`, and compare.

mod common;

use common::{golden, ir, root};

#[test]
fn the_sample_lowers_to_its_golden_ir() {
    let src = std::fs::read_to_string(root().join("examples/tiny_transformer.efe"))
        .expect("read the sample");
    let text = ir(&src);
    golden(
        &root().join("crates/efe_ir/tests/snapshots/tiny_transformer.ir"),
        &text,
    );
}

#[test]
fn every_example_that_checks_clean_lowers_and_verifies() {
    let mut lowered = Vec::new();
    let mut dir: Vec<_> = std::fs::read_dir(root().join("examples"))
        .expect("read examples/")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "efe"))
        .collect();
    dir.sort();
    for path in dir {
        let src = std::fs::read_to_string(&path).expect("read an example");
        if let Some(module) = efe_ir::lower_source(&src) {
            let broken = efe_ir::verify(&module);
            assert!(broken.is_empty(), "{}: {broken:#?}", path.display());
            let _ = efe_ir::print(&module, &src);
            lowered.push(path.file_name().map(|n| n.to_string_lossy().into_owned()));
        }
    }
    // The sample at least; `attention.efe` is the lexer's fixture.
    assert!(
        lowered.contains(&Some("tiny_transformer.efe".to_owned())),
        "{lowered:?}"
    );
}

#[test]
fn the_sample_has_the_expected_functions() {
    let src = std::fs::read_to_string(root().join("examples/tiny_transformer.efe"))
        .expect("read the sample");
    let m = common::lowered(&src);
    let names: Vec<&str> = m.functions.iter().map(|f| f.name.as_str()).collect();
    for want in [
        "Attention.forward",
        "Mlp.init.W₁",
        "Model.init.attn",
        "future_mask",
        "train_step",
        "train",
        "windows",
        "generate",
        "corpus",
        "WARMUP.init",
    ] {
        assert!(names.contains(&want), "no `{want}` in {names:?}");
    }
    // Only `train_step` takes a gradient.
    let taped: Vec<&str> = m
        .functions
        .iter()
        .filter(|f| f.tape)
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(taped, ["train_step"]);
    // Since Stage 4 the sample runs: it has a `main`.
    let main = m.main.expect("the sample has a `main`");
    assert_eq!(m.functions[main.0 as usize].name, "main");
}

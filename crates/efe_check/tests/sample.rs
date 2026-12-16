//! The sample program checks cleanly, and the type of every `let` and
//! constant matches a golden snapshot. The built-ins have their library
//! signatures, so every value is typed except what `parameters` returns
//! (`tensor[_]`, until the language has lists).
//!
//! To update the snapshot after an intended change, run
//! `EFE_BLESS=1 cargo test -p efe_check --test sample` and review the diff.

mod common;

use common::{checked, errors, lets};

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

/// The sample's conversions are needed: undoing one is an error. Before the
/// library, the checker couldn't see these two, because the values involved
/// came from built-ins.
#[test]
fn undoing_a_sample_fix_is_an_error() {
    let cases = [
        // The mask back to `f32`: `scores` is `bf16`.
        (
            "buffer causal_mask: tensor[bf16; T, T] = future_mask();",
            "buffer causal_mask: tensor[f32; T, T] = f32(future_mask());",
            "`+` needs one element type on both sides, but these are `bf16` and `f32`",
        ),
        // `keep` used as a `bool`, without the conversion.
        (
            "(h .* bf16(self.keep))",
            "(h .* self.keep)",
            "`.*` doesn't apply to `bool`",
        ),
        // Shapes as well: a transposed table. The call binds `V` from its
        // first size (`D`), so the second can't be `D` too.
        (
            "h + self.mlp.forward(h) |> unembed(self.emb.table)",
            "h + self.mlp.forward(h) |> unembed(transpose(self.emb.table))",
            "mismatched types: argument `table` of `unembed` should be `tensor[bf16; D, D]`, but this is `tensor[bf16; D, V]`",
        ),
        // A member without an initializer must be given when the layer is
        // built, here inside `Model`'s own initializer.
        (
            "buffer causal_mask: tensor[bf16; T, T] = future_mask();",
            "buffer causal_mask: tensor[bf16; T, T];",
            "`Attention(…)` needs `causal_mask`, which has no initializer",
        ),
        // The update scales the gradient by a float; an integer is an error.
        (
            "model - lr * clip_grad(",
            "model - step * clip_grad(",
            "a layer scales by a float, not `i64`",
        ),
    ];
    for (fixed, undone, message) in cases {
        assert!(SAMPLE.contains(fixed), "the sample no longer has {fixed:?}");
        let src = SAMPLE.replace(fixed, undone);
        let found = errors(&src);
        assert!(
            found.iter().any(|f| f.1 == message),
            "undoing {fixed:?}: {found:#?}"
        );
    }
}

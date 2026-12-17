//! The sample program `examples/tiny_transformer.efe` resolves with no errors,
//! and its names point where a reader expects.

mod common;

use common::clean;
use efe_resolve::{DefKind, MemberRole, ResolveOutput, Role};

const SAMPLE: &str = include_str!("../../../examples/tiny_transformer.efe");

/// What the `nth` occurrence of `needle` in the sample resolves to.
fn at<'a>(
    out: &'a ResolveOutput<'a>,
    needle: &str,
    nth: usize,
) -> (DefKind, Option<&'a str>, Role) {
    let offset = SAMPLE
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("no occurrence {nth} of {needle:?}"))
        .0;
    let found = out
        .uses
        .iter()
        .find(|u| u.span.start == offset)
        .unwrap_or_else(|| panic!("{needle:?} (occurrence {nth}) is not a resolved use"));
    let def = out.def(found.def);
    // The declaration's line, for a readable assertion.
    let line = def.span.map(|s| {
        let start = SAMPLE[..s.start].rfind('\n').map_or(0, |i| i + 1);
        let end = SAMPLE[s.start..]
            .find('\n')
            .map_or(SAMPLE.len(), |i| s.start + i);
        SAMPLE[start..end].trim()
    });
    (def.kind, line, found.role)
}

#[test]
fn the_sample_resolves_without_errors() {
    let out = clean(SAMPLE);
    assert!(out.uses.len() > 150, "only {} uses", out.uses.len());
}

#[test]
fn the_sample_names_point_at_their_declarations() {
    let out = clean(SAMPLE);

    // A dimension variable of `forward`, and constants as dimensions.
    let (kind, line, role) = at(&out, "B, _, D]", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(role, Role::Dim);
    assert!(
        line.unwrap()
            .starts_with("fn forward(self, x: tensor[bf16; B, _, D]")
    );
    assert_eq!(at(&out, "D, D]", 0).0, DefKind::Const);

    // `self` and layer members.
    assert!(matches!(
        at(&out, "self.W_q", 0).0,
        DefKind::SelfParam { .. }
    ));
    let (kind, line, role) = at(&out, "W_q;\n        let k", 0);
    assert!(matches!(
        kind,
        DefKind::Member {
            role: MemberRole::Param,
            ..
        }
    ));
    assert_eq!(
        line,
        Some("param W_q: tensor[bf16; D, D] = normal(D, D, std: 0.02);")
    );
    assert_eq!(role, Role::Member);
    assert!(matches!(
        at(&out, "causal_mask[", 0).0,
        DefKind::Member {
            role: MemberRole::Buffer,
            ..
        }
    ));

    // Items, built-ins, locals and parameters.
    assert_eq!(at(&out, "Config(d_model", 0).0, DefKind::Struct);
    assert_eq!(at(&out, "CONFIG)", 0).0, DefKind::Const);
    assert_eq!(at(&out, "softmax", 0).0, DefKind::BuiltinFn);
    assert_eq!(at(&out, "print(", 0).0, DefKind::BuiltinFn);
    assert_eq!(at(&out, "clip_grad(g, max_norm", 0).0, DefKind::Fn);
    assert_eq!(at(&out, "m[i, j] =", 0).0, DefKind::Local { mutable: true });
    assert!(matches!(
        at(&out, "step < WARMUP", 0).0,
        DefKind::Param { .. }
    ));
    assert_eq!(at(&out, "i, j] =", 0).0, DefKind::LoopVar);
    assert_eq!(
        at(&out, "Attention = Attention", 0),
        (DefKind::Layer, Some("layer Attention {"), Role::Type)
    );
}

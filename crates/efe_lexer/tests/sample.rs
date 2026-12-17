//! The sample program `examples/attention.efe`: error-free, every token kind
//! present, and every span invariant upheld.

mod common;

use std::collections::BTreeSet;

use common::{check_invariants, reconstruct};
use efe_lexer::{TokenKind, lex};

/// Loaded at compile time, so the test always sees the file in the repository.
/// `.gitattributes` keeps it LF on every platform, so byte offsets are stable.
const SAMPLE: &str = include_str!("../../../examples/attention.efe");

#[test]
fn sample_lexes_without_errors() {
    let out = lex(SAMPLE);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    check_invariants(SAMPLE, &out);
}

#[test]
fn sample_spans_match_token_text_and_never_overlap() {
    let out = lex(SAMPLE);
    let mut prev_end = 0;
    for tok in &out.tokens {
        assert!(prev_end <= tok.span.start, "{tok:?} overlaps");
        assert!(tok.span.start <= tok.span.end);
        let expected = reconstruct(tok.kind).expect("no Error tokens in the sample");
        assert_eq!(&SAMPLE[tok.span], expected, "{tok:?}");
        prev_end = tok.span.end;
    }
    assert_eq!(out.tokens.last().unwrap().span.start, SAMPLE.len());
}

#[test]
fn sample_uses_every_token_kind() {
    let out = lex(SAMPLE);
    let seen: BTreeSet<&str> = out.tokens.iter().map(|t| t.kind.name()).collect();
    // The fixture is frozen (its bytes are what these tests check), so the
    // bit operators that came later (Stage G1, decision 107) are exempt;
    // `operators.rs` covers them.
    let later = [
        TokenKind::Amp,
        TokenKind::Pipe,
        TokenKind::Caret,
        TokenKind::LtLt,
        TokenKind::GtGt,
    ];
    let mut wanted: Vec<&str> = TokenKind::FIXED
        .iter()
        .filter(|k| !later.contains(k))
        .map(|k| k.name())
        .collect();
    wanted.extend(["Ident", "Int", "Float", "Str", "DocComment", "Eof"]);
    let missing: Vec<_> = wanted.iter().filter(|name| !seen.contains(*name)).collect();
    assert!(missing.is_empty(), "attention.efe lacks {missing:?}");

    let has_suffix = out.tokens.iter().any(|t| {
        matches!(
            t.kind,
            TokenKind::Int {
                suffix: Some(_),
                ..
            } | TokenKind::Float {
                suffix: Some(_),
                ..
            }
        )
    });
    assert!(has_suffix, "attention.efe should show a dtype suffix");
}

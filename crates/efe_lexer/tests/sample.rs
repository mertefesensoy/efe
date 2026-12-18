//! The sample program `examples/attention.efe`: error-free, every token kind
//! present, and every span invariant upheld. The kinds added after it was
//! frozen are covered by a fixture of their own,
//! `tests/fixtures/later_tokens.efe` (decision 150), held to the same rules.

mod common;

use std::collections::BTreeSet;

use common::{check_invariants, reconstruct};
use efe_lexer::{TokenKind, lex};

/// Loaded at compile time, so the test always sees the file in the repository.
/// `.gitattributes` keeps it LF on every platform, so byte offsets are stable.
const SAMPLE: &str = include_str!("../../../examples/attention.efe");

/// The token kinds added after the sample was frozen, and their fixture: the
/// bit operators (Stage G1, decision 107), and `match` and `=>` (Stage G2).
const LATER: &str = include_str!("fixtures/later_tokens.efe");
const LATER_KINDS: [TokenKind; 7] = [
    TokenKind::Amp,
    TokenKind::Pipe,
    TokenKind::Caret,
    TokenKind::LtLt,
    TokenKind::GtGt,
    TokenKind::Match,
    TokenKind::FatArrow,
];

#[test]
fn sample_lexes_without_errors() {
    let out = lex(SAMPLE);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    check_invariants(SAMPLE, &out);
}

#[test]
fn sample_spans_match_token_text_and_never_overlap() {
    spans_match(SAMPLE);
}

fn spans_match(src: &str) {
    let out = lex(src);
    let mut prev_end = 0;
    for tok in &out.tokens {
        assert!(prev_end <= tok.span.start, "{tok:?} overlaps");
        assert!(tok.span.start <= tok.span.end);
        let expected = reconstruct(tok.kind).expect("no Error tokens in the fixture");
        assert_eq!(&src[tok.span], expected, "{tok:?}");
        prev_end = tok.span.end;
    }
    assert_eq!(out.tokens.last().unwrap().span.start, src.len());
}

#[test]
fn the_later_tokens_fixture_lexes_cleanly_and_holds_every_later_kind() {
    let out = lex(LATER);
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    check_invariants(LATER, &out);
    spans_match(LATER);
    let seen: BTreeSet<&str> = out.tokens.iter().map(|t| t.kind.name()).collect();
    let missing: Vec<&str> = LATER_KINDS
        .iter()
        .map(|k| k.name())
        .filter(|name| !seen.contains(name))
        .collect();
    assert!(missing.is_empty(), "later_tokens.efe lacks {missing:?}");
    // `enum` is contextual (decision 150): the lexer sees a name.
    assert!(
        out.tokens
            .iter()
            .any(|t| t.kind == TokenKind::Ident("enum")),
        "later_tokens.efe declares an enum"
    );
}

#[test]
fn sample_uses_every_token_kind() {
    let out = lex(SAMPLE);
    let seen: BTreeSet<&str> = out.tokens.iter().map(|t| t.kind.name()).collect();
    // The sample is frozen (its bytes are what these tests check), so the
    // kinds that came later are in `later_tokens.efe` instead, which the
    // test above holds to having each.
    let mut wanted: Vec<&str> = TokenKind::FIXED
        .iter()
        .filter(|k| !LATER_KINDS.contains(k))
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

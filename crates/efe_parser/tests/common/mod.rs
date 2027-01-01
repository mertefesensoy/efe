//! Helpers shared by the integration tests, above all [`check_invariants`]: the
//! structural checks that must hold for every input, used by the targeted tests,
//! the sample test and the fuzz test alike.

#![allow(dead_code)] // each test crate uses a different subset

pub mod syntax;

use efe_parser::{Diagnostic, ParseErrorKind, ParseOutput, parse, to_sexpr};

/// Parses `src`, checks every invariant, and returns the output.
pub fn parsed(src: &str) -> ParseOutput<'_> {
    let out = parse(src);
    check_invariants(src, &out);
    out
}

/// The whole file as an S-expression, asserting there were no diagnostics.
pub fn sexpr(src: &str) -> String {
    let out = parsed(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics for {src:?}: {:#?}",
        out.diagnostics
    );
    to_sexpr(&out.file)
}

/// The S-expression of one expression, parsed as `let _e = <src>;` with no
/// diagnostics allowed.
pub fn expr(src: &str) -> String {
    let file = format!("let _e = {src};");
    strip_const(&sexpr(&file))
}

/// The S-expression of one expression, allowing diagnostics; returns them too.
pub fn expr_with_errors(src: &str) -> (String, Vec<Diagnostic>) {
    let file = format!("let _e = {src};");
    let out = parsed(&file);
    (strip_const(&to_sexpr(&out.file)), out.diagnostics)
}

fn strip_const(file: &str) -> String {
    file.strip_prefix("(file\n  (const _e ")
        .and_then(|rest| rest.strip_suffix("))"))
        .unwrap_or_else(|| panic!("not a single constant: {file}"))
        .to_owned()
}

/// The S-expression of a function body's statements, parsed as `fn t() { <src> }`
/// with no diagnostics allowed. Returns the `(block …)` part.
pub fn body(src: &str) -> String {
    let file = format!("fn t() {{ {src} }}");
    let full = sexpr(&file);
    let rest = full
        .strip_prefix("(file\n  (fn t ()")
        .and_then(|rest| rest.strip_suffix("))"))
        .unwrap_or_else(|| panic!("not a single function: {full}"));
    rest.trim_start().to_owned()
}

/// Each diagnostic as (message, the source it covers, hint).
pub fn diags(src: &str) -> Vec<(String, String, Option<String>)> {
    let out = parsed(src);
    out.diagnostics
        .iter()
        .map(|d| {
            let span = d.span();
            (
                d.message(),
                src.get(span.range()).unwrap_or("<bad span>").to_owned(),
                d.hint().map(|h| h.into_owned()),
            )
        })
        .collect()
}

/// The parse-error kinds of `src`, in order (lexing errors left out).
pub fn parse_error_kinds(src: &str) -> Vec<ParseErrorKind> {
    parsed(src)
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Parse(e) => Some(e.kind),
            Diagnostic::Lex(_) => None,
        })
        .collect()
}

/// Every rule of [`syntax::check_syntax`], and the lowering of what checks clean.
pub fn check_invariants(src: &str, out: &ParseOutput<'_>) {
    lowers(src);
    syntax::check_syntax(src, out);
}

/// Stage 3a (decision 75): every program that checks clean also lowers to
/// the IR, the IR passes the verifier, and it prints. A program with errors
/// at any stage is skipped. And no clean program needs `dim.unbound`: every
/// size it reads has a source (decision 80).
pub fn lowers(src: &str) {
    if let Some(module) = efe_ir::lower_source(src) {
        let broken = efe_ir::verify(&module);
        assert!(
            broken.is_empty(),
            "the IR of {src:?} breaks the verifier's rules: {broken:#?}"
        );
        let text = efe_ir::print(&module, src);
        assert!(
            !text.contains(" = dim.unbound "),
            "a size with no source in the IR of {src:?}:\n{text}"
        );
    }
}

//! Stack-use regression test: every worst-case deep shape must parse, print and
//! drop on a thread with a 1 MiB stack, the size of a Windows main thread.
//!
//! The parser bounds its recursion (`MAX_NESTING`, `MAX_EXPR_DEPTH`), so the
//! stack it needs at those limits is a fixed number: measured on Windows with
//! rustc 1.95, at most 968 KiB in a debug build and 456 KiB in release (see
//! `docs/implementations/2026-12-15-parser-v1.md`, section 6). This test fails if
//! a change makes the parser's frames grow past 1 MiB.
//!
//! It lives in its own test binary because a stack overflow aborts the whole
//! process rather than failing one test. If this binary aborts, rerun it with
//! `cargo test -p efe_parser --test stack -- --test-threads=1` to see which shape
//! was running.
//!
//! The margin in a debug build is small (about 56 KiB on Windows), and other
//! platforms or compiler versions lay out frames differently, so a failure here
//! after a toolchain change is a measurement to redo, not necessarily a bug.

use efe_parser::{Diagnostic, ParseErrorKind, parse, to_sexpr};

const STACK: usize = 1024 * 1024;

/// Nesting depth of each shape: far past the 256-level limit.
const N: usize = 10_000;

/// Parses `src` on a 1 MiB thread, prints the tree, drops everything, and
/// checks that the depth limit (not the stack) stopped it.
fn fits_in_one_mib(src: String) {
    let depth_errors = std::thread::Builder::new()
        .name("parse-on-1-mib".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let out = parse(&src);
            let _ = to_sexpr(&out.file);
            out.diagnostics
                .iter()
                .filter(|d| {
                    matches!(
                        d,
                        Diagnostic::Parse(e) if matches!(
                            e.kind,
                            ParseErrorKind::NestingTooDeep | ParseErrorKind::ExpressionTooDeep
                        )
                    )
                })
                .count()
        })
        .expect("spawn a 1 MiB thread")
        .join()
        .expect("the parse thread finished");
    assert!(depth_errors >= 1, "the depth limit never triggered");
}

#[test]
fn nested_calls() {
    fits_in_one_mib(format!("let x = {}x{};", "f(".repeat(N), ")".repeat(N)));
}

#[test]
fn nested_calls_with_a_precedence_ladder() {
    fits_in_one_mib(format!(
        "let x = {}x{};",
        "f(a || a && a == a..a |> a + a * ".repeat(N),
        ")".repeat(N)
    ));
}

#[test]
fn nested_calls_with_the_bit_operator_ladder() {
    // Stage G1b's five operators add five levels to the operator loop's heap
    // stack, not to the call stack.
    fits_in_one_mib(format!(
        "let x = {}x{};",
        "f(a || a && a == a..a |> a | a ^ a & a << a >> a + a * ".repeat(N),
        ")".repeat(N)
    ));
}

#[test]
fn parentheses_inside_an_fstring_hole() {
    // A hole is parsed by a parser of its own, boxed, at the outer depth:
    // the parentheses inside go down to the limit on 1 MiB.
    fits_in_one_mib(format!(
        "let x = f\"{{{}x{}}}\";",
        "(".repeat(N),
        ")".repeat(N)
    ));
}

#[test]
fn nested_indexes() {
    fits_in_one_mib(format!("let x = {}x{};", "a[".repeat(N), "]".repeat(N)));
}

#[test]
fn nested_arrays() {
    fits_in_one_mib(format!("let x = {}1{};", "[".repeat(N), "]".repeat(N)));
}

#[test]
fn nested_maps() {
    // Stage G3c: a map literal's first entry is found by a token scan, so
    // each level costs no frame beyond a list's.
    fits_in_one_mib(format!(
        "let x = {}1{};",
        "[\"k\": ".repeat(N),
        "]".repeat(N)
    ));
    fits_in_one_mib(format!("let x = {}1{};", "[1: ".repeat(N), "]".repeat(N)));
}

#[test]
fn nested_parentheses() {
    fits_in_one_mib(format!("let x = {}1{};", "(".repeat(N), ")".repeat(N)));
}

#[test]
fn if_in_conditions() {
    fits_in_one_mib(format!("let x = {}1;", "if ".repeat(N)));
}

#[test]
fn nested_if_statements() {
    fits_in_one_mib(format!(
        "fn f() {{ {} }}",
        "if c { ".repeat(N) + &"}".repeat(N)
    ));
}

#[test]
fn else_if_chains() {
    fits_in_one_mib(format!("let x = {}1;", "if c { 1 } else ".repeat(N)));
}

#[test]
fn nested_for_loops() {
    fits_in_one_mib(format!(
        "fn f() {{ {} }}",
        "for i in x { ".repeat(N) + &"}".repeat(N)
    ));
}

#[test]
fn nested_blocks() {
    fits_in_one_mib(format!("fn f() {{ {} }}", "{".repeat(N) + &"}".repeat(N)));
}

#[test]
fn power_chains() {
    fits_in_one_mib(format!("let x = 2{};", " ** 2".repeat(N)));
}

#[test]
fn prefix_chains() {
    fits_in_one_mib(format!("let x = {}x;", "-".repeat(N)));
}

#[test]
fn grad_without_parentheses() {
    fits_in_one_mib(format!("let x = {}L;", "grad ".repeat(N)));
}

#[test]
fn misplaced_open_ranges() {
    fits_in_one_mib(format!("let x = a{};", " + ..a".repeat(N)));
    fits_in_one_mib(format!("let x = a{};", " |> ..a".repeat(N)));
}

#[test]
fn a_flat_chain_of_100_000_terms() {
    fits_in_one_mib(format!("let x = {}a;", "a + ".repeat(100_000)));
}

// ----- Dimensions (stage 2a) -----
//
// Dimension arithmetic is parsed without recursion, so parentheses cost no
// stack; these check that, and that the deepest valid dimension trees print
// and drop well inside 1 MiB (measured: 72 and 200 KiB in a debug build).

#[test]
fn parentheses_in_a_dimension() {
    fits_in_one_mib(format!(
        "let x: tensor[f16; {}D{}] = 0;",
        "(".repeat(N),
        ")".repeat(N)
    ));
    fits_in_one_mib(format!(
        "let x: tensor[f16; {}D{}] = 0;",
        "(D * ".repeat(N),
        ")".repeat(N)
    ));
    fits_in_one_mib(format!(
        "let x: Batch[{}D{}] = 0;",
        "(".repeat(N),
        ")".repeat(N)
    ));
}

#[test]
fn a_flat_dimension_chain_of_100_000_terms() {
    fits_in_one_mib(format!(
        "let x: tensor[f16; {}D] = 0;",
        "D + ".repeat(100_000)
    ));
}

/// The deepest dimension trees that still parse cleanly print and drop on
/// 1 MiB too: 250 nested parentheses, and a 1000-term chain.
#[test]
fn the_deepest_valid_dimensions() {
    for src in [
        format!(
            "let x: tensor[f16; {}D{}] = 0;",
            "(D * ".repeat(250),
            ")".repeat(250)
        ),
        format!("let x: tensor[f16; {}D] = 0;", "D + ".repeat(1000)),
    ] {
        let clean = std::thread::Builder::new()
            .name("parse-on-1-mib".to_owned())
            .stack_size(STACK)
            .spawn(move || {
                let out = parse(&src);
                let _ = to_sexpr(&out.file);
                out.diagnostics.is_empty()
            })
            .expect("spawn a 1 MiB thread")
            .join()
            .expect("the parse thread finished");
        assert!(clean, "the deepest valid dimension did not parse cleanly");
    }
}

/// The deepest combination that still parses cleanly: a 760-term dimension
/// inside 250 nested blocks (250 + 760 levels, under the 1024 limit).
#[test]
fn a_long_dimension_inside_nested_blocks() {
    let src = format!(
        "fn f() {{ {}let y: tensor[f16; {}D] = 0;{} }}",
        "{ ".repeat(250),
        "D + ".repeat(760),
        " }".repeat(250)
    );
    let clean = std::thread::Builder::new()
        .name("parse-on-1-mib".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let out = parse(&src);
            let _ = to_sexpr(&out.file);
            out.diagnostics.is_empty()
        })
        .expect("spawn a 1 MiB thread")
        .join()
        .expect("the parse thread finished");
    assert!(clean, "the combined shape did not parse cleanly");
}

/// Stage G2: `match` arms nest like blocks.
#[test]
fn nested_matches() {
    fits_in_one_mib(format!(
        "fn f() {{ {}1{} }}",
        "match c { _ => ".repeat(N),
        " }".repeat(N)
    ));
}

/// Stage G2: arms holding blocks, with variant patterns.
#[test]
fn nested_matches_with_blocks() {
    fits_in_one_mib(format!(
        "fn f() {{ {}1{} }}",
        "match c { E.A(x, ..) => { ".repeat(N),
        " } }".repeat(N)
    ));
}

/// Stage G2: a `match` as the value matched.
#[test]
fn matches_in_the_matched_value() {
    fits_in_one_mib(format!("let x = {}1;", "match ".repeat(N)));
}

/// Stage G3a: type arguments nested in type arguments, as in
/// `Option[Option[…]]`, and the values that build them.
#[test]
fn nested_type_arguments_and_variant_values() {
    fits_in_one_mib(format!(
        "fn f(x: {}i64{}) {{}}",
        "Option[".repeat(N),
        "]".repeat(N)
    ));
    fits_in_one_mib(format!(
        "let x = {}1{};",
        "Option.Some(v: ".repeat(N),
        ")".repeat(N)
    ));
}

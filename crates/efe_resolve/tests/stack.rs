//! Stack-use regression test for the resolver: the deepest programs that still
//! parse cleanly must parse and resolve on a thread with a 1 MiB stack.
//!
//! The parser bounds the tree's depth (256 nesting levels, 1024 levels of
//! expression), and the resolver walks it recursively, so its stack use is
//! bounded too. This checks that it stays under the same 1 MiB the parser's own
//! stack test allows. It is a separate test binary, because a stack overflow
//! aborts the whole process; if it aborts, rerun it with
//! `cargo test -p efe_resolve --test stack -- --test-threads=1`.

use efe_parser::parse;
use efe_resolve::resolve;

const STACK: usize = 1024 * 1024;

/// Parses and resolves `src` on a 1 MiB thread; it must parse cleanly and
/// resolve with no errors.
fn fits_in_one_mib(src: String) {
    std::thread::Builder::new()
        .name("resolve-on-1-mib".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let parsed = parse(&src);
            assert!(
                parsed.diagnostics.is_empty(),
                "{:?}",
                parsed.diagnostics.first()
            );
            let resolved = resolve(&src, &parsed.file);
            assert!(
                resolved.diagnostics.is_empty(),
                "{:?}",
                resolved.diagnostics.first()
            );
        })
        .expect("spawn a 1 MiB thread")
        .join()
        .expect("the thread finished");
}

#[test]
fn a_flat_chain_just_under_the_depth_limit() {
    fits_in_one_mib(format!("fn f(a) {{ {}a }}", "a + ".repeat(1000)));
}

#[test]
fn parentheses_just_under_the_nesting_limit() {
    fits_in_one_mib(format!(
        "fn f(a) {{ {}a{} }}",
        "(".repeat(250),
        ")".repeat(250)
    ));
}

#[test]
fn blocks_just_under_the_nesting_limit() {
    fits_in_one_mib(format!(
        "fn f(a) {{ {}a{} }}",
        "{ ".repeat(250),
        " }".repeat(250)
    ));
}

#[test]
fn if_statements_just_under_the_nesting_limit() {
    fits_in_one_mib(format!(
        "fn f(c) {{ {}c{} }}",
        "if c { let c = 1; ".repeat(250),
        " }".repeat(250)
    ));
}

#[test]
fn a_long_chain_inside_nested_if_statements() {
    // The resolver's deepest walk among clean programs: 250 `if` statements,
    // each followed by another statement, so each level costs four frames
    // (statement, expression, the expression's non-chain arm, block). Innermost, a chain as long as the
    // remaining expression depth allows (1024 - 256 levels).
    let depth = 250;
    let chain = format!("let s = {}c;", "c + ".repeat(760));
    let mut body = chain;
    for _ in 0..depth {
        body = format!("if c {{ {body} }} c;");
    }
    fits_in_one_mib(format!("fn f(c) {{ {body} }}"));
}

#[test]
fn calls_holding_a_precedence_ladder() {
    fits_in_one_mib(format!(
        "fn f(a) {{ {}a{} }}",
        "f(a || a && a == a..a |> a + a * ".repeat(100),
        ")".repeat(100)
    ));
}

#[test]
fn calls_holding_the_bit_operator_ladder() {
    // 80 rungs of 12 levels stay under the 1,024 total depth.
    fits_in_one_mib(format!(
        "fn f(a) {{ {}a{} }}",
        "f(a || a && a == a..a |> a | a ^ a & a << a >> a + a * ".repeat(80),
        ")".repeat(80)
    ));
}

/// Dimension arithmetic is walked with a work list, so the deepest valid
/// dimensions (250 nested parentheses, a 1000-term chain) resolve in a few
/// frames.
#[test]
fn the_deepest_valid_dimensions() {
    fits_in_one_mib(format!(
        "fn f(x: tensor[f16; {}N{}]) -> tensor[f16; N] {{ x }}",
        "(N * ".repeat(250),
        ")".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(x: tensor[f16; {}N]) -> tensor[f16; N] {{ x }}",
        "N + ".repeat(1000)
    ));
}

/// The deepest combination: a 760-term dimension inside 250 nested blocks.
#[test]
fn a_long_dimension_inside_nested_blocks() {
    fits_in_one_mib(format!(
        "let D = 4;\nfn f() {{ {}let y: tensor[f16; {}D] = 0;{} }}",
        "{ ".repeat(250),
        "D + ".repeat(760),
        " }".repeat(250)
    ));
}

/// Stage G2: 250 nested `match` arms, each binding a field.
fn nested_matches(n: usize) -> String {
    format!(
        "enum E {{\n    A(x: i64),\n    B,\n}}\n\nfn f(c: E) -> i64 {{ {}1{} }}",
        "match c { E.A(x) => ".repeat(n),
        ", _ => 0 }".repeat(n)
    )
}

#[test]
fn matches_just_under_the_nesting_limit() {
    fits_in_one_mib(nested_matches(250));
}

/// Stage G3a: the deepest type arguments the parser accepts, 256 levels of
/// `Option[…]` through a generic call, and 255 levels of `Option.Some(…)`
/// whose type is inferred, compared and passed through a generic function.
/// Measured on Windows (rustc 1.95.0, debug): the types need 900 KiB to
/// resolve, the values 964 KiB to parse; no later stage needs more.
fn deepest_generics() -> [String; 2] {
    let ty = format!("{}i64{}", "Option[".repeat(256), "]".repeat(256));
    [
        format!(
            "fn id[type T](x: T) -> T {{\n    x\n}}\n\nfn f(x: {ty}) -> {ty} {{\n    let y: {ty} = id(x);\n    y\n}}"
        ),
        format!(
            "fn id[type T](x: T) -> T {{\n    x\n}}\n\nfn main() {{\n    let x = {}1{};\n    let y = id(x);\n    print(y == x);\n}}",
            "Option.Some(v: ".repeat(255),
            ")".repeat(255)
        ),
    ]
}

#[test]
fn generics_at_the_nesting_limit() {
    for src in deepest_generics() {
        fits_in_one_mib(src);
    }
}

/// Stage G3b: 256 levels of `list[…]` through a generic function, and 250
/// nested list literals under a list annotation. Measured on Windows
/// (rustc 1.95.0, debug): 710 KiB to resolve, 838 KiB to check and lower.
#[test]
fn lists_at_the_nesting_limit() {
    let ty = format!("{}i64{}", "list[".repeat(256), "]".repeat(256));
    let inner = format!("{}i64{}", "list[".repeat(250), "]".repeat(250));
    for src in [
        format!(
            "fn id[type T](x: T) -> T {{\n    x\n}}\n\nfn f(x: {ty}) -> {ty} {{\n    let y: {ty} = id(x);\n    y\n}}"
        ),
        format!(
            "fn f() {{\n    let x: {inner} = {}1{};\n    print(x);\n}}",
            "[".repeat(250),
            "]".repeat(250)
        ),
    ] {
        fits_in_one_mib(src);
    }
}

/// Stage G3c: 256 levels of `map[…]` through a generic function; 250 nested
/// map literals, with and without an annotation; and a chain of 250 reads
/// into them.
fn deepest_maps() -> Vec<String> {
    let ty = format!("{}i64{}", "map[str, ".repeat(256), "]".repeat(256));
    let inner = format!("{}i64{}", "map[str, ".repeat(250), "]".repeat(250));
    let open = "[\"k\": ".repeat(250);
    let close = "]".repeat(250);
    vec![
        format!(
            "fn id[type T](x: T) -> T {{\n    x\n}}\n\nfn f(x: {ty}) -> {ty} {{\n    let y: {ty} = id(x);\n    y\n}}"
        ),
        format!("fn f() {{\n    let x: {inner} = {open}1{close};\n    print(x);\n}}"),
        format!(
            "fn f() -> i64 {{\n    let x = {open}1{close};\n    x{}\n}}",
            "[\"k\"]".repeat(250)
        ),
    ]
}

#[test]
fn maps_at_the_nesting_limit() {
    for src in deepest_maps() {
        fits_in_one_mib(src);
    }
}

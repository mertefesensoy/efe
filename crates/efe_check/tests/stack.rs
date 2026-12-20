//! Stack-use regression test for the checker: the deepest programs that still
//! parse and resolve cleanly must parse, resolve and check on a thread with a
//! 1 MiB stack, the size of a Windows main thread. Type errors are allowed:
//! this measures stack, not rules.
//!
//! The checker types operators, calls, pipes, ranges and `grad` on a heap
//! stack (see `expr.rs`), so none of them recurse; only indices, arrays,
//! `if` and blocks do, and the parser's nesting limit bounds those. Measured
//! on Windows (rustc 1.95.0), every shape here parses, resolves and checks in
//! at most 968 KiB in a debug build and 520 KiB in a release build. 968 KiB is
//! the parser's own worst case, so the checker doesn't raise the bound. It is
//! a separate test binary, because a stack overflow
//! aborts the whole process; if it aborts, rerun it with `cargo test -p
//! efe_check --test stack -- --test-threads=1`.

use efe_check::check;
use efe_parser::parse;
use efe_resolve::resolve;

const STACK: usize = 1024 * 1024;

/// Parses, resolves and checks `src` on a 1 MiB thread; it must parse and
/// resolve cleanly.
fn fits_in_one_mib(src: String) {
    std::thread::Builder::new()
        .name("check-on-1-mib".to_owned())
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
            let _ = check(&src, &parsed.file, &resolved);
        })
        .expect("spawn a 1 MiB thread")
        .join()
        .expect("the thread finished");
}

#[test]
fn a_chain_of_1000_terms() {
    fits_in_one_mib(format!(
        "fn f(a: f32) -> f32 {{ {}a }}",
        "a + ".repeat(1000)
    ));
}

#[test]
fn a_long_chain_inside_nested_if_statements() {
    let mut body = format!("let s = {}c;", "c + ".repeat(760));
    for _ in 0..250 {
        body = format!("if t {{ {body} }} t;");
    }
    fits_in_one_mib(format!("fn f(t: bool, c: f32) {{ {body} }}"));
}

#[test]
fn nested_parentheses_and_blocks() {
    fits_in_one_mib(format!(
        "fn f(a: f32) -> f32 {{ {}a{} }}",
        "(".repeat(250),
        ")".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(a: f32) -> f32 {{ {}a{} }}",
        "{ ".repeat(250),
        " }".repeat(250)
    ));
}

/// 250 nested calls, the most the nesting limit allows in a clean program:
/// with the parse, about 968 KiB in a debug build, the parser's own bound.
#[test]
fn nested_calls() {
    fits_in_one_mib(format!(
        "fn g(x: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ {}a{} }}",
        "g(".repeat(250),
        ")".repeat(250)
    ));
}

/// 250 pipes into calls, each call holding the next.
#[test]
fn nested_pipes_into_calls() {
    fits_in_one_mib(format!(
        "fn g(x: f32, y: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ {}a{} }}",
        "a |> g(".repeat(250),
        ")".repeat(250)
    ));
}

/// 250 nested library calls, and special built-ins holding the next one:
/// their arguments are typed on the heap stack too.
#[test]
fn nested_library_calls() {
    fits_in_one_mib(format!(
        "fn f(a: tensor[f32; N]) -> tensor[f32; N] {{ {}a{} }}",
        "relu(".repeat(250),
        ")".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(a: tensor[f32; N]) -> tensor[f32; N] {{ {}a{} }}",
        "maximum(a, ".repeat(250),
        ")".repeat(250)
    ));
}
/// Calls holding a precedence ladder: 127 rungs is the most that parses
/// (128 passes the parser's total depth limit).
#[test]
fn calls_holding_a_precedence_ladder() {
    fits_in_one_mib(format!(
        "fn g(x: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ {}a{} }}",
        "g(a || a && a == a..a |> g + a * ".repeat(127),
        ")".repeat(127)
    ));
}

/// Calls holding the bit operators: 127 rungs, as the ladder above.
#[test]
fn calls_holding_the_bit_operator_ladder() {
    fits_in_one_mib(format!(
        "fn g(x: i64) -> i64 {{ x }}\nfn f(a: i64) -> i64 {{ {}a{} }}",
        "g(a | a ^ a & a << a + a * ".repeat(127),
        ")".repeat(127)
    ));
}

/// An f-string hole holding 250 nested parentheses: a hole is one more
/// level, as an array is.
#[test]
fn parentheses_inside_an_fstring_hole() {
    fits_in_one_mib(format!(
        "fn f(a: f32) -> str {{ f\"{{{}a{}:.2}}\" }}",
        "(".repeat(250),
        ")".repeat(250)
    ));
}

/// The constructs that still recurse (nested indices, arrays and `if`
/// values), and nested `grad`, which doesn't.
#[test]
fn nested_indices_arrays_ifs_and_grads() {
    fits_in_one_mib(format!(
        "fn f(a: tensor[i64; _]) -> i64 {{ {}0{} }}",
        "a[".repeat(250),
        "]".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f() {{ let x = {}1{}; }}",
        "[".repeat(250),
        "]".repeat(250)
    ));
    // The same nesting as lists of text, clean (a tensor stops at 64
    // dimensions since Stage G3b2, decision 194).
    fits_in_one_mib(format!(
        "fn f() {{ let x = {}\"a\"{}; }}",
        "[".repeat(250),
        "]".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(c: bool) -> f32 {{ {}1.0{} }}",
        "if c { ".repeat(250),
        " } else { 2.0 }".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(a: f32) -> f32 {{ {}a{} }}",
        "grad(".repeat(250),
        ", wrt: a)".repeat(250)
    ));
}

#[test]
fn else_if_chains_and_pipes() {
    fits_in_one_mib(format!(
        "fn f(c: bool) -> f32 {{ {}{{ 1.0 }} }}",
        "if c { 1.0 } else ".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn g(x: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ a{} }}",
        " |> g".repeat(1000)
    ));
}

#[test]
fn the_deepest_valid_dimensions() {
    fits_in_one_mib(format!(
        "fn f(x: tensor[f16; N], y: tensor[f16; {}N{}]) -> tensor[f16; N] {{ x }}",
        "(N * ".repeat(250),
        ")".repeat(250)
    ));
    fits_in_one_mib(format!(
        "fn f(x: tensor[f16; N], y: tensor[f16; {}N]) -> tensor[f16; N] {{ x }}",
        "N + ".repeat(1000)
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

/// Decision 159: the longest chains of literals the parser accepts, which
/// the constant helpers (`constant_expr`, `consts::eval`, `has_bits`,
/// `has_division`) walk to the bottom: 773 terms in an adaptive local inside
/// 250 nested `if`s (the 1,024-level expression limit counts the `if`s), and
/// 1,024 terms in a top-level constant. Before the work lists the first
/// needed 1,730 KiB in a debug build.
fn constant_chains() -> [String; 3] {
    let mut local = format!("let s = {}1;", "1 + ".repeat(772));
    let mut typed = format!("let s: i64 = {}1;", "1 + ".repeat(772));
    for _ in 0..250 {
        local = format!("if t {{ {local} }} t;");
        typed = format!("if t {{ {typed} }} t;");
    }
    [
        format!("fn f(t: bool) {{ {local} }}"),
        format!("fn f(t: bool) {{ {typed} }}"),
        format!(
            "let S = {}1;\n\nfn f() -> i64 {{\n    S\n}}",
            "1 + ".repeat(1023)
        ),
    ]
}

#[test]
fn constant_chains_at_the_expression_limit() {
    for src in constant_chains() {
        fits_in_one_mib(src);
    }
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

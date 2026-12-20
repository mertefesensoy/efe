//! Stack-use regression test for lowering: the deepest programs that still
//! parse cleanly must parse, resolve, check, lower, verify and print on a
//! thread with a 1 MiB stack, the size of a Windows main thread.
//!
//! Lowering walks the operator tree on a heap stack, as the checker does
//! (see `lower/expr.rs`); only blocks, `if`, indices, arrays and the right
//! side of a short-circuit recurse, and the parser's nesting limit bounds
//! them. The IR of a long chain is flat; nested `if`s nest regions, which the
//! verifier and the printer walk recursively, 250 levels at most. It is a
//! separate test binary, because a stack overflow aborts the whole process;
//! if it aborts, rerun it with `cargo test -p efe_ir --test stack --
//! --test-threads=1`.

use efe_check::check;
use efe_parser::parse;
use efe_resolve::resolve;

const STACK: usize = 1024 * 1024;

/// Runs every stage on `src` on a 1 MiB thread. `src` must parse and resolve
/// cleanly; if it also checks cleanly (`clean`), it must lower and verify.
fn fits_in_one_mib(src: String, clean: bool) {
    std::thread::Builder::new()
        .name("lower-on-1-mib".to_owned())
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
            let checked = check(&src, &parsed.file, &resolved);
            assert_eq!(
                checked.diagnostics.is_empty(),
                clean,
                "{:?}",
                checked.diagnostics.first()
            );
            if clean {
                let module = efe_ir::lower(&src, &parsed.file, &resolved, &checked);
                let broken = efe_ir::verify(&module);
                assert!(broken.is_empty(), "{:?}", broken.first());
                let _ = efe_ir::print(&module, &src);
            }
        })
        .expect("spawn a 1 MiB thread")
        .join()
        .expect("the thread finished");
}

#[test]
fn a_chain_of_1000_terms() {
    fits_in_one_mib(
        format!("fn f(a: f32) -> f32 {{ {}a }}", "a + ".repeat(1000)),
        true,
    );
}

#[test]
fn a_long_append_and_deep_parentheses_around_text() {
    // Decision 106: lowering walks an append's `+` spine in a loop.
    fits_in_one_mib(
        format!(
            "fn f(t: str) -> str {{ let mut s = t; s = s{}; s }}",
            " + t".repeat(1000)
        ),
        true,
    );
    // The checker looks through parentheses for known text in a loop.
    fits_in_one_mib(
        format!(
            "fn f() -> u8 {{ {}\"abc\"{}[1] }}",
            "(".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
}

#[test]
fn an_fstring_with_deep_holes() {
    fits_in_one_mib(
        format!(
            "fn f(a: f32) -> str {{ f\"{{{}a{}:.2}} {{a}}\" }}",
            "(".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
}

#[test]
fn a_long_chain_inside_nested_if_statements() {
    let mut body = format!("let s = {}c;", "c + ".repeat(760));
    for _ in 0..250 {
        body = format!("if t {{ {body} }} t;");
    }
    fits_in_one_mib(format!("fn f(t: bool, c: f32) {{ {body} }}"), true);
}

#[test]
fn nested_parentheses_and_blocks() {
    fits_in_one_mib(
        format!(
            "fn f(a: f32) -> f32 {{ {}a{} }}",
            "(".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(a: f32) -> f32 {{ {}a{} }}",
            "{ ".repeat(250),
            " }".repeat(250)
        ),
        true,
    );
}

#[test]
fn nested_calls_and_pipes() {
    fits_in_one_mib(
        format!(
            "fn g(x: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ {}a{} }}",
            "g(".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn g(x: f32, y: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ {}a{} }}",
            "a |> g(".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(a: tensor[f32; N]) -> tensor[f32; N] {{ {}a{} }}",
            "maximum(a, ".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn g(x: f32) -> f32 {{ x }}\nfn f(a: f32) -> f32 {{ a{} }}",
            " |> g".repeat(1000)
        ),
        true,
    );
}

/// Short-circuits nest regions too: a long `&&` chain is a left spine of
/// `if`s, each holding one right side.
#[test]
fn long_and_nested_short_circuits() {
    fits_in_one_mib(
        format!("fn f(a: bool) -> bool {{ {}a }}", "a && ".repeat(1000)),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(a: bool) -> bool {{ {}a{} }}",
            "a || (".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
}

#[test]
fn nested_indices_arrays_ifs_and_grads() {
    fits_in_one_mib(
        format!(
            "fn f(a: tensor[i64; _]) -> i64 {{ {}0{} }}",
            "a[".repeat(250),
            "]".repeat(250)
        ),
        true,
    );
    // Since Stage G3b2 a tensor has at most 64 dimensions (decision 194),
    // so the 250 nested `[…]` are lists of text, which have no rank.
    fits_in_one_mib(
        format!(
            "fn f() {{ let x = {}\"a\"{}; }}",
            "[".repeat(250),
            "]".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(c: bool) -> f32 {{ {}1.0{} }}",
            "if c { ".repeat(250),
            " } else { 2.0 }".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(c: bool) -> f32 {{ {}{{ 1.0 }} }}",
            "if c { 1.0 } else ".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(a: f32) -> f32 {{ {}a{} }}",
            "grad(".repeat(250),
            ", wrt: a)".repeat(250)
        ),
        true,
    );
}

#[test]
fn the_deepest_valid_dimensions() {
    fits_in_one_mib(
        format!(
            "fn f(x: tensor[f16; N], y: tensor[f16; {}N{}]) -> tensor[f16; N] {{ x }}",
            "(N * ".repeat(250),
            ")".repeat(250)
        ),
        true,
    );
    fits_in_one_mib(
        format!(
            "fn f(x: tensor[f16; N], y: tensor[f16; {}N]) -> tensor[f16; N] {{ x }}",
            "N + ".repeat(1000)
        ),
        true,
    );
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
    fits_in_one_mib(nested_matches(250), true);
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
        fits_in_one_mib(src, true);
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
        fits_in_one_mib(src, true);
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
        // Stage G3b2: a value 250 levels of `list[…]` deep with an unknown
        // at the bottom meets a `let` annotation and a parameter of that
        // depth: `needs_check` walks it to emit a `check` and a
        // `check.call`.
        format!(
            "fn u(x) -> _ {{\n    x\n}}\n\nfn g(x: {strs}) -> i64 {{\n    1\n}}\n\nfn f() {{\n    let x: {strs} = {open}u(\"a\"){close};\n    print(g({open}u(\"b\"){close}));\n}}",
            strs = format!("{}str{}", "list[".repeat(250), "]".repeat(250)),
            open = "[".repeat(250),
            close = "]".repeat(250)
        ),
    ] {
        fits_in_one_mib(src, true);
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
        fits_in_one_mib(src, true);
    }
}

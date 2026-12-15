//! Statements and blocks: tails, block-like statements, `if` as a value,
//! assignment, loops and `return`.

mod common;

use common::{body, diags, parse_error_kinds, sexpr};
use efe_parser::ParseErrorKind as K;

#[test]
fn a_final_expression_without_semicolon_is_the_tail() {
    assert_eq!(body("x"), "(block x)");
    assert_eq!(
        body("let y = 1; y + 1"),
        "(block\n      (let y 1)\n      (+ y 1))"
    );
    assert_eq!(body("f(x);"), "(block\n      (expr (call f x)))");
    assert_eq!(body(""), "(block)");
}

#[test]
fn if_is_an_expression() {
    assert_eq!(
        body("let x = if c { 1 } else { 2 };"),
        "(block\n      (let x (if c (block 1) (block 2))))"
    );
    assert_eq!(
        body("let lr = if s < w { a } else { b };"),
        "(block\n      (let lr (if (< s w) (block a) (block b))))"
    );
}

#[test]
fn block_like_statements_need_no_semicolon() {
    let src = "if a { f(); } while b { g(); } for i in xs { h(i); } { k(); } let z = 0;";
    assert_eq!(
        body(src),
        "(block
      (expr (if a
        (block
          (expr (call f)))))
      (while b
        (block
          (expr (call g))))
      (for i xs
        (block
          (expr (call h i))))
      (expr
        (block
          (expr (call k))))
      (let z 0))"
    );
    // A `;` right after one is accepted.
    assert_eq!(
        body("if a { 1 } else { 2 };"),
        "(block\n      (expr (if a (block 1) (block 2))))"
    );
}

#[test]
fn a_trailing_if_or_block_is_the_value() {
    assert_eq!(
        body("if c { 1 } else { 2 }"),
        "(block (if c (block 1) (block 2)))"
    );
    assert_eq!(body("{ 3 }"), "(block (block 3))");
    // `for` and `while` are statements, never values.
    assert_eq!(body("while c { }"), "(block\n      (while c (block)))");
}

#[test]
fn a_statement_position_if_ends_at_its_brace() {
    // `- 1` is a new statement (a negation), as in Rust.
    assert_eq!(
        body("if c { a } else { b } - 1"),
        "(block\n      (expr (if c (block a) (block b)))\n      (neg 1))"
    );
    // A binary-only operator after it gets a targeted hint.
    let found = diags("fn t() { if c { a } else { b } * 2 }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .2
            .as_deref()
            .unwrap()
            .contains("wrap it in parentheses")
    );
    assert_eq!(
        body("(if c { a } else { b }) * 2"),
        "(block (* (paren (if c (block a) (block b))) 2))"
    );
}

#[test]
fn let_statements() {
    assert_eq!(body("let x = 1;"), "(block\n      (let x 1))");
    assert_eq!(body("let mut x = 1;"), "(block\n      (let mut x 1))");
    assert_eq!(
        body("let mut x: tensor[f32; B] = zeros(B);"),
        "(block\n      (let mut (x: (tensor f32 B)) (call zeros B)))"
    );
}

#[test]
fn assignment_to_valid_places() {
    assert_eq!(body("x = 1;"), "(block\n      (= x 1))");
    assert_eq!(
        body("self.w = w - lr * g;"),
        "(block\n      (= (. self w) (- w (* lr g))))"
    );
    assert_eq!(
        body("θ[i, ..] = 0.0;"),
        "(block\n      (= (index θ i (range () ())) 0.0))"
    );
}

#[test]
fn assignment_to_an_invalid_target() {
    let found = diags("fn t() { f(x) = 1; a + b = 2; }");
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "invalid assignment target");
    assert_eq!(found[0].1, "f(x)");
    assert_eq!(found[1].1, "a + b");
    // The statement is kept, with an `Error` target.
    let out = common::parsed("fn t() { (x) = 1; }");
    assert_eq!(
        efe_parser::to_sexpr(&out.file),
        "(file\n  (fn t ()\n    (block\n      (= (error) 1))))"
    );
}

#[test]
fn assignment_is_not_an_expression() {
    let found = diags("fn t() { x = y = 1; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `;`, found `=`");
    assert!(found[0].2.as_deref().unwrap().contains("cannot be chained"));
    assert_eq!(parse_error_kinds("let a = (x = 1);").len(), 1);
}

#[test]
fn return_with_and_without_value() {
    assert_eq!(body("return;"), "(block\n      (return))");
    assert_eq!(body("return x + 1;"), "(block\n      (return (+ x 1)))");
}

#[test]
fn for_and_while_loops() {
    assert_eq!(
        body("for i in 0..n { s = s + i; }"),
        "(block\n      (for i (range 0 n)\n        (block\n          (= s (+ s i)))))"
    );
    // In a header, `..` does not take the body's `{` as its end.
    assert_eq!(
        body("for i in 0.. { }"),
        "(block\n      (for i (range 0 ()) (block)))"
    );
    // And `x {` is never a struct literal there.
    assert_eq!(body("while go { }"), "(block\n      (while go (block)))");
    assert_eq!(body("for x in xs { }"), "(block\n      (for x xs (block)))");
}

#[test]
fn for_needs_in() {
    let found = diags("fn t() { for i of xs { } }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `in`, found an identifier");
}

#[test]
fn stray_semicolons_and_closers() {
    assert_eq!(parse_error_kinds("fn t() { f();; }"), [K::StraySemi]);
    assert_eq!(
        parse_error_kinds("fn t() { f(); ) }"),
        [K::UnmatchedCloser { delim: ")" }]
    );
    assert_eq!(parse_error_kinds("fn t() { else { } }").len(), 1);
}

#[test]
fn nested_declarations_are_errors() {
    let src = "fn t() {\n    fn inner() { 1 }\n    let x = 1;\n}\n";
    assert_eq!(parse_error_kinds(src), [K::NestedItem { keyword: "fn" }]);
    // The rest of the block still parses.
    let out = common::parsed(src);
    assert!(efe_parser::to_sexpr(&out.file).contains("(let x 1)"));
}

#[test]
fn contextual_keywords_are_names_in_statements() {
    assert_eq!(
        body("let param = 1; let buffer = param; let struct = buffer; let in = struct; in"),
        "(block\n      (let param 1)\n      (let buffer param)\n      (let struct buffer)\n      (let in struct)\n      in)"
    );
    assert_eq!(sexpr("let param = 1;"), "(file\n  (const param 1))");
}

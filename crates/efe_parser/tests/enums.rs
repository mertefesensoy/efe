//! Stage G2a: `enum` items and `match` expressions (decisions 142, 143, 145
//! and 148), and their errors.

mod common;

use common::{body, diags, expr, sexpr};

#[test]
fn an_enum_lists_its_variants_with_named_fields() {
    assert_eq!(
        sexpr(
            "/// A shape.\nenum Shape {\n    /// Round.\n    Circle(r: f32),\n    Rect(w: f32, h: f32),\n    Empty,\n}"
        ),
        "(file\n  (doc \" A shape.\" (enum Shape\n    (doc \" Round.\" (Circle (r: f32)))\n    (Rect (w: f32) (h: f32))\n    (Empty))))"
    );
    // The last `,` is optional, and so is a variant's.
    assert_eq!(
        sexpr("enum E { A, B(x: i64,) }"),
        "(file\n  (enum E\n    (A)\n    (B (x: i64))))"
    );
    assert_eq!(
        sexpr("enum List {\n    Cons(head: i64, tail: List),\n    Nil,\n}"),
        "(file\n  (enum List\n    (Cons (head: i64) (tail: List))\n    (Nil)))"
    );
}

#[test]
fn an_enum_s_mistakes_are_reported() {
    let found = diags("enum E { A(x) }");
    assert_eq!(found.len(), 1, "{found:?}");
    let found = diags("enum E { A B }");
    assert_eq!(found.len(), 1, "{found:?}");
    let found = diags("fn f() {\n    enum E { A }\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.contains("enum"), "{found:?}");
}

#[test]
fn a_match_lists_arms_of_pattern_and_value() {
    assert_eq!(
        expr("match s { Shape.Circle(r) => r, Shape.Rect(w, h: height) => w * height, _ => 0.0 }"),
        "(match s\n    (arm (Shape.Circle r) r)\n    (arm (Shape.Rect w (h height)) (* w height))\n    (arm _ 0.0))"
    );
    // `..` stands for the fields not named, and `_` binds nothing.
    assert_eq!(
        expr("match s { Shape.Rect(w: _, ..) => 1, Shape.Empty => 2 }"),
        "(match s\n    (arm (Shape.Rect (w _) ..) 1)\n    (arm (Shape.Empty) 2))"
    );
    // A block value needs no `,` after it; a last `,` is optional.
    assert_eq!(
        expr("match s { Shape.Empty => { 1 } _ => 2, }"),
        "(match s\n    (arm (Shape.Empty) (block 1))\n    (arm _ 2))"
    );
}

#[test]
fn a_match_is_an_expression_and_a_statement() {
    assert_eq!(
        expr("match s { _ => 1 } + 1"),
        "(+ (match s\n    (arm _ 1)) 1)"
    );
    // In statement position it needs no `;`, as an `if` doesn't.
    assert_eq!(
        body("match s { _ => print(1) }\nprint(2);"),
        "(block\n      (expr (match s\n        (arm _ (call print 1))))\n      (expr (call print 2)))"
    );
    // The value matched may be any expression but a struct literal's
    // look-alike, as an `if` condition.
    assert_eq!(
        expr("match f(x) { _ => 1 }"),
        "(match (call f x)\n    (arm _ 1))"
    );
}

#[test]
fn a_match_s_mistakes_are_reported_with_hints() {
    let found = diags("fn f() {\n    match s { Shape.Empty 1 }\n}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("a `match` arm is `pattern => value`")
    );

    let found = diags("fn f() {\n    match s { Shape.Rect(.., w) => 1 }\n}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("`..` stands for the fields not named, once, at the end"),
        "{found:?}"
    );

    let found = diags("fn f() {\n    match s { + => 1 }\n}");
    assert_eq!(found[0].1, "+");
    assert_eq!(
        found[0].2.as_deref(),
        Some(
            "a pattern is `_`, a variant as in `Shape.Circle(r)`, a literal, a constant, or a range as in `0x30..0x3A`"
        )
    );

    let found = diags("fn f() {\n    match s { _ => 1 _ => 2 }\n}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("separate the arms of a `match` with `,`")
    );

    let found = diags("fn f() {\n    let x = match s;\n}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("a `match` value is followed by its arms in braces: `match v { A => 1, _ => 0 }`")
    );

    let found = diags("fn f() {\n    let x = match s {};\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("a `match` has at least one arm, as in `_ => value`")
    );
}

#[test]
fn match_is_a_keyword_and_enum_stays_a_name() {
    // Decision 150: `match` is a keyword; `enum` is contextual, as `struct`
    // is, so it is a name everywhere but at the start of an item.
    let found = diags("fn f() {\n    let match = 1;\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected a name, found `match`");
    assert_eq!(
        sexpr("fn enum(enum) {\n    let enum = enum.x;\n}"),
        "(file\n  (fn enum (enum)\n    (block\n      (let enum (. enum x)))))"
    );
    assert_eq!(sexpr("let enum = 1;"), "(file\n  (const enum 1))");
}

#[test]
fn a_statement_after_an_arrow_hints_at_a_block() {
    // Decision 151: an arm's value is an expression; a statement there is
    // reported with the hint to put it in a block, quoting it.
    let found = diags(
        "fn f(s) {\n    match s {\n        Shape.Empty => more = false,\n        _ => {}\n    }\n}",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `,` or `}`, found `=`");
    assert_eq!(
        found[0].2.as_deref(),
        Some("an assignment is a statement: put it in a block, as in `=> { more = false; }`")
    );
    let found = diags(
        "fn f(s) -> i64 {\n    match s {\n        List.Nil => return -1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected an expression, found `return`");
    assert_eq!(found[0].1, "return");
    assert_eq!(
        found[0].2.as_deref(),
        Some("`return` is a statement: put it in a block, as in `=> { return -1; }`")
    );
    // Every arm a statement: those errors only, not a missing arm too.
    let found = diags("fn f(s) {\n    match s {\n        _ => return,\n    }\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("`return` is a statement: put it in a block, as in `=> { return; }`")
    );
}

#[test]
fn literal_range_constant_and_or_patterns() {
    // Stage G2b (decisions 143, 146, 154).
    assert_eq!(
        expr(
            "match b { 0x30..0x3A => 1, ..0 | 0x80.. => 2, -1 | DIGIT => 3, \"fn\" | KW => 4, true => 5, _ => 0 }"
        ),
        "(match b\n    (arm (range 0x30 0x3A) 1)\n    (arm (| (range _ 0) (range 0x80 _)) 2)\n    (arm (| -1 DIGIT) 3)\n    (arm (| \"fn\" KW) 4)\n    (arm true 5)\n    (arm _ 0))"
    );
    assert_eq!(
        expr("match s { Shape.Circle(..) | Shape.Empty => 1, _ => 0 }"),
        "(match s\n    (arm (| (Shape.Circle ..) (Shape.Empty)) 1)\n    (arm _ 0))"
    );
    // A float parses, for the checker to report.
    assert_eq!(
        expr("match x { 1.5 => 1, _ => 0 }"),
        "(match x\n    (arm 1.5 1)\n    (arm _ 0))"
    );
}

#[test]
fn a_pattern_s_mistakes_are_reported_with_hints() {
    let found = diags("fn f(b) {\n    match b { .. => 1, _ => 0 }\n}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("a range pattern names at least one bound; `_` matches everything")
    );
    let found = diags("fn f(b) {\n    match b { 1 || 2 => 1, _ => 0 }\n}");
    assert_eq!(found[0].0, "expected `=>`, found `||`");
    assert_eq!(
        found[0].2.as_deref(),
        Some("separate a pattern's alternatives with `|`")
    );
    let found = diags("fn f(b) {\n    match b { f\"x\" => 1, _ => 0 }\n}");
    assert_eq!(found[0].0, "expected a pattern, found an f-string");
}

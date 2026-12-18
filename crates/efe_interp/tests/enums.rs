//! Stage G2a: enum values, `match`, and `==` on enums and structs (decisions
//! 142–149), including the acceptance test of decision 145: a 1,000,000-node
//! list is built, compared, printed and dropped without a stack overflow.

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

const SHAPE: &str =
    "enum Shape {\n    Circle(r: f32),\n    Rect(w: f32, h: f32),\n    Empty,\n}\n\n";

fn with_shape(rest: &str) -> String {
    format!("{SHAPE}{rest}")
}

#[test]
fn the_first_matching_arm_runs_with_its_fields() {
    let src = with_shape(
        "fn area(s: Shape) -> f32 {\n    match s {\n        Shape.Circle(r) => 3.0 * r * r,\n        Shape.Rect(h, w: width) => width * h,\n        Shape.Empty => 0.0,\n    }\n}\n\nfn main() {\n    print(area(Shape.Circle(r: 2.0)), area(Shape.Rect(w: 2.0, h: 5.0)), area(Shape.Empty));\n    match Shape.Rect(w: 1.0, h: 2.0) {\n        Shape.Rect(w: _, ..) => print(\"a rect\"),\n        _ => print(\"something else\"),\n    }\n    match Shape.Empty {\n        Shape.Circle(..) => print(\"round\"),\n        _ => print(\"not round\"),\n    }\n}\n",
    );
    assert_eq!(run(&src), "12.0 10.0 0.0\na rect\nnot round\n");
}

#[test]
fn values_print_as_they_are_built() {
    let src = with_shape(
        "struct Named {\n    name: str;\n    shape: Shape;\n}\n\nfn main() {\n    let n = Named(name: \"box\", shape: Shape.Rect(w: 1.5, h: 2.0));\n    print(n);\n    print(Shape.Empty, Shape.Circle(r: 1.0));\n    print(f\"shape {n.shape}\");\n}\n",
    );
    assert_eq!(
        run(&src),
        "Named(name: \"box\", shape: Shape.Rect(w: 1.5, h: 2.0))\nShape.Empty Shape.Circle(r: 1.0)\nshape Shape.Rect(w: 1.5, h: 2.0)\n"
    );
}

#[test]
fn equality_compares_variants_and_fields() {
    let src = with_shape(
        "struct P {\n    x: i64;\n    s: Shape;\n    t: str;\n}\n\nfn main() {\n    let a = Shape.Rect(w: 1.0, h: 2.0);\n    print(a == Shape.Rect(w: 1.0, h: 2.0), a == Shape.Rect(w: 1.0, h: 3.0), a == Shape.Empty);\n    print(a != Shape.Empty, Shape.Empty == Shape.Empty);\n    let p = P(x: 1, s: a, t: \"t\");\n    print(p == P(x: 1, s: a, t: \"t\"), p == P(x: 1, s: a, t: \"u\"), p == P(x: 2, s: a, t: \"t\"));\n}\n",
    );
    assert_eq!(run(&src), "true false false\ntrue true\ntrue false false\n");
}

#[test]
fn a_value_with_a_nan_field_is_not_equal_to_itself() {
    // As a float `NaN` isn't equal to itself (decision 149).
    let src = with_shape(
        "struct P {\n    x: f32;\n}\n\nfn main() {\n    let nan = 0.0 / 0.0;\n    let p = P(x: nan);\n    let c = Shape.Circle(r: nan);\n    print(p == p, p != p, c == c, c != c);\n    let z = P(x: 0.0);\n    print(z == P(x: -0.0));\n}\n",
    );
    assert_eq!(run(&src), "false true false true\ntrue\n");
}

#[test]
fn untyped_code_checks_at_run_time() {
    // A value of another type than the arms' enum.
    let e = error(&with_shape(
        "fn f(s) -> _ {\n    match s {\n        Shape.Empty => 0,\n        _ => 1,\n    }\n}\n\nfn g(s) -> _ {\n    match s {\n        Shape.Circle(..) => 0,\n        Shape.Rect(..) => 1,\n        Shape.Empty => 2,\n    }\n}\n\nfn main() {\n    print(f(3), g(Shape.Empty));\n    print(g(3));\n}\n",
    ));
    assert!(
        e.starts_with("runtime error: this `match` matches a `Shape`, not `{integer}`\n"),
        "{e}"
    );

    // A field's type is checked where the variant is built.
    let e = error(&with_shape(
        "fn mk(x) -> _ {\n    Shape.Circle(r: x)\n}\n\nfn main() {\n    print(mk(\"wide\"));\n}\n",
    ));
    assert!(e.contains("field `r` of `Shape.Circle`"), "{e}");

    // `==` on a struct with a tensor field, which the checker reports in
    // typed code.
    let e = error(
        "struct T {\n    w: tensor[i64; _];\n}\n\nfn same(a, b) -> _ {\n    a == b\n}\n\nfn main() {\n    print(same(T(w: [1, 2]), T(w: [1, 2])));\n}\n",
    );
    assert!(
        e.starts_with("runtime error: `==` doesn't apply to `T`: its field `w` is a tensor\n"),
        "{e}"
    );

    let e = error(
        "struct P {\n    x: i64;\n}\n\nstruct Q {\n    x: i64;\n}\n\nfn same(a, b) -> _ {\n    a == b\n}\n\nfn main() {\n    print(same(P(x: 1), Q(x: 1)));\n}\n",
    );
    assert!(
        e.starts_with("runtime error: `==` compares two values of one type, not `P` and `Q`\n"),
        "{e}"
    );
}

/// The acceptance test of decision 145: none of building, walking,
/// comparing, printing or dropping a list recurses once per node. Run in
/// debug, where frames are largest, on the interpreter's own thread size.
#[test]
fn a_million_node_list_is_built_compared_printed_and_dropped() {
    let src = "enum List {\n    Cons(head: i64, tail: List),\n    Nil,\n}\n\nfn build(n: i64) -> List {\n    let mut l = List.Nil;\n    for i in 0..n {\n        l = List.Cons(head: i, tail: l);\n    }\n    l\n}\n\nfn sum(l: List) -> i64 {\n    let mut total = 0;\n    let mut cur = l;\n    let mut more = true;\n    while more {\n        match cur {\n            List.Cons(head, tail) => {\n                total = total + head;\n                cur = tail;\n            }\n            List.Nil => {\n                more = false;\n            }\n        }\n    }\n    total\n}\n\nfn main() {\n    let a = build(1000000);\n    let b = build(1000000);\n    print(sum(a), a == b, a != b);\n    let c = List.Cons(head: -1, tail: b);\n    print(a == c);\n    print(a);\n}\n";
    let (out, _) = outcome(src, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("499999500000 true false"));
    assert_eq!(lines.next(), Some("false"));
    let printed = lines.next().expect("the list");
    assert!(
        printed.starts_with("List.Cons(head: 999999, tail: List.Cons(head: 999998, tail: "),
        "{}",
        &printed[..80]
    );
    assert!(printed.ends_with(&format!("List.Nil{}", ")".repeat(1_000_000))));
    assert_eq!(printed.matches("List.Cons(").count(), 1_000_000);
}

// ----- Stage G2b: literal, range, constant and or-patterns -----

#[test]
fn literals_ranges_constants_and_alternatives_match_in_order() {
    let src = "let DIGIT0 = 0x30;\nlet KW_FN = \"fn\";\nlet ON = true;\n\nfn class(b: u8) -> str {\n    match b {\n        DIGIT0..0x3A => \"digit\",\n        0x41..0x5B | 0x61..0x7B => \"letter\",\n        0x20 | 0x09 | 0x0A => \"space\",\n        ..0x20 => \"control\",\n        0x80.. => \"high\",\n        _ => \"other\",\n    }\n}\n\nfn word(w: str) -> i64 {\n    let kw_let = \"let\";\n    match w {\n        KW_FN => 1,\n        kw_let | \"mut\" => 2,\n        _ => 0,\n    }\n}\n\nfn flag(b: bool) -> i64 {\n    match b {\n        ON => 1,\n        false => 0,\n    }\n}\n\nfn sign(x: i8) -> i64 {\n    match x {\n        ..0 => -1,\n        0 => 0,\n        1.. => 1,\n    }\n}\n\nfn first(x: i64) -> i64 {\n    // Partial overlap is fine; the first arm wins (decision 155).\n    match x {\n        0..10 => 1,\n        5..20 => 2,\n        _ => 3,\n    }\n}\n\nfn main() {\n    print(class(0x35), class(0x61), class(0x20), class(0x05), class(0xC3), class(0x2B), class(0x7F));\n    print(word(\"fn\"), word(\"let\"), word(\"mut\"), word(\"x\"));\n    print(flag(true), flag(false), sign(-128), sign(0), sign(127));\n    print(first(7), first(12), first(-1), first(20));\n}\n";
    assert_eq!(
        run(src),
        "digit letter space control high other other\n1 2 2 0\n1 0 -1 0 1\n1 2 3 3\n"
    );
}

#[test]
fn untyped_patterns_check_at_run_time_as_typed_code_compiles() {
    // A value of another kind, and a number its type can't hold: errors
    // when the program runs, where typed code fails to compile.
    let e = error(
        "fn f(x) -> _ {\n    match x {\n        0x30..0x3A => 1,\n        _ => 0,\n    }\n}\n\nfn main() {\n    print(f(\"a\"));\n}\n",
    );
    assert!(
        e.starts_with("runtime error: this `match` matches an integer, not `str`\n"),
        "{e}"
    );
    let e = error(
        "fn f(x) -> _ {\n    match x {\n        300 => 1,\n        _ => 0,\n    }\n}\n\nfn main() {\n    print(f(u8(3)));\n}\n",
    );
    assert!(
        e.starts_with("runtime error: the pattern `300` doesn't fit `u8`, which holds 0 to 255\n"),
        "{e}"
    );
    // A weak value has no type to hold to; it matches by value.
    let out = run(
        "fn f(x) -> _ {\n    match x {\n        300 => 1,\n        _ => 0,\n    }\n}\n\nfn main() {\n    print(f(300), f(3), f(u16(300)));\n}\n",
    );
    assert_eq!(out, "1 0 1\n");
    let e = error(
        "fn f(x) -> _ {\n    match x {\n        \"a\" => 1,\n        _ => 0,\n    }\n}\n\nfn main() {\n    print(f(true));\n}\n",
    );
    assert!(
        e.starts_with("runtime error: this `match` matches a `str`, not `bool`\n"),
        "{e}"
    );
}

/// `examples/enums.efe` (Stage G2b, decision 157) prints exactly this:
/// every failure is the program's own message, not an interpreter error.
#[test]
fn the_enums_example_tokenizes_parses_and_evaluates() {
    let src = include_str!("../../../examples/enums.efe");
    let expected = "\
input:  12 * (3 + 4) - 5
tokens: 12 `*` `(` 3 `+` 4 `)` `-` 5
tree:   (- (* 12 (+ 3 4)) 5)
value:  79
input:  neg 7 + abs (2 - 9) * 3
tokens: `neg` 7 `+` `abs` `(` 2 `-` 9 `)` `*` 3
tree:   (+ (neg 7) (* (abs (- 2 9)) 3))
value:  14
input:  100 / (4 - 2 * 2)
tokens: 100 `/` `(` 4 `-` 2 `*` 2 `)`
tree:   (/ 100 (- 4 (* 2 2)))
error:  division by zero
input:  12 * (3 +)
tokens: 12 `*` `(` 3 `+` `)`
error:  expected a number or `(`, found `)`
input:  2 # 3
error:  unexpected byte 0x23 at byte 2
input:  pow 2 3
error:  unknown word `pow` at byte 0
input:  (1 + 2
tokens: `(` 1 `+` 2
error:  expected `)`, found the end
input:  1 2
tokens: 1 2
error:  unexpected 2 after the expression
";
    assert_eq!(run(&src.replace("\r\n", "\n")), expected);
}

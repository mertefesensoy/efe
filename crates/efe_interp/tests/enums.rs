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
        "Named(name: box, shape: Shape.Rect(w: 1.5, h: 2.0))\nShape.Empty Shape.Circle(r: 1.0)\nshape Shape.Rect(w: 1.5, h: 2.0)\n"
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

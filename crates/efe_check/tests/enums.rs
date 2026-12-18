//! Stage G2a: enums, `match` on variants, and `==` on enums and structs
//! (decisions 142–149). Each rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

const SHAPE: &str =
    "enum Shape {\n    Circle(r: f32),\n    Rect(w: f32, h: f32),\n    Empty,\n}\n\n";

fn with_shape(body: &str) -> String {
    format!("{SHAPE}{body}")
}

#[test]
fn variants_are_built_by_name_and_matched_by_field_name() {
    let src = with_shape(
        "fn area(s: Shape) -> f32 {\n    match s {\n        Shape.Circle(r) => 3.0 * r * r,\n        Shape.Rect(h, w) => w * h,\n        Shape.Empty => 0.0,\n    }\n}\n\nfn main() {\n    let a = Shape.Circle(r: 2.0);\n    let b = Shape.Empty;\n    print(area(a) + area(b));\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "Shape.Circle(r: 2.0)", 0), "Shape");
    assert_eq!(type_of(&src, "Shape.Empty", 0), "Shape");
    assert_eq!(type_of(&src, "3.0 * r * r", 0), "f32");
}

#[test]
fn a_field_binds_under_another_name_or_not_at_all() {
    let src = with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Rect(w: width, h: _) => width,\n        Shape.Circle(..) => 1.0,\n        _ => 0.0,\n    }\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "width", 0), "f32");
}

#[test]
fn a_variant_with_fields_is_built_with_them_by_name() {
    let e = one_error(&with_shape("fn f() {\n    let s = Shape.Circle(2.0);\n}"));
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "the fields of `Shape.Circle` are given by name");
    assert_eq!(e.4.as_deref(), Some("write `Shape.Circle(r: …)`"));

    let e = one_error(&with_shape("fn f() {\n    let s = Shape.Circle;\n}"));
    assert_eq!(e.1, "`Shape.Circle` has fields, so it is built with them");
    assert_eq!(e.4.as_deref(), Some("write `Shape.Circle(r: …)`"));

    let e = one_error(&with_shape("fn f() {\n    let s = Shape.Empty();\n}"));
    assert_eq!(e.1, "`Shape.Empty` has no fields");

    let found = errors(&with_shape("fn f() {\n    let s = Shape.Rect(w: 1.0);\n}"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].1.contains('h'), "{found:#?}");

    let e = one_error(&with_shape(
        "fn f() {\n    let s = Shape.Circle(r: \"x\");\n}",
    ));
    assert_eq!(e.0, K::Mismatch, "{e:#?}");
}

#[test]
fn an_enum_alone_is_not_a_value() {
    let e = one_error(&with_shape("fn f() {\n    let s = Shape;\n}"));
    assert_eq!(e.0, K::NotCallable);
    assert_eq!(e.1, "`Shape` is an enum, not a value");
    assert_eq!(
        e.4.as_deref(),
        Some("name one of its variants, as in `Shape.Circle`")
    );
}

#[test]
fn a_pattern_names_every_field_or_ends_with_rest() {
    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Rect(w) => w,\n        _ => 0.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "this pattern leaves out `h` of `Shape.Rect`");
    assert_eq!(e.2, "Shape.Rect(w)");

    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Circle => 1.0,\n        _ => 0.0,\n    }\n}",
    ));
    assert_eq!(e.1, "this pattern leaves out `r` of `Shape.Circle`");
}

#[test]
fn a_pattern_field_must_exist_and_be_named_once() {
    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Rect(wd, ..) => wd,\n        _ => 0.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::NoField);
    assert_eq!(e.1, "`Shape.Rect` has no field `wd`");
    assert_eq!(e.4.as_deref(), Some("did you mean `w`?"));

    let found = errors(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Rect(w, w: v, h) => w,\n        _ => 0.0,\n    }\n}",
    ));
    assert!(
        found
            .iter()
            .any(|f| f.1 == "field `w` is named twice in this pattern"),
        "{found:#?}"
    );
}

#[test]
fn a_match_on_an_enum_covers_every_variant_or_has_a_wildcard() {
    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Circle(r) => r,\n        Shape.Rect(..) => 1.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::NotExhaustive);
    assert_eq!(e.1, "this `match` doesn't cover `Shape.Empty`");
    assert_eq!(e.2, "s");

    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Empty => 0.0,\n    }\n}",
    ));
    assert_eq!(
        e.1,
        "this `match` doesn't cover `Shape.Circle` and `Shape.Rect`"
    );

    clean(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Empty => 0.0,\n        _ => 1.0,\n    }\n}",
    ));
}

#[test]
fn an_arm_that_can_never_match_is_an_error() {
    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        _ => 0.0,\n        Shape.Empty => 1.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::Unreachable);
    assert_eq!(e.1, "this arm can never match");
    assert_eq!(e.2, "Shape.Empty");
    assert_eq!(
        e.4.as_deref(),
        Some("the `_` at 9:9 already matches everything")
    );

    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Empty => 0.0,\n        Shape.Empty => 1.0,\n        _ => 2.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::Unreachable);
    assert_eq!(
        e.4.as_deref(),
        Some("`Shape.Empty` is already matched at 9:9")
    );
}

#[test]
fn a_pattern_matches_a_value_of_its_enum() {
    let e = one_error(&with_shape(
        "fn f(x: i64) -> f32 {\n    match x {\n        Shape.Empty => 0.0,\n        _ => 1.0,\n    }\n}",
    ));
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "this pattern is a `Shape`, but the value matched is a `i64`"
    );

    let src = format!(
        "{SHAPE}enum Color {{\n    Red,\n    Blue,\n}}\n\nfn f(c: Color) -> f32 {{\n    match c {{\n        Shape.Empty => 0.0,\n        _ => 1.0,\n    }}\n}}"
    );
    let e = one_error(&src);
    assert_eq!(
        e.1,
        "this pattern is a `Shape`, but the value matched is a `Color`"
    );
}

#[test]
fn an_untyped_value_is_matched_against_the_patterns_enum() {
    let src = with_shape(
        "fn f(s) -> _ {\n    match s {\n        Shape.Circle(r) => r,\n        Shape.Rect(..) => 1.0,\n        Shape.Empty => 0.0,\n    }\n}",
    );
    clean(&src);
    let e = one_error(&with_shape(
        "fn f(s) -> _ {\n    match s {\n        Shape.Circle(r) => r,\n    }\n}",
    ));
    assert_eq!(
        e.1,
        "this `match` doesn't cover `Shape.Rect` and `Shape.Empty`"
    );
}

#[test]
fn the_arms_of_a_match_share_a_type_unless_dropped() {
    let e = one_error(&with_shape(
        "fn f(s: Shape) -> f32 {\n    match s {\n        Shape.Empty => 0.0,\n        _ => \"x\",\n    }\n}",
    ));
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "the arms of `match` have different types: `{float}` and `str`"
    );

    clean(&with_shape(
        "fn f(s: Shape) {\n    match s {\n        Shape.Empty => print(\"empty\"),\n        _ => { let x = 1; }\n    }\n}",
    ));
}

#[test]
fn a_recursive_enum_is_a_type_like_any_other() {
    let src = "enum List {\n    Cons(head: i64, tail: List),\n    Nil,\n}\n\nfn sum(l: List) -> i64 {\n    let mut total = 0;\n    let mut cur = l;\n    let mut more = true;\n    while more {\n        match cur {\n            List.Cons(head, tail) => {\n                total = total + head;\n                cur = tail;\n            }\n            List.Nil => { more = false; }\n        }\n    }\n    total\n}\n\nfn main() {\n    print(sum(List.Cons(head: 1, tail: List.Cons(head: 2, tail: List.Nil))));\n}";
    clean(src);
}

#[test]
fn equality_compares_enums_and_structs_field_by_field() {
    let src = with_shape(
        "struct P {\n    x: i64;\n    name: str;\n    s: Shape;\n}\n\nfn f(a: Shape, b: Shape, p: P, q: P) {\n    let e = a == b;\n    let n = p != q;\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "a == b", 0), "bool");
    assert_eq!(type_of(&src, "p != q", 0), "bool");
}

#[test]
fn equality_needs_one_type_and_no_tensor_fields() {
    let e = one_error(
        "struct T {\n    w: tensor[f32; 3];\n}\n\nfn f(a: T, b: T) {\n    let e = a == b;\n}",
    );
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`==` doesn't apply to `T`: its field `w` is a tensor");

    let e = one_error(
        "struct T {\n    w: tensor[f32; 3];\n}\n\nstruct U {\n    t: T;\n}\n\nfn f(a: U, b: U) {\n    let e = a == b;\n}",
    );
    assert_eq!(
        e.1,
        "`==` doesn't apply to `U`: the field of `T` `w` is a tensor"
    );

    let src = format!(
        "{SHAPE}struct P {{\n    x: i64;\n}}\n\nfn f(a: Shape, p: P) {{\n    let e = a == p;\n}}"
    );
    let e = one_error(&src);
    assert_eq!(
        e.1,
        "`==` compares two values of one type, not `Shape` and `P`"
    );

    let e = one_error(&with_shape(
        "fn f(a: Shape, b: Shape) {\n    let e = a < b;\n}",
    ));
    assert_eq!(e.1, "`<` doesn't apply to `Shape`");
}

#[test]
fn a_struct_that_contains_itself_is_an_error() {
    let e = one_error("struct Node {\n    value: i64;\n    next: Node;\n}");
    assert_eq!(e.0, K::StructCycle);
    assert_eq!(
        e.1,
        "struct `Node` contains itself, so no value of it can be built: `Node.next`"
    );
    assert_eq!(e.2, "next");

    let found = errors("struct A {\n    b: B;\n}\n\nstruct B {\n    a: A;\n}");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        "struct `A` contains itself, so no value of it can be built: `A.b` → `B.a`"
    );

    // An enum in between ends the chain.
    clean(
        "struct Node {\n    value: i64;\n    next: Next;\n}\n\nenum Next {\n    More(node: Node),\n    End,\n}",
    );
}

#[test]
fn an_enum_s_fields_are_read_by_matching_it() {
    let e = one_error(&with_shape("fn f(s: Shape) -> f32 {\n    s.r\n}"));
    assert_eq!(e.0, K::NoField);
    assert_eq!(e.1, "`Shape` has no fields");
    assert_eq!(
        e.4.as_deref(),
        Some(
            "match it to read a variant's fields, as in `match v { Shape.Circle(r) => …, _ => … }`"
        )
    );
    let e = one_error(&with_shape("fn f(s: Shape) -> str {\n    str(s)\n}"));
    assert_eq!(e.1, "`str` formats one value, not `Shape`");
    assert_eq!(
        e.4.as_deref(),
        Some("`print` shows it, as does `{v}` in an `f\"…\"` string")
    );
}

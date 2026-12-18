//! Stage G2a: enums, `Shape.Circle` paths and `match` arms (decisions 142,
//! 145 and 148): what each name resolves to, and the errors.

mod common;

use common::{clean, errors, target};
use efe_resolve::{DefKind, ResolveErrorKind as K, Role};

const SHAPE: &str = "enum Shape {\n    Circle(r: f32),\n    Rect(w: f32, h: f32),\n    Empty,\n}\n";

#[test]
fn a_variant_path_names_the_enum_as_a_type_and_the_variant_as_a_value() {
    let src = format!("fn f() -> Shape {{ Shape.Circle(r: 1.0) }}\n{SHAPE}");
    let enum_at = src.find("Shape {\n");
    let (kind, at, role) = target(&src, "Shape.Circle", 0);
    assert_eq!((kind, at, role), (DefKind::Enum, enum_at, Role::Type));
    let (kind, _, role) = target(&src, "Circle(r: 1.0)", 0);
    assert!(matches!(kind, DefKind::Variant { .. }), "{kind:?}");
    assert_eq!(role, Role::Value);
    // The enum is a type in a signature, used before its declaration.
    assert_eq!(target(&src, "Shape {", 0).0, DefKind::Enum);
}

#[test]
fn an_unknown_variant_names_the_closest() {
    let found = errors(&format!(
        "{SHAPE}fn f() {{ let s = Shape.Circel(r: 1.0); }}"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::UnknownVariant);
    assert_eq!(found[0].1, "`Shape` has no variant `Circel`");
    assert_eq!(found[0].2, "Circel");
    assert_eq!(found[0].3.as_deref(), Some("did you mean `Shape.Circle`?"));
}

#[test]
fn variants_and_their_fields_are_named_once() {
    let found = errors("enum E {\n    A,\n    A(x: i64),\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::Duplicate);
    let found = errors("enum E {\n    A(x: i64, x: f32),\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::Duplicate);
}

#[test]
fn a_pattern_names_a_variant_of_an_enum() {
    let src = format!(
        "{SHAPE}fn f(s: Shape) -> f32 {{\n    match s {{\n        Shape.Rect(w, h: height) => w * height,\n        _ => 0.0,\n    }}\n}}"
    );
    clean(&src);
    let (kind, _, _) = target(&src, "Rect(w, h", 0);
    assert!(matches!(kind, DefKind::Variant { .. }), "{kind:?}");
    // The arm's names are locals of the arm.
    assert!(matches!(
        target(&src, "height,", 0).0,
        DefKind::Local { mutable: false }
    ));

    let found = errors(
        "struct P {\n    x: i64;\n}\n\nfn f(p) {\n    match p {\n        P.X => 1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::WrongKind);
    assert_eq!(found[0].1, "`P` is a struct, not an enum");

    let found = errors("fn f(p) {\n    match p {\n        Q.X => 1,\n        _ => 0,\n    }\n}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::UndefinedType);

    let found = errors(&format!(
        "{SHAPE}fn f(s: Shape) -> f32 {{\n    match s {{\n        Shape.Square(..) => 1.0,\n        _ => 0.0,\n    }}\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::UnknownVariant);
}

#[test]
fn an_arm_s_names_are_its_own() {
    let found = errors(&format!(
        "{SHAPE}fn f(s: Shape) -> f32 {{\n    match s {{\n        Shape.Circle(r) => r,\n        _ => r,\n    }}\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`r` is not defined");

    let found = errors(&format!(
        "{SHAPE}fn f(s: Shape) -> f32 {{\n    match s {{\n        Shape.Rect(w: a, h: a) => a,\n        _ => 0.0,\n    }}\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::Duplicate);
}

#[test]
fn a_local_hides_an_enum_of_its_name() {
    // `Shape.Circle` then reads a field of the local, which the checker
    // reports; the resolver looks up no variant.
    clean(&format!("{SHAPE}fn f(Shape) {{ Shape.Circle }}"));
}

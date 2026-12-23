//! `to_bits`, `<type>_from_bits` and the wrapping operations (decisions 285
//! to 287): their types, and each of their errors.

mod common;

use common::{clean, one_error, type_of};
use efe_check::CheckErrorKind as K;

/// Every type `to_bits` takes, with the unsigned type of its width.
const BITS: [(&str, &str); 14] = [
    ("f8e4m3", "u8"),
    ("f8e5m2", "u8"),
    ("f16", "u16"),
    ("bf16", "u16"),
    ("f32", "u32"),
    ("f64", "u64"),
    ("i8", "u8"),
    ("i16", "u16"),
    ("i32", "u32"),
    ("i64", "u64"),
    ("u8", "u8"),
    ("u16", "u16"),
    ("u32", "u32"),
    ("u64", "u64"),
];

#[test]
fn bits_have_the_width_of_their_number_and_its_shape() {
    for (t, u) in BITS {
        let src = format!(
            "fn f(x: {t}, y: tensor[{t}; 2, _]) {{\n    let a = to_bits(x);\n    let b = to_bits(y);\n}}"
        );
        clean(&src);
        assert_eq!(type_of(&src, "to_bits(x)", 0), u);
        assert_eq!(type_of(&src, "to_bits(y)", 0), format!("tensor[{u}; 2, _]"));
        // Back again, for all but the unsigned types themselves.
        let src = format!(
            "fn f(x: {u}, y: tensor[{u}; 2, _]) {{\n    let a = {t}_from_bits(x);\n    let b = {t}_from_bits(y);\n}}"
        );
        if t == u {
            continue;
        }
        clean(&src);
        assert_eq!(type_of(&src, &format!("{t}_from_bits(x)"), 0), t);
        assert_eq!(
            type_of(&src, &format!("{t}_from_bits(y)"), 0),
            format!("tensor[{t}; 2, _]")
        );
    }
}

#[test]
fn an_unknown_element_type_stays_unknown() {
    let src = "fn f(x: tensor[E; ..S], y: tensor[_; 3], u) -> tensor[E; ..S] where E: float {\n    let a = to_bits(x);\n    let b = to_bits(y);\n    let c = to_bits(exp(u));\n    x\n}";
    clean(src);
    assert_eq!(type_of(src, "to_bits(x)", 0), "tensor[_; ..S]");
    assert_eq!(type_of(src, "to_bits(y)", 0), "tensor[_; 3]");
    assert_eq!(type_of(src, "to_bits(exp(u))", 0), "tensor[_]");
}

#[test]
fn wrapping_broadcasts_and_takes_the_other_sides_type() {
    let src = "fn f(x: u8, y: tensor[u8; 2, 3], z: tensor[u8; 3], w: tensor[i4; 3]) {\n    let a = wrapping_add(x, 100);\n    let b = wrapping_sub(y, z);\n    let c = wrapping_mul(2, y);\n    let d = wrapping_mul(w, 7);\n}";
    clean(src);
    assert_eq!(type_of(src, "wrapping_add(x, 100)", 0), "u8");
    assert_eq!(type_of(src, "wrapping_sub(y, z)", 0), "tensor[u8; 2, 3]");
    assert_eq!(type_of(src, "wrapping_mul(2, y)", 0), "tensor[u8; 2, 3]");
    assert_eq!(type_of(src, "wrapping_mul(w, 7)", 0), "tensor[i4; 3]");
    let src = "fn f(x: tensor[E; ..S], y: tensor[E; ..S]) -> tensor[E; ..S] where E: int { wrapping_mul(x, wrapping_add(y, 1)) }";
    clean(src);
    assert_eq!(type_of(src, "wrapping_add(y, 1)", 0), "tensor[E; ..S]");
}

#[test]
fn a_literal_must_fit_the_type_it_takes() {
    let e = one_error("fn f(x: u8) -> u8 { wrapping_add(x, 300) }");
    assert_eq!(
        e.1,
        "integer literal `300` doesn't fit `u8`, which holds 0 to 255"
    );
    let e = one_error("fn f(x: i4) -> i4 { wrapping_mul(x, 8) }");
    assert_eq!(
        e.1,
        "integer literal `8` doesn't fit `i4`, which holds -8 to 7"
    );
    let e = one_error("fn f() -> bf16 { bf16_from_bits(65536) }");
    assert_eq!(
        e.1,
        "integer literal `65536` doesn't fit `u16`, which holds 0 to 65535"
    );
}

#[test]
fn a_number_without_a_type_is_an_error() {
    let bits = "`to_bits` needs a number with a type, since the type decides the bits";
    for (x, hint) in [
        ("1.5", "1.5_f32"),
        ("3", "5_i64"),
        ("[1, 2]", "5_i64"),
        ("zeros(3)", "1.5_f32"),
    ] {
        let e = one_error(&format!("fn f() {{ print(to_bits({x})); }}"));
        assert_eq!((e.0, e.1.as_str()), (K::WrongOperand, bits), "{x}");
        assert_eq!(e.4, Some(format!("write the type, as in `{hint}`")), "{x}");
    }
    // Not even where what is around it has a type.
    for src in [
        "fn f() { print(wrapping_add(200, 100)); }",
        "fn f() -> u8 { wrapping_add(200, 100) }",
        "fn f(x: u8) -> u8 { x + wrapping_add(200, 100) }",
        "fn f() { let a = 200; print(wrapping_add(a, 100)); }",
        "let K = 200;\nfn f() { print(wrapping_add(K, 100)); }",
        "fn f(x: tensor[f32; _]) { print(wrapping_add(len(x), 1)); }",
    ] {
        let e = one_error(src);
        assert_eq!(
            e.1,
            "`wrapping_add` needs a type on one side at least, since the type decides where it wraps",
            "{src}"
        );
    }
}

#[test]
fn a_variable_has_a_type() {
    // `let mut h = 5` makes an `i64` variable, as its slot in the IR says.
    let src =
        "fn f() {\n    let mut h = 5;\n    h = wrapping_mul(h, 3);\n    print(to_bits(h));\n}";
    clean(src);
    assert_eq!(type_of(src, "wrapping_mul(h, 3)", 0), "i64");
    assert_eq!(type_of(src, "to_bits(h)", 0), "u64");
    let e = one_error("fn f(p: u64) { let mut h = 5; h = wrapping_mul(h, p); }");
    assert_eq!(e.0, K::DtypeMismatch);
}

#[test]
fn what_they_refuse() {
    for (t, to) in [("i4", "i8"), ("bool", "u8")] {
        let e = one_error(&format!("fn f(x: {t}) {{ print(to_bits(x)); }}"));
        assert_eq!(
            e.1,
            format!("`to_bits` doesn't apply to `{t}`: no unsigned integer type has its width")
        );
        assert_eq!(e.4, Some(format!("convert it first, as in `{to}(x)`")));
    }
    for t in ["f32", "bool"] {
        let e = one_error(&format!(
            "fn f(x: {t}, y: {t}) {{ print(wrapping_add(x, y)); }}"
        ));
        assert_eq!(e.1, format!("`wrapping_add` works on integers, not `{t}`"));
    }
    let e = one_error("fn f(x: i64) { print(wrapping_add(x, 1.5)); }");
    assert_eq!(e.1, "`wrapping_add` works on integers, not `{float}`");
    // The known side is checked beside an unknown one.
    let e = one_error("fn f(x: f32, u) { print(wrapping_add(u, x)); }");
    assert_eq!(e.1, "`wrapping_add` works on integers, not `f32`");
    let e = one_error("fn f(x: u8, y: u16) { print(wrapping_add(x, y)); }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(
        e.1,
        "`wrapping_add` needs one element type for both, but these are `u8` and `u16`"
    );
    let e = one_error("fn f(x: str) { print(to_bits(x)); }");
    assert_eq!(e.1, "`to_bits` needs a tensor, not `str`");
    one_error("fn f(x: u16) -> f32 { f32_from_bits(x) }");
    one_error("fn f(x: tensor[u8; 2], y: tensor[u8; 3]) { print(wrapping_add(x, y)); }");
    let e = one_error("fn f(x: u8) { print(wrapping_add(x)); }");
    assert_eq!(e.1, "`wrapping_add` takes two integers or integer tensors");
    let e = one_error("fn f(x: u8) { print(to_bits(x: x)); }");
    assert_eq!(e.1, "`to_bits` has no parameter `x`");
}

#[test]
fn an_element_variable_needs_the_right_bound() {
    let e = one_error("fn f(x: tensor[E; ..S], y: tensor[E; ..S]) { print(to_bits(x)); }");
    assert_eq!(
        e.1,
        "`to_bits` needs a numeric element type, but `E` isn't bound to one"
    );
    let e = one_error(
        "fn f(x: tensor[E; ..S], y: tensor[E; ..S]) where E: number { print(wrapping_add(x, y)); }",
    );
    assert_eq!(
        e.1,
        "`wrapping_add` needs an integer element type, but `E` isn't bound to one"
    );
}

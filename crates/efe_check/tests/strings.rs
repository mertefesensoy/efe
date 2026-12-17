//! Stage G1a: `str`, validated UTF-8 indexed by byte offsets (decisions
//! 105, 106, 113 and 114). Each rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

#[test]
fn str_is_a_type_for_annotations_parameters_returns_and_fields() {
    let src = "struct Person {\n    name: str;\n    age: i64;\n}\n\nlet NAME: str = \"Şensoy\";\n\nfn greet(p: Person, greeting: str) -> str {\n    greeting + \" \" + p.name\n}\n\nfn f() {\n    let s: str = greet(Person(name: NAME, age: 1), \"merhaba\");\n    let mut t = \"\";\n    t = t + s;\n}";
    clean(src);
    assert_eq!(type_of(src, "greeting + \" \" + p.name", 0), "str");
    assert_eq!(type_of(src, "\"merhaba\"", 0), "str");
}

#[test]
fn plus_joins_and_comparisons_give_a_bool() {
    let src = "fn f(a: str, b: str) {\n    let c = a + b;\n    let d = a == b;\n    let e = a != b;\n    let g = a < b;\n    let h = a <= b;\n    let i = a > b;\n    let j = a >= b;\n}";
    clean(src);
    assert_eq!(type_of(src, "a + b", 0), "str");
    for op in ["==", "!=", "<", "<=", ">", ">="] {
        assert_eq!(type_of(src, &format!("a {op} b"), 0), "bool", "{op}");
    }
}

#[test]
fn a_str_never_meets_a_number() {
    let e = one_error("fn f(s: str) { let x = s + 1; }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`+` joins two `str` values, not `str` and `{integer}`");
    assert_eq!(e.2, "1");
    let e = one_error("fn f(s: str, x: f32) { let y = x + s; }");
    assert_eq!(e.1, "`+` joins two `str` values, not `str` and `f32`");
    assert_eq!(e.2, "x");
    let e = one_error("fn f(s: str) { let b = s < 3; }");
    assert_eq!(
        e.1,
        "`<` compares two `str` values, not `str` and `{integer}`"
    );
    let e = one_error("fn f(s: str, t: tensor[u8; 3]) { let b = s == t; }");
    assert_eq!(
        e.1,
        "`==` compares two `str` values, not `str` and `tensor[u8; 3]`"
    );
}

#[test]
fn other_operators_do_not_apply_to_str() {
    for op in ["-", "*", "/", "%", "**", "@", ".*", "&&", "||"] {
        let src = format!("fn f(s: str, t: str) {{ let x = s {op} t; }}");
        let e = one_error(&src);
        assert_eq!(e.0, K::WrongOperand, "{op}");
        assert_eq!(e.1, format!("`{op}` doesn't apply to `str`"), "{op}");
    }
    let e = one_error("fn f(s: str) { let x = -s; }");
    assert_eq!(e.1, "`-` doesn't apply to `str`");
    let e = one_error("fn f(s: str) { let x = !s; }");
    assert_eq!(e.1, "`!` doesn't apply to `str`");
}

#[test]
fn len_counts_bytes() {
    let src = "fn f(s: str) -> i64 {\n    len(s)\n}";
    clean(src);
    clean("fn f(s: str) -> u8 { u8(len(s)) }");
    let e = one_error("fn f(s: str) -> i64 { len(s, axis: 0) }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`len` of a `str` takes no `axis:`: it counts bytes");
}

#[test]
fn an_index_is_a_byte_and_a_range_is_a_str() {
    let src = "fn f(s: str, i: i64) {\n    let b = s[i];\n    let c = s[1..i];\n    let d = s[..i];\n    let e = s[i..];\n    let g = s[..];\n}";
    clean(src);
    assert_eq!(type_of(src, "s[i]", 0), "u8");
    for slice in ["s[1..i]", "s[..i]", "s[i..]", "s[..]"] {
        assert_eq!(type_of(src, slice, 0), "str", "{slice}");
    }
    let e = one_error("fn f(s: str) { let x = s[0, 1]; }");
    assert_eq!(e.0, K::Index);
    assert_eq!(e.1, "a `str` takes one index or one range, not 2");
    assert_eq!(
        e.4.as_deref(),
        Some("read a byte as `s[i]`, or a part as `s[a..b]`")
    );
    let e = one_error("fn f(s: str) { let x = s[1.5]; }");
    assert_eq!(e.0, K::Index);
}

#[test]
fn constant_offsets_into_constant_text_are_checked_when_checking() {
    // "Şensoy": `Ş` is two bytes, 0..2, and the whole is seven.
    clean(
        "let NAME = \"Şensoy\";\nfn f() {\n    let a = NAME[0..2];\n    let b = NAME[2..];\n    let c = NAME[7..];\n    let d = NAME[1];\n    let e = \"Şensoy\"[..7];\n}",
    );
    let e = one_error("let NAME = \"Şensoy\";\nfn f() { let a = NAME[1..]; }");
    assert_eq!(e.0, K::Index);
    assert_eq!(
        e.1,
        "byte offset 1 is inside the character `Ş` (bytes 0..2)"
    );
    assert_eq!(e.2, "NAME[1..]");
    assert_eq!(
        e.4.as_deref(),
        Some("slice at a character boundary: 0 or 2")
    );
    let e = one_error("fn f() { let a = \"Şensoy\"[0..9]; }");
    assert_eq!(e.1, "byte offset 9 is out of range: the `str` has 7 bytes");
    let e = one_error("fn f() { let a = \"abc\"[3]; }");
    assert_eq!(e.1, "byte offset 3 is out of range: the `str` has 3 bytes");
    let e = one_error("let K = 4;\nfn f() { let a = \"abc\"[K..]; }");
    assert_eq!(e.1, "byte offset 4 is out of range: the `str` has 3 bytes");
    let e = one_error("fn f() { let a = \"abc\"[2..1]; }");
    assert_eq!(e.1, "the slice starts at byte 2, after its end, byte 1");
    let e = one_error("fn f() { let a = (\"a😀\")[..3]; }");
    assert_eq!(
        e.1,
        "byte offset 3 is inside the character `😀` (bytes 1..5)"
    );
    // An offset or a text known only when the program runs is checked then.
    clean("fn f(s: str, i: i64) { let a = \"Şensoy\"[i..]; let b = s[1..]; }");
}

#[test]
fn a_str_is_not_changed_byte_by_byte() {
    let e = one_error("fn f() {\n    let mut s = \"abc\";\n    s[0] = 65;\n}");
    assert_eq!(e.0, K::NotMutable);
    assert_eq!(e.1, "a `str` can't be changed byte by byte");
    assert_eq!(e.2, "s[0]");
    assert_eq!(
        e.4.as_deref(),
        Some("build a new one: `s = s[..i] + t + s[i + 1..]`")
    );
    // The hint's own code checks.
    clean("fn f(t: str, i: i64) {\n    let mut s = \"abc\";\n    s = s[..i] + t + s[i + 1..];\n}");
    let e = one_error(
        "struct P {\n    name: str;\n}\nfn f() {\n    let mut p = P(name: \"x\");\n    p.name[0..1] = \"y\";\n}",
    );
    assert_eq!(e.1, "a `str` can't be changed byte by byte");
    // A whole field is replaced as any field is.
    clean(
        "struct P {\n    name: str;\n}\nfn f() {\n    let mut p = P(name: \"x\");\n    p.name = \"y\";\n}",
    );
}

#[test]
fn str_is_not_a_tensor_or_a_conversion_yet() {
    let e = one_error("fn f(s: str) { let x = sum(s); }");
    assert_eq!(e.0, K::Mismatch);
    let e = one_error("fn f(s: str) -> tensor[u8; _] { s }");
    assert_eq!(e.0, K::Mismatch);
    // `str(x)` formats a number from Stage G1c on.
    let e = one_error("fn f() { let s = str(3); }");
    assert_eq!(e.0, K::NotCallable);
    assert_eq!(errors("fn f() { let s = str(3); }").len(), 1);
}

#[test]
fn an_array_holds_no_str() {
    let e = one_error("fn f() { let a = [\"a\", \"b\"]; }");
    assert_eq!(e.1, "an array holds numbers or tensors, not `str`");
    assert_eq!(e.2, "\"a\"");
    let e = one_error("fn f(s: str) { let a = [s]; }");
    assert_eq!(e.1, "an array holds numbers or tensors, not `str`");
}

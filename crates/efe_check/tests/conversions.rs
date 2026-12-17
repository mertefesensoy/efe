//! Stage G1c: `str(x)`, `parse_<type>`, the bytes bridge and `f"…"`
//! strings (decisions 108-112, 119 and 123). Each rule's types, and each
//! of its errors.

mod common;

use common::{clean, one_error, type_of};
use efe_check::CheckErrorKind as K;

#[test]
fn str_formats_one_value() {
    let src = "fn f(a: i4, b: bf16, c: bool, s: str, u) {\n    let x = str(a);\n    let y = str(b);\n    let z = str(c);\n    let w = str(s);\n    let v = str(u);\n    let k = str(3);\n}";
    clean(src);
    for e in ["str(a)", "str(b)", "str(c)", "str(s)", "str(u)", "str(3)"] {
        assert_eq!(type_of(src, e, 0), "str", "{e}");
    }
    // Never a decoding: a `u8` row is `from_utf8` (decision 109, amended).
    let e = one_error("fn f(b: tensor[u8; 3]) -> str { str(b) }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`str` formats one value, not `tensor[u8; 3]`");
    assert_eq!(e.4.as_deref(), Some("decode bytes with `from_utf8(b)`"));
    let e = one_error("fn f(t: tensor[f32; 2, 2]) -> str { str(t) }");
    assert_eq!(
        e.4.as_deref(),
        Some("`print` shows a whole tensor, as does `{t}` in an `f\"…\"` string")
    );
    let e = one_error("fn f() -> str { str(1, 2) }");
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "`str` takes one value, not 2");
    let e = one_error("fn f() -> str { str(x: 1) }");
    assert_eq!(e.1, "`str` has no parameter `x`");
}

#[test]
fn parse_and_the_bytes_bridge_have_their_signatures() {
    let src = "fn f(s: str, b: tensor[u8; 4]) {\n    let a = parse_i4(s);\n    let c = parse_u64(s);\n    let d = parse_bf16(s);\n    let e = parse_bool(s);\n    let g = bytes(s);\n    let h = from_utf8(b);\n    let k = from_utf8_lossy(b);\n}";
    clean(src);
    assert_eq!(type_of(src, "parse_i4(s)", 0), "i4");
    assert_eq!(type_of(src, "parse_u64(s)", 0), "u64");
    assert_eq!(type_of(src, "parse_bf16(s)", 0), "bf16");
    assert_eq!(type_of(src, "parse_bool(s)", 0), "bool");
    assert_eq!(type_of(src, "bytes(s)", 0), "tensor[u8; _]");
    assert_eq!(type_of(src, "from_utf8(b)", 0), "str");
    assert_eq!(type_of(src, "from_utf8_lossy(b)", 0), "str");
    // A number isn't text, and bytes are a `u8` row.
    one_error("fn f(n: i64) -> i64 { parse_i64(n) }");
    one_error("fn f(b: tensor[i32; 4]) -> str { from_utf8(b) }");
    one_error("fn f(b: u8) -> str { from_utf8(b) }");
}

#[test]
fn an_fstring_is_a_str_and_its_holes_any_value() {
    let src = "struct P {\n    v: i64;\n}\nfn f(i: i64, l: f32, s: str, t: tensor[f32; 2], p: P, u) -> str {\n    f\"{i} {l:.3} {s:>8} {t} {p} {u} {{}}\"\n}";
    clean(src);
    assert_eq!(
        type_of(src, "f\"{i} {l:.3} {s:>8} {t} {p} {u} {{}}\"", 0),
        "str"
    );
    // Holes are checked as any expression.
    let e = one_error("fn f(s: str) -> str { f\"{s + 1}\" }");
    assert_eq!(e.1, "`+` joins two `str` values, not `str` and `{integer}`");
    // The colon rule (decision 123) on a scalar.
    clean("fn f(x: tensor[f32; 2, 3]) -> str {\n    f\"{mean(softmax(x, axis: 1)):.3}\"\n}");
}

#[test]
fn a_spec_must_read_and_fit_its_value() {
    let cases = [
        (
            "{t:.3}",
            "a format spec applies to one value or a `str`, not `tensor[f32; 3]`",
            ".3",
        ),
        (
            "{n:.3}",
            "a precision (`.N`) is for a float, not an integer",
            ".3",
        ),
        (
            "{x:x}",
            "`x`, `X`, `b` and `o` are for an integer, not a float",
            "x",
        ),
        ("{s:05}", "`0` padding is for a number, not a `str`", "05"),
        (
            "{c:b}",
            "`x`, `X`, `b` and `o` are for an integer, not a `bool`",
            "b",
        ),
        (
            "{p:5}",
            "a format spec applies to one value or a `str`, not `P`",
            "5",
        ),
        (
            "{n:q}",
            "can't read the format spec `q` from `q`: it is `[[fill]align][0][width][.precision][x|X|b|o]`",
            "q",
        ),
        (
            "{n:70000}",
            "a width or precision is at most 65535, not 70000",
            "70000",
        ),
    ];
    for (hole, message, at) in cases {
        let src = format!(
            "struct P {{\n    v: i64;\n}}\nfn f(t: tensor[f32; 3], n: i64, x: f32, s: str, c: bool, p: P) -> str {{\n    f\"{hole}\"\n}}"
        );
        let e = one_error(&src);
        assert_eq!(e.0, K::WrongOperand, "{hole}");
        assert_eq!(e.1, message, "{hole}");
        assert_eq!(e.2, at, "{hole}");
    }
    let e = one_error("fn f(t: tensor[f32; 3]) -> str { f\"{t:.3}\" }");
    assert_eq!(
        e.4.as_deref(),
        Some("drop the spec to show the whole tensor, as `print` does")
    );
    // Every part that fits.
    clean(
        "fn f(n: i64, x: f64, s: str, c: bool, k: u8) -> str {\n    f\"{n:<5} {n:+>5} {n:08} {x:.2} {x:^9.1} {s:*^7} {c:>6} {k:02x} {k:X} {k:b} {k:o} {1:3} {2.5:.1}\"\n}",
    );
    // A spec on a value whose type isn't known here waits for the run.
    clean("fn f(u) -> str {\n    f\"{u:.2}\"\n}");
}

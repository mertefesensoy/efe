//! Stage 4's built-ins: `load_bytes`, `randint`, `sample` and `print_text`
//! (decisions 90–93). Each rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

// ----- load_bytes -----

#[test]
fn load_bytes_gives_a_u8_vector_whose_length_is_known_at_runtime() {
    let src = "fn f() {\n    let a = load_bytes(\"data/x.txt\");\n    let b: tensor[u8; 1000] = load_bytes(\"data/x.txt\");\n    let c: tensor[u8; _] = load_bytes(\"data/x.txt\");\n}";
    clean(src);
    assert_eq!(
        type_of(src, "load_bytes(\"data/x.txt\")", 0),
        "tensor[u8; _]"
    );
    // The element type and the rank are known when checking.
    let e = one_error("fn f() { let a: tensor[i32; _] = load_bytes(\"x\"); }");
    assert_eq!(e.2, "load_bytes(\"x\")");
    one_error("fn f() { let a: tensor[u8; 4, 4] = load_bytes(\"x\"); }");
}

#[test]
fn load_bytes_takes_any_str_as_its_path() {
    // Decision 109: any `str`, not only a literal (Stage G1c).
    clean(
        "let DIR = \"data/\";\nfn f(name: str) {\n    let p = \"data/x\";\n    let a = load_bytes(p);\n    let b = load_bytes(DIR + name);\n    let c = load_bytes(f\"{DIR}{name}.txt\");\n}",
    );
    clean("fn f(p) {\n    let a = load_bytes(p);\n}");
    let e = one_error("fn f() { let a = load_bytes(3); }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(
        e.1,
        "`load_bytes` takes its path as a `str`, not `{integer}`"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("as in `load_bytes(\"data/tinyshakespeare.txt\")`")
    );
    let e = one_error("fn f() { let a = load_bytes(); }");
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "`load_bytes` takes a path, as a `str`");
    let e = one_error("fn f() { let a = load_bytes(\"x\", \"y\"); }");
    assert_eq!(e.0, K::Arguments);
    let e = one_error("fn f() { let a = load_bytes(path: \"x\"); }");
    assert_eq!(e.1, "`load_bytes` has no parameter `path`");
}

// ----- randint -----

#[test]
fn randint_gives_n_i64_values() {
    let src = "let B: i64 = 16;\nfn f(text: tensor[u8; N], k: i64) {\n    let a = randint(0, 10, 8);\n    let b = randint(0, N - 64, B);\n    let c = randint(-5, 5, N);\n    let d = randint(0, 2, k);\n}";
    clean(src);
    assert_eq!(type_of(src, "randint(0, 10, 8)", 0), "tensor[i64; 8]");
    assert_eq!(type_of(src, "randint(0, N - 64, B)", 0), "tensor[i64; B]");
    assert_eq!(type_of(src, "randint(-5, 5, N)", 0), "tensor[i64; N]");
    // A count only known at runtime gives an unknown size.
    assert_eq!(type_of(src, "randint(0, 2, k)", 0), "tensor[i64; _]");
    // Any integer type works for the bounds.
    clean("fn f(k: u8) { let a = randint(0_i32, i32(k), 4); }");
}

#[test]
fn randint_rejects_float_bounds_and_counts_and_an_empty_range() {
    let e = one_error("fn f() { let a = randint(0.5, 10, 4); }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`low` of `randint` is an integer, not `{float}`");
    let e = one_error("fn f(x: f32) { let a = randint(0, x, 4); }");
    assert_eq!(e.1, "`high` of `randint` is an integer, not `f32`");
    let e = one_error("fn f() { let a = randint(0, 10, 4.0); }");
    assert_eq!(
        e.1,
        "the sizes given to `randint` are integers, not `{float}`"
    );
    // Known bounds must leave something to draw: the high one is excluded.
    let e = one_error("let K: i64 = 5;\nfn f() { let a = randint(K, 5, 4); }");
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "`randint` draws from `low..high`, and `5..5` is empty");
    assert_eq!(
        e.4.as_deref(),
        Some("the high bound is excluded: `randint(0, 10, n)` draws 0 to 9")
    );
    one_error("fn f() { let a = randint(3, -3, 4); }");
    let e = one_error("fn f() { let a = randint(0, 10); }");
    assert_eq!(e.1, "`randint` takes a low bound, a high bound and a count");
    let e = one_error("fn f() { let a = randint(0, 10, 4, low: 1); }");
    assert_eq!(e.1, "`randint` has no parameter `low`");
    // In a generic body, an unbounded element type isn't an integer.
    let e = one_error("fn f(x: tensor[E; ..]) where E: number { let a = randint(sum(x), 10, 4); }");
    assert_eq!(
        e.1,
        "`low` of `randint` needs an integer element type, but `E` isn't bound to one"
    );
}

// ----- sample -----

#[test]
fn sample_draws_an_i64_index_per_row_of_the_last_dimension() {
    let src = "fn f(a: tensor[bf16; 4, 256], b: tensor[f32; 256], c: tensor[f32; 2, 3, 5], d) {\n    let x = sample(a);\n    let y = sample(b, temperature: 0.8);\n    let z = sample(c, temperature: 2.0_f32);\n    let w = sample(d);\n}";
    clean(src);
    assert_eq!(type_of(src, "sample(a)", 0), "tensor[i64; 4]");
    assert_eq!(type_of(src, "sample(b, temperature: 0.8)", 0), "i64");
    assert_eq!(
        type_of(src, "sample(c, temperature: 2.0_f32)", 0),
        "tensor[i64; 2, 3]"
    );
    // Untyped logits: an `i64` tensor of unknown shape.
    assert_eq!(type_of(src, "sample(d)", 0), "tensor[i64]");
}

#[test]
fn sample_rejects_integer_or_scalar_logits_and_a_non_float_temperature() {
    let e = one_error("fn f(x: tensor[i32; 8]) { let a = sample(x); }");
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "`sample` needs a float element type for `logits`, but this is `i32`"
    );
    let e = one_error("fn f(x: f32) { let a = sample(x); }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(
        e.1,
        "`sample` needs logits with at least one dimension, not a scalar"
    );
    let e = one_error("fn f(x: tensor[f32; 8]) { let a = sample(x, temperature: 1_i32); }");
    assert_eq!(e.1, "`temperature` of `sample` is a float, not `i32`");
    let e = one_error(
        "fn f(x: tensor[f32; 8], t: tensor[f32; 2]) { let a = sample(x, temperature: t); }",
    );
    assert_eq!(
        e.1,
        "`temperature` of `sample` is a float, not `tensor[f32; 2]`"
    );
    let e = one_error("fn f(x: tensor[f32; 8]) { let a = sample(x, top_k: 4); }");
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "`sample` has no parameter `top_k`");
    assert_eq!(
        e.4.as_deref(),
        Some(
            "`sample` takes logits, and optionally `temperature:`, as in `sample(logits, temperature: 0.8)`"
        )
    );
    one_error("fn f() { let a = sample(); }");
    one_error("fn f(x: tensor[f32; 8]) { let a = sample(x, x); }");
    one_error("fn f() { let a = sample(\"text\"); }");
}

// ----- print_text -----

#[test]
fn print_text_takes_a_u8_scalar_or_row_and_gives_unit() {
    let src = "fn f(t: tensor[u8; 100], m: tensor[u8; 4, 25], u) {\n    print_text(t);\n    print_text(t[0..10]);\n    print_text(t[3]);\n    print_text(m[0]);\n    print_text(65);\n    print_text(u);\n}";
    clean(src);
    assert_eq!(type_of(src, "print_text(t)", 0), "()");
}

#[test]
fn print_text_rejects_other_element_types_and_matrices() {
    let e = one_error("fn f(t: tensor[i32; 10]) { print_text(t); }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(
        e.1,
        "`print_text` prints bytes, a `u8` tensor, not `tensor[i32; 10]`"
    );
    assert_eq!(e.4.as_deref(), Some("convert it to bytes first: `u8(t)`"));
    let e = one_error("fn f() { print_text(1.5); }");
    assert_eq!(
        e.1,
        "`print_text` prints bytes, a `u8` tensor, not `{float}`"
    );
    let e = one_error("fn f(m: tensor[u8; 4, 25]) { print_text(m); }");
    assert_eq!(
        e.1,
        "`print_text` prints a scalar or a row of bytes, not `tensor[u8; 4, 25]`"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("print one row at a time, as in `print_text(x[0])`")
    );
    let e = one_error("fn f() { print_text(\"hello\"); }");
    assert_eq!(e.1, "`print_text` needs a tensor, not `str`");
    let found = errors("fn f(t: tensor[u8; 3]) { print_text(t, t); }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].1, "`print_text` takes one `u8` tensor of bytes");
    // Its value is `()`: it can't stand where a tensor is needed.
    let e = one_error("fn f(t: tensor[u8; 3]) -> i64 { print_text(t) }");
    assert_eq!(e.2, "print_text(t)");
}

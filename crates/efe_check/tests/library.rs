//! The standard library and the built-in rules: library signatures at calls,
//! `where` bounds (at calls and in generic bodies), the special built-ins, and
//! the axis rule.

mod common;

use common::{clean, one_error, type_of};
use efe_check::{CheckErrorKind as K, check};

// ----- The library itself -----

#[test]
fn the_library_checks_cleanly() {
    let src = efe_resolve::library::SOURCE;
    let parsed = efe_parser::parse(src);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let resolved = efe_resolve::resolve_library(src, &parsed.file);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:#?}",
        resolved.diagnostics
    );
    let out = check(src, &parsed.file, &resolved);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
}

#[test]
fn library_signatures_type_their_calls() {
    let src = "fn f(x: tensor[f32; B, N], i: tensor[i64; N]) -> tensor[f32; B, N] {
    let a = relu(x);
    let b = x |> softmax;
    let c = norm(x);
    let d = finite(x);
    let e = sum(i);
    let g = zeros_like(i);
    let h = abs(-3);
    a
}";
    clean(src);
    assert_eq!(type_of(src, "relu(x)", 0), "tensor[f32; B, N]");
    assert_eq!(type_of(src, "x |> softmax", 0), "tensor[f32; B, N]");
    assert_eq!(type_of(src, "norm(x)", 0), "f32");
    assert_eq!(type_of(src, "finite(x)", 0), "tensor[bool; B, N]");
    assert_eq!(type_of(src, "sum(i)", 0), "i64");
    assert_eq!(type_of(src, "zeros_like(i)", 0), "tensor[i64; N]");
    // A literal adapts as before: `abs(-3)` is an integer that defaults to `i64`.
    assert_eq!(type_of(src, "abs(-3)", 0), "i64");
}

#[test]
fn the_model_helpers_check_widths_and_vocabularies() {
    let src = "let V: i64 = 100;
let D: i64 = 8;
fn f(table: tensor[bf16; V, D], tokens: tensor[i32; B, T], targets: tensor[i32; B, T]) -> f32 {
    let x = embed(table, tokens);
    let logits = x |> unembed(table);
    cross_entropy(logits, targets)
}";
    clean(src);
    assert_eq!(
        type_of(src, "embed(table, tokens)", 0),
        "tensor[bf16; B, T, D]"
    );
    assert_eq!(
        type_of(src, "x |> unembed(table)", 0),
        "tensor[bf16; B, T, V]"
    );
    // Targets of the wrong shape, or of a float type.
    let e = one_error(
        "fn f(logits: tensor[f32; _, T, _], targets: tensor[i32; T]) -> f32 { cross_entropy(logits, targets) }",
    );
    assert_eq!(e.0, K::Mismatch);
    let e = one_error(
        "fn f(logits: tensor[f32; B, _], targets: tensor[f32; B]) -> f32 { cross_entropy(logits, targets) }",
    );
    assert_eq!(e.4.as_deref(), Some("convert, as in `i64(targets)`"));
}

#[test]
fn a_bound_rejects_the_wrong_element_type() {
    let e = one_error("fn f(i: tensor[i64; N]) -> tensor[i64; N] { exp(i) }");
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "`exp` needs a float element type for `x`, but this is `i64`"
    );
    assert_eq!(e.4.as_deref(), Some("convert, as in `f32(i)`"));
    // The same wording with an axis.
    let e = one_error("fn f(i: tensor[i64; B, _]) -> tensor[i64; B] { mean(i, axis: 1) }");
    assert_eq!(
        e.1,
        "`mean` needs a float element type for `x`, but this is `i64`"
    );
    one_error("fn f(b: tensor[bool; N]) -> tensor[bool; N] { relu(b) }");
    one_error("fn f(b: tensor[bool; _]) -> bool { sum(b) }");
}

#[test]
fn an_unknown_argument_gives_an_unknown_result() {
    // Gradual in, gradual out: an element type no argument determines is
    // unknown, not its default.
    let src = "fn f(x) { let y = relu(x); }";
    clean(src);
    assert_eq!(type_of(src, "relu(x)", 0), "tensor[_]");
    // A literal beside an unknown argument doesn't decide it either: the
    // unknown argument might be any float.
    let src = "fn clip(g: tensor[E; ..S], m: E) -> tensor[E; ..S] where E: float { g }
fn f(u, x: tensor[bf16; N]) -> tensor[bf16; N] {
    let a = clip(u, 1.0);
    clip(x, 1.0)
}";
    clean(src);
    assert_eq!(type_of(src, "clip(u, 1.0)", 0), "tensor[_]");
    assert_eq!(type_of(src, "clip(x, 1.0)", 0), "tensor[bf16; N]");
}

/// Every built-in, called with no arguments, a `bool` tensor, a struct, and
/// too many arguments: whatever it reports, it never panics, and every
/// invariant holds (no library id leaks into a type, among them).
#[test]
fn every_builtin_survives_wrong_arguments() {
    for name in efe_resolve::prelude::functions() {
        let src = format!(
            "struct Cfg {{ d: i64; }}
fn f(b: tensor[bool; N], x: tensor[f32; N], c: Cfg) -> tensor[f32; N] {{
    {name}();
    {name}(b);
    {name}(c);
    {name}(x, x, x, x, x);
    {name}(x, axis: 0);
    x
}}"
        );
        let _ = common::errors(&src);
    }
}

// ----- `where` bounds -----

#[test]
fn a_bound_lets_a_generic_body_use_literals() {
    clean("fn half(x: tensor[E; N]) -> tensor[E; N] where E: float { x * 0.5 }");
    clean("fn twice(x: tensor[E; N]) -> tensor[E; N] where E: number { x * 2 }");
    clean("fn act(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float { relu(x) * 0.5 }");
    // An integer bound takes an integer literal, not a float one.
    one_error("fn f(x: tensor[E; N]) -> tensor[E; N] where E: int { x * 0.5 }");
}

#[test]
fn without_a_bound_a_generic_body_may_not_assume_one() {
    let e = one_error("fn half(x: tensor[E; N]) -> tensor[E; N] { x * 0.5 }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: float`")
    );
    let e = one_error("fn twice(x: tensor[E; N]) -> tensor[E; N] { x * 2 }");
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: number`")
    );
    // A bounded built-in in an unbounded generic body.
    let e = one_error("fn act(x: tensor[E; N]) -> tensor[E; N] { relu(x) }");
    assert_eq!(
        e.1,
        "`relu` needs a float element type for `x`, but `E` isn't bound to one"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: float`")
    );
    // Operators need numbers, and no bound makes `E` a `bool`: `x + x` would
    // otherwise let `add(b)` add booleans.
    let e = one_error("fn add(x: tensor[E; N]) -> tensor[E; N] { x + x }");
    assert_eq!(
        e.1,
        "`+` needs a numeric element type, but `E` isn't bound to one"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: number`")
    );
    one_error("fn neg(x: tensor[E; N]) -> tensor[E; N] { -x }");
    one_error("fn mm(x: tensor[E; N, N]) -> tensor[E; N, N] { x @ x }");
    one_error("fn lt(x: tensor[E; N], y: tensor[E; N]) -> tensor[bool; N] { x < y }");
    one_error("fn both(x: tensor[E; N], y: tensor[E; N]) -> tensor[bool; N] { x && y }");
    one_error("fn not(x: tensor[E; N], y: tensor[E; N]) -> tensor[bool; N] { !x }");
    one_error("fn when(c: E, x: tensor[E; N]) -> tensor[E; N] { if c { x } else { x } }");
    let e = one_error("fn at(x: tensor[f32; _], i: tensor[E; _], j: E) -> f32 { x[i[0]] }");
    assert_eq!(
        e.4.as_deref(),
        Some("bound it in the signature: `where E: int`")
    );
    // What a bound allows is fine, and so is what needs no bound.
    clean("fn add(x: tensor[E; N]) -> tensor[E; N] where E: number { x + x }");
    clean(
        "fn at(x: tensor[f32; N], i: tensor[E; _], j: E) -> tensor[f32; N] where E: int { x[i[0]..j] }",
    );
    clean("fn same(x: tensor[E; N], y: tensor[E; N]) -> tensor[bool; N] { x == y }");
    clean("fn keep(x: tensor[E; N]) -> tensor[E; N] { zeros_like(x) }");
}

#[test]
fn a_bound_is_checked_at_each_call() {
    let lib = "fn half(x: tensor[E; N]) -> tensor[E; N] where E: float { x * 0.5 }\n";
    clean(&format!(
        "{lib}fn g(x: tensor[bf16; M]) -> tensor[bf16; M] {{ half(x) }}"
    ));
    let e = one_error(&format!(
        "{lib}fn g(x: tensor[i64; M]) -> tensor[i64; M] {{ half(x) }}"
    ));
    assert_eq!(
        e.1,
        "`half` needs a float element type for `x`, but this is `i64`"
    );
    assert_eq!(e.4.as_deref(), Some("convert, as in `f32(x)`"));
    one_error(&format!(
        "{lib}fn g(x: tensor[bool; M]) -> tensor[bool; M] {{ half(x) }}"
    ));
}

// ----- The special built-ins -----

#[test]
fn len_reads_a_size() {
    let src = "fn f(x: tensor[f32; B, T]) -> tensor[f32; B, T - 1] {
    let n = len(x, axis: -1);
    x[.., ..n - 1]
}";
    clean(src);
    // The size, and an integer that adapts like one.
    assert_eq!(type_of(src, "len(x, axis: -1)", 0), "i64");
    clean("fn f(x: tensor[f32; _]) -> f32 { 1.0 / f32(len(x)) }");
    let e = one_error("fn f(x: tensor[f32; _, _]) -> i64 { len(x, axis: 2) }");
    assert_eq!(e.0, K::Index);
    assert_eq!(
        e.1,
        "axis 2 of `len` is out of range for a tensor with 2 dimensions"
    );
    let e = one_error("fn f(x: tensor[f32; _]) -> i64 { len(x, dim: 0) }");
    assert_eq!(e.1, "`len` has no parameter `dim`");
}

#[test]
fn transpose_swaps_two_axes() {
    let src = "fn f(k: tensor[f32; B, T, D]) -> tensor[f32; B, D, T] { transpose(k, -2, -1) }";
    clean(src);
    clean("fn f(k: tensor[f32; T, D]) -> tensor[f32; D, T] { transpose(k) }");
    clean("fn f(k: tensor[f32; B, T, D]) -> tensor[f32; D, T, B] { transpose(k, 0, 2) }");
    let e = one_error("fn f(k: tensor[f32; T, D]) -> tensor[f32; D, T] { transpose(k, 0) }");
    assert_eq!(e.0, K::Arguments);
    // An axis whose value isn't known gives an unknown shape.
    let src = "fn f(k: tensor[f32; _, _], a: i64) { let t = transpose(k, a, 0); }";
    clean(src);
    assert_eq!(type_of(src, "transpose(k, a, 0)", 0), "tensor[f32]");
}

#[test]
fn reshape_keeps_the_number_of_elements() {
    clean("fn f(x: tensor[f32; B, T, D]) -> tensor[f32; B * T, D] { reshape(x, B * T, D) }");
    let e = one_error(
        "fn f(x: tensor[f32; B, T, D]) -> tensor[f32; B * T, 2 * D] { reshape(x, B * T, 2 * D) }",
    );
    assert_eq!(e.0, K::ShapeMismatch);
    assert_eq!(e.1, "`reshape` can't change the number of elements");
    assert_eq!(
        e.3.as_deref(),
        Some("[B, T, D] → [B * T, 2 * D]: B * D * T ≠ 2 * B * D * T")
    );
}

#[test]
fn zeros_and_ones_adapt_like_a_float_literal() {
    clean("fn f(x: tensor[bf16; B, T]) -> tensor[bf16; B, T] { x + zeros(B, T) }");
    let src = "fn f() { let z = ones(2, 3); }";
    clean(src);
    assert_eq!(type_of(src, "ones(2, 3)", 0), "tensor[f32; 2, 3]");
    clean("fn f(x: tensor[i64; B]) -> tensor[i64; B] { x + i64(zeros(B)) }");
    one_error("fn f(x: tensor[i64; B]) -> tensor[i64; B] { x + zeros(B) }");
}

#[test]
fn expand_stretches_sizes_of_one() {
    clean(
        "fn f(x: tensor[f32; B, 1, D], y: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { expand(x, B, T, D) + y }",
    );
    clean(
        "fn f(x: tensor[f32; D], y: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { expand(x, B, T, D) + y }",
    );
    let e = one_error(
        "fn f(x: tensor[f32; B, 2, D], y: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { expand(x, B, T, D) + y }",
    );
    assert_eq!(e.1, "`expand` can only stretch a size of 1");
    assert_eq!(e.3.as_deref(), Some("[B, 2, D] → [B, T, D]: 2 ≠ T"));
}

#[test]
fn a_size_of_one_points_to_expand() {
    let e = one_error(
        "fn f(a: tensor[f32; B, 1, D], b: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { a + b }",
    );
    assert_eq!(
        e.4.as_deref(),
        Some("a size of 1 doesn't stretch by itself; stretch it explicitly: `expand(a, B, T, D)`")
    );
}

#[test]
fn maximum_and_minimum_are_elementwise() {
    let src = "fn f(x: tensor[bf16; B, D]) -> tensor[bf16; B, D] { maximum(x, 0.0) }";
    clean(src);
    clean("fn f(x: tensor[f32; B, D], b: tensor[f32; D]) -> tensor[f32; B, D] { minimum(x, b) }");
    let e =
        one_error("fn f(x: tensor[f32; B], y: tensor[f16; B]) -> tensor[f32; B] { maximum(x, y) }");
    assert_eq!(e.0, K::DtypeMismatch);
    one_error("fn f(x: tensor[bool; B]) -> tensor[bool; B] { maximum(x, x) }");
}

#[test]
fn parameters_and_print() {
    let src = "layer L {\n    param W: tensor[f32; D, D];\n    fn forward(self, x: tensor[f32; D]) -> tensor[f32; D] { x @ self.W }\n}\nfn f(l: L) {\n    let p = parameters(l);\n    print(\"n\", len(p), p: 1);\n}";
    clean(src);
    assert_eq!(type_of(src, "parameters(l)", 0), "tensor[_]");
    let e = one_error("fn f(x: f32) { let p = parameters(x); }");
    assert_eq!(e.1, "`parameters` takes layers, not `f32`");
}

#[test]
fn an_axis_reduces_one_dimension() {
    let src = "fn f(x: tensor[f32; B, _, D]) -> tensor[f32; B, D] { sum(x, axis: 1) }";
    clean(src);
    clean("fn f(x: tensor[f32; B, T, _]) -> tensor[f32; B, T] { mean(x, axis: -1) }");
    clean("fn f(x: tensor[f32; B, T]) -> tensor[f32; B, T] { softmax(x, axis: 0) }");
    clean("fn f(x: tensor[f32; B, T]) -> tensor[f32; B, T] { x |> softmax(axis: 0) }");
    let e = one_error("fn f(x: tensor[i64; B, _]) -> tensor[i64; B] { mean(x, axis: 1) }");
    assert_eq!(
        e.1,
        "`mean` needs a float element type for `x`, but this is `i64`"
    );
    let e = one_error("fn f(x: tensor[f32; B, _]) -> tensor[f32; B] { sum(x, axis: 2) }");
    assert_eq!(e.0, K::Index);
    // A constant axis is known.
    clean("let AXIS = 0;\nfn f(x: tensor[f32; _, T]) -> tensor[f32; T] { max(x, axis: AXIS) }");
}

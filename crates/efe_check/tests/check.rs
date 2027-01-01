//! Type and shape checking, rule by rule. Every rule has a test that accepts
//! and a test that rejects.

mod common;

use common::{checked, clean, errors, one_error, type_of};
use efe_check::{CheckErrorKind as K, type_text};

// ----- Element types -----

#[test]
fn a_literal_takes_the_other_side_s_type() {
    let src = "fn f(x: tensor[bf16; N]) -> tensor[bf16; N] { x * 2 }";
    clean(src);
    assert_eq!(type_of(src, "x * 2", 0), "tensor[bf16; N]");
    assert_eq!(type_of(src, "2", 0), "bf16");
}

#[test]
fn a_float_literal_never_becomes_an_integer() {
    let e = one_error("fn f(x: tensor[i32; N]) -> tensor[i32; N] { x * 0.5 }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(
        e.1,
        "`*` needs one element type on both sides, but these are `tensor[i32; N]` and `{float}`"
            .replace("tensor[i32; N]", "i32")
    );
}

#[test]
fn two_tensors_share_one_element_type() {
    let e = one_error("fn f(a: tensor[bf16; N], b: tensor[f32; N]) -> tensor[f32; N] { a + b }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(e.2, "a + b");
    assert_eq!(e.4.as_deref(), Some("convert one side, as in `bf16(b)`"));
}

#[test]
fn a_scalar_adapts_to_a_tensor_within_its_kind() {
    let src = "fn f(x: tensor[bf16; N], lr: f32) -> tensor[bf16; N] { x * lr }";
    clean(src);
    assert_eq!(type_of(src, "x * lr", 0), "tensor[bf16; N]");
    // An integer scalar never adapts to a float tensor.
    let e = one_error("fn f(x: tensor[f32; N], n: i64) -> tensor[f32; N] { x * n }");
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(e.4.as_deref(), Some("convert the integer: `f32(n)`"));
}

#[test]
fn two_typed_scalars_must_match() {
    let e = one_error("fn f(a: f32, b: f64) -> f32 { a + b }");
    assert_eq!(e.0, K::DtypeMismatch);
    clean("fn f(a: f32, b: f32) -> f32 { a + b }");
}

#[test]
fn an_unannotated_constant_stays_untyped() {
    // `K` adapts like a literal; an annotated one is an `i64`.
    clean("let K = 3;\nfn f(x: tensor[f32; N]) -> tensor[f32; N] { x * K }");
    let e = one_error("let K: i64 = 3;\nfn f(x: tensor[f32; N]) -> tensor[f32; N] { x * K }");
    assert_eq!(e.0, K::DtypeMismatch);
}

#[test]
fn a_size_reads_as_an_untyped_integer() {
    // Your decision: `1.0 / sqrt(D)` and `x / N` work without a conversion.
    let src = "fn f(x: tensor[f32; N]) -> tensor[f32; N] { x / N }";
    clean(src);
    assert_eq!(type_of(src, "x / N", 0), "tensor[f32; N]");
    clean("fn f(x: tensor[f32; N]) -> i64 { N }");
}

#[test]
fn conversions_change_the_element_type() {
    let src = "fn f(x: tensor[f16; N]) -> tensor[f32; N] { f32(x) }";
    clean(src);
    assert_eq!(type_of(src, "f32(x)", 0), "tensor[f32; N]");
    clean("fn f(x: tensor[f16; N]) -> tensor[f32; N] { x |> f32 }");
    let e = one_error("fn f(x: tensor[f16; N]) -> tensor[f32; N] { f32(x, x) }");
    assert_eq!(e.0, K::Arguments);
}

#[test]
fn integer_division_truncates() {
    let src = "fn f(a: i64, b: i64) -> i64 { a / b }";
    clean(src);
    assert_eq!(type_of(src, "a / b", 0), "i64");
}

#[test]
fn arithmetic_needs_numbers() {
    let e = one_error("fn f(m: tensor[bool; N]) -> tensor[bool; N] { m + m }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.1, "`+` doesn't apply to `bool`");
}

#[test]
fn a_let_defaults_its_literal() {
    clean("fn f() -> f32 { let s = 2.0; s }");
    // An immutable `let` of a constant adapts to each use (decision 128);
    // `let mut s = 2;` is an `i64` from then on (decision 40).
    clean("fn f() -> i32 { let s = 2; s }");
    let e = one_error("fn f() -> i32 { let mut s = 2; s }");
    assert_eq!(e.0, K::Mismatch);
    // A value that isn't a constant expression gets its default too.
    let e = one_error("fn f(x: tensor[f32; 4]) -> i32 { let s = len(x); s }");
    assert_eq!(e.0, K::Mismatch);
}

#[test]
fn an_immutable_let_of_a_constant_adapts_to_each_use() {
    // Decision 128: the owner's mask, at two types and with nothing around.
    clean(
        "fn f(w: u32, b: u8) -> u32 {\n    let mask = 0x3F;\n    print(b & mask, mask);\n    w & mask\n}",
    );
    // Built from operators, other adaptive locals and constants.
    clean(
        "let TOP = 0x30;\nfn f(w: u32, b: u8) -> u8 {\n    let low = 0x0F;\n    let both = (low | TOP) + 1;\n    print(w & both);\n    b & !both\n}",
    );
    clean("fn f(w: bf16, x: f32) -> f32 {\n    let lr = 0.1;\n    print(w * lr);\n    x * lr\n}");
    // `let mut`, an annotation, a suffix or a call keeps one type.
    for src in [
        "fn f(w: u32) -> u32 {\n    let mut mask = 0x3F;\n    w & mask\n}",
        "fn f(w: u32) -> u32 {\n    let mask: i64 = 0x3F;\n    w & mask\n}",
        "fn f(w: u32) -> u32 {\n    let mask = 0x3F_i64;\n    w & mask\n}",
        "fn f(w: bf16) -> bf16 {\n    let c = sqrt(2.0);\n    w * c\n}",
    ] {
        let e = one_error(src);
        assert_eq!(e.0, K::DtypeMismatch, "{src}");
    }
    // A top-level `let C = sqrt(2.0);` adapts, since its rule looks at the
    // type; the same line in a function doesn't, which is a compile error,
    // never a silent difference (the owner's note on decision 128).
    clean("let C = sqrt(2.0);\nfn f(w: bf16) -> bf16 {\n    w * C\n}");
}

// ----- Shapes -----

#[test]
fn a_lower_rank_tensor_matches_the_last_dimensions() {
    clean("fn f(x: tensor[f32; B, T, H], b: tensor[f32; H]) -> tensor[f32; B, T, H] { x + b }");
    let e = one_error(
        "fn f(x: tensor[f32; B, T, H], b: tensor[f32; D], d: tensor[f32; D]) -> tensor[f32; B, T, H] { x + b }",
    );
    assert_eq!(e.0, K::ShapeMismatch);
    assert_eq!(e.1, "the shapes of `+` don't match");
    assert_eq!(e.3.as_deref(), Some("[B, T, H] + [D]: H ≠ D"));
}

#[test]
fn size_one_never_stretches() {
    let e = one_error(
        "fn f(x: tensor[f32; B, 1, D], y: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { x + y }",
    );
    assert_eq!(e.3.as_deref(), Some("[B, 1, D] + [B, T, D]: 1 ≠ T"));
}

#[test]
fn unknown_sizes_and_ranks_match_anything() {
    let src =
        "fn f(x: tensor[f32; B, _, D], y: tensor[f32; B, T, D]) -> tensor[f32; B, T, D] { x + y }";
    clean(src);
    assert_eq!(type_of(src, "x + y", 0), "tensor[f32; B, T, D]");
    clean("fn f(x: tensor[f32], y: tensor[f32; B, D]) -> tensor[f32; B, D] { x + y }");
}

#[test]
fn sizes_compare_by_value_and_in_normal_form() {
    clean(
        "let D = 512;\nfn f(x: tensor[f32; 4 * D], y: tensor[f32; 2048]) -> tensor[f32; 2048] { x + y }",
    );
    clean(
        "fn f(a: tensor[f32; B, T], x: tensor[f32; B * T], y: tensor[f32; T * B]) -> tensor[f32; T * B] { x + y }",
    );
    let e = one_error(
        "let D = 512;\nfn f(x: tensor[f32; 4 * D], y: tensor[f32; 2047]) -> tensor[f32; 2047] { x + y }",
    );
    assert_eq!(
        e.3.as_deref(),
        Some("[4 * D] + [2047]: 4 * D (= 2048) ≠ 2047")
    );
}

#[test]
fn star_needs_a_scalar_side() {
    let e = one_error("fn f(a: tensor[f32; N], b: tensor[f32; N]) -> tensor[f32; N] { a * b }");
    assert_eq!(e.0, K::NeedsScalar);
    assert_eq!(e.3.as_deref(), Some("[N] * [N]"));
    assert_eq!(
        e.4.as_deref(),
        Some("use `.*` for elementwise multiplication, or `@` for matrix multiplication")
    );
    clean("fn f(a: tensor[f32; N], b: tensor[f32; N]) -> tensor[f32; N] { a .* b }");
}

// ----- Matrix multiplication -----

#[test]
fn the_owners_matmul_example() {
    let e = one_error(
        "fn f(h: tensor[f16; B, T, D], W_out: tensor[f16; V, D]) -> tensor[f16; B, T, V] {\n    let logits = h @ W_out;\n    logits\n}",
    );
    assert_eq!(e.0, K::MatmulMismatch);
    assert_eq!(e.1, "matmul inner dimensions don't match");
    assert_eq!(e.2, "h @ W_out");
    assert_eq!(e.3.as_deref(), Some("[B, T, D] @ [V, D]: D ≠ V"));
    assert_eq!(e.4.as_deref(), Some("did you mean `h @ W_out.T`?"));
    // And the hint is code the checker accepts.
    clean(
        "fn f(h: tensor[f16; B, T, D], W_out: tensor[f16; V, D]) -> tensor[f16; B, T, V] { h @ W_out.T }",
    );
}

#[test]
fn matmul_batches_and_ranks() {
    let src =
        "fn f(q: tensor[f32; B, T, D], k: tensor[f32; B, D, S]) -> tensor[f32; B, T, S] { q @ k }";
    clean(src);
    assert_eq!(type_of(src, "q @ k", 0), "tensor[f32; B, T, S]");
    let src = "fn f(v: tensor[f32; D], W: tensor[f32; D, V], U: tensor[f32; V, D]) -> f32 { let a = v @ W; let b = U @ v; v @ v }";
    clean(src);
    assert_eq!(type_of(src, "v @ W", 0), "tensor[f32; V]");
    assert_eq!(type_of(src, "U @ v", 0), "tensor[f32; V]");
    assert_eq!(type_of(src, "v @ v", 0), "f32");
    let e = one_error("fn f(x: tensor[f32; N, N], s: f32) -> tensor[f32; N, N] { x @ s }");
    assert_eq!(e.0, K::MatmulMismatch);
}

#[test]
fn transpose_swaps_the_last_two_dimensions() {
    let src = "fn f(x: tensor[f32; B, T, D]) -> tensor[f32; B, D, T] { x.T }";
    clean(src);
    assert_eq!(type_of(src, "x.T", 0), "tensor[f32; B, D, T]");
    let e = one_error("fn f(x: tensor[f32; N]) -> tensor[f32; N] { x.T }");
    assert_eq!(e.1, "`.T` needs at least two dimensions; this has 1");
}

// ----- Calls -----

#[test]
fn sizes_are_bound_fresh_at_each_call() {
    let src = "fn id(x: tensor[f32; N]) -> tensor[f32; N] { x }\nfn g(a: tensor[f32; A], b: tensor[f32; C]) -> tensor[f32; C] { let p: tensor[f32; A] = id(a); id(b) }";
    clean(src);
    assert_eq!(type_of(src, "id(a)", 0), "tensor[f32; A]");
    assert_eq!(type_of(src, "id(b)", 0), "tensor[f32; C]");
}

#[test]
fn a_size_must_be_used_consistently_in_one_call() {
    let e = one_error(
        "fn same(x: tensor[f32; N], y: tensor[f32; N]) -> tensor[f32; N] { x }\nfn g(a: tensor[f32; A], b: tensor[f32; C], c: tensor[f32; C]) -> tensor[f32; A] { same(a, b) }",
    );
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(e.2, "b");
    assert_eq!(
        e.1,
        "mismatched types: argument `y` of `same` should be `tensor[f32; A]`, but this is `tensor[f32; C]`"
    );
}

#[test]
fn plain_sizes_bind_first_then_arithmetic_is_checked() {
    // `x: 2 * N` comes first, but `y: N` binds `N`.
    let f = "fn f(x: tensor[f32; 2 * N], y: tensor[f32; N]) -> tensor[f32; N] { y }\n";
    clean(&format!(
        "{f}fn g(a: tensor[f32; M], b: tensor[f32; 2 * M]) -> tensor[f32; M] {{ f(b, a) }}"
    ));
    let e = one_error(&format!(
        "{f}fn g(a: tensor[f32; M], b: tensor[f32; 3 * M]) -> tensor[f32; M] {{ f(b, a) }}"
    ));
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(e.2, "b");
}

#[test]
fn a_size_no_parameter_names_plainly_cannot_be_inferred() {
    let e = one_error("fn f(x: tensor[f32; 2 * N]) -> tensor[f32; N] { zeros(N) }");
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.1, "`N` can't be inferred from the parameters");
    assert_eq!(e.2, "N");
}

#[test]
fn arguments_by_position_then_by_label() {
    let f = "fn clip(g: tensor[f32; N], max_norm: f32) -> tensor[f32; N] { g }\n";
    clean(&format!(
        "{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ clip(x, max_norm: 1.0) }}"
    ));
    let e = one_error(&format!(
        "{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ clip(x, max_nrm: 1.0) }}"
    ));
    assert_eq!(e.1, "`clip` has no parameter `max_nrm`");
    assert_eq!(e.4.as_deref(), Some("did you mean `max_norm`?"));
    let found = errors(&format!(
        "{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ clip(x) }}"
    ));
    assert_eq!(found[0].1, "`clip` is missing the argument `max_norm`");
    let found = errors(&format!(
        "{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ clip(x, 1.0, 2.0) }}"
    ));
    assert_eq!(found[0].1, "`clip` takes 2 arguments, but 3 were given");
    let found = errors(&format!(
        "{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ clip(x, 1.0, g: x) }}"
    ));
    assert_eq!(found[0].1, "argument `g` is already given by position");
}

#[test]
fn a_pipe_passes_its_input_first() {
    let f = "fn clip(g: tensor[f32; N], max_norm: f32) -> tensor[f32; N] { g }\n";
    let src =
        format!("{f}fn h(x: tensor[f32; M]) -> tensor[f32; M] {{ x |> clip(max_norm: 1.0) }}");
    clean(&src);
    assert_eq!(
        type_of(&src, "x |> clip(max_norm: 1.0)", 0),
        "tensor[f32; M]"
    );
}

#[test]
fn structs_are_built_by_field_name() {
    let s = "struct Config { d: i64; p: f32; }\n";
    let src = format!("{s}let C = Config(d: 512, p: 0.1);");
    clean(&src);
    assert_eq!(type_of(&src, "Config(d: 512, p: 0.1)", 0), "Config");
    let e = one_error(&format!("{s}let C = Config(512, 0.1);"));
    assert_eq!(e.1, "the fields of `Config` are given by name");
    let e = one_error(&format!("{s}let C = Config(d: 512);"));
    assert_eq!(e.1, "`Config` is missing the argument `p`");
    let e = one_error(&format!("{s}let C = Config(d: 512, p: true);"));
    assert_eq!(e.0, K::Mismatch);
}

#[test]
fn struct_dimensions_come_from_the_fields() {
    let src = "struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn f(t: tensor[f16; N, M]) -> tensor[f16; N, M] { let b = Batch(x: t); b.x }";
    clean(src);
    assert_eq!(type_of(src, "Batch(x: t)", 0), "Batch[N, M]");
    assert_eq!(type_of(src, "b.x", 0), "tensor[f16; N, M]");
    let e = one_error("struct S { d: i64; }\nfn f(s: S) -> i64 { s.e }");
    assert_eq!(e.1, "struct `S` has no field `e`");
}

#[test]
fn methods_fields_and_members() {
    let l = "layer L {\n    param W: tensor[f32; D, D];\n    fn forward(self, x: tensor[f32; B, D]) -> tensor[f32; B, D] { x @ self.W }\n}\n";
    let src = format!(
        "let D = 4;\n{l}fn g(l: L, x: tensor[f32; B, D]) -> tensor[f32; B, D] {{ l.forward(x) }}"
    );
    clean(&src);
    assert_eq!(type_of(&src, "l.forward(x)", 0), "tensor[f32; B, D]");
    let found = errors(&format!(
        "let D = 4;\n{l}fn g(l: L) -> tensor[f32; D, D] {{ l.forward }}"
    ));
    assert_eq!(found[0].1, "`forward` is a method; call it");
    let found = errors(&format!(
        "let D = 4;\n{l}fn g(l: L) -> tensor[f32; D, D] {{ l.W(1) }}"
    ));
    assert_eq!(found[0].1, "`W` is a member, not a method");
    let found = errors(&format!(
        "let D = 4;\n{l}fn g(l: L) -> tensor[f32; D, D] {{ l.Wq }}"
    ));
    assert_eq!(found[0].1, "layer `L` has no member `Wq`");
    assert_eq!(found[0].4.as_deref(), Some("did you mean `W`?"));
}

#[test]
fn only_functions_are_called() {
    let e = one_error("fn f(x: i64) -> i64 { x(2) }");
    assert_eq!(e.0, K::NotCallable);
    assert_eq!(e.1, "`x` is not a function");
}

// ----- Statements -----

#[test]
fn only_let_mut_can_be_assigned() {
    let e = one_error("fn f() { let x = 1; x = 2; }");
    assert_eq!(e.0, K::NotMutable);
    assert_eq!(e.1, "can't assign to `x`: it is not declared `let mut`");
    assert_eq!(
        e.4.as_deref(),
        Some("declare it with `let mut x` to change it")
    );
    clean("fn f() { let mut x = 1; x = 2; }");
    let e = one_error("fn f(p: i64) { p = 2; }");
    assert_eq!(e.0, K::NotMutable);
    let e = one_error("fn f() { for i in 0..3 { i = 1; } }");
    assert_eq!(e.0, K::NotMutable);
    clean("fn f(x: tensor[f32; _]) { let mut y = x; y[0] = 1.0; }");
}

#[test]
fn returns_match_the_signature() {
    let e = one_error("fn f() -> f32 { return; }");
    assert_eq!(
        e.1,
        "this function returns `f32`, so `return` needs a value"
    );
    let e = one_error("fn f() { return 1.0; }");
    assert_eq!(e.0, K::Return);
    let e = one_error("fn f() -> f32 { let x = 1.0; }");
    assert_eq!(e.1, "`f` returns `f32`, but its body ends without a value");
    let e = one_error("fn f() { 1.0 }");
    assert_eq!(
        e.1,
        "`f` has no `->`, but its body ends with a value of type `f32`"
    );
    let e = one_error("fn f() -> f32 { true }");
    assert_eq!(e.0, K::Mismatch);
    // A branch that returns fits anywhere.
    clean("fn f(c: bool) -> f32 { if c { return 1.0; } 2.0 }");
}

#[test]
fn conditions_are_bool_scalars() {
    let e = one_error("fn f(n: i64) { if n { } }");
    assert_eq!(e.1, "the condition of `if` must be a `bool`, not `i64`");
    let e = one_error("fn f(n: f32) { while n { } }");
    assert_eq!(e.0, K::WrongOperand);
    let e = one_error("fn f(a: i64) -> bool { a && true }");
    assert_eq!(e.1, "`&&` needs `bool` operands, not `i64`");
}

#[test]
fn if_branches_must_agree() {
    let e = one_error("fn f(c: bool) -> f32 { if c { 1.0 } else { true } }");
    assert_eq!(
        e.1,
        "the branches of `if` have different types: `{float}` and `bool`"
    );
    clean("fn f(c: bool) -> f32 { if c { 1.0 } else { 2.0 } }");
}

#[test]
fn for_runs_over_a_range() {
    clean("fn f() { for i in 0..10 { let j = i + 1; } }");
    let e = one_error("fn f(x: tensor[f32; _]) { for i in x { } }");
    assert_eq!(
        e.1,
        "a `for` loop runs over a range or a list, not `tensor[f32; _]`"
    );
}

#[test]
fn indexing_and_slicing() {
    let src = "let T: i64 = 256;\nfn f(t: tensor[i32; B, T]) -> tensor[i32; B, T - 1] { let r = t[0]; let s = t[.., ..T - 1]; t[.., 1..] }";
    clean(src);
    assert_eq!(type_of(src, "t[0]", 0), "tensor[i32; T]");
    assert_eq!(type_of(src, "t[.., ..T - 1]", 0), "tensor[i32; B, T - 1]");
    assert_eq!(type_of(src, "t[.., 1..]", 0), "tensor[i32; B, T - 1]");
    let e = one_error("fn f(t: tensor[i32; _, _]) -> i32 { t[0, 0, 0] }");
    assert_eq!(e.1, "`t` has 2 dimensions, but 3 indices were given");
    let e = one_error("fn f(t: tensor[i32; _]) -> i32 { t[0.5] }");
    assert_eq!(e.0, K::Index);
}

#[test]
fn constants_in_any_order_and_cycles() {
    clean(
        "let H = 4 * D;\nlet D = 512;\nfn f(x: tensor[f32; H], y: tensor[f32; 2048]) -> tensor[f32; 2048] { x + y }",
    );
    // One error for a cycle, with its path; `C` only waits on it.
    let cycle = |src| {
        let e = one_error(src);
        assert_eq!(e.0, K::ConstCycle);
        e.1
    };
    assert_eq!(
        cycle("let A = B;\nlet B = A;\nlet C = A + 1;"),
        "constant `A` is defined in terms of itself: `A` → `B` → `A`"
    );
    assert_eq!(
        cycle("let A = A;"),
        "constant `A` is defined in terms of itself: `A` → `A`"
    );
    assert_eq!(
        cycle("let N = f();\nfn f() -> i64 { M }\nlet M = g();\nfn g() -> i64 { N }\nfn main() {}"),
        "constant `N` is defined in terms of itself: `N` → `f` → `M` → `g` → `N`"
    );
}

#[test]
fn arrays() {
    let src = "let R = [[0.0, -1.0], [1.0, 0.0]];";
    clean(src);
    assert_eq!(
        type_of(src, "[[0.0, -1.0], [1.0, 0.0]]", 0),
        "tensor[f32; 2, 2]"
    );
    let e = one_error("let R = [[0.0, 1.0], [1.0]];");
    assert_eq!(e.0, K::Mismatch);
}

// ----- One mistake, one error -----

#[test]
fn one_mistake_gives_one_error() {
    // The bad sum is reported; everything built from it stays quiet.
    let found = errors(
        "fn f(a: tensor[f32; N], b: tensor[f16; N]) -> tensor[f32; N] { let c = (a + b) * 2.0 + a; c .* a }",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
}

#[test]
fn nothing_is_unknown_in_a_fully_annotated_program() {
    // No `_`, no unknown rank, no built-in calls: every type is known. A
    // missing rule would show up here as `unknown`.
    let src = "struct Config[D] { w: tensor[f32; D, D]; scale: f32; }
let K: i64 = 4;
layer Lin {
    param W: tensor[f32; K, K];
    fn forward(self, x: tensor[f32; B, K]) -> tensor[f32; B, K] { x @ self.W }
}
fn f(c: Config[K], l: Lin, x: tensor[f32; B, K], n: i64, flag: bool) -> tensor[f32; B, K] {
    let a = l.forward(x);
    let b = a .* x + c.w[0] * c.scale;
    let m = -a;
    let t = a.T;
    let ok = !flag && n > 2 || n == 3;
    let mut acc = x;
    for i in 0..n {
        acc = acc + b;
    }
    while ok {
        acc = acc - m;
    }
    let s = if flag { acc[0, 0] } else { f32(n) };
    let r = [1.0, 2.0];
    let p = (b |> g) @ t;
    acc * s
}
fn g(y: tensor[f32; B, K]) -> tensor[f32; B, K] { y }";
    let (_, resolved, out) = checked(src);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    for (span, ty) in &out.types {
        let text = type_text(ty, &resolved);
        assert!(
            !text.contains("unknown") && !text.contains('_'),
            "{:?} is `{text}`",
            &src[span.range()]
        );
    }
}

#[test]
fn a_loop_variable_has_its_bounds_integer_type() {
    // Literal bounds: `i64`, fixed at the loop, so a float use is an error
    // and every later use still sees an integer.
    let src = "fn f(x: tensor[f32; N]) -> tensor[f32; N] {\n    let mut y = x;\n    for i in 0..3 {\n        y = y * i;\n        let v = x[i];\n    }\n    y\n}";
    let e = one_error(src);
    assert_eq!(e.0, K::DtypeMismatch);
    assert_eq!(e.4.as_deref(), Some("convert the integer: `f32(i)`"));
    // A typed bound gives its type: `i` is an `i32` here.
    let src = "fn g(n: i32, x: tensor[f32; _]) -> f32 {\n    let mut s = 0.0;\n    for i in 0..n {\n        if i < n { s = s + x[i]; }\n        let k: i32 = i;\n    }\n    s\n}";
    clean(src);
    assert_eq!(type_of(src, "i < n", 0), "bool");
    // Bounds of two integer types.
    let e = one_error("fn h(n: i64) { for i in 0_i32..n { } }");
    assert_eq!(
        e.1,
        "the bounds of this range have different types: `i32` and `i64`"
    );
}
#[test]
fn a_constant_used_as_a_size_must_be_an_integer() {
    clean("let K = 4;\nlet M: i32 = 2;\nfn f(x: tensor[f32; K, M]) -> tensor[f32; K, M] { x }");
    let found = errors("let K = 2.5;\nlet M: bool = true;\nfn f(x: tensor[f32; K, M, _]) { }");
    let messages: Vec<&str> = found.iter().map(|f| f.1.as_str()).collect();
    assert_eq!(
        messages,
        [
            "a size must be an integer, but `K` is a float",
            "a size must be an integer, but `M` is `bool`",
        ]
    );
}

#[test]
fn an_if_without_else_has_no_value() {
    // Used as a value: one error, at the `if`, and nothing cascades.
    let e = one_error("fn f(c: bool) -> f32 {\n    let x = if c { 1.0 };\n    2.0\n}");
    assert_eq!(e.1, "this `if` has no `else`, so it has no value");
    assert_eq!(
        e.4.as_deref(),
        Some("add an `else` branch that also gives a `f32`")
    );
    one_error("fn f(c: bool) -> f32 { if c { 1.0 } }");
    one_error("fn g(x: f32) -> f32 { x }\nfn f(c: bool) -> f32 { g(if c { 1.0 }) }");
    one_error("fn f(c: bool, d: bool) -> f32 { if c { 1.0 } else if d { 2.0 } }");
    // As a statement its value is dropped: a statement, with or without `;`,
    // the last expression of a body without `->` or of a loop, and what an
    // `if` or a block there holds in the same place.
    clean("fn f(c: bool, x: f32) -> f32 {\n    if c { x * 2.0 }\n    if c { x * 2.0 };\n    x\n}");
    clean("fn f(c: bool, d: bool, x: f32) {\n    if c { if d { x } } else if d { x }\n}");
    clean("fn f(c: bool, x: f32) {\n    for i in 0..3 { if c { x } }\n    { if c { x } }\n}");
}

// ----- Stage 3a: two rules the IR relies on -----

#[test]
fn zeros_and_ones_make_floats_and_the_hint_converts_them() {
    // Decision 64: where an integer or a `bool` is expected, the hint names
    // that type; and the code it suggests checks clean.
    let cases = [
        (
            "fn f() {\n    let m: tensor[i64; 4] = zeros(4);\n}",
            "`zeros` makes floats; convert it: `i64(zeros(4))`",
            "fn f() {\n    let m: tensor[i64; 4] = i64(zeros(4));\n}",
        ),
        (
            "fn f() -> tensor[bool; 3] { ones(3) }",
            "`ones` makes floats; convert it: `bool(ones(3))`",
            "fn f() -> tensor[bool; 3] { bool(ones(3)) }",
        ),
        (
            "fn g(x: tensor[i32; 2]) -> tensor[i32; 2] { x }\nfn f() { g(zeros(2)); }",
            "`zeros` makes floats; convert it: `i32(zeros(2))`",
            "fn g(x: tensor[i32; 2]) -> tensor[i32; 2] { x }\nfn f() { g(i32(zeros(2))); }",
        ),
        (
            "fn f(l: tensor[f32; 2, 5]) -> f32 { cross_entropy(l, zeros(2)) }",
            "`zeros` makes floats; convert it: `i64(zeros(2))`",
            "fn f(l: tensor[f32; 2, 5]) -> f32 { cross_entropy(l, i64(zeros(2))) }",
        ),
        (
            "fn f(x: f32) { if ones() { x; } }",
            "`ones` makes floats; convert it: `bool(ones())`",
            "fn f(x: f32) { if bool(ones()) { x; } }",
        ),
        (
            "fn f(m: tensor[bool; 2]) -> tensor[bool; 2] { m && ones(2) }",
            "`ones` makes floats; convert it: `bool(ones(2))`",
            "fn f(m: tensor[bool; 2]) -> tensor[bool; 2] { m && bool(ones(2)) }",
        ),
        (
            "fn f(x: tensor[i32; 4]) -> tensor[i32; 4] { x + zeros(4) }",
            "`zeros` makes floats; convert it: `i32(zeros(4))`",
            "fn f(x: tensor[i32; 4]) -> tensor[i32; 4] { x + i32(zeros(4)) }",
        ),
        (
            "fn f(x: tensor[f32; 4]) -> f32 { x[zeros()] }",
            "`zeros` makes floats; convert it: `i64(zeros())`",
            "fn f(x: tensor[f32; 4]) -> f32 { x[i64(zeros())] }",
        ),
    ];
    for (bad, hint, fixed) in cases {
        let e = one_error(bad);
        assert_eq!(e.4.as_deref(), Some(hint), "{bad}");
        clean(fixed);
    }
    // No hint where converting wouldn't fix it (the shapes differ), and none
    // for other calls.
    let e = one_error("fn f() {\n    let m: tensor[i64; 4] = zeros(3);\n}");
    assert_eq!(e.4, None);
    let e = one_error("fn f(x: tensor[f32; 4]) {\n    let m: tensor[i64; 4] = relu(x);\n}");
    assert_eq!(e.4, None);
}

#[test]
fn a_scalar_left_side_of_and_or_needs_a_scalar_right_side() {
    // Decision 74: the left side decides. A scalar short-circuits, so the
    // right side can't be a tensor; the hint's two rewrites check clean.
    let e = one_error("fn f(c: bool, m: tensor[bool; 4]) -> tensor[bool; 4] { c && m }");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(e.2, "m");
    assert_eq!(
        e.1,
        "`&&` with a scalar on the left short-circuits, so its right side must be a scalar `bool` too, but this is a `bool` tensor of shape [4]"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("put the tensor on the left: `m && c`, or expand the scalar: `expand(c, 4) && m`")
    );
    clean("fn f(c: bool, m: tensor[bool; 4]) -> tensor[bool; 4] { m && c }");
    clean("fn f(c: bool, m: tensor[bool; 4]) -> tensor[bool; 4] { expand(c, 4) && m }");
    // `||` too; with a size that isn't known, only the swap is suggested.
    let e = one_error("fn f(c: bool, m: tensor[bool; _]) -> tensor[bool; _] { c || m }");
    assert_eq!(e.4.as_deref(), Some("put the tensor on the left: `m || c`"));
    // Two scalars, two tensors, a tensor on the left, and a right side whose
    // rank isn't known (checked when the program runs) are all fine.
    clean("fn f(a: bool, b: bool) -> bool { a && b || !a }");
    clean("fn f(m: tensor[bool; 4], n: tensor[bool; 4]) -> tensor[bool; 4] { m && n || m }");
    clean("fn f(c: bool, m: tensor[bool; 4]) -> tensor[bool; 4] { m || c }");
    clean("fn f(c: bool, m) -> bool { c && m }");
}

#[test]
fn an_integer_literal_must_fit_its_type() {
    // The owner's four cases: a known type, a folded `-`, a constant, and a
    // literal beyond `i128`. The message gives the type's range.
    let e = one_error("fn f() -> i8 { 300 }");
    assert_eq!(e.0, K::LiteralRange);
    assert_eq!(
        e.1,
        "integer literal `300` doesn't fit `i8`, which holds -128 to 127"
    );
    assert_eq!(e.2, "300");
    let e = one_error("fn f() -> u8 { -1 }");
    assert_eq!(
        e.1,
        "integer literal `-1` doesn't fit `u8`, which holds 0 to 255"
    );
    assert_eq!(e.2, "-1");
    let e = one_error("let X: i4 = 8;");
    assert_eq!(
        e.1,
        "integer literal `8` doesn't fit `i4`, which holds -8 to 7"
    );
    let e = one_error("fn f() -> i64 { 170141183460469231731687303715884105728 }");
    assert_eq!(
        e.1,
        "integer literal `170141183460469231731687303715884105728` doesn't fit `i64`, which holds -9223372036854775808 to 9223372036854775807"
    );
    // A suffix fixes the type; a default `i64` is checked too.
    let e = one_error("fn f() -> u8 { 256_u8 }");
    assert_eq!(
        e.1,
        "integer literal `256_u8` doesn't fit `u8`, which holds 0 to 255"
    );
    one_error("fn f() { let mut k = 9_223_372_036_854_775_808; }");
    // An adaptive local's literal is weak: checked where a use's type is
    // known, when the program runs (decision 128).
    clean("fn f() { let k = 9_223_372_036_854_775_808; }");
    // The `-` is folded first, so the most negative value fits; the edges of
    // every range fit.
    clean("let X: i4 = -8;\nlet Y = -8_i4;\nlet Z: i4 = 7;");
    clean(
        "fn f() -> i8 { -128 }\nfn g() -> i8 { 127 }\nfn h() -> u64 { 18_446_744_073_709_551_615 }",
    );
    clean("fn f() -> i64 { -9_223_372_036_854_775_808 }");
    // Only a `-` written right before the literal folds: `-(8)` is `8` negated.
    one_error("let X: i4 = -(8);");
    // In an array and an index too.
    let found = errors(
        "fn f(x: tensor[u8; 4]) -> u8 {\n    let a: tensor[u8; 2] = [1, 999];\n    x[0] + a[0]\n}",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].2, "999");
}

#[test]
fn a_literal_whose_type_is_known_only_at_runtime_is_checked_then() {
    // Beside an untyped value, or of a dtype variable, the type isn't known
    // here: the interpreter checks it (decision 67).
    clean("fn f(u) { u * 300; }");
    clean("fn f(x: tensor[E; N]) -> tensor[E; N] where E: int { x * 300 }");
    // A literal beyond `i128` fits nothing, whatever its type turns out to be.
    let e = one_error("fn f(u) { u + 340282366920938463463374607431768211456; }");
    assert_eq!(e.0, K::LiteralRange);
    assert_eq!(
        e.1,
        "integer literal `340282366920938463463374607431768211456` is too large for any integer type; the widest, `u64`, holds 0 to 18446744073709551615"
    );
    // An integer literal that becomes a float is a float (decision 69).
    clean("fn f(x: tensor[f16; 4]) -> tensor[f16; 4] { x * 300 }");
    // A weak integer literal past `u64`, or below `i64`, fits no integer
    // type either: a compile error in typed and untyped functions, local
    // constant or not (decision 133's fix).
    for src in [
        "fn f() { let big = 99999999999999999999; }",
        "fn f(u) { let big = 99999999999999999999; }",
        "fn f(u) { u + 99999999999999999999; }",
    ] {
        let e = one_error(src);
        assert_eq!(e.0, K::LiteralRange, "{src}");
        assert_eq!(
            e.1,
            "integer literal `99999999999999999999` is too large for any integer type; the widest, `u64`, holds 0 to 18446744073709551615",
            "{src}"
        );
    }
    let e = one_error("fn f() { let s = -9223372036854775809; }");
    assert_eq!(
        e.1,
        "integer literal `-9223372036854775809` is too small for any integer type; the widest signed one, `i64`, holds -9223372036854775808 to 9223372036854775807"
    );
    // The edges still fit, and a float type variable takes any integer.
    clean("fn f() { let a = 0xFFFF_FFFF_FFFF_FFFF; let b = -9_223_372_036_854_775_808; }");
    clean("fn f(x: tensor[E; 2]) -> tensor[E; 2] where E: float { x * 99999999999999999999 }");
}

#[test]
fn a_constant_value_a_typed_use_cant_hold_is_an_error() {
    // Decision 137: where a constant's value is known while compiling, a
    // typed use that can't hold it is reported then, as `b + 300` is, by the
    // literal check's rules.
    let cases = [
        (
            "fn f(b: u8) -> u8 {\n    let k = 300;\n    b + k\n}",
            "`k` is 300, and `u8` holds only 0 to 255",
            None,
        ),
        (
            "let K = 300;\nfn f(b: u8) -> u8 { b + K }",
            "`K` is 300, and `u8` holds only 0 to 255",
            None,
        ),
        (
            "fn f(w: u32) -> u32 {\n    let full = !0;\n    w & full\n}",
            "`full` is -1, and `u32` holds only 0 to 4294967295",
            Some(
                "an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!u32(0x0F)`",
            ),
        ),
        (
            "fn f(x: f32) -> f32 {\n    let big = 1e39;\n    x * big\n}",
            "`big` is 1e39, beyond the finite range of `f32`",
            Some("the largest finite `f32` is 3.4028235e38; use a wider type for larger values"),
        ),
        (
            "let H = 70000;\nfn f(h: f16) -> f16 { h * H }",
            "`H` is 70000, beyond the finite range of `f16`",
            Some("the largest finite `f16` is 65504; use a wider type for larger values"),
        ),
        (
            "let ALL = 0xFFFF_FFFF_FFFF_FFFF;\nfn f(x: i64) -> i64 { x & ALL }",
            "`ALL` is 18446744073709551615, and `i64` holds only -9223372036854775808 to 9223372036854775807",
            None,
        ),
    ];
    for (src, message, hint) in cases {
        let e = one_error(src);
        assert_eq!(e.0, K::LiteralRange, "{src}");
        assert_eq!(e.1, message, "{src}");
        assert_eq!(e.4.as_deref(), hint, "{src}");
    }
    // What fits, or isn't known: 1e-50 rounds to 0.0 as `x * 1e-50` does; a
    // value from a call is checked when the program runs; `1 / 0` in a
    // function never called stops nothing (decision 129); a `u64` mask
    // serves a `u64`; untyped code learns the type when it runs.
    clean("fn f(x: f32) -> f32 {\n    let tiny = 1e-50;\n    x * tiny + x * 1e-50\n}");
    clean("let C = sqrt(4.0);\nlet D = C * 1e39;\nfn f(x: f32) -> f32 { x * D }");
    clean("fn never() {\n    let d = 1 / 0;\n    print(d);\n}");
    clean("let ALL = 0xFFFF_FFFF_FFFF_FFFF;\nfn f(x: u64) -> u64 { x & ALL }");
    clean("fn f(u) {\n    let k = 300;\n    print(u + k);\n}");
    clean(
        "let M = 0x3F;\nfn f(w: u32, b: u8) -> u8 {\n    let k = 200;\n    print(w & M);\n    b - k + M\n}",
    );
}

#[test]
fn an_integer_constant_from_division_is_never_a_float() {
    // Decision 133's fix: `let q = 7 / 2;` is 3, so `x * q` with an `f32`
    // `x` would be 9.0 where `x * (7 / 2)` is 10.5. Local or top-level,
    // directly or through a constant it names, used as a float: an error.
    let e = one_error("fn f(x: f32) -> f32 {\n    let q = 7 / 2;\n    x * q\n}");
    assert_eq!(e.0, K::IntegerDivision);
    assert_eq!(
        e.1,
        "`q` is an integer computed with `/`, which rounds toward zero, so it can't be used as `f32`"
    );
    assert_eq!(e.2, "q");
    assert_eq!(
        e.4.as_deref(),
        Some("write the division with floats, as in `7.0 / 2.0`, or convert it: `f32(q)`")
    );
    for src in [
        "let Q = 7 / 2;\nfn f(x: f32) -> f32 { x * Q }",
        "let HALF = 1 / 2;\nfn f(x: f64) -> f64 { x + HALF }",
        "fn f(x: f32) -> f32 {\n    let q = 7 / 2;\n    let r = q + 1;\n    x * r\n}",
        "let Q = 7 / 2;\nlet R = Q + 1;\nfn f(x: bf16) -> bf16 { x * R }",
        "let Q = 7 / 2;\nfn f() -> f32 {\n    let r = Q * 2;\n    r\n}",
        // A float context with nothing typed, and a float function.
        "fn f() {\n    let q = 7 / 2;\n    print(q * 1.5);\n}",
        "fn f() {\n    let q = 7 / 2;\n    print(sqrt(q));\n}",
    ] {
        let e = one_error(src);
        assert_eq!(e.0, K::IntegerDivision, "{src}");
    }
    // As an integer, converted explicitly, or divided as floats: fine. And a
    // constant without `/`, like `WARMUP`, works with floats as before.
    clean(
        "let Q = 7 / 2;\nfn f(n: i32, b: u8) -> i32 {\n    let q = 7 / 2;\n    print(b + Q, zeros(Q));\n    n * q + Q\n}",
    );
    clean("let Q = 7 / 2;\nfn f(x: f32) -> f32 {\n    let q = 7 / 2;\n    x * f32(q) + f32(Q)\n}");
    clean("fn f(x: f32) -> f32 {\n    let q = 7.0 / 2;\n    x * q + x * (7 / 2)\n}");
    clean(
        "let WARMUP = 1_000;\nfn f(x: f32, w: bf16) -> f32 {\n    let steps = 200;\n    print(w * steps);\n    x / WARMUP\n}",
    );
    // `let mut` keeps its `i64`, so its use as a float is the usual error.
    let e = one_error("fn f(x: f32) -> f32 {\n    let mut q = 7 / 2;\n    x * q\n}");
    assert_eq!(e.0, K::DtypeMismatch);
}

#[test]
fn weak_values_are_those_no_context_determined() {
    // The table gives them their default, and `weak` lists them: the
    // interpreter lets them adapt, as unsuffixed literals (C4).
    let is_weak = |src: &str, needle: &str| {
        let (_, _, out) = checked(src);
        let at = src.find(needle).expect("needle");
        out.is_weak(efe_parser::Span::new(at, at + needle.len()))
    };
    assert!(is_weak("fn f(u) { u * 300; }", "300"));
    assert!(is_weak("fn f() { print(3); }", "3"));
    // A context, or a rule, determines the rest.
    assert!(!is_weak(
        "fn f(x: tensor[f32; 4]) -> tensor[f32; 4] { x * 2 }",
        "2"
    ));
    assert!(!is_weak("fn f() { let mut k = 3; print(k); }", "3"));
    // An adaptive local's value is weak where the `let` is (decision 128).
    assert!(is_weak("fn f() { let k = 3; print(k); }", "3"));
    assert!(!is_weak("fn f() -> i8 { 100 }", "100"));
    assert_eq!(type_of("fn f(u) { u * 300; }", "300", 0), "i64");
}

/// Decision 246: a literal is in range when its exact decimal, rounded once,
/// is finite. These lie within a hair of the midpoint above the largest value,
/// where reading them as an `f64` first lands on the midpoint itself.
#[test]
fn a_narrow_literal_beside_the_overflow_midpoint_is_judged_exactly() {
    clean(
        "let A: f16 = 65519.99999999999999999999999;\n\
         let B: bf16 = 339617752923046005526922703901628039167.99999999;\n\
         let C: f8e5m2 = -61439.99999999999999999999999;\n\
         let D: f8e4m3 = 464.00000000000000000000000000;",
    );
    // 464 ties to 448, and anything more is past it. This was read as 464.
    one_error("let D: f8e4m3 = 464.00000000000000000000000001;");
    one_error("let D: f8e4m3 = -464.00000000000000000000000001;");
    one_error("let B: bf16 = 339617752923046005526922703901628039168;");
}

/// A constant is an `f64` first. The limit is the middle between the type's largest number and the
/// next step, and on the middle the even one decides: only 464 goes back, to 448.
#[test]
fn a_constant_beside_the_overflow_midpoint_is_judged_by_its_value() {
    for (t, fits, too_large) in [
        ("f16", "65519.99999999999", "65520.0"),
        ("bf16", "3.3961775292304e38", "3.3961775292305e38"),
        ("f8e5m2", "61439.99999999999", "61440.0"),
        ("f8e4m3", "464.0", "464.0000000000001"),
    ] {
        let program = |c: &str| format!("let C = {c};\nfn f(x: {t}) -> {t} {{ x + C }}");
        clean(&program(fits));
        one_error(&program(too_large));
    }
}

#[test]
fn a_literal_must_stay_within_its_float_types_finite_range() {
    // Decision 79: beyond the largest finite value is an error naming it.
    let cases = [
        (
            "let H: f16 = 70000;",
            "integer literal `70000`",
            "f16",
            "65504",
        ),
        (
            "fn f() -> f16 { 1e5 }",
            "float literal `1e5`",
            "f16",
            "65504",
        ),
        (
            "let E: f8e4m3 = 500.0;",
            "float literal `500.0`",
            "f8e4m3",
            "448",
        ),
        (
            "let E: f8e5m2 = 61440.0;",
            "float literal `61440.0`",
            "f8e5m2",
            "57344",
        ),
        (
            "let B: bf16 = 3.4e38;",
            "float literal `3.4e38`",
            "bf16",
            "3.3895314e38",
        ),
        (
            "let X: f32 = 3.5e38;",
            "float literal `3.5e38`",
            "f32",
            "3.4028235e38",
        ),
        (
            "let Y: f64 = 1e309;",
            "float literal `1e309`",
            "f64",
            "1.7976931348623157e308",
        ),
        ("let N: f16 = -1e5;", "float literal `-1e5`", "f16", "65504"),
    ];
    for (src, literal, ty, largest) in cases {
        let e = one_error(src);
        assert_eq!(e.0, K::LiteralRange, "{src}");
        assert_eq!(
            e.1,
            format!("{literal} is beyond the finite range of `{ty}`")
        );
        let hint =
            format!("the largest finite `{ty}` is {largest}; use a wider type for larger values");
        assert_eq!(e.4.as_deref(), Some(hint.as_str()), "{src}");
    }
    // Losing precision is fine: values that round to the largest finite one
    // (65519 to 65504; 464, a tie, to 448, whose last bit is even; 60000 to
    // 57344), the shortest text of `f32`'s largest, tiny values that round
    // to zero.
    clean(
        "let A: f16 = 65504.0;\nlet B: f16 = 65519.0;\nlet C: f8e4m3 = 464.0;\nlet D: f8e5m2 = 60000.0;",
    );
    clean(
        "let E: f32 = 3.4028235e38;\nlet F: f64 = 1.7976931348623157e308;\nlet G: bf16 = 3.38e38;",
    );
    clean("let P: f16 = 0.1;\nlet Q: f8e4m3 = 0.0001;\nlet R: f16 = 65504;");
    // Ties that round up overflow; one past the halfway point too.
    one_error("let A: f16 = 65520.0;");
    one_error("let C: f8e4m3 = 465.0;");
    // A weak literal, or one of a dtype variable, is left to the runtime,
    // where overflow follows decision 69.
    clean("fn f(u) { u * 1e40; }");
    clean("fn f(x: tensor[E; N]) -> tensor[E; N] where E: float { x * 1e40 }");
    // ... but one past `f64`, which no float type holds, is a compile error
    // in typed and untyped code, local or global (decision 245), as a weak
    // integer literal past `u64` is. The largest finite `f64` still fits.
    for src in [
        "fn f() { let c = 1e400; }",
        "let G = 1e400;",
        "fn f(u) { u * 1e400; }",
        "fn f(x: tensor[E; N]) -> tensor[E; N] where E: float { x * 1e400 }",
    ] {
        let e = one_error(src);
        assert_eq!(e.0, K::LiteralRange, "{src}");
        assert_eq!(
            e.1,
            "float literal `1e400` is too large for any float type; the widest, `f64`, holds up to 1.7976931348623157e308",
            "{src}"
        );
    }
    let e = one_error("fn f() { let c = -1e400; }");
    assert_eq!(
        e.1,
        "float literal `-1e400` is too small for any float type; the widest, `f64`, holds down to -1.7976931348623157e308"
    );
    clean("fn f() { let c = 1.7976931348623157e308; let d = -1.7976931348623157e308; }");
    // An integer literal beyond `i128` is too large whatever its type.
    let e = one_error("let Z: f64 = 340282366920938463463374607431768211456;");
    assert!(e.1.contains("is too large for any integer type"), "{}", e.1);
}

// ----- `_` as a type (decision 126) -----

#[test]
fn an_underscore_type_is_unknown() {
    // `-> _` returns a value of a type not written down; `_` works wherever
    // a type is written, as an unknown one.
    clean(
        "fn twice(x) -> _ {\n    x * 2\n}\n\nfn f(a: _, b: i64) -> i64 {\n    let c: _ = a;\n    b\n}\n\nstruct S {\n    v: _;\n}\n",
    );
    // A body ending without a value is fine for `-> _`: `()` is a type too.
    clean("fn f(x) -> _ {\n    print(x);\n}");
    // Without `->`, a value of a known type is still a compile error.
    let e = one_error("fn g(x: i64) { x + 1 }");
    assert_eq!(
        e.1,
        "`g` has no `->`, but its body ends with a value of type `i64`"
    );
}

#[test]
fn a_tensor_has_at_most_64_dimensions() {
    // Stage G3b2 (decision 194): a literal and a list of sizes.
    let nest = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
    let ones = |n: usize| vec!["1"; n].join(", ");
    clean(&format!(
        "fn f() {{\n    let a = {};\n    let z = zeros({});\n}}",
        nest(64),
        ones(64)
    ));
    let e = one_error(&format!("fn f() {{\n    let a = {};\n}}", nest(65)));
    assert_eq!(e.0, K::RankLimit);
    assert_eq!(
        e.1,
        "a tensor has at most 64 dimensions, and this array would have 65"
    );
    let e = one_error(&format!("fn f() {{\n    let z = zeros({});\n}}", ones(65)));
    assert_eq!(
        e.1,
        "a tensor has at most 64 dimensions, and `zeros` was given 65 sizes"
    );
    let e = one_error(&format!(
        "fn f(x: f32) {{\n    let z = reshape(x, {});\n}}",
        ones(65)
    ));
    assert_eq!(
        e.1,
        "a tensor has at most 64 dimensions, and `reshape` was given 65 sizes"
    );
    // A built-in's result past the limit: `embed` adds one dimension.
    let e = one_error(&format!(
        "fn f(w: tensor[f32; 5, 2], t: tensor[i64; {}]) {{\n    let e = embed(w, t);\n}}",
        ones(64)
    ));
    assert_eq!(
        e.1,
        "a tensor has at most 64 dimensions, and `embed` would give 65"
    );
}

/// `&&` and `||` need `bool`s on both sides, and a side that isn't one is an
/// error beside a value of unknown type too. `x || u` with a float `x` lowered
/// to an `if` on a float, which the verifier refused.
#[test]
fn a_logical_operand_of_another_type_is_an_error_beside_an_unknown_one() {
    for (e, op, shown) in [
        ("x || u", "||", "f32"),
        ("u || x", "||", "f32"),
        ("1.5 && u", "&&", "{float}"),
        ("u && 2", "&&", "{integer}"),
        ("n || u", "||", "tensor[i64; 2]"),
    ] {
        let src = format!("fn f(x: f32, n: tensor[i64; 2], u) {{ {e}; }}");
        let found = one_error(&src);
        let shown = if shown.starts_with("tensor") {
            "i64"
        } else {
            shown
        };
        assert_eq!(
            found.1,
            format!("`{op}` needs `bool` operands, not `{shown}`"),
            "{src}"
        );
    }
    clean("fn f(c: bool, m: tensor[bool; 2], u) { c && u; u || c; m || u; u && m; }");
}

/// Where an `if` or a `match` meets an expected type directly, each known
/// branch must fit it beside an unknown one (decision 269). Through a variable
/// it is checked when the program runs.
#[test]
fn each_known_branch_fits_a_type_expected_directly() {
    let wrong = "if c { u } else { 1.5 }";
    let head = "struct S { n: i64; }\nlayer L { param w: tensor[f32; 2]; fn m(self, n: i64) { } }\nfn take(n: i64) { }\nfn same[type T](a: T, b: T) -> T { a }\n";
    for (what, body) in [
        ("this `let`", format!("let m: i64 = {wrong};")),
        ("this `let`", format!("let m: i64 = ({wrong});")),
        (
            "this `let`",
            format!("let m: i64 = {{ let q = 1; {wrong} }};"),
        ),
        (
            "this `let`",
            "let m: i64 = if c { u } else if c { u } else { 1.5 };".to_owned(),
        ),
        (
            "this `let`",
            "let m: i64 = if c { 1.5 } else { u };".to_owned(),
        ),
        (
            "this `let`",
            "let m: i64 = match k { Option.Some(..) => u, Option.None => 1.5 };".to_owned(),
        ),
        ("the returned value", format!("return {wrong};")),
        ("argument `n` of `take`", format!("take({wrong});")),
        ("argument `n` of `m`", format!("l.m({wrong});")),
        ("field `n` of `S`", format!("S(n: {wrong});")),
        ("argument `b` of `same`", format!("same(x, {wrong});")),
        ("the assigned value", format!("let mut m = x; m = {wrong};")),
    ] {
        let src =
            format!("{head}fn f(c: bool, k: Option[i64], l: L, x: i64, u) -> i64 {{ {body} x }}");
        let found = errors(&src);
        assert!(!found.is_empty(), "{src}");
        assert!(
            found[0].1.starts_with("mismatched types: ")
                && found[0]
                    .1
                    .contains("should be `i64`, but this is `{float}`"),
            "{what}: {}",
            found[0].1
        );
    }
    let src = format!("{head}fn f(c: bool, x: i64, u) -> i64 {{ {wrong} }}");
    assert!(
        one_error(&src)
            .1
            .contains("the result of `f` should be `i64`")
    );
    // A branch that fits, and an untyped literal that can, are fine.
    clean(&format!(
        "{head}fn f(c: bool, x: i64, u) -> i64 {{ let m: i64 = if c {{ u }} else {{ 1 }}; let n: f32 = if c {{ u }} else {{ 1 }}; same(x, if c {{ u }} else {{ x }}); if c {{ u }} else {{ m }} }}"
    ));
    // Not directly: nothing to say until it runs.
    clean(&format!(
        "{head}fn f(c: bool, x: i64, u) {{ let n = {wrong}; let m: i64 = n; }}"
    ));
    // Branches that disagree with each other are one error.
    one_error("fn f(c: bool) -> f32 { if c { 1.0 } else { true } }");
}

/// What decision 267 leaves an error: an integer that `/` rounded, and one
/// with a type of its own.
#[test]
fn a_rounded_or_typed_integer_is_still_no_float() {
    for src in [
        "fn main() { let a = 1 / 4; print(sqrt(a)); }",
        "let H = 1 / 2;\nfn main() { print(sqrt(H)); }",
    ] {
        assert!(
            one_error(src).1.contains("is an integer computed with `/`"),
            "{src}"
        );
    }
    for src in [
        "fn main() { print(sqrt(1_i64)); }",
        "fn main() { let mut a = 9; print(sqrt(a)); }",
        "fn f(n: i64) { print(sqrt(n)); }",
    ] {
        assert_eq!(
            one_error(src).1,
            "`sqrt` needs a float element type for `x`, but this is `i64`",
            "{src}"
        );
    }
    clean("fn main() { let a = 9; print(sqrt(a), sqrt(1 / 4)); }");
}

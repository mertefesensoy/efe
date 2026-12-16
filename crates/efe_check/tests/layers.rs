//! Layers as values: building them from initializers and named members,
//! their gradients, and the arithmetic of a training step, `model - lr * g`.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

/// A small layer used by several tests: two initialized params and a buffer
/// without an initializer.
const LIN: &str = "let D: i64 = 4;
layer Lin {
    param W: tensor[f32; D, D] = normal(D, D, std: 0.02);
    param b: tensor[f32; D] = zeros(D);
    buffer mask: tensor[bool; D];
    fn forward(self, x: tensor[f32; B, D]) -> tensor[f32; B, D] { x @ self.W + self.b }
}
";

fn with_lin(body: &str) -> String {
    format!("{LIN}{body}")
}

// ----- Building a layer -----

#[test]
fn a_layer_is_built_from_its_initializers_and_named_members() {
    let src = with_lin(
        "fn f(m: tensor[bool; D], w: tensor[f32; D, D]) -> Lin {\n    let a = Lin(mask: m);\n    Lin(mask: m, W: w)\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "Lin(mask: m)", 0), "Lin");
}

#[test]
fn a_member_without_an_initializer_must_be_given() {
    let e = one_error(&with_lin("fn f() -> Lin { Lin() }"));
    assert_eq!(e.0, K::Arguments);
    assert_eq!(e.1, "`Lin(…)` needs `mask`, which has no initializer");
    assert_eq!(e.4.as_deref(), Some("pass it by name: `Lin(mask: …)`"));
}

#[test]
fn members_are_given_by_name_and_checked() {
    let e = one_error(&with_lin("fn f(m: tensor[bool; D]) -> Lin { Lin(m) }"));
    assert_eq!(e.1, "the members of `Lin` are given by name");
    let e = one_error(&with_lin(
        "fn f(m: tensor[bool; D]) -> Lin { Lin(mask: m, Wq: m) }",
    ));
    assert_eq!(e.1, "layer `Lin` has no member `Wq`");
    assert_eq!(e.4.as_deref(), Some("did you mean `W`?"));
    let e = one_error(&with_lin(
        "fn f(m: tensor[bool; D]) -> Lin { Lin(mask: m, forward: m) }",
    ));
    assert_eq!(
        e.1,
        "`forward` is a method, not a member to build `Lin` with"
    );
    // A member given twice is a name error already (`DuplicateArgument`).
    let e = one_error(&with_lin(
        "fn f(m: tensor[bool; D], w: tensor[i64; D]) -> Lin { Lin(mask: m, W: w) }",
    ));
    assert_eq!(
        e.1,
        "mismatched types: member `W` of `Lin` should be `tensor[f32; D, D]`, but this is `tensor[i64; D]`"
    );
}

#[test]
fn a_layers_own_sizes_agree_across_the_members_given() {
    let src = "layer Aff {\n    param W: tensor[f32; _I, O];\n    param b: tensor[f32; O];\n}\n";
    clean(&format!(
        "{src}fn f(w: tensor[f32; 3, 5], b: tensor[f32; 5]) -> Aff {{ Aff(W: w, b: b) }}"
    ));
    let e = one_error(&format!(
        "{src}fn f(w: tensor[f32; 3, 5], b: tensor[f32; 4]) -> Aff {{ Aff(W: w, b: b) }}"
    ));
    assert_eq!(e.0, K::Mismatch);
}

#[test]
fn initializers_are_checked_against_their_member() {
    let e = one_error("let D: i64 = 4;\nlayer L {\n    param W: tensor[f32; D, D] = zeros(D);\n}");
    assert_eq!(
        e.1,
        "mismatched types: the initializer of `W` should be `tensor[f32; D, D]`, but this is `tensor[f32; D]`"
    );
    // A layer's own sizes can be read in an initializer, as values.
    clean("layer L {\n    param W: tensor[f32; K, K] = normal(K, K, std: 0.02);\n}");
    clean(
        "layer L {\n    buffer keep: tensor[bool; K] = bool(ones(K));\n    param W: tensor[f32; K];\n}",
    );
}

#[test]
fn a_param_is_a_float_tensor_or_a_layer() {
    let e =
        one_error("layer L {\n    param idx: tensor[i64; N];\n    buffer m: tensor[f32; N];\n}");
    assert_eq!(
        e.1,
        "a `param` is trained, so it must be a float tensor or a layer, but `idx` is `tensor[i64; N]`"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("make it a `buffer`: `buffer idx: tensor[i64; N];`")
    );
    clean(
        "layer A {\n    param W: tensor[bf16; 2] = zeros(2);\n}\nlayer B {\n    param a: A = A();\n}",
    );
}

#[test]
fn a_layer_may_not_contain_itself() {
    let e = one_error("layer A {\n    param a: A;\n}");
    assert_eq!(e.0, K::LayerCycle);
    assert_eq!(
        e.1,
        "layer `A` contains itself, so it can never be built: `A.a`"
    );
    // Through another layer: one error for the cycle, not one per layer.
    let e = one_error("layer P {\n    param q: Q;\n}\nlayer Q {\n    param p: P;\n}");
    assert_eq!(
        e.1,
        "layer `P` contains itself, so it can never be built: `P.q` → `Q.p`"
    );
}

#[test]
fn layers_hold_layers() {
    let src = with_lin(
        "layer Model {\n    param lin: Lin;\n    fn forward(self, x: tensor[f32; B, D]) -> tensor[f32; B, D] { self.lin.forward(x) }\n}\nfn f(m: Model) -> tensor[f32; D, D] { m.lin.W }\nfn g(l: Lin) -> Model { Model(lin: l) }",
    );
    clean(&src);
}

// ----- Gradients and the training step -----

#[test]
fn the_gradient_of_a_layer_is_a_layer() {
    let src = with_lin(
        "fn f(m: Lin, x: tensor[f32; _, D], lr: f32) -> Lin {\n    let loss = sum(m.forward(x));\n    let g = grad(loss, wrt: m);\n    m - lr * g\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "grad(loss, wrt: m)", 0), "Lin");
    assert_eq!(type_of(&src, "lr * g", 0), "Lin");
    assert_eq!(type_of(&src, "m - lr * g", 0), "Lin");
}

#[test]
fn layer_arithmetic_is_member_by_member() {
    clean(&with_lin(
        "fn f(m: Lin, g: Lin, n: f32) -> Lin {\n    let a = 2 * g;\n    let b = g * 0.5;\n    let c = g / n;\n    let d = -g;\n    m + g - a\n}",
    ));
    // The global norm of a layer, for clipping.
    let src = with_lin(
        "fn f(g: Lin, max_norm: f32) -> Lin {\n    let n = norm(g);\n    if n <= max_norm { g } else { g * (max_norm / n) }\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "norm(g)", 0), "f32");
}

#[test]
fn layer_arithmetic_rejects_the_rest() {
    let other = "layer O {\n    param W: tensor[f32; 2];\n}\n";
    let e = one_error(&format!(
        "{}{other}fn f(m: Lin, o: O) -> Lin {{ m + o }}",
        LIN
    ));
    assert_eq!(
        e.1,
        "`+` needs two layers of one type, but these are `Lin` and `O`"
    );
    let e = one_error(&with_lin("fn f(m: Lin) -> Lin { m * m }"));
    assert_eq!(e.0, K::NeedsScalar);
    let e = one_error(&with_lin(
        "fn f(m: Lin, x: tensor[f32; D]) -> Lin { m + x }",
    ));
    assert_eq!(
        e.1,
        "`+` takes a layer only with another `Lin`, not `tensor[f32; D]`"
    );
    let e = one_error(&with_lin("fn f(m: Lin, n: i64) -> Lin { n * m }"));
    assert_eq!(e.1, "a layer scales by a float, not `i64`");
    assert_eq!(e.4.as_deref(), Some("convert it: `f32(n)`"));
    let e = one_error(&with_lin(
        "fn f(m: Lin, x: tensor[f32; D]) -> Lin { x * m }",
    ));
    assert_eq!(
        e.1,
        "a layer scales by a float scalar, not `tensor[f32; D]`"
    );
    one_error(&with_lin("fn f(m: Lin) -> Lin { 4.0 / m }"));
    let e = one_error(&with_lin("fn f(m: Lin) -> Lin { m @ m }"));
    assert_eq!(e.1, "`@` doesn't apply to a layer");
}

#[test]
fn grad_is_taken_with_respect_to_floats_or_layers() {
    let e = one_error("fn f(l: f32, i: tensor[i64; N]) -> tensor[i64; N] { grad(l, wrt: i) }");
    assert_eq!(
        e.1,
        "`grad` is taken with respect to a float tensor or a layer, not `tensor[i64; N]`"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("integers have no gradient; take it with respect to a float tensor")
    );
    let e = one_error("struct S { x: f32; }\nfn f(l: f32, s: S) { let g = grad(l, wrt: s); }");
    assert_eq!(
        e.4.as_deref(),
        Some("take it with respect to one of the struct's float fields, as in `wrt: s.x`")
    );
    clean("fn f(l: f32, x: tensor[bf16; N]) -> tensor[bf16; N] { grad(l, wrt: x) }");
}

/// Decision 66: `wrt:` is a parameter, or a path of fields and members
/// from one, ending at a float tensor or a layer that isn't a buffer.
#[test]
fn wrt_names_a_parameter_or_a_path_from_one() {
    let layers = "\
layer Lin {
    param W: tensor[f32; 2, 2] = ones(2, 2);
    buffer n: tensor[f32; 2] = zeros(2);
}
layer Two {
    param first: Lin;
}
struct Data { model: Lin; x: tensor[f32; 2]; }
";
    // Parameters, `self`, and paths through layers and structs.
    clean(&format!(
        "{layers}fn a(m: Two, x: tensor[f32; 2]) -> Lin {{ grad(sum(m.first.W) + sum(x), wrt: m.first) }}
fn b(d: Data) -> tensor[f32; 2] {{ grad(sum(d.x), wrt: (d.x)) }}
fn c(d: Data) -> Lin {{ grad(sum(d.model.W), wrt: d.model) }}"
    ));
    clean(
        "layer L {\n    param W: tensor[f32; 2] = ones(2);\n    fn g(self) -> tensor[f32; 2] { grad(sum(self.W), wrt: self.W) }\n}",
    );
    let move_hint = "move the step into a function that takes the model as a parameter, and take `grad` there, as `train_step` does in `examples/tiny_transformer.efe`";
    let local = one_error(
        "fn f(x: tensor[f32; 3]) -> tensor[f32; 3] {\n    let y = x * 2.0;\n    grad(sum(y), wrt: y)\n}",
    );
    assert_eq!(local.0, K::WrtPath);
    assert_eq!(
        local.1,
        "`grad` is taken with respect to a parameter of this function, or a field or member of one, but `y` is a local"
    );
    assert_eq!(local.4.as_deref(), Some(move_hint));
    let e = one_error(
        "fn f() -> f32 {\n    let mut acc = 0.0;\n    for i in 0..3 { acc = acc + 1.0; }\n    grad(acc, wrt: acc)\n}",
    );
    assert!(e.1.ends_with("but `acc` is a local"), "{}", e.1);
    let e = one_error(
        "let C: tensor[f32; 2] = [1.0, 2.0];\nfn f() -> tensor[f32; 2] { grad(sum(C), wrt: C) }",
    );
    assert!(e.1.ends_with("but `C` is a constant"), "{}", e.1);
    let e = one_error("fn f(x: tensor[f32; 3]) -> f32 { grad(sum(x), wrt: x[0]) }");
    assert_eq!(
        (e.0, e.1.as_str(), e.4.as_deref()),
        (
            K::WrtPath,
            "`wrt:` can't index: the gradient with respect to part of a tensor isn't supported yet",
            Some("take the gradient with respect to the whole tensor, then index it"),
        )
    );
    let e = one_error("fn f(x: tensor[f32; 3]) -> tensor[f32; 3] { grad(sum(x), wrt: x * 2.0) }");
    assert_eq!(
        e.1,
        "`wrt:` names a parameter, or a field or member of one, not a computed value"
    );
    assert_eq!(e.4.as_deref(), Some(move_hint));
    let e = one_error(&format!(
        "{layers}fn f(m: Lin) -> tensor[f32; 2] {{ grad(sum(m.W), wrt: m.n) }}"
    ));
    assert_eq!(
        (e.0, e.1.as_str(), e.4.as_deref()),
        (
            K::WrtPath,
            "`n` is a buffer: `grad` isn't taken with respect to a buffer",
            Some("buffers aren't trained; make it a param"),
        )
    );
}

#[test]
fn argmax_gives_i64_positions() {
    let src = "fn f(x: tensor[f32; 4, 10], y: tensor[u8; 4, 3]) {\n    let a = argmax(x);\n    let b = argmax(x, axis: 1);\n    let c = argmax(y, axis: 0);\n}";
    clean(src);
    assert_eq!(type_of(src, "argmax(x)", 0), "i64");
    assert_eq!(type_of(src, "argmax(x, axis: 1)", 0), "tensor[i64; 4]");
    assert_eq!(type_of(src, "argmax(y, axis: 0)", 0), "tensor[i64; 3]");
    one_error("fn f(x: tensor[bool; 3]) -> i64 { argmax(x) }");
}

#[test]
fn load_idx_takes_a_string_literal_and_gives_a_tensor_of_unknown_type() {
    let src = "fn f() {\n    let a = load_idx(\"data/t10k-labels-idx1-ubyte\");\n    let b: tensor[u8; 10000] = load_idx(\"data/t10k-labels-idx1-ubyte\");\n}";
    clean(src);
    assert_eq!(
        type_of(src, "load_idx(\"data/t10k-labels-idx1-ubyte\")", 0),
        "tensor[_]"
    );
    let e = one_error("fn f() {\n    let p = \"data/x\";\n    let a = load_idx(p);\n}");
    assert_eq!(e.1, "`load_idx` takes its path as a string literal");
    assert_eq!(
        e.4.as_deref(),
        Some("write the path in quotes, as in `load_idx(\"data/train-labels-idx1-ubyte\")`")
    );
    one_error("fn f() { let a = load_idx(3); }");
    one_error("fn f() { let a = load_idx(); }");
}

// ----- Initializer built-ins -----

#[test]
fn normal_and_uniform_make_tensors_of_given_sizes() {
    let src =
        "fn f() {\n    let a = normal(2, 3);\n    let b = uniform(4, low: -0.1, high: 0.1);\n}";
    clean(src);
    assert_eq!(type_of(src, "normal(2, 3)", 0), "tensor[f32; 2, 3]");
    assert_eq!(
        type_of(src, "uniform(4, low: -0.1, high: 0.1)", 0),
        "tensor[f32; 4]"
    );
    clean("fn f() -> tensor[bf16; 4] { normal(4, std: 0.02) }");
    let e = one_error("fn f() { let a = normal(4, sd: 0.1); }");
    assert_eq!(e.1, "`normal` has no parameter `sd`");
    let e = one_error("fn f() { let a = normal(4, std: true); }");
    assert_eq!(e.1, "`std` of `normal` is a float, not `bool`");
}

// ----- Review fixes in the checker -----

#[test]
fn a_constants_value_is_shown_when_it_decides_a_mismatch() {
    let e = one_error(
        "let D = 512;\nlet V = 1000;\nfn f(h: tensor[f32; B, D], W: tensor[f32; V, D]) -> tensor[f32; B, V] { h @ W }",
    );
    assert_eq!(
        e.3.as_deref(),
        Some("[B, D] @ [V, D]: D (= 512) ≠ V (= 1000)")
    );
}

#[test]
fn the_expand_hint_covers_matmul_and_maximum() {
    let e = one_error(
        "fn f(q: tensor[f32; 1, T, K], k: tensor[f32; B, K, T]) -> tensor[f32; B, T, T] { q @ k }",
    );
    assert_eq!(
        e.4.as_deref(),
        Some("a size of 1 doesn't stretch by itself; stretch it explicitly: `expand(q, B, T, K)`")
    );
    let e = one_error(
        "fn f(x: tensor[f32; B, 1], y: tensor[f32; B, T]) -> tensor[f32; B, T] { maximum(x, y) }",
    );
    assert_eq!(
        e.4.as_deref(),
        Some("a size of 1 doesn't stretch by itself; stretch it explicitly: `expand(x, B, T)`")
    );
    // An unknown size can't be written in the call, so then there is no
    // suggestion either.
    let e = one_error(
        "fn f(a: tensor[f32; 1, 1, D], b: tensor[f32; _, T, D]) -> tensor[f32; _, T, D] { a + b }",
    );
    assert_eq!(
        e.4.as_deref(),
        Some("a lower-rank tensor must equal the other's last dimensions exactly")
    );
    // A mismatch with no size of 1 keeps the general hint.
    let found = errors(
        "fn f(x: tensor[f32; B, 2], y: tensor[f32; B, T]) -> tensor[f32; B, T] { maximum(x, y) }",
    );
    assert_eq!(
        found[0].4.as_deref(),
        Some("a lower-rank tensor must equal the other's last dimensions exactly")
    );
}

// ----- Sizes at construction (Stage 3a) -----

#[test]
fn building_a_layer_needs_every_size_its_initializers_read() {
    let sq = "layer Sq {\n    param W: tensor[f32; Q, Q] = normal(Q, Q, std: 0.1);\n}\n";
    // `Sq()` runs `W`'s initializer, which reads `Q`, and nothing gives `Q`.
    let e = one_error(&format!("{sq}fn f() -> Sq {{ Sq() }}"));
    assert_eq!(e.0, K::LayerSize);
    assert_eq!(e.2, "Sq()");
    assert_eq!(
        e.1,
        "`Sq(…)` leaves the size `Q` unknown: the initializer of `W` reads it, and no member given has it"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("pass a member that has it, as in `Sq(W: …)`")
    );
    // Passing that member gives the size, and its initializer doesn't run.
    clean(&format!(
        "{sq}fn f(w: tensor[f32; 3, 3]) -> Sq {{ Sq(W: w) }}"
    ));
    // A given member can give a size another member's initializer reads.
    let lin = "layer Lin {\n    param b: tensor[f32; O] = zeros(O);\n    param W: tensor[f32; 4, O] = normal(4, O);\n}\n";
    clean(&format!(
        "{lin}fn f(w: tensor[f32; 4, 5]) -> Lin {{ Lin(W: w) }}"
    ));
    clean(&format!(
        "{lin}fn f(b: tensor[f32; 5]) -> Lin {{ Lin(b: b) }}"
    ));
    // Reported once per size, with the first member that has it.
    let e = one_error(&format!("{lin}fn f() -> Lin {{ Lin() }}"));
    assert_eq!(
        e.1,
        "`Lin(…)` leaves the size `O` unknown: the initializer of `b` reads it, and no member given has it"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("pass a member that has it, as in `Lin(b: …)`")
    );
    // A size that only appears inside arithmetic is reported once, where the
    // layer declares it (decision 80), not again at the construction.
    let e = one_error(
        "layer Two {\n    param W: tensor[f32; 2 * Q] = zeros(2 * Q);\n}\nfn f() -> Two { Two() }",
    );
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.2, "Q");
    // An initializer that reads no size, or a size a constant gives, is fine.
    clean(
        "let D: i64 = 4;\nlayer C {\n    param W: tensor[f32; D] = zeros(D);\n}\nfn f() -> C { C() }",
    );
}

// ----- Sizes that can't be read (decision 80) -----

#[test]
fn a_size_only_inside_arithmetic_is_reported_where_it_is_declared() {
    // A struct's.
    let e = one_error("struct Twice[N] { x: tensor[f32; 2 * N]; }");
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.2, "N");
    assert_eq!(
        e.1,
        "the size `N` only appears inside arithmetic (`2 * N`), so no `Twice` can tell what it is"
    );
    assert_eq!(
        e.4.as_deref(),
        Some(
            "use it on its own as a dimension too, as in `tensor[f32; N]`, or make the whole size `2 * N` a size of its own"
        )
    );
    // Once: a function that reads it adds nothing.
    one_error("struct Twice[N] { x: tensor[f32; 2 * N]; }\nfn half(t: Twice[M]) -> i64 { M }");
    // A layer's, at its first appearance.
    let e = one_error("layer Two {\n    param W: tensor[f32; 2 * Q] = zeros(2 * Q);\n}");
    assert_eq!(e.2, "Q");
    assert_eq!(
        e.1,
        "the size `Q` only appears inside arithmetic (`2 * Q`), so no `Two` can tell what it is"
    );
    // On its own somewhere is enough, directly or through a nested struct.
    clean("struct P[N] { x: tensor[f32; N]; y: tensor[f32; 2 * N]; }");
    clean(
        "struct In[N] { v: tensor[f32; N]; }\nstruct Out[M] { i: In[M]; w: tensor[f32; M + 1]; }\nfn f(o: Out[A]) -> i64 { A }",
    );
    clean("layer L {\n    param W: tensor[f32; K, 2 * K] = normal(K, 2 * K);\n}");
    // A size no field uses at all is not this rule's (decision 53's `_`).
    clean("struct S[_N] { x: f32; }");
}

#[test]
fn a_size_read_where_nothing_carries_it_is_an_error() {
    // `S` keeps no dimension in a field, so `M` can't be known when the
    // program runs.
    let src = "struct S[_N] { x: f32; }\nfn f(s: S[M]) -> i64 { M }";
    let e = one_error(src);
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.2, "M");
    assert_eq!(
        e.1,
        "the size `M` can't be read when the program runs: nothing passed in has it as a dimension of its own"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("pass a value that has it, as in a parameter `x: tensor[f32; M]`")
    );
    // Not reading it is fine, and so is a parameter that carries it.
    clean("struct S[_N] { x: f32; }\nfn f(s: S[M]) -> S[M] { s }");
    clean("struct S[_N] { x: f32; }\nfn f(s: S[M], v: tensor[f32; M]) -> i64 { M }");
    // A layer's size in a method: through a struct member that keeps it, or
    // not.
    clean(
        "struct Box[N] { v: tensor[f32; N]; }\nlayer H {\n    buffer b: Box[K];\n    fn k(self) -> i64 { K }\n}",
    );
    let e = one_error(
        "struct S[_N] { x: f32; }\nlayer H {\n    buffer s: S[K];\n    fn k(self) -> i64 { K }\n}",
    );
    assert_eq!(e.2, "K");
    // A size no parameter binds is `CannotInfer`'s at the signature, once.
    let found = errors("fn f() -> tensor[f32; N] { zeros(N) }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].1, "`N` can't be inferred from the parameters");
}

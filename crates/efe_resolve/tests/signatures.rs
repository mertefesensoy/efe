//! Stage 2a: the names that library signatures and shape arithmetic need.
//! Dtype and rank variables, struct dimensions, dimension arithmetic,
//! conversions, dimensions as values, and functions without a body.

mod common;

use common::{clean, errors, resolved, target};
use efe_resolve::{DefKind, ResolveErrorKind as K, Role};

// ----- Dtype variables -----

#[test]
fn a_dtype_variable_is_declared_by_the_element_slot() {
    let src = "fn f(x: tensor[E; N]) -> tensor[E; N] { x }";
    let at = src.find("E;").unwrap();
    let (kind, decl, role) = target(src, "E; N] {", 0);
    assert!(matches!(kind, DefKind::DtypeVar { .. }));
    assert_eq!(decl, Some(at));
    assert_eq!(role, Role::Type);
}

#[test]
fn a_bare_dtype_variable_is_a_scalar_type_in_any_order() {
    // `-> E` after the tensor, and `a: E` before it: the element slots are
    // scanned first, so order does not matter.
    for src in [
        "fn norm(x: tensor[E; ..]) -> E { 0.0 }",
        "fn f(a: E, x: tensor[E; ..S]) -> tensor[E; ..S] { x }",
    ] {
        clean(src);
    }
    let src = "fn f(a: E, x: tensor[E; ..S]) -> tensor[E; ..S] { x }";
    let (kind, decl, role) = target(src, "E,", 0);
    assert!(matches!(kind, DefKind::DtypeVar { .. }));
    assert_eq!(decl, src.find("E; ..S]"));
    assert_eq!(role, Role::Type);
}

#[test]
fn a_bare_unknown_type_is_never_a_dtype_variable() {
    // Only the element slot declares one, so a typo of a struct keeps its
    // hint.
    let found = errors("struct Config { d: i64; }\nfn f(c: Confg) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "type `Confg` is not defined");
    assert_eq!(found[0].3.as_deref(), Some("did you mean `Config`?"));
}

#[test]
fn items_win_in_the_element_slot() {
    let found =
        errors("struct Config { d: i64; }\nfn f(x: tensor[Config; B]) -> tensor[f32; B] { x }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::WrongKind);
    assert_eq!(found[0].1, "`Config` is a struct, not an element type");
}

#[test]
fn a_dtype_variable_outside_a_signature() {
    // Only a function's signature declares one.
    let found = errors("struct S { x: tensor[E; 4]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dtype variable `E` is not defined");
    assert_eq!(
        found[0].3.as_deref(),
        Some("only a function's signature can declare a dtype variable")
    );
    // In a body, it must come from the signature.
    let found = errors("fn f() { let y: tensor[E; 4] = 0; }");
    assert_eq!(found[0].1, "dtype variable `E` is not defined");
    assert_eq!(
        found[0].3.as_deref(),
        Some("a dtype variable is declared by its first use in the function's signature")
    );
    // From the signature, a body annotation finds it.
    clean("fn f(x: tensor[E; N]) -> tensor[E; N] { let y: tensor[E; N] = x; y }");
}

#[test]
fn signature_variables_share_one_namespace() {
    // `T` is a dtype variable here, so a dimension `T` is the wrong kind.
    let found = errors("fn f(x: tensor[T; B, T]) -> tensor[T; B] { x }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`T` is a dtype variable, not a dimension");
}

// ----- Rank variables -----

#[test]
fn a_rank_variable_is_declared_by_its_first_use() {
    let src = "fn relu(x: tensor[E; ..S]) -> tensor[E; ..S] { x }";
    let at = src.find("S]").unwrap();
    let (kind, decl, role) = target(src, "S] {", 0);
    assert!(matches!(kind, DefKind::RankVar { .. }));
    assert_eq!(decl, Some(at));
    assert_eq!(role, Role::Dim);
    // A rank variable before a size: `..S, _`.
    clean("fn ce(logits: tensor[E; ..S, _], t: tensor[i32; ..S]) -> E { 0.0 }");
}

#[test]
fn only_a_function_signature_declares_a_rank_variable() {
    let found = errors("layer L { param w: tensor[f32; ..S]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "rank variable `S` is not defined");
    assert!(found[0].3.as_deref().unwrap().contains("use `..`"));
    let found = errors("struct S2 { x: tensor[f32; ..R]; }");
    assert_eq!(found[0].1, "rank variable `R` is not defined");
    // An unnamed rest is fine anywhere.
    clean("struct S2 { x: tensor[f32; ..]; }");
}

#[test]
fn a_rank_variable_is_not_a_size_or_a_value() {
    let found = errors("fn f(x: tensor[f32; ..S], y: tensor[f32; S]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`S` is a rank variable, not a dimension");
    let found = errors("fn f(x: tensor[f32; ..S]) -> tensor[f32; ..S] { let n = S; x }");
    assert_eq!(found[0].1, "`S` is a rank variable, not a value");
}

// ----- Dimension arithmetic -----

#[test]
fn names_inside_arithmetic_resolve() {
    let src = "let D = 512;\nfn f(x: tensor[f16; B, 4 * D]) -> tensor[f16; B * 2, D + 1] { x }";
    clean(src);
    // `D` inside `4 * D` is the constant.
    let (kind, _, role) = target(src, "D]) ->", 0);
    assert_eq!(kind, DefKind::Const);
    assert_eq!(role, Role::Dim);
    // `B` inside `B * 2` is the function's variable, declared by `B,`.
    let (kind, decl, _) = target(src, "B * 2", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(decl, src.find("B, 4"));
}

#[test]
fn a_name_first_seen_inside_arithmetic_is_declared_there() {
    // `2 * N` before a plain `N`: the first occurrence declares `N`, and the
    // second is a use, in either order.
    for src in [
        "fn f(x: tensor[f16; 2 * N], y: tensor[f16; N]) { }",
        "fn f(y: tensor[f16; N], x: tensor[f16; 2 * N]) { }",
    ] {
        clean(src);
    }
}

#[test]
fn an_undefined_name_inside_arithmetic_is_reported() {
    let found = errors("fn f() { let y: tensor[f16; 4 * Q] = 0; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `Q` is not defined");
    assert_eq!(found[0].2, "Q");
}

// ----- Struct dimensions -----

#[test]
fn struct_dimensions_are_declared_and_used_by_fields() {
    let src = "struct Batch[B, T] {\n    x: tensor[f16; B, T];\n    y: tensor[i32; B];\n}";
    clean(src);
    let (kind, decl, _) = target(src, "B, T];", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(decl, src.find("B, T]"));
}

#[test]
fn a_field_dimension_must_be_declared_or_a_constant() {
    let found = errors("struct S[B] { x: tensor[f16; B, N]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `N` is not defined");
    assert_eq!(
        found[0].3.as_deref(),
        Some(
            "a field's dimension must be a constant or one of `S`'s: declare it as `struct S[…, N]`"
        )
    );
    clean("let D = 4;\nstruct S[B] { x: tensor[f16; B, D]; }");
}

#[test]
fn an_unused_struct_dimension_is_reported() {
    let found = errors("struct Batch[B, T] { x: tensor[f16; B]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::SingleUseDim);
    assert_eq!(
        found[0].1,
        "dimension `T` is not used by any field of `Batch`"
    );
    // Two unused ones are both reported: they are not typos of each other.
    let found = errors("struct S[T, Tt] { }");
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn struct_dimension_names_must_be_new() {
    let found = errors("struct S[B, B] { x: tensor[f16; B]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::Duplicate);
    let found = errors("let D = 4;\nstruct S[D] { x: tensor[f16; D]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`D` is already a constant");
}

#[test]
fn a_struct_named_with_its_dimensions() {
    let src = "struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn loss(b: Batch[B, T]) -> tensor[f32; B, T] { b }";
    clean(src);
    // The arguments in a signature declare the function's variables.
    let (kind, decl, _) = target(src, "B, T] { b", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(decl, src.find("B, T]) ->"));
    // Plain `Batch` is fine too: fresh sizes.
    clean("struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn n(b: Batch) { }");
}

#[test]
fn dimension_arity_is_checked() {
    let found = errors(
        "struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn f(b: Batch[B]) -> tensor[f32; B] { 0 }",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::DimArity);
    assert_eq!(found[0].1, "`Batch` takes 2 dimensions, but 1 was given");
    assert_eq!(found[0].2, "Batch");
    let found = errors("struct Config { d: i64; }\nfn f(c: Config[_]) { }");
    assert_eq!(found[0].1, "`Config` takes no arguments");
    let found = errors("layer L { }\nfn f(l: L[_]) { }");
    assert_eq!(found[0].1, "layer `L` takes no dimensions");
    let found = errors("fn f(x: f32[_]) { }");
    assert_eq!(found[0].1, "`f32` takes no dimensions");
    assert_eq!(
        found[0].3.as_deref(),
        Some("for a tensor, write `tensor[f32; …]`")
    );
}

#[test]
fn an_unrelated_struct_dimension_trips_the_guard() {
    // `fn show(b: Batch[B, T])` relates `B` and `T` to nothing: plain `Batch`
    // or `Batch[_, _]` says so.
    let found = errors("struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn show(b: Batch[B, T]) { }");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|e| e.0 == K::SingleUseDim));
    clean("struct Batch[B, T] { x: tensor[f16; B, T]; }\nfn show(b: Batch[_, _]) { }");
}

// ----- Conversions -----

#[test]
fn a_dtype_converts_in_call_position() {
    let src = "fn f(x: tensor[f16; N]) -> tensor[f32; N] { f32(x) }";
    let (kind, _, role) = target(src, "f32(x)", 0);
    assert_eq!(kind, DefKind::BuiltinType);
    assert_eq!(role, Role::Value);
    clean("fn f(x: tensor[f16; N]) -> tensor[f32; N] { x |> f32 }");
    // A dtype variable converts too.
    clean("fn f(x: tensor[E; N], y: tensor[f32; N]) -> tensor[E; N] { x + E(y) }");
}

#[test]
fn a_dtype_anywhere_else_is_not_a_value() {
    let found = errors("fn f() { let t = f32; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`f32` is a built-in type, not a value");
    assert_eq!(
        found[0].3.as_deref(),
        Some("to convert a value, call it: `f32(x)`")
    );
}

#[test]
fn a_local_named_like_a_dtype_wins() {
    // A local `f32` is called like any value.
    let src = "fn f(g) { let f32 = g; f32(1) }";
    let (kind, _, _) = target(src, "f32(1)", 0);
    assert_eq!(kind, DefKind::Local { mutable: false });
}

// ----- Dimensions as values, and shadowing them -----

#[test]
fn dimensions_read_as_integers() {
    clean("fn f(x: tensor[f16; B, T]) -> tensor[f16; B, T] { zeros(B, T) }");
    clean("let D = 512;\nfn f(x: tensor[f16; B, D]) -> tensor[f16; B * D] { reshape(x, B * D) }");
}

#[test]
fn a_local_cannot_take_a_dimension_name() {
    let src = "fn f(x: tensor[f32; B]) -> tensor[f32; B] { let B = 3; x }";
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::ShadowsSignatureVariable);
    assert_eq!(
        found[0].1,
        "`B` is a dimension of this function; pick another name"
    );
    assert_eq!(found[0].2, "B");
    assert_eq!(found[0].3.as_deref(), Some("declared at 1:21"));
    // A loop variable and a layer's dimension too.
    let found = errors("fn f(x: tensor[f32; N]) -> tensor[f32; N] { for N in 0..3 { } x }");
    assert_eq!(found[0].0, K::ShadowsSignatureVariable);
    let found = errors("layer L { param w: tensor[f32; K, K]; fn g(self) { let K = 1; } }");
    assert_eq!(
        found[0].1,
        "`K` is a dimension of this layer; pick another name"
    );
    // A dtype variable as well.
    let found = errors("fn f(x: tensor[E; N]) -> tensor[E; N] { let E = 1; x }");
    assert_eq!(
        found[0].1,
        "`E` is a dtype variable of this function; pick another name"
    );
}

// ----- Functions without a body -----

#[test]
fn a_function_needs_a_body_outside_the_library() {
    let found = errors("fn relu(x: tensor[E; ..S]) -> tensor[E; ..S];");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::MissingBody);
    assert_eq!(found[0].1, "`relu` has no body");
    assert_eq!(found[0].2, "relu");
    // Its signature is still resolved: a typo in it is reported too.
    let found = errors("fn f(x: Confg) -> f32;");
    assert_eq!(found.len(), 2, "{found:?}");
}

// ----- The guard, for dtype and rank variables -----

#[test]
fn single_use_dtype_and_rank_variables() {
    let found = errors("fn len2(x: tensor[E; ..S]) -> i64 { 0 }");
    let got: Vec<_> = found
        .iter()
        .map(|e| (e.1.as_str(), e.3.as_deref().unwrap()))
        .collect();
    assert_eq!(
        got,
        [
            (
                "dtype variable `E` is used only once",
                "use `_` for any element type"
            ),
            (
                "rank variable `S` is used only once",
                "use `..` for any number of dimensions"
            ),
        ]
    );
    // The wildcards say "anything" without a name.
    clean("fn len2(x: tensor[_; ..]) -> i64 { 0 }");
    // A rank variable used once next to a close one of the same kind.
    let found = errors("fn f(x: tensor[f32; ..S], y: tensor[f32; ..Ss]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].3.as_deref(),
        Some("did you mean `S`? Use `..` for any number of dimensions")
    );
}

// ----- Found in review -----

#[test]
fn a_single_use_inside_arithmetic_says_to_replace_the_whole_dimension() {
    // `2 * _` is not allowed, so "use `_`" alone would lead into an error.
    let found = errors("fn f(x: tensor[f16; 2 * M]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `M` is used only once");
    assert_eq!(
        found[0].3.as_deref(),
        Some("use `_` in place of the whole dimension (`_` can't be part of arithmetic)")
    );
}

#[test]
fn a_method_parameter_cannot_take_a_layer_dimension_name() {
    let src =
        "layer L { param w: tensor[f32; K, K]; fn g(self, K, x: tensor[f32; K]) -> i64 { K } }";
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::ShadowsSignatureVariable);
    assert_eq!(
        found[0].1,
        "`K` is a dimension of this layer; pick another name"
    );
    // At the parameter's name.
    assert_eq!(found[0].2, "K");
}

#[test]
fn a_dtype_variable_takes_no_dimensions() {
    let found = errors("fn e(x: tensor[E; N]) -> E[N] { x }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::DimArity);
    assert_eq!(found[0].1, "`E` takes no arguments");
    assert_eq!(
        found[0].3.as_deref(),
        Some("for a tensor, write `tensor[E; …]`")
    );
}

#[test]
fn a_shadowing_local_does_not_cascade_into_the_element_slot() {
    let found =
        errors("fn s(x: tensor[E; N]) -> tensor[E; N] { let E = 1; let y: tensor[E; N] = x; y }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::ShadowsSignatureVariable);
}

// ----- Isolation between items -----

#[test]
fn signature_variables_stay_in_their_item() {
    let found =
        errors("fn f(x: tensor[E; N]) -> tensor[E; N] { x }\nfn g() { let y: tensor[E; 4] = 0; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dtype variable `E` is not defined");
    let found = errors(
        "fn f(x: tensor[f32; ..S]) -> tensor[f32; ..S] { x }\nfn g() { let y: tensor[f32; ..S] = 0; }",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "rank variable `S` is not defined");
    let found = errors("struct S[B] { x: tensor[f16; B]; }\nfn g() { let y: tensor[f16; B] = 0; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `B` is not defined");
    // After a function, a struct is not "in a function": its hint says only
    // a signature can declare one.
    let found = errors("fn f() { }\nstruct S { x: tensor[E; 4]; }");
    assert_eq!(
        found[0].3.as_deref(),
        Some("only a function's signature can declare a dtype variable")
    );
}

#[test]
fn the_invariants_hold_on_every_new_form() {
    // `resolved` checks every invariant, completeness included, even with
    // errors present.
    for src in [
        "struct Batch[B, T] { x: tensor[f16; B, (T + 1) * 2]; }\nfn f(b: Batch[N, _], x: tensor[E; ..S, N]) -> tensor[E; ..S, N] { E(x) }",
        "fn g(x: tensor[F; ..R]) -> tensor[F; ..R] { let F = 1; S }",
        "struct Config { d: i64; }\nfn h(c: Config[_], x: tensor[Config; ..]) -> f32[_];",
    ] {
        let _ = resolved(src);
    }
}

#[test]
fn a_where_bound_names_an_element_type_variable_and_counts_as_a_use() {
    // `E` appears once in the types and once in the bound: no single-use error.
    let src = "fn finite(x: tensor[E; ..S]) -> tensor[bool; ..S] where E: float { finite(x) }";
    clean(src);
    let (kind, decl, role) = target(src, "E: float", 0);

    assert!(matches!(kind, DefKind::DtypeVar { .. }), "{kind:?}");
    assert_eq!(
        decl,
        src.find("E;"),
        "resolves to the `E` in the element slot"
    );
    assert_eq!(role, Role::Type);
    clean("fn f(x: tensor[E; N], i: tensor[I; N]) -> E where E: float, I: int { x[0] }");
}

#[test]
fn a_where_bound_on_anything_else_is_an_error() {
    let found = errors("fn f(x: tensor[E; N]) -> tensor[E; N] where N: float { x }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, K::BadBound);
    assert_eq!(
        found[0].1,
        "`N` is a dimension; only a type or element-type variable takes a bound"
    );
    let found = errors("fn f(x: tensor[Elem; N]) -> tensor[Elem; N] where Elm: float { x }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        "`Elm` is not a type or element-type variable of `f`"
    );
    assert_eq!(found[0].3.as_deref(), Some("did you mean `Elem`?"));
    let found = errors("fn f(x: tensor[E; N]) -> tensor[E; N] where E: float, E: number { x }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].1, "`E` already has a bound");
}

#[test]
fn only_the_library_declares_functions_without_a_body() {
    let src = "fn exp(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float;";
    let parsed = efe_parser::parse(src);
    let lib = efe_resolve::resolve_library(src, &parsed.file);
    assert!(lib.diagnostics.is_empty(), "{:#?}", lib.diagnostics);
    // The library is where the built-in functions come from, so only those
    // typed by rules are in scope there (its bodies may call them, Stage
    // G3b); types are.
    assert!(
        lib.defs
            .iter()
            .filter(|d| d.kind == DefKind::BuiltinFn)
            .all(|d| efe_resolve::prelude::SPECIAL.contains(&d.name))
    );
    assert!(lib.defs.iter().any(|d| d.kind == DefKind::BuiltinType));
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, K::MissingBody);
}

#[test]
fn a_leading_underscore_marks_a_name_used_once_on_purpose() {
    // `_B` is named once and not reported; `B` would be.
    clean("fn f(x: tensor[f16; _B, T], y: tensor[f16; T]) { }");
    clean("layer L {\n    param W: tensor[f32; _K, D];\n    param b: tensor[f32; D];\n}");
    clean("struct S[_N] { x: f32; }");
    let found = errors("fn f(x: tensor[f16; B, T], y: tensor[f16; T]) { }");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, K::SingleUseDim);
}

#[test]
fn a_missing_body_says_to_add_one() {
    let found = errors("fn f(x) -> f32;");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].3.as_deref(), Some("add a body: `{ … }`"));
}

#[test]
fn initializers_see_constants_built_ins_and_the_layers_sizes() {
    clean(
        "let D = 4;\nlayer L {\n    param W: tensor[f32; D, K] = normal(D, K, std: 0.02);\n    fn f(self) -> tensor[f32; D, K] { self.W }\n}",
    );
    // There is no `self` while a layer is built, and no other member to read.
    let found = errors(
        "layer L {\n    param W: tensor[f32; 4] = zeros(4);\n    param V: tensor[f32; 4] = W;\n    param U: tensor[f32; 4] = self.W;\n}",
    );
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[0].3.as_deref(),
        Some("`W` is a member of layer `L`; an initializer can't read other members")
    );
    assert_eq!(found[1].1, "`self` isn't available in an initializer");
}

#[test]
fn a_tensor_type_has_at_most_64_dimensions() {
    // Stage G3b2 (decision 194); a rest counts none.
    let dims = |n: usize| vec!["1"; n].join(", ");
    clean(&format!("fn f(x: tensor[f32; {}]) {{ }}", dims(64)));
    clean(&format!("fn f(x: tensor[f32; {}, ..]) {{ }}", dims(64)));
    let found = errors(&format!("fn f(x: tensor[f32; {}]) {{ }}", dims(65)));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, K::RankLimit);
    assert_eq!(
        found[0].1,
        "a tensor has at most 64 dimensions, and this type has 65"
    );
}

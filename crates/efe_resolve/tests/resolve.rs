//! Name resolution, rule by rule: scopes and shadowing, items, `self` and
//! members, dimensions, types, duplicates, built-ins and hints.

mod common;

use common::{clean, errors, target};
use efe_resolve::{DefKind, MemberRole, ResolveErrorKind as K, Role};

// ----- Locals, scopes and shadowing -----

#[test]
fn a_let_is_visible_from_the_next_statement_to_the_end_of_its_block() {
    let src = "fn f() { let x = 1; let y = x; { let z = y; z } }";
    assert_eq!(target(src, "x;", 0).0, DefKind::Local { mutable: false });
    let found = errors("fn f() { { let z = 1; } z }");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, "`z` is not defined");
}

#[test]
fn a_let_value_is_resolved_before_its_name_is_bound() {
    // `let x = x + 1` reads the outer `x`: here, the parameter.
    let src = "fn f(x) { let x = x + 1; x }";
    let at_param = src.find("x)").unwrap();
    let (kind, decl, _) = target(src, "x + 1", 0);
    assert!(matches!(kind, DefKind::Param { .. }));
    assert_eq!(decl, Some(at_param));
    // The tail `x` is the new local.
    let tail = src.rfind("x }").unwrap();
    let out = clean(src);
    let tail_use = out.uses.iter().find(|u| u.span.start == tail).unwrap();
    assert!(matches!(out.def(tail_use.def).kind, DefKind::Local { .. }));
    assert_eq!(errors("fn f() { let y = y; }")[0].1, "`y` is not defined");
}

#[test]
fn shadowing_is_allowed_in_the_same_block_and_in_inner_blocks() {
    let src = "fn f(x) { let x = x |> norm; let x = x * 2; { let x = 0; x }; x }";
    let out = clean(src);
    // The last `x` (the tail) is the second `let x`, not the inner block's.
    let second_let = src.find("let x = x * 2").unwrap() + 4;
    let tail = src.rfind('x').unwrap();
    let tail_use = out.uses.iter().find(|u| u.span.start == tail).unwrap();
    assert_eq!(out.def(tail_use.def).span.unwrap().start, second_let);
}

#[test]
fn loop_variables_are_scoped_to_the_loop_body() {
    let src = "fn f(n) { for i in 0..n { i; } }";
    assert_eq!(target(src, "i;", 0).0, DefKind::LoopVar);
    assert_eq!(
        errors("fn f(n) { for i in 0..n { } i }")[0].1,
        "`i` is not defined"
    );
    // The range is resolved before `i` exists.
    assert_eq!(
        errors("fn f() { for i in 0..i { } }")[0].1,
        "`i` is not defined"
    );
}

#[test]
fn locals_shadow_items_and_built_ins() {
    let src = "let D = 1;\nfn f() { let D = 2; let relu = 3; D + relu }";
    assert!(matches!(
        target(src, "D + relu", 0).0,
        DefKind::Local { .. }
    ));
    assert!(matches!(target(src, "relu }", 0).0, DefKind::Local { .. }));
}

// ----- Items -----

#[test]
fn items_are_visible_in_any_order() {
    let src = "fn a() { b() }\nfn b() { C }\nlet C = D;\nlet D = 1;";
    assert_eq!(target(src, "b()", 0).0, DefKind::Fn);
    assert_eq!(target(src, "C }", 0).0, DefKind::Const);
    assert_eq!(target(src, "D;", 0).0, DefKind::Const);
}

#[test]
fn structs_and_layers_are_constructors_and_types() {
    let src = "struct Config { d: i64; }\nlayer L { }\nfn f(c: Config) -> L { let x = Config(d: 1); L() }";
    assert_eq!(
        target(src, "Config)", 0),
        (DefKind::Struct, Some(7), Role::Type)
    );
    assert_eq!(
        target(src, "Config(d", 0),
        (DefKind::Struct, Some(7), Role::Value)
    );
    let layer = src.find("L {");
    assert_eq!(target(src, "L {", 1), (DefKind::Layer, layer, Role::Type));
    assert_eq!(target(src, "L()", 0), (DefKind::Layer, layer, Role::Value));
}

// ----- self and layer members -----

const LAYER: &str = "\
let D = 4;
layer Attn {
    param W_q: tensor[f32; D, D];
    buffer mask: tensor[f32; D];
    fn forward(self, x) { x @ self.W_q + self.mask |> self.helper }
    fn helper(self, y) { y }
}
";

#[test]
fn self_names_the_layer_and_members_resolve_through_it() {
    let (kind, _, _) = target(LAYER, "self.W_q", 0);
    assert!(matches!(kind, DefKind::SelfParam { .. }));
    let (kind, decl, role) = target(LAYER, "W_q +", 0);
    assert!(matches!(
        kind,
        DefKind::Member {
            role: MemberRole::Param,
            ..
        }
    ));
    assert_eq!(decl, LAYER.find("W_q:"));
    assert_eq!(role, Role::Member);
    assert!(matches!(
        target(LAYER, "mask |>", 0).0,
        DefKind::Member {
            role: MemberRole::Buffer,
            ..
        }
    ));
    assert!(matches!(
        target(LAYER, "helper }", 0).0,
        DefKind::Member {
            role: MemberRole::Method,
            ..
        }
    ));
}

#[test]
fn an_unknown_member_suggests_the_closest_one() {
    let src = LAYER.replace("self.W_q +", "self.Wq +");
    let found = errors(&src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::UnknownMember);
    assert_eq!(found[0].1, "layer `Attn` has no member `Wq`");
    assert_eq!(found[0].3.as_deref(), Some("did you mean `self.W_q`?"));
}

#[test]
fn a_bare_member_name_says_to_write_self() {
    let src = LAYER.replace("x @ self.W_q", "x @ W_q");
    let found = errors(&src);
    assert_eq!(found[0].1, "`W_q` is not defined");
    assert_eq!(
        found[0].3.as_deref(),
        Some("`W_q` is a member of layer `Attn`: write `self.W_q`")
    );
    // A near miss of a member gets the `self.` form too.
    let src = LAYER.replace("x @ self.W_q", "x @ Wq");
    assert_eq!(
        errors(&src)[0].3.as_deref(),
        Some("did you mean `self.W_q`?")
    );
}

#[test]
fn self_is_only_the_first_parameter_of_a_layer_method() {
    let cases = [
        ("fn f(self) { }", "only layer methods take `self`"),
        (
            "layer L { fn f(x, self) { } }",
            "move `self` to the front of the parameter list",
        ),
    ];
    for (src, hint) in cases {
        let found = errors(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!(found[0].0, K::InvalidSelf);
        assert_eq!(
            found[0].1,
            "`self` can only be the first parameter of a layer method"
        );
        assert_eq!(found[0].3.as_deref(), Some(hint));
    }
    for src in [
        "fn f() { let self = 1; }",
        "fn f() { for self in x { } }",
        "fn self() { }",
    ] {
        let found = errors(src);
        assert!(
            found.iter().any(|e| e.0 == K::InvalidSelf),
            "{src}: {found:?}"
        );
    }
    let found = errors("layer L { fn f(self: L) { } }");
    assert_eq!(found[0].1, "`self` takes no type annotation");
}

#[test]
fn self_is_unavailable_outside_methods_that_declare_it() {
    let found = errors("layer L { param w: f32; fn f(x) { self.w } }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::SelfUnavailable);
    assert_eq!(found[0].1, "this method has no `self` parameter");
    let found = errors("fn f() { self }");
    assert_eq!(found[0].1, "`self` is only available in layer methods");
}

#[test]
fn layer_methods_are_not_global_names() {
    let found = errors("layer L { fn helper(self) { } }\nfn f() { helper() }");
    assert_eq!(found[0].1, "`helper` is not defined");
}

// ----- Dimensions -----

#[test]
fn signature_dims_declare_variables_and_constants_are_reused() {
    let src = "let D = 8;\nfn f(x: tensor[f32; B, D], y: tensor[f32; B]) -> tensor[f32; B] { x }";
    let (kind, decl, role) = target(src, "B, D", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(role, Role::Dim);
    // Every later `B` in the signature is the same variable.
    assert_eq!(target(src, "B]", 0).1, decl);
    assert_eq!(target(src, "B]", 1).1, decl);
    assert_eq!(target(src, "D]", 0).0, DefKind::Const);
}

#[test]
fn dims_in_bodies_must_already_exist() {
    let src = "fn f(x: tensor[f32; B]) { let y: tensor[f32; B] = x; let z: tensor[f32; N] = x; }";
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::UndefinedDim);
    assert_eq!(found[0].1, "dimension `N` is not defined");
    assert_eq!(
        found[0].3.as_deref(),
        Some(
            "a dimension here must be a constant, or a dimension variable from the function's or layer's signature"
        )
    );
}

#[test]
fn layer_dims_are_shared_by_members_and_methods() {
    let src = "layer Linear {\n    param W: tensor[f32; D_in, D_out];\n    fn forward(self, x: tensor[f32; B, D_in]) -> tensor[f32; B, D_out] { x @ self.W }\n}";
    let (kind, decl, _) = target(src, "D_in,", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(
        target(src, "D_in]", 0).1,
        decl,
        "the method reuses the layer's D_in"
    );
    assert_eq!(target(src, "D_out]", 1).1, target(src, "D_out]", 0).1);
}

#[test]
fn constants_and_struct_fields_take_no_new_dims() {
    let found = errors("let W: tensor[f32; N] = 0;\nstruct S { x: tensor[f32; M]; }");
    let kinds: Vec<_> = found.iter().map(|e| (e.0, e.2.as_str())).collect();
    assert_eq!(kinds, [(K::UndefinedDim, "N"), (K::UndefinedDim, "M")]);
}

#[test]
fn a_dim_must_be_a_dimension() {
    let found =
        errors("fn g() { }\nfn f(x: tensor[f32; g]) { let n = 3; let y: tensor[f32; n] = x; }");
    assert_eq!(found[0].1, "`g` is a function, not a dimension");
    assert_eq!(found[1].1, "`n` is a local variable, not a dimension");
}

#[test]
fn a_dim_variable_reads_as_an_integer() {
    // Stage 2a: a size is known at run time, so `B` is a value too.
    let src = "fn f(x: tensor[f32; B]) -> bool { len(x) == B }";
    let (kind, decl, role) = target(src, "B }", 0);
    assert!(matches!(kind, DefKind::DimVar { .. }));
    assert_eq!(decl, src.find("B]"));
    assert_eq!(role, Role::Value);
}

#[test]
fn a_parameter_is_never_a_dimension() {
    // In the signature and in the body alike.
    let found = errors("fn f(n, x: tensor[f32; n]) { let y: tensor[f32; n] = x; }");
    let got: Vec<_> = found.iter().map(|e| (e.0, e.1.as_str())).collect();
    assert_eq!(
        got,
        [
            (K::WrongKind, "`n` is a parameter, not a dimension"),
            (K::WrongKind, "`n` is a parameter, not a dimension"),
        ]
    );
}

// ----- Dimension variables used once -----

#[test]
fn a_dim_typo_is_reported_once_with_the_intended_name() {
    // `T` and `Tt` are each used once, but there is one typo: only the later
    // one is reported, pointing at the earlier.
    let found = errors("fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::SingleUseDim);
    assert_eq!(found[0].1, "dimension `Tt` is used only once");
    assert_eq!(found[0].2, "Tt");
    assert_eq!(
        found[0].3.as_deref(),
        Some("did you mean `T`? Use `_` for an unconstrained dimension")
    );
}

#[test]
fn a_dim_typo_gives_one_error_whichever_spelling_comes_first() {
    // The typo first. `T` is one letter, so it has no near name of its own,
    // but `Tt`'s nearest is `T`: still one error, at the later name,
    // naming the earlier one.
    let found = errors("fn f(x: tensor[f16; B, Tt], y: tensor[f16; B, T]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `T` is used only once");
    assert_eq!(
        found[0].3.as_deref(),
        Some("did you mean `Tt`? Use `_` for an unconstrained dimension")
    );
}

#[test]
fn a_lone_dim_is_reported_and_underscore_is_not() {
    let found = errors("fn f(x: tensor[f16; N]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `N` is used only once");
    assert_eq!(
        found[0].3.as_deref(),
        Some("use `_` for an unconstrained dimension")
    );
    assert!(errors("fn f(x: tensor[f16; _]) { }").is_empty());
    // Two unrelated single-use names are both reported, in source order.
    let found = errors("fn f(x: tensor[f16; Alpha], y: tensor[f16; Omega]) { }");
    let names: Vec<_> = found.iter().map(|e| (e.0, e.2.as_str())).collect();
    assert_eq!(
        names,
        [(K::SingleUseDim, "Alpha"), (K::SingleUseDim, "Omega")]
    );
}

#[test]
fn every_use_in_the_function_counts() {
    // The return type, a body annotation, and reading the size as a value.
    assert!(errors("fn f(x: tensor[f16; N]) -> tensor[f16; N] { x }").is_empty());
    assert!(errors("fn f(x: tensor[f16; N]) { let y: tensor[f16; N] = x; }").is_empty());
    assert!(errors("fn f(x: tensor[f16; N]) -> i64 { N }").is_empty());
    // Even a wrong-kind use counts: `S` is reported once, as a value, not
    // also as used once.
    let found = errors("fn f(x: tensor[f16; ..S]) { S }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::WrongKind);
}

#[test]
fn a_dim_near_a_constant_suggests_the_constant() {
    let found = errors("let T = 4;\nfn f(x: tensor[f16; Tt]) { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].3.as_deref(),
        Some("did you mean `T`? Use `_` for an unconstrained dimension")
    );
}

#[test]
fn layer_dims_count_across_members_and_methods() {
    let found = errors("layer L { param w: tensor[f32; K]; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `K` is used only once");
    // A method's signature that names `K` is a second use of the layer's `K`.
    assert!(
        errors("layer L { param w: tensor[f32; K]; fn f(self, x: tensor[f32; K]) { } }").is_empty()
    );
}

// ----- Isolation between items -----

#[test]
fn parameters_do_not_leak_into_the_next_function() {
    let found = errors("fn f(x) { }\nfn g() { x }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "`x` is not defined");
}

#[test]
fn dim_variables_belong_to_one_function() {
    let found = errors(
        "fn f(x: tensor[f32; B]) -> tensor[f32; B] { x }\nfn g() { let y: tensor[f32; B] = 0; }",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "dimension `B` is not defined");
    // Two functions that both use `B` declare two different variables.
    let src = "fn f(x: tensor[f32; B]) -> tensor[f32; B] { x }\nfn g(y: tensor[f32; B]) -> tensor[f32; B] { y }";
    assert_eq!(target(src, "B", 0).1, target(src, "B", 1).1);
    assert_ne!(target(src, "B", 0).1, target(src, "B", 2).1);
}

#[test]
fn self_belongs_to_one_method() {
    let found = errors(
        "layer L {\n    param w: f32;\n    fn a(self) { self.w }\n    fn b(x) { self.w }\n}",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::SelfUnavailable);
    assert_eq!(found[0].1, "this method has no `self` parameter");
}

#[test]
fn layer_dims_and_members_stay_inside_their_layer() {
    let src = "layer A { param w: tensor[f32; N, N]; fn f(self) { } }\nlayer B2 { fn f(self) { let y: tensor[f32; N] = 0; } }\nfn g() { let z: tensor[f32; N] = 0; weight }";
    let found = errors(src);
    let got: Vec<_> = found
        .iter()
        .map(|e| (e.1.as_str(), e.3.as_deref()))
        .collect();
    assert_eq!(got.len(), 3, "{found:?}");
    assert_eq!(got[0].0, "dimension `N` is not defined");
    assert_eq!(got[1].0, "dimension `N` is not defined");
    assert_eq!(got[2], ("`weight` is not defined", None));
    // After the layer, a member name gets no "member of layer" hint.
    let found = errors("layer L { param weight: f32; }\nfn g() { weight }");
    assert_eq!(found[0].1, "`weight` is not defined");
    assert_eq!(found[0].3, None);
}

// ----- Types -----

#[test]
fn types_are_structs_layers_and_built_in_types() {
    let src = "struct S { }\nlayer L { }\nfn f(a: S, b: L, c: f32, d: bool) -> i64 { 0 }";
    assert_eq!(target(src, "S, b", 0).0, DefKind::Struct);
    assert_eq!(target(src, "L, c", 0).0, DefKind::Layer);
    assert_eq!(target(src, "f32", 0).0, DefKind::BuiltinType);
    assert_eq!(target(src, "i64", 0).0, DefKind::BuiltinType);
}

#[test]
fn wrong_kinds_are_errors() {
    let found = errors("fn g() { }\nlet C = 1;\nfn f(a: g, b: C, c: relu) { f32 }");
    let messages: Vec<_> = found.iter().map(|e| e.1.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`g` is a function, not a type",
            "`C` is a constant, not a type",
            "`relu` is a built-in function, not a type",
            "`f32` is a built-in type, not a value",
        ]
    );
    assert!(found.iter().all(|e| e.0 == K::WrongKind));
}

#[test]
fn an_undefined_type_suggests_a_type() {
    let found = errors("struct Config { }\nfn f(c: Cofnig, x: f3) { }");
    assert_eq!(found[0].1, "type `Cofnig` is not defined");
    assert_eq!(found[0].3.as_deref(), Some("did you mean `Config`?"));
    assert_eq!(found[1].3.as_deref(), Some("did you mean `f32`?"));
}

// ----- Duplicates -----

#[test]
fn duplicate_declarations_point_at_the_first() {
    let src = "fn f() { }\nlet f = 1;\nfn g(a, a) { }\nlayer L { param w: f32; buffer w: f32; }\nstruct S { x: f32; x: f32; }";
    let found = errors(src);
    let got: Vec<_> = found
        .iter()
        .map(|e| (e.0, e.1.as_str(), e.3.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            (
                K::Duplicate,
                "`f` is defined more than once",
                Some("first defined at 1:4")
            ),
            (
                K::Duplicate,
                "`a` is defined more than once",
                Some("first defined at 3:6")
            ),
            (
                K::Duplicate,
                "`w` is defined more than once",
                Some("first defined at 4:17")
            ),
            (
                K::Duplicate,
                "`x` is defined more than once",
                Some("first defined at 5:12")
            ),
        ]
    );
}

#[test]
fn duplicate_named_arguments_are_errors() {
    let found = errors("fn f() { g(1, d: 2, d: 3) }\nfn g() { }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::DuplicateArgument);
    assert_eq!(found[0].1, "argument `d` is given more than once");
    assert_eq!(found[0].3.as_deref(), Some("first given at 1:15"));
}

#[test]
fn shadowing_is_not_a_duplicate() {
    clean("fn f(x) { let x = 1; let x = 2; x }");
    clean("let x = 1;\nfn f(x) { x }");
}

// ----- Built-ins and hints -----

#[test]
fn built_ins_resolve_and_can_be_shadowed() {
    assert_eq!(
        target("fn f(x) { x |> softmax }", "softmax", 0).0,
        DefKind::BuiltinFn
    );
    assert_eq!(
        target("fn f(x) { print(x) }", "print", 0).0,
        DefKind::BuiltinFn
    );
    // A file's own item wins over a built-in.
    assert_eq!(
        target("fn relu(x) { x }\nfn f(x) { relu(x) }", "relu(x) }", 0).0,
        DefKind::Fn
    );
    // Stage 4's special built-ins (decisions 90-93).
    for name in ["load_bytes", "randint", "sample", "print_text"] {
        let src = format!("fn f(x) {{ {name}(x) }}");
        assert_eq!(target(&src, name, 0).0, DefKind::BuiltinFn, "{name}");
    }
}

#[test]
fn batch_is_no_longer_a_built_in() {
    // Decision 92: `randint` windows replace the sample's placeholder.
    let found = errors("fn f() { batch(0_i32) }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, K::Undefined);
    assert_eq!(found[0].1, "`batch` is not defined");
}

#[test]
fn undefined_names_get_the_closest_hint_or_none() {
    let cases = [
        ("fn f(W_q) { Wq }", Some("did you mean `W_q`?")),
        ("fn f(x) { softmx(x) }", Some("did you mean `softmax`?")),
        (
            "fn f(learning_rate) { learning_rat }",
            Some("did you mean `learning_rate`?"),
        ),
        ("fn f() { something_else_entirely }", None),
        ("fn f(x) { y }", None),
    ];
    for (src, hint) in cases {
        let found = errors(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!(found[0].0, K::Undefined);
        assert_eq!(found[0].3.as_deref(), hint, "{src}");
    }
}

#[test]
fn hints_prefer_the_innermost_name() {
    // `ab` is one edit from both `ax` (outer) and `ay` (inner): the inner wins.
    let found = errors("fn f(ax) { let ay = 1; ab }");
    assert_eq!(found[0].3.as_deref(), Some("did you mean `ay`?"));
}

#[test]
fn every_name_in_an_error_free_program_is_resolved() {
    // `check_invariants` (run by `clean`) asserts that each name has a use.
    let out = clean(
        "let D = 2;\nstruct S { d: i64; }\nlayer L {\n    param w: tensor[f32; D];\n    fn go(self, x: tensor[f32; B, D]) -> tensor[f32; B] {\n        let s = S(d: D);\n        for i in 0..len(x) { x[i] = x[i] .* self.w; }\n        while s.d > 0 { }\n        if x == x { grad(sum(x), wrt: x) } else { x }\n    }\n}",
    );
    assert!(out.uses.len() > 20);
}

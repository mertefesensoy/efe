//! The order top-level constants are computed in: each after all it needs, through
//! the functions it calls too, and a cycle is a compile error with its path
//! (decisions 293 to 296).

mod common;

use common::{error, run};

/// The one error that checking `src` gives, with its hint.
fn cycle(src: &str) -> (String, String) {
    let parsed = efe_parser::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "{:?}\n{src}",
        parsed.diagnostics
    );
    let resolved = efe_resolve::resolve(src, &parsed.file);
    assert!(
        resolved.diagnostics.is_empty(),
        "{:?}\n{src}",
        resolved.diagnostics
    );
    let mut found = efe_check::check(src, &parsed.file, &resolved).diagnostics;
    assert_eq!(found.len(), 1, "{found:?}\n{src}");
    let e = found.remove(0);
    let path = e
        .message
        .split_once("is defined in terms of itself: ")
        .unwrap_or_else(|| panic!("{}\n{src}", e.message))
        .1
        .to_owned();
    (path, e.hint.unwrap_or_default())
}

#[test]
fn a_constant_waits_for_what_its_functions_read() {
    assert_eq!(
        run(
            "let N = f();\nfn f() -> i64 { g() }\nfn g() -> i64 { M }\nlet M = 3;\nfn main() { print(N); }"
        ),
        "3\n"
    );
    // Only a size: checked against the constant's value, not skipped.
    let src = "let N = f([1.0, 2.0]);\nfn f(x) -> tensor[f32; M] { x }\nfn g() -> i64 { 3 }\nlet M = g();\nfn main() { print(N); }";
    assert!(error(src).contains("should be `tensor[f32; M]`"));
    // A size in a struct's field, and in a layer's member.
    for (decl, make) in [
        ("struct S { x: tensor[f32; M]; }", "S(x: u)"),
        ("layer S { param x: tensor[f32; M]; }", "S(x: u)"),
    ] {
        let src = format!(
            "let N = f([1.0, 2.0]).x;\n{decl}\nfn f(u) -> S {{ {make} }}\nfn g() -> i64 {{ 3 }}\nlet M = g();\nfn main() {{ print(N); }}"
        );
        assert!(error(&src).contains("tensor[f32; M]"), "{src}");
    }
}

#[test]
fn the_order_is_the_source_order_where_it_can_be() {
    let src = "fn say(t: str, n: i64) -> i64 { print(t); n }
let A = say(\"A\", 1);
let N = say(\"N\", f() + g());
fn f() -> i64 { D }
fn g() -> i64 { C }
let B = say(\"B\", 2);
let C = say(\"C\", 3);
let D = say(\"D\", 4);
fn main() { print(N); }";
    assert_eq!(run(src), "A\nC\nD\nN\nB\n7\n");
}

#[test]
fn a_cycle_through_functions_is_an_error_with_its_path() {
    let (path, hint) =
        cycle("let N = f();\nfn f() -> i64 { M }\nlet M = g();\nfn g() -> i64 { N }\nfn main() {}");
    assert_eq!(path, "`N` → `f` → `M` → `g` → `N`");
    assert!(
        hint.contains("pass the value as an argument, or split the function"),
        "{hint}"
    );
    // In a branch that isn't taken (decision 294).
    let (path, _) = cycle(
        "fn f(deep: bool) -> i64 { if deep { N } else { 1 } }\nlet N = f(false);\nfn main() { print(N, f(true)); }",
    );
    assert_eq!(path, "`N` → `f` → `N`");
    // Through a method and an initializer.
    let (path, _) = cycle(
        "layer L { param w: tensor[f32; 1] = start(); fn n(self) -> i64 { 1 } }\nfn start() -> tensor[f32; 1] { ones(N) }\nlet N: i64 = L().n();\nfn main() {}",
    );
    assert_eq!(path, "`N` → `L` → `start` → `N`");
}

/// `ask` calls `size` by name on an `A`; a `B` has a `size` that reads `N`.
const BY_NAME: &str = "
layer A { param w: tensor[f32; 1]; fn size(self) -> i64 { 3 } }
layer B { param w: tensor[f32; 1]; fn size(self) -> i64 { N + 1 } }
layer Holder { param b: B = make(); }
layer Maker { param w: tensor[f32; 1]; fn go(self) -> i64 { make().w[0]; 5 } }
layer Outer { param w: tensor[f32; 1]; fn step(self) -> i64 { call_go(Maker(w: [1.0])) } }
struct Box { b: B; }
fn make() -> B { B(w: [1.0]) }
fn ask(u) -> i64 { u.size() }
fn call_go(u) -> i64 { u.go() }
fn call_step(u) -> i64 { u.step() }
fn twice(b: B) -> B { b + b }
fn minus(b: B) -> B { -b }
fn may(u) -> i64 { if false { twice(u); } 6 }
fn may_too(u) -> i64 { if false { minus(u); } 6 }
let N = ask(A(w: [1.0]));
";

#[test]
fn a_method_found_by_name_counts_once_its_layer_exists() {
    // Each makes a `B`, held in different places or by different code.
    let ways = [
        ("directly", "B(w: [1.0])"),
        ("in a function", "make()"),
        ("in a list", "[make()]"),
        ("in a struct", "Box(b: make())"),
        ("in a map", "[\"b\": make()]"),
        ("in an enum", "Option.Some(v: make())"),
        ("in a layer's initializer", "Holder()"),
        ("in a method", "Maker(w: [1.0]).go()"),
        ("in a method found by name", "call_go(Maker(w: [1.0]))"),
        (
            "in one found by name from another",
            "call_step(Outer(w: [1.0]))",
        ),
        ("by adding layers", "may(1)"),
        ("by negating one", "may_too(1)"),
    ];
    for (what, way) in ways {
        // For another constant: `B` may exist when `N` is computed.
        for m in [
            format!("let M = {way};\n"),
            format!("fn later() -> i64 {{ let m = {way}; 1 }}\nlet M = later();\n"),
        ] {
            let (path, hint) = cycle(&format!("{BY_NAME}{m}fn main() {{ print(N); }}"));
            assert_eq!(path, "`N` → `ask` → `B.size` → `N`", "{what}");
            assert!(
                hint.contains("annotate that value with its layer"),
                "{hint}"
            );
        }
        // Only for `main`: none exists by then.
        let src = format!("{BY_NAME}fn main() {{ let m = {way}; print(N, ask(make())); }}");
        assert_eq!(run(&src), "3 4\n", "{what}");
    }
}

#[test]
fn a_layer_in_a_constant_is_asked_by_name_in_order() {
    // The receiver comes out of another constant, whatever holds it.
    for (hold, take) in [
        ("L(w: [1.0])", "H"),
        ("[L(w: [1.0])]", "H[0]"),
        ("Box(l: L(w: [1.0]))", "H.l"),
        ("[1: L(w: [1.0])]", "H[1]"),
    ] {
        let src = format!(
            "let N = ask({take});\nstruct Box {{ l: L; }}\nfn ask(u) -> i64 {{ u.size() }}\nlayer L {{ param w: tensor[f32; 1]; fn size(self) -> i64 {{ M + 1 }} }}\nlet H = {hold};\nlet M = f();\nfn f() -> i64 {{ 6 }}\nfn main() {{ print(N); }}"
        );
        assert_eq!(run(&src), "7\n", "{src}");
    }
}

#[test]
fn a_constant_of_type_unit_works_as_a_local_does() {
    let body = "let G = u();\nlet K = G;\nlet L = if true { u() } else { G };\nlet P: _ = u();\n";
    let u = "fn u() { print(\"u\"); }\n";
    let shown = "print(G, K, L, P);";
    let top = run(&format!("{u}{body}fn main() {{ {shown} G; }}"));
    let local = run(&format!("{u}fn main() {{ {body}{shown} G; }}"));
    assert_eq!(top, local);
    assert_eq!(top, "u\nu\nu\n() () () ()\n");
}

/// Each program's `N` needs `M`, declared later and computed by a function, in a way
/// of its own: through a payload's size, a generic call, a layer's gradient, and so on.
/// The helper verifies the module too, so the checker's order meets the verifier's rule.
#[test]
fn a_constant_waits_however_it_needs_another() {
    let programs = [
        (include_str!("efe/constants/compound.efe"), "3 3\n"),
        (include_str!("efe/constants/dims_struct.efe"), "3 3\n"),
        (include_str!("efe/constants/enum_payload.efe"), "3 3\n"),
        (include_str!("efe/constants/fstring.efe"), "3 h3 3\n"),
        (include_str!("efe/constants/generic_wrap.efe"), "3 3\n"),
        (include_str!("efe/constants/global_struct.efe"), "3 3\n"),
        (include_str!("efe/constants/grad.efe"), "3 3\n"),
        (
            include_str!("efe/constants/layer_arith_untaken.efe"),
            "4 3\n",
        ),
        (include_str!("efe/constants/layer_size.efe"), "3 3\n"),
        (include_str!("efe/constants/list_map.efe"), "3 3\n"),
        (include_str!("efe/constants/nested_layers.efe"), "3 3\n"),
        (include_str!("efe/constants/pattern.efe"), "1 3\n"),
        (include_str!("efe/constants/size_expr.efe"), "7 3\n"),
        (
            include_str!("efe/constants/method_only_in_main.efe"),
            "3 4\n",
        ),
        (include_str!("efe/constants/pattern_binding.efe"), "7 3 3\n"),
        (include_str!("efe/constants/route_call.efe"), "3 3\n"),
        (include_str!("efe/constants/route_get.efe"), "4 3\n"),
        (
            include_str!("efe/constants/route_layout.efe"),
            "Box(x: [1.0, 1.0, 1.0]) 3\n",
        ),
        (include_str!("efe/constants/route_method.efe"), "3 3\n"),
        (
            include_str!("efe/constants/route_method_first.efe"),
            "3 3\n",
        ),
        (
            include_str!("efe/constants/route_method_repeat.efe"),
            "3 3\n",
        ),
        (
            include_str!("efe/constants/route_size.efe"),
            "[1.0, 1.0, 1.0] 3\n",
        ),
        (include_str!("efe/constants/some_independent.efe"), "2 3\n"),
    ];
    for (src, out) in programs {
        assert_eq!(run(src), out, "{src}");
    }
}

/// What `L.size`'s receivers come from: joins, reassigned variables, loops, generics,
/// patterns. Each runs, and is a cycle when `L.size` leads back. The helper verifies the
/// module, so the checker and lowering agree on which method a call may run.
#[test]
fn every_receiver_leads_to_its_method() {
    let decls = "layer L { param w: tensor[f32; 1]; fn size(self) -> i64 { M } fn next(self) -> L { self } }\nlayer A { param w: tensor[f32; 1]; fn size(self) -> i64 { 9 } }\nfn hide(x) -> _ { x }\nfn mk() -> L { L(w: [1.0]) }\n";
    let programs = [
        (
            "fn f(u) -> i64 { let l: L = u; l.size() }\nlet N = f(mk());",
            "3\n",
        ),
        ("let N = hide(mk()).next().size();", "3\n"),
        ("let N = mk().next().size();", "3\n"),
        (
            "let H = if true { mk() } else { hide(1) };\nlet N = H.size();",
            "3\n",
        ),
        (
            "fn f() -> i64 { let mut xs = []; xs = push(xs, mk()); xs[0].size() }\nlet N = f();",
            "3\n",
        ),
        (
            "fn id[type T](x: T) -> T { x }\nlet N = id(mk()).size();",
            "3\n",
        ),
        (
            "fn id[type T](x: T) -> T { x }\nlet N = id(hide(mk())).size();",
            "3\n",
        ),
        (
            "fn f(c: bool, u) -> i64 { let l = if c { mk() } else { u }; l.size() }\nlet N = f(true, 1);",
            "3\n",
        ),
        (
            "fn f(c: bool, u) -> i64 { (if c { u } else { mk() }).size() }\nlet N = f(false, 1);",
            "3\n",
        ),
        (
            "fn f() -> i64 { let mut n = 0; for l in [mk(), mk()] { n = n + l.size(); } n }\nlet N = f();",
            "6\n",
        ),
        (
            "fn f(u) -> i64 { let mut n = 0; for l in [mk(), u] { n = n + l.size(); } n }\nlet N = f(hide(mk()));",
            "6\n",
        ),
        (
            "fn f(u) -> i64 { let mut n = 0; for l in hide([mk()]) { n = n + l.size(); } n }\nlet N = f(1);",
            "3\n",
        ),
        (
            "fn f(c: i64, u) -> i64 { let l = match c { 0 => mk(), _ => u }; l.size() }\nlet N = f(0, 1);",
            "3\n",
        ),
        (
            "fn f(u) -> i64 { let mut l = mk(); l = u; l.size() }\nlet N = f(hide(mk()));",
            "3\n",
        ),
        (
            "fn f(u) -> i64 { let mut l = u; l = mk(); l.size() }\nlet N = f(1);",
            "3\n",
        ),
        (
            "let N = match Option.Some(v: mk()) { Option.Some(v) => v.size(), Option.None => 0 };",
            "3\n",
        ),
        (
            "fn g(u) -> i64 { match u { Option.Some(v) => v.size(), Option.None => 0 } }\nlet N = g(Option.Some(v: mk()));",
            "3\n",
        ),
        ("fn sz(u) -> i64 { u.size() }\nlet N = mk() |> sz;", "3\n"),
    ];
    for (program, out) in programs {
        let whole = |m: &str| {
            format!(
                "{program}\n{decls}fn three() -> i64 {{ {m} }}\nlet M = three();\nfn main() {{ print(N); }}\n"
            )
        };
        assert_eq!(run(&whole("3")), out, "{program}");
        let (path, _) = cycle(&whole("N"));
        assert!(
            path.ends_with("`L.size` → `M` → `three` → `N`"),
            "{program}: {path}"
        );
    }
}

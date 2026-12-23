//! What `struct.new`, `layer.new` and `field_set` check (decision 253): a
//! declaration's sizes hold across its members, with one binding made
//! afresh for each value built or written to, and at a cost that doesn't
//! depend on how long a list or map is.

mod common;

use common::{error, run};

const Q: &str = "\
struct Q[N] { a: list[tensor[f32; N]]; b: tensor[f32; N]; }
struct L[N] { a: list[tensor[f32; N]]; }
fn items2() -> list[tensor[f32; 2]] { let l: list[tensor[f32; 2]] = [ones(2)]; l }
fn items3() -> list[tensor[f32; 3]] { let l: list[tensor[f32; 3]] = [ones(3)]; l }
fn any(l: list[tensor[f32; _]]) -> list[tensor[f32; _]] { l }
fn two() -> Q[2] { let l: list[tensor[f32; 2]] = [ones(2)]; Q(a: l, b: ones(2)) }
";

/// The first line of the runtime error of `src`, after the declarations.
fn fails(src: &str) -> String {
    error(&format!("{Q}{src}"))
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn prints(src: &str) -> String {
    run(&format!("{Q}{src}"))
}

#[test]
fn each_construction_binds_the_sizes_afresh() {
    // The struct's `N` used to stay bound in the function that built it, so
    // the second line failed.
    assert_eq!(
        prints(
            "fn f(u, v) { print(L(a: u)); print(L(a: v)); }
             fn main() { f(items2(), items3()); }"
        ),
        "L(a: [[1.0, 1.0]])\nL(a: [[1.0, 1.0, 1.0]])\n"
    );
    // And it isn't the function's own `N`, which is 3 here.
    assert_eq!(
        prints(
            "fn f(u, y: tensor[f32; N], z: tensor[f32; N]) -> i64 { print(L(a: u)); N }
             fn main() { print(f(items2(), ones(3), ones(3))); }"
        ),
        "L(a: [[1.0, 1.0]])\n3\n"
    );
}

#[test]
fn one_binding_serves_every_field() {
    assert_eq!(
        fails(
            "struct S[N] { a: list[tensor[f32; N, N]]; }
             fn f(u) { print(S(a: u)); }
             fn main() { let l: list[tensor[f32; 2, 3]] = [ones(2, 3)]; f(l); }"
        ),
        "runtime error: field `a` of `S` should be `list[tensor[f32; N, N]]` (with N = 2), but it is `list[tensor[f32; 2, 3]]`"
    );
    assert_eq!(
        fails(
            "fn f(u, v) { print(Q(a: u, b: v)); }
             fn main() { f(items2(), ones(3)); }"
        ),
        "runtime error: field `b` of `Q` should be `tensor[f32; N]` (with N = 2), but it is `tensor[{float}; 3]`"
    );
    // Sizes written as arithmetic, before the field that binds them.
    let grown = "struct G[N] { a: list[tensor[f32; N + 1]]; b: tensor[f32; N]; }
                 fn f(u, v) { print(len(G(a: u, b: v).a)); }";
    assert_eq!(
        prints(&format!("{grown} fn main() {{ f(items3(), ones(2)); }}")),
        "1\n"
    );
    assert_eq!(
        fails(&format!("{grown} fn main() {{ f(items2(), ones(2)); }}")),
        "runtime error: the sizes of the fields of `G` don't agree: `N + 1` should be 3 (with N = 2), but it is 2"
    );
}

#[test]
fn nested_generic_structs_agree_too() {
    let decls = "struct B[N, type T] { x: T; s: tensor[f32; N]; }
                 struct O[N] { m: map[str, Option[list[tensor[f32; N]]]]; inner: B[N, list[tensor[f32; N]]]; }
                 fn f(u, v, w) { let i = B(x: v, s: w); print(len(O(m: u, inner: i).inner.x)); }
                 fn table[type T](l: list[T]) -> map[str, Option[list[T]]] {
                     let o = Option.Some(v: l); [\"k\": o]
                 }";
    let call = |a: u8, b: u8, c: u8| {
        format!("{decls} fn main() {{ f(table(items{a}()), items{b}(), ones({c})); }}")
    };
    assert_eq!(prints(&call(2, 2, 2)), "1\n");
    // The map's value type, the inner struct's argument, its own size.
    for (a, b, c) in [(3, 2, 2), (2, 3, 2), (2, 2, 3)] {
        let e = fails(&call(a, b, c));
        assert!(
            e.starts_with("runtime error: field `inner` of `O` should be"),
            "{a} {b} {c}: {e}"
        );
    }
}

#[test]
fn a_write_checks_the_sizes_the_type_knows() {
    // `p` is a `Q[2]`: the check names its size.
    assert_eq!(
        fails(
            "fn f(u) { let mut p = two(); p.a = u; print(p); }
             fn main() { f(items3()); }"
        ),
        "runtime error: this field's value should be `list[tensor[f32; 2]]`, but it is `list[tensor[f32; 3]]`"
    );
    assert_eq!(
        fails(
            "fn f(u) { let mut p = two(); p.b = u; print(p); }
             fn main() { f(ones(3)); }"
        ),
        "runtime error: this field's value should be `tensor[f32; 2]`, but it is `tensor[{float}; 3]`"
    );
    // A field without sizes is checked like any other.
    assert_eq!(
        fails(
            "struct K { k: i64; }
             fn f(u) { let mut p = K(k: 1); p.k = u; print(p); }
             fn main() { f(\"text\"); }"
        ),
        "runtime error: this field's value should be `i64`, but it is `str`"
    );
}

#[test]
fn a_write_checks_the_result_where_the_type_doesnt_know() {
    let write = |body: &str| {
        format!(
            "fn f(q: Q, u) {{ let mut p = q; {body} print(len(p.a)); }}
             fn main() {{ f(two(), ones(3)); }}"
        )
    };
    for body in ["p.b = u;", "p.b = ones(3);", "p.a = items3();"] {
        let e = fails(&write(body));
        assert!(e.starts_with("runtime error: field `"), "{body}: {e}");
    }
    assert_eq!(prints(&write("p.b = ones(2);")), "1\n");
    // Through a nested path, each struct on the way agrees.
    let nested = |c: u8| {
        format!(
            "struct R[N] {{ l: L[N]; c: tensor[f32; N]; }}
             fn f(r0: R) {{ let mut r = r0; r.l.a = items{c}(); print(len(r.l.a)); }}
             fn main() {{ let l = L(a: items2()); f(R(l: l, c: ones(2))); }}"
        )
    };
    assert_eq!(prints(&nested(2)), "1\n");
    assert_eq!(
        fails(&nested(3)),
        "runtime error: field `l` of `R` should be `L[N]` (with N = 2), but it is `L[3]`"
    );
}

#[test]
fn a_layer_s_members_agree_after_a_write() {
    let layer = "layer Lin { param W: tensor[f32; _, O]; param b: tensor[f32; O]; }";
    let write = |body: &str| {
        format!(
            "{layer} fn f(u) {{ let mut l = Lin(W: ones(2, 3), b: ones(3)); {body} print(l.b); }}
             fn main() {{ f(\"text\"); }}"
        )
    };
    assert_eq!(
        fails(&write("l.b = u;")),
        "runtime error: this field's value should be `tensor[f32; _]`, but it is `str`"
    );
    // Typed code too: a layer's sizes aren't in its type.
    assert_eq!(
        fails(&write("l.b = ones(4);")),
        "runtime error: member `b` of `Lin` should be `tensor[f32; O]` (with O = 3), but it is `tensor[f32; 4]`"
    );
    // `_` is any size.
    assert_eq!(prints(&write("l.W = ones(7, 3);")), "[1.0, 1.0, 1.0]\n");
}

/// The limit of a check that never walks a list: one made with a `_` size,
/// or that holds items of two sizes, carries `_`, which passes. A list of
/// structs carries their sizes (decision 272), so it is held to them.
#[test]
fn a_list_that_carries_no_size_passes() {
    assert_eq!(
        prints(
            "fn f(u, v) { print(len(Q(a: u, b: v).a)); }
             fn main() { let l: list[tensor[f32; _]] = [ones(2), ones(3)]; f(l, ones(3)); }"
        ),
        "2\n"
    );
    let structs = |n: u8| {
        format!(
            "struct R[N] {{ qs: list[Q[N]]; c: tensor[f32; N]; }}
             fn f(u, v) {{ print(len(R(qs: u, c: v).qs)); }}
             fn main() {{ let l = [two()]; f(l, ones({n})); }}"
        )
    };
    assert_eq!(prints(&structs(2)), "1\n");
    assert_eq!(
        fails(&structs(3)),
        "runtime error: field `c` of `R` should be `tensor[f32; N]` (with N = 2), but it is `tensor[{float}; 3]`"
    );
    // Passing a list of known size through a `_` type keeps its size.
    assert_eq!(
        fails(
            "fn f(u, v) { print(Q(a: u, b: v)); }
             fn main() { f(any(items2()), ones(3)); }"
        ),
        "runtime error: field `b` of `Q` should be `tensor[f32; N]` (with N = 2), but it is `tensor[{float}; 3]`"
    );
}

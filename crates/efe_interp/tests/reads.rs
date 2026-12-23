//! Decisions 272 and 273: a container may carry a size its type names as
//! `_`, and an item read from it is matched with its printed type.

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

const PARTS: &str = "struct Q[N] { a: tensor[f32; N]; }
struct Rows { l: list[tensor[f32; 2]]; }
struct Held[N] { l: list[tensor[f32; N]]; }
struct Bag[type T] { l: list[T]; m: map[str, T]; }
enum Tree[type T] { Leaf(v: T), Many(l: list[T]), No }
fn any(x) -> _ { x }
fn f2() -> tensor[f32; 2] { ones(2) }
fn rows(n: i64) -> list[tensor[f32; _]] { let l: list[tensor[f32; _]] = [f2(), ones(n)]; l }
fn table(n: i64) -> map[str, tensor[f32; _]] { let m: map[str, tensor[f32; _]] = [\"a\": f2(), \"b\": ones(n)]; m }
fn qs(n: i64) -> list[Q] { let l: list[Q] = [Q(a: ones(2)), Q(a: ones(n))]; l }
fn first[type T](l: list[T]) -> T { l[0] }
fn end[type T](l: list[T]) -> T { l[len(l) - 1] }
fn in_bag[type T](b: Bag[T]) -> T { b.m[\"b\"] }
fn held(h: Held[N]) -> tensor[f32; N] { h.l[1] }
fn passes(l: list[tensor[f32; 2]]) -> list[tensor[f32; 2]] { l }
";

/// `fn go(p) { body }` called with `arg` made with size 2, then with size 3
/// for one item: what it prints, and the first line of the error.
fn both(p: &str, body: &str, arg: &str) -> (String, String) {
    let src = |n: &str| {
        let arg = arg.replace('#', n);
        format!("{PARTS}fn go({p}) {{ {body} }}\nfn main() {{ go(any({arg})); }}\n")
    };
    let out = run(&src("2"));
    let e = error(&src("3"));
    let first = e.lines().next().unwrap_or_default().to_owned();
    (out, first)
}

const L: &str = "l: list[tensor[f32; 2]]";
const M: &str = "m: map[str, tensor[f32; 2]]";
/// What each error ends in.
const WANT: &str = "should be `tensor[f32; 2]`, but it is `tensor[f32; 3]`";

#[test]
fn every_way_of_reading_an_item_compares_it() {
    let item = "this item of a `list[tensor[f32; _]]`";
    let value = "this value of a `map[str, tensor[f32; _]]`";
    for (p, body, arg, what) in [
        // `index`, `for`, `last`, and a slice, whose own items are read later.
        (L, "print(l[1]);", "rows(#)", item),
        (L, "for x in l { print(x); }", "rows(#)", item),
        (L, "print(last(l));", "rows(#)", item),
        (
            L,
            "let s = l[1..]; print(len(s)); print(s[0]);",
            "rows(#)",
            item,
        ),
        // What passes a list on: each keeps the open size.
        (
            L,
            "let k = pop(push(l, f2())); print(len(k), last(k));",
            "rows(#)",
            item,
        ),
        (
            L,
            "let k = remove(insert(l, 0, f2()), 0); print(last(k));",
            "rows(#)",
            item,
        ),
        (
            L,
            "let k = concat([f2()], l); print(k[2]);",
            "rows(#)",
            item,
        ),
        (L, "print(last(passes(l)));", "rows(#)", item),
        (
            L,
            "let mut k = l; k[0] = f2(); print(k[1]);",
            "rows(#)",
            item,
        ),
        // A map's values.
        (M, "print(m[\"b\"]);", "table(#)", value),
        (M, "for x in values(m) { print(x); }", "table(#)", item),
        (
            M,
            "let mut k = m; k[\"c\"] = f2(); print(k[\"b\"]);",
            "table(#)",
            value,
        ),
        (
            M,
            "match get(m, \"b\") { Option.Some(v) => print(v), Option.None => {} }",
            "table(#)",
            "field `v` of the `Option[tensor[f32; _]]`",
        ),
        (
            M,
            "print(get_or(m, \"b\", f2()));",
            "table(#)",
            "what `get_or` read from a `map[str, tensor[f32; _]]`",
        ),
        // In a write: the item is read, changed and put back.
        (
            L,
            "let mut k = l; k[1][0] = 5.0; print(k[1]);",
            "rows(#)",
            item,
        ),
        (
            M,
            "let mut k = m; k[\"b\"][0] = 5.0; print(k[\"b\"]);",
            "table(#)",
            value,
        ),
        // A generic function's result.
        (
            L,
            "print(end(l));",
            "rows(#)",
            "what `end` read from a `list[tensor[f32; _]]`",
        ),
        // Containers in a list, a map, an enum and a struct.
        (
            "l: list[list[tensor[f32; 2]]]",
            "print(len(l[0])); print(l[0][1]);",
            "[rows(#)]",
            item,
        ),
        (
            "l: list[map[str, tensor[f32; 2]]]",
            "for m in l { print(len(m)); print(m[\"b\"]); }",
            "[table(#)]",
            value,
        ),
        (
            "m: map[str, list[tensor[f32; 2]]]",
            "print(len(m[\"k\"])); print(last(m[\"k\"]));",
            "[\"k\": rows(#)]",
            item,
        ),
        (
            "t: Tree[tensor[f32; 2]]",
            "match t { Tree.Many(l) => { print(len(l)); print(l[1]); }, _ => {} }",
            "Tree.Many(l: rows(#))",
            item,
        ),
        (
            "r: Rows",
            "print(len(r.l)); print(r.l[1]);",
            "Rows(l: rows(#))",
            item,
        ),
        ("h: Held[2]", "print(h.l[1]);", "Held(l: rows(#))", item),
        (
            "h: Held[2]",
            "print(held(h));",
            "Held(l: rows(#))",
            "what `held` read from a `list[tensor[f32; _]]`",
        ),
        (
            "b: Bag[tensor[f32; 2]]",
            "print(b.l[0], b.m[\"a\"]); print(b.m[\"b\"]);",
            "Bag(l: rows(2), m: table(#))",
            value,
        ),
        (
            "b: Bag[tensor[f32; 2]]",
            "print(in_bag(b));",
            "Bag(l: rows(2), m: table(#))",
            "what `in_bag` read from a `list[tensor[f32; _]]`",
        ),
    ] {
        let (out, e) = both(p, body, arg);
        assert!(!out.is_empty());
        assert_eq!(e, format!("runtime error: {what} {WANT}"), "{body}");
    }
}

#[test]
fn a_struct_is_compared_by_its_sizes() {
    let (_, e) = both("l: list[Q[2]]", "print(l[0].a); print(l[1].a);", "qs(#)");
    assert_eq!(
        e,
        "runtime error: this item of a `list[Q[_]]` should be `Q[2]`, but it is `Q[3]`"
    );
    let (_, e) = both(
        "m: map[str, Q[2]]",
        "for q in values(m) { print(q.a); }",
        "[\"a\": qs(#)[1]]",
    );
    assert!(e.ends_with("should be `Q[2]`, but it is `Q[3]`"), "{e}");
}

#[test]
fn the_error_points_at_the_read() {
    let e = error(&format!(
        "{PARTS}fn go(l: list[tensor[f32; 2]]) {{\n    print(len(l));\n    let x =\n        l[1];\n    print(x);\n}}\nfn main() {{ go(any(rows(3))); }}\n"
    ));
    let line = PARTS.lines().count() + 4;
    assert!(e.contains(&format!("--> t.efe:{line}:9\n")), "{e}");
    assert!(
        e.contains("each one is compared with its type when it is read"),
        "{e}"
    );
}

#[test]
fn a_container_may_stay_open() {
    // Nothing of another size is read, so nothing stops.
    for (p, body, arg, out) in [
        (L, "print(len(l), l[0]);", "rows(3)", "2 [1.0, 1.0]\n"),
        (
            L,
            "print(len(l[0..2]), len(concat(l, l)));",
            "rows(3)",
            "2 4\n",
        ),
        (
            M,
            "print(m[\"a\"], has(m, \"b\"), keys(m));",
            "table(3)",
            "[1.0, 1.0] true [\"a\", \"b\"]\n",
        ),
        (
            "r: Rows",
            "print(r.l[0]);",
            "Rows(l: rows(3))",
            "[1.0, 1.0]\n",
        ),
        // A type that names no size takes any.
        (
            "l: list[tensor[f32; _]]",
            "for x in l { print(len(x)); }",
            "rows(3)",
            "2\n3\n",
        ),
        (
            "l: list[Q]",
            "for q in l { print(len(q.a)); }",
            "qs(3)",
            "2\n3\n",
        ),
        // Whole: shown and counted without a comparison.
        (L, "print(l);", "rows(3)", "[[1.0, 1.0], [1.0, 1.0, 1.0]]\n"),
    ] {
        let src = format!("{PARTS}fn go({p}) {{ {body} }}\nfn main() {{ go(any({arg})); }}\n");
        assert_eq!(run(&src), out, "{body}");
    }
}

#[test]
fn a_list_that_a_call_returns_is_compared_too() {
    // A map that carries `_` hides a list of size 3 behind a type that says 2.
    // The list itself may be open: then its items are compared when read.
    let src = |body: &str, held: &str| {
        format!(
            "{PARTS}fn all(n: i64) -> list[tensor[f32; _]] {{ let l: list[tensor[f32; _]] = [ones(n)]; l }}
fn go(m: map[str, list[tensor[f32; 2]]]) {{ let l = get_or(m, \"a\", []); {body} }}
fn main() {{ go(any([\"b\": all(2), \"a\": {held}])); }}\n"
        )
    };
    let three = "{ let l: list[tensor[f32; 3]] = [ones(3)]; l }";
    let two = "{ let l: list[tensor[f32; 2]] = [ones(2)]; l }";
    assert_eq!(run(&src("print(l);", two)), "[[1.0, 1.0]]\n");
    assert_eq!(
        run(&src("print(len(l), l[0]);", "rows(3)")),
        "2 [1.0, 1.0]\n"
    );
    for (body, held, want) in [
        (
            "print(len(l));",
            three,
            "what `get_or` read from a `map[str, list[tensor[f32; _]]]` should be `list[tensor[f32; 2]]`, but it is `list[tensor[f32; 3]]`",
        ),
        (
            "print(l[1]);",
            "rows(3)",
            "this item of a `list[tensor[f32; _]]` should be `tensor[f32; 2]`, but it is `tensor[f32; 3]`",
        ),
    ] {
        let e = error(&src(body, held));
        assert!(e.contains(want), "{e}");
    }
}

#[test]
fn a_size_variable_is_one_size_in_a_call() {
    let at = |body: &str| format!("{PARTS}{body}\n");
    // Bound by the tensor beside the list.
    let f = "fn f(l: list[tensor[f32; N]], w: tensor[f32; N]) -> tensor[f32; N] { l[1] + w }";
    assert_eq!(
        run(&at(&format!(
            "{f} fn main() {{ print(f(any(rows(2)), f2())); }}"
        ))),
        "[2.0, 2.0]\n"
    );
    let e = error(&at(&format!(
        "{f} fn main() {{ print(f(any(rows(3)), f2())); }}"
    )));
    assert!(
        e.starts_with("runtime error: this item of a `list[tensor[f32; _]]` should be `tensor[f32; N]` (with N = 2), but it is `tensor[f32; 3]`"),
        "{e}"
    );
    // By what the list carries, where the tensor's size is open in the caller.
    let go = "fn go(l: list[tensor[f32; 2]], w: tensor[f32; _]) { print(f(l, w)); }";
    let e = error(&at(&format!(
        "{f} {go} fn main() {{ go([f2(), f2()], ones(3)); }}"
    )));
    assert!(
        e.starts_with("runtime error: argument `w` of `f` should be `tensor[f32; N]` (with N = 2)"),
        "{e}"
    );
    // By the first item read, where nothing else says it.
    let g =
        "fn g(h: Held[N]) -> tensor[f32; N] { let mut s = h.l[0]; for x in h.l { s = s + x; } s }";
    assert_eq!(
        run(&at(&format!(
            "{g} fn main() {{ print(g(Held(l: rows(2)))); }}"
        ))),
        "[3.0, 3.0]\n"
    );
    let e = error(&at(&format!(
        "{g} fn main() {{ print(g(Held(l: rows(3)))); }}"
    )));
    assert!(e.contains("should be `tensor[f32; N]` (with N = 2)"), "{e}");
}

#[test]
fn a_layer_of_other_sizes_is_not_this_one() {
    // `own @Lin` names the sizes of the layer whose method runs. A list of
    // layers never carries any.
    let src = |n: u8| {
        format!(
            "fn any(x) -> _ {{ x }}
layer Lin {{
    param W: tensor[f32; _, O];
    fn other(self) -> _ {{
        let mut l = [self];
        l = any([Lin(W: ones(2, {n}))]);
        l[0].W @ ones(O)
    }}
}}
fn main() {{ print(Lin(W: ones(2, 3)).other()); }}
"
        )
    };
    assert_eq!(run(&src(3)), "[3.0, 3.0]\n");
    let e = error(&src(5));
    assert!(
        e.starts_with("runtime error: this item of a `list[Lin]` should be a `Lin` with the sizes of this one (O = 3), but its sizes are others"),
        "{e}"
    );
}

#[test]
fn a_moved_item_is_compared_as_a_copied_one() {
    // `l[i] = f(l[i])` moves the item out of the list and puts it back. With
    // moves off it is copied: the same result, and the same error.
    let off = Options {
        moves: false,
        ..Options::default()
    };
    for (p, body, arg) in [
        (L, "let mut k = l; k[1] = k[1] + 1.0; print(k);", "rows(#)"),
        (L, "let mut k = l; k[1][0] = 5.0; print(k);", "rows(#)"),
        (
            M,
            "let mut k = m; k[\"b\"] = k[\"b\"] + 1.0; print(k);",
            "table(#)",
        ),
        (
            M,
            "let mut k = m; k[\"b\"] = get_or(k, \"b\", f2()) + 1.0; print(k);",
            "table(#)",
        ),
        (
            "m: map[str, list[tensor[f32; 2]]]",
            "let mut k = m; k[\"k\"] = push(get_or(k, \"k\", []), f2()); print(k[\"k\"][1]);",
            "[\"k\": rows(#)]",
        ),
        (
            "l: list[Q[2]]",
            "let mut k = l; k[1].a[0] = 5.0; print(k);",
            "qs(#)",
        ),
    ] {
        for n in ["2", "3"] {
            let arg = arg.replace('#', n);
            let src = format!("{PARTS}fn go({p}) {{ {body} }}\nfn main() {{ go(any({arg})); }}\n");
            let text = |o: &Options| outcome(&src, o).map(|(out, _)| out);
            let moved = text(&Options::default());
            assert_eq!(moved, text(&off), "{body}");
            assert_eq!(moved.is_ok(), n == "2", "{body}: {moved:?}");
        }
    }
}

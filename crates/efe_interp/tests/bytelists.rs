//! What a program sees of a `list[u8]`, whatever the interpreter stores it as
//! (decision 223): its output, and its errors with their places and hints. Each
//! case runs with moves on and off. `bytefuzz.rs` does the same at random.

mod common;

use efe_interp::{Options, Stop};

const HEAD: &str = r#"struct P[type T] { l: list[T]; k: i64; }
enum E[type T] { L(l: list[T]), N }
layer Y { buffer b: list[u8]; fn at(self, i: i64) -> u8 { self.b[i] } }
fn u(x) -> _ { x }
fn two(a, b) -> _ { push(push([], a), b) }
fn add[type T](xs: list[T], x: T) -> list[T] { push(xs, x) }
fn typed(xs: list[u8]) -> list[u8] { xs }
fn main() {
    let b: list[u8] = [1, 200];
    let n: list[i64] = [1, 200];
    let s: list[i32] = [1, 200];
    let f: list[f32] = [1.0, 200.0];
    let t: list[tensor[f32; 2]] = [ones(2), ones(2)];
    let e: list[u8] = [];
"#;

/// What `body` prints, then its error, if it has one: the message, the source it
/// points at and the hint.
fn shown(body: &str, moves: bool) -> String {
    let src = format!("{HEAD}    {body}\n}}\n");
    let options = Options {
        moves,
        ..Options::default()
    };
    let module = efe_ir::lower_source(&src).unwrap_or_else(|| panic!("must check clean:\n{src}"));
    assert!(efe_ir::verify(&module).is_empty());
    common::sound(&module, &src, &options);
    let (run, out) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                let run = efe_interp::run(&module, &mut out, &options);
                (run, out)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    common::not_internal(&run, &src);
    let mut out = String::from_utf8(out).expect("UTF-8 output");
    match run {
        Ok(_) => {}
        Err(Stop::Error(e)) => {
            let at = &src[e.span.start..e.span.end];
            out += &format!("error: {}\n  at `{at}`\n", e.message);
            if let Some(hint) = e.hint {
                out += &format!("  help: {hint}\n");
            }
        }
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
    out
}

fn check(cases: &[(&str, &str)]) {
    for (body, want) in cases {
        for moves in [true, false] {
            assert_eq!(shown(body, moves), *want, "moves {moves}: {body}");
        }
    }
}

#[test]
fn equality_compares_types_too() {
    check(&[
        (
            "print(u(b) == u(n));",
            "error: `==` needs one element type on both sides, but these are `u8` and `i64`\n  at `u(b) == u(n)`\n",
        ),
        (
            "print(u(n) == u(b));",
            "error: `==` needs one element type on both sides, but these are `i64` and `u8`\n  at `u(n) == u(b)`\n",
        ),
        (
            "print(u(b) == u(s));",
            "error: `==` needs one element type on both sides, but these are `u8` and `i32`\n  at `u(b) == u(s)`\n",
        ),
        (
            "print(u(b) == u(f));",
            "error: `==` needs one element type on both sides, but these are `u8` and `f32`\n  at `u(b) == u(f)`\n",
        ),
        (
            "print(b == b, u(b) == u(typed([1, 200])), u(b) == u(typed([1, 201])), u(b) != u(typed([1])));",
            "true true false true\n",
        ),
        (
            "print(u(b) == two(1, 200)); print(two(1, 200) == u(b)); print(u(b) == two(2, 200)); print(two(1, 300) == u(b));",
            "true\ntrue\nfalse\nerror: can't convert 300 to `u8`, which holds 0 to 255\n  at `two(1, 300) == u(b)`\n",
        ),
        (
            "print(u(b) == two(1, 300));",
            "error: can't convert 300 to `u8`, which holds 0 to 255\n  at `u(b) == two(1, 300)`\n",
        ),
        (
            // The first items differ, so nothing asks whether 300 fits.
            "print(u(b) == two(2, 300)); print(two(2, 300) == u(b));",
            "false\nfalse\n",
        ),
        (
            "print(u(b) == two(1.0, 200.0));",
            "error: `==` needs one element type on both sides, but these are `u8` and `{float}`\n  at `u(b) == two(1.0, 200.0)`\n",
        ),
        (
            "print(two(1.0, 200.0) == u(b));",
            "error: `==` needs one element type on both sides, but these are `{float}` and `u8`\n  at `two(1.0, 200.0) == u(b)`\n",
        ),
        (
            "print(u(e) == u(n[0..0]), u(n[0..0]) == u(e), u(e) == u([]), u(e) == u(b));",
            "true true true false\n",
        ),
        (
            "print(Option.Some(v: b) == Option.Some(v: b), u(P(l: b, k: 1)) == u(P(l: b, k: 2)));",
            "true false\n",
        ),
        (
            "print(u(P(l: b, k: 1)) == u(P(l: n, k: 1)));",
            "error: `==` needs one element type on both sides, but these are `u8` and `i64`\n  at `u(P(l: b, k: 1)) == u(P(l: n, k: 1))`\n",
        ),
        (
            "print(u([\"k\": b]) == u([\"k\": two(1, 200)]), u([b, e]) == u([b, e]));",
            "true true\n",
        ),
    ]);
}

#[test]
fn an_item_of_another_type_is_refused() {
    check(&[
        (
            "print(push(u(b), 5_i64));",
            "error: `push` can't put a `i64` in a `list[u8]`\n  at `push(u(b), 5_i64)`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(push(u(b), 300));",
            "error: item 2 is 300, and `u8` holds only 0 to 255\n  at `push(u(b), 300)`\n",
        ),
        (
            "print(push(u(b), 2.5));",
            "error: `push` can't put a `{float}` in a `list[u8]`\n  at `push(u(b), 2.5)`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(push(u(b), \"s\"));",
            "error: `push` can't put a `str` in a `list[u8]`\n  at `push(u(b), \"s\")`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(push(u(b), u(true)));",
            "error: `push` can't put a `bool` in a `list[u8]`\n  at `push(u(b), u(true))`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(insert(u(b), 1, 256));",
            "error: item 1 is 256, and `u8` holds only 0 to 255\n  at `insert(u(b), 1, 256)`\n",
        ),
        (
            "print(insert(u(b), 1, 5_i8));",
            "error: `insert` can't put a `i8` in a `list[u8]`\n  at `insert(u(b), 1, 5_i8)`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(concat(u(b), u(n)));",
            "error: `concat` can't join a `list[u8]` and a `list[i64]`\n  at `concat(u(b), u(n))`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(concat(u(n), u(b)));",
            "error: `concat` can't join a `list[i64]` and a `list[u8]`\n  at `concat(u(n), u(b))`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(concat(u(b), two(7, 300)));",
            "error: item 3 is 300, and `u8` holds only 0 to 255\n  at `concat(u(b), two(7, 300))`\n",
        ),
        (
            "print(concat(two(7, 300), u(b)));",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `concat(two(7, 300), u(b))`\n",
        ),
        (
            "let mut x: _ = u(b); x[0] = -1; print(x);",
            "error: item 0 is -1, and `u8` holds only 0 to 255\n  at `x[0]`\n",
        ),
        (
            "let mut x: _ = u(b); x[0] = 5_i64; print(x);",
            "error: `xs[i] = …` can't put a `i64` in a `list[u8]`\n  at `x[0]`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "let mut x: _ = u(b); x[1] = 1.0; print(x);",
            "error: `xs[i] = …` can't put a `{float}` in a `list[u8]`\n  at `x[1]`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "print(add(u(b), u(300)));",
            "error: argument `x` of `add` can't become `u8`: can't convert 300 to `u8`, which holds 0 to 255\n  at `add(u(b), u(300))`\n",
        ),
        (
            "print(typed(u(n)));",
            "error: argument `xs` of `typed` should be `list[u8]`, but it is `list[i64]`\n  at `typed(u(n))`\n",
        ),
        (
            "print(typed(two(1, 256)));",
            "error: item 1 is 256, and `u8` holds only 0 to 255\n  at `typed(two(1, 256))`\n",
        ),
        (
            "print(u([two(3, 400), b]));",
            "error: item 1 is 400, and `u8` holds only 0 to 255\n  at `[two(3, 400), b]`\n",
        ),
        (
            "let mut g: _ = u([b, b]); g[0] = push(g[0], 1_i64); print(g);",
            "error: `push` can't put a `i64` in a `list[u8]`\n  at `push(g[0], 1_i64)`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
        (
            "let mut g: _ = u([b, b]); g[0] = u(n); print(g);",
            "error: `xs[i] = …` can't put a `list[i64]` in a `list[list[u8]]`\n  at `g[0]`\n  help: a list's items have one kind, element type and rank; only their sizes may differ (decision 193)\n",
        ),
    ]);
}

#[test]
fn a_list_of_untyped_numbers_gains_the_type() {
    check(&[
        (
            "let mut l: list[_] = []; l = push(l, u(1_u8)); l = push(l, u(2)); print(l); l = push(l, u(256)); print(l);",
            "[1, 2]\nerror: item 2 is 256, and `u8` holds only 0 to 255\n  at `push(l, u(256))`\n",
        ),
        (
            "let mut l: list[_] = []; l = push(l, u(250)); l = push(l, u(6_u8)); print(l); print(l[0] + l[1]);",
            "[250, 6]\nerror: `+` overflows `u8`: 256 is outside 0 to 255\n  at `l[0] + l[1]`\n  help: convert to a wider type first, as in `i64(x)`\n",
        ),
        (
            "let mut l: list[_] = []; l = push(l, u(7) / u(2)); l = push(l, u(6_u8)); print(l, l[0] * 2);",
            "[3, 6] 6\n",
        ),
        (
            "let mut l: list[_] = []; l = push(l, u(1) | u(2)); l = push(l, u(6_u8)); print(l, !l[0]);",
            "[3, 6] 252\n",
        ),
        (
            "let mut l = two(1, 2); l[0] = 7_u8; print(l, !l[1]); l = push(l, u(255)); print(l); l[1] = u(256);",
            "[7, 2] 253\n[7, 2, 255]\nerror: item 1 is 256, and `u8` holds only 0 to 255\n  at `l[1]`\n",
        ),
        (
            "let mut l = two(1, 2); l[0] = u8(l[0]); print(l, !l[1]); l = push(l, u(3)); print(l, !l[2]);",
            "[1, 2] 253\n[1, 2, 3] 252\n",
        ),
        (
            "let mut l = two(1, 300); l[0] = 7_u8; print(l);",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `l[0]`\n",
        ),
        (
            "let mut l = two(1, 300); l[1] = 7_u8; print(l, !l[0]);",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `l[1]`\n",
        ),
        (
            "let l = two(1, 300); let k = concat(l[..1], u(b)); print(l, k, !k[0]);",
            "[1, 300] [1, 1, 200] 254\n",
        ),
        (
            "print(concat(two(7, 255), u(b)), concat(u(b), two(7, 255)));",
            "[7, 255, 1, 200] [1, 200, 7, 255]\n",
        ),
        ("let l = typed(two(1, 2)); print(l, !l[0]);", "[1, 2] 254\n"),
        (
            "let l = two(1, 2); let k = typed(l); print(!l[0], !k[0]);",
            "-2 254\n",
        ),
        (
            "print(u([b, b]), u([b, two(3, 4)]), u([two(3, 4), b]));",
            "[[1, 200], [1, 200]] [[1, 200], [3, 4]] [[3, 4], [1, 200]]\n",
        ),
        ("let g = u([two(3, 4), b]); print(!g[0][0]);", "252\n"),
        (
            "let mut p = u(P(l: two(1, 2), k: 0)); p.l = push(p.l, 9_u8); print(p, !p.l[0]);",
            "P(l: [1, 2, 9], k: 0) 254\n",
        ),
        (
            "let mut l: list[_] = two(1, 2); l[0] = u8(l[0]); print(l, !l[1]); l = push(l, u(3)); print(l, !l[2]);",
            "[1, 2] 253\n[1, 2, 3] 252\n",
        ),
        (
            "let mut l: list[_] = two(1, 2); l[1] = i64(l[1]); print(l); l = push(l, u(3)); print(l, l == u(n));",
            "[1, 2]\n[1, 2, 3] false\n",
        ),
        (
            "let mut l: list[_] = two(1, 300); l[0] = u8(l[0]); print(l);",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `l[0]`\n",
        ),
        (
            "let mut l: list[_] = two(300, 1); l[0] = u8(l[0]); print(l);",
            "error: can't convert 300 to `u8`, which holds 0 to 255\n  at `u8(l[0])`\n",
        ),
        (
            "let mut p: P[_] = u(P(l: two(1, 2), k: 0)); p.l[1] = u8(p.l[1]); p.l = push(p.l, u(9)); print(p, !p.l[0]);",
            "P(l: [1, 2, 9], k: 0) 254\n",
        ),
        (
            "let mut g: list[list[_]] = two(two(1, 2), two(3, 4)); g[1][0] = u8(g[1][0]); g[1] = push(g[1], u(5)); print(g, !g[1][1], !g[0][1]);",
            "[[1, 2], [3, 4, 5]] 251 253\n",
        ),
        (
            "let mut g: list[list[_]] = two(two(1, 300), two(3, 4)); g[1][0] = u8(g[1][0]); print(g);",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `g[1]`\n",
        ),
        (
            "let mut l: list[_] = two(1, 2); let y = u(l[1]); l[0] = 7_u8; l[1] = y; print(l[0], !l[1], len(l));",
            "7 253 2\n",
        ),
        (
            "let mut l: list[_] = two(1, 300); let y = u(l[1]); l[0] = 7_u8; l[1] = y; print(l[0], !l[1], len(l));",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `l[0]`\n",
        ),
    ]);
}

#[test]
fn lists_are_read_and_changed() {
    check(&[
        (
            "print(b[2]);",
            "error: index 2 is out of range for a list of length 2\n  at `b[2]`\n",
        ),
        (
            "print(b[-1]);",
            "error: index -1 is out of range for a list of length 2\n  at `b[-1]`\n",
        ),
        (
            "let mut x: _ = u(b); x[5] = 1; print(x);",
            "error: index 5 is out of range for a list of length 2\n  at `x[5]`\n",
        ),
        (
            "let mut x: _ = u(b); x[0] = 9; print(x, b);",
            "[9, 200] [1, 200]\n",
        ),
        (
            "print(last(e));",
            "error: `last` of an empty list\n  at `last(e)`\n",
        ),
        (
            "print(pop(e));",
            "error: `pop` of an empty list\n  at `pop(e)`\n",
        ),
        (
            "print(b[1..5]);",
            "error: the slice 1..5 is out of range for a list of length 2\n  at `b[1..5]`\n",
        ),
        ("print(b[1..], b[..1], b[1..1]);", "[200] [1] []\n"),
        ("print(u(b)[1..2] == two(200, 1)[0..1]);", "true\n"),
        ("print(f\"{b}\", f\"{b[1]:04x}\", e);", "[1, 200] 00c8 []\n"),
        (
            "let mut g: list[list[u8]] = [[], [1]]; g[0] = push(g[0], 7); g[1] = push(g[1], 8); g[0][0] = g[1][1]; print(g, g[0] == g[1]);",
            "[[8], [1, 8]] false\n",
        ),
        (
            "let mut x = b; for i in 0..3 { x = push(x, u8(i)); for y in x { if y == 200 { x[1] = y - 1; } } } print(x, b);",
            "[1, 199, 0, 1, 2] [1, 200]\n",
        ),
        (
            "let mut x = b; for y in x { x = push(x, y); } print(x, len(x));",
            "[1, 200, 1, 200] 4\n",
        ),
        (
            "let mut x = b; x[0] = x[0] + 1; x[1] = x[1] / 3; print(x, b); x[1] = x[1] - 67;",
            "[2, 66] [1, 200]\nerror: `-` overflows `u8`: -1 is outside 0 to 255\n  at `x[1] - 67`\n  help: convert to a wider type first, as in `i64(x)`\n",
        ),
        (
            "let mut x = b; x = insert(x, 2, 5); x = insert(x, 0, 6); x = remove(x, 1); x = pop(x); print(x);",
            "[6, 200]\n",
        ),
        (
            "print(insert(b, 9, 5));",
            "error: index 9 is out of range for a list of length 2\n  at `insert(b, 9, 5)`\n",
        ),
        (
            "print(remove(b, 2));",
            "error: index 2 is out of range for a list of length 2\n  at `remove(b, 2)`\n",
        ),
        (
            "print(contains(b, 200), index_of(b, 200), index_of(b, 7), reverse(b));",
            "true Option.Some(v: 1) Option.None [200, 1]\n",
        ),
        (
            "print(u(b) + u(b));",
            "error: `+` doesn't apply to `list`\n  at `u(b) + u(b)`\n",
        ),
        (
            "print(u(b) < u(b));",
            "error: `<` doesn't apply to `list`\n  at `u(b) < u(b)`\n",
        ),
        (
            "print(sum(u(b)));",
            "error: `sum` needs a tensor here\n  at `sum(u(b))`\n",
        ),
        (
            "print(b[1] + 56);",
            "error: `+` overflows `u8`: 256 is outside 0 to 255\n  at `b[1] + 56`\n  help: convert to a wider type first, as in `i64(x)`\n",
        ),
        (
            "print(!b[0], b[1] / 7, b[1] << 1, i64(b[1]) + 56);",
            "254 28 144 256\n",
        ),
        (
            "print(match u(E.L(l: b)) { E.L(l) => push(l, 3), E.N => [] });",
            "[1, 200, 3]\n",
        ),
        (
            "let mut x: list[u8] = [0, 255]; x[0] = 255; x[1] = 0; print(x, [x[0], x[1]]);",
            "[255, 0] [255, 0]\n",
        ),
    ]);
}

/// A lookup by a key of another type is an error, whether or not the numbers are the same
/// (decision 305).
/// A layer's buffer is a field like another: read, compared, taken out and put back.
#[test]
fn a_layer_holds_a_byte_list() {
    check(&[
        (
            "let y = Y(b: b); print(y); print(y.b, y.at(1), y.b == b, u(y).b == two(1, 200));",
            "Y(b: [1, 200])\n[1, 200] 200 true true\n",
        ),
        (
            "let y = Y(b: b); let mut z = y; z.b = push(z.b, 7); z.b[0] = 9; print(z.b, y.b);",
            "[9, 200, 7] [1, 200]\n",
        ),
        (
            "let mut z = Y(b: b); let l = z.b; let c = z; z.b = push(l, 7); print(z.b); z = c; print(z.b, z.at(2));",
            "[1, 200, 7]\nerror: index 2 is out of range for a list of length 2\n  at `self.b[i]`\n",
        ),
    ]);
}

#[test]
fn lists_are_keys_by_their_numbers() {
    check(&[
        (
            "let m: map[list[u8], str] = [b: \"b\"]; print(m[two(1, 200)], has(u(m), two(1, 201)), has(u(m), two(1, 300)), get(u(m), u(s)));",
            "error: this map's keys are `list[u8]`, not `list[i32]`\n  at `get(u(m), u(s))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m: map[list[i64], str] = [n: \"n\"]; print(m[two(1, 200)], has(u(m), u(b[..1])));",
            "error: this map's keys are `list[i64]`, not `list[u8]`\n  at `has(u(m), u(b[..1]))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m = u([b: \"b\"]); print(has(m, two(1.0, 200.0)));",
            "error: this map's keys are `list[u8]`, not `list[{float}]`\n  at `has(m, two(1.0, 200.0))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m = u([b: \"b\"]); print(get(m, two(1.5, 200.0)));",
            "error: this map's keys are `list[u8]`, not `list[{float}]`\n  at `get(m, two(1.5, 200.0))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m = u([b: \"b\"]); print(m[two(ones(2), ones(2))]);",
            "error: this map's keys are `list[u8]`, not `list[tensor[{float}; 2]]`\n  at `m[two(ones(2), ones(2))]`\n  help: a map's keys have one type\n",
        ),
        (
            "let m = u([b: \"b\"]); print(get_or(m, u(t), \"z\"));",
            "error: `get_or`'s `K` is `list[u8]` from its first argument but `list[tensor[f32; 2]]` from its second\n  at `get_or(m, u(t), \"z\")`\n",
        ),
        (
            "let m = u([b: \"b\"]); print(has(m, zeros(0)));",
            "error: this map's keys are `list[u8]`, not `tensor[{float}; 0]`\n  at `has(m, zeros(0))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m = u([two(1, 200): \"w\"]); print(m[b], has(m, u(b[..1]))); print(has(m, u(n)));",
            "w false\ntrue\n",
        ),
        (
            "let m = u([two(1, 300): \"w\"]); print(has(m, b));",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `has(m, b)`\n",
        ),
        (
            "let m = u([P(l: b, k: 1): 1]); print(m[P(l: two(1, 200), k: 1)], has(m, P(l: b, k: 2))); print(has(m, P(l: n, k: 1)));",
            "1 false\nerror: this map's keys are `P[u8]`, not `P[i64]`\n  at `has(m, P(l: n, k: 1))`\n  help: a map's keys have one type\n",
        ),
        (
            "print(u([b: 1]) == u([two(1, 200): 1]), u([b: 1]) == u([n: 1]), u([e: 1]) == u([n[..0]: 1]));",
            "true false true\n",
        ),
        (
            "let m: map[list[u8], str] = [b: \"b\"]; print(m[two(1, 200)], has(u(m), u(n)), has(u(m), two(1, 201)), get(u(m), u(s)));",
            "error: this map's keys are `list[u8]`, not `list[i64]`\n  at `has(u(m), u(n))`\n  help: a map's keys have one type\n",
        ),
        (
            "let m: map[list[i64], str] = [n: \"n\"]; print(u(m)[u(b)], has(u(m), u(b[..1])));",
            "error: this map's keys are `list[i64]`, not `list[u8]`\n  at `u(m)[u(b)]`\n  help: a map's keys have one type\n",
        ),
        (
            "let mut m = u([b: \"b\"]); m[u(n)] = \"n\"; print(m);",
            "error: `m[k] = …` can't put a key of type `list[i64]` in a `map[list[u8], str]`\n  at `m[u(n)]`\n  help: a map's keys have one type, and its values one type; this one's keys are `list[u8]`\n",
        ),
        (
            "let mut m = u([n: \"n\"]); m[u(b)] = \"b\"; print(m);",
            "error: `m[k] = …` can't put a key of type `list[u8]` in a `map[list[i64], str]`\n  at `m[u(b)]`\n  help: a map's keys have one type, and its values one type; this one's keys are `list[i64]`\n",
        ),
        (
            "let mut m = u([b: \"b\"]); m[two(1, 2)] = \"w\"; print(m); m[two(1, 300)] = \"x\";",
            "[[1, 200]: \"b\", [1, 2]: \"w\"]\nerror: item 1 is 300, and `u8` holds only 0 to 255\n  at `m[two(1, 300)]`\n",
        ),
        (
            "let mut m: map[list[u8], i64] = [:]; for i in 0..5 { m[[u8(i % 3), 7]] = i; } print(m, keys(m)); print(m[[3, 7]]);",
            "[[0, 7]: 3, [1, 7]: 4, [2, 7]: 2] [[0, 7], [1, 7], [2, 7]]\nerror: the key [3, 7] isn't in this map\n  at `m[[3, 7]]`\n  help: test it with `has(m, k)`, or read it with `get(m, k)` or `get_or(m, k, d)`\n",
        ),
        (
            "print(values([1: 3_u8, 2: 4_u8]), keys([3_u8: 1]));",
            "[3, 4] [3]\n",
        ),
        (
            "let m: map[str, list[u8]] = [\"a\": b]; print(get_or(m, \"a\", []), get_or(m, \"z\", e), values(m));",
            "[1, 200] [] [[1, 200]]\n",
        ),
    ]);
}

#[test]
fn tensors_and_text_convert_to_lists_and_back() {
    check(&[
        (
            "print(list_to_bytes(two(1, 300)));",
            "error: item 1 is 300, and `u8` holds only 0 to 255\n  at `list_to_bytes(two(1, 300))`\n",
        ),
        (
            "print(list_to_bytes(two(1, 3)), list_to_bytes(b), list_to_bytes(e));",
            "[1, 3] [1, 200] []\n",
        ),
        (
            "print(list_to_bytes(u(n)));",
            "error: argument `items` of `list_to_bytes` should be `list[u8]`, but it is `list[i64]`\n  at `list_to_bytes(u(n))`\n",
        ),
        ("print(bytes_to_list(u([1, 2, 3])));", "[1, 2, 3]\n"),
        (
            "print(bytes_to_list(u([1, 2, 300])));",
            "error: can't convert 300 to `u8`, which holds 0 to 255\n  at `bytes_to_list(u([1, 2, 300]))`\n",
        ),
        (
            "print(bytes_to_list(u(n)));",
            "error: argument `data` of `bytes_to_list` should be `tensor[u8; _]`, but it is `list`\n  at `bytes_to_list(u(n))`\n",
        ),
        (
            "print(bytes_to_list(u(zeros(2, 2))));",
            "error: argument `data` of `bytes_to_list` should be `tensor[u8; _]`, but it is `tensor[{float}; 2, 2]`\n  at `bytes_to_list(u(zeros(2, 2)))`\n",
        ),
        (
            "print(from_utf8(list_to_bytes(b)));",
            "error: the bytes aren't valid UTF-8: byte 1 (0xC8) starts a character the bytes end before finishing\n  at `from_utf8(list_to_bytes(b))`\n  help: `from_utf8_lossy(b)` replaces each bad part with U+FFFD\n",
        ),
        (
            "print(from_utf8_lossy(list_to_bytes([104, 105, 200])));",
            "hi\u{fffd}\n",
        ),
        (
            "let l = bytes_to_list(bytes(\"héy\")); print(l, from_utf8(list_to_bytes(l)), from_utf8(list_to_bytes(l[..1])));",
            "[104, 195, 169, 121] héy h\n",
        ),
        (
            "let l = bytes_to_list(list_to_bytes(push(b, 7))); print(l, l == push(b, 7), !l[2]);",
            "[1, 200, 7] true 248\n",
        ),
    ]);
}

/// Two lists compare alike whatever type the numbers of one have. A `list[i64]`
/// is stored as plain integers, and named the wrong type in the first three.
#[test]
fn a_mixed_comparison_names_the_type_and_nothing_else_differs() {
    let cases = [
        (
            "print(u(X) == u(t));",
            "error: `==` doesn't apply to `list`: the field of `` `` is a tensor\n  at `u(X) == u(t)`\n",
        ),
        (
            "print(u(t) == u(X));",
            "error: `==` doesn't apply to `list`: the field of `` `` is a tensor\n  at `u(t) == u(X)`\n",
        ),
        (
            "print(u(P(l: X, k: 1)) == u(P(l: t, k: 1)));",
            "error: `==` doesn't apply to `P`: its field `l` is a tensor\n  at `u(P(l: X, k: 1)) == u(P(l: t, k: 1))`\n",
        ),
        (
            "print(u(X) == u([\"a\", \"b\"]));",
            "error: `==` compares two values of one type, not `T` and `str`\n  at `u(X) == u([\"a\", \"b\"])`\n",
        ),
        (
            "print(u(P(l: X, k: 1)) == u(P(l: f, k: 1)));",
            "error: `==` needs one element type on both sides, but these are `T` and `f32`\n  at `u(P(l: X, k: 1)) == u(P(l: f, k: 1))`\n",
        ),
        (
            "print(u(X) == u([f, f]));",
            "error: `==` compares two values of one type, not `T` and `list`\n  at `u(X) == u([f, f])`\n",
        ),
        (
            "print(u(X) == u(1));",
            "error: `==` compares two values of one type, not `list` and `{integer}`\n  at `u(X) == u(1)`\n",
        ),
        (
            "print(u(X) == two(1, 201), two(1, 201) == u(X), u(X) == two(1, 200));",
            "false false true\n",
        ),
        (
            "print(u(X) == two(1.0, 200.0));",
            "error: `==` needs one element type on both sides, but these are `T` and `{float}`\n  at `u(X) == two(1.0, 200.0)`\n",
        ),
        (
            "print(two(2.0, 200.0) == u(X));",
            "error: `==` needs one element type on both sides, but these are `{float}` and `T`\n  at `two(2.0, 200.0) == u(X)`\n",
        ),
        (
            "print(u(X[0..0]) == u(t[0..0]), u(X) == u(t[0..0]));",
            "true false\n",
        ),
    ];
    for (body, want) in cases {
        for (name, ty) in [("b", "u8"), ("s", "i32"), ("n", "i64")] {
            let (body, want) = (
                body.replace('X', name),
                want.replace('X', name).replace('T', ty),
            );
            for moves in [true, false] {
                assert_eq!(shown(&body, moves), want, "moves {moves}: {body}");
            }
        }
    }
}

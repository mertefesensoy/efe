//! What a program allocates grows with its steps, not their square (decision
//! 259). Copying a value that grows, or converting it again, at every step
//! allocates bytes in proportion to the square; the time would show it too,
//! but a busy machine can stretch either run.
//!
//! The counter belongs to the thread, and each program runs on a thread of
//! its own, so the tests of this binary don't see each other. `realloc`
//! counts its whole new size, since it may copy. Scanning a value allocates
//! nothing and isn't seen here: `src/work.rs` counts comparisons for that.
#![deny(unsafe_code, unsafe_op_in_unsafe_fn)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::shapes::shapes;
use efe_interp::Options;

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
    static BYTES: Cell<u64> = const { Cell::new(0) };
}

fn count(bytes: usize) {
    // No destructor and no lazy state: this never allocates. `try_with`
    // fails only while the thread ends, after its measurement.
    let _ = BYTES.try_with(|b| b.set(b.get().wrapping_add(bytes as u64)));
}

// SAFETY: `System` owns every block; pointers and layouts are forwarded
// unchanged. Counting touches one thread-local integer: it never allocates,
// locks, formats or unwinds.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller supplied a valid nonzero layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the same contract as `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: `p` is a live `System` block of this layout.
        unsafe { System.dealloc(p, layout) }
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        // SAFETY: `p` and `layout` describe the live block, and the caller
        // guarantees a valid new size.
        unsafe { System.realloc(p, layout, size) }
    }
}

/// The bytes `src` allocates while it runs, checking that it prints one of
/// `want`.
fn allocated(src: &str, want: &[usize], options: &Options) -> u64 {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| panic!("must check clean:\n{src}"));
    let (out, bytes) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                let before = BYTES.get();
                efe_interp::run(&module, &mut out, options).expect("runs");
                (out, BYTES.get() - before)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    let out = String::from_utf8(out).expect("UTF-8 output");
    let printed = |n: &usize| out == format!("{n}\n");
    assert!(want.iter().any(printed), "printed {out}, not {want:?}");
    bytes
}

/// The most that four times the steps may allocate, as a multiple. A linear
/// program stays at 4 or just under, since what it allocates once counts in
/// both runs. The bytes are the same in every run and every build, so the
/// bound can be this close; at 6, copying one of 100 lists per step passes.
const LINEAR: f64 = 4.5;

/// How many times as much `large` is as `small`: about 4 for four times the
/// steps in linear time, and about 16 in quadratic.
fn growth(name: &str, small: u64, large: u64) -> f64 {
    let ratio = large as f64 / small.max(1) as f64;
    eprintln!("{name}: {small} bytes, then {large} for four times the steps: {ratio:.2}x");
    ratio
}

/// Asserts that `4 * n` steps allocate about four times what `n` do.
/// `make(n)` is the program, and `out(n)` the number it prints.
fn linear(name: &str, n: usize, make: impl Fn(usize) -> String, out: impl Fn(usize) -> usize) {
    let on = Options::default();
    let small = allocated(&make(n), &[out(n)], &on);
    let large = allocated(&make(4 * n), &[out(4 * n)], &on);
    let ratio = growth(name, small, large);
    assert!(ratio < LINEAR, "{name}: {ratio:.1}x, not linear");
}

#[test]
fn every_shape_takes_linear_time() {
    // The owner's measurement before G1d: twice the appends took 3.5 times
    // as long, because each one copied what was there.
    let piece = "0123456789abcdef".repeat(16);
    let on = Options::default();
    // Each prints its steps, or its text's length.
    let run = |src: &str, n: usize| allocated(src, &[n, n * piece.len()], &on);
    for ((name, s), (_, l)) in shapes(10_000, &piece).iter().zip(&shapes(40_000, &piece)) {
        let ratio = growth(name, run(s, 10_000), run(l, 40_000));
        assert!(ratio < LINEAR, "{name}: {ratio:.1}x, not linear");
    }
}

/// The measure sees what it is for: without moves, every append copies, and
/// each shape whose value grows allocates quadratically. The counting shapes
/// and the tensor keep one size, so a copy of them costs the same each step;
/// `moves.rs` counts those copies.
#[test]
fn without_moves_the_growing_shapes_are_quadratic() {
    let off = Options {
        moves: false,
        ..Options::default()
    };
    let grows = |name: &str| !name.contains("counting") && !name.contains("tensor");
    let piece = "0123456789abcdef";
    let run = |src: &str, n: usize| allocated(src, &[n, n * piece.len()], &off);
    let mut seen = 0;
    // The shapes at a repeated key spread their items over up to 100 lists,
    // so each list needs more steps to outgrow a step's fixed cost.
    for (n, repeated) in [(1_000, false), (10_000, true)] {
        for ((name, s), (_, l)) in shapes(n, piece)
            .iter()
            .zip(&shapes(4 * n, piece))
            .filter(|((name, _), _)| grows(name) && name.contains("repeated") == repeated)
        {
            let ratio = growth(name, run(s, n), run(l, 4 * n));
            assert!(ratio > LINEAR, "{name}: only {ratio:.1}x without moves");
            seen += 1;
        }
    }
    assert!(seen >= 20, "only {seen} shapes");
}

#[test]
fn appends_take_linear_time() {
    let piece = "0123456789abcdef".repeat(16);
    linear(
        "appending text",
        10_000,
        |n| {
            format!(
                "fn main() {{\n    let mut out = \"\";\n    for i in 0..{n} {{\n        out = out + \"{piece}\";\n    }}\n    print(len(out));\n}}\n"
            )
        },
        |n| 256 * n,
    );
}

/// `let mut xs` filled with `n` integers.
fn fill(n: usize) -> String {
    format!(
        "let mut xs: list[i64] = [];\n    for i in 0..{n} {{\n        xs = push(xs, i);\n    }}\n    "
    )
}

#[test]
fn pushing_what_a_loop_walks_takes_linear_time() {
    // Decision 168: the loop keeps the list it started with, and copies it
    // at most once, not per step.
    linear(
        "pushing what a loop walks",
        20_000,
        |n| {
            format!(
                "fn main() {{\n    {}let mut ys: list[i64] = [];\n    for x in xs {{\n        ys = push(ys, x);\n    }}\n    print(len(ys));\n}}\n",
                fill(n)
            )
        },
        |n| n,
    );
}

// Decision 184's acceptance: `contains`, `reverse` and `concat`.

#[test]
fn contains_takes_linear_time() {
    linear(
        "contains",
        20_000,
        |n| {
            format!(
                "fn main() {{\n    {}print(if contains(xs, -1) {{ 0 }} else {{ len(xs) }});\n}}\n",
                fill(n)
            )
        },
        |n| n,
    );
}

#[test]
fn reverse_takes_linear_time() {
    // The list comes from text, not from `push`, so that a `push` that
    // copies shows in `reverse` itself.
    linear(
        "reverse",
        20_000,
        |n| {
            let text = "a".repeat(n);
            format!("fn main() {{\n    print(len(reverse(chars(\"{text}\"))));\n}}\n")
        },
        |n| n,
    );
}

#[test]
fn concat_takes_linear_time() {
    linear(
        "concat",
        20_000,
        |n| {
            format!(
                "fn main() {{\n    let mut xs: list[i64] = [];\n    for i in 0..{n} {{\n        let one: list[i64] = [i];\n        xs = concat(xs, one);\n    }}\n    print(len(xs));\n}}\n"
            )
        },
        |n| n,
    );
}

/// A function that hides its argument's type: what it returns is untyped.
const U: &str = "fn u(x) -> _ {\n    x\n}\n\n";

#[test]
fn a_weak_list_converts_once_for_a_loop_of_calls() {
    // Decision 197's acceptance: an untyped loop calling a typed function
    // on a weak list converts it once, keeping the copy for that target. A
    // conversion per call builds `n` lists of `n` items.
    linear(
        "a weak list met by a typed parameter",
        2_500,
        |n| {
            format!(
                "{U}fn weak(n) -> _ {{\n    let mut xs: _ = u([\"a\"]);\n    xs = [];\n    for i in 0..n {{\n        xs = push(xs, 7);\n    }}\n    xs\n}}\n\nfn peek(xs: list[u8], i: i64) -> u8 {{\n    xs[i]\n}}\n\nfn walk(xs, n) -> _ {{\n    let mut s = 0;\n    for i in 0..n {{\n        s = s + i64(peek(xs, i));\n    }}\n    s\n}}\n\nfn main() {{\n    print(walk(weak({n}), {n}));\n}}\n"
            )
        },
        |n| 7 * n,
    );
}

#[test]
fn a_weak_map_converts_once_for_a_loop_of_calls() {
    // Decision 204: as a list does.
    linear(
        "a weak map met by a typed parameter",
        2_500,
        |n| {
            format!(
                "fn none() -> _ {{\n    [:]\n}}\n\nfn weak(n) -> _ {{\n    let mut m = none();\n    for i in 0..n {{\n        m[i] = 7;\n    }}\n    m\n}}\n\nfn peek(m: map[i64, u8], i: i64) -> u8 {{\n    m[i]\n}}\n\nfn walk(m, n) -> _ {{\n    let mut s = 0;\n    for i in 0..n {{\n        s = s + i64(peek(m, i));\n    }}\n    s\n}}\n\nfn main() {{\n    print(walk(weak({n}), {n}));\n}}\n"
            )
        },
        |n| 7 * n,
    );
}

/// Decision 204: a typed loop of inserts allocates exactly what it does without map types.
/// `src/work.rs` counts its comparisons, and the ignored `how_long_typed_inserts_take` in
/// `maps.rs` measures its time.
#[test]
fn typed_inserts_allocate_what_inserts_do() {
    let off = Options {
        map_types: false,
        ..Options::default()
    };
    for (ty, item) in [
        ("i64", "i"),
        ("str", "str(i)"),
        ("list[i64]", "push([], i)"),
    ] {
        let n = 10_000;
        let src = format!(
            "fn main() {{\n    let mut m: map[i64, {ty}] = [:];\n    for i in 0..{n} {{\n        m[i] = {item};\n    }}\n    print(len(m));\n}}\n"
        );
        let with = allocated(&src, &[n], &Options::default());
        let without = allocated(&src, &[n], &off);
        eprintln!("map[i64, {ty}]: {with} bytes with map types, {without} without");
        assert_eq!(with, without, "map[i64, {ty}]");
    }
}

/// The `check` before a `push`, an `index_set` or a grouping step of an untyped
/// value (decision 265) keeps the container's only owner: nothing is copied.
#[test]
fn checked_items_take_linear_time() {
    for (name, body) in [
        (
            "pushing an untyped item",
            "let mut l: list[i64] = [];\n    for i in 0..n {\n        l = push(l, u);\n    }\n    print(len(l));",
        ),
        (
            "inserting an untyped key and value",
            "let mut m: map[i64, i64] = [:];\n    for i in 0..n {\n        let k: _ = i;\n        m[any(k)] = u;\n    }\n    print(len(m));",
        ),
        (
            "grouping untyped items",
            "let mut m: map[str, list[i64]] = [:];\n    for i in 0..n {\n        m[\"a\"] = push(get_or(m, \"a\", []), u);\n    }\n    print(len(m[\"a\"]));",
        ),
        (
            "writing an untyped item",
            "let mut l: list[i64] = [1, 2];\n    for i in 0..n {\n        l[0] = u;\n    }\n    print(len(l) - 2 + n);",
        ),
    ] {
        linear(
            name,
            10_000,
            |n| {
                format!(
                    "fn any(x) -> _ {{\n    x\n}}\n\nfn go(n: i64, u) {{\n    {body}\n}}\n\nfn main() {{\n    go({n}, 7);\n}}\n"
                )
            },
            |n| n,
        );
    }
}

/// Untyped numbers leave a generic struct, another field that is checked with
/// them is written, and they go back (decision 292). The place keeps what the
/// check needs of them and not a copy, whether they change before the check or
/// after it.
#[test]
fn untyped_numbers_beside_a_checked_write_take_linear_time() {
    let list = ("G(items: some, last: u(2))", "g.items");
    let cases = [
        (
            "change after the check",
            "let xs = g.items; g.last = x; g.items = push(xs, x);",
            list,
        ),
        (
            "change before the check",
            "let xs = push(g.items, x); g.last = x; g.items = xs;",
            list,
        ),
        (
            "a check on a path not taken",
            "let xs = g.items; if i < 0 { g.last = x; } g.items = push(xs, x);",
            list,
        ),
        (
            "writing the first and the last item",
            "let mut xs = push(g.items, x); xs[0] = x; xs[len(xs) - 1] = u(-1); g.last = x; g.items = xs;",
            list,
        ),
        (
            "pop and push",
            "let mut xs = pop(push(g.items, x)); xs = push(xs, x); g.last = x; g.items = xs;",
            list,
        ),
        (
            "concat",
            "let xs = concat(g.items, push([], x)); g.last = x; g.items = xs;",
            list,
        ),
        (
            "removing the last item",
            "let mut xs = push(push(g.items, x), x); xs = remove(xs, len(xs) - 1); g.last = x; g.items = xs;",
            list,
        ),
        (
            "an item of a list",
            "let row = push(g.rows[0], x); g.last = x; g.rows[0] = row;",
            ("R(rows: push([], some), last: u(2))", "g.rows[0]"),
        ),
        (
            "a map",
            "let mut m = g.m; m[i + 1] = x; g.last = x; g.m = m;",
            ("M(m: one(some[0]), last: u(2))", "g.m"),
        ),
        (
            "a map's first entry",
            "let mut m = g.m; m[i + 1] = x; m = remove(m, i); m[-i - 1] = x; g.last = x; g.m = m;",
            ("M(m: one(some[0]), last: u(2))", "g.m"),
        ),
        (
            "a struct inside",
            "let xs = push(g.p.items, x); g.last = x; g.p.items = xs;",
            ("P(p: G(items: some, last: u(2)), last: u(2))", "g.p.items"),
        ),
        (
            "an enum",
            "let xs = match g.o { Option.Some(v) => push(v, x), Option.None => some }; g.last = some; g.o = Option.Some(v: xs);",
            (
                "O(o: Option.Some(v: some), last: some)",
                "values(match g.o { Option.Some(v) => [1: v], Option.None => [:] })[0]",
            ),
        ),
        (
            "an item beside the one written",
            "let row = push(g[1], x); g[0] = push([], x); g[1] = row;",
            ("push(push([], some), some)", "g[1]"),
        ),
        (
            "a queue",
            "let xs = remove(push(push(g.items, x), x), 0); g.last = x; g.items = xs;",
            list,
        ),
        // An enum or struct that holds itself, 100 deep.
        (
            "a list of deep enums",
            "let xs = g.items; let one = xs[0]; g.last = x; g.items = push(xs, one);",
            (
                "H(items: push([], chain(100, some)), last: u(2))",
                "g.items",
            ),
        ),
        (
            "a list of deep trees",
            "let xs = g.items; let one = xs[0]; g.last = x; g.items = push(xs, one);",
            ("I(items: push([], tree(100)), last: u(2))", "g.items"),
        ),
        (
            "a list at the bottom of an enum",
            "let c = g.c; g.last = x; g.c = dive(c, x);",
            ("J(c: chain(20, some), last: u(2))", "bottom(g.c)"),
        ),
    ];
    for (name, body, (start, len)) in cases {
        linear(
            name,
            2_500,
            |n| {
                format!(
                    "{U}struct G[type T] {{ items: list[T]; last: T; }}\nstruct R[type T] {{ rows: list[list[T]]; last: T; }}\nstruct M[type T] {{ m: map[i64, T]; last: T; }}\nstruct P[type T] {{ p: G[T]; last: T; }}\nstruct O[type T] {{ o: Option[T]; last: T; }}\nenum Chain[type T] {{ More(v: T, next: Chain[T]), End(l: list[T]) }}\nstruct Tree[type T] {{ v: T; kids: list[Tree[T]]; }}\nstruct H[type T] {{ items: list[Chain[T]]; last: T; }}\nstruct I[type T] {{ items: list[Tree[T]]; last: T; }}\nstruct J[type T] {{ c: Chain[T]; last: T; }}\nfn chain(n: i64, l) -> _ {{ let mut c = u(Chain.End(l: l)); for i in 0..n {{ c = Chain.More(v: u(300), next: c); }} c }}\nfn tree(n: i64) -> _ {{ let mut t = Tree(v: u(300), kids: u([])); for i in 0..n {{ t = Tree(v: u(1), kids: push([], t)); }} t }}\nfn dive(c, x) -> _ {{ match c {{ Chain.More(v, next) => Chain.More(v: v, next: dive(next, x)), Chain.End(l) => Chain.End(l: push(l, x)) }} }}\nfn bottom(c) -> _ {{ match c {{ Chain.More(next, ..) => bottom(next), Chain.End(l) => l }} }}\nfn one(x) -> _ {{ let mut m: map[i64, _] = [:]; m[0] = x; m }}\nfn go(some: list[_], x) {{ let mut g = {start}; for i in 0..{n} {{ {body} }} print(len({len})); }}\nfn main() {{ go(push([], u(1)), u(300)); }}\n"
                )
            },
            |n| n + 1,
        );
    }
    // A tensor keeps its size, so its size grows here with the steps.
    linear(
        "a tensor",
        2_500,
        |n| {
            format!(
                "struct W[type T] {{ t: T; last: T; }}\n{U}fn go(t, y, x) {{ let mut g = W(t: t, last: y); for i in 0..{n} {{ let mut t = g.t; t[i] = x; g.last = y; g.t = t; }} print(len(g.t)); }}\nfn main() {{ go(expand(u(1), {n}), expand(u(1), 2), u(300)); }}\n"
            )
        },
        |n| n,
    );
}

/// Ways to build or change a `list[u8]` in `n` steps, each printing `n`.
fn byte_shapes(n: usize) -> Vec<(&'static str, String)> {
    let step = "u8(i % 256)";
    let grown = |init: &str, place: &str| {
        (
            format!("let mut {init};"),
            format!("{place} = push({place}, {step});"),
            format!("len({place})"),
        )
    };
    let filled = format!("let mut xs = bytes_to_list(expand(7_u8, {n}));");
    let cases = [
        ("a local", grown("xs: list[u8] = []", "xs")),
        ("a field", grown("s = B(xs: [], n: 0)", "s.xs")),
        ("a generic field", grown("s = G(xs: b, x: 1_u8)", "s.xs")),
        ("a row", grown("rows: list[list[u8]] = [[], []]", "rows[1]")),
        ("a list of nothing known", grown("xs: list[_] = []", "xs")),
        ("an untyped list", grown("xs = u([])", "xs")),
        (
            "a map's entry",
            (
                "let mut m: map[str, list[u8]] = [:];".into(),
                format!("m[\"k\"] = push(get_or(m, \"k\", []), {step});"),
                "len(m[\"k\"])".into(),
            ),
        ),
        (
            "a helper",
            (
                "let mut xs = b;".into(),
                format!("xs = add(xs, {step});"),
                "len(xs)".into(),
            ),
        ),
        (
            "concat",
            (
                "let mut xs = b;".into(),
                format!("xs = concat(xs, [{step}]);"),
                "len(xs)".into(),
            ),
        ),
        (
            "writes",
            (filled.clone(), format!("xs[i] = {step};"), "len(xs)".into()),
        ),
        (
            "bytes to a list",
            (filled.clone(), String::new(), "len(xs)".into()),
        ),
        (
            "a list to bytes",
            (filled, String::new(), "len(list_to_bytes(xs))".into()),
        ),
    ];
    cases
        .into_iter()
        .map(|(name, (init, each, show))| {
            let src = format!(
                "{U}struct B {{ xs: list[u8]; n: i64; }}\nstruct G[type T] {{ xs: list[T]; x: T; }}\nfn add(xs: list[u8], x: u8) -> list[u8] {{ push(xs, x) }}\nfn main() {{ let b: list[u8] = []; {init} for i in 0..{n} {{ {each} }} print({show}); }}\n"
            );
            (name, src)
        })
        .collect()
}

/// Decision 223: a `list[u8]` is changed in place wherever it is kept, and
/// converts to and from a tensor in linear time. Without moves each of these
/// copies the list at every step, so the measure would see it.
#[test]
fn byte_lists_take_linear_time() {
    let on = Options::default();
    let off = Options { moves: false, ..on };
    let n = 500;
    for ((name, s), (_, l)) in byte_shapes(n).iter().zip(&byte_shapes(4 * n)) {
        let of = |options| {
            growth(
                name,
                allocated(s, &[n], options),
                allocated(l, &[4 * n], options),
            )
        };
        let ratio = of(&on);
        assert!(ratio < LINEAR, "{name}: {ratio:.1}x, not linear");
        let ratio = of(&off);
        assert!(ratio > LINEAR, "{name}: only {ratio:.1}x without moves");
    }
}

/// Decision 223: a list whose items are `u8` stores a byte for each, however it
/// came to hold them. A slice copies what a list stores, so 40 more slices
/// allocate 40 times that.
#[test]
fn a_byte_list_stores_a_byte_per_item() {
    let n = 1_000;
    let bytes = "let mut b: list[u8] = []; for i in 0..n { b = push(b, u8(i % 256)); }";
    let weak = "let mut w: list[_] = []; for i in 0..n { w = push(w, u(7)); }";
    let cases = [
        ("push", "let xs = b;"),
        ("pop", "let xs = pop(push(b, 1));"),
        ("insert", "let xs = remove(insert(b, 3, 1), 0);"),
        ("a write", "let mut xs = b; xs[3] = 9; xs[4] = xs[5] / 2;"),
        (
            "an untyped write",
            "let mut xs = u(b); xs[3] = u(9); xs = push(pop(xs), u(3));",
        ),
        ("a slice", "let xs = concat(b, b)[5..n + 5];"),
        ("concat", "let xs = concat(b[..5], b[5..]);"),
        (
            "concat with untyped numbers",
            "let xs = concat(u(b[..5]), w[5..]);",
        ),
        (
            "concat to untyped numbers",
            "let xs = concat(w[5..], u(b[..5]));",
        ),
        ("reverse", "let xs = reverse(b);"),
        (
            "a loop",
            "let mut xs: list[u8] = []; for x in b { xs = push(xs, x); }",
        ),
        ("a helper", "let xs = add(pop(b), 7_u8);"),
        (
            "a struct's field",
            "let mut s = G(l: b, n: 1); s.l = push(s.l, 1); s.l = pop(s.l); let xs = s.l;",
        ),
        (
            "an enum's field",
            "let xs = match Option.Some(v: b) { Option.Some(v) => v, Option.None => [] };",
        ),
        (
            "a list's item",
            "let mut g = [b, b]; g[1][0] = 5; let xs = g[1];",
        ),
        (
            "a map's value",
            "let mut m = [\"k\": b]; m[\"k\"] = push(get_or(m, \"k\", []), 1); let xs = pop(m[\"k\"]);",
        ),
        ("a map's key", "let m = [b: 1]; let xs = keys(m)[0];"),
        (
            "a map's keys",
            "let mut m: map[u8, i64] = [:]; for x in b[..250] { m[x] = 1; } let k = keys(m); let xs = concat(concat(k, k), concat(k, k));",
        ),
        (
            "a map's values",
            "let mut m: map[i64, u8] = [:]; for i in 0..n { m[i] = 7; } let xs = values(m);",
        ),
        ("a tensor", "let xs = bytes_to_list(list_to_bytes(b));"),
        (
            "numbers read from a tensor",
            "let t = list_to_bytes(b); let mut xs = b; xs[3] = t[5]; xs[4] = sum(t[6..7]); xs = push(pop(xs), minimum(t[7], 9_u8));",
        ),
        (
            "text",
            "let xs = bytes_to_list(bytes(from_utf8(expand(65_u8, n))));",
        ),
        (
            "a literal's items",
            "let xs = concat([1_u8, 2, 3], b[3..]);",
        ),
        (
            "a list of nothing known",
            "let mut xs: list[_] = []; for x in b { xs = push(xs, x); }",
        ),
        (
            "an untyped list",
            "let mut xs = u([]); for x in b { xs = push(xs, x); }",
        ),
        ("untyped numbers at a type", "let xs: list[u8] = w;"),
        (
            "untyped numbers at a parameter",
            "let xs = add(pop(w), 7_u8);",
        ),
        ("untyped numbers and a push", "let xs = push(pop(w), 7_u8);"),
        (
            "untyped numbers and an insert",
            "let xs = insert(pop(w), 3, 7_u8);",
        ),
        (
            "untyped numbers and a write",
            "let mut xs = w; xs[3] = 7_u8;",
        ),
        (
            "untyped numbers and a write from the item",
            "let mut xs = w; xs[3] = u8(xs[3]);",
        ),
        (
            "a field's numbers and a write from the item",
            "let mut s: G[_] = u(G(l: w, n: 1)); s.l[3] = u8(s.l[3]); let xs = s.l;",
        ),
        (
            "a row's numbers and a write from the item",
            "let mut g: list[list[_]] = u([w, w]); g[1][3] = u8(g[1][3]); let xs = g[1];",
        ),
        (
            "a field's numbers and a write of the field beside it",
            "let mut s: V[_] = u(V(l: w, v: u(1))); let y = u(s.l[3]); s.v = 7_u8; s.l[3] = y; let xs = s.l;",
        ),
        (
            "the row beside it",
            "let mut g: list[list[_]] = u([w, w]); g[1][3] = u8(g[1][3]); let xs = g[0];",
        ),
    ];
    let mut wide = Vec::new();
    for (name, make) in cases {
        let run = |slices: usize| {
            let src = format!(
                "{U}struct G[type T] {{ l: list[T]; n: i64; }}\nstruct V[type T] {{ l: list[T]; v: T; }}\nfn add[type T](xs: list[T], x: T) -> list[T] {{ push(xs, x) }}\nfn main() {{ let n = {n}; {bytes} {weak} {make} let all: list[_] = xs; let mut size = 0; for i in 0..{slices} {{ size = len(all[..n]); }} print(size); }}\n"
            );
            allocated(&src, &[n], &Options::default())
        };
        let per_item = (run(41) - run(1)) as f64 / (40 * n) as f64;
        eprintln!("{name}: {per_item:.2} bytes per item");
        if per_item > 1.5 {
            wide.push((name, per_item));
        }
    }
    assert!(wide.is_empty(), "more than a byte per item: {wide:?}");
}

/// Each level of a value notes the numbers in it that not every type holds, such as 300.
/// The way to such a number has a step for each level, which the levels share: a copy at
/// each would take the square of the depth, 1 GB at 8,000 levels.
#[test]
fn a_number_deep_in_a_value_takes_linear_memory() {
    for (shape, wrap) in [
        ("lists", "push([], v)"),
        ("options", "Option.Some(v: v)"),
        ("structs in lists", "push([], One(v: v))"),
    ] {
        for (what, body) in [
            (
                "a lookup",
                "let mut m = u([:]); m[deep(300)] = 1; print(m[deep(300_u16)] * N);",
            ),
            (
                "a write after a move",
                "let mut l = push(push(u([]), deep(300)), deep(300)); let t = l[0];
                 l[0] = deep(300_u16); print((len(push(l, t)) - 2) * N);",
            ),
        ] {
            linear(
                &format!("{what}, {shape}"),
                250,
                |n| {
                    let body = body.replace('N', &n.to_string());
                    format!(
                        "struct One[type T] {{ v: T; }}
                         fn u(x) -> _ {{ x }}
                         fn deep(x) -> _ {{ let mut v: _ = x; for i in 0..{n} {{ v = {wrap}; }} v }}
                         fn main() {{ {body} }}"
                    )
                },
                |n| n,
            );
        }
    }
}

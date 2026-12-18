//! Stage G3b: lists when the program runs (decisions 160, 162, 165, 168,
//! 182–184, 187, 188), and their acceptance tests.

mod common;

use std::time::{Duration, Instant};

use common::{error, outcome, run};
use efe_interp::Options;

/// The best of three runs of `src`.
fn time(src: &str) -> Duration {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            outcome(src, &Options::default()).expect("runs");
            start.elapsed()
        })
        .min()
        .unwrap_or_default()
}

/// Asserts that `make(4 * n)` takes about four times as long as `make(n)`,
/// not sixteen: linear, against a generous bound.
fn linear(name: &str, n: usize, make: impl Fn(usize) -> String) {
    let (small, large) = (time(&make(n)), time(&make(4 * n)));
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-9);
    assert!(
        ratio < 8.0,
        "{name}: {} steps took {large:?}, {n} took {small:?}: {ratio:.1}x, not linear",
        4 * n
    );
}

#[test]
fn lists_are_built_read_changed_and_printed() {
    let src = "fn main() {\n    let mut xs: list[i64] = [3, 1, 2];\n    xs[1] = 9;\n    xs = insert(xs, 0, 7);\n    xs = remove(xs, 1);\n    print(xs, last(xs), xs[1..], xs[0], len(xs));\n    xs = pop(xs);\n    print(xs, concat(xs, [5]), chars(\"Şen\"));\n    let e: list[i64] = [];\n    print(e, len(e), str(xs) == f\"{xs}\");\n}\n";
    assert_eq!(
        run(src),
        "[7, 9, 2] 2 [9, 2] 7 3\n[7, 9] [7, 9, 5] [\"Ş\", \"e\", \"n\"]\n[] 0 true\n"
    );
}

#[test]
fn text_inside_a_list_prints_quoted_so_lists_print_apart() {
    // Decision 182.
    assert_eq!(
        run("fn main() {\n    print([\"a, b\"]);\n    print([\"a\", \"b\"]);\n}\n"),
        "[\"a, b\"]\n[\"a\", \"b\"]\n"
    );
}

#[test]
fn the_prelude_s_list_functions_run() {
    let src = "fn main() {\n    let xs = [\"a\", \"b\", \"c\"];\n    print(contains(xs, \"b\"), contains(xs, \"z\"));\n    print(index_of(xs, \"c\"), index_of(xs, \"z\"));\n    print(reverse(xs), reverse(reverse(xs)) == xs);\n}\n";
    assert_eq!(
        run(src),
        "true false\nOption.Some(v: 2) Option.None\n[\"c\", \"b\", \"a\"] true\n"
    );
}

#[test]
fn a_list_s_bounds_are_checked_when_the_program_runs() {
    for (body, message) in [
        (
            "print(xs[3]);",
            "index 3 is out of range for a list of length 3",
        ),
        (
            "print(xs[2..5]);",
            "the slice 2..5 is out of range for a list of length 3",
        ),
        ("print(xs[2..1]);", "the slice 2..1 ends before it starts"),
        (
            "xs = insert(xs, 4, 0);",
            "index 4 is out of range for a list of length 3",
        ),
        (
            "xs = remove(xs, 3);",
            "index 3 is out of range for a list of length 3",
        ),
        (
            "xs[5] = 1;",
            "index 5 is out of range for a list of length 3",
        ),
    ] {
        let e = error(&format!(
            "fn main() {{\n    let mut xs: list[i64] = [1, 2, 3];\n    {body}\n}}\n"
        ));
        assert!(
            e.starts_with(&format!("runtime error: {message}\n")),
            "{body}: {e}"
        );
    }
    let e = error("fn main() {\n    let mut xs: list[i64] = [];\n    xs = pop(xs);\n}\n");
    assert!(
        e.starts_with("runtime error: `pop` of an empty list\n"),
        "{e}"
    );
    let e = error("fn main() {\n    let xs: list[i64] = [];\n    print(last(xs));\n}\n");
    assert!(
        e.starts_with("runtime error: `last` of an empty list\n"),
        "{e}"
    );
}

#[test]
fn lists_compare_by_items() {
    let src = "fn main() {\n    let a: list[f32] = [1.0, 2.0];\n    let b: list[f32] = [1.0, 2.0];\n    let n: list[f32] = [0.0 / 0.0];\n    print(a == b, a != b, n == n);\n}\n";
    assert_eq!(run(src), "true false false\n");
}

#[test]
fn a_loop_walks_the_list_as_it_was_when_it_started() {
    // Decision 168's acceptance: pushing onto the list a loop walks stops
    // after the original length, and copies once, not per step.
    let src = "fn main() {\n    let mut xs: list[i64] = [1, 2, 3];\n    for x in xs {\n        xs = push(xs, x);\n    }\n    print(xs);\n}\n";
    let (out, stats) = outcome(src, &Options::default()).expect("runs");
    assert_eq!(out, "[1, 2, 3, 1, 2, 3]\n");
    assert_eq!(stats.copies, 1);
    linear("pushing what a loop walks", 20_000, |n| {
        format!(
            "fn main() {{\n    let mut xs: list[i64] = [];\n    for i in 0..{n} {{\n        xs = push(xs, i);\n    }}\n    let mut ys: list[i64] = [];\n    for x in xs {{\n        ys = push(ys, x);\n    }}\n    print(len(ys));\n}}\n"
        )
    });
}

#[test]
fn contains_reverse_and_concat_take_linear_time() {
    // Decision 184's acceptance.
    let fill = |n: usize| {
        format!(
            "let mut xs: list[i64] = [];\n    for i in 0..{n} {{\n        xs = push(xs, i);\n    }}\n    "
        )
    };
    linear("contains", 20_000, |n| {
        format!(
            "fn main() {{\n    {}print(contains(xs, -1));\n}}\n",
            fill(n)
        )
    });
    linear("reverse", 20_000, |n| {
        format!(
            "fn main() {{\n    {}print(len(reverse(xs)));\n}}\n",
            fill(n)
        )
    });
    linear("concat", 20_000, |n| {
        format!(
            "fn main() {{\n    let mut xs: list[i64] = [];\n    for i in 0..{n} {{\n        let one: list[i64] = [i];\n        xs = concat(xs, one);\n    }}\n    print(len(xs));\n}}\n"
        )
    });
}

/// Decision 183's acceptance: a list nested 1,000,000 deep, built untyped
/// and typed through a recursive enum, is compared, printed and dropped
/// without a stack overflow, in a debug build.
#[test]
fn a_list_nested_a_million_deep_is_compared_printed_and_dropped() {
    let src = "enum Tree {\n    Node(kids: list[Tree]),\n    Leaf,\n}\n\nfn deep(n) -> _ {\n    let mut l: _ = [\"x\"];\n    for i in 0..n {\n        l = [l];\n    }\n    l\n}\n\nfn tree(n: i64) -> Tree {\n    let mut t = Tree.Leaf;\n    for i in 0..n {\n        t = Tree.Node(kids: [t]);\n    }\n    t\n}\n\nfn main() {\n    let a = deep(1000000);\n    let b = deep(1000000);\n    print(a == b, len(str(a)));\n    let t = tree(1000000);\n    let u = tree(1000000);\n    print(t == u, len(str(t)));\n}\n";
    let (out, _) = outcome(src, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out, "true 2000005\ntrue 19000009\n");
}

#[test]
fn an_untyped_bracket_of_lists_is_a_list() {
    // Decided when the program runs: tensors stack, anything else is a list.
    assert_eq!(
        run(
            "fn wrap(x) -> _ {\n    [x, x]\n}\n\nfn main() {\n    print(wrap([\"a\"]), wrap(1));\n}\n"
        ),
        "[[\"a\"], [\"a\"]] [1, 1]\n"
    );
}

#[test]
fn an_error_inside_a_prelude_function_points_into_the_prelude() {
    // Decision 187: the prelude's text is compiled in; the calls are noted
    // in the program.
    let e = error(&stops_inside_contains());
    assert!(
        e.starts_with("runtime error: too deeply nested: more than 5000 blocks"),
        "{e}"
    );
    assert!(e.contains("--> std/prelude.efe:"), "{e}");
    assert!(e.contains("if y == x {"), "{e}");
    assert!(e.contains("= note: called from t.efe:5:"), "{e}");
    // Ten notes, then the rest counted: 21 calls are active.
    assert!(e.contains("= note: called from t.efe:3:"), "{e}");
    assert!(e.contains("= note: and 11 more calls\n"), "{e}");
}

/// A program whose run stops inside the prelude's `contains`: it opens
/// 4,998 blocks (19 calls of 250 nested `if`s, then 248 more) before the
/// call, so the block `contains` opens where `y == x` is the 5,001st, past
/// the default limit. Since Stage G3b2 nothing a value can do fails inside
/// `contains`: every type and range error stops at the call (decisions 195
/// and 197).
fn stops_inside_contains() -> String {
    let open = |k: usize| "if n >= 0 { ".repeat(k);
    let close = |k: usize| "} ".repeat(k);
    format!(
        "fn burn(n, xs) -> _ {{\n    if n > 0 {{\n        {}return burn(n - 1, xs); {}\n    }} else {{\n        {}return contains(xs, \"b\"); {}\n    }}\n    false\n}}\n\nfn main() {{\n    print(burn(19, [\"a\", \"b\"]));\n}}\n",
        open(249),
        close(249),
        open(248),
        close(248)
    )
}

#[test]
fn a_prelude_function_never_sees_the_program_s_items() {
    // Decision 189: a program's own `push`, returning the list unchanged,
    // doesn't reach inside the prelude's `reverse`; a program's own
    // `Option` doesn't reach inside `index_of`, whose result is the
    // prelude's, `std.Option`.
    let src = "enum Option {\n    Some(v: i64),\n    None,\n}\n\nfn push(xs: list[i64], x: i64) -> list[i64] {\n    xs\n}\n\nfn main() {\n    let xs: list[i64] = [1, 2, 3];\n    print(reverse(xs), push(xs, 9));\n    print(index_of(xs, 2), Option.Some(v: 1));\n}\n";
    assert_eq!(
        run(src),
        "[3, 2, 1] [1, 2, 3]\nstd.Option.Some(v: 1) Option.Some(v: 1)\n"
    );
}

#[test]
fn an_untyped_bracket_of_tensors_stops_at_64_dimensions() {
    // Decision 194: `l = [l]` from a number grew a tensor's rank without
    // limit, in quadratic time; now it stops at once.
    let src = "fn deep(n) -> _ {\n    let mut l: _ = 1;\n    for i in 0..n {\n        l = [l];\n    }\n    l\n}\n\nfn main() {\n    print(len(deep(64)));\n    print(deep(20000));\n}\n";
    let e = error(src);
    assert!(
        e.starts_with(
            "runtime error: a tensor has at most 64 dimensions, and this one would have 65\n"
        ),
        "{e}"
    );
}

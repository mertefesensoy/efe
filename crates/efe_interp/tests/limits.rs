//! The depth limits (C21 as amended, decision 84): at most 1,000 calls and
//! 5,000 blocks open at once. Both are counts, so a program stops at the same
//! point in every build; CI runs this file in debug and in release.
//!
//! Every run here is on an `efe_interp::STACK_SIZE` thread (the helpers in
//! `common` spawn one), where the counts are reached long before the stack's
//! end: the byte backstop is never what stops these programs.

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

/// A recursion that keeps `per_call` blocks open around each recursive
/// call (`if n > 0` and `per_call - 1` blocks of `if true`), started from
/// `main` inside `outer` more blocks. The deepest call enters one block (the
/// empty `else` of `if n > 0`), so at the deepest point
/// `per_call * (calls - 1) + 1 + outer` blocks are open.
fn recursion(per_call: usize, outer: usize, n: i64) -> String {
    let mut inner = "r = down(n - 1) + 1;".to_owned();
    for _ in 1..per_call {
        inner = format!("if true {{\n{inner}\n}}");
    }
    let mut call = format!("print(down({n}));");
    for _ in 0..outer {
        call = format!("if true {{\n{call}\n}}");
    }
    format!(
        "fn down(n: i64) -> i64 {{\nlet mut r = 0;\nif n > 0 {{\n{inner}\n}}\nr\n}}\n\nfn main() {{\n{call}\n}}\n"
    )
}

#[test]
fn the_limits_are_1000_calls_and_5000_blocks() {
    let o = Options::default();
    assert_eq!((o.max_calls, o.max_blocks), (1000, 5000));
    assert!(o.stack_budget < efe_interp::STACK_SIZE);
}

#[test]
fn calls_stop_after_1000() {
    // down(999) is 1,000 calls: exactly the limit.
    let edge = "fn down(n: i64) -> i64 {\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\n\nfn main() {\n    print(down(999));\n}\n";
    assert_eq!(run(edge), "999\n");
    let e = error(&edge.replace("down(999)", "down(1000)"));
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines[0],
        "runtime error: too many nested calls: the limit is 1000"
    );
    assert_eq!(lines[1], " --> t.efe:2:28");
    assert_eq!(
        lines[5],
        "  = help: a recursion this deep usually never ends; check its base case"
    );
    // Ten call sites, then a count of the rest: 1,000 active calls.
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("= note: called from t.efe:2:28"))
            .count(),
        10
    );
    assert_eq!(lines.last(), Some(&"  = note: and 990 more calls"));
}

#[test]
fn blocks_stop_after_5000() {
    // 5 blocks per call, 1,000 calls: 5 * 999 + 1 = 4,996 blocks, plus 4
    // around the call in `main` is 5,000, exactly the limit; one more fails.
    assert_eq!(run(&recursion(5, 4, 999)), "999\n");
    let e = error(&recursion(5, 5, 999));
    assert!(
        e.starts_with(
            "runtime error: too deeply nested: more than 5000 blocks are open at once in the active calls\n"
        ),
        "{e}"
    );
    assert!(
        e.contains("  = help: a recursion this deep usually never ends; check its base case\n"),
        "{e}"
    );
}

#[test]
fn a_deep_recursion_stops_at_the_same_call_in_every_build() {
    // Ten blocks per call: calls 1 to 500 hold 5,000 blocks, so call 501
    // fails at its first block, whatever the build or the platform.
    let e = error(&recursion(10, 0, 100_000));
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines[0],
        "runtime error: too deeply nested: more than 5000 blocks are open at once in the active calls"
    );
    // The failing `if n > 0` is on line 3 of `down`; 501 calls are active.
    assert_eq!(lines[1], " --> t.efe:3:1");
    assert_eq!(lines.last(), Some(&"  = note: and 491 more calls"));
}

#[test]
fn the_limits_are_options() {
    let src = recursion(1, 0, 10);
    let small = Options {
        max_calls: 5,
        ..Options::default()
    };
    let e = outcome(&src, &small).expect_err("five calls are too few");
    assert!(
        e.starts_with("runtime error: too many nested calls: the limit is 5\n"),
        "{e}"
    );
    let few = Options {
        max_blocks: 3,
        ..Options::default()
    };
    let e = outcome(&src, &few).expect_err("three blocks are too few");
    assert!(
        e.starts_with("runtime error: too deeply nested: more than 3 blocks are open at once"),
        "{e}"
    );
}

/// Stage G2: a `match` arm is a block like an `if` branch, counted the same
/// way: five nested arms per call reach the limit where five `if`s do.
#[test]
fn match_arms_count_as_blocks() {
    let mut inner = "r = down(n - 1) + 1;".to_owned();
    for _ in 1..5 {
        inner = format!("match E.A(x: 1) {{\nE.A(x) => {{\n{inner}\n}}\n_ => {{}}\n}}");
    }
    let program = |outer: usize| {
        let mut call = "print(down(999));".to_owned();
        for _ in 0..outer {
            call = format!("match E.B {{\n_ => {{\n{call}\n}}\n}}");
        }
        format!(
            "enum E {{\n    A(x: i64),\n    B,\n}}\n\nfn down(n: i64) -> i64 {{\nlet mut r = 0;\nif n > 0 {{\n{inner}\n}}\nr\n}}\n\nfn main() {{\n{call}\n}}\n"
        )
    };
    assert_eq!(run(&program(4)), "999\n");
    let e = error(&program(5));
    assert!(
        e.starts_with(
            "runtime error: too deeply nested: more than 5000 blocks are open at once in the active calls\n"
        ),
        "{e}"
    );
}

/// `m[k] = push(get_or(m, k, []), v)` reads the value in place (decision 201), and
/// still counts as the call that it is written as, and as the block that the `match` in
/// `get_or` opens (F14, decision 303). So moves don't decide where a program stops.
#[test]
fn a_get_or_in_place_meets_the_limits_of_a_call() {
    // `calls` functions are open around the op, with `blocks` blocks in all.
    let program = |calls: usize, blocks: usize, op: &str| {
        // Every call but the innermost has `each` blocks open, at least two, and the
        // last `rest` of them one more.
        let (each, rest) = (blocks / (calls - 1), blocks % (calls - 1));
        let inside = |n: usize, call: &str| {
            (0..n).fold(call.to_owned(), |inner, _| format!("if true {{ {inner} }}"))
        };
        format!(
            "fn hide(x) -> _ {{ x }}
let WORDS = hide(push([], \"x\"));
fn last() {{
    let mut m: map[str, list[i64]] = [\"a\": [1]];
    {op}
    print(m);
}}
fn down(n: i64) {{
    if n > 1 {{
        if n > {rest} {{ {} }} else {{ {} }}
    }} else {{ {} }}
}}
fn main() {{ down({}); }}
",
            inside(each - 2, "down(n - 1);"),
            inside(each - 1, "down(n - 1);"),
            inside(each - 1 + rest.min(1), "last();"),
            calls - 1
        )
    };
    let present = "m[\"a\"] = push(get_or(m, \"a\", []), 2);";
    let missing = "m[\"b\"] = push(get_or(m, \"b\", []), 2);";
    let unfit = "m[\"b\"] = push(get_or(m, \"b\", WORDS), 2);";
    let both = |src: &str| {
        let with = |moves: bool| {
            let options = Options {
                moves,
                ..Options::default()
            };
            outcome(src, &options).map(|(out, _)| out)
        };
        let (on, off) = (with(true), with(false));
        assert_eq!(on, off, "with moves and without:\n{src}");
        on
    };
    let too_many = |out: Result<String, String>, what: &str| {
        let e = out.expect_err("above a limit");
        assert!(e.starts_with(&format!("runtime error: {what}")), "{e}");
        e
    };
    let (calls, blocks) = (
        "too many nested calls: the limit is 1000",
        "too deeply nested",
    );
    for (op, prints) in [
        (present, "[\"a\": [1, 2]]\n"),
        (missing, "[\"a\": [1], \"b\": [2]]\n"),
    ] {
        // The 999th call, the 1,000th and the 1,001st.
        assert_eq!(both(&program(998, 2500, op)).as_deref(), Ok(prints));
        assert_eq!(both(&program(999, 2500, op)).as_deref(), Ok(prints));
        too_many(both(&program(1000, 2500, op)), calls);
        // The 4,999th block, the 5,000th and the 5,001st, which opens in the prelude.
        assert_eq!(both(&program(999, 4998, op)).as_deref(), Ok(prints));
        assert_eq!(both(&program(999, 4999, op)).as_deref(), Ok(prints));
        let e = too_many(both(&program(999, 5000, op)), blocks);
        assert!(e.contains("called from t.efe:5:"), "{e}");
        // With both at their limit, the call is first.
        too_many(both(&program(1000, 5000, op)), calls);
    }
    // Arguments that don't fit each other are an error before the call.
    too_many(both(&program(1000, 5000, unfit)), "`get_or`'s `V` is");
}

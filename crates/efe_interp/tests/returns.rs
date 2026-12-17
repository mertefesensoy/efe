//! Decision 126: a function without `->` drops the value its body ends
//! with, or that `return` is given. With a type known when checking that is
//! a compile error; otherwise the value must be `()` when the program runs,
//! and anything else is an error worded like the compile error, with the
//! hint to write `-> _`, which returns a value of a type not written down.

mod common;

use common::{error, run};

#[test]
fn a_value_at_the_end_of_a_body_without_an_arrow_is_a_runtime_error() {
    let src = "fn k(x) {\n    x + 1\n}\n\nfn main() {\n    k(2);\n}\n";
    assert_eq!(
        error(src),
        "runtime error: `k` has no `->`, but its body ends with a value of type `{integer}`\n --> t.efe:2:5\n  |\n2 |     x + 1\n  |     ^^^^^\n  = help: add `-> _` to the signature to return it, or end the body with `;`\n  = note: called from t.efe:6:5\n"
    );
    // A struct, a `str` and a tensor are values too.
    for value in ["\"text\"", "[2, 2]", "P(v: 2)"] {
        let src = format!(
            "struct P {{\n    v: i64;\n}}\n\nfn k(x) {{\n    x\n}}\n\nfn main() {{\n    k({value});\n}}\n"
        );
        let e = error(&src);
        assert!(
            e.contains("has no `->`, but its body ends with a value"),
            "{value}: {e}"
        );
    }
}

#[test]
fn a_value_given_to_return_without_an_arrow_is_a_runtime_error() {
    let src =
        "fn k(x) {\n    if x > 0 {\n        return x;\n    }\n}\n\nfn main() {\n    k(1);\n}\n";
    let e = error(src);
    assert_eq!(
        e.lines().next(),
        Some(
            "runtime error: `k` has no `->`, so `return` takes no value, but this is a value of type `{integer}`"
        )
    );
    assert!(
        e.contains("= help: add `-> _` to the signature to return it"),
        "{e}"
    );
    // The same function returns fine on the other path.
    let src = "fn k(x) {\n    if x > 0 {\n        return x;\n    }\n}\n\nfn main() {\n    k(-1);\n    print(\"ok\");\n}\n";
    assert_eq!(run(src), "ok\n");
}

#[test]
fn unit_values_and_dropped_ifs_are_fine() {
    // `()` from a call ends a body without `->` as it should; an `if` there
    // has no value (decision 41), typed or not.
    let src = "fn show(x) {\n    print(x)\n}\n\nfn branches(x) {\n    if x > 0 { x } else { x + 1 }\n}\n\nfn nothing(x) {\n    show(x)\n}\n\nfn main() {\n    show(1);\n    branches(2);\n    nothing(3);\n    print(\"done\");\n}\n";
    assert_eq!(run(src), "1\n3\ndone\n");
}

#[test]
fn an_unknown_return_type_returns_any_value() {
    let src = "struct P {\n    v: i64;\n}\n\nfn twice(x) -> _ {\n    x * 2\n}\n\nfn text(s) -> _ {\n    s + \"!\"\n}\n\nfn pair(v) -> _ {\n    P(v: v)\n}\n\nfn nothing() -> _ {\n    print(\"side effect\");\n}\n\nfn main() {\n    print(twice(21), twice([1.5, 2.0]), text(\"hi\"), pair(7).v);\n    print(nothing());\n}\n";
    assert_eq!(run(src), "42 [3.0, 4.0] hi! 7\nside effect\n()\n");
}

#[test]
fn a_tail_whose_type_is_partly_known_is_checked_too() {
    // Known to be a tensor or a `bool`, but not its element type or rank:
    // still gradual, so checked when the program runs, never dropped.
    let tails = [
        ("x & 1", "5", "{integer}"),
        ("-x", "5", "{integer}"),
        ("x == 1", "5", "bool"),
        ("[x]", "5", "tensor[{integer}; 1]"),
        ("x[0]", "[5]", "{integer}"),
        ("x.v", "P(v: 2)", "i64"),
        ("x.W", "L()", "tensor[f32; 2]"),
        ("x", "L()", "L"),
    ];
    for (tail, arg, shown) in tails {
        let src = format!(
            "struct P {{\n    v: i64;\n}}\n\nlayer L {{ param W: tensor[f32; 2] = ones(2); }}\n\nfn k(x) {{\n    {tail}\n}}\n\nfn main() {{\n    k({arg});\n}}\n"
        );
        let e = error(&src);
        assert!(
            e.starts_with(&format!(
                "runtime error: `k` has no `->`, but its body ends with a value of type `{shown}`"
            )),
            "{tail}: {e}"
        );
    }
    let src = "fn k(x) {\n    return x & 1;\n}\n\nfn main() {\n    k(5);\n}\n";
    assert!(error(src).contains("so `return` takes no value"));
}

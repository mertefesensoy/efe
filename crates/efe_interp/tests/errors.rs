//! Runtime errors, rendered with their span in the caret format, headed
//! `runtime error:`, with a `note: called from` line per active call.

mod common;

use common::{error, run};

#[test]
fn a_shape_error_points_at_the_op_and_lists_the_calls() {
    let src = "\
fn add(a, b) {
    a + b
}

fn f(x: tensor[f32; 2, 3], y: tensor[f32; 4]) {
    add(x, y);
}

fn main() {
    f(zeros(2, 3), zeros(4));
}
";
    assert_eq!(
        error(src),
        "\
runtime error: shapes of `+` don't match: [2, 3] + [4]
 --> t.efe:2:5
  |
2 |     a + b
  |     ^^^^^
  = note: called from t.efe:6:5
  = note: called from t.efe:10:5
"
    );
}

#[test]
fn an_argument_that_doesnt_fit_its_parameter() {
    let src = "\
fn g(x: tensor[f32; B], y: tensor[f32; B]) -> f32 {
    sum(x) + sum(y)
}

fn f(u) -> f32 {
    g(zeros(3), u)
}

fn main() {
    print(f(f32(zeros(4))));
}
";
    assert_eq!(
        error(src),
        "\
runtime error: argument `y` of `g` should be `tensor[f32; B]` (with B = 3), but it is `tensor[f32; 4]`
 --> t.efe:6:5
  |
6 |     g(zeros(3), u)
  |     ^^^^^^^^^^^^^^
  = note: called from t.efe:10:11
"
    );
    // A weak value shows the kind it adapts within.
    let weak = src.replace("f(f32(zeros(4)))", "f(zeros(4))");
    assert!(error(&weak).contains("but it is `tensor[{float}; 4]`"));
}

#[test]
fn a_result_or_an_annotation_that_doesnt_fit() {
    let src = "\
fn f(u) -> tensor[f32; 2] {
    u
}

fn main() {
    print(f(f32(zeros(3))));
}
";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: the result of `f` should be `tensor[f32; 2]`, but it is `tensor[f32; 3]`\n --> t.efe:2:5\n"),
        "{e}"
    );
    let src = "\
fn f(u) {
    let y: tensor[i64; 2] = u;
    print(y);
}

fn main() {
    f(f32(zeros(2)));
}
";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: this value should be `tensor[i64; 2]`, but it is `tensor[f32; 2]`\n --> t.efe:2:5\n"),
        "{e}"
    );
}

#[test]
fn a_layer_built_from_members_that_disagree() {
    let src = "\
layer Lin {
    param W: tensor[f32; _, O];
    param b: tensor[f32; O];
}

fn build(w, b) -> Lin {
    Lin(W: w, b: b)
}

fn main() {
    let l = build(f32(zeros(2, 3)), f32(zeros(4)));
}
";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: member `b` of `Lin` should be `tensor[f32; O]` (with O = 3), but it is `tensor[f32; 4]`"),
        "{e}"
    );
}

#[test]
fn the_right_side_of_a_scalar_and_must_be_a_scalar() {
    let src = "\
fn f(c: bool, m) -> bool {
    c && m
}

fn main() {
    print(f(true, [true, false]));
}
";
    let e = error(src);
    assert!(
        e.starts_with("runtime error: the right side of a short-circuit, beside a scalar left side, should be `bool`, but it is `tensor[bool; 2]`"),
        "{e}"
    );
}

#[test]
fn a_program_that_never_fails_has_no_error() {
    // `parameters` was replaced by layer-shaped gradients; it says so.
    let src = "\
layer L { param W: tensor[f32; 2] = zeros(2); }

fn main() {
    print(parameters(L()));
}
";
    let e = error(src);
    assert!(
        e.contains("`parameters` isn't supported: a layer's gradient has the layer's own type"),
        "{e}"
    );
    assert!(
        e.contains(
            "= help: take the gradient with respect to the layer, as in `grad(loss, wrt: model)`"
        ),
        "{e}"
    );
}

/// The full report of `fn main() {\n<body>\n}\n`'s runtime error.
fn report(body: &str) -> String {
    error(&format!("fn main() {{\n{body}\n}}\n"))
}

#[test]
fn op_errors_render_with_their_span() {
    assert_eq!(
        report("    let a: u8 = 200;\n    print(a + a);"),
        "\
runtime error: `+` overflows `u8`: 400 is outside 0 to 255
 --> t.efe:3:11
  |
3 |     print(a + a);
  |           ^^^^^
  = help: convert to a wider type first, as in `i64(x)`
"
    );
    assert_eq!(
        report("    let a: i64 = 7;\n    let z: i64 = 0;\n    print(a % z);"),
        "\
runtime error: integer remainder by zero: 7 % 0
 --> t.efe:4:11
  |
4 |     print(a % z);
  |           ^^^^^
"
    );
    assert_eq!(
        report("    let e: i64 = -2;\n    print(3 ** e);"),
        "\
runtime error: an integer can't be raised to a negative power: 3 ** -2
 --> t.efe:3:11
  |
3 |     print(3 ** e);
  |           ^^^^^^
  = help: convert to a float first, as in `f32(x) ** -1.0`
"
    );
    assert_eq!(
        report("    let x = 0.0 / 0.0;\n    print(i32(x));"),
        "\
runtime error: can't convert NaN to `i32`
 --> t.efe:3:11
  |
3 |     print(i32(x));
  |           ^^^^^^
"
    );
    assert_eq!(
        report("    let x: f32 = 1e10;\n    print(i32(x));"),
        "\
runtime error: can't convert 10000000000.0 to `i32`, which holds -2147483648 to 2147483647
 --> t.efe:3:11
  |
3 |     print(i32(x));
  |           ^^^^^^
"
    );
    assert_eq!(
        report("    let m = [1, 2, 3];\n    let i: i64 = 3;\n    print(m[i]);"),
        "\
runtime error: index 3 is out of range for dimension 0 of size 3
 --> t.efe:4:11
  |
4 |     print(m[i]);
  |           ^^^^
"
    );
    assert_eq!(
        report("    let m = [1, 2, 3];\n    let k: i64 = 4;\n    print(m[1..k]);"),
        "\
runtime error: slice 1..4 is out of range for dimension 0 of size 3
 --> t.efe:4:11
  |
4 |     print(m[1..k]);
  |           ^^^^^^^
"
    );
}

#[test]
fn gradual_calls_and_fields_fail_by_name() {
    let lin = "\
layer L {
    param W: tensor[f32; 2] = ones(2);
    fn scale(self, x: f32, k: f32) -> tensor[f32; 2] { self.W * x * k }
}
";
    let first = |src: String| error(&src).lines().next().unwrap_or("").to_owned();
    let call = |body: &str| {
        format!("{lin}fn go(u) {{\n    print({body});\n}}\nfn main() {{\n    go(L());\n}}\n")
    };
    assert_eq!(
        first(call("u.shift(1.0)")),
        "runtime error: layer `L` has no method `shift`"
    );
    assert_eq!(
        first(call("u.scale(1.0, q: 2.0)")),
        "runtime error: `L.scale` has no parameter `q`"
    );
    assert_eq!(
        first(call("u.scale(1.0)")),
        "runtime error: `L.scale` needs `k`"
    );
    let src = format!(
        "{lin}fn go(u) {{\n    print(u.scale(1.0, k: 2.0));\n}}\nfn main() {{\n    go(3);\n}}\n"
    );
    assert_eq!(
        first(src),
        "runtime error: `{integer}` has no method `scale`"
    );
    let src = "fn get(u) {\n    print(u.x);\n}\nfn main() {\n    get(3.5);\n}\n".to_owned();
    assert_eq!(first(src), "runtime error: `{float}` has no field `x`");
}

#[test]
fn huge_tensors_are_errors_not_crashes() {
    let e = report("    print(len(zeros(4294967296, 4294967296)));");
    assert!(
        e.starts_with("runtime error: the sizes of a tensor of shape [4294967296, 4294967296] multiply past what this machine can count\n"),
        "{e}"
    );
    let e = report("    print(len(zeros(1_000_000_000_000_000)));");
    assert!(
        e.starts_with(
            "runtime error: there isn't enough memory for a tensor of shape [1000000000000000]\n"
        ),
        "{e}"
    );
    // An empty tensor's other sizes must multiply within a word too, so
    // strides and a reduction's result count never overflow.
    let e = report("    print(len(zeros(0, 4294967296, 4294967296)));");
    assert!(
        e.starts_with("runtime error: the sizes of a tensor of shape [0, 4294967296, 4294967296] multiply past what this machine can count\n"),
        "{e}"
    );
    let e = report("    let a = zeros(0, 4000000000, 4000000000);\n    print(len([a, a]));");
    assert!(
        e.starts_with("runtime error: the sizes of a tensor of shape [2, 0, 4000000000, 4000000000] multiply past what this machine can count\n"),
        "{e}"
    );
    // A sum over an empty axis is far larger than its input: 10^15 `f64`s.
    let e = report("    print(len(sum(zeros(0, 1000000, 1000000000), axis: 0)));");
    assert!(
        e.starts_with(
            "runtime error: there isn't enough memory for a tensor of shape [1000000, 1000000000]\n"
        ),
        "{e}"
    );
    // `@`'s result can be far larger than its operands: 2^24 by 2^24 weak
    // `f64`s is 2 PiB, past any 47-bit address space, so the allocation
    // fails on every OS, overcommitting or not. (Sizes a system might grant
    // lazily, like 4 TiB on macOS, would be zero-filled instead: kept out of
    // tests.)
    let src = "fn mm(a, b) {\n    print(len(a @ b));\n}\nfn main() {\n    mm(zeros(16777216, 1), zeros(1, 16777216));\n}\n";
    let e = error(src);
    assert!(
        e.starts_with(
            "runtime error: there isn't enough memory for a tensor of shape [16777216, 16777216]\n --> t.efe:2:15\n"
        ),
        "{e}"
    );
}

#[test]
fn weak_floats_that_dont_fit_their_type_are_errors() {
    // Decision 85: the runtime side of decision 79. Typed code rejects
    // these literals at compile time; untyped code learns the type only
    // when it runs.
    let at = |body: &str, arg: &str| {
        error(&format!(
            "let BIG = 1e39;\nfn f(u) {{\n    {body}\n}}\nfn main() {{\n    f({arg});\n}}\n"
        ))
    };
    assert_eq!(
        at("print(u * 1e39);", "f32(2.0)"),
        "\
runtime error: can't convert 1e39 to `f32`, whose largest finite value is 3.4028235e38
 --> t.efe:3:11
  |
3 |     print(u * 1e39);
  |           ^^^^^^^^
  = note: called from t.efe:6:5
"
    );
    let first = |e: String| e.lines().next().unwrap_or("").to_owned();
    assert_eq!(
        first(at("print(u * 1000);", "f8e4m3(1.0)")),
        "runtime error: can't convert 1000 to `f8e4m3`, whose largest finite value is 448"
    );
    assert_eq!(
        first(at("print(u * 465.0);", "f8e4m3(1.0)")),
        "runtime error: can't convert 465.0 to `f8e4m3`, whose largest finite value is 448"
    );
    assert_eq!(
        first(at("print(u * 65520.0);", "f16(1.0)")),
        "runtime error: can't convert 65520.0 to `f16`, whose largest finite value is 65504"
    );
    assert_eq!(
        first(at("let y: f16 = u;", "70000")),
        "runtime error: can't convert 70000 to `f16`, whose largest finite value is 65504"
    );
    // An untyped constant takes each use's type, under the same rule.
    assert_eq!(
        first(at("print(u * BIG);", "f32(1.0)")),
        "runtime error: can't convert 1e39 to `f32`, whose largest finite value is 3.4028235e38"
    );
    // `f8e4m3` has no infinity to hold.
    assert_eq!(
        first(at("print(u * (1.0 / 0.0));", "f8e4m3(1.0)")),
        "runtime error: can't convert inf to `f8e4m3`, whose largest finite value is 448"
    );
    // Past `f64`, no float type holds a literal: since decision 245 that is
    // a compile error (`efe_check`'s float literal range test), and the
    // interpreter's check stays only as a backstop for IR from elsewhere.
}

/// An overflow's hint names a type that holds the result (G2's follow-up to
/// G1e): a wider one for a narrow type, `u64` or `i64` across the two 64-bit
/// types, and a float past them all, since no integer type is wider than
/// `u64`.
#[test]
fn an_overflow_hint_names_a_type_that_holds_the_result() {
    let hint = |body: &str| {
        let e = error(&format!("fn main() {{\n{body}\n}}\n"));
        e.lines()
            .find_map(|l| l.trim().strip_prefix("= help: ").map(str::to_owned))
            .unwrap_or_default()
    };
    let float = "no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable";
    let cases = [
        (
            "    let a = 200_u8;\n    print(a + a);",
            "convert to a wider type first, as in `i64(x)`",
        ),
        (
            "    let a = 9223372036854775807_i64;\n    print(a + 1);",
            "convert first to a type that holds it, as in `u64(x)`",
        ),
        (
            "    let a = 0_u64;\n    print(a - 1);",
            "convert first to a type that holds it, as in `i64(x)`",
        ),
        (
            "    let a = -9223372036854775807_i64;\n    print(a * 2);",
            float,
        ),
        (
            "    let x = 0xFFFF_FFFF_FFFF_FFFF + 1;\n    print(x);",
            float,
        ),
    ];
    for (body, want) in cases {
        assert_eq!(hint(body), want, "{body}");
    }
}

/// A power whose exact result doesn't even fit in 128 bits has the hint of one that no
/// integer type holds, for every type and both signs. A narrow type had the hint to
/// convert to `i64`. The results beside it keep their hints.
#[test]
fn a_power_past_128_bits_fits_no_integer_type() {
    let hint = |ty: &str, x: &str, y: &str| {
        let e = error(&format!(
            "fn f(a: {ty}, b: {ty}) -> {ty} {{ a ** b }}\nfn main() {{ print(f({x}, {y})); }}\n"
        ));
        assert!(e.contains("** ") || e.contains("`**`"), "{e}");
        let hint = e
            .lines()
            .find_map(|l| l.trim().strip_prefix("= help: ").map(str::to_owned));
        (
            e.contains(&format!("`{x} ** {y}` overflows `{ty}`, which")),
            hint.unwrap_or_default(),
        )
    };
    let none = "no integer type holds it (`u64` is the widest); compute in a float, as in `f64(x)`, if rounding is acceptable";
    let wider = "convert to a wider type first, as in `i64(x)`";
    let u64_holds = "convert first to a type that holds it, as in `u64(x)`";
    // Whether the message has the operands, because no 128 bits hold the result.
    let (past, held) = (true, false);
    for (ty, x, y, operands, want) in [
        // Past 2^127 - 1, and below -2^127.
        ("i8", "10", "40", past, none),
        ("i8", "-10", "40", past, none),
        ("i8", "-10", "41", past, none),
        ("i8", "2", "127", past, none),
        ("i16", "10", "40", past, none),
        ("i16", "-10", "41", past, none),
        ("i32", "10", "40", past, none),
        ("i32", "-10", "41", past, none),
        ("i64", "10", "40", past, none),
        ("i64", "-10", "41", past, none),
        ("u8", "10", "40", past, none),
        ("u16", "10", "40", past, none),
        ("u32", "10", "40", past, none),
        ("u64", "10", "40", past, none),
        // An exponent above 2^32 - 1.
        ("i64", "2", "4294967296", past, none),
        ("u64", "2", "4294967296", past, none),
        // Within 128 bits, but no type holds it.
        ("i8", "-2", "127", held, none),
        ("i16", "10", "20", held, none),
        ("u8", "2", "64", held, none),
        ("i8", "-2", "65", held, none),
        // `u64` alone holds it.
        ("i8", "2", "63", held, u64_holds),
        ("u32", "2", "63", held, u64_holds),
        ("i64", "2", "63", held, u64_holds),
        // `i64` holds it.
        ("i8", "2", "7", held, wider),
        ("i8", "-2", "63", held, wider),
        ("i16", "2", "62", held, wider),
        ("i32", "-10", "11", held, wider),
        ("u8", "2", "8", held, wider),
        ("u16", "2", "16", held, wider),
        ("u32", "2", "62", held, wider),
    ] {
        assert_eq!(
            hint(ty, x, y),
            (operands, want.to_owned()),
            "{x}_{ty} ** {y}"
        );
    }
    // An `i4` holds at most 7, and its lowest number to its highest power is -8^7.
    assert_eq!(hint("i4", "7", "7"), (held, wider.to_owned()));
    assert_eq!(hint("i4", "-8", "7"), (held, wider.to_owned()));
}

/// The right side of a short-circuit becomes its value, so it is checked
/// unless its type is a scalar `bool`: a scalar of unknown element type went
/// through, and `let b: bool` held a float.
#[test]
fn a_short_circuit_checks_a_right_side_of_unknown_element_type() {
    let src = |e: &str| {
        format!(
            "fn any(x) -> _ {{ x }}\nfn go(e: tensor[_; 3]) {{ let b: bool = {e}; print(b); }}\nfn main() {{ go(any(ones(3))); }}\n"
        )
    };
    for e in ["true && sum(e)", "false || sum(e)"] {
        assert!(
            error(&src(e)).starts_with(
                "runtime error: the right side of a short-circuit, beside a scalar left side, should be `bool`"
            ),
            "{e}"
        );
    }
    assert_eq!(run(&src("true && sum(e) > 0.0")), "true\n");
}

/// Each of these held a value of another type than its `let` names, because an
/// unknown element type beside a literal was given a default.
#[test]
fn an_unknown_element_type_is_checked_at_the_annotation() {
    for (ty, e, arg) in [
        ("tensor[i64; 3]", "e + 1", "u8([1, 2, 3])"),
        ("tensor[f32; 3]", "0.5 + e", "f16([1.0, 2.0, 3.0])"),
        ("tensor[i64; 3]", "maximum(e, 1)", "u8([1, 2, 3])"),
        (
            "tensor[f32; 3]",
            "softmax(e, axis: 0)",
            "f64([1.0, 2.0, 3.0])",
        ),
    ] {
        let src = format!(
            "fn any(x) -> _ {{ x }}\nfn go(e: tensor[_; 3]) {{ let r: {ty} = {e}; print(r); }}\nfn main() {{ go(any({arg})); }}\n"
        );
        let found = error(&src);
        assert!(
            found.starts_with(&format!("runtime error: this value should be `{ty}`")),
            "{e}: {found}"
        );
    }
}

/// A reduction of an unknown element type is checked at the annotation.
#[test]
fn an_unknown_reduction_is_checked_at_the_annotation() {
    for (ty, e, arg) in [
        ("f32", "mean(e, axis: 0)", "f64([1.0, 2.0, 3.0])"),
        ("i64", "max(e, axis: 0)", "f32([1.0, 2.0, 3.0])"),
    ] {
        let src = format!(
            "fn any(x) -> _ {{ x }}\nfn go(e: tensor[_; 3]) {{ let r: {ty} = {e}; print(r); }}\nfn main() {{ go(any({arg})); }}\n"
        );
        let found = error(&src);
        assert!(
            found.starts_with(&format!("runtime error: this value should be `{ty}`")),
            "{e}: {found}"
        );
    }
}

/// Each of these stored text in an `i64`: the `if` or `match` was typed by the
/// branch that is known.
#[test]
fn a_join_with_an_unknown_branch_is_checked_later() {
    for e in [
        "if c { u } else { 1_i64 }",
        "if c == false { 1_i64 } else { u }",
        "if c == false { 1 } else if c { u } else { 2 }",
        "match k { Option.Some(..) => u, Option.None => 1_i64 }",
        "match k { Option.None => 1, Option.Some(..) => u }",
        "if c { { { u } } } else { { 1_i64 } }",
    ] {
        let src = |arg: &str| {
            format!(
                "fn go(c: bool, k: Option[i64], u) {{ let n = {e}; let m: i64 = n; print(m); }}\nfn main() {{ go(true, Option.Some(v: 1), {arg}); }}\n"
            )
        };
        assert!(
            error(&src("\"text\""))
                .starts_with("runtime error: this value should be `i64`, but it is `str`"),
            "{e}"
        );
        assert_eq!(run(&src("5")), "5\n", "{e}");
    }
}

/// A variable has one type, written or inferred, and an assignment is held to
/// it as a `let` is (decision 261). Each of these left another value in the
/// variable.
#[test]
fn an_assignment_is_checked_against_the_variable_s_type() {
    for (start, want, arg, got) in [
        ("let mut n: i64 = 1;", "i64", "\"text\"", "str"),
        ("let mut n = 1;", "i64", "\"text\"", "str"),
        ("let mut n = 1;", "i64", "1.5_f32", "f32"),
        (
            "let mut n = ones(2);",
            "tensor[f32; 2]",
            "f32(ones(3))",
            "tensor[f32; 3]",
        ),
        ("let mut n: list[i64] = [];", "list[i64]", "1_i64", "i64"),
    ] {
        for body in ["n = u;", "for i in 0..2 { n = u; }", "if true { n = u; }"] {
            let src =
                format!("fn go(u) {{ {start} {body} print(n); }}\nfn main() {{ go({arg}); }}\n");
            assert!(
                error(&src).starts_with(&format!(
                    "runtime error: this value should be `{want}`, but it is `{got}`"
                )),
                "{src}: {}",
                error(&src)
            );
        }
    }
    // An untyped number takes the variable's type, and must fit it.
    let set = |arg: &str| {
        format!(
            "fn go(u) {{ let mut n: u8 = 1; n = u; print(n + n); }}\nfn main() {{ go({arg}); }}\n"
        )
    };
    assert_eq!(run(&set("7")), "14\n");
    assert!(error(&set("200")).contains("`+` overflows `u8`"));
    assert!(error(&set("300")).contains("300"));
}

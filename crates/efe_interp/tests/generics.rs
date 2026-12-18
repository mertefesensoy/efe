//! Stage G3a: generic functions, enums and structs run as one function for
//! every type (decision 167), the prelude's `Option` and `Result` (decision
//! 166), and a type variable's value formatted as `print` shows it
//! (decision 175).

mod common;

use common::{error, outcome, run};
use efe_interp::Options;

/// The acceptance of decision 145, on a generic list: building, summing
/// through a generic function, comparing, printing and dropping a list of
/// 1,000,000 nodes, none recursing once per node, in debug.
#[test]
fn a_million_node_generic_list_is_built_compared_printed_and_dropped() {
    let src = "enum List[type T] {\n    Cons(head: T, tail: List[T]),\n    Nil,\n}\n\nfn push[type T](l: List[T], x: T) -> List[T] {\n    List.Cons(head: x, tail: l)\n}\n\nfn len[type T](l: List[T]) -> i64 {\n    let mut n = 0;\n    let mut cur = l;\n    let mut more = true;\n    while more {\n        match cur {\n            List.Cons(tail, ..) => {\n                n = n + 1;\n                cur = tail;\n            }\n            List.Nil => {\n                more = false;\n            }\n        }\n    }\n    n\n}\n\nfn build(n: i64) -> List[i64] {\n    let mut l: List[i64] = List.Nil;\n    for i in 0..n {\n        l = push(l, i);\n    }\n    l\n}\n\nfn main() {\n    let a = build(1000000);\n    let b = build(1000000);\n    print(len(a), a == b, a != b);\n    let c = push(b, -1);\n    print(a == c);\n    print(a);\n}\n";
    let (out, _) = outcome(src, &Options::default()).unwrap_or_else(|e| panic!("{e}"));
    let mut lines = out.lines();
    assert_eq!(lines.next(), Some("1000000 true false"));
    assert_eq!(lines.next(), Some("false"));
    let printed = lines.next().expect("the list");
    assert!(
        printed.starts_with("List.Cons(head: 999999, tail: List.Cons(head: 999998, tail: "),
        "{}",
        &printed[..80]
    );
    assert_eq!(printed.matches("List.Cons(").count(), 1_000_000);
}

#[test]
fn one_generic_function_serves_every_type() {
    let src = "enum List[type T] {\n    Cons(head: T, tail: List[T]),\n    Nil,\n}\n\nenum Color {\n    Red,\n    Green,\n}\n\nstruct P {\n    x: i64;\n}\n\nfn has[type T](l: List[T], x: T) -> bool where T: eq {\n    match l {\n        List.Cons(head, tail) => head == x || has(tail, x),\n        List.Nil => false,\n    }\n}\n\nfn one[type T](x: T) -> List[T] {\n    List.Cons(head: x, tail: List.Nil)\n}\n\nfn main() {\n    print(has(one(\"b\"), \"b\"), has(one(\"b\"), \"c\"));\n    print(has(one(Color.Green), Color.Green), has(one(Color.Green), Color.Red));\n    print(has(one(P(x: 1)), P(x: 1)), has(one(P(x: 1)), P(x: 2)));\n    print(has(one(2.5), 2.5), has(one(Option.Some(v: 1)), Option.None));\n}\n";
    assert_eq!(run(src), "true false\ntrue false\ntrue false\ntrue false\n");
}

#[test]
fn option_and_result_come_from_the_prelude() {
    let src = "fn div(a: i64, b: i64) -> Result[i64, str] {\n    if b == 0 {\n        Result.Err(e: \"division by zero\")\n    } else {\n        Result.Ok(v: a / b)\n    }\n}\n\nfn get[type T](o: Option[T], d: T) -> T {\n    match o {\n        Option.Some(v) => v,\n        Option.None => d,\n    }\n}\n\nfn main() {\n    print(div(7, 2), div(1, 0));\n    let none: Option[i64] = Option.None;\n    print(get(Option.Some(v: 3), 0), get(none, 9));\n    match div(1, 0) {\n        Result.Ok(v) => print(v),\n        Result.Err(e) => print(f\"failed: {e}\"),\n    }\n}\n";
    assert_eq!(
        run(src),
        "Result.Ok(v: 3) Result.Err(e: \"division by zero\")\n3 9\nfailed: division by zero\n"
    );
}

#[test]
fn a_type_variable_s_value_formats_as_print_shows_it() {
    // Decision 175: `print`, `str` and `f"{x}"` go through one routine, so
    // they agree on every kind of value.
    let src = "struct P {\n    x: i64;\n}\n\nfn show[type T](x: T) -> str {\n    let a = str(x);\n    let b = f\"{x}\";\n    if a != b {\n        print(\"disagree\");\n    }\n    print(x);\n    a\n}\n\nfn main() {\n    print(show(1.5));\n    print(show(\"Şensoy\"));\n    print(show(Option.Some(v: 3)));\n    print(show(P(x: 2)));\n    print(show(zeros(2, 2)));\n    print(show(true));\n}\n";
    assert_eq!(
        run(src),
        "1.5\n1.5\nŞensoy\nŞensoy\nOption.Some(v: 3)\nOption.Some(v: 3)\nP(x: 2)\nP(x: 2)\n[[0.0, 0.0], [0.0, 0.0]]\n[[0.0, 0.0], [0.0, 0.0]]\ntrue\ntrue\n"
    );
}

#[test]
fn a_type_argument_s_size_is_checked_when_the_program_runs() {
    // `pick(3, 4)` gives `zeros` an `i64` whose value the checker doesn't
    // track, so the annotation's size is checked when the program runs.
    let e = error(
        "fn pick[type T](a: T, b: T) -> T {\n    b\n}\n\nfn main() {\n    let z: tensor[f32; 3] = zeros(pick(3, 4));\n}\n",
    );
    assert!(e.starts_with("runtime error: "), "{e}");
}

#[test]
fn untyped_callers_are_checked_at_a_generic_call() {
    // Stage G3b2 (decisions 181 and 195), replacing G3a's choice: from
    // untyped code, two values of clashing types fail at the call, not in
    // the body, and a float stops at a `key` bound.
    let e = error(
        "fn same[type T](a: T, b: T) -> bool where T: eq {\n    a == b\n}\n\nfn g(a, b) -> _ {\n    same(a, b)\n}\n\nfn main() {\n    print(g(1, \"a\"));\n}\n",
    );
    assert!(
        e.starts_with(
            "runtime error: `same`'s `T` is `{integer}` from its first argument but `str` from its second\n --> t.efe:6:5"
        ),
        "{e}"
    );
    let e = error(
        "fn count[type K](x: K) -> K where K: key {\n    x\n}\n\nfn h(x) -> _ {\n    count(x)\n}\n\nfn main() {\n    print(h(1.5));\n}\n",
    );
    assert!(
        e.starts_with(
            "runtime error: `count`'s `K` is `{float}` from its first argument, which isn't `key`\n --> t.efe:6:5"
        ),
        "{e}"
    );
}

#[test]
fn a_generic_struct_s_sizes_and_type_arguments_are_checked_at_a_typed_call() {
    let batch = "struct Batch[B, type T] {\n    x: tensor[f32; B];\n    tag: T;\n}\n\nfn tag_of[type T](b: Batch[_, T]) -> T {\n    b.tag\n}\n\nfn width(b: Batch[4, str]) -> i64 {\n    len(b.x)\n}\n\nfn untyped(b) -> _ {\n    width(b)\n}\n\n";
    assert_eq!(
        run(&format!(
            "{batch}fn main() {{\n    let b = Batch(x: zeros(4), tag: \"t\");\n    print(tag_of(b), untyped(b), b.x);\n}}\n"
        )),
        "t 4 [0.0, 0.0, 0.0, 0.0]\n"
    );
    // From untyped code, a struct's type argument and its size are checked
    // where a typed function takes it.
    for wrong in [
        "Batch(x: zeros(4), tag: 1)",
        "Batch(x: zeros(3), tag: \"t\")",
    ] {
        let e = error(&format!(
            "{batch}fn main() {{\n    print(untyped({wrong}));\n}}\n"
        ));
        assert!(
            e.starts_with(
                "runtime error: argument `b` of `width` should be `Batch[4, str]`, but it is `Batch"
            ),
            "{wrong}: {e}"
        );
    }
    // The type argument fails at the `check.call`, which shows a struct's
    // sizes as `_` (they aren't carried); the size at `width`'s own entry.
    let e = error(&format!(
        "{batch}fn main() {{\n    print(untyped(Batch(x: zeros(4), tag: 1)));\n}}\n"
    ));
    assert!(e.contains("but it is `Batch[_, i64]`\n"), "{e}");
    let e = error(&format!(
        "{batch}fn main() {{\n    print(untyped(Batch(x: zeros(3), tag: \"t\")));\n}}\n"
    ));
    assert!(e.contains("but it is `Batch`\n"), "{e}");
}

#[test]
fn an_enum_s_type_arguments_are_checked_at_a_typed_call() {
    // Stage G3b2 (decisions 181 and 192), replacing G3a's choice 18 (decision
    // 178): a generic enum value carries its type arguments, so untyped code
    // passing an `Option[str]` where a typed function takes an
    // `Option[i64]` fails at the call, not at `get`'s result.
    let src = "fn get(o: Option[i64]) -> i64 {\n    match o {\n        Option.Some(v) => v,\n        Option.None => 0,\n    }\n}\n\nfn untyped(o) -> _ {\n    get(o)\n}\n\nfn main() {\n    print(untyped(Option.Some(v: \"a\")));\n}\n";
    let e = error(src);
    assert!(
        e.starts_with(
            "runtime error: argument `o` of `get` should be `Option[i64]`, but it is `Option[str]`\n --> t.efe:9:5"
        ),
        "{e}"
    );
}

#[test]
fn str_formats_an_enum_or_a_struct_as_print_does() {
    // Decision 177: G2's rule goes; typed and untyped, `str` of an enum or
    // a struct is `print`'s text.
    let src = "enum Shape {\n    Circle(r: f32),\n    Empty,\n}\n\nstruct P {\n    x: i64;\n}\n\nfn untyped(v) -> _ {\n    str(v)\n}\n\nfn main() {\n    let s = Shape.Circle(r: 2.0);\n    let o: Option[i64] = Option.None;\n    print(str(s) == f\"{s}\", str(P(x: 1)), str(o), untyped(Shape.Empty), untyped(P(x: 2)));\n}\n";
    assert_eq!(run(src), "true P(x: 1) Option.None Shape.Empty P(x: 2)\n");
}

#[test]
fn a_string_inside_a_record_prints_quoted_and_escaped() {
    // Decision 182: as a literal would be written, with the IR's escapes;
    // a string on its own, and an f-string hole of one, print raw.
    let src = "struct Q {\n    s: str;\n}\n\nfn main() {\n    let q = Q(s: \"say \\\"hi\\\" \\\\ x\\ny\");\n    print(q);\n    print(Q(s: \"Şensoy\"), Q(s: \"x, y\"));\n    print(\"x, y\", f\"{q}\" == str(q));\n}\n";
    assert_eq!(
        run(src),
        "Q(s: \"say \\\"hi\\\" \\\\ x\\ny\")\nQ(s: \"Şensoy\") Q(s: \"x, y\")\nx, y true\n"
    );
}

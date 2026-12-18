//! Stage G3a: generic functions, enums and structs (decisions 161, 166,
//! 167, 171–176). Each rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

const LIST: &str = "enum List[type T] {\n    Cons(head: T, tail: List[T]),\n    Nil,\n}\n\n";

fn with_list(body: &str) -> String {
    format!("{LIST}{body}")
}

#[test]
fn a_generic_function_takes_its_types_from_its_arguments() {
    let src = with_list(
        "fn first[type T](l: List[T]) -> Option[T] {\n    match l {\n        List.Cons(head, ..) => Option.Some(v: head),\n        List.Nil => Option.None,\n    }\n}\n\nfn main() {\n    let xs = List.Cons(head: 1.5, tail: List.Nil);\n    let a = first(xs);\n    let words = List.Cons(head: \"a\", tail: List.Nil);\n    let b = first(words);\n}",
    );
    clean(&src);
    assert_eq!(type_of(&src, "first(xs)", 0), "Option[f32]");
    assert_eq!(type_of(&src, "first(words)", 0), "Option[str]");
    // Inside, the variable is the type: `head` is a `T`.
    assert_eq!(type_of(&src, "head", 0), "T");
    assert_eq!(type_of(&src, "Option.Some(v: head)", 0), "Option[T]");
}

#[test]
fn a_generic_struct_s_fields_take_its_arguments() {
    let src = "struct Pair[type A, type B] {\n    a: A;\n    b: B;\n}\n\nfn swap[type A, type B](p: Pair[A, B]) -> Pair[B, A] {\n    Pair(a: p.b, b: p.a)\n}\n\nfn main() {\n    let p = swap(Pair(a: 1, b: \"one\"));\n    let s = p.a;\n}";
    clean(src);
    assert_eq!(
        type_of(src, "swap(Pair(a: 1, b: \"one\"))", 0),
        "Pair[str, i64]"
    );
    assert_eq!(type_of(src, "p.a", 1), "str");
}

#[test]
fn a_struct_takes_sizes_then_types() {
    let src = "struct Batch[B, type T] {\n    x: tensor[f32; B];\n    tag: T;\n}\n\nfn tag_of[type T](b: Batch[_, T]) -> T {\n    b.tag\n}\n\nfn main() {\n    let b = Batch(x: zeros(4), tag: \"t\");\n    let s = tag_of(b);\n    let w = b.x;\n}";
    clean(src);
    assert_eq!(
        type_of(src, "Batch(x: zeros(4), tag: \"t\")", 0),
        "Batch[4, str]"
    );
    assert_eq!(type_of(src, "tag_of(b)", 0), "str");
    assert_eq!(type_of(src, "b.x", 0), "tensor[f32; 4]");
    let e = one_error(
        "struct Batch[B, type T] {\n    x: tensor[f32; B];\n    tag: T;\n}\n\nfn main() {\n    let b: Batch[4, i64] = Batch(x: zeros(3), tag: 1);\n}",
    );
    assert_eq!(e.0, K::Mismatch);
}

#[test]
fn match_binds_a_field_with_the_value_s_type_arguments() {
    let src = "fn f(o: Option[str]) -> str {\n    match o {\n        Option.Some(v) => v,\n        Option.None => \"none\",\n    }\n}\n\nfn g(r: Result[i64, str]) -> i64 {\n    match r {\n        Result.Ok(v) => v,\n        Result.Err(e) => 0,\n    }\n}";
    clean(src);
    assert_eq!(type_of(src, "v", 0), "str");
    assert_eq!(type_of(src, "v", 1), "i64");
}

#[test]
fn a_typed_position_fixes_a_type_argument_nothing_else_did() {
    // Decision 171: an annotation, an argument, a field, a return value,
    // the other branch of an `if` or a `match`, and the other side of `==`.
    clean("fn main() {\n    let a: Option[i64] = Option.None;\n}");
    clean("fn f(o: Option[str]) {}\n\nfn main() {\n    f(Option.None);\n}");
    clean("struct S {\n    o: Option[i64];\n}\n\nfn main() {\n    let s = S(o: Option.None);\n}");
    clean("fn f() -> Option[i64] {\n    Option.None\n}");
    let src = "fn main() {\n    let found = true;\n    let r = if found { Option.Some(v: 3) } else { Option.None };\n}";
    clean(src);
    assert_eq!(type_of(src, "Option.None", 0), "Option[i64]");
    clean(
        "fn f(c: bool) -> i64 {\n    let r = match c {\n        true => Option.None,\n        false => Option.Some(v: 2),\n    };\n    0\n}",
    );
    let src = "fn f(x: Option[i64]) -> bool {\n    x == Option.None\n}";
    clean(src);
    assert_eq!(type_of(src, "Option.None", 0), "Option[i64]");
    // A hole later filled reads as what filled it.
    let src = "fn none[type T]() -> Option[T] {\n    Option.None\n}\n\nfn main() {\n    let x = none();\n    let y: Option[u8] = x;\n}";
    clean(src);
    assert_eq!(type_of(src, "none()", 0), "Option[u8]");
}

#[test]
fn a_type_argument_nothing_fixes_is_an_error_with_an_annotation_hint() {
    let e = one_error("fn main() {\n    let x = Option.None;\n}");
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.1, "nothing here says what `Option.None`'s `T` is");
    assert_eq!(e.2, "Option.None");
    assert_eq!(
        e.4.as_deref(),
        Some("annotate the value, as in `let x: Option[i64] = …`")
    );
    // A generic function's result: its return type in the hint.
    let e = one_error(
        "fn none[type T]() -> Option[T] {\n    Option.None\n}\n\nfn main() {\n    let x = none();\n}",
    );
    assert_eq!(e.1, "nothing here says what `none`'s `T` is");
    assert_eq!(
        e.4.as_deref(),
        Some("annotate the value, as in `let x: Option[i64] = …`")
    );
    // `Result.Ok(v: 1)` fixes `T` but not `E`.
    let e = one_error("fn main() {\n    let r = Result.Ok(v: 1);\n}");
    assert_eq!(e.1, "nothing here says what `Result.Ok`'s `E` is");
    // Two holes that meet are reported once.
    let found = errors("fn main() {\n    let r = Option.None == Option.None;\n}");
    assert_eq!(found.len(), 1, "{found:#?}");
}

#[test]
fn arithmetic_passes_no_context() {
    // Decision 171: only typed positions fix a type argument; an operator
    // gives its operand no type, so the hole is reported where it opened.
    let src = "fn get[type T](o: Option[T], d: T) -> T {\n    match o {\n        Option.Some(v) => v,\n        Option.None => d,\n    }\n}\n\nfn pick[type T](o: Option[T]) -> T {\n    get(o, pick(o))\n}\n\nfn main() {\n    let x = pick(Option.None) + 1;\n}";
    let found = errors(src);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, K::CannotInfer);
}

#[test]
fn a_value_of_unknown_type_leaves_type_arguments_unknown() {
    // Gradual in, gradual out: an untyped parameter fixes nothing and asks
    // for nothing.
    clean("fn show(x) {\n    print(x);\n}\n\nfn main() {\n    show(Option.None);\n}");
    clean("fn f(x) -> bool {\n    x == Option.None\n}");
    clean("fn f(x, c: bool) -> _ {\n    if c { x } else { Option.None }\n}");
}

#[test]
fn a_type_argument_is_a_type_not_a_value() {
    // `pick(3, 4)` is an `i64` whose value isn't known while compiling: the
    // size it gives `zeros` is checked when the program runs.
    let src = "fn pick[type T](a: T, b: T) -> T {\n    b\n}\n\nfn main() {\n    let z = zeros(pick(3, 4));\n}";
    clean(src);
    assert_eq!(type_of(src, "zeros(pick(3, 4))", 0), "tensor[f32; _]");
}

#[test]
fn equality_on_a_type_variable_needs_a_bound() {
    clean("fn same[type T](a: T, b: T) -> bool where T: eq {\n    a == b\n}");
    clean("fn same[type K](a: K, b: K) -> bool where K: key {\n    a != b\n}");
    let e = one_error("fn same[type T](a: T, b: T) -> bool {\n    a == b\n}");
    assert_eq!(e.0, K::Bound);
    assert_eq!(
        e.1,
        "`==` needs `T` to compare, which its declaration doesn't say"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("add `where T: eq` after the signature")
    );
    let e = one_error("fn same[type T](a: Option[T], b: Option[T]) -> bool {\n    a == b\n}");
    assert_eq!(
        e.1,
        "`==` on `Option[T]` needs `T` to compare, which its declaration doesn't say"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("add `where T: eq` after the signature")
    );
}

#[test]
fn comparability_is_checked_once_types_settle() {
    // `a`'s type argument is fixed after the `==`, as a tensor: decision
    // 149's error, not a pass.
    let e = one_error(
        "fn main() {\n    let a = Option.None;\n    let b = a == Option.None;\n    let c: Option[tensor[f32; 2]] = a;\n}",
    );
    assert_eq!(
        e.1,
        "`==` doesn't apply to `Option[tensor[f32; 2]]`: the field of `Option.Some` `v` is a tensor"
    );
    assert_eq!(e.2, "a");
}

#[test]
fn a_type_variable_meeting_a_bound_gets_a_where_hint() {
    let e = one_error(
        "struct Counter[type K] where K: key {\n    k: K;\n}\n\nfn f[type T](x: T) {\n    let c = Counter(k: x);\n}",
    );
    assert_eq!(e.1, "`T` can't be `Counter`'s `K`, which must be `key`");
    assert_eq!(
        e.4.as_deref(),
        Some("add `where T: key` after the signature")
    );
}

#[test]
fn only_a_wildcard_matches_a_type_variable_s_value() {
    clean("fn f[type T](x: T) -> i64 {\n    match x {\n        _ => 0,\n    }\n}");
    let e = one_error(
        "fn f[type T](x: T) -> i64 {\n    match x {\n        1 => 1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(
        e.1,
        "this pattern is an integer, but the value matched is a `T`"
    );
    let e = one_error(
        "fn f[type T](x: T) -> i64 {\n    match x {\n        Option.Some(v) => 1,\n        _ => 0,\n    }\n}",
    );
    assert_eq!(
        e.1,
        "this pattern is a `Option`, but the value matched is a `T`"
    );
}

#[test]
fn a_type_variable_s_values_are_stored_passed_returned_matched_and_formatted() {
    // Decision 167, with formatting by decision 175.
    clean(
        "fn f[type T](x: T) -> str {\n    print(x);\n    let a = str(x);\n    f\"{x} and {a}\"\n}",
    );
    for (body, message) in [
        ("x + 1", "`+` doesn't apply to a value of type variable `T`"),
        ("x < x", "`<` doesn't apply to a value of type variable `T`"),
        ("len(x)", "`len` needs a tensor, not `T`"),
        ("x[0]", "`T` can't be indexed"),
        ("-x", "`-` doesn't apply to `T`"),
    ] {
        let found = errors(&format!("fn f[type T](x: T) {{\n    let y = {body};\n}}"));
        assert_eq!(found.len(), 1, "{body}: {found:#?}");
        assert_eq!(found[0].1, message, "{body}");
    }
    // A format spec needs a number or a `str` known while compiling.
    let e = one_error("fn f[type T](x: T) -> str {\n    f\"{x:.3}\"\n}");
    assert_eq!(
        e.1,
        "a format spec applies to a number or a `str`, and a value of type variable `T` may be anything"
    );
}

#[test]
fn a_key_has_no_float_anywhere_inside() {
    let count = "fn count[type K](x: K) -> i64 where K: key {\n    1\n}\n\n";
    clean(&format!(
        "{count}fn main() {{\n    let a = count(1);\n    let b = count(\"w\");\n    let c = count(Option.Some(v: true));\n}}"
    ));
    let e = one_error(&format!("{count}fn main() {{\n    let a = count(1.5);\n}}"));
    assert_eq!(e.0, K::Bound);
    assert_eq!(
        e.1,
        "`{{float}}` can't be `count`'s `K`, which must be `key`"
            .replace("{{", "{")
            .replace("}}", "}")
    );
    // Nested: the walk follows whole types, not declarations.
    let e = one_error(&format!(
        "{count}fn main() {{\n    let a = count(Option.Some(v: Option.Some(v: 1.5)));\n}}"
    ));
    assert_eq!(
        e.1,
        "`Option[Option[{float}]]` can't be `count`'s `K`, which must be `key`"
    );
    let e = one_error(&format!(
        "{count}struct P {{\n    x: f32;\n}}\n\nfn main() {{\n    let a = count(P(x: 1.0));\n}}"
    ));
    assert_eq!(e.1, "`P` can't be `count`'s `K`, which must be `key`");
}

#[test]
fn bounds_are_checked_once_types_settle() {
    // A hole a later typed position fills is checked as what filled it.
    let e = one_error(
        "fn wrap[type K](x: K) -> K where K: key {\n    x\n}\n\nfn main() {\n    let x = Option.None;\n    let y = wrap(x);\n    let f: Option[f32] = x;\n}",
    );
    assert_eq!(
        e.1,
        "`Option[f32]` can't be `wrap`'s `K`, which must be `key`"
    );
    assert_eq!(e.2, "wrap(x)");
}

#[test]
fn a_declaration_s_bound_is_checked_at_each_use_and_implied_inside() {
    let counter = "struct Counter[type K] where K: key {\n    k: K;\n}\n\n";
    // The annotation names `f32`, and the value built holds one: each is
    // reported where it is written.
    let found = errors(&format!(
        "{counter}fn main() {{\n    let c: Counter[f32] = Counter(k: 1.0);\n}}"
    ));
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[0].1,
        "`f32` can't be `Counter`'s `K`, which must be `key`"
    );
    assert_eq!(found[0].2, "Counter[f32]");
    assert_eq!(found[1].2, "Counter(k: 1.0)");
    // Built without an annotation, the bound applies to what the field holds.
    let found = errors(&format!(
        "{counter}fn main() {{\n    let c = Counter(k: 1.0);\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    // A function taking a `Counter[K]` gets `K: key` without writing it
    // (decision 173), so it may compare `K`s.
    clean(&format!(
        "{counter}fn has[type K](c: Counter[K], k: K) -> bool {{\n    c.k == k\n}}"
    ));
}

#[test]
fn recursion_keeps_its_type_variables() {
    // Decision 176, in types: a type on a cycle back to a generic
    // declaration takes bare type variables or closed types.
    let e = one_error("enum Nest[type T] {\n    More(n: Nest[Option[T]]),\n    End,\n}");
    assert_eq!(e.0, K::Bound);
    assert_eq!(
        e.1,
        "`Nest` contains `Nest[Option[T]]`, which wraps a type variable on the way back to `Nest`, so it never ends"
    );
    assert_eq!(
        e.4.as_deref(),
        Some("a recursive type passes its type variables as they are, as in `Nest[T]`")
    );
    clean(
        "enum Tree[type T] {\n    Leaf(v: T),\n    Node(l: Tree[T], r: Tree[T]),\n    Ints(i: Tree[i64]),\n}",
    );
    // And in calls: a call that can reach its caller again.
    let e = one_error(
        "fn f[type T](x: T, n: i64) {\n    if n > 0 {\n        f(Option.Some(v: x), n - 1);\n    }\n}",
    );
    assert_eq!(
        e.1,
        "`f` calls itself with `Option[T]` for `f`'s `T`, which wraps a type variable, so the types it runs at never end"
    );
    let e = one_error(
        "fn f[type T](x: T, n: i64) {\n    if n > 0 {\n        g(Option.Some(v: x), n - 1);\n    }\n}\n\nfn g[type U](y: U, n: i64) {\n    f(y, n);\n}",
    );
    assert_eq!(
        e.1,
        "this call can reach `f` again with `Option[T]` for `g`'s `U`, which wraps a type variable, so the types it runs at never end"
    );
    clean(
        "fn f[type T](x: T, n: i64) {\n    if n > 0 {\n        f(x, n - 1);\n        f(1, n - 1);\n    }\n}",
    );
    clean(
        "fn wrap[type T](x: T) -> Option[T] {\n    Option.Some(v: x)\n}\n\nfn twice[type T](x: T) -> Option[Option[T]] {\n    wrap(wrap(x))\n}",
    );
}

#[test]
fn a_struct_holding_itself_through_a_type_argument_is_an_error() {
    let e = one_error("struct Box[type T] {\n    v: T;\n}\n\nstruct S {\n    b: Box[S];\n}");
    assert_eq!(e.0, K::StructCycle);
    assert_eq!(
        e.1,
        "struct `S` contains itself, so no value of it can be built: `S.b`"
    );
    // An enum in between ends the chain.
    clean("struct Box[type T] {\n    v: T;\n}\n\nstruct S {\n    b: Box[Option[S]];\n}");
}

#[test]
fn a_program_s_own_option_hides_the_prelude_s() {
    let src = "enum Option {\n    Some(v: i64),\n    None,\n}\n\nfn main() {\n    let x = Option.None;\n}";
    clean(src);
    assert_eq!(type_of(src, "Option.None", 0), "Option");
}

#[test]
fn a_hole_never_contains_itself() {
    let found =
        errors("fn main() {\n    let x = Option.None;\n    let y = x == Option.Some(v: x);\n}");
    assert!(!found.is_empty());
}

#[test]
fn a_constant_names_its_type_arguments() {
    // Decision 180: settled where it is declared, so no use and no order of
    // functions decides it.
    clean("let N: Option[i64] = Option.None;\n\nfn main() {\n    print(N);\n}");
    let uses = [
        "fn a() {\n    let x: Option[i64] = N;\n}",
        "fn b() {\n    let y: Option[str] = N;\n}",
    ];
    for (first, second) in [(uses[0], uses[1]), (uses[1], uses[0])] {
        let e = one_error(&format!("let N = Option.None;\n\n{first}\n\n{second}"));
        assert_eq!(e.0, K::CannotInfer);
        assert_eq!(
            e.1,
            "nothing in `N`'s declaration says what `Option.None`'s `T` is"
        );
        assert_eq!(e.2, "N");
        assert_eq!(
            e.4.as_deref(),
            Some(
                "a top-level constant names its type arguments: annotate it, as in `let N: Option[i64] = …`"
            )
        );
    }
}

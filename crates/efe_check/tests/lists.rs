//! Stage G3b: lists (decisions 160, 162, 165, 168, 183, 184, 188). Each
//! rule's types, and each of its errors.

mod common;

use common::{clean, errors, one_error, type_of};
use efe_check::CheckErrorKind as K;

#[test]
fn text_and_records_make_a_list_numbers_a_tensor() {
    let src = "enum E {\n    A,\n}\n\nfn main() {\n    let a = [\"a\", \"b\"];\n    let b = [E.A];\n    let c = [a, a];\n    let t = [1.0, 2.0];\n}";
    clean(src);
    assert_eq!(type_of(src, "[\"a\", \"b\"]", 0), "list[str]");
    assert_eq!(type_of(src, "[E.A]", 0), "list[E]");
    assert_eq!(type_of(src, "[a, a]", 0), "list[list[str]]");
    assert_eq!(type_of(src, "[1.0, 2.0]", 0), "tensor[f32; 2]");
}

#[test]
fn a_typed_position_makes_a_number_literal_a_list() {
    // Decision 160: an annotation, an argument (by place or by label), a
    // field, a return value, a body's value and a `for` header, looking
    // through parentheses, blocks, `if` and `match`.
    let src = "struct S {\n    xs: list[f32];\n}\n\nfn total(xs: list[i64]) -> i64 {\n    0\n}\n\nfn make(c: bool) -> list[i64] {\n    if c {\n        [1]\n    } else {\n        ([2, 3])\n    }\n}\n\nfn main() {\n    let a: list[i64] = [1, 2];\n    let n = total([4]);\n    let m = total(xs: [5]);\n    let s = S(xs: [1]);\n    let nested: list[list[i64]] = [[1], [2, 3]];\n    for x in [10, 20] {\n        print(x);\n    }\n}";
    clean(src);
    assert_eq!(type_of(src, "[1, 2]", 0), "list[i64]");
    assert_eq!(type_of(src, "[4]", 0), "list[i64]");
    assert_eq!(type_of(src, "[5]", 0), "list[i64]");
    assert_eq!(type_of(src, "[1]", 1), "list[f32]");
    assert_eq!(type_of(src, "[2, 3]", 0), "list[i64]");
    assert_eq!(type_of(src, "[[1], [2, 3]]", 0), "list[list[i64]]");
    assert_eq!(type_of(src, "[10, 20]", 0), "list[i64]");
    assert_eq!(type_of(src, "x", 0), "i64");
}

#[test]
fn an_operator_gives_no_context() {
    // `==` is an operator: the literal stays a tensor, with the hint to
    // name it as a list.
    let e = one_error("fn f(a: list[i64]) -> bool {\n    a == [1, 2]\n}");
    assert_eq!(e.0, K::WrongOperand);
    assert_eq!(
        e.1,
        "`==` compares two values of one type, not `list[i64]` and `tensor[{integer}; 2]`"
    );
    assert_eq!(
        e.4.as_deref(),
        Some(
            "a `[…]` of numbers is a tensor unless a typed position asks for a list: write `let xs: list[i64] = […];`"
        )
    );
    let e = one_error("fn f(a: list[i64]) {\n    let t = [1, 2];\n    let b: list[i64] = t;\n}");
    assert_eq!(e.0, K::Mismatch);
    assert!(e.4.is_some_and(|h| h.contains("write `let xs: list[i64] = […];`")));
}

#[test]
fn an_empty_list_takes_its_element_type_from_context() {
    let src = "fn f(c: bool, xs: list[str]) -> list[str] {\n    let a: list[i64] = [];\n    let b = if c { xs } else { [] };\n    let mut d = [];\n    d = push(d, 1.5);\n    b\n}";
    clean(src);
    assert_eq!(type_of(src, "[]", 1), "list[str]");
    assert_eq!(type_of(src, "[]", 2), "list[f32]");
    let e = one_error("fn f() {\n    let a = [];\n}");
    assert_eq!(e.0, K::CannotInfer);
    assert_eq!(e.1, "nothing here says what the element type of `[]` is");
    assert_eq!(
        e.4.as_deref(),
        Some("annotate the value, as in `let x: list[i64] = …`")
    );
}

#[test]
fn a_list_s_items_have_one_type() {
    let e = one_error("fn f() {\n    let a = [\"a\", 1];\n}");
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "the items of a list must have one type: `str` and `{integer}`"
    );
    assert_eq!(e.2, "1");
}

#[test]
fn the_list_functions_are_typed_by_their_signatures() {
    let src = "fn f(xs: list[i64], s: str) -> i64 {\n    let a = push(xs, 1);\n    let b = pop(a);\n    let c = insert(b, 0, 7);\n    let d = remove(c, 0);\n    let e = concat(d, xs);\n    let w = chars(s);\n    let r = reverse(w);\n    let i = index_of(w, \"a\");\n    let k = contains(e, 2);\n    let n = len(e);\n    last(e)\n}";
    clean(src);
    assert_eq!(type_of(src, "push(xs, 1)", 0), "list[i64]");
    assert_eq!(type_of(src, "chars(s)", 0), "list[str]");
    assert_eq!(type_of(src, "reverse(w)", 0), "list[str]");
    assert_eq!(type_of(src, "index_of(w, \"a\")", 0), "Option[i64]");
    assert_eq!(type_of(src, "contains(e, 2)", 0), "bool");
    assert_eq!(type_of(src, "len(e)", 0), "i64");
    let e = one_error("fn f(xs: list[i64]) {\n    let a = push(xs, \"a\");\n}");
    assert_eq!(
        e.1,
        "mismatched types: argument `x` of `push` should be `i64`, but this is `str`"
    );
}

#[test]
fn indexing_gives_an_item_and_a_range_a_list() {
    let src = "fn f(xs: list[str]) {\n    let a = xs[0];\n    let b = xs[1..];\n    let mut ys = xs;\n    ys[0] = \"z\";\n}";
    clean(src);
    assert_eq!(type_of(src, "xs[0]", 0), "str");
    assert_eq!(type_of(src, "xs[1..]", 0), "list[str]");
    let e = one_error("fn f(xs: list[str]) {\n    let a = xs[0, 1];\n}");
    assert_eq!(e.1, "a list takes one index or one range, not 2");
}

#[test]
fn dropping_a_change_is_an_error() {
    // Decision 162: the result is the changed list.
    for (call, fix) in [
        ("push(xs, 2)", "xs = push(xs, 2)"),
        ("pop(xs)", "xs = pop(xs)"),
        ("insert(xs, 0, 2)", "xs = insert(xs, 0, 2)"),
        ("remove(xs, 0)", "xs = remove(xs, 0)"),
    ] {
        let e = one_error(&format!("fn f(xs: list[i64]) {{\n    {call};\n}}"));
        assert_eq!(e.0, K::DroppedChange, "{call}");
        assert_eq!(e.4.as_deref(), Some(format!("keep it: `{fix}`").as_str()));
    }
    // A file's own `push` may return anything.
    clean(
        "fn push(xs: list[i64], x: i64) -> i64 {\n    x\n}\n\nfn f(xs: list[i64]) {\n    push(xs, 2);\n}",
    );
}

#[test]
fn lists_join_only_with_concat_and_compare_by_items() {
    let e = one_error("fn f(a: list[i64], b: list[i64]) -> list[i64] {\n    a + b\n}");
    assert_eq!(e.1, "`+` doesn't join lists: it is arithmetic");
    assert_eq!(e.4.as_deref(), Some("join them with `concat(a, b)`"));
    clean("fn f(a: list[str], b: list[str]) -> bool {\n    a == b && a != b\n}");
    let e = one_error("fn f(a: list[tensor[f32; 2]]) -> bool {\n    a == a\n}");
    assert_eq!(
        e.1,
        "`==` doesn't apply to `list[tensor[f32; 2]]`: its elements are tensors"
    );
    let e = one_error(
        "struct Q {\n    ts: list[tensor[f32; 2]];\n}\n\nfn f(q: Q) -> bool {\n    q == q\n}",
    );
    assert_eq!(
        e.1,
        "`==` doesn't apply to `Q`: its field `ts` holds tensors"
    );
}

#[test]
fn a_list_of_keys_is_a_key() {
    let count = "fn count[type K](x: K) -> i64 where K: key {\n    1\n}\n\n";
    clean(&format!(
        "{count}fn f(xs: list[str]) -> i64 {{\n    count(xs)\n}}"
    ));
    let e = one_error(&format!(
        "{count}fn f(xs: list[f32]) -> i64 {{\n    count(xs)\n}}"
    ));
    assert_eq!(
        e.1,
        "`list[f32]` can't be `count`'s `K`, which must be `key`"
    );
}

#[test]
fn a_struct_holding_a_list_of_itself_is_not_a_cycle() {
    // A list may be empty, so the first value can be built.
    clean("struct S {\n    kids: list[S];\n}\n\nfn main() {\n    let s = S(kids: []);\n}");
}

#[test]
fn recursion_through_a_list_keeps_its_type_variables() {
    let e = one_error("enum Nest[type T] {\n    More(n: list[Nest[Option[T]]]),\n    End,\n}");
    assert_eq!(e.0, K::Bound);
    assert_eq!(
        e.1,
        "`Nest` contains `Nest[Option[T]]`, which wraps a type variable on the way back to `Nest`, so it never ends"
    );
}

#[test]
fn a_list_formats_as_print_shows_it() {
    clean("fn f(xs: list[str]) -> str {\n    str(xs) + f\"{xs}\"\n}");
}

#[test]
fn a_program_s_own_option_meets_the_prelude_s_as_std_option() {
    // Decision 189: `index_of` returns the prelude's `Option`, named
    // `std.Option` where the program has its own.
    let e = one_error(
        "enum Option {\n    Some(v: i64),\n    None,\n}\n\nfn f(xs: list[str]) -> Option {\n    index_of(xs, \"a\")\n}",
    );
    assert_eq!(e.0, K::Mismatch);
    assert_eq!(
        e.1,
        "mismatched types: the result of `f` should be `Option`, but this is `std.Option[i64]`"
    );
    // A file's own `index_of` hides the prelude's.
    let found = errors(
        "fn index_of(xs: list[str], x: str) -> i64 {\n    0\n}\n\nfn f(xs: list[str]) -> i64 {\n    index_of(xs, \"a\")\n}",
    );
    assert!(found.is_empty(), "{found:#?}");
}

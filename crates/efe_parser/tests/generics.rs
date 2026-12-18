//! Stage G3a: type parameters on functions, enums and structs, type
//! arguments in types, and `where` bounds on declarations (decisions 161,
//! 167, 172 and 173), and their errors.

mod common;

use common::{diags, sexpr};

#[test]
fn a_function_declares_its_type_parameters_after_its_name() {
    assert_eq!(
        sexpr("fn first[type T](xs: List[T]) -> Option[T] where T: eq { x }"),
        "(file\n  (fn first [type T] ((xs: (List T))) -> (Option T) (where (T eq)) (block x)))"
    );
    // A trailing `,` is allowed, as in every list.
    assert!(diags("fn f[type T, type U,](x: T, y: U) {}").is_empty());
}

#[test]
fn structs_and_enums_declare_sizes_then_types_and_bounds() {
    assert_eq!(
        sexpr(
            "struct Batch[B, type T] where T: key {\n    x: tensor[f32; B];\n    t: Option[Option[T]];\n}"
        ),
        "(file\n  (struct Batch [B type T] (where (T key))\n    (x: (tensor f32 B))\n    (t: (Option (Option T)))))"
    );
    assert_eq!(
        sexpr("enum Result[type T, type E] {\n    Ok(v: T),\n    Err(e: E),\n}"),
        "(file\n  (enum Result [type T type E]\n    (Ok (v: T))\n    (Err (e: E))))"
    );
}

#[test]
fn type_arguments_are_sizes_or_types() {
    // A tensor type and an applied type are types; anything else is read as
    // a size, which the resolver may find names a type.
    assert_eq!(
        sexpr("fn g(x: Batch[4, Pair[i64, str]], y: Map[tensor[f32; 3], i64]) {}"),
        "(file\n  (fn g ((x: (Batch 4 (Pair i64 str))) (y: (Map (tensor f32 3) i64))) (block)))"
    );
}

#[test]
fn type_is_an_ordinary_name_elsewhere() {
    assert_eq!(
        sexpr("fn t() { let type = 1; let x = type; }"),
        "(file\n  (fn t ()\n    (block\n      (let type 1)\n      (let x type))))"
    );
}

#[test]
fn a_declaration_s_parameter_list_is_checked() {
    let one = |src: &str| {
        let found = diags(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        found.into_iter().next().unwrap_or_default()
    };
    let e = one("fn f[N](x: i64) {}");
    assert_eq!(e.0, "expected `type` and a name, found an identifier");
    assert_eq!(e.1, "N");
    assert_eq!(
        e.2.as_deref(),
        Some(
            "a function's sizes are declared where its signature first uses them; `[…]` declares its type parameters, as in `fn first[type T](xs: list[T]) -> T`"
        )
    );
    let e = one("struct S[type T, N] { x: i64; }");
    assert_eq!(
        e.2.as_deref(),
        Some("a struct's sizes come before its type parameters, as in `struct Batch[B, type E]`")
    );
    let e = one("enum E[N] { A }");
    assert_eq!(
        e.2.as_deref(),
        Some("an enum's parameters are types, as in `enum Option[type T]`")
    );
    let e = one("fn f[type](x: i64) {}");
    assert_eq!(e.1, "type");
    assert_eq!(
        e.2.as_deref(),
        Some("write the type parameter's name after `type`, as in `[type T]`")
    );
    let e = one("struct S[type T] where { x: T; }");
    assert_eq!(
        e.0,
        "expected a variable, as in `where E: float` or `where K: key`, found `{`"
    );
}

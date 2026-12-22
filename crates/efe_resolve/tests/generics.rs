//! Stage G3a: type variables (decision 161), type arguments in types, the
//! prelude's `Option` and `Result` (decision 166), bounds on declarations
//! (decisions 167 and 173), and calls that name type arguments (decision
//! 172). Each rule's targets, and each of its errors.

mod common;

use common::{clean, errors, target};
use efe_resolve::{DefKind, ResolveErrorKind as K, Role};

/// The one error of `src`: kind, message, the source under its span, hint.
fn one(src: &str) -> (K, String, String, Option<String>) {
    let mut found = errors(src);
    assert_eq!(found.len(), 1, "{src}: {found:#?}");
    found.remove(0)
}

#[test]
fn a_type_variable_is_declared_once_and_used_as_a_type() {
    let src = "fn first[type T](xs: Option[T], d: T) -> T { d }";
    clean(src);
    // The declaration names it; each use in a type refers to it.
    let (kind, at, role) = target(src, "T", 1);
    assert!(matches!(kind, DefKind::TypeVar { .. }), "{kind:?}");
    assert_eq!(at, Some(src.find("T]").unwrap_or(0)));
    assert_eq!(role, Role::Type);
    let (kind, _, _) = target(src, "T", 3);
    assert!(matches!(kind, DefKind::TypeVar { .. }), "{kind:?}");
    // On enums and structs too, with sizes before types.
    clean("struct Batch[B, type T] { x: tensor[f32; B]; t: T; }\nfn f(b: Batch[4, i64]) {}");
    clean("enum Tree[type T] { Leaf(v: T), Node(l: Tree[T], r: Tree[T]) }");
}

#[test]
fn an_undeclared_type_stays_an_error() {
    // A misspelled type never becomes a generic (decision 161).
    let e = one("struct Shape { x: i64; }\nfn f(x: Shap) {}");
    assert_eq!(e.0, K::UndefinedType);
    assert_eq!(e.1, "type `Shap` is not defined");
    // A short capitalized name inside a function hints how to declare it.
    let found = errors("fn f(x: T) -> T { x }");
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[0].3.as_deref(),
        Some("to make the function generic, declare it: `[type T]` after the function's name")
    );
}

#[test]
fn a_type_variable_is_not_a_size_and_a_size_not_a_type() {
    let e = one("fn f[type T](x: tensor[f32; T]) {}");
    assert_eq!(e.0, K::WrongKind);
    assert_eq!(e.1, "`T` is a type variable, not a dimension");
    let found = errors("struct B[N, type T] { x: tensor[f32; N]; t: T; }\nfn f(x: B[i64, 3]) {}");
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].1, "a size goes here, not a type");
    assert_eq!(found[0].2, "i64");
    assert_eq!(found[1].1, "a type goes here, not a size");
    assert_eq!(found[1].2, "3");
}

#[test]
fn type_arguments_are_counted() {
    let e = one("fn f(x: Option[i64, i64]) {}");
    assert_eq!(e.0, K::DimArity);
    assert_eq!(e.1, "`Option` takes 1 type argument, but 2 were given");
    let e = one("struct B[N, type T] { x: tensor[f32; N]; t: T; }\nfn f(x: B[3]) {}");
    assert_eq!(
        e.1,
        "`B` takes 2 arguments (1 size, then 1 type), but 1 was given"
    );
    // A type named alone has unknown arguments.
    clean("fn f(x: Option) {}");
    let e = one("fn f[type T](x: T[i64]) {}");
    assert_eq!(e.1, "`T` takes no arguments");
    assert_eq!(e.3.as_deref(), Some("write `T` alone"));
}

#[test]
fn type_parameters_are_unique_and_never_an_item_s_name() {
    let e = one("fn f[type T, type T](x: T) {}");
    assert_eq!(e.0, K::Duplicate);
    let e = one("struct P { x: i64; }\nfn f[type P](x: P) {}");
    assert_eq!(e.1, "`P` is already a struct");
    assert_eq!(
        e.3.as_deref(),
        Some("give the type parameter another name, such as `T`")
    );
}

/// Decision 256: a type parameter can't take a word the IR writes bare in a
/// type, on any declaration, and is reported once however often it is used.
#[test]
fn type_parameters_are_not_words_of_the_ir_s_types() {
    let words = efe_resolve::prelude::IR_TYPE_WORDS;
    assert_eq!(words, ["range", "never", "unknown", "own"]);
    for word in words.iter().chain(&["str", "list", "f32"]) {
        for src in [
            format!("fn g[type {word}](x: {word}, u) -> {word} {{ x }}"),
            format!("struct S[type {word}] {{ x: {word}; }}"),
            format!("struct S[N, type {word}] {{ a: tensor[f32; N]; x: {word}; }}"),
            format!("enum E[type {word}] {{ Some(v: {word}), None }}"),
            format!("layer L {{ fn m[type {word}](self, x: {word}) -> {word} {{ x }} }}"),
        ] {
            let e = one(&src);
            assert_eq!(e.0, K::Duplicate, "{src}");
            assert_eq!(e.1, format!("`{word}` is already a built-in type"), "{src}");
            assert_eq!(e.2, *word, "{src}");
            assert_eq!(
                e.3.as_deref(),
                Some("give the type parameter another name, such as `T`"),
                "{src}"
            );
        }
    }
}

/// A size variable may have such a name: where it stands says it is a size.
#[test]
fn size_variables_may_be_words_of_the_ir_s_types() {
    for word in efe_resolve::prelude::IR_TYPE_WORDS {
        clean(&format!(
            "struct Q[{word}] {{ a: tensor[f32; {word}]; }}\n\
             fn f(q: Q[{word}], x: tensor[f32; {word}, ..]) -> tensor[f32; {word}] {{ q.a }}"
        ));
    }
}

#[test]
fn bounds_fit_their_variables() {
    clean("fn f[type T](a: T, b: T) -> bool where T: eq { a == b }");
    clean("struct S[type K] where K: key { k: K; }");
    let e = one("fn f[type T](x: T) -> T where T: float { x }");
    assert_eq!(e.0, K::BadBound);
    assert_eq!(
        e.1,
        "`T` is a type variable, which takes `eq` or `key`, not `float`"
    );
    let e = one("fn f(x: tensor[E; 3]) -> tensor[E; 3] where E: key { x }");
    assert_eq!(
        e.1,
        "`E` is a dtype variable, which takes `float`, `int` or `number`, not `key`"
    );
    let e = one("struct S[type T] where U: eq { x: T; }");
    assert_eq!(e.1, "`U` is not a type or element-type variable of `S`");
    assert_eq!(
        e.3.as_deref(),
        Some("a type parameter is declared in `S`'s `[…]`, as in `[type U]`")
    );
}

#[test]
fn a_call_doesn_t_name_type_arguments() {
    // Decision 172: inferred only, with a hint instead of an indexing error.
    let e = one("fn id[type T](x: T) -> T { x }\nfn main() { let y = id[i64](1); }");
    assert_eq!(e.0, K::TypeArgsInCall);
    assert_eq!(
        e.1,
        "a call doesn't name `id`'s type arguments; they are inferred"
    );
    assert_eq!(e.2, "[i64]");
    assert_eq!(
        e.3.as_deref(),
        Some(
            "drop the brackets, and annotate the value if its type isn't clear, as in `let x: i64 = id(…);`"
        )
    );
}

#[test]
fn the_prelude_s_option_and_result_resolve_and_a_program_s_own_hide_them() {
    let src = "fn main() {\n    let x = Option.Some(v: 1);\n    let y: Result[i64, str] = Result.Err(e: \"no\");\n}";
    clean(src);
    let (kind, at, _) = target(src, "Option", 0);
    assert_eq!(kind, DefKind::Enum);
    // Declared by the standard library, not in the file.
    assert_eq!(at, None);
    let (kind, at, _) = target(src, "Some", 0);
    assert!(matches!(kind, DefKind::Variant { .. }), "{kind:?}");
    assert_eq!(at, None);
    // A program's own `Option` hides the prelude's (decision 166).
    let own =
        "enum Option { Some(v: i64), None }\n\nfn main() {\n    let x = Option.Some(v: 1);\n}";
    clean(own);
    let (_, at, _) = target(own, "Option", 1);
    assert_eq!(at, Some(5));
    // Any item of the name hides it, a struct or a function too.
    let own = "struct Option {\n    x: i64;\n}\n\nfn Result() -> i64 {\n    1\n}\n\nfn main() {\n    let o = Option(x: 1);\n    let r = Result();\n}";
    clean(own);
    let (kind, _, _) = target(own, "Option", 1);
    assert_eq!(kind, DefKind::Struct);
    let (kind, _, _) = target(own, "Result", 1);
    assert_eq!(kind, DefKind::Fn);
    let e = one("fn main() { let x = Option.Thing; }");
    assert_eq!(e.0, K::UnknownVariant);
    assert_eq!(e.1, "`Option` has no variant `Thing`");
}

#[test]
fn list_is_a_built_in_type_of_one_argument() {
    // Stage G3b (decision 160).
    clean("fn f(xs: list[i64], ys: list[list[str]]) -> list[i64] { xs }");
    let e = one("fn f(x: list[i64, i64]) {}");
    assert_eq!(e.0, K::DimArity);
    assert_eq!(e.1, "`list` takes 1 type argument, but 2 were given");
    assert_eq!(
        e.3.as_deref(),
        Some("write the element type, as in `list[i64]`")
    );
    // Still an ordinary name for a local, as `str` is.
    clean("fn f() { let list = 3; let n = list; }");
}

#[test]
fn map_is_a_built_in_type_of_two_arguments() {
    // Stage G3c (decision 200).
    clean("fn f(m: map[str, i64], n: map[i64, list[str]]) -> map[str, i64] { m }");
    let e = one("fn f(m: map[str]) {}");
    assert_eq!(e.0, K::DimArity);
    assert_eq!(e.1, "`map` takes 2 type arguments, but 1 was given");
    assert_eq!(
        e.3.as_deref(),
        Some("write the key and value types, as in `map[str, i64]`")
    );
    clean("fn f() { let map = 3; let n = map; }");
}

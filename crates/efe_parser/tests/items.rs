//! Items: functions, layers, structs, constants, contextual keywords and doc
//! comments.

mod common;

use common::{diags, parse_error_kinds, parsed, sexpr};
use efe_parser::{BoundKind, ItemKind, MemberKind, ParseErrorKind as K, to_sexpr};

#[test]
fn declarations_without_a_body() {
    // The parser accepts them anywhere; name resolution decides where they
    // are allowed (the standard library).
    assert_eq!(
        sexpr("fn relu(x: tensor[E; ..S]) -> tensor[E; ..S];"),
        "(file\n  (fn relu ((x: (tensor E ..S))) -> (tensor E ..S)))"
    );
    assert_eq!(sexpr("fn tick();"), "(file\n  (fn tick ()))");
    assert_eq!(
        sexpr("layer L {\n    fn f(self) -> f32;\n}"),
        "(file\n  (layer L\n    (fn f (self) -> f32)))"
    );
    let out = parsed("fn a(x) -> f32;\nfn b() {}");
    let ItemKind::Fn(a) = &out.file.items[0].kind else {
        panic!("not a fn");
    };
    assert!(a.body.is_none());
    // A missing body with no `;` is still the familiar error.
    let found = diags("fn f(x) -> f32\nfn g() {}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].2.as_deref(),
        Some("a function body is a block: `{ ... }`")
    );
}

#[test]
fn where_clauses() {
    assert_eq!(
        sexpr("fn exp(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float;"),
        "(file\n  (fn exp ((x: (tensor E ..S))) -> (tensor E ..S) (where (E float))))"
    );
    // Several bounds, a trailing comma, no return type, and a layer method.
    assert_eq!(
        sexpr("fn f(x: tensor[E; N], i: tensor[I; N]) -> E where E: float, I: int, { x }"),
        "(file\n  (fn f ((x: (tensor E N)) (i: (tensor I N))) -> E (where (E float) (I int)) (block x)))"
    );
    assert_eq!(
        sexpr("fn g(x) where E: number {}"),
        "(file\n  (fn g (x) (where (E number)) (block)))"
    );
    assert_eq!(
        sexpr("layer L {\n    fn h(self, x: tensor[E; N]) -> tensor[E; N] where E: float { x }\n}"),
        "(file\n  (layer L\n    (fn h (self (x: (tensor E N))) -> (tensor E N) (where (E float)) (block x))))"
    );
    let out = parsed("fn f(x: tensor[E; N]) -> tensor[E; N] where E: float { x }");
    let ItemKind::Fn(f) = &out.file.items[0].kind else {
        panic!("not a fn");
    };
    assert_eq!(f.bounds.len(), 1);
    assert_eq!(f.bounds[0].var.name, "E");
    assert_eq!(f.bounds[0].kind, BoundKind::Float);
    // `where` and the bound names are ordinary names elsewhere.
    assert_eq!(
        sexpr("fn t() { let where = 1; let float = where; }"),
        "(file\n  (fn t ()\n    (block\n      (let where 1)\n      (let float where))))"
    );
}

#[test]
fn where_clause_errors_keep_the_function() {
    let found = diags("fn f(x) where E: real {}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unknown bound");
    assert_eq!(
        found[0].2.as_deref(),
        Some(
            "the bounds are `float`, `int` and `number` on an element type, and `eq` and `key` on a type"
        )
    );
    assert_eq!(
        parse_error_kinds("fn f(x) where E: real {}\nfn g() {}"),
        [K::UnknownBound]
    );
    // A missing `:` or variable: one error, and the function and the next
    // item still parse.
    for src in [
        "fn f(x) where E float { x }\nfn g() {}",
        "fn f(x) where : float { x }\nfn g() {}",
    ] {
        assert_eq!(diags(src).len(), 1, "{src}");
        assert_eq!(
            to_sexpr(&parsed(src).file),
            "(file\n  (fn f (x) (block x))\n  (fn g () (block)))",
            "{src}"
        );
    }
}
#[test]
fn layer_member_initializers() {
    assert_eq!(
        sexpr(
            "layer L {\n    param W: tensor[f32; D, D] = normal(D, D, std: 0.02);\n    buffer m: tensor[bool; D];\n}"
        ),
        "(file\n  (layer L\n    (param W: (tensor f32 D D) = (call normal D D (std: 0.02)))\n    (buffer m: (tensor bool D))))"
    );
    // A missing value is one error; a missing `;` points at the line's end;
    // every member still parses.
    let src = "layer M {\n    param W: tensor[f32; D] = ;\n    param b: tensor[f32; D] = zeros(D)\n    buffer k: tensor[f32; D];\n}";
    assert_eq!(diags(src).len(), 2, "{:?}", diags(src));
    assert_eq!(
        to_sexpr(&parsed(src).file),
        "(file\n  (layer M\n    (param W: (tensor f32 D) = (error))\n    (param b: (tensor f32 D) = (call zeros D))\n    (buffer k: (tensor f32 D))))"
    );
}
#[test]
fn structs_with_dimensions() {
    assert_eq!(
        sexpr("struct Batch[B, T] {\n    x: tensor[f16; B, T];\n    y: tensor[i32; B];\n}"),
        "(file\n  (struct Batch [B T]\n    (x: (tensor f16 B T))\n    (y: (tensor i32 B))))"
    );
    assert_eq!(sexpr("struct S[N,] { }"), "(file\n  (struct S [N]))");
    // No dims, as before.
    assert_eq!(sexpr("struct S { }"), "(file\n  (struct S))");
    // `_` or a number is not a dimension name; the struct's fields survive.
    for bad in ["struct S[_] { x: f32; }", "struct S[4] { x: f32; }"] {
        let found = diags(bad);
        assert_eq!(found.len(), 1, "{bad}: {found:?}");
        assert!(
            found[0].0.starts_with("expected a dimension name"),
            "{found:?}"
        );
    }
    let out = parsed("struct S[B { x: f32; }\nfn g() {}");
    assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
    assert_eq!(out.file.items.len(), 2);
}

#[test]
fn functions() {
    assert_eq!(sexpr("fn f() {}"), "(file\n  (fn f () (block)))");
    assert_eq!(
        sexpr("fn add(a: f32, b) -> f32 { a + b }"),
        "(file\n  (fn add ((a: f32) b) -> f32 (block (+ a b))))"
    );
    assert_eq!(sexpr("fn f(x,) {}"), "(file\n  (fn f (x) (block)))");
}

#[test]
fn a_layer_with_param_buffer_and_forward() {
    let src = "layer Linear {
    param W: tensor[f32; D_in, D_out];
    param b: tensor[f32; D_out];
    buffer frozen: bool;
    fn forward(self, x: tensor[f32; B, D_in]) -> tensor[f32; B, D_out] {
        x @ self.W + self.b
    }
}";
    assert_eq!(
        sexpr(src),
        "(file
  (layer Linear
    (param W: (tensor f32 D_in D_out))
    (param b: (tensor f32 D_out))
    (buffer frozen: bool)
    (fn forward (self (x: (tensor f32 B D_in))) -> (tensor f32 B D_out) (block (+ (@ x (. self W)) (. self b))))))"
    );
    let out = parsed(src);
    let ItemKind::Layer(layer) = &out.file.items[0].kind else {
        panic!("not a layer");
    };
    assert!(matches!(layer.members[0].kind, MemberKind::Param { .. }));
    assert!(matches!(layer.members[2].kind, MemberKind::Buffer { .. }));
    assert!(matches!(layer.members[3].kind, MemberKind::Fn(_)));
}

#[test]
fn a_struct() {
    assert_eq!(
        sexpr("struct Config { d: i64; heads: i64; }"),
        "(file\n  (struct Config\n    (d: i64)\n    (heads: i64)))"
    );
    assert_eq!(sexpr("struct Empty {}"), "(file\n  (struct Empty))");
}

#[test]
fn struct_fields_end_with_semicolons() {
    let found = diags("struct C {\n    d: i64,\n    h: i64;\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `;`, found `,`");
    // Recovery stops at the next field, which still parses.
    let out = parsed("struct C {\n    d: i64,\n    h: i64;\n}\n");
    assert_eq!(
        to_sexpr(&out.file),
        "(file\n  (struct C\n    (d: i64)\n    (h: i64)))"
    );
}

#[test]
fn top_level_constants() {
    assert_eq!(sexpr("let D = 512;"), "(file\n  (const D 512))");
    assert_eq!(sexpr("let D: i64 = 512;"), "(file\n  (const (D: i64) 512))");
    assert_eq!(
        sexpr("let CFG = Config(d: D, heads: 8);"),
        "(file\n  (const CFG (call Config (d: D) (heads: 8))))"
    );
}

#[test]
fn top_level_let_mut_is_an_error_but_still_a_constant() {
    let found = diags("let mut D = 512;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "`let mut` is not allowed at the top level");
    assert_eq!(found[0].1, "mut");
    let out = parsed("let mut D = 512;");
    assert_eq!(to_sexpr(&out.file), "(file\n  (const D 512))");
}

#[test]
fn contextual_keywords_are_ordinary_names_elsewhere() {
    assert_eq!(sexpr("let param = 1;"), "(file\n  (const param 1))");
    assert_eq!(
        sexpr("fn struct(param, buffer, in) { param + buffer + in }"),
        "(file\n  (fn struct (param buffer in) (block (+ (+ param buffer) in))))"
    );
    assert_eq!(
        sexpr("layer L { param param: f32; buffer buffer: f32; fn in() {} }"),
        "(file\n  (layer L\n    (param param: f32)\n    (buffer buffer: f32)\n    (fn in () (block))))"
    );
    assert_eq!(
        sexpr("struct struct { in: f32; param: f32; }"),
        "(file\n  (struct struct\n    (in: f32)\n    (param: f32)))"
    );
    // `in` is special only in a `for` header.
    assert_eq!(
        sexpr("fn f() { for in in in { in } }"),
        "(file\n  (fn f ()\n    (block\n      (for in in (block in)))))"
    );
}

#[test]
fn layer_members_must_be_param_buffer_or_fn() {
    let found = diags("layer L {\n    W: tensor[f32; D];\n    param b: f32;\n}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected a layer member, found an identifier");
    let out = parsed("layer L {\n    W: tensor[f32; D];\n    param b: f32;\n}\n");
    assert_eq!(
        to_sexpr(&out.file),
        "(file\n  (layer L\n    (param b: f32)))"
    );
}

#[test]
fn junk_at_the_top_level_skips_to_the_next_item() {
    let src = "x = 1;\nfn f() {}\n) ]\nlayer L {}\n";
    assert_eq!(parse_error_kinds(src).len(), 2);
    let out = parsed(src);
    let kinds: Vec<_> = out
        .file
        .items
        .iter()
        .map(|i| match i.kind {
            ItemKind::Fn(_) => "fn",
            ItemKind::Layer(_) => "layer",
            ItemKind::Error => "error",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["error", "fn", "error", "layer"]);
}

// ----- Doc comments -----

#[test]
fn doc_comments_attach_to_items_members_and_fields() {
    let src = "/// The model.
/// Two lines.
layer M {
    /// Weights.
    param W: f32;
    /// Runs it.
    fn forward(self) {}
}
struct S {
    /// Width.
    d: i64;
}
/// A constant.
let D = 1;
";
    assert_eq!(
        sexpr(src),
        r#"(file
  (doc " The model." " Two lines." (layer M
    (doc " Weights." (param W: f32))
    (doc " Runs it." (fn forward (self) (block)))))
  (struct S
    (doc " Width." (d: i64)))
  (doc " A constant." (const D 1)))"#
    );
    // The item's span starts at its first doc comment.
    let out = parsed(src);
    assert_eq!(out.file.items[0].span.start, 0);
    assert_eq!(out.file.items[0].docs, [" The model.", " Two lines."]);
}

#[test]
fn stray_doc_comments_are_errors() {
    let src = "fn f() {
    /// Not on an item.
    /// Still the same run.
    let x = 1;
}
/// At the end of the file.
";
    let found = diags(src);
    assert_eq!(found.len(), 2, "{found:?}");
    for (message, _, hint) in &found {
        assert_eq!(
            message,
            "doc comment is not attached to an item, member or field"
        );
        assert_eq!(hint.as_deref(), Some("use // for ordinary comments"));
    }
    assert!(found[0].1.starts_with("/// Not on an item."));
    assert_eq!(found[1].1, "/// At the end of the file.");
    // Inside expressions and before `}` too.
    assert_eq!(
        parse_error_kinds("let x = 1 +\n/// no\n2;"),
        [K::StrayDocComment]
    );
    assert_eq!(
        parse_error_kinds("layer L {\n/// no\n}"),
        [K::StrayDocComment]
    );
    assert_eq!(parse_error_kinds("/// no\n) fn f() {}").len(), 2);
}

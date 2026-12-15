//! Types: named types and tensor types.

mod common;

use common::{diags, parse_error_kinds, sexpr};
use efe_parser::{ParseErrorKind as K, TypeKind, parse};

/// The S-expression of `ty`, parsed as a constant's annotation.
fn ty(src: &str) -> String {
    let file = sexpr(&format!("let x: {src} = 0;"));
    file.strip_prefix("(file\n  (const (x: ")
        .and_then(|rest| rest.strip_suffix(") 0))"))
        .unwrap_or_else(|| panic!("unexpected shape: {file}"))
        .to_owned()
}

#[test]
fn named_types() {
    assert_eq!(ty("f32"), "f32");
    assert_eq!(ty("bool"), "bool");
    assert_eq!(ty("Config"), "Config");
}

#[test]
fn tensor_with_named_numeric_and_unknown_dims() {
    assert_eq!(ty("tensor[f16; B, T, 512]"), "(tensor f16 B T 512)");
    assert_eq!(ty("tensor[bf16; _, 1_024]"), "(tensor bf16 _ 1_024)");
    assert_eq!(ty("tensor[bool; B, T, T]"), "(tensor bool B T T)");
    assert_eq!(ty("tensor[f8e4m3; D,]"), "(tensor f8e4m3 D)");
}

#[test]
fn tensor_with_unknown_rank() {
    assert_eq!(ty("tensor[f16]"), "(tensor f16)");
    let out = parse("let x: tensor[i8] = 0;");
    let efe_parser::ItemKind::Const(decl) = &out.file.items[0].kind else {
        panic!("not a const");
    };
    let TypeKind::Tensor { dims, .. } = &decl.ty.as_ref().unwrap().kind else {
        panic!("not a tensor");
    };
    assert!(dims.is_none(), "tensor[i8] has an unknown rank");
}

#[test]
fn unknown_dtype_lists_the_valid_ones() {
    let found = diags("let x: tensor[f128; B] = 0;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unknown element type");
    assert_eq!(found[0].1, "f128");
    assert_eq!(
        found[0].2.as_deref(),
        Some(
            "valid element types: bool f16 bf16 f32 f64 f8e4m3 f8e5m2 i4 i8 i16 i32 i64 u8 u16 u32 u64"
        )
    );
    // The sketch syntax `tensor[512, 2048]` gives one error, not a cascade.
    assert_eq!(
        parse_error_kinds("fn f(w: tensor[B, D]) {}"),
        [K::UnknownDtype]
    );
}

#[test]
fn missing_close_bracket() {
    let src = "fn f(x: tensor[f16; B, D) {}\nfn g() {}\n";
    let found = diags(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unclosed `[`");
    assert_eq!(found[0].1, "[");
    assert_eq!(found[0].2.as_deref(), Some("add `]` at 1:25"));
    // Parsing continues: both functions are there.
    let out = parse(src);
    assert_eq!(out.file.items.len(), 2);
}

#[test]
fn other_tensor_mistakes() {
    assert_eq!(parse_error_kinds("let x: tensor = 0;").len(), 1);
    let found = diags("let x: tensor[f16, B] = 0;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].2.as_deref().unwrap().contains("with `;`"));
    assert_eq!(
        parse_error_kinds("let x: tensor[f16; 2.5] = 0;"),
        [K::InvalidDim]
    );
    assert_eq!(
        parse_error_kinds("let x: tensor[f16; 512_i32] = 0;"),
        [K::InvalidDim]
    );
    assert_eq!(parse_error_kinds("let x: tensor[f16; ] = 0;").len(), 1);
    assert_eq!(parse_error_kinds("let x: = 0;").len(), 1);
}

#[test]
fn dimension_arithmetic_is_a_v2_todo() {
    let src = "layer L {\n    param W: tensor[f16; D, 4 * D];\n    param b: tensor[f16; D];\n}\n";
    let found = diags(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "dimension arithmetic is not supported yet");
    assert_eq!(found[0].1, "4 * D");
    assert_eq!(
        found[0].2.as_deref(),
        Some("use a named dim, for example H")
    );
    // Parsing continues: the bad type is one Error, the next member is intact.
    let out = parse(src);
    assert_eq!(
        efe_parser::to_sexpr(&out.file),
        "(file\n  (layer L\n    (param W: (error))\n    (param b: (tensor f16 D))))"
    );
    for other in [
        "tensor[f16; D + 1]",
        "tensor[f16; (D)]",
        "tensor[f16; D, H / 2, T]",
    ] {
        assert_eq!(
            parse_error_kinds(&format!("let x: {other} = 0;")),
            [K::DimArithmetic],
            "{other}"
        );
    }
}

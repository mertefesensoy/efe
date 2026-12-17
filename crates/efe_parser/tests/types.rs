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
    assert_eq!(parse_error_kinds("fn f(w: tensor[512, 2048]) {}").len(), 1);
    // `tensor[B, D]`: `B` would be a dtype variable, so the one error is about
    // the missing `;`, with the hint that shows the right form.
    let found = diags("fn f(w: tensor[B, D]) {}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].2.as_deref().unwrap().contains("with `;`"),
        "{found:?}"
    );
}

#[test]
fn dtype_variables_and_any_dtype() {
    assert_eq!(ty("tensor[E; B]"), "(tensor E B)");
    assert_eq!(ty("tensor[Elem; B, D]"), "(tensor Elem B D)");
    assert_eq!(ty("tensor[Σ; B]"), "(tensor Σ B)");
    assert_eq!(ty("tensor[_; B]"), "(tensor _ B)");
    assert_eq!(ty("tensor[_]"), "(tensor _)");
    assert_eq!(ty("tensor[E]"), "(tensor E)");
}

#[test]
fn a_capitalized_dtype_is_a_typo_not_a_variable() {
    for (written, meant) in [("F32", "f32"), ("BF16", "bf16"), ("Bool", "bool")] {
        let found = diags(&format!("let x: tensor[{written}; B] = 0;"));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "unknown element type");
        assert_eq!(found[0].1, written);
        assert_eq!(
            found[0].2.as_deref(),
            Some(
                format!("did you mean `{meant}`? Element types are lowercase; a capitalized name here would be a dtype variable")
                    .as_str()
            )
        );
    }
    // A lowercase name that is no dtype stays an unknown dtype, and so does a
    // lowercase non-ASCII one.
    assert_eq!(
        parse_error_kinds("let x: tensor[elem; B] = 0;"),
        [K::UnknownDtype]
    );
    assert_eq!(
        parse_error_kinds("let x: tensor[θ; B] = 0;"),
        [K::UnknownDtype]
    );
}

#[test]
fn rests_stand_for_any_number_of_dims() {
    assert_eq!(ty("tensor[E; ..S]"), "(tensor E ..S)");
    assert_eq!(ty("tensor[_; ..]"), "(tensor _ ..)");
    assert_eq!(ty("tensor[E; ..S, V]"), "(tensor E ..S V)");
    assert_eq!(ty("tensor[f32; B, .., D]"), "(tensor f32 B .. D)");
    assert_eq!(ty("tensor[f32; N, ..S,]"), "(tensor f32 N ..S)");
}

#[test]
fn one_rest_per_shape() {
    let found = diags("let x: tensor[f32; ..S, ..R] = 0;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "a tensor shape can hold only one `..`");
    assert_eq!(found[0].1, "..R");
    // A rest is not a size: no arithmetic on it.
    assert_eq!(
        parse_error_kinds("let x: tensor[f32; ..S * 2] = 0;").len(),
        1
    );
}

#[test]
fn dimension_arithmetic() {
    assert_eq!(ty("tensor[f16; D, 4 * D]"), "(tensor f16 D (* 4 D))");
    assert_eq!(ty("tensor[f16; B * T + 1]"), "(tensor f16 (+ (* B T) 1))");
    assert_eq!(ty("tensor[f16; B + T * 2]"), "(tensor f16 (+ B (* T 2)))");
    assert_eq!(ty("tensor[f16; B - T - 1]"), "(tensor f16 (- (- B T) 1))");
    assert_eq!(ty("tensor[f16; (B + 1) * T]"), "(tensor f16 (* (+ B 1) T))");
    assert_eq!(ty("tensor[f16; B * (T + 1)]"), "(tensor f16 (* B (+ T 1)))");
    assert_eq!(ty("tensor[f16; ((D))]"), "(tensor f16 D)");
    assert_eq!(ty("tensor[f16; 2 * 3 * D]"), "(tensor f16 (* (* 2 3) D))");
}

#[test]
fn a_dimension_expression_spans_its_parentheses() {
    let src = "let x: tensor[f16; (B + 1) * T] = 0;";
    let out = parse(src);
    let efe_parser::ItemKind::Const(decl) = &out.file.items[0].kind else {
        panic!("not a const");
    };
    let TypeKind::Tensor {
        dims: Some(dims), ..
    } = &decl.ty.as_ref().unwrap().kind
    else {
        panic!("not a shaped tensor");
    };
    assert_eq!(&src[dims[0].span.range()], "(B + 1) * T");
    let efe_parser::DimKind::Binary { lhs, .. } = &dims[0].kind else {
        panic!("not arithmetic");
    };
    // The parenthesized operand keeps its own span, without the parentheses.
    assert_eq!(&src[lhs.span.range()], "B + 1");
}

#[test]
fn unsupported_dimension_operators() {
    for (other, at) in [
        ("tensor[f16; D / 2]", "/"),
        ("tensor[f16; D % 2]", "%"),
        ("tensor[f16; D ** 2]", "**"),
        ("tensor[f16; B, H / 2, T]", "/"),
        // Inside parentheses too: not mistaken for an unclosed `(`.
        ("tensor[f16; (D / 2)]", "/"),
        ("tensor[f16; 2 * (D % 2)]", "%"),
        ("tensor[f16; (D ** 2), T]", "**"),
    ] {
        let found = diags(&format!("let x: {other} = 0;"));
        assert_eq!(found.len(), 1, "{other}: {found:?}");
        assert_eq!(
            found[0].0,
            "only `+`, `-` and `*` are allowed in a dimension"
        );
        assert_eq!(found[0].1, at);
    }
    let found = diags("let x: tensor[f16; -D] = 0;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "-");
    assert!(found[0].2.as_deref().unwrap().contains("can't be negative"));
}

#[test]
fn underscore_is_never_part_of_arithmetic() {
    for other in ["tensor[f16; _ * 2]", "tensor[f16; B + _]"] {
        let found = diags(&format!("let x: {other} = 0;"));
        assert_eq!(found.len(), 1, "{other}: {found:?}");
        assert_eq!(found[0].0, "`_` can't be part of a dimension expression");
        assert_eq!(found[0].1, "_");
    }
}

#[test]
fn broken_dimension_arithmetic_gives_one_error() {
    for other in [
        "tensor[f16; B +]",
        "tensor[f16; (B + 1]",
        "tensor[f16; B * , T]",
        "tensor[f16; ()]",
    ] {
        assert_eq!(
            parse_error_kinds(&format!("let x: {other} = 0;")).len(),
            1,
            "{other}"
        );
    }
    // The bad type is one Error, and the next member is intact.
    let src = "layer L {\n    param W: tensor[f16; D / 4];\n    param b: tensor[f16; 4 * D];\n}\n";
    let out = parse(src);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(
        efe_parser::to_sexpr(&out.file),
        "(file\n  (layer L\n    (param W: (error))\n    (param b: (tensor f16 (* 4 D)))))"
    );
}

#[test]
fn struct_dimension_arguments() {
    assert_eq!(ty("Batch[B, T]"), "(Batch B T)");
    assert_eq!(ty("Batch[_, 2 * T]"), "(Batch _ (* 2 T))");
    assert_eq!(ty("Batch[B,]"), "(Batch B)");
    let found = diags("let x: Batch[..S] = 0;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].0,
        "`..` can only stand for dimensions in a tensor shape"
    );
    assert_eq!(found[0].1, "..S");
    assert_eq!(parse_error_kinds("let x: Batch[] = 0;").len(), 1);
    assert_eq!(parse_error_kinds("let x: Batch[B = 0;").len(), 1);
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
fn str_is_not_an_element_type() {
    let d = diags("fn f(x: tensor[str; 3]) {}");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].0, "unknown element type");
    assert_eq!(d[0].1, "str");
    assert_eq!(
        d[0].2.as_deref(),
        Some("`str` isn't an element type: text is a `str`, and its bytes a `tensor[u8; _]`")
    );
    // As a type of its own it parses like any named type.
    assert!(diags("fn f(s: str) -> str { s }").is_empty());
}

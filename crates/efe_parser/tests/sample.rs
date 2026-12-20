//! The sample program `examples/tiny_transformer.efe`: no diagnostics, the
//! expected tree (a golden S-expression snapshot), every span invariant, and
//! every node kind present.
//!
//! To update the snapshot after an intended change, run
//! `EFE_BLESS=1 cargo test -p efe_parser --test sample` and review the diff.

mod common;

use std::collections::BTreeSet;

use common::{check_invariants, parsed};
use efe_parser::{
    Block, Expr, ExprKind, File, FnDecl, ItemKind, Lit, MemberKind, Stmt, StmtKind, Type, TypeKind,
    to_sexpr,
};

/// Loaded at compile time, so the test always sees the file in the repository.
/// `.gitattributes` keeps it LF on every platform, so byte offsets are stable.
const SAMPLE: &str = include_str!("../../../examples/tiny_transformer.efe");

const SNAPSHOT: &str = "tests/snapshots/tiny_transformer.sexpr";

#[test]
fn sample_parses_without_diagnostics() {
    let out = parsed(SAMPLE);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    check_invariants(SAMPLE, &out);
}

#[test]
fn sample_matches_the_golden_snapshot() {
    let out = parsed(SAMPLE);
    let actual = to_sexpr(&out.file) + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("EFE_BLESS").is_some() {
        std::fs::write(&path, &actual).expect("write the snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
        .replace("\r\n", "\n");
    if actual != expected {
        // Point at the first differing line rather than dumping both trees.
        let line = actual
            .lines()
            .zip(expected.lines())
            .position(|(a, e)| a != e)
            .unwrap_or_else(|| actual.lines().count().min(expected.lines().count()));
        panic!(
            "snapshot mismatch at line {}:\n  actual:   {:?}\n  expected: {:?}\nrerun with EFE_BLESS=1 to accept the new output",
            line + 1,
            actual.lines().nth(line),
            expected.lines().nth(line)
        );
    }
}

#[test]
fn sample_spans_nest_and_lie_on_char_boundaries() {
    // `check_invariants` walks every node: each span is in bounds and on char
    // boundaries, and each parent span contains its children. The sample has
    // non-ASCII names (`θ`, `W₁`), so the boundary check is not trivial.
    let out = parsed(SAMPLE);
    check_invariants(SAMPLE, &out);
    assert!(SAMPLE.contains('θ') && SAMPLE.contains('₁'));
}

#[test]
fn sample_uses_every_node_kind() {
    let out = parsed(SAMPLE);
    let mut seen = BTreeSet::new();
    collect_file(&out.file, &mut seen);
    let wanted = [
        "item:fn",
        "item:layer",
        "item:struct",
        "item:const",
        "member:param",
        "member:buffer",
        "member:fn",
        "stmt:let",
        "stmt:let-mut",
        "stmt:let-typed",
        "stmt:assign",
        "stmt:return",
        "stmt:return-bare",
        "stmt:expr",
        "stmt:for",
        "stmt:while",
        "block:tail",
        "expr:name",
        "lit:int",
        "lit:float",
        "lit:str",
        "lit:bool",
        "lit:suffix",
        "expr:array",
        // Nested arrays left the sample with `ROT90` (Stage 4, at the
        // owner's request); `exprs.rs` and the IR's `programs/builtins.efe`
        // cover them.
        "expr:block",
        "expr:paren",
        "expr:unary",
        "expr:binary",
        "expr:pipe",
        "expr:pow",
        "expr:range",
        "expr:range-open",
        "expr:call",
        "expr:named-arg",
        "expr:index",
        "expr:field",
        "expr:grad",
        "expr:if",
        "expr:if-else",
        "expr:else-if",
        "fn:no-ret",
        "type:named",
        "type:tensor",
        "type:tensor-any-rank",
        "dim:named",
        "dim:unknown",
        "dim:fixed",
        "docs",
    ];
    let missing: Vec<_> = wanted.iter().filter(|w| !seen.contains(**w)).collect();
    assert!(missing.is_empty(), "tiny_transformer.efe lacks {missing:?}");
    assert!(!seen.iter().any(|s| s.ends_with(":error")), "{seen:?}");
}

fn collect_file(file: &File<'_>, seen: &mut BTreeSet<&'static str>) {
    for item in &file.items {
        if !item.docs.is_empty() {
            seen.insert("docs");
        }
        match &item.kind {
            ItemKind::Fn(decl) => {
                seen.insert("item:fn");
                collect_fn(decl, seen);
            }
            ItemKind::Layer(layer) => {
                seen.insert("item:layer");
                for member in &layer.members {
                    match &member.kind {
                        MemberKind::Param { ty, .. } => {
                            seen.insert("member:param");
                            collect_type(ty, seen);
                        }
                        MemberKind::Buffer { ty, .. } => {
                            seen.insert("member:buffer");
                            collect_type(ty, seen);
                        }
                        MemberKind::Fn(decl) => {
                            seen.insert("member:fn");
                            collect_fn(decl, seen);
                        }
                    }
                }
            }
            ItemKind::Struct(decl) => {
                seen.insert("item:struct");
                for field in &decl.fields {
                    collect_type(&field.ty, seen);
                }
            }
            ItemKind::Enum(decl) => {
                seen.insert("item:enum");
                for v in &decl.variants {
                    for field in &v.fields {
                        collect_type(&field.ty, seen);
                    }
                }
            }
            ItemKind::Const(decl) => {
                seen.insert("item:const");
                if let Some(ty) = &decl.ty {
                    collect_type(ty, seen);
                }
                collect_expr(&decl.value, seen);
            }
            ItemKind::Error => {
                seen.insert("item:error");
            }
        }
    }
}

fn collect_fn(decl: &FnDecl<'_>, seen: &mut BTreeSet<&'static str>) {
    if decl.ret.is_none() {
        seen.insert("fn:no-ret");
    }
    for param in &decl.params {
        if let Some(ty) = &param.ty {
            collect_type(ty, seen);
        }
    }
    if let Some(ret) = &decl.ret {
        collect_type(ret, seen);
    }
    match &decl.body {
        Some(body) => collect_block(body, seen),
        None => {
            seen.insert("fn:no-body");
        }
    }
}

fn collect_type(ty: &Type<'_>, seen: &mut BTreeSet<&'static str>) {
    match &ty.kind {
        TypeKind::Qualified(qualified) => collect_type(&qualified.ty, seen),
        TypeKind::Named(_) => {
            seen.insert("type:named");
        }
        TypeKind::Applied { .. } => {
            seen.insert("type:applied");
        }
        TypeKind::Tensor { dims, .. } => {
            seen.insert("type:tensor");
            if dims.is_none() {
                seen.insert("type:tensor-any-rank");
            }
            for dim in dims.iter().flatten() {
                seen.insert(match dim.kind {
                    efe_parser::DimKind::Named(_) => "dim:named",
                    efe_parser::DimKind::Fixed(_) => "dim:fixed",
                    efe_parser::DimKind::Unknown => "dim:unknown",
                    efe_parser::DimKind::Rest(_) => "dim:rest",
                    efe_parser::DimKind::Binary { .. } => "dim:arithmetic",
                });
            }
        }
        TypeKind::Error => {
            seen.insert("type:error");
        }
    }
}

fn collect_block(block: &Block<'_>, seen: &mut BTreeSet<&'static str>) {
    for stmt in &block.stmts {
        collect_stmt(stmt, seen);
    }
    if let Some(tail) = &block.tail {
        seen.insert("block:tail");
        collect_expr(tail, seen);
    }
}

fn collect_stmt(stmt: &Stmt<'_>, seen: &mut BTreeSet<&'static str>) {
    match &stmt.kind {
        StmtKind::Let {
            mutable, ty, value, ..
        } => {
            seen.insert(if *mutable { "stmt:let-mut" } else { "stmt:let" });
            if let Some(ty) = ty {
                seen.insert("stmt:let-typed");
                collect_type(ty, seen);
            }
            collect_expr(value, seen);
        }
        StmtKind::Assign { target, value } => {
            seen.insert("stmt:assign");
            collect_expr(target, seen);
            collect_expr(value, seen);
        }
        StmtKind::Return(value) => {
            seen.insert("stmt:return");
            if value.is_none() {
                seen.insert("stmt:return-bare");
            }
            if let Some(value) = value {
                collect_expr(value, seen);
            }
        }
        StmtKind::Expr(expr) => {
            seen.insert("stmt:expr");
            collect_expr(expr, seen);
        }
        StmtKind::For { iter, body, .. } => {
            seen.insert("stmt:for");
            collect_expr(iter, seen);
            collect_block(body, seen);
        }
        StmtKind::While { cond, body } => {
            seen.insert("stmt:while");
            collect_expr(cond, seen);
            collect_block(body, seen);
        }
        StmtKind::Error => {
            seen.insert("stmt:error");
        }
    }
}

fn collect_expr(expr: &Expr<'_>, seen: &mut BTreeSet<&'static str>) {
    match &expr.kind {
        ExprKind::Name(_) => {
            seen.insert("expr:name");
        }
        ExprKind::Lit(lit) => {
            seen.insert(match lit {
                Lit::Int { .. } => "lit:int",
                Lit::Float { .. } => "lit:float",
                Lit::Str(_) => "lit:str",
                Lit::Bool(_) => "lit:bool",
            });
            if let Lit::Int {
                suffix: Some(_), ..
            }
            | Lit::Float {
                suffix: Some(_), ..
            } = lit
            {
                seen.insert("lit:suffix");
            }
        }
        ExprKind::Array(items) => {
            seen.insert("expr:array");
            if items.iter().any(|e| matches!(e.kind, ExprKind::Array(_))) {
                seen.insert("expr:array-nested");
            }
            items.iter().for_each(|e| collect_expr(e, seen));
        }
        ExprKind::Map(entries) => {
            seen.insert("expr:map");
            for (k, v) in entries {
                collect_expr(k, seen);
                collect_expr(v, seen);
            }
        }
        ExprKind::Paren(inner) => {
            seen.insert("expr:paren");
            collect_expr(inner, seen);
        }
        ExprKind::Match(m) => {
            seen.insert("expr:match");
            collect_expr(&m.scrutinee, seen);
            m.arms.iter().for_each(|a| collect_expr(&a.body, seen));
        }
        ExprKind::Unary { operand, .. } => {
            seen.insert("expr:unary");
            collect_expr(operand, seen);
        }
        ExprKind::Binary { op, lhs, rhs } => {
            seen.insert(match op {
                efe_parser::BinaryOp::Pipe => "expr:pipe",
                efe_parser::BinaryOp::Pow => "expr:pow",
                _ => "expr:binary",
            });
            collect_expr(lhs, seen);
            collect_expr(rhs, seen);
        }
        ExprKind::Range { start, end } => {
            seen.insert(if start.is_some() && end.is_some() {
                "expr:range"
            } else {
                "expr:range-open"
            });
            for side in [start, end].into_iter().flatten() {
                collect_expr(side, seen);
            }
        }
        ExprKind::Call { callee, args } => {
            seen.insert("expr:call");
            collect_expr(callee, seen);
            for arg in args {
                if arg.name.is_some() {
                    seen.insert("expr:named-arg");
                }
                collect_expr(&arg.value, seen);
            }
        }
        ExprKind::Index { base, indices } => {
            seen.insert("expr:index");
            collect_expr(base, seen);
            indices.iter().for_each(|e| collect_expr(e, seen));
        }
        ExprKind::Field { base, .. } => {
            seen.insert("expr:field");
            collect_expr(base, seen);
        }
        ExprKind::Grad { expr, wrt } => {
            seen.insert("expr:grad");
            collect_expr(expr, seen);
            collect_expr(wrt, seen);
        }
        ExprKind::If(if_expr) => {
            seen.insert("expr:if");
            if if_expr.else_branch.is_some() {
                seen.insert("expr:if-else");
            }
            if matches!(
                if_expr.else_branch.as_ref().map(|e| &e.kind),
                Some(ExprKind::If(_))
            ) {
                seen.insert("expr:else-if");
            }
            collect_expr(&if_expr.cond, seen);
            collect_block(&if_expr.then_block, seen);
            if let Some(else_branch) = &if_expr.else_branch {
                collect_expr(else_branch, seen);
            }
        }
        ExprKind::Block(block) => {
            seen.insert("expr:block");
            collect_block(block, seen);
        }
        ExprKind::Interp(parts) => {
            seen.insert("expr:fstr");
            for part in parts {
                if let efe_parser::InterpPart::Hole { expr, .. } = part {
                    collect_expr(expr, seen);
                }
            }
        }
        ExprKind::Error => {
            seen.insert("expr:error");
        }
    }
}

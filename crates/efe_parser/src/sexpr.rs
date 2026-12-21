//! A compact, deterministic S-expression view of the tree, for tests and the
//! `parse_dump` example.
//!
//! # Format
//!
//! Every node prints as `(head child…)`, except names and literals, which print
//! as written. Layout is fixed: items, layer members, struct fields, and the
//! statements of a block that has any each start on their own line, indented two
//! spaces per level. Everything else stays on one line, including blocks with no
//! statements (`(block x)`).
//!
//! | Source | S-expression |
//! |--------|--------------|
//! | `fn f(x: T, y) -> U { … }` | `(fn f ((x: T) y) -> U (block …))` |
//! | `fn f(x: T) -> U;` (no body) | `(fn f ((x: T)) -> U)` |
//! | `fn f(x: T) -> U where E: float, I: int { … }` | `(fn f ((x: T)) -> U (where (E float) (I int)) (block …))` |
//! | `layer L { param W: T; buffer m: T; fn … }` | `(layer L (param W: T) (buffer m: T) (fn …))` |
//! | `param W: T = normal(D, D);` | `(param W: T = (call normal D D))` |
//! | `struct S { d: i64; }`, `struct S[B, T] { … }` | `(struct S (d: i64))`, `(struct S [B T] …)` |
//! | `let D = 512;` (top level) | `(const D 512)` |
//! | `let mut x: f32 = 0.0;` | `(let mut (x: f32) 0.0)` |
//! | `x[i] = v;` / `return;` / `f(x);` | `(= (index x i) v)` / `(return)` / `(expr (call f x))` |
//! | `for i in 0..n { … }` / `while c { … }` | `(for i (range 0 n) (block …))` / `(while c (block …))` |
//! | `{ a; b }` | `(block (expr a) b)`: the tail is the bare last element |
//! | `a + b \|> relu` | `(pipe (+ a b) relu)`; other operators print as spelled |
//! | `-x`, `!x`, `(x)` | `(neg x)`, `(not x)`, `(paren x)` |
//! | `a..b`, `a..`, `..b`, `..` | `(range a b)`, `(range a ())`, `(range () b)`, `(range () ())` |
//! | `f(a, key: v)`, `x[i, j]`, `x.w` | `(call f a (key: v))`, `(index x i j)`, `(. x w)` |
//! | `grad(L, wrt: θ)`, `[1, 2]` | `(grad L (wrt: θ))`, `(array 1 2)` |
//! | `if c { a } else { b }` | `(if c (block a) (block b))` |
//! | `tensor[f16; B, 512, _]`, `tensor[f16]` | `(tensor f16 B 512 _)`, `(tensor f16)` |
//! | `tensor[E; ..S, 4 * D + 1]`, `tensor[_; ..]` | `(tensor E ..S (+ (* 4 D) 1))`, `(tensor _ ..)` |
//! | `Batch[B, T]` (a type) | `(Batch B T)` |
//! | `/// Hi` before an item | `(doc " Hi" (fn …))` |
//! | any `Error` node | `(error)` |

use std::fmt::Write as _;

use crate::ast::{
    Block, Dim, DimKind, Elem, Expr, ExprKind, Field, File, FnDecl, Ident, Item, ItemKind,
    LayerMember, Lit, MemberKind, Param, Stmt, StmtKind, Type, TypeKind, UnaryOp,
};

/// Prints `file` as an S-expression. Deterministic: the same tree always gives
/// the same text. See the module docs for the format.
///
/// ```
/// let out = efe_parser::parse("let y = a + b |> relu;");
/// assert_eq!(efe_parser::to_sexpr(&out.file), "(file\n  (const y (pipe (+ a b) relu)))");
/// ```
#[must_use]
pub fn to_sexpr(file: &File<'_>) -> String {
    let mut out = String::from("(file");
    for import in &file.imports {
        newline(&mut out, 2);
        let _ = write!(out, "(import {}", import.module_name());
        if let Some(alias) = import.alias {
            let _ = write!(out, " as {}", alias.name);
        }
        out.push(')');
    }
    for item in &file.items {
        newline(&mut out, 2);
        write_item(&mut out, item, file.is_public(item), 2);
    }
    out.push(')');
    out
}

/// Starts a new line indented by `indent` spaces.
fn newline(out: &mut String, indent: usize) {
    out.push('\n');
    for _ in 0..indent {
        out.push(' ');
    }
}

/// Opens a `(doc "…" …` wrapper if there are doc comments; returns whether it did.
fn open_docs(out: &mut String, docs: &[&str]) -> bool {
    if docs.is_empty() {
        return false;
    }
    out.push_str("(doc");
    for doc in docs {
        // Writing to a String cannot fail.
        let _ = write!(out, " {doc:?}");
    }
    out.push(' ');
    true
}

/// Writes an item whose line is indented by `indent`.
fn write_item(out: &mut String, item: &Item<'_>, public: bool, indent: usize) {
    let wrapped = open_docs(out, &item.docs);
    if public {
        out.push_str("(pub ");
    }
    match &item.kind {
        ItemKind::Fn(decl) => write_fn(out, decl, indent),
        ItemKind::Layer(layer) => {
            out.push_str("(layer ");
            out.push_str(layer.name.name);
            for member in &layer.members {
                newline(out, indent + 2);
                write_member(out, member, indent + 2);
            }
            out.push(')');
        }
        ItemKind::Struct(decl) => {
            out.push_str("(struct ");
            out.push_str(decl.name.name);
            write_decl_params(out, &decl.dims, &decl.type_params);
            write_bounds(out, &decl.bounds);
            for field in &decl.fields {
                newline(out, indent + 2);
                write_field(out, field);
            }
            out.push(')');
        }
        ItemKind::Enum(decl) => {
            out.push_str("(enum ");
            out.push_str(decl.name.name);
            write_decl_params(out, &[], &decl.type_params);
            write_bounds(out, &decl.bounds);
            for v in &decl.variants {
                newline(out, indent + 2);
                let wrapped = open_docs(out, &v.docs);
                out.push('(');
                out.push_str(v.name.name);
                for f in &v.fields {
                    out.push_str(" (");
                    out.push_str(f.name.name);
                    out.push_str(": ");
                    write_type(out, &f.ty);
                    out.push(')');
                }
                out.push(')');
                if wrapped {
                    out.push(')');
                }
            }
            out.push(')');
        }
        ItemKind::Const(decl) => {
            out.push_str("(const ");
            write_binder(out, decl.name, decl.ty.as_ref());
            write_child(out, &decl.value, indent);
            out.push(')');
        }
        ItemKind::Error => out.push_str("(error)"),
    }
    if public {
        out.push(')');
    }
    if wrapped {
        out.push(')');
    }
}

fn write_member(out: &mut String, member: &LayerMember<'_>, indent: usize) {
    let wrapped = open_docs(out, &member.docs);
    match &member.kind {
        MemberKind::Param { name, ty, init } => {
            write_typed_field(out, "param", *name, ty, init.as_ref(), indent);
        }
        MemberKind::Buffer { name, ty, init } => {
            write_typed_field(out, "buffer", *name, ty, init.as_ref(), indent);
        }
        MemberKind::Fn(decl) => write_fn(out, decl, indent),
    }
    if wrapped {
        out.push(')');
    }
}

fn write_typed_field(
    out: &mut String,
    head: &str,
    name: Ident<'_>,
    ty: &Type<'_>,
    init: Option<&Expr<'_>>,
    indent: usize,
) {
    out.push('(');
    out.push_str(head);
    out.push(' ');
    out.push_str(name.name);
    out.push_str(": ");
    write_type(out, ty);
    if let Some(init) = init {
        out.push_str(" = ");
        write_expr(out, init, indent);
    }
    out.push(')');
}

fn write_field(out: &mut String, field: &Field<'_>) {
    let wrapped = open_docs(out, &field.docs);
    out.push('(');
    out.push_str(field.name.name);
    out.push_str(": ");
    write_type(out, &field.ty);
    out.push(')');
    if wrapped {
        out.push(')');
    }
}

/// `name` or `(name: type)`.
fn write_binder(out: &mut String, name: Ident<'_>, ty: Option<&Type<'_>>) {
    match ty {
        Some(ty) => {
            out.push('(');
            out.push_str(name.name);
            out.push_str(": ");
            write_type(out, ty);
            out.push(')');
        }
        None => out.push_str(name.name),
    }
}

fn write_params(out: &mut String, params: &[Param<'_>]) {
    out.push('(');
    for (i, param) in params.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        write_binder(out, param.name, param.ty.as_ref());
    }
    out.push(')');
}

/// ` [B T type E]`: a declaration's dimensions, then its type parameters
/// (Stage G3a); nothing when it has neither.
fn write_decl_params(
    out: &mut String,
    dims: &[crate::ast::Ident<'_>],
    types: &[crate::ast::Ident<'_>],
) {
    if dims.is_empty() && types.is_empty() {
        return;
    }
    out.push_str(" [");
    let mut first = true;
    for d in dims {
        if !first {
            out.push(' ');
        }
        first = false;
        out.push_str(d.name);
    }
    for t in types {
        if !first {
            out.push(' ');
        }
        first = false;
        out.push_str("type ");
        out.push_str(t.name);
    }
    out.push(']');
}

/// ` (where (E float) (K key))`, or nothing without bounds.
fn write_bounds(out: &mut String, bounds: &[crate::ast::Bound<'_>]) {
    if bounds.is_empty() {
        return;
    }
    out.push_str(" (where");
    for b in bounds {
        out.push_str(" (");
        out.push_str(b.var.name);
        out.push(' ');
        out.push_str(b.kind.as_str());
        out.push(')');
    }
    out.push(')');
}

fn write_fn(out: &mut String, decl: &FnDecl<'_>, indent: usize) {
    out.push_str("(fn ");
    out.push_str(decl.name.name);
    write_decl_params(out, &[], &decl.type_params);
    out.push(' ');
    write_params(out, &decl.params);
    if let Some(ret) = &decl.ret {
        out.push_str(" -> ");
        write_type(out, ret);
    }
    write_bounds(out, &decl.bounds);
    if let Some(body) = &decl.body {
        write_block_child(out, body, indent);
    }
    out.push(')');
}

fn write_type(out: &mut String, ty: &Type<'_>) {
    match &ty.kind {
        TypeKind::Named(name) => out.push_str(name),
        TypeKind::Qualified(qualified) => {
            let _ = write!(out, "(qualified {} ", qualified.module.name);
            write_type(out, &qualified.ty);
            out.push(')');
        }
        TypeKind::Applied { name, args } => {
            out.push('(');
            out.push_str(name.name);
            for arg in args {
                out.push(' ');
                match arg {
                    crate::ast::TypeArg::Dim(dim) => write_dim(out, dim),
                    crate::ast::TypeArg::Type(ty) => write_type(out, ty),
                }
            }
            out.push(')');
        }
        TypeKind::Tensor { elem, dims, .. } => {
            out.push_str("(tensor ");
            match elem {
                Elem::Known(elem) => out.push_str(elem.as_str()),
                Elem::Var(name) => out.push_str(name),
                Elem::Any => out.push('_'),
            }
            for dim in dims.iter().flatten() {
                out.push(' ');
                write_dim(out, dim);
            }
            out.push(')');
        }
        TypeKind::Error => out.push_str("(error)"),
    }
}

/// A dimension: `B`, `512`, `_`, `..S`, `..`, or `(op lhs rhs)`. The depth of
/// a dimension tree is bounded by the parser, like an expression's.
fn write_dim(out: &mut String, dim: &Dim<'_>) {
    match &dim.kind {
        DimKind::Named(name) => out.push_str(name),
        DimKind::Fixed(digits) => out.push_str(digits),
        DimKind::Unknown => out.push('_'),
        DimKind::Rest(name) => {
            out.push_str("..");
            if let Some(name) = name {
                out.push_str(name.name);
            }
        }
        DimKind::Binary { op, lhs, rhs } => {
            out.push('(');
            out.push_str(op.as_str());
            out.push(' ');
            write_dim(out, lhs);
            out.push(' ');
            write_dim(out, rhs);
            out.push(')');
        }
    }
}

/// True if `block` prints over several lines: it has statements.
fn is_multiline(block: &Block<'_>) -> bool {
    !block.stmts.is_empty()
}

/// Writes a block as a child of a construct whose line is indented by `indent`:
/// on the same line after a space if it has no statements, otherwise on a new
/// line one level deeper.
fn write_block_child(out: &mut String, block: &Block<'_>, indent: usize) {
    if is_multiline(block) {
        newline(out, indent + 2);
        write_block(out, block, indent + 2);
    } else {
        out.push(' ');
        write_block(out, block, indent);
    }
}

/// Writes `(block …)` starting on a line indented by `indent`; its statements go
/// on their own lines one level deeper.
fn write_block(out: &mut String, block: &Block<'_>, indent: usize) {
    out.push_str("(block");
    if is_multiline(block) {
        for stmt in &block.stmts {
            newline(out, indent + 2);
            write_stmt(out, stmt, indent + 2);
        }
        if let Some(tail) = &block.tail {
            newline(out, indent + 2);
            write_expr(out, tail, indent + 2);
        }
    } else if let Some(tail) = &block.tail {
        write_child(out, tail, indent);
    }
    out.push(')');
}

fn write_stmt(out: &mut String, stmt: &Stmt<'_>, indent: usize) {
    match &stmt.kind {
        StmtKind::Let {
            mutable,
            name,
            ty,
            value,
        } => {
            out.push_str(if *mutable { "(let mut " } else { "(let " });
            write_binder(out, *name, ty.as_ref());
            write_child(out, value, indent);
            out.push(')');
        }
        StmtKind::Assign { target, value } => {
            out.push_str("(=");
            write_child(out, target, indent);
            write_child(out, value, indent);
            out.push(')');
        }
        StmtKind::Return(value) => {
            out.push_str("(return");
            if let Some(value) = value {
                write_child(out, value, indent);
            }
            out.push(')');
        }
        StmtKind::Expr(expr) => {
            out.push_str("(expr");
            write_child(out, expr, indent);
            out.push(')');
        }
        StmtKind::For { var, iter, body } => {
            out.push_str("(for ");
            out.push_str(var.name);
            write_child(out, iter, indent);
            write_block_child(out, body, indent);
            out.push(')');
        }
        StmtKind::While { cond, body } => {
            out.push_str("(while");
            write_child(out, cond, indent);
            write_block_child(out, body, indent);
            out.push(')');
        }
        StmtKind::Error => out.push_str("(error)"),
    }
}

/// Writes `expr` as a child of a construct on a line indented by `indent`: a
/// space then the expression, or, for a block with statements, a new line.
fn write_child(out: &mut String, expr: &Expr<'_>, indent: usize) {
    if let ExprKind::Block(block) = &expr.kind {
        write_block_child(out, block, indent);
    } else {
        out.push(' ');
        write_expr(out, expr, indent);
    }
}

fn write_expr(out: &mut String, expr: &Expr<'_>, indent: usize) {
    match &expr.kind {
        ExprKind::Name(name) => out.push_str(name),
        ExprKind::Lit(lit) => write_lit(out, *lit),
        ExprKind::Array(items) => {
            out.push_str("(array");
            for item in items {
                write_child(out, item, indent);
            }
            out.push(')');
        }
        ExprKind::Map(entries) => {
            out.push_str("(map");
            for (k, v) in entries {
                write_child(out, k, indent);
                write_child(out, v, indent);
            }
            out.push(')');
        }
        ExprKind::Paren(inner) => {
            out.push_str("(paren");
            write_child(out, inner, indent);
            out.push(')');
        }
        ExprKind::Unary { op, operand } => {
            out.push_str(match op {
                UnaryOp::Neg => "(neg",
                UnaryOp::Not => "(not",
            });
            write_child(out, operand, indent);
            out.push(')');
        }
        ExprKind::Binary { op, lhs, rhs } => {
            out.push('(');
            out.push_str(match op {
                crate::ast::BinaryOp::Pipe => "pipe",
                other => other.as_str(),
            });
            write_child(out, lhs, indent);
            write_child(out, rhs, indent);
            out.push(')');
        }
        ExprKind::Interp(parts) => {
            out.push_str("(fstr");
            for part in parts {
                match part {
                    crate::ast::InterpPart::Text { raw, .. } => {
                        out.push_str(&format!(" \"{raw}\""));
                    }
                    crate::ast::InterpPart::Hole { expr, spec } => {
                        out.push_str(" (hole");
                        write_child(out, expr, indent);
                        if let Some((spec, _)) = spec {
                            out.push_str(&format!(" :{spec}"));
                        }
                        out.push(')');
                    }
                }
            }
            out.push(')');
        }
        ExprKind::Range { start, end } => {
            out.push_str("(range");
            for side in [start, end] {
                match side {
                    Some(side) => write_child(out, side, indent),
                    None => out.push_str(" ()"),
                }
            }
            out.push(')');
        }
        ExprKind::Call { callee, args } => {
            out.push_str("(call");
            write_child(out, callee, indent);
            for arg in args {
                match arg.name {
                    Some(name) => {
                        out.push_str(" (");
                        out.push_str(name.name);
                        out.push(':');
                        write_child(out, &arg.value, indent);
                        out.push(')');
                    }
                    None => write_child(out, &arg.value, indent),
                }
            }
            out.push(')');
        }
        ExprKind::Index { base, indices } => {
            out.push_str("(index");
            write_child(out, base, indent);
            for index in indices {
                write_child(out, index, indent);
            }
            out.push(')');
        }
        ExprKind::Field { base, name } => {
            out.push_str("(.");
            write_child(out, base, indent);
            out.push(' ');
            out.push_str(name.name);
            out.push(')');
        }
        ExprKind::Grad { expr, wrt } => {
            out.push_str("(grad");
            write_child(out, expr, indent);
            out.push_str(" (wrt:");
            write_child(out, wrt, indent);
            out.push_str("))");
        }
        ExprKind::If(if_expr) => {
            out.push_str("(if");
            write_child(out, &if_expr.cond, indent);
            write_block_child(out, &if_expr.then_block, indent);
            if let Some(else_branch) = &if_expr.else_branch {
                write_child(out, else_branch, indent);
            }
            out.push(')');
        }
        ExprKind::Match(m) => {
            out.push_str("(match");
            write_child(out, &m.scrutinee, indent);
            for arm in &m.arms {
                newline(out, indent + 2);
                out.push_str("(arm ");
                write_pattern(out, &arm.pattern);
                write_child(out, &arm.body, indent + 2);
                out.push(')');
            }
            out.push(')');
        }
        ExprKind::Block(block) => write_block(out, block, indent),
        ExprKind::Error => out.push_str("(error)"),
    }
}

/// A pattern: `_`, `(Shape.Rect w (h height) ..)`, `(error)`.
fn write_pattern(out: &mut String, p: &crate::ast::Pattern<'_>) {
    use crate::ast::PatternKind;
    match &p.kind {
        PatternKind::Wild => out.push('_'),
        PatternKind::Variant {
            module,
            enum_name,
            variant,
            fields,
            rest,
        } => {
            out.push('(');
            if let Some(module) = module {
                out.push_str(module.name);
                out.push('.');
            }
            out.push_str(enum_name.name);
            out.push('.');
            out.push_str(variant.name);
            for f in fields {
                out.push(' ');
                if f.field.name == f.bind.name {
                    out.push_str(f.field.name);
                } else {
                    out.push('(');
                    out.push_str(f.field.name);
                    out.push(' ');
                    out.push_str(f.bind.name);
                    out.push(')');
                }
            }
            if *rest {
                out.push_str(" ..");
            }
            out.push(')');
        }
        PatternKind::Lit { lit, negative } => {
            if *negative {
                out.push('-');
            }
            write_lit(out, *lit);
        }
        PatternKind::Name(name) => out.push_str(name.name),
        PatternKind::Range { start, end } => {
            out.push_str("(range ");
            match start {
                Some(b) => write_pattern(out, b),
                None => out.push('_'),
            }
            out.push(' ');
            match end {
                Some(b) => write_pattern(out, b),
                None => out.push('_'),
            }
            out.push(')');
        }
        PatternKind::Or(alts) => {
            out.push_str("(|");
            for a in alts {
                out.push(' ');
                write_pattern(out, a);
            }
            out.push(')');
        }
        PatternKind::Error => out.push_str("(error)"),
    }
}

fn write_lit(out: &mut String, lit: Lit<'_>) {
    match lit {
        Lit::Int { digits, suffix } | Lit::Float { digits, suffix } => {
            out.push_str(digits);
            if let Some(dtype) = suffix {
                out.push('_');
                out.push_str(dtype.as_str());
            }
        }
        Lit::Str(raw) => {
            out.push('"');
            out.push_str(raw);
            out.push('"');
        }
        Lit::Bool(value) => out.push_str(if value { "true" } else { "false" }),
    }
}

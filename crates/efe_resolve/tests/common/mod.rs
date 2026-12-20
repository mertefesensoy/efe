//! Helpers shared by the integration tests, above all [`check_invariants`].

#![allow(dead_code)] // each test crate uses a different subset

use efe_parser::{
    Block, Dim, DimKind, Elem, Expr, ExprKind, File, FnDecl, ItemKind, MemberKind, ParseOutput,
    Span, Stmt, StmtKind, Type, TypeArg, TypeKind, parse,
};
use efe_resolve::{DefKind, ResolveErrorKind, ResolveOutput, Role, render_resolve_error, resolve};

/// Parses `src` (which must parse cleanly), resolves it, checks every
/// invariant, and returns both outputs.
pub fn resolved(src: &str) -> (ParseOutput<'_>, ResolveOutput<'_>) {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "test input must parse cleanly: {:#?}",
        parsed.diagnostics
    );
    let out = resolve(src, &parsed.file);
    check_invariants(src, &parsed.file, &out);
    (parsed, out)
}

/// The errors of `src` as (kind, message, the source under the span, hint).
pub fn errors(src: &str) -> Vec<(ResolveErrorKind, String, String, Option<String>)> {
    let (_, out) = resolved(src);
    out.diagnostics
        .iter()
        .map(|e| {
            (
                e.kind,
                e.message.clone(),
                src.get(e.span.range()).unwrap_or("<bad span>").to_owned(),
                e.hint.clone(),
            )
        })
        .collect()
}

/// Asserts that `src` resolves with no errors, and returns the output.
pub fn clean(src: &str) -> ResolveOutput<'_> {
    let (_, out) = resolved(src);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    out
}

/// What the `nth` (0-based) occurrence of `needle` in `src` resolves to: its
/// kind and the offset of the declaration's name (`None` for built-ins).
pub fn target(src: &str, needle: &str, nth: usize) -> (DefKind, Option<usize>, Role) {
    let out = clean(src);
    let at = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("no occurrence {nth} of {needle:?}"))
        .0;
    let found = out
        .uses
        .iter()
        .find(|u| u.span.start == at)
        .unwrap_or_else(|| panic!("occurrence {nth} of {needle:?} at {at} is not a resolved use"));
    let def = out.def(found.def);
    (def.kind, def.span.map(|s| s.start), found.role)
}

/// Line and column of every char boundary, computed independently: `\n`, lone
/// `\r` and `\r\n` (once) end lines, a BOM at offset 0 takes no column.
pub fn positions(src: &str) -> Vec<Option<(u32, u32)>> {
    let mut table = vec![None; src.len() + 1];
    let (mut line, mut col) = (1u32, 1u32);
    for (i, c) in src.char_indices() {
        table[i] = Some((line, col));
        if i == 0 && c == '\u{FEFF}' {
            continue;
        }
        let ends_line = c == '\n' || (c == '\r' && !src[i + 1..].starts_with('\n'));
        if ends_line {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    table[src.len()] = Some((line, col));
    table
}

/// Checks the structural invariants of a resolution.
///
/// - Uses are sorted by span start, with no two at one start. Each use's
///   source text is its declaration's name, and each `DefId` is in range.
/// - **Completeness.** Every name in the tree (each value name, type name, named
///   dimension, and `self.member`) has either a use or an error at its span.
///   Nothing is silently skipped, and nothing has both, with one exception: a
///   dimension variable named only once has its use and exactly one
///   `SingleUseDim` error, and no other use.
/// - Diagnostics are sorted, in bounds, on char boundaries, with `line`/`col`
///   matching an independent recount; every one renders.
pub fn check_invariants(src: &str, file: &File<'_>, out: &ResolveOutput<'_>) {
    lowers(src);
    let mut prev: Option<usize> = None;
    for u in &out.uses {
        assert!(
            prev.is_none_or(|p| p < u.span.start),
            "uses not sorted or not unique"
        );
        prev = Some(u.span.start);
        assert!((u.def.0 as usize) < out.defs.len(), "DefId out of range");
        let text = src.get(u.span.range()).expect("use span in bounds");
        assert_eq!(
            text,
            out.def(u.def).name,
            "use text differs from its declaration's name"
        );
    }

    let pos = positions(src);
    let mut prev_start = 0;
    for e in &out.diagnostics {
        assert!(
            e.span.start <= e.span.end && e.span.end <= src.len(),
            "{e:?}"
        );
        assert!(src.is_char_boundary(e.span.start) && src.is_char_boundary(e.span.end));
        assert!(prev_start <= e.span.start, "diagnostics not sorted");
        prev_start = e.span.start;
        assert_eq!(
            Some((e.line, e.col)),
            pos[e.span.start],
            "line/col wrong for {e:?}"
        );
        let report = render_resolve_error(src, e);
        assert!(report.starts_with("error: ") && report.contains('^'));
    }

    let mut names = Vec::new();
    collect_file(file, &mut names);
    for (span, after_self) in names {
        // A `self.member` is looked up only if `self` itself resolved.
        if after_self.is_some_and(|s| out.use_at(s).is_none()) {
            assert!(
                out.use_at(span).is_none(),
                "member of an unresolved self was resolved"
            );
            continue;
        }
        let used = out.use_at(span);
        // A single-use dimension variable is reported at its only occurrence,
        // which still resolves to the variable: the one error allowed beside
        // a use.
        let single_use = out
            .diagnostics
            .iter()
            .filter(|e| e.span.start == span.start && e.kind == ResolveErrorKind::SingleUseDim)
            .count();
        if single_use > 0 {
            let def = used.expect("a single-use dimension still resolves");
            assert!(
                matches!(
                    out.def(def.def).kind,
                    DefKind::DimVar { .. } | DefKind::RankVar { .. } | DefKind::DtypeVar { .. }
                ),
                "single-use error on something other than a signature variable"
            );
            assert_eq!(
                out.diagnostics
                    .iter()
                    .filter(|e| e.span.start == span.start)
                    .count(),
                1,
                "a single-use dimension has a second error"
            );
            assert_eq!(
                out.uses.iter().filter(|u| u.def == def.def).count(),
                1,
                "a single-use dimension is used more than once"
            );
            continue;
        }
        let used = used.is_some();
        let reported = out.diagnostics.iter().any(|e| e.span.start == span.start);
        assert!(
            used != reported,
            "name {:?} at {} has {} in {src:?}",
            &src[span.range()],
            span.start,
            if used {
                "both a use and an error"
            } else {
                "neither a use nor an error"
            }
        );
    }
}

// ----- An independent walk collecting the span of every name -----

/// A name's span, and for a `self.member` the span of its `self`.
type Name = (Span, Option<Span>);

fn collect_file(file: &File<'_>, out: &mut Vec<Name>) {
    for item in &file.items {
        match &item.kind {
            ItemKind::Fn(decl) => collect_fn(decl, out),
            ItemKind::Layer(layer) => {
                for member in &layer.members {
                    match &member.kind {
                        MemberKind::Param { ty, init, .. }
                        | MemberKind::Buffer { ty, init, .. } => {
                            collect_type(ty, out);
                            if let Some(init) = init {
                                collect_expr(init, out);
                            }
                        }
                        MemberKind::Fn(decl) => collect_fn(decl, out),
                    }
                }
            }
            ItemKind::Struct(decl) => {
                // A struct's dimension list declares and uses each name.
                for dim in &decl.dims {
                    out.push((dim.span, None));
                }
                // So does its type parameter list (Stage G3a), and a bound
                // names its variable.
                for t in &decl.type_params {
                    out.push((t.span, None));
                }
                for bound in &decl.bounds {
                    out.push((bound.var.span, None));
                }
                for field in &decl.fields {
                    collect_type(&field.ty, out);
                }
            }
            ItemKind::Enum(decl) => {
                for t in &decl.type_params {
                    out.push((t.span, None));
                }
                for bound in &decl.bounds {
                    out.push((bound.var.span, None));
                }
                for v in &decl.variants {
                    for field in &v.fields {
                        collect_type(&field.ty, out);
                    }
                }
            }
            ItemKind::Const(decl) => {
                if let Some(ty) = &decl.ty {
                    collect_type(ty, out);
                }
                collect_expr(&decl.value, out);
            }
            ItemKind::Error => {}
        }
    }
}

fn collect_fn(decl: &FnDecl<'_>, out: &mut Vec<Name>) {
    for t in &decl.type_params {
        out.push((t.span, None));
    }
    for param in &decl.params {
        if let Some(ty) = &param.ty {
            collect_type(ty, out);
        }
    }
    if let Some(ret) = &decl.ret {
        collect_type(ret, out);
    }
    // A bound's variable is a name; the bound's kind (`float`) is not.
    for bound in &decl.bounds {
        out.push((bound.var.span, None));
    }
    if let Some(body) = &decl.body {
        collect_block(body, out);
    }
}

fn collect_type(ty: &Type<'_>, out: &mut Vec<Name>) {
    match &ty.kind {
        // `_` is the unknown type, not a name.
        TypeKind::Qualified(qualified) => collect_type(&qualified.ty, out),
        TypeKind::Named("_") => {}
        TypeKind::Named(_) => out.push((ty.span, None)),
        TypeKind::Applied { name, args } => {
            out.push((name.span, None));
            for arg in args {
                match arg {
                    TypeArg::Dim(dim) => collect_dim(dim, out),
                    TypeArg::Type(inner) => collect_type(inner, out),
                }
            }
        }
        TypeKind::Tensor {
            elem,
            elem_span,
            dims,
        } => {
            if let Elem::Var(_) = elem {
                out.push((*elem_span, None));
            }
            for dim in dims.iter().flatten() {
                collect_dim(dim, out);
            }
        }
        TypeKind::Error => {}
    }
}

/// Every name in a dimension: a size's name, a rank variable's, and the names
/// inside arithmetic.
fn collect_dim(dim: &Dim<'_>, out: &mut Vec<Name>) {
    match &dim.kind {
        DimKind::Named(_) => out.push((dim.span, None)),
        DimKind::Rest(Some(name)) => out.push((name.span, None)),
        DimKind::Binary { lhs, rhs, .. } => {
            collect_dim(lhs, out);
            collect_dim(rhs, out);
        }
        DimKind::Fixed(_) | DimKind::Unknown | DimKind::Rest(None) => {}
    }
}

fn collect_block(block: &Block<'_>, out: &mut Vec<Name>) {
    for stmt in &block.stmts {
        collect_stmt(stmt, out);
    }
    if let Some(tail) = &block.tail {
        collect_expr(tail, out);
    }
}

fn collect_stmt(stmt: &Stmt<'_>, out: &mut Vec<Name>) {
    match &stmt.kind {
        StmtKind::Let { ty, value, .. } => {
            if let Some(ty) = ty {
                collect_type(ty, out);
            }
            collect_expr(value, out);
        }
        StmtKind::Assign { target, value } => {
            collect_expr(target, out);
            collect_expr(value, out);
        }
        StmtKind::Return(value) => {
            if let Some(value) = value {
                collect_expr(value, out);
            }
        }
        StmtKind::Expr(expr) => collect_expr(expr, out),
        StmtKind::For { iter, body, .. } => {
            collect_expr(iter, out);
            collect_block(body, out);
        }
        StmtKind::While { cond, body } => {
            collect_expr(cond, out);
            collect_block(body, out);
        }
        StmtKind::Error => {}
    }
}

fn collect_expr(expr: &Expr<'_>, out: &mut Vec<Name>) {
    match &expr.kind {
        ExprKind::Name(_) => out.push((expr.span, None)),
        ExprKind::Lit(_) | ExprKind::Error => {}
        ExprKind::Array(items) => items.iter().for_each(|e| collect_expr(e, out)),
        ExprKind::Map(entries) => {
            for (k, v) in entries {
                collect_expr(k, out);
                collect_expr(v, out);
            }
        }
        ExprKind::Paren(inner) => collect_expr(inner, out),
        ExprKind::Unary { operand, .. } => collect_expr(operand, out),
        ExprKind::Binary { lhs, rhs, .. } => {
            collect_expr(lhs, out);
            collect_expr(rhs, out);
        }
        ExprKind::Range { start, end } => {
            for side in [start, end].into_iter().flatten() {
                collect_expr(side, out);
            }
        }
        ExprKind::Call { callee, args } => {
            collect_expr(callee, out);
            args.iter().for_each(|a| collect_expr(&a.value, out));
        }
        ExprKind::Index { base, indices } => {
            collect_expr(base, out);
            indices.iter().for_each(|e| collect_expr(e, out));
        }
        ExprKind::Field { base, name } => {
            collect_expr(base, out);
            // Only `self.member` is resolved in this stage.
            if matches!(base.kind, ExprKind::Name("self")) {
                out.push((name.span, Some(base.span)));
            }
        }
        ExprKind::Grad { expr, wrt } => {
            collect_expr(expr, out);
            collect_expr(wrt, out);
        }
        ExprKind::If(if_expr) => {
            collect_expr(&if_expr.cond, out);
            collect_block(&if_expr.then_block, out);
            if let Some(else_branch) = &if_expr.else_branch {
                collect_expr(else_branch, out);
            }
        }
        ExprKind::Block(block) => collect_block(block, out),
        ExprKind::Match(m) => {
            collect_expr(&m.scrutinee, out);
            for arm in &m.arms {
                // A pattern's enum is a name used as a type; its variant is
                // looked up only once the enum resolved.
                if let efe_parser::PatternKind::Variant { enum_name, .. } = &arm.pattern.kind {
                    out.push((enum_name.span, None));
                }
                collect_expr(&arm.body, out);
            }
        }
        ExprKind::Interp(parts) => {
            for part in parts {
                if let efe_parser::InterpPart::Hole { expr, .. } = part {
                    collect_expr(expr, out);
                }
            }
        }
    }
}

/// Stage 3a (decision 75): every program that checks clean also lowers to
/// the IR, the IR passes the verifier, and it prints. A program with errors
/// at any stage is skipped. And no clean program needs `dim.unbound`: every
/// size it reads has a source (decision 80).
pub fn lowers(src: &str) {
    if let Some(module) = efe_ir::lower_source(src) {
        let broken = efe_ir::verify(&module);
        assert!(
            broken.is_empty(),
            "the IR of {src:?} breaks the verifier's rules: {broken:#?}"
        );
        let text = efe_ir::print(&module, src);
        assert!(
            !text.contains(" = dim.unbound "),
            "a size with no source in the IR of {src:?}:\n{text}"
        );
    }
}

//! Helpers shared by the integration tests, above all [`check_invariants`].

#![allow(dead_code)] // each test crate uses a different subset

use efe_check::dim::{Atom, Dim, Poly};
use efe_check::ty::{Dt, Rest, Ty};
use efe_check::{CheckErrorKind, CheckOutput, check, render_check_error, type_text};
use efe_parser::{
    Block, Expr, ExprKind, File, ItemKind, MemberKind, ParseOutput, Span, StmtKind, parse,
};
use efe_resolve::DefId;
use efe_resolve::{ResolveOutput, resolve};

/// Parses, resolves and checks `src`, which must parse and resolve cleanly;
/// checks every invariant.
pub fn checked(src: &str) -> (ParseOutput<'_>, ResolveOutput<'_>, CheckOutput) {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "test input must parse cleanly: {:#?}",
        parsed.diagnostics
    );
    let resolved = resolve(src, &parsed.file);
    assert!(
        resolved.diagnostics.is_empty(),
        "test input must resolve cleanly: {:#?}",
        resolved.diagnostics
    );
    let out = check(src, &parsed.file, &resolved);
    check_invariants(src, &parsed.file, &resolved, &out);
    (parsed, resolved, out)
}

/// One error: kind, message, the source under its span, label, hint.
pub type Found = (
    CheckErrorKind,
    String,
    String,
    Option<String>,
    Option<String>,
);

/// The errors of `src`.
pub fn errors(src: &str) -> Vec<Found> {
    let (_, _, out) = checked(src);
    out.diagnostics
        .iter()
        .map(|e| {
            (
                e.kind,
                e.message.clone(),
                src[e.span.range()].to_owned(),
                e.label.clone(),
                e.hint.clone(),
            )
        })
        .collect()
}

/// Asserts that `src` checks with no errors.
pub fn clean(src: &str) {
    let found = errors(src);
    assert!(found.is_empty(), "{found:#?}");
}

/// Asserts that `src` has exactly one error, and returns it.
pub fn one_error(src: &str) -> Found {
    let mut found = errors(src);
    assert_eq!(found.len(), 1, "{found:#?}");
    found.remove(0)
}

/// The type of the `nth` expression whose source is exactly `needle`.
pub fn type_of(src: &str, needle: &str, nth: usize) -> String {
    let (_, resolved, out) = checked(src);
    let mut hits = out
        .types
        .iter()
        .filter(|(span, _)| &src[span.range()] == needle);
    let (_, ty) = hits
        .nth(nth)
        .unwrap_or_else(|| panic!("no expression {needle:?} (occurrence {nth}) has a type"));
    type_text(ty, &resolved)
}

/// Every `let` and constant with its type, one per line: `x: tensor[f32; B]`.
pub fn lets(src: &str, file: &File<'_>, resolved: &ResolveOutput<'_>, out: &CheckOutput) -> String {
    let mut lines = Vec::new();
    let mut push = |name: &str, value: &Expr<'_>| {
        if let Some(ty) = out.type_at(value.span) {
            lines.push(format!("{name}: {}", type_text(ty, resolved)));
        }
    };
    for item in &file.items {
        match &item.kind {
            ItemKind::Const(c) => push(c.name.name, &c.value),
            ItemKind::Fn(f) => {
                if let Some(body) = &f.body {
                    let_values(body, &mut push);
                }
            }
            ItemKind::Layer(l) => {
                for m in &l.members {
                    if let MemberKind::Fn(f) = &m.kind {
                        if let Some(body) = &f.body {
                            let_values(body, &mut push);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let _ = src;
    lines.join("\n")
}

fn let_values<'e, 'a>(block: &'e Block<'a>, push: &mut impl FnMut(&str, &'e Expr<'a>)) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Let { name, value, .. } => {
                push(name.name, value);
                if let ExprKind::Block(b) = &value.kind {
                    let_values(b, push);
                }
            }
            StmtKind::For { body, .. } | StmtKind::While { body, .. } => let_values(body, push),
            StmtKind::Expr(e) => {
                if let ExprKind::If(i) = &e.kind {
                    let_values(&i.then_block, push);
                }
            }
            _ => {}
        }
    }
}

/// Checks the structural invariants of a check.
///
/// - **Types.** The table is sorted by span and has no repeats; every span is
///   in bounds; no type still holds an open inference variable.
/// - **Completeness.** An independent walk of the tree finds every
///   expression that is a value, and each has exactly one type. A call's
///   callee (a name or a method's field) and a pipe's right side are not
///   values; everything inside them that is, is.
/// - **Diagnostics** are sorted, in bounds, positioned right, and render with
///   their label.
pub fn check_invariants(
    src: &str,
    file: &File<'_>,
    resolved: &ResolveOutput<'_>,
    out: &CheckOutput,
) {
    lowers(src);
    let mut prev: Option<(usize, usize)> = None;
    for (span, ty) in &out.types {
        let key = (span.start, span.end);
        assert!(prev.is_none_or(|p| p < key), "types not sorted or repeated");
        prev = Some(key);
        assert!(span.end <= src.len() && span.start <= span.end);
        assert!(
            closed(ty),
            "a variable left in `{}`: {ty:?}",
            type_text(ty, resolved)
        );
        // Every id is the file's own: a library signature's never leaks.
        let n = resolved.defs.len();
        assert!(
            ids_in(ty).iter().all(|d| (d.0 as usize) < n),
            "an id from outside the file in {ty:?}"
        );
    }
    let mut values = Vec::new();
    for item in &file.items {
        match &item.kind {
            ItemKind::Const(c) => values_in(&c.value, &mut values),
            ItemKind::Fn(f) => {
                if let Some(body) = &f.body {
                    block_values(body, &mut values);
                }
            }
            ItemKind::Layer(l) => {
                for m in &l.members {
                    match &m.kind {
                        MemberKind::Fn(f) => {
                            if let Some(body) = &f.body {
                                block_values(body, &mut values);
                            }
                        }
                        // An initializer is a value too.
                        MemberKind::Param {
                            init: Some(init), ..
                        }
                        | MemberKind::Buffer {
                            init: Some(init), ..
                        } => {
                            values_in(init, &mut values);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    for span in values {
        assert!(
            out.type_at(span).is_some(),
            "the expression {:?} at {} has no type",
            &src[span.range()],
            span.start
        );
    }
    let lines = efe_resolve::LineIndex::new(src);
    let mut prev_start = 0;
    for e in &out.diagnostics {
        assert!(
            e.span.end <= src.len() && e.span.start <= e.span.end,
            "{e:?}"
        );
        assert!(prev_start <= e.span.start, "diagnostics not sorted");
        prev_start = e.span.start;
        assert_eq!((e.line, e.col), lines.position(e.span.start), "{e:?}");
        let report = render_check_error(src, e);
        assert!(report.starts_with("error: ") && report.contains('^'));
        if let Some(label) = &e.label {
            assert!(report.contains(label.as_str()), "label missing: {report}");
        }
    }
}

/// The spans of every value expression in `expr`, with a work list.
fn values_in(expr: &Expr<'_>, out: &mut Vec<Span>) {
    let mut work = vec![(expr, true)];
    while let Some((e, is_value)) = work.pop() {
        if is_value {
            out.push(e.span);
        }
        match &e.kind {
            ExprKind::Name(_) | ExprKind::Lit(_) | ExprKind::Error => {}
            ExprKind::Array(items) => work.extend(items.iter().map(|i| (i, true))),
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    work.push((k, true));
                    work.push((v, true));
                }
            }
            ExprKind::Paren(inner) => work.push((inner, true)),
            ExprKind::Unary { operand, .. } => work.push((operand, true)),
            ExprKind::Binary { op, lhs, rhs } => {
                work.push((lhs, true));
                if *op == efe_parser::BinaryOp::Pipe {
                    callee_parts(rhs, &mut work);
                } else {
                    work.push((rhs, true));
                }
            }
            ExprKind::Range { start, end } => {
                work.extend(start.iter().map(|b| (&**b, true)));
                work.extend(end.iter().map(|b| (&**b, true)));
            }
            ExprKind::Call { callee, args } => {
                callee_parts(callee, &mut work);
                work.extend(args.iter().map(|a| (&a.value, true)));
            }
            ExprKind::Index { base, indices } => {
                work.push((base, true));
                work.extend(indices.iter().map(|i| (i, true)));
            }
            ExprKind::Field { base, .. } => work.push((base, true)),
            ExprKind::Grad { expr, wrt } => {
                work.push((expr, true));
                work.push((wrt, true));
            }
            ExprKind::Interp(parts) => {
                for part in parts {
                    if let efe_parser::InterpPart::Hole { expr, .. } = part {
                        work.push((expr, true));
                    }
                }
            }
            ExprKind::If(i) => {
                work.push((&i.cond, true));
                let mut inner = Vec::new();
                block_values(&i.then_block, &mut inner);
                out.extend(inner);
                if let Some(e) = &i.else_branch {
                    work.push((e, true));
                }
            }
            ExprKind::Block(b) => {
                let mut inner = Vec::new();
                block_values(b, &mut inner);
                out.extend(inner);
            }
            ExprKind::Match(m) => {
                work.push((&m.scrutinee, true));
                work.extend(m.arms.iter().map(|a| (&a.body, true)));
            }
        }
    }
}

/// A callee is not a value, but a method's base and a call's arguments in a
/// pipe's right side are.
fn callee_parts<'e, 'a>(callee: &'e Expr<'a>, work: &mut Vec<(&'e Expr<'a>, bool)>) {
    match &callee.kind {
        ExprKind::Name(_) => {}
        ExprKind::Field { base, .. } => work.push((base, true)),
        ExprKind::Call { callee, args } => {
            callee_parts(callee, work);
            work.extend(args.iter().map(|a| (&a.value, true)));
        }
        _ => work.push((callee, true)),
    }
}

fn block_values(block: &Block<'_>, out: &mut Vec<Span>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Let { value, .. } => values_in(value, out),
            StmtKind::Assign { target, value } => {
                values_in(target, out);
                values_in(value, out);
            }
            StmtKind::Return(v) => {
                if let Some(v) = v {
                    values_in(v, out);
                }
            }
            StmtKind::Expr(e) => values_in(e, out),
            StmtKind::For { iter, body, .. } => {
                values_in(iter, out);
                block_values(body, out);
            }
            StmtKind::While { cond, body } => {
                values_in(cond, out);
                block_values(body, out);
            }
            StmtKind::Error => {}
        }
    }
    if let Some(tail) = &block.tail {
        values_in(tail, out);
    }
}

/// True if `ty` holds no variable the checker should have settled: no open
/// element type, and no size or rank renamed for one call.
fn closed(ty: &Ty) -> bool {
    match ty {
        Ty::Tensor(t) => {
            !matches!(t.dtype, Dt::Var(_))
                && !matches!(t.shape.rest, Some(Rest::Fresh(_)))
                && t.shape.prefix.iter().chain(&t.shape.suffix).all(dim_closed)
                && t.value.as_ref().is_none_or(poly_closed)
        }
        Ty::Struct { dims, args, .. } => dims.iter().all(dim_closed) && args.iter().all(closed),
        Ty::Enum { args, .. } | Ty::List { args } => args.iter().all(closed),
        // No type argument is left waiting for a typed position (decision
        // 171): one nothing fixed was reported, and reads as an error.
        Ty::Hole(_) => false,
        _ => true,
    }
}

fn dim_closed(d: &Dim) -> bool {
    d.poly().is_none_or(poly_closed)
}

fn poly_closed(p: &Poly) -> bool {
    p.atoms().all(|a| !matches!(a, Atom::Fresh(_)))
}

/// Every declaration id a type mentions.
fn ids_in(ty: &Ty) -> Vec<DefId> {
    let mut ids = Vec::new();
    let dim = |d: &Dim, ids: &mut Vec<DefId>| {
        if let Some(p) = d.poly() {
            ids.extend(p.atoms().filter_map(|a| match a {
                Atom::Name(d) => Some(d),
                Atom::Fresh(_) => None,
            }));
        }
    };
    match ty {
        Ty::Tensor(t) => {
            if let Dt::Param(d) = t.dtype {
                ids.push(d);
            }
            if let Some(Rest::Param(d)) = t.shape.rest {
                ids.push(d);
            }
            for d in t.shape.prefix.iter().chain(&t.shape.suffix) {
                dim(d, &mut ids);
            }
            if let Some(v) = &t.value {
                dim(&Dim::Known(v.clone()), &mut ids);
            }
        }
        Ty::Struct { def, dims, args } => {
            ids.push(*def);
            for d in dims {
                dim(d, &mut ids);
            }
            for a in args {
                ids.extend(ids_in(a));
            }
        }
        Ty::Enum { def, args } => {
            ids.push(*def);
            for a in args {
                ids.extend(ids_in(a));
            }
        }
        Ty::List { args } => {
            for a in args {
                ids.extend(ids_in(a));
            }
        }
        Ty::Param(def) => ids.push(*def),
        Ty::Layer { def, .. } => ids.push(*def),
        _ => {}
    }
    ids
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

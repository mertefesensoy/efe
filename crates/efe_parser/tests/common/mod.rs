//! Helpers shared by the integration tests, above all [`check_invariants`]: the
//! structural checks that must hold for every input, used by the targeted tests,
//! the sample test and the fuzz test alike.

#![allow(dead_code)] // each test crate uses a different subset

use efe_parser::{
    Block, Diagnostic, Dim, DimKind, Expr, ExprKind, File, FnDecl, ItemKind, MemberKind,
    ParseErrorKind, ParseOutput, Span, Stmt, StmtKind, Type, TypeArg, TypeKind, parse,
    render_diagnostic, to_sexpr,
};

/// Parses `src`, checks every invariant, and returns the output.
pub fn parsed(src: &str) -> ParseOutput<'_> {
    let out = parse(src);
    check_invariants(src, &out);
    out
}

/// The whole file as an S-expression, asserting there were no diagnostics.
pub fn sexpr(src: &str) -> String {
    let out = parsed(src);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics for {src:?}: {:#?}",
        out.diagnostics
    );
    to_sexpr(&out.file)
}

/// The S-expression of one expression, parsed as `let _e = <src>;` with no
/// diagnostics allowed.
pub fn expr(src: &str) -> String {
    let file = format!("let _e = {src};");
    strip_const(&sexpr(&file))
}

/// The S-expression of one expression, allowing diagnostics; returns them too.
pub fn expr_with_errors(src: &str) -> (String, Vec<Diagnostic>) {
    let file = format!("let _e = {src};");
    let out = parsed(&file);
    (strip_const(&to_sexpr(&out.file)), out.diagnostics)
}

fn strip_const(file: &str) -> String {
    file.strip_prefix("(file\n  (const _e ")
        .and_then(|rest| rest.strip_suffix("))"))
        .unwrap_or_else(|| panic!("not a single constant: {file}"))
        .to_owned()
}

/// The S-expression of a function body's statements, parsed as `fn t() { <src> }`
/// with no diagnostics allowed. Returns the `(block …)` part.
pub fn body(src: &str) -> String {
    let file = format!("fn t() {{ {src} }}");
    let full = sexpr(&file);
    let rest = full
        .strip_prefix("(file\n  (fn t ()")
        .and_then(|rest| rest.strip_suffix("))"))
        .unwrap_or_else(|| panic!("not a single function: {full}"));
    rest.trim_start().to_owned()
}

/// Each diagnostic as (message, the source it covers, hint).
pub fn diags(src: &str) -> Vec<(String, String, Option<String>)> {
    let out = parsed(src);
    out.diagnostics
        .iter()
        .map(|d| {
            let span = d.span();
            (
                d.message(),
                src.get(span.range()).unwrap_or("<bad span>").to_owned(),
                d.hint().map(|h| h.into_owned()),
            )
        })
        .collect()
}

/// The parse-error kinds of `src`, in order (lexing errors left out).
pub fn parse_error_kinds(src: &str) -> Vec<ParseErrorKind> {
    parsed(src)
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Parse(e) => Some(e.kind),
            Diagnostic::Lex(_) => None,
        })
        .collect()
}

/// Line and column of every char boundary, computed independently of the
/// toolchain: `\n`, lone `\r` and `\r\n` (once) end lines, a BOM at offset 0
/// takes no column, every other char takes one column.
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

/// Checks every structural invariant of a parse result.
///
/// Tree:
/// - every span is in bounds and on char boundaries, with `start <= end`;
/// - every parent span contains every child span;
/// - the file span is the whole source.
///
/// Diagnostics:
/// - sorted by span start, in bounds, on char boundaries;
/// - `line`/`col` match an independent recomputation for the span start;
/// - the lexing errors are exactly `efe_lexer::lex(src).errors`, in order: passed
///   through, none dropped, none duplicated;
/// - no two parse errors start at the same offset;
/// - every one renders with a caret line.
///
/// And `to_sexpr` handles the tree.
pub fn check_invariants(src: &str, out: &ParseOutput<'_>) {
    lowers(src);
    let mut walker = SpanCheck { src, nodes: 0 };
    walker.file(&out.file);

    let pos = positions(src);
    let mut prev_start = 0;
    let mut parse_starts = std::collections::HashSet::new();
    for d in &out.diagnostics {
        let span = d.span();
        assert!(
            span.start <= span.end && span.end <= src.len(),
            "{d:?} out of bounds in {src:?}"
        );
        assert!(
            src.is_char_boundary(span.start) && src.is_char_boundary(span.end),
            "{d:?} not on char boundaries in {src:?}"
        );
        assert!(
            prev_start <= span.start,
            "diagnostics out of order in {src:?}"
        );
        prev_start = span.start;
        assert_eq!(
            Some((d.line(), d.col())),
            pos[span.start],
            "line/col wrong for {d:?} in {src:?}"
        );
        if let Diagnostic::Parse(_) = d {
            assert!(
                parse_starts.insert(span.start),
                "two parse errors at offset {} in {src:?}: {:#?}",
                span.start,
                out.diagnostics
            );
        }
        let report = render_diagnostic(src, d);
        assert!(report.starts_with("error: ") && report.contains('^'));
    }

    let lexed: Vec<_> = out
        .diagnostics
        .iter()
        .filter_map(|d| match d {
            Diagnostic::Lex(e) => Some(*e),
            Diagnostic::Parse(_) => None,
        })
        .collect();
    assert_eq!(
        lexed,
        efe_lexer::lex(src).errors,
        "lexing errors not passed through exactly in {src:?}"
    );

    let _ = to_sexpr(&out.file);
}

/// Walks the tree, checking each node's span against the source and its parent.
struct SpanCheck<'s> {
    src: &'s str,
    nodes: usize,
}

impl SpanCheck<'_> {
    fn node(&mut self, parent: Span, child: Span, what: &str) {
        self.nodes += 1;
        let src = self.src;
        assert!(
            child.start <= child.end && child.end <= src.len(),
            "{what} span {child:?} out of bounds in {src:?}"
        );
        assert!(
            src.is_char_boundary(child.start) && src.is_char_boundary(child.end),
            "{what} span {child:?} not on char boundaries in {src:?}"
        );
        assert!(
            parent.contains(child),
            "{what} span {child:?} escapes its parent {parent:?} in {src:?}"
        );
    }

    fn file(&mut self, file: &File<'_>) {
        assert_eq!(file.span, Span::new(0, self.src.len()));
        for item in &file.items {
            self.node(file.span, item.span, "item");
            match &item.kind {
                ItemKind::Fn(decl) => self.fn_decl(item.span, decl),
                ItemKind::Layer(layer) => {
                    self.node(item.span, layer.name.span, "layer name");
                    for member in &layer.members {
                        self.node(item.span, member.span, "member");
                        match &member.kind {
                            MemberKind::Param { name, ty, init }
                            | MemberKind::Buffer { name, ty, init } => {
                                self.node(member.span, name.span, "field name");
                                self.ty(member.span, ty);
                                if let Some(init) = init {
                                    self.expr(member.span, init);
                                }
                            }
                            MemberKind::Fn(decl) => self.fn_decl(member.span, decl),
                        }
                    }
                }
                ItemKind::Struct(decl) => {
                    self.node(item.span, decl.name.span, "struct name");
                    for dim in &decl.dims {
                        self.node(item.span, dim.span, "struct dimension");
                    }
                    for t in &decl.type_params {
                        self.node(item.span, t.span, "type parameter");
                    }
                    for bound in &decl.bounds {
                        self.node(item.span, bound.span, "bound");
                        self.node(bound.span, bound.var.span, "bound variable");
                    }
                    for field in &decl.fields {
                        self.node(item.span, field.span, "field");
                        self.node(field.span, field.name.span, "field name");
                        self.ty(field.span, &field.ty);
                    }
                }
                ItemKind::Enum(decl) => {
                    self.node(item.span, decl.name.span, "enum name");
                    for t in &decl.type_params {
                        self.node(item.span, t.span, "type parameter");
                    }
                    for bound in &decl.bounds {
                        self.node(item.span, bound.span, "bound");
                        self.node(bound.span, bound.var.span, "bound variable");
                    }
                    for v in &decl.variants {
                        self.node(item.span, v.span, "variant");
                        self.node(v.span, v.name.span, "variant name");
                        for field in &v.fields {
                            self.node(v.span, field.span, "variant field");
                            self.node(field.span, field.name.span, "variant field name");
                            self.ty(field.span, &field.ty);
                        }
                    }
                }
                ItemKind::Const(decl) => {
                    self.node(item.span, decl.name.span, "const name");
                    if let Some(ty) = &decl.ty {
                        self.ty(item.span, ty);
                    }
                    self.expr(item.span, &decl.value);
                }
                ItemKind::Error => {}
            }
        }
    }

    fn fn_decl(&mut self, parent: Span, decl: &FnDecl<'_>) {
        self.node(parent, decl.name.span, "fn name");
        for t in &decl.type_params {
            self.node(parent, t.span, "type parameter");
        }
        for param in &decl.params {
            self.node(parent, param.span, "param");
            self.node(param.span, param.name.span, "param name");
            if let Some(ty) = &param.ty {
                self.ty(param.span, ty);
            }
        }
        if let Some(ret) = &decl.ret {
            self.ty(parent, ret);
        }
        for bound in &decl.bounds {
            self.node(parent, bound.span, "bound");
            self.node(bound.span, bound.var.span, "bound variable");
        }
        if let Some(body) = &decl.body {
            self.block(parent, body);
        }
    }

    fn ty(&mut self, parent: Span, ty: &Type<'_>) {
        self.node(parent, ty.span, "type");
        match &ty.kind {
            TypeKind::Tensor {
                elem_span, dims, ..
            } => {
                self.node(ty.span, *elem_span, "element type");
                let mut rests = 0;
                for dim in dims.iter().flatten() {
                    if matches!(dim.kind, DimKind::Rest(_)) {
                        rests += 1;
                    }
                    self.dim(ty.span, dim);
                }
                assert!(rests <= 1, "a shape with {rests} rests");
            }
            TypeKind::Applied { name, args } => {
                self.node(ty.span, name.span, "type name");
                for arg in args {
                    match arg {
                        TypeArg::Dim(dim) => {
                            assert!(
                                !matches!(dim.kind, DimKind::Rest(_)),
                                "a rest among dimension arguments"
                            );
                            self.dim(ty.span, dim);
                        }
                        TypeArg::Type(inner) => self.ty(ty.span, inner),
                    }
                }
            }
            TypeKind::Qualified(qualified) => {
                self.node(ty.span, qualified.module.span, "type qualifier");
                self.ty(ty.span, &qualified.ty);
            }
            TypeKind::Named(_) | TypeKind::Error => {}
        }
    }

    fn dim(&mut self, parent: Span, dim: &Dim<'_>) {
        self.node(parent, dim.span, "dim");
        match &dim.kind {
            DimKind::Rest(Some(name)) => self.node(dim.span, name.span, "rest name"),
            DimKind::Binary { lhs, rhs, .. } => {
                for operand in [lhs, rhs] {
                    assert!(
                        !matches!(operand.kind, DimKind::Unknown | DimKind::Rest(_)),
                        "`_` or a rest inside dimension arithmetic"
                    );
                    self.dim(dim.span, operand);
                }
            }
            DimKind::Named(_) | DimKind::Fixed(_) | DimKind::Unknown | DimKind::Rest(None) => {}
        }
    }

    fn block(&mut self, parent: Span, block: &Block<'_>) {
        self.node(parent, block.span, "block");
        for stmt in &block.stmts {
            self.stmt(block.span, stmt);
        }
        if let Some(tail) = &block.tail {
            self.expr(block.span, tail);
        }
    }

    fn stmt(&mut self, parent: Span, stmt: &Stmt<'_>) {
        self.node(parent, stmt.span, "stmt");
        let span = stmt.span;
        match &stmt.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                self.node(span, name.span, "let name");
                if let Some(ty) = ty {
                    self.ty(span, ty);
                }
                self.expr(span, value);
            }
            StmtKind::Assign { target, value } => {
                self.expr(span, target);
                self.expr(span, value);
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(span, value);
                }
            }
            StmtKind::Expr(expr) => self.expr(span, expr),
            StmtKind::For { var, iter, body } => {
                self.node(span, var.span, "loop variable");
                self.expr(span, iter);
                self.block(span, body);
            }
            StmtKind::While { cond, body } => {
                self.expr(span, cond);
                self.block(span, body);
            }
            StmtKind::Error => {}
        }
    }

    fn expr(&mut self, parent: Span, expr: &Expr<'_>) {
        self.node(parent, expr.span, "expr");
        let span = expr.span;
        match &expr.kind {
            ExprKind::Name(_) | ExprKind::Lit(_) | ExprKind::Error => {}
            ExprKind::Array(items) => {
                for item in items {
                    self.expr(span, item);
                }
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    self.expr(span, k);
                    self.expr(span, v);
                }
            }
            ExprKind::Paren(inner) => self.expr(span, inner),
            ExprKind::Unary { operand, .. } => self.expr(span, operand),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(span, lhs);
                self.expr(span, rhs);
            }
            ExprKind::Range { start, end } => {
                for side in [start, end].into_iter().flatten() {
                    self.expr(span, side);
                }
            }
            ExprKind::Call { callee, args } => {
                self.expr(span, callee);
                for arg in args {
                    self.node(span, arg.span, "arg");
                    if let Some(name) = arg.name {
                        self.node(arg.span, name.span, "arg name");
                    }
                    self.expr(arg.span, &arg.value);
                }
            }
            ExprKind::Index { base, indices } => {
                assert!(!indices.is_empty(), "Index without indices");
                self.expr(span, base);
                for index in indices {
                    self.expr(span, index);
                }
            }
            ExprKind::Field { base, name } => {
                self.expr(span, base);
                self.node(span, name.span, "field name");
            }
            ExprKind::Grad { expr, wrt } => {
                self.expr(span, expr);
                self.expr(span, wrt);
            }
            ExprKind::Interp(parts) => {
                for part in parts {
                    match part {
                        efe_parser::InterpPart::Text { span: at, .. } => {
                            self.node(span, *at, "text")
                        }
                        efe_parser::InterpPart::Hole { expr, spec } => {
                            self.expr(span, expr);
                            if let Some((_, at)) = spec {
                                self.node(span, *at, "spec");
                            }
                        }
                    }
                }
            }
            ExprKind::Match(m) => {
                self.expr(span, &m.scrutinee);
                for arm in &m.arms {
                    self.node(span, arm.span, "arm");
                    self.node(arm.span, arm.pattern.span, "pattern");
                    if let efe_parser::PatternKind::Variant {
                        enum_name,
                        variant,
                        fields,
                        ..
                    } = &arm.pattern.kind
                    {
                        self.node(arm.pattern.span, enum_name.span, "pattern enum");
                        self.node(arm.pattern.span, variant.span, "pattern variant");
                        for f in fields {
                            self.node(arm.pattern.span, f.span, "field pattern");
                            self.node(f.span, f.field.span, "field pattern name");
                            self.node(f.span, f.bind.span, "field pattern bind");
                        }
                    }
                    self.expr(arm.span, &arm.body);
                }
            }
            ExprKind::If(if_expr) => {
                self.expr(span, &if_expr.cond);
                self.block(span, &if_expr.then_block);
                if let Some(else_branch) = &if_expr.else_branch {
                    assert!(
                        matches!(
                            else_branch.kind,
                            ExprKind::If(_) | ExprKind::Block(_) | ExprKind::Error
                        ),
                        "else branch is neither if, block nor error"
                    );
                    self.expr(span, else_branch);
                }
            }
            ExprKind::Block(block) => {
                assert_eq!(
                    block.span, span,
                    "block expression span differs from its block"
                );
                self.block(span, block);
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

//! Lowering expressions.
//!
//! The operator tree (binary operators, pipes, prefix operators,
//! parentheses, calls with their arguments and a method's base, ranges,
//! fields, indices' bases and `grad`) is walked on a heap stack, as the
//! checker's `expr` does: a node's operands are lowered first, in source
//! order, then the node is applied to their values. Only what sits inside
//! brackets or blocks of its own (index items, array items, `if`, blocks,
//! the right side of a short-circuit) recurses, and the parser's nesting
//! limit bounds that.

use efe_check::ty::Ty;
use efe_parser::{Arg, BinaryOp, Expr, ExprKind, Lit, Span, UnaryOp};
use efe_resolve::{DefKind, ResolveOutput};

use super::func::{Bind, DimSource, Fb};
use crate::ir::{BinOp, Builtin, BuiltinOpt, CheckReason, Const, Logic, OpKind, UnOp, ValueId};
use crate::types::{self, RankClass};

impl<'a> Fb<'_, '_, 'a> {
    /// Lowers `e`; returns its value, or `None` if it left the region (a
    /// block in it returned).
    pub(crate) fn expr(&mut self, e: &Expr<'a>) -> Option<ValueId> {
        let mut tasks: Vec<(&Expr<'a>, bool)> = vec![(e, false)];
        let mut values: Vec<ValueId> = Vec::new();
        while let Some((node, apply)) = tasks.pop() {
            if apply {
                let v = self.apply(node, &mut values)?;
                values.push(v);
                continue;
            }
            // Operands are pushed last-first, so they are lowered in source
            // order and their values land on `values` in that order.
            match &node.kind {
                ExprKind::Binary { op, lhs, rhs } => {
                    tasks.push((node, true));
                    match op {
                        // The right side of `&&` and `||` may not run.
                        BinaryOp::And | BinaryOp::Or => {}
                        BinaryOp::Pipe => {
                            let (callee, args) = pipe_parts(rhs);
                            push_call_operands(&mut tasks, callee, args, self.cx.res);
                        }
                        _ => tasks.push((rhs, false)),
                    }
                    tasks.push((lhs, false));
                }
                // `-3` is a literal of its own.
                ExprKind::Unary {
                    op: UnaryOp::Neg,
                    operand,
                } if matches!(
                    operand.kind,
                    ExprKind::Lit(Lit::Int { .. } | Lit::Float { .. })
                ) =>
                {
                    let v = self.negative_literal(node, operand);
                    values.push(v);
                }
                ExprKind::Unary { operand, .. } => {
                    tasks.push((node, true));
                    tasks.push((operand, false));
                }
                // A parenthesized expression is its inner value.
                ExprKind::Paren(inner) => tasks.push((inner, false)),
                // `Shape.Empty`: a variant without fields, not a field.
                ExprKind::Field { name, .. } if self.cx.variant_at(name.span).is_some() => {
                    let v = self.enum_new(name.span, &[], Vec::new(), node.span);
                    values.push(v);
                }
                ExprKind::Field { name, .. }
                    if self.cx.res.qualified_value(name.span).is_some() =>
                {
                    values.push(self.name_at(name.span, node.span));
                }
                ExprKind::Index { base, .. } | ExprKind::Field { base, .. } => {
                    tasks.push((node, true));
                    tasks.push((base, false));
                }
                ExprKind::Range { start, end } if start.is_some() || end.is_some() => {
                    tasks.push((node, true));
                    if let Some(end) = end {
                        tasks.push((end, false));
                    }
                    if let Some(start) = start {
                        tasks.push((start, false));
                    }
                }
                ExprKind::Call { callee, args } => {
                    tasks.push((node, true));
                    push_call_operands(&mut tasks, callee, args, self.cx.res);
                }
                ExprKind::Grad { expr, wrt } => {
                    tasks.push((node, true));
                    tasks.push((wrt, false));
                    tasks.push((expr, false));
                }
                _ => {
                    let v = self.leaf(node)?;
                    values.push(v);
                }
            }
        }
        values.pop()
    }

    /// Applies an operator node to its operands' values, popped from
    /// `values`. A thin dispatcher: it is on the recursion path (through
    /// `logic` and `index_node`), so each case runs in a helper of its own.
    fn apply(&mut self, node: &Expr<'a>, values: &mut Vec<ValueId>) -> Option<ValueId> {
        match &node.kind {
            ExprKind::Binary {
                op: BinaryOp::And | BinaryOp::Or,
                ..
            } => {
                let l = pop(values);
                self.logic(node, l)
            }
            ExprKind::Index { .. } => {
                let b = pop(values);
                self.index_node(node, b)
            }
            _ => Some(self.apply_flat(node, values)),
        }
    }

    /// The operator nodes that don't recurse.
    #[inline(never)]
    fn apply_flat(&mut self, node: &Expr<'a>, values: &mut Vec<ValueId>) -> ValueId {
        let span = node.span;
        match &node.kind {
            ExprKind::Binary {
                op: BinaryOp::Pipe,
                rhs,
                ..
            } => {
                let (callee, args) = pipe_parts(rhs);
                let arg_values = pop_n(values, args.len());
                let base = call_receiver(callee, self.cx.res).map(|_| pop(values));
                let first = pop(values);
                self.call(callee, args, arg_values, base, Some(first), span)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let r = pop(values);
                let l = pop(values);
                self.binary(*op, l, r, lhs, rhs, span)
            }
            ExprKind::Unary { op, operand } => {
                let v = pop(values);
                let ty = self.ty_at(span);
                if let Ty::Layer { def, .. } = ty {
                    let t = self.ty_at(operand.span);
                    return self.layer_unary(def, v, t, span);
                }
                let op = match op {
                    UnaryOp::Neg => UnOp::Neg,
                    UnaryOp::Not => UnOp::Not,
                };
                self.emit(OpKind::Unary(op, v), ty, span)
            }
            ExprKind::Field { base, name } => {
                let b = pop(values);
                let base_ty = self.ty_at(base.span);
                let ty = self.ty_at(span);
                if matches!(base_ty, Ty::Tensor(_)) && name.name == "T" {
                    return self.emit(
                        OpKind::Builtin {
                            func: Builtin::Transpose,
                            args: vec![b],
                            options: Vec::new(),
                        },
                        ty,
                        span,
                    );
                }
                let index = self.cx.field_index(&base_ty, name.name);
                self.emit(
                    OpKind::Field {
                        base: b,
                        name: name.name.to_owned(),
                        index,
                    },
                    ty,
                    span,
                )
            }
            ExprKind::Range { start, end } => {
                let end = end.as_ref().map(|_| pop(values));
                let start = start.as_ref().map(|_| pop(values));
                self.emit(OpKind::Range { start, end }, Ty::Range, span)
            }
            ExprKind::Call { callee, args } => {
                let arg_values = pop_n(values, args.len());
                if let Some(at) = self.variant_callee(callee) {
                    return self.enum_new(at, args, arg_values, span);
                }
                let base = call_receiver(callee, self.cx.res).map(|_| pop(values));
                self.call(callee, args, arg_values, base, None, span)
            }
            ExprKind::Grad { .. } => {
                let wrt = pop(values);
                let loss = pop(values);
                self.tape = true;
                let ty = self.ty_at(span);
                self.emit(OpKind::Grad { loss, wrt }, ty, span)
            }
            _ => self.unit(span),
        }
    }

    /// The span of the variant a callee names (`Shape.Circle`), if it is one.
    fn variant_callee(&self, callee: &Expr<'a>) -> Option<Span> {
        match &callee.kind {
            ExprKind::Field { name, .. } if self.cx.variant_at(name.span).is_some() => {
                Some(name.span)
            }
            _ => None,
        }
    }

    /// `Shape.Circle(r: …)` or `Shape.Empty`: the variant named at `at`, its
    /// fields paired by label in declared order (the checker made sure each
    /// is given once).
    #[inline(never)]
    fn enum_new(
        &mut self,
        at: Span,
        args: &[Arg<'a>],
        values: Vec<ValueId>,
        span: Span,
    ) -> ValueId {
        let Some((def, variant, layout)) = self.cx.variant_at(at) else {
            return self.unit(span);
        };
        let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        let declared: Vec<Ty> = layout.fields.iter().map(|f| f.ty.clone()).collect();
        let fields = pair(&names, None, args, &values);
        let ty = self.cx.enum_ty_at(span, def, &self.scope);
        // Each field against its declared type, the enum's arguments in
        // place of its type parameters (Stage G3b2, decision 192).
        let params = self.cx.type_params_of(def);
        let type_args = match &ty {
            Ty::Enum { args, .. } => args.clone(),
            _ => Vec::new(),
        };
        let fields = fields
            .into_iter()
            .zip(&declared)
            .map(|(v, d)| {
                let want = types::subst_params(d, &params, &type_args);
                // A field declared as a bare type parameter is checked by
                // its construction only as the parameter, which any value
                // is: here it is checked as what the context fixed.
                let wanted = types::carries(&want) || matches!(d, Ty::Param(_));
                // Declared with a type parameter, the value is an item of
                // the enum, as a list's is of the list (decision 265).
                let mut named = Vec::new();
                types::params_in(d, &mut named);
                let reason = if named.is_empty() {
                    CheckReason::Field
                } else {
                    CheckReason::Item
                };
                self.boundary_if(v, &want, reason, span, wanted)
            })
            .collect();
        self.emit(
            OpKind::EnumNew {
                def,
                variant,
                fields,
            },
            ty,
            span,
        )
    }

    /// `x[i, a..b]`: the items recurse.
    #[inline(never)]
    fn index_node(&mut self, node: &Expr<'a>, base: ValueId) -> Option<ValueId> {
        let ExprKind::Index { indices, .. } = &node.kind else {
            return None;
        };
        let mut items = Vec::with_capacity(indices.len());
        for item in indices {
            items.push(self.expr(item)?);
        }
        Some(self.index_finish(node.span, base, items))
    }

    #[inline(never)]
    fn index_finish(&mut self, span: Span, base: ValueId, indices: Vec<ValueId>) -> ValueId {
        let ty = self.ty_at(span);
        self.emit(OpKind::Index { base, indices }, ty, span)
    }

    /// An expression that is not an operator node. A thin dispatcher: blocks,
    /// `if` and arrays recurse.
    fn leaf(&mut self, e: &Expr<'a>) -> Option<ValueId> {
        match &e.kind {
            ExprKind::Array(items) => self.array(items, e.span),
            ExprKind::Map(entries) => self.map_lit(entries, e.span),
            ExprKind::If(ie) => self.if_expr(ie, e.span, false),
            ExprKind::Match(m) => self.match_expr(m, e.span, false),
            ExprKind::Block(b) => self.block_value(b, e.span),
            ExprKind::Interp(parts) => self.interp(parts, e.span),
            _ => Some(self.flat_leaf(e)),
        }
    }

    /// Names, literals and `..`.
    #[inline(never)]
    fn flat_leaf(&mut self, e: &Expr<'a>) -> ValueId {
        let span = e.span;
        match &e.kind {
            ExprKind::Name(_) => self.name(span),
            ExprKind::Lit(lit) => self.literal(lit, span),
            ExprKind::Range { .. } => self.emit(
                OpKind::Range {
                    start: None,
                    end: None,
                },
                Ty::Range,
                span,
            ),
            // Error nodes don't reach a clean file; operator nodes never
            // reach here.
            _ => self.unit(span),
        }
    }

    /// `f"…"` (decisions 110 and 112): each part as a `str`, joined left to
    /// right with `add`, so the text is built by appends in place (decision
    /// 106). Text is a constant; a hole is its value when that is a `str`
    /// with no spec, else `format %v, %spec` (the spec `""` when none:
    /// `print`'s text of any value). An empty string is `""`.
    #[inline(never)]
    fn interp(&mut self, parts: &[efe_parser::InterpPart<'a>], span: Span) -> Option<ValueId> {
        let mut acc: Option<ValueId> = None;
        for part in parts {
            let v = match part {
                efe_parser::InterpPart::Text { raw, span } => {
                    let text = efe_lexer::unescape_fstr(raw).into_owned();
                    self.emit(OpKind::Const(Const::Str(text)), Ty::Str, *span)
                }
                efe_parser::InterpPart::Hole { expr, spec } => {
                    let v = self.expr(expr)?;
                    self.hole_text(v, expr, *spec)
                }
            };
            acc = Some(match acc {
                None => v,
                Some(a) => self.emit(OpKind::Binary(BinOp::Add, a, v), Ty::Str, span),
            });
        }
        Some(
            acc.unwrap_or_else(|| {
                self.emit(OpKind::Const(Const::Str(String::new())), Ty::Str, span)
            }),
        )
    }

    /// A hole's value as text: itself when it is a `str` with no spec, else
    /// `format` with its spec.
    #[inline(never)]
    fn hole_text(&mut self, v: ValueId, expr: &Expr<'a>, spec: Option<(&'a str, Span)>) -> ValueId {
        if spec.is_none() && matches!(self.ty_at(expr.span), Ty::Str) {
            return v;
        }
        let (text, at) = spec.map_or(("", expr.span), |(s, at)| (s, at));
        let s = self.emit(OpKind::Const(Const::Str(text.to_owned())), Ty::Str, at);
        self.emit(
            OpKind::Builtin {
                func: Builtin::Format,
                args: vec![v, s],
                options: Vec::new(),
            },
            Ty::Str,
            at,
        )
    }

    #[inline(never)]
    /// `[k: v, …]` (Stage G3c): keys and values, each one whose type isn't
    /// fully known checked against the type its context fixed, since the map
    /// is stamped with it (decision 204), then `map.new`.
    fn map_lit(&mut self, entries: &[(Expr<'a>, Expr<'a>)], span: Span) -> Option<ValueId> {
        let mut values = Vec::with_capacity(entries.len() * 2);
        for (k, v) in entries {
            values.push(self.expr(k)?);
            values.push(self.expr(v)?);
        }
        Some(self.map_finish(values, span))
    }

    #[inline(never)]
    fn map_finish(&mut self, values: Vec<ValueId>, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        let (k, v) = ty
            .map_args()
            .map_or((Ty::Unknown, Ty::Unknown), |(k, v)| (k.clone(), v.clone()));
        let values = values
            .into_iter()
            .enumerate()
            .map(|(i, x)| {
                let want = if i % 2 == 0 { &k } else { &v };
                self.item(x, want, span)
            })
            .collect();
        self.emit(OpKind::MapNew(values), ty, span)
    }

    fn array(&mut self, items: &[Expr<'a>], span: Span) -> Option<ValueId> {
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            values.push(self.expr(item)?);
        }
        Some(self.array_finish(values, span))
    }

    #[inline(never)]
    fn array_finish(&mut self, values: Vec<ValueId>, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        // A list by its items or its context, as the checker decided
        // (decision 160).
        if let Ty::List { args } = &ty {
            // An item whose type isn't fully known, against the element
            // type the context fixed: the list is stamped with it (Stage
            // G3b2, decision 193).
            let elem = args.first().cloned().unwrap_or(Ty::Unknown);
            let values = values
                .into_iter()
                .map(|v| self.item(v, &elem, span))
                .collect();
            return self.emit(OpKind::ListNew(values), ty, span);
        }
        self.emit(OpKind::Array(values), ty, span)
    }

    #[inline(never)]
    fn block_value(&mut self, b: &efe_parser::Block<'a>, span: Span) -> Option<ValueId> {
        match self.block(b, false)? {
            Some(v) => Some(v),
            None => Some(self.unit(span)),
        }
    }

    // ----- Names and literals -----

    /// A name used as a value.
    #[inline(never)]
    fn name(&mut self, span: Span) -> ValueId {
        self.name_at(span, span)
    }

    fn name_at(&mut self, at: Span, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        let Some(def) = self.cx.use_def(at) else {
            return self.unit(span);
        };
        match self.cx.kind(def) {
            DefKind::Local { .. }
            | DefKind::Param { .. }
            | DefKind::SelfParam { .. }
            | DefKind::LoopVar => match self.env.get(&def).copied() {
                // An adaptive local takes each typed use's type; a weak use
                // keeps it weak (decision 128).
                Some(Bind::Value(v)) if self.cx.adaptive.contains(&def) => match &ty {
                    Ty::Tensor(t) if !types::weak_or_unknown(t.dtype) => {
                        self.emit(OpKind::Adapt(v), super::strip_value(&ty), span)
                    }
                    // `let a = 9; sqrt(a)`: a whole number where a float is
                    // wanted is a float (decision 267).
                    _ if types::weak_float(&ty) && !types::weak_float(&self.ty_of(v)) => {
                        self.emit(OpKind::Adapt(v), super::strip_value(&ty), span)
                    }
                    _ => v,
                },
                Some(Bind::Value(v)) => v,
                Some(Bind::Slot(s)) => {
                    self.emit(OpKind::LocalGet(s), super::strip_value(&ty), span)
                }
                None => self.unit(span),
            },
            DefKind::Const => match self.cx.global_ids.get(&def) {
                Some(g) => self.emit(OpKind::GlobalGet(*g), ty, span),
                None => self.unit(span),
            },
            DefKind::DimVar { .. } => self.read_dim(def, ty, span),
            _ => self.unit(span),
        }
    }

    /// A size read as a number, as type `ty`: from the argument that binds
    /// it, or an op that raises a runtime error when nothing does.
    pub(crate) fn read_dim(&mut self, def: efe_resolve::DefId, ty: Ty, span: Span) -> ValueId {
        match self.dims.get(&def).cloned() {
            Some(DimSource::Axis {
                root,
                root_ty,
                path,
                axis,
            }) => self.read_at(root, root_ty, &path, axis, ty, span),
            // An initializer's `i64` parameter. A weak use (no context typed
            // it) takes it as it is: a size is an integer, and a weak one
            // is an `i64` unless it meets another type.
            Some(DimSource::Value(v)) => {
                let weak = matches!(&ty, Ty::Tensor(t) if types::weak_or_unknown(t.dtype));
                if types::weak_float(&ty) {
                    self.emit(OpKind::Adapt(v), ty, span)
                } else if weak || same_dtype(&self.ty_of(v), &ty) {
                    v
                } else {
                    self.emit(OpKind::Convert(v), ty, span)
                }
            }
            None => {
                let layer = self
                    .layer
                    .map_or_else(String::new, |l| self.cx.name(l).to_owned());
                self.emit(
                    OpKind::DimUnbound {
                        name: self.cx.name(def).to_owned(),
                        layer,
                    },
                    ty,
                    span,
                )
            }
        }
    }

    #[inline(never)]
    /// Dimension `axis` of the tensor reached from `root` (of type
    /// `root_ty`) through the field indices `path`, as type `ty`.
    pub(crate) fn read_at(
        &mut self,
        root: ValueId,
        root_ty: Ty,
        path: &[u32],
        axis: i64,
        ty: Ty,
        span: Span,
    ) -> ValueId {
        let mut v = root;
        let mut t = root_ty;
        for &index in path {
            let (name, ft) = self
                .cx
                .field_info(&t, index)
                .unwrap_or_else(|| ("?".to_owned(), Ty::Unknown));
            v = self.emit(
                OpKind::Field {
                    base: v,
                    name,
                    index: Some(index),
                },
                ft.clone(),
                span,
            );
            t = ft;
        }
        self.emit(OpKind::Dim { value: v, axis }, ty, span)
    }

    fn literal(&mut self, lit: &Lit<'a>, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        let c = match lit {
            Lit::Int { digits, .. } => Const::Int(parse_int(digits)),
            Lit::Float { digits, .. } => Const::Float(digits.replace('_', "")),
            Lit::Str(raw) => Const::Str(efe_lexer::unescape(raw).into_owned()),
            Lit::Bool(b) => Const::Bool(*b),
        };
        self.emit(OpKind::Const(c), ty, span)
    }

    /// `-3` or `-1e9`: one literal, so that `-8_i4` fits its type.
    #[inline(never)]
    fn negative_literal(&mut self, node: &Expr<'a>, operand: &Expr<'a>) -> ValueId {
        let ty = self.ty_at(node.span);
        let c = match &operand.kind {
            ExprKind::Lit(Lit::Int { digits, .. }) => {
                Const::Int(parse_int(digits).saturating_neg())
            }
            ExprKind::Lit(Lit::Float { digits, .. }) => {
                Const::Float(format!("-{}", digits.replace('_', "")))
            }
            _ => Const::Int(0),
        };
        self.emit(OpKind::Const(c), ty, node.span)
    }

    // ----- Operators -----

    fn binary(
        &mut self,
        op: BinaryOp,
        l: ValueId,
        r: ValueId,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
        span: Span,
    ) -> ValueId {
        let ty = self.ty_at(span);
        let op = match op {
            BinaryOp::Add => BinOp::Add,
            BinaryOp::Sub => BinOp::Sub,
            BinaryOp::Mul | BinaryOp::ElemMul => BinOp::Mul,
            BinaryOp::Div => BinOp::Div,
            BinaryOp::Rem => BinOp::Rem,
            BinaryOp::Pow => BinOp::Pow,
            BinaryOp::MatMul => BinOp::MatMul,
            BinaryOp::Eq => BinOp::Eq,
            BinaryOp::Ne => BinOp::Ne,
            BinaryOp::Lt => BinOp::Lt,
            BinaryOp::Gt => BinOp::Gt,
            BinaryOp::Le => BinOp::Le,
            BinaryOp::Ge => BinOp::Ge,
            BinaryOp::And => BinOp::And,
            BinaryOp::Or => BinOp::Or,
            BinaryOp::BitAnd => BinOp::BitAnd,
            BinaryOp::BitOr => BinOp::BitOr,
            BinaryOp::BitXor => BinOp::BitXor,
            BinaryOp::Shl => BinOp::Shl,
            BinaryOp::Shr => BinOp::Shr,
            BinaryOp::Pipe => BinOp::Add,
        };
        if let Ty::Layer { def, .. } = ty {
            let (lt, rt) = (self.ty_at(lhs.span), self.ty_at(rhs.span));
            return self.layer_binary(def, op, (l, lt), (r, rt), span);
        }
        self.emit(OpKind::Binary(op, l, r), ty, span)
    }

    /// `a && b` and `a || b`: the left side decides (decision 74). A scalar
    /// short-circuits into an `if`; a tensor is elementwise; a left side of
    /// unknown rank decides when the program runs. On the recursion path, so
    /// the work before and after the right side runs in helpers.
    #[inline(never)]
    fn logic(&mut self, node: &Expr<'a>, l: ValueId) -> Option<ValueId> {
        let ExprKind::Binary { op, lhs, rhs } = &node.kind else {
            return None;
        };
        let and = *op == BinaryOp::And;
        match self.rank_at(lhs.span) {
            RankClass::Tensor => {
                let r = self.expr(rhs)?;
                Some(self.logic_elementwise(and, l, r, node.span))
            }
            RankClass::Scalar => {
                let right = self.rhs_region(rhs, true);
                Some(self.logic_if(and, l, right, node.span))
            }
            RankClass::Unknown => {
                let right = self.rhs_region(rhs, false);
                Some(self.logic_then(and, l, right, node.span))
            }
        }
    }

    #[inline(never)]
    fn rank_at(&self, span: Span) -> RankClass {
        types::rank_class(&self.ty_at(span))
    }

    /// The right side of a short-circuit in a region of its own, yielding
    /// its value (checked to be a scalar `bool` beside a scalar left side).
    fn rhs_region(&mut self, rhs: &Expr<'a>, scalar: bool) -> crate::ir::Region {
        self.begin();
        if let Some(r) = self.expr(rhs) {
            self.yield_rhs(r, rhs.span, scalar);
        }
        self.end()
    }

    #[inline(never)]
    fn yield_rhs(&mut self, r: ValueId, span: Span, scalar: bool) {
        let r = if scalar {
            self.scalar_logic(r, span)
        } else {
            r
        };
        self.emit(OpKind::Yield(Some(r)), types::unit(), span);
    }

    #[inline(never)]
    fn logic_elementwise(&mut self, and: bool, l: ValueId, r: ValueId, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        let op = if and { BinOp::And } else { BinOp::Or };
        self.emit(OpKind::Binary(op, l, r), ty, span)
    }

    /// `if l { right } else { false }` for `&&`, `if l { true } else { right }`
    /// for `||`.
    #[inline(never)]
    fn logic_if(&mut self, and: bool, l: ValueId, right: crate::ir::Region, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        self.begin();
        let c = self.emit(
            OpKind::Const(Const::Bool(!and)),
            types::scalar("bool"),
            span,
        );
        self.emit(OpKind::Yield(Some(c)), types::unit(), span);
        let fixed = self.end();
        let (then_region, else_region) = if and { (right, fixed) } else { (fixed, right) };
        self.emit(
            OpKind::If {
                cond: l,
                then_region,
                else_region,
            },
            ty,
            span,
        )
    }

    #[inline(never)]
    fn logic_then(&mut self, and: bool, l: ValueId, rhs: crate::ir::Region, span: Span) -> ValueId {
        let ty = self.ty_at(span);
        let op = if and { Logic::And } else { Logic::Or };
        self.emit(OpKind::LogicThen { op, lhs: l, rhs }, ty, span)
    }

    /// The right side of a scalar short-circuit: checked to be a scalar
    /// `bool` unless its type says so. It becomes the value of the whole, so
    /// an unknown element type counts as much as an unknown rank.
    fn scalar_logic(&mut self, r: ValueId, span: Span) -> ValueId {
        if !types::needs_check(&self.ty_of(r), &types::scalar("bool")) {
            return r;
        }
        self.emit(
            OpKind::Check {
                value: r,
                reason: CheckReason::ScalarLogic,
            },
            types::scalar("bool"),
            span,
        )
    }

    // ----- Calls -----

    /// A call, once its operands are lowered: `first` is a pipe's input,
    /// `base` a method's receiver, `arg_values` the arguments in source
    /// order.
    #[inline(never)]
    fn call(
        &mut self,
        callee: &Expr<'a>,
        args: &[Arg<'a>],
        arg_values: Vec<ValueId>,
        base: Option<ValueId>,
        first: Option<ValueId>,
        span: Span,
    ) -> ValueId {
        let member;
        let callee = match &callee.kind {
            ExprKind::Field { name, .. } if self.cx.res.qualified_value(name.span).is_some() => {
                member = Expr {
                    kind: ExprKind::Name(name.name),
                    span: name.span,
                };
                &member
            }
            _ => callee,
        };
        let ty = self.ty_at(span);
        match &callee.kind {
            ExprKind::Field {
                base: base_expr,
                name,
            } => {
                let receiver = base.unwrap_or_else(|| self.unit(span));
                let base_ty = self.ty_at(base_expr.span);
                let method = match &base_ty {
                    Ty::Layer { def, .. } => {
                        self.cx.layer_layout(*def).and_then(|l| l.method(name.name))
                    }
                    _ => None,
                };
                match method {
                    Some(func) => {
                        let names = self.param_names(func, true);
                        let mut ordered = vec![receiver];
                        ordered.extend(pair(&names, first, args, &arg_values));
                        // A layer's method, as a function (Stage G3b2).
                        let def = self
                            .cx
                            .fn_ids
                            .iter()
                            .find(|(_, f)| **f == func)
                            .map(|(d, _)| *d);
                        self.call_fn(def, func, ordered, ty, span)
                    }
                    None => {
                        let mut labelled: Vec<(Option<String>, ValueId)> =
                            first.map(|f| (None, f)).into_iter().collect();
                        labelled.extend(
                            args.iter()
                                .zip(&arg_values)
                                .map(|(a, v)| (a.name.map(|n| n.name.to_owned()), *v)),
                        );
                        self.emit(
                            OpKind::CallMethod {
                                base: receiver,
                                name: name.name.to_owned(),
                                args: labelled,
                            },
                            ty,
                            span,
                        )
                    }
                }
            }
            ExprKind::Name(name) => {
                let Some(def) = self.cx.use_def(callee.span) else {
                    return self.unit(span);
                };
                match self.cx.kind(def) {
                    DefKind::Fn => {
                        let Some(&func) = self.cx.fn_ids.get(&def) else {
                            return self.unit(span);
                        };
                        let names = self.param_names(func, false);
                        let ordered = pair(&names, first, args, &arg_values);
                        self.call_fn(Some(def), func, ordered, ty, span)
                    }
                    DefKind::Struct => {
                        let names: Vec<String> = self
                            .cx
                            .struct_layout(def)
                            .map(|s| s.fields.iter().map(|f| f.name.clone()).collect())
                            .unwrap_or_default();
                        let names: Vec<&str> = names.iter().map(String::as_str).collect();
                        let fields = pair(&names, first, args, &arg_values);
                        // Each field against its declared type (Stage
                        // G3b2, decision 192).
                        let declared: Vec<Option<Ty>> = self
                            .cx
                            .struct_layout(def)
                            .map(|s| s.fields.iter().map(|f| Some(f.ty.clone())).collect())
                            .unwrap_or_default();
                        // The struct's own sizes are unknown here:
                        // `struct.new` checks them, with one binding for
                        // every field (decision 253).
                        let dims: Vec<efe_resolve::DefId> = self
                            .cx
                            .struct_layout(def)
                            .map(|s| s.dims.clone())
                            .unwrap_or_default();
                        let wants: Vec<Option<Ty>> = names
                            .iter()
                            .map(|n| self.cx.field_type(&ty, n))
                            .map(|t| t.map(|t| types::forget(&t, &dims)))
                            .collect();
                        let fields = fields
                            .into_iter()
                            .zip(wants)
                            .enumerate()
                            .map(|(i, (v, want))| match want {
                                Some(w) => {
                                    let named = declared
                                        .get(i)
                                        .and_then(Option::as_ref)
                                        .is_some_and(|d| matches!(d, Ty::Param(_)));
                                    let wanted = types::carries(&w) || named;
                                    self.boundary_if(v, &w, CheckReason::Field, span, wanted)
                                }
                                None => v,
                            })
                            .collect();
                        self.emit(OpKind::StructNew { def, fields }, ty, span)
                    }
                    DefKind::Layer => self.construct(def, args, &arg_values, span),
                    DefKind::BuiltinType | DefKind::DtypeVar { .. } => {
                        let x = first.or_else(|| arg_values.first().copied());
                        match x {
                            // `str(x)` of a type variable's, an enum's or a
                            // struct's value: formatted as `f"{x}"` does
                            // (decisions 175 and 177), so a backend
                            // specializing `T` keeps one meaning.
                            Some(x)
                                if matches!(ty, Ty::Str)
                                    && args.first().is_some_and(|a| {
                                        matches!(
                                            self.ty_at(a.value.span),
                                            Ty::Param(_)
                                                | Ty::Enum { .. }
                                                | Ty::Struct { .. }
                                                | Ty::List { .. }
                                                | Ty::Map { .. }
                                        )
                                    }) =>
                            {
                                let none = self.emit(
                                    OpKind::Const(Const::Str(String::new())),
                                    Ty::Str,
                                    span,
                                );
                                self.emit(
                                    OpKind::Builtin {
                                        func: Builtin::Format,
                                        args: vec![x, none],
                                        options: Vec::new(),
                                    },
                                    Ty::Str,
                                    span,
                                )
                            }
                            Some(x) => self.emit(OpKind::Convert(x), ty, span),
                            None => self.unit(span),
                        }
                    }
                    DefKind::BuiltinFn => self.builtin(name, args, arg_values, first, span),
                    _ => self.unit(span),
                }
            }
            _ => self.unit(span),
        }
    }

    /// A call of function `def`, its arguments in parameter order, of static
    /// type `ty`: a `check.call` first where one is needed, and a `check` of a
    /// result only its context gives a type.
    #[inline(never)]
    fn call_fn(
        &mut self,
        def: Option<efe_resolve::DefId>,
        func: crate::ir::FuncId,
        args: Vec<ValueId>,
        ty: Ty,
        span: Span,
    ) -> ValueId {
        let decl = def.and_then(|d| self.cx.fn_decls.get(&d).copied());
        let Some(decl) = decl else {
            return self.emit(OpKind::Call { func, args }, ty, span);
        };
        let wants: Vec<Ty> = decl
            .params
            .iter()
            .map(|p| p.ty.as_ref().map_or(Ty::Unknown, |t| self.cx.annotation(t)))
            .collect();
        let bounded: Vec<efe_resolve::DefId> = decl
            .bounds
            .iter()
            .filter(|b| !b.kind.on_types())
            .filter_map(|b| self.cx.use_def(b.var.span))
            .collect();
        self.check_call(&wants, &bounded, func, &args, span);
        // `let n: i64 = cast(u)` with `fn cast[type T](x) -> T`: no argument
        // says what `T` is, so the call doesn't either. A body gives such a
        // value only from one of unknown type, or none (`fn fresh[type T]() ->
        // list[T]`).
        let mut met = Vec::new();
        for want in &wants {
            types::params_in(want, &mut met);
        }
        let ret = decl
            .ret
            .as_ref()
            .map_or(Ty::Unit, |t| self.cx.annotation(t));
        let certain = types::without_free(&ret, &ty, &met);
        let v = self.emit(OpKind::Call { func, args }, certain, span);
        self.boundary_if(v, &ty, CheckReason::Annotation, span, true)
    }

    /// A `check.call` before a call of a function with parameters of types
    /// `wants` (Stage G3b2, decisions 192 and 195), when an argument's type
    /// isn't fully known statically and its parameter's type carries something
    /// it may get wrong: a list's element type, a generic type's arguments or
    /// a type variable, one of element types included when it is `bounded`.
    /// Two arguments that meet one type variable are checked where either
    /// leaves an element type or a rank open, since both must have one type;
    /// sizes may differ, so an open one matters only where the first argument,
    /// which gives the variable its static type, knows it. A call of typed
    /// values emits nothing.
    fn check_call(
        &mut self,
        wants: &[Ty],
        bounded: &[efe_resolve::DefId],
        func: crate::ir::FuncId,
        args: &[ValueId],
        span: Span,
    ) {
        let mut bound: Vec<(efe_resolve::DefId, Ty)> = Vec::new();
        let mut needed = false;
        for (a, want) in args.iter().zip(wants) {
            let got = self.ty_of(*a);
            needed |= types::carries(want) && types::needs_check(&got, want);
            // `where E: float`, met by an element type nothing here knows
            // (decision 255).
            needed |= types::meets_bound(&got, want, bounded);
            types::bind_params(
                want,
                &got,
                &mut |p, t| match bound.iter().find(|(q, _)| *q == p) {
                    Some((_, first)) => {
                        needed |= types::open_kind(t)
                            || types::open_kind(first)
                            || types::needs_check(t, first);
                    }
                    None => bound.push((p, t.clone())),
                },
            );
        }
        if needed {
            self.emit(
                OpKind::CheckCall {
                    func,
                    args: args.to_vec(),
                },
                types::unit(),
                span,
            );
        }
    }

    /// A function's parameter names, without `self` for a method.
    fn param_names(&self, func: crate::ir::FuncId, method: bool) -> Vec<&'a str> {
        let decl = self
            .cx
            .fn_ids
            .iter()
            .find(|(_, f)| **f == func)
            .and_then(|(d, _)| self.cx.fn_decls.get(d));
        let Some(decl) = decl else {
            return Vec::new();
        };
        let skip = usize::from(method);
        decl.params.iter().skip(skip).map(|p| p.name.name).collect()
    }

    /// A built-in call: `print`, `norm` of a layer, or a built-in op with its
    /// arguments in parameter order and its named options.
    #[inline(never)]
    fn builtin(
        &mut self,
        name: &str,
        args: &[Arg<'a>],
        arg_values: Vec<ValueId>,
        first: Option<ValueId>,
        span: Span,
    ) -> ValueId {
        let ty = self.ty_at(span);
        if name == "print" {
            let mut items: Vec<(Option<String>, ValueId)> =
                first.map(|f| (None, f)).into_iter().collect();
            items.extend(
                args.iter()
                    .zip(&arg_values)
                    .map(|(a, v)| (a.name.map(|n| n.name.to_owned()), *v)),
            );
            return self.emit(OpKind::Print(items), ty, span);
        }
        let Some(func) = Builtin::from_name(name) else {
            return self.unit(span);
        };
        // Named options apart; the rest by parameter.
        let mut plain_args: Vec<&Arg<'a>> = Vec::new();
        let mut plain_values = Vec::new();
        let mut options = Vec::new();
        for (a, v) in args.iter().zip(&arg_values) {
            match a.name.and_then(|n| BuiltinOpt::from_name(n.name)) {
                Some(opt) => options.push((opt, *v)),
                None => {
                    plain_args.push(a);
                    plain_values.push(*v);
                }
            }
        }
        let mut positional: Vec<ValueId> = match self.cx.lib_params.get(name) {
            Some(names) => {
                let plain: Vec<Arg<'a>> = plain_args.into_iter().cloned().collect();
                pair(names, first, &plain, &plain_values)
            }
            None => first.into_iter().chain(plain_values).collect(),
        };
        // What a list takes in, against the item type its result has: a value
        // of `push` and `insert`, and a whole list of `concat`.
        if let Ty::List { args } = &ty {
            let enters = match func {
                Builtin::Push => args.first().map(|t| (1, t)),
                Builtin::Insert => args.first().map(|t| (2, t)),
                Builtin::Concat => Some((1, &ty)),
                _ => None,
            };
            if let Some((i, want)) = enters {
                if let Some(slot) = positional.get_mut(i) {
                    *slot = self.item(*slot, want, span);
                }
            }
        }
        // `norm` of a layer: the global L2 norm of its params.
        if func == Builtin::Norm && options.is_empty() {
            if let Some(&x) = positional.first() {
                if let Ty::Layer { def, .. } = self.ty_of(x) {
                    return self.layer_norm(def, x, span);
                }
            }
        }
        self.emit(
            OpKind::Builtin {
                func,
                args: positional,
                options,
            },
            ty,
            span,
        )
    }
}

// ----- Helpers -----

/// Pairs arguments with parameters `names`: a pipe's input first, then
/// positional arguments in order, then labelled ones by name. The checker
/// made sure every parameter gets exactly one.
fn pair<A: AsArg>(
    names: &[&str],
    first: Option<ValueId>,
    args: &[A],
    values: &[ValueId],
) -> Vec<ValueId> {
    let mut slots: Vec<Option<ValueId>> = vec![None; names.len()];
    let mut next = 0;
    if let Some(f) = first {
        if let Some(slot) = slots.get_mut(0) {
            *slot = Some(f);
        }
        next = 1;
    }
    for (a, v) in args.iter().zip(values) {
        match a.label() {
            None => {
                if let Some(slot) = slots.get_mut(next) {
                    *slot = Some(*v);
                }
                next += 1;
            }
            Some(label) => {
                if let Some(i) = names.iter().position(|n| *n == label) {
                    slots[i] = Some(*v);
                }
            }
        }
    }
    slots.into_iter().flatten().collect()
}

/// An argument's label, for [`pair`].
trait AsArg {
    fn label(&self) -> Option<&str>;
}

impl AsArg for Arg<'_> {
    fn label(&self) -> Option<&str> {
        self.name.map(|n| n.name)
    }
}

/// A pipe's right side as a call: its callee and arguments.
fn pipe_parts<'e, 'a>(rhs: &'e Expr<'a>) -> (&'e Expr<'a>, &'e [Arg<'a>]) {
    match &rhs.kind {
        ExprKind::Call { callee, args } => (callee, args),
        _ => (rhs, &[]),
    }
}

/// Pushes a call's operands: a method's base, then the arguments, so they
/// are lowered in that order.
fn push_call_operands<'e, 'a>(
    tasks: &mut Vec<(&'e Expr<'a>, bool)>,
    callee: &'e Expr<'a>,
    args: &'e [Arg<'a>],
    res: &ResolveOutput<'_>,
) {
    for a in args.iter().rev() {
        tasks.push((&a.value, false));
    }
    if let Some(base) = call_receiver(callee, res) {
        tasks.push((base, false));
    }
}

fn call_receiver<'e, 'a>(callee: &'e Expr<'a>, res: &ResolveOutput<'_>) -> Option<&'e Expr<'a>> {
    let ExprKind::Field { base, name } = &callee.kind else {
        return None;
    };
    if res.qualified_value(name.span).is_some()
        || res
            .use_at(name.span)
            .is_some_and(|u| matches!(res.def(u.def).kind, DefKind::Variant { .. }))
    {
        return None;
    }
    Some(base)
}

fn pop(values: &mut Vec<ValueId>) -> ValueId {
    values.pop().unwrap_or(ValueId(u32::MAX))
}

fn pop_n(values: &mut Vec<ValueId>, n: usize) -> Vec<ValueId> {
    let at = values.len().saturating_sub(n);
    values.split_off(at)
}

/// An integer literal's value. One too large for any type becomes
/// `i128::MAX`, which no type holds, so storing it fails when the program
/// runs.
fn parse_int(digits: &str) -> i128 {
    efe_lexer::int_value(digits)
        .and_then(|v| i128::try_from(v).ok())
        .unwrap_or(i128::MAX)
}

/// True if two types have the same element type.
fn same_dtype(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Tensor(x), Ty::Tensor(y)) => x.dtype == y.dtype,
        _ => false,
    }
}

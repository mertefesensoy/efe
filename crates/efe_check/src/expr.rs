//! Expressions.
//!
//! # Stack discipline
//!
//! Types flow upward: a node's operands are typed before the node. [`expr`]
//! does that on a heap stack instead of by recursion. It visits a node, pushes
//! the node back to be applied, then pushes its operands; when the node comes
//! back, their types are on a second stack, in source order. Operators,
//! pipes, calls (with their arguments and a method's base), ranges, fields,
//! parentheses and `grad` all work this way, so a chain or a nest of calls
//! of any depth costs one frame.
//!
//! Only what has a bracket or block of its own recurses: indices, array
//! items, and the bodies of `if` and blocks. The parser's nesting limit bounds
//! those, and the functions on that path stay small (`#[inline(never)]`
//! helpers do the heavy work after the recursion returns), so checking stays
//! within the parser's own worst case: 968 KiB in a debug build.
//!
//! [`expr`]: crate::checker::Checker::expr

use std::collections::HashMap;

use efe_parser::{Arg, BinaryOp, ElemType, Expr, ExprKind, Ident, IfExpr, Lit, Span, UnaryOp};
use efe_resolve::{DefId, DefKind, MemberRole, ResolveOutput, Role, closest};

use crate::checker::{Checker, Member, bool_scalar, parse_int};
use crate::const_order::Called;
use crate::dim::{Atom, Dim, Poly};
use crate::error::CheckErrorKind;
use crate::infer::Kind;
use crate::ty::{Dt, Rest, Shape, TensorTy, Ty, is_float, is_int, shape_text};

/// One call's renaming of a callee's variables, and what the call binds them
/// to.
#[derive(Default)]
pub(crate) struct Subst {
    /// The callee's sizes, renamed to fresh atoms.
    pub(crate) atoms: HashMap<DefId, Atom>,
    /// Sizes that become unknown: a layer's own, seen from outside it.
    unknown: Vec<DefId>,
    /// The callee's rank variables, renamed.
    pub(crate) rests: HashMap<DefId, Rest>,
    /// The callee's dtype variables, renamed to inference variables.
    pub(crate) dtypes: HashMap<DefId, Dt>,
    /// What the call bound each fresh size to.
    dims: HashMap<u32, Dim>,
    /// What the call bound each fresh rest to: dimensions, or unknown.
    rest_dims: HashMap<u32, Option<Vec<Dim>>>,
    /// The renamed dtype variables an argument determined. One that none did
    /// (every argument it appears in is unknown) makes the result's element
    /// type unknown, not its default: gradual in, gradual out.
    determined: Vec<Dt>,
    /// The renamed dtype variables some argument left unknown. If only
    /// literals determined one of these, it is unknown too: the unknown
    /// argument might be any type the literal adapts to.
    spoiled: Vec<Dt>,
    /// What the call bound each of the callee's type variables to (Stage
    /// G3a).
    pub(crate) types: HashMap<DefId, Ty>,
    /// The call's span, for errors found once its arguments are bound.
    pub(crate) call_span: Option<Span>,
}

impl Subst {
    /// An empty substitution for the call or construction at `span`.
    pub(crate) fn at(span: Span) -> Self {
        Self {
            call_span: Some(span),
            ..Self::default()
        }
    }
}

/// An index of `x[…]`: one position, or a slice of known bounds.
enum IndexItem {
    /// One position, with its value when it is known at compile time.
    At(Option<Poly>),
    Slice {
        lo: Option<Poly>,
        hi: Option<Option<Poly>>,
    },
}

impl<'a> Checker<'a, '_> {
    /// An expression's type. Records it, and the type of each part.
    ///
    /// The operator tree (binary operators on both sides, pipes, prefix
    /// operators, parentheses, and the bases of fields, indices, method calls
    /// and ranges) is evaluated on a heap stack: visit a node's operands, then
    /// apply it to their types. Only what sits inside brackets or blocks (call
    /// arguments, indices, array items, `if` and block bodies) recurses, and
    /// the parser's nesting limit bounds that.
    pub(crate) fn expr(&mut self, e: &Expr<'a>) -> Ty {
        let mut tasks: Vec<(&Expr<'a>, bool)> = vec![(e, false)];
        let mut values: Vec<Ty> = Vec::new();
        while let Some((node, apply)) = tasks.pop() {
            if apply {
                let ty = self.apply_node(node, &mut values);
                self.typed(node.span, ty, &mut values);
                continue;
            }
            // Operands are pushed last-first, so they are typed in source
            // order and their types land on `values` in that order.
            match &node.kind {
                ExprKind::Binary { op, lhs, rhs } => {
                    tasks.push((node, true));
                    if *op == BinaryOp::Pipe {
                        push_pipe_operands(&mut tasks, rhs, self.res);
                    } else {
                        tasks.push((rhs, false));
                    }
                    tasks.push((lhs, false));
                }
                ExprKind::Paren(inner) | ExprKind::Unary { operand: inner, .. } => {
                    tasks.push((node, true));
                    tasks.push((inner, false));
                }
                ExprKind::Index { base, .. } | ExprKind::Field { base, .. } => {
                    tasks.push((node, true));
                    if !matches!(&node.kind, ExprKind::Field { name, .. } if is_module_member(self.res, name.span))
                    {
                        tasks.push((base, false));
                    }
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
                    // A literal argument where the callee wants a list is
                    // one (decision 160).
                    self.expect_call_args(callee, args);
                    tasks.push((node, true));
                    push_call_operands(&mut tasks, callee, args, self.res);
                }
                ExprKind::Grad { expr, wrt } => {
                    tasks.push((node, true));
                    tasks.push((wrt, false));
                    tasks.push((expr, false));
                }
                _ => {
                    let ty = self.leaf(node);
                    self.typed(node.span, ty, &mut values);
                }
            }
        }
        values.pop().unwrap_or(Ty::Error)
    }

    /// Records the type of the node at `span`, and puts it on `values`. Holes filled so
    /// far read as what fills them (Stage G3a): a variable's type may have been settled
    /// since its `let`.
    #[inline(never)]
    fn typed(&mut self, span: Span, ty: Ty, values: &mut Vec<Ty>) {
        let ty = self.resolve_holes(ty);
        self.record(span, &ty);
        values.push(ty);
    }

    /// Applies an operator node to its operands' types, popped from `values`.
    #[inline(never)]
    fn apply_node(&mut self, node: &Expr<'a>, values: &mut Vec<Ty>) -> Ty {
        match &node.kind {
            ExprKind::Binary { op, lhs, rhs } => {
                if *op == BinaryOp::Pipe {
                    return self.apply_pipe(lhs.span, rhs, node.span, values);
                }
                let r = pop(values);
                let l = pop(values);
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    self.right_may_not_run(rhs.span.start);
                }
                self.binary(*op, l, r, node.span, lhs, rhs)
            }
            ExprKind::Paren(inner) => {
                self.same_branches(node.span, inner);
                pop(values)
            }
            ExprKind::Unary { op, .. } => {
                let operand = pop(values);
                self.unary(*op, operand, node.span)
            }
            ExprKind::Index { base, indices } => {
                let b = pop(values);
                self.index(b, base, indices, node.span)
            }
            ExprKind::Field { name, .. } => self.apply_field(*name, node.span, values),
            ExprKind::Range { start, end } => {
                self.range_bounds(start.as_deref(), end.as_deref(), values);
                Ty::Range
            }
            ExprKind::Call { callee, args } => {
                let arg_tys = self.arg_types(args.len(), values);
                let callee_ty = callee_operand(callee, self.res).map(|_| pop(values));
                self.apply_call(callee, args, arg_tys, callee_ty, None, node.span)
            }
            ExprKind::Grad { expr, wrt } => {
                let w = pop(values);
                let l = pop(values);
                self.scalar_loss(&l, expr.span);
                if !self.wrt_path(wrt) {
                    return Ty::Error;
                }
                self.grad_target(w, wrt.span)
            }
            _ => Ty::Error,
        }
    }

    // Field selection does not recurse. Keep its temporaries off the shared
    // apply frame that stays live through each nested index.
    #[inline(never)]
    fn apply_field(&mut self, name: Ident<'a>, span: Span, values: &mut Vec<Ty>) -> Ty {
        if is_module_member(self.res, name.span) {
            return self.name_value(name.span);
        }
        let base = pop(values);
        if let Some(variant) = self.variant_at(name.span) {
            return self.variant_value(variant, span);
        }
        self.field(base, name, span)
    }

    /// `x |> rhs`, once `x` and the operands of `rhs` are typed: `rhs` called
    /// with `x` as its first argument.
    fn apply_pipe(
        &mut self,
        input_span: Span,
        rhs: &Expr<'a>,
        span: Span,
        values: &mut Vec<Ty>,
    ) -> Ty {
        match &rhs.kind {
            ExprKind::Name(_) => {
                let input = pop(values);
                self.apply_call(rhs, &[], Vec::new(), None, Some((input, input_span)), span)
            }
            ExprKind::Call { callee, args } => {
                let arg_tys = pop_n(values, args.len());
                let callee_ty = callee_operand(callee, self.res).map(|_| pop(values));
                let input = pop(values);
                self.apply_call(
                    callee,
                    args,
                    arg_tys,
                    callee_ty,
                    Some((input, input_span)),
                    span,
                )
            }
            ExprKind::Field { .. } => {
                let base = callee_operand(rhs, self.res).map(|_| pop(values));
                let input = pop(values);
                self.apply_call(rhs, &[], Vec::new(), base, Some((input, input_span)), span)
            }
            _ => {
                let _ = pop(values);
                let _ = pop(values);
                self.bad_pipe(rhs.span)
            }
        }
    }

    /// An expression that is not an operator node: names, literals, and what
    /// sits inside brackets or blocks of its own (arrays, `if`, blocks).
    fn leaf(&mut self, e: &Expr<'a>) -> Ty {
        match &e.kind {
            ExprKind::Name(_) => self.name_value(e.span),
            ExprKind::Lit(lit) => self.literal(lit),
            ExprKind::Array(items) => self.array(items, e.span),
            ExprKind::Map(entries) => self.map(entries, e.span),
            ExprKind::If(if_expr) => self.if_expr(if_expr, e.span),
            ExprKind::Block(block) => {
                let discard = self.take_discard(e.span);
                let ty = self.block(block, discard);
                if let Some(tail) = &block.tail {
                    self.same_branches(e.span, tail);
                }
                ty
            }
            ExprKind::Interp(parts) => self.interp(parts),
            ExprKind::Match(m) => self.match_expr(m, e.span),
            // `..` alone; a range with a bound is an operator node.
            ExprKind::Range { .. } => Ty::Range,
            ExprKind::Error => Ty::Error,
            // Operator nodes never reach here; type them anyway if they do.
            ExprKind::Binary { .. }
            | ExprKind::Paren(_)
            | ExprKind::Unary { .. }
            | ExprKind::Index { .. }
            | ExprKind::Field { .. }
            | ExprKind::Call { .. }
            | ExprKind::Grad { .. } => Ty::Unknown,
        }
    }

    /// `f"…"` (decisions 110 and 112): each hole's value, which can be any
    /// value, then its spec, if any, checked against the value's type
    /// (`hole_spec`). Always a `str`. On the recursion path, as an array's
    /// items are; the work is in `hole_spec`.
    fn interp(&mut self, parts: &[efe_parser::InterpPart<'a>]) -> Ty {
        for part in parts {
            if let efe_parser::InterpPart::Hole { expr, spec } = part {
                let t = self.expr(expr);
                if let Some((spec, at)) = spec {
                    self.hole_spec(&t, spec, *at);
                }
            }
        }
        Ty::Str
    }

    /// A hole's format spec (decision 112): one that reads, on a scalar or
    /// a `str` (decision 112: a spec on a tensor is a compile error), whose
    /// parts fit the value (`.N` a float, a radix an integer, `0` a number).
    /// A value whose type isn't known here is checked when the program runs.
    #[inline(never)]
    fn hole_spec(&mut self, t: &Ty, spec: &str, at: Span) {
        use crate::fmt::Kind as F;
        let parsed = match crate::fmt::parse(spec) {
            Ok(s) => s,
            Err(message) => {
                self.error(CheckErrorKind::WrongOperand, at, message, None, None);
                return;
            }
        };
        let kind = match t {
            Ty::Str => Some(F::Text),
            Ty::Tensor(tt) if tt.shape.dims().is_some_and(|d| !d.is_empty()) => {
                let shown = self.show(t);
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("a format spec applies to one value or a `str`, not `{shown}`"),
                    None,
                    Some("drop the spec to show the whole tensor, as `print` does".to_owned()),
                );
                return;
            }
            Ty::Tensor(tt) => {
                let dt = self.infer.resolve(tt.dtype);
                match dt {
                    Dt::Known(ElemType::Bool) => Some(F::Bool),
                    Dt::Known(e) if is_int(e) => Some(F::Int),
                    Dt::Known(_) => Some(F::Float),
                    Dt::Param(p) if self.infer.param_within(p, Kind::Int) => Some(F::Int),
                    Dt::Param(p) if self.infer.param_within(p, Kind::Float) => Some(F::Float),
                    Dt::Var(_) => match self.infer.kind(dt) {
                        Some(Kind::Float) => Some(F::Float),
                        Some(Kind::Number | Kind::Int) => Some(F::Int),
                        _ => None,
                    },
                    _ => None,
                }
            }
            Ty::Unknown | Ty::Error | Ty::Never => None,
            // A type variable isn't gradual: a spec needs a number or a
            // `str` known here (decision 175).
            Ty::Param(p) => {
                let name = self.res.def(*p).name;
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!(
                        "a format spec applies to a number or a `str`, and a value of type variable `{name}` may be anything"
                    ),
                    None,
                    Some("drop the spec, as in `{x}`, which formats any value as `print` does".to_owned()),
                );
                return;
            }
            other if self.unsettled(other, "a format spec", at, at, None) => return,
            other => {
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("a format spec applies to one value or a `str`, not `{shown}`"),
                    None,
                    None,
                );
                return;
            }
        };
        if let Some(Err(message)) = kind.map(|k| parsed.check(k)) {
            self.error(CheckErrorKind::WrongOperand, at, message, None, None);
        }
    }

    // ----- Names and literals -----

    #[inline(never)]
    fn name_value(&mut self, span: Span) -> Ty {
        let Some(def) = self.use_def(span) else {
            return Ty::Error;
        };
        match self.kind(def) {
            DefKind::Local { .. } | DefKind::Param { .. } | DefKind::LoopVar => {
                let ty = self.locals.get(&def).cloned().unwrap_or(Ty::Unknown);
                let ty = match (ty, self.adaptive.get(&def).copied()) {
                    // An adaptive local: each use its own type of the kind,
                    // as an untyped constant's (decision 128).
                    (Ty::Tensor(t), Some(kind)) => Ty::from_tensor(TensorTy {
                        dtype: self.infer.fresh(kind),
                        shape: t.shape,
                        value: t.value,
                    }),
                    (ty, _) => ty,
                };
                self.note_division_use(def, span, &ty);
                ty
            }
            DefKind::SelfParam { layer } => Ty::Layer {
                def: layer,
                own: true,
            },
            DefKind::Const => {
                let ty = self.const_use(def);
                self.note_division_use(def, span, &ty);
                ty
            }
            // A size read as a number: untyped, like an integer literal, and
            // it knows its value.
            DefKind::DimVar { .. } => {
                self.unreadable_size(def, span);
                Ty::from_tensor(TensorTy {
                    dtype: self.infer.fresh(Kind::Number),
                    shape: Shape::default(),
                    value: Some(Poly::atom(Atom::Name(def))),
                })
            }
            DefKind::Enum => self.enum_name_value(def, span),
            DefKind::Fn | DefKind::BuiltinFn | DefKind::Struct | DefKind::Layer => {
                let name = self.text(span);
                self.error(
                    CheckErrorKind::NotCallable,
                    span,
                    format!("`{name}` is not a value"),
                    None,
                    Some(format!("call it, as in `{name}(…)`")),
                );
                Ty::Error
            }
            _ => Ty::Error,
        }
    }

    fn const_use(&mut self, def: DefId) -> Ty {
        let Some(info) = self.consts.get(&def) else {
            return Ty::Unknown;
        };
        let (ty, untyped) = (info.ty.clone(), info.untyped);
        let value = if self.const_values.contains_key(&def) {
            Some(Poly::atom(Atom::Name(def)))
        } else {
            match &ty {
                Ty::Tensor(t) => t.value.clone(),
                _ => None,
            }
        };
        match (ty, untyped) {
            (Ty::Tensor(t), Some(kind)) => Ty::from_tensor(TensorTy {
                dtype: self.infer.fresh(kind),
                shape: t.shape,
                value,
            }),
            (Ty::Tensor(t), None) => Ty::from_tensor(TensorTy { value, ..*t }),
            (other, _) => other,
        }
    }

    fn literal(&mut self, lit: &Lit<'a>) -> Ty {
        match lit {
            Lit::Int { digits, suffix } => {
                let dtype = match suffix {
                    Some(d) => Dt::Known(ElemType::Num(*d)),
                    None => self.infer.fresh(Kind::Number),
                };
                Ty::from_tensor(TensorTy {
                    dtype,
                    shape: Shape::default(),
                    value: parse_int(digits).map(Poly::constant),
                })
            }
            Lit::Float { suffix, .. } => {
                let dtype = match suffix {
                    Some(d) => Dt::Known(ElemType::Num(*d)),
                    None => self.infer.fresh(Kind::Float),
                };
                Ty::scalar(dtype)
            }
            Lit::Str(_) => Ty::Str,
            Lit::Bool(_) => bool_scalar(),
        }
    }

    /// `["a": 1, "b": 2]` or `[:]` (Stage G3c): keys and values first, as
    /// an array's items are, then the map's type. Out of line: `expr` is
    /// the recursion path.
    #[inline(never)]
    fn map(&mut self, entries: &[(Expr<'a>, Expr<'a>)], span: Span) -> Ty {
        let mut keys: Vec<Ty> = Vec::with_capacity(entries.len());
        let mut values: Vec<Ty> = Vec::with_capacity(entries.len());
        for (k, v) in entries {
            keys.push(self.expr(k));
            values.push(self.expr(v));
        }
        self.map_literal(entries, &keys, &values, span)
    }

    fn array(&mut self, items: &[Expr<'a>], span: Span) -> Ty {
        // The items first: this is the recursion path, so nothing else
        // holds a frame across it.
        let mut types: Vec<Ty> = Vec::with_capacity(items.len());
        for item in items {
            types.push(self.expr(item));
        }
        // A list by its items or its context (Stage G3b, decision 160).
        if let Some(list) = self.list_literal(items, &types, span) {
            return list;
        }
        let Some(((first_expr, rest), (first, rest_types))) =
            items.split_first().zip(types.split_first())
        else {
            return Ty::tensor(Dt::Unknown, Shape::known(vec![Dim::constant(0)]));
        };
        let first = first.clone();
        let ok = match &first {
            Ty::Tensor(_) | Ty::Unknown | Ty::Error => true,
            other => {
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    first_expr.span,
                    format!("an array holds numbers or tensors, not `{shown}`"),
                    None,
                    None,
                );
                false
            }
        };
        let mut failed = !ok;
        for (item, t) in rest.iter().zip(rest_types) {
            let t = t.clone();
            if failed {
                continue;
            }
            if !self.fits(&t, &first) {
                let (a, b) = (self.show(&first), self.show(&t));
                self.error(
                    CheckErrorKind::Mismatch,
                    item.span,
                    format!("the items of an array must have one type: `{a}` and `{b}`"),
                    None,
                    None,
                );
                failed = true;
            }
        }
        if failed {
            return Ty::Error;
        }
        let n = Dim::constant(i64::try_from(items.len()).unwrap_or(i64::MAX));
        // An item of unknown type beside untyped literals: only a context
        // can say what the literal holds.
        if let Ty::Tensor(t) = &first {
            let unknown = types.iter().any(|t| match t {
                Ty::Tensor(t) => self.infer.resolve(t.dtype) == Dt::Unknown,
                _ => true,
            });
            if unknown {
                self.infer.loosen(t.dtype);
            }
        }
        match first {
            Ty::Tensor(t) => {
                let mut shape = t.shape;
                shape.prefix.insert(0, n);
                // At most 64 dimensions (decision 194).
                let rank = shape.prefix.len() + shape.suffix.len();
                if shape.rest.is_none() && rank > efe_parser::MAX_RANK {
                    self.error(
                        CheckErrorKind::RankLimit,
                        span,
                        format!(
                            "a tensor has at most {} dimensions, and this array would have {rank}",
                            efe_parser::MAX_RANK
                        ),
                        None,
                        None,
                    );
                    return Ty::Error;
                }
                Ty::tensor(t.dtype, shape)
            }
            _ => {
                let _ = span;
                Ty::Unknown
            }
        }
    }

    // ----- Operators other than binary -----

    fn unary(&mut self, op: UnaryOp, operand: Ty, span: Span) -> Ty {
        let Ty::Tensor(t) = operand else {
            return match operand {
                Ty::Unknown | Ty::Error => operand,
                // A layer negates member by member, as `-g`.
                Ty::Layer { def, .. } if op == UnaryOp::Neg => {
                    self.layers_made.push((span, def));
                    Ty::Layer { def, own: false }
                }
                other => {
                    let sym = if op == UnaryOp::Neg { "-" } else { "!" };
                    let of = Span::new(span.start + 1, span.end);
                    if self.unsettled(&other, &format!("`{sym}`"), of, span, None) {
                        return Ty::Error;
                    }
                    let shown = self.show(&other);
                    self.error(
                        CheckErrorKind::WrongOperand,
                        span,
                        format!("`{sym}` doesn't apply to `{shown}`"),
                        None,
                        None,
                    );
                    Ty::Error
                }
            };
        };
        let dt = self.infer.resolve(t.dtype);
        let is_bool = matches!(dt, Dt::Known(ElemType::Bool));
        match op {
            UnaryOp::Neg if is_bool => {
                self.error(
                    CheckErrorKind::WrongOperand,
                    span,
                    "`-` doesn't apply to `bool`".to_owned(),
                    None,
                    Some("use `!` to negate a `bool`".to_owned()),
                );
                Ty::Error
            }
            UnaryOp::Neg if self.lacks_kind(t.dtype, Kind::Number, "`-`", span) => Ty::Error,
            UnaryOp::Neg => Ty::from_tensor(TensorTy {
                value: t.value.as_ref().and_then(|v| v.neg().ok()),
                ..*t
            }),
            UnaryOp::Not => self.not(&t, dt, span),
        }
    }

    /// `str(x)` (decision 108): the text `print` shows for one value, a
    /// number, a `bool` or a `str`. Never a decoding: a `u8` row is decoded
    /// with `from_utf8(b)` (decision 109, as amended), which the hint names.
    #[inline(never)]
    fn str_of(
        &mut self,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        if let Some((label, _, at)) = named.first() {
            self.error(
                CheckErrorKind::Arguments,
                *at,
                format!("`str` has no parameter `{}`", label.name),
                None,
                None,
            );
            return Ty::Str;
        }
        let [(ty, at)] = positional.as_slice() else {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`str` takes one value, not {}", positional.len()),
                None,
                None,
            );
            return Ty::Str;
        };
        let one = match ty {
            Ty::Tensor(t) => t.shape.is_scalar() || t.shape.dims().is_none(),
            // A type variable's, an enum's, a struct's or a list's value
            // formats as `print` shows it (decisions 175 and 177).
            Ty::Str
            | Ty::Unknown
            | Ty::Error
            | Ty::Never
            | Ty::Param(_)
            | Ty::Enum { .. }
            | Ty::Struct { .. }
            | Ty::List { .. }
            | Ty::Map { .. } => true,
            _ => self.unsettled(ty, "`str`", *at, *at, None),
        };
        if !one {
            let shown = self.show(ty);
            let bytes = matches!(ty, Ty::Tensor(t)
                if matches!(t.dtype, Dt::Known(ElemType::Num(efe_parser::Dtype::U8)))
                    && t.shape.dims().is_some_and(|d| d.len() == 1));
            self.error(
                CheckErrorKind::WrongOperand,
                *at,
                format!("`str` formats one value, not `{shown}`"),
                None,
                Some(if bytes {
                    "decode bytes with `from_utf8(b)`".to_owned()
                } else {
                    "`print` shows a whole tensor, as does `{t}` in an `f\"…\"` string".to_owned()
                }),
            );
        }
        Ty::Str
    }

    /// `!x`: logical not on a `bool`, bitwise not on an integer (decision
    /// 107); an untyped number becomes an integer. Floats, and a dtype
    /// variable not bound to `int`, are errors.
    #[inline(never)]
    fn not(&mut self, t: &TensorTy, dt: Dt, span: Span) -> Ty {
        let ok = match dt {
            Dt::Known(e) => e == ElemType::Bool || is_int(e),
            Dt::Param(p) => self.infer.param_within(p, Kind::Int),
            Dt::Var(_) => match self.infer.kind(dt) {
                Some(Kind::Number | Kind::Int) => {
                    let int = self.infer.fresh(Kind::Int);
                    self.infer.unify(dt, int).is_ok()
                }
                Some(Kind::Float) => false,
                // No bound makes `E` a `bool`, and an open variable of any
                // kind is left to the program's run.
                _ => true,
            },
            Dt::Unknown | Dt::Weak(_) => true,
        };
        if ok {
            return Ty::from_tensor(TensorTy {
                value: None,
                ..t.clone()
            });
        }
        let shown = self.show_dt(dt);
        let hint = if matches!(dt, Dt::Param(_)) {
            "bound it in the signature, as in `where E: int`, for bitwise not"
        } else {
            "use `-` to negate a number"
        };
        self.error(
            CheckErrorKind::WrongOperand,
            span,
            format!("`!` needs a `bool` or an integer, not `{shown}`"),
            None,
            Some(hint.to_owned()),
        );
        Ty::Error
    }

    /// An `if` at `span`. In statement position (see `discard_at`) its value
    /// is dropped, and so are its branches'; anywhere else an `if` without
    /// `else` whose block ends in a value is an error.
    fn if_expr(&mut self, ie: &IfExpr<'a>, span: Span) -> Ty {
        let discard = self.take_discard(span);
        let c = self.expr(&ie.cond);
        self.condition(&c, ie.cond.span, "`if`");
        self.enter(ie.cond.span.end, span.end);
        let then = self.block(&ie.then_block, discard);
        self.branch_done();
        match &ie.else_branch {
            Some(other) => {
                if discard {
                    self.discard_at = Some(other.span);
                }
                let o = self.expr(other);
                self.branch_done();
                self.branches_done(2, span.start);
                self.join_if(ie, then, o, span)
            }
            None => {
                // The missing branch doesn't return.
                self.branch_done();
                self.branches_done(2, span.start);
                if discard {
                    Ty::Unit
                } else {
                    self.no_else(&then, span)
                }
            }
        }
    }

    /// The value of an `if` without `else`, used as a value: an error if its
    /// block ends in one.
    #[inline(never)]
    fn no_else(&mut self, then: &Ty, span: Span) -> Ty {
        if matches!(then, Ty::Unit | Ty::Never) || then.is_gradual() {
            return Ty::Unit;
        }
        // The hint names a type to write, so a literal shows its default.
        let then = self.zonk(then, true);
        let shown = self.show(&then);
        self.error(
            CheckErrorKind::Mismatch,
            span,
            "this `if` has no `else`, so it has no value".to_owned(),
            None,
            Some(format!("add an `else` branch that also gives a `{shown}`")),
        );
        Ty::Error
    }

    /// The type of the `if` at `span` whose branches have types `then` and `o`.
    /// Not part of [`Checker::if_expr`], which is on the stack once for each
    /// `if` inside another.
    #[inline(never)]
    fn join_if(&mut self, ie: &IfExpr<'a>, then: Ty, o: Ty, span: Span) -> Ty {
        let other = ie.else_branch.as_ref().map_or(span, |e| e.span);
        let ty = self.join(then.clone(), o.clone(), other, "branches of `if`");
        // Branches that disagree were reported just now.
        if !matches!(ty, Ty::Error) {
            let first = ie.then_block.tail.as_ref().map(|t| t.span);
            self.note_branches(span, &[(first, then), (Some(other), o)]);
        }
        ty
    }

    /// Checks a range's bounds, whose types are popped from `values`.
    #[inline(never)]
    fn range_bounds(
        &mut self,
        start: Option<&Expr<'a>>,
        end: Option<&Expr<'a>>,
        values: &mut Vec<Ty>,
    ) {
        let e = end.map(|end| (pop(values), end.span));
        let s = start.map(|start| (pop(values), start.span));
        if let Some((t, at)) = s {
            // The end may have settled it.
            let t = self.resolve_holes(t);
            self.int_operand(&t, at, "a range's start");
        }
        if let Some((t, at)) = e {
            self.int_operand(&t, at, "a range's end");
        }
    }

    /// The types of a call's `count` arguments, popped from `values`. A later argument
    /// may have settled an earlier one.
    #[inline(never)]
    fn arg_types(&mut self, count: usize, values: &mut Vec<Ty>) -> Vec<Ty> {
        let mut types = pop_n(values, count);
        for ty in &mut types {
            if matches!(ty, Ty::Hole(_)) {
                *ty = self.resolve_holes(ty.clone());
            }
        }
        types
    }

    /// The type of an `if` whose branches (or a `match` whose arms, as
    /// `what` says) have types `a` and `b`: what both guarantee (decision
    /// 262).
    pub(crate) fn join(&mut self, a: Ty, b: Ty, span: Span, what: &str) -> Ty {
        match (&a, &b) {
            (Ty::Never, _) => return b,
            (_, Ty::Never) => return a,
            // Reported already: the other branch's type says more.
            (Ty::Error, _) => return b,
            (_, Ty::Error) => return a,
            _ => {}
        }
        if self.fits(&b, &a) || self.fits(&a, &b) {
            return self.guaranteed(&a, &b);
        }
        let (x, y) = (self.show(&a), self.show(&b));
        self.error(
            CheckErrorKind::Mismatch,
            span,
            format!("the {what} have different types: `{x}` and `{y}`"),
            None,
            None,
        );
        Ty::Error
    }

    /// Checks that `ty` is an integer scalar, for a range bound.
    pub(crate) fn int_operand(&mut self, ty: &Ty, span: Span, what: &str) {
        if !self.is_int_scalar(ty) {
            if self.lacks_int(ty, what, span) || self.unsettled(ty, what, span, span, None) {
                return;
            }
            let shown = self.show(ty);
            let hint = match ty {
                Ty::Tensor(t) if t.shape.is_scalar() => {
                    self.fill_hint(span, Dt::Known(crate::ty::i64_ty()))
                }
                _ => None,
            };
            self.error(
                CheckErrorKind::WrongOperand,
                span,
                format!("{what} must be an integer, not `{shown}`"),
                None,
                hint,
            );
        }
    }

    /// Reports a scalar of the function's own element type `E` used as an
    /// integer when `E` isn't bound to `int`; true if it did.
    pub(crate) fn lacks_int(&mut self, ty: &Ty, what: &str, at: Span) -> bool {
        match ty {
            Ty::Tensor(t) => self.lacks_kind(t.dtype, Kind::Int, what, at),
            _ => false,
        }
    }

    /// True if `ty` can be an integer scalar.
    pub(crate) fn is_int_scalar(&mut self, ty: &Ty) -> bool {
        match ty {
            Ty::Tensor(t) => {
                let rank_ok = t.shape.is_scalar() || t.shape.rest == Some(Rest::Unknown);
                let dt = self.infer.resolve(t.dtype);
                let dt_ok = match dt {
                    Dt::Known(e) => is_int(e),
                    Dt::Var(_) => self.infer.kind(dt) != Some(Kind::Float),
                    Dt::Param(p) => self.infer.param_within(p, Kind::Int),
                    Dt::Unknown | Dt::Weak(_) => true,
                };
                rank_ok && dt_ok
            }
            Ty::Unknown | Ty::Error => true,
            _ => false,
        }
    }

    /// What `grad(…, wrt: x)` gives: `x`'s type, for a float tensor (its
    /// gradient) or a layer (a layer of gradients, its buffers zero). Anything
    /// else has no gradient.
    #[inline(never)]
    fn grad_target(&mut self, w: Ty, at: Span) -> Ty {
        let ok = match &w {
            Ty::Tensor(t) => match self.infer.resolve(t.dtype) {
                Dt::Known(e) => is_float(e),
                Dt::Var(_) => self.infer.kind(t.dtype) != Some(Kind::Int),
                Dt::Param(p) => self.infer.param_within(p, Kind::Float),
                Dt::Unknown | Dt::Weak(_) => true,
            },
            Ty::Layer { .. } | Ty::Unknown | Ty::Error | Ty::Never => true,
            _ => false,
        };
        if ok {
            return w;
        }
        let shown = self.show(&w);
        let hint = match &w {
            Ty::Struct { .. } => {
                "take it with respect to one of the struct's float fields, as in `wrt: s.x`"
            }
            Ty::Tensor(_) => "integers have no gradient; take it with respect to a float tensor",
            _ => "take it with respect to a float tensor or a layer",
        };
        self.error(
            CheckErrorKind::WrongOperand,
            at,
            format!("`grad` is taken with respect to a float tensor or a layer, not `{shown}`"),
            None,
            Some(hint.to_owned()),
        );
        Ty::Error
    }

    /// Decision 66: `wrt:` names a parameter of the enclosing function
    /// (`self` included), or a path of field and member accesses from one
    /// (`model.mlp`, `self.W`, `data.model`): no indexing, no calls, no
    /// locals or constants, and not a buffer. Reports the error and returns
    /// false otherwise.
    ///
    /// The rule relies on parameters being immutable: every such path names
    /// one value for the whole call, so the tape can make the parameters its
    /// leaves when the call starts. Were mutable parameters added, they must
    /// be excluded here.
    #[inline(never)]
    fn wrt_path(&mut self, wrt: &Expr<'a>) -> bool {
        const MOVE: &str = "move the step into a function that takes the model as a parameter, \
                            and take `grad` there, as `train_step` does in \
                            `examples/tiny_transformer.efe`";
        let mut e = wrt;
        // The last access of the path: its base and its name.
        let mut last: Option<(Span, Ident<'a>)> = None;
        loop {
            match &e.kind {
                ExprKind::Paren(inner) => e = inner,
                ExprKind::Field { base, name } => {
                    if last.is_none() {
                        last = Some((base.span, *name));
                    }
                    e = base;
                }
                ExprKind::Name(_) => {
                    let what = match self.use_def(e.span).map(|d| self.kind(d)) {
                        Some(DefKind::Param { .. } | DefKind::SelfParam { .. }) => break,
                        Some(DefKind::Local { .. }) => "a local",
                        Some(DefKind::LoopVar) => "a loop variable",
                        Some(DefKind::Const) => "a constant",
                        // Unresolved or not a value: reported elsewhere.
                        _ => return true,
                    };
                    let name = self.text(e.span);
                    self.error(
                        CheckErrorKind::WrtPath,
                        e.span,
                        format!(
                            "`grad` is taken with respect to a parameter of this function, \
                             or a field or member of one, but `{name}` is {what}"
                        ),
                        None,
                        Some(MOVE.to_owned()),
                    );
                    return false;
                }
                ExprKind::Index { .. } => {
                    self.error(
                        CheckErrorKind::WrtPath,
                        e.span,
                        "`wrt:` can't index: the gradient with respect to part of a tensor \
                         isn't supported yet"
                            .to_owned(),
                        None,
                        Some(
                            "take the gradient with respect to the whole tensor, then index it"
                                .to_owned(),
                        ),
                    );
                    return false;
                }
                _ => {
                    self.error(
                        CheckErrorKind::WrtPath,
                        e.span,
                        "`wrt:` names a parameter, or a field or member of one, \
                         not a computed value"
                            .to_owned(),
                        None,
                        Some(MOVE.to_owned()),
                    );
                    return false;
                }
            }
        }
        let Some((base, name)) = last else {
            return true;
        };
        if self.member_is_buffer(base, name) {
            self.error(
                CheckErrorKind::WrtPath,
                name.span,
                format!(
                    "`{}` is a buffer: `grad` isn't taken with respect to a buffer",
                    name.name
                ),
                None,
                Some("buffers aren't trained; make it a param".to_owned()),
            );
            return false;
        }
        true
    }

    /// Whether `name`, read from the value at `base`, is a layer's buffer.
    fn member_is_buffer(&self, base: Span, name: Ident<'a>) -> bool {
        let Some(Ty::Layer { def, .. }) = self
            .types
            .iter()
            .rev()
            .find(|(s, _)| *s == base)
            .map(|(_, t)| t)
        else {
            return false;
        };
        let Some(info) = self.layers.get(def) else {
            return false;
        };
        info.members.iter().any(|(n, m)| {
            *n == name.name
                && matches!(m, Member::Value { span, .. }
                if self.def_at_span(*span).is_some_and(|d| matches!(
                    self.kind(d),
                    DefKind::Member { role: MemberRole::Buffer, .. }
                )))
        })
    }

    fn scalar_loss(&mut self, ty: &Ty, span: Span) {
        let ok = match ty {
            Ty::Tensor(t) => {
                let dt = self.infer.resolve(t.dtype);
                let float_ok = match dt {
                    Dt::Known(e) => is_float(e),
                    Dt::Param(p) => self.infer.param_within(p, Kind::Float),
                    _ => true,
                };
                (t.shape.is_scalar() || t.shape.rest == Some(Rest::Unknown)) && float_ok
            }
            Ty::Unknown | Ty::Error => true,
            _ => false,
        };
        if !ok {
            let shown = self.show(ty);
            self.error(
                CheckErrorKind::WrongOperand,
                span,
                format!("`grad` needs a float scalar loss, not `{shown}`"),
                None,
                None,
            );
        }
    }

    // ----- Calls -----

    /// `callee(args)`, once the arguments (and the base of a method's callee)
    /// are typed, with `first` as the first positional argument (the input of
    /// a pipe). Arguments are typed on the evaluator's heap stack, so nested
    /// calls don't recurse.
    #[inline(never)]
    fn apply_call(
        &mut self,
        callee: &Expr<'a>,
        args: &[Arg<'a>],
        arg_tys: Vec<Ty>,
        callee_ty: Option<Ty>,
        first: Option<(Ty, Span)>,
        span: Span,
    ) -> Ty {
        match &callee.kind {
            ExprKind::Name(name) => self.call_name(callee.span, name, args, arg_tys, first, span),
            ExprKind::Field { name, .. } => {
                if self.res.qualified_value(name.span).is_some() {
                    return self.call_name(name.span, name.name, args, arg_tys, first, span);
                }
                if let Some(v) = self.variant_at(name.span) {
                    let (positional, named) = split_args(args, arg_tys, first);
                    return self.construct_variant(v, positional, named, span);
                }
                let base = callee_ty.unwrap_or(Ty::Error);
                match self.method_target(base, *name, callee.span.start) {
                    Ok((def, own)) => {
                        let (positional, named) = split_args(args, arg_tys, first);
                        self.call_typed(def, positional, named, span, own)
                    }
                    Err(ty) => ty,
                }
            }
            _ => self.not_callable(callee.span, None),
        }
    }

    fn call_name(
        &mut self,
        at: Span,
        name: &'a str,
        args: &[Arg<'a>],
        arg_tys: Vec<Ty>,
        first: Option<(Ty, Span)>,
        span: Span,
    ) -> Ty {
        let Some(def) = self.use_def(at) else {
            return Ty::Error;
        };
        match self.kind(def) {
            DefKind::Fn => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.call_typed(def, positional, named, span, false)
            }
            DefKind::Struct => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.construct(def, positional, named, span)
            }
            DefKind::BuiltinType if name == "str" => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.str_of(positional, named, span)
            }
            DefKind::BuiltinType => {
                let target = ElemType::from_name(name).map_or(Dt::Unknown, Dt::Known);
                let (positional, named) = split_args(args, arg_tys, first);
                self.convert(target, name, positional, named, span)
            }
            DefKind::DtypeVar { .. } => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.convert(Dt::Param(def), name, positional, named, span)
            }
            DefKind::BuiltinFn => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.call_builtin(name, positional, named, span)
            }
            DefKind::Layer => {
                let (positional, named) = split_args(args, arg_tys, first);
                self.construct_layer(def, name, positional, named, span)
            }
            _ => self.not_callable(at, Some(name)),
        }
    }

    /// `Attention(…)`: a new layer. Members are given by name; one left out
    /// starts from its initializer, and one without an initializer must be
    /// given. The layer's own sizes are renamed for this call, so the members
    /// given agree on them. Always a layer, so one mistake doesn't cascade.
    #[inline(never)]
    fn construct_layer(
        &mut self,
        def: DefId,
        name: &str,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        let built = Ty::Layer { def, own: false };
        let Some(info) = self.layers.get(&def) else {
            return built;
        };
        let mut values: Vec<(&'a str, Ty, bool)> = Vec::new();
        let mut methods: Vec<&'a str> = Vec::new();
        for (n, m) in &info.members {
            match m {
                Member::Value { ty, init, .. } => values.push((n, ty.clone(), *init)),
                Member::Method(_) => methods.push(n),
            }
        }
        let example = values.first().map_or("x", |v| v.0);
        if let Some((_, at)) = positional.first() {
            self.error(
                CheckErrorKind::Arguments,
                *at,
                format!("the members of `{name}` are given by name"),
                None,
                Some(format!("write `{name}({example}: …)`")),
            );
            return built;
        }
        let mut s = Subst::default();
        for var in self.vars_of(def) {
            let n = self.next_fresh();
            s.atoms.insert(var, Atom::Fresh(n));
        }
        let mut slots: Vec<Option<(Ty, Span)>> = vec![None; values.len()];
        for (label, ty, at) in named {
            match values.iter().position(|v| v.0 == label.name) {
                Some(i) if slots[i].is_none() => slots[i] = Some((ty, at)),
                Some(_) => self.error(
                    CheckErrorKind::Arguments,
                    label.span,
                    format!("member `{}` is given twice", label.name),
                    None,
                    None,
                ),
                None if methods.contains(&label.name) => self.error(
                    CheckErrorKind::Arguments,
                    label.span,
                    format!(
                        "`{}` is a method, not a member to build `{name}` with",
                        label.name
                    ),
                    None,
                    None,
                ),
                None => {
                    let hint = closest(label.name, values.iter().map(|v| v.0))
                        .map(|best| format!("did you mean `{best}`?"));
                    self.error(
                        CheckErrorKind::Arguments,
                        label.span,
                        format!("layer `{name}` has no member `{}`", label.name),
                        None,
                        hint,
                    );
                }
            }
        }
        let missing: Vec<&str> = values
            .iter()
            .zip(&slots)
            .filter(|(v, slot)| !v.2 && slot.is_none())
            .map(|(v, _)| v.0)
            .collect();
        if let Some(first) = missing.first() {
            let list = missing
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let have = if missing.len() == 1 { "has" } else { "have" };
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`{name}(…)` needs {list}, which {have} no initializer"),
                None,
                Some(format!("pass it by name: `{name}({first}: …)`")),
            );
        }
        let given: Vec<bool> = slots.iter().map(Option::is_some).collect();
        self.sizes_given(def, name, &given, span);
        let names: Vec<&'a str> = values.iter().map(|v| v.0).collect();
        let templates: Vec<Ty> = values.iter().map(|v| self.instantiate(&v.1, &s)).collect();
        self.bind_args(name, &names, &templates, &slots, &mut s, "member");
        built
    }

    /// Building a layer runs the initializers of the members not given; each
    /// layer size they read must come from a member that is given, one whose
    /// type carries it readably (`W: tensor[f32; Q, Q]` gives `Q`; see
    /// `readable_in`).
    /// Reports each size that nothing gives, at the call, with a member to
    /// pass as the hint. `given` follows the layer's params and buffers.
    #[inline(never)]
    fn sizes_given(&mut self, def: DefId, name: &str, given: &[bool], span: Span) {
        let Some(info) = self.layers.get(&def) else {
            return;
        };
        let members: Vec<(&'a str, Ty, Vec<DefId>, bool)> = info
            .members
            .iter()
            .filter_map(|(n, m)| match m {
                Member::Value {
                    ty, init, reads, ..
                } => Some((*n, ty.clone(), reads.clone(), *init)),
                Member::Method(_) => None,
            })
            .collect();
        let mut reported: Vec<DefId> = Vec::new();
        for (i, (member, _, reads, init)) in members.iter().enumerate() {
            if given.get(i).copied().unwrap_or(true) || !init {
                continue;
            }
            for &d in reads {
                let has = members
                    .iter()
                    .zip(given)
                    .any(|((_, ty, _, _), g)| *g && self.readable_in(ty, d));
                if has || reported.contains(&d) || self.hidden.contains(&d) {
                    continue;
                }
                reported.push(d);
                let size = self.res.def(d).name;
                let hint = members
                    .iter()
                    .find(|(_, ty, _, _)| self.readable_in(ty, d))
                    .map(|(m, ..)| format!("pass a member that has it, as in `{name}({m}: …)`"));
                self.error(
                    CheckErrorKind::LayerSize,
                    span,
                    format!(
                        "`{name}(…)` leaves the size `{size}` unknown: the initializer of `{member}` reads it, and no member given has it"
                    ),
                    None,
                    hint,
                );
            }
        }
    }

    /// A size read as a number where nothing passed in carries it readably,
    /// as `M` with `fn f(s: S[M])` when `S`'s dimension is in no field: it
    /// can't be known when the program runs.
    #[inline(never)]
    fn unreadable_size(&mut self, def: DefId, span: Span) {
        let ok = self.readable.as_ref().is_none_or(|r| r.contains(&def));
        if ok {
            return;
        }
        let name = self.res.def(def).name;
        self.error(
            CheckErrorKind::CannotInfer,
            span,
            format!(
                "the size `{name}` can't be read when the program runs: nothing passed in has it as a dimension of its own"
            ),
            None,
            Some(format!(
                "pass a value that has it, as in a parameter `x: tensor[f32; {name}]`"
            )),
        );
    }

    fn not_callable(&mut self, at: Span, name: Option<&str>) -> Ty {
        let message = match name {
            Some(name) => format!("`{name}` is not a function"),
            None => "only functions, structs and dtypes can be called".to_owned(),
        };
        self.error(CheckErrorKind::NotCallable, at, message, None, None);
        Ty::Error
    }

    fn bad_pipe(&mut self, at: Span) -> Ty {
        self.error(
            CheckErrorKind::NotCallable,
            at,
            "the right side of `|>` must be a function, as in `x |> relu` or `x |> f(a)`"
                .to_owned(),
            None,
            None,
        );
        Ty::Error
    }

    /// The rest of a call, once its arguments are typed: rename the callee's
    /// variables, pair the arguments, bind and check them, and give the
    /// return type.
    #[inline(never)]
    fn call_typed(
        &mut self,
        def: DefId,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
        own: bool,
    ) -> Ty {
        let Some(sig) = self.fns.get(&def) else {
            return Ty::Unknown;
        };
        let name = sig.name;
        let params: Vec<(&'a str, Ty)> = sig.params.clone();
        let ret = sig.ret.clone();
        let layer = sig.layer;

        // Rename the callee's variables for this call.
        let mut s = Subst::default();
        for var in self.vars_of(def) {
            match self.kind(var) {
                DefKind::DimVar { .. } => {
                    let n = self.next_fresh();
                    s.atoms.insert(var, Atom::Fresh(n));
                }
                DefKind::RankVar { .. } => {
                    let n = self.next_fresh();
                    s.rests.insert(var, Rest::Fresh(n));
                }
                DefKind::DtypeVar { .. } => {
                    // A `where` bound limits what this call's variable may become.
                    let kind = Kind::of_bound(self.bounds.get(&var).copied());
                    let v = self.infer.fresh(kind);
                    s.dtypes.insert(var, v);
                    self.settled.push(v);
                }
                _ => {}
            }
        }
        if let (Some(layer), false) = (layer, own) {
            s.unknown = self.vars_of(layer);
        }
        s.call_span = Some(span);
        // Each type variable a hole for this call (decision 171), filled by
        // the arguments or by the typed position the result meets.
        let example = self.result_example(def, &ret);
        self.open_type_vars(def, name, span, &example, &mut s);
        if let Some(caller) = self.current_fn {
            let mut types: Vec<(DefId, Ty)> =
                s.types.iter().map(|(p, t)| (*p, t.clone())).collect();
            types.sort_by_key(|(p, _)| p.0);
            self.calls.push(crate::generics::CallSite {
                caller,
                callee: def,
                types,
                at: span,
            });
        }
        self.call_sig(name, &params, &ret, s, positional, named, span)
    }

    /// A hole in `s` for each of `owner`'s type variables, named in the
    /// error if nothing fixes it: `` `first`'s `T` ``.
    pub(crate) fn open_type_vars(
        &mut self,
        owner: DefId,
        name: &str,
        at: Span,
        example: &str,
        s: &mut Subst,
    ) {
        for p in self.type_params_of(owner) {
            let param = self.res.def(p).name;
            let h = self.new_hole(at, format!("`{name}`'s `{param}`"), example.to_owned());
            s.types.insert(p, h);
        }
    }

    /// The annotation a hole's hint suggests for a call of `callee`: its
    /// return type with `i64` for each type variable (`Option[i64]`).
    fn result_example(&mut self, callee: DefId, ret: &Ty) -> String {
        let params = self.type_params_of(callee);
        if params.is_empty() {
            return "i64".to_owned();
        }
        let ints = vec![Ty::scalar(Dt::Known(crate::ty::i64_ty())); params.len()];
        let t = self.subst(ret, &params, &ints);
        self.show(&t)
    }

    /// A call of a signature whose variables `s` renames for this call: pair
    /// the arguments, bind and check them, and give the return type.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn call_sig(
        &mut self,
        name: &str,
        params: &[(&'a str, Ty)],
        ret: &Ty,
        mut s: Subst,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        let names: Vec<&'a str> = params.iter().map(|(n, _)| *n).collect();
        let Some(slots) = self.pair_args(name, &names, positional, named, span) else {
            return self.finish_call(ret, &mut s);
        };
        let templates: Vec<Ty> = params
            .iter()
            .map(|(_, t)| self.instantiate(t, &s))
            .collect();
        self.bind_args(name, &names, &templates, &slots, &mut s, "argument");
        for (want, slot) in templates.iter().zip(&slots) {
            if let Some((got, _)) = slot {
                self.loosen_beside(want, got);
            }
        }
        self.finish_call(ret, &mut s)
    }

    /// The return type of a call once its arguments are bound. A dtype
    /// variable no argument determined is unknown in it.
    fn finish_call(&mut self, ret: &Ty, s: &mut Subst) -> Ty {
        let mut open: Vec<DefId> = Vec::new();
        for (&d, &dt) in &s.dtypes {
            let undetermined = !s.determined.contains(&dt);
            let only_literals =
                s.spoiled.contains(&dt) && matches!(self.infer.resolve(dt), Dt::Var(_));
            if undetermined || only_literals {
                open.push(d);
            }
        }
        for d in open {
            s.dtypes.insert(d, Dt::Unknown);
        }
        self.record_obligations(s);
        self.finish(ret, s)
    }

    /// Records each bounded type variable's argument, checked once types
    /// settle (decision 167): `count(xs)` with `K: key` and a list of
    /// floats.
    pub(crate) fn record_obligations(&mut self, s: &Subst) {
        let mut bound: Vec<(DefId, Ty)> = s.types.iter().map(|(p, t)| (*p, t.clone())).collect();
        bound.sort_by_key(|(p, _)| p.0);
        for (p, ty) in bound {
            let Some(&kind) = self.type_bounds.get(&p) else {
                continue;
            };
            self.obligations.push(crate::generics::Obligation {
                ty,
                bound: kind,
                at: s.call_span.unwrap_or(Span::new(0, 0)),
                param: p,
                name: None,
            });
        }
    }

    /// Matches arguments to parameters by position, then by label. Reports
    /// extra, unknown, repeated and missing ones; `None` if any are missing.
    pub(crate) fn pair_args(
        &mut self,
        callee: &str,
        names: &[&'a str],
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Option<Vec<Option<(Ty, Span)>>> {
        let mut slots: Vec<Option<(Ty, Span)>> = vec![None; names.len()];
        let given = positional.len() + named.len();
        let mut unknown_label = false;
        for (i, arg) in positional.into_iter().enumerate() {
            if i < slots.len() {
                slots[i] = Some(arg);
            } else if i == slots.len() {
                let n = names.len();
                let s = if n == 1 { "" } else { "s" };
                let were = if given == 1 { "was" } else { "were" };
                self.error(
                    CheckErrorKind::Arguments,
                    arg.1,
                    format!("`{callee}` takes {n} argument{s}, but {given} {were} given"),
                    None,
                    None,
                );
            }
        }
        for (label, ty, at) in named {
            match names.iter().position(|n| *n == label.name) {
                Some(i) if slots[i].is_none() => slots[i] = Some((ty, at)),
                Some(_) => self.error(
                    CheckErrorKind::Arguments,
                    label.span,
                    format!("argument `{}` is already given by position", label.name),
                    None,
                    None,
                ),
                None => {
                    unknown_label = true;
                    let hint = closest(label.name, names.iter().copied())
                        .map(|best| format!("did you mean `{best}`?"));
                    self.error(
                        CheckErrorKind::Arguments,
                        label.span,
                        format!("`{callee}` has no parameter `{}`", label.name),
                        None,
                        hint,
                    );
                }
            }
        }
        // A misspelt label most likely meant a missing parameter: one mistake,
        // one error, so "missing" isn't reported on top of it.
        if unknown_label {
            return None;
        }
        let missing: Vec<&str> = names
            .iter()
            .zip(&slots)
            .filter(|(_, s)| s.is_none())
            .map(|(n, _)| *n)
            .collect();
        if missing.is_empty() {
            return Some(slots);
        }
        let list = missing
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let s = if missing.len() == 1 { "" } else { "s" };
        self.error(
            CheckErrorKind::Arguments,
            span,
            format!("`{callee}` is missing the argument{s} {list}"),
            None,
            None,
        );
        None
    }

    /// Binds and checks each argument against its parameter's type, in two
    /// passes: plain sizes and element types first, then everything with
    /// those bindings in place. So `f(x: tensor[f32; 2 * N], y: tensor[f32;
    /// N])` checks `x` against `2 * N` after `y` has bound `N`.
    pub(crate) fn bind_args(
        &mut self,
        callee: &str,
        names: &[&'a str],
        templates: &[Ty],
        slots: &[Option<(Ty, Span)>],
        s: &mut Subst,
        what: &str,
    ) {
        let mut bad = vec![false; templates.len()];
        for pass2 in [false, true] {
            for (i, slot) in slots.iter().enumerate() {
                let Some((got, _)) = slot else { continue };
                if !bad[i] && !self.bind_ty(&templates[i], got, s, pass2) {
                    bad[i] = true;
                }
            }
        }
        for (i, slot) in slots.iter().enumerate() {
            let Some((got, at)) = slot else { continue };
            // The branches of an `if` or a `match` given here must fit too
            // (decision 269), where the other arguments and the declaration
            // settle what they meet.
            let mut branch = None;
            if !bad[i] && self.joined.contains_key(&(at.start, at.end)) {
                let expected = self.apply(&templates[i], s, false);
                if self.is_settled(&expected) {
                    branch = self.branch_misfit(*at, &expected);
                }
            }
            let got = branch.as_ref().unwrap_or(got);
            if bad[i] || branch.is_some() {
                let expected = self.apply(&templates[i], s, false);
                let param = names.get(i).copied().unwrap_or("?");
                // An element type a bounded parameter doesn't take.
                if let (Ty::Tensor(x), Ty::Tensor(y)) = (&expected, got) {
                    if let Some(need) = self.misfit(x.dtype, y.dtype) {
                        self.element_error(callee, param, need, y.dtype, *at);
                        continue;
                    }
                }
                let (e, g) = (self.show(&expected), self.show(got));
                // The hint only when converting fixes it: the shapes fit.
                let hint = match (&expected, got) {
                    (Ty::Tensor(e), Ty::Tensor(g)) if self.shapes_fit(&g.shape, &e.shape) => {
                        self.fill_hint(*at, e.dtype)
                    }
                    _ => self.list_hint(got, &expected),
                };
                self.error(
                    CheckErrorKind::Mismatch,
                    *at,
                    format!("mismatched types: {what} `{param}` of `{callee}` should be `{e}`, but this is `{g}`"),
                    None,
                    hint,
                );
            }
        }
    }

    /// The kind a bounded parameter's element type `want` (an open variable)
    /// needs, if the argument's `got` can't be of it: a known type outside the
    /// bound, or the function's own `E` whose bound doesn't guarantee it.
    pub(crate) fn misfit(&mut self, want: Dt, got: Dt) -> Option<Kind> {
        let Dt::Var(_) = self.infer.resolve(want) else {
            return None;
        };
        let need = self.infer.kind(want)?;
        let fits = match self.infer.resolve(got) {
            Dt::Known(e) => crate::infer::Infer::admits(need, e),
            Dt::Param(p) => self.infer.param_within(p, need),
            Dt::Var(_) | Dt::Unknown | Dt::Weak(_) => true,
        };
        (need != Kind::Any && !fits).then_some(need)
    }

    /// "`exp` needs a float element type for `x`, but this is `i64`", with a
    /// conversion as the hint; or, for the function's own `E`, the bound it
    /// lacks.
    pub(crate) fn element_error(
        &mut self,
        callee: &str,
        param: &str,
        need: Kind,
        got: Dt,
        at: Span,
    ) {
        let (a, target, bound) = match need {
            Kind::Float => ("a float", "f32", "float"),
            Kind::Int => ("an integer", "i64", "int"),
            _ => ("a numeric", "f32", "number"),
        };
        let (message, hint) = match self.infer.resolve(got) {
            Dt::Param(p) => {
                let name = self.res.defs.get(p.0 as usize).map_or("E", |d| d.name);
                (
                    format!(
                        "`{callee}` needs {a} element type for `{param}`, but `{name}` isn't bound to one"
                    ),
                    format!("bound it in the signature: `where {name}: {bound}`"),
                )
            }
            other => {
                let shown = self.show_dt(other);
                let target_dt = ElemType::from_name(target).map_or(Dt::Unknown, Dt::Known);
                let hint = self
                    .fill_hint(at, target_dt)
                    .unwrap_or_else(|| format!("convert, as in `{target}({})`", self.text(at)));
                (
                    format!(
                        "`{callee}` needs {a} element type for `{param}`, but this is `{shown}`"
                    ),
                    hint,
                )
            }
        };
        self.error(CheckErrorKind::Mismatch, at, message, None, Some(hint));
    }

    /// A struct built with named arguments: `Config(d_model: 512, …)`. Its
    /// dimensions are inferred from the fields. The arguments are already
    /// typed.
    #[inline(never)]
    fn construct(
        &mut self,
        def: DefId,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        let Some(info) = self.structs.get(&def) else {
            return Ty::Unknown;
        };
        let name = info.name;
        let dims = info.dims.clone();
        let type_params = info.type_params.clone();
        let fields: Vec<(&'a str, Ty)> = info.fields.clone();
        let mut s = Subst::at(span);
        for &d in &dims {
            let n = self.next_fresh();
            s.atoms.insert(d, Atom::Fresh(n));
        }
        let example = self.example_annotation(def);
        self.open_type_vars(def, name, span, &example, &mut s);
        if let Some((_, at)) = positional.first() {
            let example = fields.first().map_or("x", |f| f.0);
            self.error(
                CheckErrorKind::Arguments,
                *at,
                format!("the fields of `{name}` are given by name"),
                None,
                Some(format!("write `{name}({example}: …)`")),
            );
            return Ty::Error;
        }
        let names: Vec<&'a str> = fields.iter().map(|(n, _)| *n).collect();
        let Some(slots) = self.pair_args(name, &names, Vec::new(), named, span) else {
            return Ty::Error;
        };
        let templates: Vec<Ty> = fields
            .iter()
            .map(|(_, t)| self.instantiate(t, &s))
            .collect();
        self.bind_args(name, &names, &templates, &slots, &mut s, "field");
        let dims = dims
            .iter()
            .map(|d| match s.atoms.get(d) {
                Some(&fresh) => self.finish_dim(&Dim::Known(Poly::atom(fresh)), &s),
                None => Dim::Unknown,
            })
            .collect();
        self.record_obligations(&s);
        let args: Vec<Ty> = type_params
            .iter()
            .map(|p| s.types.get(p).cloned().unwrap_or(Ty::Unknown))
            .collect();
        Ty::Struct { def, dims, args }
    }

    /// A conversion: `f32(x)` keeps `x`'s shape and changes its element type.
    /// The arguments are already typed.
    #[inline(never)]
    fn convert(
        &mut self,
        target: Dt,
        name: &str,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        if let Some((label, _, _)) = named.first() {
            self.error(
                CheckErrorKind::Arguments,
                label.span,
                format!("`{name}(…)` takes one value, without a label"),
                None,
                None,
            );
            return Ty::Error;
        }
        let [(arg, at)] = positional.as_slice() else {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`{name}(…)` converts exactly one value"),
                None,
                None,
            );
            return Ty::Error;
        };
        match arg {
            Ty::Tensor(t) => {
                let keep = matches!(target, Dt::Known(e) if is_int(e));
                Ty::from_tensor(TensorTy {
                    dtype: target,
                    shape: t.shape.clone(),
                    value: if keep { t.value.clone() } else { None },
                })
            }
            Ty::Unknown => Ty::tensor(target, Shape::unknown()),
            Ty::Error => Ty::Error,
            other if self.unsettled(other, &format!("`{name}(…)`"), *at, *at, None) => Ty::Error,
            other => {
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    *at,
                    format!("`{name}(…)` converts numbers and tensors, not `{shown}`"),
                    None,
                    None,
                );
                Ty::Error
            }
        }
    }

    /// The method `name` of `base`, and whether `base` is `self`; or the type
    /// of the call when there is none (an error, already reported, or unknown).
    /// `start` is where `base` starts in the source.
    fn method_target(
        &mut self,
        base: Ty,
        name: Ident<'a>,
        start: usize,
    ) -> Result<(DefId, bool), Ty> {
        let (layer, own) = match base {
            Ty::Layer { def, own } => (def, own),
            Ty::Unknown => {
                self.method_calls
                    .push((name.span, Called::Named(name.name)));
                return Err(base);
            }
            Ty::Error => return Err(base),
            other => {
                if self.unsettled_base(&other, name, start) {
                    return Err(Ty::Error);
                }
                let shown = self.show(&other);
                self.error(
                    CheckErrorKind::NoField,
                    name.span,
                    format!("`{shown}` has no methods"),
                    None,
                    None,
                );
                return Err(Ty::Error);
            }
        };
        let found = self.layers.get(&layer).and_then(|info| {
            info.members
                .iter()
                .find(|(n, _)| *n == name.name)
                .map(|(_, m)| match m {
                    Member::Method(def) => Ok(*def),
                    Member::Value { .. } => Err(()),
                })
        });
        match found {
            Some(Ok(def)) => {
                self.method_calls.push((name.span, Called::Method(def)));
                Ok((def, own))
            }
            Some(Err(())) => {
                self.error(
                    CheckErrorKind::NoField,
                    name.span,
                    format!("`{}` is a member, not a method", name.name),
                    None,
                    Some(format!("read it without parentheses: `.{}`", name.name)),
                );
                Err(Ty::Error)
            }
            None => {
                self.no_member(layer, name);
                Err(Ty::Error)
            }
        }
    }

    fn no_member(&mut self, layer: DefId, name: Ident<'a>) {
        let Some(info) = self.layers.get(&layer) else {
            return;
        };
        let layer_name = info.name;
        let hint = closest(name.name, info.members.iter().map(|(n, _)| *n))
            .map(|best| format!("did you mean `{best}`?"));
        self.error(
            CheckErrorKind::NoField,
            name.span,
            format!("layer `{layer_name}` has no member `{}`", name.name),
            None,
            hint,
        );
    }

    // ----- Fields and indexing -----

    /// `base.name`: a struct's field, a layer's member, or a tensor's `.T`.
    fn field(&mut self, base: Ty, name: Ident<'a>, span: Span) -> Ty {
        match base {
            Ty::Struct { def, dims, args } => {
                let Some(info) = self.structs.get(&def) else {
                    return Ty::Unknown;
                };
                let struct_name = info.name;
                let params = info.type_params.clone();
                let map: HashMap<DefId, Dim> = info.dims.iter().copied().zip(dims).collect();
                match info.fields.iter().find(|(n, _)| *n == name.name) {
                    Some((_, ty)) => {
                        let ty = ty.clone();
                        let ty = self.subst(&ty, &params, &args);
                        self.subst_dims(&ty, &map)
                    }
                    None => {
                        let hint = closest(name.name, info.fields.iter().map(|(n, _)| *n))
                            .map(|best| format!("did you mean `{best}`?"));
                        self.error(
                            CheckErrorKind::NoField,
                            name.span,
                            format!("struct `{struct_name}` has no field `{}`", name.name),
                            None,
                            hint,
                        );
                        Ty::Error
                    }
                }
            }
            Ty::Layer { def, own } => {
                let member = self.layers.get(&def).and_then(|info| {
                    info.members
                        .iter()
                        .find(|(n, _)| *n == name.name)
                        .map(|(_, m)| match m {
                            Member::Value { ty, .. } => Some(ty.clone()),
                            Member::Method(_) => None,
                        })
                });
                match member {
                    Some(Some(ty)) if own => ty,
                    Some(Some(ty)) => {
                        let map: HashMap<DefId, Dim> = self
                            .vars_of(def)
                            .into_iter()
                            .map(|d| (d, Dim::Unknown))
                            .collect();
                        self.subst_dims(&ty, &map)
                    }
                    Some(None) => {
                        self.error(
                            CheckErrorKind::NoField,
                            name.span,
                            format!("`{}` is a method; call it", name.name),
                            None,
                            Some(format!("write `.{}(…)`", name.name)),
                        );
                        Ty::Error
                    }
                    None => {
                        self.no_member(def, name);
                        Ty::Error
                    }
                }
            }
            Ty::Tensor(t) if name.name == "T" => self.transpose(*t, span),
            Ty::Tensor(_) => {
                self.error(
                    CheckErrorKind::NoField,
                    name.span,
                    format!("tensors have no field `{}`", name.name),
                    None,
                    Some("`.T` swaps the last two dimensions".to_owned()),
                );
                Ty::Error
            }
            Ty::Unknown | Ty::Error => base,
            other => {
                if self.unsettled_base(&other, name, span.start) {
                    return Ty::Error;
                }
                let shown = self.show(&other);
                let hint = match &other {
                    Ty::Enum { def, .. } => Some(self.match_hint(*def)),
                    _ => None,
                };
                self.error(
                    CheckErrorKind::NoField,
                    name.span,
                    format!("`{shown}` has no fields"),
                    None,
                    hint,
                );
                Ty::Error
            }
        }
    }

    /// Notes `base.name` on a value whose type is still open; false if it isn't.
    #[inline(never)]
    fn unsettled_base(&mut self, base: &Ty, name: Ident<'a>, start: usize) -> bool {
        // Up to the dot, which `report_unsettled` leaves out.
        let of = Span::new(start, name.span.start);
        self.unsettled(base, &format!("`.{}`", name.name), of, name.span, None)
    }

    /// `x.T`: the last two dimensions swapped.
    pub(crate) fn transpose(&mut self, t: TensorTy, span: Span) -> Ty {
        let mut shape = t.shape;
        let tail = if shape.rest.is_some() {
            &mut shape.suffix
        } else {
            &mut shape.prefix
        };
        let n = tail.len();
        if n >= 2 {
            tail.swap(n - 2, n - 1);
        } else if shape.rest.is_none() {
            self.error(
                CheckErrorKind::WrongOperand,
                span,
                format!("`.T` needs at least two dimensions; this has {n}"),
                None,
                None,
            );
            return Ty::Error;
        } else {
            shape = Shape::unknown();
        }
        Ty::tensor(t.dtype, shape)
    }

    /// `base[indices]`: an integer index drops a dimension, a range slices it.
    /// The indices are typed first, in a small frame (they may hold nested
    /// brackets); the shape is worked out afterwards.
    fn index(&mut self, base: Ty, base_expr: &Expr<'a>, indices: &[Expr<'a>], span: Span) -> Ty {
        // A map takes a key, typed in the context of its key type (Stage
        // G3c). This is the recursion path of `a[a[…]]`, so the map's work
        // is out of line: the context before, the key's type after.
        self.index_context(&base, indices);
        let mut items = Vec::with_capacity(indices.len());
        for idx in indices {
            if let ExprKind::Range { start, end } = &idx.kind {
                let lo = start.as_deref().map(|s| (self.expr(s), s.span));
                let hi = end.as_deref().map(|e| (self.expr(e), e.span));
                items.push(self.slice_item(idx.span, lo, hi));
            } else {
                let t = self.expr(idx);
                self.index_item(&t, idx.span, &base);
                items.push(IndexItem::At(value_of(&t)));
            }
        }
        self.index_apply(base, base_expr, &items, indices, span)
    }

    /// A slice index, from its bounds' types.
    #[inline(never)]
    fn slice_item(
        &mut self,
        at: Span,
        lo: Option<(Ty, Span)>,
        hi: Option<(Ty, Span)>,
    ) -> IndexItem {
        let lo = match lo {
            Some((t, s)) => {
                self.int_operand(&t, s, "a slice's start");
                value_of(&t)
            }
            None => Some(Poly::constant(0)),
        };
        let hi = hi.map(|(t, s)| {
            self.int_operand(&t, s, "a slice's end");
            value_of(&t)
        });
        self.record(at, &Ty::Range);
        IndexItem::Slice { lo, hi }
    }

    /// Checks that a position index is an integer; a map's key is checked
    /// in `index_map` instead, and the index of a value of unknown type,
    /// which may be a map (Stage G3c), when the program runs.
    #[inline(never)]
    fn index_item(&mut self, t: &Ty, at: Span, base: &Ty) {
        if matches!(base, Ty::Unknown | Ty::Error) || self.is_map(base) {
            return;
        }
        // Not known yet: that is the error, and `index_apply` reports it.
        if matches!(base, Ty::Hole(_)) && self.has_open_hole(base) {
            return;
        }
        if !self.is_int_scalar(t) {
            if self.lacks_int(t, "an index", at) || self.unsettled(t, "an index", at, at, None) {
                return;
            }
            let shown = self.show(t);
            let hint = match t {
                Ty::Tensor(s) if s.shape.is_scalar() => {
                    self.fill_hint(at, Dt::Known(crate::ty::i64_ty()))
                }
                _ => None,
            }
            .unwrap_or_else(|| "slice with a range, as in `x[1..]`".to_owned());
            self.error(
                CheckErrorKind::Index,
                at,
                format!("an index must be an integer, not `{shown}`"),
                None,
                Some(hint),
            );
        }
    }

    /// For a map, the key type as the context of a key literal (decision
    /// 200).
    #[inline(never)]
    fn index_context(&mut self, base: &Ty, indices: &[Expr<'a>]) {
        if !self.is_map(base) {
            return;
        }
        let map = self.resolve_holes(base.clone());
        if let ([key], Some((k, _))) = (indices, map.map_args()) {
            if !matches!(key.kind, ExprKind::Range { .. }) {
                let k = k.clone();
                self.expect_list(key, &k);
            }
        }
    }

    /// The type of `base[…]` once the indices are known.
    #[inline(never)]
    fn index_apply(
        &mut self,
        base: Ty,
        base_expr: &Expr<'a>,
        items: &[IndexItem],
        indices: &[Expr<'a>],
        span: Span,
    ) -> Ty {
        let base = self.resolve_holes(base);
        let t = match base {
            Ty::Tensor(t) => t,
            Ty::Unknown | Ty::Error => return base,
            Ty::Str => return self.index_text(base_expr, items, span),
            Ty::List { .. } => return self.index_list(base, items, span),
            Ty::Map { .. } => return self.index_map(&base, items, indices, span),
            other if self.unsettled(&other, "indexing", base_expr.span, span, None) => {
                return Ty::Error;
            }
            other => {
                let shown = self.show(&other);
                self.error(
                    CheckErrorKind::Index,
                    span,
                    format!("`{shown}` can't be indexed"),
                    None,
                    None,
                );
                return Ty::Error;
            }
        };
        let Some(dims) = t.shape.dims() else {
            return Ty::tensor(t.dtype, Shape::unknown());
        };
        if items.len() > dims.len() {
            let n = dims.len();
            let s = if n == 1 { "" } else { "s" };
            let shape = shape_text(&t.shape, &self.namer());
            self.error(
                CheckErrorKind::Index,
                span,
                format!(
                    "`{}` has {n} dimension{s}, but {} indices were given",
                    self.text(base_expr.span),
                    items.len()
                ),
                Some(shape),
                None,
            );
            return Ty::Error;
        }
        let mut out = Vec::with_capacity(dims.len());
        for (i, d) in dims.iter().enumerate() {
            match items.get(i) {
                None => out.push(d.clone()),
                Some(IndexItem::At(_)) => {}
                Some(IndexItem::Slice { lo, hi }) => {
                    let hi = match hi {
                        Some(h) => h.clone(),
                        None => d.poly().cloned(),
                    };
                    let size = match (lo, hi) {
                        (Some(lo), Some(hi)) => hi.sub(lo).map_or(Dim::Unknown, Dim::Known),
                        _ => Dim::Unknown,
                    };
                    out.push(size);
                }
            }
        }
        Ty::tensor(t.dtype, Shape::known(out))
    }

    /// `xs[i]`, an element, or `xs[a..b]`, a list (Stage G3b, decision
    /// 184); one index or one range. Bounds are checked when the program
    /// runs.
    #[inline(never)]
    fn index_list(&mut self, list: Ty, items: &[IndexItem], span: Span) -> Ty {
        let [item] = items else {
            self.error(
                CheckErrorKind::Index,
                span,
                format!("a list takes one index or one range, not {}", items.len()),
                None,
                Some("read an element as `xs[i]`, or a part as `xs[a..b]`".to_owned()),
            );
            return Ty::Error;
        };
        match item {
            IndexItem::At(_) => list.list_elem().cloned().unwrap_or(Ty::Unknown),
            IndexItem::Slice { .. } => list,
        }
    }

    /// `m[k]` (Stage G3c, decision 164): one key, of the map's key type; a
    /// missing key is an error when the program runs.
    #[inline(never)]
    fn index_map(&mut self, map: &Ty, items: &[IndexItem], indices: &[Expr<'a>], span: Span) -> Ty {
        let (k, v) = map
            .map_args()
            .map_or((Ty::Unknown, Ty::Unknown), |(k, v)| (k.clone(), v.clone()));
        match (items, indices) {
            ([IndexItem::At(_)], [key]) => {
                // The key's type, as `expr` recorded it.
                let t = self
                    .types
                    .iter()
                    .rev()
                    .find(|(s, _)| *s == key.span)
                    .map_or(Ty::Unknown, |(_, t)| t.clone());
                if self.fits(&t, &k) {
                    return v;
                }
                let (want, got) = (self.show(&k), self.show(&t));
                self.error(
                    CheckErrorKind::Mismatch,
                    key.span,
                    format!("this map's keys are `{want}`, not `{got}`"),
                    None,
                    None,
                );
            }
            ([IndexItem::Slice { .. }], _) => self.error(
                CheckErrorKind::Index,
                span,
                "a map is read by a key, not sliced".to_owned(),
                None,
                Some("read a value as `m[k]`; `keys(m)` lists the keys".to_owned()),
            ),
            _ => self.error(
                CheckErrorKind::Index,
                span,
                format!("a map takes one key, not {}", items.len()),
                None,
                Some("read a value as `m[k]`".to_owned()),
            ),
        }
        Ty::Error
    }

    /// `s[i]` or `s[a..b]` on a `str` (decisions 105 and 113). One integer,
    /// a byte offset, gives the byte there as a `u8`; one range gives the
    /// `str` between two byte offsets, which must both lie on character
    /// boundaries. When the text and the offsets are all known here (a
    /// literal, or a constant holding one; integer literals or constants),
    /// an offset out of range or inside a character is a compile error;
    /// otherwise the interpreter checks it when the program runs.
    #[inline(never)]
    fn index_text(&mut self, base_expr: &Expr<'a>, items: &[IndexItem], span: Span) -> Ty {
        let [item] = items else {
            self.error(
                CheckErrorKind::Index,
                span,
                format!("a `str` takes one index or one range, not {}", items.len()),
                None,
                Some("read a byte as `s[i]`, or a part as `s[a..b]`".to_owned()),
            );
            return Ty::Error;
        };
        let text = self.known_text(base_expr);
        match item {
            IndexItem::At(v) => {
                let at = v.as_ref().and_then(|p| self.fold(p));
                if let (Some(text), Some(i)) = (&text, at) {
                    if let Some(message) = crate::text::byte_error(text, i.into()) {
                        self.error(CheckErrorKind::Index, span, message, None, None);
                        return Ty::Error;
                    }
                }
                Ty::scalar(Dt::Known(ElemType::Num(efe_parser::Dtype::U8)))
            }
            IndexItem::Slice { lo, hi } => {
                if let Some(text) = &text {
                    let len = i64::try_from(text.len()).unwrap_or(i64::MAX);
                    let lo = lo.as_ref().and_then(|p| self.fold(p));
                    let hi = match hi {
                        None => Some(len),
                        Some(h) => h.as_ref().and_then(|p| self.fold(p)),
                    };
                    if let Some((message, hint)) =
                        crate::text::slice_error(text, lo.map(i128::from), hi.map(i128::from))
                    {
                        self.error(CheckErrorKind::Index, span, message, None, hint);
                        return Ty::Error;
                    }
                }
                Ty::Str
            }
        }
    }

    /// The text of a `str` expression when it is known here: a literal, a
    /// constant whose value is one, or either in parentheses (looked
    /// through in a loop: they may be 256 deep).
    pub(crate) fn known_text(&self, e: &Expr<'a>) -> Option<String> {
        let mut e = e;
        while let ExprKind::Paren(inner) = &e.kind {
            e = inner;
        }
        match &e.kind {
            ExprKind::Lit(Lit::Str(raw)) => Some(efe_lexer::unescape(raw).into_owned()),
            ExprKind::Name(_) | ExprKind::Field { .. } => {
                let def = self.value_def(e)?;
                self.const_texts.get(&def).cloned()
            }
            _ => None,
        }
    }

    // ----- Instantiating and binding signatures -----

    /// The declarations of `owner`'s dimension, rank and dtype variables.
    pub(crate) fn vars_of(&self, owner: DefId) -> Vec<DefId> {
        self.var_owners.get(&owner).cloned().unwrap_or_default()
    }

    pub(crate) fn next_fresh(&mut self) -> u32 {
        self.fresh = self.fresh.wrapping_add(1);
        self.fresh
    }

    /// `ty` with the callee's variables renamed for one call.
    pub(crate) fn instantiate(&self, ty: &Ty, s: &Subst) -> Ty {
        let dim = |d: &Dim| -> Dim {
            let Dim::Known(p) = d else {
                return Dim::Unknown;
            };
            if p.atoms()
                .any(|a| matches!(a, Atom::Name(n) if s.unknown.contains(&n)))
            {
                return Dim::Unknown;
            }
            let renamed = p.substitute(&mut |a| match a {
                Atom::Name(n) => s.atoms.get(&n).map(|&f| Poly::atom(f)),
                Atom::Fresh(_) => None,
            });
            renamed.map_or(Dim::Unknown, Dim::Known)
        };
        match ty {
            Ty::Tensor(t) => {
                let dtype = match t.dtype {
                    Dt::Param(d) => s.dtypes.get(&d).copied().unwrap_or(t.dtype),
                    other => other,
                };
                let rest = t.shape.rest.map(|r| match r {
                    Rest::Param(d) => s.rests.get(&d).copied().unwrap_or(r),
                    other => other,
                });
                Ty::from_tensor(TensorTy {
                    dtype,
                    shape: Shape {
                        prefix: t.shape.prefix.iter().map(dim).collect(),
                        rest,
                        suffix: t.shape.suffix.iter().map(dim).collect(),
                    },
                    value: None,
                })
            }
            Ty::Struct { def, dims, args } => Ty::Struct {
                def: *def,
                dims: dims.iter().map(dim).collect(),
                args: args.iter().map(|a| self.instantiate(a, s)).collect(),
            },
            Ty::Enum { .. } | Ty::List { .. } | Ty::Map { .. } => {
                ty.map_type_args(|a| self.instantiate(a, s))
            }
            Ty::Param(p) => s.types.get(p).cloned().unwrap_or(Ty::Param(*p)),
            other => other.clone(),
        }
    }

    /// A size with the call's bindings in place. With `finish`, a fresh size
    /// still unbound becomes unknown.
    fn apply_dim(&self, d: &Dim, s: &Subst, finish: bool) -> Dim {
        let Dim::Known(p) = d else {
            return Dim::Unknown;
        };
        let mut unknown = false;
        let out = p.substitute(&mut |a| match a {
            Atom::Fresh(n) => match s.dims.get(&n) {
                Some(Dim::Known(q)) => Some(q.clone()),
                Some(Dim::Unknown) => {
                    unknown = true;
                    None
                }
                None => {
                    if finish {
                        unknown = true;
                    }
                    None
                }
            },
            Atom::Name(_) => None,
        });
        match out {
            Ok(p) if !unknown => Dim::Known(p),
            _ => Dim::Unknown,
        }
    }

    fn finish_dim(&self, d: &Dim, s: &Subst) -> Dim {
        self.apply_dim(d, s, true)
    }

    /// `ty` with the call's bindings in place.
    fn apply(&self, ty: &Ty, s: &Subst, finish: bool) -> Ty {
        match ty {
            Ty::Tensor(t) => {
                let mut shape = Shape {
                    prefix: t
                        .shape
                        .prefix
                        .iter()
                        .map(|d| self.apply_dim(d, s, finish))
                        .collect(),
                    rest: t.shape.rest,
                    suffix: t
                        .shape
                        .suffix
                        .iter()
                        .map(|d| self.apply_dim(d, s, finish))
                        .collect(),
                };
                if let Some(Rest::Fresh(n)) = shape.rest {
                    match s.rest_dims.get(&n) {
                        Some(Some(dims)) => {
                            let mut all = std::mem::take(&mut shape.prefix);
                            all.extend(dims.iter().cloned());
                            all.append(&mut shape.suffix);
                            shape = Shape::known(all);
                        }
                        Some(None) => shape.rest = Some(Rest::Unknown),
                        None if finish => shape.rest = Some(Rest::Unknown),
                        None => {}
                    }
                }
                Ty::tensor(t.dtype, shape)
            }
            Ty::Struct { def, dims, args } => Ty::Struct {
                def: *def,
                dims: dims.iter().map(|d| self.apply_dim(d, s, finish)).collect(),
                args: args.iter().map(|a| self.apply(a, s, finish)).collect(),
            },
            Ty::Enum { .. } | Ty::List { .. } | Ty::Map { .. } => {
                ty.map_type_args(|a| self.apply(a, s, finish))
            }
            other => other.clone(),
        }
    }

    /// The return type of a call, with its bindings in place.
    fn finish(&mut self, ret: &Ty, s: &Subst) -> Ty {
        let inst = self.instantiate(ret, s);
        self.apply(&inst, s, true)
    }

    /// Matches an argument of type `got` to the parameter template `t`. Pass
    /// one binds plain sizes, rests and element types; pass two checks the
    /// rest with those bindings. False on a mismatch.
    fn bind_ty(&mut self, t: &Ty, got: &Ty, s: &mut Subst, pass2: bool) -> bool {
        match (t, got) {
            (a, b) if a.is_gradual() || b.is_gradual() => {
                // A value of unknown type fixes nothing, and makes the holes
                // it meets unknown too: gradual in, gradual out.
                self.holes_unknown(a);
                self.holes_unknown(b);
                if let (Ty::Tensor(t), false) = (a, pass2) {
                    s.spoiled.push(t.dtype);
                }
                true
            }
            // A type variable of the callee, a hole for this call (Stage
            // G3a): the arguments fill it, and must agree.
            (Ty::Hole(h), g) => {
                let h = Ty::Hole(*h);
                self.fits(g, &h)
            }
            // A value whose type argument nothing fixed yet meets a typed
            // position (decision 171).
            (t, Ty::Hole(h)) => {
                let inst = self.instantiate(t, s);
                self.fill_hole(*h, &inst, true)
            }

            (_, Ty::Never) => true,
            (Ty::Tensor(t), Ty::Tensor(g)) => {
                if !pass2 {
                    if self.infer.unify(t.dtype, g.dtype).is_err() {
                        return false;
                    }
                    if self.infer.resolve(g.dtype) == Dt::Unknown {
                        s.spoiled.push(t.dtype);
                    } else {
                        s.determined.push(t.dtype);
                    }
                }
                self.bind_shape(&t.shape, &g.shape, s, pass2)
            }
            (
                Ty::Struct {
                    def: a,
                    dims: x,
                    args: ta,
                },
                Ty::Struct {
                    def: b,
                    dims: y,
                    args: ga,
                },
            ) => {
                a == b
                    && x.iter().zip(y).all(|(p, q)| self.bind_dim(p, q, s, pass2))
                    && self.bind_type_args(ta, ga, s, pass2)
            }
            (Ty::Layer { def: a, .. }, Ty::Layer { def: b, .. }) => a == b,
            (Ty::Enum { def: a, args: ta }, Ty::Enum { def: b, args: ga }) => {
                a == b && self.bind_type_args(ta, ga, s, pass2)
            }
            (Ty::List { args: ta }, Ty::List { args: ga })
            | (Ty::Map { args: ta }, Ty::Map { args: ga }) => self.bind_type_args(ta, ga, s, pass2),
            (Ty::Param(a), Ty::Param(b)) => a == b,
            (Ty::Str, Ty::Str) | (Ty::Unit, Ty::Unit) | (Ty::Range, Ty::Range) => true,
            _ => false,
        }
    }

    /// Type arguments, pairwise; a list left out (`Option` alone) fits any.
    fn bind_type_args(&mut self, t: &[Ty], g: &[Ty], s: &mut Subst, pass2: bool) -> bool {
        if t.is_empty() || g.is_empty() {
            return true;
        }
        t.len() == g.len() && t.iter().zip(g).all(|(a, b)| self.bind_ty(a, b, s, pass2))
    }

    fn bind_shape(&mut self, t: &Shape, g: &Shape, s: &mut Subst, pass2: bool) -> bool {
        let zip_ok =
            |this: &mut Self, a: &[Dim], b: &[Dim], from_end: bool, s: &mut Subst| -> bool {
                if from_end {
                    a.iter()
                        .rev()
                        .zip(b.iter().rev())
                        .all(|(x, y)| this.bind_dim(x, y, s, pass2))
                } else {
                    a.iter().zip(b).all(|(x, y)| this.bind_dim(x, y, s, pass2))
                }
            };
        match (t.rest, g.rest) {
            (None, None) => {
                t.prefix.len() == g.prefix.len() && zip_ok(self, &t.prefix, &g.prefix, false, s)
            }
            (Some(Rest::Fresh(k)), None) => {
                let (p, q) = (t.prefix.len(), t.suffix.len());
                let n = g.prefix.len();
                if n < p + q {
                    return false;
                }
                let middle = g.prefix[p..n - q].to_vec();
                if !pass2 {
                    s.rest_dims.entry(k).or_insert_with(|| Some(middle.clone()));
                } else if let Some(Some(bound)) = s.rest_dims.get(&k).cloned() {
                    if bound.len() != middle.len()
                        || !bound.iter().zip(&middle).all(|(x, y)| self.dim_eq(x, y))
                    {
                        return false;
                    }
                }
                zip_ok(self, &t.prefix, &g.prefix[..p], false, s)
                    && zip_ok(self, &t.suffix, &g.prefix[n - q..], false, s)
            }
            (Some(Rest::Fresh(k)), Some(_)) => {
                if !pass2 {
                    s.rest_dims.entry(k).or_insert(None);
                }
                zip_ok(self, &t.prefix, &g.prefix, false, s)
                    && zip_ok(self, t.known_tail(), g.known_tail(), true, s)
            }
            (None, Some(Rest::Param(_) | Rest::Fresh(_))) => false,
            _ => {
                zip_ok(self, &t.prefix, &g.prefix, false, s)
                    && zip_ok(self, t.known_tail(), g.known_tail(), true, s)
            }
        }
    }

    fn bind_dim(&mut self, t: &Dim, got: &Dim, s: &mut Subst, pass2: bool) -> bool {
        let t = self.apply_dim(t, s, false);
        let (Dim::Known(p), Dim::Known(_)) = (&t, got) else {
            return true;
        };
        if !pass2 {
            if let Some(Atom::Fresh(k)) = p.as_atom() {
                s.dims.entry(k).or_insert_with(|| got.clone());
            }
            return true;
        }
        if p.atoms().any(|a| matches!(a, Atom::Fresh(_))) {
            return true;
        }
        self.dim_eq(&t, got)
    }

    /// `ty` with the sizes named in `map` replaced: a struct's or a layer's
    /// own sizes, as seen through one value.
    fn subst_dims(&self, ty: &Ty, map: &HashMap<DefId, Dim>) -> Ty {
        let dim = |d: &Dim| -> Dim {
            let Dim::Known(p) = d else {
                return Dim::Unknown;
            };
            let mut unknown = false;
            let out = p.substitute(&mut |a| match a {
                Atom::Name(n) => match map.get(&n) {
                    Some(Dim::Known(q)) => Some(q.clone()),
                    Some(Dim::Unknown) => {
                        unknown = true;
                        None
                    }
                    None => None,
                },
                Atom::Fresh(_) => None,
            });
            match out {
                Ok(p) if !unknown => Dim::Known(p),
                _ => Dim::Unknown,
            }
        };
        match ty {
            Ty::Tensor(t) => Ty::from_tensor(TensorTy {
                dtype: t.dtype,
                shape: Shape {
                    prefix: t.shape.prefix.iter().map(dim).collect(),
                    rest: t.shape.rest,
                    suffix: t.shape.suffix.iter().map(dim).collect(),
                },
                value: None,
            }),
            Ty::Struct { def, dims, args } => Ty::Struct {
                def: *def,
                dims: dims.iter().map(dim).collect(),
                args: args.iter().map(|a| self.subst_dims(a, map)).collect(),
            },
            Ty::Enum { .. } | Ty::List { .. } | Ty::Map { .. } => {
                ty.map_type_args(|a| self.subst_dims(a, map))
            }
            other => other.clone(),
        }
    }
}

/// A scalar integer's value as a size, if known.
pub(crate) fn value_of(ty: &Ty) -> Option<Poly> {
    match ty {
        Ty::Tensor(t) => t.value.clone(),
        _ => None,
    }
}

/// The top of the evaluator's value stack.
fn pop(values: &mut Vec<Ty>) -> Ty {
    values.pop().unwrap_or(Ty::Error)
}

/// The top `n` values, in the order they were pushed.
fn pop_n(values: &mut Vec<Ty>, n: usize) -> Vec<Ty> {
    let at = values.len().saturating_sub(n);
    let mut out = values.split_off(at);
    out.resize(n, Ty::Error);
    out
}

fn is_module_member(res: &ResolveOutput<'_>, span: Span) -> bool {
    // `module.Enum` in `module.Enum.Variant` is a type qualifier. Both
    // this and an exported value have no receiver expression.
    res.use_at(span)
        .is_some_and(|u| matches!(u.role, Role::Type | Role::QualifiedValue))
}

/// The expression typed before a call's arguments. A direct function name,
/// including an imported one, has no operand.
fn callee_operand<'e, 'a>(callee: &'e Expr<'a>, res: &ResolveOutput<'_>) -> Option<&'e Expr<'a>> {
    match &callee.kind {
        ExprKind::Name(_) => None,
        ExprKind::Field { name, .. } if res.qualified_value(name.span).is_some() => None,
        ExprKind::Field { base, .. } => Some(base),
        _ => Some(callee),
    }
}

/// Pushes what a call types before it is applied: the base of a method's
/// callee (or a callee that isn't a name), then each argument.
fn push_call_operands<'e, 'a>(
    tasks: &mut Vec<(&'e Expr<'a>, bool)>,
    callee: &'e Expr<'a>,
    args: &'e [Arg<'a>],
    res: &ResolveOutput<'_>,
) {
    for a in args.iter().rev() {
        tasks.push((&a.value, false));
    }
    if let Some(operand) = callee_operand(callee, res) {
        tasks.push((operand, false));
    }
}

/// Pushes what the right side of `|>` types before the pipe is applied.
fn push_pipe_operands<'e, 'a>(
    tasks: &mut Vec<(&'e Expr<'a>, bool)>,
    rhs: &'e Expr<'a>,
    res: &ResolveOutput<'_>,
) {
    match &rhs.kind {
        ExprKind::Call { callee, args } => push_call_operands(tasks, callee, args, res),
        _ => {
            if let Some(operand) = callee_operand(rhs, res) {
                tasks.push((operand, false));
            }
        }
    }
}

/// A call's typed arguments: positional ones (with `first` in front), and
/// named ones.
#[allow(clippy::type_complexity)]
fn split_args<'a>(
    args: &[Arg<'a>],
    tys: Vec<Ty>,
    first: Option<(Ty, Span)>,
) -> (Vec<(Ty, Span)>, Vec<(Ident<'a>, Ty, Span)>) {
    let mut positional: Vec<(Ty, Span)> = first.into_iter().collect();
    let mut named = Vec::new();
    for (a, ty) in args.iter().zip(tys) {
        match a.name {
            None => positional.push((ty, a.value.span)),
            Some(label) => named.push((label, ty, a.value.span)),
        }
    }
    (positional, named)
}

/// The hint for a type that doesn't meet a bound.
pub(crate) fn bound_hint(kind: efe_parser::BoundKind) -> &'static str {
    match kind {
        efe_parser::BoundKind::Key => {
            "a `key` compares with `==` and has no float anywhere inside: an integer, `bool`, `str`, or an enum or struct of those"
        }
        _ => {
            "an `eq` type compares with `==`: a number, `bool`, `str`, or an enum or struct of those"
        }
    }
}

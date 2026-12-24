//! Lowering one function: its parameters, where its sizes are read from,
//! its statements, and the op and region builders the expression code uses.
//!
//! # Divergence
//!
//! The lowering functions return `Option`: `None` means the current region
//! was just terminated (a `return`, or an `if` whose branches all return), so
//! whatever follows in the source can't run and is not lowered.
//!
//! # Stack
//!
//! Like the checker, lowering recurses only where the parser's nesting limit
//! counts (blocks, `if`, indices, arrays, arguments of short-circuits): the
//! operator tree is walked on a heap stack (see `expr.rs`), and the
//! functions on the recursion path keep small frames.

use std::collections::HashMap;

use efe_check::ty::{Dt, TensorTy, Ty};
use efe_parser::{Block, ConstDecl, Expr, ExprKind, FnDecl, Ident, IfExpr, Span, Stmt, StmtKind};
use efe_resolve::{DefId, DefKind};

use super::{Cx, strip_value};
use crate::ir::{
    ArmPattern, BinOp, Builtin, CheckReason, FnKind, Function, MatchArm, Op, OpKind, Param, Region,
    Slot, SlotId, ValueId,
};
use crate::types;

/// What a name in the body stands for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Bind {
    /// An SSA value.
    Value(ValueId),
    /// A `let mut` slot.
    Slot(SlotId),
}

/// Where a size read as a number comes from.
#[derive(Debug, Clone)]
pub(crate) enum DimSource {
    /// Dimension `axis` of the tensor reached from `root` through the field
    /// or member indices `path`.
    Axis {
        root: ValueId,
        root_ty: Ty,
        path: Vec<u32>,
        axis: i64,
    },
    /// A parameter that carries the size itself (an initializer's).
    Value(ValueId),
}

/// Builds one function.
pub(crate) struct Fb<'c, 's, 'a> {
    pub(crate) cx: &'c Cx<'s, 'a>,
    /// The type of every value so far.
    pub(crate) values: Vec<Ty>,
    pub(crate) slots: Vec<Slot>,
    /// The regions being built; the last is the current one.
    regions: Vec<Vec<Op>>,
    pub(crate) env: HashMap<DefId, Bind>,
    pub(crate) dims: HashMap<DefId, DimSource>,
    /// The declared return type.
    pub(crate) ret: Ty,
    /// Set by a `grad` in the body.
    pub(crate) tape: bool,
    /// The layer whose method or initializer this is.
    pub(crate) layer: Option<DefId>,
    /// The variables its types may name: its own, and its layer's sizes.
    pub(crate) scope: Vec<DefId>,
}

impl<'c, 's, 'a> Fb<'c, 's, 'a> {
    fn new(cx: &'c Cx<'s, 'a>) -> Self {
        Self {
            cx,
            values: Vec::new(),
            slots: Vec::new(),
            regions: vec![Vec::new()],
            env: HashMap::new(),
            dims: HashMap::new(),
            ret: Ty::Unit,
            tape: false,
            layer: None,
            scope: Vec::new(),
        }
    }

    // ----- Values, ops and regions -----

    /// A new value of type `ty`, defined by whoever asked for it.
    pub(crate) fn new_value(&mut self, ty: Ty) -> ValueId {
        let id = ValueId(u32::try_from(self.values.len()).unwrap_or(u32::MAX));
        self.values.push(ty);
        id
    }

    /// Appends an op to the current region; returns its value.
    pub(crate) fn emit(&mut self, kind: OpKind, ty: Ty, span: Span) -> ValueId {
        let ty = if types::weak_int(&ty) {
            self.settled_by(&kind, ty)
        } else {
            ty
        };
        let result = self.new_value(ty.clone());
        let op = Op {
            result,
            ty,
            span,
            kind,
        };
        if let Some(region) = self.regions.last_mut() {
            region.push(op);
        }
        result
    }

    /// The type of the result of `kind`, which the checker left weak: that of
    /// an operand that has one. The checker types a layer's size as it does a
    /// literal, and in an initializer it is a parameter, an `i64`: `2 * N` is
    /// computed as one.
    #[inline(never)]
    fn settled_by(&self, kind: &OpKind, ty: Ty) -> Ty {
        let yields = |r: &Region| match r.ops.last().map(|op| &op.kind) {
            Some(OpKind::Yield(Some(v))) => Some(*v),
            _ => None,
        };
        let same: Vec<ValueId> = match kind {
            OpKind::Binary(BinOp::Shl | BinOp::Shr, l, _) => vec![*l],
            OpKind::Binary(_, l, r) => vec![*l, *r],
            OpKind::Unary(_, v) => vec![*v],
            OpKind::Array(items) => items.clone(),
            OpKind::Builtin { func, args, .. } => {
                let n = match func {
                    Builtin::Maximum | Builtin::Minimum => 2,
                    Builtin::Sum
                    | Builtin::Max
                    | Builtin::Min
                    | Builtin::Transpose
                    | Builtin::Reshape
                    | Builtin::Expand => 1,
                    _ => 0,
                };
                args.iter().take(n).copied().collect()
            }
            OpKind::If { .. } | OpKind::Match { .. } => {
                kind.regions().into_iter().filter_map(yields).collect()
            }
            _ => return ty,
        };
        let known = same.iter().find_map(|v| match self.ty_of(*v) {
            Ty::Tensor(t) if matches!(t.dtype, Dt::Known(_)) => Some(t.dtype),
            _ => None,
        });
        match (known, ty) {
            (Some(dtype), Ty::Tensor(t)) => Ty::from_tensor(TensorTy { dtype, ..*t }),
            (_, ty) => ty,
        }
    }

    /// Why an annotation checks `v`: what `load_idx` or `load_bytes` read
    /// gets its own message.
    pub(crate) fn annotation_reason(&self, v: ValueId) -> CheckReason {
        let loaded = self.regions.last().and_then(|r| {
            r.iter().rev().find_map(|op| match op.kind {
                OpKind::Builtin { func, .. } if op.result == v => Some(func),
                _ => None,
            })
        });
        match loaded {
            Some(Builtin::LoadIdx) => CheckReason::Loaded,
            Some(Builtin::LoadBytes) => CheckReason::LoadedBytes,
            _ => CheckReason::Annotation,
        }
    }

    /// Starts a nested region.
    pub(crate) fn begin(&mut self) {
        self.regions.push(Vec::new());
    }

    /// Ends the current region and returns it.
    pub(crate) fn end(&mut self) -> Region {
        Region {
            ops: self.regions.pop().unwrap_or_default(),
        }
    }

    /// True if the current region ends in `return` or `unreachable`.
    pub(crate) fn diverged(region: &Region) -> bool {
        matches!(
            region.ops.last().map(|op| &op.kind),
            Some(OpKind::Return(_) | OpKind::Unreachable)
        )
    }

    /// The type the checker gave the expression at `span`: a weak value's is
    /// `{integer}` or `{float}`. An untyped constant's value is weak too, so
    /// it computes as a local constant does (decision 136).
    pub(crate) fn ty_at(&self, span: Span) -> Ty {
        self.cx.ty_at(span, &self.scope)
    }

    /// The type of value `v`.
    pub(crate) fn ty_of(&self, v: ValueId) -> Ty {
        self.values
            .get(v.0 as usize)
            .cloned()
            .unwrap_or(Ty::Unknown)
    }

    /// A unit value, for a block without a tail used as a value.
    pub(crate) fn unit(&mut self, span: Span) -> ValueId {
        self.emit(OpKind::Const(crate::ir::Const::Unit), Ty::Unit, span)
    }

    fn finish(
        self,
        name: String,
        kind: FnKind,
        params: Vec<Param>,
        vars: Vec<DefId>,
        span: Span,
    ) -> Function {
        let Fb {
            values,
            slots,
            mut regions,
            ret,
            tape,
            ..
        } = self;
        Function {
            name,
            kind,
            params,
            ret,
            vars,
            prelude: false,
            type_params: Vec::new(),
            bounds: Vec::new(),
            slots,
            body: Region {
                ops: regions.pop().unwrap_or_default(),
            },
            values,
            tape,
            span,
        }
    }

    // ----- Names -----

    /// A new slot for a `let mut` variable.
    fn new_slot(&mut self, name: &str, ty: Ty) -> SlotId {
        let id = SlotId(u32::try_from(self.slots.len()).unwrap_or(u32::MAX));
        self.slots.push(Slot {
            name: name.to_owned(),
            ty: strip_value(&ty),
        });
        id
    }

    /// The type slot `s` was made with.
    fn slot_ty(&self, s: SlotId) -> Ty {
        self.slots
            .get(s.0 as usize)
            .map_or(Ty::Unknown, |s| s.ty.clone())
    }

    pub(crate) fn bind(&mut self, ident: Ident<'a>, b: Bind) {
        if let Some(def) = self.cx.def_of(ident) {
            self.env.insert(def, b);
        }
    }

    // ----- Blocks and statements -----

    /// Lowers a block's statements, then its tail. `Some(Some(v))` is the
    /// tail's value, `Some(None)` a block without one, `None` a block that
    /// left the region. With `discard`, the tail's value is dropped, so an
    /// `if` there has no value.
    pub(crate) fn block(&mut self, b: &Block<'a>, discard: bool) -> Option<Option<ValueId>> {
        for stmt in &b.stmts {
            self.stmt(stmt)?;
        }
        match &b.tail {
            Some(tail) if discard => {
                self.discard(tail)?;
                Some(None)
            }
            Some(tail) => Some(Some(self.expr(tail)?)),
            None => Some(None),
        }
    }

    /// Lowers an expression whose value is dropped: an `if` or a block in
    /// statement position has no value.
    pub(crate) fn discard(&mut self, e: &Expr<'a>) -> Option<()> {
        match &e.kind {
            ExprKind::If(ie) => self.if_expr(ie, e.span, true).map(|_| ()),
            ExprKind::Match(m) => self.match_expr(m, e.span, true).map(|_| ()),
            ExprKind::Block(b) => self.block(b, true).map(|_| ()),
            _ => self.expr(e).map(|_| ()),
        }
    }

    fn stmt(&mut self, stmt: &Stmt<'a>) -> Option<()> {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => self.let_stmt(*mutable, *name, ty.as_ref(), value, stmt.span),
            StmtKind::Assign { target, value } => self.assign(target, value, stmt.span),
            StmtKind::Return(value) => self.return_stmt(value.as_ref(), stmt.span),
            StmtKind::Expr(e) => self.discard(e),
            StmtKind::For { var, iter, body } => self.for_stmt(*var, iter, body, stmt.span),
            StmtKind::While { cond, body } => self.while_stmt(cond, body, stmt.span),
            StmtKind::Error => Some(()),
        }
    }

    #[inline(never)]
    fn let_stmt(
        &mut self,
        mutable: bool,
        name: Ident<'a>,
        ann: Option<&efe_parser::Type<'a>>,
        value: &Expr<'a>,
        span: Span,
    ) -> Option<()> {
        let v = self.expr(value)?;
        let got = self.ty_of(v);
        let (v, ty) = match ann {
            Some(ann) => {
                let want = self.cx.annotation(ann);
                if types::needs_check(&got, &want) {
                    let reason = self.annotation_reason(v);
                    let checked = self.emit(OpKind::Check { value: v, reason }, want.clone(), span);
                    (checked, want)
                } else {
                    (v, want)
                }
            }
            None => (v, got),
        };
        if mutable {
            let slot = self.new_slot(name.name, ty);
            self.emit(OpKind::LocalSet(slot, v), types::unit(), span);
            self.bind(name, Bind::Slot(slot));
        } else {
            self.bind(name, Bind::Value(v));
        }
        Some(())
    }

    #[inline(never)]
    fn return_stmt(&mut self, value: Option<&Expr<'a>>, span: Span) -> Option<()> {
        let v = match value {
            Some(e) => Some(self.expr(e)?),
            None => None,
        };
        let v = if matches!(self.ret, Ty::Unit) {
            // A value of a type known here was a compile error; one whose
            // type isn't must be `()` when the program runs (decision 126).
            if let (Some(v), Some(e)) = (v, value) {
                self.dropped(v, e, CheckReason::DroppedReturn);
            }
            None
        } else {
            let ret = self.ret.clone();
            let at = value.map_or(span, |e| e.span);
            v.map(|v| self.boundary(v, &ret, CheckReason::Return, at))
        };
        self.emit(OpKind::Return(v), types::unit(), span);
        None
    }

    /// `v` checked against `want` where a value of a type not fully known
    /// statically meets a typed field or return (Stage G3b2, decision 192):
    /// a `check` when `want` carries something such a value may get wrong,
    /// else `v` itself, so typed code emits nothing.
    pub(crate) fn boundary(
        &mut self,
        v: ValueId,
        want: &Ty,
        reason: CheckReason,
        span: Span,
    ) -> ValueId {
        self.boundary_if(v, want, reason, span, types::carries(want))
    }

    /// As [`Fb::boundary`], when `wanted`: a field declared as a type
    /// parameter, or a list item, is checked against what the context
    /// fixed even where it carries nothing, because the value built is
    /// stamped with that type (decision 193).
    pub(crate) fn boundary_if(
        &mut self,
        v: ValueId,
        want: &Ty,
        reason: CheckReason,
        span: Span,
        wanted: bool,
    ) -> ValueId {
        let got = self.ty_of(v);
        if wanted && types::needs_check(&got, want) {
            self.emit(OpKind::Check { value: v, reason }, want.clone(), span)
        } else {
            v
        }
    }

    /// `v`, which enters a list, a map or a generic enum, checked against the
    /// item type `want` its static type gives, where `v`'s own type leaves
    /// something open (decisions 254 and 265).
    pub(crate) fn item(&mut self, v: ValueId, want: &Ty, span: Span) -> ValueId {
        self.boundary_if(v, want, CheckReason::Item, span, true)
    }

    /// A `check` that `v`, the value of `e` that a function without `->`
    /// drops, is `()`, when `e`'s type isn't known statically.
    fn dropped(&mut self, v: ValueId, e: &Expr<'a>, reason: CheckReason) {
        if self.ty_at(e.span).is_gradual() {
            self.emit(OpKind::Check { value: v, reason }, types::unit(), e.span);
        }
    }

    /// The body of a function without `->`: its statements, then its tail,
    /// whose value is dropped. An `if` or a block there is lowered without
    /// a value (decision 41); any other tail whose type isn't known
    /// statically is checked to be `()` (decision 126). `None` if the body
    /// left the region.
    fn unit_body(&mut self, b: &Block<'a>) -> Option<()> {
        for stmt in &b.stmts {
            self.stmt(stmt)?;
        }
        match &b.tail {
            Some(tail) if matches!(tail.kind, ExprKind::If(_) | ExprKind::Block(_)) => {
                self.discard(tail)
            }
            Some(tail) => {
                let v = self.expr(tail)?;
                self.dropped(v, tail, CheckReason::DroppedTail);
                Some(())
            }
            None => Some(()),
        }
    }

    /// `for var in iter { body }`. On the recursion path: the setup and the
    /// op run in helpers around the body.
    fn for_stmt(
        &mut self,
        var: Ident<'a>,
        iter: &Expr<'a>,
        body: &Block<'a>,
        span: Span,
    ) -> Option<()> {
        let range = self.expr(iter)?;
        let iv = self.loop_var(var, iter);
        if self.block(body, true).is_some() {
            self.yield_value(None, body.span);
        }
        self.finish_for(range, iv, span);
        Some(())
    }

    /// Opens the body's region and defines the loop variable with the type
    /// the checker gives it (`loop_over`): a range literal's bounds' integer
    /// type, `i64` for a range value, a list's element type, and `unknown`
    /// for an `unknown` iterable. Until decision 244 a list's variable was
    /// typed `i64` here whatever its elements were.
    #[inline(never)]
    fn loop_var(&mut self, var: Ident<'a>, iter: &Expr<'a>) -> ValueId {
        let var_ty = match &iter.kind {
            ExprKind::Range { start, end } => start.as_deref().or(end.as_deref()).map_or_else(
                || types::scalar("i64"),
                |b| strip_value(&self.ty_at(b.span)),
            ),
            _ => match self.ty_at(iter.span) {
                list @ Ty::List { .. } => list.list_elem().map_or(Ty::Unknown, strip_value),
                Ty::Unknown | Ty::Error => Ty::Unknown,
                _ => types::scalar("i64"),
            },
        };
        self.begin();
        let iv = self.new_value(var_ty);
        self.bind(var, Bind::Value(iv));
        iv
    }

    #[inline(never)]
    fn finish_for(&mut self, range: ValueId, var: ValueId, span: Span) {
        let body = self.end();
        self.emit(OpKind::For { range, var, body }, types::unit(), span);
    }

    /// `while cond { body }`: two regions.
    fn while_stmt(&mut self, cond: &Expr<'a>, body: &Block<'a>, span: Span) -> Option<()> {
        self.begin();
        if let Some(c) = self.expr(cond) {
            self.condition(c, cond.span);
        }
        let cond = self.end();
        self.begin();
        if self.block(body, true).is_some() {
            self.yield_value(None, body.span);
        }
        self.finish_while(cond, span);
        Some(())
    }

    #[inline(never)]
    fn condition(&mut self, c: ValueId, span: Span) {
        self.emit(OpKind::Condition(c), types::unit(), span);
    }

    #[inline(never)]
    fn finish_while(&mut self, cond: Region, span: Span) {
        let body = self.end();
        self.emit(OpKind::While { cond, body }, types::unit(), span);
    }

    /// Ends the current region with `yield`.
    #[inline(never)]
    pub(crate) fn yield_value(&mut self, v: Option<ValueId>, span: Span) {
        self.emit(OpKind::Yield(v), types::unit(), span);
    }

    /// `place = value`: the value first, then the indices, then the place is
    /// read down from its slot and written back up (C8, C9): `s.x[i] = v`
    /// is `local.set $s, field_set(s, x, index_set(s.x, [i], v))`.
    #[inline(never)]
    fn assign(&mut self, target: &Expr<'a>, value: &Expr<'a>, span: Span) -> Option<()> {
        if self.append(target, value, span)? {
            return Some(());
        }
        let v = self.expr(value)?;
        // The steps from the root outwards.
        let mut steps: Vec<&Expr<'a>> = Vec::new();
        let mut node = target;
        loop {
            node = match &node.kind {
                ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => {
                    steps.push(node);
                    base
                }
                ExprKind::Paren(inner) => inner,
                _ => break,
            };
        }
        steps.reverse();
        let root = node;
        let slot = match self
            .cx
            .use_def(root.span)
            .and_then(|d| self.env.get(&d).copied())
        {
            Some(Bind::Slot(s)) => s,
            // Only a `let mut` root can be assigned; the checker made sure.
            _ => return Some(()),
        };
        // `x = v`: nothing to read. The slot has one type, written or
        // inferred, so the value is checked against it as a `let`'s is
        // (decision 261).
        if steps.is_empty() {
            let want = self.slot_ty(slot);
            let v = self.boundary_if(v, &want, CheckReason::Annotation, span, true);
            self.emit(OpKind::LocalSet(slot, v), types::unit(), span);
            return Some(());
        }
        // The indices, in source order.
        let mut indices: Vec<Vec<ValueId>> = Vec::with_capacity(steps.len());
        for step in &steps {
            let mut items = Vec::new();
            if let ExprKind::Index { indices: list, .. } = &step.kind {
                for item in list {
                    items.push(self.expr(item)?);
                }
            }
            indices.push(items);
        }
        // Read down: bases[i] is the value step i applies to.
        let root_ty = self.ty_at(root.span);
        let mut bases = vec![self.emit(OpKind::LocalGet(slot), strip_value(&root_ty), root.span)];
        let mut base_tys = vec![root_ty];
        for (i, step) in steps.iter().enumerate().take(steps.len().saturating_sub(1)) {
            let base = bases[i];
            let ty = self.ty_at(step.span);
            let read = match &step.kind {
                ExprKind::Field { name, .. } => {
                    let index = self.cx.field_index(&base_tys[i], name.name);
                    OpKind::Field {
                        base,
                        name: name.name.to_owned(),
                        index,
                    }
                }
                _ => OpKind::Index {
                    base,
                    indices: indices[i].clone(),
                },
            };
            bases.push(self.emit(read, ty.clone(), step.span));
            base_tys.push(ty);
        }
        // Write back up.
        let mut new = v;
        for (i, step) in steps.iter().enumerate().rev() {
            let base = bases[i];
            let ty = strip_value(&base_tys[i]);
            // The value written into a field, against its type with the
            // value's own arguments and sizes where they are known (Stage
            // G3b2, decision 192). `field_set` checks the sizes that aren't,
            // and nothing else checks the rest, so this doesn't depend on
            // what the type carries (decision 253).
            if i + 1 == steps.len() {
                if let ExprKind::Field { name, .. } = &step.kind {
                    let want = self
                        .cx
                        .field_index(&base_tys[i], name.name)
                        .and_then(|k| self.cx.field_info(&base_tys[i], k));
                    if let Some((_, want)) = want {
                        new = self.boundary_if(new, &want, CheckReason::Field, step.span, true);
                    }
                }
                // An item of a list, or a map's key and value.
                match &base_tys[i] {
                    Ty::List { args } => {
                        if let Some(elem) = args.first() {
                            new = self.item(new, elem, step.span);
                        }
                    }
                    Ty::Map { args } => {
                        if let ([k, v], Some(key)) = (&args[..], indices[i].first_mut()) {
                            *key = self.item(*key, k, step.span);
                            new = self.item(new, v, step.span);
                        }
                    }
                    _ => {}
                }
            }
            let write = match &step.kind {
                ExprKind::Field { name, .. } => OpKind::FieldSet {
                    base,
                    name: name.name.to_owned(),
                    index: self.cx.field_index(&base_tys[i], name.name),
                    value: new,
                },
                _ => OpKind::IndexSet {
                    base,
                    indices: indices[i].clone(),
                    value: new,
                },
            };
            new = self.emit(write, ty, step.span);
        }
        self.emit(OpKind::LocalSet(slot, new), types::unit(), span);
        Some(())
    }

    /// `s = s + e1 + … + en` on a `str` variable (decision 106): the parts
    /// `e1 … en` first, in order, then `local.get $s`, the `add`s and
    /// `local.set $s` in a row, so the interpreter can move the text out of
    /// its slot and append in place, which keeps building text in a loop
    /// linear. Reading `s` after the parts gives the same value as before
    /// them unless a part assigns `s`; a part that may hold a statement (an
    /// `if` or a block) keeps the plain order. True if it lowered the
    /// assignment; false if it isn't one of these (nothing was emitted).
    #[inline(never)]
    fn append(&mut self, target: &Expr<'a>, value: &Expr<'a>, span: Span) -> Option<bool> {
        let ExprKind::Name(_) = target.kind else {
            return Some(false);
        };
        let Some(Bind::Slot(slot)) = self
            .cx
            .use_def(target.span)
            .and_then(|d| self.env.get(&d).copied())
        else {
            return Some(false);
        };
        // The left spine of `+`s, outermost first, and the leaf it ends at.
        let mut spine: Vec<&Expr<'a>> = Vec::new();
        let mut node = value;
        loop {
            match &node.kind {
                ExprKind::Binary {
                    op: efe_parser::BinaryOp::Add,
                    lhs,
                    ..
                } => {
                    spine.push(node);
                    node = lhs;
                }
                ExprKind::Paren(inner) => node = inner,
                _ => break,
            }
        }
        let leaf = node;
        let same = matches!(leaf.kind, ExprKind::Name(_))
            && self.cx.use_def(leaf.span) == self.cx.use_def(target.span);
        let text = |e: &Expr<'a>| matches!(self.ty_at(e.span), Ty::Str);
        if spine.is_empty() || !same || !text(leaf) || !spine.iter().all(|e| text(e)) {
            return Some(false);
        }
        spine.reverse();
        let parts: Vec<&Expr<'a>> = spine
            .iter()
            .filter_map(|e| match &e.kind {
                ExprKind::Binary { rhs, .. } => Some(&**rhs),
                _ => None,
            })
            .collect();
        if parts.iter().any(|p| holds_statements(p)) {
            return Some(false);
        }
        let mut values = Vec::with_capacity(parts.len());
        for p in &parts {
            values.push(self.expr(p)?);
        }
        let mut acc = self.emit(OpKind::LocalGet(slot), Ty::Str, leaf.span);
        for (e, v) in spine.iter().zip(values) {
            acc = self.emit(OpKind::Binary(BinOp::Add, acc, v), Ty::Str, e.span);
        }
        self.emit(OpKind::LocalSet(slot, acc), types::unit(), span);
        Some(true)
    }

    // ----- `if` -----

    /// `if cond { … } else …`. With `discard`, or without an `else`, it has no
    /// value: its regions yield nothing. If every branch leaves the region,
    /// so does the `if`. On the recursion path (through the branches), so the
    /// work around them runs in helpers.
    pub(crate) fn if_expr(
        &mut self,
        ie: &IfExpr<'a>,
        span: Span,
        discard: bool,
    ) -> Option<ValueId> {
        let cond = self.expr(&ie.cond)?;
        let has_value = self.if_has_value(ie, span, discard);
        self.begin();
        self.branch_block(&ie.then_block, has_value);
        let then_region = self.end();
        self.begin();
        self.else_branch(ie, span, has_value);
        self.finish_if(cond, then_region, ie, span, discard)
    }

    /// The type of an `if`: `()` in statement position or without `else`.
    fn if_ty(&self, ie: &IfExpr<'a>, span: Span, discard: bool) -> Ty {
        if discard || ie.else_branch.is_none() {
            types::unit()
        } else {
            self.ty_at(span)
        }
    }

    #[inline(never)]
    fn if_has_value(&self, ie: &IfExpr<'a>, span: Span, discard: bool) -> bool {
        !matches!(self.if_ty(ie, span, discard), Ty::Unit | Ty::Never)
    }

    /// The `else` branch, in the current region: an `else if`, a block, or a
    /// bare `yield` without one.
    fn else_branch(&mut self, ie: &IfExpr<'a>, span: Span, has_value: bool) {
        match &ie.else_branch {
            Some(e) => match &e.kind {
                ExprKind::If(inner) => {
                    if let Some(v) = self.if_expr(inner, e.span, !has_value) {
                        self.yield_value(has_value.then_some(v), e.span);
                    }
                }
                ExprKind::Block(b) => self.branch_block(b, has_value),
                _ => self.yield_value(None, e.span),
            },
            None => self.yield_value(None, span),
        }
    }

    /// Closes the `else` region and emits the `if`; `unreachable` after it if
    /// both branches left the region.
    #[inline(never)]
    fn finish_if(
        &mut self,
        cond: ValueId,
        then_region: Region,
        ie: &IfExpr<'a>,
        span: Span,
        discard: bool,
    ) -> Option<ValueId> {
        let else_region = self.end();
        let ty = self.if_ty(ie, span, discard);
        let both = Self::diverged(&then_region) && Self::diverged(&else_region);
        let v = self.emit(
            OpKind::If {
                cond,
                then_region,
                else_region,
            },
            ty,
            span,
        );
        if both {
            self.emit(OpKind::Unreachable, types::unit(), span);
            return None;
        }
        Some(v)
    }

    // ----- `match` -----

    /// `match value { … }` (Stage G2): one region per arm, each starting
    /// with the values its pattern binds. With `discard` it has no value. If
    /// every arm leaves the region, so does the `match`. On the recursion
    /// path (through the arms), so the work around them runs in helpers.
    pub(crate) fn match_expr(
        &mut self,
        m: &efe_parser::MatchExpr<'a>,
        span: Span,
        discard: bool,
    ) -> Option<ValueId> {
        let value = self.expr(&m.scrutinee)?;
        let ty = if discard {
            types::unit()
        } else {
            self.ty_at(span)
        };
        let has_value = !matches!(ty, Ty::Unit | Ty::Never);
        // The bindings' types come from the matched value's (decision 252).
        let args = match self.ty_of(value) {
            Ty::Enum { args, .. } => args,
            _ => Vec::new(),
        };
        let mut arms = Vec::with_capacity(m.arms.len());
        for arm in &m.arms {
            self.begin();
            let (patterns, binds) = self.arm_pattern(&arm.pattern, &args);
            self.arm_body(&arm.body, has_value);
            let body = self.end();
            arms.push(MatchArm {
                patterns,
                binds,
                body,
            });
        }
        self.finish_match(value, arms, ty, span)
    }

    /// An arm's alternatives, and the values it binds, defined at the start
    /// of the arm's region, in field order (only a lone variant binds). A
    /// binding has its field's type with the enum's type parameters replaced
    /// by `args`, the matched value's arguments, or unknown when the value's
    /// type doesn't say them. Until decision 252 it kept the enum's own type
    /// variable, which means nothing in this function.
    #[inline(never)]
    fn arm_pattern(
        &mut self,
        p: &efe_parser::Pattern<'a>,
        args: &[Ty],
    ) -> (Vec<ArmPattern>, Vec<(u32, ValueId)>) {
        use efe_parser::PatternKind;
        if let PatternKind::Or(alts) = &p.kind {
            return (
                alts.iter().map(|a| self.alternative(a)).collect(),
                Vec::new(),
            );
        }
        let PatternKind::Variant {
            variant, fields, ..
        } = &p.kind
        else {
            return (vec![self.alternative(p)], Vec::new());
        };
        let Some((def, index, layout)) = self.cx.variant_at(variant.span) else {
            return (vec![ArmPattern::Wild], Vec::new());
        };
        let params = self.cx.type_params_of(def);
        let declared: Vec<(String, Ty)> = layout
            .fields
            .iter()
            .map(|f| {
                let ty = types::subst_params(&f.ty, &params, args);
                (f.name.clone(), ty)
            })
            .collect();
        let mut wanted: Vec<(u32, Ident<'a>, Ty)> = Vec::new();
        for f in fields {
            if f.bind.name == "_" {
                continue;
            }
            let Some(i) = declared.iter().position(|(n, _)| n == f.field.name) else {
                continue;
            };
            let i = u32::try_from(i).unwrap_or(u32::MAX);
            wanted.push((i, f.bind, declared[i as usize].1.clone()));
        }
        wanted.sort_by_key(|(i, _, _)| *i);
        let mut binds = Vec::with_capacity(wanted.len());
        for (i, ident, ty) in wanted {
            let v = self.new_value(ty);
            self.bind(ident, Bind::Value(v));
            binds.push((i, v));
        }
        (
            vec![ArmPattern::Variant {
                def,
                variant: index,
            }],
            binds,
        )
    }

    /// One alternative, binding nothing: a variant, `_`, or a literal, range
    /// or constant folded by the checker (decision 156).
    fn alternative(&self, p: &efe_parser::Pattern<'a>) -> ArmPattern {
        use efe_check::PatternValue as V;
        if let efe_parser::PatternKind::Variant { variant, .. } = &p.kind {
            if let Some((def, index, _)) = self.cx.variant_at(variant.span) {
                return ArmPattern::Variant {
                    def,
                    variant: index,
                };
            }
        }
        match self.cx.checked.pattern_at(p.span) {
            Some(V::Int(n)) => ArmPattern::Int(*n),
            Some(V::Range { start, end }) => ArmPattern::Range {
                start: *start,
                end: *end,
            },
            Some(V::Bool(b)) => ArmPattern::Bool(*b),
            Some(V::Str(s)) => ArmPattern::Str(s.clone()),
            None => ArmPattern::Wild,
        }
    }

    /// An arm's body, ending in `yield` (with its value if the `match` has
    /// one) unless it left the region.
    fn arm_body(&mut self, body: &Expr<'a>, has_value: bool) {
        match &body.kind {
            ExprKind::Block(b) => self.branch_block(b, has_value),
            _ if has_value => {
                if let Some(v) = self.expr(body) {
                    self.yield_value(Some(v), body.span);
                }
            }
            _ => {
                if self.discard(body).is_some() {
                    self.yield_value(None, body.span);
                }
            }
        }
    }

    /// Emits the `match`; `unreachable` after it if every arm left the
    /// region.
    #[inline(never)]
    fn finish_match(
        &mut self,
        value: ValueId,
        arms: Vec<MatchArm>,
        ty: Ty,
        span: Span,
    ) -> Option<ValueId> {
        let all = arms.iter().all(|a| Self::diverged(&a.body));
        let v = self.emit(OpKind::Match { value, arms }, ty, span);
        if all {
            self.emit(OpKind::Unreachable, types::unit(), span);
            return None;
        }
        Some(v)
    }

    /// A branch's block, ending in `yield` (with its value if the `if` has
    /// one) unless it left the region.
    fn branch_block(&mut self, b: &Block<'a>, has_value: bool) {
        if let Some(tail) = self.block(b, !has_value) {
            let v = if has_value { tail } else { None };
            self.yield_value(v, b.span);
        }
    }
}

// ----- Whole functions -----

/// Lowers a top-level function or a method (`layer` set).
pub(crate) fn lower_fn<'a>(
    cx: &Cx<'_, 'a>,
    decl: &FnDecl<'a>,
    kind: FnKind,
    layer: Option<DefId>,
    span: Span,
) -> Function {
    let mut fb = Fb::new(cx);
    fb.layer = layer;
    let def = cx.def_of(decl.name);
    let vars = def
        .and_then(|d| cx.vars.get(&d).cloned())
        .unwrap_or_default();
    let type_params = def.map(|d| cx.type_params_of(d)).unwrap_or_default();
    fb.scope = cx.scope(layer, &[&vars, &type_params]);
    let mut params = Vec::with_capacity(decl.params.len());
    for p in &decl.params {
        let self_param = cx
            .def_of(p.name)
            .is_some_and(|d| matches!(cx.kind(d), DefKind::SelfParam { .. }));
        let ty = match (self_param, layer, &p.ty) {
            (true, Some(l), _) => Ty::Layer { def: l, own: true },
            (_, _, Some(t)) => cx.annotation(t),
            _ => Ty::Unknown,
        };
        let value = fb.new_value(ty.clone());
        fb.bind(p.name, Bind::Value(value));
        params.push(Param {
            name: p.name.name.to_owned(),
            value,
            ty,
            size_of: None,
        });
    }
    fb.ret = decl.ret.as_ref().map_or(Ty::Unit, |t| cx.annotation(t));
    fb.find_dim_sources(&params, &vars);
    if let Some(body) = &decl.body {
        let at = body.tail.as_ref().map_or(body.span, |t| t.span);
        if matches!(fb.ret, Ty::Unit) {
            if fb.unit_body(body).is_some() {
                fb.emit(OpKind::Return(None), types::unit(), at);
            }
        } else if let Some(tail) = fb.block(body, false) {
            // `-> _` with no value at the end returns `()`, a value like any
            // other (decision 126).
            let v = match tail {
                None if fb.ret.is_gradual() => Some(fb.unit(at)),
                v => v,
            };
            let ret = fb.ret.clone();
            let v = v.map(|v| fb.boundary(v, &ret, CheckReason::Return, at));
            fb.emit(OpKind::Return(v), types::unit(), at);
        }
    } else {
        fb.emit(OpKind::Unreachable, types::unit(), span);
    }
    let name = match layer {
        Some(l) => format!("{}.{}", cx.res.item_name(l), decl.name.name),
        None => def
            .map_or(decl.name.name, |d| cx.res.item_name(d))
            .to_owned(),
    };
    let mut f = fb.finish(name, kind, params, vars, span);
    f.type_params = type_params;
    f.bounds = cx.bounds_of(&f.vars);
    f.bounds.extend(cx.bounds_of(&f.type_params));
    f
}

/// Lowers member `member` of `layer`'s initializer: a function of the
/// layer's sizes it reads, returning the member's starting value.
pub(crate) fn lower_init<'a>(
    cx: &Cx<'_, 'a>,
    layer: DefId,
    member: u32,
    init: &Expr<'a>,
    span: Span,
) -> Function {
    let mut fb = Fb::new(cx);
    fb.layer = Some(layer);
    let dims = cx
        .init_dims
        .get(&(layer, member))
        .cloned()
        .unwrap_or_default();
    fb.scope = cx.scope(Some(layer), &[]);
    let mut params = Vec::with_capacity(dims.len());
    for d in &dims {
        let value = fb.new_value(types::scalar("i64"));
        fb.dims.insert(*d, DimSource::Value(value));
        params.push(Param {
            name: cx.name(*d).to_owned(),
            value,
            ty: types::scalar("i64"),
            size_of: Some(*d),
        });
    }
    let (lname, mname, mty) = cx
        .layer_layout(layer)
        .and_then(|l| {
            let m = l.members.get(member as usize)?;
            Some((l.name.clone(), m.name.clone(), m.ty.clone()))
        })
        .unwrap_or_else(|| ("?".to_owned(), "?".to_owned(), Ty::Unknown));
    fb.ret = mty;
    if let Some(v) = fb.expr(init) {
        fb.emit(OpKind::Return(Some(v)), types::unit(), init.span);
    }
    fb.finish(
        format!("{lname}.init.{mname}"),
        FnKind::Init { layer, member },
        params,
        dims,
        span,
    )
}

/// Lowers a constant's value into a function without parameters.
pub(crate) fn lower_global<'a>(
    cx: &Cx<'_, 'a>,
    decl: &ConstDecl<'a>,
    def: DefId,
    span: Span,
) -> Function {
    let mut fb = Fb::new(cx);
    let global = cx.global_ids.get(&def).map(|g| &cx.globals[g.0 as usize]);
    fb.ret = global.map_or(Ty::Unknown, |g| g.ty.clone());
    if let Some(v) = fb.expr(&decl.value) {
        // An annotated constant whose value is less precise: checked.
        let got = fb.ty_of(v);
        let v = if decl.ty.is_some() && types::needs_check(&got, &fb.ret) {
            let want = fb.ret.clone();
            let reason = fb.annotation_reason(v);
            fb.emit(OpKind::Check { value: v, reason }, want, decl.value.span)
        } else {
            v
        };
        // As in a function that returns `()`: nothing to give back.
        let given = (fb.ret != types::unit()).then_some(v);
        fb.emit(OpKind::Return(given), types::unit(), decl.value.span);
    }
    fb.finish(
        format!("{}.init", cx.res.item_name(def)),
        FnKind::GlobalInit(def),
        Vec::new(),
        Vec::new(),
        span,
    )
}

/// True if `e` contains an `if` or a block, the only expressions that can
/// hold statements (and so assign a variable). A work list, not recursion:
/// operator chains can be 1,024 deep.
fn holds_statements(e: &Expr<'_>) -> bool {
    let mut work = vec![e];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::If(_) | ExprKind::Block(_) | ExprKind::Match(_) => return true,
            ExprKind::Name(_) | ExprKind::Lit(_) | ExprKind::Error => {}
            ExprKind::Array(items) => work.extend(items),
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    work.push(k);
                    work.push(v);
                }
            }
            ExprKind::Paren(inner) => work.push(inner),
            ExprKind::Unary { operand, .. } => work.push(operand),
            ExprKind::Binary { lhs, rhs, .. } => {
                work.push(lhs);
                work.push(rhs);
            }
            ExprKind::Range { start, end } => work.extend(start.iter().chain(end).map(|b| &**b)),
            ExprKind::Call { callee, args } => {
                work.push(callee);
                work.extend(args.iter().map(|a| &a.value));
            }
            ExprKind::Index { base, indices } => {
                work.push(base);
                work.extend(indices);
            }
            ExprKind::Field { base, .. } => work.push(base),
            ExprKind::Grad { expr, wrt } => {
                work.push(expr);
                work.push(wrt);
            }
            ExprKind::Interp(parts) => {
                for part in parts {
                    if let efe_parser::InterpPart::Hole { expr, .. } = part {
                        work.push(expr);
                    }
                }
            }
        }
    }
    false
}

//! The verifier: structural rules every lowered module keeps.
//!
//! - **Values.** Every value is defined exactly once (a parameter, an op's
//!   result, a loop variable), before it is used, in its own region or an
//!   enclosing one. Its type in the function's table is the one its
//!   definition gives it.
//! - **Regions.** Each ends in a terminator, and only there. Which
//!   terminators are allowed depends on the region: a body ends in `return`;
//!   an `if` arm in `yield` (with a value exactly when the `if` has one) or
//!   `return`; a loop body in a value-less `yield` or `return`; a `while`
//!   condition in `condition` or `return`. `unreachable` may end any of
//!   them.
//! - **Types.** No value or op has the already-reported `{error}` type; a
//!   `return`'s value fits the function's return type, a `yield`'s fits its
//!   op, conditions are `bool`, a slot's writes fit the slot, and a call's
//!   arguments fit the callee's parameters (element type and rank, where
//!   both are known).
//! - **References.** Functions, globals, slots, layouts and field indices
//!   exist; calls, struct, enum and layer constructions have one value per
//!   parameter, field or member.
//! - **`match`** (Stage G2). Its arms are `_` or variants of one enum, the
//!   enum of its value when that is known; together they cover every
//!   variant or include `_`. An arm's binds are fields of its variant, each
//!   once, defined at the start of its region with the field's type. Each
//!   arm's region ends as an `if`'s does.
//! - **Spans** lie in the source and inside their function's span.
//! - **The tape.** A function is marked `tape` exactly when it contains a
//!   `grad`.

use std::fmt;

use efe_check::ty::Ty;
use efe_parser::Span;

use crate::ir::{Function, Module, Op, OpKind, Region, ValueId};
use crate::types;

/// A broken rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyError {
    /// The function it was found in.
    pub function: String,
    /// What is wrong.
    pub message: String,
    /// The op's span, if it is about one op.
    pub span: Option<Span>,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.span {
            Some(s) => write!(
                f,
                "in `{}` at {}..{}: {}",
                self.function, s.start, s.end, self.message
            ),
            None => write!(f, "in `{}`: {}", self.function, self.message),
        }
    }
}

impl std::error::Error for VerifyError {}

/// What a region may end with.
#[derive(Clone, Copy)]
enum Kind<'t> {
    /// A function body.
    Body,
    /// An arm of an `if` of this type.
    Arm(&'t Ty),
    /// A loop body.
    Loop,
    /// A `while` condition.
    Cond,
    /// The right side of a short-circuit: yields its value.
    Logic,
}

/// Every broken rule in `m`.
pub(crate) fn verify(m: &Module) -> Vec<VerifyError> {
    let mut errors = Vec::new();
    for f in &m.functions {
        Checker::new(m, f, &mut errors).function();
    }
    for g in &m.globals {
        if m.functions.get(g.init.0 as usize).is_none() {
            errors.push(VerifyError {
                function: g.name.clone(),
                message: "the global's init function doesn't exist".to_owned(),
                span: Some(g.span),
            });
        }
    }
    errors
}

struct Checker<'m, 'e> {
    m: &'m Module,
    f: &'m Function,
    errors: &'e mut Vec<VerifyError>,
    defined: Vec<bool>,
    visible: Vec<bool>,
    grads: usize,
}

impl<'m, 'e> Checker<'m, 'e> {
    fn new(m: &'m Module, f: &'m Function, errors: &'e mut Vec<VerifyError>) -> Self {
        let n = f.values.len();
        Self {
            m,
            f,
            errors,
            defined: vec![false; n],
            visible: vec![false; n],
            grads: 0,
        }
    }

    fn error(&mut self, message: String, span: Option<Span>) {
        self.errors.push(VerifyError {
            function: self.f.name.clone(),
            message,
            span,
        });
    }

    fn function(mut self) {
        let f = self.f;
        if f.span.end > self.m.source_len || f.span.start > f.span.end {
            self.error(
                "the function's span lies outside the source".to_owned(),
                None,
            );
        }
        for (i, ty) in f.values.iter().enumerate() {
            if types::has_error(ty) {
                self.error(format!("value %{i} has the error type"), None);
            }
        }
        if types::has_error(&f.ret) {
            self.error("the return type is the error type".to_owned(), None);
        }
        for p in &f.params {
            self.define(p.value, &p.ty, None);
        }
        self.region(&f.body, Kind::Body);
        for (i, d) in self.defined.iter().enumerate() {
            if !*d {
                let message = format!("value %{i} is never defined");
                self.errors.push(VerifyError {
                    function: f.name.clone(),
                    message,
                    span: None,
                });
            }
        }
        if f.tape != (self.grads > 0) {
            let message = if f.tape {
                "the function is marked `tape` but has no `grad`"
            } else {
                "the function has a `grad` but isn't marked `tape`"
            };
            self.error(message.to_owned(), None);
        }
    }

    /// Defines `v` with type `ty`, visible until its region ends.
    fn define(&mut self, v: ValueId, ty: &Ty, span: Option<Span>) {
        let i = v.0 as usize;
        let Some(table) = self.f.values.get(i) else {
            self.error(format!("value %{i} is outside the type table"), span);
            return;
        };
        if self.defined[i] {
            self.error(format!("value %{i} is defined twice"), span);
        }
        if table != ty {
            self.error(
                format!("value %{i} has two types: {table:?} and {ty:?}"),
                span,
            );
        }
        self.defined[i] = true;
        self.visible[i] = true;
    }

    fn uses(&mut self, v: ValueId, span: Span) {
        let i = v.0 as usize;
        if !self.visible.get(i).copied().unwrap_or(false) {
            self.error(
                format!("value %{i} is used where it isn't defined"),
                Some(span),
            );
        }
    }

    fn ty(&self, v: ValueId) -> &'m Ty {
        static UNKNOWN: Ty = Ty::Unknown;
        self.f.values.get(v.0 as usize).unwrap_or(&UNKNOWN)
    }

    /// Checks a region; the values it defines go out of scope at its end.
    /// It and [`Self::op`] are the verifier's recursion (regions nest as deep
    /// as the source's `if`s), so they stay thin: the checks of one op run in
    /// [`Self::check_op`].
    fn region(&mut self, region: &'m Region, kind: Kind<'m>) {
        let mut mine: Vec<ValueId> = Vec::new();
        let n = region.ops.len();
        if n == 0 {
            self.empty_region();
        }
        for (i, op) in region.ops.iter().enumerate() {
            if op.kind.is_terminator() != (i + 1 == n) {
                self.misplaced(op, i + 1 == n);
            }
            self.op(op, kind);
            mine.push(op.result);
        }
        for v in mine {
            self.visible[v.0 as usize] = false;
        }
    }

    #[inline(never)]
    fn empty_region(&mut self) {
        self.error("a region is empty: it has no terminator".to_owned(), None);
    }

    #[inline(never)]
    fn misplaced(&mut self, op: &Op, last: bool) {
        let message = if last {
            format!("a region ends in `{}`, not a terminator", op.kind.name())
        } else {
            format!("`{}` ends a region but isn't last", op.kind.name())
        };
        self.error(message, Some(op.span));
    }

    /// One op: its own checks, then its regions, then its value is defined.
    fn op(&mut self, op: &'m Op, kind: Kind<'m>) {
        self.check_op(op, kind);
        match &op.kind {
            OpKind::If {
                then_region,
                else_region,
                ..
            } => {
                self.region(then_region, Kind::Arm(&op.ty));
                self.region(else_region, Kind::Arm(&op.ty));
            }
            OpKind::For { var, body, .. } => {
                self.loop_var(*var, op.span);
                self.region(body, Kind::Loop);
                self.hide(*var);
            }
            OpKind::While { cond, body } => {
                self.region(cond, Kind::Cond);
                self.region(body, Kind::Loop);
            }
            OpKind::LogicThen { rhs, .. } => self.region(rhs, Kind::Logic),
            OpKind::Match { arms, .. } => {
                for arm in arms {
                    for (_, v) in &arm.binds {
                        self.loop_var(*v, op.span);
                    }
                    self.region(&arm.body, Kind::Arm(&op.ty));
                    for (_, v) in &arm.binds {
                        self.hide(*v);
                    }
                }
            }
            _ => {}
        }
        self.define_result(op);
    }

    #[inline(never)]
    fn loop_var(&mut self, var: ValueId, span: Span) {
        let ty = self.ty(var);
        self.define(var, ty, Some(span));
    }

    fn hide(&mut self, v: ValueId) {
        if let Some(seen) = self.visible.get_mut(v.0 as usize) {
            *seen = false;
        }
    }

    #[inline(never)]
    fn define_result(&mut self, op: &'m Op) {
        self.define(op.result, &op.ty, Some(op.span));
    }

    /// Every check on one op except its regions.
    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    fn check_op(&mut self, op: &'m Op, kind: Kind<'m>) {
        let span = op.span;
        if span.end > self.m.source_len || span.start > span.end {
            self.error(
                "the op's span lies outside the source".to_owned(),
                Some(span),
            );
        } else if span.start < self.f.span.start || span.end > self.f.span.end {
            self.error(
                "the op's span lies outside its function's".to_owned(),
                Some(span),
            );
        }
        if types::has_error(&op.ty) {
            self.error("the op has the error type".to_owned(), Some(span));
        }
        for v in op.kind.operands() {
            self.uses(v, span);
        }
        match &op.kind {
            OpKind::Yield(v) => {
                let ok = match (kind, v) {
                    (Kind::Arm(t), Some(v)) if !matches!(t, Ty::Unit | Ty::Never) => {
                        let got = self.ty(*v);
                        if !types::fits(got, t) {
                            self.error(
                                format!("`yield` gives {got:?}, but the `if` is {t:?}"),
                                Some(span),
                            );
                        }
                        true
                    }
                    (Kind::Arm(t), None) => matches!(t, Ty::Unit | Ty::Never),
                    (Kind::Loop, None) | (Kind::Logic, Some(_)) => true,
                    _ => false,
                };
                if !ok {
                    self.error(
                        "this region can't end in this `yield`".to_owned(),
                        Some(span),
                    );
                }
            }
            // Any region may leave the function (decision 73).
            OpKind::Return(v) => {
                let ret = &self.f.ret;
                match (v, ret) {
                    (None, Ty::Unit) => {}
                    (Some(v), r) if !matches!(r, Ty::Unit) => {
                        let got = self.ty(*v);
                        if !types::fits(got, r) {
                            self.error(
                                format!("`return` gives {got:?}, but the function returns {r:?}"),
                                Some(span),
                            );
                        }
                    }
                    _ => self.error(
                        "`return` doesn't match the function's return type".to_owned(),
                        Some(span),
                    ),
                }
            }
            OpKind::Condition(c) => {
                if !matches!(kind, Kind::Cond) {
                    self.error(
                        "`condition` outside a `while` condition".to_owned(),
                        Some(span),
                    );
                }
                self.is_bool(*c, span);
            }
            OpKind::Unreachable => {}
            OpKind::LocalGet(s) | OpKind::LocalSet(s, _) => match self.f.slots.get(s.0 as usize) {
                None => self.error(format!("slot ${} doesn't exist", s.0), Some(span)),
                Some(slot) => {
                    if let OpKind::LocalSet(_, v) = &op.kind {
                        let got = self.ty(*v);
                        if !types::fits(got, &slot.ty) {
                            self.error(
                                format!("`local.set` of {got:?} into a slot of {:?}", slot.ty),
                                Some(span),
                            );
                        }
                    }
                }
            },
            OpKind::GlobalGet(g) if self.m.globals.get(g.0 as usize).is_none() => {
                self.error(format!("global {} doesn't exist", g.0), Some(span));
            }
            OpKind::Call { func, args } => match self.m.functions.get(func.0 as usize) {
                None => self.error(format!("function {} doesn't exist", func.0), Some(span)),
                Some(callee) => {
                    if callee.params.len() == args.len() {
                        for (p, a) in callee.params.iter().zip(args) {
                            let got = self.ty(*a);
                            if !types::fits(got, &p.ty) {
                                self.error(
                                    format!(
                                        "argument `{}` of `{}` is {got:?}, not {:?}",
                                        p.name, callee.name, p.ty
                                    ),
                                    Some(span),
                                );
                            }
                        }
                    } else {
                        self.error(
                            format!(
                                "`{}` takes {} arguments, but the call has {}",
                                callee.name,
                                callee.params.len(),
                                args.len()
                            ),
                            Some(span),
                        );
                    }
                }
            },
            OpKind::StructNew { def, fields } => match self.m.struct_of(*def) {
                Some(s) if s.fields.len() == fields.len() => {}
                Some(s) => self.error(
                    format!(
                        "`{}` has {} fields, but {} are given",
                        s.name,
                        s.fields.len(),
                        fields.len()
                    ),
                    Some(span),
                ),
                None => self.error(
                    "`struct.new` of something that isn't a struct".to_owned(),
                    Some(span),
                ),
            },
            OpKind::EnumNew {
                def,
                variant,
                fields,
            } => match self
                .m
                .enum_of(*def)
                .map(|e| (e, e.variants.get(*variant as usize)))
            {
                Some((e, Some(v))) if v.fields.len() == fields.len() => {
                    if !matches!(&op.ty, Ty::Enum { def: d } if d == def) {
                        self.error(
                            format!("`enum.new` of `{}` has another type", e.name),
                            Some(span),
                        );
                    }
                }
                Some((e, Some(v))) => self.error(
                    format!(
                        "`{}.{}` has {} fields, but {} are given",
                        e.name,
                        v.name,
                        v.fields.len(),
                        fields.len()
                    ),
                    Some(span),
                ),
                Some((e, None)) => {
                    self.error(format!("`{}` has no variant {variant}", e.name), Some(span))
                }
                None => self.error(
                    "`enum.new` of something that isn't an enum".to_owned(),
                    Some(span),
                ),
            },
            OpKind::Match { value, arms } => self.match_arms(*value, arms, span),
            OpKind::LayerNew { def, members } => match self.m.layer_of(*def) {
                Some(l) if l.members.len() == members.len() => {}
                Some(l) => self.error(
                    format!(
                        "`{}` has {} members, but {} are given",
                        l.name,
                        l.members.len(),
                        members.len()
                    ),
                    Some(span),
                ),
                None => self.error(
                    "`layer.new` of something that isn't a layer".to_owned(),
                    Some(span),
                ),
            },
            OpKind::Field {
                base,
                index: Some(i),
                ..
            }
            | OpKind::FieldSet {
                base,
                index: Some(i),
                ..
            } => {
                let n = match self.ty(*base) {
                    Ty::Struct { def, .. } => self.m.struct_of(*def).map(|s| s.fields.len()),
                    Ty::Layer { def, .. } => self.m.layer_of(*def).map(|l| l.members.len()),
                    _ => None,
                };
                if n.is_some_and(|n| *i as usize >= n) {
                    self.error(format!("field index {i} is out of range"), Some(span));
                }
            }
            OpKind::Grad { .. } => self.grads += 1,
            OpKind::If { cond, .. } => self.is_bool(*cond, span),
            _ => {}
        }
    }

    /// A `match`'s arms: one enum, real variants and fields, and every
    /// variant covered or a `_`.
    #[inline(never)]
    fn match_arms(&mut self, value: ValueId, arms: &[crate::ir::MatchArm], span: Span) {
        use crate::ir::ArmPattern;
        if arms.is_empty() {
            self.error("a `match` has no arms".to_owned(), Some(span));
            return;
        }
        let mut enum_def = match self.ty(value) {
            Ty::Enum { def } => Some(*def),
            _ => None,
        };
        let known = enum_def.is_some();
        let mut covered: Vec<u32> = Vec::new();
        let mut wild = false;
        for arm in arms {
            let ArmPattern::Variant { def, variant } = arm.pattern else {
                wild = true;
                if !arm.binds.is_empty() {
                    self.error("a `_` arm binds a field".to_owned(), Some(span));
                }
                continue;
            };
            match enum_def {
                None => enum_def = Some(def),
                Some(e) if e == def => {}
                Some(_) => {
                    let message = if known {
                        "a `match` arm names a variant of another enum than its value's"
                    } else {
                        "the arms of a `match` name variants of two enums"
                    };
                    self.error(message.to_owned(), Some(span));
                    continue;
                }
            }
            let Some(layout) = self.m.enum_of(def) else {
                self.error(
                    "a `match` arm names something that isn't an enum".to_owned(),
                    Some(span),
                );
                continue;
            };
            let Some(v) = layout.variants.get(variant as usize) else {
                self.error(
                    format!("`{}` has no variant {variant}", layout.name),
                    Some(span),
                );
                continue;
            };
            if !covered.contains(&variant) {
                covered.push(variant);
            }
            let mut last: Option<u32> = None;
            for (i, b) in &arm.binds {
                if last.is_some_and(|l| l >= *i) {
                    self.error(
                        "a `match` arm's binds are not in field order, or repeat one".to_owned(),
                        Some(span),
                    );
                }
                last = Some(*i);
                match v.fields.get(*i as usize) {
                    Some(f)
                        if types::fits(self.ty(*b), &f.ty) && types::fits(&f.ty, self.ty(*b)) => {}
                    Some(f) => self.error(
                        format!(
                            "a bind of field `{}` of `{}.{}` has another type",
                            f.name, layout.name, v.name
                        ),
                        Some(span),
                    ),
                    None => self.error(
                        format!("`{}.{}` has no field {i}", layout.name, v.name),
                        Some(span),
                    ),
                }
            }
        }
        if wild {
            return;
        }
        let Some(layout) = enum_def.and_then(|d| self.m.enum_of(d)) else {
            return;
        };
        if covered.len() < layout.variants.len() {
            self.error(
                format!(
                    "a `match` on `{}` covers neither every variant nor `_`",
                    layout.name
                ),
                Some(span),
            );
        }
    }

    fn is_bool(&mut self, v: ValueId, span: Span) {
        let got = self.ty(v);
        if !types::fits(got, &types::scalar("bool")) {
            self.error(
                format!("a condition must be a `bool`, not {got:?}"),
                Some(span),
            );
        }
    }
}

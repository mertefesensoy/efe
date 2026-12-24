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
//! - **Variables** (decision 252). Every type names only what a reader can
//!   resolve: nothing the checker's inference left open, and no variable
//!   outside the brackets of its function or layout, or its own layer's
//!   sizes. A size may also be a constant of the module.
//! - **References.** Functions, globals, slots, layouts and field indices
//!   exist; calls, struct, enum and layer constructions have one value per
//!   parameter, field or member.
//! - **`match`** (Stage G2). Its arms are `_` or variants of one enum, the
//!   enum of its value when that is known; together they cover every
//!   variant or include `_`. An arm's binds are fields of its variant, each
//!   once, defined at the start of its region with the field's type. Each
//!   arm's region ends as an `if`'s does.
//! - **Spans** lie in the source and inside their function's span.
//! - **The order of globals** (decision 295). No function that a global's body
//!   can reach reads that global or a later one: see [`order`].
//! - **The tape.** A function is marked `tape` exactly when it contains a
//!   `grad`.

mod order;

use std::fmt;

use efe_check::ty::Ty;
use efe_parser::Span;
use efe_resolve::{DefId, DefKind};

use crate::ir::{FnKind, Function, Module, Op, OpKind, Region, ValueId};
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
        layout(m, &g.name, &[], &g.ty, &mut errors);
    }
    for s in &m.structs {
        let scope = [&s.dims[..], &s.type_params].concat();
        for f in &s.fields {
            layout(m, &s.name, &scope, &f.ty, &mut errors);
        }
        bounds(m, &s.name, &s.type_params, &s.bounds, &mut errors);
    }
    for e in &m.enums {
        for f in e.variants.iter().flat_map(|v| &v.fields) {
            layout(m, &e.name, &e.type_params, &f.ty, &mut errors);
        }
        bounds(m, &e.name, &e.type_params, &e.bounds, &mut errors);
    }
    for l in &m.layers {
        for x in &l.members {
            layout(m, &l.name, &l.dims, &x.ty, &mut errors);
        }
    }
    order::verify(m, &mut errors);
    errors
}

/// A `where` clause bounds the variables in `scope`, the brackets', in their
/// order and each at most once: a type variable by `eq` or `key`, and one of
/// element types by `float`, `int` or `number` (decision 255).
fn bounds(
    m: &Module,
    name: &str,
    scope: &[DefId],
    bounds: &[(DefId, efe_parser::BoundKind)],
    errors: &mut Vec<VerifyError>,
) {
    let mut from = 0;
    for (d, b) in bounds {
        let at = scope.iter().skip(from).position(|x| x == d);
        let kind = m.defs.get(d.0 as usize).map(|x| x.kind);
        let fits = match kind {
            Some(DefKind::TypeVar { .. }) => b.on_types(),
            Some(DefKind::DtypeVar { .. }) => !b.on_types(),
            _ => false,
        };
        match at {
            Some(i) if fits => from += i + 1,
            _ => errors.push(VerifyError {
                function: name.to_owned(),
                message: format!(
                    "its `where` clause has `{}: {}` out of place",
                    m.def_name(*d),
                    b.as_str()
                ),
                span: None,
            }),
        }
    }
}

/// A layout's or global's type names only the variables in its brackets.
fn layout(m: &Module, name: &str, scope: &[DefId], ty: &Ty, errors: &mut Vec<VerifyError>) {
    if let Some(what) = types::unresolved(ty, &|d| declared(m, scope, d)) {
        errors.push(VerifyError {
            function: name.to_owned(),
            message: format!("a type in its declaration has {what}"),
            span: None,
        });
    }
}

/// True if `d` is in `scope`, or a constant, which any size may name.
fn declared(m: &Module, scope: &[DefId], d: DefId) -> bool {
    scope.contains(&d)
        || m.defs
            .get(d.0 as usize)
            .is_some_and(|x| matches!(x.kind, DefKind::Const))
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
        let mut scope = [&f.vars[..], &f.type_params].concat();
        if let FnKind::Method { layer, .. } | FnKind::Init { layer, .. } = f.kind {
            scope.extend(self.m.layer_of(layer).into_iter().flat_map(|l| &l.dims));
        }
        let m = self.m;
        let open = |ty: &Ty| types::unresolved(ty, &|d| declared(m, &scope, d));
        for (i, ty) in f.values.iter().enumerate() {
            if let Some(what) = open(ty) {
                self.error(format!("value %{i}'s type has {what}"), None);
            }
        }
        for s in &f.slots {
            if let Some(what) = open(&s.ty) {
                self.error(format!("slot `{}`'s type has {what}", s.name), None);
            }
        }
        if let Some(what) = open(&f.ret) {
            self.error(format!("the return type has {what}"), None);
        }
        let brackets = [&f.vars[..], &f.type_params].concat();
        bounds(m, &f.name, &brackets, &f.bounds, self.errors);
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
            // Stage G3c: keys and values alternate.
            OpKind::MapNew(items) if items.len() % 2 == 1 => self.error(
                format!(
                    "`map.new` has {} operands: its keys and values come in pairs",
                    items.len()
                ),
                Some(span),
            ),
            OpKind::GlobalGet(g) if self.m.globals.get(g.0 as usize).is_none() => {
                self.error(format!("global {} doesn't exist", g.0), Some(span));
            }
            OpKind::CheckCall { func, args } => match self.m.functions.get(func.0 as usize) {
                None => self.error(format!("function {} doesn't exist", func.0), Some(span)),
                Some(callee) if callee.params.len() != args.len() => self.error(
                    format!(
                        "`check.call` of `{}` has {} arguments, but it takes {}",
                        callee.name,
                        args.len(),
                        callee.params.len()
                    ),
                    Some(span),
                ),
                Some(_) => {}
            },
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
                    if !matches!(&op.ty, Ty::Enum { def: d, .. } if d == def) {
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

    /// A `match`'s arms: alternatives of the value's kind (an enum's real
    /// variants, integers its type holds, `bool`s, texts), binds only on an
    /// arm that is one variant, and coverage: `_`, or every variant, every
    /// integer of the type, or both `bool`s (decisions 145, 146, 156).
    #[inline(never)]
    fn match_arms(&mut self, value: ValueId, arms: &[crate::ir::MatchArm], span: Span) {
        use crate::ir::ArmPattern as P;
        if arms.is_empty() {
            self.error("a `match` has no arms".to_owned(), Some(span));
            return;
        }
        let mut kind = MatchKind::of(self.ty(value));
        let known = kind != MatchKind::Unknown;
        let mut variants: Vec<u32> = Vec::new();
        let mut ints: Vec<(i128, i128)> = Vec::new();
        let mut bools = [false; 2];
        let mut wild = false;
        for arm in arms {
            if arm.patterns.is_empty() {
                self.error("a `match` arm has no pattern".to_owned(), Some(span));
                continue;
            }
            let lone_variant = matches!(arm.patterns.as_slice(), [P::Variant { .. }]);
            if !arm.binds.is_empty() && !lone_variant {
                self.error(
                    "a `match` arm binds a field but isn't one variant".to_owned(),
                    Some(span),
                );
            }
            for p in &arm.patterns {
                let want = match p {
                    P::Variant { def, .. } => MatchKind::Enum(*def),
                    P::Int(_) | P::Range { .. } => MatchKind::Int(None),
                    P::Bool(_) => MatchKind::Bool,
                    P::Str(_) => MatchKind::Str,
                    P::Wild => {
                        wild = true;
                        continue;
                    }
                };
                kind = match (kind, want) {
                    (MatchKind::Unknown, w) => w,
                    (MatchKind::Enum(a), MatchKind::Enum(b)) if a == b => kind,
                    (MatchKind::Int(_), MatchKind::Int(_))
                    | (MatchKind::Bool, MatchKind::Bool)
                    | (MatchKind::Str, MatchKind::Str) => kind,
                    _ => {
                        let message = if known {
                            "a `match` pattern is of another kind than its value"
                        } else {
                            "the patterns of a `match` are of two kinds"
                        };
                        self.error(message.to_owned(), Some(span));
                        continue;
                    }
                };
                let (min, max) = match kind {
                    MatchKind::Int(Some(d)) => int_range(d),
                    _ => (i128::from(i64::MIN), i128::from(u64::MAX)),
                };
                match p {
                    P::Variant { def, variant } => {
                        if let Some(v) = self.variant_arm(
                            *def,
                            *variant,
                            lone_variant.then_some(&arm.binds),
                            span,
                        ) {
                            if !variants.contains(&v) {
                                variants.push(v);
                            }
                        }
                    }
                    P::Int(n) => {
                        if !(min..=max).contains(n) {
                            self.error(format!("the pattern {n} is outside its type"), Some(span));
                        }
                        ints.push((*n, *n));
                    }
                    P::Range { start, end } => {
                        let lo = start.unwrap_or(min);
                        let hi = end.map_or(max, |e| e - 1);
                        let outside = start.is_some_and(|s| !(min..=max).contains(&s))
                            || end.is_some_and(|e| !(min..=max).contains(&e));
                        if outside {
                            self.error(
                                "a range pattern's bound is outside its type".to_owned(),
                                Some(span),
                            );
                        }
                        if lo > hi {
                            self.error("a range pattern is empty".to_owned(), Some(span));
                        }
                        ints.push((lo, hi));
                    }
                    P::Bool(b) => bools[usize::from(*b)] = true,
                    P::Str(_) | P::Wild => {}
                }
            }
        }
        if wild {
            return;
        }
        let covered = match kind {
            MatchKind::Enum(def) => self
                .m
                .enum_of(def)
                .is_none_or(|l| variants.len() >= l.variants.len()),
            MatchKind::Int(Some(d)) => {
                let (min, max) = int_range(d);
                ints.sort_unstable();
                let mut next = min;
                for (a, b) in ints {
                    if a > next {
                        break;
                    }
                    next = next.max(b.saturating_add(1));
                }
                next > max
            }
            MatchKind::Bool => bools[0] && bools[1],
            _ => false,
        };
        if !covered {
            self.error(
                format!(
                    "a `match` on {} covers neither every value nor `_`",
                    kind.text(self.m)
                ),
                Some(span),
            );
        }
    }

    /// A variant alternative: the enum and variant exist, and the binds (of
    /// an arm that is this variant alone) name its fields once each, in
    /// field order, with their types. The variant's index if it exists.
    fn variant_arm(
        &mut self,
        def: efe_resolve::DefId,
        variant: u32,
        binds: Option<&Vec<(u32, ValueId)>>,
        span: Span,
    ) -> Option<u32> {
        let Some(layout) = self.m.enum_of(def) else {
            self.error(
                "a `match` arm names something that isn't an enum".to_owned(),
                Some(span),
            );
            return None;
        };
        let Some(v) = layout.variants.get(variant as usize) else {
            self.error(
                format!("`{}` has no variant {variant}", layout.name),
                Some(span),
            );
            return None;
        };
        let mut last: Option<u32> = None;
        for (i, b) in binds.map_or(&[][..], Vec::as_slice) {
            if last.is_some_and(|l| l >= *i) {
                self.error(
                    "a `match` arm's binds are not in field order, or repeat one".to_owned(),
                    Some(span),
                );
            }
            last = Some(*i);
            match v.fields.get(*i as usize) {
                Some(f) if types::fits(self.ty(*b), &f.ty) && types::fits(&f.ty, self.ty(*b)) => {}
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
        Some(variant)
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

/// What a `match` matches, from its value's type or its patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchKind {
    Unknown,
    Enum(efe_resolve::DefId),
    /// Integers, of a known type or (`None`) of one known only at run time.
    Int(Option<efe_parser::Dtype>),
    Bool,
    Str,
    Other,
}

impl MatchKind {
    fn of(ty: &Ty) -> Self {
        use efe_check::ty::{Dt, WeakKind};
        use efe_parser::ElemType;
        match ty {
            Ty::Enum { def, .. } => Self::Enum(*def),
            Ty::Str => Self::Str,
            Ty::Tensor(t) if t.shape.is_scalar() => match t.dtype {
                Dt::Known(ElemType::Bool) => Self::Bool,
                Dt::Known(ElemType::Num(d)) if int_range(d) != FLOAT_RANGE => Self::Int(Some(d)),
                Dt::Weak(WeakKind::Int) => Self::Int(None),
                Dt::Known(_) | Dt::Weak(_) => Self::Other,
                _ => Self::Unknown,
            },
            // A bound field of a generic variant can still carry the
            // layout's type parameter in IR. Its actual kind comes from
            // the matched value, so the interpreter checks it at runtime.
            Ty::Tensor(_) | Ty::Param(_) | Ty::Unknown | Ty::Error | Ty::Never => Self::Unknown,
            _ => Self::Other,
        }
    }

    fn text(self, m: &Module) -> String {
        match self {
            Self::Enum(def) => format!("`{}`", m.def_name(def)),
            Self::Int(Some(d)) => format!("`{}`", d.as_str()),
            Self::Int(None) => "an integer".to_owned(),
            Self::Bool => "`bool`".to_owned(),
            Self::Str => "`str`".to_owned(),
            Self::Unknown | Self::Other => "a value".to_owned(),
        }
    }
}

/// `int_range`'s answer for a type that isn't an integer.
const FLOAT_RANGE: (i128, i128) = (i128::MIN, i128::MAX);

/// The values an integer type holds.
fn int_range(d: efe_parser::Dtype) -> (i128, i128) {
    use efe_parser::Dtype as D;
    match d {
        D::I4 => (-8, 7),
        D::I8 => (i8::MIN.into(), i8::MAX.into()),
        D::I16 => (i16::MIN.into(), i16::MAX.into()),
        D::I32 => (i32::MIN.into(), i32::MAX.into()),
        D::I64 => (i64::MIN.into(), i64::MAX.into()),
        D::U8 => (0, u8::MAX.into()),
        D::U16 => (0, u16::MAX.into()),
        D::U32 => (0, u32::MAX.into()),
        D::U64 => (0, u64::MAX.into()),
        _ => FLOAT_RANGE,
    }
}

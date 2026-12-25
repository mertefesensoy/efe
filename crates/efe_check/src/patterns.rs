//! `match` patterns and coverage (Stages G2a and G2b, decisions 142–157).
//!
//! - A pattern is one alternative, or several separated by `|` (which bind
//!   no names in G2). An alternative is `_`, a variant, a literal (an
//!   integer, `true`, `false`, a `str`; no floats), a constant whose value
//!   is known while compiling (decision 154), or a half-open integer range
//!   of those (`0x30..0x3A`, `0x80..`, `..0x30`; decision 146).
//! - The value matched decides what its patterns may be: an enum's
//!   variants, an integer's numbers and ranges, a `bool`'s `true` and
//!   `false`, a `str`'s texts. A value of unknown type takes the kind of its
//!   first pattern. A number or bound its type can't hold is an error.
//! - An alternative every value of which earlier alternatives already match
//!   can never match, and is an error (decisions 147, 153, 155): a repeated
//!   variant or literal, a covered range, anything after `_`, and a `_`
//!   after everything is covered. Partial overlap is fine; the first match
//!   wins.
//! - Without `_`, a `match` covers its value's type: every variant of an
//!   enum, every number of an integer type (ranges and literals together),
//!   `true` and `false`. A `str`, and an integer of unknown type, need `_`.
//!
//! Each literal, range or constant alternative's folded value is recorded
//! for the IR (decision 156).

use std::collections::BTreeMap;

use efe_parser::{Dtype, ElemType, Expr, Lit, MatchExpr, Pattern, PatternKind, Span};
use efe_resolve::{DefId, DefKind};

use crate::checker::{Checker, int_range};
use crate::consts::ConstVal;
use crate::error::CheckErrorKind;
use crate::infer::Kind;
use crate::ty::{Dt, Ty, is_int};

/// A value known while compiling: a constant's or an immutable local's
/// (decision 154), which a pattern may name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Known {
    /// An integer, exact.
    Int(i128),
    /// `true` or `false`.
    Bool(bool),
    /// A text.
    Str(String),
    /// A typed integer operation failed. Diagnose only a use in a pattern.
    FailedInt(String),
}

/// What a literal, range or constant alternative matches, its constants
/// folded (decision 156). The IR prints these in an arm's header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternValue {
    /// One integer.
    Int(i128),
    /// The integers from `start` (included) to `end` (excluded); an end
    /// left out is the type's own.
    Range {
        /// The first integer matched, if written.
        start: Option<i128>,
        /// The first integer after the range, if written.
        end: Option<i128>,
    },
    /// `true` or `false`.
    Bool(bool),
    /// A text, its escapes processed.
    Str(String),
}

/// What a `match` matches: the kind of its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Domain {
    /// Not known yet: a value of unknown type, until a pattern decides.
    Unknown,
    /// An enum's variants.
    Enum(DefId),
    /// Integers, of a known type or (`None`) of one known only when the
    /// program runs.
    Int(Option<Dtype>),
    /// `true` and `false`.
    Bool,
    /// Texts.
    Str,
    /// Anything else (a float, a tensor, a struct): only `_` matches it.
    Other,
}

/// What one alternative matches.
#[derive(Debug, Clone, PartialEq)]
enum Alt {
    All,
    Variant(DefId),
    /// The integers from the first to the second, both included.
    Ints(i128, i128),
    Bool(bool),
    Str(String),
}

/// What a `match`'s alternatives have matched so far.
struct Cover {
    domain: Domain,
    /// True if the domain is the value's type; false if a pattern set it.
    from_value: bool,
    /// The first `_`.
    all: Option<Span>,
    /// Each alternative matched so far, with its span, in source order.
    alts: Vec<(Alt, Span)>,
    /// The union of the integer alternatives, as disjoint inclusive intervals.
    ints: BTreeMap<i128, i128>,
    /// True once a pattern failed to check: coverage isn't reported then.
    failed: bool,
}

impl Cover {
    fn covers_ints(&self, lo: i128, hi: i128) -> bool {
        self.ints
            .range(..=lo)
            .next_back()
            .is_some_and(|(_, &end)| hi <= end)
    }

    fn insert_ints(&mut self, mut lo: i128, mut hi: i128) {
        if let Some((&start, &end)) = self.ints.range(..=lo).next_back() {
            if hi <= end {
                return;
            }
            if lo <= end.saturating_add(1) {
                lo = start;
                self.ints.remove(&start);
            }
        }
        while let Some((&start, &end)) = self.ints.range(lo..=hi.saturating_add(1)).next() {
            hi = hi.max(end);
            self.ints.remove(&start);
        }
        self.ints.insert(lo, hi);
    }
}

impl<'a> Checker<'a, '_> {
    /// Records a known immutable value for patterns (decision 154), after
    /// the initializer's annotation or default has settled its type.
    #[inline(never)]
    pub(crate) fn note_known(&mut self, def: DefId, value: &Expr<'a>, first_type: usize) {
        let typed = self
            .typed_int(def)
            .and_then(|_| self.fold_typed_int(value, first_type));
        let known = match typed {
            Some(Ok(value)) => Some(Known::Int(value)),
            Some(Err(message)) => Some(Known::FailedInt(message)),
            None => self.known_value(value),
        };
        if let Some(known) = known {
            self.known.insert(def, known);
        }
    }

    /// The value of `e` if it is known while compiling (decision 154): a
    /// literal or constant integer expression, a `bool` literal or constant,
    /// or a text.
    pub(crate) fn known_value(&self, e: &efe_parser::Expr<'a>) -> Option<Known> {
        use efe_parser::ExprKind as E;
        if let Some(text) = self.known_text(e) {
            return Some(Known::Str(text));
        }
        let mut inner = e;
        while let E::Paren(x) = &inner.kind {
            inner = x;
        }
        match &inner.kind {
            E::Lit(Lit::Bool(b)) => return Some(Known::Bool(*b)),
            E::Name(_) | E::Field { .. } => {
                if let Some(k) = self.value_def(inner).and_then(|d| self.known.get(&d)) {
                    return Some(k.clone());
                }
            }
            _ => {}
        }
        // Only a constant expression is evaluated, as G1e does: the check
        // stops at the first operand that isn't one, in a small frame, so a
        // long chain of variables never reaches the evaluator's recursion.
        if !self.constant_expr(e) {
            return None;
        }
        let v = crate::consts::eval(e, &|n| {
            let d = self.value_def(n)?;
            match self.known.get(&d) {
                Some(Known::Int(v)) => return Some(ConstVal::Int(*v)),
                Some(Known::FailedInt(_)) => return None,
                _ => {}
            }
            if let Some((v, _)) = self.const_vals.get(&d) {
                return Some(*v);
            }
            self.const_values
                .get(&d)
                .map(|&v| ConstVal::Int(i128::from(v)))
        })?;
        match v {
            ConstVal::Int(v) => Some(Known::Int(v)),
            ConstVal::Float(_) => None,
        }
    }

    /// A `match` at `span`: its value, then each arm's alternatives and
    /// value in order. Its type joins the arms' as `if` joins its branches;
    /// in statement position (see `discard_at`) every arm's value is
    /// dropped.
    pub(crate) fn match_expr(&mut self, m: &MatchExpr<'a>, span: Span) -> Ty {
        let discard = self.take_discard(span);
        let at = m.scrutinee.span;
        let scrut = match self.expr(&m.scrutinee) {
            open if self.unsettled(&open, "`match`", at, at, None) => Ty::Error,
            scrut => scrut,
        };
        let domain = self.domain_of(&scrut);
        let mut cover = Cover {
            domain,
            from_value: domain != Domain::Unknown,
            all: None,
            alts: Vec::new(),
            ints: BTreeMap::new(),
            failed: matches!(scrut, Ty::Error),
        };
        let left = std::mem::take(&mut self.left);
        if left.is_some() {
            self.dead.push(Span::new(at.end, span.end));
        }
        let mut all_left = true;
        let mut ty = Ty::Never;
        let mut arms = Vec::with_capacity(m.arms.len());
        let mut agree = true;
        for arm in &m.arms {
            self.arm_patterns(&scrut, &arm.pattern, &mut cover);
            if discard {
                self.discard_at = Some(arm.body.span);
            }
            let t = self.expr(&arm.body);
            all_left &= self.left.take().is_some();
            arms.push((Some(arm.body.span), t.clone()));
            ty = self.join(ty, t, arm.body.span, "arms of `match`");
            // Arms that disagree are reported here, and only here.
            agree &= !matches!(ty, Ty::Error);
        }
        if agree {
            self.note_branches(span, &arms);
        }
        self.left = left.or((all_left && !m.arms.is_empty()).then_some(span.start));
        self.exhaustive(&scrut, &cover, m.scrutinee.span);
        if discard { Ty::Unit } else { ty }
    }

    /// One arm's alternatives, each checked, then reported if it can never
    /// match, then added to what is covered.
    #[inline(never)]
    fn arm_patterns(&mut self, scrut: &Ty, pattern: &Pattern<'a>, cover: &mut Cover) {
        let alts: &[Pattern<'a>] = match &pattern.kind {
            PatternKind::Or(alts) => alts,
            _ => std::slice::from_ref(pattern),
        };
        let or = alts.len() > 1;
        for alt in alts {
            let Some(a) = self.alternative(scrut, alt, cover) else {
                cover.failed = true;
                continue;
            };
            if let Some(hint) = self.covered_hint(&a, cover) {
                let what = if or { "alternative" } else { "arm" };
                self.error(
                    CheckErrorKind::Unreachable,
                    alt.span,
                    format!("this {what} can never match"),
                    None,
                    Some(hint),
                );
            }
            if a == Alt::All && cover.all.is_none() {
                cover.all = Some(alt.span);
            }
            if let Alt::Ints(lo, hi) = a {
                cover.insert_ints(lo, hi);
            }
            cover.alts.push((a, alt.span));
        }
    }

    /// What one alternative matches, after checking it against the value's
    /// kind and type; `None` after an error. A variant's fields are bound.
    fn alternative(&mut self, scrut: &Ty, alt: &Pattern<'a>, cover: &mut Cover) -> Option<Alt> {
        match &alt.kind {
            PatternKind::Wild => Some(Alt::All),
            PatternKind::Variant {
                variant,
                fields,
                rest,
                ..
            } => {
                let Some((owner, full, declared)) = self
                    .variant_at(variant.span)
                    .and_then(|v| self.variant_info(v).map(|i| (v, i)))
                    .map(|(v, (owner, full, declared))| ((v, owner), full, declared))
                else {
                    self.bind_unknown(fields);
                    return None;
                };
                let (vdef, enum_def) = owner;
                let ok = self.fix_domain(scrut, Domain::Enum(enum_def), None, alt.span, cover);
                // The fields' types with the value's type arguments (Stage
                // G3a): `v: T` of `Option[i64]` binds an `i64`.
                let args = match scrut {
                    Ty::Enum { def, args } if *def == enum_def => args.clone(),
                    _ => Vec::new(),
                };
                let params = self.type_params_of(enum_def);
                let declared: Vec<(&'a str, Ty)> = declared
                    .into_iter()
                    .map(|(n, t)| (n, self.subst(&t, &params, &args)))
                    .collect();
                self.bind_fields(&full, &declared, fields, *rest, alt.span);
                ok.then_some(Alt::Variant(vdef))
            }
            PatternKind::Lit { lit, negative } => {
                self.literal_alt(scrut, *lit, *negative, alt, cover)
            }
            PatternKind::Name(name) => {
                let known = self.constant_of(name.span, name.name)?;
                self.known_alt(scrut, known, name.span, alt, cover)
            }
            PatternKind::Range { start, end } => {
                self.range_alt(scrut, start.as_deref(), end.as_deref(), alt, cover)
            }
            PatternKind::Or(_) | PatternKind::Error => None,
        }
    }

    /// A literal alternative: an integer, `true`, `false` or a text. A float
    /// is an error (decision 143).
    fn literal_alt(
        &mut self,
        scrut: &Ty,
        lit: Lit<'a>,
        negative: bool,
        alt: &Pattern<'a>,
        cover: &mut Cover,
    ) -> Option<Alt> {
        match lit {
            Lit::Float { .. } => {
                self.error(
                    CheckErrorKind::WrongOperand,
                    alt.span,
                    "there are no float patterns".to_owned(),
                    None,
                    Some("compare floats in an `if`, as in `if x < 0.5 { … }`".to_owned()),
                );
                None
            }
            Lit::Bool(b) => {
                if !self.fix_domain(scrut, Domain::Bool, None, alt.span, cover) {
                    return None;
                }
                self.pattern_values.push((alt.span, PatternValue::Bool(b)));
                Some(Alt::Bool(b))
            }
            Lit::Str(raw) => {
                if !self.fix_domain(scrut, Domain::Str, None, alt.span, cover) {
                    return None;
                }
                let text = efe_lexer::unescape(raw).into_owned();
                self.pattern_values
                    .push((alt.span, PatternValue::Str(text.clone())));
                Some(Alt::Str(text))
            }
            Lit::Int { digits, suffix } => {
                let v = self.int_literal(digits, negative, suffix, scrut, alt.span, cover)?;
                self.pattern_values.push((alt.span, PatternValue::Int(v)));
                Some(Alt::Ints(v, v))
            }
        }
    }

    /// An integer literal of a pattern or a range's bound: its value, after
    /// checking it against the value matched (decision 146, with the
    /// message a literal elsewhere gets).
    fn int_literal(
        &mut self,
        digits: &str,
        negative: bool,
        suffix: Option<Dtype>,
        scrut: &Ty,
        at: Span,
        cover: &mut Cover,
    ) -> Option<i128> {
        if !self.fix_domain(scrut, Domain::Int(suffix), suffix, at, cover) {
            return None;
        }
        let value = efe_lexer::int_value(digits)
            .and_then(|v| i128::try_from(v).ok())
            .and_then(|v| if negative { v.checked_neg() } else { Some(v) });
        let text = self.text(at);
        let fits = match (cover.domain, value) {
            (Domain::Int(Some(d)), Some(v)) => {
                let (lo, hi) = int_range(d);
                if !(lo..=hi).contains(&v) {
                    self.error(
                        CheckErrorKind::LiteralRange,
                        at,
                        format!(
                            "integer literal `{text}` doesn't fit `{}`, which holds {lo} to {hi}",
                            d.as_str()
                        ),
                        None,
                        None,
                    );
                    return None;
                }
                true
            }
            (_, Some(v)) => v >= i128::from(i64::MIN) && v <= i128::from(u64::MAX),
            (_, None) => false,
        };
        if !fits {
            self.error(
                CheckErrorKind::LiteralRange,
                at,
                format!(
                    "integer literal `{text}` is too large for any integer type; the widest, `u64`, holds 0 to {}",
                    u64::MAX
                ),
                None,
                None,
            );
            return None;
        }
        value
    }

    /// The value a constant's name in a pattern stands for (decision 154),
    /// or an error with the hint to compare in an `if`.
    fn constant_of(&mut self, at: Span, name: &str) -> Option<(DefId, Known)> {
        let def = self.use_def(at)?;
        let constant = matches!(
            self.kind(def),
            DefKind::Const | DefKind::Local { mutable: false }
        );
        if let Some(k) = self.known.get(&def).filter(|_| constant) {
            let Known::FailedInt(reason) = k else {
                return Some((def, k.clone()));
            };
            self.error(
                CheckErrorKind::NotConstant,
                at,
                format!("`{name}` can't be used in this pattern because {reason}"),
                None,
                None,
            );
            return None;
        }
        self.error(
            CheckErrorKind::NotConstant,
            at,
            format!("`{name}` is not a constant known while compiling, so it can't be a pattern"),
            None,
            Some(format!(
                "compare it in an `if` instead, as in `if v == {name} {{ … }}`"
            )),
        );
        None
    }

    /// A constant alternative: its known value, checked as a literal's is,
    /// with the message a constant gets elsewhere.
    fn known_alt(
        &mut self,
        scrut: &Ty,
        (def, known): (DefId, Known),
        at: Span,
        alt: &Pattern<'a>,
        cover: &mut Cover,
    ) -> Option<Alt> {
        match known {
            Known::Bool(b) => {
                if !self.fix_domain(scrut, Domain::Bool, None, at, cover) {
                    return None;
                }
                self.pattern_values.push((alt.span, PatternValue::Bool(b)));
                Some(Alt::Bool(b))
            }
            Known::Str(text) => {
                if !self.fix_domain(scrut, Domain::Str, None, at, cover) {
                    return None;
                }
                self.pattern_values
                    .push((alt.span, PatternValue::Str(text.clone())));
                Some(Alt::Str(text))
            }
            Known::Int(v) => {
                let v = self.int_constant(def, v, scrut, at, cover)?;
                self.pattern_values.push((alt.span, PatternValue::Int(v)));
                Some(Alt::Ints(v, v))
            }
            Known::FailedInt(_) => None,
        }
    }

    /// An integer constant of a pattern or a range's bound: a typed one
    /// must have the value's type; a weak one must fit it.
    fn int_constant(
        &mut self,
        def: DefId,
        v: i128,
        scrut: &Ty,
        at: Span,
        cover: &mut Cover,
    ) -> Option<i128> {
        let typed = self.typed_int(def);
        if !self.fix_domain(scrut, Domain::Int(typed), typed, at, cover) {
            return None;
        }
        if let Domain::Int(Some(d)) = cover.domain {
            let (lo, hi) = int_range(d);
            if !(lo..=hi).contains(&v) {
                let name = self.text(at);
                self.error(
                    CheckErrorKind::LiteralRange,
                    at,
                    format!(
                        "`{name}` is {v}, and `{}` holds only {lo} to {hi}",
                        d.as_str()
                    ),
                    None,
                    None,
                );
                return None;
            }
        }
        Some(v)
    }

    /// The integer type a constant or local has, if it is fixed (not weak).
    fn typed_int(&mut self, def: DefId) -> Option<Dtype> {
        let ty = match self.kind(def) {
            DefKind::Const => self
                .consts
                .get(&def)
                .map(|c| (c.ty.clone(), c.untyped.is_some())),
            _ => self
                .locals
                .get(&def)
                .map(|t| (t.clone(), self.adaptive.contains_key(&def))),
        };
        let (Ty::Tensor(t), false) = ty? else {
            return None;
        };
        if !t.shape.is_scalar() {
            return None;
        }
        match self.infer.resolve(t.dtype) {
            Dt::Known(ElemType::Num(d)) if is_int(ElemType::Num(d)) => Some(d),
            _ => None,
        }
    }

    /// A range alternative: each bound a literal or constant integer within
    /// the value's type, and a non-empty range (decision 146).
    fn range_alt(
        &mut self,
        scrut: &Ty,
        start: Option<&Pattern<'a>>,
        end: Option<&Pattern<'a>>,
        alt: &Pattern<'a>,
        cover: &mut Cover,
    ) -> Option<Alt> {
        let lo = match start {
            Some(b) => Some(self.bound(scrut, b, cover)?),
            None => None,
        };
        let hi = match end {
            Some(b) => Some(self.bound(scrut, b, cover)?),
            None => None,
        };
        if !self.fix_domain(scrut, Domain::Int(None), None, alt.span, cover) {
            return None;
        }
        let (min, max) = match cover.domain {
            Domain::Int(Some(d)) => int_range(d),
            _ => (i128::from(i64::MIN), i128::from(u64::MAX)),
        };
        let first = lo.unwrap_or(min);
        let after = hi.unwrap_or(max + 1);
        if first >= after {
            let text = self.text(alt.span);
            self.error(
                CheckErrorKind::Unreachable,
                alt.span,
                format!("the range `{text}` is empty, so it can never match"),
                None,
                Some("a range includes its start and stops before its end".to_owned()),
            );
            return None;
        }
        self.pattern_values
            .push((alt.span, PatternValue::Range { start: lo, end: hi }));
        Some(Alt::Ints(first, after - 1))
    }

    /// A range's bound: an integer literal or constant.
    fn bound(&mut self, scrut: &Ty, b: &Pattern<'a>, cover: &mut Cover) -> Option<i128> {
        match &b.kind {
            PatternKind::Lit {
                lit: Lit::Int { digits, suffix },
                negative,
            } => self.int_literal(digits, *negative, *suffix, scrut, b.span, cover),
            PatternKind::Name(name) => match self.constant_of(name.span, name.name)? {
                (def, Known::Int(v)) => self.int_constant(def, v, scrut, b.span, cover),
                _ => {
                    self.range_bound_error(b.span);
                    None
                }
            },
            _ => {
                self.range_bound_error(b.span);
                None
            }
        }
    }

    #[inline(never)]
    fn range_bound_error(&mut self, at: Span) {
        self.error(
            CheckErrorKind::WrongOperand,
            at,
            "a range pattern's bounds are integers".to_owned(),
            None,
            None,
        );
    }

    /// The kind of value a `match` matches, from its type.
    fn domain_of(&mut self, scrut: &Ty) -> Domain {
        match scrut {
            Ty::Enum { def, .. } => Domain::Enum(*def),
            Ty::Str => Domain::Str,
            Ty::Tensor(t) if t.shape.is_scalar() => match self.infer.resolve(t.dtype) {
                Dt::Known(ElemType::Bool) => Domain::Bool,
                Dt::Known(ElemType::Num(d)) if is_int(ElemType::Num(d)) => Domain::Int(Some(d)),
                Dt::Weak(crate::ty::WeakKind::Int) => Domain::Int(None),
                Dt::Known(_) | Dt::Weak(_) => Domain::Other,
                _ => Domain::Unknown,
            },
            Ty::Tensor(t) if t.shape.dims().is_some() => Domain::Other,
            Ty::Tensor(_) | Ty::Unknown | Ty::Error | Ty::Never => Domain::Unknown,
            _ => Domain::Other,
        }
    }

    /// Checks that an alternative of kind `want` fits the value matched
    /// (or, for a value of unknown type, the kind its first pattern set). A
    /// literal or constant of a fixed integer type (`typed`) must have the
    /// value's type. True if it fits.
    fn fix_domain(
        &mut self,
        scrut: &Ty,
        want: Domain,
        typed: Option<Dtype>,
        at: Span,
        cover: &mut Cover,
    ) -> bool {
        let misfit = cover.domain == Domain::Unknown && self.is_number_unlike(scrut, want);
        let fits = match (cover.domain, want) {
            _ if misfit => false,
            (Domain::Unknown, _) => {
                cover.domain = want;
                return true;
            }
            (Domain::Enum(a), Domain::Enum(b)) => a == b,
            (Domain::Int(have), Domain::Int(_)) => match (have, typed) {
                (Some(d), Some(t)) => d == t,
                (None, Some(t)) if !cover.from_value => {
                    cover.domain = Domain::Int(Some(t));
                    true
                }
                _ => true,
            },
            (Domain::Bool, Domain::Bool) | (Domain::Str, Domain::Str) => true,
            _ => false,
        };
        if fits {
            return true;
        }
        let this = match (want, typed) {
            (Domain::Int(_), Some(t)) => format!("a `{}`", t.as_str()),
            _ => self.domain_text(want),
        };
        let message = if cover.from_value || misfit {
            let shown = self.show(scrut);
            format!("this pattern is {this}, but the value matched is a `{shown}`")
        } else {
            let earlier = self.domain_text(cover.domain);
            format!("this pattern is {this}, but an earlier arm matches {earlier}")
        };
        if misfit {
            // Reported later, unless it is in code that never runs.
            if self.left.is_some() {
                self.dead.push(at);
            }
            self.misfits.push((at, message));
            return false;
        }
        self.error(CheckErrorKind::Mismatch, at, message, None, None);
        false
    }

    /// True if the value matched is a number whose type isn't fixed yet, such as `3`,
    /// and a pattern of kind `want` can't match it whatever type it gets.
    fn is_number_unlike(&mut self, scrut: &Ty, want: Domain) -> bool {
        let Ty::Tensor(t) = scrut else {
            return false;
        };
        if !t.shape.is_scalar() {
            return false;
        }
        match (self.infer.resolve(t.dtype), self.infer.kind(t.dtype)) {
            (Dt::Var(_), Some(Kind::Float)) => true,
            (Dt::Var(_), Some(Kind::Int | Kind::Number)) => !matches!(want, Domain::Int(_)),
            _ => false,
        }
    }

    /// `a `Shape``, `an integer`, `a `u8``, `a `bool``, `a `str``.
    fn domain_text(&self, d: Domain) -> String {
        match d {
            Domain::Enum(def) => format!("a `{}`", self.enums.get(&def).map_or("?", |e| e.name)),
            Domain::Int(Some(t)) => format!("a `{}`", t.as_str()),
            Domain::Int(None) => "an integer".to_owned(),
            Domain::Bool => "a `bool`".to_owned(),
            Domain::Str => "a `str`".to_owned(),
            Domain::Unknown | Domain::Other => "something else".to_owned(),
        }
    }

    /// If earlier alternatives already match everything `a` does, the hint
    /// saying what does (decisions 147, 153, 155).
    fn covered_hint(&self, a: &Alt, cover: &Cover) -> Option<String> {
        if let Some(all) = cover.all {
            let (line, col) = self.position(all);
            return Some(format!(
                "the `_` at {line}:{col} already matches everything"
            ));
        }
        let at = |span: Span| {
            let (line, col) = self.position(span);
            format!("{line}:{col}")
        };
        match a {
            Alt::All => self
                .complete(cover)
                .then(|| self.complete_text(cover.domain)),
            Alt::Variant(v) => cover.alts.iter().find(|(x, _)| x == a).map(|(_, s)| {
                let name = self
                    .variant_info(*v)
                    .map_or_else(|| "?".to_owned(), |(_, full, _)| full);
                format!("`{name}` is already matched at {}", at(*s))
            }),
            Alt::Bool(_) | Alt::Str(_) => cover
                .alts
                .iter()
                .find(|(x, _)| x == a)
                .map(|(_, s)| format!("`{}` at {} already matches it", self.text(*s), at(*s))),
            Alt::Ints(lo, hi) => {
                if !cover.covers_ints(*lo, *hi) {
                    return None;
                }
                let one = cover
                    .alts
                    .iter()
                    .find(|(x, _)| matches!(x, Alt::Ints(a, b) if a <= lo && hi <= b));
                if let Some((_, s)) = one {
                    return Some(format!(
                        "`{}` at {} already matches it",
                        self.text(*s),
                        at(*s)
                    ));
                }
                Some("the patterns before it already match every value it does".to_owned())
            }
        }
    }

    /// True if the alternatives so far match every value of the domain.
    fn complete(&self, cover: &Cover) -> bool {
        match cover.domain {
            Domain::Enum(def) => self.enums.get(&def).is_some_and(|e| {
                e.variants
                    .iter()
                    .all(|v| cover.alts.iter().any(|(a, _)| *a == Alt::Variant(v.def)))
            }),
            Domain::Int(Some(d)) => {
                let (lo, hi) = int_range(d);
                cover.covers_ints(lo, hi)
            }
            Domain::Bool => [true, false]
                .iter()
                .all(|b| cover.alts.iter().any(|(a, _)| *a == Alt::Bool(*b))),
            _ => false,
        }
    }

    fn complete_text(&self, d: Domain) -> String {
        match d {
            Domain::Enum(def) => format!(
                "every variant of `{}` is already covered",
                self.enums.get(&def).map_or("?", |e| e.name)
            ),
            Domain::Int(Some(t)) => format!("every `{}` is already covered", t.as_str()),
            _ => "`true` and `false` are already covered".to_owned(),
        }
    }

    /// A `match` without `_` covers its value's type (decisions 143, 145,
    /// 146); a `str`, and an integer of a type known only when the program
    /// runs, need `_`.
    #[inline(never)]
    fn exhaustive(&mut self, scrut: &Ty, cover: &Cover, at: Span) {
        if cover.all.is_some() || cover.failed || self.complete(cover) {
            return;
        }
        let missing: Vec<String> = match cover.domain {
            Domain::Enum(def) => {
                let Some(info) = self.enums.get(&def) else {
                    return;
                };
                info.variants
                    .iter()
                    .filter(|v| !cover.alts.iter().any(|(a, _)| *a == Alt::Variant(v.def)))
                    .map(|v| format!("{}.{}", info.name, v.name))
                    .collect()
            }
            Domain::Int(Some(d)) => gaps(&cover.ints, int_range(d)),
            Domain::Bool => [true, false]
                .iter()
                .filter(|b| !cover.alts.iter().any(|(a, _)| *a == Alt::Bool(**b)))
                .map(ToString::to_string)
                .collect(),
            Domain::Unknown if cover.alts.is_empty() => return,
            _ => {
                let shown = self.show(scrut);
                let hint = matches!(cover.domain, Domain::Int(None)).then(|| {
                    "its type, and so its range, is known only when the program runs".to_owned()
                });
                self.error(
                    CheckErrorKind::NotExhaustive,
                    at,
                    format!("a `match` on `{shown}` needs a `_` arm"),
                    None,
                    hint,
                );
                return;
            }
        };
        if missing.is_empty() {
            return;
        }
        let refs: Vec<&str> = missing.iter().map(String::as_str).collect();
        let list = crate::enums::name_list(&refs);
        self.error(
            CheckErrorKind::NotExhaustive,
            at,
            format!("this `match` doesn't cover {list}"),
            None,
            Some("add an arm for each, or `_ =>` for the rest".to_owned()),
        );
    }
}

/// The integers of `range` no interval covers, written as patterns: `58`,
/// `58..65`, `..48`, `128..`.
fn gaps(merged: &BTreeMap<i128, i128>, (min, max): (i128, i128)) -> Vec<String> {
    let mut out = Vec::new();
    let mut next = min;
    let push = |a: i128, b: i128, out: &mut Vec<String>| {
        out.push(if a == b {
            a.to_string()
        } else if b == max {
            format!("{a}..")
        } else if a == min {
            format!("..{}", b + 1)
        } else {
            format!("{a}..{}", b + 1)
        });
    };
    for (&a, &b) in merged {
        if b < min || a > max {
            continue;
        }
        if a > next {
            push(next, a - 1, &mut out);
        }
        next = next.max(b.saturating_add(1));
    }
    if next <= max {
        push(next, max, &mut out);
    }
    out
}

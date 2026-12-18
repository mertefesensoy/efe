//! Enums and `match` (Stage G2a, decisions 142–149).
//!
//! - An enum's variants have named fields, like a struct's: `Shape.Circle(r:
//!   2.0)` builds one, and `Shape.Empty` names a variant without fields.
//! - A `match` takes its arms in order. A variant pattern names every field
//!   it binds by name (`Shape.Rect(w, h: height)`), or ends with `..` for the
//!   rest (decision 148). A pattern binds nothing else: `_` matches anything.
//! - A `match` on an enum covers every variant or has a `_` arm; an arm that
//!   can never match (a variant matched before, or anything after `_`) is an
//!   error (decision 147).
//! - `==` and `!=` compare two enums or two structs of one type when every
//!   field compares that way: numbers, `bool`, `str`, and such enums and
//!   structs (decision 149). A tensor field makes it an error naming it.
//! - A struct that contains itself without an enum in between can never be
//!   built, so it is an error (decision 144).

use efe_parser::{
    BinaryOp, EnumDecl, Expr, FieldPattern, File, Ident, ItemKind, MatchExpr, PatternKind, Span,
};
use efe_resolve::{DefId, DefKind, Role, closest};

use crate::checker::{Checker, bool_scalar};
use crate::error::CheckErrorKind;
use crate::expr::Subst;
use crate::ty::Ty;

/// A variant's enum, its written name (`Shape.Circle`), and its fields.
type VariantOf<'a> = (DefId, String, Vec<(&'a str, Ty)>);

/// A struct's fields of struct type: each field's name, the struct it holds,
/// and the field's span.
type StructEdges<'a> = Vec<(&'a str, DefId, Span)>;

/// An enum's variants, in declared order.
pub(crate) struct EnumInfo<'a> {
    pub(crate) name: &'a str,
    pub(crate) variants: Vec<VariantInfo<'a>>,
}

/// One variant: its name, its declaration, and its fields with their types.
pub(crate) struct VariantInfo<'a> {
    pub(crate) name: &'a str,
    pub(crate) def: DefId,
    pub(crate) fields: Vec<(&'a str, Ty)>,
}

impl<'a> Checker<'a, '_> {
    /// Records an enum's variants and their field types.
    pub(crate) fn enum_signature(&mut self, decl: &EnumDecl<'a>) {
        let Some(def) = self.def_of(decl.name) else {
            return;
        };
        let mut variants = Vec::with_capacity(decl.variants.len());
        for v in &decl.variants {
            let Some(vdef) = self.def_of(v.name) else {
                continue;
            };
            let fields = v
                .fields
                .iter()
                .map(|f| (f.name.name, self.ty_of(&f.ty)))
                .collect();
            variants.push(VariantInfo {
                name: v.name.name,
                def: vdef,
                fields,
            });
        }
        self.enums.insert(
            def,
            EnumInfo {
                name: decl.name.name,
                variants,
            },
        );
    }

    /// The variant named at `span` (the `Circle` of `Shape.Circle`), if the
    /// resolver found one there.
    pub(crate) fn variant_at(&self, span: Span) -> Option<DefId> {
        self.use_def(span)
            .filter(|&d| matches!(self.kind(d), DefKind::Variant { .. }))
    }

    /// The enum a variant belongs to, its written name (`Shape.Circle`), and
    /// its fields.
    fn variant_info(&self, vdef: DefId) -> Option<VariantOf<'a>> {
        let DefKind::Variant { owner } = self.kind(vdef) else {
            return None;
        };
        let info = self.enums.get(&owner)?;
        let v = info.variants.iter().find(|v| v.def == vdef)?;
        Some((owner, format!("{}.{}", info.name, v.name), v.fields.clone()))
    }

    /// `Shape.Empty`, not called: a variant without fields.
    pub(crate) fn variant_value(&mut self, vdef: DefId, span: Span) -> Ty {
        let Some((owner, full, fields)) = self.variant_info(vdef) else {
            return Ty::Error;
        };
        if let Some((first, _)) = fields.first() {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`{full}` has fields, so it is built with them"),
                None,
                Some(format!("write `{full}({first}: …)`")),
            );
        }
        Ty::Enum { def: owner }
    }

    /// `Shape.Circle(r: 2.0)`: a variant built with its fields, given by name
    /// as a struct's are. Always the enum, so one mistake doesn't cascade.
    pub(crate) fn construct_variant(
        &mut self,
        vdef: DefId,
        positional: Vec<(Ty, Span)>,
        named: Vec<(Ident<'a>, Ty, Span)>,
        span: Span,
    ) -> Ty {
        let Some((owner, full, fields)) = self.variant_info(vdef) else {
            return Ty::Error;
        };
        let built = Ty::Enum { def: owner };
        if fields.is_empty() {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`{full}` has no fields"),
                None,
                Some(format!("write `{full}`, without `(…)`")),
            );
            return built;
        }
        if let Some((_, at)) = positional.first() {
            let example = fields.first().map_or("x", |f| f.0);
            self.error(
                CheckErrorKind::Arguments,
                *at,
                format!("the fields of `{full}` are given by name"),
                None,
                Some(format!("write `{full}({example}: …)`")),
            );
            return built;
        }
        let names: Vec<&'a str> = fields.iter().map(|(n, _)| *n).collect();
        let Some(slots) = self.pair_args(&full, &names, Vec::new(), named, span) else {
            return built;
        };
        let mut s = Subst::default();
        let templates: Vec<Ty> = fields
            .iter()
            .map(|(_, t)| self.instantiate(t, &s))
            .collect();
        self.bind_args(&full, &names, &templates, &slots, &mut s, "field");
        built
    }

    /// The hint for reading an enum's fields: match it, naming a variant
    /// that has some (`match v { Shape.Circle(r) => …, _ => … }`).
    pub(crate) fn match_hint(&self, def: DefId) -> String {
        let example = self.enums.get(&def).and_then(|e| {
            let v = e.variants.iter().find(|v| !v.fields.is_empty())?;
            let fields: Vec<&str> = v.fields.iter().map(|(n, _)| *n).collect();
            Some(format!("{}.{}({})", e.name, v.name, fields.join(", ")))
        });
        match example {
            Some(p) => format!(
                "match it to read a variant's fields, as in `match v {{ {p} => …, _ => … }}`"
            ),
            None => "its variants have no fields".to_owned(),
        }
    }

    /// An enum's name used as a value. As the base of `Shape.Circle` the
    /// resolver records it as a type, and it stands for nothing here.
    pub(crate) fn enum_name_value(&mut self, def: DefId, span: Span) -> Ty {
        if self.res.use_at(span).is_some_and(|u| u.role == Role::Type) {
            return Ty::Unknown;
        }
        let name = self.text(span);
        let example = self
            .enums
            .get(&def)
            .and_then(|e| e.variants.first())
            .map_or("Name", |v| v.name);
        self.error(
            CheckErrorKind::NotCallable,
            span,
            format!("`{name}` is an enum, not a value"),
            None,
            Some(format!(
                "name one of its variants, as in `{name}.{example}`"
            )),
        );
        Ty::Error
    }

    /// A `match` at `span`: its value, then each arm's pattern and body in
    /// order. Its type joins the arms' as `if` joins its branches; in
    /// statement position (see `discard_at`) every arm's value is dropped.
    pub(crate) fn match_expr(&mut self, m: &MatchExpr<'a>, span: Span) -> Ty {
        let discard = self.take_discard(span);
        let scrut = self.expr(&m.scrutinee);
        let mut arms = Arms {
            scrut_enum: match &scrut {
                Ty::Enum { def } => Some(*def),
                _ => None,
            },
            covered: Vec::new(),
            wild: None,
            variants_named: false,
            failed: matches!(scrut, Ty::Error),
        };
        let mut ty = Ty::Never;
        for arm in &m.arms {
            self.arm_pattern(&scrut, &arm.pattern.kind, arm.pattern.span, &mut arms);
            if discard {
                self.discard_at = Some(arm.body.span);
            }
            let t = self.expr(&arm.body);
            ty = self.join(ty, t, arm.body.span, "arms of `match`");
        }
        self.exhaustive(&scrut, &arms, m.scrutinee.span);
        if discard { Ty::Unit } else { ty }
    }

    /// One arm's pattern: an unreachable arm is reported, and a variant's
    /// fields are bound to their types.
    #[inline(never)]
    fn arm_pattern(&mut self, scrut: &Ty, kind: &PatternKind<'a>, at: Span, arms: &mut Arms) {
        if let Some(wild) = arms.wild {
            let (line, col) = self.position(wild);
            self.error(
                CheckErrorKind::Unreachable,
                at,
                "this arm can never match".to_owned(),
                None,
                Some(format!(
                    "the `_` at {line}:{col} already matches everything"
                )),
            );
        }
        match kind {
            PatternKind::Wild => {
                if arms.wild.is_none() {
                    arms.wild = Some(at);
                }
            }
            PatternKind::Variant {
                variant,
                fields,
                rest,
                ..
            } => {
                arms.variants_named = true;
                let Some(vdef) = self.variant_at(variant.span) else {
                    arms.failed = true;
                    self.bind_unknown(fields);
                    return;
                };
                let Some((owner, full, declared)) = self.variant_info(vdef) else {
                    arms.failed = true;
                    self.bind_unknown(fields);
                    return;
                };
                self.pattern_type(scrut, owner, at, arms);
                if let Some(&(_, first)) = arms.covered.iter().find(|(v, _)| *v == vdef) {
                    let (line, col) = self.position(first);
                    self.error(
                        CheckErrorKind::Unreachable,
                        at,
                        "this arm can never match".to_owned(),
                        None,
                        Some(format!("`{full}` is already matched at {line}:{col}")),
                    );
                } else if arms.wild.is_none() {
                    arms.covered.push((vdef, at));
                }
                self.bind_fields(&full, &declared, fields, *rest, at);
            }
            PatternKind::Error => arms.failed = true,
        }
    }

    /// A variant pattern of the enum `owner` against the value's type.
    fn pattern_type(&mut self, scrut: &Ty, owner: DefId, at: Span, arms: &mut Arms) {
        let ename = self.enums.get(&owner).map_or("?", |e| e.name);
        match scrut {
            Ty::Enum { def } if *def == owner => {}
            Ty::Error | Ty::Never => {}
            t if t.is_gradual() => {
                match arms.scrut_enum {
                    None => arms.scrut_enum = Some(owner),
                    Some(e) if e == owner => {}
                    Some(e) => {
                        let earlier = self.enums.get(&e).map_or("?", |i| i.name);
                        arms.failed = true;
                        self.error(
                        CheckErrorKind::Mismatch,
                        at,
                        format!("this pattern is a `{ename}`, but an earlier arm matches a `{earlier}`"),
                        None,
                        None,
                    );
                    }
                }
            }
            other => {
                arms.failed = true;
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::Mismatch,
                    at,
                    format!("this pattern is a `{ename}`, but the value matched is a `{shown}`"),
                    None,
                    None,
                );
            }
        }
    }

    /// A variant pattern's fields, each named once and bound to its type
    /// (`w`, `w: width`, or `w: _` to bind nothing); without `..` every field
    /// is named (decision 148).
    fn bind_fields(
        &mut self,
        full: &str,
        declared: &[(&'a str, Ty)],
        fields: &[FieldPattern<'a>],
        rest: bool,
        at: Span,
    ) {
        let mut named: Vec<&'a str> = Vec::new();
        for f in fields {
            let ty = match declared.iter().find(|(n, _)| *n == f.field.name) {
                Some((_, t)) => t.clone(),
                None => {
                    let hint = closest(f.field.name, declared.iter().map(|(n, _)| *n))
                        .map(|best| format!("did you mean `{best}`?"));
                    self.error(
                        CheckErrorKind::NoField,
                        f.field.span,
                        format!("`{full}` has no field `{}`", f.field.name),
                        None,
                        hint,
                    );
                    Ty::Error
                }
            };
            if named.contains(&f.field.name) {
                self.error(
                    CheckErrorKind::Arguments,
                    f.field.span,
                    format!("field `{}` is named twice in this pattern", f.field.name),
                    None,
                    None,
                );
            } else {
                named.push(f.field.name);
            }
            if let Some(def) = self.def_of(f.bind) {
                self.locals.insert(def, ty);
            }
        }
        if rest {
            return;
        }
        let missing: Vec<&str> = declared
            .iter()
            .map(|(n, _)| *n)
            .filter(|n| !named.contains(n))
            .collect();
        if missing.is_empty() {
            return;
        }
        let list = name_list(&missing);
        self.error(
            CheckErrorKind::Arguments,
            at,
            format!("this pattern leaves out {list} of `{full}`"),
            None,
            Some("name every field, or end the list with `..` for the rest".to_owned()),
        );
    }

    /// Binds a pattern's names when its variant isn't known.
    fn bind_unknown(&mut self, fields: &[FieldPattern<'a>]) {
        for f in fields {
            if let Some(def) = self.def_of(f.bind) {
                self.locals.insert(def, Ty::Error);
            }
        }
    }

    /// A `match` without `_` covers every variant of its enum (decision 145);
    /// one on anything else needs a `_` arm (decision 143).
    #[inline(never)]
    fn exhaustive(&mut self, scrut: &Ty, arms: &Arms, at: Span) {
        if arms.wild.is_some() || arms.failed {
            return;
        }
        let Some(def) = arms.scrut_enum else {
            if !arms.variants_named && !scrut.is_gradual() && !matches!(scrut, Ty::Never) {
                let shown = self.show(scrut);
                self.error(
                    CheckErrorKind::NotExhaustive,
                    at,
                    format!("a `match` on `{shown}` needs a `_` arm"),
                    None,
                    None,
                );
            }
            return;
        };
        let Some(info) = self.enums.get(&def) else {
            return;
        };
        let missing: Vec<String> = info
            .variants
            .iter()
            .filter(|v| !arms.covered.iter().any(|(c, _)| *c == v.def))
            .map(|v| format!("{}.{}", info.name, v.name))
            .collect();
        if missing.is_empty() {
            return;
        }
        let refs: Vec<&str> = missing.iter().map(String::as_str).collect();
        let list = name_list(&refs);
        self.error(
            CheckErrorKind::NotExhaustive,
            at,
            format!("this `match` doesn't cover {list}"),
            None,
            Some("add an arm for each, or `_ =>` for the rest".to_owned()),
        );
    }

    /// `a == b` or `a != b` with an enum or a struct on either side (decision
    /// 149): one type on both sides, whose fields all compare.
    #[inline(never)]
    pub(crate) fn compare_records(
        &mut self,
        op: BinaryOp,
        l: &Ty,
        r: &Ty,
        lhs: &Expr<'a>,
        rhs: &Expr<'a>,
    ) -> Ty {
        let sym = op.as_str();
        if !(matches!(op, BinaryOp::Eq | BinaryOp::Ne)) {
            let (bad, at) = if matches!(l, Ty::Enum { .. } | Ty::Struct { .. }) {
                (l, lhs.span)
            } else {
                (r, rhs.span)
            };
            let shown = self.show(bad);
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`{sym}` doesn't apply to `{shown}`"),
                None,
                None,
            );
            return Ty::Error;
        }
        if !self.fits(l, r) && !self.fits(r, l) {
            let (a, b) = (self.show(l), self.show(r));
            self.error(
                CheckErrorKind::WrongOperand,
                rhs.span,
                format!("`{sym}` compares two values of one type, not `{a}` and `{b}`"),
                None,
                None,
            );
            return Ty::Error;
        }
        let record = if matches!(l, Ty::Enum { .. } | Ty::Struct { .. }) {
            l
        } else {
            r
        };
        if let Some((owner, field)) = self.uncomparable(record) {
            let shown = self.show(record);
            let whose = if owner == shown {
                "its field".to_owned()
            } else {
                format!("the field of `{owner}`")
            };
            self.error(
                CheckErrorKind::WrongOperand,
                lhs.span,
                format!("`{sym}` doesn't apply to `{shown}`: {whose} `{field}` is a tensor"),
                None,
                Some("compare the fields that hold one value each, one by one".to_owned()),
            );
            return Ty::Error;
        }
        bool_scalar()
    }

    /// The first field, reached through enums and structs, that `==` can't
    /// compare: its owner's name and the field's. With a work list, as a
    /// chain of types may be long.
    fn uncomparable(&self, ty: &Ty) -> Option<(String, &'a str)> {
        let start = match ty {
            Ty::Enum { def } | Ty::Struct { def, .. } => *def,
            _ => return None,
        };
        let mut work = vec![start];
        let mut seen = vec![start];
        while let Some(def) = work.pop() {
            let fields: Vec<(String, &'a str, &Ty)> = if let Some(s) = self.structs.get(&def) {
                s.fields
                    .iter()
                    .map(|(n, t)| (s.name.to_owned(), *n, t))
                    .collect()
            } else if let Some(e) = self.enums.get(&def) {
                e.variants
                    .iter()
                    .flat_map(|v| {
                        v.fields
                            .iter()
                            .map(move |(n, t)| (format!("{}.{}", e.name, v.name), *n, t))
                    })
                    .collect()
            } else {
                continue;
            };
            for (owner, name, t) in fields {
                match t {
                    Ty::Tensor(tt) if tt.shape.is_scalar() => {}
                    Ty::Str | Ty::Unknown | Ty::Error => {}
                    Ty::Enum { def } | Ty::Struct { def, .. } => {
                        if !seen.contains(def) {
                            seen.push(*def);
                            work.push(*def);
                        }
                    }
                    _ => return Some((owner, name)),
                }
            }
        }
        None
    }

    /// A struct that contains itself through struct fields alone can never be
    /// built: the first value would need one already (decision 144). An enum
    /// in between ends the chain, since another variant can.
    pub(crate) fn struct_cycles(&mut self, file: &File<'a>) {
        let mut edges: Vec<(DefId, StructEdges<'a>)> = Vec::new();
        for item in &file.items {
            let ItemKind::Struct(decl) = &item.kind else {
                continue;
            };
            let Some(def) = self.def_of(decl.name) else {
                continue;
            };
            let Some(info) = self.structs.get(&def) else {
                continue;
            };
            let out = decl
                .fields
                .iter()
                .zip(&info.fields)
                .filter_map(|(f, (_, t))| match t {
                    Ty::Struct { def: target, .. } => Some((f.name.name, *target, f.name.span)),
                    _ => None,
                })
                .collect();
            edges.push((def, out));
        }
        let edges_of = |d: DefId| -> &[(&'a str, DefId, Span)] {
            edges
                .iter()
                .find(|(s, _)| *s == d)
                .map_or(&[][..], |(_, e)| e.as_slice())
        };
        let mut reported: Vec<DefId> = Vec::new();
        let mut errors: Vec<(Span, String)> = Vec::new();
        for &(start, _) in &edges {
            if reported.contains(&start) {
                continue;
            }
            // Depth-first with an explicit stack, as `layer_cycles` is.
            let mut path: Vec<(DefId, &'a str, Span)> = Vec::new();
            let mut stack: Vec<(DefId, usize)> = vec![(start, 0)];
            let mut seen: Vec<DefId> = vec![start];
            let mut found: Option<Vec<(DefId, &'a str, Span)>> = None;
            while let Some((s, next)) = stack.pop() {
                let Some(&(field, target, span)) = edges_of(s).get(next) else {
                    path.pop();
                    continue;
                };
                stack.push((s, next + 1));
                if target == start {
                    let mut cycle = path.clone();
                    cycle.push((s, field, span));
                    found = Some(cycle);
                    break;
                }
                if !seen.contains(&target) {
                    seen.push(target);
                    path.push((s, field, span));
                    stack.push((target, 0));
                }
            }
            let Some(cycle) = found else {
                continue;
            };
            let name_of = |d: &DefId| self.structs.get(d).map_or("?", |i| i.name);
            let names: Vec<String> = cycle
                .iter()
                .map(|(s, f, _)| format!("`{}.{f}`", name_of(s)))
                .collect();
            let (_, _, at) = cycle[cycle.len() - 1];
            reported.extend(cycle.iter().map(|(s, _, _)| *s));
            errors.push((
                at,
                format!(
                    "struct `{}` contains itself, so no value of it can be built: {}",
                    name_of(&start),
                    names.join(" → ")
                ),
            ));
        }
        for (at, message) in errors {
            self.error(
                CheckErrorKind::StructCycle,
                at,
                message,
                None,
                Some(
                    "put the recursion in an enum variant, which another variant can end, as in \
                     `enum List { Cons(head: i64, tail: List), Nil }`"
                        .to_owned(),
                ),
            );
        }
    }
}

/// What a `match`'s arms have covered so far.
struct Arms {
    /// The enum matched: the value's type, or for a value of unknown type,
    /// the enum the first variant pattern names.
    scrut_enum: Option<DefId>,
    /// The variants matched before any `_`, each with its pattern.
    covered: Vec<(DefId, Span)>,
    /// The first `_` arm.
    wild: Option<Span>,
    /// True once an arm names a variant.
    variants_named: bool,
    /// True once a pattern failed to check, so coverage isn't reported too.
    failed: bool,
}

/// `` `a` ``, `` `a` and `b` ``, or `` `a`, `b` and 2 more ``.
fn name_list(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.len() {
        0 => String::new(),
        1 => quoted[0].clone(),
        2 | 3 => {
            let (last, rest) = quoted.split_last().unwrap_or((&quoted[0], &[]));
            format!("{} and {last}", rest.join(", "))
        }
        n => format!("{}, {} and {} more", quoted[0], quoted[1], n - 2),
    }
}

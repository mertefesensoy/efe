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

use efe_parser::{BinaryOp, EnumDecl, Expr, FieldPattern, File, Ident, ItemKind, Span};
use efe_resolve::{DefId, DefKind, Role, closest};

use crate::checker::{Checker, bool_scalar};
use crate::error::CheckErrorKind;
use crate::expr::Subst;
use crate::ty::Ty;

/// A variant's enum, its written name (`Shape.Circle`), and its fields.
pub(crate) type VariantOf<'a> = (DefId, String, Vec<(&'a str, Ty)>);

/// A struct's fields of struct type: each field's name, the struct it holds,
/// and the field's span.
type StructEdges<'a> = Vec<(&'a str, DefId, Span)>;

/// An enum's variants, in declared order.
pub(crate) struct EnumInfo<'a> {
    pub(crate) name: &'a str,
    /// Its type parameters (Stage G3a).
    pub(crate) type_params: Vec<DefId>,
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
        // Its type parameters were registered first, with its bounds.
        let type_params = self
            .enums
            .get(&def)
            .map(|e| e.type_params.clone())
            .unwrap_or_default();
        self.enums.insert(
            def,
            EnumInfo {
                name: decl.name.name,
                type_params,
                variants,
            },
        );
    }

    /// An enum value of `owner` whose type arguments nothing fixed yet: a
    /// hole per parameter (decision 171), named in an error if no typed
    /// position fills it.
    fn open_enum(&mut self, owner: DefId, full: &str, at: Span) -> Ty {
        let params = self.type_params_of(owner);
        let example = self.example_annotation(owner);
        let args = params
            .iter()
            .map(|p| {
                let param = self.res.def(*p).name;
                self.new_hole(at, format!("`{full}`'s `{param}`"), example.clone())
            })
            .collect();
        Ty::Enum { def: owner, args }
    }

    /// The variant named at `span` (the `Circle` of `Shape.Circle`), if the
    /// resolver found one there.
    pub(crate) fn variant_at(&self, span: Span) -> Option<DefId> {
        self.use_def(span)
            .filter(|&d| matches!(self.kind(d), DefKind::Variant { .. }))
    }

    /// The enum a variant belongs to, its written name (`Shape.Circle`), and
    /// its fields.
    pub(crate) fn variant_info(&self, vdef: DefId) -> Option<VariantOf<'a>> {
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
        self.open_enum(owner, &full, span)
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
        let params = self.type_params_of(owner);
        let built = Ty::Enum {
            def: owner,
            args: vec![Ty::Unknown; params.len()],
        };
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
        let mut s = Subst::at(span);
        // Each parameter a hole (decision 171): the fields fill it, and one
        // no field fixes (`Result.Ok(v: 1)`'s `E`) waits for the typed
        // position the value meets.
        let example = self.example_annotation(owner);
        self.open_type_vars(owner, &full, span, &example, &mut s);
        let templates: Vec<Ty> = fields
            .iter()
            .map(|(_, t)| self.instantiate(t, &s))
            .collect();
        self.bind_args(&full, &names, &templates, &slots, &mut s, "field");
        self.record_obligations(&s);
        let args = params
            .iter()
            .map(|p| s.types.get(p).cloned().unwrap_or(Ty::Unknown))
            .collect();
        Ty::Enum { def: owner, args }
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

    /// A variant pattern's fields, each named once and bound to its type
    /// (`w`, `w: width`, or `w: _` to bind nothing); without `..` every field
    /// is named (decision 148).
    pub(crate) fn bind_fields(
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
    pub(crate) fn bind_unknown(&mut self, fields: &[FieldPattern<'a>]) {
        for f in fields {
            if let Some(def) = self.def_of(f.bind) {
                self.locals.insert(def, Ty::Error);
            }
        }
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
            let hint = self.list_hint(r, l).or_else(|| self.list_hint(l, r));
            self.error(
                CheckErrorKind::WrongOperand,
                rhs.span,
                format!("`{sym}` compares two values of one type, not `{a}` and `{b}`"),
                None,
                hint,
            );
            return Ty::Error;
        }
        let record = if matches!(l, Ty::Enum { .. } | Ty::Struct { .. }) {
            l
        } else {
            r
        };
        let record = self.resolve_holes(record.clone());
        // A type argument not fixed yet may still be a tensor: checked once
        // types settle, as bounds are (Stage G3a).
        if self.has_open_hole(&record) {
            self.deferred_eq.push((record, sym, lhs.span));
            return bool_scalar();
        }
        if self.report_uncomparable(&record, sym, lhs.span) {
            return Ty::Error;
        }
        bool_scalar()
    }

    /// Reports `==` or `!=` (`sym`) on `record` if a field reached through
    /// it can't compare; true if it did.
    pub(crate) fn report_uncomparable(&mut self, record: &Ty, sym: &str, at: Span) -> bool {
        // A list compares when its elements do (decision 183): look through
        // its layers to what it holds.
        let mut inner = record.clone();
        loop {
            inner = match &inner {
                Ty::List { args } => args.first().cloned().unwrap_or(Ty::Unknown),
                // A map compares as its values do (Stage G3c).
                Ty::Map { args } => args.get(1).cloned().unwrap_or(Ty::Unknown),
                _ => break,
            };
        }
        let listed = !matches!(record, Ty::Enum { .. } | Ty::Struct { .. });
        let shown = self.show(record);
        let found = match &inner {
            Ty::Enum { .. } | Ty::Struct { .. } => self.uncomparable(&inner),
            Ty::Param(p) if !self.type_bounds.contains_key(p) => {
                Some((String::new(), "", Some(*p), "is a tensor"))
            }
            Ty::Tensor(t) if !t.shape.is_scalar() && listed => {
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("`{sym}` doesn't apply to `{shown}`: its elements are tensors"),
                    None,
                    Some("compare the elements one by one".to_owned()),
                );
                return true;
            }
            _ => None,
        };
        if let Some((owner, field, param, what)) = found {
            if let Some(p) = param {
                // A field of a type variable with no bound (Stage G3a).
                let name = self.res.def(p).name;
                self.error(
                    CheckErrorKind::Bound,
                    at,
                    format!(
                        "`{sym}` on `{shown}` needs `{name}` to compare, which its declaration doesn't say"
                    ),
                    None,
                    Some(format!("add `where {name}: eq` after the signature")),
                );
                return true;
            }
            let whose = if owner == shown {
                "its field".to_owned()
            } else {
                format!("the field of `{owner}`")
            };
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`{sym}` doesn't apply to `{shown}`: {whose} `{field}` {what}"),
                None,
                Some("compare the fields that hold one value each, one by one".to_owned()),
            );
            return true;
        }
        false
    }

    /// The first field, reached through enums, structs and lists, that `==`
    /// can't compare: its owner's name, the field's, the type variable it
    /// is if unbounded, and what it is ("is a tensor", "holds tensors" for a
    /// list of them). With a work list, as a chain of types may be long.
    fn uncomparable(&self, ty: &Ty) -> Option<(String, &'a str, Option<DefId>, &'static str)> {
        if !matches!(ty, Ty::Enum { .. } | Ty::Struct { .. }) {
            return None;
        }
        // Each enum or struct with its type arguments (Stage G3a): a field
        // of type `T` compares as the argument does.
        let mut work = vec![ty.clone()];
        let mut seen = vec![ty.clone()];
        while let Some(record) = work.pop() {
            let (def, args) = match &record {
                Ty::Enum { def, args } | Ty::Struct { def, args, .. } => (*def, args.clone()),
                _ => continue,
            };
            let params = self.type_params_of(def);
            let fields: Vec<(String, &'a str, Ty)> = if let Some(s) = self.structs.get(&def) {
                s.fields
                    .iter()
                    .map(|(n, t)| (s.name.to_owned(), *n, t.clone()))
                    .collect()
            } else if let Some(e) = self.enums.get(&def) {
                e.variants
                    .iter()
                    .flat_map(|v| {
                        v.fields
                            .iter()
                            .map(move |(n, t)| (format!("{}.{}", e.name, v.name), *n, t.clone()))
                    })
                    .collect()
            } else {
                continue;
            };
            for (owner, name, t) in fields {
                let mut t = self.subst(&t, &params, &args);
                // A list field compares as its elements do.
                let mut listed = false;
                loop {
                    t = match &t {
                        Ty::List { args } => args.first().cloned().unwrap_or(Ty::Unknown),
                        Ty::Map { args } => args.get(1).cloned().unwrap_or(Ty::Unknown),
                        _ => break,
                    };
                    listed = true;
                }
                let what = if listed {
                    "holds tensors"
                } else {
                    "is a tensor"
                };
                match &t {
                    Ty::Tensor(tt) if tt.shape.is_scalar() => {}
                    Ty::Str | Ty::Unknown | Ty::Error | Ty::Hole(_) => {}
                    Ty::Param(p) if self.type_bounds.contains_key(p) => {}
                    Ty::Param(p) => return Some((owner, name, Some(*p), what)),
                    Ty::Enum { .. } | Ty::Struct { .. } => {
                        if !seen.contains(&t) {
                            seen.push(t.clone());
                            work.push(t);
                        }
                    }
                    _ => return Some((owner, name, None, what)),
                }
            }
        }
        None
    }

    /// The structs a field of type `ty` holds directly, with no enum in
    /// between: the struct itself, and a type argument it stores in a field
    /// of the parameter's type (`Box[S]` holds `S` if `Box` has `v: T`).
    fn held_structs(&self, ty: &Ty) -> Vec<DefId> {
        let mut out = Vec::new();
        let mut work = vec![ty.clone()];
        let mut seen: Vec<Ty> = Vec::new();
        while let Some(t) = work.pop() {
            let Ty::Struct { def, args, .. } = &t else {
                continue;
            };
            if seen.contains(&t) {
                continue;
            }
            seen.push(t.clone());
            if !out.contains(def) {
                out.push(*def);
            }
            let params = self.type_params_of(*def);
            for f in self.field_types(*def) {
                let held = self.subst(&f, &params, args);
                if matches!(held, Ty::Struct { .. }) {
                    work.push(held);
                }
            }
        }
        out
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
                .flat_map(|(f, (_, t))| {
                    self.held_structs(t)
                        .into_iter()
                        .map(move |target| (f.name.name, target, f.name.span))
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

/// `` `a` ``, `` `a` and `b` ``, or `` `a`, `b` and 2 more ``.
pub(crate) fn name_list(names: &[&str]) -> String {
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

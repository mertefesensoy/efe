//! Generics (Stage G3a, decisions 161, 167, 171–174).
//!
//! - A type variable `T` of `[type T]` is `Ty::Param` inside the code that
//!   declares it: it may be stored, passed, returned and matched; `==` needs
//!   a bound (`eq`, or `key`, which implies it).
//! - Using a generic enum or struct substitutes its type arguments for its
//!   parameters (`subst`). A declaration's bounds are checked where it is
//!   used with arguments (`check_bounds_of`); a function taking `c:
//!   Counter[K]` gets `Counter`'s bound on `K` without writing it (implied
//!   bounds, decision 173).
//! - A type argument nothing fixes is a hole, which a typed position fills
//!   (`Checker::fits`, decision 171).

use std::collections::HashMap;

use efe_parser::{BoundKind, Span};
use efe_resolve::DefId;

use crate::checker::Checker;
use crate::error::CheckErrorKind;
use crate::ty::{Dt, Ty};

impl<'a> Checker<'a, '_> {
    /// `ty` with each type parameter in `params` replaced by the argument at
    /// its place; with no arguments (`Option` alone), by `unknown`.
    pub(crate) fn subst(&self, ty: &Ty, params: &[DefId], args: &[Ty]) -> Ty {
        match ty {
            Ty::Param(p) => match params.iter().position(|q| q == p) {
                Some(i) => args.get(i).cloned().unwrap_or(Ty::Unknown),
                None => ty.clone(),
            },
            Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => {
                ty.map_type_args(|a| self.subst(a, params, args))
            }
            other => other.clone(),
        }
    }

    /// An example annotation naming `owner` with its type parameters, for
    /// the hint of a hole nothing fixed: `Option[i64]`, `Pair[i64, i64]`,
    /// or `i64` for a generic function's result.
    pub(crate) fn example_annotation(&self, owner: DefId) -> String {
        let n = self.type_params_of(owner).len();
        if n == 0 {
            return "i64".to_owned();
        }
        let name = self.res.def(owner).name;
        format!("{name}[{}]", vec!["i64"; n].join(", "))
    }

    /// The type parameters a function, enum or struct declares, in order.
    pub(crate) fn type_params_of(&self, def: DefId) -> Vec<DefId> {
        if let Some(e) = self.enums.get(&def) {
            return e.type_params.clone();
        }
        if let Some(s) = self.structs.get(&def) {
            return s.type_params.clone();
        }
        self.type_vars.get(&def).cloned().unwrap_or_default()
    }

    /// The bound a declaration puts on its type parameter `p`, if any.
    fn declared_bound(&self, p: DefId) -> Option<BoundKind> {
        self.type_bounds.get(&p).copied()
    }

    /// Records the bounds of a `where` clause on the type variables it names.
    pub(crate) fn note_bounds(&mut self, bounds: &[efe_parser::Bound<'a>]) {
        for b in bounds {
            if !b.kind.on_types() {
                continue;
            }
            if let Some(def) = self.use_def(b.var.span) {
                self.add_bound(def, b.kind);
            }
        }
    }

    /// `p` gets bound `kind`; `key` is the stronger, so it wins.
    pub(crate) fn add_bound(&mut self, p: DefId, kind: BoundKind) {
        let keep = match (self.type_bounds.get(&p), kind) {
            (Some(BoundKind::Key), _) => BoundKind::Key,
            (_, k) => k,
        };
        self.type_bounds.insert(p, keep);
    }

    /// True if values of `ty` satisfy `bound`: `eq`, compared with `==`
    /// (decision 149's set); `key`, that and no float anywhere inside
    /// (decision 163). A type known only when the program runs passes.
    pub(crate) fn satisfies(&mut self, ty: &Ty, bound: BoundKind) -> bool {
        let mut work = vec![ty.clone()];
        // Whole types, not declarations: `Option[Option[f32]]` must reach
        // the inner `f32`. Finite, as recursion keeps its parameters
        // (`regular_recursion`).
        let mut seen: Vec<Ty> = Vec::new();
        while let Some(t) = work.pop() {
            match &t {
                Ty::Tensor(tt) => {
                    if !tt.shape.is_scalar() {
                        return false;
                    }
                    if bound == BoundKind::Key {
                        let dt = self.infer.resolve(tt.dtype);
                        let float = match dt {
                            Dt::Known(e) => crate::ty::is_float(e),
                            Dt::Weak(w) => w == crate::ty::WeakKind::Float,
                            Dt::Var(_) => self.infer.kind(dt) == Some(crate::infer::Kind::Float),
                            // A dtype variable may be a float unless bound to `int`.
                            Dt::Param(p) => !self.infer.param_within(p, crate::infer::Kind::Int),
                            Dt::Unknown => false,
                        };
                        if float {
                            return false;
                        }
                    }
                }
                Ty::Str | Ty::Unknown | Ty::Error | Ty::Hole(_) | Ty::Never => {}
                Ty::Param(p) => match (self.type_bounds.get(p), bound) {
                    (Some(BoundKind::Key), _) | (Some(BoundKind::Eq), BoundKind::Eq) => {}
                    _ => return false,
                },
                Ty::Enum { def, args } | Ty::Struct { def, args, .. } => {
                    if seen.contains(&t) {
                        continue;
                    }
                    seen.push(t.clone());
                    let params = self.type_params_of(*def);
                    for f in self.field_types(*def) {
                        work.push(self.subst(&f, &params, args));
                    }
                }
                // A list compares, and is a key, when its elements do
                // (decision 183).
                Ty::List { args } => work.extend(args.iter().cloned()),
                // A map compares when its values do (its keys always do),
                // and is never a key (decision 202).
                Ty::Map { args } => {
                    if bound == BoundKind::Key {
                        return false;
                    }
                    work.extend(args.get(1).cloned());
                }
                _ => return false,
            }
        }
        true
    }

    /// Every field type of an enum's variants, or of a struct, as declared.
    pub(crate) fn field_types(&self, def: DefId) -> Vec<Ty> {
        if let Some(e) = self.enums.get(&def) {
            return e
                .variants
                .iter()
                .flat_map(|v| v.fields.iter().map(|(_, t)| t.clone()))
                .collect();
        }
        self.structs
            .get(&def)
            .map(|s| s.fields.iter().map(|(_, t)| t.clone()).collect())
            .unwrap_or_default()
    }

    /// Checks the declared bounds of a generic enum or struct against the
    /// type arguments `ty` gives it (decision 173), at `at`.
    pub(crate) fn check_bounds_of(&mut self, ty: &Ty, at: Span) {
        // `map[K, V]`: `K` is a `key` (decision 163), implied for a type
        // variable of a signature being read, as a declaration's bound is.
        if let Ty::Map { args } = ty {
            let key = args.first().cloned().unwrap_or(Ty::Unknown);
            if let (true, Ty::Param(v)) = (self.implying, &key) {
                if !self.satisfies(&key, BoundKind::Key) {
                    self.add_bound(*v, BoundKind::Key);
                }
                return;
            }
            self.obligations.push(Obligation {
                ty: key,
                bound: BoundKind::Key,
                at,
                param: crate::lists::MAP_KEY,
                name: Some(("map", "K")),
            });
            return;
        }
        let (def, args) = match ty {
            Ty::Enum { def, args } | Ty::Struct { def, args, .. } => (*def, args.clone()),
            _ => return,
        };
        let params = self.type_params_of(def);
        for (p, a) in params.iter().zip(&args) {
            let Some(bound) = self.declared_bound(*p) else {
                continue;
            };
            // Implied bounds (decision 173): while a function's signature is
            // read, its own type variable at a bounded place takes the bound.
            if let (true, Ty::Param(v)) = (self.implying, a) {
                if !self.satisfies(a, bound) {
                    self.add_bound(*v, bound);
                }
                continue;
            }
            // Checked once every declaration's fields are known.
            self.obligations.push(Obligation {
                ty: a.clone(),
                bound,
                at,
                param: *p,
                name: None,
            });
        }
    }

    /// Checks each recorded bound now that every type has settled
    /// (decision 167): a hole a later typed position filled is checked as
    /// what filled it.
    #[inline(never)]
    pub(crate) fn check_obligations(&mut self) {
        let all = std::mem::take(&mut self.obligations);
        // A place's bound once, however often its annotation was read.
        let mut seen: Vec<(usize, usize, DefId)> = Vec::new();
        for ob in all {
            let key = (ob.at.start, ob.at.end, ob.param);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let a = self.zonk(&ob.ty, false);
            if self.satisfies(&a, ob.bound) {
                continue;
            }
            let p = &ob.param;
            let bound = ob.bound;
            let at = ob.at;
            let shown = self.show(&a);
            let (owner, param) = match ob.name {
                Some(names) => names,
                None => {
                    let owner_def = match self.kind(*p) {
                        efe_resolve::DefKind::TypeVar { owner } => owner,
                        _ => *p,
                    };
                    (self.res.def(owner_def).name, self.res.def(*p).name)
                }
            };
            // A type variable of the code at hand: its declaration can say.
            let hint = match &a {
                Ty::Param(v) => format!(
                    "add `where {}: {}` after the signature",
                    self.res.def(*v).name,
                    bound.as_str()
                ),
                _ => crate::expr::bound_hint(bound).to_owned(),
            };
            self.error(
                CheckErrorKind::Bound,
                at,
                format!(
                    "`{shown}` can't be `{owner}`'s `{param}`, which must be `{}`",
                    bound.as_str()
                ),
                None,
                Some(hint),
            );
        }
    }

    /// The standard library's enums declared for this file (`Option`,
    /// `Result`; decision 166): their parameters, variants and fields, the
    /// field types read from the library's own text by name.
    pub(crate) fn prelude_enum_signatures(&mut self) {
        use efe_parser::ItemKind;
        let lib = efe_resolve::library::library();
        for pe in &self.res.prelude_enums {
            let Some(decl) = lib
                .parsed
                .file
                .items
                .iter()
                .find_map(|item| match &item.kind {
                    ItemKind::Enum(d) if d.name.name == pe.name => Some(d),
                    _ => None,
                })
            else {
                continue;
            };
            let params: Vec<(&str, DefId)> = decl
                .type_params
                .iter()
                .map(|t| t.name)
                .zip(pe.type_params.iter().copied())
                .collect();
            let variants = decl
                .variants
                .iter()
                .zip(&pe.variants)
                .map(|(v, (vdef, _))| crate::enums::VariantInfo {
                    name: v.name.name,
                    def: *vdef,
                    fields: v
                        .fields
                        .iter()
                        .map(|f| (f.name.name, self.library_ty(&f.ty, &params)))
                        .collect(),
                })
                .collect();
            self.enums.insert(
                pe.def,
                crate::enums::EnumInfo {
                    // `std.Option` where the file has its own (decision 189).
                    name: self.res.def(pe.def).name,
                    type_params: pe.type_params.clone(),
                    variants,
                },
            );
        }
    }

    /// A type written in the standard library, read by name: a type
    /// parameter of the declaration, a built-in type, or a prelude enum.
    fn library_ty(&self, ty: &efe_parser::Type<'static>, params: &[(&str, DefId)]) -> Ty {
        use efe_parser::{TypeArg, TypeKind};
        let by_name = |name: &str| -> Ty {
            if let Some((_, d)) = params.iter().find(|(n, _)| *n == name) {
                return Ty::Param(*d);
            }
            if name == "str" {
                return Ty::Str;
            }
            if let Some(e) = efe_parser::ElemType::from_name(name) {
                return Ty::scalar(Dt::Known(e));
            }
            match self.res.prelude_enums.iter().find(|p| p.name == name) {
                Some(p) => Ty::Enum {
                    def: p.def,
                    args: vec![Ty::Unknown; p.type_params.len()],
                },
                None => Ty::Unknown,
            }
        };
        match &ty.kind {
            TypeKind::Named(name) => by_name(name),
            TypeKind::Applied { name, args } => {
                match self.res.prelude_enums.iter().find(|p| p.name == name.name) {
                    Some(p) => Ty::Enum {
                        def: p.def,
                        args: args
                            .iter()
                            .map(|a| match a {
                                TypeArg::Type(t) => self.library_ty(t, params),
                                TypeArg::Dim(d) => match &d.kind {
                                    efe_parser::DimKind::Named(n) => by_name(n),
                                    _ => Ty::Unknown,
                                },
                            })
                            .collect(),
                    },
                    None => Ty::Unknown,
                }
            }
            _ => Ty::Unknown,
        }
    }

    /// `a == b` on values of a type variable (decision 167): only `==` and
    /// `!=`, only on one variable, and only with `eq` or `key`.
    #[inline(never)]
    pub(crate) fn compare_params(
        &mut self,
        op: efe_parser::BinaryOp,
        l: &Ty,
        r: &Ty,
        lhs: &efe_parser::Expr<'a>,
        rhs: &efe_parser::Expr<'a>,
    ) -> Ty {
        use efe_parser::BinaryOp;
        let sym = op.as_str();
        let (param, at) = match (l, r) {
            (Ty::Param(p), _) => (*p, lhs.span),
            (_, Ty::Param(p)) => (*p, rhs.span),
            _ => return Ty::Error,
        };
        let name = self.res.def(param).name;
        if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`{sym}` doesn't apply to a value of type variable `{name}`"),
                None,
                Some("a type variable's values can only be compared with `==` and `!=`, with `where … : eq`".to_owned()),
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
        if !self.type_bounds.contains_key(&param) {
            self.error(
                CheckErrorKind::Bound,
                at,
                format!("`{sym}` needs `{name}` to compare, which its declaration doesn't say"),
                None,
                Some(format!("add `where {name}: eq` after the signature")),
            );
            return Ty::Error;
        }
        Ty::scalar(Dt::Known(efe_parser::ElemType::Bool))
    }

    /// Recursion keeps its parameters (Stage G3a): inside a generic enum or
    /// struct, a type on a cycle back to it may take only bare type
    /// variables or closed types as arguments, `List[T]` but not
    /// `Nest[Option[T]]`, so a type's fields reach finitely many types and
    /// every walk over them ends. A field that breaks this is reported and
    /// read as unknown from then on.
    #[inline(never)]
    pub(crate) fn regular_recursion(&mut self) {
        let decls: Vec<DefId> = {
            let mut d: Vec<DefId> = self
                .enums
                .keys()
                .chain(self.structs.keys())
                .copied()
                .collect();
            d.sort_by_key(|x| x.0);
            d
        };
        // Which declarations each one's fields name.
        let mut edges: HashMap<DefId, Vec<DefId>> = HashMap::new();
        for &d in &decls {
            let mut out = Vec::new();
            for f in self.field_types(d) {
                named_decls(&f, &mut out);
            }
            edges.insert(d, out);
        }
        // `target` reaches `d` back, given the edge `d` → `target`, exactly
        // when both are in one strongly connected component.
        let comp = components(&decls, &edges);
        let reaches = |from: DefId, to: DefId| comp.get(&from) == comp.get(&to);
        let mut bad: Vec<(DefId, usize, String)> = Vec::new();
        for &d in &decls {
            for (i, f) in self.field_types(d).iter().enumerate() {
                let mut refs = Vec::new();
                applied_refs(f, &mut refs);
                for (target, args) in refs {
                    if !(target == d || reaches(target, d)) {
                        continue;
                    }
                    let wraps = args
                        .iter()
                        .any(|a| !matches!(a, Ty::Param(_)) && mentions_param(a));
                    if wraps {
                        let shown = self.show(&Ty::Enum {
                            def: target,
                            args: args.clone(),
                        });
                        bad.push((d, i, shown));
                    }
                }
            }
        }
        for (d, i, shown) in bad {
            let name = self.res.def(d).name;
            let at = self.res.def(d).span.unwrap_or(Span::new(0, 0));
            let params: Vec<&str> = self
                .type_params_of(d)
                .iter()
                .map(|p| self.res.def(*p).name)
                .collect();
            self.error(
                CheckErrorKind::Bound,
                at,
                format!(
                    "`{name}` contains `{shown}`, which wraps a type variable on the way back to `{name}`, so it never ends"
                ),
                None,
                Some(format!(
                    "a recursive type passes its type variables as they are, as in `{name}[{}]`",
                    params.join(", ")
                )),
            );
            self.forget_field(d, i);
        }
    }

    /// Recursive calls keep their type variables (decision 176): a call
    /// that can reach its caller again, directly or through other functions,
    /// may give the callee's type variables only bare type variables or
    /// closed types, so `fn f[type T](x: T) { f(Option.Some(v: x)) }`, whose
    /// types never end, is an error, and a backend may specialize every
    /// generic function (decision 167).
    #[inline(never)]
    pub(crate) fn regular_calls(&mut self) {
        let calls = std::mem::take(&mut self.calls);
        if calls.iter().all(|c| c.types.is_empty()) {
            return;
        }
        let mut edges: HashMap<DefId, Vec<DefId>> = HashMap::new();
        let mut nodes: Vec<DefId> = Vec::new();
        for c in &calls {
            for n in [c.caller, c.callee] {
                if !nodes.contains(&n) {
                    nodes.push(n);
                }
            }
            let out = edges.entry(c.caller).or_default();
            if !out.contains(&c.callee) {
                out.push(c.callee);
            }
        }
        // A callee reaches its caller again exactly when both are in one
        // strongly connected component of the call graph.
        let comp = components(&nodes, &edges);
        let reaches = |from: DefId, to: DefId| comp.get(&from) == comp.get(&to);
        let mut reported: Vec<Span> = Vec::new();
        for c in &calls {
            if c.types.is_empty() || !reaches(c.callee, c.caller) {
                continue;
            }
            for (p, t) in &c.types {
                let t = self.zonk(t, false);
                if matches!(t, Ty::Param(_)) || !mentions_param(&t) || reported.contains(&c.at) {
                    continue;
                }
                reported.push(c.at);
                let shown = self.show(&t);
                let callee = self.res.def(c.callee).name;
                let caller = self.res.def(c.caller).name;
                let param = self.res.def(*p).name;
                let path = if c.callee == c.caller {
                    format!("`{caller}` calls itself")
                } else {
                    format!("this call can reach `{caller}` again")
                };
                self.error(
                    CheckErrorKind::Bound,
                    c.at,
                    format!(
                        "{path} with `{shown}` for `{callee}`'s `{param}`, which wraps a type variable, so the types it runs at never end"
                    ),
                    None,
                    Some("a recursive call passes type variables as they are, as in `T`, or a closed type such as `i64`".to_owned()),
                );
            }
        }
    }

    /// Field `i` of declaration `d` (counted across an enum's variants) read
    /// as unknown, after an error about it.
    fn forget_field(&mut self, d: DefId, i: usize) {
        if let Some(e) = self.enums.get_mut(&d) {
            let mut k = 0;
            for v in &mut e.variants {
                for (_, t) in &mut v.fields {
                    if k == i {
                        *t = Ty::Error;
                    }
                    k += 1;
                }
            }
        } else if let Some(s) = self.structs.get_mut(&d) {
            if let Some((_, t)) = s.fields.get_mut(i) {
                *t = Ty::Error;
            }
        }
    }
}

/// One call of a function, for decision 176's rule: `caller`'s body calls
/// `callee` at `at`, with `types` standing for the callee's type variables.
#[derive(Debug, Clone)]
pub(crate) struct CallSite {
    pub(crate) caller: DefId,
    pub(crate) callee: DefId,
    pub(crate) types: Vec<(DefId, Ty)>,
    pub(crate) at: Span,
}

/// A bound to check once types settle: `ty` fills type variable `param`,
/// whose bound is `bound`, at `at`.
#[derive(Debug, Clone)]
pub(crate) struct Obligation {
    pub(crate) ty: Ty,
    pub(crate) bound: BoundKind,
    pub(crate) at: Span,
    pub(crate) param: DefId,
    /// The function's and the variable's names, for a library variable,
    /// whose id means nothing in the file.
    pub(crate) name: Option<(&'static str, &'static str)>,
}

/// `ty` without the values the checker tracks for sizes: a type argument is
/// a type (`Option.Some(v: 3)` holds an `i64`, not the size 3).
pub(crate) fn without_values(ty: &Ty) -> Ty {
    match ty {
        Ty::Tensor(t) if t.value.is_some() => {
            let mut t = (**t).clone();
            t.value = None;
            Ty::from_tensor(t)
        }
        Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => {
            ty.map_type_args(without_values)
        }
        other => other.clone(),
    }
}

/// Every enum and struct `ty` names, at any depth.
fn named_decls(ty: &Ty, out: &mut Vec<DefId>) {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        if let Ty::Enum { def, args } | Ty::Struct { def, args, .. } = t {
            if !out.contains(def) {
                out.push(*def);
            }
            work.extend(args);
        } else if let Ty::List { args } | Ty::Map { args } = t {
            work.extend(args);
        }
    }
}

/// Every enum or struct `ty` names, with the arguments it gives each.
fn applied_refs(ty: &Ty, out: &mut Vec<(DefId, Vec<Ty>)>) {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        if let Ty::Enum { def, args } | Ty::Struct { def, args, .. } = t {
            out.push((*def, args.clone()));
            work.extend(args);
        } else if let Ty::List { args } | Ty::Map { args } = t {
            work.extend(args);
        }
    }
}

/// True if `ty` mentions a type variable.
pub(crate) fn mentions_param(ty: &Ty) -> bool {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        match t {
            Ty::Param(_) => return true,
            Ty::Enum { args, .. }
            | Ty::Struct { args, .. }
            | Ty::List { args }
            | Ty::Map { args } => work.extend(args),
            _ => {}
        }
    }
    false
}

/// The strongly connected component of each of `nodes` in the graph
/// `edges` (Kosaraju's two passes, with explicit stacks): two nodes share a
/// number exactly when each reaches the other, and an edge to another component
/// leads to a higher number. Linear in nodes and edges.
pub(crate) fn components<N: Copy + Eq + std::hash::Hash>(
    nodes: &[N],
    edges: &HashMap<N, Vec<N>>,
) -> HashMap<N, usize> {
    // Pass one: the order in which depth-first searches finish.
    let mut done: std::collections::HashSet<N> = std::collections::HashSet::new();
    let mut order: Vec<N> = Vec::with_capacity(nodes.len());
    for &start in nodes {
        if !done.insert(start) {
            continue;
        }
        let mut stack: Vec<(N, usize)> = vec![(start, 0)];
        while let Some((n, i)) = stack.pop() {
            match edges.get(&n).and_then(|e| e.get(i)) {
                Some(&next) => {
                    stack.push((n, i + 1));
                    if done.insert(next) {
                        stack.push((next, 0));
                    }
                }
                None => order.push(n),
            }
        }
    }
    // Pass two: on the reversed graph, latest finished first.
    let mut reverse: HashMap<N, Vec<N>> = HashMap::new();
    for (&from, outs) in edges {
        for &to in outs {
            reverse.entry(to).or_default().push(from);
        }
    }
    let mut comp: HashMap<N, usize> = HashMap::new();
    let mut next_id = 0;
    for &start in order.iter().rev() {
        if comp.contains_key(&start) {
            continue;
        }
        comp.insert(start, next_id);
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            for &m in reverse.get(&n).into_iter().flatten() {
                if let std::collections::hash_map::Entry::Vacant(e) = comp.entry(m) {
                    e.insert(next_id);
                    stack.push(m);
                }
            }
        }
        next_id += 1;
    }
    comp
}

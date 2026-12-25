//! The checker: its state, the items' signatures, constants, statements and
//! written types. Expressions are in `expr.rs`, operators in `ops.rs`.
//!
//! # Passes
//!
//! 1. **Signatures.** Every function, method, struct and layer gets its types
//!    from what is written: parameter and return types, fields, members. A
//!    signature variable that no parameter determines is reported here, once.
//! 2. **Constants**, in dependency order (Kahn's algorithm over the names each
//!    value uses), so `let H = 4 * D;` before `let D = 512;` works. A cycle is
//!    reported at each constant on it.
//! 3. **Bodies**, in source order. Locals are keyed by their declaration, so
//!    scopes need no bookkeeping: the resolver already decided what each name
//!    means.
//! 4. **Defaults.** Open literal types take their defaults, and the type table
//!    is sorted.

use std::collections::{HashMap, HashSet};

use efe_parser::{
    Block, BoundKind, Dim as AstDim, DimKind, DimOp, Elem, ElemType, Expr, ExprKind, File, FnDecl,
    Ident, ItemKind, LayerDecl, Lit, MemberKind, Span, Stmt, StmtKind, Type, TypeKind, UnaryOp,
};
use efe_resolve::{DefId, DefKind, LineIndex, ResolveOutput, Role, SourceLines, Sources};

use crate::dim::{Atom, Dim, DimError, Poly};
use crate::error::{CheckError, CheckErrorKind};
use crate::infer::{Infer, Kind};
use crate::ty::{
    Dt, Names, Rest, Shape, TensorTy, Ty, bool_ty, dim_text, i64_ty, is_float, is_int, write_ty,
};

/// What a run of the checker gives back.
pub(crate) struct Checked {
    pub(crate) types: Vec<(Span, Ty)>,
    pub(crate) errors: Vec<CheckError>,
    pub(crate) untyped: Vec<DefId>,
    pub(crate) constant_order: Vec<DefId>,
    pub(crate) adaptive: Vec<DefId>,
    pub(crate) weak: Vec<Span>,
    pub(crate) patterns: Vec<(Span, crate::patterns::PatternValue)>,
    pub(crate) type_bounds: Vec<(DefId, efe_parser::BoundKind)>,
}

/// A function's or method's types, as written.
pub(crate) struct FnSig<'a> {
    pub(crate) name: &'a str,
    /// The parameters after `self`, each with its type (unknown if untyped).
    pub(crate) params: Vec<(&'a str, Ty)>,
    /// The return type; unit without `->`.
    pub(crate) ret: Ty,
    /// The layer, for a method.
    pub(crate) layer: Option<DefId>,
}

/// A struct's dimensions and fields.
pub(crate) struct StructInfo<'a> {
    pub(crate) name: &'a str,
    pub(crate) dims: Vec<DefId>,
    /// Its type parameters (Stage G3a).
    pub(crate) type_params: Vec<DefId>,
    pub(crate) fields: Vec<(&'a str, Ty)>,
}

/// One member of a layer.
pub(crate) enum Member {
    /// A `param` or `buffer`.
    Value {
        /// Its type.
        ty: Ty,
        /// True if it has an initializer, so building the layer may leave it
        /// out.
        init: bool,
        /// The layer's sizes its initializer reads as values (`K` in
        /// `normal(K, K)`): building the layer without this member needs them.
        reads: Vec<DefId>,
        /// Its name, for errors at the declaration.
        span: Span,
    },
    /// A method, by its declaration.
    Method(DefId),
}

/// A layer's members.
pub(crate) struct LayerInfo<'a> {
    pub(crate) name: &'a str,
    pub(crate) members: Vec<(&'a str, Member)>,
}

/// A constant's type. An unannotated integer or float constant stays
/// untyped, like a literal: each use gets a fresh variable of its kind.
pub(crate) struct ConstInfo {
    pub(crate) ty: Ty,
    pub(crate) untyped: Option<Kind>,
}

/// The checker's state.
pub(crate) struct Checker<'a, 'r> {
    pub(crate) src: &'a str,
    pub(crate) res: &'r ResolveOutput<'a>,
    lines: LineIndex<'a>,
    source_lines: Option<SourceLines<'a>>,
    pub(crate) infer: Infer,
    pub(crate) errors: Vec<CheckError>,
    /// Every expression's type, by span.
    pub(crate) types: Vec<(Span, Ty)>,
    /// Declaration name start → declaration.
    def_at: HashMap<usize, DefId>,
    /// Types of locals, parameters and loop variables.
    pub(crate) locals: HashMap<DefId, Ty>,
    /// The locals that adapt to each use, like an untyped constant
    /// (decision 128), with their kind: an immutable `let` without an
    /// annotation whose value is a constant expression of a number kind
    /// no context fixed (`let mask = 0x3F;`).
    pub(crate) adaptive: HashMap<DefId, Kind>,
    /// The integer constants, top-level and adaptive locals, whose value a
    /// `/` computed, in their own expression or through a constant they
    /// name: never used as a float (decision 133's fix).
    pub(crate) int_div: HashSet<DefId>,
    /// Each use of one of them, with its type, checked once types settle.
    pub(crate) div_uses: Vec<(Span, Dt, DefId)>,
    /// The value an untyped constant or adaptive local will have, where it
    /// is certain while compiling, and whether bit operators computed it
    /// (decision 137).
    pub(crate) const_vals: HashMap<DefId, (crate::consts::ConstVal, bool)>,
    /// Each use of one of them, with its type, checked once types settle.
    pub(crate) value_uses: Vec<(Span, Dt, DefId)>,
    pub(crate) fns: HashMap<DefId, FnSig<'a>>,
    pub(crate) structs: HashMap<DefId, StructInfo<'a>>,
    /// Every enum's variants (Stage G2).
    pub(crate) enums: HashMap<DefId, crate::enums::EnumInfo<'a>>,
    /// The value of each constant and immutable local known while compiling
    /// (decision 154), which a pattern may name.
    pub(crate) known: HashMap<DefId, crate::patterns::Known>,
    /// The holes (decision 171): what fills each, if anything has, and
    /// where it was opened, what it is, and the annotation its hint shows.
    pub(crate) holes: Vec<Option<Ty>>,
    pub(crate) hole_origins: Vec<(Span, String, String)>,
    /// A hole reported with another (`[:]`'s value type with its key type,
    /// Stage G3c): skipped while that one is open too, so one `[:]` gives
    /// one error.
    pub(crate) hole_with: HashMap<u32, u32>,
    /// The operations that met an open hole, and the `let`s that opened one
    /// (decision 347).
    pub(crate) unsettled: Vec<crate::settled::Use>,
    pub(crate) opened: Vec<crate::settled::Opened>,
    /// The patterns that can't match a number whose type isn't fixed, with the error.
    pub(crate) misfits: Vec<(Span, String)>,
    /// Where, once what was just checked always leaves the function, as `return` does,
    /// or an `if` whose branches both do. Lowering drops what follows it. Taken by
    /// each block, branch and loop. The type can't say it: a `match` in statement
    /// position is `()` even if every arm returns.
    pub(crate) left: Option<usize>,
    /// The code that never runs, since a statement before it leaves the block.
    pub(crate) dead: Vec<Span>,
    /// The bound of each type variable, its own `where` or implied by a
    /// declaration it is an argument of (decision 173).
    pub(crate) type_bounds: HashMap<DefId, BoundKind>,
    /// True while a function's signature is read: a type variable used as
    /// a bounded place takes the bound (implied bounds, decision 173).
    pub(crate) implying: bool,
    /// The type variables each function, enum and struct declares, in
    /// order (Stage G3a).
    pub(crate) type_vars: HashMap<DefId, Vec<DefId>>,
    /// Bounds to check once every type has settled (decision 167): a type
    /// argument, where it was given, and the parameter it fills.
    pub(crate) obligations: Vec<crate::generics::Obligation>,
    /// The function whose body is being checked.
    pub(crate) current_fn: Option<DefId>,
    /// Every call of a function: caller, callee, the holes standing for the
    /// callee's type variables, and where (decision 176).
    pub(crate) calls: Vec<crate::generics::CallSite>,
    /// What each method call may run, by the span of the method's name.
    pub(crate) method_calls: Vec<(Span, crate::const_order::Called<'a>)>,
    /// The layer that each operator on layers makes, by the operator's span.
    pub(crate) layers_made: Vec<(Span, DefId)>,
    /// `==` and `!=` on a record whose type arguments weren't all fixed
    /// yet: the record, the operator and its left side, checked once types
    /// settle.
    pub(crate) deferred_eq: Vec<(Ty, &'static str, Span)>,
    /// The list type a typed position expects of each `[…]` literal, by
    /// span (decision 160).
    pub(crate) list_ctx: HashMap<(usize, usize), Ty>,
    /// The types of the branches of each `if` and `match` used as a value, by
    /// its span (decision 269).
    pub(crate) joined: HashMap<(usize, usize), Vec<Ty>>,
    /// The calls of `zeros`, `ones`, `normal` and `uniform`. Only their own
    /// type says what they make, so one that nothing typed is a weak number,
    /// as a literal is, whatever stands beside it.
    pub(crate) made: HashSet<(usize, usize)>,
    /// The element-type variables of each call of a function with a body. A
    /// call settles them when it runs, so one that nothing typed takes its
    /// default here too.
    pub(crate) settled: Vec<Dt>,
    /// Each literal, range or constant pattern alternative's folded value.
    pub(crate) pattern_values: Vec<(Span, crate::patterns::PatternValue)>,
    pub(crate) layers: HashMap<DefId, LayerInfo<'a>>,
    pub(crate) consts: HashMap<DefId, ConstInfo>,
    /// The integer value of each constant that has one.
    pub(crate) const_values: HashMap<DefId, i64>,
    /// The text of each constant whose value is a string literal (or
    /// another such constant): what compile-time slice checks read.
    pub(crate) const_texts: HashMap<DefId, String>,
    /// Every shift whose count is known while checking: the left side's
    /// span, the count's span and value. Checked against the left side's
    /// width once inference is done (`shift_counts`).
    pub(crate) shifts: Vec<(Span, Span, i64)>,
    /// True while an untyped constant's value is typed: its integers are
    /// `i64`s when the program runs, so a `<<` of untyped numbers folds as
    /// one.
    pub(crate) untyped_init: bool,
    /// The current function's return type, while a body is checked.
    pub(crate) ret: Option<Ty>,
    /// Numbers for fresh sizes and rests, one per callee variable per call.
    pub(crate) fresh: u32,
    /// Each function's, layer's and struct's dimension, rank and dtype
    /// variables, built once.
    pub(crate) var_owners: HashMap<DefId, Vec<DefId>>,
    /// The `where` bound of each bounded dtype variable.
    pub(crate) bounds: HashMap<DefId, BoundKind>,
    /// The expression about to be typed in statement position, whose value
    /// is dropped: a statement, the last expression of a loop body or of a
    /// function without `->`, and what an `if` or a block there contains in
    /// the same position. An `if` without `else` is an error everywhere
    /// else, since its value would be used. Taken by the `if` or block it
    /// names; compared by span, so a stale one never matches.
    pub(crate) discard_at: Option<Span>,
    /// The sizes the body being checked may read as numbers: those some
    /// parameter (or, in a method, some member of the layer) carries where
    /// the program can read them. `None` where every size can be read (an
    /// initializer gets its layer's sizes passed in).
    pub(crate) readable: Option<Vec<DefId>>,
    /// Struct and layer sizes already reported for appearing only inside
    /// arithmetic: nothing reports them again.
    pub(crate) hidden: Vec<DefId>,
}

impl<'a, 'r> Checker<'a, 'r> {
    pub(crate) fn new(src: &'a str, res: &'r ResolveOutput<'a>) -> Self {
        let mut def_at = HashMap::new();
        let mut var_owners: HashMap<DefId, Vec<DefId>> = HashMap::new();
        let mut type_vars: HashMap<DefId, Vec<DefId>> = HashMap::new();
        for (i, def) in res.defs.iter().enumerate() {
            let id = DefId(u32::try_from(i).unwrap_or(u32::MAX));
            if let Some(span) = def.span {
                def_at.insert(span.start, id);
            }
            if let DefKind::TypeVar { owner } = def.kind {
                type_vars.entry(owner).or_default().push(id);
            }
            if let DefKind::DimVar { owner }
            | DefKind::RankVar { owner }
            | DefKind::DtypeVar { owner } = def.kind
            {
                var_owners.entry(owner).or_default().push(id);
            }
        }
        Self {
            src,
            res,
            lines: LineIndex::new(src),
            source_lines: None,
            infer: Infer::default(),
            errors: Vec::new(),
            types: Vec::new(),
            def_at,
            locals: HashMap::new(),
            adaptive: HashMap::new(),
            int_div: HashSet::new(),
            div_uses: Vec::new(),
            const_vals: HashMap::new(),
            value_uses: Vec::new(),
            fns: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            known: HashMap::new(),
            holes: Vec::new(),
            hole_origins: Vec::new(),
            hole_with: HashMap::new(),
            unsettled: Vec::new(),
            opened: Vec::new(),
            misfits: Vec::new(),
            left: None,
            dead: Vec::new(),
            type_bounds: HashMap::new(),
            implying: false,
            type_vars,
            obligations: Vec::new(),
            current_fn: None,
            calls: Vec::new(),
            deferred_eq: Vec::new(),
            list_ctx: HashMap::new(),
            joined: HashMap::new(),
            made: HashSet::new(),
            settled: Vec::new(),
            method_calls: Vec::new(),
            layers_made: Vec::new(),
            pattern_values: Vec::new(),
            layers: HashMap::new(),
            consts: HashMap::new(),
            const_values: HashMap::new(),
            const_texts: HashMap::new(),
            shifts: Vec::new(),
            untyped_init: false,
            ret: None,
            fresh: 0,
            var_owners,
            bounds: HashMap::new(),
            discard_at: None,
            readable: None,
            hidden: Vec::new(),
        }
    }

    /// Checks the file; returns every expression's type, every error, the
    /// untyped constants, and the weak values (see [`crate::CheckOutput`]).
    pub(crate) fn run(mut self, file: &File<'a>) -> Checked {
        self.signatures(file);
        self.check_file_effects();
        // Before any walk over a generic type's fields, so none runs forever.
        self.regular_recursion();
        self.struct_cycles(file);
        self.hidden_sizes();
        self.constants(file);
        for item in &file.items {
            match &item.kind {
                ItemKind::Fn(decl) => {
                    if let Some(def) = self.def_of(decl.name) {
                        self.check_fn(decl, def, None);
                        // Calls outside a body belong to no function.
                        self.current_fn = None;
                    }
                }
                ItemKind::Layer(layer) => {
                    let Some(layer_def) = self.def_of(layer.name) else {
                        continue;
                    };
                    self.initializers(layer, layer_def);
                    for member in &layer.members {
                        if let MemberKind::Fn(decl) = &member.kind {
                            if let Some(def) = self.def_of(decl.name) {
                                self.check_fn(decl, def, Some(layer_def));
                                self.current_fn = None;
                            }
                        }
                    }
                }
                ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Const(_) | ItemKind::Error => {}
            }
        }

        let constant_order = self.order_constants(file);
        self.division_uses();
        // What is still open now, no context determined: a weak value. Found
        // before any default is given, since defaulting one value settles
        // every value that shares its variable.
        self.report_unsettled();
        self.report_open_holes();
        for (record, sym, at) in std::mem::take(&mut self.deferred_eq) {
            let record = self.zonk(&record, false);
            self.report_uncomparable(&record, sym, at);
        }
        self.check_obligations();
        self.regular_calls();
        let mut types = std::mem::take(&mut self.types);
        // An element type that became a type argument (`Option.Some(v: 1)`)
        // takes its default with the argument, so the value and its type
        // agree: not weak (Stage G3a).
        // So does one that types a call's element-type variable: the callee
        // binds its default when it runs.
        let mut in_args: HashSet<Dt> = HashSet::new();
        for dt in std::mem::take(&mut self.settled) {
            let dt = self.infer.resolve(dt);
            // Not where an argument of unknown type may bind it: that one's
            // type settles the untyped literals beside it (decision 268).
            if matches!(dt, Dt::Var(_)) && !self.infer.is_loose(dt) {
                in_args.insert(dt);
            }
        }
        for (_, ty) in &types {
            let mut work: Vec<Ty> = match self.resolve_holes(ty.clone()) {
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => args,
                _ => continue,
            };
            while let Some(t) = work.pop() {
                match self.resolve_holes(t) {
                    Ty::Tensor(tt) => {
                        let dt = self.infer.resolve(tt.dtype);
                        if matches!(dt, Dt::Var(_)) {
                            in_args.insert(dt);
                        }
                    }
                    Ty::Enum { args, .. }
                    | Ty::Struct { args, .. }
                    | Ty::List { args }
                    | Ty::Map { args } => work.extend(args),
                    _ => {}
                }
            }
        }
        let mut weak: Vec<Span> = Vec::new();
        for (span, ty) in &mut types {
            if let Ty::Tensor(t) = ty {
                let dt = self.infer.resolve(t.dtype);
                if !matches!(dt, Dt::Var(_)) || in_args.contains(&dt) {
                    continue;
                }
                // What a tensor literal with an item of unknown type holds,
                // and whatever is computed from it, isn't known to be a weak
                // number; the untyped literals in it are.
                let made = self.made.contains(&(span.start, span.end));
                if self.infer.is_loose(dt) && !made && !self.is_number(*span) {
                    t.dtype = Dt::Unknown;
                } else {
                    weak.push(*span);
                }
            }
        }
        weak.sort_by_key(|s| (s.start, s.end));
        weak.dedup();
        // Defaults for whatever is still open, then a sorted, unique table.
        for (_, ty) in &mut types {
            *ty = self.zonk(ty, true);
        }
        types.sort_by_key(|(span, _)| (span.start, span.end));
        types.dedup_by_key(|(span, _)| (span.start, span.end));
        // Literals once their types are settled.
        self.literal_ranges(file, &types, &weak);
        self.shift_counts(&types, &weak);
        self.errors.sort_by_key(|e| e.span.start);
        let mut untyped: Vec<DefId> = self
            .consts
            .iter()
            .filter(|(_, info)| info.untyped.is_some())
            .map(|(def, _)| *def)
            .collect();
        untyped.sort_unstable();
        let mut adaptive: Vec<DefId> = self.adaptive.keys().copied().collect();
        adaptive.sort_unstable();
        let mut patterns = self.pattern_values;
        patterns.sort_by_key(|(s, _)| (s.start, s.end));
        patterns.dedup_by_key(|(s, _)| (s.start, s.end));
        let mut type_bounds: Vec<_> = self
            .type_bounds
            .iter()
            .chain(&self.bounds)
            .map(|(d, b)| (*d, *b))
            .collect();
        type_bounds.sort_unstable_by_key(|(d, _)| *d);
        Checked {
            types,
            errors: self.errors,
            untyped,
            constant_order,
            adaptive,
            weak,
            patterns,
            type_bounds,
        }
    }

    // ----- Where sizes can be read -----

    /// True if a value of type `ty` carries size `d` where the program can
    /// read it: as a whole dimension of a tensor, or as a whole dimension of
    /// a struct whose own dimension there is readable from its fields. The
    /// IR reads sizes from exactly these places.
    pub(crate) fn readable_in(&self, ty: &Ty, d: DefId) -> bool {
        let mut seen = Vec::new();
        self.readable_in_inner(ty, d, &mut seen)
    }

    fn readable_in_inner(&self, ty: &Ty, d: DefId, seen: &mut Vec<(DefId, usize)>) -> bool {
        match ty {
            Ty::Tensor(t) => t
                .shape
                .prefix
                .iter()
                .chain(&t.shape.suffix)
                .any(|x| is_bare(x, d)),
            Ty::Struct { def, dims, .. } => dims
                .iter()
                .enumerate()
                .any(|(k, x)| is_bare(x, d) && self.struct_dim_readable(*def, k, seen)),
            _ => false,
        }
    }

    /// True if dimension `k` of struct `def` can be read from a value's
    /// fields. A dimension already reported as hidden counts as readable, so
    /// one mistake gives one error.
    fn struct_dim_readable(&self, def: DefId, k: usize, seen: &mut Vec<(DefId, usize)>) -> bool {
        if seen.contains(&(def, k)) {
            return false;
        }
        seen.push((def, k));
        let Some(info) = self.structs.get(&def) else {
            return false;
        };
        let Some(&var) = info.dims.get(k) else {
            return false;
        };
        if self.hidden.contains(&var) {
            return true;
        }
        info.fields
            .iter()
            .any(|(_, fty)| self.readable_in_inner(fty, var, seen))
    }

    /// The sizes the body of function `def` may read as numbers: each of its
    /// sizes some parameter carries readably; in a method, each of the
    /// layer's sizes some member carries readably. A size no parameter binds
    /// at all is `CannotInfer`'s, reported at the signature, so it counts as
    /// readable here; so does one already reported as hidden.
    fn readable_sizes(&self, def: DefId, layer: Option<DefId>) -> Vec<DefId> {
        let mut out = Vec::new();
        let Some(sig) = self.fns.get(&def) else {
            return out;
        };
        let mut atoms: Vec<Atom> = Vec::new();
        let (mut rests, mut dtypes) = (Vec::new(), Vec::new());
        for (_, ty) in &sig.params {
            collect_bindable(ty, &mut atoms, &mut rests, &mut dtypes);
        }
        for &var in self.var_owners.get(&def).into_iter().flatten() {
            if !matches!(self.kind(var), DefKind::DimVar { .. }) {
                continue;
            }
            let unbound = !atoms.contains(&Atom::Name(var));
            if unbound || sig.params.iter().any(|(_, ty)| self.readable_in(ty, var)) {
                out.push(var);
            }
        }
        if let Some(info) = layer.and_then(|l| self.layers.get(&l)) {
            for &var in self
                .var_owners
                .get(&layer.unwrap_or(def))
                .into_iter()
                .flatten()
            {
                let members = info.members.iter().filter_map(|(_, m)| match m {
                    Member::Value { ty, .. } => Some(ty),
                    Member::Method(_) => None,
                });
                let readable = members.into_iter().any(|ty| self.readable_in(ty, var));
                if readable || self.hidden.contains(&var) {
                    out.push(var);
                }
            }
        }
        out
    }

    /// Reports each struct or layer size that appears only inside arithmetic
    /// (`2 * N`) and never as a whole dimension: no value can tell what it
    /// is. Reported once, at its declaration. A size that appears nowhere
    /// (`struct S[_N]`) is not this rule's.
    #[inline(never)]
    fn hidden_sizes(&mut self) {
        let mut owners: Vec<(DefId, &'a str, Vec<Ty>)> = Vec::new();
        for (def, info) in &self.structs {
            owners.push((
                *def,
                info.name,
                info.fields.iter().map(|(_, t)| t.clone()).collect(),
            ));
        }
        for (def, info) in &self.layers {
            let tys = info
                .members
                .iter()
                .filter_map(|(_, m)| match m {
                    Member::Value { ty, .. } => Some(ty.clone()),
                    Member::Method(_) => None,
                })
                .collect();
            owners.push((*def, info.name, tys));
        }
        owners.sort_by_key(|o| o.0);
        let mut found: Vec<(DefId, &'a str, String)> = Vec::new();
        for (owner, name, tys) in &owners {
            for &var in self.var_owners.get(owner).into_iter().flatten() {
                if !matches!(self.kind(var), DefKind::DimVar { .. }) {
                    continue;
                }
                let bare = tys
                    .iter()
                    .any(|t| ty_dims(t).iter().any(|d| is_bare(d, var)));
                let inside = tys.iter().flat_map(ty_dims).find(|d| {
                    d.poly()
                        .is_some_and(|p| p.atoms().any(|a| a == Atom::Name(var)))
                });
                if let (false, Some(d)) = (bare, inside) {
                    let names = self.namer();
                    found.push((var, name, dim_text(&d, &names)));
                }
            }
        }
        for (var, owner, text) in found {
            self.hidden.push(var);
            let d = self.res.def(var);
            let Some(span) = d.span else { continue };
            let size = d.name;
            self.error(
                CheckErrorKind::CannotInfer,
                span,
                format!(
                    "the size `{size}` only appears inside arithmetic (`{text}`), so no `{owner}` can tell what it is"
                ),
                None,
                Some(format!(
                    "use it on its own as a dimension too, as in `tensor[f32; {size}]`, or make the whole size `{text}` a size of its own"
                )),
            );
        }
    }

    // ----- Shift counts -----

    /// Reports every shift count known while checking that is out of range
    /// for its left side's type (decision 107): negative, or at least the
    /// type's width. A weak left side is an `i64` when the program runs.
    /// Messages come from `crate::bits`, which the interpreter shares.
    #[inline(never)]
    fn shift_counts(&mut self, types: &[(Span, Ty)], weak: &[Span]) {
        let shifts = std::mem::take(&mut self.shifts);
        for (lhs, at, count) in shifts {
            let key = (lhs.start, lhs.end);
            let is_weak = weak
                .binary_search_by_key(&key, |s| (s.start, s.end))
                .is_ok();
            let ty = types
                .binary_search_by_key(&key, |(s, _)| (s.start, s.end))
                .ok()
                .map(|i| &types[i].1);
            let d = match ty {
                _ if is_weak => Some(efe_parser::Dtype::I64),
                Some(Ty::Tensor(t)) => match t.dtype {
                    Dt::Known(ElemType::Num(d)) => Some(d),
                    _ => None,
                },
                _ => None,
            };
            let message = match d.and_then(|d| crate::bits::width(d).map(|w| (d, w))) {
                Some((d, w)) => crate::bits::shift_error(i128::from(count), d.as_str(), w),
                // The type isn't known here: only a negative count is wrong
                // whatever it turns out to be.
                None if count < 0 => crate::bits::shift_error(i128::from(count), "", 64),
                None => None,
            };
            if let Some(message) = message {
                self.error(CheckErrorKind::WrongOperand, at, message, None, None);
            }
        }
    }

    // ----- Integer literals -----

    /// Reports every literal that doesn't fit the type it has once inference
    /// is done (decisions 77 and 79).
    /// - An integer type must hold an integer literal: `300` as an `i8`, `-1`
    ///   as a `u8`, `8` as an `i4`. A literal beyond `i128` fits nothing,
    ///   whatever its type.
    /// - A float type must not overflow: a literal, integer or float, whose
    ///   value rounds past the type's largest finite value (`70000` as an
    ///   `f16`, `500.0` as an `f8e4m3`). Losing precision is fine.
    ///
    /// A `-` right before a literal is part of it, so `-8_i4` fits. A weak
    /// literal (no context determined its type, as beside an untyped value)
    /// or one of a dtype variable is checked when the program runs.
    #[inline(never)]
    fn literal_ranges(&mut self, file: &File<'a>, types: &[(Span, Ty)], weak: &[Span]) {
        let mut lits: Vec<IntLit<'a>> = Vec::new();
        for item in &file.items {
            match &item.kind {
                ItemKind::Const(c) => int_literals(&c.value, &mut lits),
                ItemKind::Fn(f) => {
                    if let Some(body) = &f.body {
                        block_literals(body, &mut lits);
                    }
                }
                ItemKind::Layer(layer) => {
                    for m in &layer.members {
                        match &m.kind {
                            MemberKind::Param { init: Some(e), .. }
                            | MemberKind::Buffer { init: Some(e), .. } => {
                                int_literals(e, &mut lits)
                            }
                            MemberKind::Fn(f) => {
                                if let Some(body) = &f.body {
                                    block_literals(body, &mut lits);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Error => {}
            }
        }
        for lit in lits {
            let ty = types
                .binary_search_by_key(&(lit.lit.start, lit.lit.end), |(s, _)| (s.start, s.end))
                .ok()
                .map(|i| &types[i].1);
            let is_weak = weak
                .binary_search_by_key(&(lit.lit.start, lit.lit.end), |s| (s.start, s.end))
                .is_ok();
            let known = match ty {
                Some(_) if is_weak => None,
                Some(Ty::Tensor(t)) => match t.dtype {
                    Dt::Known(ElemType::Num(d)) => Some(d),
                    _ => None,
                },
                _ => None,
            };
            if lit.float {
                match known.filter(|d| is_float(ElemType::Num(*d))) {
                    Some(d) => self.float_range(&lit, d),
                    // A weak or generic float literal takes its type when
                    // the program runs, but one past `f64`'s finite range
                    // fits none, so valid IR never holds it (decision 245).
                    None => self.float_range_any(&lit),
                }
                continue;
            }
            let value = efe_lexer::int_value(lit.digits)
                .and_then(|v| i128::try_from(v).ok())
                .and_then(|v| {
                    if lit.negative {
                        v.checked_neg()
                    } else {
                        Some(v)
                    }
                });
            // An integer literal of a float type: the float's range, unless
            // it is beyond `i128`, which nothing holds.
            if let (Some(d), Some(_)) = (known.filter(|d| is_float(ElemType::Num(*d))), value) {
                self.float_range(&lit, d);
                continue;
            }
            let int = known.filter(|d| is_int(ElemType::Num(*d)));
            let text = self.text(lit.at);
            match (int, value) {
                (Some(d), v) => {
                    let (lo, hi) = int_range(d);
                    if v.is_none_or(|v| v < lo || v > hi) {
                        self.error(
                            CheckErrorKind::LiteralRange,
                            lit.at,
                            format!(
                                "integer literal `{text}` doesn't fit `{}`, which holds {lo} to {hi}",
                                d.as_str()
                            ),
                            None,
                            None,
                        );
                    }
                }
                (None, None) => self.error(
                    CheckErrorKind::LiteralRange,
                    lit.at,
                    format!(
                        "integer literal `{text}` is too large for any integer type; the widest, `u64`, holds 0 to {}",
                        u64::MAX
                    ),
                    None,
                    None,
                ),
                // A weak integer literal takes its type when the program
                // runs, but one past every integer type fits none, typed
                // code or untyped (decision 133's fix).
                (None, Some(v)) if is_weak && weak_int(ty) => {
                    let message = if v > i128::from(u64::MAX) {
                        format!(
                            "integer literal `{text}` is too large for any integer type; the widest, `u64`, holds 0 to {}",
                            u64::MAX
                        )
                    } else if v < i128::from(i64::MIN) {
                        format!(
                            "integer literal `{text}` is too small for any integer type; the widest signed one, `i64`, holds {} to {}",
                            i64::MIN,
                            i64::MAX
                        )
                    } else {
                        continue;
                    };
                    self.error(CheckErrorKind::LiteralRange, lit.at, message, None, None);
                }
                (None, Some(_)) => {}
            }
        }
    }

    /// A literal of float type `d` whose value rounds past `d`'s largest
    /// finite value: an error naming that value.
    fn float_range(&mut self, lit: &IntLit<'a>, d: efe_parser::Dtype) {
        // An integer literal may be hex, octal or binary: its value, in
        // decimal, is what reads as a float.
        let digits = if lit.float {
            lit.digits.replace('_', "")
        } else {
            efe_lexer::int_value(lit.digits)
                .map_or_else(|| lit.digits.replace('_', ""), |v| v.to_string())
        };
        if !float_overflows(&digits, d) {
            return;
        }
        let text = self.text(lit.at);
        let kind = if lit.float { "float" } else { "integer" };
        let ty = d.as_str();
        self.error(
            CheckErrorKind::LiteralRange,
            lit.at,
            format!("{kind} literal `{text}` is beyond the finite range of `{ty}`"),
            None,
            Some(format!(
                "the largest finite `{ty}` is {}; use a wider type for larger values",
                largest_finite(d)
            )),
        );
    }

    /// A float literal with no float type yet (weak, or of a dtype variable)
    /// whose value rounds past `f64`'s largest finite value: no float type
    /// holds it, so it is an error now rather than when the program runs
    /// (decision 245), as an integer literal past `u64` is.
    fn float_range_any(&mut self, lit: &IntLit<'a>) {
        let digits = lit.digits.replace('_', "");
        if !float_overflows(&digits, efe_parser::Dtype::F64) {
            return;
        }
        let text = self.text(lit.at);
        let largest = largest_finite(efe_parser::Dtype::F64);
        let message = if lit.negative {
            format!(
                "float literal `{text}` is too small for any float type; the widest, `f64`, holds down to -{largest}"
            )
        } else {
            format!(
                "float literal `{text}` is too large for any float type; the widest, `f64`, holds up to {largest}"
            )
        };
        self.error(CheckErrorKind::LiteralRange, lit.at, message, None, None);
    }

    // ----- Lookups -----

    pub(crate) fn with_sources(mut self, sources: &'a Sources) -> Self {
        self.source_lines = Some(sources.lines());
        self
    }

    /// The line and column where `span` starts.
    pub(crate) fn position(&self, span: Span) -> (u32, u32) {
        self.source_lines
            .as_ref()
            .and_then(|lines| lines.start(span))
            .unwrap_or_else(|| self.lines.position(span.start))
    }

    pub(crate) fn def_of(&self, ident: Ident<'a>) -> Option<DefId> {
        self.def_at.get(&ident.span.start).copied()
    }

    /// The declaration whose name is at `span`.
    pub(crate) fn def_at_span(&self, span: Span) -> Option<DefId> {
        self.def_at.get(&span.start).copied()
    }

    /// What the name at `span` refers to.
    pub(crate) fn use_def(&self, span: Span) -> Option<DefId> {
        self.res.use_at(span).map(|u| u.def)
    }

    /// A value referenced by name, directly or through an import.
    pub(crate) fn value_def(&self, expr: &Expr<'_>) -> Option<DefId> {
        match &expr.kind {
            ExprKind::Name(_) => self.use_def(expr.span),
            ExprKind::Field { name, .. } => self.res.qualified_value(name.span),
            _ => None,
        }
    }

    pub(crate) fn kind(&self, def: DefId) -> DefKind {
        self.res.def(def).kind
    }

    /// The source text of `span`.
    pub(crate) fn text(&self, span: Span) -> &'a str {
        self.src.get(span.range()).unwrap_or("")
    }

    // ----- Signatures -----

    fn signatures(&mut self, file: &File<'a>) {
        // First every enum's and struct's parameters and bounds, the
        // prelude's enums included (Stage G3a), so a field naming one
        // declared later knows its places.
        self.prelude_enum_signatures();
        for item in &file.items {
            match &item.kind {
                ItemKind::Struct(decl) => {
                    let Some(def) = self.def_of(decl.name) else {
                        continue;
                    };
                    let dims = decl.dims.iter().filter_map(|d| self.def_of(*d)).collect();
                    let type_params = decl
                        .type_params
                        .iter()
                        .filter_map(|t| self.def_of(*t))
                        .collect();
                    self.structs.insert(
                        def,
                        StructInfo {
                            name: decl.name.name,
                            dims,
                            type_params,
                            fields: Vec::new(),
                        },
                    );
                    self.note_bounds(&decl.bounds);
                }
                ItemKind::Enum(decl) => {
                    let Some(def) = self.def_of(decl.name) else {
                        continue;
                    };
                    let type_params = decl
                        .type_params
                        .iter()
                        .filter_map(|t| self.def_of(*t))
                        .collect();
                    self.enums.insert(
                        def,
                        crate::enums::EnumInfo {
                            name: decl.name.name,
                            type_params,
                            variants: Vec::new(),
                        },
                    );
                    self.note_bounds(&decl.bounds);
                }
                _ => {}
            }
        }
        for item in &file.items {
            match &item.kind {
                ItemKind::Fn(decl) => {
                    if let Some(def) = self.def_of(decl.name) {
                        let sig = self.fn_sig(decl, None);
                        self.fns.insert(def, sig);
                        self.cannot_infer(def);
                    }
                }
                ItemKind::Enum(decl) => self.enum_signature(decl),
                ItemKind::Struct(decl) => {
                    let Some(def) = self.def_of(decl.name) else {
                        continue;
                    };
                    let fields: Vec<(&'a str, Ty)> = decl
                        .fields
                        .iter()
                        .map(|f| (f.name.name, self.ty_of(&f.ty)))
                        .collect();
                    if let Some(info) = self.structs.get_mut(&def) {
                        info.fields = fields;
                    }
                }
                ItemKind::Layer(layer) => {
                    let Some(layer_def) = self.def_of(layer.name) else {
                        continue;
                    };
                    let mut members = Vec::new();
                    for member in &layer.members {
                        match &member.kind {
                            MemberKind::Param { name, ty, init } => {
                                let ty = self.ty_of(ty);
                                self.trainable(*name, &ty);
                                let reads = self.sizes_read(init.as_ref(), layer_def);
                                members.push((
                                    name.name,
                                    Member::Value {
                                        ty,
                                        init: init.is_some(),
                                        reads,
                                        span: name.span,
                                    },
                                ));
                            }
                            MemberKind::Buffer { name, ty, init } => {
                                let ty = self.ty_of(ty);
                                let reads = self.sizes_read(init.as_ref(), layer_def);
                                members.push((
                                    name.name,
                                    Member::Value {
                                        ty,
                                        init: init.is_some(),
                                        reads,
                                        span: name.span,
                                    },
                                ));
                            }
                            MemberKind::Fn(decl) => {
                                if let Some(def) = self.def_of(decl.name) {
                                    let sig = self.fn_sig(decl, Some(layer_def));
                                    self.fns.insert(def, sig);
                                    self.cannot_infer(def);
                                    members.push((decl.name.name, Member::Method(def)));
                                }
                            }
                        }
                    }
                    self.layers.insert(
                        layer_def,
                        LayerInfo {
                            name: layer.name.name,
                            members,
                        },
                    );
                }
                ItemKind::Const(_) | ItemKind::Error => {}
            }
        }
        self.layer_cycles();
    }

    /// Checks each member's initializer against the member's type, in the
    /// layer's own context: its sizes are fixed, as in its methods.
    /// The sizes of `layer` that an initializer reads as values, in the
    /// order it first reads them; none without one.
    fn sizes_read(&self, init: Option<&Expr<'a>>, layer: DefId) -> Vec<DefId> {
        let Some(init) = init else {
            return Vec::new();
        };
        let uses = &self.res.uses;
        let first = uses.partition_point(|u| u.span.start < init.span.start);
        let mut out = Vec::new();
        for u in uses[first..]
            .iter()
            .take_while(|u| u.span.start < init.span.end)
        {
            let of_layer = matches!(self.kind(u.def), DefKind::DimVar { owner } if owner == layer);
            if u.role == Role::Value && of_layer && !out.contains(&u.def) {
                out.push(u.def);
            }
        }
        out
    }

    fn initializers(&mut self, layer: &LayerDecl<'a>, def: DefId) {
        for member in &layer.members {
            let (MemberKind::Param {
                name,
                init: Some(init),
                ..
            }
            | MemberKind::Buffer {
                name,
                init: Some(init),
                ..
            }) = &member.kind
            else {
                continue;
            };
            let expected = self.layers.get(&def).and_then(|info| {
                info.members.iter().find_map(|(n, m)| match m {
                    Member::Value { ty, .. } if *n == name.name => Some(ty.clone()),
                    _ => None,
                })
            });
            self.ret = None;
            let got = self.expr(init);
            if let Some(expected) = expected {
                let what = format!("the initializer of `{}`", name.name);
                self.expect(&got, &expected, init.span, &what);
            }
        }
    }

    /// Reports a `param` that can't be trained: one that is not a float
    /// tensor or a layer. Other state belongs in a `buffer`.
    fn trainable(&mut self, name: Ident<'a>, ty: &Ty) {
        let ok = match ty {
            Ty::Tensor(t) => match self.infer.resolve(t.dtype) {
                Dt::Known(e) => is_float(e),
                _ => true,
            },
            Ty::Layer { .. } | Ty::Unknown | Ty::Error => true,
            _ => false,
        };
        if !ok {
            let shown = self.show(ty);
            self.error(
                CheckErrorKind::Mismatch,
                name.span,
                format!(
                    "a `param` is trained, so it must be a float tensor or a layer, but `{}` is `{shown}`",
                    name.name
                ),
                None,
                Some(format!("make it a `buffer`: `buffer {}: {shown};`", name.name)),
            );
        }
    }

    /// Reports each layer that contains itself, directly (`param a: A` in
    /// `A`) or through other layers, once per cycle, at the member that
    /// closes it. Such a layer could never be built.
    fn layer_cycles(&mut self) {
        let mut order: Vec<DefId> = self.layers.keys().copied().collect();
        order.sort();
        let mut reported: Vec<DefId> = Vec::new();
        for start in order {
            if reported.contains(&start) {
                continue;
            }
            // Depth-first over layer-typed members, with an explicit stack;
            // `path` holds the members taken from `start`.
            let mut path: Vec<(DefId, &'a str, Span)> = Vec::new();
            let mut stack: Vec<(DefId, usize)> = vec![(start, 0)];
            let mut seen: Vec<DefId> = vec![start];
            let mut found: Option<Vec<(DefId, &'a str, Span)>> = None;
            while let Some((layer, next)) = stack.pop() {
                let edges = self.layer_edges(layer);
                let Some(&(member, target, span)) = edges.get(next) else {
                    path.pop();
                    continue;
                };
                stack.push((layer, next + 1));
                if target == start {
                    let mut cycle = path.clone();
                    cycle.push((layer, member, span));
                    found = Some(cycle);
                    break;
                }
                if !seen.contains(&target) {
                    seen.push(target);
                    path.push((layer, member, span));
                    stack.push((target, 0));
                }
            }
            let Some(cycle) = found else {
                continue;
            };
            let names: Vec<String> = cycle
                .iter()
                .map(|(l, m, _)| format!("`{}.{m}`", self.layers.get(l).map_or("?", |i| i.name)))
                .collect();
            let start_name = self.layers.get(&start).map_or("?", |i| i.name);
            let (_, _, at) = cycle[cycle.len() - 1];
            reported.extend(cycle.iter().map(|(l, _, _)| *l));
            self.error(
                CheckErrorKind::LayerCycle,
                at,
                format!(
                    "layer `{start_name}` contains itself, so it can never be built: {}",
                    names.join(" → ")
                ),
                None,
                Some("a layer can hold other layers, but not one that leads back to it".to_owned()),
            );
        }
    }

    /// The layer-typed members of `layer`: name, the layer it holds, and its
    /// span.
    pub(crate) fn layer_edges(&self, layer: DefId) -> Vec<(&'a str, DefId, Span)> {
        self.layers.get(&layer).map_or_else(Vec::new, |info| {
            info.members
                .iter()
                .filter_map(|(name, m)| match m {
                    Member::Value {
                        ty: Ty::Layer { def, .. },
                        span,
                        ..
                    } => Some((*name, *def, *span)),
                    _ => None,
                })
                .collect()
        })
    }

    /// A function's signature as types. Also records its `where` bounds, for
    /// its calls and for its body.
    pub(crate) fn fn_sig(&mut self, decl: &FnDecl<'a>, layer: Option<DefId>) -> FnSig<'a> {
        for bound in &decl.bounds {
            if let Some(def) = self.use_def(bound.var.span) {
                if bound.kind.on_types() {
                    // `eq`, `key` on a type variable (Stage G3a).
                    self.add_bound(def, bound.kind);
                    continue;
                }
                self.bounds.insert(def, bound.kind);
                self.infer
                    .bound_param(def, Kind::of_bound(Some(bound.kind)));
            }
        }
        // A type variable used as a generic type's argument takes that
        // type's bound on the place (implied bounds, decision 173).
        self.implying = true;
        let params = decl
            .params
            .iter()
            .filter(|p| !(layer.is_some() && p.name.name == "self"))
            .map(|p| {
                let ty = p.ty.as_ref().map_or(Ty::Unknown, |t| self.ty_of(t));
                (p.name.name, ty)
            })
            .collect();
        let ret = decl.ret.as_ref().map_or(Ty::Unit, |t| self.ty_of(t));
        self.implying = false;
        FnSig {
            name: decl.name.name,
            params,
            ret,
            layer,
        }
    }

    /// Reports each signature variable of `def` that no parameter determines.
    /// A call binds a size only where a parameter names it plainly (`N`, not
    /// `2 * N`), a rank where a parameter's shape has it, and a dtype where a
    /// parameter's element type is it; anything else could never be inferred.
    fn cannot_infer(&mut self, def: DefId) {
        let Some(sig) = self.fns.get(&def) else {
            return;
        };
        let mut atoms: Vec<Atom> = Vec::new();
        let mut rests: Vec<DefId> = Vec::new();
        let mut dtypes: Vec<DefId> = Vec::new();
        for (_, ty) in &sig.params {
            collect_bindable(ty, &mut atoms, &mut rests, &mut dtypes);
        }
        let mut reports = Vec::new();
        for var in self.var_owners.get(&def).cloned().unwrap_or_default() {
            let d = self.res.def(var);
            let (bound, what) = match d.kind {
                DefKind::DimVar { .. } => (atoms.contains(&Atom::Name(var)), "size"),
                DefKind::RankVar { .. } => (rests.contains(&var), "rank"),
                DefKind::DtypeVar { .. } => (dtypes.contains(&var), "element type"),
                _ => continue,
            };
            if !bound {
                if let Some(span) = d.span {
                    reports.push((span, d.name, what));
                }
            }
        }
        for (span, name, what) in reports {
            let hint = match what {
                "size" => format!(
                    "name it on its own in a parameter's shape, as in `x: tensor[f32; {name}]`; a size inside arithmetic or only in the return type can't be inferred"
                ),
                "rank" => format!("use `..{name}` in a parameter's shape"),
                _ => format!("use `{name}` as a parameter's element type"),
            };
            self.error(
                CheckErrorKind::CannotInfer,
                span,
                format!("`{name}` can't be inferred from the parameters"),
                None,
                Some(hint),
            );
        }
    }

    // ----- Constants -----

    /// Types every constant, in dependency order.
    fn constants(&mut self, file: &File<'a>) {
        let mut consts = Vec::new();
        for item in &file.items {
            if let ItemKind::Const(decl) = &item.kind {
                if let Some(def) = self.def_of(decl.name) {
                    consts.push((def, decl));
                }
            }
        }
        // The constants each value names.
        let index: HashMap<DefId, usize> = consts
            .iter()
            .enumerate()
            .map(|(i, (def, _))| (*def, i))
            .collect();
        let mut deps: Vec<Vec<usize>> = Vec::with_capacity(consts.len());
        for (_, decl) in &consts {
            let mut names = Vec::new();
            names_in(&decl.value, &mut names);
            if let Some(ty) = &decl.ty {
                spans_in_type(ty, &mut names);
            }
            let mut d: Vec<usize> = names
                .into_iter()
                .filter_map(|span| self.use_def(span))
                .filter_map(|def| index.get(&def).copied())
                .collect();
            d.sort_unstable();
            d.dedup();
            deps.push(d);
        }
        // Kahn's algorithm: a constant is ready once everything it names is.
        let mut waiting: Vec<usize> = deps.iter().map(Vec::len).collect();
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); consts.len()];
        for (i, d) in deps.iter().enumerate() {
            for &j in d {
                users[j].push(i);
            }
        }
        let mut ready: Vec<usize> = (0..consts.len()).filter(|&i| waiting[i] == 0).collect();
        ready.reverse();
        let mut order = Vec::with_capacity(consts.len());
        while let Some(i) = ready.pop() {
            order.push(i);
            for &u in &users[i] {
                waiting[u] -= 1;
                if waiting[u] == 0 {
                    ready.push(u);
                }
            }
        }
        // Whatever never became ready is on a cycle, or waits on one:
        // `order_constants` reports it. Its value is still typed, so every
        // expression gets a type.
        let mut cyclic = Vec::new();
        for (i, &(def, decl)) in consts.iter().enumerate() {
            if waiting[i] > 0 {
                self.consts.insert(
                    def,
                    ConstInfo {
                        ty: Ty::Error,
                        untyped: None,
                    },
                );
                cyclic.push(decl);
            }
        }
        for decl in cyclic {
            self.expr(&decl.value);
        }
        for i in order {
            let (def, decl) = consts[i];
            self.ret = None;
            // An untyped constant is computed as an `i64` (or `f64`) when the
            // program runs, whatever each use converts it to.
            self.untyped_init = decl.ty.is_none();
            let first_type = self.types.len();
            let value = self.expr(&decl.value);
            self.untyped_init = false;
            let info = match &decl.ty {
                Some(ann) => {
                    let expected = self.ty_of(ann);
                    self.expect(&value, &expected, decl.value.span, "this constant");
                    let ty = self.zonk(&keep_value(&expected, &value), true);
                    ConstInfo { ty, untyped: None }
                }
                None => {
                    let untyped = match &value {
                        Ty::Tensor(t) if t.shape.is_scalar() => match self.infer.kind(t.dtype) {
                            Some(Kind::Number) => Some(Kind::Number),
                            // An untyped integer from bit operators (`1 << 6`):
                            // still untyped, like `64` (decision 40).
                            Some(Kind::Int) => Some(Kind::Int),
                            Some(Kind::Float) => Some(Kind::Float),
                            _ => None,
                        },
                        _ => None,
                    };
                    let ty = self.zonk(&value, untyped.is_none());
                    if matches!(untyped, Some(Kind::Number | Kind::Int))
                        && self.has_division(&decl.value)
                    {
                        self.int_div.insert(def);
                    }
                    if untyped.is_some() {
                        self.note_value(def, &decl.value);
                    }
                    ConstInfo { ty, untyped }
                }
            };
            // A constant's type is settled where it is declared (decision
            // 180): a type argument nothing there fixed needs an annotation,
            // so no use, and no order of functions, decides it.
            if let Some(h) = self.first_open_hole(&info.ty) {
                let (_, what, example) = self.hole_origins[h as usize].clone();
                self.error(
                    CheckErrorKind::CannotInfer,
                    decl.name.span,
                    format!(
                        "nothing in `{}`'s declaration says what {what} is",
                        decl.name.name
                    ),
                    None,
                    Some(format!(
                        "a top-level constant names its type arguments: annotate it, as in `let {}: {example} = …`",
                        decl.name.name
                    )),
                );
                self.fill_open_holes(&info.ty, &Ty::Error);
            }
            if self.res.is_public(def) {
                let inferred = self.zonk(&value, false);
                self.check_public_constant(decl.name, [&info.ty, &inferred]);
            }
            if let Ty::Tensor(t) = &info.ty {
                if let Some(v) = &t.value {
                    let values = &self.const_values;
                    let folded = v.substitute(&mut |atom| match atom {
                        Atom::Name(d) => values.get(&d).map(|&n| Poly::constant(n)),
                        Atom::Fresh(_) => None,
                    });
                    if let Some(n) = folded.ok().and_then(|p| p.as_constant()) {
                        self.const_values.insert(def, n);
                    }
                }
            }
            if matches!(info.ty, Ty::Str) {
                if let Some(text) = self.known_text(&decl.value) {
                    self.const_texts.insert(def, text);
                }
            }
            self.consts.insert(def, info);
            self.note_known(def, &decl.value, first_type);
        }
        self.sizes_from_constants();
    }

    fn check_public_constant(&mut self, name: Ident<'a>, types: [&Ty; 2]) {
        let mut pending = Vec::from(types);
        while let Some(ty) = pending.pop() {
            match ty {
                Ty::Struct { def, .. } | Ty::Enum { def, .. } | Ty::Layer { def, .. }
                    if self.res.is_private_type(*def) =>
                {
                    self.error(
                        CheckErrorKind::PrivateType,
                        name.span,
                        format!(
                            "public constant `{}` exposes private type `{}`",
                            name.name,
                            self.res.def(*def).name
                        ),
                        None,
                        None,
                    );
                    return;
                }
                _ => pending.extend(ty.type_args().iter().rev()),
            }
        }
    }

    /// Reports a constant used as a size that isn't an integer, as `K` in
    /// `tensor[f32; K]` with `let K = 2.5;`. Signatures are read before
    /// constants are typed, so this runs once they are.
    fn sizes_from_constants(&mut self) {
        let res = self.res;
        for u in &res.uses {
            if u.role != Role::Dim || !matches!(self.kind(u.def), DefKind::Const) {
                continue;
            }
            let Some(info) = self.consts.get(&u.def) else {
                continue;
            };
            let integer = match &info.ty {
                Ty::Tensor(t) if t.shape.is_scalar() => match (info.untyped, t.dtype) {
                    (Some(kind), _) => matches!(kind, Kind::Number | Kind::Int),
                    (None, Dt::Known(e)) => is_int(e),
                    (None, _) => true,
                },
                Ty::Unknown | Ty::Error => true,
                _ => false,
            };
            if !integer {
                let what = if info.untyped == Some(Kind::Float) {
                    "a float".to_owned()
                } else {
                    let ty = info.ty.clone();
                    format!("`{}`", self.show(&ty))
                };
                let name = self.text(u.span);
                self.error(
                    CheckErrorKind::Mismatch,
                    u.span,
                    format!("a size must be an integer, but `{name}` is {what}"),
                    None,
                    None,
                );
            }
        }
    }

    // ----- Functions and statements -----

    fn check_fn(&mut self, decl: &FnDecl<'a>, def: DefId, layer: Option<DefId>) {
        let Some(sig) = self.fns.get(&def) else {
            return;
        };
        self.current_fn = Some(def);
        let ret = sig.ret.clone();
        let params: Vec<Ty> = sig.params.iter().map(|(_, t)| t.clone()).collect();
        let mut typed = params.into_iter();
        for p in &decl.params {
            // The signature lists every parameter but a method's `self`, in
            // order, so each other parameter takes the next type.
            let is_self = layer.is_some() && p.name.name == "self";
            let ty = (!is_self).then(|| typed.next().unwrap_or(Ty::Unknown));
            let Some(pdef) = self.def_of(p.name) else {
                continue;
            };
            match (self.kind(pdef), ty) {
                (DefKind::SelfParam { layer }, _) => {
                    self.locals.insert(
                        pdef,
                        Ty::Layer {
                            def: layer,
                            own: true,
                        },
                    );
                }
                (_, Some(ty)) => {
                    self.locals.insert(pdef, ty);
                }
                (_, None) => {}
            }
        }
        let Some(body) = &decl.body else {
            return;
        };
        self.readable = Some(self.readable_sizes(def, layer));
        self.ret = Some(ret.clone());
        // The body's value is a typed position (decision 160).
        if let Some(tail) = &body.tail {
            self.expect_list(tail, &ret);
        }
        // Without `->`, the body's value is dropped.
        let got = self.block(body, ret == Ty::Unit);
        self.left = None;
        self.ret = None;
        self.readable = None;
        let at = body.tail.as_ref().map_or(body.span, |t| t.span);
        if ret == Ty::Unit {
            let value = !matches!(got, Ty::Unit | Ty::Never) && !got.is_gradual();
            if value {
                // The hint suggests `-> T`, so `T` must be writable: a literal
                // shows its default.
                let got = self.zonk(&got, true);
                let shown = self.show(&got);
                self.error(
                    CheckErrorKind::Return,
                    at,
                    format!(
                        "`{}` has no `->`, but its body ends with a value of type `{shown}`",
                        decl.name.name
                    ),
                    None,
                    Some(format!(
                        "add `-> {shown}` to the signature, or end the body with `;`"
                    )),
                );
            }
        } else if got == Ty::Unit && !ret.is_gradual() {
            let shown = self.show(&ret);
            self.error(
                CheckErrorKind::Return,
                at,
                format!(
                    "`{}` returns `{shown}`, but its body ends without a value",
                    decl.name.name
                ),
                None,
                Some("end the body with the value, without `;`".to_owned()),
            );
        } else {
            let what = format!("the result of `{}`", decl.name.name);
            self.expect(&got, &ret, at, &what);
        }
    }

    /// A block's type: its tail's, unit without one, never if it can't finish.
    /// With `discard`, the block's value is dropped, and so is its tail's.
    pub(crate) fn block(&mut self, block: &Block<'a>, discard: bool) -> Ty {
        let mut finished = true;
        // Entered after a `return` in the same expression: none of it runs.
        let mut left = std::mem::take(&mut self.left);
        if left.is_some() {
            self.dead.push(block.span);
        }
        for stmt in &block.stmts {
            finished &= self.stmt(stmt) != Ty::Never;
            // What follows never runs and isn't lowered (decision 347).
            if let Some(at) = self.left.take() {
                self.dead.push(Span::new(stmt.span.end, block.span.end));
                left = left.or(Some(at));
            }
        }
        // No closure here: in a debug build it would add a frame to the
        // recursion path of every nested block.
        let tail = match &block.tail {
            Some(t) => {
                if discard {
                    self.discard_at = Some(t.span);
                }
                Some(self.expr(t))
            }
            None => None,
        };
        // The tail took nothing over if an earlier statement left.
        self.left = left.or(self.left);
        match tail {
            _ if !finished => Ty::Never,
            Some(ty) => ty,
            None => Ty::Unit,
        }
    }

    /// A statement; `Never` if it doesn't finish. A thin dispatcher: it is on
    /// the recursion path of every nested block, so each kind is checked in
    /// its own function.
    fn stmt(&mut self, stmt: &Stmt<'a>) -> Ty {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                if let Some(ann) = ty {
                    let want = self.ty_of(ann);
                    self.expect_list(value, &want);
                }
                let first_type = self.types.len();
                let got = self.expr(value);
                let constant = !*mutable && ty.is_none() && self.constant_expr(value);
                let division = constant && self.has_division(value);
                self.bind_let(
                    (*name, *mutable),
                    ty.as_ref(),
                    got,
                    value.span,
                    (constant, division),
                );
                if let Some(def) = self.def_of(*name) {
                    if self.adaptive.contains_key(&def) {
                        self.note_value(def, value);
                    }
                    if !*mutable {
                        self.note_known(def, value, first_type);
                    }
                }
                Ty::Unit
            }
            StmtKind::Assign { target, value } => {
                self.assign(target, value);
                Ty::Unit
            }
            StmtKind::Return(value) => {
                self.ret_stmt(value.as_ref(), stmt.span);
                self.left = Some(stmt.span.start);
                Ty::Never
            }
            StmtKind::Expr(e) => {
                self.dropped_change(e);
                self.discard_at = Some(e.span);
                if self.expr(e) == Ty::Never {
                    Ty::Never
                } else {
                    Ty::Unit
                }
            }
            StmtKind::For { var, iter, body } => {
                let var_ty = self.loop_range(iter);
                self.bind_local(*var, var_ty);
                // If the header returns, the loop never starts.
                let left = self.left.take();
                if left.is_some() {
                    self.dead.push(Span::new(iter.span.end, stmt.span.end));
                }
                self.block(body, true);
                // The body may run zero times, so a `return` in it doesn't count.
                self.left = left;
                Ty::Unit
            }
            StmtKind::While { cond, body } => {
                let c = self.expr(cond);
                self.condition(&c, cond.span, "`while`");
                // Lowering keeps the body, and what follows the loop, even if the
                // condition returns.
                self.left = None;
                self.block(body, true);
                self.left = None;
                Ty::Unit
            }
            StmtKind::Error => Ty::Unit,
        }
    }

    /// Binds a `let`, once its value is typed. An immutable `let` of a
    /// constant expression whose number kind no context fixed adapts to each
    /// use, like an untyped constant (decision 128): it keeps its kind,
    /// computed as an `i64` or `f64` where it is, and each use takes its own
    /// type. Otherwise it gets its default now, as decision 40 says (`let mut
    /// k = 3;` is an `i64`).
    #[inline(never)]
    fn bind_let(
        &mut self,
        (name, mutable): (Ident<'a>, bool),
        ty: Option<&Type<'a>>,
        got: Ty,
        at: Span,
        (constant, division): (bool, bool),
    ) {
        if ty.is_none() {
            self.note_opened(name, mutable, &got, at);
        }
        let Some(def) = self.def_of(name) else {
            return;
        };
        if constant {
            if let Ty::Tensor(t) = &got {
                // Still open: no suffix, annotation or context fixed it.
                let open = matches!(self.infer.resolve(t.dtype), Dt::Var(_));
                let kind = match self.infer.kind(t.dtype) {
                    Some(k @ (Kind::Number | Kind::Int | Kind::Float)) if open => Some(k),
                    _ => None,
                };
                if let (Some(kind), true) = (kind, t.shape.is_scalar()) {
                    let open = self.zonk(&got, false);
                    self.adaptive.insert(def, kind);
                    if division && kind != Kind::Float {
                        self.int_div.insert(def);
                    }
                    self.locals.insert(def, open);
                    return;
                }
            }
        }
        let bound = match ty {
            Some(ann) => {
                let expected = self.ty_of(ann);
                self.expect(&got, &expected, at, "this `let`");
                keep_value(&expected, &got)
            }
            None => got,
        };
        let mut bound = self.zonk(&bound, true);
        // A `let mut` may hold another number later, so its first one is no
        // size: `let mut n = 2; n = 3; ones(n)` has size 3.
        if mutable {
            bound = crate::generics::without_values(&bound);
        }
        self.locals.insert(def, bound);
    }

    /// True if `e` divides with `/`, or names a constant whose value a `/`
    /// computed: the integer constants that must never become floats. With a
    /// work list, as an operator chain may be 1,024 deep (decision 159).
    fn has_division(&self, e: &Expr<'a>) -> bool {
        use efe_parser::{BinaryOp as B, ExprKind as E};
        let mut work = vec![e];
        while let Some(e) = work.pop() {
            match &e.kind {
                E::Binary { op: B::Div, .. } => return true,
                E::Binary { lhs, rhs, .. } => {
                    work.push(rhs);
                    work.push(lhs);
                }
                E::Paren(inner) | E::Unary { operand: inner, .. } => work.push(inner),
                E::Call { args, .. } => work.extend(args.iter().map(|a| &a.value)),
                E::Name(_) | E::Field { .. }
                    if self.value_def(e).is_some_and(|d| self.int_div.contains(&d)) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Records a use of a constant whose value a `/` computed, or whose
    /// value is known, to check its type once inference is done.
    pub(crate) fn note_division_use(&mut self, def: DefId, span: Span, ty: &Ty) {
        if let Ty::Tensor(t) = ty {
            if self.int_div.contains(&def) {
                self.div_uses.push((span, t.dtype, def));
            }
            if self.const_vals.contains_key(&def) {
                self.value_uses.push((span, t.dtype, def));
            }
        }
    }

    fn note_value(&mut self, def: DefId, value: &Expr<'a>) {
        let known = crate::consts::eval(value, &|e| {
            self.value_def(e)
                .and_then(|d| self.const_vals.get(&d))
                .map(|(v, _)| *v)
        });
        if let Some(v) = known {
            let bits = self.has_bits(value);
            self.const_vals.insert(def, (v, bits));
        }
    }

    /// True if a bit operator computed `e`, or a constant it names.
    fn has_bits(&self, e: &Expr<'a>) -> bool {
        use efe_parser::{BinaryOp as B, ExprKind as E, UnaryOp as U};
        // A work list, as an operator chain may be 1,024 deep (decision 159).
        let mut work = vec![e];
        while let Some(e) = work.pop() {
            match &e.kind {
                E::Binary { op, lhs, rhs } => {
                    if matches!(op, B::BitAnd | B::BitOr | B::BitXor | B::Shl | B::Shr) {
                        return true;
                    }
                    work.push(rhs);
                    work.push(lhs);
                }
                E::Unary { op: U::Not, .. } => return true,
                E::Unary { operand: inner, .. } | E::Paren(inner) => work.push(inner),
                E::Name(_) | E::Field { .. } => {
                    let bits = self
                        .value_def(e)
                        .and_then(|d| self.const_vals.get(&d))
                        .is_some_and(|(_, b)| *b);
                    if bits {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Reports each typed use of a constant whose known value the use's type
    /// can't hold, by the literal check's rules (decision 137): an integer
    /// outside an integer type's range, or a number past a float type's
    /// finite range. Uses whose type the program learns when it runs are
    /// checked then.
    #[inline(never)]
    fn constant_ranges(&mut self, reported: &HashSet<(usize, usize)>) {
        use crate::consts::ConstVal;
        for (span, dt, def) in std::mem::take(&mut self.value_uses) {
            if reported.contains(&(span.start, span.end)) {
                continue;
            }
            let Dt::Known(ElemType::Num(d)) = self.infer.resolve(dt) else {
                continue;
            };
            let Some(&(value, bits)) = self.const_vals.get(&def) else {
                continue;
            };
            let name = self.text(span);
            let ty = d.as_str();
            let (message, hint) = match value {
                ConstVal::Int(v) if is_int(ElemType::Num(d)) => {
                    let (lo, hi) = int_range(d);
                    if (lo..=hi).contains(&v) {
                        continue;
                    }
                    let hint = bits.then(|| {
                        format!(
                            "an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!{ty}(0x0F)`"
                        )
                    });
                    (
                        format!("`{name}` is {v}, and `{ty}` holds only {lo} to {hi}"),
                        hint,
                    )
                }
                ConstVal::Int(_) | ConstVal::Float(_) if is_float(ElemType::Num(d)) => {
                    #[allow(clippy::cast_precision_loss)]
                    let (v, shown) = match value {
                        ConstVal::Int(v) => (v as f64, v.to_string()),
                        ConstVal::Float(v) => (v, show_float(v)),
                    };
                    if !value_overflows(v, d) {
                        continue;
                    }
                    (
                        format!("`{name}` is {shown}, beyond the finite range of `{ty}`"),
                        Some(format!(
                            "the largest finite `{ty}` is {}; use a wider type for larger values",
                            largest_finite(d)
                        )),
                    )
                }
                _ => continue,
            };
            self.error(CheckErrorKind::LiteralRange, span, message, None, hint);
        }
    }

    /// Reports each use, as a float, of an integer constant a `/` computed:
    /// `let q = 7 / 2;` is 3, so `x * q` with an `f32` `x` would give 9.0
    /// where `x * (7 / 2)` gives 10.5. A use whose type is a float, or still
    /// open but of float kind, is an error; `f32(q)` converts explicitly.
    #[inline(never)]
    fn division_uses(&mut self) {
        let mut reported = HashSet::new();
        for (span, dt, _) in std::mem::take(&mut self.div_uses) {
            let shown = match self.infer.resolve(dt) {
                Dt::Known(ElemType::Num(d)) if is_float(ElemType::Num(d)) => Some(d.as_str()),
                r @ Dt::Var(_) if self.infer.kind(r) == Some(Kind::Float) => Some("f32"),
                _ => None,
            };
            let Some(ty) = shown else {
                continue;
            };
            let name = self.text(span);
            let used = if matches!(self.infer.resolve(dt), Dt::Var(_)) {
                "a float".to_owned()
            } else {
                format!("`{ty}`")
            };
            reported.insert((span.start, span.end));
            self.error(
                CheckErrorKind::IntegerDivision,
                span,
                format!(
                    "`{name}` is an integer computed with `/`, which rounds toward zero, so it can't be used as {used}"
                ),
                None,
                Some(format!(
                    "write the division with floats, as in `7.0 / 2.0`, or convert it: `{ty}({name})`"
                )),
            );
        }
        self.constant_ranges(&reported);
    }

    /// True if `e` is built only from number literals, arithmetic and bit
    /// operators, and constants: top-level ones and adaptive locals
    /// (decision 128). A call, even of `sqrt`, is not one. With a work list,
    /// as an operator chain may be 1,024 deep (decision 159).
    pub(crate) fn constant_expr(&self, e: &Expr<'a>) -> bool {
        use efe_parser::{BinaryOp as B, ExprKind as E, Lit};
        let mut work = vec![e];
        while let Some(e) = work.pop() {
            match &e.kind {
                E::Lit(Lit::Int { .. } | Lit::Float { .. }) => {}
                E::Paren(inner) | E::Unary { operand: inner, .. } => work.push(inner),
                E::Binary {
                    op:
                        B::Add
                        | B::Sub
                        | B::Mul
                        | B::Div
                        | B::Rem
                        | B::Pow
                        | B::BitAnd
                        | B::BitOr
                        | B::BitXor
                        | B::Shl
                        | B::Shr,
                    lhs,
                    rhs,
                } => {
                    work.push(rhs);
                    work.push(lhs);
                }
                E::Name(_) | E::Field { .. } => {
                    let constant = self.value_def(e).is_some_and(|def| {
                        matches!(self.kind(def), DefKind::Const) || self.adaptive.contains_key(&def)
                    });
                    if !constant {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    /// True if the expression at `span` is in statement position (see
    /// `discard_at`); clears the mark. Out of line, so its temporaries stay
    /// off the recursion path.
    #[inline(never)]
    pub(crate) fn take_discard(&mut self, span: Span) -> bool {
        self.discard_at.take() == Some(span)
    }

    /// Binds a local (a `for` variable) to its type. Kept out of `stmt`, which
    /// is on the recursion path of every nested block.
    #[inline(never)]
    fn bind_local(&mut self, name: Ident<'a>, ty: Ty) {
        if let Some(def) = self.def_of(name) {
            self.locals.insert(def, ty);
        }
    }

    /// Types a `for` loop's range, and gives the type of its variable: the
    /// integer type of the range's bounds, `i64` when they are literals.
    fn loop_range(&mut self, iter: &Expr<'a>) -> Ty {
        let ExprKind::Range { start, end } = &iter.kind else {
            // `for x in [1, 2, 3]`: a `for` header takes a range or a list.
            self.expect_list(iter, &Ty::list(Ty::Unknown));
            let it = self.expr(iter);
            return self.loop_over(it, iter.span);
        };
        let lo = start.as_deref().map(|s| (self.expr(s), s.span));
        let hi = end.as_deref().map(|e| (self.expr(e), e.span));
        self.record(iter.span, &Ty::Range);
        self.loop_var(lo, hi, iter.span)
    }

    /// The loop variable's type, from the range's bounds once they are typed.
    #[inline(never)]
    fn loop_var(&mut self, lo: Option<(Ty, Span)>, hi: Option<(Ty, Span)>, at: Span) -> Ty {
        let mut dt = self.infer.fresh(Kind::Int);
        for (bound, what) in [(lo, "a range's start"), (hi, "a range's end")] {
            let Some((t, s)) = bound else { continue };
            // The other bound may have settled it.
            let t = self.resolve_holes(t);
            if !self.is_int_scalar(&t) {
                self.int_operand(&t, s, what);
                continue;
            }
            let Ty::Tensor(tt) = &t else { continue };
            match self.infer.unify(dt, tt.dtype) {
                Ok(joined) => dt = joined,
                Err(_) => {
                    let (a, b) = (self.show_dt(dt), self.show_dt(tt.dtype));
                    self.error(
                        CheckErrorKind::DtypeMismatch,
                        at,
                        format!("the bounds of this range have different types: `{a}` and `{b}`"),
                        None,
                        None,
                    );
                    return Ty::Error;
                }
            }
        }
        self.zonk(&Ty::scalar(dt), true)
    }

    /// The loop variable's type when the range is not written in place.
    #[inline(never)]
    fn loop_over(&mut self, it: Ty, at: Span) -> Ty {
        match it {
            Ty::Range => Ty::scalar(Dt::Known(i64_ty())),
            // Each element of a list, as it was when the loop started
            // (decision 168).
            Ty::List { .. } => it.list_elem().cloned().unwrap_or(Ty::Unknown),
            // A map says which it walks (decision 205), leaving room for a
            // pair form once tuples exist.
            Ty::Map { .. } => {
                let m = self.text(at).to_owned();
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    "a `for` loop doesn't run over a map: say whether it walks the keys or the values"
                        .to_owned(),
                    None,
                    Some(format!("walk the keys, as in `for k in keys({m})`, or `values({m})`")),
                );
                Ty::Error
            }
            Ty::Unknown | Ty::Error => Ty::Unknown,
            other if self.unsettled(&other, "a `for` loop", at, at, None) => Ty::Error,
            other => {
                let shown = self.show(&other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("a `for` loop runs over a range or a list, not `{shown}`"),
                    None,
                    Some("loop over indices, as in `for i in 0..n`".to_owned()),
                );
                Ty::Error
            }
        }
    }

    /// Reports the function's own element type `E` used where its bound
    /// doesn't guarantee a type of kind `need` (`x + x` needs a number, an
    /// index an integer). `what` names the use, as in "`+`". True if it did.
    pub(crate) fn lacks_kind(&mut self, dt: Dt, need: Kind, what: &str, at: Span) -> bool {
        let Dt::Param(def) = self.infer.resolve(dt) else {
            return false;
        };
        if self.infer.param_within(def, need) {
            return false;
        }
        let name = self.res.defs.get(def.0 as usize).map_or("E", |d| d.name);
        let (a, bound) = match need {
            Kind::Float => ("a float", "float"),
            Kind::Int => ("an integer", "int"),
            _ => ("a numeric", "number"),
        };
        self.error(
            CheckErrorKind::WrongOperand,
            at,
            format!("{what} needs {a} element type, but `{name}` isn't bound to one"),
            None,
            Some(format!(
                "bound it in the signature: `where {name}: {bound}`"
            )),
        );
        true
    }

    /// Checks that a condition is a `bool` scalar.
    pub(crate) fn condition(&mut self, ty: &Ty, span: Span, what: &str) {
        let ok = match ty {
            Ty::Tensor(t) => {
                let dt = self.infer.resolve(t.dtype);
                let scalar = t.shape.is_scalar() || t.shape.rest == Some(Rest::Unknown);
                // No bound makes `E` a `bool`.
                scalar && matches!(dt, Dt::Known(ElemType::Bool) | Dt::Unknown)
            }
            Ty::Unknown | Ty::Error | Ty::Never => true,
            _ => self.unsettled(ty, &format!("the condition of {what}"), span, span, None),
        };
        if !ok {
            let shown = self.show(ty);
            let hint = match ty {
                Ty::Tensor(t) if t.shape.is_scalar() => {
                    self.fill_hint(span, Dt::Known(ElemType::Bool))
                }
                _ => None,
            };
            self.error(
                CheckErrorKind::WrongOperand,
                span,
                format!("the condition of {what} must be a `bool`, not `{shown}`"),
                None,
                hint,
            );
        }
    }

    fn ret_stmt(&mut self, value: Option<&Expr<'a>>, span: Span) {
        let expected = self.ret.clone();
        if let (Some(v), Some(want)) = (value, &expected) {
            self.expect_list(v, want);
        }
        match (value, expected) {
            (Some(v), Some(Ty::Unit)) => {
                let got = self.expr(v);
                if !got.is_gradual() && got != Ty::Unit && got != Ty::Never {
                    self.error(
                        CheckErrorKind::Return,
                        v.span,
                        "this function has no `->`, so `return` takes no value".to_owned(),
                        None,
                        None,
                    );
                }
            }
            (Some(v), Some(ret)) => {
                let got = self.expr(v);
                self.expect(&got, &ret, v.span, "the returned value");
            }
            (None, Some(ret)) if ret != Ty::Unit && !ret.is_gradual() => {
                let shown = self.show(&ret);
                self.error(
                    CheckErrorKind::Return,
                    span,
                    format!("this function returns `{shown}`, so `return` needs a value"),
                    None,
                    None,
                );
            }
            (Some(v), None) => {
                self.expr(v);
            }
            (None, _) => {}
        }
    }

    /// `target = value;`: the target must be rooted in a `let mut`.
    fn assign(&mut self, target: &Expr<'a>, value: &Expr<'a>) {
        let mut root = target;
        loop {
            root = match &root.kind {
                ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => base,
                ExprKind::Paren(inner) => inner,
                _ => break,
            };
        }
        if let ExprKind::Name(name) = root.kind {
            if let Some(def) = self.use_def(root.span) {
                let why = match self.kind(def) {
                    DefKind::Local { mutable: true } => None,
                    DefKind::Local { mutable: false } => {
                        Some(format!("declare it with `let mut {name}` to change it"))
                    }
                    DefKind::Param { .. } => Some(
                        "parameters can't be changed; copy it into a `let mut` first".to_owned(),
                    ),
                    DefKind::LoopVar => Some("a loop variable can't be changed".to_owned()),
                    DefKind::SelfParam { .. } => {
                        Some("a layer's members can't be changed in a method".to_owned())
                    }
                    DefKind::Const => Some("constants can't be changed".to_owned()),
                    _ => Some("only variables declared with `let mut` can be changed".to_owned()),
                };
                if let Some(hint) = why {
                    self.error(
                        CheckErrorKind::NotMutable,
                        root.span,
                        format!("can't assign to `{name}`: it is not declared `let mut`"),
                        None,
                        Some(hint),
                    );
                }
            }
        }
        let place = self.expr(target);
        let target_left = self.left.take();
        let got = self.expr(value);
        // When the program runs, the value comes before the indices in the target.
        if self.left.is_some() {
            self.dead.push(target.span);
        }
        self.left = self.left.or(target_left);
        if self.indexes_text(target) {
            return;
        }
        self.expect(&got, &place, value.span, "the assigned value");
    }

    /// Reports `s[i] = v` (or `s[a..b] = v`) on a `str`, whose bytes can't
    /// be written one by one (that could break its UTF-8); true if it did.
    /// Run after the target is typed, so its parts have their types.
    #[inline(never)]
    fn indexes_text(&mut self, target: &Expr<'a>) -> bool {
        let mut place = target;
        loop {
            place = match &place.kind {
                ExprKind::Index { base, .. } => {
                    let is_text = self
                        .types
                        .iter()
                        .rev()
                        .find(|(s, _)| *s == base.span)
                        .is_some_and(|(_, t)| matches!(t, Ty::Str));
                    if is_text {
                        self.error(
                            CheckErrorKind::NotMutable,
                            place.span,
                            "a `str` can't be changed byte by byte".to_owned(),
                            None,
                            Some("build a new one: `s = s[..i] + t + s[i + 1..]`".to_owned()),
                        );
                        return true;
                    }
                    base
                }
                ExprKind::Field { base, .. } => base,
                ExprKind::Paren(inner) => inner,
                _ => return false,
            };
        }
    }

    // ----- Fitting one type into another -----

    /// Reports when `got` doesn't fit where `expected` is needed; `what` names
    /// the place ("this `let`", "the returned value").
    pub(crate) fn expect(&mut self, got: &Ty, expected: &Ty, span: Span, what: &str) -> bool {
        // An `if` or a `match` here meets the expected type directly, so each
        // of its branches must fit it (decision 269).
        let branch = self.branch_misfit(span, expected);
        if branch.is_none() && self.fits(got, expected) {
            return true;
        }
        let got = branch.as_ref().unwrap_or(got);
        let (g, e) = (self.show(got), self.show(expected));
        // The hint only when converting fixes it: the shapes already fit.
        let hint = match (got, expected) {
            (Ty::Tensor(g), Ty::Tensor(e)) if self.shapes_fit(&g.shape, &e.shape) => {
                self.fill_hint(span, e.dtype)
            }
            _ => self.list_hint(got, expected),
        };
        self.error(
            CheckErrorKind::Mismatch,
            span,
            format!("mismatched types: {what} should be `{e}`, but this is `{g}`"),
            None,
            hint,
        );
        false
    }

    /// The hint for `zeros(…)` or `ones(…)` at `at` where an integer or a
    /// `bool` of type `want` is expected (decision 64): they make floats, so
    /// convert, as in "`zeros` makes floats; convert it: `i64(zeros(4))`".
    /// `None` for anything else, or when `want` isn't a known integer or
    /// `bool`.
    pub(crate) fn fill_hint(&mut self, at: Span, want: Dt) -> Option<String> {
        let e = match self.infer.resolve(want) {
            Dt::Known(e) => e,
            // A bounded `I: int` at a call: the default integer type.
            v @ Dt::Var(_) if self.infer.kind(v) == Some(Kind::Int) => crate::ty::i64_ty(),
            _ => return None,
        };
        if !(e == ElemType::Bool || crate::ty::is_int(e)) {
            return None;
        }
        // A call's span starts with its callee, so the use found at the
        // span's start is the called name.
        let def = self.use_def(at)?;
        let d = self.res.def(def);
        if d.kind != DefKind::BuiltinFn || !matches!(d.name, "zeros" | "ones") {
            return None;
        }
        Some(format!(
            "`{}` makes floats; convert it: `{}({})`",
            d.name,
            e.as_str(),
            self.text(at)
        ))
    }

    /// True if a value of type `got` fits where `expected` is needed. Unknown
    /// and already-reported types fit anything; `never` fits anywhere.
    pub(crate) fn fits(&mut self, got: &Ty, expected: &Ty) -> bool {
        match (got, expected) {
            // A typed position fixes a type argument nothing else did
            // (decision 171).
            (Ty::Hole(h), e) => self.fill_hole(*h, e, true),
            (g, Ty::Hole(h)) => self.fill_hole(*h, g, false),
            (g, e) if g.is_gradual() || e.is_gradual() => {
                // A value of unknown type fixes nothing, and makes what it
                // meets unknown too: gradual in, gradual out.
                self.holes_unknown(g);
                self.holes_unknown(e);
                true
            }
            (Ty::Never, _) => true,
            (Ty::Tensor(g), Ty::Tensor(e)) => {
                self.infer.unify(g.dtype, e.dtype).is_ok() && self.shapes_fit(&g.shape, &e.shape)
            }
            (
                Ty::Struct {
                    def: a,
                    dims: x,
                    args: p,
                },
                Ty::Struct {
                    def: b,
                    dims: y,
                    args: q,
                },
            ) => a == b && x.iter().zip(y).all(|(m, n)| self.dim_eq(m, n)) && self.args_fit(p, q),
            (Ty::Layer { def: a, .. }, Ty::Layer { def: b, .. }) => a == b,
            (Ty::Enum { def: a, args: p }, Ty::Enum { def: b, args: q }) => {
                a == b && self.args_fit(p, q)
            }
            (Ty::List { args: p }, Ty::List { args: q })
            | (Ty::Map { args: p }, Ty::Map { args: q }) => self.args_fit(p, q),
            (Ty::Param(a), Ty::Param(b)) => a == b,
            (Ty::Str, Ty::Str) | (Ty::Unit, Ty::Unit) | (Ty::Range, Ty::Range) => true,
            _ => false,
        }
    }

    /// Type arguments, pairwise; a list left out (`Option` alone) fits any.
    fn args_fit(&mut self, got: &[Ty], expected: &[Ty]) -> bool {
        if got.is_empty() || expected.is_empty() {
            return true;
        }
        got.len() == expected.len() && got.iter().zip(expected).all(|(g, e)| self.fits(g, e))
    }

    /// A new hole (decision 171): a type argument at `at` that only a typed
    /// position can fix; `what` names it in the error if none does, and
    /// `example` is the annotation its hint suggests.
    pub(crate) fn new_hole(&mut self, at: Span, what: String, example: String) -> Ty {
        let h = u32::try_from(self.holes.len()).unwrap_or(u32::MAX);
        self.holes.push(None);
        self.hole_origins.push((at, what, example));
        Ty::Hole(h)
    }

    /// `other` with the holes it starts with followed to what fills them.
    fn follow(&self, other: &Ty) -> Ty {
        let mut t = other.clone();
        for _ in 0..=self.holes.len() {
            match t {
                Ty::Hole(h) => match self.holes.get(h as usize).cloned().flatten() {
                    Some(next) => t = next,
                    None => return t,
                },
                _ => return t,
            }
        }
        t
    }

    /// Hole `h` meets `other`: filled by it if open, else what fills it must
    /// fit (`got_side`: the hole is the value's side). `never` fills
    /// nothing.
    pub(crate) fn fill_hole(&mut self, h: u32, other: &Ty, got_side: bool) -> bool {
        let other = self.follow(other);
        match self.holes.get(h as usize).cloned().flatten() {
            Some(bound) => {
                if got_side {
                    self.fits(&bound, &other)
                } else {
                    self.fits(&other, &bound)
                }
            }
            None => {
                if matches!(other, Ty::Never) || other == Ty::Hole(h) {
                    return true;
                }
                // No hole may contain itself: `Option[T]` can't be `T`.
                if self.occurs(h, &other) {
                    return false;
                }
                // A type argument is a type, not a value: `Option.Some(v: 3)`
                // holds an `i64`, not the size 3.
                self.holes[h as usize] = Some(crate::generics::without_values(&other));
                true
            }
        }
    }

    /// True if hole `h` appears in `ty`, through the holes filled so far.
    fn occurs(&self, h: u32, ty: &Ty) -> bool {
        let mut work = vec![ty.clone()];
        let mut steps = 0usize;
        while let Some(t) = work.pop() {
            steps += 1;
            if steps > 1_000_000 {
                return true;
            }
            match t {
                Ty::Hole(x) if x == h => return true,
                Ty::Hole(x) => {
                    if let Some(Some(next)) = self.holes.get(x as usize) {
                        work.push(next.clone());
                    }
                }
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => work.extend(args),
                _ => {}
            }
        }
        false
    }

    /// `ty` with each filled hole replaced by what fills it; open holes
    /// stay. Cheap for a type without type arguments.
    pub(crate) fn resolve_holes(&self, ty: Ty) -> Ty {
        match ty {
            Ty::Hole(_) => match self.follow(&ty) {
                Ty::Hole(h) => Ty::Hole(h),
                filled => self.resolve_holes(filled),
            },
            // Direct matches, not `map_type_args`: a type nested 255 deep
            // walks here, one frame per level.
            Ty::Enum { def, args } if !args.is_empty() => Ty::Enum {
                def,
                args: args.into_iter().map(|a| self.resolve_holes(a)).collect(),
            },
            Ty::Struct { def, dims, args } if !args.is_empty() => Ty::Struct {
                def,
                dims,
                args: args.into_iter().map(|a| self.resolve_holes(a)).collect(),
            },
            Ty::List { args } => Ty::List {
                args: args.into_iter().map(|a| self.resolve_holes(a)).collect(),
            },
            Ty::Map { args } => Ty::Map {
                args: args.into_iter().map(|a| self.resolve_holes(a)).collect(),
            },
            other => other,
        }
    }

    /// True if `ty` holds a hole nothing has filled.
    pub(crate) fn has_open_hole(&self, ty: &Ty) -> bool {
        let mut work = vec![ty.clone()];
        while let Some(t) = work.pop() {
            match self.resolve_holes(t) {
                Ty::Hole(_) => return true,
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => work.extend(args),
                _ => {}
            }
        }
        false
    }

    /// Fills every open hole in `ty` with the unknown type.
    pub(crate) fn holes_unknown(&mut self, ty: &Ty) {
        self.fill_open_holes(ty, &Ty::Unknown);
    }

    /// Fills every open hole in `ty` with `with`.
    pub(crate) fn fill_open_holes(&mut self, ty: &Ty, with: &Ty) {
        let mut work = vec![ty.clone()];
        while let Some(t) = work.pop() {
            match t {
                Ty::Hole(x) => match self.holes.get(x as usize).cloned() {
                    Some(Some(next)) => work.push(next),
                    Some(None) => self.holes[x as usize] = Some(with.clone()),
                    None => {}
                },
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => work.extend(args),
                _ => {}
            }
        }
    }

    /// The first hole in `ty` nothing has filled, in its arguments' order.
    pub(crate) fn first_open_hole(&self, ty: &Ty) -> Option<u32> {
        let mut work = vec![ty.clone()];
        while let Some(t) = work.pop() {
            match self.resolve_holes(t) {
                Ty::Hole(h) => return Some(h),
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => {
                    work.extend(args.into_iter().rev());
                }
                _ => {}
            }
        }
        None
    }

    /// Reports each hole nothing fixed (decision 171), once, at the value
    /// that left it open, with the hint to annotate it.
    #[inline(never)]
    fn report_open_holes(&mut self) {
        let mut reported: Vec<u32> = Vec::new();
        for h in 0..self.holes.len() {
            let t = self.follow(&Ty::Hole(u32::try_from(h).unwrap_or(u32::MAX)));
            if !matches!(t, Ty::Hole(_)) {
                continue;
            }
            // Reported with the hole it goes with (reporting fills a hole).
            if let Some(other) = self.hole_with.get(&u32::try_from(h).unwrap_or(u32::MAX)) {
                if reported.contains(other) {
                    continue;
                }
            }
            reported.push(u32::try_from(h).unwrap_or(u32::MAX));
            let (at, what, example) = self.hole_origins[h].clone();
            self.error(
                CheckErrorKind::CannotInfer,
                at,
                format!("nothing here says what {what} is"),
                None,
                Some(format!("annotate the value, as in `let x: {example} = …`")),
            );
            if let Ty::Hole(open) = t {
                self.holes[open as usize] = Some(Ty::Error);
            }
        }
    }

    /// True if two shapes are the same, as far as is known.
    pub(crate) fn shapes_fit(&self, a: &Shape, b: &Shape) -> bool {
        let unknown = a.rest == Some(Rest::Unknown) || b.rest == Some(Rest::Unknown);
        if unknown {
            let heads = a
                .prefix
                .iter()
                .zip(&b.prefix)
                .all(|(x, y)| self.dim_eq(x, y));
            let tails = a
                .known_tail()
                .iter()
                .rev()
                .zip(b.known_tail().iter().rev())
                .all(|(x, y)| self.dim_eq(x, y));
            return heads && tails;
        }
        a.rest == b.rest
            && a.prefix.len() == b.prefix.len()
            && a.suffix.len() == b.suffix.len()
            && a.prefix
                .iter()
                .zip(&b.prefix)
                .all(|(x, y)| self.dim_eq(x, y))
            && a.suffix
                .iter()
                .zip(&b.suffix)
                .all(|(x, y)| self.dim_eq(x, y))
    }

    /// True if two sizes are equal, as far as is known: written the same way,
    /// or the same once constants are replaced by their values. An unknown size,
    /// or one still waiting for a call to bind it, equals anything.
    pub(crate) fn dim_eq(&self, a: &Dim, b: &Dim) -> bool {
        let (Dim::Known(p), Dim::Known(q)) = (a, b) else {
            return true;
        };
        if p == q {
            return true;
        }
        if p.atoms()
            .chain(q.atoms())
            .any(|x| matches!(x, Atom::Fresh(_)))
        {
            return true;
        }
        let values = &self.const_values;
        let mut fold = |atom: Atom| match atom {
            Atom::Name(d) => values.get(&d).map(|&n| Poly::constant(n)),
            Atom::Fresh(_) => None,
        };
        match (p.substitute(&mut fold), q.substitute(&mut fold)) {
            (Ok(p), Ok(q)) => p == q,
            _ => true,
        }
    }

    // ----- Written types -----

    /// The type a written type stands for.
    pub(crate) fn ty_of(&mut self, ty: &Type<'a>) -> Ty {
        match &ty.kind {
            TypeKind::Qualified(qualified) => self.ty_of(&qualified.ty),
            // `_`: a type not written down, checked when the program runs
            // (decision 126).
            TypeKind::Named("_") => Ty::Unknown,
            TypeKind::Named(_) => match self.use_def(ty.span) {
                Some(def) => self.named_ty(def, Vec::new(), Vec::new()),
                None => Ty::Error,
            },
            TypeKind::Applied { name, args } => match self.use_def(name.span) {
                Some(def) => self.applied_ty(def, args, ty.span),
                None => Ty::Error,
            },
            TypeKind::Tensor {
                elem,
                elem_span,
                dims,
            } => {
                let dtype = match elem {
                    Elem::Known(e) => Dt::Known(*e),
                    Elem::Var(_) => match self.use_def(*elem_span) {
                        Some(def) if matches!(self.kind(def), DefKind::DtypeVar { .. }) => {
                            Dt::Param(def)
                        }
                        _ => Dt::Unknown,
                    },
                    Elem::Any => Dt::Unknown,
                };
                let shape = match dims {
                    None => Shape::unknown(),
                    Some(dims) => self.shape_of(dims),
                };
                Ty::tensor(dtype, shape)
            }
            TypeKind::Error => Ty::Error,
        }
    }

    /// The type a declaration names, with struct dimensions if given.
    /// `Name[…]`: a struct's dimensions, then its or an enum's type
    /// arguments, each read by the declaration's parameter at its place
    /// (Stage G3a); the declaration's bounds are checked against them
    /// (decision 173).
    #[inline(never)]
    fn applied_ty(&mut self, def: DefId, args: &[efe_parser::TypeArg<'a>], at: Span) -> Ty {
        use efe_parser::TypeArg;
        let n_dims = match self.kind(def) {
            DefKind::Struct => self.structs.get(&def).map_or(0, |s| s.dims.len()),
            _ => 0,
        };
        let mut dims = Vec::new();
        let mut types = Vec::new();
        for (i, arg) in args.iter().enumerate() {
            if i < n_dims {
                dims.push(match arg {
                    TypeArg::Dim(d) => self.dim_of(d),
                    TypeArg::Type(_) => Dim::Unknown,
                });
                continue;
            }
            types.push(match arg {
                TypeArg::Type(t) => self.ty_of(t),
                TypeArg::Dim(d) => match &d.kind {
                    DimKind::Named(_) => match self.use_def(d.span) {
                        Some(td) => self.named_ty(td, Vec::new(), Vec::new()),
                        None => Ty::Error,
                    },
                    _ => Ty::Unknown,
                },
            });
        }
        let ty = self.named_ty(def, dims, types);
        self.check_bounds_of(&ty, at);
        ty
    }

    fn named_ty(&mut self, def: DefId, dims: Vec<Dim>, args: Vec<Ty>) -> Ty {
        let d = self.res.def(def);
        match d.kind {
            DefKind::BuiltinType if d.name == "str" => Ty::Str,
            // `list[T]`; `list` alone has an unknown element type.
            DefKind::BuiltinType if d.name == "list" => {
                Ty::list(args.into_iter().next().unwrap_or(Ty::Unknown))
            }
            // `map[K, V]`; `map` alone has unknown key and value types.
            DefKind::BuiltinType if d.name == "map" => {
                let mut a = args.into_iter();
                Ty::map(
                    a.next().unwrap_or(Ty::Unknown),
                    a.next().unwrap_or(Ty::Unknown),
                )
            }
            DefKind::BuiltinType => match ElemType::from_name(d.name) {
                Some(e) => Ty::scalar(Dt::Known(e)),
                None => Ty::Error,
            },
            DefKind::DtypeVar { .. } => Ty::scalar(Dt::Param(def)),
            DefKind::TypeVar { .. } => Ty::Param(def),
            DefKind::Struct => {
                let (n, t) = self
                    .structs
                    .get(&def)
                    .map_or((0, 0), |s| (s.dims.len(), s.type_params.len()));
                let dims = if dims.len() == n {
                    dims
                } else {
                    vec![Dim::Unknown; n]
                };
                Ty::Struct {
                    def,
                    dims,
                    args: pad_args(args, t),
                }
            }
            DefKind::Layer => Ty::Layer { def, own: false },
            DefKind::Enum => {
                let t = self.enums.get(&def).map_or(0, |e| e.type_params.len());
                Ty::Enum {
                    def,
                    args: pad_args(args, t),
                }
            }
            _ => Ty::Error,
        }
    }

    fn shape_of(&mut self, dims: &[AstDim<'a>]) -> Shape {
        let mut shape = Shape::default();
        for d in dims {
            if let DimKind::Rest(name) = &d.kind {
                let rest = name
                    .and_then(|n| self.use_def(n.span))
                    .filter(|&def| matches!(self.kind(def), DefKind::RankVar { .. }))
                    .map_or(Rest::Unknown, Rest::Param);
                shape.rest = Some(rest);
            } else {
                let dim = self.dim_of(d);
                if shape.rest.is_some() {
                    shape.suffix.push(dim);
                } else {
                    shape.prefix.push(dim);
                }
            }
        }
        shape
    }

    /// A written dimension's size. Arithmetic is evaluated with a work list,
    /// not recursion: a dimension tree may be about 1024 levels deep.
    pub(crate) fn dim_of(&mut self, dim: &AstDim<'a>) -> Dim {
        let mut work: Vec<(&AstDim<'a>, bool)> = vec![(dim, false)];
        let mut values: Vec<Option<Poly>> = Vec::new();
        let mut failed = false;
        while let Some((node, done)) = work.pop() {
            match &node.kind {
                DimKind::Binary { op, lhs, rhs } => {
                    if done {
                        let r = values.pop().flatten();
                        let l = values.pop().flatten();
                        let v = match (l, r) {
                            (Some(l), Some(r)) if !failed => {
                                let result = match op {
                                    DimOp::Add => l.add(&r),
                                    DimOp::Sub => l.sub(&r),
                                    DimOp::Mul => l.mul(&r),
                                };
                                match result {
                                    Ok(p) => Some(p),
                                    Err(e) => {
                                        failed = true;
                                        self.dim_error(e, node.span);
                                        None
                                    }
                                }
                            }
                            _ => None,
                        };
                        values.push(v);
                    } else {
                        work.push((node, true));
                        work.push((rhs, false));
                        work.push((lhs, false));
                    }
                }
                DimKind::Named(_) => {
                    let v = self
                        .use_def(node.span)
                        .filter(|&def| {
                            matches!(self.kind(def), DefKind::DimVar { .. } | DefKind::Const)
                        })
                        .map(|def| Poly::atom(Atom::Name(def)));
                    values.push(v);
                }
                DimKind::Fixed(digits) => {
                    let v = parse_int(digits).map(Poly::constant);
                    if v.is_none() {
                        failed = true;
                        self.dim_error(DimError::Overflow, node.span);
                    }
                    values.push(v);
                }
                DimKind::Unknown | DimKind::Rest(_) => values.push(None),
            }
        }
        match values.pop().flatten() {
            Some(p) => Dim::Known(p),
            None => Dim::Unknown,
        }
    }

    pub(crate) fn dim_error(&mut self, e: DimError, span: Span) {
        let message = match e {
            DimError::Overflow => "this size doesn't fit in 64 bits",
            DimError::TooComplex => {
                "this size is too complex to compare: it has more than 64 terms"
            }
        };
        self.error(
            CheckErrorKind::DimTooComplex,
            span,
            message.to_owned(),
            None,
            Some("name part of it with a constant".to_owned()),
        );
    }

    // ----- Errors and display -----

    pub(crate) fn error(
        &mut self,
        kind: CheckErrorKind,
        span: Span,
        message: String,
        label: Option<String>,
        hint: Option<String>,
    ) {
        let (line, col) = self.position(span);
        self.errors.push(CheckError {
            kind,
            message,
            span,
            line,
            col,
            label,
            hint,
        });
    }

    /// True if the source at `span` is a number written out, signed or not.
    fn is_number(&self, span: Span) -> bool {
        let text = self.text(span);
        text.trim_start_matches('-')
            .starts_with(|c: char| c.is_ascii_digit())
            && efe_lexer::lex(text).tokens.len() <= 3
    }

    /// Records the type of the expression at `span`.
    pub(crate) fn record(&mut self, span: Span, ty: &Ty) {
        self.types.push((span, ty.clone()));
    }

    /// `ty` with solved element types filled in; with `default`, open ones take
    /// their defaults.
    pub(crate) fn zonk(&mut self, ty: &Ty, default: bool) -> Ty {
        match ty {
            Ty::Hole(_) => match self.follow(ty) {
                Ty::Hole(h) => Ty::Hole(h),
                filled => self.zonk(&filled, default),
            },
            // Direct matches, as in `resolve_holes`.
            Ty::Enum { def, args } => Ty::Enum {
                def: *def,
                args: args.iter().map(|a| self.zonk(a, default)).collect(),
            },
            Ty::Struct { def, dims, args } => Ty::Struct {
                def: *def,
                dims: dims.clone(),
                args: args.iter().map(|a| self.zonk(a, default)).collect(),
            },
            Ty::List { args } => Ty::List {
                args: args.iter().map(|a| self.zonk(a, default)).collect(),
            },
            Ty::Map { args } => Ty::Map {
                args: args.iter().map(|a| self.zonk(a, default)).collect(),
            },
            Ty::Tensor(t) => {
                let dtype = if default {
                    self.infer.default_dt(t.dtype)
                } else {
                    self.infer.resolve(t.dtype)
                };
                Ty::from_tensor(TensorTy {
                    dtype,
                    shape: t.shape.clone(),
                    value: t.value.clone(),
                })
            }
            other => other.clone(),
        }
    }

    /// The text of `ty` for a message.
    pub(crate) fn show(&mut self, ty: &Ty) -> String {
        let ty = self.zonk(ty, false);
        let mut kinds = HashMap::new();
        // Every element type still being inferred, type arguments' included
        // (`Option[{float}]`).
        let mut work = vec![&ty];
        while let Some(t) = work.pop() {
            match t {
                Ty::Tensor(t) => {
                    if let Dt::Var(v) = t.dtype {
                        if let Some(k) = self.infer.kind(t.dtype) {
                            kinds.insert(v, k);
                        }
                    }
                }
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => work.extend(args),
                _ => {}
            }
        }
        let names = Namer {
            res: self.res,
            kinds: &kinds,
        };
        let mut out = String::new();
        write_ty(&mut out, &ty, &names);
        out
    }

    /// The text of an element type for a message.
    pub(crate) fn show_dt(&mut self, dt: Dt) -> String {
        self.show(&Ty::scalar(dt))
    }

    /// A namer for sizes and shapes in messages.
    pub(crate) fn namer(&self) -> Namer<'_, 'a> {
        Namer {
            res: self.res,
            kinds: &EMPTY,
        }
    }
}

static EMPTY: std::sync::LazyLock<HashMap<u32, Kind>> = std::sync::LazyLock::new(HashMap::new);

/// Names declarations from the resolver, and open variables by their kind.
pub(crate) struct Namer<'x, 'a> {
    pub(crate) res: &'x ResolveOutput<'a>,
    pub(crate) kinds: &'x HashMap<u32, Kind>,
}

impl Names for Namer<'_, '_> {
    fn def_name(&self, def: DefId) -> String {
        self.res
            .defs
            .get(def.0 as usize)
            .map_or_else(|| "?".to_owned(), |d| d.name.to_owned())
    }

    fn var_text(&self, var: u32) -> String {
        match self.kinds.get(&var) {
            Some(Kind::Number | Kind::Int) => "{integer}".to_owned(),
            Some(Kind::Float) => "{float}".to_owned(),
            _ => "_".to_owned(),
        }
    }
}

/// The annotated type, keeping the value's known size: `let n: i64 = T;`
/// still knows `n` is `T`.
fn keep_value(expected: &Ty, got: &Ty) -> Ty {
    match (expected, got) {
        (Ty::Tensor(e), Ty::Tensor(g)) if e.shape.is_scalar() => Ty::from_tensor(TensorTy {
            dtype: e.dtype,
            shape: e.shape.clone(),
            value: g.value.clone(),
        }),
        _ => expected.clone(),
    }
}

/// Parses an integer literal's digits (`1_024`). `None` if it doesn't fit.
pub(crate) fn parse_int(digits: &str) -> Option<i64> {
    efe_lexer::int_value(digits).and_then(|v| i64::try_from(v).ok())
}

/// The sizes, rests and dtypes a parameter of type `ty` lets a call bind.
fn collect_bindable(
    ty: &Ty,
    atoms: &mut Vec<Atom>,
    rests: &mut Vec<DefId>,
    dtypes: &mut Vec<DefId>,
) {
    match ty {
        Ty::Tensor(t) => {
            if let Dt::Param(d) = t.dtype {
                dtypes.push(d);
            }
            if let Some(Rest::Param(d)) = t.shape.rest {
                rests.push(d);
            }
            for dim in t.shape.prefix.iter().chain(&t.shape.suffix) {
                if let Some(atom) = dim.poly().and_then(Poly::as_atom) {
                    atoms.push(atom);
                }
            }
        }
        Ty::Struct { dims, .. } => {
            for dim in dims {
                if let Some(atom) = dim.poly().and_then(Poly::as_atom) {
                    atoms.push(atom);
                }
            }
        }
        _ => {}
    }
}

/// The span of every name in `expr`, with a work list.
pub(crate) fn names_in(expr: &Expr<'_>, out: &mut Vec<Span>) {
    let mut work = vec![expr];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::Name(_) => out.push(e.span),
            ExprKind::Lit(_) | ExprKind::Error => {}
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
            ExprKind::Range { start, end } => {
                work.extend(start.iter().map(|b| &**b));
                work.extend(end.iter().map(|b| &**b));
            }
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
            ExprKind::If(if_expr) => {
                work.push(&if_expr.cond);
                block_exprs(&if_expr.then_block, &mut work);
                work.extend(if_expr.else_branch.iter());
            }
            ExprKind::Block(block) => block_exprs(block, &mut work),
            ExprKind::Interp(parts) => work.extend(hole_exprs(parts)),
            ExprKind::Match(m) => {
                work.push(&m.scrutinee);
                work.extend(m.arms.iter().map(|a| &a.body));
            }
        }
    }
}

/// The expressions of an interpolated string's holes.
pub(crate) fn hole_exprs<'e, 'a>(
    parts: &'e [efe_parser::InterpPart<'a>],
) -> impl Iterator<Item = &'e Expr<'a>> {
    parts.iter().filter_map(|p| match p {
        efe_parser::InterpPart::Hole { expr, .. } => Some(expr),
        efe_parser::InterpPart::Text { .. } => None,
    })
}

fn block_exprs<'e, 'a>(block: &'e Block<'a>, work: &mut Vec<&'e Expr<'a>>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Let { value, .. } => work.push(value),
            StmtKind::Assign { target, value } => {
                work.push(target);
                work.push(value);
            }
            StmtKind::Return(v) => work.extend(v.iter()),
            StmtKind::Expr(e) => work.push(e),
            StmtKind::For { iter, body, .. } => {
                work.push(iter);
                block_exprs(body, work);
            }
            StmtKind::While { cond, body } => {
                work.push(cond);
                block_exprs(body, work);
            }
            StmtKind::Error => {}
        }
    }
    work.extend(block.tail.iter().map(|t| &**t));
}

/// The spans of the names in a written type's dimensions (constants used as
/// sizes).
fn spans_in_type(ty: &Type<'_>, out: &mut Vec<Span>) {
    let dims: Vec<&AstDim<'_>> = match &ty.kind {
        TypeKind::Tensor { dims: Some(d), .. } => d.iter().collect(),
        TypeKind::Applied { args, .. } => args
            .iter()
            .filter_map(|a| match a {
                efe_parser::TypeArg::Dim(d) => Some(d),
                efe_parser::TypeArg::Type(_) => None,
            })
            .collect(),
        _ => return,
    };
    let mut work: Vec<&AstDim<'_>> = dims;
    while let Some(d) = work.pop() {
        match &d.kind {
            DimKind::Named(_) => out.push(d.span),
            DimKind::Binary { lhs, rhs, .. } => {
                work.push(lhs);
                work.push(rhs);
            }
            _ => {}
        }
    }
}

/// `bool` as a scalar type.
pub(crate) fn bool_scalar() -> Ty {
    Ty::scalar(Dt::Known(bool_ty()))
}

/// A numeric literal, with a `-` written right before it folded in.
struct IntLit<'a> {
    /// The literal itself, whose type the table holds.
    lit: Span,
    /// What an error points at: the literal, or the `-` and the literal.
    at: Span,
    /// Its digits, `_` separators included.
    digits: &'a str,
    /// True for `-` right before it.
    negative: bool,
    /// True for a float literal (`2.5`, `1e9`), false for an integer.
    float: bool,
}

/// The smallest and largest value of an integer dtype.
pub(crate) fn int_range(d: efe_parser::Dtype) -> (i128, i128) {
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
        // Not integers: never asked.
        _ => (i128::MIN, i128::MAX),
    }
}

/// Every numeric literal in `expr`, with a work list (an expression tree may
/// be about 1024 levels deep).
fn int_literals<'a>(expr: &Expr<'a>, out: &mut Vec<IntLit<'a>>) {
    let mut work = vec![expr];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::Lit(Lit::Int { digits, .. } | Lit::Float { digits, .. }) => {
                out.push(IntLit {
                    lit: e.span,
                    at: e.span,
                    digits,
                    negative: false,
                    float: matches!(e.kind, ExprKind::Lit(Lit::Float { .. })),
                });
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => match &operand.kind {
                ExprKind::Lit(Lit::Int { digits, .. } | Lit::Float { digits, .. }) => {
                    out.push(IntLit {
                        lit: operand.span,
                        at: e.span,
                        digits,
                        negative: true,
                        float: matches!(operand.kind, ExprKind::Lit(Lit::Float { .. })),
                    });
                }
                _ => work.push(operand),
            },
            ExprKind::Name(_) | ExprKind::Lit(_) | ExprKind::Error => {}
            ExprKind::Array(items) => work.extend(items),
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    work.push(k);
                    work.push(v);
                }
            }
            ExprKind::Paren(inner) | ExprKind::Unary { operand: inner, .. } => work.push(inner),
            ExprKind::Binary { lhs, rhs, .. } => {
                work.push(lhs);
                work.push(rhs);
            }
            ExprKind::Range { start, end } => {
                work.extend(start.iter().map(|b| &**b));
                work.extend(end.iter().map(|b| &**b));
            }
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
            ExprKind::If(if_expr) => {
                work.push(&if_expr.cond);
                block_exprs(&if_expr.then_block, &mut work);
                work.extend(if_expr.else_branch.iter());
            }
            ExprKind::Interp(parts) => work.extend(hole_exprs(parts)),
            ExprKind::Block(block) => block_exprs(block, &mut work),
            ExprKind::Match(m) => {
                work.push(&m.scrutinee);
                work.extend(m.arms.iter().map(|a| &a.body));
            }
        }
    }
}

/// Every numeric literal in a block.
fn block_literals<'a>(block: &Block<'a>, out: &mut Vec<IntLit<'a>>) {
    let mut work = Vec::new();
    block_exprs(block, &mut work);
    for e in work {
        int_literals(e, out);
    }
}

/// True if a dimension is exactly the size `d`.
fn is_bare(dim: &Dim, d: DefId) -> bool {
    dim.poly().and_then(Poly::as_atom) == Some(Atom::Name(d))
}

/// Every dimension a type names: a tensor's, or a struct's arguments.
fn ty_dims(ty: &Ty) -> Vec<Dim> {
    match ty {
        Ty::Tensor(t) => t
            .shape
            .prefix
            .iter()
            .chain(&t.shape.suffix)
            .cloned()
            .collect(),
        Ty::Struct { dims, .. } => dims.clone(),
        _ => Vec::new(),
    }
}

/// True if the decimal `digits` (no sign, no `_`) rounds past the largest
/// finite value of float type `d`: rounded once from its exact value, as the
/// interpreter rounds it (decision 246).
fn float_overflows(digits: &str, d: efe_parser::Dtype) -> bool {
    crate::decimal::round(digits, d) == Some(crate::decimal::Rounded::TooLarge)
}

/// True if the `f64` value `v`, a constant's value, rounds past the largest
/// finite value of float type `d` when the program converts it (decision
/// 137). An adapted constant is an `f64` first and is converted from there, so
/// this looks at its value, where [`float_overflows`] looks at a literal's
/// digits (decision 247).
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn value_overflows(v: f64, d: efe_parser::Dtype) -> bool {
    use efe_parser::Dtype as D;
    match d {
        D::F32 => v.is_finite() && (v as f32).is_infinite(),
        D::F64 => false,
        _ => narrow_overflows(v, d),
    }
}

/// For a narrow float type `d`: true if `v` lies past the halfway point
/// between `d`'s largest finite value and the next one up, or on it when
/// the tie goes to the even one and that is the next one up. `f8e4m3`'s 448
/// is itself even.
fn narrow_overflows(v: f64, d: efe_parser::Dtype) -> bool {
    use efe_parser::Dtype as D;
    let (halfway, tie_overflows) = match d {
        // 65504 + 32 / 2; its last mantissa bit is odd.
        D::F16 => (65_520.0, true),
        // (2 - 2^-7) * 2^127 + 2^119 = (2 - 2^-8) * 2^127; odd.
        D::Bf16 => ((2.0 - 2f64.powi(-8)) * 2f64.powi(127), true),
        // 57344 + 8192 / 2; odd.
        D::F8E5M2 => (61_440.0, true),
        // 448 + 32 / 2; 448's mantissa (110) is even.
        D::F8E4M3 => (464.0, false),
        _ => return false,
    };
    let v = v.abs();
    v > halfway || (v == halfway && tie_overflows)
}

/// The largest finite value of float type `d`, as written in a message.
fn largest_finite(d: efe_parser::Dtype) -> &'static str {
    use efe_parser::Dtype as D;
    match d {
        D::F16 => "65504",
        D::Bf16 => "3.3895314e38",
        D::F32 => "3.4028235e38",
        D::F64 => "1.7976931348623157e308",
        D::F8E5M2 => "57344",
        D::F8E4M3 => "448",
        _ => "?",
    }
}

/// True if `ty`, a weak literal's type after defaults, is an integer type:
/// the literal is an integer that no context made a float.
fn weak_int(ty: Option<&Ty>) -> bool {
    matches!(ty, Some(Ty::Tensor(t)) if matches!(t.dtype, Dt::Known(e) if is_int(e)))
}

/// A float for a message: plain unless that is long (`0.5`, `70000.5`,
/// `1e39`).
fn show_float(v: f64) -> String {
    let plain = format!("{v}");
    if plain.len() > 16 {
        format!("{v:e}")
    } else {
        plain
    }
}

/// `args`, or as many unknown type arguments as the declaration has when
/// they weren't all written (`Option` alone).
fn pad_args(args: Vec<Ty>, n: usize) -> Vec<Ty> {
    if args.len() == n {
        args
    } else {
        vec![Ty::Unknown; n]
    }
}

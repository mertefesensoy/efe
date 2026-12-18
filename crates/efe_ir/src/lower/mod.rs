//! Lowering a checked file to a [`Module`].
//!
//! [`Cx`] holds what every function's lowering reads: the tree, the
//! resolver's and checker's output, and the module's layouts and ids, all
//! assigned before any body is lowered so that items can refer to each other
//! in any order. [`func`] lowers one function at a time.

mod expr;
mod func;
mod layer;

use std::collections::{HashMap, HashSet};

use efe_check::CheckOutput;
use efe_check::ty::Ty;
use efe_parser::{
    ConstDecl, Expr, File, FnDecl, Ident, ItemKind, LayerDecl, MemberKind, Span, StructDecl, Type,
};
use efe_resolve::{DefId, DefKind, ResolveOutput, Role};

use crate::ir::{
    DefInfo, EnumLayout, FieldLayout, FnKind, FuncId, Function, Global, GlobalId, LayerLayout,
    MemberLayout, MemberRole, Module, StructLayout, VariantLayout,
};
use crate::types;

/// Lowers a checked file. See [`crate::lower`].
pub(crate) fn lower_file<'a>(
    src: &'a str,
    file: &File<'a>,
    res: &ResolveOutput<'a>,
    checked: &CheckOutput,
) -> Module {
    let cx = Cx::new(src, file, res, checked);
    let mut functions: Vec<Option<Function>> = vec![None; cx.plan.len()];
    for (i, job) in cx.plan.iter().enumerate() {
        functions[i] = Some(match job {
            Job::Fn { decl, def, span } => {
                func::lower_fn(&cx, decl, FnKind::Item(*def), None, *span)
            }
            Job::Method {
                decl,
                def,
                layer,
                span,
            } => func::lower_fn(
                &cx,
                decl,
                FnKind::Method {
                    layer: *layer,
                    def: *def,
                },
                Some(*layer),
                *span,
            ),
            Job::Init {
                layer,
                member,
                init,
                span,
            } => func::lower_init(&cx, *layer, *member, init, *span),
            Job::Global { decl, def, span } => func::lower_global(&cx, decl, *def, *span),
        });
    }
    let functions = functions.into_iter().flatten().collect();
    let main = cx.plan.iter().position(|job| match job {
        Job::Fn { decl, .. } => decl.name.name == "main",
        _ => false,
    });
    Module {
        functions,
        globals: cx.globals.clone(),
        structs: cx.structs.clone(),
        enums: cx.enums.clone(),
        layers: cx.layers.clone(),
        defs: res
            .defs
            .iter()
            .map(|d| DefInfo {
                name: d.name.to_owned(),
                kind: d.kind,
            })
            .collect(),
        main: main.and_then(|i| u32::try_from(i).ok()).map(FuncId),
        source_len: src.len(),
    }
}

/// One function to lower, in module order.
enum Job<'s, 'a> {
    Fn {
        decl: &'s FnDecl<'a>,
        def: DefId,
        span: Span,
    },
    Method {
        decl: &'s FnDecl<'a>,
        def: DefId,
        layer: DefId,
        span: Span,
    },
    Init {
        layer: DefId,
        member: u32,
        init: &'s Expr<'a>,
        span: Span,
    },
    Global {
        decl: &'s ConstDecl<'a>,
        def: DefId,
        span: Span,
    },
}

/// What every function's lowering reads.
pub(crate) struct Cx<'s, 'a> {
    pub(crate) res: &'s ResolveOutput<'a>,
    pub(crate) checked: &'s CheckOutput,
    /// Declarations by the start of their name.
    def_at: HashMap<usize, DefId>,
    /// The functions to lower, in module order; a [`FuncId`] indexes it.
    plan: Vec<Job<'s, 'a>>,
    /// Top-level functions and methods.
    pub(crate) fn_ids: HashMap<DefId, FuncId>,
    pub(crate) fn_decls: HashMap<DefId, &'s FnDecl<'a>>,
    pub(crate) structs: Vec<StructLayout>,
    pub(crate) enums: Vec<EnumLayout>,
    pub(crate) layers: Vec<LayerLayout>,
    pub(crate) globals: Vec<Global>,
    pub(crate) global_ids: HashMap<DefId, GlobalId>,
    pub(crate) untyped: HashSet<DefId>,
    /// The adaptive locals: each typed use is an `adapt` (decision 128).
    pub(crate) adaptive: HashSet<DefId>,
    /// The layer sizes each initializer reads: its parameters.
    pub(crate) init_dims: HashMap<(DefId, u32), Vec<DefId>>,
    /// The dimension, rank and element-type variables each item declares.
    pub(crate) vars: HashMap<DefId, Vec<DefId>>,
    /// Each standard-library function's parameter names.
    pub(crate) lib_params: HashMap<&'static str, Vec<&'static str>>,
}

impl<'s, 'a> Cx<'s, 'a> {
    fn new(
        src: &'a str,
        file: &'s File<'a>,
        res: &'s ResolveOutput<'a>,
        checked: &'s CheckOutput,
    ) -> Self {
        let def_at = res
            .defs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let span = d.span?;
                Some((span.start, DefId(u32::try_from(i).ok()?)))
            })
            .collect();
        let mut vars: HashMap<DefId, Vec<DefId>> = HashMap::new();
        for (i, d) in res.defs.iter().enumerate() {
            let owner = match d.kind {
                DefKind::DimVar { owner }
                | DefKind::RankVar { owner }
                | DefKind::DtypeVar { owner } => owner,
                _ => continue,
            };
            if let Ok(i) = u32::try_from(i) {
                vars.entry(owner).or_default().push(DefId(i));
            }
        }
        let lib = efe_resolve::library::library();
        let mut lib_params = HashMap::new();
        for item in &lib.parsed.file.items {
            if let ItemKind::Fn(f) = &item.kind {
                lib_params.insert(f.name.name, f.params.iter().map(|p| p.name.name).collect());
            }
        }
        let _ = src;
        let mut cx = Self {
            res,
            checked,
            def_at,
            plan: Vec::new(),
            fn_ids: HashMap::new(),
            fn_decls: HashMap::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            layers: Vec::new(),
            globals: Vec::new(),
            global_ids: HashMap::new(),
            untyped: checked.untyped_constants.iter().copied().collect(),
            adaptive: checked.adaptive_locals.iter().copied().collect(),
            init_dims: HashMap::new(),
            vars,
            lib_params,
        };
        cx.structs(file);
        cx.enums(file);
        cx.plan_items(file);
        cx.order_globals(file);
        cx
    }

    // ----- Lookups -----

    /// The declaration whose name is `ident`.
    pub(crate) fn def_of(&self, ident: Ident<'a>) -> Option<DefId> {
        self.def_at.get(&ident.span.start).copied()
    }

    /// What the name at `span` refers to.
    pub(crate) fn use_def(&self, span: Span) -> Option<DefId> {
        self.res.use_at(span).map(|u| u.def)
    }

    /// The kind of declaration `def`.
    pub(crate) fn kind(&self, def: DefId) -> DefKind {
        self.res.def(def).kind
    }

    /// The name of declaration `def`.
    pub(crate) fn name(&self, def: DefId) -> &'a str {
        self.res.def(def).name
    }

    /// The type the checker gave the expression at `span`; a weak value
    /// (one no context determined, as `300` in `u * 300`) has a weak element
    /// type of its kind, `{integer}` or `{float}`, which takes the type it
    /// meets when the program runs (C4, decision 136).
    pub(crate) fn ty_at(&self, span: Span) -> Ty {
        let ty = self.raw_ty_at(span);
        match &ty {
            Ty::Tensor(t) if self.checked.is_weak(span) => {
                Ty::from_tensor(efe_check::ty::TensorTy {
                    dtype: weak_dt(t.dtype),
                    shape: t.shape.clone(),
                    value: t.value.clone(),
                })
            }
            _ => ty,
        }
    }

    /// The type in the checker's table, with its default for a weak value.
    pub(crate) fn raw_ty_at(&self, span: Span) -> Ty {
        self.checked.type_at(span).cloned().unwrap_or(Ty::Unknown)
    }

    /// The type a written annotation stands for.
    pub(crate) fn annotation(&self, ty: &Type<'a>) -> Ty {
        let structs = &self.structs;
        let dims = |def: DefId| {
            structs
                .iter()
                .find(|s| s.def == def)
                .map_or(0, |s| s.dims.len())
        };
        types::annotation(ty, self.res, &dims)
    }

    /// The layout of struct `def`.
    pub(crate) fn struct_layout(&self, def: DefId) -> Option<&StructLayout> {
        self.structs.iter().find(|s| s.def == def)
    }

    /// The layout of layer `def`.
    pub(crate) fn layer_layout(&self, def: DefId) -> Option<&LayerLayout> {
        self.layers.iter().find(|l| l.def == def)
    }

    /// The name and type of field (or member) `index` of a value of type
    /// `base`: a struct's field with its sizes filled in, or a layer's
    /// member (its sizes unknown from outside the layer).
    pub(crate) fn field_info(&self, base: &Ty, index: u32) -> Option<(String, Ty)> {
        match base {
            Ty::Struct { def, dims } => {
                let s = self.struct_layout(*def)?;
                let f = s.fields.get(index as usize)?;
                Some((f.name.clone(), types::instantiate(&f.ty, &s.dims, dims)))
            }
            Ty::Layer { def, own } => {
                let l = self.layer_layout(*def)?;
                let m = l.members.get(index as usize)?;
                let ty = if *own {
                    m.ty.clone()
                } else {
                    types::forget(&m.ty, &l.dims)
                };
                Some((m.name.clone(), ty))
            }
            _ => None,
        }
    }

    /// The index of the field or member named `name` of a value of type
    /// `base`, if its type says.
    pub(crate) fn field_index(&self, base: &Ty, name: &str) -> Option<u32> {
        let i = match base {
            Ty::Struct { def, .. } => self
                .struct_layout(*def)?
                .fields
                .iter()
                .position(|f| f.name == name)?,
            Ty::Layer { def, .. } => self.layer_layout(*def)?.member_index(name)?,
            _ => return None,
        };
        u32::try_from(i).ok()
    }

    // ----- Layouts and ids, before any body -----

    fn structs(&mut self, file: &'s File<'a>) {
        let decls: Vec<(&StructDecl<'a>, Span)> = file
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Struct(s) => Some((s, item.span)),
                _ => None,
            })
            .collect();
        // Dimensions first, so a field of another struct's type knows how
        // many that struct has.
        for (s, span) in &decls {
            let Some(def) = self.def_of(s.name) else {
                continue;
            };
            let dims = s.dims.iter().filter_map(|d| self.def_of(*d)).collect();
            self.structs.push(StructLayout {
                def,
                name: s.name.name.to_owned(),
                dims,
                fields: Vec::new(),
                span: *span,
            });
        }
        for (s, _) in &decls {
            let Some(def) = self.def_of(s.name) else {
                continue;
            };
            let fields: Vec<FieldLayout> = s
                .fields
                .iter()
                .map(|f| FieldLayout {
                    name: f.name.name.to_owned(),
                    ty: self.annotation(&f.ty),
                })
                .collect();
            if let Some(layout) = self.structs.iter_mut().find(|l| l.def == def) {
                layout.fields = fields;
            }
        }
    }

    /// Every enum's layout, in source order, after the structs (a field may
    /// be a struct, and a struct's field an enum).
    fn enums(&mut self, file: &'s File<'a>) {
        for item in &file.items {
            let ItemKind::Enum(e) = &item.kind else {
                continue;
            };
            let Some(def) = self.def_of(e.name) else {
                continue;
            };
            let variants = e
                .variants
                .iter()
                .filter_map(|v| {
                    Some(VariantLayout {
                        def: self.def_of(v.name)?,
                        name: v.name.name.to_owned(),
                        fields: v
                            .fields
                            .iter()
                            .map(|f| FieldLayout {
                                name: f.name.name.to_owned(),
                                ty: self.annotation(&f.ty),
                            })
                            .collect(),
                    })
                })
                .collect();
            self.enums.push(EnumLayout {
                def,
                name: e.name.name.to_owned(),
                variants,
                span: item.span,
            });
        }
    }

    /// The variant named at `span` (the `Circle` of `Shape.Circle`): its
    /// enum, its index, and its layout.
    pub(crate) fn variant_at(&self, span: Span) -> Option<(DefId, u32, &VariantLayout)> {
        let vdef = self.use_def(span)?;
        let DefKind::Variant { owner } = self.kind(vdef) else {
            return None;
        };
        let layout = self.enums.iter().find(|e| e.def == owner)?;
        let i = layout.variants.iter().position(|v| v.def == vdef)?;
        Some((owner, u32::try_from(i).ok()?, &layout.variants[i]))
    }

    /// Assigns every function its id, in module order, and builds the layer
    /// layouts (which name their methods' and initializers' ids).
    fn plan_items(&mut self, file: &'s File<'a>) {
        for item in &file.items {
            match &item.kind {
                ItemKind::Fn(decl) => {
                    let Some(def) = self.def_of(decl.name) else {
                        continue;
                    };
                    let id = self.next_id();
                    self.fn_ids.insert(def, id);
                    self.fn_decls.insert(def, decl);
                    self.plan.push(Job::Fn {
                        decl,
                        def,
                        span: item.span,
                    });
                }
                ItemKind::Layer(layer) => self.plan_layer(layer, item.span),
                ItemKind::Const(decl) => {
                    let Some(def) = self.def_of(decl.name) else {
                        continue;
                    };
                    self.plan.push(Job::Global {
                        decl,
                        def,
                        span: item.span,
                    });
                }
                ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Error => {}
            }
        }
    }

    fn next_id(&self) -> FuncId {
        FuncId(u32::try_from(self.plan.len()).unwrap_or(u32::MAX))
    }

    fn plan_layer(&mut self, layer: &'s LayerDecl<'a>, span: Span) {
        let Some(def) = self.def_of(layer.name) else {
            return;
        };
        let dims: Vec<DefId> = self
            .vars
            .get(&def)
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|d| matches!(self.kind(*d), DefKind::DimVar { .. }))
                    .collect()
            })
            .unwrap_or_default();
        let mut members = Vec::new();
        let mut methods = Vec::new();
        for m in &layer.members {
            match &m.kind {
                MemberKind::Param { name, ty, init } | MemberKind::Buffer { name, ty, init } => {
                    let role = if matches!(m.kind, MemberKind::Param { .. }) {
                        MemberRole::Param
                    } else {
                        MemberRole::Buffer
                    };
                    let index = u32::try_from(members.len()).unwrap_or(u32::MAX);
                    let init_id = init.as_ref().map(|init| {
                        let id = self.next_id();
                        self.init_dims
                            .insert((def, index), self.sizes_read(init.span, &dims));
                        self.plan.push(Job::Init {
                            layer: def,
                            member: index,
                            init,
                            span: m.span,
                        });
                        id
                    });
                    members.push(MemberLayout {
                        name: name.name.to_owned(),
                        role,
                        ty: self.annotation(ty),
                        init: init_id,
                    });
                }
                MemberKind::Fn(decl) => {
                    let Some(mdef) = self.def_of(decl.name) else {
                        continue;
                    };
                    let id = self.next_id();
                    self.fn_ids.insert(mdef, id);
                    self.fn_decls.insert(mdef, decl);
                    methods.push((decl.name.name.to_owned(), id));
                    self.plan.push(Job::Method {
                        decl,
                        def: mdef,
                        layer: def,
                        span: m.span,
                    });
                }
            }
        }
        self.layers.push(LayerLayout {
            def,
            name: layer.name.name.to_owned(),
            dims,
            members,
            methods,
            span,
        });
    }

    /// The sizes among `dims` that a value inside `span` reads, in `dims`'
    /// order.
    fn sizes_read(&self, span: Span, dims: &[DefId]) -> Vec<DefId> {
        let read: HashSet<DefId> = self
            .uses_within(span)
            .filter(|u| u.role == Role::Value)
            .map(|u| u.def)
            .collect();
        dims.iter().copied().filter(|d| read.contains(d)).collect()
    }

    /// The resolved uses whose name lies inside `span`.
    fn uses_within(&self, span: Span) -> impl Iterator<Item = &'s efe_resolve::Use> + '_ {
        let uses = &self.res.uses;
        let first = uses.partition_point(|u| u.span.start < span.start);
        uses[first..]
            .iter()
            .take_while(move |u| u.span.start < span.end)
    }

    /// The globals in evaluation order: each constant after the constants it
    /// reads, ties broken by source order (decision 76).
    fn order_globals(&mut self, file: &'s File<'a>) {
        let consts: Vec<(DefId, &ConstDecl<'a>, Span, FuncId)> = self
            .plan
            .iter()
            .enumerate()
            .filter_map(|(i, job)| match job {
                Job::Global { decl, def, span } => {
                    Some((*def, *decl, *span, FuncId(u32::try_from(i).ok()?)))
                }
                _ => None,
            })
            .collect();
        let index: HashMap<DefId, usize> =
            consts.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
        let deps: Vec<Vec<usize>> = consts
            .iter()
            .map(|(_, decl, _, _)| {
                let mut spans = vec![decl.value.span];
                if let Some(ty) = &decl.ty {
                    spans.push(ty.span);
                }
                let mut d: Vec<usize> = spans
                    .iter()
                    .flat_map(|s| self.uses_within(*s))
                    .filter_map(|u| index.get(&u.def).copied())
                    .collect();
                d.sort_unstable();
                d.dedup();
                d
            })
            .collect();
        // Depth-first in source order, with an explicit stack: a constant
        // goes out once everything it reads has.
        let mut state = vec![0u8; consts.len()]; // 0 new, 1 open, 2 done
        let mut order = Vec::with_capacity(consts.len());
        for root in 0..consts.len() {
            let mut stack = vec![(root, 0usize)];
            while let Some((c, next)) = stack.pop() {
                if next == 0 {
                    if state[c] != 0 {
                        continue;
                    }
                    state[c] = 1;
                }
                if let Some(&d) = deps[c].get(next) {
                    stack.push((c, next + 1));
                    if state[d] == 0 {
                        stack.push((d, 0));
                    }
                } else {
                    state[c] = 2;
                    order.push(c);
                }
            }
        }
        for c in order {
            let (def, decl, span, init) = consts[c];
            let untyped = self.untyped.contains(&def);
            let ty = match &decl.ty {
                Some(ann) => self.annotation(ann),
                None => {
                    let ty = strip_value(&self.raw_ty_at(decl.value.span));
                    if untyped { widen(&ty) } else { ty }
                }
            };
            let id = GlobalId(u32::try_from(self.globals.len()).unwrap_or(u32::MAX));
            self.global_ids.insert(def, id);
            self.globals.push(Global {
                def,
                name: decl.name.name.to_owned(),
                ty,
                untyped,
                init,
                span,
            });
        }
        let _ = file;
    }
}

/// `ty` without the value a scalar integer type may carry (a slot or a
/// constant's value changes, or is computed).
pub(crate) fn strip_value(ty: &Ty) -> Ty {
    match ty {
        Ty::Tensor(t) if t.value.is_some() => Ty::tensor(t.dtype, t.shape.clone()),
        other => other.clone(),
    }
}

/// An untyped constant's type: weak, of its kind (`{integer}` or
/// `{float}`), computed as an `i64` (or `u64`) or `f64` and converted to each
/// use's type, as a local constant is (decisions 128 and 136).
pub(crate) fn widen(ty: &Ty) -> Ty {
    match ty {
        Ty::Tensor(t) => Ty::from_tensor(efe_check::ty::TensorTy {
            dtype: weak_dt(t.dtype),
            ..(**t).clone()
        }),
        other => other.clone(),
    }
}

/// The weak element type for a value whose default type is `dt`: a float's
/// is `{float}`, any other number's `{integer}`.
fn weak_dt(dt: efe_check::ty::Dt) -> efe_check::ty::Dt {
    use efe_check::ty::{Dt, WeakKind};
    match dt {
        Dt::Known(e) if efe_check::ty::is_float(e) => Dt::Weak(WeakKind::Float),
        Dt::Known(_) => Dt::Weak(WeakKind::Int),
        other => other,
    }
}

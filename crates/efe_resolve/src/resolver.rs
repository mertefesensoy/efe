//! The resolver: one walk over the file, after its top-level items are known.
//!
//! 1. **Built-ins** from the prelude are declared first.
//! 2. **Items.** Every top-level item is declared, so items are visible in any
//!    order. A second item with the same name is a duplicate.
//! 3. **The walk.** Each item is visited in source order. Inside functions,
//!    locals live in a scope stack. Signatures declare dimension variables.
//!    Layers declare their members before their methods are visited, so a
//!    method can use any member through `self`.
//!
//! # Scopes
//!
//! `locals` maps each local name to all of its live bindings, innermost last, so
//! a lookup is one hash probe. `scopes` records which names each open block
//! bound, so leaving the block pops exactly those. Shadowing is just a second
//! binding pushed on the same name.
//!
//! # Determinism
//!
//! Suggestions are drawn from ordered lists, never from hash-map iteration:
//! innermost locals first, then layer members, then items in source order, then
//! built-ins in prelude order. The same input always gives the same hint.

use std::collections::HashMap;

use efe_parser::{
    Arg, BinaryOp, Block, Dim, DimKind, Elem, Expr, ExprKind, File, FnDecl, Ident, ItemKind,
    LayerDecl, MemberKind, Span, Stmt, StmtKind, StructDecl, Type, TypeArg, TypeKind,
};

use crate::SourceLines;
use crate::error::{ResolveError, ResolveErrorKind};
use crate::lines::LineIndex;
use crate::suggest::closest;
use crate::{
    Call, Def, DefId, DefKind, MemberRole, ResolveOutput, Role, SourceId, Sources, Use, prelude,
};

const SELF_PLACEMENT: &str = "`self` can only be the first parameter of a layer method";

/// How a dimension name that is not yet known is treated.
#[derive(Debug, Clone, Copy)]
enum DimMode {
    /// In a signature: it declares a dimension variable of `owner`. `layer`
    /// says whether it belongs to the whole layer (a member's type) or to one
    /// function or method. Only a function's signature declares rank
    /// variables.
    Declare { owner: DefId, layer: bool },
    /// In a struct's field: it must be one of the struct's dimensions or a
    /// constant.
    Struct,
    /// Anywhere else: it must already exist.
    Lookup,
}

/// What a signature variable stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VarKind {
    /// A size: `B` in `tensor[f16; B, D]`.
    Dim,
    /// Any number of sizes: `S` in `..S`.
    Rank,
    /// An element type: `E` in `tensor[E; ..S]`.
    Dtype,
    /// A type, declared `[type T]` (Stage G3a). Declared explicitly, so the
    /// single-use guard leaves it alone.
    Type,
}

impl VarKind {
    /// "dimension", "rank variable", "dtype variable", for messages.
    fn noun(self) -> &'static str {
        match self {
            Self::Dim => "dimension",
            Self::Rank => "rank variable",
            Self::Dtype => "dtype variable",
            Self::Type => "type variable",
        }
    }

    /// How to write "anything" instead, for the single-use hint.
    fn wildcard_hint(self) -> &'static str {
        match self {
            Self::Dim => "`_` for an unconstrained dimension",
            Self::Rank => "`..` for any number of dimensions",
            Self::Dtype => "`_` for any element type",
            Self::Type => "`_` for any type",
        }
    }
}

/// A dimension, rank or dtype variable of the current function, layer or
/// struct, with the number of times it has been named so far (its
/// declaration included).
struct SigVar<'a> {
    name: &'a str,
    def: DefId,
    span: Span,
    uses: u32,
    kind: VarKind,
    /// True if it was declared inside dimension arithmetic (`2 * N`), where
    /// `_` can't stand in for it, so the single-use hint differs.
    in_expr: bool,
}

/// True if the single-use guard reports `v`: it is named only once, and its
/// name doesn't start with `_`. A leading underscore (`_T`) marks a name used
/// once on purpose, as `_x` does for an unused variable in Rust.
fn single_use(v: &SigVar<'_>) -> bool {
    v.kind != VarKind::Type && v.uses == 1 && !v.name.starts_with('_')
}

/// Which list of signature variables a report or a declaration is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Fn,
    Layer,
    Struct,
}

/// The layer whose members are being visited.
struct LayerCtx<'a> {
    def: DefId,
    name: &'a str,
    /// Member names to their declarations (the first, if one is duplicated).
    members: HashMap<&'a str, DefId>,
    /// Member names in source order, for suggestions.
    order: Vec<&'a str>,
}

#[derive(Default)]
struct ModuleScope<'a> {
    items: HashMap<&'a str, DefId>,
    order: Vec<&'a str>,
    imports: HashMap<&'a str, SourceId>,
}

struct CallSite {
    caller: DefId,
    target: Span,
    span: Span,
}

pub(crate) struct Resolver<'a> {
    lines: LineIndex<'a>,
    source_lines: Option<SourceLines<'a>>,
    defs: Vec<Def<'a>>,
    uses: Vec<Use>,
    call_sites: Vec<CallSite>,
    caller: Option<DefId>,
    differentiated: Vec<DefId>,
    errors: Vec<ResolveError>,
    /// Built-ins by name, and their names in prelude order.
    builtins: HashMap<&'a str, DefId>,
    builtin_order: Vec<&'a str>,
    /// Top-level items by name (the first, if one is duplicated), and their
    /// names in source order.
    items: HashMap<&'a str, DefId>,
    /// The other namespace's items (decision 189): the prelude's while the
    /// program's are current, the program's while the prelude's are.
    other_items: HashMap<&'a str, DefId>,
    /// The other namespace's prelude enums, as `other_items`.
    other_enums: HashMap<&'a str, DefId>,
    /// Where the prelude's functions appended to a program start (decision
    /// 187): an item from here on is the prelude's.
    prelude_from: Option<usize>,
    /// True while the prelude's namespace is current.
    in_prelude: bool,
    item_order: Vec<&'a str>,
    sources: Option<&'a Sources>,
    modules: Vec<ModuleScope<'a>>,
    active_module: Option<SourceId>,
    visibility: HashMap<DefId, bool>,
    qualified_names: HashMap<DefId, String>,
    in_public_type: bool,
    /// Every live binding of each local name, innermost last.
    locals: HashMap<&'a str, Vec<DefId>>,
    /// The names each open scope bound, innermost scope last.
    scopes: Vec<Vec<&'a str>>,
    /// Signature variables of the current layer, function and struct, each in
    /// declaration order.
    layer_vars: Vec<SigVar<'a>>,
    fn_vars: Vec<SigVar<'a>>,
    struct_vars: Vec<SigVar<'a>>,
    /// How many dimensions, then type parameters, each struct and enum
    /// declares, by its `DefId` (Stage G3a): a `Name[…]` argument is a size
    /// or a type by its place.
    item_params: HashMap<u32, (usize, usize)>,
    /// The standard library's enums declared for this file, by name (Stage
    /// G3a, decision 166); an item of the same name hides one.
    prelude_enums: HashMap<&'a str, DefId>,
    prelude_list: Vec<crate::PreludeEnum>,
    /// Each enum's variants in declared order, by the enum's `DefId`: a
    /// repeated name keeps its own entry, and lookups find the first.
    enum_variants: HashMap<u32, Vec<(&'a str, DefId)>>,
    /// True while a function or method is being visited.
    in_fn: bool,
    /// The name of the struct whose fields are being visited, if any.
    current_struct: Option<&'a str>,
    /// The layer being visited, if any.
    layer: Option<LayerCtx<'a>>,
    /// The current method's `self`, if it declared one.
    self_def: Option<DefId>,
    /// The parameter names of the signature being read, which are not bound
    /// yet but must not become dimension variables.
    signature_params: Vec<&'a str>,
    /// True when resolving the standard library itself: functions may have
    /// no body, and the built-in functions are not declared (the library is
    /// where they come from).
    library: bool,
    /// True while a layer member's initializer is resolved: it runs when the
    /// layer is built, so there is no `self` and no other member to read.
    in_initializer: bool,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(src: &'a str, library: bool) -> Self {
        Self {
            lines: LineIndex::new(src),
            source_lines: None,
            defs: Vec::new(),
            uses: Vec::new(),
            call_sites: Vec::new(),
            caller: None,
            differentiated: Vec::new(),
            errors: Vec::new(),
            builtins: HashMap::new(),
            builtin_order: Vec::new(),
            items: HashMap::new(),
            other_items: HashMap::new(),
            other_enums: HashMap::new(),
            prelude_from: None,
            in_prelude: false,
            item_order: Vec::new(),
            sources: None,
            modules: Vec::new(),
            active_module: None,
            visibility: HashMap::new(),
            qualified_names: HashMap::new(),
            in_public_type: false,
            locals: HashMap::new(),
            scopes: Vec::new(),
            layer_vars: Vec::new(),
            fn_vars: Vec::new(),
            struct_vars: Vec::new(),
            item_params: HashMap::new(),
            prelude_enums: HashMap::new(),
            prelude_list: Vec::new(),
            enum_variants: HashMap::new(),
            in_fn: false,
            current_struct: None,
            layer: None,
            self_def: None,
            signature_params: Vec::new(),
            library,
            in_initializer: false,
        }
    }

    pub(crate) fn run(mut self, file: &File<'a>) -> ResolveOutput<'a> {
        if self.library {
            // The library's bodies (Stage G3b, decision 184) may call the
            // built-ins typed by rules; its own functions are its items.
            for &name in prelude::SPECIAL {
                self.declare_builtin(name, DefKind::BuiltinFn);
            }
        } else {
            for &name in prelude::functions() {
                self.declare_builtin(name, DefKind::BuiltinFn);
            }
        }
        for &name in prelude::TYPES {
            self.declare_builtin(name, DefKind::BuiltinType);
        }
        if !self.library {
            self.declare_prelude_enums(file);
        }

        // Pass 1: every top-level item, so they are visible in any order.
        let mut item_defs = Vec::with_capacity(file.items.len());
        for item in &file.items {
            self.module_scope(self.source_at(item.span.start));
            let (name, kind) = match &item.kind {
                ItemKind::Fn(decl) => (decl.name, DefKind::Fn),
                ItemKind::Layer(decl) => (decl.name, DefKind::Layer),
                ItemKind::Struct(decl) => (decl.name, DefKind::Struct),
                ItemKind::Enum(decl) => (decl.name, DefKind::Enum),
                ItemKind::Const(decl) => (decl.name, DefKind::Const),
                ItemKind::Error => {
                    item_defs.push(None);
                    continue;
                }
            };
            self.reject_self(name);
            let def = self.define(name, kind);
            // One of the prelude's functions appended to the program
            // (decision 189): its own namespace, named `std.x` where the
            // program has an `x` of its own.
            if self.prelude_from.is_some_and(|at| item.span.start >= at) {
                if self.items.contains_key(name.name)
                    || self
                        .modules
                        .iter()
                        .any(|scope| scope.items.contains_key(name.name))
                {
                    self.defs[def.0 as usize].name = std_name(name.name);
                }
                match self.other_items.get(name.name) {
                    Some(&first) => self.duplicate(name, first),
                    None => {
                        self.other_items.insert(name.name, def);
                    }
                }
                item_defs.push(Some(def));
                continue;
            }
            self.visibility.insert(def, file.is_public(item));
            if let Some(module) = self.module_name(self.active_module) {
                self.qualified_names
                    .insert(def, format!("{module}.{}", name.name));
            }
            match self.items.get(name.name) {
                Some(&first) => self.duplicate(name, first),
                None => {
                    self.items.insert(name.name, def);
                    self.item_order.push(name.name);
                }
            }
            match &item.kind {
                ItemKind::Struct(decl) => {
                    self.item_params
                        .insert(def.0, (decl.dims.len(), decl.type_params.len()));
                }
                ItemKind::Enum(decl) => {
                    self.item_params.insert(def.0, (0, decl.type_params.len()));
                }
                _ => {}
            }
            item_defs.push(Some(def));
        }
        self.module_scope(None);
        self.install_imports(file);

        // Pass 1b: every enum's variants, so `Shape.Circle` resolves in an
        // item before the enum. They follow the items, so items keep the
        // first ids in source order.
        for (item, def) in file.items.iter().zip(&item_defs) {
            if let (ItemKind::Enum(decl), Some(def)) = (&item.kind, def) {
                let variants = decl
                    .variants
                    .iter()
                    .map(|v| {
                        (
                            v.name.name,
                            self.define(v.name, DefKind::Variant { owner: *def }),
                        )
                    })
                    .collect();
                self.enum_variants.insert(def.0, variants);
            }
        }

        // The program calls the prelude's functions: its namespace has them
        // too, unless it has an item of the name (decision 189).
        let prelude_items: Vec<(&'a str, DefId)> =
            self.other_items.iter().map(|(n, d)| (*n, *d)).collect();
        for (name, def) in prelude_items {
            self.items.entry(name).or_insert(def);
            for module in &mut self.modules {
                module.items.entry(name).or_insert(def);
            }
        }

        // Pass 2: the insides of every item, each in its own namespace.
        for (item, def) in file.items.iter().zip(item_defs) {
            let Some(def) = def else { continue };
            let prelude = self.prelude_from.is_some_and(|at| item.span.start >= at);
            self.prelude_scope(false);
            self.module_scope(self.source_at(item.span.start));
            self.prelude_scope(prelude);
            self.in_public_type = self.visibility.get(&def) == Some(&true);
            match &item.kind {
                ItemKind::Fn(decl) => self.visit_fn(decl, def, false),
                ItemKind::Layer(decl) => self.visit_layer(decl, def),
                ItemKind::Struct(decl) => self.visit_struct(decl, def),
                ItemKind::Enum(decl) => self.visit_enum(decl, def),
                ItemKind::Const(decl) => {
                    if let Some(ty) = &decl.ty {
                        self.resolve_type(ty, DimMode::Lookup);
                    }
                    self.in_public_type = false;
                    self.visit_initializer(def, &decl.value);
                }
                ItemKind::Error => {}
            }
            self.in_public_type = false;
        }
        self.prelude_scope(false);
        self.module_scope(None);

        // Stable sorts: a name's use and its error never share a start offset,
        // and every name has one span.
        self.uses.sort_by_key(|u| u.span.start);
        self.errors.sort_by_key(|e| e.span.start);
        let mut output = ResolveOutput {
            defs: self.defs,
            uses: self.uses,
            calls: Vec::new(),
            differentiated: self.differentiated,
            diagnostics: self.errors,
            prelude_enums: self.prelude_list,
            qualified_names: self.qualified_names,
            visibility: self.visibility,
        };
        self.call_sites
            .sort_unstable_by_key(|site| (site.span.start, site.span.end));
        output.calls = self
            .call_sites
            .into_iter()
            .filter_map(|site| {
                let callee = output.use_at(site.target)?.def;
                match output.def(callee).kind {
                    DefKind::Fn
                    | DefKind::BuiltinFn
                    | DefKind::Layer
                    | DefKind::Member {
                        role: MemberRole::Method,
                        ..
                    } => Some(Call {
                        caller: site.caller,
                        callee,
                        span: site.span,
                    }),
                    _ => None,
                }
            })
            .collect();
        output
    }

    // ----- Declarations -----

    /// Declares the standard library's enums (`Option`, `Result`; Stage G3a,
    /// decision 166) for this file, with no span, unless the file declares a
    /// top-level item of the same name, which hides it.
    fn declare_prelude_enums(&mut self, file: &File<'a>) {
        let own: Vec<&str> = file
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Fn(d) => Some(d.name.name),
                ItemKind::Layer(d) => Some(d.name.name),
                ItemKind::Struct(d) => Some(d.name.name),
                ItemKind::Enum(d) => Some(d.name.name),
                ItemKind::Const(d) => Some(d.name.name),
                ItemKind::Error => None,
            })
            .collect();
        let lib = crate::library::library();
        for item in &lib.parsed.file.items {
            let ItemKind::Enum(decl) = &item.kind else {
                continue;
            };
            let name: &'static str = decl.name.name;
            // A program's own `Option` hides the prelude's from it, but not
            // from the prelude's own functions, which name it `std.Option`
            // (decision 189).
            let hidden = own.contains(&name);
            let def = self.push_def(Def {
                name: if hidden { std_name(name) } else { name },
                kind: DefKind::Enum,
                span: None,
            });
            let type_params = decl
                .type_params
                .iter()
                .map(|t| {
                    self.push_def(Def {
                        name: t.name,
                        kind: DefKind::TypeVar { owner: def },
                        span: None,
                    })
                })
                .collect();
            let mut variants = Vec::new();
            let mut by_name = Vec::new();
            for v in &decl.variants {
                let vdef = self.push_def(Def {
                    name: v.name.name,
                    kind: DefKind::Variant { owner: def },
                    span: None,
                });
                let fields = v
                    .fields
                    .iter()
                    .map(|f| {
                        self.push_def(Def {
                            name: f.name.name,
                            kind: DefKind::Field { owner: vdef },
                            span: None,
                        })
                    })
                    .collect();
                variants.push((vdef, fields));
                by_name.push((v.name.name, vdef));
            }
            self.item_params.insert(def.0, (0, decl.type_params.len()));
            self.enum_variants.insert(def.0, by_name);
            if !hidden || self.sources.is_some() {
                self.prelude_enums.insert(name, def);
            }
            self.other_enums.insert(name, def);
            self.prelude_list.push(crate::PreludeEnum {
                name,
                def,
                type_params,
                variants,
            });
        }
    }

    /// Marks the items from byte `at` on as the prelude's (decision 187).
    pub(crate) fn set_prelude_from(&mut self, at: usize) {
        self.prelude_from = Some(at);
    }

    pub(crate) fn set_sources(&mut self, sources: &'a Sources) {
        self.sources = Some(sources);
        self.source_lines = Some(sources.lines());
        self.modules
            .resize_with(sources.files().len(), ModuleScope::default);
    }

    fn source_at(&self, at: usize) -> Option<SourceId> {
        self.sources?.file_at(at)
    }

    fn module_name(&self, id: Option<SourceId>) -> Option<&'a str> {
        self.sources?.files()[id?.0].module.as_deref()
    }

    fn module_scope(&mut self, next: Option<SourceId>) {
        if self.active_module == next {
            return;
        }
        if let Some(old) = self.active_module {
            let scope = &mut self.modules[old.0];
            std::mem::swap(&mut self.items, &mut scope.items);
            std::mem::swap(&mut self.item_order, &mut scope.order);
        }
        if let Some(next) = next {
            let scope = &mut self.modules[next.0];
            std::mem::swap(&mut self.items, &mut scope.items);
            std::mem::swap(&mut self.item_order, &mut scope.order);
        }
        self.active_module = next;
    }

    fn install_imports(&mut self, file: &File<'a>) {
        let names: HashMap<&str, SourceId> = self
            .sources
            .into_iter()
            .flat_map(|s| s.files().iter().enumerate())
            .filter_map(|(id, file)| Some((file.module.as_deref()?, SourceId(id))))
            .collect();
        for import in &file.imports {
            let Some(binding) = import.binding() else {
                continue;
            };
            let module = import.module_name();
            let target = names.get(module.as_str()).copied();
            let (Some(owner), Some(target)) = (self.source_at(import.span.start), target) else {
                self.error(
                    ResolveErrorKind::UnknownModule,
                    import.span,
                    format!("module `{module}` was not loaded"),
                    None,
                );
                continue;
            };
            let scope = &mut self.modules[owner.0];
            if scope.items.contains_key(binding.name)
                || scope.imports.contains_key(binding.name)
                || binding.name == "std"
            {
                self.error(
                    ResolveErrorKind::ImportClash,
                    binding.span,
                    format!(
                        "import binding `{}` clashes with a name in this module",
                        binding.name
                    ),
                    None,
                );
            } else {
                scope.imports.insert(binding.name, target);
            }
        }
    }

    /// Makes the prelude's namespace current (decision 189), or the
    /// program's: the prelude's functions see only the prelude and the
    /// built-ins, never the program's items.
    fn prelude_scope(&mut self, on: bool) {
        if on != self.in_prelude {
            std::mem::swap(&mut self.items, &mut self.other_items);
            std::mem::swap(&mut self.prelude_enums, &mut self.other_enums);
            self.in_prelude = on;
        }
    }

    fn declare_builtin(&mut self, name: &'static str, kind: DefKind) {
        let id = self.push_def(Def {
            name,
            kind,
            span: None,
        });
        self.builtins.insert(name, id);
        self.builtin_order.push(name);
    }

    fn define(&mut self, name: Ident<'a>, kind: DefKind) -> DefId {
        self.push_def(Def {
            name: name.name,
            kind,
            span: Some(name.span),
        })
    }

    fn push_def(&mut self, def: Def<'a>) -> DefId {
        let id = DefId(u32::try_from(self.defs.len()).unwrap_or(u32::MAX));
        self.defs.push(def);
        id
    }

    fn kind(&self, id: DefId) -> DefKind {
        self.defs
            .get(id.0 as usize)
            .map_or(DefKind::BuiltinFn, |d| d.kind)
    }

    fn record(&mut self, span: Span, def: DefId, role: Role) {
        if self.in_public_type
            && role == Role::Type
            && self.visibility.get(&def) == Some(&false)
            && matches!(
                self.kind(def),
                DefKind::Struct | DefKind::Enum | DefKind::Layer
            )
        {
            let name = self.defs[def.0 as usize].name;
            self.error(
                ResolveErrorKind::PrivateItem,
                span,
                format!("public declaration names private type `{name}`"),
                None,
            );
            return;
        }
        self.uses.push(Use { span, def, role });
    }

    /// Reports a declaration named `self` anywhere but the first parameter of a
    /// layer method. Returns true if it was one.
    fn reject_self(&mut self, name: Ident<'a>) -> bool {
        if name.name != "self" {
            return false;
        }
        self.error(
            ResolveErrorKind::InvalidSelf,
            name.span,
            SELF_PLACEMENT.to_owned(),
            None,
        );
        true
    }

    // ----- Scopes -----

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        for name in self.scopes.pop().unwrap_or_default() {
            if let Some(bindings) = self.locals.get_mut(name) {
                bindings.pop();
                if bindings.is_empty() {
                    self.locals.remove(name);
                }
            }
        }
    }

    /// Binds a local in the innermost scope, shadowing any earlier binding.
    fn bind(&mut self, name: &'a str, def: DefId) {
        self.locals.entry(name).or_default().push(def);
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(name);
        }
    }

    fn lookup_local(&self, name: &str) -> Option<DefId> {
        self.locals.get(name).and_then(|b| b.last().copied())
    }

    /// Local names in scope, innermost first, each once.
    fn local_names(&self) -> Vec<&'a str> {
        let mut names = Vec::new();
        for scope in self.scopes.iter().rev() {
            for &name in scope.iter().rev() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    // ----- Items -----

    /// A top-level function (`layer` false) or a layer method (`layer` true).
    fn visit_fn(&mut self, decl: &FnDecl<'a>, def: DefId, in_layer: bool) {
        self.fn_vars.clear();
        self.self_def = None;
        self.in_fn = true;

        // The signature first: it declares the signature variables. Dtype
        // variables come from a pre-scan of the element slots, so a bare `E`
        // anywhere in the signature (`fn f(a: E, x: tensor[E; ..S])`) finds
        // one declared later in the source.
        let mode = DimMode::Declare {
            owner: def,
            layer: false,
        };
        self.signature_params = decl.params.iter().map(|p| p.name.name).collect();
        self.declare_type_params(&decl.type_params, def, Scope::Fn);
        self.declare_dtype_vars(decl, def);
        self.in_public_type = self.visibility.get(&def) == Some(&true)
            || self
                .layer
                .as_ref()
                .is_some_and(|l| self.visibility.get(&l.def) == Some(&true));
        for param in &decl.params {
            if let Some(ty) = &param.ty {
                self.resolve_type(ty, mode);
            }
        }
        if let Some(ret) = &decl.ret {
            self.resolve_type(ret, mode);
        }
        self.in_public_type = false;
        self.resolve_bounds(&decl.bounds, decl.name.name, Scope::Fn);
        self.signature_params.clear();

        self.push_scope();
        let mut seen: Vec<Ident<'a>> = Vec::new();
        for (index, param) in decl.params.iter().enumerate() {
            let name = param.name;
            if name.name == "self" {
                self.declare_self(name, index, param.ty.is_some(), in_layer);
                continue;
            }
            if let Some(first) = seen.iter().find(|s| s.name == name.name).copied() {
                self.duplicate_at(name, first.span);
                continue;
            }
            seen.push(name);
            self.report_shadowing(name);
            let param_def = self.define(name, DefKind::Param { function: def });
            self.bind(name.name, param_def);
        }
        match &decl.body {
            Some(body) => {
                self.caller = Some(def);
                self.visit_block(body);
                self.caller = None;
            }
            None if self.library => {}
            None => self.error(
                ResolveErrorKind::MissingBody,
                decl.name.span,
                format!("`{}` has no body", decl.name.name),
                Some("add a body: `{ … }`".to_owned()),
            ),
        }
        self.pop_scope();

        self.report_single_use(Scope::Fn);
        self.self_def = None;
        self.fn_vars.clear();
        self.in_fn = false;
    }

    /// The bounds of a `where` clause. Each must name one of the function's
    /// element-type variables, once; naming it counts as a use, so a variable
    /// that appears once in the types and once in a bound is not reported by
    /// the single-use guard (`fn finite(x: tensor[E; ..S]) -> tensor[bool;
    /// ..S] where E: float`).
    fn resolve_bounds(&mut self, bounds: &[efe_parser::Bound<'a>], owner: &str, scope: Scope) {
        let mut bounded: Vec<&'a str> = Vec::new();
        for bound in bounds {
            let name = bound.var;
            let vars = match scope {
                Scope::Struct => &self.struct_vars,
                _ => &self.fn_vars,
            };
            let found = vars
                .iter()
                .position(|v| v.name == name.name)
                .map(|i| (i, vars[i].kind, vars[i].def));
            // `eq` and `key` bound a type variable; `float`, `int` and
            // `number` an element-type one (Stage G3a, decision 167).
            let fits = |kind: VarKind| match kind {
                VarKind::Dtype => !bound.kind.on_types(),
                VarKind::Type => bound.kind.on_types(),
                VarKind::Dim | VarKind::Rank => false,
            };
            match found {
                Some((_, kind @ (VarKind::Dtype | VarKind::Type), _)) if !fits(kind) => {
                    let (want, example) = if kind == VarKind::Type {
                        ("`eq` or `key`", "`where T: eq`")
                    } else {
                        ("`float`, `int` or `number`", "`where E: float`")
                    };
                    self.error(
                        ResolveErrorKind::BadBound,
                        bound.span,
                        format!(
                            "`{}` is a {}, which takes {want}, not `{}`",
                            name.name,
                            kind.noun(),
                            bound.kind.as_str()
                        ),
                        Some(format!("as in {example}")),
                    );
                }
                Some((i, VarKind::Dtype | VarKind::Type, def)) => {
                    if bounded.contains(&name.name) {
                        self.error(
                            ResolveErrorKind::BadBound,
                            name.span,
                            format!("`{}` already has a bound", name.name),
                            Some("give each variable one bound".to_owned()),
                        );
                        continue;
                    }
                    bounded.push(name.name);
                    match scope {
                        Scope::Struct => self.struct_vars[i].uses += 1,
                        _ => self.fn_vars[i].uses += 1,
                    }
                    self.record(name.span, def, Role::Type);
                }
                Some((_, kind, _)) => self.error(
                    ResolveErrorKind::BadBound,
                    name.span,
                    format!(
                        "`{}` is a {}; only a type or element-type variable takes a bound",
                        name.name,
                        kind.noun()
                    ),
                    Some("a bound limits a type, as in `where T: eq`, or an element type, as in `where E: float`".to_owned()),
                ),
                None => {
                    let vars = match scope {
                        Scope::Struct => &self.struct_vars,
                        _ => &self.fn_vars,
                    };
                    let dtypes = vars
                        .iter()
                        .filter(|v| matches!(v.kind, VarKind::Dtype | VarKind::Type))
                        .map(|v| v.name);
                    let hint = closest(name.name, dtypes).map_or_else(
                        || match scope {
                            // An enum's or struct's variables are declared in
                            // its `[…]`.
                            Scope::Struct => format!(
                                "a type parameter is declared in `{owner}`'s `[…]`, as in `[type {}]`",
                                name.name
                            ),
                            _ => "an element-type variable is a capitalized name in a tensor's element slot, as in `tensor[E; N]`".to_owned(),
                        },
                        |best| format!("did you mean `{best}`?"),
                    );
                    self.error(
                        ResolveErrorKind::BadBound,
                        name.span,
                        format!(
                            "`{}` is not a type or element-type variable of `{owner}`",
                            name.name
                        ),
                        Some(hint),
                    );
                }
            }
        }
    }

    /// Declares a function's, enum's or struct's type parameters, `[type T]`
    /// (Stage G3a, decision 161), as type variables of `scope`. Each name
    /// once, and not an item's: `[type Shape]` would hide the type. Nor a
    /// word the IR's types use (decision 256).
    fn declare_type_params(&mut self, params: &[Ident<'a>], owner: DefId, scope: Scope) {
        let mut seen: Vec<Ident<'a>> = Vec::new();
        for &name in params {
            if self.reject_self(name) {
                continue;
            }
            if let Some(first) = seen.iter().find(|s| s.name == name.name).copied() {
                self.duplicate_at(name, first.span);
                continue;
            }
            let item = self
                .items
                .get(name.name)
                .or_else(|| self.builtins.get(name.name))
                .copied();
            if let Some(item) = item {
                let is = describe(self.kind(item));
                self.error(
                    ResolveErrorKind::Duplicate,
                    name.span,
                    format!("`{}` is already {is}", name.name),
                    Some("give the type parameter another name, such as `T`".to_owned()),
                );
                continue;
            }
            let reserved = prelude::IR_TYPE_WORDS.contains(&name.name);
            if reserved {
                self.error(
                    ResolveErrorKind::Duplicate,
                    name.span,
                    format!("`{}` is already a built-in type", name.name),
                    Some("give the type parameter another name, such as `T`".to_owned()),
                );
                // Declared all the same, so that its uses aren't reported too.
            }
            seen.push(name);
            let def = self.define(name, DefKind::TypeVar { owner });
            if !reserved {
                self.record(name.span, def, Role::Type);
            }
            let var = SigVar {
                name: name.name,
                def,
                span: name.span,
                uses: 1,
                kind: VarKind::Type,
                in_expr: false,
            };
            match scope {
                Scope::Struct => self.struct_vars.push(var),
                _ => self.fn_vars.push(var),
            }
        }
    }

    /// Declares the dtype variables of a signature: each capitalized name in
    /// the element slot of a parameter's or the return type's tensor, at its
    /// first occurrence. Their uses are counted later, as the types are
    /// resolved. A name that is already something else (an item, a built-in,
    /// a parameter, another variable) is not declared; resolving the type
    /// reports it.
    fn declare_dtype_vars(&mut self, decl: &FnDecl<'a>, owner: DefId) {
        let types = decl
            .params
            .iter()
            .filter_map(|p| p.ty.as_ref())
            .chain(decl.ret.as_ref());
        for ty in types {
            let TypeKind::Tensor {
                elem: Elem::Var(name),
                elem_span,
                ..
            } = &ty.kind
            else {
                continue;
            };
            let taken = self.items.contains_key(name)
                || self.builtins.contains_key(name)
                || self.signature_params.contains(name)
                || self.find_var(name).is_some();
            if taken {
                continue;
            }
            let def = self.define(
                Ident {
                    name,
                    span: *elem_span,
                },
                DefKind::DtypeVar { owner },
            );
            self.fn_vars.push(SigVar {
                name,
                def,
                span: *elem_span,
                uses: 0,
                kind: VarKind::Dtype,
                in_expr: false,
            });
        }
    }

    fn declare_self(&mut self, name: Ident<'a>, index: usize, typed: bool, in_layer: bool) {
        let layer = self.layer.as_ref().map(|l| l.def);
        match layer {
            Some(layer) if in_layer && index == 0 => {
                if typed {
                    self.error(
                        ResolveErrorKind::InvalidSelf,
                        name.span,
                        "`self` takes no type annotation".to_owned(),
                        Some("its type is always the layer: write `self`".to_owned()),
                    );
                }
                let def = self.define(name, DefKind::SelfParam { layer });
                self.self_def = Some(def);
            }
            _ => {
                let hint = if in_layer {
                    "move `self` to the front of the parameter list"
                } else {
                    "only layer methods take `self`"
                };
                self.error(
                    ResolveErrorKind::InvalidSelf,
                    name.span,
                    SELF_PLACEMENT.to_owned(),
                    Some(hint.to_owned()),
                );
            }
        }
    }

    fn visit_layer(&mut self, decl: &LayerDecl<'a>, def: DefId) {
        self.layer_vars.clear();

        // Members first, so every method can reach every member.
        let mut ctx = LayerCtx {
            def,
            name: decl.name.name,
            members: HashMap::new(),
            order: Vec::new(),
        };
        let mut member_defs = Vec::with_capacity(decl.members.len());
        for member in &decl.members {
            let (name, role) = match &member.kind {
                MemberKind::Param { name, .. } => (*name, MemberRole::Param),
                MemberKind::Buffer { name, .. } => (*name, MemberRole::Buffer),
                MemberKind::Fn(f) => (f.name, MemberRole::Method),
            };
            self.reject_self(name);
            let member_def = self.define(name, DefKind::Member { layer: def, role });
            match ctx.members.get(name.name) {
                Some(&first) => self.duplicate(name, first),
                None => {
                    ctx.members.insert(name.name, member_def);
                    ctx.order.push(name.name);
                }
            }
            member_defs.push(member_def);
        }
        self.layer = Some(ctx);

        // Member types declare the layer's dimension variables.
        let mode = DimMode::Declare {
            owner: def,
            layer: true,
        };
        for member in &decl.members {
            if let MemberKind::Param { ty, .. } | MemberKind::Buffer { ty, .. } = &member.kind {
                self.resolve_type(ty, mode);
            }
        }
        // Initializers, once every size is declared: they may name
        // constants, built-ins and the layer's own sizes, but not `self`.
        self.in_public_type = false;
        for (member, &member_def) in decl.members.iter().zip(&member_defs) {
            if let MemberKind::Param {
                init: Some(init), ..
            }
            | MemberKind::Buffer {
                init: Some(init), ..
            } = &member.kind
            {
                self.in_initializer = true;
                self.visit_initializer(member_def, init);
                self.in_initializer = false;
            }
        }
        for (member, member_def) in decl.members.iter().zip(member_defs) {
            if let MemberKind::Fn(f) = &member.kind {
                self.visit_fn(f, member_def, true);
            }
        }

        self.report_single_use(Scope::Layer);
        self.layer = None;
        self.layer_vars.clear();
    }

    /// Reports each signature variable of the function, the layer or the
    /// struct that is named only once. Such a variable relates nothing to
    /// anything, so it is either a typo for another name or should be `_` (or
    /// `..` for a rank). A struct's dimension declared in `[...]` and named by
    /// no field is reported the same way.
    ///
    /// In `fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt])` both `T` and `Tt`
    /// are used once, but there is one typo. Two single-use variables of the
    /// same kind are a pair when either is the closest name to the other; the
    /// relation is checked both ways because a one-letter name (`T`) has no
    /// closest name of its own. A pair gets one error, at the later of the two,
    /// suggesting the earlier: the checker can't know which spelling is the
    /// typo, and one error that names both is enough to find it.
    fn report_single_use(&mut self, scope: Scope) {
        let vars = match scope {
            Scope::Fn => &self.fn_vars,
            Scope::Layer => &self.layer_vars,
            Scope::Struct => &self.struct_vars,
        };
        if vars.iter().all(|v| !single_use(v)) {
            return;
        }
        let constants = self.constant_names();
        let in_expr: Vec<bool> = vars.iter().map(|v| v.in_expr).collect();
        let mut reports = Vec::new();
        for kind in [VarKind::Dim, VarKind::Rank, VarKind::Dtype] {
            let names: Vec<&'a str> = vars.iter().map(|v| v.name).collect();
            let singles: Vec<(usize, Span)> = vars
                .iter()
                .enumerate()
                .filter(|(_, v)| single_use(v) && v.kind == kind)
                .map(|(i, v)| (i, v.span))
                .collect();
            if singles.is_empty() {
                continue;
            }
            // Candidates of the same kind: this scope's other variables, the
            // layer's while a method is checked, and for sizes the constants.
            let same_kind: Vec<bool> = vars.iter().map(|v| v.kind == kind).collect();
            let outer: Vec<&'a str> = if scope == Scope::Fn {
                self.layer_vars
                    .iter()
                    .filter(|v| v.kind == kind)
                    .map(|v| v.name)
                    .collect()
            } else {
                Vec::new()
            };
            let consts: &[&'a str] = if kind == VarKind::Dim {
                &constants
            } else {
                &[]
            };
            let best: Vec<Option<&'a str>> = singles
                .iter()
                .map(|&(i, _)| {
                    let candidates = names
                        .iter()
                        .enumerate()
                        .filter(|&(j, _)| j != i && same_kind[j])
                        .map(|(_, &n)| n)
                        .chain(outer.iter().copied())
                        .chain(consts.iter().copied());
                    closest(names[i], candidates)
                })
                .collect();

            // Latest first, so that a pair is reported at its later member.
            let mut done = vec![false; singles.len()];
            for a in (0..singles.len()).rev() {
                if done[a] {
                    continue;
                }
                done[a] = true;
                let (i, span) = singles[a];
                // Unused struct dimensions are not typos of each other: each
                // is reported.
                let partner = (0..a).rev().find(|&b| {
                    let j = singles[b].0;
                    scope != Scope::Struct
                        && !done[b]
                        && (best[a] == Some(names[j]) || best[b] == Some(names[i]))
                });
                let hint_name = match partner {
                    Some(b) => {
                        done[b] = true;
                        Some(names[singles[b].0])
                    }
                    None => best[a],
                };
                reports.push((span, kind, names[i], hint_name, in_expr[i]));
            }
        }
        let owner = match scope {
            Scope::Struct => self.current_struct,
            Scope::Fn | Scope::Layer => None,
        };
        for (span, kind, name, best, in_expr) in reports {
            let (message, hint) = match owner {
                Some(owner) => (
                    format!("dimension `{name}` is not used by any field of `{owner}`"),
                    format!("remove it from `{owner}[…]`, or use it in a field's shape"),
                ),
                None => {
                    // Inside arithmetic (`2 * N`), `_` can't take the name's
                    // place: only the whole dimension can become `_`.
                    let wildcard = if in_expr {
                        "`_` in place of the whole dimension (`_` can't be part of arithmetic)"
                    } else {
                        kind.wildcard_hint()
                    };
                    let hint = match best {
                        Some(best) => format!("did you mean `{best}`? Use {wildcard}"),
                        None => format!("use {wildcard}"),
                    };
                    (format!("{} `{name}` is used only once", kind.noun()), hint)
                }
            };
            self.error(ResolveErrorKind::SingleUseDim, span, message, Some(hint));
        }
    }

    /// The names of the top-level constants, in source order.
    fn constant_names(&self) -> Vec<&'a str> {
        self.item_order
            .iter()
            .copied()
            .filter(|n| {
                self.items
                    .get(n)
                    .is_some_and(|&d| self.kind(d) == DefKind::Const)
            })
            .collect()
    }

    /// An enum's variants and their fields (Stage G2): each name once, and
    /// the field types resolved as a struct's are, with no dimensions of the
    /// enum's own.
    fn visit_enum(&mut self, decl: &efe_parser::EnumDecl<'a>, def: DefId) {
        self.struct_vars.clear();
        self.current_struct = Some(decl.name.name);
        self.declare_type_params(&decl.type_params, def, Scope::Struct);
        self.resolve_bounds(&decl.bounds, decl.name.name, Scope::Struct);
        let mut variants: Vec<Ident<'a>> = Vec::new();
        let defs = self.enum_variants.get(&def.0).cloned().unwrap_or_default();
        for (variant, &(_, vdef)) in decl.variants.iter().zip(&defs) {
            let name = variant.name;
            self.reject_self(name);
            if let Some(first) = variants.iter().find(|s| s.name == name.name).copied() {
                self.duplicate_at(name, first.span);
            } else {
                variants.push(name);
            }
            let mut seen: Vec<Ident<'a>> = Vec::new();
            for field in &variant.fields {
                let fname = field.name;
                self.reject_self(fname);
                if let Some(first) = seen.iter().find(|s| s.name == fname.name).copied() {
                    self.duplicate_at(fname, first.span);
                } else {
                    seen.push(fname);
                }
                self.define(fname, DefKind::Field { owner: vdef });
                self.resolve_type(&field.ty, DimMode::Struct);
            }
        }
        self.report_single_use(Scope::Struct);
        self.struct_vars.clear();
        self.current_struct = None;
    }

    /// A `match`: its value, then each arm in a scope of its own, holding the
    /// names its pattern binds (each once).
    fn visit_match(&mut self, m: &efe_parser::MatchExpr<'a>) {
        use efe_parser::PatternKind;
        self.visit_expr(&m.scrutinee);
        for arm in &m.arms {
            self.push_scope();
            let alts: &[efe_parser::Pattern<'a>] = match &arm.pattern.kind {
                PatternKind::Or(alts) => alts,
                _ => std::slice::from_ref(&arm.pattern),
            };
            let or = alts.len() > 1;
            let mut bound: Vec<Ident<'a>> = Vec::new();
            for alt in alts {
                self.visit_alternative(alt, or, &mut bound);
            }
            self.visit_expr(&arm.body);
            self.pop_scope();
        }
    }

    /// One alternative of an arm's pattern: its enum and variant, the names
    /// it binds (each once; none in an or-pattern, decision 143), and its
    /// constants (decision 154).
    fn visit_alternative(
        &mut self,
        alt: &efe_parser::Pattern<'a>,
        or: bool,
        bound: &mut Vec<Ident<'a>>,
    ) {
        use efe_parser::PatternKind;
        match &alt.kind {
            PatternKind::Variant {
                module,
                enum_name,
                variant,
                fields,
                ..
            } => {
                if let Some(module) = module {
                    if let Some(def) = self.qualified_item(*module, *enum_name) {
                        if self.kind(def) == DefKind::Enum {
                            self.record(enum_name.span, def, Role::Type);
                            self.resolve_variant(def, enum_name.name, *variant);
                        } else {
                            self.wrong_kind(enum_name.name, enum_name.span, def, "an enum");
                        }
                    }
                } else {
                    self.resolve_pattern_variant(*enum_name, *variant);
                }
                for f in fields {
                    if f.bind.name == "_" {
                        continue;
                    }
                    if or {
                        self.error(
                            ResolveErrorKind::OrPatternBinding,
                            f.bind.span,
                            format!(
                                "an or-pattern binds no names, so `{}` isn't bound",
                                f.bind.name
                            ),
                            Some(format!(
                                "write `{}: _` or `..`, or give the variant an arm of its own",
                                f.field.name
                            )),
                        );
                        continue;
                    }
                    if let Some(first) = bound.iter().find(|b| b.name == f.bind.name).copied() {
                        self.duplicate_at(f.bind, first.span);
                        continue;
                    }
                    bound.push(f.bind);
                    self.bind_new(f.bind, DefKind::Local { mutable: false });
                }
            }
            PatternKind::Name(name) => self.resolve_pattern_name(*name),
            PatternKind::Range { start, end } => {
                for b in [start, end].into_iter().flatten() {
                    if let PatternKind::Name(name) = &b.kind {
                        self.resolve_pattern_name(*name);
                    }
                }
            }
            PatternKind::Wild
            | PatternKind::Lit { .. }
            | PatternKind::Or(_)
            | PatternKind::Error => {}
        }
    }

    /// A constant's name in a pattern (decision 154). A pattern never binds
    /// a bare name, so one that names nothing gets decision 147's hint.
    fn resolve_pattern_name(&mut self, name: Ident<'a>) {
        let known = self.lookup_local(name.name).is_some()
            || self.items.contains_key(name.name)
            || self.builtins.contains_key(name.name)
            || self.find_var(name.name).is_some();
        if known {
            self.resolve_value(name.name, name.span);
            return;
        }
        self.error(
            ResolveErrorKind::Undefined,
            name.span,
            format!("`{}` is not defined", name.name),
            Some(
                "a pattern never binds a name: write `_` to match anything, or name a constant"
                    .to_owned(),
            ),
        );
    }

    fn visit_struct(&mut self, decl: &StructDecl<'a>, def: DefId) {
        self.struct_vars.clear();
        self.current_struct = Some(decl.name.name);

        // The dimension list: `struct Batch[B, T]`.
        for &dim in &decl.dims {
            if self.reject_self(dim) {
                continue;
            }
            if let Some(first) = self.struct_vars.iter().find(|v| v.name == dim.name) {
                let first = first.span;
                self.duplicate_at(dim, first);
                continue;
            }
            if let Some(&item) = self.items.get(dim.name) {
                // A field shape naming `D` would mean the item, so the
                // dimension could never be used.
                let is = describe(self.kind(item));
                self.error(
                    ResolveErrorKind::Duplicate,
                    dim.span,
                    format!("`{}` is already {is}", dim.name),
                    Some("give the struct's dimension another name".to_owned()),
                );
                continue;
            }
            let var = self.define(dim, DefKind::DimVar { owner: def });
            self.record(dim.span, var, Role::Dim);
            self.struct_vars.push(SigVar {
                name: dim.name,
                def: var,
                span: dim.span,
                uses: 1,
                kind: VarKind::Dim,
                in_expr: false,
            });
        }

        self.declare_type_params(&decl.type_params, def, Scope::Struct);
        self.resolve_bounds(&decl.bounds, decl.name.name, Scope::Struct);

        let mut seen: Vec<Ident<'a>> = Vec::new();
        for field in &decl.fields {
            let name = field.name;
            self.reject_self(name);
            if let Some(first) = seen.iter().find(|s| s.name == name.name).copied() {
                self.duplicate_at(name, first.span);
            } else {
                seen.push(name);
            }
            self.define(name, DefKind::Field { owner: def });
            self.resolve_type(&field.ty, DimMode::Struct);
        }

        self.report_single_use(Scope::Struct);
        self.struct_vars.clear();
        self.current_struct = None;
    }

    // ----- Statements -----

    fn visit_block(&mut self, block: &Block<'a>) {
        self.push_scope();
        for stmt in &block.stmts {
            self.visit_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.visit_expr(tail);
        }
        self.pop_scope();
    }

    fn visit_stmt(&mut self, stmt: &Stmt<'a>) {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                if let Some(ty) = ty {
                    self.resolve_type(ty, DimMode::Lookup);
                }
                // The value first: `let x = x + 1` reads the outer `x`.
                self.visit_expr(value);
                self.bind_new(*name, DefKind::Local { mutable: *mutable });
            }
            StmtKind::Assign { target, value } => {
                self.visit_expr(target);
                self.visit_expr(value);
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    self.visit_expr(value);
                }
            }
            StmtKind::Expr(expr) => self.visit_expr(expr),
            StmtKind::For { var, iter, body } => {
                self.visit_expr(iter);
                self.push_scope();
                self.bind_new(*var, DefKind::LoopVar);
                self.visit_block(body);
                self.pop_scope();
            }
            StmtKind::While { cond, body } => {
                self.visit_expr(cond);
                self.visit_block(body);
            }
            StmtKind::Error => {}
        }
    }

    /// Declares and binds a `let` or loop variable.
    ///
    /// A local may not take the name of a signature variable in scope: after
    /// `let B = 3;` the value `B` would be 3 while the shape `B` is still the
    /// input's size. That is reported, and the local is still bound, so its
    /// own uses resolve to it.
    fn bind_new(&mut self, name: Ident<'a>, kind: DefKind) {
        if self.reject_self(name) {
            return;
        }
        self.report_shadowing(name);
        let def = self.define(name, kind);
        self.bind(name.name, def);
    }

    /// Reports a local or a parameter that takes the name of a signature
    /// variable in scope: a `let`, a `for` variable, or a method's parameter
    /// named like one of its layer's dimensions.
    fn report_shadowing(&mut self, name: Ident<'a>) {
        if let Some((var_kind, span, in_layer)) = self.find_var(name.name).map(|v| {
            (
                v.kind,
                v.span,
                self.layer_vars.iter().any(|l| l.def == v.def),
            )
        }) {
            let (line, col) = self.position(span);
            let whose = if in_layer {
                "this layer"
            } else {
                "this function"
            };
            self.error(
                ResolveErrorKind::ShadowsSignatureVariable,
                name.span,
                format!(
                    "`{}` is a {} of {whose}; pick another name",
                    name.name,
                    var_kind.noun()
                ),
                Some(format!("declared at {line}:{col}")),
            );
        }
    }

    // ----- Expressions -----

    fn visit_initializer(&mut self, def: DefId, init: &Expr<'a>) {
        self.caller = Some(def);
        self.visit_expr(init);
        self.caller = None;
    }

    fn record_call_site(&mut self, callee: &Expr<'a>, span: Span) {
        let Some(caller) = self.caller else { return };
        let target = match &callee.kind {
            ExprKind::Name(_) => callee.span,
            ExprKind::Field { name, .. } => name.span,
            _ => return,
        };
        self.call_sites.push(CallSite {
            caller,
            target,
            span,
        });
    }

    /// Visits an expression.
    ///
    /// Left-leaning chains (`a + b + c`, `x.a.b`, `f()()`, `x[i][j]`) are walked
    /// down their left spine in a loop, recursing only into the right-hand
    /// parts. The parser allows a chain 1024 levels deep, so this keeps such a
    /// chain to one frame here instead of 1024. Every other recursion passes
    /// through a construct the parser's nesting limit counts. The visiting order
    /// does not matter: an expression binds no names outside its own blocks, and
    /// uses and errors are sorted at the end.
    fn visit_expr(&mut self, expr: &Expr<'a>) {
        let mut cur = expr;
        loop {
            cur = match &cur.kind {
                ExprKind::Binary { op, lhs, rhs } => {
                    // `x |> f32` calls `f32` like `f32(x)` does.
                    if *op == BinaryOp::Pipe {
                        self.record_call_site(rhs, cur.span);
                        self.visit_callee(rhs);
                    } else {
                        self.visit_expr(rhs);
                    }
                    lhs
                }
                ExprKind::Call { callee, args } => {
                    self.record_call_site(callee, cur.span);
                    self.visit_args(args);
                    if self.resolve_conversion(callee) || self.type_args_in_call(callee) {
                        return;
                    }
                    callee
                }
                ExprKind::Index { base, indices } => {
                    self.visit_exprs(indices);
                    base
                }
                ExprKind::Field { base, name } => {
                    if self.resolve_variant_path(base, *name) {
                        return;
                    }
                    if self.resolve_module_value(base, *name) {
                        return;
                    }
                    self.visit_field_name(base, *name);
                    base
                }
                ExprKind::Range {
                    start: Some(start),
                    end,
                } => {
                    if let Some(end) = end {
                        self.visit_expr(end);
                    }
                    start
                }
                ExprKind::Paren(inner) => inner,
                ExprKind::Unary { operand, .. } => operand,
                _ => {
                    self.visit_other(cur);
                    return;
                }
            };
        }
    }

    /// `first[i64](xs)`: a function called with type arguments, which are
    /// inferred (Stage G3a, decision 172). Reported with the hint to annotate
    /// the value, and the function's name resolved; the brackets aren't read
    /// as an index. True if it was one.
    fn type_args_in_call(&mut self, callee: &Expr<'a>) -> bool {
        let ExprKind::Index { base, indices } = &callee.kind else {
            return false;
        };
        let ExprKind::Name(name) = base.kind else {
            return false;
        };
        if self.lookup_local(name).is_some() {
            return false;
        }
        let function = self
            .items
            .get(name)
            .or_else(|| self.builtins.get(name))
            .is_some_and(|&d| matches!(self.kind(d), DefKind::Fn | DefKind::BuiltinFn));
        if !function {
            return false;
        }
        self.resolve_value(name, base.span);
        for index in indices {
            match &index.kind {
                ExprKind::Name(t) => self.resolve_type_name(t, index.span),
                _ => self.visit_expr(index),
            }
        }
        // From the `[` to the `]`, so it never starts where a name does.
        self.error(
            ResolveErrorKind::TypeArgsInCall,
            Span::new(base.span.end, callee.span.end),
            format!("a call doesn't name `{name}`'s type arguments; they are inferred"),
            Some(format!(
                "drop the brackets, and annotate the value if its type isn't clear, as in `let x: i64 = {name}(…);`"
            )),
        );
        true
    }

    /// The expression kinds that are not part of a left spine.
    #[inline(never)]
    fn visit_other(&mut self, expr: &Expr<'a>) {
        match &expr.kind {
            ExprKind::Name(name) => self.resolve_value(name, expr.span),
            ExprKind::Array(items) => self.visit_exprs(items),
            ExprKind::Map(entries) => self.visit_map(entries),
            ExprKind::Range { start: None, end } => {
                if let Some(end) = end {
                    self.visit_expr(end);
                }
            }
            ExprKind::Grad { expr, wrt } => {
                if let Some(caller) = self.caller {
                    if self.differentiated.last() != Some(&caller) {
                        self.differentiated.push(caller);
                    }
                }
                self.visit_expr(expr);
                self.visit_expr(wrt);
            }
            ExprKind::If(if_expr) => {
                self.visit_expr(&if_expr.cond);
                self.visit_block(&if_expr.then_block);
                if let Some(else_branch) = &if_expr.else_branch {
                    self.visit_expr(else_branch);
                }
            }
            ExprKind::Block(block) => self.visit_block(block),
            ExprKind::Match(m) => self.visit_match(m),
            ExprKind::Interp(parts) => {
                for part in parts {
                    if let efe_parser::InterpPart::Hole { expr, .. } = part {
                        self.visit_expr(expr);
                    }
                }
            }
            // Handled by `visit_expr`'s loop, or nothing to resolve.
            ExprKind::Lit(_)
            | ExprKind::Error
            | ExprKind::Binary { .. }
            | ExprKind::Call { .. }
            | ExprKind::Index { .. }
            | ExprKind::Field { .. }
            | ExprKind::Range { .. }
            | ExprKind::Paren(_)
            | ExprKind::Unary { .. } => {}
        }
    }

    /// An expression in callee position: a conversion, or any expression.
    fn visit_callee(&mut self, expr: &Expr<'a>) {
        if !self.resolve_conversion(expr) {
            self.visit_expr(expr);
        }
    }

    /// If `callee` is a dtype used as a conversion (`f32(x)`, `x |> f32`, or a
    /// dtype variable `E(x)`), resolves it and returns true. A local or an item
    /// of the same name comes first, as everywhere: then this returns false
    /// and the name resolves as a value.
    fn resolve_conversion(&mut self, callee: &Expr<'a>) -> bool {
        let ExprKind::Name(name) = callee.kind else {
            return false;
        };
        if self.lookup_local(name).is_some() || self.items.contains_key(name) {
            return false;
        }
        if let Some(&def) = self.builtins.get(name) {
            if self.kind(def) == DefKind::BuiltinType {
                self.record(callee.span, def, Role::Value);
                return true;
            }
            return false;
        }
        if let Some(var) = self.find_var(name) {
            if var.kind == VarKind::Dtype {
                if let Some((def, _)) = self.use_var(name) {
                    self.record(callee.span, def, Role::Value);
                }
                return true;
            }
        }
        false
    }

    fn visit_exprs(&mut self, exprs: &[Expr<'a>]) {
        for expr in exprs {
            self.visit_expr(expr);
        }
    }

    /// A call's argument values, then its labels.
    fn visit_args(&mut self, args: &[Arg<'a>]) {
        for arg in args {
            self.visit_expr(&arg.value);
        }
        self.check_argument_labels(args);
    }

    /// The `name` of `base.name`: checked only for `self.name`, and only when
    /// `self` is in scope (otherwise `self` itself is the error).
    /// `Shape.Circle`, where `Shape` names an enum (no local hides it): the
    /// enum is recorded as a type and the variant as a value, at its own
    /// name. True if `base` named an enum, so it isn't a value to resolve.
    fn resolve_variant_path(&mut self, base: &Expr<'a>, name: Ident<'a>) -> bool {
        if let ExprKind::Field {
            base: qualifier,
            name: enum_name,
        } = &base.kind
        {
            if let ExprKind::Name(module) = qualifier.kind {
                if self.lookup_local(module).is_none() && self.import_target(module).is_some() {
                    let Some(def) = self.qualified_item(
                        Ident {
                            name: module,
                            span: qualifier.span,
                        },
                        *enum_name,
                    ) else {
                        return true;
                    };
                    if self.kind(def) == DefKind::Enum {
                        self.record(enum_name.span, def, Role::Type);
                        self.resolve_variant(def, enum_name.name, name);
                        return true;
                    }
                }
            }
        }
        let ExprKind::Name(enum_name) = base.kind else {
            return false;
        };
        if self.lookup_local(enum_name).is_some() {
            return false;
        }
        let Some(&def) = self
            .items
            .get(enum_name)
            .or_else(|| self.prelude_enums.get(enum_name))
        else {
            return false;
        };
        if self.kind(def) != DefKind::Enum {
            return false;
        }
        self.record(base.span, def, Role::Type);
        self.resolve_variant(def, enum_name, name);
        true
    }

    fn import_target(&self, name: &str) -> Option<SourceId> {
        self.modules
            .get(self.active_module?.0)?
            .imports
            .get(name)
            .copied()
    }

    fn qualified_item(&mut self, module: Ident<'a>, member: Ident<'a>) -> Option<DefId> {
        let Some(id) = self.import_target(module.name) else {
            self.error(
                ResolveErrorKind::UnknownModule,
                member.span,
                format!("module `{}` is not imported", module.name),
                None,
            );
            return None;
        };
        // Built-in prelude functions are in scope within a module, and
        // are not part of that module's exports.
        let def = self.modules[id.0]
            .items
            .get(member.name)
            .copied()
            .filter(|d| self.visibility.contains_key(d));
        match def {
            Some(def) if self.visibility.get(&def) == Some(&true) => Some(def),
            Some(_) => {
                self.error(
                    ResolveErrorKind::PrivateItem,
                    member.span,
                    format!("`{}.{}` is private", module.name, member.name),
                    None,
                );
                None
            }
            None => {
                self.error(
                    ResolveErrorKind::UnknownExport,
                    member.span,
                    format!("module `{}` has no item `{}`", module.name, member.name),
                    None,
                );
                None
            }
        }
    }

    fn resolve_module_value(&mut self, base: &Expr<'a>, member: Ident<'a>) -> bool {
        let ExprKind::Name(name) = base.kind else {
            return false;
        };
        if self.lookup_local(name).is_some() || self.import_target(name).is_none() {
            return false;
        }
        if let Some(def) = self.qualified_item(
            Ident {
                name,
                span: base.span,
            },
            member,
        ) {
            self.record(member.span, def, Role::QualifiedValue);
        }
        true
    }

    /// A pattern's `Shape.Circle`: `Shape` must name an enum.
    fn resolve_pattern_variant(&mut self, enum_name: Ident<'a>, variant: Ident<'a>) {
        let found = self
            .items
            .get(enum_name.name)
            .or_else(|| self.prelude_enums.get(enum_name.name));
        match found {
            Some(&def) if self.kind(def) == DefKind::Enum => {
                self.record(enum_name.span, def, Role::Type);
                self.resolve_variant(def, enum_name.name, variant);
            }
            Some(&def) => self.wrong_kind_hint(
                enum_name.name,
                enum_name.span,
                def,
                "an enum",
                Some(
                    "a pattern names an enum's variant, as in `Shape.Circle(r)`, or is `_`"
                        .to_owned(),
                ),
            ),
            None => self.resolve_type_name(enum_name.name, enum_name.span),
        }
    }

    /// The variant `name` of the enum `def`, or an error naming the closest.
    fn resolve_variant(&mut self, def: DefId, enum_name: &str, name: Ident<'a>) {
        let variants = self.enum_variants.get(&def.0).cloned().unwrap_or_default();
        if let Some(&(_, v)) = variants.iter().find(|(n, _)| *n == name.name) {
            self.record(name.span, v, Role::Value);
            return;
        }
        let hint = closest(name.name, variants.iter().map(|(n, _)| *n))
            .map(|best| format!("did you mean `{enum_name}.{best}`?"));
        self.error(
            ResolveErrorKind::UnknownVariant,
            name.span,
            format!("`{enum_name}` has no variant `{}`", name.name),
            hint,
        );
    }

    fn visit_field_name(&mut self, base: &Expr<'a>, name: Ident<'a>) {
        if matches!(base.kind, ExprKind::Name("self")) && self.self_def.is_some() {
            self.resolve_member(name);
        }
    }

    /// Two `name:` arguments with the same label in one call.
    fn check_argument_labels(&mut self, args: &[Arg<'a>]) {
        let mut seen: Vec<Ident<'a>> = Vec::new();
        for label in args.iter().filter_map(|a| a.name) {
            match seen.iter().find(|s| s.name == label.name).copied() {
                Some(first) => {
                    let (line, col) = self.position(first.span);
                    self.error(
                        ResolveErrorKind::DuplicateArgument,
                        label.span,
                        format!("argument `{}` is given more than once", label.name),
                        Some(format!("first given at {line}:{col}")),
                    );
                }
                None => seen.push(label),
            }
        }
    }

    // ----- Name lookup -----

    /// A name used as a value.
    fn resolve_value(&mut self, name: &'a str, span: Span) {
        if name == "self" {
            self.resolve_self(span);
            return;
        }
        if let Some(def) = self.lookup_local(name) {
            self.record(span, def, Role::Value);
            return;
        }
        if let Some(&def) = self.items.get(name) {
            // Every item is a value: functions, constants, and structs and
            // layers as constructors (`Config(d: 512)`).
            self.record(span, def, Role::Value);
            return;
        }
        if let Some(&def) = self.builtins.get(name) {
            if self.kind(def) == DefKind::BuiltinType {
                let hint = format!("to convert a value, call it: `{name}(x)`");
                self.wrong_kind_hint(name, span, def, "a value", Some(hint));
            } else {
                self.record(span, def, Role::Value);
            }
            return;
        }
        if let Some((def, kind)) = self.use_var(name) {
            match kind {
                // A size is known at run time from the input shapes, so a
                // dimension variable reads as an integer: `zeros(B, T)`.
                VarKind::Dim => self.record(span, def, Role::Value),
                VarKind::Dtype => {
                    let hint = format!("to convert a value, call it: `{name}(x)`");
                    self.wrong_kind_hint(name, span, def, "a value", Some(hint));
                }
                VarKind::Rank | VarKind::Type => self.wrong_kind(name, span, def, "a value"),
            }
            return;
        }
        if let Some(&def) = self.prelude_enums.get(name) {
            // `Option` alone: the checker says it is an enum, not a value.
            self.record(span, def, Role::Value);
            return;
        }
        let hint = self.value_hint(name);
        self.error(
            ResolveErrorKind::Undefined,
            span,
            format!("`{name}` is not defined"),
            hint,
        );
    }

    /// The signature variable `name` in scope, if any: the function's, then
    /// the layer's, then the struct's.
    fn find_var(&self, name: &str) -> Option<&SigVar<'a>> {
        self.fn_vars
            .iter()
            .chain(self.layer_vars.iter())
            .chain(self.struct_vars.iter())
            .find(|v| v.name == name)
    }

    /// Like [`Resolver::find_var`], counting this as one more use of it.
    fn use_var(&mut self, name: &str) -> Option<(DefId, VarKind)> {
        let var = self
            .fn_vars
            .iter_mut()
            .chain(self.layer_vars.iter_mut())
            .chain(self.struct_vars.iter_mut())
            .find(|v| v.name == name)?;
        var.uses = var.uses.saturating_add(1);
        Some((var.def, var.kind))
    }

    fn resolve_self(&mut self, span: Span) {
        if let Some(def) = self.self_def {
            self.record(span, def, Role::Value);
            return;
        }
        let (message, hint) = if self.in_initializer {
            (
                "`self` isn't available in an initializer",
                Some(
                    "an initializer runs while the layer is built; use constants, the layer's sizes and built-ins",
                ),
            )
        } else if self.layer.is_some() {
            (
                "this method has no `self` parameter",
                Some("add `self` as its first parameter: `fn name(self, …)`"),
            )
        } else {
            ("`self` is only available in layer methods", None)
        };
        self.error(
            ResolveErrorKind::SelfUnavailable,
            span,
            message.to_owned(),
            hint.map(str::to_owned),
        );
    }

    /// The hint for an undefined value: a layer member written without `self.`,
    /// or the closest name in scope.
    fn value_hint(&self, name: &str) -> Option<String> {
        if let Some(layer) = &self.layer {
            if layer.members.contains_key(name) && self.in_initializer {
                return Some(format!(
                    "`{name}` is a member of layer `{}`; an initializer can't read other members",
                    layer.name
                ));
            }
            if layer.members.contains_key(name) {
                return Some(if self.self_def.is_some() {
                    format!(
                        "`{name}` is a member of layer `{}`: write `self.{name}`",
                        layer.name
                    )
                } else {
                    format!(
                        "`{name}` is a member of layer `{}`: add `self` as this method's first parameter and write `self.{name}`",
                        layer.name
                    )
                });
            }
        }
        // Candidates by preference; members are offered as `self.member`.
        let locals = self.local_names();
        let members: Vec<&str> = match (&self.layer, self.self_def) {
            (Some(layer), Some(_)) => layer.order.clone(),
            _ => Vec::new(),
        };
        let builtin_fns = self.builtin_order.iter().copied().filter(|n| {
            self.builtins
                .get(n)
                .is_some_and(|&d| self.kind(d) == DefKind::BuiltinFn)
        });
        let candidates: Vec<&str> = locals
            .iter()
            .copied()
            .chain(members.iter().copied())
            .chain(self.item_order.iter().copied())
            .chain(builtin_fns)
            .collect();
        let best = closest(name, candidates.iter().copied())?;
        let is_member = !locals.contains(&best) && members.contains(&best);
        Some(if is_member {
            format!("did you mean `self.{best}`?")
        } else {
            format!("did you mean `{best}`?")
        })
    }

    /// The `name` in `self.name`.
    fn resolve_member(&mut self, name: Ident<'a>) {
        let Some(layer) = &self.layer else { return };
        if let Some(&def) = layer.members.get(name.name) {
            self.record(name.span, def, Role::Member);
            return;
        }
        let message = format!("layer `{}` has no member `{}`", layer.name, name.name);
        let hint = closest(name.name, layer.order.iter().copied())
            .map(|best| format!("did you mean `self.{best}`?"));
        self.error(ResolveErrorKind::UnknownMember, name.span, message, hint);
    }

    /// A type annotation: its name, a struct's dimension arguments, or the
    /// element slot and dimensions of a tensor type.
    fn resolve_type(&mut self, ty: &Type<'a>, mode: DimMode) {
        match &ty.kind {
            TypeKind::Named(name) => self.resolve_type_name(name, ty.span),
            TypeKind::Applied { name, args } => self.resolve_applied(*name, args, mode),
            TypeKind::Qualified(qualified) => self.resolve_qualified_type(qualified, mode),
            TypeKind::Tensor {
                elem,
                elem_span,
                dims,
            } => {
                if let Elem::Var(name) = elem {
                    self.resolve_elem_var(name, *elem_span);
                }
                for dim in dims.iter().flatten() {
                    self.resolve_dim(dim, mode);
                }
                // At most 64 dimensions (decision 194); a rest counts none.
                let n = dims
                    .iter()
                    .flatten()
                    .filter(|d| !matches!(d.kind, DimKind::Rest(_)))
                    .count();
                if n > efe_parser::MAX_RANK {
                    self.rank_limit(n, ty.span);
                }
            }
            TypeKind::Error => {}
        }
    }

    fn resolve_qualified_type(&mut self, qualified: &efe_parser::QualifiedType<'a>, mode: DimMode) {
        let ty = &qualified.ty;
        let member = match &ty.kind {
            TypeKind::Named(name) => Ident {
                name,
                span: ty.span,
            },
            TypeKind::Applied { name, .. } => *name,
            _ => return,
        };
        let def = self
            .qualified_item(qualified.module, member)
            .filter(|&def| {
                if matches!(
                    self.kind(def),
                    DefKind::Struct | DefKind::Enum | DefKind::Layer
                ) {
                    true
                } else {
                    self.wrong_kind(member.name, member.span, def, "a type");
                    false
                }
            });
        if let TypeKind::Applied { args, .. } = &ty.kind {
            let params = def.and_then(|def| self.applied_params(member, args.len(), Some(def)));
            self.resolve_applied_args(member, args, mode, params);
        } else if let Some(def) = def {
            self.record(member.span, def, Role::Type);
        }
    }

    /// A map literal's keys and values (Stage G3c), out of line: `visit_expr`
    /// is the recursion path.
    #[inline(never)]
    fn visit_map(&mut self, entries: &[(Expr<'a>, Expr<'a>)]) {
        for (k, v) in entries {
            self.visit_expr(k);
            self.visit_expr(v);
        }
    }

    /// A name used as a type: a struct, a layer, a built-in type, or a dtype
    /// variable of the signature (`-> E`). Locals do not take part.
    fn resolve_type_name(&mut self, name: &'a str, span: Span) {
        // `_` is a type not written down (decision 126, as `-> _`), not a
        // name: nothing to resolve.
        if name == "_" {
            return;
        }
        if let Some(&def) = self.items.get(name) {
            if matches!(
                self.kind(def),
                DefKind::Struct | DefKind::Layer | DefKind::Enum
            ) {
                self.record(span, def, Role::Type);
            } else {
                self.wrong_kind(name, span, def, "a type");
            }
            return;
        }
        if let Some(&def) = self.builtins.get(name) {
            if self.kind(def) == DefKind::BuiltinType {
                self.record(span, def, Role::Type);
            } else {
                self.wrong_kind(name, span, def, "a type");
            }
            return;
        }
        if let Some((def, kind)) = self.use_var(name) {
            if matches!(kind, VarKind::Dtype | VarKind::Type) {
                self.record(span, def, Role::Type);
            } else {
                self.wrong_kind(name, span, def, "a type");
            }
            return;
        }
        if let Some(&def) = self.prelude_enums.get(name) {
            self.record(span, def, Role::Type);
            return;
        }
        let types = self
            .item_order
            .iter()
            .copied()
            .filter(|n| {
                self.items.get(n).is_some_and(|&d| {
                    matches!(
                        self.kind(d),
                        DefKind::Struct | DefKind::Layer | DefKind::Enum
                    )
                })
            })
            .chain(prelude::TYPES.iter().copied());
        let hint = closest(name, types)
            .map(|best| format!("did you mean `{best}`?"))
            .or_else(|| {
                // A name that looks like a type parameter (decision 161): a
                // misspelled type is never declared by its first use.
                (self.in_fn && name.len() <= 2 && name.starts_with(|c: char| c.is_ascii_uppercase()))
                    .then(|| format!("to make the function generic, declare it: `[type {name}]` after the function's name"))
            });
        self.error(
            ResolveErrorKind::UndefinedType,
            span,
            format!("type `{name}` is not defined"),
            hint,
        );
    }

    /// `Name[args]`: a struct, enum or generic type named with its
    /// arguments (Stage G3a). Each argument is read by the declaration's
    /// parameter at its place: a size (resolved like any dimension of the
    /// same position, so in a signature it may declare a variable) or a type
    /// (a bare name is then a type name, never a new variable: decision 161).
    /// With the wrong number of arguments, or on something that takes none,
    /// the error is at the name, which then has no use.
    /// The arity check of `Name[…]` with `given` arguments: records the
    /// name's use, reports a wrong count, and gives the declaration's
    /// sizes and types when it has places. Out of line: `resolve_applied`
    /// recurses once per level of nested type arguments, so its own frame
    /// stays small.
    #[inline(never)]
    fn applied_params(
        &mut self,
        name: Ident<'a>,
        given: usize,
        qualified: Option<DefId>,
    ) -> Option<(usize, usize)> {
        let arity_error = |this: &mut Self, message: String, hint: String| {
            this.error(ResolveErrorKind::DimArity, name.span, message, Some(hint));
        };
        let generic = qualified.or_else(|| {
            self.items
                .get(name.name)
                .copied()
                .or_else(|| self.prelude_enums.get(name.name).copied())
        });
        let mut params: Option<(usize, usize)> = None;
        match (generic, self.builtins.get(name.name)) {
            (Some(def), _) => match self.kind(def) {
                DefKind::Struct | DefKind::Enum => {
                    let (dims, types) = self.item_params.get(&def.0).copied().unwrap_or((0, 0));
                    params = Some((dims, types));
                    let wanted = dims + types;
                    if wanted == given {
                        self.record(name.span, def, Role::Type);
                    } else if wanted == 0 {
                        arity_error(
                            self,
                            format!("`{}` takes no arguments", name.name),
                            format!("write `{}`", name.name),
                        );
                    } else {
                        let was = if given == 1 { "was" } else { "were" };
                        let what = match (dims, types) {
                            (d, 0) => {
                                format!("{d} {}", if d == 1 { "dimension" } else { "dimensions" })
                            }
                            (0, t) => format!(
                                "{t} type {}",
                                if t == 1 { "argument" } else { "arguments" }
                            ),
                            (d, t) => format!(
                                "{} arguments ({d} {}, then {t} {})",
                                d + t,
                                if d == 1 { "size" } else { "sizes" },
                                if t == 1 { "type" } else { "types" }
                            ),
                        };
                        arity_error(
                            self,
                            format!("`{}` takes {what}, but {given} {was} given", name.name),
                            format!(
                                "write all of them, `_` for any you don't need to name, or `{}` alone",
                                name.name
                            ),
                        );
                    }
                }
                DefKind::Layer => arity_error(
                    self,
                    format!("layer `{}` takes no dimensions", name.name),
                    "a layer's dimensions come from its members' types".to_owned(),
                ),
                _ => self.wrong_kind(name.name, name.span, def, "a type"),
            },
            // `list[T]`: one type argument (Stage G3b).
            (None, Some(&def)) if name.name == "list" => {
                params = Some((0, 1));
                if given == 1 {
                    self.record(name.span, def, Role::Type);
                } else {
                    arity_error(
                        self,
                        format!(
                            "`list` takes 1 type argument, but {given} {} given",
                            if given == 1 { "was" } else { "were" }
                        ),
                        "write the element type, as in `list[i64]`".to_owned(),
                    );
                }
            }
            // `map[K, V]`: two type arguments (Stage G3c).
            (None, Some(&def)) if name.name == "map" => {
                params = Some((0, 2));
                if given == 2 {
                    self.record(name.span, def, Role::Type);
                } else {
                    arity_error(
                        self,
                        format!(
                            "`map` takes 2 type arguments, but {given} {} given",
                            if given == 1 { "was" } else { "were" }
                        ),
                        "write the key and value types, as in `map[str, i64]`".to_owned(),
                    );
                }
            }
            (None, Some(&def)) if self.kind(def) == DefKind::BuiltinType => arity_error(
                self,
                format!("`{}` takes no dimensions", name.name),
                format!("for a tensor, write `tensor[{}; …]`", name.name),
            ),
            _ if self
                .find_var(name.name)
                .is_some_and(|v| matches!(v.kind, VarKind::Dtype | VarKind::Type)) =>
            {
                // `E[N]`: counted as a use of `E`, so the guard stays quiet,
                // but the name carries the error, not a use. An element type
                // makes a tensor with `tensor[E; …]`; a type variable stands
                // alone.
                let dtype = self
                    .find_var(name.name)
                    .is_some_and(|v| matches!(v.kind, VarKind::Dtype));
                self.use_var(name.name);
                let hint = if dtype {
                    format!("for a tensor, write `tensor[{}; …]`", name.name)
                } else {
                    format!("write `{}` alone", name.name)
                };
                arity_error(self, format!("`{}` takes no arguments", name.name), hint);
            }
            _ => self.resolve_type_name(name.name, name.span),
        }
        params
    }

    /// A tensor type with `n` dimensions, past the limit (decision 194).
    #[inline(never)]
    fn rank_limit(&mut self, n: usize, at: Span) {
        self.error(
            ResolveErrorKind::RankLimit,
            at,
            format!(
                "a tensor has at most {} dimensions, and this type has {n}",
                efe_parser::MAX_RANK
            ),
            Some("use `..` for any number of dimensions, as in `tensor[f32; ..]`".to_owned()),
        );
    }

    /// A type where a size goes, as in `Batch[i64, 3]`'s `i64`.
    #[inline(never)]
    fn size_not_type(&mut self, name: Ident<'a>, at: Span) {
        self.error(
            ResolveErrorKind::WrongKind,
            at,
            "a size goes here, not a type".to_owned(),
            Some(format!("`{}`'s parameter here is a size", name.name)),
        );
    }

    /// A type argument at a type's place, written as a size would be: a
    /// name is a type; `_` is unknown; anything else is an error.
    #[inline(never)]
    fn type_place_dim(&mut self, name: Ident<'a>, dim: &efe_parser::Dim<'a>) {
        match &dim.kind {
            DimKind::Named(n) => self.resolve_type_name(n, dim.span),
            DimKind::Unknown => {}
            _ => self.error(
                ResolveErrorKind::WrongKind,
                dim.span,
                "a type goes here, not a size".to_owned(),
                Some(format!("`{}`'s parameter here is a type", name.name)),
            ),
        }
    }

    /// An argument at a size's place, or of a name that takes none.
    #[inline(never)]
    fn size_place_dim(
        &mut self,
        name: Ident<'a>,
        dim: &efe_parser::Dim<'a>,
        has_places: bool,
        mode: DimMode,
    ) {
        // `B[i64, 3]`: a type's name where a size goes.
        let names_type = match &dim.kind {
            DimKind::Named(n) => {
                self.builtins
                    .get(n)
                    .or_else(|| self.items.get(n))
                    .is_some_and(|&d| {
                        matches!(
                            self.kind(d),
                            DefKind::BuiltinType | DefKind::Struct | DefKind::Enum
                        )
                    })
                    || self
                        .find_var(n)
                        .is_some_and(|v| matches!(v.kind, VarKind::Type))
            }
            _ => false,
        };
        match (names_type, has_places, &dim.kind) {
            (true, true, _) => self.size_not_type(name, dim.span),
            // After an arity error (`T[i64]`), a type's name is read as the
            // type, not as a new size.
            (true, false, DimKind::Named(n)) => self.resolve_type_name(n, dim.span),
            _ => self.resolve_dim(dim, mode),
        }
    }

    fn resolve_applied(&mut self, name: Ident<'a>, args: &[TypeArg<'a>], mode: DimMode) {
        let params = self.applied_params(name, args.len(), None);
        self.resolve_applied_args(name, args, mode, params);
    }

    fn resolve_applied_args(
        &mut self,
        name: Ident<'a>,
        args: &[TypeArg<'a>],
        mode: DimMode,
        params: Option<(usize, usize)>,
    ) {
        for (i, arg) in args.iter().enumerate() {
            let type_place = params.is_some_and(|(dims, _)| i >= dims);
            match (arg, type_place) {
                (TypeArg::Type(ty), true) => self.resolve_type(ty, mode),
                (TypeArg::Type(ty), false) => {
                    self.resolve_type(ty, mode);
                    if params.is_some() {
                        self.size_not_type(name, ty.span);
                    }
                }
                (TypeArg::Dim(dim), true) => self.type_place_dim(name, dim),
                (TypeArg::Dim(dim), false) => {
                    self.size_place_dim(name, dim, params.is_some(), mode)
                }
            }
        }
    }

    /// A dtype variable in the element slot of a tensor type, such as the `E`
    /// of `tensor[E; ..S]`. Signatures declared theirs beforehand (see
    /// [`Resolver::declare_dtype_vars`]), so here it is only looked up.
    fn resolve_elem_var(&mut self, name: &'a str, span: Span) {
        if let Some(&def) = self.items.get(name) {
            self.wrong_kind(name, span, def, "an element type");
            return;
        }
        if let Some(&def) = self.builtins.get(name) {
            self.wrong_kind(name, span, def, "an element type");
            return;
        }
        // Signature variables before locals, as in shapes: a local that took
        // a variable's name was already reported, and must not cascade.
        match self.use_var(name) {
            Some((def, VarKind::Dtype)) => {
                self.record(span, def, Role::Type);
                return;
            }
            Some((def, _)) => {
                self.wrong_kind(name, span, def, "an element type");
                return;
            }
            None => {}
        }
        if let Some(def) = self.lookup_local(name) {
            self.wrong_kind(name, span, def, "an element type");
            return;
        }
        if self.signature_params.contains(&name) {
            self.error(
                ResolveErrorKind::WrongKind,
                span,
                format!("`{name}` is a parameter, not an element type"),
                None,
            );
            return;
        }
        let hint = if self.in_fn {
            "a dtype variable is declared by its first use in the function's signature"
        } else {
            "only a function's signature can declare a dtype variable"
        };
        self.error(
            ResolveErrorKind::UndefinedType,
            span,
            format!("dtype variable `{name}` is not defined"),
            Some(hint.to_owned()),
        );
    }

    /// The names in a tensor dimension or a dimension argument: a name, a rank
    /// variable (`..S`), or every name inside dimension arithmetic.
    ///
    /// Arithmetic is walked with a work list, not recursion: a dimension tree
    /// may be about [`MAX_EXPR_DEPTH`](efe_parser::MAX_EXPR_DEPTH) levels deep.
    /// Names are taken left to right, so the first occurrence of a new name is
    /// the one that declares it.
    fn resolve_dim(&mut self, dim: &Dim<'a>, mode: DimMode) {
        // Each entry: a dimension, and whether it is inside arithmetic.
        let mut work = vec![(dim, false)];
        while let Some((dim, inside)) = work.pop() {
            match &dim.kind {
                DimKind::Named(name) => self.resolve_dim_name(name, dim.span, mode, inside),
                DimKind::Rest(Some(name)) => self.resolve_rank_var(*name, mode),
                DimKind::Binary { lhs, rhs, .. } => {
                    work.push((rhs, true));
                    work.push((lhs, true));
                }
                DimKind::Fixed(_) | DimKind::Unknown | DimKind::Rest(None) => {}
            }
        }
    }

    /// A name in a tensor shape: a dimension variable or a constant, or, in a
    /// signature, a new dimension variable. `inside` says whether the name is
    /// an operand of dimension arithmetic.
    fn resolve_dim_name(&mut self, name: &'a str, span: Span, mode: DimMode, inside: bool) {
        if let Some((def, kind)) = self.use_var(name) {
            if kind == VarKind::Dim {
                self.record(span, def, Role::Dim);
            } else {
                self.wrong_kind(name, span, def, "a dimension");
            }
            return;
        }
        if let Some(&def) = self.items.get(name) {
            if self.kind(def) == DefKind::Const {
                self.record(span, def, Role::Dim);
            } else {
                self.wrong_kind(name, span, def, "a dimension");
            }
            return;
        }
        if let Some(def) = self.lookup_local(name) {
            self.wrong_kind(name, span, def, "a dimension");
            return;
        }
        if self.signature_params.contains(&name) {
            // `fn f(n, x: tensor[f32; n])`: the parameters are not bound yet
            // while the signature is read, but `n` must not quietly become a
            // dimension variable beside the parameter. The body gives the same
            // error through the local lookup above.
            self.error(
                ResolveErrorKind::WrongKind,
                span,
                format!("`{name}` is a parameter, not a dimension"),
                None,
            );
            return;
        }
        match mode {
            DimMode::Declare { owner, layer } => {
                let def = self.define(Ident { name, span }, DefKind::DimVar { owner });
                let var = SigVar {
                    name,
                    def,
                    span,
                    uses: 1,
                    kind: VarKind::Dim,
                    in_expr: inside,
                };
                if layer {
                    self.layer_vars.push(var);
                } else {
                    self.fn_vars.push(var);
                }
                self.record(span, def, Role::Dim);
            }
            DimMode::Struct | DimMode::Lookup => {
                let constants = self.constant_names();
                let candidates = self
                    .fn_vars
                    .iter()
                    .chain(self.layer_vars.iter())
                    .chain(self.struct_vars.iter())
                    .filter(|v| v.kind == VarKind::Dim)
                    .map(|v| v.name)
                    .chain(constants.iter().copied());
                let hint = match (closest(name, candidates), mode, self.current_struct) {
                    (Some(best), _, _) => format!("did you mean `{best}`?"),
                    (None, DimMode::Struct, Some(owner)) => format!(
                        "a field's dimension must be a constant or one of `{owner}`'s: declare it as `struct {owner}[…, {name}]`"
                    ),
                    _ => "a dimension here must be a constant, or a dimension variable from the function's or layer's signature".to_owned(),
                };
                self.error(
                    ResolveErrorKind::UndefinedDim,
                    span,
                    format!("dimension `{name}` is not defined"),
                    Some(hint),
                );
            }
        }
    }

    /// The `S` of `..S`: a rank variable. Only a function's signature declares
    /// one; anywhere else it must already exist.
    fn resolve_rank_var(&mut self, name: Ident<'a>, mode: DimMode) {
        let Ident { name, span } = name;
        if let Some((def, kind)) = self.use_var(name) {
            if kind == VarKind::Rank {
                self.record(span, def, Role::Dim);
            } else {
                self.wrong_kind(name, span, def, "a rank variable");
            }
            return;
        }
        if let Some(&def) = self.items.get(name) {
            self.wrong_kind(name, span, def, "a rank variable");
            return;
        }
        if let Some(def) = self.lookup_local(name) {
            self.wrong_kind(name, span, def, "a rank variable");
            return;
        }
        if self.signature_params.contains(&name) {
            self.error(
                ResolveErrorKind::WrongKind,
                span,
                format!("`{name}` is a parameter, not a rank variable"),
                None,
            );
            return;
        }
        match mode {
            DimMode::Declare {
                owner,
                layer: false,
            } => {
                let def = self.define(Ident { name, span }, DefKind::RankVar { owner });
                self.fn_vars.push(SigVar {
                    name,
                    def,
                    span,
                    uses: 1,
                    kind: VarKind::Rank,
                    in_expr: false,
                });
                self.record(span, def, Role::Dim);
            }
            _ => {
                let hint = if self.in_fn {
                    "a rank variable is declared by its first use in the function's signature"
                } else {
                    "only a function's signature can declare a rank variable; use `..` for any number of dimensions"
                };
                self.error(
                    ResolveErrorKind::UndefinedDim,
                    span,
                    format!("rank variable `{name}` is not defined"),
                    Some(hint.to_owned()),
                );
            }
        }
    }

    // ----- Errors -----

    fn position(&self, span: Span) -> (u32, u32) {
        self.source_lines
            .as_ref()
            .and_then(|lines| lines.start(span))
            .unwrap_or_else(|| self.lines.position(span.start))
    }

    fn error(&mut self, kind: ResolveErrorKind, span: Span, message: String, hint: Option<String>) {
        let (line, col) = self.position(span);
        self.errors.push(ResolveError {
            kind,
            message,
            span,
            line,
            col,
            hint,
        });
    }

    /// `name` resolved to `def`, which is not `wanted` ("a type", "a value",
    /// "a dimension").
    fn wrong_kind(&mut self, name: &str, span: Span, def: DefId, wanted: &str) {
        self.wrong_kind_hint(name, span, def, wanted, None);
    }

    /// Like [`Resolver::wrong_kind`], with a hint.
    fn wrong_kind_hint(
        &mut self,
        name: &str,
        span: Span,
        def: DefId,
        wanted: &str,
        hint: Option<String>,
    ) {
        let is = describe(self.kind(def));
        self.error(
            ResolveErrorKind::WrongKind,
            span,
            format!("`{name}` is {is}, not {wanted}"),
            hint,
        );
    }

    /// A second declaration of `name`; `first` is the one that counts.
    fn duplicate(&mut self, name: Ident<'a>, first: DefId) {
        let first_span = self
            .defs
            .get(first.0 as usize)
            .and_then(|d| d.span)
            .unwrap_or_default();
        self.duplicate_at(name, first_span);
    }

    fn duplicate_at(&mut self, name: Ident<'a>, first: Span) {
        let (line, col) = self.position(first);
        self.error(
            ResolveErrorKind::Duplicate,
            name.span,
            format!("`{}` is defined more than once", name.name),
            Some(format!("first defined at {line}:{col}")),
        );
    }
}

/// "a function", "a constant", … for messages.
fn describe(kind: DefKind) -> &'static str {
    match kind {
        DefKind::Fn => "a function",
        DefKind::Layer => "a layer",
        DefKind::Struct => "a struct",
        DefKind::Enum => "an enum",
        DefKind::Variant { .. } => "a variant",
        DefKind::Const => "a constant",
        DefKind::Member { .. } => "a layer member",
        DefKind::Field { .. } => "a struct field",
        DefKind::Param { .. } | DefKind::SelfParam { .. } => "a parameter",
        DefKind::Local { .. } => "a local variable",
        DefKind::LoopVar => "a loop variable",
        DefKind::DimVar { .. } => "a dimension variable",
        DefKind::RankVar { .. } => "a rank variable",
        DefKind::DtypeVar { .. } => "a dtype variable",
        DefKind::TypeVar { .. } => "a type variable",
        DefKind::BuiltinFn => "a built-in function",
        DefKind::BuiltinType => "a built-in type",
    }
}

/// `std.name`, the prelude's `name` where a program has its own (decision
/// 189). Interned, one string per name for the life of the process.
fn std_name(name: &str) -> &'static str {
    use std::sync::{LazyLock, Mutex, PoisonError};
    static NAMES: LazyLock<Mutex<HashMap<String, &'static str>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    names
        .entry(name.to_owned())
        .or_insert_with(|| Box::leak(format!("std.{name}").into_boxed_str()))
}

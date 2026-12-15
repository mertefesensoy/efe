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
    Arg, Block, Dim, DimKind, Expr, ExprKind, File, FnDecl, Ident, ItemKind, LayerDecl, MemberKind,
    Span, Stmt, StmtKind, StructDecl, Type, TypeKind,
};

use crate::error::{ResolveError, ResolveErrorKind};
use crate::lines::LineIndex;
use crate::suggest::closest;
use crate::{Def, DefId, DefKind, MemberRole, ResolveOutput, Role, Use, prelude};

const SELF_PLACEMENT: &str = "`self` can only be the first parameter of a layer method";

/// How a dimension name that is not yet known is treated.
#[derive(Debug, Clone, Copy)]
enum DimMode {
    /// In a signature: it declares a dimension variable of `owner`. `layer`
    /// says whether it belongs to the whole layer (a member's type) or to one
    /// function or method.
    Declare { owner: DefId, layer: bool },
    /// Anywhere else: it must already exist.
    Lookup,
}

/// A dimension variable of the current function or layer, with the number of
/// times it has been named so far (its declaration included).
struct DimSlot<'a> {
    name: &'a str,
    def: DefId,
    span: Span,
    uses: u32,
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

pub(crate) struct Resolver<'a> {
    lines: LineIndex<'a>,
    defs: Vec<Def<'a>>,
    uses: Vec<Use>,
    errors: Vec<ResolveError>,
    /// Built-ins by name, and their names in prelude order.
    builtins: HashMap<&'a str, DefId>,
    builtin_order: Vec<&'a str>,
    /// Top-level items by name (the first, if one is duplicated), and their
    /// names in source order.
    items: HashMap<&'a str, DefId>,
    item_order: Vec<&'a str>,
    /// Every live binding of each local name, innermost last.
    locals: HashMap<&'a str, Vec<DefId>>,
    /// The names each open scope bound, innermost scope last.
    scopes: Vec<Vec<&'a str>>,
    /// Dimension variables of the current layer and of the current function,
    /// in declaration order.
    layer_dims: Vec<DimSlot<'a>>,
    fn_dims: Vec<DimSlot<'a>>,
    /// The layer being visited, if any.
    layer: Option<LayerCtx<'a>>,
    /// The current method's `self`, if it declared one.
    self_def: Option<DefId>,
    /// The parameter names of the signature being read, which are not bound
    /// yet but must not become dimension variables.
    signature_params: Vec<&'a str>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self {
            lines: LineIndex::new(src),
            defs: Vec::new(),
            uses: Vec::new(),
            errors: Vec::new(),
            builtins: HashMap::new(),
            builtin_order: Vec::new(),
            items: HashMap::new(),
            item_order: Vec::new(),
            locals: HashMap::new(),
            scopes: Vec::new(),
            layer_dims: Vec::new(),
            fn_dims: Vec::new(),
            layer: None,
            self_def: None,
            signature_params: Vec::new(),
        }
    }

    pub(crate) fn run(mut self, file: &File<'a>) -> ResolveOutput<'a> {
        for &name in prelude::FUNCTIONS {
            self.declare_builtin(name, DefKind::BuiltinFn);
        }
        for &name in prelude::TYPES {
            self.declare_builtin(name, DefKind::BuiltinType);
        }

        // Pass 1: every top-level item, so they are visible in any order.
        let mut item_defs = Vec::with_capacity(file.items.len());
        for item in &file.items {
            let (name, kind) = match &item.kind {
                ItemKind::Fn(decl) => (decl.name, DefKind::Fn),
                ItemKind::Layer(decl) => (decl.name, DefKind::Layer),
                ItemKind::Struct(decl) => (decl.name, DefKind::Struct),
                ItemKind::Const(decl) => (decl.name, DefKind::Const),
                ItemKind::Error => {
                    item_defs.push(None);
                    continue;
                }
            };
            self.reject_self(name);
            let def = self.define(name, kind);
            match self.items.get(name.name) {
                Some(&first) => self.duplicate(name, first),
                None => {
                    self.items.insert(name.name, def);
                    self.item_order.push(name.name);
                }
            }
            item_defs.push(Some(def));
        }

        // Pass 2: the insides of every item.
        for (item, def) in file.items.iter().zip(item_defs) {
            let Some(def) = def else { continue };
            match &item.kind {
                ItemKind::Fn(decl) => self.visit_fn(decl, def, false),
                ItemKind::Layer(decl) => self.visit_layer(decl, def),
                ItemKind::Struct(decl) => self.visit_struct(decl, def),
                ItemKind::Const(decl) => {
                    if let Some(ty) = &decl.ty {
                        self.resolve_type(ty, DimMode::Lookup);
                    }
                    self.visit_expr(&decl.value);
                }
                ItemKind::Error => {}
            }
        }

        // Stable sorts: a name's use and its error never share a start offset,
        // and every name has one span.
        self.uses.sort_by_key(|u| u.span.start);
        self.errors.sort_by_key(|e| e.span.start);
        ResolveOutput {
            defs: self.defs,
            uses: self.uses,
            diagnostics: self.errors,
        }
    }

    // ----- Declarations -----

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
        self.fn_dims.clear();
        self.self_def = None;

        // The signature first: it declares the dimension variables.
        let mode = DimMode::Declare {
            owner: def,
            layer: false,
        };
        self.signature_params = decl.params.iter().map(|p| p.name.name).collect();
        for param in &decl.params {
            if let Some(ty) = &param.ty {
                self.resolve_type(ty, mode);
            }
        }
        if let Some(ret) = &decl.ret {
            self.resolve_type(ret, mode);
        }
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
            let param_def = self.define(name, DefKind::Param { function: def });
            self.bind(name.name, param_def);
        }
        self.visit_block(&decl.body);
        self.pop_scope();

        self.report_single_use_dims(false);
        self.self_def = None;
        self.fn_dims.clear();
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
        self.layer_dims.clear();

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
        for (member, member_def) in decl.members.iter().zip(member_defs) {
            if let MemberKind::Fn(f) = &member.kind {
                self.visit_fn(f, member_def, true);
            }
        }

        self.report_single_use_dims(true);
        self.layer = None;
        self.layer_dims.clear();
    }

    /// Reports each dimension variable of the function (`layer` false) or the
    /// layer (`layer` true) that is named only once. Such a variable relates
    /// nothing to anything, so it is either a typo for another dimension or
    /// should be `_`.
    ///
    /// In `fn f(x: tensor[f16; B, T], y: tensor[f16; B, Tt])` both `T` and `Tt`
    /// are used once, but there is one typo. Two single-use variables are a
    /// pair when either is the closest name to the other; the relation is
    /// checked both ways because a one-letter name (`T`) has no closest name
    /// of its own. A pair gets one error, at the later of the two, suggesting
    /// the earlier: the checker can't know which spelling is the typo, and one
    /// error that names both is enough to find it.
    fn report_single_use_dims(&mut self, layer: bool) {
        let slots = if layer {
            &self.layer_dims
        } else {
            &self.fn_dims
        };
        if slots.iter().all(|s| s.uses != 1) {
            return;
        }
        let names: Vec<&'a str> = slots.iter().map(|s| s.name).collect();
        let singles: Vec<(usize, Span)> = slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.uses == 1)
            .map(|(i, s)| (i, s.span))
            .collect();
        // The other dimensions in scope: the layer's, while a method is being
        // checked, then the constants, in source order.
        let outer: Vec<&'a str> = if layer {
            Vec::new()
        } else {
            self.layer_dims.iter().map(|s| s.name).collect()
        };
        let constants = self.constant_names();

        // The closest other name to each single-use variable, if any.
        let best: Vec<Option<&'a str>> = singles
            .iter()
            .map(|&(i, _)| {
                let candidates = names
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .map(|(_, &n)| n)
                    .chain(outer.iter().copied())
                    .chain(constants.iter().copied());
                closest(names[i], candidates)
            })
            .collect();

        // Latest first, so that a pair is reported at its later member.
        let mut done = vec![false; singles.len()];
        let mut reports = Vec::new();
        for a in (0..singles.len()).rev() {
            if done[a] {
                continue;
            }
            done[a] = true;
            let (i, span) = singles[a];
            let partner = (0..a).rev().find(|&b| {
                let j = singles[b].0;
                !done[b] && (best[a] == Some(names[j]) || best[b] == Some(names[i]))
            });
            let hint_name = match partner {
                Some(b) => {
                    done[b] = true;
                    Some(names[singles[b].0])
                }
                None => best[a],
            };
            reports.push((span, names[i], hint_name));
        }
        for (span, name, best) in reports.into_iter().rev() {
            let hint = match best {
                Some(best) => {
                    format!("did you mean `{best}`? Use `_` for an unconstrained dimension")
                }
                None => "use `_` for an unconstrained dimension".to_owned(),
            };
            self.error(
                ResolveErrorKind::SingleUseDim,
                span,
                format!("dimension `{name}` is used only once"),
                Some(hint),
            );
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

    fn visit_struct(&mut self, decl: &StructDecl<'a>, def: DefId) {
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
            self.resolve_type(&field.ty, DimMode::Lookup);
        }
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
    fn bind_new(&mut self, name: Ident<'a>, kind: DefKind) {
        if self.reject_self(name) {
            return;
        }
        let def = self.define(name, kind);
        self.bind(name.name, def);
    }

    // ----- Expressions -----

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
                ExprKind::Binary { lhs, rhs, .. } => {
                    self.visit_expr(rhs);
                    lhs
                }
                ExprKind::Call { callee, args } => {
                    self.visit_args(args);
                    callee
                }
                ExprKind::Index { base, indices } => {
                    self.visit_exprs(indices);
                    base
                }
                ExprKind::Field { base, name } => {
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

    /// The expression kinds that are not part of a left spine.
    #[inline(never)]
    fn visit_other(&mut self, expr: &Expr<'a>) {
        match &expr.kind {
            ExprKind::Name(name) => self.resolve_value(name, expr.span),
            ExprKind::Array(items) => self.visit_exprs(items),
            ExprKind::Range { start: None, end } => {
                if let Some(end) = end {
                    self.visit_expr(end);
                }
            }
            ExprKind::Grad { expr, wrt } => {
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
                    let (line, col) = self.lines.position(first.span.start);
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
                self.wrong_kind(name, span, def, "a value");
            } else {
                self.record(span, def, Role::Value);
            }
            return;
        }
        if let Some(def) = self.use_dim(name) {
            // Dimension variables are not values (yet): say what `B` is.
            self.wrong_kind(name, span, def, "a value");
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

    /// The dimension variable `name` of the current function or layer, if any,
    /// counting this as one more use of it.
    fn use_dim(&mut self, name: &str) -> Option<DefId> {
        let slot = self
            .fn_dims
            .iter_mut()
            .chain(self.layer_dims.iter_mut())
            .find(|s| s.name == name)?;
        slot.uses = slot.uses.saturating_add(1);
        Some(slot.def)
    }

    fn resolve_self(&mut self, span: Span) {
        if let Some(def) = self.self_def {
            self.record(span, def, Role::Value);
            return;
        }
        let (message, hint) = if self.layer.is_some() {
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

    /// A type annotation: its name, or the dimensions of a tensor type.
    fn resolve_type(&mut self, ty: &Type<'a>, mode: DimMode) {
        match &ty.kind {
            TypeKind::Named(name) => self.resolve_type_name(name, ty.span),
            TypeKind::Tensor {
                dims: Some(dims), ..
            } => {
                for dim in dims {
                    self.resolve_dim(dim, mode);
                }
            }
            TypeKind::Tensor { dims: None, .. } | TypeKind::Error => {}
        }
    }

    /// A name used as a type: a struct, a layer, or a built-in type. Locals do
    /// not take part.
    fn resolve_type_name(&mut self, name: &'a str, span: Span) {
        if let Some(&def) = self.items.get(name) {
            if matches!(self.kind(def), DefKind::Struct | DefKind::Layer) {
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
        let types = self
            .item_order
            .iter()
            .copied()
            .filter(|n| {
                self.items
                    .get(n)
                    .is_some_and(|&d| matches!(self.kind(d), DefKind::Struct | DefKind::Layer))
            })
            .chain(prelude::TYPES.iter().copied());
        let hint = closest(name, types).map(|best| format!("did you mean `{best}`?"));
        self.error(
            ResolveErrorKind::UndefinedType,
            span,
            format!("type `{name}` is not defined"),
            hint,
        );
    }

    /// A name in a tensor shape: a dimension variable or a constant, or, in a
    /// signature, a new dimension variable.
    fn resolve_dim(&mut self, dim: &Dim<'a>, mode: DimMode) {
        let DimKind::Named(name) = dim.kind else {
            return;
        };
        if let Some(def) = self.use_dim(name) {
            self.record(dim.span, def, Role::Dim);
            return;
        }
        if let Some(&def) = self.items.get(name) {
            if self.kind(def) == DefKind::Const {
                self.record(dim.span, def, Role::Dim);
            } else {
                self.wrong_kind(name, dim.span, def, "a dimension");
            }
            return;
        }
        if let Some(def) = self.lookup_local(name) {
            self.wrong_kind(name, dim.span, def, "a dimension");
            return;
        }
        if self.signature_params.contains(&name) {
            // `fn f(n, x: tensor[f32; n])`: the parameters are not bound yet
            // while the signature is read, but `n` must not quietly become a
            // dimension variable beside the parameter. The body gives the same
            // error through the local lookup above.
            self.error(
                ResolveErrorKind::WrongKind,
                dim.span,
                format!("`{name}` is a parameter, not a dimension"),
                None,
            );
            return;
        }
        match mode {
            DimMode::Declare { owner, layer } => {
                let def = self.define(
                    Ident {
                        name,
                        span: dim.span,
                    },
                    DefKind::DimVar { owner },
                );
                let slot = DimSlot {
                    name,
                    def,
                    span: dim.span,
                    uses: 1,
                };
                if layer {
                    self.layer_dims.push(slot);
                } else {
                    self.fn_dims.push(slot);
                }
                self.record(dim.span, def, Role::Dim);
            }
            DimMode::Lookup => {
                let constants = self.constant_names();
                let candidates = self
                    .fn_dims
                    .iter()
                    .chain(self.layer_dims.iter())
                    .map(|s| s.name)
                    .chain(constants.iter().copied());
                let hint = match closest(name, candidates) {
                    Some(best) => format!("did you mean `{best}`?"),
                    None => "a dimension here must be a constant, or a dimension variable from the function's or layer's signature".to_owned(),
                };
                self.error(
                    ResolveErrorKind::UndefinedDim,
                    dim.span,
                    format!("dimension `{name}` is not defined"),
                    Some(hint),
                );
            }
        }
    }

    // ----- Errors -----

    fn error(&mut self, kind: ResolveErrorKind, span: Span, message: String, hint: Option<String>) {
        let (line, col) = self.lines.position(span.start);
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
        let is = describe(self.kind(def));
        self.error(
            ResolveErrorKind::WrongKind,
            span,
            format!("`{name}` is {is}, not {wanted}"),
            None,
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
        let (line, col) = self.lines.position(first.start);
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
        DefKind::Const => "a constant",
        DefKind::Member { .. } => "a layer member",
        DefKind::Field { .. } => "a struct field",
        DefKind::Param { .. } | DefKind::SelfParam { .. } => "a parameter",
        DefKind::Local { .. } => "a local variable",
        DefKind::LoopVar => "a loop variable",
        DefKind::DimVar { .. } => "a dimension variable",
        DefKind::BuiltinFn => "a built-in function",
        DefKind::BuiltinType => "a built-in type",
    }
}

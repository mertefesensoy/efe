//! The IR's text form, as `efe ir` prints it and the golden snapshots hold
//! it.
//!
//! ```text
//! fn @report(%step: i64, %loss: f32) @171:1..181:2 {
//!   %0 = const 100 : i64 @173:15..173:18
//!   %1 = rem %step, %0 : i64 @173:8..173:18
//!   …
//!   print %10, %step, loss: %9 @180:5..180:37
//!   return @172:33..181:2
//! }
//! ```
//!
//! - Each op is `%n = name operands : type @line:col..line:col`: where its
//!   source starts, and the position just after its last char, so a reader
//!   of the text can underline what a runtime error underlines (decision
//!   111). Columns count chars, as the lexer's do. Values are numbered in
//!   the order the text defines them; parameters keep their names.
//! - A string constant is written as a source literal would be, through
//!   `efe_lexer::escape`: `"` and `\` and `\n \t \r \0` escaped, other
//!   control and invisible characters as `\u{…}`, everything else as
//!   itself. It reads back with `efe_lexer::unescape`.
//! - A `check` names its reason after its operand: `check %3, loaded_bytes`
//!   (`annotation`, `scalar_logic`, `loaded`, `loaded_bytes`, `dropped_tail`,
//!   `dropped_return`).
//! - An op of type `()` whose value nothing uses (`local.set`, `print`,
//!   `for`, a terminator) is printed without `%n =` and without a type.
//! - Slots are `$name` (`$name.1` for a second variable of one name).
//! - The text starts with the header line `efe-ir 1` (`crate::HEADER`), then
//!   one blank line, then the declarations. A module with no declarations
//!   prints the header line alone (decision 238).
//! - Structs, layers and globals come first, then the functions in source
//!   order; each global's init is printed in its place, in evaluation order.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use efe_check::ty::{Names, Ty, write_ty};
use efe_parser::Span;
use efe_resolve::{DefId, DefKind, LineIndex, SourceLines, Sources};

use crate::ir::{Const, FnKind, Function, MemberRole, Module, Op, OpKind, Region, ValueId};

/// The text of `m`; `src` is the source it was lowered from (for positions).
pub(crate) fn print(m: &Module, src: &str, sources: Option<&Sources>) -> String {
    let lines = LineIndex::new(src);
    let prelude = LineIndex::new(efe_resolve::library::SOURCE);
    let mut p = Printer {
        m,
        lines: &lines,
        sources: sources.map(|sources| (sources, sources.lines())),
        prelude: &prelude,
        out: String::new(),
    };
    p.module();
    framed(&p.out)
}

/// The text around the declarations `body`, which may start with the blank
/// line that precedes a global or function: the header line, then one blank
/// line and the declarations. With no declarations the text is the header
/// line alone (decision 238).
fn framed(body: &str) -> String {
    let body = body.strip_prefix('\n').unwrap_or(body);
    if body.is_empty() {
        format!("{}\n", crate::HEADER)
    } else {
        format!("{}\n\n{body}", crate::HEADER)
    }
}

struct Printer<'m, 'l> {
    m: &'m Module,
    lines: &'l LineIndex<'l>,
    sources: Option<(&'l Sources, SourceLines<'l>)>,
    /// Positions in `std/prelude.efe`, for its functions (decision 187).
    prelude: &'l LineIndex<'l>,
    out: String,
}

struct ModuleNames<'m>(&'m Module);

impl Names for ModuleNames<'_> {
    /// A declared type (struct, enum or layer) is `@Name` in a type, and so
    /// is a constant that a size names, as in `global.get @N`: a bare word
    /// there is always a built-in, an IR word such as `own`, or a variable
    /// (decisions 248 and 251).
    fn def_name(&self, def: DefId) -> String {
        let name = item_name(self.0, def);
        match self.0.defs.get(def.0 as usize).map(|d| d.kind) {
            Some(DefKind::Struct | DefKind::Enum | DefKind::Layer | DefKind::Const) => {
                format!("@{name}")
            }
            _ => name,
        }
    }

    fn var_text(&self, _var: u32) -> String {
        "_".to_owned()
    }

    /// `own @Lin` for `self` inside the layer's own methods, `@Lin` from
    /// outside (decision 248).
    fn layer_name(&self, def: DefId, own: bool) -> String {
        let name = self.def_name(def);
        if own { format!("own {name}") } else { name }
    }

    fn any_argument(&self) -> &'static str {
        "unknown"
    }
}

/// `std.<name>`: a prelude item's name in the text, however the module
/// spells it (decision 241). A program that declares its own `Option`
/// leaves the prelude's named `std.Option` in the module, so the prefix is
/// taken off first.
fn std_name(name: &str) -> String {
    format!("std.{}", name.strip_prefix("std.").unwrap_or(name))
}

/// The text name of declaration `def`: a prelude enum's is `std.<name>`
/// (decision 241); every other is its declared name.
fn item_name(m: &Module, def: DefId) -> String {
    match m.enum_of(def) {
        Some(e) if e.prelude => std_name(&e.name),
        _ => m.def_name(def).to_owned(),
    }
}

/// The text name of function `f`. A prelude function's is `std.<name>`
/// (decision 241). A layer's method is `Lin::forward` and a member's
/// initializer `Lin::init::b`: `.` separates modules and the item, `::` an
/// item and its members, so a layer `Lin` and a module `Lin` never share a
/// name (decision 250). `Function::name` keeps `.`, as messages do.
fn fn_name(m: &Module, f: &Function) -> String {
    match f.kind {
        _ if f.prelude => std_name(&f.name),
        FnKind::Method { layer, def } => {
            let method = m.def_name(def);
            let method = method.rsplit('.').next().unwrap_or(method);
            format!("{}::{method}", item_name(m, layer))
        }
        FnKind::Init { layer, member } => {
            let member = m
                .layer_of(layer)
                .and_then(|l| l.members.get(member as usize))
                .map_or("?", |x| x.name.as_str());
            format!("{}::init::{member}", item_name(m, layer))
        }
        FnKind::Item(_) | FnKind::GlobalInit(_) => f.name.clone(),
    }
}

/// The text name of variant `variant` of enum `def`: `Shape::Circle`,
/// `std.Option::Some` (decision 250).
fn variant_name(m: &Module, def: DefId, variant: u32) -> String {
    let name = m
        .enum_of(def)
        .and_then(|e| e.variants.get(variant as usize))
        .map_or("?", |v| v.name.as_str());
    format!("{}::{name}", item_name(m, def))
}

/// A function's display names: parameters by name, other values numbered as
/// the text defines them; slots by name. `types` is the function's value
/// types, for the values printed without an op line (decision 243).
struct Local<'f> {
    names: HashMap<ValueId, String>,
    next: u32,
    used: HashSet<ValueId>,
    slots: Vec<String>,
    types: &'f [Ty],
}

impl Printer<'_, '_> {
    /// `@line:col..line:col`: where the span starts and where it ends (the
    /// position just after its last char), so a reader of the text can
    /// underline the same source a runtime error underlines (decision 111).
    fn pos(&self, span: Span) -> String {
        // A position in one of the prelude's functions is the prelude's,
        // marked `@std:` (decision 187).
        let segments = &self.m.prelude;
        if let (Some(a), Some(b)) = (
            crate::ir::PreludeSegment::map(segments, span.start),
            crate::ir::PreludeSegment::map(segments, span.end),
        ) {
            let (line, col) = self.prelude.position(a);
            let (end_line, end_col) = self.prelude.position(b);
            return format!("@std:{line}:{col}..{end_line}:{end_col}");
        }
        if let Some((sources, positions, id, local)) =
            self.sources.as_ref().and_then(|(sources, positions)| {
                sources
                    .location(span)
                    .map(|(id, local)| (sources, positions, id, local))
            })
        {
            let (line, col) = positions.position(id, local.start);
            let (end_line, end_col) = positions.position(id, local.end);
            return match &sources.files()[id.0].module {
                Some(name) => format!("@{name}:{line}:{col}..{end_line}:{end_col}"),
                None => format!("@{line}:{col}..{end_line}:{end_col}"),
            };
        }
        let (line, col) = self.lines.position(span.start);
        let (end_line, end_col) = self.lines.position(span.end);
        format!("@{line}:{col}..{end_line}:{end_col}")
    }

    fn ty(&self, ty: &Ty) -> String {
        let mut s = String::new();
        write_ty(&mut s, ty, &ModuleNames(self.m));
        s
    }

    fn module(&mut self) {
        let m = self.m;
        // The standard library's enums first, in the prelude's order, so
        // where a program first mentions `Option` doesn't move the text
        // (decision 174).
        for e in m.enums.iter().filter(|e| e.prelude) {
            self.enum_layout(e);
        }
        for s in &m.structs {
            let dims = decl_params(m, &s.dims, &s.type_params);
            let fields: Vec<String> = s
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, self.ty(&f.ty)))
                .collect();
            let bounds = where_clause(m, &s.bounds);
            let _ = writeln!(
                self.out,
                "struct @{}{dims}{bounds} {{ {} }}",
                s.name,
                fields.join(", ")
            );
        }
        for e in m.enums.iter().filter(|e| !e.prelude) {
            self.enum_layout(e);
        }
        for l in &m.layers {
            let dims = if l.dims.is_empty() {
                String::new()
            } else {
                let names: Vec<&str> = l.dims.iter().map(|d| m.def_name(*d)).collect();
                format!("[{}]", names.join(", "))
            };
            let _ = writeln!(self.out, "layer @{}{dims} {{", l.name);
            for mem in &l.members {
                let role = match mem.role {
                    MemberRole::Param => "param",
                    MemberRole::Buffer => "buffer",
                };
                let init = mem
                    .init
                    .map(|f| format!(" = @{}", fn_name(m, m.function(f))))
                    .unwrap_or_default();
                let _ = writeln!(
                    self.out,
                    "  {role} {}: {}{init}",
                    mem.name,
                    self.ty(&mem.ty)
                );
            }
            for (name, f) in &l.methods {
                let _ = writeln!(self.out, "  fn {name} = @{}", fn_name(m, m.function(*f)));
            }
            self.out.push_str("}\n");
        }
        for g in &m.globals {
            let f = m.function(g.init);
            let untyped = if g.untyped { " untyped" } else { "" };
            let _ = write!(
                self.out,
                "\nglobal @{}: {}{untyped} {} ",
                g.name,
                self.ty(&g.ty),
                self.pos(g.span)
            );
            self.body(f);
        }
        // The prelude's functions first, in the prelude's order (decision
        // 185), then the program's.
        for prelude in [true, false] {
            for f in &m.functions {
                if matches!(f.kind, FnKind::GlobalInit(_)) || f.prelude != prelude {
                    continue;
                }
                self.out.push('\n');
                self.function(f);
            }
        }
    }

    /// `enum @Name[type T] { A(x: T), B }`.
    fn enum_layout(&mut self, e: &crate::ir::EnumLayout) {
        let variants: Vec<String> = e
            .variants
            .iter()
            .map(|v| {
                if v.fields.is_empty() {
                    return v.name.clone();
                }
                let fields: Vec<String> = v
                    .fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, self.ty(&f.ty)))
                    .collect();
                format!("{}({})", v.name, fields.join(", "))
            })
            .collect();
        let params = decl_params(self.m, &[], &e.type_params);
        let bounds = where_clause(self.m, &e.bounds);
        let _ = writeln!(
            self.out,
            "enum @{}{params}{bounds} {{ {} }}",
            item_name(self.m, e.def),
            variants.join(", ")
        );
    }

    fn function(&mut self, f: &Function) {
        let params: Vec<String> = f
            .params
            .iter()
            .map(|p| {
                let size = p
                    .size_of
                    .map(|d| format!(" size_of {}", self.m.def_name(d)))
                    .unwrap_or_default();
                format!("%{}: {}{size}", p.name, self.ty(&p.ty))
            })
            .collect();
        let ret = if matches!(f.ret, Ty::Unit) {
            String::new()
        } else {
            format!(" -> {}", self.ty(&f.ret))
        };
        let tape = if f.tape { " tape" } else { "" };
        let type_params = decl_params(self.m, &f.vars, &f.type_params);
        let bounds = where_clause(self.m, &f.bounds);
        let _ = write!(
            self.out,
            "fn @{}{type_params}({}){ret}{bounds}{tape} {} ",
            fn_name(self.m, f),
            params.join(", "),
            self.pos(f.span)
        );
        self.body(f);
    }

    /// `{`, the slots, the body's ops, `}`.
    fn body(&mut self, f: &Function) {
        let mut local = Local {
            names: HashMap::new(),
            next: 0,
            used: HashSet::new(),
            slots: Vec::new(),
            types: &f.values,
        };
        for p in &f.params {
            local.names.insert(p.value, format!("%{}", p.name));
        }
        collect_uses(&f.body, &mut local.used);
        let mut seen: HashMap<&str, u32> = HashMap::new();
        for s in &f.slots {
            let n = seen.entry(s.name.as_str()).or_insert(0);
            let name = if *n == 0 {
                format!("${}", s.name)
            } else {
                format!("${}.{n}", s.name)
            };
            *n += 1;
            local.slots.push(name);
        }
        self.out.push_str("{\n");
        for (s, name) in f.slots.iter().zip(&local.slots) {
            let _ = writeln!(self.out, "  local {name}: {}", self.ty(&s.ty));
        }
        self.region(&f.body, &mut local, 1);
        self.out.push_str("}\n");
    }

    fn region(&mut self, region: &Region, local: &mut Local<'_>, depth: usize) {
        for op in &region.ops {
            self.op(op, local, depth);
        }
    }

    fn value(local: &Local<'_>, v: ValueId) -> String {
        local
            .names
            .get(&v)
            .cloned()
            .unwrap_or_else(|| format!("%?{}", v.0))
    }

    fn define(local: &mut Local<'_>, v: ValueId) -> String {
        let name = format!("%{}", local.next);
        local.next += 1;
        local.names.insert(v, name.clone());
        name
    }

    fn values(local: &Local<'_>, vs: &[ValueId]) -> String {
        vs.iter()
            .map(|v| Self::value(local, *v))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn labelled(local: &Local<'_>, items: &[(Option<String>, ValueId)]) -> String {
        items
            .iter()
            .map(|(label, v)| match label {
                Some(l) => format!("{l}: {}", Self::value(local, *v)),
                None => Self::value(local, *v),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// One op: its line, then its regions. It and [`Self::region`] are the
    /// printer's recursion, so the line is built in [`Self::line`].
    fn op(&mut self, op: &Op, local: &mut Local<'_>, depth: usize) {
        if !self.line(op, local, depth) {
            return;
        }
        match &op.kind {
            OpKind::If {
                then_region,
                else_region,
                ..
            } => {
                self.region(then_region, local, depth + 1);
                self.close(depth, "} else {");
                self.region(else_region, local, depth + 1);
            }
            OpKind::While { cond, body } => {
                self.region(cond, local, depth + 1);
                self.close(depth, "} do {");
                self.region(body, local, depth + 1);
            }
            OpKind::For { body: r, .. } | OpKind::LogicThen { rhs: r, .. } => {
                self.region(r, local, depth + 1);
            }
            OpKind::Match { arms, .. } => {
                for arm in arms {
                    let head = self.arm_head(arm, local);
                    self.close(depth + 1, &format!("{head} => {{"));
                    self.region(&arm.body, local, depth + 2);
                    self.close(depth + 1, "}");
                }
            }
            _ => {}
        }
        self.close(depth, "}");
    }

    /// A `match` arm's pattern: its alternatives joined by ` | ` (`48 |
    /// 50..58`, `"fn"`, `true`, `_`), or `@Shape::Rect(w: %7 : f32)` with
    /// the values it binds, which it defines.
    #[inline(never)]
    fn arm_head(&self, arm: &crate::ir::MatchArm, local: &mut Local<'_>) -> String {
        use crate::ir::ArmPattern as P;
        let [P::Variant { def, variant }] = arm.patterns.as_slice() else {
            let alts: Vec<String> = arm.patterns.iter().map(|p| self.alternative(p)).collect();
            return alts.join(" | ");
        };
        let (def, variant) = (*def, *variant);
        let name = variant_name(self.m, def, variant);
        if arm.binds.is_empty() {
            return format!("@{name}");
        }
        let layout = self.m.enum_of(def);
        let v = layout.and_then(|e| e.variants.get(variant as usize));
        let binds: Vec<String> = arm
            .binds
            .iter()
            .map(|(i, val)| {
                let fname = v
                    .and_then(|v| v.fields.get(*i as usize))
                    .map_or("?", |f| f.name.as_str());
                let ty = self.ty(&local.types[val.0 as usize]);
                format!("{fname}: {} : {ty}", Self::define(local, *val))
            })
            .collect();
        format!("@{name}({})", binds.join(", "))
    }

    /// One alternative without binds: `@Shape::Empty`, `48`, `50..58`,
    /// `..0`, `128..`, `true`, `"fn"` (escaped as a string constant is), `_`.
    fn alternative(&self, p: &crate::ir::ArmPattern) -> String {
        use crate::ir::ArmPattern as P;
        match p {
            P::Variant { def, variant } => {
                format!("@{}", variant_name(self.m, *def, *variant))
            }
            P::Int(n) => n.to_string(),
            P::Range { start, end } => format!(
                "{}..{}",
                start.map(|n| n.to_string()).unwrap_or_default(),
                end.map(|n| n.to_string()).unwrap_or_default()
            ),
            P::Bool(b) => b.to_string(),
            P::Str(s) => format!("\"{}\"", efe_lexer::escape(s)),
            P::Wild => "_".to_owned(),
        }
    }

    #[inline(never)]
    fn close(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "  ".repeat(depth));
    }

    /// Writes an op's line; true if it opens regions (the line ends in `{`).
    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, op: &Op, local: &mut Local<'_>, depth: usize) -> bool {
        let indent = "  ".repeat(depth);
        let v = |x: ValueId| Self::value(local, x);
        let operands = match &op.kind {
            OpKind::Const(c) => match c {
                Const::Int(n) => format!(" {n}"),
                Const::Float(t) => format!(" {t}"),
                Const::Bool(b) => format!(" {b}"),
                Const::Str(s) => format!(" \"{}\"", efe_lexer::escape(s)),
                Const::Unit => " ()".to_owned(),
            },
            OpKind::GlobalGet(g) => format!(" @{}", self.m.globals[g.0 as usize].name),
            OpKind::Dim { value, axis } => format!(" {}, {axis}", v(*value)),
            OpKind::DimUnbound { name, layer } if layer.is_empty() => format!(" {name}"),
            OpKind::DimUnbound { name, layer } => format!(" {name} of {layer}"),
            OpKind::Unary(_, a) | OpKind::Convert(a) | OpKind::Adapt(a) => format!(" {}", v(*a)),
            OpKind::Check { value, reason } => format!(" {}, {}", v(*value), reason.name()),
            OpKind::Binary(_, a, b) => format!(" {}, {}", v(*a), v(*b)),
            OpKind::Array(items) => format!(" {}", Self::values(local, items)),
            OpKind::ListNew(items) if items.is_empty() => String::new(),
            OpKind::ListNew(items) => format!(" {}", Self::values(local, items)),
            OpKind::MapNew(items) if items.is_empty() => String::new(),
            OpKind::MapNew(items) => {
                let pairs: Vec<String> = items
                    .chunks(2)
                    .map(|p| p.iter().map(|x| v(*x)).collect::<Vec<_>>().join(": "))
                    .collect();
                format!(" {}", pairs.join(", "))
            }
            OpKind::Range { start, end } => format!(
                " {}..{}",
                start.map(v).unwrap_or_default(),
                end.map(v).unwrap_or_default()
            ),
            OpKind::Index { base, indices } => {
                format!(" {}[{}]", v(*base), Self::values(local, indices))
            }
            OpKind::IndexSet {
                base,
                indices,
                value,
            } => format!(
                " {}[{}], {}",
                v(*base),
                Self::values(local, indices),
                v(*value)
            ),
            OpKind::Field { base, name, index } => {
                let dyn_mark = if index.is_some() { "" } else { "?" };
                format!(" {}.{dyn_mark}{name}", v(*base))
            }
            OpKind::FieldSet {
                base,
                name,
                index,
                value,
            } => {
                let dyn_mark = if index.is_some() { "" } else { "?" };
                format!(" {}.{dyn_mark}{name}, {}", v(*base), v(*value))
            }
            OpKind::StructNew { def, fields: items }
            | OpKind::LayerNew {
                def,
                members: items,
            } => {
                format!(
                    " @{}({})",
                    item_name(self.m, *def),
                    Self::values(local, items)
                )
            }
            OpKind::EnumNew {
                def,
                variant,
                fields,
            } => {
                let name = variant_name(self.m, *def, *variant);
                if fields.is_empty() {
                    format!(" @{name}")
                } else {
                    format!(" @{name}({})", Self::values(local, fields))
                }
            }
            OpKind::Match { value, .. } => format!(" {}", v(*value)),
            OpKind::Call { func, args } | OpKind::CheckCall { func, args } => format!(
                " @{}({})",
                fn_name(self.m, self.m.function(*func)),
                Self::values(local, args)
            ),
            OpKind::CallMethod { base, name, args } => {
                format!(" {}.{name}({})", v(*base), Self::labelled(local, args))
            }
            OpKind::Builtin { args, options, .. } => {
                let mut parts: Vec<String> = args.iter().map(|a| v(*a)).collect();
                parts.extend(
                    options
                        .iter()
                        .map(|(o, a)| format!("{}: {}", o.name(), v(*a))),
                );
                if parts.is_empty() {
                    String::new()
                } else {
                    format!(" {}", parts.join(", "))
                }
            }
            OpKind::Print(items) => {
                if items.is_empty() {
                    String::new()
                } else {
                    format!(" {}", Self::labelled(local, items))
                }
            }
            OpKind::Grad { loss, wrt } => format!(" {}, wrt: {}", v(*loss), v(*wrt)),
            OpKind::LocalGet(s) => format!(" {}", local.slots[s.0 as usize]),
            OpKind::LocalSet(s, a) => format!(" {}, {}", local.slots[s.0 as usize], v(*a)),
            OpKind::If { cond, .. } => format!(" {}", v(*cond)),
            OpKind::For { range, .. } => format!(" in {}", v(*range)),
            OpKind::While { .. } => String::new(),
            OpKind::LogicThen { lhs, .. } => format!(" {}", v(*lhs)),
            OpKind::Yield(a) | OpKind::Return(a) => {
                a.map(|a| format!(" {}", v(a))).unwrap_or_default()
            }
            OpKind::Condition(c) => format!(" {}", v(*c)),
            OpKind::Unreachable => String::new(),
        };
        let elide = matches!(op.ty, Ty::Unit) && !local.used.contains(&op.result);
        let name = op.kind.name();
        let pos = self.pos(op.span);
        // A `for`'s variable is defined in its header.
        let header = if let OpKind::For { var, .. } = &op.kind {
            let iv = Self::define(local, *var);
            let ty = self.ty(&local.types[var.0 as usize]);
            format!("for {iv} : {ty}{operands}")
        } else {
            format!("{name}{operands}")
        };
        let lhs = if elide {
            String::new()
        } else {
            format!("{} = ", Self::define(local, op.result))
        };
        let ty = if elide {
            String::new()
        } else {
            format!(" : {}", self.ty(&op.ty))
        };
        if op.kind.regions().is_empty() {
            let _ = writeln!(self.out, "{indent}{lhs}{header}{ty} {pos}");
            return false;
        }
        let _ = writeln!(self.out, "{indent}{lhs}{header}{ty} {pos} {{");
        true
    }
}

/// Every value some op of `region` (or a region inside it) reads.
fn collect_uses(region: &Region, used: &mut HashSet<ValueId>) {
    for op in &region.ops {
        used.extend(op.kind.operands());
        for r in op.kind.regions() {
            collect_uses(r, used);
        }
    }
}

/// A declaration's parameters as written: `[B, T]` for sizes, `[type T]`
/// for type parameters (Stage G3a), `[B, type T]` for both; empty for none.
/// ` where T: eq, K: key`, or nothing (Stage G3b2): the bounds a run-time
/// check of a call from untyped code holds the arguments to.
fn where_clause(m: &Module, bounds: &[(DefId, efe_parser::BoundKind)]) -> String {
    if bounds.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = bounds
        .iter()
        .map(|(d, b)| format!("{}: {}", m.def_name(*d), b.as_str()))
        .collect();
    format!(" where {}", parts.join(", "))
}

/// One size, rank or element-type variable as declared in brackets: `B`,
/// `..S` or `dtype E` (decision 242).
fn var_decl(m: &Module, def: DefId) -> String {
    let name = m.def_name(def);
    match m.defs.get(def.0 as usize).map(|d| d.kind) {
        Some(DefKind::RankVar { .. }) => format!("..{name}"),
        Some(DefKind::DtypeVar { .. }) => format!("dtype {name}"),
        _ => name.to_owned(),
    }
}

fn decl_params(m: &Module, dims: &[DefId], types: &[DefId]) -> String {
    if dims.is_empty() && types.is_empty() {
        return String::new();
    }
    let names: Vec<String> = dims
        .iter()
        .map(|d| var_decl(m, *d))
        .chain(types.iter().map(|t| format!("type {}", m.def_name(*t))))
        .collect();
    format!("[{}]", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::framed;

    #[test]
    fn the_header_comes_first_then_one_blank_line() {
        // No declarations: the header line alone.
        assert_eq!(framed(""), "efe-ir 1\n");
        // Layouts print without a blank line before them ...
        assert_eq!(
            framed("struct @S { x: i64 }\n"),
            "efe-ir 1\n\nstruct @S { x: i64 }\n"
        );
        // ... and a global or function with one, which the header's
        // blank line replaces.
        assert_eq!(
            framed("\nfn @main() @1:1..1:13 {\n  return @1:11..1:13\n}\n"),
            "efe-ir 1\n\nfn @main() @1:1..1:13 {\n  return @1:11..1:13\n}\n"
        );
    }
}

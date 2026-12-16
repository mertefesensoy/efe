//! The IR's text form, as `efe ir` prints it and the golden snapshots hold
//! it.
//!
//! ```text
//! fn @report(%step: i64, %loss: f32) @153:1 {
//!   %0 = const 100 : i64 @154:15
//!   %1 = rem %step, %0 : i64 @154:8
//!   …
//!   print %8, %step, loss: %7 @161:5
//!   return @153:1
//! }
//! ```
//!
//! - Each op is `%n = name operands : type @line:col`, the position being
//!   where its source starts. Values are numbered in the order the text
//!   defines them; parameters keep their names.
//! - An op of type `()` whose value nothing uses (`local.set`, `print`,
//!   `for`, a terminator) is printed without `%n =` and without a type.
//! - Slots are `$name` (`$name.1` for a second variable of one name).
//! - Structs, layers and globals come first, then the functions in source
//!   order; each global's init is printed in its place, in evaluation order.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use efe_check::ty::{Names, Ty, write_ty};
use efe_parser::Span;
use efe_resolve::{DefId, LineIndex};

use crate::ir::{Const, FnKind, Function, MemberRole, Module, Op, OpKind, Region, ValueId};

/// The text of `m`; `src` is the source it was lowered from (for positions).
pub(crate) fn print(m: &Module, src: &str) -> String {
    let lines = LineIndex::new(src);
    let mut p = Printer {
        m,
        lines: &lines,
        out: String::new(),
    };
    p.module();
    p.out
}

struct Printer<'m, 'l> {
    m: &'m Module,
    lines: &'l LineIndex<'l>,
    out: String,
}

struct ModuleNames<'m>(&'m Module);

impl Names for ModuleNames<'_> {
    fn def_name(&self, def: DefId) -> String {
        self.0.def_name(def).to_owned()
    }

    fn var_text(&self, _var: u32) -> String {
        "_".to_owned()
    }
}

/// A function's display names: parameters by name, other values numbered as
/// the text defines them; slots by name.
struct Local {
    names: HashMap<ValueId, String>,
    next: u32,
    used: HashSet<ValueId>,
    slots: Vec<String>,
}

impl Printer<'_, '_> {
    fn pos(&self, span: Span) -> String {
        let (line, col) = self.lines.position(span.start);
        format!("@{line}:{col}")
    }

    fn ty(&self, ty: &Ty) -> String {
        let mut s = String::new();
        write_ty(&mut s, ty, &ModuleNames(self.m));
        s
    }

    fn module(&mut self) {
        let m = self.m;
        for s in &m.structs {
            let dims = if s.dims.is_empty() {
                String::new()
            } else {
                let names: Vec<&str> = s.dims.iter().map(|d| m.def_name(*d)).collect();
                format!("[{}]", names.join(", "))
            };
            let fields: Vec<String> = s
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, self.ty(&f.ty)))
                .collect();
            let _ = writeln!(
                self.out,
                "struct @{}{dims} {{ {} }}",
                s.name,
                fields.join(", ")
            );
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
                    .map(|f| format!(" = @{}", m.function(f).name))
                    .unwrap_or_default();
                let _ = writeln!(
                    self.out,
                    "  {role} {}: {}{init}",
                    mem.name,
                    self.ty(&mem.ty)
                );
            }
            for (name, f) in &l.methods {
                let _ = writeln!(self.out, "  fn {name} = @{}", m.function(*f).name);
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
        for f in &m.functions {
            if matches!(f.kind, FnKind::GlobalInit(_)) {
                continue;
            }
            self.out.push('\n');
            self.function(f);
        }
    }

    fn function(&mut self, f: &Function) {
        let params: Vec<String> = f
            .params
            .iter()
            .map(|p| format!("%{}: {}", p.name, self.ty(&p.ty)))
            .collect();
        let ret = if matches!(f.ret, Ty::Unit) {
            String::new()
        } else {
            format!(" -> {}", self.ty(&f.ret))
        };
        let tape = if f.tape { " tape" } else { "" };
        let _ = write!(
            self.out,
            "fn @{}({}){ret}{tape} {} ",
            f.name,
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

    fn region(&mut self, region: &Region, local: &mut Local, depth: usize) {
        for op in &region.ops {
            self.op(op, local, depth);
        }
    }

    fn value(local: &Local, v: ValueId) -> String {
        local
            .names
            .get(&v)
            .cloned()
            .unwrap_or_else(|| format!("%?{}", v.0))
    }

    fn define(local: &mut Local, v: ValueId) -> String {
        let name = format!("%{}", local.next);
        local.next += 1;
        local.names.insert(v, name.clone());
        name
    }

    fn values(local: &Local, vs: &[ValueId]) -> String {
        vs.iter()
            .map(|v| Self::value(local, *v))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn labelled(local: &Local, items: &[(Option<String>, ValueId)]) -> String {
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
    fn op(&mut self, op: &Op, local: &mut Local, depth: usize) {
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
            _ => {}
        }
        self.close(depth, "}");
    }

    #[inline(never)]
    fn close(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "  ".repeat(depth));
    }

    /// Writes an op's line; true if it opens regions (the line ends in `{`).
    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, op: &Op, local: &mut Local, depth: usize) -> bool {
        let indent = "  ".repeat(depth);
        let v = |x: ValueId| Self::value(local, x);
        let operands = match &op.kind {
            OpKind::Const(c) => match c {
                Const::Int(n) => format!(" {n}"),
                Const::Float(t) => format!(" {t}"),
                Const::Bool(b) => format!(" {b}"),
                Const::Str(s) => format!(" {s:?}"),
                Const::Unit => " ()".to_owned(),
            },
            OpKind::GlobalGet(g) => format!(" @{}", self.m.globals[g.0 as usize].name),
            OpKind::Dim { value, axis } => format!(" {}, {axis}", v(*value)),
            OpKind::DimUnbound { name, layer } if layer.is_empty() => format!(" {name}"),
            OpKind::DimUnbound { name, layer } => format!(" {name} of {layer}"),
            OpKind::Unary(_, a) | OpKind::Convert(a) | OpKind::Check { value: a, .. } => {
                format!(" {}", v(*a))
            }
            OpKind::Binary(_, a, b) => format!(" {}, {}", v(*a), v(*b)),
            OpKind::Array(items) => format!(" {}", Self::values(local, items)),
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
                    self.m.def_name(*def),
                    Self::values(local, items)
                )
            }
            OpKind::Call { func, args } => format!(
                " @{}({})",
                self.m.function(*func).name,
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
            format!("for {iv}{operands}")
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

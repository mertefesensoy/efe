//! The order of globals: no function that a global's body can reach reads that
//! global or a later one, so a backend can compute them in the printed order
//! without checking anything.
//!
//! A body **reads** a global with `global.get`, or by a type that names it as a
//! size: its own, or one inside a layout that such a type names. It **reaches**
//! the functions it calls, and what those reach. A `call.method` finds its method
//! by name at run time, so it reaches every method of that name whose layer a
//! function that some global reaches makes (`layer.new`): before `main` runs no
//! other layer exists. A method reached this way can make further layers, so this
//! is repeated until nothing new is found.
//!
//! Each function, layout and method name is a node of one graph, visited twice:
//! once to find those layers, then once more in the globals' order. A node that an
//! earlier global reached reads only what comes before that one, so it is never
//! visited again, and the check is linear in the size of the module.

use std::collections::HashMap;

use efe_check::dim::{Atom, Dim, Poly};
use efe_check::ty::Ty;
use efe_parser::Span;
use efe_resolve::DefId;

use super::VerifyError;
use crate::ir::{Function, Module, OpKind};

#[derive(Default)]
struct Node<'m> {
    /// As an error names it.
    name: &'m str,
    /// The globals it reads, with the op, if one does.
    reads: Vec<(usize, Option<Span>)>,
    /// The functions, layouts and method names it leads to.
    to: Vec<usize>,
    /// The layers it makes.
    makes: Vec<DefId>,
}

pub(super) fn verify(m: &Module, errors: &mut Vec<VerifyError>) {
    if m.globals.is_empty() {
        return;
    }
    let mut graph = Graph::new(m);
    graph.link_methods(m);
    let mut met = vec![false; graph.nodes.len()];
    for (i, g) in m.globals.iter().enumerate() {
        let mut work = Vec::new();
        let own = graph.layout(&g.name, &[&g.ty]);
        met.push(true);
        work.push(own);
        let init = g.init.0 as usize;
        if init < m.functions.len() && !met[init] {
            met[init] = true;
            work.push(init);
        }
        while let Some(n) = work.pop() {
            let node = &graph.nodes[n];
            for &(read, span) in &node.reads {
                if read >= i {
                    let read = &m.globals[read].name;
                    errors.push(VerifyError {
                        function: node.name.to_owned(),
                        message: format!(
                            "reads the global `{read}`, which isn't computed before `{}`, and that one can reach this",
                            g.name
                        ),
                        span,
                    });
                }
            }
            for &t in &node.to {
                if !met[t] {
                    met[t] = true;
                    work.push(t);
                }
            }
        }
    }
}

struct Graph<'m> {
    /// The module's functions by index, then its layouts, then method names.
    nodes: Vec<Node<'m>>,
    globals: HashMap<DefId, usize>,
    layouts: HashMap<DefId, usize>,
    names: HashMap<&'m str, usize>,
}

impl<'m> Graph<'m> {
    fn new(m: &'m Module) -> Self {
        let mut graph = Self {
            nodes: Vec::new(),
            globals: m
                .globals
                .iter()
                .enumerate()
                .map(|(i, g)| (g.def, i))
                .collect(),
            layouts: HashMap::new(),
            names: HashMap::new(),
        };
        let layouts = (m.structs.iter().map(|s| s.def))
            .chain(m.enums.iter().map(|e| e.def))
            .chain(m.layers.iter().map(|l| l.def));
        for (i, def) in layouts.enumerate() {
            graph.layouts.insert(def, m.functions.len() + i);
        }
        // Method names come after all of those.
        let mut names: Vec<&'m str> = Vec::new();
        for f in &m.functions {
            let node = graph.function(m, f, &mut names);
            graph.nodes.push(node);
        }
        for s in &m.structs {
            let types: Vec<&Ty> = s.fields.iter().map(|f| &f.ty).collect();
            graph.layout(&s.name, &types);
        }
        for e in &m.enums {
            let fields = e.variants.iter().flat_map(|v| &v.fields);
            let types: Vec<&Ty> = fields.map(|f| &f.ty).collect();
            graph.layout(&e.name, &types);
        }
        for l in &m.layers {
            let types: Vec<&Ty> = l.members.iter().map(|x| &x.ty).collect();
            graph.layout(&l.name, &types);
        }
        for name in names {
            graph.nodes.push(Node {
                name,
                ..Node::default()
            });
        }
        graph
    }

    /// Adds a node that only names types; gives its index.
    fn layout(&mut self, name: &'m str, types: &[&Ty]) -> usize {
        let mut node = Node {
            name,
            ..Node::default()
        };
        for ty in types {
            self.sizes(ty, None, &mut node);
        }
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn function(&mut self, m: &'m Module, f: &'m Function, names: &mut Vec<&'m str>) -> Node<'m> {
        let first_name = m.functions.len() + self.layouts.len();
        let mut node = Node {
            name: &f.name,
            ..Node::default()
        };
        for ty in (f.params.iter().map(|p| &p.ty))
            .chain(f.slots.iter().map(|s| &s.ty))
            .chain([&f.ret])
        {
            self.sizes(ty, None, &mut node);
        }
        let mut regions = vec![&f.body];
        while let Some(region) = regions.pop() {
            for op in &region.ops {
                self.sizes(&op.ty, Some(op.span), &mut node);
                match &op.kind {
                    // One that doesn't exist has its own error.
                    OpKind::GlobalGet(g) if (g.0 as usize) < m.globals.len() => {
                        node.reads.push((g.0 as usize, Some(op.span)));
                    }
                    OpKind::Call { func, .. } if (func.0 as usize) < m.functions.len() => {
                        node.to.push(func.0 as usize);
                    }
                    OpKind::CallMethod { name, .. } => {
                        let hub = *self.names.entry(name).or_insert_with(|| {
                            names.push(name);
                            first_name + names.len() - 1
                        });
                        node.to.push(hub);
                    }
                    OpKind::LayerNew { def, .. } => node.makes.push(*def),
                    _ => {}
                }
                regions.extend(op.kind.regions());
            }
        }
        node
    }

    /// The globals that `ty` names as sizes, and its layouts.
    fn sizes(&self, ty: &Ty, at: Option<Span>, node: &mut Node<'_>) {
        let mut work = vec![ty];
        while let Some(ty) = work.pop() {
            let dims: Vec<&Dim> = match ty {
                Ty::Tensor(t) => t.shape.prefix.iter().chain(&t.shape.suffix).collect(),
                Ty::Struct { def, dims, args } => {
                    node.to.extend(self.layouts.get(def));
                    work.extend(args);
                    dims.iter().collect()
                }
                Ty::Enum { def, args } => {
                    node.to.extend(self.layouts.get(def));
                    work.extend(args);
                    continue;
                }
                Ty::Layer { def, .. } => {
                    node.to.extend(self.layouts.get(def));
                    continue;
                }
                Ty::List { args } | Ty::Map { args } => {
                    work.extend(args);
                    continue;
                }
                _ => continue,
            };
            for atom in dims.into_iter().filter_map(Dim::poly).flat_map(Poly::atoms) {
                if let Atom::Name(def) = atom {
                    node.reads.extend(self.globals.get(&def).map(|&g| (g, at)));
                }
            }
        }
    }

    /// Leads each method name to the methods a global can run by it.
    fn link_methods(&mut self, m: &'m Module) {
        // Each layer's methods, by the node of their name, once it is called.
        let mut methods: HashMap<DefId, Vec<(usize, usize)>> = HashMap::new();
        for l in &m.layers {
            for (name, func) in &l.methods {
                if let Some(&hub) = self.names.get(name.as_str()) {
                    let func = func.0 as usize;
                    methods.entry(l.def).or_default().push((hub, func));
                }
            }
        }
        if methods.is_empty() {
            return;
        }
        let mut met = vec![false; self.nodes.len()];
        let mut work: Vec<usize> = Vec::new();
        for g in &m.globals {
            let init = g.init.0 as usize;
            if init < m.functions.len() && !met[init] {
                met[init] = true;
                work.push(init);
            }
        }
        while let Some(n) = work.pop() {
            let mut next = self.nodes[n].to.clone();
            for def in std::mem::take(&mut self.nodes[n].makes) {
                for (hub, func) in methods.remove(&def).into_iter().flatten() {
                    self.nodes[hub].to.push(func);
                    if met[hub] {
                        next.push(func);
                    }
                }
            }
            for t in next {
                if !met[t] {
                    met[t] = true;
                    work.push(t);
                }
            }
        }
    }
}

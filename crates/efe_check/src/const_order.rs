//! The order top-level constants are computed in: each after every constant it
//! needs, whether its own expression names it or a function it calls reads it,
//! directly or through others, in any module. A constant that needs itself is an
//! error that shows the way back to it.
//!
//! The graph has a node for each constant, function, method, struct, enum and
//! layer, and an edge for each name of one inside another: in an expression, as a
//! size in a type, and through the fields of a type, whose sizes are read when a
//! value meets it. Building a layer also runs its members' initializers, so that is
//! a node of its own; arithmetic on layers makes new ones without that. A method
//! call leads to the method that the receiver's type
//! says. Where the type is unknown it leads to every method of that name whose layer
//! something needed by a constant builds: before `main` no other layer exists.

use std::collections::{HashMap, VecDeque};

use efe_parser::{File, ItemKind, MemberKind, Span};
use efe_resolve::{DefId, Role};

use crate::checker::Checker;
use crate::error::CheckErrorKind;

/// What a method call may run.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Called<'a> {
    /// The method that the receiver's type says.
    Method(DefId),
    /// Any method of this name: the receiver's type is unknown.
    Named(&'a str),
}

struct Node {
    /// As an error writes it; none for the calls of a method by name alone, which
    /// a path leaves out.
    name: Option<String>,
    /// The index of a constant, in source order.
    constant: Option<usize>,
    /// The nodes this one refers to.
    to: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
    /// The nodes of the constants, in source order.
    constants: Vec<usize>,
}

/// The walk that orders the constants.
struct Walk<'g> {
    graph: &'g Graph,
    /// The last search that met each node.
    seen: Vec<usize>,
    /// The searches so far.
    searches: usize,
    /// True once every constant a node leads to is placed, so no later search
    /// follows it again.
    closed: Vec<bool>,
}

/// The needs of a constant kept at a time. A bound, since a chain of constants can
/// each need all that follow.
const KEPT: usize = 64;

impl Walk<'_> {
    /// The first constants, in source order, that `from` needs and that aren't
    /// placed yet: directly, or through anything but another constant. With none
    /// left, `from` and all it met are closed.
    fn needs(&mut self, from: usize) -> Vec<usize> {
        self.searches += 1;
        let mut constants = Vec::new();
        let mut met = vec![from];
        let mut next = 0;
        while let Some(&n) = met.get(next) {
            next += 1;
            for &t in &self.graph.nodes[n].to {
                if self.closed[t] || self.seen[t] == self.searches {
                    continue;
                }
                self.seen[t] = self.searches;
                match self.graph.nodes[t].constant {
                    Some(c) => constants.push(c),
                    None => met.push(t),
                }
            }
        }
        if constants.is_empty() {
            for n in met {
                self.closed[n] = true;
            }
        }
        constants.sort_unstable();
        constants.truncate(KEPT);
        constants.shrink_to_fit();
        constants
    }
}

impl Graph {
    fn add(&mut self, name: Option<String>) -> usize {
        self.nodes.push(Node {
            name,
            constant: None,
            to: Vec::new(),
        });
        self.nodes.len() - 1
    }

    /// The constants, each after those it needs and otherwise in source order; or
    /// nothing if one needs itself.
    fn order(&self) -> Option<Vec<usize>> {
        let mut walk = Walk {
            graph: self,
            seen: vec![0; self.nodes.len()],
            searches: 0,
            closed: vec![false; self.nodes.len()],
        };
        let mut started = vec![false; self.constants.len()];
        let mut order = Vec::with_capacity(self.constants.len());
        for root in 0..self.constants.len() {
            if started[root] {
                continue;
            }
            started[root] = true;
            // Depth-first with an explicit stack, since chains are as long as the
            // file: a constant and what it still needs, the next one last.
            let mut stack: Vec<(usize, Vec<usize>)> = vec![(root, Vec::new())];
            while let Some((c, needs)) = stack.last_mut() {
                let Some(d) = needs.pop() else {
                    *needs = walk.needs(self.constants[*c]);
                    needs.reverse();
                    if needs.is_empty() {
                        order.push(*c);
                        stack.pop();
                    }
                    continue;
                };
                if !started[d] {
                    started[d] = true;
                    stack.push((d, Vec::new()));
                } else if !walk.closed[self.constants[d]] {
                    // Started and not placed: `d` waits for `c`.
                    return None;
                }
            }
        }
        Some(order)
    }

    /// The shortest way from `start` back to it, both ends included.
    fn way_back(&self, start: usize) -> Option<Vec<usize>> {
        let mut from: HashMap<usize, usize> = HashMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(n) = queue.pop_front() {
            for &t in &self.nodes[n].to {
                if from.contains_key(&t) {
                    continue;
                }
                from.insert(t, n);
                if t == start {
                    let mut way = vec![start];
                    let mut at = from[&start];
                    while at != start {
                        way.push(at);
                        at = from[&at];
                    }
                    way.push(start);
                    way.reverse();
                    return Some(way);
                }
                queue.push_back(t);
            }
        }
        None
    }

    /// Follows calls of a method by name alone to the methods they can run before
    /// `main`: those of layers that something a constant needs makes. `named` has
    /// each such node's methods, with the node that says the method's layer exists.
    /// Such a method can make another layer, whose methods then count too.
    fn link_named(&mut self, named: &HashMap<usize, Vec<(usize, usize)>>) {
        let mut waiting: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        let mut met = vec![false; self.nodes.len()];
        let mut work = self.constants.clone();
        for &c in &self.constants {
            met[c] = true;
        }
        while let Some(n) = work.pop() {
            for &(m, made) in named.get(&n).into_iter().flatten() {
                if met[made] {
                    self.nodes[n].to.push(m);
                } else {
                    waiting.entry(made).or_default().push((n, m));
                }
            }
            let mut next = self.nodes[n].to.clone();
            for (call, m) in waiting.remove(&n).into_iter().flatten() {
                self.nodes[call].to.push(m);
                next.push(m);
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

impl<'a> Checker<'a, '_> {
    /// Every constant in the order it is computed. Reports each cycle once.
    /// Runs when every body is checked, since only a receiver's type says which
    /// method a call runs.
    pub(crate) fn order_constants(&mut self, file: &File<'a>) -> Vec<DefId> {
        let mut defs = Vec::new();
        let mut names = Vec::new();
        for item in &file.items {
            if let ItemKind::Const(decl) = &item.kind {
                if let Some(def) = self.def_of(decl.name) {
                    defs.push(def);
                    names.push(decl.name);
                }
            }
        }
        if defs.is_empty() {
            return defs;
        }
        let graph = self.constant_graph(file);
        if let Some(order) = graph.order() {
            return order.into_iter().map(|c| defs[c]).collect();
        }
        let mut reported = vec![false; graph.nodes.len()];
        for (i, &n) in graph.constants.iter().enumerate() {
            if reported[n] {
                continue;
            }
            let Some(way) = graph.way_back(n) else {
                continue;
            };
            for &at in &way {
                reported[at] = true;
            }
            self.constant_cycle(names[i].span, &graph, &way);
        }
        defs
    }

    fn constant_cycle(&mut self, at: Span, graph: &Graph, way: &[usize]) {
        let name = |n: usize| graph.nodes[n].name.as_ref().map(|name| format!("`{name}`"));
        let shown: Vec<String> = way.iter().filter_map(|&n| name(n)).collect();
        // The method that a call by name alone leads to.
        let by_name = way
            .windows(2)
            .find(|w| graph.nodes[w[0]].name.is_none())
            .and_then(|w| name(w[1]));
        let direct = way.iter().all(|&n| graph.nodes[n].constant.is_some());
        let hint = if let Some(method) = by_name {
            format!(
                "{method} counts because a method is called on a value of unknown type: \
                 annotate that value with its layer"
            )
        } else if direct {
            "a constant can only use constants that don't use it in turn".to_owned()
        } else {
            "a constant is computed before `main` starts, after all that the functions it \
             calls can read, even in a branch they don't take: pass the value as an \
             argument, or split the function"
                .to_owned()
        };
        self.error(
            CheckErrorKind::ConstCycle,
            at,
            format!(
                "constant {} is defined in terms of itself: {}",
                shown[0],
                shown.join(" → ")
            ),
            None,
            Some(hint),
        );
    }

    fn constant_graph(&self, file: &File<'a>) -> Graph {
        let mut graph = Graph {
            nodes: Vec::new(),
            constants: Vec::new(),
        };
        // What a use of a declaration as a value or in a type leads to.
        let mut value_of: HashMap<DefId, usize> = HashMap::new();
        let mut type_of: HashMap<DefId, usize> = HashMap::new();
        // Each method by name, with the node that says its layer exists.
        let mut methods: HashMap<&'a str, Vec<(usize, usize)>> = HashMap::new();
        // The node that says a value of the layer exists.
        let mut made: HashMap<DefId, usize> = HashMap::new();
        // Which node each part of the file belongs to: the items, and before them
        // a layer's methods and initializers. Each list is in order and disjoint.
        let mut items: Vec<(Span, usize)> = Vec::new();
        let mut parts: Vec<(Span, usize)> = Vec::new();
        let mut constants = Vec::new();
        for item in &file.items {
            let (name, is_constant) = match &item.kind {
                ItemKind::Fn(d) => (d.name, false),
                ItemKind::Const(d) => (d.name, true),
                ItemKind::Struct(d) => (d.name, false),
                ItemKind::Enum(d) => (d.name, false),
                ItemKind::Layer(d) => (d.name, false),
                ItemKind::Error => continue,
            };
            let Some(def) = self.def_of(name) else {
                continue;
            };
            let shown = self.res.item_name(def).to_owned();
            let n = graph.add(Some(shown.clone()));
            items.push((item.span, n));
            type_of.insert(def, n);
            value_of.insert(def, n);
            if is_constant {
                constants.push(n);
            }
            let ItemKind::Layer(layer) = &item.kind else {
                continue;
            };
            let build = graph.add(Some(shown.clone()));
            value_of.insert(def, build);
            let exists = graph.add(Some(shown.clone()));
            made.insert(def, exists);
            graph.nodes[build].to.extend([n, exists]);
            for member in &layer.members {
                match &member.kind {
                    MemberKind::Fn(decl) => {
                        let m = graph.add(Some(format!("{shown}.{}", decl.name.name)));
                        // `self` is a value of the layer's type.
                        graph.nodes[m].to.push(n);
                        parts.push((member.span, m));
                        methods.entry(decl.name.name).or_default().push((m, exists));
                        if let Some(def) = self.def_of(decl.name) {
                            value_of.insert(def, m);
                        }
                    }
                    MemberKind::Param { init, .. } | MemberKind::Buffer { init, .. } => {
                        if let Some(init) = init {
                            parts.push((init.span, build));
                        }
                    }
                }
            }
        }
        for (i, &n) in constants.iter().enumerate() {
            graph.nodes[n].constant = Some(i);
        }
        graph.constants = constants;
        // A layer made by arithmetic has new layers for its members too.
        for (&def, &n) in &made {
            for (_, inner, _) in self.layer_edges(def) {
                graph.nodes[n].to.extend(made.get(&inner));
            }
        }
        let within = |list: &[(Span, usize)], at: Span| {
            let i = list.partition_point(|(s, _)| s.start <= at.start);
            let (s, n) = list.get(i.checked_sub(1)?)?;
            (at.end <= s.end).then_some(*n)
        };
        let owner = |at: Span| within(&parts, at).or_else(|| within(&items, at));
        for u in &self.res.uses {
            let target = match u.role {
                Role::Value | Role::QualifiedValue => value_of.get(&u.def),
                Role::Type | Role::Dim => type_of.get(&u.def),
                Role::Member => None,
            };
            if let (Some(&t), Some(from)) = (target, owner(u.span)) {
                graph.nodes[from].to.push(t);
            }
        }
        for (at, def) in &self.layers_made {
            if let (Some(&n), Some(from)) = (made.get(def), owner(*at)) {
                graph.nodes[from].to.push(n);
            }
        }
        // One node for all the calls of a method by name.
        let mut hubs: HashMap<&'a str, usize> = HashMap::new();
        for (at, called) in &self.method_calls {
            let Some(from) = owner(*at) else {
                continue;
            };
            match called {
                Called::Method(def) => {
                    if let Some(&m) = value_of.get(def) {
                        graph.nodes[from].to.push(m);
                    }
                }
                Called::Named(name) => {
                    let hub = *hubs.entry(name).or_insert_with(|| graph.add(None));
                    graph.nodes[from].to.push(hub);
                }
            }
        }
        let named = hubs
            .into_iter()
            .filter_map(|(name, hub)| Some((hub, methods.remove(name)?)))
            .collect();
        graph.link_named(&named);
        graph
    }
}

//! The order top-level constants are computed in: each after every constant it
//! needs, whether its own expression names it or a function it calls reads it,
//! directly or through others, in any module. A constant that needs itself is an
//! error that shows the way back to it.
//!
//! The graph has a node for each constant, function, method, struct, enum and
//! layer, and an edge for each name of one inside another: in an expression, as a
//! size in a type, and through the fields of a type, whose sizes are read when a
//! value meets it. Building a layer also runs its members' initializers, so that is
//! a node of its own. A method call leads to the method that the receiver's type
//! says, or where the type is unknown to every method of that name.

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
    /// As an error writes it.
    name: String,
    /// The index of a constant, in source order.
    constant: Option<usize>,
    /// The nodes this one refers to, and whether only a method's name says so.
    to: Vec<(usize, bool)>,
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

impl Walk<'_> {
    /// The constants that `from` needs and that aren't placed yet, directly or
    /// through anything but another constant, in source order; and the other
    /// nodes it met on the way.
    fn needs(&mut self, from: usize) -> (Vec<usize>, Vec<usize>) {
        self.searches += 1;
        let mut constants = Vec::new();
        let mut met = vec![from];
        let mut next = 0;
        while let Some(&n) = met.get(next) {
            next += 1;
            for &(t, _) in &self.graph.nodes[n].to {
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
        constants.sort_unstable();
        (constants, met)
    }
}

/// A constant whose needs are being placed.
struct Open {
    constant: usize,
    needs: Vec<usize>,
    /// The needs already looked at.
    next: usize,
    /// The nodes its search met.
    met: Vec<usize>,
}

impl Graph {
    /// The constants, each after those it needs and otherwise in source order,
    /// and whether one needs itself (then the order means nothing).
    fn order(&self) -> (Vec<usize>, bool) {
        let mut walk = Walk {
            graph: self,
            seen: vec![0; self.nodes.len()],
            searches: 0,
            closed: vec![false; self.nodes.len()],
        };
        let mut started = vec![false; self.constants.len()];
        let mut order = Vec::with_capacity(self.constants.len());
        let mut cyclic = false;
        for root in 0..self.constants.len() {
            // Depth-first with an explicit stack: chains are as long as the file.
            let mut stack: Vec<Open> = Vec::new();
            let mut enter = (!started[root]).then_some(root);
            loop {
                if let Some(c) = enter.take() {
                    started[c] = true;
                    let (needs, met) = walk.needs(self.constants[c]);
                    stack.push(Open {
                        constant: c,
                        needs,
                        next: 0,
                        met,
                    });
                }
                let Some(top) = stack.last_mut() else {
                    break;
                };
                if let Some(&d) = top.needs.get(top.next) {
                    top.next += 1;
                    if !started[d] {
                        enter = Some(d);
                    } else if !walk.closed[self.constants[d]] {
                        // Started and not placed: one it is needed by.
                        cyclic = true;
                    }
                } else if let Some(done) = stack.pop() {
                    order.push(done.constant);
                    for n in done.met {
                        walk.closed[n] = true;
                    }
                }
            }
        }
        (order, cyclic)
    }

    /// The shortest way from `start` back to it, both ends included.
    fn way_back(&self, start: usize) -> Option<Vec<(usize, bool)>> {
        let mut from: HashMap<usize, (usize, bool)> = HashMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(n) = queue.pop_front() {
            for &(t, by_name) in &self.nodes[n].to {
                if from.contains_key(&t) {
                    continue;
                }
                from.insert(t, (n, by_name));
                if t == start {
                    let mut way = Vec::new();
                    let mut at = start;
                    loop {
                        let (before, by_name) = from[&at];
                        way.push((at, by_name));
                        at = before;
                        if at == start {
                            break;
                        }
                    }
                    way.push((start, false));
                    way.reverse();
                    return Some(way);
                }
                queue.push_back(t);
            }
        }
        None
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
        let (order, cyclic) = graph.order();
        if cyclic {
            let mut reported = vec![false; graph.nodes.len()];
            for (i, &n) in graph.constants.iter().enumerate() {
                if reported[n] {
                    continue;
                }
                let Some(way) = graph.way_back(n) else {
                    continue;
                };
                for &(at, _) in &way {
                    reported[at] = true;
                }
                self.constant_cycle(names[i].span, &graph, &way);
            }
        }
        order.into_iter().map(|c| defs[c]).collect()
    }

    fn constant_cycle(&mut self, at: Span, graph: &Graph, way: &[(usize, bool)]) {
        let shown: Vec<String> = way
            .iter()
            .map(|&(n, _)| format!("`{}`", graph.nodes[n].name))
            .collect();
        let by_name = way.iter().find(|(_, by_name)| *by_name);
        let direct = way.iter().all(|&(n, _)| graph.nodes[n].constant.is_some());
        let hint = if let Some(&(n, _)) = by_name {
            format!(
                "`{}` counts because a method is called on a value of unknown type: \
                 annotate that value with its layer",
                graph.nodes[n].name
            )
        } else if direct {
            "a constant can only use constants that don't use it in turn".to_owned()
        } else {
            "a constant is computed before `main` starts, after everything the functions it \
             calls may read"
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
        let mut node = |name: String| {
            graph.nodes.push(Node {
                name,
                constant: None,
                to: Vec::new(),
            });
            graph.nodes.len() - 1
        };
        // What a use of a declaration as a value or in a type leads to.
        let mut value_of: HashMap<DefId, usize> = HashMap::new();
        let mut type_of: HashMap<DefId, usize> = HashMap::new();
        let mut methods: HashMap<&'a str, Vec<usize>> = HashMap::new();
        // Which node each part of the file belongs to: the items, and before them
        // a layer's methods and initializers. Each list is in order and disjoint.
        let mut items: Vec<(Span, usize)> = Vec::new();
        let mut parts: Vec<(Span, usize)> = Vec::new();
        let mut constants = Vec::new();
        let mut builds: Vec<(usize, usize)> = Vec::new();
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
            let n = node(shown.clone());
            items.push((item.span, n));
            type_of.insert(def, n);
            value_of.insert(def, n);
            if is_constant {
                constants.push(n);
            }
            let ItemKind::Layer(layer) = &item.kind else {
                continue;
            };
            let build = node(shown.clone());
            value_of.insert(def, build);
            builds.push((build, n));
            for member in &layer.members {
                match &member.kind {
                    MemberKind::Fn(decl) => {
                        let m = node(format!("{shown}.{}", decl.name.name));
                        parts.push((member.span, m));
                        methods.entry(decl.name.name).or_default().push(m);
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
        for (build, ty) in builds {
            graph.nodes[build].to.push((ty, false));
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
                graph.nodes[from].to.push((t, false));
            }
        }
        for (at, called) in &self.method_calls {
            let Some(from) = owner(*at) else {
                continue;
            };
            match called {
                Called::Method(def) => {
                    if let Some(&m) = value_of.get(def) {
                        graph.nodes[from].to.push((m, false));
                    }
                }
                Called::Named(name) => {
                    let all = methods.get(name).into_iter().flatten();
                    graph.nodes[from].to.extend(all.map(|&m| (m, true)));
                }
            }
        }
        graph
    }
}

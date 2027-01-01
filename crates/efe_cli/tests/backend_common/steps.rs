//! Checks the steps that the backend chooses for the counts (`compiler/backend/hold.efe`).
//!
//! **It doesn't know what is held where.** It reads the IR's text and the steps, and goes every way through a
//! function with the set of the homes that are full. It stops at a read or a drop of an empty home, a store into a
//! full one, two ways that meet with different homes full, and anything full at a `return`. It has its own
//! copy of the table that says what an op takes (`backend.md`, section 6).
//!
//! **In each step the result comes first, and then the drops.** So nothing but a loop over a range may drop before
//! that, and the left side of an `and_then` has to be there when its region yields.
//!
//! What it can't see is a wrong table in both places, and whether the code does what the steps say.

use std::collections::{BTreeMap, BTreeSet};

/// The name of a home: `v3` or `s0`, as the tool `steps.efe` writes it.
type Root = String;
type Full = BTreeSet<Root>;

#[derive(Debug, Default)]
struct Op {
    /// The number of its line.
    line: usize,
    kind: String,
    uses: Vec<Root>,
    slot: Option<Root>,
    result: Option<Root>,
    /// What each region gets on the way in: the bindings of an arm, or a loop's variable.
    gets: Vec<Vec<Root>>,
    regions: Vec<Vec<Self>>,
}

#[derive(Debug, Default)]
pub struct Func {
    name: String,
    line: usize,
    params: usize,
    body: Vec<Op>,
    /// The homes that can hold an object.
    counted: Full,
    /// The type of each.
    types: BTreeMap<Root, String>,
}

/// How often something was done, so that a test can see that it tested something.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub functions: usize,
    pub moves: usize,
    pub copies: usize,
    pub borrows: usize,
    pub drops: usize,
}

impl Seen {
    pub fn add(&mut self, other: Self) {
        self.functions += other.functions;
        self.moves += other.moves;
        self.copies += other.copies;
        self.borrows += other.borrows;
        self.drops += other.drops;
    }
}

// ----- The IR -----

/// A line without its place and without what stands in its texts.
fn cleaned(line: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    let mut skip = false;
    for c in line.trim().chars() {
        if inside {
            if skip {
                skip = false;
            } else if c == '\\' {
                skip = true;
            } else if c == '"' {
                inside = false;
                out.push(c);
            }
        } else {
            inside = c == '"';
            out.push(c);
        }
    }
    let (body, open) = out
        .strip_suffix(" {")
        .map_or((&*out, ""), |rest| (rest, " {"));
    let place = body.rfind(" @").filter(|at| {
        let word = &body[at + 2..];
        !word.contains(' ')
            && word.contains("..")
            && word.ends_with(|c: char| c.is_ascii_digit())
            && word.contains(':')
    });
    format!("{}{open}", &body[..place.unwrap_or(body.len())])
}

/// The names after each `mark` in `text`.
fn names(text: &str, mark: char) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices(mark) {
        let rest = &text[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        out.push(rest[..end].to_owned());
    }
    out
}

/// The end of what starts at `from`: the first `,` or closing bracket outside of other brackets.
fn end_of(text: &str, from: usize) -> usize {
    let mut depth = 0;
    for (i, c) in text[from..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' | ',' if depth == 0 => return from + i,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    text.len()
}

struct Reader<'a> {
    lines: &'a [&'a str],
    at: usize,
    f: Func,
    /// The home of each value by its name, and of each variable.
    values: BTreeMap<String, Root>,
    slots: BTreeMap<String, Root>,
    /// The variables for an element type: a value of one is a number.
    elements: Vec<String>,
    /// A range in the frame, until something else than a loop, a `print`, a `match` or a slice reads it.
    ranges: Full,
}

impl Reader<'_> {
    fn define(&mut self, name: &str, ty: &str) -> Root {
        let root = format!("v{}", self.values.len());
        assert!(
            self.values.insert(name.to_owned(), root.clone()).is_none(),
            "%{name}"
        );
        self.typed(&root, ty);
        root
    }

    fn typed(&mut self, root: &str, ty: &str) {
        const NUMBERS: [&str; 22] = [
            "bool",
            "i4",
            "i8",
            "i16",
            "i32",
            "i64",
            "u8",
            "u16",
            "u32",
            "u64",
            "f16",
            "bf16",
            "f32",
            "f64",
            "f8e4m3",
            "f8e5m2",
            "()",
            "never",
            "_",
            "{integer}",
            "{float}",
            "",
        ];
        self.f.types.insert(root.to_owned(), ty.to_owned());
        if !NUMBERS.contains(&ty) && !self.elements.iter().any(|e| e == ty) {
            self.f.counted.insert(root.to_owned());
        }
    }

    fn region(&mut self) -> Vec<Op> {
        let mut out = Vec::new();
        loop {
            let line = cleaned(self.lines[self.at]);
            if line.starts_with('}') {
                return out;
            }
            self.at += 1;
            if let Some(rest) = line.strip_prefix("local $") {
                let (name, ty) = rest.split_once(": ").expect("its type");
                let root = format!("s{}", self.slots.len());
                self.slots.insert(name.to_owned(), root.clone());
                self.typed(&root, ty);
            } else {
                let op = self.op(&line);
                out.push(op);
            }
        }
    }

    fn op(&mut self, line: &str) -> Op {
        let mut op = Op {
            line: self.at - 1,
            ..Op::default()
        };
        let (line, opens) = line.strip_suffix(" {").map_or((line, false), |l| (l, true));
        let (result, rest) = match line.strip_prefix('%').and_then(|l| l.split_once(" = ")) {
            Some((name, rest)) => (Some(name), rest),
            None => (None, line),
        };
        op.kind = rest.split(' ').next().expect("a word").to_owned();
        let (what, ty) = match rest.split_once(" : ") {
            Some((what, ty)) if op.kind != "for" => (what, ty),
            _ => (rest, ""),
        };
        if op.kind == "local.get" || op.kind == "local.set" {
            let name = what.split(['$', ',']).nth(1).expect("a variable").trim();
            op.slot = Some(self.slots[name].clone());
        }
        let items = if op.kind == "for" {
            what.rsplit(" in ").next().expect("what it goes through")
        } else {
            what
        };
        op.uses = names(items, '%')
            .iter()
            .map(|n| self.values[n].clone())
            .collect();
        for (i, v) in op.uses.iter().enumerate() {
            let only_looks = match &*op.kind {
                "for" | "print" | "match" => true,
                "index" => i > 0,
                _ => false,
            };
            if !only_looks {
                self.ranges.remove(v);
            }
        }
        // The values inside the regions have lower numbers than this one's result has in the text, but
        // the result stands first.
        if let Some(name) = result {
            let root = self.define(name, ty);
            if op.kind == "const" {
                self.f.counted.remove(&root);
            }
            if op.kind == "range" {
                self.ranges.insert(root.clone());
            }
            op.result = Some(root);
        }
        if !opens {
            return op;
        }
        match &*op.kind {
            "for" => {
                let (name, ty) = what["for %".len()..]
                    .split_once(" : ")
                    .expect("the variable");
                let ty = &ty[..ty.rfind(" in ").expect("what it goes through")];
                let root = self.define(name, ty);
                op.gets.push(vec![root]);
                op.regions.push(self.region());
            }
            "if" | "while" => {
                op.gets = vec![Vec::new(), Vec::new()];
                op.regions.push(self.region());
                self.at += 1;
                op.regions.push(self.region());
            }
            "and_then" | "or_else" => {
                op.gets.push(Vec::new());
                op.regions.push(self.region());
            }
            "match" => {
                while cleaned(self.lines[self.at]) != "}" {
                    let arm = cleaned(self.lines[self.at]);
                    self.at += 1;
                    let mut gets = Vec::new();
                    for (at, _) in arm.match_indices('%') {
                        let (name, _) = arm[at + 1..].split_once(" : ").expect("its type");
                        let from = at + 1 + name.len() + 3;
                        let root = self.define(name, arm[from..end_of(&arm, from)].trim());
                        gets.push(root);
                    }
                    op.gets.push(gets);
                    op.regions.push(self.region());
                    self.at += 1;
                }
            }
            other => panic!("`{other}` has a region"),
        }
        self.at += 1;
        op
    }
}

/// The functions of an IR file, with what computes each global.
pub fn read(ir: &str) -> Vec<Func> {
    let lines: Vec<&str> = ir.lines().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = cleaned(lines[at]);
        at += 1;
        let Some(head) = line.strip_suffix(" {") else {
            continue;
        };
        let mut r = Reader {
            lines: &lines,
            at,
            f: Func {
                line: at - 1,
                ..Func::default()
            },
            values: BTreeMap::new(),
            slots: BTreeMap::new(),
            elements: Vec::new(),
            ranges: Full::new(),
        };
        if let Some(rest) = head.strip_prefix("fn @") {
            let end = rest.find(['[', '(']).expect("its parameters");
            r.f.name = rest[..end].to_owned();
            let mut from = end;
            if rest[from..].starts_with('[') {
                let close = end_of(rest, from + 1);
                // `end_of` stops at a comma too.
                let mut part = from + 1;
                let mut stop = close;
                loop {
                    if let Some(name) = rest[part..stop].trim().strip_prefix("dtype ") {
                        r.elements.push(name.to_owned());
                    }
                    if rest[stop..].starts_with(']') {
                        break;
                    }
                    part = stop + 1;
                    stop = end_of(rest, part);
                }
                from = stop + 1;
            }
            let mut part = from + 1;
            while rest[part..].trim_start().starts_with('%') {
                let stop = end_of(rest, part);
                let (name, ty) = rest[part..stop]
                    .trim()
                    .trim_start_matches('%')
                    .split_once(": ")
                    .expect("its type");
                let ty = ty.split(" size_of").next().expect("a type");
                r.define(name, ty);
                r.f.params += 1;
                part = stop + 1;
                if !rest[stop..].starts_with(',') {
                    break;
                }
            }
        } else if let Some(rest) = head.strip_prefix("global @") {
            r.f.name = rest.split(':').next().expect("its name").to_owned();
        } else {
            continue;
        }
        r.f.body = r.region();
        at = r.at + 1;
        for v in &r.ranges {
            r.f.counted.remove(v);
        }
        out.push(r.f);
    }
    out
}

// ----- The steps -----

#[derive(Debug, Default, Clone)]
struct Step {
    ways: String,
    before: Vec<Root>,
    after: Vec<Root>,
    leave: Vec<Root>,
}

/// The steps of one function, by the number of a line.
#[derive(Debug, Default, Clone)]
pub struct Steps {
    line: usize,
    enter: Vec<Root>,
    unset: bool,
    ops: BTreeMap<usize, Step>,
    regions: BTreeMap<(usize, usize), Vec<Root>>,
}

/// What `steps.efe` printed for this IR.
pub fn steps(ir: &str, printed: &str) -> Vec<Steps> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(ir.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line = |byte: &str| {
        let byte: usize = byte.parse().expect("a byte");
        starts.partition_point(|s| *s <= byte) - 1
    };
    let roots = |text: &str| -> Vec<Root> { text.split_whitespace().map(str::to_owned).collect() };
    let mut out: Vec<Steps> = Vec::new();
    for l in printed.lines() {
        let (word, rest) = l.split_once(' ').expect("a word");
        let (at, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        match word {
            "fn" => out.push(Steps {
                line: line(at),
                enter: roots(rest),
                ..Steps::default()
            }),
            "unset" => out.last_mut().expect("a function").unset = true,
            "op" => {
                let parts: Vec<&str> = rest.split('|').collect();
                let step = Step {
                    ways: parts[0].trim().to_owned(),
                    before: roots(parts[1]),
                    after: roots(parts[2]),
                    leave: roots(parts[3]),
                };
                let f = out.last_mut().expect("a function");
                assert!(f.ops.insert(line(at), step).is_none(), "{l}");
            }
            "in" => {
                let (k, rest) = rest.split_once(' ').expect("a region");
                let f = out.last_mut().expect("a function");
                let key = (line(at), k.parse().expect("a number"));
                assert!(f.regions.insert(key, roots(rest)).is_none(), "{l}");
            }
            _ => panic!("{l}"),
        }
    }
    out
}

/// Puts a list of drops with one mistake in the place of `old`, in each way that there is.
fn lists(
    out: &mut Vec<(String, Steps)>,
    right: &Steps,
    what: &str,
    old: &[Root],
    put: &dyn Fn(&mut Steps, Vec<Root>),
) {
    for i in 0..old.len() {
        let mut less = old.to_vec();
        let root = less.remove(i);
        let mut more = old.to_vec();
        more.push(root.clone());
        for (list, how) in [(less, "isn't dropped"), (more, "is dropped twice")] {
            let mut wrong = right.clone();
            put(&mut wrong, list);
            out.push((format!("{what}: {root} {how}"), wrong));
        }
    }
}

/// Every way to leave out one drop, to drop a root once more in the same place or before the op's result, and to make one
/// move a copy or the other way round. Each is one wrong step.
pub fn mistakes(right: &Steps) -> Vec<(String, Steps)> {
    let mut out = Vec::new();
    lists(&mut out, right, "at the start", &right.enter, &|s, l| {
        s.enter = l;
    });
    for (key, list) in &right.regions {
        let what = format!("line {}, region {}", key.0 + 1, key.1);
        lists(&mut out, right, &what, list, &|s, l| {
            s.regions.insert(*key, l);
        });
    }
    for (at, step) in &right.ops {
        let what = format!("line {}", at + 1);
        lists(&mut out, right, &what, &step.before, &|s, l| {
            s.ops.get_mut(at).expect("the op").before = l;
        });
        lists(&mut out, right, &what, &step.after, &|s, l| {
            s.ops.get_mut(at).expect("the op").after = l;
        });
        lists(&mut out, right, &what, &step.leave, &|s, l| {
            s.ops.get_mut(at).expect("the op").leave = l;
        });
    }
    for (at, step) in &right.ops {
        for i in 0..step.after.len() {
            let mut wrong = right.clone();
            let early = wrong.ops.get_mut(at).expect("the op");
            let root = early.after.remove(i);
            out.push((format!("line {}: {root} too early", at + 1), {
                early.before.push(root);
                wrong
            }));
        }
        for (i, w) in step.ways.char_indices() {
            let other = match w {
                'm' => "c",
                'c' => "m",
                'b' => "m",
                _ => continue,
            };
            let mut wrong = right.clone();
            wrong
                .ops
                .get_mut(at)
                .expect("the op")
                .ways
                .replace_range(i..=i, other);
            out.push((
                format!("line {}, operand {i}: {other} for {w}", at + 1),
                wrong,
            ));
        }
    }
    out
}

// ----- The check -----

/// Whether an op takes operand `i` of `n`. `base` is the type of its first one.
fn takes(kind: &str, i: usize, n: usize, base: &str) -> bool {
    match kind {
        "struct.new" | "enum.new" | "list.new" | "map.new" | "layer.new" | "array" | "call"
        | "call.method" | "local.set" | "yield" | "return" | "push" | "field_set" => true,
        "add" | "concat" | "pop" | "remove" => i == 0,
        "insert" => i != 1,
        "index_set" => {
            i == 0 || i == n - 1 || base.starts_with("map[") || base == "unknown" || base == "map"
        }
        _ => false,
    }
}

/// What a `yield` does besides leaving its region: it makes the result of the op around it. That of an `and_then` or an
/// `or_else` is made of the left side too.
#[derive(Clone, Copy, Default)]
struct End<'a> {
    result: Option<&'a Root>,
    left: Option<&'a Root>,
}

struct Walk<'a> {
    f: &'a Func,
    s: &'a Steps,
    seen: Seen,
}

type Out = Result<Option<Full>, String>;

impl Walk<'_> {
    fn drop(&mut self, full: &mut Full, roots: &[Root], line: usize) -> Result<(), String> {
        for r in roots {
            self.seen.drops += 1;
            if !full.remove(r) {
                return Err(format!(
                    "line {}: {r} is dropped and holds nothing",
                    line + 1
                ));
            }
        }
        Ok(())
    }

    fn give(&self, full: &mut Full, root: &Root, line: usize) -> Result<(), String> {
        if self.f.counted.contains(root) && !full.insert(root.clone()) {
            return Err(format!("line {}: {root} is written and is full", line + 1));
        }
        Ok(())
    }

    /// The operands of an op, without what it drops afterwards.
    fn operands(&mut self, op: &Op, ways: &str, full: &mut Full) -> Result<(), String> {
        let line = op.line + 1;
        let uses: Vec<&Root> = if op.kind == "local.get" {
            op.slot.iter().collect()
        } else {
            op.uses.iter().collect()
        };
        let ways: Vec<char> = if ways.is_empty() {
            vec!['-'; uses.len()]
        } else {
            ways.chars().collect()
        };
        if ways.len() != uses.len() {
            return Err(format!("line {line}: {} operands", uses.len()));
        }
        let base = uses.first().map_or("", |u| &*self.f.types[*u]);
        for (i, (root, way)) in uses.iter().zip(&ways).enumerate() {
            if self.f.counted.contains(*root) != (*way != '-') {
                return Err(format!("line {line}: {root} as `{way}`"));
            }
            if *way == '-' {
                continue;
            }
            if !full.contains(*root) {
                return Err(format!("line {line}: {root} is read and is empty"));
            }
            let taken = op.kind == "local.get" || takes(&op.kind, i, uses.len(), base);
            if taken != (*way != 'b') {
                return Err(format!("line {line}: {root} as `{way}` in `{}`", op.kind));
            }
            match way {
                'm' => self.seen.moves += 1,
                'c' => self.seen.copies += 1,
                _ => self.seen.borrows += 1,
            }
        }
        for (i, root) in uses.iter().enumerate() {
            if ways[i] == 'm' {
                // What the op has now, it may change or free. So nothing else of it may look there.
                for (k, other) in uses.iter().enumerate() {
                    if k != i && other == root && ways[k] != 'c' {
                        return Err(format!("line {line}: {root} moves and is used again"));
                    }
                }
                full.remove(*root);
            }
        }
        Ok(())
    }

    fn walk(&mut self, ops: &[Op], mut full: Full, end: End) -> Out {
        for op in ops {
            let step = self.s.ops.get(&op.line).cloned().unwrap_or_default();
            self.operands(op, &step.ways, &mut full)?;
            let copies = op.kind == "for" && self.f.types[&op.uses[0]] == "range";
            if !copies && !step.before.is_empty() {
                return Err(format!("line {}: a drop before the result", op.line + 1));
            }
            self.drop(&mut full, &step.before, op.line)?;
            match &*op.kind {
                "return" | "unreachable" => {
                    self.drop(&mut full, &step.after, op.line)?;
                    if !full.is_empty() {
                        return Err(format!("line {}: {full:?} at a `{}`", op.line + 1, op.kind));
                    }
                    return Ok(None);
                }
                "yield" | "condition" => {
                    let left = end.left.filter(|r| self.f.counted.contains(*r));
                    if left.is_some_and(|r| !full.contains(r)) {
                        return Err(format!("line {}: the left side is empty", op.line + 1));
                    }
                    if let Some(r) = end.result {
                        self.give(&mut full, r, op.line)?;
                    }
                    self.drop(&mut full, &step.after, op.line)?;
                    return Ok(Some(full));
                }
                "if" | "match" => {
                    let to = End {
                        result: op.result.as_ref(),
                        left: None,
                    };
                    let mut met: Option<Full> = None;
                    for k in 0..op.regions.len() {
                        let Some(got) = self.region(op, k, full.clone(), to)? else {
                            continue;
                        };
                        if met.as_ref().is_some_and(|e| *e != got) {
                            return Err(format!("line {}: {met:?} and {got:?}", op.line + 1));
                        }
                        met = Some(got);
                    }
                    let Some(met) = met else { return Ok(None) };
                    full = met;
                }
                "for" => {
                    let list = &op.uses[0];
                    let is_range = self.f.types[list] == "range";
                    if self.f.counted.contains(list) && !is_range && !full.contains(list) {
                        return Err(format!("line {}: the loop lost {list}", op.line + 1));
                    }
                    self.pass(op, 0, full.clone(), &full)?;
                    self.drop(&mut full, &step.leave, op.line)?;
                }
                "while" => {
                    let Some(mut test) = self.region(op, 0, full.clone(), End::default())? else {
                        return Ok(None);
                    };
                    self.pass(op, 1, test.clone(), &full)?;
                    self.drop(&mut test, &step.leave, op.line)?;
                    full = test;
                }
                "and_then" | "or_else" => {
                    let to = End {
                        result: op.result.as_ref(),
                        left: Some(&op.uses[0]),
                    };
                    let through = self.region(op, 0, full.clone(), to)?;
                    // Past the region the result is the left side's `bool`.
                    if let Some(r) = &op.result {
                        self.give(&mut full, r, op.line)?;
                    }
                    self.drop(&mut full, &step.leave, op.line)?;
                    if through.as_ref().is_some_and(|e| *e != full) {
                        return Err(format!("line {}: {through:?} and {full:?}", op.line + 1));
                    }
                }
                _ => {}
            }
            if let Some(r) = op.result.as_ref().filter(|_| op.regions.is_empty()) {
                self.give(&mut full, r, op.line)?;
            }
            if op.kind == "local.set" {
                let slot = op.slot.as_ref().expect("a variable");
                self.give(&mut full, slot, op.line)?;
            }
            self.drop(&mut full, &step.after, op.line)?;
        }
        Err(format!("{}: a region without an end", self.f.name))
    }

    /// Region `k` of an op, with what it gets.
    fn region(&mut self, op: &Op, k: usize, mut full: Full, end: End) -> Out {
        for r in &op.gets[k] {
            self.give(&mut full, r, op.line)?;
        }
        let drops = self.s.regions.get(&(op.line, k)).cloned();
        self.drop(&mut full, &drops.unwrap_or_default(), op.line)?;
        self.walk(&op.regions[k], full, end)
    }

    /// One pass of a loop's body, which has to leave `again` full for the next one.
    fn pass(&mut self, op: &Op, k: usize, full: Full, again: &Full) -> Result<(), String> {
        match self.region(op, k, full, End::default())? {
            Some(end) if end != *again => Err(format!(
                "line {}: {end:?} after a pass, and {again:?} before",
                op.line + 1
            )),
            _ => Ok(()),
        }
    }
}

/// Goes every way through the function, or says what is wrong.
pub fn check(f: &Func, s: &Steps) -> Result<Seen, String> {
    let wrong = |why: String| format!("{}: {why}", f.name);
    if f.line != s.line {
        return Err(wrong(format!("lines {} and {}", f.line + 1, s.line + 1)));
    }
    if s.unset {
        return Err(wrong("a variable is read before it is set".to_owned()));
    }
    let mut w = Walk {
        f,
        s,
        seen: Seen {
            functions: 1,
            ..Seen::default()
        },
    };
    let mut full: Full = (0..f.params)
        .map(|n| format!("v{n}"))
        .filter(|r| f.counted.contains(r))
        .collect();
    w.drop(&mut full, &s.enter, f.line).map_err(wrong)?;
    w.walk(&f.body, full, End::default()).map_err(wrong)?;
    Ok(w.seen)
}

/// The lines of the IR, each with its steps, for a golden.
pub fn annotated(ir: &str, steps: &[Steps]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (n, line) in ir.lines().enumerate() {
        let from = line.len() - line.trim_start().len();
        writeln!(out, "{}{}", &line[..from], cleaned(line)).unwrap();
        for f in steps {
            if f.line == n && !f.enter.is_empty() {
                writeln!(out, "    # drops {}", f.enter.join(" ")).unwrap();
            }
            if let Some(s) = f.ops.get(&n) {
                let ways = if s.ways.is_empty() { "-" } else { &s.ways };
                let mut line = format!("    # {ways}");
                for (what, list) in [
                    ("before", &s.before),
                    ("after", &s.after),
                    ("leaving", &s.leave),
                ] {
                    if !list.is_empty() {
                        write!(line, ", drops {} {what}", list.join(" ")).unwrap();
                    }
                }
                writeln!(out, "{line}").unwrap();
            }
            for ((_, k), list) in f.regions.range((n, 0)..=(n, usize::MAX)) {
                writeln!(out, "    # into region {k} drops {}", list.join(" ")).unwrap();
            }
        }
    }
    out
}

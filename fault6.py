"""python fault6.py N: plants fault N of the three forms. Without N it checks that each one can be planted."""
import sys
H = "compiler/backend/hold.efe"; B = "compiler/backend/body.efe"
def rep(s, a, b):
    assert s.count(a) == 1, (s.count(a), a); return s.replace(a, b)
def one(s):
    s = rep(s, "else if live[s] { Way.Copy }", "else if live[s] && !changes(b, roots, flows, ops, i, s) { Way.Copy }")
    return s + '''
fn changes(b: m.Body, roots: Roots, flows: list[Flow], ops: list[m.OpId], i: i64, s: i64) -> bool {
    for k in i + 1..len(ops) {
        let o = b.ops[ops[k].n];
        let gives = match o.result { Option.Some(v) => true, Option.None => false };
        match o.kind {
            m.Kind.If(then, other, ..) => {
                if gives && (flows[then.n].fills[s] || flows[other.n].fills[s]) { return true; }
            }
            _ => {}
        }
    }
    false
}
'''
def two(s):
    for side, x in (("then", "first"), ("other", "second")):
        s = rep(s, f"out.enter[{side}.n] = difference(roots, live, {x});", f"out.enter[{side}.n] = forgotten(roots, difference(roots, live, {x}), params, o, flows[{side}.n].stops);")
    return s + '''
fn forgotten(roots: Roots, all: list[i64], params: i64, o: m.Op, stops: bool) -> list[i64] {
    let gives = match o.result { Option.Some(v) => true, Option.None => false };
    if !gives || !stops { return all; }
    let mut out: list[i64] = [];
    for r in all {
        if r < params || r >= roots.values { out = push(out, r); }
    }
    out
}
'''
def three(s):
    c = "count.copied(s, f.body, at, o)"
    return rep(s, f"s = {c};", f"s = match o.kind {{\n                            m.Kind.Call(func, ..) => if module.funcs[func.n].name == f.name {{ s }} else {{ {c} }},\n                            _ => {c},\n                        }};")
FAULTS = [("a variable that changes later in the expression is read without a count", H, one),
          ("what is made already stays on the way out through a return", H, two),
          ("a call of itself gets no count for an argument that is read again", B, three)]
def plant(k):
    what, name, f = FAULTS[k - 1]
    return name, f(open(name, encoding="utf8", newline="").read()), what
if len(sys.argv) > 1:
    path, text, what = plant(int(sys.argv[1]))
    open(path, "w", encoding="utf8", newline="").write(text)
    print(what)
else:
    for k in range(len(FAULTS)): plant(k + 1)
    print("all can be planted")

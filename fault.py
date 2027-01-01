"""python fault.py N: plants fault N in compiler/backend. Without N it checks that each one can be planted."""
import sys
B = "compiler/backend/"
H = "hold.efe"
FAULTS = [
 ("an operand moves although the op needs it again", H, "later[p] || again(uses, i)", "later[p]"),
 ("an operand moves although a path ahead reads it", H, "later[p] || again(uses, i)", "again(uses, i)"),
 ("no operand ever moves", H, "            Way.Move\n        });", "            Way.Copy\n        });"),
 ("nothing is dropped on the way into the first region of an if", H, "out.enter[then.n] = difference(roots, live, first);", ""),
 ("nothing is dropped on the way into the second region of an if", H, "out.enter[other.n] = difference(roots, live, second);", ""),
 ("nothing is dropped past the region of an and_then", H, "out.leave[at] = difference(roots, live, rest);\n                        lefts", "lefts"),
 ("the left side isn't dropped past the region", H, "out.leave[at] = difference(roots, live, rest);\n                        lefts", "out.leave[at] = difference(roots, live, end);\n                        lefts"),
 ("the left side is dropped before the region", H, "out.enter[right] = difference(roots, live, inside);", "out.enter[right] = concat(difference(roots, live, inside), difference(roots, end, rest));"),
 ("the left side is dropped before the result has its home", H, "m.Kind.Yield(..) => { drops = concat(drops, lefts[r]); }", "m.Kind.Yield(..) => { out.before[at] = lefts[r]; }"),
 ("the left side isn't dropped through the region", H, "m.Kind.Yield(..) => { drops = concat(drops, lefts[r]); }", "m.Kind.Yield(..) => {}"),
 ("the left side is dropped twice through the region", H, "m.Kind.Yield(..) => { drops = concat(drops, lefts[r]); }", "m.Kind.Yield(..) => { drops = concat(concat(drops, lefts[r]), lefts[r]); }"),
 ("nothing is dropped on the way into an arm", H, "out.enter[a.body.n] = difference(roots, full, into(flows[a.body.n], rest));", ""),
 ("a binding that nothing reads isn't dropped", H, "full = with(full, roots.place[bind.value.n]);", "full = full;"),
 ("a loop doesn't hold its list", H, "if module.types[b.values[items.n].n] != m.Type.Range {", "if false {"),
 ("a loop holds its range", H, "if module.types[b.values[items.n].n] != m.Type.Range {", "if true {"),
 ("a result that nothing reads isn't dropped", H, "drops = push(drops, v.n);", ""),
 ("a variable that is set and never read isn't dropped", H, "drops = push(drops, roots.of[s]);", ""),
 ("an operand that stands twice is dropped twice", H, "ways[k] != Way.Move && is_last(uses, k)", "ways[k] != Way.Move"),
 ("an operand that was read for the last time isn't dropped", H, "drops = push(drops, roots.of[p]);\n                    }\n                }\n            }\n            out.ways", "}\n                }\n            }\n            out.ways"),
 ("a parameter that nothing reads isn't dropped", H, "out.enter[0] = push(out.enter[0], n);", ""),
 ("a constant text has a count", H, "m.Kind.Const(..) => { out[v.n] = false; }", "m.Kind.Const(..) => {}"),
 ("one way that fills a variable is enough", H, "both(a.fills, b.fills)", "union(a.fills, b.fills)"),
 ("what a region fills is held before it", H, "if end[p] && !f.fills[p]", "if end[p]"),
 ("what only the body of a while reads isn't held in its test", H, "into(flows[cond.n], union(rest, flows[body.n].reads))", "into(flows[cond.n], rest)"),
 ("nothing is dropped on the way out of a while", H, "out.leave[at] = difference(roots, between, rest);", ""),
 ("nothing is dropped on the way out of a for", H, "out.leave[at] = difference(roots, head, rest);", ""),
 ("add only borrows its left side", "operands.efe", "if what == m.BinOp.Add { taken([a]) }", "if what == m.BinOp.Add { borrowed([a]) }"),
 ("push only borrows the item", "operands.efe", "m.Builtin.Push => [true, true]", "m.Builtin.Push => [true]"),
 ("a program with a variable that isn't set is compiled", "body.efe", "if plan.unset >= 0 {", "if false {"),
]
def plant(k):
    what, name, a, b = FAULTS[k - 1]
    s = open(B + name, encoding="utf8", newline="").read()
    assert s.count(a) == 1, (k, what, s.count(a))
    return B + name, s.replace(a, b), what
if len(sys.argv) > 1:
    path, s, what = plant(int(sys.argv[1]))
    open(path, "w", encoding="utf8", newline="").write(s)
    print(what)
else:
    for k in range(1, len(FAULTS) + 1): plant(k)
    print(len(FAULTS), "faults can be planted")

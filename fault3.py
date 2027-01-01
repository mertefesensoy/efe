"""python fault3.py N: plants fault N of step 3 in compiler/backend. Without N it checks that each one can be planted."""
import sys
B = "compiler/backend/"
W = '''            if s.role == names.Role.Program {
                s.todo = push(s.todo, state.Todo.Drops(roots: s.plan.leave[at]));
            }
'''
L = '''            s.todo = push(s.todo, state.Todo.Lines(text: after + ":\\n"));
'''
FAULTS = [
 ("nothing is dropped on the way into a region", "body.efe", "s = count.released(s, s.plan.enter[id.n]);", "s = s;"),
 ("nothing is dropped on the way out of a while", "body.efe", W, ""),
 ("what a while drops stands before its label", "body.efe", W + L, L + W),
 ("nothing is dropped on the way out of a for", "body.efe", "                        s.todo = push(s.todo, state.Todo.Drops(roots: s.plan.leave[at]));\n                    }\n                    flow", "                    }\n                    flow"),
 ("nothing is dropped after an op", "body.efe", "s.todo = push(s.todo, state.Todo.Drops(roots: s.plan.after[at]));", ""),
 ("the drops stand before the op", "body.efe", "s.todo = push(s.todo, state.Todo.Drops(roots: s.plan.after[at]));", "s = count.released(s, s.plan.after[at]);"),
 ("no count for a variable that is read again", "body.efe", "state.store(count.read(s, at), o)", "state.store(s, o)"),
 ("no count for a global that is read", "body.efe", "                s = count.keep(s);\n", "                s = s;\n"),
 ("no count for an operand that is read again", "body.efe", "                        s = count.copied(s, f.body, at, o);\n", ""),
 ("keep counts a constant", "count.efe", '{after}\\n  add dword', None),
 ("drop counts a constant", "count.efe", '{after}\\n  sub dword', None),
 ("drop never frees", "count.efe", '+ f"  jne {after}\\n" + less', '+ f"  jmp {after}\\n" + less'),
 ("drop always frees", "count.efe", '+ f"  jne {after}\\n" + less', '+ less'),
 ("a constant has the count 1", "program.efe", "count.number(out, -1)", "count.number(out, 1)"),
 ("the sides of + are exchanged", "texts.efe", '"rt.texts.join", [a, b]', '"rt.texts.join", [b, a]'),
 ("> is <", "texts.efe", '"rt.strings.less", [b, a]', '"rt.strings.less", [a, b]'),
 ("<= is not turned round", "texts.efe", " || what == m.BinOp.Le {", " {"),
 ("a pattern takes the other texts", "texts.efe", "jne {arm}", "je {arm}"),
 ("an end that is left out is one", "texts.efe", 'weak.Side(payload: "0", code: "0")', 'weak.Side(payload: "0", code: "6")'),
 ("len gives one word", "texts.efe", 's.code = s.code + "  mov rdx, 17\\n";', ""),
 ("an offset without a type is an i64", "texts.efe", "return state.side(s.values[x.n]);", 'return weak.Side(payload: state.side(s.values[x.n]).payload, code: "6");'),
 ("an index has no place", "texts.efe", "-> state.State {\n    let mut s = state.placed(s0, o);\n    match s.values[at.n]", "-> state.State {\n    let mut s = s0;\n    match s.values[at.n]"),
 ("+ has no place", "texts.efe", "-> state.State {\n    let mut s = state.placed(s0, o);\n    // `a > b`", "-> state.State {\n    let mut s = s0;\n    // `a > b`"),
 ("a block is given back with its old bytes", "body.efe", "        s = count.spoiled(s);\n", "        s = s;\n"),
 ("nobody drops the globals at the end", "globals.efe", "            out = push(out, names.global(g.name));\n        }\n    }\n    out\n}\n\n/// How many", "            out = out;\n        }\n    }\n    out\n}\n\n/// How many"),
]
def plant(k):
    what, name, a, b = FAULTS[k - 1]
    s = open(B + name, encoding="utf8", newline="").read()
    if b is None:
        assert s.count("jle " + a) == 1, (k, what, s.count("jle " + a))
        return B + name, s.replace("jle " + a, "jl " + a), what
    assert s.count(a) == 1, (k, what, s.count(a))
    return B + name, s.replace(a, b), what
if len(sys.argv) > 1:
    path, text, what = plant(int(sys.argv[1]))
    open(path, "w", encoding="utf8", newline="").write(text)
    print(what)
else:
    for k in range(1, len(FAULTS) + 1):
        plant(k)
    print(len(FAULTS), "faults, each can be planted")

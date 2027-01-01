"""python fault4.py N: plants fault N of steps 4 and 5. Without N it checks that each one can be planted."""
import sys
C = "compiler/backend/"
R = "runtime/"
P = "-> state.State {\n    let mut s = state.placed(s0, o);\n    "
Q = "-> state.State {\n    let mut s = s0;\n    "
FAULTS = [
 ("padded takes a text without a count", C+"formats.efe", "        s.code = s.code + state.load(\"rax\", s.values[a.n]);\n        s = count.keep(s);\n    } else {", "        s.code = s.code + state.load(\"rax\", s.values[a.n]);\n    } else {"),
 ("str of a text gives no count", C+"formats.efe", "return state.store(count.keep(s), o);", "return state.store(s, o);"),
 ("a bool gets zeros as a number", C+"formats.efe", 'if is_text || e == m.Elem.Bool { "0" }', 'if is_text { "0" }'),
 ("a number is no number in a width", C+"formats.efe", '{ "0" } else { "1" }', '{ "0" } else { "0" }'),
 ("a base and a precision are exchanged", C+"formats.efe", 'if spec.based { "rt.format.whole" }', 'if !spec.based { "rt.format.whole" }'),
 ("the width is left out", C+"formats.efe", "    if spec.wide {", "    if false {"),
 ("parse has no place", C+"formats.efe", P+"let of = number.elem", Q+"let of = number.elem"),
 ("parse reads another type", C+"formats.efe", 'digits: f"{number.code_of(of)}"', 'digits: f"{number.code_of(of) + 1}"'),
 ("an f16 is read as a bf16", C+"number.efe", "m.Elem.F16 => 11", "m.Elem.F16 => 12"),
 ("a spec with something behind it is one", C+"specs.efe", "out.fine = !wrong && i == n;", "out.fine = !wrong;"),
 ("a spec without digits behind the point is one", C+"specs.efe", "end == i + 1 || ", ""),
 ("a letter before the side isn't skipped", C+"specs.efe", "i = first + 1;", "i = 1;"),
 ("step 3's 21: an offset without a type is an i64", C+"texts.efe", "return state.side(s.values[x.n]);", 'return weak.Side(payload: state.side(s.values[x.n]).payload, code: "6");'),
 ("drops behind a jump aren't noticed", C+"hold.efe", "leaves && len(p.after[at]) > 0", "false"),
 ("a loop holds its range", C+"body.efe", "let gone = s.plan.before[at];", "let gone: list[i64] = [];"),
 ("a loop reads its bounds after the drop", C+"ranges.efe", "    for k in 0..2 {\n", "    s = count.released(s, gone);\n    for k in 0..2 {\n"),
 ("no count for a range in a global", C+"body.efe", " || module.types[o.ty.n] == m.Type.Range {\n                s = count.keep", " {\n                s = count.keep"),
 ("a missing end is no error", C+"ranges.efe", "je .L{s.out.label}", "jo .L{s.out.label}"),
 ("a missing start keeps the code 0", C+"ranges.efe", "mov {start}, 17", "mov {start}, 0"),
 ("the bounds are exchanged", C+"ranges.efe", "low: bounds[0], high: bounds[1]", "low: bounds[1], high: bounds[0]"),
 ("a range is made without a place", C+"ranges.efe", P+"// Made before", Q+"// Made before"),
 ("a range is given back as a text", R+"free.efe", "raw.load32(p + 4) == 5", "raw.load32(p + 4) == 4"),
 ("a u64 bound is an i64", R+"ranges.efe", "code <= 6 || number < 9223372036854775808", "code <= 10"),
 ("a bound below 0 is a u64", R+"ranges.efe", "code <= 6 || number", "code <= 5 || number"),
 ("the end has the code of the start", R+"ranges.efe", "raw.store32(p + 36, b_code)", "raw.store32(p + 36, a_code)"),
 ("a slice by a range leaves out its end", R+"ranges.efe", "raw.load32(r + 36), raw.load64(r + 24))\n}", "0, raw.load64(r + 24))\n}"),
]
def plant(k):
    what, name, a, b = FAULTS[k - 1]
    s = open(name, encoding="utf8", newline="").read()
    assert s.count(a) == 1, (k, what, s.count(a))
    return name, s.replace(a, b), what
if len(sys.argv) > 1:
    path, text, what = plant(int(sys.argv[1]))
    open(path, "w", encoding="utf8", newline="").write(text)
    print(what)
else:
    for k in range(1, len(FAULTS) + 1):
        try: plant(k)
        except AssertionError as e: print("CAN'T", e)
    print(len(FAULTS), "faults, each can be planted")

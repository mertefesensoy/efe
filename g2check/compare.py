"""Sorts the differences between two versions of the parser. Needs the folder with old.hash, new.hash, and `show`."""
import ast, collections, re, subprocess, sys
old_exe, new_exe, folder = sys.argv[1:4]
read = lambda p: [l.rstrip("\n").split("\t") for l in open(p, encoding="utf8")]
old, new = read("old.hash"), read("new.hash")
assert len(old) == len(new), (len(old), len(new))
diff = [int(o[0]) for o, n in zip(old, new) if o[2:] != n[2:]]
print("texts:", collections.Counter(o[1].split(":")[0] for o in old), "accepted before:", sum(o[2] == "1" for o in old), "now:", sum(n[2] == "1" for n in new))
print("different:", len(diff), collections.Counter(old[i][1].split(":")[0] for i in diff))
print("accepted before, refused now:", sum(o[2] == "1" and n[2] == "0" for o, n in zip(old, new)))
print("refused before, accepted now:", sum(o[2] == "0" and n[2] == "1" for o, n in zip(old, new)))
open("list", "w").write("\n".join(map(str, diff)))
def show(exe):
    text = subprocess.run([exe, "show", folder, "list"], capture_output=True, encoding="utf8", check=True).stdout
    out = {}
    for part in text.split("@@ ")[1:]:
        lines = part.split("\n")
        d = {"SRC": "", "LEX": [], "PARSE": [], "SEXPR": "", "TREE": ""}
        for l in lines[1:]:
            k, _, v = l.partition(" ")
            if k in ("LEX", "PARSE"): d[k].append(v)
            elif k in d: d[k] = v
        out[int(lines[0].split(" ")[0])] = d
    return out
a, b = show(old_exe), show(new_exe)
spans = re.compile(r"Span \{ start: \d+, end: \d+ \}")
classes, samples = collections.Counter(), collections.defaultdict(list)
for i in diff:
    o, n = a[i], b[i]
    gone = [x for x in o["LEX"] if x not in n["LEX"]]
    come = [x for x in n["LEX"] if x not in o["LEX"]]
    empty = [x for x in come if "holds no value" in x]
    marks = [x for x in come if "u{feff}" in x.split("error", 1)[-1]]
    rest = [x for x in come if x not in empty and x not in marks]
    kind = []
    bad = False
    for x in empty:
        # The hole that is called empty has spaces and a comment that is no doc comment.
        m = re.match(r"\d+\.\.\d+ \d+:\d+ (\"(?:[^\"\\]|\\.)*\")", x)
        if not re.match(r'"\{(?: |\\t)*//(?:/?$|/"|/\}|/:|///|[^/])', m.group(1)) and not re.match(r'"\{(?: |\\t)*//(//|[^/])', m.group(1)):
            bad = True
    if empty: kind.append("a hole with only a comment")
    if marks: kind.append("the mark at the start of a hole")
    if rest or gone: kind.append("other lexing errors changed")
    if not come and not gone:
        if o["PARSE"] != n["PARSE"]: kind.append("PARSE ERRORS CHANGED")
        elif o["SEXPR"] != n["SEXPR"]: kind.append("TREE CHANGED")
        elif spans.sub("S", o["TREE"]) != spans.sub("S", n["TREE"]): kind.append("TREE CHANGED BUT NOT ITS SEXPR")
        else: kind.append("only positions in the tree")
    if bad: kind.append("EMPTY WITHOUT A COMMENT?")
    k = " + ".join(kind) + (" [accepted before]" if old[i][2] == "1" else "")
    classes[k] += 1
    if len(samples[k]) < 6 or (old[i][1] not in ("random", "small") and len(samples[k]) < 30): samples[k].append(i)
for k, c in classes.most_common():
    print(f"\n== {c}: {k}")
    for i in samples[k]:
        print("  ", old[i][1], a[i]["SRC"][:160])
        for name, v in (("before", a[i]), ("now", b[i])):
            print("      ", name, [x[:150] for x in v["LEX"]], [x[:150] for x in v["PARSE"]], v["SEXPR"][:160])

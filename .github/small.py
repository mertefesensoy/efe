# What a failed run of the random programs says, without the large programs.
import re, sys
t = open(sys.argv[1], encoding="utf8", errors="replace").read()
i = t.find("seeds failed")
t = t[max(0, i - 20):] if i >= 0 else t[-3000:]
out = []
for l in t.split("\n"):
    if re.match(r"Only this one runs with|----- main.efe -----|----- The whole program -----", l) : break
    out.append(l[:300])
print("\n".join("    " + l for l in out[:75]))

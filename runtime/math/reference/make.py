"""Writes the reference results: `exp.txt` and one such file for each other function.

    python -I runtime/math/reference/make.py            write the files
    python -I runtime/math/reference/make.py --check    compare them instead

The same script always writes the same bytes: the points come from its own generator.
The format is described at the top of each file. `exact.py` has the arithmetic.
"""

import sys

sys.dont_write_bytecode = True
HERE = __file__.replace("\\", "/").rsplit("/", 1)[0]
sys.path.insert(0, HERE)

from fractions import Fraction

import exact
from exact import BF16, F16, F32, F64, F8E4M3, F8E5M2

NARROW = (F16, BF16, F8E4M3, F8E5M2)


class Random:
    """SplitMix64."""

    def __init__(self, seed):
        self.state = seed

    def next(self):
        self.state = (self.state + 0x9E3779B97F4A7C15) % 2**64
        z = self.state
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9 % 2**64
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB % 2**64
        return z ^ (z >> 31)

    def between(self, a, b):
        """A fraction from a to b, evenly spread."""
        return a + (b - a) * Fraction(self.next(), 2**64)

    def scaled(self, low, high, signed=True):
        """A number whose exponent is evenly spread from low to high."""
        x = self.between(1, 2) * Fraction(2) ** (low + self.next() % (high - low + 1))
        return -x if signed and self.next() & 1 else x


def pattern(x, to):
    """The float nearest to the fraction x, as a pattern."""
    n = x.numerator << 1200
    return to.round(n // x.denominator, -1200)[0]


# ----- Every function at every kind of input -----


def exp(code, of, to):
    x = of.value(code)
    if isinstance(x, str):
        return {"nan": to.nan, "inf": to.inf, "-inf": 0}[x]
    if x == 0:
        return pattern(Fraction(1), to)
    # Far outside, without the huge number: 2^x > e^(x/2) for these.
    limit = 4 * to.bias
    if abs(x) > limit:
        return to.inf if x > 0 else 0
    return exact.nearest(exact.exp, x, to)[0]


def log(code, of, to):
    x = of.value(code)
    if x == 0:
        return to.inf | to.sign
    if x in ("nan", "-inf") or (x != "inf" and x < 0):
        return to.nan
    if x == "inf":
        return to.inf
    if x == 1:
        return 0
    return exact.nearest(exact.log, x, to)[0]


# ----- Points for the wide types -----


def around(code, n):
    """The n patterns on each side of one, and itself."""
    return range(code - n, code + n + 1)


def exp_points(t, r):
    ln2 = Fraction(exact.ln2(200)[0], 2**200)
    top, bottom = (t.bias + 1) * ln2, (t.lowest - 1) * ln2
    normal = (1 - t.bias) * ln2
    yield "any result", [pattern(r.between(bottom, top), t) for _ in range(200)]
    yield "any size", [pattern(r.scaled(-t.m - 4, 5 + t.bias // 1000), t) for _ in range(200)]
    yield "near overflow", [pattern(top, t) - i for i in range(1, 51)]
    yield "subnormal results", [pattern(r.between(bottom, normal), t) for _ in range(150)]
    yield "around the smallest normal result", list(around(pattern(normal, t), 25))
    yield "around the smallest result", list(around(pattern(bottom, t), 25))
    yield "subnormal arguments", [(r.next() % (1 << t.m)) | (t.sign * (r.next() & 1)) for _ in range(30)]
    # Where the reduction changes from one table entry to the next.
    steps = [(r.next() % 8000 - 4800) for _ in range(75)]
    yield "between table entries", [c for i in steps for c in around(pattern((2 * i + 1) * ln2 / 64, t), 1)]


def log_points(t, r):
    one = pattern(Fraction(1), t)
    yield "any argument", [1 + r.next() % t.largest for _ in range(300)]
    yield "near 1", [pattern(1 + r.scaled(-t.m, -2), t) for _ in range(250)]
    yield "next to 1", [c for c in around(one, 25) if c != one]
    yield "subnormal arguments", [1 + r.next() % ((1 << t.m) - 1) for _ in range(100)]
    yield "the smallest and largest", [*range(1, 11), *range(t.largest - 9, t.largest + 1)]
    yield "around powers of 2", [c for _ in range(30) for c in around((1 + r.next() % (t.top - 1)) << t.m, 1) if c != one]
    # Where the table changes from one entry to the next: 64 for each power of 2.
    step = 1 << (t.m - 7)
    yield "between table entries", [one - step * (2 * i + 1) + j for i in range(45) for j in (-1, 0)]


# Arguments of f32 whose exact results lie nearest to the middle between two floats. The
# run over all 2^32 inputs finds them (see the record).
HARD = {"exp": (), "log": ()}

FUNCTIONS = {
    "exp": (exp, exact.exp, exp_points),
    "log": (log, exact.log, log_points),
}


# ----- The files -----


def fnv1a(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = (h ^ b) * 0x100000001B3 % 2**64
    return h


def narrow(code, to):
    """An f32 rounded to a narrow type."""
    x = F32.value(code)
    if isinstance(x, str):
        return {"nan": to.nan, "inf": to.inf, "-inf": to.inf | to.sign}[x]
    if x == 0:
        return to.sign if code & F32.sign else 0
    return to.round(x.numerator, 1 - x.denominator.bit_length())[0]


HEADER = """\
# Reference results of `{name}`, written by make.py. Do not edit.
#
# Every number is a float's bits in hex.
# [f32], [f64]: a line is an argument, the float nearest to the exact result, and
#   exact result - that float, in 1/65536 of the distance between floats there.
# [f8e4m3], [f8e5m2]: the results of all 256 patterns, 16 on a line.
# [f16], [bf16]: line n has the hash of the results of the patterns 256 n to 256 n + 255:
#   FNV-1a, 64 bits, over each result's low byte and then its high byte.
# A narrow type's result is the f32 result, correctly rounded, rounded again to the type.
# Every NaN stands here as one pattern: 7f in f8e4m3, 7e in f8e5m2, 7e00 in f16, 7fc0 in bf16.
"""


def text(name):
    f, exactly, points = FUNCTIONS[name]
    out = [HEADER.format(name=name)]
    for t in (F32,):
        out.append(f"\n[{t.name}]\n")
        groups = [*points(t, Random(20261224)), ("nearest to a middle", HARD[name] if t is F32 else ())]
        for group, codes in groups:
            if codes:
                out.append(f"# {group}\n")
            for code in codes:
                x = t.value(code)
                if x == 0:
                    continue
                result, rest = exact.nearest(exactly, x, t)
                if rest is not None:
                    out.append(f"{code:0{t.width // 4}x} {result:0{t.width // 4}x} {rest}\n")
    for t in NARROW:
        out.append(f"\n[{t.name}]\n")
        # A result that is a NaN goes in as the type's one fixed NaN (`Type.nan`). Whoever
        # compares with it has to turn every NaN into that one first.
        results = [narrow(f(code, t, F32), t) for code in range(1 << t.width)]
        if t.width == 8:
            rows = (" ".join(f"{v:02x}" for v in results[i : i + 16]) for i in range(0, 256, 16))
        else:
            rows = (
                f"{fnv1a(b for v in results[i : i + 256] for b in (v & 255, v >> 8)):016x}"
                for i in range(0, 1 << 16, 256)
            )
        out.extend(row + "\n" for row in rows)
    return "".join(out)


def main(args):
    changed = 0
    for name in FUNCTIONS:
        path, new = f"{HERE}/{name}.txt", text(name).encode()
        if args == ["--check"]:
            with open(path, "rb") as file:
                same = file.read() == new
            print(f"{name}.txt: {'as written' if same else 'DIFFERENT'}")
            changed += not same
        else:
            with open(path, "wb") as file:
                file.write(new)
            print(f"{name}.txt: {len(new)} bytes")
    return 1 if changed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

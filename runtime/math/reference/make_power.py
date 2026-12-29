"""Writes the reference results of `x ** y`: `pow.txt`.

    python -I runtime/math/reference/make_power.py            write the file
    python -I runtime/math/reference/make_power.py --check    compare it instead

As `make.py`, which writes the files of the functions with one argument.
"""

import sys

sys.dont_write_bytecode = True
HERE = __file__.replace("\\", "/").rsplit("/", 1)[0]
sys.path.insert(0, HERE)

from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction

import exact
from exact import BF16, F16, F32, F64, F8E4M3, F8E5M2
from make import Random, fnv1a, narrow, pattern

HEADER = """\
# Reference results of `x ** y`, written by make_power.py. Do not edit.
#
# Every number is a float's bits in hex.
# [f32], [f64]: a line is x, y, the float nearest to the exact result, ties to even, and
#   exact result - that float, in 1/65536 of the distance between floats there.
# [f16], [bf16]: a line is x, y and the result.
# [f8e4m3], [f8e5m2]: line x has the hash of the results for all 256 y: FNV-1a, 64 bits, over the
#   256 bytes.
# A narrow type's result is the f32 result, correctly rounded, rounded again to the type.
# Every NaN stands here as one pattern: 7f in f8e4m3, 7e in f8e5m2, 7e00 in f16, 7fc0 in bf16.
"""

# Pairs of f64 with x near 1.0078, where pow64 is least precise. They come out of searches with random pairs.
LARGEST_ERRORS = [
    # errors of 0.595 to 0.641 of a step while the logarithm's series ended at r^9 / 9
    (0x3FF0200B14D27778, 0x40F5FF54566CD8E3),
    (0x3FF02039D7C526F9, 0x40F61C55AE8C89DF),
    (0x3FF0201158B74218, 0xC0F6173038759B44),
    (0x3FF0201CE850A7BA, 0xC0F60F32CA5EEF53),
    (0x3FF01FC8BC2C1BFA, 0x40F6544DB82F57A3),
    (0x3FF01FC19CE0C3E1, 0x40F64E112B4A289E),
    (0x3FF01FF93C18DC38, 0xC0F5FB32F77891A2),
    (0x3FF01FF911CA8714, 0xC0F5FB539A0245F1),
    (0x3FF01FABA1F23FA0, 0xC0F630D8BDE273B7),
    (0x3FF0201C54821B39, 0x40F5CBE227984C6F),
    # the largest errors since it ends at r^10 / 10: 0.574 to 0.590
    (0x3FF02013B06025A9, 0xC0F61003EEB6BA40),
    (0x3FF0202BBAFAD938, 0xC0F5D8D4BD49CB22),
    (0x3FF0202131562C78, 0x40F61C97251CD130),
    (0x3FF02056BB3F3D29, 0x40F5DC986E330E6C),
    (0x3FF01FA2EAECC143, 0x40F64D45933E8468),
    (0x3FF01FC8397DCD09, 0xC0F62DEE05880340),
]


def power(x, y, t):
    """x ** y for two patterns of f32 or f64, by C's Annex F, as `exact.nearest_power`."""
    a, b = t.value(x), t.value(y)
    one = t.round(1, 0)[0]
    if b == 0 or a == 1:
        return one, 0
    if "nan" in (a, b):
        return t.nan, 0
    whole = isinstance(b, str) or b.denominator == 1
    odd = whole and not isinstance(b, str) and b.numerator % 2 == 1
    size = x & (t.sign - 1)
    sign = x & t.sign if odd else 0
    if size in (0, t.inf):
        # 0 or infinity, by the signs of ln |x| and of y
        return sign | (t.inf if (size == 0) == bool(y & t.sign) else 0), 0
    if a < 0 and not whole:
        return t.nan, 0
    if isinstance(b, str):
        return one if size == one else t.inf if (size > one) == (b == "inf") else 0, 0
    result, rest = exact.nearest_power(abs(a), b, t)
    return sign | result, rest


def pairs(t, r):
    """Pairs of patterns, in groups. `low` and `high` are the logarithms of the smallest and the
    largest results, and `normal` that of the smallest normal one."""
    ln2 = Fraction(exact.ln2(200)[0], 1 << 200)
    low, normal, high = (n * ln2 for n in (1 - t.bias - t.m - 1, 1 - t.bias, t.bias + 1))
    tiny, large = 1 - t.bias, t.bias

    def with_result(x, a, b):
        """x, and a y for which the logarithm of the result is from a to b."""
        x = pattern(x, t)
        (lo, _), e = exact.log(t.value(x), t.m + 80)
        return x, pattern(r.between(a, b) / (lo * Fraction(2) ** e), t)

    def near_1(n):
        for _ in range(n):
            x = 1 + r.scaled(-t.m, -2)
            yield with_result(x, low, high)

    def exactly(n):
        """b^(2^k) 2^(a 2^k) to the power m / 2^k, for which the result has up to m + 2 bits."""
        while n:
            k, b, a = r.next() % 4, 2 * (r.next() % 3000) + 1, r.next() % 81 - 40
            m = (r.next() % 24 + 1) * (-1) ** (b == 1 and r.next() % 2)
            x, y = Fraction(b * Fraction(2) ** a) ** 2**k, Fraction(m, 2**k)
            if b ** (2**k) >= 2 ** (t.m + 1) or b**m >= 2 ** (t.m + 2):
                continue
            result = Fraction(b) ** m * Fraction(2) ** (a * m)
            if tiny <= a * 2**k and x < 2**large and a * m >= tiny - t.m - 1 and result < 2**large:
                n -= 1
                yield pattern(x, t), pattern(y, t)

    yield "any size", [with_result(r.scaled(tiny, large, False), low, high) for _ in range(250)]
    yield "x near 1", list(near_1(200))
    yield "x from 1/2 to 2", [with_result(r.between(Fraction(1, 2), Fraction(2)), low, high) for _ in range(150)]
    short = lambda: Fraction(r.next() % 6000 + 1, 2 ** (r.next() % 8))
    yield "short numbers", [
        (pattern(short(), t), pattern(Fraction(r.next() % 65 - 32 or 1, 2 ** (r.next() % 4)), t)) for _ in range(150)
    ]
    yield "results below the normal range", [with_result(r.scaled(tiny, large, False), low, normal) for _ in range(100)]
    edge = Fraction(1, 2**8)
    yield "next to the largest result", [with_result(r.scaled(-5, 5, False), high - edge, high + edge) for _ in range(50)]
    yield "next to half the smallest result", [with_result(r.scaled(-5, 5, False), low - edge, low + edge) for _ in range(50)]
    yield "x below 0 and y whole", [
        (pattern(-r.scaled(-2, 2, False), t), pattern(Fraction(r.next() % 201 - 100 or 1), t)) for _ in range(100)
    ]
    yield "exact results and ties", list(exactly(200))
    if t is F64:
        yield "where pow64 is least precise", LARGEST_ERRORS


def section(job):
    """Some lines of the file: the points of f32 or f64, or rows of a narrow type."""
    name, first, last = job
    t = next(t for t in (F32, F64, F16, BF16, F8E4M3, F8E5M2) if t.name == name)
    out, n = [], t.width // 4
    if t in (F32, F64):
        for group, codes in pairs(t, Random(20261224)):
            out.append(f"# {group}\n")
            for x, y in codes:
                if t.value(x) != 1 and y:
                    assert x & (t.sign - 1) not in (0, t.inf) and y & (t.sign - 1) < t.inf
                    result, rest = power(x, y, t)
                    if rest is not None:
                        out.append(f"{x:0{n}x} {y:0{n}x} {result:0{n}x} {rest}\n")
        return "".join(out)

    def wide(code):
        v = t.value(code)
        if isinstance(v, str):
            return {"nan": F32.nan, "inf": F32.inf, "-inf": F32.sign | F32.inf}[v]
        return F32.round(v.numerator, 1 - v.denominator.bit_length())[0] if v else code >> t.width - 1 << 31

    if t.width == 16:
        r = Random(first)
        for _ in range(last - first):
            x, y = r.next() % 2**16, r.next() % 2**16
            if r.next() & 3:  # closer to 1, where the results aren't just 0 and infinity
                x, y = (t.round(1, 0)[0] ^ r.next() % 2**12 for _ in range(2))
            out.append(f"{x:04x} {y:04x} {narrow(power(wide(x), wide(y), F32)[0], t):04x}\n")
        return "".join(out)
    codes = [wide(code) for code in range(256)]
    for x in codes[first:last]:
        out.append(f"{fnv1a(narrow(power(x, y, F32)[0], t) for y in codes):016x}\n")
    return "".join(out)


def main(args):
    jobs = [("f32", 0, 0), ("f64", 0, 0), ("f16", 0, 400), ("bf16", 400, 800)]
    jobs += [(t.name, i, i + 16) for t in (F8E4M3, F8E5M2) for i in range(0, 256, 16)]
    new, before = HEADER, None
    with ProcessPoolExecutor(6) as pool:
        for job, lines in zip(jobs, pool.map(section, jobs)):
            if job[0] != before:
                new, before = new + f"\n[{job[0]}]\n", job[0]
            new += lines
    path, new = f"{HERE}/pow.txt", new.encode()
    if args == ["--check"]:
        with open(path, "rb") as file:
            same = file.read() == new
        print(f"pow.txt: {'as written' if same else 'DIFFERENT'}")
        return 0 if same else 1
    with open(path, "wb") as file:
        file.write(new)
    print(f"pow.txt: {len(new)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

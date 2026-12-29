"""Checks `exact.py` against facts it doesn't use. Prints what it checked.

    python -I runtime/math/reference/check.py
"""

import sys

sys.dont_write_bytecode = True
sys.path.insert(0, __file__.replace("\\", "/").rsplit("/", 1)[0])

from decimal import Decimal, localcontext
from fractions import Fraction

import exact
from make import Random, nearest_multiple

F64 = exact.F64
# 100 decimals of pi and ln 2, from OEIS A000796 and A002162.
PI = 31415926535897932384626433832795028841971693993751058209749445923078164062862089986280348253421170679
LN2 = 6931471805599453094172321214581765680755001343602552541206800094933936219696947156058633269964186875


def holds(what, ok):
    print("ok     " if ok else "FAILED ", what)
    return ok


def number(r, low, high):
    """A random f64 whose exponent is from low to high, of either sign."""
    m = Fraction((1 << 52) + (r.next() >> 12), 1 << 52)
    return (-m if r.next() & 1 else m) * Fraction(2) ** (low + r.next() % (high - low + 1))


def decimal_of(x):
    return Decimal(x.numerator) / Decimal(x.denominator)


def constants():
    lo, hi = exact.pi(400)
    p = lo * 10**100 <= (PI + 1) << 400 and PI << 400 <= hi * 10**100
    lo2, hi2 = exact.ln2(400)
    q = lo2 * 10**100 <= (LN2 + 1) << 400 and LN2 << 400 <= hi2 * 10**100
    return holds(f"pi and ln 2: 100 digits; intervals {hi - lo} and {hi2 - lo2} units wide at 400 bits", p and q)


def against_decimal(n):
    """exp and log against Python's `decimal` (libmpdec), another implementation. Its
    results are correctly rounded to the 80 digits asked for, so they are within 10^-79."""
    r, bad, widest = Random(1), 0, 0
    with localcontext() as c:
        c.prec, c.Emax, c.Emin = 80, 10**6, -(10**6)
        for i in range(n):
            x = number(r, -40, 8)
            (lo, hi), e = exact.exp(x, 200)
            d = Fraction(decimal_of(x).exp()) / Fraction(2) ** e
            bad += not lo - d * Fraction(1, 10**79) <= d <= hi + d * Fraction(1, 10**79)
            widest = max(widest, hi - lo)
            x = abs(number(r, -1022, 1022) if i % 2 else 1 + number(r, -50, -2))
            (lo, hi), e = exact.log(x, 200)
            d = Fraction(decimal_of(x).ln()) * 2**200
            bad += not lo - abs(d) * Fraction(1, 10**79) <= d <= hi + abs(d) * Fraction(1, 10**79)
            widest = max(widest, hi - lo)
    return holds(f"exp and log contain decimal's value at {2 * n} points; widest interval {widest} units at 200 bits", bad == 0)


def overlap(a, b):
    return a[0] <= b[1] and b[0] <= a[1]


def identities(n):
    """Facts that tie a value to values at other arguments, so to another reduction.
    Both sides are intervals, and they must overlap."""
    r, bad, P = Random(2), 0, 256
    one = (1 << P, 1 << P)
    m = lambda a, b: exact.mul(a, b, P)
    for i in range(n):
        x = number(r, -60, 1023 if i % 2 else 5)
        s, c = exact._sincos(x, P)
        bad += not overlap(exact.add(m(s, s), m(c, c)), one)
        # sin 3x = 3 sin x - 4 sin^3 x
        s3 = exact._sincos(3 * x, P)[0]
        bad += not overlap(s3, exact.add(exact.times(s, 3), exact.times(m(m(s, s), s), -4)))
        # tanh 2x (1 + tanh^2 x) = 2 tanh x
        x = number(r, -60, 4)
        t, t2 = exact.tanh(x, P)[0], exact.tanh(2 * x, P)[0]
        bad += not overlap(m(t2, exact.add(one, m(t, t))), exact.times(t, 2))
    known = exact._sincos(Fraction(10) ** 22, P)[0]
    digits = Fraction(-8522008497671888017727058937, 10**28)
    near = abs(Fraction(known[0], 1 << P) - digits) < Fraction(1, 10**28)
    ok = holds(f"sin, cos and tanh keep their identities at {n} arguments up to 2^1024", bad == 0)
    return holds("sin(10^22) = -0.8522008497671888017727058937...", near) and ok


def nested(n):
    """An interval at a low precision must still contain the value that a high one gives.
    This is what a bound that is too small would break."""
    r, bad = Random(4), 0

    def apart(a, ea, b, eb):
        a, b = [Fraction(v) * Fraction(2) ** ea for v in a], [Fraction(v) * Fraction(2) ** eb for v in b]
        return a[0] > b[1] or b[0] > a[1]

    for P in range(8, 200):
        for f in (exact.pi, exact.ln2, *(lambda P, n=n: exact.atan_inverse(n, P) for n in range(2, 12))):
            bad += apart(f(P), -P, f(P + 200), -P - 200)
        for q in range(3, 12):
            bad += apart(exact.two_atanh(1, q, P), -P, exact.two_atanh(1, q, P + 200), -P - 200)
    for i in range(n):
        for f in (exact.exp, exact.log, exact.sin, exact.cos, exact.tanh):
            x, P = number(r, -30, 8), 8 + r.next() % 100
            x = abs(x) if f is exact.log else x
            (a, ea), (b, eb) = f(x, P), f(x, P + 200)
            bad += apart(a, ea, b, eb)
    return holds(f"intervals at 8 to 200 bits agree with 200 bits more, for the constants and at {5 * n} points", bad == 0)


def rounding(n):
    """`Type.round` against its definition: no float is nearer, and a tie is even."""
    r, bad = Random(3), 0
    for t in (exact.F16, exact.BF16, exact.F8E4M3, exact.F8E5M2, exact.F32, exact.F64):
        for i in range(n):
            code = r.next() % (t.largest + 1)
            up = min(code + 1, t.largest)
            v, w = t.value(code), t.value(up)
            x = v + (w - v) * Fraction((0, 1, 2, 3, 4)[i % 5], 4) if i % 2 else v + (w - v) * Fraction(r.next(), 1 << 64)
            shift = x.denominator.bit_length() - 1
            got, tie = t.round(x.numerator, -shift)
            best = min(abs(x - v), abs(x - w))
            bad += abs(x - t.value(got)) != best or got not in (code, up)
            bad += tie != (v != w and x - v == w - x) or (tie and got & 1)
            bad += x != 0 and t.round(-x.numerator, -shift)[0] != got | t.sign
        bad += t.value(t.nan) != "nan" or t.value(t.inf) != ("inf" if t.ieee else t.value(t.largest))
        bad += t.round(1 << 2000, 0)[0] != t.inf
    return holds(f"rounding to each of the six types picks the nearest value, ties to even, at {6 * n} points", bad == 0)


def distances(n):
    """The second result of `nearest`, computed again from bounds with 2,400 bits, which is
    enough for an f64 of any size and a result next to 0."""
    r, bad = Random(4), 0
    points = []
    for i in range(n):
        f = (exact.exp, exact.log, exact.sin, exact.cos, exact.tanh)[i % 5]
        t = (exact.F32, F64)[i // 5 % 2]
        near_zero = number(r, -40, -10)
        x = {
            exact.exp: number(r, -30, 5),
            exact.log: 1 + near_zero if i % 3 else abs(number(r, -100, 100)),
            exact.sin: t.value(nearest_multiple(i % 100, HALF_PI, t)) if i % 3 else number(r, -30, 100),
            exact.cos: t.value(nearest_multiple(i % 100, HALF_PI, t)) if i % 3 else number(r, -30, 100),
            exact.tanh: number(r, -30, 4),
        }[f]
        points.append((f, x, t))
    # Results that once had a distance off by one: the bounds left two whole numbers open.
    points += [(exact.log, exact.F32.value(code), exact.F32) for code in (0x3F80000C, 0x3F7FFFFF)]
    points.append((exact.sin, exact.F32.value(0xB613E8F3), exact.F32))
    for f, x, t in points:
        y, rest = exact.nearest(f, x, t)
        (lo, _), e = f(x, 2400)
        value = Fraction(lo) * Fraction(2) ** e
        step = Fraction(2) ** t.spacing(lo, e)
        bad += round((value - t.value(y)) / step * 65536) != rest or abs(rest) > 32768
    return holds(f"the distance to the exact result is the nearest whole number of 1/65536 steps at {len(points)} points", bad == 0)


def powers(n):
    """`nearest_power` against whole powers as exact fractions, roots of such powers, and decimal."""
    r, bad, ties, exactly = Random(5), 0, 0, 0
    for i in range(n):
        t = (exact.F32, F64)[i % 2]
        x = Fraction(r.next() % 2**13 + 1, 2 ** (r.next() % 14))
        m = r.next() % 12 + 1
        value = x**m
        # The exact value, cut to 200 bits and with the last one set if that lost something, rounds alike.
        shift = 200 - value.numerator.bit_length() + value.denominator.bit_length()
        cut = value * Fraction(2) ** shift
        low = cut.__floor__() | (cut.denominator != 1)
        want, tie = t.round(low, -shift)
        for k in (0, 1, 2):
            got, rest = exact.nearest_power(x ** 2**k, Fraction(m, 2**k), t)
            bad += got != want or tie != (rest in (32768, -32768))
            exactly += rest == 0
        ties += tie
        # Another pair, not exact in general, against decimal's power with 90 digits.
        y = number(r, -8, 6)
        with localcontext() as c:
            c.prec = 90
            d = (Decimal(x.numerator) / x.denominator) ** (Decimal(y.numerator) / y.denominator)
        if x != 1:
            (lo, hi), e = exact.power(x, y, 150)
            # decimal is off by some 10^-86 of itself, y ln x being below 1000.
            margin = Fraction(d) / 10**80
            bad += not lo * Fraction(2) ** e - margin <= Fraction(d) <= hi * Fraction(2) ** e + margin
    # A square with 70 bits lies halfway between two distances, which bounds alone never decide.
    for i in range(20):
        x = Fraction(2**34 + 2**33 + (r.next() % 2**32 | 1))
        y, rest = exact.nearest_power(x, Fraction(2), F64)
        off = (x * x - F64.value(y)) / Fraction(2) ** F64.spacing((x * x).numerator, 0) * 65536
        bad += off.denominator != 2 or abs(off - rest) != Fraction(1, 2)
    return holds(f"powers agree with whole powers, their roots and decimal at {4 * n + 20} pairs, {ties} ties", bad == 0 and ties and exactly)


HALF_PI = Fraction(exact.pi(2000)[0], 2**2001)


if __name__ == "__main__":
    ok = [constants(), against_decimal(2000), identities(1000), nested(1000), rounding(3000), distances(1000), powers(1000)]
    sys.exit(0 if all(ok) else 1)

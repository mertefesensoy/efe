"""Writes `tables.efe`: the constants and tables of the math functions.

    python -I runtime/math/make_tables.py            write the file
    python -I runtime/math/make_tables.py --check    compare it instead

Every value comes from an interval of `reference/exact.py`, narrow enough that both ends
give the same bits.
"""

import sys

sys.dont_write_bytecode = True
HERE = __file__.replace("\\", "/").rsplit("/", 1)[0]
sys.path.insert(0, f"{HERE}/reference")

from fractions import Fraction

import exact
from exact import F64

P = 300


def fractions(interval, e=-P):
    return [Fraction(v) * Fraction(2) ** e for v in interval]


def bits(ends):
    """The f64 nearest to the value between the two ends."""
    a, b = (F64.round((x * Fraction(2) ** 1200).__floor__(), -1200)[0] for x in ends)
    assert a == b
    return a


def split(ends, k):
    """The value rounded to a multiple of 2^-k, and the f64 nearest to the rest."""
    a, b = (round(x * 2**k) for x in ends)
    assert a == b
    high = Fraction(a, 2**k)
    return bits([high, high]), bits([x - high for x in ends])


LN2 = fractions(exact.ln2(P))


def line(doc, name, value):
    return f"{doc}\npub let {name}: f64 = f64_from_bits(0x{value:016X});\n"


def table(doc, name, values):
    rows = [", ".join(f"0x{v:016X}" for v in values[i : i + 4]) for i in range(0, len(values), 4)]
    body = "".join(f"    {row},\n" for row in rows)
    return f"{doc}\npub let {name}: tensor[u64; {len(values)}] = [\n{body}];\n"


def exp_tables():
    n = 32
    step = [x / n for x in LN2]
    high, low = split(step, 44)
    # |k| <= 4803 has 13 bits, so the first part may have 40.
    assert F64.value(high).numerator.bit_length() <= 40
    power, rest = [], []
    for i in range(n):
        # 2^(i/32): the exact root lies between two integers.
        r = root(2**i, n)
        near = bits(r)
        power.append(near)
        v = F64.value(near)
        rest.append(bits([(x - v) / v for x in r]) if i else 0)
    yield "\n// ----- exp -----\n\n"
    yield line("/// 32 / ln 2.", "EXP_SCALE", bits([n / LN2[1], n / LN2[0]]))
    yield line("/// ln 2 / 32 in two parts. The first has at most 40 bits, so a whole number up to 2^13\n/// times it is exact.", "EXP_STEP_HI", high)
    yield line("/// The second part: the rest, to the nearest `f64`.", "EXP_STEP_LO", low)
    # exp64 has |k| <= 34441, 16 bits, so there the first part may have 37.
    high, low = split(step, 41)
    assert F64.value(high).numerator.bit_length() <= 37
    yield line("/// The same for `f64`: the first part has at most 37 bits, for whole numbers up to 2^16.", "EXP64_STEP_HI", high)
    yield line("/// The second part.", "EXP64_STEP_LO", low)
    yield table("/// `f64` bits of 2^(i/32).", "EXP_POWER", power)
    yield table("/// `f64` bits of what `EXP_POWER` lacks, as a fraction of it.", "EXP_REST", rest)


def root(x, n):
    """The n-th root of an integer x >= 1, between two fractions 2^-P apart."""
    target, r = x << (n * P), 1 << (P + x.bit_length())
    while True:  # Newton's method from above ends at the floor of the root
        s = ((n - 1) * r + target // r ** (n - 1)) // n
        if s >= r:
            return fractions((r, r + 1))
        r = s


def log_tables():
    n, start = 64, 0x3FE6200000000000
    inverse, high, low = [], [], []
    for i in range(n):
        # Entry i serves the numbers whose bits are from start + i 2^46 up to the next start.
        a, b = (F64.value(start + (j << 46)) for j in (i, i + 1))
        c = Fraction(1) if a < 1 < b else Fraction(round(Fraction(2**12) * 2 / (a + b)), 2**12)
        h, l = split([-x for x in fractions(exact.log(c, P)[0])], 42) if c != 1 else (0, 0)
        inverse.append(bits([c, c]))
        high.append(h)
        low.append(l)
        # What log32 and log64 rely on: r = z c - 1 is small, and k ln 2 - ln c is 0 or not below it.
        r = max(abs(a * c - 1), abs(b * c - 1))
        assert r <= Fraction(1, 128)
        for k in range(-1075, 1025):
            assert abs(k * LN2_HIGH + F64.value(h)) >= r or (k == 0 and c == 1)
    yield "\n// ----- log -----\n\n"
    yield line("/// ln 2 in two parts. The first is a multiple of 2^-42, as `LOG_HI` is, so sums of `LOG_HI`\n/// and a whole number up to 2^10 times it are exact.", "LN2_HI", bits([LN2_HIGH] * 2))
    yield line("/// The second part: the rest, to the nearest `f64`.", "LN2_LO", split(LN2, 42)[1])
    yield table("/// `f64` bits of c, near 1/z for the z that use entry i, with 13 bits. Around 1 it is 1.", "LOG_INVERSE", inverse)
    yield table("/// `f64` bits of -ln c in two parts.", "LOG_HI", high)
    yield table("/// The second part.", "LOG_LO", low)


def turn_tables():
    # The bits of 1 / (2 pi) after the point, below 64 zeros.
    words = [0]
    ends = [Fraction(2) ** 1500 / v / 2 for v in reversed(exact.pi(1500))]
    for i in range(1, 20):
        a, b = ((x * 2 ** (64 * i)).__floor__() % 2**64 for x in ends)
        assert a == b
        words.append(a)
    # An angle in units of 2^-64 of a turn, times this, is in radians.
    tau = [Fraction(v, 2**400) * 2 / 2**64 for v in exact.pi(400)]
    high, low = split(tau, 64 + 23)
    assert F64.value(high).numerator.bit_length() <= 26
    sines = [split(sine(i, 32), 26) for i in range(64)]
    for i in range(64):
        # What sincos.efe relies on: a sine is 0 or not below any cos a r.
        assert i % 32 == 0 or abs(F64.value(sines[i][0])) > Fraction(1, 16)
    yield "\n// ----- sin and cos -----\n\n"
    yield table("/// The bits of 1 / (2 pi) after the point, 64 in each entry, with 64 zeros before them.", "TURN", words[:5])
    yield table("/// The same for `f64`, with 19 entries after the zeros.", "TURN64", words)
    yield line("/// 2 pi / 2^64, and the same in two parts, of which the first has at most 26 bits.", "TAU", bits(tau))
    yield line("/// The first part.", "TAU_HI", high)
    yield line("/// The second part.", "TAU_LO", low)
    yield line("/// 2^-32.", "UNIT32", bits([Fraction(1, 2**32)] * 2))
    yield line("/// 2^-64.", "UNIT64", bits([Fraction(1, 2**64)] * 2))
    yield table("/// `f64` bits of the sine of i/64 of a turn, to a multiple of 2^-26.", "SIN_HI", [h for h, _ in sines])
    yield table("/// `f64` bits of what `SIN_HI` lacks.", "SIN_LO", [l for _, l in sines])


def tanh_tables():
    # tanh s = s - s^3/3 + 2 s^5/15 - ..., from t' = 1 - t^2: (n + 1) t[n + 1] = -sum t[i] t[n - i].
    t = [Fraction(0), Fraction(1)]
    for n in range(1, 23):
        t.append(-sum(t[i] * t[n - i] for i in range(n + 1)) / (n + 1))
    assert t[3] == Fraction(-1, 3) and t[5] == Fraction(2, 15)
    yield "\n// ----- tanh -----\n\n"
    yield "/// The sizes of the coefficients of s^5, s^7 and so on. The signs alternate, + for s^5.\n"
    for n in range(5, 24, 2):
        yield f"pub let TANH{n}: f64 = f64_from_bits(0x{bits([abs(t[n])] * 2):016X});\n"


def sine(i, n):
    """sin(i pi / n), as two ends."""
    if i % n == 0:
        return [Fraction(0)] * 2
    if 2 * i % n == 0:
        return [Fraction(1 if i < n else -1)] * 2
    # The angle is off by less than a unit of 2^-P, and so is its sine.
    x = Fraction(exact.pi(P + 20)[0] * i, n * 2 ** (P + 20))
    (a, b), e = exact.sin(x, P)
    return fractions((a - 1, b + 1), e)


LN2_HIGH = Fraction(round(LN2[0] * 2**42), 2**42)


def coefficients():
    yield "\n// ----- Coefficients: 1/3! to 1/9!, and 1/3, 1/5, 1/6, 1/7 and 1/9 -----\n\n"
    f = 2
    for i in range(3, 10):
        f *= i
        yield f"pub let FACT{i}: f64 = f64_from_bits(0x{bits([Fraction(1, f)] * 2):016X});\n"
    for i in (3, 5, 6, 7, 9):
        yield f"pub let PART{i}: f64 = f64_from_bits(0x{bits([Fraction(1, i)] * 2):016X});\n"


HEADER = """\
// The constants and tables of the math functions, as the exact bits of `f64`s. Written by
// make_tables.py from intervals that hold the exact values. Do not edit.
"""


def main(args):
    new = "".join([HEADER, *coefficients(), *exp_tables(), *log_tables(), *turn_tables(), *tanh_tables()]).encode()
    path = f"{HERE}/tables.efe"
    if args == ["--check"]:
        with open(path, "rb") as file:
            same = file.read() == new
        print("tables.efe:", "as written" if same else "DIFFERENT")
        return 0 if same else 1
    with open(path, "wb") as file:
        file.write(new)
    print(f"tables.efe: {len(new)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

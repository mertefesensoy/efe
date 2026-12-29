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

from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction

import exact
from exact import BF16, F16, F32, F64, F8E4M3, F8E5M2

NARROW = (F16, BF16, F8E4M3, F8E5M2)
TYPES = (F32, F64, *NARROW)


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


def sin(code, of, to):
    x = of.value(code)
    if isinstance(x, str):
        return to.nan
    if x == 0:
        return to.sign if code & of.sign else 0
    return exact.nearest(exact.sin, x, to)[0]


def cos(code, of, to):
    x = of.value(code)
    if isinstance(x, str):
        return to.nan
    if x == 0:
        return pattern(Fraction(1), to)
    return exact.nearest(exact.cos, x, to)[0]


def tanh(code, of, to):
    x = of.value(code)
    one = pattern(Fraction(1), to)
    if isinstance(x, str):
        return {"nan": to.nan, "inf": one, "-inf": one | to.sign}[x]
    if x == 0:
        return to.sign if code & of.sign else 0
    return exact.nearest(exact.tanh, x, to)[0]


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


def angle_points(t, r):
    pi = Fraction(exact.pi(2000)[0], 2**2000)
    yield "any argument", [r.next() % (t.largest + 1) | (t.sign * (r.next() & 1)) for _ in range(300)]
    yield "up to a few turns", [pattern(r.between(-20, 20), t) for _ in range(200)]
    yield "small", [pattern(r.scaled(-t.m, -4), t) for _ in range(100)]
    yield "subnormal arguments", [1 + r.next() % ((1 << t.m) - 1) for _ in range(30)]
    yield "the smallest and largest", [*range(1, 6), *range(t.largest - 19, t.largest + 1)]
    # For each power of 2, the argument that is nearest to a multiple of pi/2, or nearly.
    worst = [nearest_multiple(e, pi / 2, t) for e in range(-t.m, t.bias - t.m + 1)]
    if len(worst) > 200:
        # f64 has 1024 powers: the 100 worst of all, and every 10th of the others.
        def left(code):
            turns = t.value(code) / (pi / 2)
            return abs(turns - round(turns))

        worst.sort(key=left)
        worst = worst[:100] + worst[100::10]
    yield "nearest to a zero or a peak", worst
    if t is F64:
        yield "a carry decides", list(carries(r, pi, 40))
    # Where the reduction changes from one point of the turn to the next.
    steps = [r.next() % 2000 for _ in range(60)]
    yield "between table entries", [c for i in steps for c in around(pattern((2 * i + 1) * pi / 64, t), 1)]


def carries(r, pi, n):
    """f64 arguments next to a multiple of pi/2 for which sincos64.efe has to carry from the
    second word of its product to the first. Only 1 in some thousands does."""
    turn = int(Fraction(2) ** 1500 / pi / 2)  # 1 / (2 pi) in units of 2^-1500
    while n:
        k = 1 + r.next() % 2**30
        code = pattern(k * pi / 2, F64)
        m, e = code & (1 << 52) - 1 | 1 << 52, (code >> 52) - 1075
        # The code's w0, w1 and w2: 192 bits of 1 / (2 pi) after those that give whole turns.
        w0, w1, w2 = (turn >> 1500 - e - 64 * i & 2**64 - 1 for i in (1, 2, 3))
        if m * w1 % 2**64 + (m * w2 >> 64) >= 2**64:
            # What the code computes is the fraction of x / (2 pi), to a few units of 2^-128.
            words = (m * w0 << 64) + m * w1 + (m * w2 >> 64)
            off = (words - (m * turn >> 1500 - e - 128)) % 2**128
            assert min(off, 2**128 - off) <= 2
            n -= 1
            yield code


def nearest_multiple(e, step, t):
    """The float m 2^e, with all bits of m in use, nearest to a multiple of `step` among the
    multiples of the denominators of continued fractions of 2^e / step."""
    x = Fraction(2) ** e / step
    limit, best = 2 << t.m, None
    (q0, q1), rest = (0, 1), x - x.__floor__()
    while rest != 0:
        for m in range(-(-limit // 2 // q1) * q1, min(limit, limit // 2 + 2 * q1), q1):
            off = abs(m * x - round(m * x))
            if best is None or off < best[0]:
                best = off, m
        rest = 1 / rest
        q0, q1 = q1, rest.__floor__() * q1 + q0
        rest -= rest.__floor__()
        if q1 >= limit:
            break
    return pattern(best[1] * Fraction(2) ** e, t)


def tanh_points(t, r):
    ln2 = Fraction(exact.ln2(200)[0], 2**200)
    end = (t.m + 2) * ln2 / 2  # 1 - tanh x is about 2 e^(-2 x)
    yield "any result but 1", [pattern(r.between(-end, end), t) for _ in range(300)]
    yield "any size", [pattern(r.scaled(-t.m, 1), t) for _ in range(300)]
    yield "around the first 1", list(around(pattern(end, t), 25))
    yield "around 1/16", list(around(pattern(Fraction(1, 16), t), 25))
    yield "large arguments", [t.largest, *(pattern(r.scaled(4, t.bias), t) for _ in range(20))]
    yield "subnormal arguments", [1 + r.next() % ((1 << t.m) - 1) for _ in range(30)]
    steps = [r.next() % 800 for _ in range(60)]
    yield "between table entries", [c for i in steps for c in around(pattern((2 * i + 1) * ln2 / 128, t), 1)]


# Arguments of f32 whose exact results lie nearest to the middle between two floats. The
# run over all 2^32 inputs finds them (see the record).
HARD = {
    "exp": (
        0x337FFFFF, 0x33800000, 0x343FFFFF, 0x34DFFFFD, 0x356FFFF9, 0x35F7FFF1, 0x367BFFE1, 0x36FDFFC1,
        0x377EFF81, 0x383A3EF1, 0x38AD9E29, 0x38E69CC1, 0x39C6BE5B, 0x39E5BB1D, 0x3A7BCD08, 0x3C971AAA,
        0x3CAFFE2E, 0x3D1A274E, 0x3FE67199, 0x4001B249, 0x40315B33, 0x4034D02B, 0x41CBF87B, 0x4288942B,
        0xB3000000, 0xBAE0E25C, 0xBBB70EE8, 0xBBF0EDF1, 0xBC2A461A, 0xBCB8F40F, 0xC0781533, 0xC13D6631,
        0xC16912CD, 0xC2B2E798,
    ),
    "log": (
        0x022AE487, 0x03D2F29F, 0x064CB44B, 0x07180B41, 0x07B2C054, 0x07C060FA, 0x0825E048, 0x0B265D7B,
        0x0DC8BBA4, 0x0F61FF63, 0x10E848D7, 0x111C87F8, 0x11B257E3, 0x13FCD84A, 0x145CB6D4, 0x14907055,
        0x152ED9F5, 0x155D60FC, 0x158772EB, 0x16C5EE7A, 0x18B06F2A, 0x195A8A50, 0x197FB389, 0x19DFD217,
        0x1A21DB87, 0x1A3DE5E8, 0x1A8446CB, 0x1AAC80DC, 0x1AB7C313, 0x1ADFD25D, 0x1AEB68CC, 0x1B81AB52,
        0x1DC9E7C1, 0x1E6BC9FA, 0x1F116AB8, 0x1F8D227E, 0x22925AD4, 0x22F6D580, 0x2423C085, 0x246FF143,
        0x24A8FB14, 0x25BE734F, 0x25F12E61, 0x2702172E, 0x2758EEC4, 0x27A51454, 0x28E3FA26, 0x29BD4F07,
        0x29E6126B, 0x29FD22F8, 0x2C4C24B7, 0x2D6F4A4E, 0x2E492984, 0x2E7A6221, 0x3031622E, 0x3418949B,
        0x3461A322, 0x36E5459E, 0x38DCBE38, 0x39C31348, 0x39C7B1F9, 0x39DBDDA7, 0x3BF86EF0, 0x3C413D3A,
        0x3E2B3421, 0x3FC55379, 0x3FD364D7, 0x3FDC4750, 0x40504CB2, 0x4056EE45, 0x41178FEB, 0x41E3B2AF,
        0x432C2B82, 0x434F23A8, 0x44BC4360, 0x46067543, 0x464D5B2B, 0x4665A9A6, 0x46CA6C75, 0x4B77325A,
        0x4BF70DB3, 0x4C08FF78, 0x4C5D65A5, 0x4C6B191E, 0x4C723804, 0x4D604EBE, 0x4E85F412, 0x4FE4AB24,
        0x50DFEF2E, 0x526A304F, 0x54AF989D, 0x56210E9A, 0x5982AF5D, 0x5A8F8E03, 0x5A9007C2, 0x5B042BA3,
        0x5B777193, 0x5B800531, 0x5B98E163, 0x5BE9C85F, 0x5BF9890B, 0x5CAFFB5E, 0x5D800341, 0x5D8B2D5B,
        0x5DA07E05, 0x5EE8984E, 0x5EFBCAAE, 0x5F64C24A, 0x5F945685, 0x62B467BA, 0x62DC7608, 0x62F13366,
        0x63B134D9, 0x64BC5793, 0x64E27FA3, 0x65D890D3, 0x66A8C860, 0x66ABBD63, 0x6914CB96, 0x6A2510D0,
        0x6BE8CF96, 0x6D1F23EB, 0x6D6C9D3A, 0x6E7054F2, 0x6F31A8EC, 0x736CC271, 0x7405DEE8, 0x74896A73,
        0x76A32B61, 0x77996704, 0x79E7EC37, 0x7A708B30, 0x7A854203, 0x7D98B8F4,
    ),
    "sin": (
        0x3A1285FF, 0x3A852018, 0x3D0650EA, 0x3DCF5597, 0x3EF32001, 0x3EF3830F, 0x3FA0FA4E, 0x401F2100,
        0x42D44528, 0x4371ADE3, 0x45A8ABB3, 0x4605B1C7, 0x46199998, 0x47AE93A5, 0x4967CB9B, 0x497D25C7,
        0x4A987933, 0x4AA5A796, 0x4CF3E70E, 0x4DF947F3, 0x4ECD11C7, 0x4F45DCAB, 0x4FB56937, 0x509B1E93,
        0x521945ED, 0x545BB734, 0x55CAFB2A, 0x55DA572E, 0x58DFB085, 0x59C871DA, 0x59D8E261, 0x5A935F4C,
        0x5AF484BE, 0x5B258DA4, 0x5B5008A3, 0x5B895DB8, 0x5C8248A5, 0x5CDAA4F7, 0x5D937CE2, 0x5DADD689,
        0x5DE78921, 0x5F208D82, 0x616D8730, 0x61DFC847, 0x62E31FD9, 0x6446CEC0, 0x64E5A461, 0x6504CEF1,
        0x653CEE8F, 0x656A98A6, 0x6652A0DC, 0x67051B8D, 0x67A9242B, 0x6A3F60FF, 0x6D734599, 0x6DCEA82E,
        0x6E1CDF42, 0x6E649053, 0x6E671317, 0x726FD58E, 0x729085EF, 0x73243F06, 0x73263D14, 0x7400C9EC,
        0x740E98CE, 0x742C68CE, 0x761A2787, 0x7970A79D, 0x79D1F6D3, 0x7A175DF8, 0x7A5AACDB, 0x7A817B08,
        0x7A93D493, 0x7BCEBCDD, 0x7C2E964A, 0x7C5D6B82, 0x7D6B2398, 0x7F2A2CA7, 0x7F58CAD9,
    ),
    "cos": (
        0x39800000, 0x3A0F1BBD, 0x3A544395, 0x3B434E12, 0x3C107FE6, 0x3DAC4FC0, 0x3E5FA70E, 0x3F8626A5,
        0x3FAA2672, 0x3FDB3C0E, 0x4010A4BF, 0x40259F7C, 0x42378DB8, 0x424790CE, 0x4475404C, 0x46F85A22,
        0x474D265C, 0x47A0E238, 0x47D7C67E, 0x4847462B, 0x4986AFEE, 0x4A01DCA4, 0x4B511330, 0x4C46D929,
        0x4DD46702, 0x4E5B65FF, 0x4EA2216B, 0x4EB4D529, 0x504BE581, 0x50E46DC7, 0x51ABF5AA, 0x52D9D3FE,
        0x52F88494, 0x543F6E04, 0x55E5235D, 0x5922AA80, 0x59443C0A, 0x5956C49C, 0x5A1A3626, 0x5A8C921B,
        0x5BAE7209, 0x5D173A7D, 0x5DA7AB87, 0x5F18B878, 0x6094669A, 0x6115CB11, 0x61703976, 0x647A941F,
        0x64933B14, 0x650247D7, 0x6978E912, 0x699F1BF1, 0x69B7B0B9, 0x6AA2E13A, 0x6BDB1CFC, 0x6E1AD2BE,
        0x6E1B06C0, 0x71510EDB, 0x71874A79, 0x72A4A047, 0x72CFC61D, 0x7403C71C, 0x744FD5D8, 0x75DA4C95,
        0x768BD236, 0x76D7173F, 0x77E9FA6B, 0x77F7B624, 0x77FB4FBF, 0x7908CD73, 0x797CEF4F, 0x7A38AB34,
        0x7A4B1A27, 0x7C06DC1B, 0x7C352F65, 0x7C64841E, 0x7C69AE1E, 0x7C75F2A4, 0x7D378AEF, 0x7DB91687,
        0x7E82FEA4,
    ),
    "tanh": (
        0x3AC37DE2, 0x3CD41B91, 0x3EEE0566, 0x40ACB4D0,
    ),
}

# Arguments of f64 with the largest errors that the sweeps of the test have found.
LARGEST_ERRORS = {
    "exp": (
        0x3FE4769DAF45DC0A, 0x4033601ED117D8E4, 0x40747222C85DA595,
        0xBFF6B3B2E7DF3E75, 0xBF89263ABB3628F8, 0xBF8667BC2F3AA847,
    ),
    "log": (
        0x3FEFD3EBD1951591, 0x4151BC990A8EEAB9, 0x274E0909D8212F19,
        0x3FEFE083E5C094DF, 0x3FEFE45986995229, 0x3FEFE04F1E3B7AF3,
        0x3FF020173D11EF5D, 0x3FF02006E1C41DE8, 0x3FF0201E0B785525,
    ),
    "sin": (
        0x3FAB6EE28311B5C0, 0x3FAAC53E3DE485DE, 0x3FAB7A2AF0357D96,
        0x71992E62EA26A6F0, 0x7F876B14919C6640, 0x75CDE21DBB6D7D30,
    ),
    "cos": (
        0x40315515482F3262, 0x3FAA615C30FEA610, 0x3FC30CC8AA747215,
        0x454460CEB97B14C0, 0x758631E6A4EBAC70, 0x43EABDC9005628F0,
    ),
    "tanh": (
        0x3FD0526EE0E98589, 0x3FD05013FFFECC16, 0x3FD043E6A7AD0516,
        0x3FD047B0EE5A7394, 0x3FD0479E118DA9EC, 0x3FD048ED17F3D87C,
    ),
}
HARD_GROUPS = {
    "f32": lambda name: ("nearest to a middle", HARD[name]),
    "f64": lambda name: ("the largest errors found", LARGEST_ERRORS[name]),
}

FUNCTIONS = {
    "exp": (exp, exact.exp, exp_points),
    "log": (log, exact.log, log_points),
    "sin": (sin, exact.sin, angle_points),
    "cos": (cos, exact.cos, angle_points),
    "tanh": (tanh, exact.tanh, tanh_points),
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


def section(job):
    """The section of one type in the file of one function."""
    name, t = job[0], next(t for t in TYPES if t.name == job[1])
    f, exactly, points = FUNCTIONS[name]
    out = [f"\n[{t.name}]\n"]
    if t in NARROW:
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
    groups = [*points(t, Random(20261224)), HARD_GROUPS[t.name](name)]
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
    return "".join(out)


def main(args):
    changed = 0
    jobs = [(name, t.name) for name in FUNCTIONS for t in TYPES]
    with ProcessPoolExecutor(6) as pool:
        sections = dict(zip(jobs, pool.map(section, jobs)))
    for name in FUNCTIONS:
        parts = (sections[name, t.name] for t in TYPES)
        path, new = f"{HERE}/{name}.txt", (HEADER.format(name=name) + "".join(parts)).encode()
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

"""exp, log, sin, cos and tanh to any precision, with proven bounds.

Only Python's integers and fractions are used, no floating point and no package.

An *interval* at precision P is a pair of integers (lo, hi) that stands for all
numbers from lo / 2^P to hi / 2^P. Every function here returns an interval that
contains the exact value. Three rules make that a proof:

1. An operation on intervals returns one that contains every result the operation
   can have on numbers inside its operands. What doesn't fit into P bits is rounded
   outwards: down for lo, up for hi (`mul`, `div`, `shr`).
2. A series is cut off once its next term is small, and the bound on everything
   after the cut is added to both ends. The bound stands beside each series.
3. An argument is reduced with an interval of pi or ln 2, never with a rounded value.

`nearest` then rounds both ends of the interval to a float type. If they agree, so
does the exact value between them. If not, it starts again with twice the precision.
The record docs/implementations/2026-12-24-runtime-math.md has the details.
"""

from fractions import Fraction
from functools import lru_cache
from math import isqrt

# ----- Intervals -----


def shr(x, k):
    """x / 2^k."""
    return x[0] >> k, -((-x[1]) >> k)


def mul(a, b, P):
    """a * b, all three at precision P."""
    c = (a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1])
    return min(c) >> P, -((-max(c)) >> P)


def div(a, n):
    """a / n for an integer n > 0."""
    return a[0] // n, -((-a[1]) // n)


def neg(a):
    return -a[1], -a[0]


def add(a, b):
    return a[0] + b[0], a[1] + b[1]


def times(a, k):
    """a * k for an integer k of either sign."""
    return min(a[0] * k, a[1] * k), max(a[0] * k, a[1] * k)


def of(x, P):
    """The fraction x."""
    n = x.numerator << P
    return n // x.denominator, -((-n) // x.denominator)


# ----- Constants -----


@lru_cache(None)
def two_atanh(p, q, P):
    """2 atanh(p/q) = 2 (z + z^3/3 + z^5/5 + ...) for z = p/q, 0 <= z <= 1/3.

    Each term is less than 1/9 of the one before. The loop ends after a term below one
    unit, so all that follow are below 1/9 + 1/81 + ... = 1/8 of a unit: hi gets 1 more.
    """
    lo = hi = 0
    num, den, k = 2 * p << P, q, 0
    while True:
        lo += num // (den * (2 * k + 1))
        hi += -(-num // (den * (2 * k + 1)))
        if num < den * (2 * k + 1):
            return lo, hi + 1
        num *= p * p
        den *= q * q
        k += 1


def ln2(P):
    """ln 2 = 2 atanh(1/3)."""
    return two_atanh(1, 3, P)


@lru_cache(None)
def atan_inverse(n, P):
    """atan(1/n) = 1/n - 1/(3 n^3) + 1/(5 n^5) - ... for n >= 2.

    The terms fall and alternate, so the error is below the first one left out, which is
    below one unit.
    """
    lo = hi = k = 0
    while True:
        den = (2 * k + 1) * n ** (2 * k + 1)
        t = (1 << P) // den, -(-(1 << P) // den)
        lo, hi = (lo + t[0], hi + t[1]) if k % 2 == 0 else (lo - t[1], hi - t[0])
        if den > 1 << P:
            return lo - 1, hi + 1
        k += 1


@lru_cache(None)
def pi(P):
    """Machin's formula: pi = 16 atan(1/5) - 4 atan(1/239)."""
    a, b = atan_inverse(5, P), atan_inverse(239, P)
    return add(times(a, 16), times(b, -4))


# ----- Functions: (interval, exponent), for the value interval * 2^exponent -----


def _guard(x):
    """Bits before the point of x: a reduction needs that many more of pi or ln 2."""
    return max(0, x.numerator.bit_length() - x.denominator.bit_length() + 1)


def exp(x, P):
    """e^x = 2^k e^r with r = x - k ln 2, which is in [0, ln 2) up to an error of |k|
    units; then e^r = (e^s)^256 with s = r / 256.

    e^s = 1 + s + s^2/2! + ...: after a term of at most 2 units, with |s| < 1/256, all
    that follow are below 2/256 + 2/256^2 + ... < 1 unit.
    """
    Q = P + 32 + _guard(x)
    l2 = ln2(Q)
    X = of(x, Q)
    k = X[0] // l2[1]
    s = shr(add(X, times(l2, -k)), 8)
    assert -abs(k) - 1 <= s[0] and s[1] < 1 << (Q - 8)
    total = term = (1 << Q, 1 << Q)
    n = 1
    while max(abs(term[0]), abs(term[1])) > 2:
        term = div(mul(term, s, Q), n)
        total = add(total, term)
        n += 1
    total = total[0] - 1, total[1] + 1
    for _ in range(8):
        total = mul(total, total, Q)
    return shr(total, Q - P), k - P


def log(x, P):
    """ln x = k ln 2 + 2 atanh((m - 1) / (m + 1)) with x = 2^k m, 2/3 <= m < 4/3, so
    the argument of atanh is at most 1/5 in size."""
    k = x.numerator.bit_length() - x.denominator.bit_length()
    m = x / Fraction(2) ** k
    while m >= Fraction(4, 3):
        m, k = m / 2, k + 1
    while m < Fraction(2, 3):
        m, k = m * 2, k - 1
    z = (m - 1) / (m + 1)
    a = two_atanh.__wrapped__(abs(z.numerator), z.denominator, P + 16)
    a = neg(a) if z < 0 else a
    return shr(add(a, times(ln2(P + 16), k)), 16), -P


def _sincos(x, P):
    """sin x and cos x from r = x - k pi/2, which is in [-pi/4, pi/4] up to |k| units.

    r - r^3/3! + ... and 1 - r^2/2! + ... alternate and fall, so the error is below the
    first term left out. The loop ends at a term of at most 2 units, and the next one is
    smaller: 2 on both ends covers it.
    """
    Q = P + 32 + _guard(x)
    half = shr(pi(Q + 1), 2)  # pi/2 at precision Q
    X = of(x, Q)
    k = (2 * X[0] + half[0]) // (2 * half[0])
    r = add(X, times(half, -k))
    assert max(abs(r[0]), abs(r[1])) < 1 << Q
    r2 = mul(r, r, Q)
    r2 = max(0, r2[0]), r2[1]

    def series(term, n):
        total, sign = term, -1
        while max(abs(term[0]), abs(term[1])) > 2:
            term = div(mul(term, r2, Q), (n + 1) * (n + 2))
            total = add(total, times(term, sign))
            n, sign = n + 2, -sign
        return total[0] - 2, total[1] + 2

    s, c = series(r, 1), series((1 << Q, 1 << Q), 0)
    s, c = ((s, c), (c, neg(s)), (neg(s), neg(c)), (neg(c), s))[k % 4]
    return shr(s, Q - P), shr(c, Q - P)


def sin(x, P):
    return _sincos(x, P)[0], -P


def cos(x, P):
    return _sincos(x, P)[1], -P


def tanh(x, P):
    """tanh |x| = 1 - 2 / (e^(2|x|) + 1) = (E - 1) / (E + 1), which grows with E."""
    if abs(x) > P:  # 1 - tanh |x| < 2 e^(-2|x|) < 2^-P
        t = (1 << P) - 1, 1 << P
    else:
        E, e = exp(2 * abs(x), P + 8)
        k = e + P + 8
        E = E[0] << k, E[1] << k
        one = 1 << (P + 8)
        t = ((E[0] - one) << P) // (E[0] + one), -(-((E[1] - one) << P) // (E[1] + one))
    return neg(t) if x < 0 else t, -P


# ----- Float types -----


class Type:
    """A binary float type with e exponent and m mantissa bits.

    `ieee` is false for f8e4m3, which has no infinity: what is too large becomes 448, and
    its only NaN is all ones.
    """

    def __init__(self, name, e, m, ieee=True):
        self.name, self.m, self.ieee = name, m, ieee
        self.width = 1 + e + m
        self.sign = 1 << (e + m)
        self.top = (1 << e) - 1
        self.bias = (1 << (e - 1)) - 1
        self.lowest = 1 - self.bias - m  # the exponent of the smallest subnormal
        self.inf = self.top << m if ieee else (self.top << m) + (1 << m) - 2
        self.largest = self.inf - 1 if ieee else self.inf
        # The one NaN that the functions return: quiet, positive, without a payload.
        self.nan = self.inf + (1 << (m - 1)) if ieee else self.inf + 1

    def value(self, code):
        """The number a pattern stands for, or "inf", "-inf" or "nan". Zeros have no sign."""
        size = code & (self.sign - 1)
        if size > self.largest:
            if not self.ieee or size > self.inf:
                return "nan"
            return "-inf" if code & self.sign else "inf"
        e, f = size >> self.m, size & ((1 << self.m) - 1)
        v = Fraction(f if e == 0 else f | 1 << self.m) * Fraction(2) ** (self.lowest + max(e, 1) - 1)
        return -v if code & self.sign else v

    def spacing(self, n, scale):
        """The exponent of the distance between the floats around n * 2^scale."""
        return max(abs(n).bit_length() + scale - 1 - self.m, self.lowest)

    def round(self, n, scale):
        """n * 2^scale as a pattern, to nearest, ties to even, and whether it was a tie."""
        sign, n = (self.sign, -n) if n < 0 else (0, n)
        if n == 0:
            return sign, False
        e = self.spacing(n, scale)
        drop = e - scale
        if drop <= 0:
            q, tie = n << -drop, False
        else:
            q, rest, half = n >> drop, n & ((1 << drop) - 1), 1 << (drop - 1)
            tie = rest == half
            q += rest > half or (tie and q & 1)
        # q has the leading bit of a normal number, so the exponent field is one less.
        code = ((e - self.lowest) << self.m) + q
        return sign | min(code, self.inf), tie


F16 = Type("f16", 5, 10)
BF16 = Type("bf16", 8, 7)
F32 = Type("f32", 8, 23)
F64 = Type("f64", 11, 52)
F8E4M3 = Type("f8e4m3", 4, 3, ieee=False)
F8E5M2 = Type("f8e5m2", 5, 2)


def nearest(f, x, to):
    """f(x) correctly rounded: (pattern, rest), where rest is (exact - rounded) in
    1/65536 of the distance between floats there, itself rounded to the nearest whole number.

    f(x) must not be a number that has a finite binary form. For exp, sin, cos and tanh of
    a fraction other than 0, and log of one other than 1, that holds by Lindemann's
    theorem: those values are transcendental. So the exact value is never a float or the
    middle between two, some precision separates it from both. Nor is it halfway between two
    whole numbers of 1/65536, so both bounds give the same rest in the end, and the loop ends.
    """
    P = to.m + 40
    while True:
        (lo, hi), scale = f(x, P)
        if lo != 0 and hi != 0 and (lo > 0) == (hi > 0):
            a, tie_a = to.round(lo, scale)
            b, tie_b = to.round(hi, scale)
            if a == b and not tie_a and not tie_b:
                if a & (to.sign - 1) == to.inf:
                    return a, None
                # The bounds can be close enough to round, but not to say how much is left.
                step = Fraction(2) ** (to.spacing(lo, scale) - scale)
                rest, other = (round((v - to.value(a) * Fraction(2) ** -scale) / step * 65536) for v in (lo, hi))
                if rest == other:
                    return a, rest
        P *= 2


def exact_power(x, y):
    """x^y as (n, e) for n 2^e with n odd, or None if `nearest` can decide it: it is irrational, has
    no finite binary form, or n has more than 80 bits. A float has at most 53, the middle between two
    54, and what lies halfway between two whole numbers of 1/65536 of a step 70.

    x > 0 and y are fractions with powers of 2 as denominators, and y isn't 0. With
    y = n / 2^k in lowest terms, x^y is rational only if x is the 2^k-th power of a fraction b:
    x^n is a 2^k-th power, and as n is odd, so is x.
    """
    n, k = y.numerator, y.denominator.bit_length() - 1
    b = x
    while k:
        up, down = isqrt(b.numerator), isqrt(b.denominator)
        if up * up != b.numerator or down * down != b.denominator:
            return None
        b, k = Fraction(up, down), k - 1
    if n < 0:
        b, n = 1 / b, -n
    if b.denominator & (b.denominator - 1):
        return None
    zeros = (b.numerator & -b.numerator).bit_length() - 1
    odd, e = b.numerator >> zeros, zeros - b.denominator.bit_length() + 1
    if odd == 1:
        return 1, e * n
    if n * (odd.bit_length() - 1) > 80:
        return None
    return odd**n, e * n


def power(x, y, P):
    """x^y = e^(y ln x), for x > 0 and an exponent of at most 2^20 in size."""
    (lo, hi), e = log(x, P + 8 + abs(y).__ceil__().bit_length())
    ends = sorted((y * lo * Fraction(2) ** e, y * hi * Fraction(2) ** e))
    (low, _), a = exp(ends[0], P)
    (_, high), b = exp(ends[1], P)
    return (low << a - min(a, b), high << b - min(a, b)), min(a, b)


def nearest_power(x, y, to):
    """x^y correctly rounded, as `nearest`: ties to even, and then `rest` is 32768 or -32768."""
    (lo, hi), e = log(x, 64)
    size = max(abs(lo), abs(hi)) * abs(y) * Fraction(2) ** e
    if y == 0 or x == 1:
        return to.round(1, 0)[0], 0
    known = exact_power(x, y)
    if size > 2000:
        return (to.inf, None) if (lo > 0) == (y > 0) else (0, 0)
    if known is None:
        return nearest(lambda pair, P: power(*pair, P), (x, y), to)
    code, _ = to.round(*known)
    if code == to.inf:
        return code, None
    value = known[0] * Fraction(2) ** known[1]
    return code, round((value - to.value(code)) / Fraction(2) ** to.spacing(*known) * 65536)

#!/usr/bin/env python3
"""Prints the constant tables of native/rt/math.kv (whole-number arithmetic only).

  python3 native/tests/mathtab.py > native/rt/mathtab.kv
"""
P = 400
ONE = 1 << P


def isqrt(n):
    x = 1 << ((n.bit_length() + 1) // 2)
    while True:
        y = (x + n // x) // 2
        if y >= x:
            return x
        x = y


def atan_inv(n):
    s = t = ONE // n
    k = 3
    while t:
        t = -t // (n * n)
        s += t // k
        k += 2
    return s


def ln_ratio(a, b):
    """ln(a/b) by the series of atanh."""
    z = ONE * (a - b) // (a + b)
    s = t = z
    k = 3
    while t:
        t = (t * z >> P) * z >> P
        s += t // k
        k += 2
    return 2 * s


PI = 4 * (4 * atan_inv(5) - atan_inv(239))
LN2 = ln_ratio(2, 1)


def word(v):
    return v - (1 << 64) if v >> 63 else v


def two(v):
    """A number below 1 as two words, rounded."""
    n = (v + (1 << (P - 129))) >> (P - 128)
    assert 0 <= n < 1 << 128
    return [word(n >> 64), word(n & (1 << 64) - 1)]


def table(name, words):
    print("const %s = raw.table([%s])" % (name, ", ".join(map(str, words))))


print("""# Tables of native/rt/math.kv. Made by native/tests/mathtab.py; do not edit.
#
# Numbers below 1, each as two words: 2^64 * the first + the second, over 2^128.
use raw

# 2^(i/64) / 2""")
t = []
root = 2 * ONE
for _ in range(6):
    root = isqrt(root << P)
v = ONE
for i in range(64):
    t += two(v // 2)
    v = v * root >> P
table("EXP_STEP", t)
print("""
# For the i-th 64th of 1 to 2: -log2(c / 512), where c is near 512 / x. The low ten
# bits hold c. The first c is 512, the last one 256 (its logarithm, 1, stands as 0).""")
t = []
for i in range(64):
    c = 512 if i == 0 else 256 if i == 63 else round(65536 / (129 + 2 * i))
    v = 0 if i in (0, 63) else ln_ratio(512, c) * ONE // LN2
    a, b = two(v)
    t += [a, (b & ~1023) | c]
table("LOG_STEP", t)
print("\n# 1/n! from n = 2")
t = []
f = 1
for n in range(2, 30):
    f *= n
    t += two(ONE // f)
table("INV_FACT", t)
print("\n# 1/n from n = 2")
t = []
for n in range(2, 26):
    t += two(ONE // n)
table("INV_INT", t)
print("\n# 2/pi after two words of 0, for angles of any size")
v = 2 * ONE * ONE // PI
P2 = 64 * 20
# more digits than P: compute pi again
P = P2 + 64
ONE = 1 << P
PI2 = 4 * (4 * atan_inv(5) - atan_inv(239))
v = (2 * ONE * ONE // PI2) >> 64
table("TWO_OVER_PI", [0, 0] + [word(v >> (P2 - 64 * (i + 1)) & (1 << 64) - 1) for i in range(20)])
P = 400
ONE = 1 << P
print()
print("# ln 2, log2(e) / 2, pi / 4")
for name, v in [("LN2", LN2), ("LOG2E", ONE * ONE // LN2 // 2), ("PI4", PI // 4)]:
    a, b = two(v)
    print("const %s_HI = %d\nconst %s_LO = %d" % (name, a, name, b))

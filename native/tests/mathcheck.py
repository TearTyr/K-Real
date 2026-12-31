#!/usr/bin/env python3
"""Checks native/rt/math.kv: every result must be the float nearest to the true value.

  python3 native/tests/mathcheck.py --kravo ./kravo [--arch arm64] [--count N] [--seed S]

The true values come from Python's whole numbers with several hundred bits. Python's
own `math` is compared too, to see how often the system's library rounds differently.
"""
import argparse
import math
import os
import random
import struct
import subprocess
import tempfile
from fractions import Fraction

HERE = os.path.dirname(os.path.abspath(__file__))
P = 1400
ONE = 1 << P


def atan_inv(n):
    s = t = ONE // n
    k = 3
    while t:
        t = -t // (n * n) if t > 0 else (-t) // (n * n)
        s += t // k
        k += 2
    return s


PI = 4 * (4 * atan_inv(5) - atan_inv(239))
Q = 420
E = 1 << Q


def fixed(x):
    n, d = x.as_integer_ratio() if isinstance(x, float) else (x.numerator, x.denominator)
    return (n << Q) // d


def ln_near(a, b):
    z = E * (a - b) // (a + b)
    s = t = z
    zz = z * z >> Q
    k = 3
    while abs(t) > 1:
        t = t * zz >> Q
        s += t // k
        k += 2
    return 2 * s


LN2 = ln_near(2, 1)


def log_f(x):
    m, e = math.frexp(x)
    if m < 0.7:
        m, e = m * 2, e - 1
    n, d = m.as_integer_ratio()
    return Fraction(e * LN2 + ln_near(n, d), E)


def exp_f(f):
    """e^f for a Fraction."""
    v = (f.numerator << Q) // f.denominator
    n = v // LN2
    r = v - n * LN2
    r >>= 8
    s = t = E
    k = 1
    while t:
        t = (t * r >> Q) // k
        s += t
        k += 1
    for _ in range(8):
        s = s * s >> Q
    return Fraction(s, E) * (Fraction(2) ** n)


def sincos(x):
    n, d = x.as_integer_ratio()
    v = (n << P) // d
    k = (2 * v + PI // 2) // PI
    r = (v - k * PI // 2) >> (P - Q)
    rr = r * r >> Q
    s = t = r
    i = 2
    while abs(t) > 1:
        t = -(t * rr >> Q) // (i * (i + 1))
        s += t
        i += 2
    c = t = E
    i = 1
    while abs(t) > 1:
        t = -(t * rr >> Q) // (i * (i + 1))
        c += t
        i += 2
    s, c = Fraction(s, E), Fraction(c, E)
    k &= 3
    return [(s, c), (c, -s), (-s, -c), (-c, s)][k]


def to_float(f):
    try:
        return f.numerator / f.denominator   # Python rounds this correctly
    except OverflowError:
        return math.inf if f > 0 else -math.inf


def want(name, x, y):
    if name == "exp":
        return to_float(exp_f(Fraction(x)))
    if name == "log":
        return to_float(log_f(x))
    if name == "fpow":
        if y == int(y) and abs(y) < 60:
            return to_float(Fraction(x) ** int(y))
        f = to_float(exp_f(log_f(abs(x)) * Fraction(y)))
        return -f if x < 0 and y % 2 == 1 else f
    s, c = sincos(x)
    return to_float(s if name == "sin" else c if name == "cos" else s / c)


def bits(x):
    return struct.unpack("<q", struct.pack("<d", x))[0]


def unbits(n):
    return struct.unpack("<d", struct.pack("<q", n))[0]


def inputs(name, count, rng):
    out = []
    while len(out) < count:
        k = rng.random()
        y = 0.0
        if name == "exp":
            x = rng.uniform(-745, 710) if k < 0.5 else rng.uniform(-2, 2) if k < 0.8 else rng.gauss(0, 1) * 2.0 ** rng.randint(-60, 0)
        elif name == "log":
            x = unbits(rng.randrange(1, 0x7FF0000000000000)) if k < 0.4 else rng.uniform(0, 10) if k < 0.7 else 1 + rng.uniform(-1, 1) * 2.0 ** rng.randint(-50, -1)
            if x <= 0:
                continue
        elif name == "fpow":
            if k < 0.4:
                x, y = rng.uniform(0, 100), rng.uniform(-10, 10)
            elif k < 0.6:
                x, y = float(rng.randint(-50, 50)), float(rng.randint(-20, 20))
            elif k < 0.8:
                x = unbits(rng.randrange(1, 0x7FF0000000000000))
                y = rng.uniform(-1, 1) * 1100 / (abs(math.log2(x)) + 0.01)
            else:
                x = 1 + rng.uniform(-1, 1) * 2.0 ** rng.randint(-40, -3)
                y = rng.uniform(-1, 1) * 1000 / (abs(math.log2(x)) + 1e-300)
            if x == 0 or not math.isfinite(y):
                continue
        else:
            x = rng.uniform(-10, 10) if k < 0.4 else rng.uniform(-1e5, 1e5) if k < 0.6 else rng.gauss(0, 1) * 2.0 ** rng.randint(-30, 1000)
        out.append((x, y))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kravo", required=True)
    ap.add_argument("--arch", default="x64")
    ap.add_argument("--count", type=int, default=2000)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    rng = random.Random(a.seed)
    names = ["exp", "log", "sin", "cos", "tan", "fpow"]
    tests = {n: inputs(n, a.count, rng) for n in names}
    src = "use raw\n"
    for n in names:
        words = [w for t in tests[n] for w in (bits(t[0]), bits(t[1]))]
        src += "const T_%s = raw.table([%s])\n" % (n, ", ".join(map(str, words)))
    src += "when script():\n"
    for n in names:
        args = "raw.load(T_%s + 16 * i, 0)" % n
        if n == "fpow":
            args += ", raw.load(T_%s + 16 * i, 8)" % n
        src += "    i = 0\n    while i < %d:\n        rt_print_int(raw.fbits(rt_%s(%s)))\n        i += 1\n    end\n" % (a.count, n, args)
    src += "end\n"
    with tempfile.TemporaryDirectory() as tmp:
        kr, ir, out = (os.path.join(tmp, f) for f in ("t.kv", "t.ir", "t.out"))
        open(kr, "w").write(src)
        env = [a.kravo, "run", "--allow-fs"]
        text = subprocess.run(env + ["native/rttest.kv", "--", kr, a.arch], capture_output=True, text=True, check=True).stdout
        open(ir, "w").write(text)
        subprocess.run(env + ["native/tests/irbuild.kv", "--", a.arch, ir, out], check=True)
        os.chmod(out, 0o755)
        r = subprocess.run((["qemu-aarch64"] if a.arch == "arm64" and os.uname().machine != "aarch64" else []) + [out], capture_output=True, text=True)
        got = [int(v) for v in r.stdout.split()]
        assert len(got) == len(names) * a.count, r.stderr
    at = bad = 0
    for n in names:
        f = {"fpow": math.pow}.get(n) or getattr(math, n)
        other = wrong = 0
        for x, y in tests[n]:
            w = want(n, x, y)
            g = unbits(got[at])
            at += 1
            if bits(w) != bits(g) and not (w == 0 == g):
                wrong += 1
                if wrong <= 5:
                    print("  %s(%r, %r): %r, should be %r" % (n, x, y, g, w))
            try:
                s = f(x, y) if n == "fpow" else f(x)
            except OverflowError:
                s = w
            other += s != w
        print("%s: %d of %d wrong; the system's library differs in %d" % (n, wrong, len(tests[n]), other))
        bad += wrong
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())

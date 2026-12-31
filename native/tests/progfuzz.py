#!/usr/bin/env python3
"""Random programs with ints, bools, functions, closures, models, loops and
errors: the native build must do exactly what the VM does.

  python3 native/tests/progfuzz.py --kreal target/release/kreal [--count 200] [--seed 1] [--target arm64]
"""
import argparse
import os
import random
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import native  # noqa: E402

CONSTANTS = ["0", "1", "2", "3", "7", "10", "-1", "-5", "64", "1000", "4611686018427387904", "3037000500",
             "9223372036854775807", "-9223372036854775807"]


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.lines = []
        self.funcs = []     # [name, arity]

    def name(self, start):
        self.n += 1
        return f"{start}{self.n}"

    def put(self, pad, text):
        self.lines.append("    " * pad + text)

    def num(self, names, d=0):
        r = self.r
        k = r.random()
        if d > 2 or k < 0.25 or not names:
            return r.choice(CONSTANTS[:8] if r.random() < 0.9 else CONSTANTS)
        if k < 0.6:
            return r.choice(names)
        if k < 0.92 or not self.funcs:
            op = r.choice(["+", "-", "*", "+", "-", "%"])
            right = self.num(names, d + 1)
            if op == "%" and r.random() < 0.8:
                right = r.choice(["3", "7", "-4", "1000"])
            return f"({self.num(names, d + 1)} {op} {right})"
        f, n = r.choice(self.funcs)
        return f"{f}({', '.join(self.num(names, d + 1) for _ in range(n))})"

    def cond(self, names, d=0):
        r = self.r
        k = r.random()
        if k < 0.7 or d > 1:
            return f"{self.num(names, 1)} {r.choice(['<', '>', '<=', '>=', '==', '!='])} {self.num(names, 1)}"
        if k < 0.8:
            return f"not ({self.cond(names, d + 1)})"
        return f"({self.cond(names, d + 1)} {r.choice(['and', 'or'])} {self.cond(names, d + 1)})"

    def block(self, pad, names, d, loop, in_func, fixed=()):
        for _ in range(self.r.randint(1, 4)):
            self.stmt(pad, names, d, loop, in_func, fixed)

    def stmt(self, pad, names, d, loop, in_func, fixed):
        r = self.r
        k = r.random()
        free = [n for n in names if n not in fixed]
        if k < 0.2 or d > 3:
            v = self.name("v") if r.random() < 0.5 or not free else r.choice(free)
            self.put(pad, f"{v} = {self.num(names)}")
            if v not in names:
                names.append(v)
        elif k < 0.35 and free:
            self.put(pad, f"{r.choice(free)} {r.choice(['+=', '-=', '*='])} {self.num(names, 1)}")
        elif k < 0.5:
            self.put(pad, f"print {self.num(names) if r.random() < 0.7 else self.cond(names)}")
        elif k < 0.66:
            self.put(pad, f"if {self.cond(names)}:")
            self.block(pad + 1, list(names), d + 1, loop, in_func, fixed)
            if r.random() < 0.5:
                self.put(pad, "else:")
                self.block(pad + 1, list(names), d + 1, loop, in_func, fixed)
            self.put(pad, "end")
        elif k < 0.76:
            v = self.name("i")
            self.put(pad, r.choice([f"for each {v} in range({r.randint(0, 6)}):",
                                    f"for each {v} in range({r.randint(-4, 2)}, {r.randint(0, 5)}):"]))
            self.block(pad + 1, names + [v], d + 1, True, in_func, fixed)
            self.put(pad, "end")
        elif k < 0.82:
            v = self.name("w")
            self.put(pad, f"{v} = 0")
            self.put(pad, f"while {v} < {r.randint(1, 6)}:")
            self.put(pad + 1, f"{v} += 1")
            self.block(pad + 1, names + [v], d + 1, True, in_func, tuple(fixed) + (v,))
            self.put(pad, "end")
        elif k < 0.86:
            self.put(pad, f"repeat {r.randint(0, 4)} times:")
            self.block(pad + 1, list(names), d + 1, True, in_func, fixed)
            self.put(pad, "end")
        elif k < 0.91:
            self.put(pad, "try:")
            self.block(pad + 1, list(names), d + 1, loop, in_func, fixed)
            if r.random() < 0.3:
                self.put(pad + 1, 'raise "no"')
            e = self.name("e")
            self.put(pad, f"catch {e}:")
            self.put(pad + 1, 'print "caught"')
            self.block(pad + 1, list(names), d + 1, loop, in_func, fixed)
            self.put(pad, "end")
        elif k < 0.95 and loop:
            self.put(pad, f"if {self.cond(names)}: {r.choice(['break', 'continue'])} end")
        elif in_func:
            self.put(pad, f"if {self.cond(names)}: return {self.num(names)} end")
        else:
            self.put(pad, f"assert {self.cond(names)} or true")

    def program(self):
        r = self.r
        globals_ = []
        for _ in range(r.randint(1, 3)):
            g = self.name("g")
            self.put(0, f"{g} = {self.num([])}")
            globals_.append(g)
        for _ in range(r.randint(1, 4)):
            f = self.name("f")
            n = r.randint(1, 3)
            ps = [self.name("p") for _ in range(n)]
            kind = r.random()
            if kind < 0.2:
                # recursion with an end
                self.put(0, f"when {f}({', '.join(ps)}):")
                self.put(1, f"if {ps[0]} <= 0 or {ps[0]} > 20: return {self.num(ps)} end")
                rest = "".join(f", {self.num(ps, 2)}" for _ in ps[1:])
                self.put(1, f"return {f}({ps[0]} - {r.randint(1, 2)}{rest}) {r.choice(['+', '-', '*'])} {self.num(ps, 1)}")
            elif kind < 0.4:
                # a function that keeps a variable
                s = self.name("s")
                step = self.name("f")
                self.put(0, f"when {f}make({s}):")
                self.put(1, f"when {step}({', '.join(ps)}):")
                self.put(2, f"{s} = {self.num(ps + [s])}")
                self.put(2, f"return {self.num(ps + [s])}")
                self.put(1, "end")
                self.put(1, f"return {step}")
                self.put(0, "end")
                self.put(0, f"{f} = {f}make({self.num([])})")
            elif kind < 0.55:
                m = "M" + f
                a, b = self.name("x"), self.name("y")
                self.put(0, f"model {m}:")
                self.put(1, a)
                self.put(1, f"{b} = {r.choice(CONSTANTS[:6])}")
                self.put(1, f"when go(self, k): return self.{a} * k + self.{b} end")
                self.put(0, "end")
                self.put(0, f"when {f}({', '.join(ps)}):")
                o = self.name("o")
                self.put(1, f"{o} = {m}({self.num(ps)})")
                self.put(1, f"{o}.{b} = {self.num(ps)}")
                self.put(1, f"return {o}.go({self.num(ps)})")
            else:
                self.put(0, f"when {f}({', '.join(ps)}):")
                self.block(1, ps + globals_, 1, False, True, tuple(globals_))
                self.put(1, f"return {self.num(ps + globals_)}")
            if self.lines[-1] != "end" and not self.lines[-1].startswith(f + " ="):
                self.put(0, "end")
            self.funcs.append([f, n])
        names = globals_
        for _ in range(r.randint(3, 8)):
            self.stmt(0, names, 0, False, False, ())
        for v in names[:4]:
            self.put(0, f"print {v}")
        return "\n".join(self.lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kreal", required=True)
    ap.add_argument("--target", default="x64")
    ap.add_argument("--count", type=int, default=200)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--keep", default=".", help="folder for programs that fail")
    a = ap.parse_args()
    kreal = os.path.abspath(a.kreal)
    counts = {}
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "p.kr")
        for seed in range(a.seed, a.seed + a.count):
            src = Gen(seed).program()
            with open(path, "w") as f:
                f.write(src)
            r = native.check(kreal, a.target, path, os.path.join(tmp, "p"))
            word = r.split(":")[0].split(" ")[0]
            counts[word] = counts.get(word, 0) + 1
            if word != "same":
                print(f"seed {seed}: {r}")
            if word in ("DIFFERENT", "COMPILER"):
                with open(os.path.join(a.keep, f"fail{seed}.kr"), "w") as f:
                    f.write(src)
    print(counts)
    return 1 if "DIFFERENT" in counts or "COMPILER" in counts else 0


if __name__ == "__main__":
    sys.exit(main())

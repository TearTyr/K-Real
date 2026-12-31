#!/usr/bin/env python3
"""Runs the K-Real programs that stand in the Rust tests, and random ones from
benchmarks/, as native programs and compares them with the VM.

  python3 native/tests/snippets.py --kreal PATH [--compiler NATIVE_BUILD] [--target arm64]
                                   [--random COUNT] [--seed N] [--stress] [--show]

--compiler: `native/build.kr` as a native program, which is much faster.
A program the compiler refuses is only counted; --show lists the reasons.
"""
import argparse
import collections
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path[:0] = [HERE, os.path.join(ROOT, "benchmarks")]
from native import EMULATOR  # noqa: E402


def rust_texts(path):
    s = open(path, encoding="utf-8").read()
    out = []
    for m in re.finditer(r'r#"(.*?)"#|"((?:[^"\\]|\\.)*)"', s, re.S):
        if m[1] is not None:
            out.append(m[1])
            continue
        t = re.sub(r"\\\n\s*", "", m[2])
        try:
            t = re.sub(r"\\(u\{([0-9a-f]+)\}|x([0-9a-f]{2})|.)", lambda e: chr(int(e[2] or e[3], 16)) if e[2] or e[3]
                       else {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(e[1], e[1]), t)
        except ValueError:
            continue
        out.append(t)
    return [t for t in out if "\n" in t or "print" in t]


def random_programs(count, seed):
    import crossfuzz
    import difftest
    kinds = [crossfuzz.program, difftest.program, difftest.loop_program]
    return [kinds[i % 3](seed + i) for i in range(count)]


def run(cmd, timeout=20):
    try:
        p = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout, cwd=ROOT)
    except subprocess.TimeoutExpired:
        return None
    return p.returncode, re.sub(rb"(?m)^\[\d+\.\d{3}ms\]", b"[time]", p.stdout), p.stderr


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kreal", required=True)
    ap.add_argument("--compiler")
    ap.add_argument("--target", default="x64")
    ap.add_argument("--random", type=int, default=0)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--stress", action="store_true")
    ap.add_argument("--show", action="store_true")
    a = ap.parse_args()
    if a.random:
        programs = random_programs(a.random, a.seed)
    else:
        folder = os.path.join(ROOT, "tests")
        programs = [t for f in sorted(os.listdir(folder)) if f.endswith(".rs") for t in rust_texts(os.path.join(folder, f))]
        programs = list(dict.fromkeys(programs))
    compiler = [a.compiler] if a.compiler else [a.kreal, "run", "--allow-fs", "native/build.kr", "--"]
    allow = ["--allow-env"]

    def one(item):
        i, text = item
        base = os.path.join(tmp, "p%d" % i)
        with open(base + ".kr", "w", encoding="utf-8", newline="") as f:
            f.write(text)
        vm = run([a.kreal, "run", *allow, base + ".kr"])
        if vm is None or b"ParseError" in vm[2] or b"LexError" in vm[2] or b"CompileError" in vm[2]:
            return "skipped", "", text
        b = run(compiler + [base + ".kr", "-o", base, "--target", a.target, *allow, *(["--stress"] if a.stress else [])], 120)
        if b is None or b[0] != 0:
            why = b[2].decode(errors="replace").strip().split("\n")[0].replace(base + ".kr: ", "") if b else "too slow"
            return ("refused" if why.startswith("native: ") and "internal" not in why else "COMPILER"), why, text
        os.chmod(base, 0o755)
        got = run(EMULATOR.get(a.target, []) + [base], 60)
        os.remove(base)
        if got and vm and "_ms()" in text:      # a program that prints the time
            got, vm = ([x if type(x) is int else re.sub(rb"\d+\.\d+", b"[time]", x) for x in r] for r in (got, vm))
        if got == vm:
            return "same", "", text
        return "DIFFERENT", "vm %r\nnative %r" % (vm, got), text

    count = collections.Counter()
    reasons = collections.Counter()
    with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(os.cpu_count()) as pool:
        for kind, why, text in pool.map(one, enumerate(programs)):
            count[kind] += 1
            if kind == "refused":
                reasons[re.sub(r"line \d+(, in \S+)?", "line N", why)] += 1
            if kind in ("DIFFERENT", "COMPILER"):
                print("=" * 60 + "\n" + kind + "\n" + text + "\n" + "-" * 30 + "\n" + why[:1500])
    if a.show:
        for why, n in reasons.most_common():
            print(n, why)
    print(dict(count))
    return 1 if count["DIFFERENT"] or count["COMPILER"] else 0


if __name__ == "__main__":
    sys.exit(main())

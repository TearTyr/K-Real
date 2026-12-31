#!/usr/bin/env python3
"""Builds K-Real programs with the native compiler and compares what they do with
what the reference did: output, error text and exit code.

  python3 native/tests/native.py --compiler ./kn [--target arm64] [FILE.kr ...]

  --compiler FILE   native/build.kr as a native program
  --kreal FILE      runs native/build.kr on this kreal instead, which is slower
  --reference       with --kreal: runs the programs on kreal itself, without the compiler
  --save            with --kreal: writes the files below
  --stress          the programs collect at every allocation
  --strict          a program that the compiler refuses counts as a failure

Without files: every program in native/tests/programs. Beside a program FILE.kr:

  FILE.kr.out    what the reference printed
  FILE.kr.err    "exit N", then its error text; only if N is not 0 or there is a text
  FILE.kr.in     the input
  FILE.kr.args   the arguments, one on each line

"# needs: --allow-fs" in a program gives it permissions. A program runs in an empty
folder of its own.
"""
import argparse
import os
import platform
import re
import resource
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
MACHINE = "arm64" if platform.machine() in ("aarch64", "arm64") else "x64"
# Real hardware when this is an ARM64 machine.
EMULATOR = {} if MACHINE == "arm64" else {"arm64": ["qemu-aarch64"]}

MOST = 64 << 20     # bytes of output; more ends the program
# Holds for every program that is started from here.
resource.setrlimit(resource.RLIMIT_FSIZE, (MOST, resource.getrlimit(resource.RLIMIT_FSIZE)[1]))


def run(cmd, given=b"", timeout=300, folder=ROOT):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        p = subprocess.run(cmd, input=given, stdout=out, stderr=err, timeout=timeout, cwd=folder,
                           env={**os.environ, "HOME": "/home/kreal"})
        out.seek(0)
        err.seek(0)
        return p.returncode, out.read(), err.read()


def content(path):
    if not os.path.exists(path):
        return b""
    with open(path, "rb") as f:
        return f.read()


def permissions(path):
    first = content(path).decode().split("# needs: ")
    return first[1].split("\n")[0].split() if len(first) > 1 else []


def result(cmd, path, between=()):
    """What a program does with its input and arguments: exit code, output, error text."""
    args = content(path + ".args").decode().splitlines()
    with tempfile.TemporaryDirectory() as folder:
        r = run([*cmd, *(between if args else []), *args], content(path + ".in"), folder=folder)
    # `show` prints the time since the start
    return r[0], *(re.sub(rb"(?m)^\[\d+\.\d{3}ms\]", b"[time]", x) for x in r[1:])


def on_vm(kreal, path):
    return result([kreal, "run", *permissions(path), path], path, ["--"])


def stored(path):
    """What the files beside a program say, or None."""
    if not os.path.exists(path + ".out"):
        return None
    code, _, err = content(path + ".err").partition(b"\n")
    return int(code[len("exit "):] or 0), content(path + ".out"), err


def save(path, r):
    code, out, err = r
    with open(path + ".out", "wb") as f:
        f.write(out)
    if code != 0 or err:
        with open(path + ".err", "wb") as f:
            f.write(b"exit %d\n" % code + err)
    elif os.path.exists(path + ".err"):
        os.remove(path + ".err")


def difference(want, got):
    """'same', or what differs and the first line that does."""
    names = []
    for name, a, b in zip(["exit code", "output", "error text"], want, got):
        if a == b:
            continue
        if type(a) is bytes:
            a, b = a.split(b"\n"), b.split(b"\n")
            n = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            a, b = (x[n][:200] if n < len(x) else "the end" for x in (a, b))
            name += f" line {n + 1}"
        names.append(f"{name}: {b!r} instead of {a!r}")
    return "same" if not names else "DIFFERENT " + "; ".join(names)


def compiler_on(kreal):
    return [kreal, "run", "--allow-fs", "native/build.kr", "--"]


def build(compiler, target, path, out, options=()):
    """'' or why there is no program: 'refused: reason' or 'COMPILER ERROR: text'."""
    if os.path.exists(out):
        os.remove(out)
    code, _, err = run([*compiler, "--check", path, "-o", out, "--target", target, *options, *permissions(path)])
    if code == 0 and os.path.exists(out):
        return ""
    text = err.decode(errors="replace").strip()
    ok = text.startswith("native: ") and "internal error" not in text
    return ("refused" if ok else "COMPILER ERROR") + ": " + text[:300]


def native(target, path, out):
    return result([*EMULATOR.get(target, []), out], path)


def check_with_vm(kreal, target, path, out, options=()):
    """For programs without stored files: 'same', why there is no program, or what differs from the VM."""
    problem = build(compiler_on(kreal), target, path, out, options)
    if problem:
        return problem
    want = on_vm(kreal, path)
    return "too much output" if len(want[1]) >= MOST else difference(want, native(target, path, out))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--compiler")
    ap.add_argument("--kreal")
    ap.add_argument("--target", default=MACHINE)
    ap.add_argument("--reference", action="store_true")
    ap.add_argument("--save", action="store_true")
    ap.add_argument("--stress", action="store_true")
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("files", nargs="*")
    a = ap.parse_args()
    if bool(a.compiler) == bool(a.kreal) or (a.reference or a.save) and not a.kreal:
        ap.error("give --compiler, or --kreal")
    kreal = a.kreal and os.path.abspath(a.kreal)
    compiler = [os.path.abspath(a.compiler)] if a.compiler else compiler_on(kreal)
    folder = os.path.join(HERE, "programs")
    files = [os.path.abspath(f) for f in a.files]
    files = files or [os.path.join(folder, f) for f in sorted(os.listdir(folder)) if f.endswith(".kr")]

    def one(item):
        i, f = item
        if a.save:
            save(f, on_vm(kreal, f))
            return "same"
        want = stored(f)
        if want is None:
            return "NO FILE " + os.path.relpath(f, ROOT) + ".out; make it with --save"
        if a.reference:
            return difference(want, on_vm(kreal, f))
        out = os.path.join(tmp, f"app{i}")
        return build(compiler, a.target, f, out, ["--stress"] if a.stress else []) or difference(want, native(a.target, f, out))

    same = refused = bad = 0
    with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(os.cpu_count()) as pool:
        for f, r in zip(files, pool.map(one, enumerate(files))):
            if r == "same":
                same += 1
                continue
            if r.startswith("refused"):
                refused += 1
            else:
                bad += 1
            print(f"{os.path.relpath(f, ROOT)}: {r}")
    print(f"{same} same, {refused} refused, {bad} wrong")
    return 1 if bad or (a.strict and refused) else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Builds K-Real programs with native/build.kr and compares them with the VM:
output, error text and exit code.

  python3 native/tests/native.py --kreal target/release/kreal [--target arm64] [FILE.kr ...]

Without files: every program in native/tests/programs. A program that the
compiler refuses is listed with the reason; --strict counts it as a failure.
"""
import argparse
import os
import platform
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
# Real hardware when this is an ARM64 machine.
EMULATOR = {} if platform.machine() in ("aarch64", "arm64") else {"arm64": ["qemu-aarch64"]}


def run(cmd, given=b""):
    p = subprocess.run(cmd, input=given, capture_output=True, timeout=300, cwd=ROOT)
    return p.returncode, p.stdout, p.stderr


def check(kreal, target, path, out, options=()):
    """'same', 'refused: reason' or what differs."""
    if os.path.exists(out):
        os.remove(out)
    # "# needs: --allow-fs" in a program gives it permissions; what FILE.in holds is its input
    first = open(path, encoding="utf-8").read().split("# needs: ")
    allow = first[1].split("\n")[0].split() if len(first) > 1 else []
    given = open(path + ".in", "rb").read() if os.path.exists(path + ".in") else b""
    code, _, err = run([kreal, "run", "--allow-fs", "native/build.kr", "--", path, "-o", out, "--target", target, *options, *allow])
    if code != 0 or not os.path.exists(out):
        text = err.decode(errors="replace").strip()
        ok = text.startswith("native: ") and "internal error" not in text
        kind = "refused" if ok else "COMPILER ERROR"
        return kind + ": " + text[:300]
    os.chmod(out, 0o755)
    vm = run([kreal, "run", *allow, path], given)
    native = run(EMULATOR.get(target, []) + [out], given)
    # `show` prints the time since the start
    vm, native = ([re.sub(rb"(?m)^\[\d+\.\d{3}ms\]", b"[time]", x) if type(x) is bytes else x for x in r] for r in (vm, native))
    names = ["exit code", "output", "error text"]
    diff = [n for n, a, b in zip(names, vm, native) if a != b]
    return "same" if not diff else "DIFFERENT " + ", ".join(diff)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kreal", required=True)
    ap.add_argument("--target", default="x64")
    ap.add_argument("--stress", action="store_true", help="collect at every allocation")
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("files", nargs="*")
    a = ap.parse_args()
    kreal = os.path.abspath(a.kreal)
    folder = os.path.join(HERE, "programs")
    files = [os.path.abspath(f) for f in a.files]
    files = files or [os.path.join(folder, f) for f in sorted(os.listdir(folder)) if f.endswith(".kr")]
    same = refused = bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        for f in files:
            r = check(kreal, a.target, f, os.path.join(tmp, "app"), ["--stress"] if a.stress else [])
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

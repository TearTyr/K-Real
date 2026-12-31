#!/usr/bin/env python3
"""Builds K-Real programs with native/build.kr and compares them with the VM:
output, error text and exit code.

  python3 native/tests/native.py --kreal target/release/kreal [--target arm64] [FILE.kr ...]

Without files: every program in native/tests/programs. A program that the
compiler refuses is listed with the reason; --strict counts it as a failure.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))


def run(cmd):
    p = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=300, cwd=ROOT)
    return p.returncode, p.stdout, p.stderr


def check(kreal, target, path, out, options=()):
    """'same', 'refused: reason' or what differs."""
    if os.path.exists(out):
        os.remove(out)
    code, _, err = run([kreal, "run", "--allow-fs", "native/build.kr", "--", path, "-o", out, "--target", target, *options])
    if code != 0 or not os.path.exists(out):
        text = err.decode(errors="replace").strip()
        ok = text.startswith("native: ") and "internal error" not in text
        kind = "refused" if ok else "COMPILER ERROR"
        return kind + ": " + text[:300]
    os.chmod(out, 0o755)
    vm = run([kreal, "run", path])
    native = run((["qemu-aarch64"] if target == "arm64" else []) + [out])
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

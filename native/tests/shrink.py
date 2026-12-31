#!/usr/bin/env python3
"""Makes a K-Real program that the native build gets wrong smaller, line by line.

  python3 native/tests/shrink.py --kreal target/release/kreal [--target arm64] [--stress] bad.kr
"""
import argparse
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import native  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kreal", required=True)
    ap.add_argument("--target", default="x64")
    ap.add_argument("--stress", action="store_true")
    ap.add_argument("file")
    a = ap.parse_args()
    kreal = os.path.abspath(a.kreal)
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "p.kr")

        def result(lines):
            with open(path, "w") as f:
                f.write("\n".join(lines) + "\n")
            if subprocess.run([kreal, "check", path], capture_output=True).returncode:
                return "bad program"
            try:
                return native.check_with_vm(kreal, a.target, path, os.path.join(tmp, "p"), ["--stress"] if a.stress else [])
            except subprocess.TimeoutExpired:
                return "too slow"

        lines = open(a.file).read().split("\n")
        want = result(lines)
        print("#", want)
        before = None
        while before != lines:
            before = lines[:]
            size = len(lines) // 2
            while size > 0:
                at = 0
                while at < len(lines):
                    less = lines[:at] + lines[at + size:]
                    if result(less) == want:
                        lines = less
                    else:
                        at += size
                size //= 2
            # take away a block, or only its head and its end
            i = 0
            while i < len(lines):
                pad = len(lines[i]) - len(lines[i].lstrip())
                j = i + 1
                while j < len(lines) and lines[j] != " " * pad + "end":
                    j += 1
                if lines[i].endswith(":") and j < len(lines):
                    for less in (lines[:i] + lines[j + 1:], lines[:i] + lines[i + 1:j] + lines[j + 1:]):
                        if result(less) == want:
                            lines = less
                            i -= 1
                            break
                i += 1
        print("\n".join(lines))


if __name__ == "__main__":
    main()

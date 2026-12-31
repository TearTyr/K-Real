#!/usr/bin/env python3
"""Compares native code with native/interp.kv on IR programs.

  check.py [--arch x64|arm64] [--kreal path] [--keep dir] files.ir ...
  check.py [--arch ...] --random FIRST COUNT

Only for testing: needs Python, and qemu-aarch64 for the other machine.
"""
import argparse
import json
import os
import platform
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import irgen  # noqa: E402


def kreal(a, script, args):
    return subprocess.run([a.kreal, "run", "--allow-fs", os.path.join(HERE, script), "--"] + args,
                          capture_output=True, text=True)


def runner(arch):
    if (arch == "arm64") == (platform.machine() == "aarch64"):
        return []
    return ["qemu-aarch64"]


def check(a, files):
    """Returns [(file, problem or None)]."""
    want = kreal(a, "irrun.kv", [a.arch] + files)
    lines = want.stdout.splitlines()
    if len(lines) != len(files):
        if len(files) == 1:
            return [(files[0], "interpreter: " + want.stderr[-300:])]
        return [x for f in files for x in check(a, [f])]
    args = [a.arch + ("/%d" % a.step if a.step else "")]
    for f in files:
        args += [f, f + ".out"]
    built = kreal(a, "irbuild.kv", args)
    if built.returncode != 0:
        if len(files) == 1:
            return [(files[0], "compiler: " + (built.stdout + built.stderr)[-600:])]
        return [x for f in files for x in check(a, [f])]
    out = []
    for f, line in zip(files, lines):
        w = json.loads(line)
        if "fault" in w:
            out.append((f, None if "fuel" in w["fault"] else "interpreter: " + w["fault"]))
            continue
        os.chmod(f + ".out", 0o755)
        try:
            r = subprocess.run(runner(a.arch) + [f + ".out"], capture_output=True, timeout=20)
        except subprocess.TimeoutExpired:
            out.append((f, "ran for too long"))
            continue
        got = r.stdout.decode("utf-8", "replace")
        problem = None
        if r.returncode != w["code"]:
            problem = "exit code %d, expected %d" % (r.returncode, w["code"])
        if got != w["out"]:
            g, e = got.splitlines(), w["out"].splitlines()
            k = next((i for i, (x, y) in enumerate(zip(g, e)) if x != y), min(len(g), len(e)))
            problem = "%s; line %d of %d/%d: %s, expected %s" % (
                problem, k + 1, len(g), len(e), g[k:k + 1], e[k:k + 1])
        out.append((f, problem))
    return out


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--arch", default="x64")
    p.add_argument("--kreal", default=os.path.join(HERE, "../../target/release/kreal"))
    p.add_argument("--step", type=int, help="use only every STEP-th register")
    p.add_argument("--keep", help="directory for the programs")
    p.add_argument("--random", nargs=2, type=int, metavar=("FIRST", "COUNT"))
    p.add_argument("files", nargs="*")
    a = p.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        where = a.keep or tmp
        os.makedirs(where, exist_ok=True)
        files = []
        for f in a.files:
            # Programs name the system calls they need: @WRITE and @EXIT.
            t = open(f).read()
            t = t.replace("@WRITE", "1" if a.arch == "x64" else "64").replace("@EXIT", "231" if a.arch == "x64" else "94")
            files.append(os.path.join(where, os.path.basename(f)))
            open(files[-1], "w").write(t)
        if a.random:
            for s in range(a.random[0], a.random[0] + a.random[1]):
                files.append(os.path.join(where, "r%d.ir" % s))
                open(files[-1], "w").write(irgen.gen(s, a.arch))
        groups = [files[i:i + 10] for i in range(0, len(files), 10)]
        bad = 0
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            for res in pool.map(lambda g: check(a, g), groups):
                for f, problem in res:
                    if problem:
                        bad += 1
                        print("%s: %s" % (os.path.basename(f), problem))
        print("%d programs, %d failed" % (len(files), bad))
        return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

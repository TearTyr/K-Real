#!/usr/bin/env python3
"""Differential fuzzer: the Rust front end against the self-hosted one.

For each seeded program the token dump, the AST dump and the `.gec` bytes must
match, and both compilers must accept or reject it together. Accepted programs
also run from source and from `.gec`, and on each `--also` build (for example
one with `--features gc-stress`), with identical results. A mismatch is
shrunk to a small program before it is printed (the idea, and the ddmin step,
come from Blood's tools/diff-fuzz).

Usage: python3 benchmarks/crossfuzz.py --bin ./target/release/kreal [--count 300] [--seed 1]
       [--also OTHER_BINARY]
"""
import argparse
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ATOMS = ["1", "0", "-3", "2.5", "9223372036854775807", "true", "false", "none", '"a"', '""', '"b"',
         '"x{a}y"', '"{a + 1}"', '"\\n\\t\\""', "a", "b", "xs", "m", "[1, 2]", "{k: 1}", "{}", "[]"]
BINOPS = ["+", "-", "*", "/", "%", "^", "==", "!=", "<", ">", "<=", ">=", "and", "or", "in"]
NOISE = ["(", ")", "[", "]", "{", "}", ":", ",", ".", "=", "+=", "end", "when", "if", "else", "for", "each",
         "in", "match", "->", "default", "model", "use", "const", "try", "catch", "not", "is", "none", "assert",
         "test", "#", '"', "'", "\\", "1.", ".5", "1e5", "@", "$", "?", "é", "\t", "return", "break",
         "defer", "raise", "comptime", "needs", "fails", "provide", "example"]


def expr(rng, depth=0):
    if depth > 3 or rng.random() < 0.45:
        return rng.choice(ATOMS)
    kind = rng.randrange(10)
    sub = lambda: expr(rng, depth + 1)
    if kind == 0:
        return f"({sub()})"
    if kind == 1:
        return f"({rng.choice(['-', 'not '])}{sub()})"
    if kind == 2:
        return f"{sub()}[{sub()}]"
    if kind == 3:
        return f"{sub()}.{rng.choice(['len()', 'x', 'add(1)', 'upper()', 'map(f)'])}"
    if kind == 4:
        return f"f({sub()}{', b: ' + sub() if rng.random() < 0.3 else ''})"
    if kind == 5:
        return f"[{sub()}, {sub()}]"
    if kind == 6:
        return f"{{k: {sub()}, \"j\": {sub()}}}"
    if kind == 7:
        return f"({sub()} is {rng.choice(['none', 'not none'])})"
    if kind == 8:
        if rng.random() < 0.2:
            return rng.choice(["comptime 9223372036854775807 + 1", "comptime 1 % 0", "comptime 1 + a"])
        return f"comptime {rng.randint(0, 99)} {rng.choice(['+', '-', '*', '%'])} {rng.randint(1, 20)}"
    return f"{sub()} {rng.choice(BINOPS)} {sub()}"


def block(rng, depth, pad):
    return "".join(stmt(rng, depth + 1, pad + "    ") for _ in range(rng.randint(1, 3)))


def caps_clause(rng, word, choices):
    if rng.random() >= 0.4:
        return ""
    picks = rng.sample(choices, rng.randint(0, min(2, len(choices))))
    return f" {word} {{{', '.join(picks)}}}"


def stmt(rng, depth, pad):
    e = lambda: expr(rng)
    v = rng.choice(["a", "b", "c", "xs", "m"])
    kind = rng.randrange(8 if depth > 2 else 23)
    if kind in (16, 21) and depth:
        kind = 0  # `test` and `example` are top level only
    if kind == 0:
        return f"{pad}{v} = {e()}\n"
    if kind == 1:
        return f"{pad}{rng.choice(['print', 'show'])} {e()}\n"
    if kind == 2:
        return f"{pad}{v} {rng.choice(['+=', '-=', '*=', '/='])} {e()}\n"
    if kind == 3:
        return f"{pad}{v}[{e()}] = {e()}\n"
    if kind == 4:
        return f"{pad}{v}.field {rng.choice(['=', '+='])} {e()}\n"
    if kind == 5:
        return f"{pad}{e()}\n"
    if kind == 6:
        return f"{pad}return {e()}\n" if rng.random() < 0.7 else f"{pad}return\n"
    if kind == 7:
        return f"{pad}assert {e()}{', ' + e() if rng.random() < 0.5 else ''}\n"
    if kind == 8:
        other = f"{pad}elseif {e()}:\n{block(rng, depth, pad)}" if rng.random() < 0.4 else ""
        last = f"{pad}else:\n{block(rng, depth, pad)}" if rng.random() < 0.5 else ""
        return f"{pad}if {e()}:\n{block(rng, depth, pad)}{other}{last}{pad}end\n"
    if kind == 9:
        jump = f"{pad}    {rng.choice(['break', 'continue'])}\n" if rng.random() < 0.3 else ""
        head = rng.choice([f"while {e()}:", f"repeat {e()} times:", f"for each {v} in {e()}:"])
        return f"{pad}{head}\n{block(rng, depth, pad)}{jump}{pad}end\n"
    if kind == 10:
        name = rng.choice(["f", "g", "h"])
        params = rng.choice(["", "p", "p, q", f"p, q = {e()}"])
        clauses = caps_clause(rng, "needs", ["fs", "io", "clock", "env", "rand", "dom"])
        clauses += caps_clause(rng, "fails", ["bad", "worse"])
        return f"{pad}when {name}({params}){clauses}:\n{block(rng, depth, pad)}{pad}end\n"
    if kind == 11:
        method = f"{pad}    when bump(p):\n{pad}        self.n += p\n{pad}    end\n"
        return f"{pad}model M{rng.randrange(3)}:\n{pad}    n = {e()}\n{pad}    k\n{method}{pad}end\n"
    if kind == 12:
        return f"{pad}try:\n{block(rng, depth, pad)}{pad}catch err:\n{block(rng, depth, pad)}{pad}end\n"
    if kind == 13:
        arms = "".join(f"{pad}    {rng.choice(ATOMS)} -> print {e()}\n" for _ in range(rng.randint(1, 3)))
        return f"{pad}match {e()}:\n{arms}{pad}    default -> print 0\n{pad}end\n"
    if kind == 14:
        return f"{pad}const K{rng.randrange(3)} = {e()}\n"
    if kind == 15:
        return f"{pad}{rng.choice(['use math', 'use sys.fs', 'use json', 'use bit', 'use random'])}\n"
    if kind == 16:
        provide = caps_clause(rng, "provide", ["fs", "clock"])
        return f"{pad}test \"t\"{provide}:\n{block(rng, depth, pad)}{pad}end\n"
    if kind == 17:
        return f"{pad}{v} = when(p):\n{block(rng, depth, pad)}{pad}end\n"
    if kind == 18:
        if rng.random() < 0.5:
            return f"{pad}defer {rng.choice(['print', 'show'])} {e()}\n"
        return f"{pad}defer:\n{pad}    print {e()}\n{pad}    {v} = {e()}\n{pad}end\n"
    if kind == 19:
        return f"{pad}raise {rng.choice(['\"bad: x\"', '\"bad: {a}\"', 'a', '\"plain\"'])}\n"
    if kind == 20:
        name = rng.choice(["defer", "raise", "comptime", "example"])
        return f"{pad}{name} = {e()}\n{pad}print {name}\n"
    if kind == 21:
        sample = rng.choice(["1 == 1", "not false", "[1, 2] == [1, 2]", "a == a", "true"])
        return f"{pad}example {sample}\n"
    return f"{pad}# note {e()}\n"


def mutate(rng, src):
    for _ in range(rng.randint(1, 3)):
        pos = rng.randrange(len(src) + 1)
        choice = rng.randrange(3)
        if choice == 0:
            src = src[:pos] + rng.choice(NOISE) + src[pos:]
        elif choice == 1:
            src = src[:pos] + src[pos + rng.randint(1, 6):]
        else:
            lines = src.splitlines(keepends=True)
            if lines:
                del lines[rng.randrange(len(lines))]
            src = "".join(lines)
    return src


def program(seed):
    rng = random.Random(seed)
    head = "a = 1\nb = 2\nxs = [1]\nm = {k: 1}\nwhen f(p, q = 1):\n    return p\nend\n"
    guard = rng.random() < 0.5  # keep running past runtime errors

    def top():
        kind_is_decl = rng.random() < 0.25
        if not guard or kind_is_decl:
            return stmt(rng, 0, "")
        return f"try:\n{stmt(rng, 1, '    ')}catch err:\n    print err\nend\n"

    src = head + "".join(top() for _ in range(rng.randint(1, 6)))
    return mutate(rng, src) if rng.random() < 0.4 else src


class Harness:
    def __init__(self, binary, tmp, also=()):
        self.bin = str(Path(binary).resolve())
        self.also = [str(Path(other).resolve()) for other in also]
        self.tmp = Path(tmp)
        self.compiler = self.tmp / "build.gec"
        subprocess.run([self.bin, "build", str(ROOT / "compiler/build.kr"), "-o", str(self.compiler)],
                       check=True, capture_output=True)

    def execute(self, binary, target):
        code, out, err = self.run("run", "--fuel", "3000", str(target), binary=binary)
        # `show` prints elapsed time, which differs from run to run.
        return code, re.sub(rb"\[[0-9.]+ms\] ", b"", out), err

    def run(self, *args, binary=None):
        try:
            p = subprocess.run([binary or self.bin, *args], capture_output=True, timeout=20, cwd=ROOT)
        except subprocess.TimeoutExpired:
            return -999, b"", b"timeout"
        return p.returncode, p.stdout, p.stderr

    def mismatch(self, src):
        """A short description of the first difference, or None."""
        path, one, two = self.tmp / "case.kr", self.tmp / "rust.gec", self.tmp / "self.gec"
        path.write_text(src, encoding="utf-8", newline="\n")
        for flag, script in (("--tokens", "compiler/dump_tokens.kr"), ("--ast", "compiler/dump_ast.kr")):
            a = self.run("dump", flag, str(path))
            b = self.run("run", "--allow-fs", script, "--", str(path))
            if a[0] not in (0, 1) or b[0] != 0:
                return f"crash in {flag}: {a[0]} / {b[0]} {b[2][:160]!r}"
            if a[0] == 0 and a[1] != b[1]:
                return f"output of {flag} differs"
            if a[0] == 1:
                # The K-Real dump scripts print the error and exit 0.
                want, got = a[2].decode().strip(), b[1].decode().strip()
                if want != got:
                    return f"error from {flag} differs: rust {want!r} / self {got!r}"
                return None
        for f in (one, two):
            f.unlink(missing_ok=True)
        a = self.run("build", str(path), "-o", str(one))
        b = self.run("run", "--allow-fs", str(self.compiler), "--", str(path), "-o", str(two))
        if a[0] not in (0, 1) or b[0] not in (0, 1):
            return f"crash in build: {a[0]} / {b[0]}"
        if (a[0] == 0) != (b[0] == 0):
            return f"accept differs in build: rust={a[0]} self={b[0]} :: {a[2][:160]!r} / {b[2][:160]!r}"
        if a[0] == 0 and one.read_bytes() != two.read_bytes():
            return "gec bytes differ"
        if a[0] == 1:
            want = a[2].decode().strip().splitlines()[0]
            if want not in b[2].decode():
                return f"message from build differs: rust {want!r} / self {b[2][:200]!r}"
        if a[0] == 0:
            ck = self.run("check", str(path))
            if ck[0] not in (0, 1):
                return f"crash in check: {ck[0]} {ck[2][:200]!r}"
            base = self.execute(self.bin, path)
            if base[0] not in (0, 1):
                return f"crash in run: {base[0]} {base[2][:200]!r}"
            modes = [("gec", self.bin, one)]
            modes += [(f"build {i}", other, path) for i, other in enumerate(self.also)]
            for name, binary, target in modes:
                got = self.execute(binary, target)
                # A .gec keeps lines and columns but not the source text in errors.
                if got[:2] != base[:2] or (name != "gec" and got[2] != base[2]):
                    return f"run differs ({name}): {base!r:.200} / {got!r:.200}"
        return None


def kind_of(text):
    return text.split(":")[0]


def shrink(harness, src, found, budget=200):
    lines = src.splitlines(keepends=True)
    size = max(len(lines) // 2, 1)
    while budget > 0:
        i, removed = 0, False
        while i < len(lines) and budget > 0:
            candidate = lines[:i] + lines[i + size:]
            budget -= 1
            got = harness.mismatch("".join(candidate))
            if got and kind_of(got) == kind_of(found):
                lines, removed = candidate, True
            else:
                i += size
        if not removed:
            if size == 1:
                break
            size = max(size // 2, 1)
    return "".join(lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--count", type=int, default=300)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--max-reports", type=int, default=3)
    ap.add_argument("--also", action="append", default=[])
    args = ap.parse_args()
    reports = []
    with tempfile.TemporaryDirectory() as tmp:
        harness = Harness(args.bin, tmp, args.also)
        for seed in range(args.seed, args.seed + args.count):
            src = program(seed)
            found = harness.mismatch(src)
            if found:
                reports.append(kind_of(found))
                print(f"--- seed {seed}: {found}\n{shrink(harness, src, found)}---", flush=True)
                if len(reports) >= args.max_reports:
                    break
    print(f"crossfuzz: {args.count} programs from seed {args.seed}, {len(reports)} mismatches")
    return 1 if reports else 0


if __name__ == "__main__":
    raise SystemExit(main())

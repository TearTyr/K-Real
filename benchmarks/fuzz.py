#!/usr/bin/env python3
"""Fixed-budget seeded mutation fuzzer for K-Real source and .gec inputs.

Fails only on crashes (signals / exit codes outside 0..=1) or timeouts.
Usage: python3 benchmarks/fuzz.py --bin ./target/release/kreal [--count 400] [--seed 42]
"""
import argparse
import random
import subprocess
import sys
import tempfile
from pathlib import Path

SEEDS = [
    "x = 1 + 2\nprint x\n",
    "when f(a, b = 1):\n    return a + b\nend\nprint f(2)\n",
    "model M:\n    x = 1\n    when inc(): self.x += 1 end\nend\nM().inc()\n",
    "for each i in range(5):\n    if i == 2: continue end\n    print i\nend\n",
    "try:\n    print 1 / 0\ncatch e:\n    print e\nend\n",
    "use bit\nprint bit.band(bit.shl(1, 5), 255)\n",
    "use json\nprint json.stringify({ a: [1, 2, true, none] })\n",
    "const D = comptime 60 * 60\nprint D\n",
    "when f(x):\n    defer print x\n    if x < 0: raise \"neg: {x}\" end\n    return x\nend\ntry:\n    f(-1)\ncatch e:\n    print e\nend\n",
    "use sys.fs\nwhen rd(p) needs {fs} fails {missing}:\n    if not fs.exists(p): raise \"missing: {p}\" end\n    return fs.read(p)\nend\n",
    "use sys.fs\ntest \"t\" provide {fs, clock}:\n    fs.write(\"a\", \"1\")\n    assert fs.read(\"a\") == \"1\"\nend\n",
    "when dbl(x):\n    return x * 2\nend\nexample dbl(2) == 4\n",
]
FRAGMENTS = [
    "\n", ":", "end", "(", ")", "[", "]", "{", "}", "\"", "'", "\\", "{x}",
    "1", "-9223372036854775808", "9223372036854775808", "0.0", "1e9",
    "+", "-", "*", "/", "%", "^", "==", "!=", "<=", "is none", "and", "or",
    "const ", "model ", "when ", "return ", "if ", "match ", "break", "continue",
    "use sys.fs", "assert false", "test \"t\":", "é✓", "\0",
    "defer ", "defer:\n", "raise ", "comptime ", "needs {} ", "fails {bad} ", "provide {fs} ", "example ",
]


def mutate_src(rng):
    buf = rng.choice(SEEDS)
    for _ in range(rng.randint(1, 6)):
        op = rng.randrange(3)
        pos = rng.randint(0, len(buf))
        if op == 0:
            buf = buf[:pos] + rng.choice(FRAGMENTS) + buf[pos:]
        elif op == 1 and len(buf) > 1:
            end = min(len(buf), pos + rng.randint(1, 8))
            buf = buf[:pos] + buf[end:]
        else:
            frag = rng.choice(FRAGMENTS)
            buf = buf[:pos] + frag + buf[pos + len(frag) :]
    return buf[:4096]


def run_case(binary, args, timeout=3):
    try:
        proc = subprocess.run(
            [binary, *args], capture_output=True, timeout=timeout
        )
    except subprocess.TimeoutExpired:
        return "TIMEOUT"
    if proc.returncode < 0 or proc.returncode > 1:
        return f"CRASH({proc.returncode})"
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--count", type=int, default=400)
    ap.add_argument("--seed", type=int, default=20261227)
    args = ap.parse_args()
    rng = random.Random(args.seed)

    with tempfile.TemporaryDirectory() as tmp:
        kr_path = Path(tmp, "fuzz.kr")
        gec_base = Path(tmp, "base.gec")
        gec_bad = Path(tmp, "bad.gec")
        kr_path.write_text(SEEDS[0], encoding="utf-8", newline="\n")
        subprocess.run([args.bin, "build", str(kr_path), "-o", str(gec_base)], check=True)
        raw_gec = gec_base.read_bytes()

        for i in range(args.count):
            if i % 4 == 0:
                data = bytearray(raw_gec)
                for _ in range(rng.randint(1, 4)):
                    idx = rng.randrange(len(data))
                    data[idx] ^= rng.randint(1, 255)
                if rng.random() < 0.2:
                    data = data[: rng.randint(0, len(data))]
                gec_bad.write_bytes(data)
                bad = run_case(args.bin, ["run", "--fuel", "2000", str(gec_bad)])
                if bad:
                    print(f"GEC {bad} at case {i} (seed={args.seed})", file=sys.stderr)
                    return 1
            else:
                src = mutate_src(rng)
                kr_path.write_bytes(src.encode("utf-8", errors="replace"))
                bad = run_case(args.bin, ["run", "--fuel", "2000", str(kr_path)])
                if bad:
                    print(f"SRC {bad} at case {i} (seed={args.seed}):\n{src}", file=sys.stderr)
                    return 1
                if i % 4 == 2:
                    bad = run_case(args.bin, ["check", str(kr_path)])
                    if bad:
                        print(f"CHECK {bad} at case {i} (seed={args.seed}):\n{src}", file=sys.stderr)
                        return 1
    print(f"Fuzzed {args.count} cases (seed={args.seed}): 0 crashes, 0 timeouts")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Run random K-Real programs on two builds and report any difference.

Usage: python3 benchmarks/difftest.py OLD_BINARY NEW_BINARY [COUNT]
"""
import random
import subprocess
import sys
import tempfile
from pathlib import Path


def val(): return random.choice(['0','1','7','-3','9223372036854775807','-9223372036854775808','0.5','-0.0','2.0','179000000000000000000.0','num("nan")','"a"','""','none','true','[1]','x','y','z'])
def expr():
    return random.choice([val, lambda: f"{val()} {random.choice(['+','-','*','/','%','<','>','<=','>=','==','!='])} {val()}"])()
def stmt(d):
    r=random.randrange(17 if d<3 else 7); v=random.choice('xyz'); p='    '*(d+1)
    body=lambda: "".join(p+'    '+stmt(d+1)+'\n' for _ in range(random.randint(1,3)))
    if r==0: return f"{v} = {expr()}"
    if r==1: return f"print {v}"
    if r==2: return f"xs.{random.choice(['add('+val()+')','pop()','reverse()','clear()'])}"
    if r==3: return f"{v} = o.get({val()})"
    if r==4: return f"{v} = f({expr()})"
    if r==5: return f"xs[{random.randint(0,3)}] = {val()}"
    if r==6: return f"{v} = len(xs)"
    if r==7: return f"if {expr()}:\n{body()}{p}else:\n{body()}{p}end"
    if r==8: return f"for each {v} in xs:\n{body()}{p}end" if d<2 else f"print xs"
    if r==9: return f"try:\n{body()}{p}catch err:\n{p}    print err\n{p}end"
    if r==10: return f"repeat 3 times:\n{body()}{p}end"
    if r==11: return f"o.bump({val()})"
    if r==12: return f"{v} = g({expr()})"
    if r==13: return f"for each i in range(3):\n{body()}{p}end"
    if r==14: return f"defer print {v}\n{p}{stmt(d+1)}"
    if r==15: return f"raise \"err: {{{v}}}\""
    return f"{v} = comptime {random.randint(0, 99)} {random.choice(['+', '-', '*', '%'])} {random.randint(1, 17)}"
head='''model M:
    n = 0
    when get(k):
        return k
    end
    when bump(k):
        self.n += 1
        return g(k)
    end
end
when f(a):
    return a
end
when g(a):
    if a < 1.5:
        return f(a)
    end
    return a
end
'''


def program(seed):
    random.seed(seed)
    body = "".join(
        f"try:\n    {stmt(1)}\ncatch err:\n    print err\nend\n" for _ in range(20)
    )
    setup = "x = 1\ny = 2.5\nz = 3\nxs = [1, 2, 3]\no = M()\n"
    return head + setup + body + "print x\nprint y\nprint z\nprint xs\nprint o.n\n"


NUMBERS = ["0", "1", "7", "-3", "100000", "9223372036854775807", "-9223372036854775808", "2.5"]
OTHERS = ['"a"', '""', "none", "true", "[1]"]


def loop_program(seed):
    """Loops over globals and constants: the shapes `src/fuse.rs` combines."""
    rng = random.Random(seed)

    def pick():
        return rng.choice(NUMBERS if rng.random() < 0.85 else OTHERS)

    def line(indent):
        v, w = rng.choice("abc"), rng.choice("abcK" if rng.random() < 0.95 else "q")
        op = rng.choice(["+", "-", "*", "%", "==", "<"])
        return indent + rng.choice(
            [
                f"{v} = {w} {op} {pick()}",
                f"{v} += 1",
                f"{v} += {rng.choice(NUMBERS)}",
                f"{v} = {w} + {rng.choice('abcK')}",
                f"print {w} {op} {pick()}",
                f"K += 1",
                f"{v} = {pick()}",
                f"if {w} < {pick()}:\n{indent}    print {w}\n{indent}end",
            ]
        )

    head = "".join(f"{name} = {pick()}\n" for name in "abc") + f"const K = {pick()}\n"
    parts = []
    for n in range(4):
        body = "\n".join(line("            ") for _ in range(rng.randint(2, 5)))
        inner = f"    i = 0\n    while i < 4:\n        i += 1\n        try:\n{body}\n        catch err:\n            print err\n        end\n    end\n"
        if rng.random() < 0.5:
            parts.append(inner.replace("\n    ", "\n").lstrip())
        else:
            parts.append(f"when f{n}():\n    a = {pick()}\n    b = {pick()}\n{inner}end\nf{n}()\n")
    tail = "print a\nprint b\nprint c\n"
    if rng.random() < 0.3:
        tail += rng.choice(["print a % 0\n", "a += 9223372036854775807\n", "K += 1\n", "print q + 1\n"])
    return head + "".join(parts) + tail


def main():
    old, new = sys.argv[1:3]
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 5000
    bad = failed = 0
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp, "case.kr")
        for seed in range(count):
            make = loop_program if seed % 2 else program
            path.write_text(make(seed), encoding="utf-8", newline="\n")
            fuel = ["--fuel", "20000"] if seed % 5 == 0 else []
            results = [
                subprocess.run(
                    [binary, "run", *fuel, str(path)], capture_output=True, timeout=10
                )
                for binary in (old, new)
            ]
            failed += results[0].returncode != 0
            first, second = [(r.returncode, r.stdout, r.stderr) for r in results]
            if first != second:
                bad += 1
                print(f"DIFF seed {seed}\n{make(seed)}")
                if bad > 3:
                    break
    print(f"{count} programs, {failed} ending in a runtime error, {bad} differences")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()

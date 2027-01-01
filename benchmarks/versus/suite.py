#!/usr/bin/env python3
"""The programs of benchmarks/suite in both builds of Kravo against this Python, as a Markdown table.

    python3 benchmarks/versus/suite.py [KRAVO] [NAME]...

CPU time in ms for one round of a program. They are short, so each one does its work again and again in one process
until it has run for about LONG ms, in Kravo and in Python. So neither the start nor the first touch of memory counts
for much. The least of RUNS runs is taken. About a minute.
"""
import math
import os
import resource
import subprocess
import sys
import tempfile

SUITE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "suite")
LONG = 60
RUNS = 5


def cpu(command):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    subprocess.run(command, stdout=subprocess.DEVNULL, check=True)
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    return (after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime) * 1000


def rounds_for(ms):
    return max(1, math.ceil(LONG / max(ms, 0.05)))


def repeated(source, rounds):
    """The program with everything but its `use` lines, functions and models done `rounds` times."""
    head, work, inside = [], [], False
    for line in source.splitlines():
        if inside:
            head.append(line)
            inside = line != "end"
        elif line.startswith("use "):
            head.append(line)
        elif line.startswith(("when ", "to ", "model ")):
            head.append(line)
            inside = not line.endswith(" end")
        elif line and not line.startswith("#"):
            work.append("    " + line)
    return "\n".join(head + ["repeat %d times:" % rounds] + work + ["end", ""])


def kravo_time(kravo, folder, name, option):
    with open(os.path.join(SUITE, name + ".kv"), encoding="utf-8") as f:
        source = f.read()

    def program(rounds):
        path = os.path.join(folder, "p.kv")
        with open(path, "w", encoding="utf-8") as f:
            f.write(repeated(source, rounds))
        out = os.path.join(folder, "p")
        subprocess.run([kravo, "build", path, "-o", out] + option, stdout=subprocess.DEVNULL, check=True)
        return out

    rounds = rounds_for(cpu([program(1)]))
    out = program(rounds)
    return min(cpu([out]) for _ in range(RUNS)) / rounds


# What the Python process does with a file: it only measures the program.
INSIDE = """
import io, sys, time
source = compile(open(sys.argv[1]).read(), sys.argv[1], "exec")
out = sys.stdout
def spend(rounds):
    sys.stdout = io.StringIO()
    before = time.process_time()
    for _ in range(rounds): exec(source, {"__name__": "__main__"})
    return (time.process_time() - before) * 1000
rounds = max(3, int(int(sys.argv[2]) / max(spend(1), 0.05)))
least = min(spend(rounds) for _ in range(int(sys.argv[3]))) / rounds
sys.stdout = out
print(least)
"""


def python_time(name):
    source = os.path.join(SUITE, name + ".py")
    done = subprocess.run([sys.executable, "-c", INSIDE, source, str(LONG), str(RUNS)], stdout=subprocess.PIPE, check=True)
    return float(done.stdout)


def main():
    kravo = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "./kravo")
    names = sys.argv[2:] or sorted(f[:-3] for f in os.listdir(SUITE) if f.endswith(".py") and f != "startup.py")
    print("| Program | Best build | Quick build | Python %d.%d | Best | Quick |" % sys.version_info[:2])
    print("|---|---:|---:|---:|---:|---:|")
    ratios = [[], []]
    with tempfile.TemporaryDirectory() as folder:
        for name in names:
            times = [kravo_time(kravo, folder, name, option) for option in ([], ["--quick"])]
            other = python_time(name)
            for i in range(2):
                ratios[i].append(other / times[i])
            print("| `%s` | %.2f | %.2f | %.1f | %.1fx | %.1fx |" % (name, times[0], times[1], other, ratios[0][-1], ratios[1][-1]), flush=True)
    mean = [math.exp(sum(map(math.log, r)) / len(r)) for r in ratios]
    print("| **Mean** | | | | **%.1fx** | **%.1fx** |" % tuple(mean))


main()

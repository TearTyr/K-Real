#!/usr/bin/env python3
"""The programs of benchmarks/suite in both builds of Kravo against this Python, as a Markdown table.

    python3 benchmarks/versus/suite.py [KRAVO] [NAME]...

Least CPU time in ms. Kravo's programs are measured from start to end. Python runs each program ten times in one
process and measures only the program, so what it needs to start does not count. About half a minute.
"""
import math
import os
import resource
import subprocess
import sys
import tempfile

SUITE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "suite")


def cpu(command, runs):
    least = math.inf
    for _ in range(runs):
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        subprocess.run(command, stdout=subprocess.DEVNULL, check=True)
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        least = min(least, after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime)
    return least * 1000


# What the Python process does: FILE, and how often.
INSIDE = """
import io, sys, time
source = compile(open(sys.argv[1]).read(), sys.argv[1], "exec")
least, out = 1e9, sys.stdout
for _ in range(int(sys.argv[2])):
    sys.stdout = io.StringIO()
    before = time.process_time()
    exec(source, {"__name__": "__main__"})
    least = min(least, time.process_time() - before)
sys.stdout = out
print(least * 1000)
"""


def python(source, runs):
    return float(subprocess.run([sys.executable, "-c", INSIDE, source, str(runs)], stdout=subprocess.PIPE, check=True).stdout)


def main():
    kravo = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "./kravo")
    names = sys.argv[2:] or sorted(f[:-3] for f in os.listdir(SUITE) if f.endswith(".py") and f != "startup.py")
    print("| Program | Best build | Quick build | Python %d.%d | Best | Quick |" % sys.version_info[:2])
    print("|---|---:|---:|---:|---:|---:|")
    ratios = [[], []]
    with tempfile.TemporaryDirectory() as folder:
        for name in names:
            source = os.path.join(SUITE, name)
            times = []
            for i, option in enumerate([[], ["--quick"]]):
                out = os.path.join(folder, name + str(i))
                subprocess.run([kravo, "build", source + ".kv", "-o", out] + option, stdout=subprocess.DEVNULL, check=True)
                times.append(cpu([out], 30))
            other = python(source + ".py", 10)
            for i in range(2):
                ratios[i].append(other / times[i])
            print("| `%s` | %.2f | %.2f | %.1f | %.1fx | %.1fx |" % (name, times[0], times[1], other, ratios[0][-1], ratios[1][-1]))
    mean = [math.exp(sum(map(math.log, r)) / len(r)) for r in ratios]
    print("| **Mean** | | | | **%.1fx** | **%.1fx** |" % tuple(mean))


main()

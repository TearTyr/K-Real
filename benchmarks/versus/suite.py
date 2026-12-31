#!/usr/bin/env python3
"""The programs of benchmarks/suite in both builds of Kravo against this Python, as a Markdown table.

    python3 benchmarks/versus/suite.py [KRAVO] [NAME]...

Least CPU time in ms. The time that Python itself needs to start is taken off its programs. About half a minute.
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


def main():
    kravo = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "./kravo")
    names = sys.argv[2:] or sorted(f[:-3] for f in os.listdir(SUITE) if f.endswith(".py") and f != "startup.py")
    start = cpu([sys.executable, "-c", "print(1)"], 9)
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
                times.append(cpu([out], 7))
            python = cpu([sys.executable, source + ".py"], 3) - start
            for i in range(2):
                ratios[i].append(python / times[i])
            print("| `%s` | %.2f | %.2f | %.1f | %.1fx | %.1fx |" % (name, times[0], times[1], python, ratios[0][-1], ratios[1][-1]))
    mean = [math.exp(sum(map(math.log, r)) / len(r)) for r in ratios]
    print("| **Mean** | | | | **%.1fx** | **%.1fx** |" % tuple(mean))


main()

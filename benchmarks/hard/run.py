#!/usr/bin/env python3
"""Hard programs in Kravo, Rust and Python, as a Markdown table. The same steps in all three.

    python3 benchmarks/hard/run.py [KRAVO] [PROGRAM]...

Needs rustc. Seconds of CPU time, the least of three runs (one for Python), with the start of the program.
Exit code 1 if two languages do not print the same. About half a minute. Memory: benchmarks/versus/memory.sh.
"""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = {"fannkuch": "10", "spectral_norm": "1000", "binary_trees": "17"}


def run(command, times):
    least, out = 1e9, None
    for _ in range(times):
        child = subprocess.Popen(command, stdout=subprocess.PIPE)
        out = child.stdout.read()
        _, status, used = os.wait4(child.pid, 0)
        if status != 0:
            sys.exit("%s ended with status %d" % (command, status))
        least = min(least, used.ru_utime + used.ru_stime)
    return least, out


def main():
    kravo = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "./kravo")
    good = True
    print("| Program | Size | Kravo, best build | Kravo, quick build | Rust `-O3` | Python %d.%d | Best against Rust | Best against Python |" % sys.version_info[:2])
    print("|---|---:|---:|---:|---:|---:|---:|---:|")
    with tempfile.TemporaryDirectory() as folder:
        for name in sys.argv[2:] or SIZES:
            source, size = os.path.join(HERE, name), SIZES[name]
            out = [os.path.join(folder, name + end) for end in (".best", ".quick", ".rust")]
            for command in (
                [kravo, "build", source + ".kv", "-o", out[0], "--allow-env"],
                [kravo, "build", "--quick", source + ".kv", "-o", out[1], "--allow-env"],
                ["rustc", "-C", "opt-level=3", "-o", out[2], source + ".rs"],
            ):
                subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
            results = [run([o, size], 3) for o in out] + [run([sys.executable, source + ".py", size], 1)]
            if len({r[1] for r in results}) != 1:
                good = False
                print("%s: the languages do not print the same" % name, file=sys.stderr)
            best, rust, python = results[0][0], results[2][0], results[3][0]
            against = "%.1fx slower" % (best / rust) if best > rust else "%.1fx faster" % (rust / best)
            cells = " | ".join("%.2f s" % r[0] for r in results)
            print("| `%s` | %s | %s | %s | %.0fx faster |" % (name, size, cells, against, python / best), flush=True)
    sys.exit(0 if good else 1)


main()

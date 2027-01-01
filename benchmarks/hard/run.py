#!/usr/bin/env python3
"""Hard programs in Kravo, Rust, Go, JavaScript and Python, as a Markdown table. The same steps in all.

    python3 benchmarks/hard/run.py [KRAVO] [PROGRAM]...

Needs rustc, go and node. Seconds of CPU time, the least of three runs (one for Python), with the start of
the program. Exit code 1 if two languages do not print the same. Memory: benchmarks/versus/memory.sh.
"""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = {
    "fannkuch": "10", "spectral_norm": "1000", "mandelbrot": "1200", "pi_digits": "8000",
    "binary_trees": "17", "k_nucleotide": "1000000", "reverse_complement": "5000000", "word_count": "2000000",
    "json_text": "100000", "messages": "2000000", "collisions": "1000", "number_puzzle": "50000", "circles": "1000000",
}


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
    print("| Program | Size | Kravo, best build | Kravo, quick build | Rust `-O3` | Go | Node | Python %d.%d | Best against Rust |" % sys.version_info[:2])
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    with tempfile.TemporaryDirectory() as folder:
        for name in sys.argv[2:] or SIZES:
            source, size = os.path.join(HERE, name), SIZES[name]
            out = [os.path.join(folder, name + end) for end in (".best", ".quick", ".rust", ".go")]
            for command in (
                [kravo, "build", source + ".kv", "-o", out[0], "--allow-env"],
                [kravo, "build", "--quick", source + ".kv", "-o", out[1], "--allow-env"],
                ["rustc", "-C", "opt-level=3", "-o", out[2], source + ".rs"],
                ["go", "build", "-o", out[3], source + ".go"],
            ):
                subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
            results = [run([o, size], 3) for o in out]
            results += [run(["node", source + ".js", size], 3), run([sys.executable, source + ".py", size], 1)]
            if len({r[1] for r in results}) != 1:
                good = False
                print("%s: the languages do not print the same" % name, file=sys.stderr)
            best, rust = results[0][0], results[2][0]
            against = "%.1fx slower" % (best / rust) if best > rust else "%.1fx faster" % (rust / best)
            cells = " | ".join("%.2f s" % r[0] for r in results)
            print("| `%s` | %s | %s | %s |" % (name, size, cells, against), flush=True)
    sys.exit(0 if good else 1)


main()

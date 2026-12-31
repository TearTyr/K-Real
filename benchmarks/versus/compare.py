"""Builds, checks and times the programs in this directory. Run it through run.sh."""

import argparse
import json
import math
import os
import re
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
SUITE = HERE.parent / "suite"

# Program: (size in benchmarks/suite, larger size). The native and Lua versions take the size as
# an argument. The .kr and .py programs have it written in them, so large() makes edited copies.
SIZES = {
    "fib": (28, 33),
    "loop_fn": (1, 10),
    "loop_top": (500_000, 10_000_000),
    "sieve": (50_000, 2_000_000),
    "quicksort": (8_000, 100_000),
    "list_ops": (100_000, 1_000_000),
    "nbody": (15_000, 150_000),
    "objects": (400, 10_000),
    "float_math": (300_000, 1_000_000),
    "bit_crc32": (120_000, 3_000_000),
    "trees": (60, 600),
    "map_ops": (200_000, 1_000_000),
}
# Peak memory is shown for these: nothing, a million live numbers, and a lot of short-lived objects.
MEMORY = [("startup", "small"), ("list_ops", "large"), ("trees", "large")]
# The same instructions, float rounding and optimisation level that Blood's release builds use.
C_FLAGS = ["-O3", "-ffp-contract=off", "-std=gnu11", "-s"]
if os.uname().machine == "x86_64":
    C_FLAGS.append("-march=x86-64-v3")
C_FLAGS += shlex.split(os.environ.get("CFLAGS", ""))


def large(name, suffix):
    """The text of a suite program with its size replaced by the larger one."""
    text = (SUITE / f"{name}{suffix}").read_text()
    small, big = SIZES[name]
    if name == "loop_fn":  # range() allows 1,000,000 values at most, so repeat the whole loop
        if suffix == ".kr":
            return text.replace("print run()", f"total = 0\nrepeat {big} times:\n    total += run()\nend\nprint total")
        return text.replace("print(run())", f"print(sum(run() for _ in range({big})))")
    text, count = re.subn(rf"\b{small}\b", str(big), text, count=1)
    assert count == 1, f"{name}{suffix}: size not found"
    if name == "quicksort":  # the middle and last items
        text = text.replace("4000", str(big // 2)).replace("7999", str(big - 1))
    return text


def output(argv):
    """Standard output, or None if the program could not run."""
    try:
        done = subprocess.run(argv, capture_output=True, text=True, errors="replace", timeout=300)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"note: {' '.join(map(str, argv))}: {e}", file=sys.stderr)
        return None
    if done.returncode != 0:
        why = (done.stderr or done.stdout).strip().splitlines()
        print(f"note: {' '.join(map(str, argv))}: exit {done.returncode}: {why[0] if why else ''}", file=sys.stderr)
        return None
    return done.stdout


NULL = [(os.POSIX_SPAWN_OPEN, 1, os.devnull, os.O_WRONLY, 0)]


def once(argv):
    """(wall ms, CPU ms) of one run."""
    start = time.perf_counter_ns()
    pid = os.posix_spawn(argv[0], argv, os.environ, file_actions=NULL)
    _, status, used = os.wait4(pid, 0)
    wall = time.perf_counter_ns() - start
    if status:
        sys.exit(f"{argv} failed while being timed")
    return wall / 1e6, (used.ru_utime + used.ru_stime) * 1e3


def quiet_cpu(allowed):
    """The core that did the least work in the last half second."""

    def idle():
        rows = [r.split() for r in open("/proc/stat") if re.match(r"cpu\d", r)]
        return {int(r[0][3:]): int(r[4]) for r in rows}

    try:
        a = idle()
        time.sleep(0.5)
        b = idle()
        return max(allowed, key=lambda c: b[c] - a[c])
    except (OSError, KeyError):
        return max(allowed)


# ---- sizes of the tools


def packages():
    """Debian packages: name -> (KB installed, dependencies), or {} without dpkg."""
    if not shutil.which("dpkg-query"):
        return {}
    form = "${Package}\t${Installed-Size}\t${Pre-Depends}, ${Depends}\t${Provides}\n"
    found, provided = {}, {}
    for line in subprocess.run(["dpkg-query", "-W", "-f", form], capture_output=True, text=True).stdout.splitlines():
        name, size, needs, provides = line.split("\t")
        clean = [[re.split(r"[ (:]", x.strip())[0] for x in any_of.split("|")] for any_of in needs.split(",")]
        found[name] = (int(size or 0), clean)
        for p in provides.split(","):
            provided.setdefault(re.split(r"[ (:]", p.strip())[0], name)
    for alias, name in provided.items():
        found.setdefault(alias, (0, [[name]]))
    return found


def with_needs(roots, found):
    """A package and everything it depends on."""
    seen, todo = set(), list(roots)
    while todo:
        name = todo.pop()
        if name not in seen and name in found:
            seen.add(name)
            for any_of in found[name][1]:
                todo += [x for x in any_of if x in found][:1]
    return seen


def tree_size(root, skip=()):
    total = 0
    for here, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in skip]
        total += sum(os.lstat(os.path.join(here, f)).st_size for f in files)
    return total


def tool_size(tool, path, found):
    """(download bytes or None, installed bytes) of a tool and what it needs beyond a base system."""
    real = os.path.realpath(path)
    if tool == "Blood":
        archive = os.environ.get("BLOOD_ARCHIVE")
        return (os.path.getsize(archive) if archive else None), tree_size(os.path.dirname(real))
    owner = subprocess.run(["dpkg", "-S", real], capture_output=True, text=True).stdout if found else ""
    if owner:
        extra = with_needs([owner.split(":")[0]], found) - with_needs(["bash", "coreutils", "apt"], found)
        shown = subprocess.run(["apt-cache", "show", "--no-all-versions", *sorted(extra)], capture_output=True, text=True).stdout
        return sum(map(int, re.findall(r"^Size: (\d+)", shown, re.M))) or None, sum(found[p][0] for p in extra) * 1024
    if tool == "Python":
        stdlib = subprocess.run([path, "-c", "import sysconfig; print(sysconfig.get_path('stdlib'))"], capture_output=True, text=True).stdout.strip()
        return None, os.path.getsize(real) + tree_size(stdlib, ("site-packages", "dist-packages", "test", "__pycache__"))
    return os.path.getsize(real), os.path.getsize(real)


def times(ratio):
    return f"{ratio:.0f}x" if ratio >= 9.95 else f"{ratio:.1f}x" if ratio >= 0.95 else f"{ratio:.2f}x"


def mb(size):
    if size is None:
        return "-"
    return f"{size / 1e6:.1f} MB" if size >= 1e5 else f"{size / 1e3:.1f} KB"


def main():
    ap = argparse.ArgumentParser(description="See run.sh.")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--only", default="")
    ap.add_argument("--run", action="append", default=[], metavar="NAME=CMD")
    ap.add_argument("--build", action="append", default=[], metavar="NAME=CMD")
    ap.add_argument("--count", action="store_true")
    ap.add_argument("--json")
    opt = ap.parse_args()
    names = [n for n in SIZES if not opt.only or n in opt.only.split(",")]
    tmp = Path(tempfile.mkdtemp(prefix="versus-"))
    try:
        compare(opt, names, tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def find(variable, *choices):
    for c in [os.environ[variable]] if os.environ.get(variable) else choices:
        path = shutil.which(c)
        if path:
            return os.path.abspath(path)
    print(f"note: {choices[0]} not found, skipped (set {variable})", file=sys.stderr)
    return None


def compare(opt, names, tmp):
    load_before = os.getloadavg()
    cpus = os.sched_getaffinity(0) if hasattr(os, "sched_getaffinity") else set()
    kreal = find("KREAL", "./target/release/kreal", "kreal")
    if not kreal:
        sys.exit("K-Real is needed: cargo build --release, or set KREAL")
    python = os.path.abspath(sys.executable)
    lua, luajit = find("LUA", "lua5.4", "lua"), find("LUAJIT", "luajit")
    blood, cc = find("BLOOD", "blood"), find("CC", "clang", "gcc", "cc")
    if blood:  # keep Blood's store and caches out of the user's home, and make every run start equal
        os.environ["BLOOD_CACHE_DIR"] = str(tmp / "blood-cache")

    # Programs: (name, "small" or "large") -> K-Real and Python files, size argument.
    cases = {("startup", "small"): (SUITE / "startup.kr", SUITE / "startup.py", [])}
    for n in names:
        cases[n, "small"] = (SUITE / f"{n}.kr", SUITE / f"{n}.py", [])
        for suffix in (".kr", ".py"):
            (tmp / f"{n}{suffix}").write_text(large(n, suffix))
        cases[n, "large"] = (tmp / f"{n}.kr", tmp / f"{n}.py", [str(SIZES[n][1])])

    # Compilers: column -> function(program, kr file, output path) giving the build command.
    def extras(items):
        out = {}
        for item in items:
            label, _, cmd = item.partition("=")
            words = shlex.split(cmd)
            words[0] = shutil.which(words[0]) or sys.exit(f"{words[0]}: not found")
            words[0] = os.path.abspath(words[0])
            out[label] = words
        return out

    def fill(words, kr, out=""):
        return [w.replace("{out}", str(out)).replace("{}", str(kr)) for w in words]

    native = HERE.parents[1] / "native" / "build.kr"
    if native.exists() and not opt.build:  # K-Real's own native compiler, written in K-Real
        opt.build = [f"native={shlex.join([kreal, 'run', '--allow-fs', str(native), '--', '{}', '-o', '{out}'])}"]
    runs_with, builds_with = extras(opt.run), extras(opt.build)
    compilers = {c: (lambda n, kr, out, w=w: fill(w, kr, out)) for c, w in builds_with.items()}
    if blood:
        compilers["Blood"] = lambda n, kr, out: [blood, "build", f"versus.{n}.main", "-o", str(out)]
    if cc:
        compilers["C"] = lambda n, kr, out: [cc, *C_FLAGS, str(HERE / "c" / f"{n}.c"), "-o", str(out), "-lm"]
    by_file = set(builds_with)  # these read the size from the .kr file, so they need two builds

    def build(column, n, size, kr):
        out = tmp / f"{n}.{size}.{column}"
        start = time.perf_counter()
        # Blood finds its package from the current directory; the others run from the caller's.
        done = subprocess.run(compilers[column](n, kr, out), cwd=HERE / "blood" if column == "Blood" else None,
                              capture_output=True, text=True, errors="replace")
        took = (time.perf_counter() - start) * 1e3
        if done.returncode or not out.exists():
            why = (done.stderr or done.stdout).strip().splitlines()
            print(f"note: {column} cannot build {n} ({size}): {why[0] if why else 'no output'}", file=sys.stderr)
            return None, took
        out.chmod(0o755)  # a compiler written in K-Real cannot set this itself
        return out, took

    # Compile time: hello with nothing cached (best of 3), the other programs, then no change.
    built, compile_ms, hello_size = {}, {}, {}
    hello = SUITE / "startup.kr"
    compilers = {"K-Real": lambda n, kr, out: [kreal, "build", str(kr), "-o", f"{out}.gec"], **compilers}
    for column in compilers:
        firsts, took = [], []
        if column == "K-Real":  # bytecode: only for its size and compile time
            for (n, size), (kr, _, _) in cases.items():
                if size == "small":
                    ms = min(once(compilers[column](n, kr, tmp / f"{n}.small"))[0] for _ in range(3))
                    (firsts if n == "startup" else took).append(ms)
            hello_size[column] = os.path.getsize(tmp / "startup.small.gec")
            compile_ms[column] = (min(firsts), statistics.mean(took or firsts), min(firsts))
            continue
        for _ in range(3):
            shutil.rmtree(tmp / "blood-cache", ignore_errors=True)
            built[column, "startup", "small"], ms = build(column, "startup", "small", hello)
            firsts.append(ms)
        for (n, size), (kr, _, _) in cases.items():
            if n == "startup":
                continue
            if size == "large" and column not in by_file:
                built[column, n, size] = built[column, n, "small"]
                continue
            built[column, n, size], ms = build(column, n, size, kr)
            if built[column, n, size] and size == "small":
                took.append(ms)
        again = min(build(column, "startup", "small", hello)[1] for _ in range(3))
        if built[column, "startup", "small"]:
            hello_size[column] = os.path.getsize(built[column, "startup", "small"])
            compile_ms[column] = (min(firsts), statistics.mean(took or firsts), again)

    # Commands for every case and column.
    def lua_file(n, jit):
        special = HERE / "lua" / f"{n}.jit.lua"
        return str(special if jit and special.exists() else HERE / "lua" / f"{n}.lua")

    columns = ["K-Real", *runs_with, *builds_with, "Python"]
    columns += [c for c, there in (("Lua", lua), ("LuaJIT", luajit), ("Blood", blood), ("C", cc)) if there]
    commands, wrong = {}, []
    for (n, size), (kr, py, arg) in cases.items():
        want = output([python, str(py)])
        row = {"K-Real": [kreal, "run", str(kr)], "Python": [python, str(py)]}
        row.update({c: fill(w, kr) for c, w in runs_with.items()})
        if lua:
            row["Lua"] = [lua, lua_file(n, False), *arg]
        if luajit:
            row["LuaJIT"] = [luajit, lua_file(n, True), *arg]
        for c in builds_with:
            row[c] = [str(built[c, n, size])] if built[c, n, size] else None
        for c in ("Blood", "C"):
            if built.get((c, n, size)):
                row[c] = [str(built[c, n, size]), *arg]
        for c in columns:
            got = output(row[c]) if row.get(c) else None
            if got is not None and got != want:
                wrong.append(f"{c} printed {got.strip()!r} for {n} ({size}), not {want.strip()!r}")
            if got == want:
                commands[n, size, c] = row[c]
    for w in wrong:
        print(f"WRONG: {w}", file=sys.stderr)

    # Timing: one core, all columns in turn, starting from a different one each round.
    cpu = int(os.environ["CPU"]) if os.environ.get("CPU") else quiet_cpu(cpus) if cpus else None
    if cpu is not None and hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, {cpu})
    samples = {key: [] for key in commands}
    for (n, size) in cases:
        here = [c for c in columns if (n, size, c) in commands]
        for r in range(opt.runs if size == "large" else opt.runs * 3):
            for c in here[r % len(here):] + here[: r % len(here)]:
                samples[n, size, c].append(once(commands[n, size, c]))
    load_after = os.getloadavg()

    # Memory and, if asked, instructions: one run each, because both repeat closely.
    peak, counts = {}, {}
    if cc and subprocess.run([cc, "-O1", str(HERE / "c" / "peak.c"), "-o", str(tmp / "peak")]).returncode == 0:
        for key in [k for k in commands if k[:2] in MEMORY]:
            done = subprocess.run([str(tmp / "peak"), *commands[key]], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            peak[key] = int(done.stderr.split()[-1])
    if opt.count and not (valgrind := shutil.which("valgrind")):
        print("note: valgrind not found, no instruction counts", file=sys.stderr)
    elif opt.count:
        for key in [k for k in commands if k[1] == "small"]:
            done = subprocess.run([valgrind, "--tool=callgrind", "--callgrind-out-file=/dev/null", *commands[key]], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            found_count = re.search(r"Collected : (\d+)", done.stderr)
            if found_count:
                counts[key] = int(found_count[1])
            else:
                print(f"note: no instruction count for {key[2]} {key[0]}", file=sys.stderr)
    if cpus:
        os.sched_setaffinity(0, cpus)

    # CPU time, not wall time: other work on the machine makes a program wait, not compute.
    best = {k: min(s[1] for s in v) for k, v in samples.items()}
    median = {k: statistics.median(s[1] for s in v) for k, v in samples.items()}
    wall = {k: min(s[0] for s in v) for k, v in samples.items()}

    def faster(n, size, c, less_start=False):
        """How many times faster than K-Real: the median over rounds of K-Real's time / this time.
        Both times come from the same round, so a change in clock speed hits both."""
        mine, base = samples.get((n, size, c)), samples.get((n, size, "K-Real"))
        if not mine or not base:
            return None
        cut, base_cut = (best["startup", "small", x] if less_start else 0 for x in (c, "K-Real"))
        return statistics.median((b[1] - base_cut) / max(m[1] - cut, 0.01) for m, b in zip(mine, base))

    # ---- report
    def version(path, flag):
        done = subprocess.run([path, flag], capture_output=True, text=True)
        return (done.stdout or done.stderr).strip().splitlines()[0]

    machine = next((r.split(":")[1].strip() for r in open("/proc/cpuinfo") if r.startswith("model name")), os.uname().machine)
    print(f"{time.strftime('%Y-%m-%d')}, {machine}, core {cpu} of {os.cpu_count()}, "
          f"load {load_before[0]:.1f} before and {load_after[0]:.1f} after, {opt.runs} runs (large) and {opt.runs * 3} (small).")
    tools = {"K-Real": (kreal, "version"), "Python": (python, "-V"), "Lua": (lua, "-v"), "LuaJIT": (luajit, "-v"),
             "Blood": (blood, "--version"), "C": (cc, "--version")}
    print("; ".join(f"{c}: {version(*tools[c])}" for c in columns if c in tools) + ".\n")

    def table(head, rows):
        print("| " + " | ".join(head) + " |")
        print("|---|" + "---:|" * (len(head) - 1))
        for r in rows:
            print("| " + " | ".join(r) + " |")
        print()

    def cell(n, size, c):
        t = best.get((n, size, c))
        if t is None:
            return "WRONG" if any(w.startswith(f"{c} printed") and f"for {n} ({size})" in w for w in wrong) else "n/a"
        mark = "~" if median[n, size, c] > 1.2 * t else ""
        ratio = faster(n, size, c)
        return f"{t:.1f}{mark}" if c == "K-Real" or ratio is None else f"{t:.1f}{mark} ({times(ratio)})"

    def mean(size, c, less_start=False):
        """Geometric mean of how many times faster than K-Real, and over how many programs."""
        ratios = [faster(n, size, c, less_start) for n in names]
        logs = [math.log(x) for x in ratios if x]
        return times(math.exp(statistics.mean(logs))) + ("" if len(logs) == len(names) else f" ({len(logs)} of {len(names)})") if logs else "n/a"

    rows = []
    for (n, size) in sorted(cases, key=lambda k: (k[0] != "startup", k[1] == "large")):
        label = n if n == "startup" else f"{n} {SIZES[n][size == 'large']:,}" + (" x 1,000,000" if n == "loop_fn" else "")
        rows.append([label] + [cell(n, size, c) for c in columns])
    rows.append(["**Mean, small**"] + [mean("small", c) for c in columns])
    rows.append(["**Mean, large**"] + [mean("large", c) for c in columns])
    rows.append(["**Mean, large, start-up removed**"] + [mean("large", c, True) for c in columns])
    print("Least CPU time in ms. In brackets: how many times faster than K-Real (below 1 is slower), the median over "
          "rounds.\n`~`: the median time is over 20% above the best.\n")
    table(["Program and size", *columns], rows)

    if counts:
        rows, logs = [], {c: [] for c in columns}
        for n in names:
            row = [n]
            for c in columns:
                pair = [counts[n, "small", x] - counts["startup", "small", x] if (n, "small", x) in counts and ("startup", "small", x) in counts else None for x in (c, "K-Real")]
                if None in pair:
                    row.append("-")
                    continue
                logs[c].append(math.log(pair[1] / pair[0]))
                row.append(f"{pair[0] / 1e6:.2f}" + ("" if c == "K-Real" else f" ({times(pair[1] / pair[0])})"))
            rows.append(row)
        rows.append(["**Mean**"] + [times(math.exp(statistics.mean(v))) if v else "-" for v in logs.values()])
        print("Millions of instructions, small sizes, start-up removed. In brackets: how many times fewer than K-Real.\n")
        table(["Program", *columns], rows)

    found = packages()
    paths = {"K-Real": kreal, "Python": python, "Lua": lua, "LuaJIT": luajit, "Blood": blood, "C": cc,
             **{c: w[0] for c, w in {**runs_with, **builds_with}.items()}}
    # A compiler run as a script also needs its .kr sources and the front end in compiler/.
    scripts = {c: [Path(w).resolve().parent for w in words if w.endswith(".kr") and "{" not in w] for c, words in builds_with.items()}
    rows, sizes = [], {}
    for c in columns:
        down, installed = tool_size(c, paths[c], found)
        source = sum(f.stat().st_size for d in scripts.get(c, []) for e in (d, d.parent / "compiler") for f in e.rglob("*.kr"))
        down, installed = sizes[c] = (down and down + source, installed + source)
        ms = compile_ms.get(c)
        shown = [f"{t:.0f} ms" if t >= 10 else f"{t:.1f} ms" for t in ms] if ms else "---"
        used = [mb(peak[n, s, c] * 1024) if (n, s, c) in peak else "-" for n, s in MEMORY]
        rows.append([c, mb(down), mb(installed), mb(hello_size.get(c)), *shown, *used])
    table(["", "Download", "Installed", "Hello program", "Compile hello, nothing cached", "Compile the others, average", "Compile again, no change",
           "Memory, hello", "Memory, list_ops", "Memory, trees"], rows)

    if opt.json:
        payload = {
            "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "machine": machine, "cpu": cpu, "runs": opt.runs,
            "load": [load_before, load_after],
            "times": [{"program": n, "size": s, "tool": c, "cpu_ms": round(best[n, s, c], 3), "median_cpu_ms": round(median[n, s, c], 3),
                       "wall_ms": round(wall[n, s, c], 3), "instructions": counts.get((n, s, c)),
                       "peak_kb": peak.get((n, s, c)), "times_faster": round(faster(n, s, c) or 0, 3)} for n, s, c in best],
            "tools": {c: {"download": sizes[c][0], "installed": sizes[c][1], "hello": hello_size.get(c), "compile_ms": compile_ms.get(c)} for c in columns},
        }
        Path(opt.json).write_text(json.dumps(payload, indent=1) + "\n")
    if wrong:
        sys.exit("Some outputs were wrong; see above.")


main()

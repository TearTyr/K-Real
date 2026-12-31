# Benchmarks

There are two sets of programs:

- `benchmarks/suite/` has 25 small ones. CI times them on every push.
- `benchmarks/versus/` compares 12 of them with C, Lua, LuaJIT, Python and Blood. The results are in [NATIVE.md](NATIVE.md#speed).

## The suite

```bash
./kravo build tests/speed.kv -o speed --allow-fs --allow-env --allow-run
./speed ./kravo                                    # the times
./speed ./kravo --old OTHER_KRAVO                  # against the programs of another version
./speed ./kravo --limits benchmarks/limits.tsv     # what CI does
```

It takes a few seconds. With two versions, their programs take turns, so that a busy machine slows both.

The goal is every program at or under 15 ms, on x86-64 and ARM64. All 25 are there: the slowest, `json_records`, needs 13 ms (31 December 2026, Intel Xeon at 2.1 GHz). The limits in `benchmarks/limits.tsv` are about five times what a program needs on a PC. They find what became much slower, not a few percent.

The 25 programs:

- **The first 13:** `closures`, `fib`, `float_math`, `json_records`, `list_ops`, `loop_fn`, `loop_top`, `map_ops`, `objects`, `startup`, `text_ops`, `tickets`, `trees`.
- **Added later, 12:** `bit_crc32` (a loop over bits), `dispatch_poly` (the same call on three models), `gc_churn` (many short-lived maps and texts), `gc_large_live` (much memory in use, and more on top), `log_scan` (searching text), `map_churn` (adding and removing keys), `nbody` (arithmetic with floats), `ndjson_filter` (reading and choosing JSON lines), `quicksort` (swaps in a list), `sieve` (writing into a long list), `text_build` (putting long texts together), `upvalue_hot` (functions that share a counter).

## Against other languages

```bash
bash benchmarks/versus/run.sh
```

This takes about a minute and needs `python3` and `./kravo`. Languages that are not installed are left out. `--build` adds another version of the compiler:

```bash
cp k2 /tmp/k2-old             # before the change
bash benchmarks/versus/run.sh --build old='/tmp/k2-old {} -o {out}'
```

Two more, whose results are in [RESEARCH.md](RESEARCH.md):

```bash
python3 benchmarks/versus/suite.py    # both builds against Python, 24 programs
bash benchmarks/versus/memory.sh      # memory of a million values, beside Python, Node and Ruby; needs cc
```

## How long compiling takes

```bash
./k2 native/tests/scale.kv -o scale --allow-fs --allow-run && ./scale ./k2   # must grow with the program, not with its square
./k2 native/tests/stages.kv -o stages --allow-fs && ./stages app.kv          # the time of each stage
```

## Rules

- A speed change must not change what a program prints. Drop it when the gain is within the noise.
- Say which machine it was, and measure memory too (GNU `time -v`).
- Do not make programs start slower to make them run faster.

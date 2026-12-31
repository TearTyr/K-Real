# Benchmarks

There are two sets of programs:

- `benchmarks/versus/` compares native programs with C, Lua, LuaJIT, Python and Blood. The results are in [NATIVE.md](NATIVE.md#speed).
- `benchmarks/suite/` watches the old command, `kreal`, on every push, so that it does not get slower while it is still needed.

## Native programs

```bash
bash benchmarks/versus/run.sh
```

This takes about a minute. It needs `python3` and a `kreal` built from this source (`target/release/kreal`, or `KREAL=path`), which is the measure for the others. Languages that are not installed are left out.

To compare two versions of the native compiler, keep the old one and give both a name:

```bash
cp k2 /tmp/k2-old             # before the change
bash benchmarks/versus/run.sh --build old='/tmp/k2-old {} -o {out}' --build new='./k2 {} -o {out}'
```

How long compiling takes:

```bash
./k2 native/tests/scale.kv -o scale --allow-fs --allow-run && ./scale ./k2   # must grow with the program, not with its square
./k2 native/tests/stages.kv -o stages --allow-fs && ./stages app.kv          # the time of each stage
```

## The suite

The goal is every program at or under 15 ms, on x86-64 and ARM64.

- **As native programs, all 25 are there:** the slowest, `map_ops`, needs about 11 ms (31 December 2026, Intel Xeon at 2.1 GHz).
- **In the VM of `kreal` it is not met.** These 7 were over the line on the same day, and it will stay that way, because the Rust code no longer changes for speed. None of the 25 was slower than Python.

| Program | ms in the VM |
|---|---:|
| `fib` | 25 |
| `text_ops` | 22 |
| `loop_fn` | 21 |
| `map_ops`, `trees` | 18 |
| `loop_top` | 17 |
| `json_records` | 15.4 |

CI runs the suite on x86-64 and ARM64 with a plain release build. It fails if a program is slower than 0.85 times Python's speed, or slower than its limit in `benchmarks/budgets-*.tsv`. The times are in the job summary and in `bench-results.json`. A build made with a profile (PGO) runs only in the weekly `nightly.yml`, because it made `fib` much slower.

To run it yourself:

```bash
cargo build --locked --release
BENCH_JSON=bench.json bash benchmarks/run_suite.sh
```

The 25 programs:

- **The first 13:** `closures`, `fib`, `float_math`, `json_records`, `list_ops`, `loop_fn`, `loop_top`, `map_ops`, `objects`, `startup`, `text_ops`, `tickets`, `trees`.
- **Added later, 12:** `bit_crc32` (a loop over bits), `dispatch_poly` (the same call on three models), `gc_churn` (many short-lived maps and texts), `gc_large_live` (much memory in use, and more on top), `log_scan` (searching text), `map_churn` (adding and removing keys), `nbody` (arithmetic with floats), `ndjson_filter` (reading and choosing JSON lines), `quicksort` (swaps in a list), `sieve` (writing into a long list), `text_build` (putting long texts together), `upvalue_hot` (functions that share a counter).

## Rules

- A speed change must not change what a program prints. Drop it when the gain is within the noise.
- GitHub Actions decides. Times on your own machine are for finding out more.
- The `.kv`, the `.gec` and the Python version of a program must print the same before a time counts.
- Two builds of `kreal` are compared with `bash benchmarks/ab.sh OLD NEW`. It runs them in turns, so that a busy machine slows both.
- Say which machine it was, and measure memory too (GNU `time -v`).
- Do not make programs start slower to make them run faster. `kreal` starts "hello" in about 2 ms.

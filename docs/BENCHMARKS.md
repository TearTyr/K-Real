# Benchmarks & Performance Targets

Median wall-clock times (ms, including process startup) from the latest recorded x86-64 CI run:

| Test | Plain | PGO | Py 3 | Py/PGO | −80% vs Py (5×) | −90% vs Py (10×) |
|---|---:|---:|---:|---:|---:|---:|
| `closures` | 8.7 | 8.9 | 24.4 | 2.74× | 4.9 | 2.4 |
| `fib` | 32.1 | 29.5 | 30.1 | 1.02× | 6.0 | 3.0 |
| `float_math` | 17.2 | 16.8 | 25.8 | 1.54× | 5.2 | 2.6 |
| `json_records` | 16.6 | 14.0 | 47.8 | 3.41× | 9.6 | 4.8 |
| `list_ops` | 25.8 | 26.0 | 41.3 | 1.59× | 8.3 | 4.1 |
| `loop_fn` | 27.2 | 26.5 | 38.4 | 1.45× | 7.7 | 3.8 |
| `loop_top` | 30.7 | 30.6 | 40.6 | 1.33× | 8.1 | 4.1 |
| `map_ops` | 23.6 | 21.8 | 31.9 | 1.46× | 6.4 | 3.2 |
| `objects` | 16.7 | 16.2 | 16.9 | 1.04× | 3.4 | 1.7 |
| `startup` | 3.3 | 3.5 | 11.0 | 3.14× | 2.2 | 1.1 |
| `text_ops` | 21.4 | 18.0 | 21.3 | 1.18× | 4.3 | 2.1 |
| `tickets` | 12.6 | 12.3 | 27.2 | 2.21× | 5.4 | 2.7 |
| `trees` | 18.3 | 17.2 | 24.3 | 1.41× | 4.9 | 2.4 |

> **Honest Note:** On x86-64 with Rust 1.97, PGO helped text/JSON but slowed `fib` and `trees` (see `docs/PLAN-v0.5.md`). CI therefore benchmarks plain builds on both `ubuntu-latest` (x86-64) and `ubuntu-24.04-arm` (ARM64), emits `bench-results.json`, and keeps PGO checks in `nightly.yml`.

## Expanded Suite (`benchmarks/suite/`)
Run locally or in CI with `BENCH_JSON=bench.json bash benchmarks/run_suite.sh`:
- **Original 13:** `closures`, `fib`, `float_math`, `json_records`, `list_ops`, `loop_fn`, `loop_top`, `map_ops`, `objects`, `startup`, `text_ops`, `tickets`, `trees`.
- **Added 10:** `bit_crc32` (CRC32 bitwise loop), `dispatch_poly` (3-model polymorphic IC), `gc_churn` (short-lived maps/text), `gc_large_live` (large live heap + churn for nursery tracking), `log_scan` (grep-style text scan), `nbody` (float physics loop), `ndjson_filter` (jq-style JSON parse/filter), `quicksort` (recursive list swaps), `sieve` (dense index mutation), `upvalue_hot` (nested closure counter).

## Measurement Rules
- Build with `cargo build --locked --release`.
- Report **cold `.kr`**, **warm prebuilt `.gec`**, **Python 3**, optional **Lua**, and **Peak RSS (KB)** (GNU `time -v`).
- Require `stdout` parity between `.kr`, `.gec`, and `.py` on every test before recording a timing.
- Never trade K-Real's ~3.5 ms cold startup for synthetic throughput (avoiding the ~37 ms CLI startup trap seen in early native tool rewrites).

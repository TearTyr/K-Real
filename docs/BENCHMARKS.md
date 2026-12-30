# Benchmarks

**Target:** every benchmark at or under 15 ms on CI, x86-64 and ARM64. Not met yet; current numbers are in the CI job summary and `bench-results.json`.

CI benchmarks plain release builds and fails if any program drops below 0.85 times Python's speed. PGO is tracked only in `nightly.yml`, because it made `fib` much slower.

## Suite (`benchmarks/suite/`, 25 programs)
Run locally or in CI with `BENCH_JSON=bench.json bash benchmarks/run_suite.sh`:
- **Original 13:** `closures`, `fib`, `float_math`, `json_records`, `list_ops`, `loop_fn`, `loop_top`, `map_ops`, `objects`, `startup`, `text_ops`, `tickets`, `trees`.
- **Added 10:** `bit_crc32` (CRC32 bitwise loop), `dispatch_poly` (3-model polymorphic IC), `gc_churn` (short-lived maps/text), `gc_large_live` (large live heap + churn for nursery tracking), `log_scan` (grep-style text scan), `nbody` (float physics loop), `ndjson_filter` (jq-style JSON parse/filter), `quicksort` (recursive list swaps), `sieve` (dense index mutation), `upvalue_hot` (nested closure counter).

## Measurement Rules
- Authoritative runs execute on GitHub Actions (`benchmarks` job); local `cargo build --locked --release` is optional for desktop runners only.
- Report **cold `.kr`**, **warm prebuilt `.gec`**, **Python 3**, optional **Lua**, and **Peak RSS (KB)** (GNU `time -v`).
- Require `stdout` parity between `.kr`, `.gec`, and `.py` on every test before recording a timing.
- Never trade K-Real's ~3.5 ms cold startup for synthetic throughput (avoiding the ~37 ms CLI startup trap seen in early native tool rewrites).

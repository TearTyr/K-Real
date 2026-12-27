#!/usr/bin/env bash
# Compare two kreal builds on every program in benchmarks/suite.
# Runs alternate between the builds so drift in machine speed hits both equally.
# Usage: bash benchmarks/ab.sh OLD_BINARY NEW_BINARY   (RUNS=15 by default)
set -euo pipefail
old="$1"
new="$2"
runs="${RUNS:-15}"
dir="$(cd "$(dirname "$0")" && pwd)/suite"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

once() { # binary program output_file -> nanoseconds
  local s e
  s=$(date +%s%N)
  "$1" run "$2" > "$3"
  e=$(date +%s%N)
  echo $((e - s))
}
median() { sort -n "$1" | awk '{ v[NR] = $1 } END { printf "%.1f", v[int((NR + 1) / 2)] / 1e6 }'; }

echo "| Test | Old ms | New ms | Change |"
echo "|---|---:|---:|---:|"
for kr in "$dir"/*.kr; do
  name=$(basename "$kr" .kr)
  : > "$tmp/o"
  : > "$tmp/n"
  for ((i = 0; i < runs; i++)); do
    if ((i % 2)); then
      once "$old" "$kr" "$tmp/out_old" >> "$tmp/o"
      once "$new" "$kr" "$tmp/out_new" >> "$tmp/n"
    else
      once "$new" "$kr" "$tmp/out_new" >> "$tmp/n"
      once "$old" "$kr" "$tmp/out_old" >> "$tmp/o"
    fi
  done
  cmp -s "$tmp/out_old" "$tmp/out_new" || { echo "OUTPUT DIFFERS: $name" >&2; exit 1; }
  o=$(median "$tmp/o")
  n=$(median "$tmp/n")
  awk -v t="$name" -v o="$o" -v n="$n" 'BEGIN { printf "| %s | %s | %s | %+.1f%% |\n", t, o, n, (n - o) / o * 100 }'
done

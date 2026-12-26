#!/usr/bin/env bash
# Times every program in benchmarks/suite on both builds and checks each answer against Python.
set -euo pipefail
PLAIN="${1:-./target/release/kreal}"
PGO="${2:-./target/pgo/release/kreal}"
RUNS="${RUNS:-7}"

median_ms() {
  local i start end
  for ((i = 0; i < RUNS; i++)); do
    start=$(date +%s%N)
    "$@" > /dev/null
    end=$(date +%s%N)
    echo $((end - start))
  done | sort -n | awk '{ v[NR] = $1 } END { printf "%.1f", v[int((NR + 1) / 2)] / 1000000 }'
}

wins=0
total=0
notes=""
echo "| Test | Plain | PGO | Py | Py/PGO |"
echo "|---|---:|---:|---:|---:|"
for kr in benchmarks/suite/*.kr; do
  name=$(basename "$kr" .kr)
  py="benchmarks/suite/$name.py"
  total=$((total + 1))
  want=$(python3 "$py")
  bad=""
  for bin in "$PLAIN" "$PGO"; do
    if ! got=$("$bin" run "$kr" 2>&1); then
      bad="ERROR"
    elif [ "$got" != "$want" ]; then
      bad="WRONG"
    fi
    [ -z "$bad" ] || break
  done
  if [ -n "$bad" ]; then
    echo "| $name | $bad | $bad | - | - |"
    notes+="| ! $name: $(echo "$got" | head -n 3 | tr '\n|' '  ') (expected $want)"$'\n'
    continue
  fi
  a=$(median_ms "$PLAIN" run "$kr")
  b=$(median_ms "$PGO" run "$kr")
  p=$(median_ms python3 "$py")
  ratio=$(awk -v p="$p" -v k="$b" 'BEGIN { printf "%.2f", p / k }')
  if awk -v r="$ratio" 'BEGIN { exit !(r >= 1) }'; then wins=$((wins + 1)); fi
  echo "| $name | $a | $b | $p | ${ratio}x |"
done
echo "| PGO matches or beats Python on $wins of $total |"
printf '%s' "$notes"

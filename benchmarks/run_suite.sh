#!/usr/bin/env bash
# Times every program in benchmarks/suite (cold .kr, warm .gec, optional PGO, Python, optional Lua),
# checks output parity against Python, records Peak RSS when GNU time is available, and optionally
# writes a JSON receipt to $BENCH_JSON.
set -euo pipefail
PLAIN="${1:-./target/release/kreal}"
PGO="${2:-./target/pgo/release/kreal}"
RUNS="${RUNS:-7}"
BENCH_JSON="${BENCH_JSON:-}"
BUDGETS_FILE="${BUDGETS_FILE:-}"
HAS_PGO=0
[ -n "$PGO" ] && [ -x "$PGO" ] && HAS_PGO=1
LUA_BIN="$(command -v lua5.4 || command -v lua || true)"
TIME_BIN=""
if [ -x /usr/bin/time ] && /usr/bin/time -v true > /dev/null 2>&1; then
  TIME_BIN="/usr/bin/time"
fi
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

median_ms() {
  local i start end
  for ((i = 0; i < RUNS; i++)); do
    start=$(date +%s%N)
    "$@" > /dev/null
    end=$(date +%s%N)
    echo $((end - start))
  done | sort -n | awk '{ v[NR] = $1 } END { printf "%.1f", v[int((NR + 1) / 2)] / 1000000 }'
}

peak_rss_kb() {
  if [ -z "$TIME_BIN" ]; then
    echo "-"
    return
  fi
  "$TIME_BIN" -v "$@" > /dev/null 2> "$tmp/time.err" || true
  awk '/Maximum resident set size/ { print $NF }' "$tmp/time.err" | tail -1
}

: > "$tmp/rows.tsv"
wins=0
total=0
notes=""
if [ "$HAS_PGO" -eq 1 ]; then
  echo "| Test | Cold .kr | Warm .gec | PGO | Py | Lua | RSS KB | Py/Warm |"
  echo "|---|---:|---:|---:|---:|---:|---:|---:|"
else
  echo "| Test | Cold .kr | Warm .gec | Py | Lua | RSS KB | Py/Warm |"
  echo "|---|---:|---:|---:|---:|---:|---:|"
fi
for kr in benchmarks/suite/*.kr; do
  name=$(basename "$kr" .kr)
  py="benchmarks/suite/$name.py"
  gec="$tmp/$name.gec"
  total=$((total + 1))
  want=$(python3 "$py")
  bad=""
  got=""
  if ! "$PLAIN" build "$kr" -o "$gec" > /dev/null 2>&1; then
    bad="BUILD_ERR"
  else
    for cmd_kind in "kr" "gec" "pgo"; do
      if [ "$cmd_kind" = "pgo" ] && [ "$HAS_PGO" -eq 0 ]; then
        continue
      fi
      if [ "$cmd_kind" = "kr" ]; then
        got=$("$PLAIN" run "$kr" 2>&1) || { bad="ERROR"; break; }
      elif [ "$cmd_kind" = "gec" ]; then
        got=$("$PLAIN" run "$gec" 2>&1) || { bad="GEC_ERR"; break; }
      else
        got=$("$PGO" run "$kr" 2>&1) || { bad="PGO_ERR"; break; }
      fi
      if [ "$got" != "$want" ]; then
        bad="WRONG"
        break
      fi
    done
  fi
  if [ -n "$bad" ]; then
    if [ "$HAS_PGO" -eq 1 ]; then
      echo "| $name | $bad | $bad | $bad | - | - | - | - |"
    else
      echo "| $name | $bad | $bad | - | - | - | - |"
    fi
    notes+="| ! $name: $(echo "$got" | head -n 3 | tr '\n|' '  ') (expected $want)"$'\n'
    continue
  fi
  cold=$(median_ms "$PLAIN" run "$kr")
  warm=$(median_ms "$PLAIN" run "$gec")
  pgo="-"
  if [ "$HAS_PGO" -eq 1 ]; then
    pgo=$(median_ms "$PGO" run "$kr")
  fi
  py_ms=$(median_ms python3 "$py")
  lua_ms="-"
  lua_file="benchmarks/suite/$name.lua"
  if [ -n "$LUA_BIN" ] && [ -f "$lua_file" ]; then
    lua_ms=$(median_ms "$LUA_BIN" "$lua_file")
  fi
  rss=$(peak_rss_kb "$PLAIN" run "$gec")
  [ -n "$rss" ] || rss="-"
  ratio=$(awk -v p="$py_ms" -v k="$warm" 'BEGIN { printf "%.2f", p / k }')
  if awk -v r="$ratio" 'BEGIN { exit !(r >= 1) }'; then wins=$((wins + 1)); fi
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" "$name" "$cold" "$warm" "$pgo" "$py_ms" "$lua_ms" "$rss" "$ratio" >> "$tmp/rows.tsv"
  if [ "$HAS_PGO" -eq 1 ]; then
    echo "| $name | $cold | $warm | $pgo | $py_ms | $lua_ms | $rss | ${ratio}x |"
  else
    echo "| $name | $cold | $warm | $py_ms | $lua_ms | $rss | ${ratio}x |"
  fi
done
echo "| Warm .gec matches or beats Python on $wins of $total |"
printf '%s' "$notes"

if [ -n "$BENCH_JSON" ]; then
  python3 - "$tmp/rows.tsv" "$BENCH_JSON" "$RUNS" "$(uname -m)" <<'PY'
import json, sys, time
tsv, out_path, runs, arch = sys.argv[1:]
def num(s):
    return None if s == "-" else float(s)
results = []
with open(tsv, encoding="utf-8") as f:
    for line in f:
        name, cold, warm, pgo, py_ms, lua_ms, rss, ratio = line.rstrip("\n").split("\t")
        results.append({
            "name": name,
            "cold_kr_ms": num(cold),
            "warm_gec_ms": num(warm),
            "pgo_ms": num(pgo),
            "python_ms": num(py_ms),
            "lua_ms": num(lua_ms),
            "peak_rss_kb": None if rss == "-" else int(rss),
            "py_over_warm": num(ratio),
        })
payload = {
    "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "arch": arch,
    "runs": int(runs),
    "results": results,
}
with open(out_path, "w", encoding="utf-8") as f:
    json.dump(payload, f, indent=2)
    f.write("\n")
PY
fi

if [ -n "$BUDGETS_FILE" ] && [ -f "$BUDGETS_FILE" ]; then
  python3 - "$tmp/rows.tsv" "$BUDGETS_FILE" <<'PY'
import sys
rows_path, budgets_path = sys.argv[1:]
warm = {}
with open(rows_path, encoding="utf-8") as f:
    for line in f:
        parts = line.rstrip("\n").split("\t")
        warm[parts[0]] = float(parts[2])
bad = []
with open(budgets_path, encoding="utf-8") as f:
    for raw in f:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        name, limit = line.split()
        got = warm.get(name)
        if got is None:
            bad.append(f"{name}: missing")
        elif got > float(limit):
            bad.append(f"{name}: {got}ms > {limit}ms")
if bad:
    sys.exit("Budget exceeded: " + ", ".join(bad))
PY
fi

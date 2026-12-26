#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/release/kreal}"
RUNS="${RUNS:-7}"

# Median wall-clock time of RUNS executions, in ms (includes process startup).
median_ms() {
  local i start end
  for ((i = 0; i < RUNS; i++)); do
    start=$(date +%s%N)
    "$@" > /dev/null
    end=$(date +%s%N)
    echo $((end - start))
  done | sort -n | awk '{ v[NR] = $1 } END { printf "%.1f", v[int((NR + 1) / 2)] / 1000000 }'
}

# row NAME KR_FILE PYTHON_CODE LUA_CODE
row() {
  local kr py="-" lua_ms="-" ratio="-"
  kr=$(median_ms "$BIN" run "$2")
  if command -v python3 > /dev/null 2>&1; then
    py=$(median_ms python3 -c "$3")
    ratio=$(awk -v p="$py" -v k="$kr" 'BEGIN { printf "%.2fx", p / k }')
  fi
  if command -v lua > /dev/null 2>&1; then
    lua_ms=$(median_ms lua -e "$4")
  fi
  echo "| $1 | $kr | $py | $lua_ms | $ratio |"
}

echo "Median of $RUNS runs. Above 1.00x means K-Real is faster than Python."
echo
echo "| Benchmark | K-Real ms | Python ms | Lua ms | Py / KR |"
echo "|---|---:|---:|---:|---:|"

row "startup" benchmarks/hello_bench.kr 'print("hi")' 'print("hi")'

row "fib(28)" benchmarks/fib_bench.kr \
'def f(n):
    if n < 2: return n
    return f(n-1) + f(n-2)
print(f(28))' \
'local function f(n) if n < 2 then return n end return f(n-1) + f(n-2) end print(f(28))'

row "loop 200k top-level" benchmarks/loop_bench.kr \
'i = 0
s = 0
while i < 200000:
    s += i
    i += 1
print(s)' \
'i, s = 0, 0 while i < 200000 do s = s + i i = i + 1 end print(s)'

row "loop 200k in function" benchmarks/loop_fn_bench.kr \
'def total(limit):
    k = 0
    acc = 0
    while k < limit:
        acc += k
        k += 1
    return acc
print(total(200000))' \
'local function total(n) local k, a = 0, 0 while k < n do a = a + k k = k + 1 end return a end print(total(200000))'

row "tickets 5k" benchmarks/tickets_bench.kr \
'customers = []
next_ticket = 1
def issue(c):
    global next_ticket
    t = {"id": next_ticket, "owner": c, "status": "open"}
    customers.append(t)
    next_ticket += 1
    return t
for _ in range(5000):
    issue("Kai")
print(len(customers))' \
'local c, n = {}, 1 local function issue(o) local t = {id = n, owner = o, status = "open"} c[#c+1] = t n = n + 1 return t end for _ = 1, 5000 do issue("Kai") end print(#c)'

echo
"$BIN" run benchmarks/print_vs_show_bench.kr | tail -n 1

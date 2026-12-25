#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/release/kreal}"

time_ms() {
  local start end
  start=$(date +%s%N)
  "$@" > /dev/null
  end=$(date +%s%N)
  awk -v s="$start" -v e="$end" 'BEGIN { printf "%.1f", (e - s) / 1000000.0 }'
}

echo "| Benchmark | K-Real (ms) | Python3 (ms) | Node (ms) | Lua (ms) |"
echo "|---|---:|---:|---:|---:|"

kr_fib=$(time_ms "$BIN" run benchmarks/fib_bench.kr)
py_fib="-"; nd_fib="-"; lu_fib="-"
if command -v python3 >/dev/null 2>&1; then
  py_fib=$(time_ms python3 -c "def f(n): return n if n<2 else f(n-1)+f(n-2)
print(f(28))")
fi
if command -v node >/dev/null 2>&1; then
  nd_fib=$(time_ms node -e "function f(n){return n<2?n:f(n-1)+f(n-2);} console.log(f(28));")
fi
if command -v lua >/dev/null 2>&1; then
  lu_fib=$(time_ms lua -e "local function f(n) if n<2 then return n else return f(n-1)+f(n-2) end end print(f(28))")
fi
echo "| fib(28) | $kr_fib | $py_fib | $nd_fib | $lu_fib |"

kr_loop=$(time_ms "$BIN" run benchmarks/loop_bench.kr)
py_loop="-"; nd_loop="-"; lu_loop="-"
if command -v python3 >/dev/null 2>&1; then
  py_loop=$(time_ms python3 -c "i=0;s=0
while i<200000: s+=i; i+=1
print(s)")
fi
if command -v node >/dev/null 2>&1; then
  nd_loop=$(time_ms node -e "let i=0,s=0; while(i<200000){s+=i;i++;} console.log(s);")
fi
if command -v lua >/dev/null 2>&1; then
  lu_loop=$(time_ms lua -e "local i,s=0,0 while i<200000 do s=s+i i=i+1 end print(s)")
fi
echo "| loop(200k) | $kr_loop | $py_loop | $nd_loop | $lu_loop |"

kr_tickets=$(time_ms "$BIN" run benchmarks/tickets_bench.kr)
echo "| tickets(5k) | $kr_tickets | - | - | - |"

"$BIN" run benchmarks/print_vs_show_bench.kr | tail -n 1

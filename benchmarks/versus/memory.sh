#!/usr/bin/env bash
# Peak memory in MB of programs that keep 1,000,000 values, in Kravo and in other languages, as
# a Markdown table. Needs cc; languages that are not installed are left out.
#
#   bash benchmarks/versus/memory.sh [NAME]...
#
# KRAVO (default ./kravo), CC, PYTHON, NODE and RUBY name the programs to use.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
kravo=$(realpath "${KRAVO:-./kravo}")
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
"${CC:-cc}" -O1 -o "$out/peak" "$here/c/peak.c"

# The least of three runs, with whole paths, since peak looks for no program.
peak() {
    local least='' now i
    for i in 1 2 3; do
        now=$("$out/peak" "$@" 2>&1 >"$out/said")
        if [ -z "$least" ] || [ "$now" -lt "$least" ]; then least=$now; fi
    done
    printf ' %d.%d |' $((least / 1024)) $((least % 1024 * 10 / 1024))
}

head='| Values | Kravo, best build | quick build |'
line='|---|---:|---:|'
others=()
for pair in "Python:${PYTHON:-python3}:py" "Node:${NODE:-node}:js" "Ruby:${RUBY:-ruby}:rb"; do
    IFS=: read -r name program ending <<<"$pair"
    if path=$(command -v "$program"); then
        others+=("$path:$ending")
        head+=" $name |"
        line+='---:|'
    fi
done
echo "$head"
echo "$line"
names=("$@")
if [ $# -eq 0 ]; then names=(ints floats mixed texts records lists map); fi
for n in "${names[@]}"; do
    "$kravo" build "$here/memory/$n.kv" -o "$out/best" >/dev/null
    "$kravo" build --quick "$here/memory/$n.kv" -o "$out/quick" >/dev/null
    printf '| %s |' "$n"
    peak "$out/best"
    peak "$out/quick"
    for other in "${others[@]}"; do peak "${other%:*}" "$here/memory/$n.${other##*:}"; done
    echo
done

#!/usr/bin/env bash
# Lightweight pre-push sanity check for Termux (zero local cargo compilation).
set -euo pipefail

branch="$(git rev-parse --abbrev-ref HEAD)"
if [ "$branch" = "main" ]; then
  echo "Refusing to prepush from 'main'. Switch to a dedicated branch first." >&2
  exit 1
fi

for kr in compiler/*.kr cli/*.kr native/*.kr native/rt/*.kr tests/*.kr examples/*.kr tools/*.kr benchmarks/*.kr benchmarks/suite/*.kr; do
  [ -e "$kr" ] || continue
  if LC_ALL=C grep -q $'\r' "$kr"; then
    echo "CRLF line ending found in $kr" >&2
    exit 1
  fi
done

if grep -nE '^[[:space:]]*![[:space:]]' .github/workflows/*.yml; then
  echo "Use must_fail (or if/exit) for negative checks in .github/workflows/*.yml, not '!'" >&2
  exit 1
fi

bash -n benchmarks/*.sh scripts/*.sh
if command -v python3 > /dev/null 2>&1; then
  python3 -m py_compile benchmarks/*.py benchmarks/suite/*.py scripts/*.py
  python3 scripts/gen_opcodes.py --check
fi

if [ -f scripts/ai-dump.py ] && command -v python3 > /dev/null 2>&1; then
  python3 scripts/ai-dump.py --preset session --diff
fi

echo "Termux lightweight checks passed on '$branch' (no local cargo run)."
git status --short

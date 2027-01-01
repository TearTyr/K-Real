#!/usr/bin/env bash
# Quick checks before a push. They need nothing but bash and git, and ./kravo if it is there.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

branch="$(git rev-parse --abbrev-ref HEAD)"
if [ "$branch" = "main" ] && [ -z "${CI:-}" ]; then
  echo "You are on 'main'. Work on 'dev'." >&2
  exit 1
fi

if files="$(git grep -lI $'\r' -- '*.kv' '*.md' '*.sh' '*.yml' '*.toml' '*.txt')"; then
  echo "CRLF line endings in:" >&2
  echo "$files" >&2
  exit 1
fi

if grep -nE '^[[:space:]]*![[:space:]]' .github/workflows/*.yml; then
  echo "Bash does not stop at a failing '! command'. Use if and exit in .github/workflows/*.yml." >&2
  exit 1
fi

git ls-files -z '*.sh' | xargs -0 -n 1 bash -n

if [ -x ./kravo ]; then
  # tests/cli.kv checks the same.
  git ls-files -z 'cli/*.kv' 'check/*.kv' 'vm/*.kv' 'compiler/*.kv' 'native/*.kv' 'tests/*.kv' 'apps/*.kv' 'examples/*.kv' 'lib/*.kv' 'android/*.kv' 'android/example/*.kv' |
    xargs -0 ./kravo fmt --check
fi

echo "Quick checks passed on '$branch'."
git status --short

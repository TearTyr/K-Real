#!/usr/bin/env bash
# Watch and inspect GitHub Actions runs from Termux without local compilation.
# Usage: bash scripts/ci-watch.sh [branch]
set -euo pipefail

if ! command -v gh > /dev/null 2>&1; then
  echo "Install GitHub CLI first: pkg install gh && gh auth login" >&2
  exit 1
fi

branch="${1:-$(git rev-parse --abbrev-ref HEAD)}"
gh run list --branch "$branch" --limit 5

run_id=""
for _ in 1 2 3 4 5 6; do
  run_id="$(gh run list --branch "$branch" --limit 1 --json databaseId --jq '.[0].databaseId' || true)"
  if [ -n "$run_id" ] && [ "$run_id" != "null" ]; then
    break
  fi
  sleep 5
done
if [ -z "$run_id" ] || [ "$run_id" = "null" ]; then
  echo "No workflow run found yet for branch '$branch'." >&2
  exit 1
fi

echo "Watching CI run $run_id ..."
if gh run watch "$run_id" --exit-status; then
  echo "CI passed (run $run_id)."
else
  echo ""
  echo "=== Failed step logs (run $run_id) ==="
  gh run view "$run_id" --log-failed || true
  echo ""
  echo "Download failure logs/patches with:"
  echo "  gh run download $run_id -D .ci-artifacts/$run_id"
  exit 1
fi

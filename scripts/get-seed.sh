#!/usr/bin/env bash
# Downloads a file of the seed release and stops if its hash is not the one in bootstrap/seed.txt.
#
#   bash scripts/get-seed.sh OUT [NAME]
#
#   bash scripts/get-seed.sh kn                          the compiler for this machine
#   bash scripts/get-seed.sh kreal kreal-linux-x86_64    the reference
set -euo pipefail

seed="$(dirname "${BASH_SOURCE[0]}")/../bootstrap/seed.txt"
out="${1:-}"
name="${2:-}"
if [ -z "$out" ]; then
  echo "usage: get-seed.sh OUT [NAME]" >&2
  exit 1
fi
if [ -z "$name" ]; then
  case "$(uname -m)" in
    x86_64) name=kn-linux-x86_64 ;;
    aarch64 | arm64) name=kn-linux-arm64 ;;
    *) echo "The seed has no compiler for $(uname -m)" >&2; exit 1 ;;
  esac
fi

version="$(awk '$1 == "version" { print $2 }' "$seed")"
want="$(awk -v name="$name" '$2 == name { print $1 }' "$seed")"
if [ -z "$want" ]; then
  echo "bootstrap/seed.txt has no file '$name'" >&2
  exit 1
fi

# The file gets its name only when it is the right one.
part="$out.part"
trap 'rm -f "$part"' EXIT
curl -fsSL --retry 3 -o "$part" "https://github.com/TearTyr/K-Real/releases/download/v$version/$name"
got="$(sha256sum "$part" | cut -d ' ' -f 1)"
if [ "$got" != "$want" ]; then
  echo "$name of release $version has the wrong hash" >&2
  echo "  expected $want" >&2
  echo "  got      $got" >&2
  exit 1
fi
chmod +x "$part"
mv "$part" "$out"
echo "$out: $name of release $version"

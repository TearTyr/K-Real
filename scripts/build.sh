#!/usr/bin/env bash
# Builds ./kravo from this source, starting from the released compiler. No Rust needed.
#
#   bash scripts/build.sh
#
#   kn      the seed: the compiler of the last release (bootstrap/seed.txt)
#   k1      this compiler, but with the seed's machine code and runtime
#   k2      this compiler, made by itself; the tests in native/tests use it
#   kravo   the command, with the whole compiler inside
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

version="$(awk '$1 == "version" { print $2 }' bootstrap/seed.txt)"
if ! { [ -x kn ] && grep -q "^$(sha256sum kn | cut -d ' ' -f 1) " bootstrap/seed.txt; }; then
  bash scripts/get-seed.sh kn
fi
echo "kn is the compiler of release $version"

# Release 0.5.0 knows only files called .kr, so it gets a copy with those names.
# This goes away with the next release.
copy="$(mktemp -d)"
trap 'rm -rf "$copy"' EXIT
for f in compiler/*.kv native/*.kv native/rt/*.kv bridge/*.kv; do
  mkdir -p "$copy/$(dirname "$f")"
  sed '/^use /s/\.kv"/.kr"/' "$f" > "$copy/${f%.kv}.kr"
done
kn="$PWD/kn"
(cd "$copy" && "$kn" native/build.kr -o k1 --allow-fs)
mv "$copy/k1" k1

./k1 native/build.kv -o k2 --allow-fs
echo "k2 is the compiler of this source"
./k2 cli/kravo.kv -o kravo --allow-fs --allow-env --allow-run
echo "$(./kravo version) is ready: ./kravo"

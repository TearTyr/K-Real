#!/usr/bin/env bash
# Build, record how the VM runs a training script, then rebuild using that profile.
# Works with rustup, or with a distro Rust plus llvm-profdata (Termux: pkg install llvm).
# Compare the result with a plain build before using it: on x86-64 with Rust 1.97
# it sped up text and JSON but made recursion much slower.
set -euo pipefail
if [ "${1:-}" != "--local" ]; then
  echo "build_pgo.sh compiles Rust locally and is disabled by default (CI runs it in nightly.yml)." >&2
  echo "Pass --local only on a non-Termux build host." >&2
  exit 1
fi
if command -v rustup > /dev/null; then
  rustup component add llvm-tools-preview
fi
profdata="$(find "$(rustc --print sysroot)" -name llvm-profdata -type f | head -1)"
profdata="${profdata:-$(command -v llvm-profdata || true)}"
if [ -z "$profdata" ]; then
  echo "llvm-profdata not found (Termux: pkg install llvm)" >&2
  exit 1
fi
data="$(mktemp -d)"
trap 'rm -rf "$data"' EXIT
RUSTFLAGS="-Cprofile-generate=$data" cargo build --release --target-dir target/pgo
for _ in 1 2 3; do ./target/pgo/release/kreal run benchmarks/pgo_train.kr > /dev/null; done
"$profdata" merge -o "$data/merged.profdata" "$data"
RUSTFLAGS="-Cprofile-use=$data/merged.profdata" cargo build --release --target-dir target/pgo

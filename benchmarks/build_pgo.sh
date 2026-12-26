#!/usr/bin/env bash
# Build, record how the VM runs a training script, then rebuild using that profile.
set -euo pipefail
rustup component add llvm-tools-preview
data="$(mktemp -d)"
RUSTFLAGS="-Cprofile-generate=$data" cargo build --release --target-dir target/pgo
for _ in 1 2 3; do ./target/pgo/release/kreal run benchmarks/pgo_train.kr > /dev/null; done
profdata="$(find "$(rustc --print sysroot)" -name llvm-profdata -type f | head -1)"
"$profdata" merge -o "$data/merged.profdata" "$data"
RUSTFLAGS="-Cprofile-use=$data/merged.profdata" cargo build --release --target-dir target/pgo

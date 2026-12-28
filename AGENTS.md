# AGENTS.md

Concise contributor guide for AI coding agents working on **K-Real (`kreal`)**.

## Project Overview
- Zero-dependency Rust 2024 crate implementing the K-Real (`.kr`) dynamic language: Lexer → Parser → register bytecode compiler (`src/kir.rs`) → register VM (`src/vm.rs`), with `.gec` v3 bundles.
- Self-hosted front end in `compiler/*.kr`, checked against Rust by a 3-stage bootstrap (`A == B == C`).
- Targets native CLI (`src/main.rs`) and embeddable/WASM library (`src/lib.rs`).
- Trademark principle: *"How you say it is how you code it"* (Python readability + Lua `end` blocks + C#-style clarity).

## Required Commands
```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --verbose
cargo test --locked --release --features gc-stress --test integration_tests
cargo build --release && python3 benchmarks/crossfuzz.py --bin target/release/kreal
cargo check --locked --lib --target wasm32-unknown-unknown
```

## Non-Negotiable Rules
1. Keep `#![forbid(unsafe_code)]` and zero external dependencies in `Cargo.toml` unless explicitly approved.
2. Never introduce `unwrap()`, `expect()`, or `panic!()` on untrusted `.kr` input—return `KError` with exact `line:col`. Use `checked_*` integer operations (including `checked_rem`).
3. Never silently coerce incompatible types (e.g., `5 + "hi"` must raise a runtime error).
4. Keep `print` raw and fast (zero diagnostic metadata); keep `show` diagnostic (`[elapsed] [line:N] [depth:D] [type] value`).
5. Preserve `Host` trait portability so `src/lib.rs` continues compiling cleanly on `wasm32-unknown-unknown`.
6. Use `#` for comments and `end` for blocks in `.kr` specs, tests, and examples, with LF line endings.
7. Any new recursive parser path must count against the nesting limit in `src/parser.rs`.
8. Keep `src/kir.rs` and `compiler/*.kr` byte-identical for `.gec` v3 while the v0.4 freeze holds.
9. A speed change must not change program output. Measure it with `benchmarks/ab.sh`; drop it if the gain is within noise.

## Key Layout
- `src/error.rs`, `src/token.rs`, `src/lexer.rs` — Front-end scanning & errors.
- `src/ast.rs`, `src/parser.rs`, `src/dump.rs` — Grammar, AST & parity dumps.
- `src/regcode.rs`, `src/kir.rs`, `src/gec.rs`, `src/verify.rs`, `src/bundle.rs` — Bytecode, compiler, `.gec` codec, verifier, bundler.
- `src/arena.rs`, `src/intern.rs`, `src/shape.rs`, `src/value.rs`, `src/stdlib.rs`, `src/vm.rs` — GC arena, interner, shapes, stdlib, VM.
- `src/fuse.rs` — Load-time superinstructions. A new one needs a fallback to the original code and a case in `benchmarks/difftest.py`.
- `compiler/*.kr` — Self-hosted front end.
- `tests/integration_tests.rs`, `tests/selfhost_tests.rs` — End-to-end and parity tests.

## Definition of Done
All four commands above pass cleanly, new behavior has integration tests in `tests/integration_tests.rs`, and `docs/SPEC.md` matches any changed language behavior.

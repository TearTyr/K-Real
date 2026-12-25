# AGENTS.md

Concise contributor guide for AI coding agents working on **K-Real (`kreal`)**.

## Project Overview
- Zero-dependency Rust 2024 crate implementing the K-Real (`.kr`) dynamic language: Lexer → Parser → Bytecode Compiler → Stack VM.
- Targets native CLI (`src/main.rs`) and embeddable/WASM library (`src/lib.rs`).
- Trademark principle: *"How you say it is how you code it"* (Python readability + Lua `end` blocks + C#-style clarity).

## Required Commands
```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --verbose
cargo check --lib --target wasm32-unknown-unknown
```

## Non-Negotiable Rules
1. Keep `#![forbid(unsafe_code)]` and zero external dependencies in `Cargo.toml` unless explicitly approved.
2. Never introduce `unwrap()`, `expect()`, or `panic!()` on untrusted `.kr` input—return `KError` with exact `line:col`. Use `checked_*` integer operations (including `checked_rem`).
3. Never silently coerce incompatible types (e.g., `5 + "hi"` must raise a runtime error).
4. Keep `print` raw and fast (zero diagnostic metadata); keep `show` diagnostic (`[elapsed] [line:N] [depth:D] [type] value`).
5. Preserve `Host` trait portability so `src/lib.rs` continues compiling cleanly on `wasm32-unknown-unknown`.
6. Use `#` for comments and `end` for blocks in `.kr` specs, tests, and examples.
7. Any new recursive parser path must count against the nesting limit in `src/parser.rs`.

## Key Layout
- `src/error.rs`, `src/token.rs`, `src/lexer.rs` — Front-end scanning & errors.
- `src/ast.rs`, `src/parser.rs` — Grammar & AST.
- `src/value.rs`, `src/bytecode.rs`, `src/vm.rs` — Runtime representation, compiler & VM.
- `tests/integration_tests.rs` — End-to-end language tests.

## Definition of Done
All four commands above pass cleanly, new behavior has integration tests in `tests/integration_tests.rs`, and `docs/SPEC.md` matches any changed language behavior.

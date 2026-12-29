# K-Real (`kreal`) Agent Skill

Concise operating guide aligned with `AGENTS.md` and the v0.5 Master Plan.

## Non-Negotiable Rules
1. Core `Cargo.toml` stays zero-dependency with `#![forbid(unsafe_code)]`. `unsafe` lives only in `crates/kreal-wasm` and `crates/kreal-jit`.
2. No `.unwrap()`, `.expect()`, `panic!`, `todo!`, `unimplemented!`, or `dbg!` in `src/`. Return `KError` with exact `line:col`. Use `checked_*` integer math (including `checked_rem`).
3. No implicit type coercion (`5 + "hi"` must error). `print` is raw/fast; `show` is diagnostic.
4. Rust 1.88+, edition 2024, LF line endings, `#` comments, `end` blocks.
5. Every syntax or bytecode change goes into both `src/` and `compiler/*.kr`; keep the 3-stage bootstrap byte-identical (`A == B == C`).
6. Release binary budget: **1,320,000 bytes** on x86-64 CI. Keep `Cargo.lock` synced with `Cargo.toml`.
7. Smallest complete change that works; never pad code. Pushing to `main` with an untagged version triggers a release.

## CI Branch Prefixes
`ci.yml` runs on pushes to `main`, `v0.3`, `v0.4`, `perf/**`, `gec/**`, `phase2/**`, `ssa/**`, `wasm/**`, `jit/**`, `ai/**`, and PRs to `main`.

## Required Verification Commands
```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --verbose
cargo test --locked --release
cargo test --locked --release --features gc-stress --test integration_tests
cargo check --locked --lib --target wasm32-unknown-unknown
cargo doc --locked --no-deps
```

## Key Docs
- `AGENTS.md` — contributor rules and layout
- `docs/SPEC.md` — language semantics and limits
- `docs/GEC.md` — `.gec` v3 binary format and opcodes
- `docs/PLAN.md` — roadmap and status

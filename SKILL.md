# K-Real (`kreal`) Agent Skill

Concise operating guide aligned with `AGENTS.md` and the Master Plan (`docs/PLAN.md`). The current goal is to remove Rust: the Rust code is frozen, and new work is written in K-Real (Part 1 of the plan).

## Non-Negotiable Rules
1. Core `Cargo.toml` stays zero-dependency with `#![forbid(unsafe_code)]`. `unsafe` lives only in `crates/kreal-wasm` and `crates/kreal-jit`.
2. No `.unwrap()`, `.expect()`, `panic!`, `todo!`, `unimplemented!`, or `dbg!` in `src/`. Return `KError` with exact `line:col`. Use `checked_*` integer math (including `checked_rem`).
3. No implicit type coercion (`5 + "hi"` must error). `print` is raw/fast; `show` is diagnostic.
4. Rust 1.88+, edition 2024, LF line endings, `#` comments, `end` blocks.
5. Every syntax or bytecode change goes into both `src/` and `compiler/*.kr`; keep the 3-stage bootstrap byte-identical (`A == B == C`).
6. Release binary budget: **1,320,000 bytes** on x86-64 CI. Keep `Cargo.lock` synced with `Cargo.toml`.
7. Smallest complete change that works; never pad code. Pushing to `main` with an untagged version triggers a release.

## CI Branch Prefixes
Test on `dev`, then fast-forward `main`. Topic branches are optional.
`ci.yml` runs on pushes to `main`, `dev`, `v0.3`, `v0.4`, `perf/**`, `gec/**`, `phase2/**`, `ssa/**`, `wasm/**`, `jit/**`, `ai/**`, `varia/**`, `infra/**`, `ci/**`, `refactor/**`, and PRs to `main`.

## Termux Verification Commands (GitHub Actions Source of Truth)
Do not run `cargo` on Termux. Validate locally with git/syntax checks and watch CI:
```bash
bash scripts/prepush-check.sh
bash scripts/ci-watch.sh
```

## Key Docs
- `AGENTS.md` — contributor rules and layout
- `docs/SPEC.md` — language semantics and limits
- `docs/GEC.md` — `.gec` v3 binary format and opcodes
- `docs/PLAN.md` — master plan and current status
- `docs/UI.md` — UI kit draft and prototype

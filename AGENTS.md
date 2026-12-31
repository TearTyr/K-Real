# AGENTS.md

Concise contributor guide for AI coding agents working on **Kravo**. `kravo` is the new command, written in Kravo; `kreal` is the old one, in Rust.

## Start here
The current goal is to remove Rust. Read Part 1 and the section GEC of `docs/PLAN.md`, take the first step in "The order" that is not done, and finish it before the next one.
- The Rust code (`src/`, `crates/`) is frozen: only fixes for wrong results. New work is written in Kravo.
- No new bytecode until Rust is gone. New library functions go into `native/` only. New syntax goes into `compiler/parser.kv` only and must give the bytecode of an older spelling (`docs/PLAN.md`, Spoken syntax).
- `compiler/`, `native/`, `examples/`, `apps/`, `benchmarks/` and `tools/fmt.kv` must stay readable for the released compiler and for Rust: no spoken forms there yet.
- You do not need Cargo: `bash scripts/build.sh` gets the released compiler (`bootstrap/seed.txt`) and builds `./kravo` and `./k2` from this source.

## Project Overview
- Zero-dependency Rust 2024 crate implementing the Kravo (`.kv`) dynamic language: Lexer → Parser → register bytecode compiler (`src/kir.rs`) → register VM (`src/vm.rs`), with `.gec` v3 bundles. Status and roadmap: `docs/PLAN.md`.
- Self-hosted front end in `compiler/*.kv`, checked against Rust by a 3-stage bootstrap (`A == B == C`).
- Targets native CLI (`src/main.rs`) and embeddable/WASM library (`src/lib.rs`).
- Trademark principle: *"How you say it is how you code it"* (Python readability + Lua `end` blocks + C#-style clarity). New words, functions and tools must pass it: read the line aloud, and it should be close to what a person would say. Words before symbols, and one way to say each thing.

## Termux & CI Workflow (GitHub-Only Builds)
Development happens on Android/Termux without local Rust compilation. Push to a dedicated branch and let GitHub Actions run all authoritative checks:
```bash
bash scripts/prepush-check.sh
git push -u origin HEAD
bash scripts/ci-watch.sh
```

### Optional Desktop/CI Commands (not run on Termux)
```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --verbose
cargo test --locked --release
cargo test --locked --release --features gc-stress --test integration_tests
cargo build --release && python3 benchmarks/crossfuzz.py --bin target/release/kreal
cargo check --locked --lib --target wasm32-unknown-unknown
```

## Non-Negotiable Rules
1. Keep `#![forbid(unsafe_code)]` and zero external dependencies in `Cargo.toml` unless explicitly approved.
2. Never introduce `unwrap()`, `expect()`, or `panic!()` on untrusted `.kv` input—return `KError` with exact `line:col`. Use `checked_*` integer operations (including `checked_rem`).
3. Never silently coerce incompatible types (e.g., `5 + "hi"` must raise a runtime error).
4. Keep `print` raw and fast (zero diagnostic metadata); keep `show` diagnostic (`[elapsed] [line:N] [depth:D] [type] value`).
5. Preserve `Host` trait portability so `src/lib.rs` continues compiling cleanly on `wasm32-unknown-unknown`.
6. Use `#` for comments and `end` for blocks in `.kv` specs, tests, and examples, with LF line endings.
7. Any new recursive parser path must count against the nesting limit in `src/parser.rs`.
8. While both compilers exist (`src/` and `compiler/*.kv`), they must give identical bytes for what both can read. A fix to one goes into the other. The spoken forms are in `compiler/` only.
9. The release binary stays within 1,320,000 bytes (CI, x86-64).
10. Test on `dev`: push there, wait for CI, then fast-forward `main`. No pull request or topic branch is needed. A push to `main` with an untagged version publishes a release. Keep `Cargo.lock` in step with `Cargo.toml`.
11. A speed change must not change program output. Measure it with `benchmarks/ab.sh`; drop it if the gain is within noise.

## Key Layout
- `src/error.rs`, `src/token.rs`, `src/lexer.rs` — Front-end scanning & errors.
- `src/ast.rs`, `src/parser.rs`, `src/dump.rs` — Grammar, AST & parity dumps.
- `src/regcode.rs`, `src/kir.rs`, `src/gec.rs`, `src/verify.rs`, `src/bundle.rs` — Bytecode, compiler, `.gec` codec, verifier, bundler.
- `src/arena.rs`, `src/intern.rs`, `src/shape.rs`, `src/value.rs`, `src/stdlib.rs`, `src/vm.rs` — GC arena, interner, shapes, stdlib, VM.
- `src/vm/fast.rs` — Fast loop for plain cases; `Vm::step` in `src/vm.rs` handles the rest and defines the behavior.
- `src/fuse.rs` — Load-time superinstructions. A new one needs a fallback to the original code and a case in `benchmarks/difftest.py`.
- `src/needs.rs`, `src/provide.rs` — Clause checks and test stand-ins.
- `src/project.rs` — `kreal.toml` and `kreal doc`.
- `build.rs` — Leaves unwind tables out of the release binary on glibc Linux.
- `src/store.rs`, `src/cache.rs`, `src/ownership.rs`, `src/testkit.rs` — Hashing, cache, ownership analysis, test kit.
- `src/ssa.rs`, `src/lir.rs`, `src/wasm_emit.rs`, `src/emit_*.rs` — SSA, register allocation, WASM and native backends.
- `compiler/*.kv` — Self-hosted front end.
- `cli/` — The `kravo` command, in Kravo. Tests: `tests/cli.kv`.
- `bridge/` — Files of other languages in a Kravo program (`docs/PLAN.md`, Bridge). `read.kv`, `make.kv` and `calls.kv` are inside the compiler. Tests: `tests/bridge/`, `test_bridge` in `tests/cli.kv`.
- `native/` — Native compiler in Kravo (`docs/NATIVE.md`). It must match the reference or refuse; check with `native/tests/native.py` and `progfuzz.py`.
- `FILE.kv.out`, `FILE.kv.err` — What the reference prints for `FILE.kv`; `FILE.kv.in` and `FILE.kv.args` are its input and arguments. Only `native.py --save` with the reference writes them. Never save what new code prints.
- `apps/*.kv`, `apps/lib/ui.kv` — Programs and the UI prototype (`docs/UI.md`), written in Kravo.
- `tests/integration_tests.rs`, `tests/selfhost_tests.rs` — End-to-end and parity tests.

## Definition of Done
`scripts/prepush-check.sh` passes, GitHub Actions CI is green on the branch/PR, new behavior has integration tests in `tests/integration_tests.rs`, and `docs/SPEC.md` matches any changed language behavior.

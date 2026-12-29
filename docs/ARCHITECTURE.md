# Architecture & Developer Guide

Every `.kr` script passes through a clean 4-stage pipeline:

```text
Source (.kr) ──► Lexer ──► Parser (AST) ──► Register Bytecode Compiler (kir.rs) ──► Register VM (vm.rs) ──► Host (Native / Test / WASM)
```

Self-hosted front end (`compiler/*.kr`) produces byte-identical `.gec` v3 bundles, verified by a 3-stage bootstrap (`A == B == C`) in CI.

## File-by-File Guide (Where to Develop)

| File | Responsibility | How to Extend It |
|---|---|---|
| `src/error.rs` | `KError` with `ErrorKind`, `message`, `line`, `col`. | Add error kinds or richer diagnostics. |
| `src/token.rs` | `TokenKind`, `TemplatePart`, keyword lookup. | Add new keywords or operators here first. |
| `src/lexer.rs` | UTF-8 text → `Token`s with `line:col`, `#` comments, `{expr}` interpolation. | Add hex/binary/raw/multiline strings here. |
| `src/ast.rs` | AST types (`Stmt`, `Expr`, `BinOp`, `UnaryOp`, `MatchArm`, etc.). | Add nodes for new syntax. |
| `src/parser.rs` | Recursive-descent parser with nesting (`64`) and op (`500`) caps. | Keep every recursive path counted against `MAX_NESTING`. |
| `src/dump.rs` | Deterministic token/AST dumps for Rust ↔ K-Real parity checks. | Update alongside `compiler/lexer.kr` and `compiler/parser.kr`. |
| `src/regcode.rs` | Fixed-width 32-bit register opcodes (`0..=49` single, `50..` + AUX). | Bump `.gec` version and sync `verify.rs`, `gec.rs`, `docs/GEC.md`, and `compiler/*.kr`. |
| `src/kir.rs` | AST → register bytecode compiler (`Program`, `FuncCode`, locals, upvalues, ICs). | Mirror changes in `compiler/codegen.kr` while `.gec` v3 parity holds. |
| `src/gec.rs` / `src/verify.rs` / `src/bundle.rs` | `.gec` v3 codec (IEEE CRC32), bytecode verifier, and multi-file bundler. | Enforce every table/register/jump limit in `verify.rs`. |
| `src/fuse.rs` | Load-time VM-private superinstructions with fallback to original code. | Add fallback + case in `benchmarks/difftest.py`. |
| `src/arena.rs` / `src/intern.rs` / `src/shape.rs` / `src/fasthash.rs` | Iterative tri-color mark-sweep GC, string interner, hidden shapes, fast map hasher. | Run `--features gc-stress` on any change touching GC roots or inline fields. |
| `src/value.rs` / `src/stdlib.rs` / `src/json.rs` | 16-byte `Value`, `InlineText`, `MapRepr`, stdlib modules, JSON codec. | Never silently coerce incompatible types; use `checked_*` math. |
| `src/vm.rs` | Register VM with shape/field/method/map ICs, pure `map`/`filter` kernels, closures, `try/catch`, fuel cap. | Split hot/cold paths carefully; verify with `benchmarks/difftest.py` and `benchmarks/ab.sh`. |
| `src/lib.rs` | `Host` trait, `NativeHost`, `BufferHost`, `Session`, embedding entry points. | Keep `wasm32-unknown-unknown` compiling cleanly. |
| `src/main.rs` | CLI (`repl`, `run`, `test`, `build`, `check`, `dump`, `dis`, `version`, `help`). | Keep fs/env sandboxed behind `--allow-fs` / `--allow-env`. |
| `src/needs.rs` / `src/provide.rs` | `needs`/`fails` checks and `provide` test stand-ins. | Update the visibility rules in `docs/SPEC.md` with the checker. |
| `src/store.rs` / `src/cache.rs` | Content hashes, capability inference, compile cache. | Never run an untrusted cache. |
| `src/ownership.rs` / `src/testkit.rs` | Escape analysis; deterministic test host and replay. | Analysis only; it does not change execution. |
| `src/ssa.rs` / `src/lir.rs` | Flat SSA with folding, GVN and DCE; linear-scan allocation. | Pure integer code only for native output. |
| `src/wasm_emit.rs` / `src/emit_arm64.rs` / `src/emit_x64.rs` / `src/emit_elf64.rs` | WASM, machine code and ELF64 output. | Compare results against the VM. |
| `crates/kreal-jit/` | Isolated W^X JIT, standalone. | Not wired into `kreal`. |
| `compiler/*.kr` | Self-hosted front end (`lexer.kr`, `parser.kr`, `codegen.kr`, `gec.kr`, `bundler.kr`, `build.kr`). | Must pass 3-stage bootstrap (`A == B == C`) and match Rust byte-for-byte. |
| `crates/kreal-wasm/` | Thin FFI shim keeping core `kreal` `#![forbid(unsafe_code)]`. | Keep `MAX_SRC_BYTES` / `MAX_OUT_BYTES` / `MAX_DOM_OPS` caps intact. |
| `tests/integration_tests.rs`, `tests/selfhost_tests.rs` | End-to-end, GC-stress, and Rust ↔ K-Real parity tests. | Add tests for every fix and feature. |

## Portability & Safety
- Core `Cargo.toml` stays zero-dependency with `#![forbid(unsafe_code)]`.
- Platform differences live strictly behind `Host` in `src/lib.rs` (`wasm32-unknown-unknown`, Android/Termux, iOS, desktop).
- Any future W^X native JIT belongs in an isolated crate (`crates/kreal-jit/`), mirroring `crates/kreal-wasm/`.

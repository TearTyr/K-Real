# Architecture Plan — v0.5+ (Flat SSA IR, GVN, Wasm & PGO JIT)

This document aligns the long-term compiler vision with K-Real's hard engineering constraints:
1. Core crate (`kreal`) keeps `#![forbid(unsafe_code)]` and **zero external dependencies**.
2. Development works smoothly from **Termux (`aarch64-linux-android`)** via GitHub Actions CI
   (branches matching `gec/**`, `perf/**`, `phase2/**`, `ai/**`, or PRs to `main`).
3. Every phase ends at a measurable, green gate—no big-bang rewrite.

## Reality Checks (Design Constraints)
- **JIT requires executable memory (`W^X`):** Mapping RW -> RX pages (`mmap`/`mprotect`) and
  flushing the instruction cache (`icache` on ARM64) cannot live inside `#![forbid(unsafe_code)]`.
  Isolate all `unsafe` JIT memory management in a separate workspace crate (`crates/kreal-jit/`),
  mirroring how `crates/kreal-wasm/` keeps core `kreal` safe.
- **What Wasm wins vs native startup:** K-Real's native VM already starts in ~3.3 ms (vs Python's
  11.0 ms). Emitting `.wasm` directly gives **portable, sandboxed AOT artifacts** for browser,
  Node, and WASI targets—it does *not* beat a native register VM on cold startup if wrapped in a
  second VM. Native cold startup stays owned by `.gec` + register VM (or later native AOT).
- **"Zero-RAM / zero front-end overhead" in practice:** We get near-zero allocation overhead by
  using **flat index-addressed `Vec` / list arenas** (no boxed AST/IR node trees, no pointer
  chasing) and **lowering straight from `.gec` v3 bytecode** instead of duplicating the parser.

## Progressive Pipeline

```text
Source (.kr)
  -> [v0.4, self-hosted] lexer.kr -> parser.kr -> codegen.kr -> gec.kr (.gec v3)
  -> [v0.5, shared IR]   HIR (typed bytecode ops) -> MIR (flat SSA + GVN + LICM + DCE)
                         -> LIR (linear-scan regalloc + deopt snapshots)
  -> [v0.6, dual backend]
       ├── Backend A (zero-dep, safe): Direct .wasm AOT emitter (browser / WASI)
       └── Backend B (crates/kreal-jit): PGO trace/fn JIT (ARM64 first, then x86_64)
```

### Shared Flat SSA IR (LuaJIT-inspired layout, MLIR-style progressive lowering)
Instead of heap-allocated graph nodes, every instruction lives in a single flat array of fixed
records (referencing prior results by `u16`/`u32` slot index, with side-tables only for constants,
snapshots, and debug spans):

- **HIR (High IR):** 1:1 lowered from verified `.gec` v3 functions or hot traces. Preserves
  K-Real semantics (`GetField`, `CallMethod`, `AddChecked`, `RangeIter`, `GuardShape`).
- **MIR (Guarded Flat SSA):**
  - Speculative type/shape guards (`GuardInt`, `GuardFloat`, `GuardShape`, `GuardNotNone`)
    feeding cold deopt exits back to the register VM.
  - **GVN (Global Value Numbering):** Hash-consed `(op, lhs_ref, rhs_ref)` table over pure
    ops and guards in dominator/trace order—eliminates redundant loads, shape checks, and math,
    paired with constant folding and DCE.
  - **Inline checked arithmetic:** Keep K-Real's strict overflow rules (`checked_add`,
    `checked_sub`, `checked_mul`, `checked_rem`) using CPU overflow flags (`adds`/`b.vs` on
    ARM64, `add`/`jo` on x86_64) jumping to a cold deopt/error stub—fast path is 1-2 instructions.
  - **LICM & Range narrowing:** Hoist invariant guards and constants out of loops; keep loop
    counters unboxed `i64`.
- **LIR (Low IR):** Flat linear-scan register allocation onto target registers (or Wasm locals)
  with compact side-exit snapshots (bytecode `ip` + live register map).

## Phased Milestones & Gates

### v0.4 — Self-Hosted `.gec` Compiler (Current)
- Finish `compiler/gec.kr`, `compiler/codegen.kr`, `compiler/build.kr`.
- Gate: 3-stage bootstrap (`A == B == C`) and byte-identical `.gec` v3 vs Rust across corpus.

### v0.5 — Flat SSA IR & Optimizer (Pure Safe Rust + Optional K-Real Mirror)
- **v0.5.1:** Add `src/ssa.rs`: flat `SsaFunc` / `SsaInst` arena, HIR lowering from `.gec` v3,
  and deterministic IR text dumper (`kreal dump --ir`). Gate: dump + round-trip verifier pass.
- **v0.5.2:** Add MIR passes: constant folding, GVN (hash-consed CSE + guard deduplication),
  DCE, and invariant guard hoisting. Gate: pass tests prove eliminated redundant math/guards
  with identical VM output (including overflow/type errors and `print` vs `show`).
- **v0.5.3:** Add a flat SSA interpreter/checker inside tests to fuzz MIR equivalence against
  the register VM across 1,000+ seeded programs.

### v0.6 — Dual Backends
- **v0.6.1 — Direct `.wasm` AOT Emitter (`src/wasm_emit.rs`, zero-dep, `#![forbid(unsafe_code)]`):**
  - Lowers a clean numeric/control-flow subset first (functions, `i64`/`f64`, loops, WASI
    `fd_write` for `print`), then linear-memory runtime helpers for lists/maps/text.
  - Gate: `kreal build --target wasm app.kr -o app.wasm` validates and runs identically under
    Node/Wasmtime on CI.
- **v0.6.2 — Profile-Guided JIT (`crates/kreal-jit/`, isolated unsafe shim):**
  - Add lightweight per-loop / per-function hot counters and type feedback in `src/vm.rs`
    (zero extra work on cold scripts so startup stays ~3.3 ms).
  - Target **ARM64 (`aarch64`) first** (matches Termux phone and macOS runners natively), then
    **x86_64** (matches Linux CI).
  - Strict `W^X`: allocate RW, emit machine code, `mprotect` RX, flush icache before call.
  - Priority benchmarks (where PGO currently trails Python after startup):
    `objects` (0.46x), `text_ops` (0.71x), `fib` (0.73x), `trees` (0.97x).
  - Gate: differential tests match VM on every overflow, div-by-zero, deopt, and GC safepoint.

### v0.7+ — Self-Hosted Backends & Native AOT
- Port `ssa.kr` / `wasm_emit.kr` once the Rust reference IR stabilizes, keeping K-Real able to
  compile its own `.gec` and `.wasm` outputs with zero external tools.

# K-Real plan

Updated 31 December 2026. Current version: 0.4.0.

**Identity:** how you speak is how you code. A borrowed idea comes in only if it keeps the core small, safe, dependency-free and readable out loud.

**Where it stands:** the fusion features below are built. The 15 ms performance target is **not** met.

Working rules are in [`../AGENTS.md`](../AGENTS.md).

## Built

- Self-hosted front end and 3-stage bootstrap.
- Content hashing, capability inference, store cache, test kit with replay tokens.
- Ownership analysis, zero-copy JSON.
- SSA, register allocation, WASM, ARM64, x86-64 and ELF64 backends for pure integer code.
- An isolated JIT crate, not wired into `kreal`.
- Faster dispatch: about 11 to 15% less time on loop and call heavy code.
- `needs`, `fails`, `provide`, `defer`, `raise`, literal `comptime`, `example`, `kreal map --caps` and `--diff` (see [`SPEC.md`](SPEC.md)).
- `kreal check` lints (`use-before-set`, `dead-code`, `unused-import`, `defer-raise`, `empty-test`), `kreal test --mutate`, `kreal build --cache`, and `kreal explain`.
- Self-recursive calls (`CallSelf1`) in SSA, ARM64, x86-64, and `kreal-jit` (tested on `fib`).
- Opcode table parity check between `src/regcode.rs`, `compiler/codegen.kr`, and `compiler/bundler.kr`.
- CI speed floor (0.85 times Python), per-benchmark budgets (`benchmarks/budgets-*.tsv`), and binary size limit (1,320,000 bytes; about 1,304,000 on Rust 1.100, x86-64).

- Heap limit (`--max-memory`), collection driven by bytes as well as object count, growable text and constant-time map removal, guarded by the `text_build` and `map_churn` benchmarks.
- `use py`: Python calls, object handles and timeouts ([PYTHON.md](PYTHON.md)).

`defer` and `raise` use instruction `Raise` (49) without a `.gec` version bump. Older binaries should reject it as unknown; this is not tested.

## Performance

Target: every micro-benchmark at or under 15 ms on CI x86-64 and ARM64. The interpreter alone is unlikely to close the gap, so native code is the route:

1. ~~Add self-recursive calls to the SSA backend and test `fib` through `kreal-jit` against the VM.~~ (Done for single-arg `CallSelf1`.)
2. Range loops hardened in `crates/kreal-jit/src/ranges.rs` (register-clobber/target reset + trampoline removal) and positive-const div/mod guards skipped in `emit_arm64.rs`/`emit_x64.rs`. Still open: top-level global integer loop outlining (`loop_top.kr`) and register-resident locals.
3. **Decision:** Keep `kreal` zero-dependency and `#![forbid(unsafe_code)]`; keep `kreal-jit` as a separate binary until native coverage spans loops, `f64`, and calls.
4. String scan kernel prefilter (`bytes_contains`), `K_SUB`/`G_K_LT` superinstructions, GC `scanned` accounting for maps/instances, and inline map index fast paths landed. Still open: homogeneous integer lists (`IntList`).
5. Add hot counters only once there is native code to switch to.

Baseline ceilings are tracked in `benchmarks/budgets-aarch64.tsv` and `benchmarks/budgets-x86_64.tsv` (~1.25x CI baseline; 15 ms goal not met yet).

## Language fusion

| Source | Idea | Status |
|---|---|---|
| Blood | `needs`, `fails`, `provide` | Built |
| Blood | Content-addressed definitions | Hashing exists |
| Blood | Property tests, model checker, `@derive` | Not started |
| Rust | Ownership without lifetime syntax | Analysis only |
| Rust | `?` error passing | Dropped: errors already propagate |
| Zig | `comptime` | Literal arithmetic only |
| Zig, Go, Swift | `defer` | Built |
| Zig | Incremental compilation | Not started |
| Go, Blood | `parallel`, `race`, `timeout` | Not started |
| Swift, Blood | Linear resources | Not started |
| Swift | Protocols | Not started |
| Nim | Metaprogramming | Not started |
| V, Nim, Crystal | Readable syntax sugar | Later |

Ruled out: lifetime syntax and hidden GC pauses. Skipped: explicit allocators, ARC, autofree, static typing. LLVM or C output may only ever be optional.

## Next actions

1. Keep fuzzers updated with new syntax (`example` added alongside `defer`, `raise`, `comptime`, clauses).
2. Tighten `benchmarks/budgets-*.tsv` toward the 15 ms target.
3. Generate one opcode table for the VM, verifier, disassembler and bundler (parity test exists; generation not started).
4. Extend native/JIT coverage from `fib` to loops over ranges and top-level variables, with VM deopt.
5. Linear resources.

## Backlog

- **Tooling:** `kreald` warm daemon, `--changed`, `@budget`, property tests, a small model checker, seeded hashing (`--cache`, `SKILL.md`, `kreal fmt` and the `use py` bridge exist).
- **`.gec` v4:** per-function chunks, fused compare-and-branch, field superinstructions, carry `provide`.
- **Hardening:** escape checks on every call, capability capture, overflow fuzzing, cache re-verification, daemon isolation, replay tokens bound to source and compiler version.
- **Runtime:** two-generation nursery collector, typed lists.
- **Native:** `f64` and calls, a lean `kreal-rt`, SIMD kernels, register VM with inline caches, baseline then profile-guided JIT, differential fuzzing.
- **Before 1.0:** structured concurrency, `@derive` and packages, then freeze syntax, ABI, bytecode and standard library.

## Proposed, not decided

- Enforce `needs` at run time with a capability mask per call.
- Run clause checks in `test` and `build`.
- Real error values with a tag and a message; clauses on model methods.
- Function-level `comptime` with a step limit.
- Shrink the binary: the standard library's backtrace code is about 160 KB.
- Language: `expect`/`promise` contracts, `unreachable`, unit warnings from names, `within N steps` (`example`, `map --diff`, and `explain` exist).

### Checks for `kreal check`

`src/lint.rs` implements `use-before-set`, `dead-code`, `unused-import`, `defer-raise`, and `empty-test`. A check that cannot prove its finding stays quiet, ships with a program it must flag and a near-identical one it must accept, and never applies a fix on its own.

- **Errors:** use before set.
- **Warnings:** redundancy, dead code, shadowing, raising cleanup, loops that cannot end, recursion without a base case, tests that assert nothing.
- **CI:** both compilers agree, optimized and plain builds agree, size and speed budgets hold.
- **On demand:** mutation testing (`kreal test --mutate`, fuel-capped in `src/mutate.rs`).

Where possible, write lints in `compiler/*.kr` over one shared fact table.

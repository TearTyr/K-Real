# K-Real plan

Updated 29 December 2026. Current version: 0.4.0.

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
- `needs`, `fails`, `provide`, `defer`, `raise`, literal `comptime`, `kreal map --caps` (see [`SPEC.md`](SPEC.md)).
- CI speed floor (0.85 times Python) and binary size limit (1,320,000 bytes; 1,212,752 on Rust 1.97, x86-64).

`defer` and `raise` use instruction `Raise` (49) without a `.gec` version bump. Older binaries should reject it as unknown; this is not tested.

## Performance

Target: every micro-benchmark at or under 15 ms on CI x86-64 and ARM64. The interpreter alone is unlikely to close the gap, so native code is the route:

1. Add self-recursive calls to the SSA backend and test `fib` through `kreal-jit` against the VM.
2. Add loops over ranges and top-level variables, then deoptimization back to the VM.
3. Decide how `kreal` calls the JIT: an off-by-default feature with an updated policy gate, or a separate binary. A plain dependency breaks the zero-dependency gate.
4. Add homogeneous list storage and string scan kernels.
5. Add hot counters only once there is native code to switch to.

ARM64 has not been timed.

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

1. Extend the fuzzers to `defer`, `raise`, `comptime` and the clauses.
2. Set per-benchmark budgets from CI numbers.
3. Generate one opcode table for the VM, verifier, disassembler and bundler.
4. Self-recursive calls in SSA, proven with `fib` through the JIT.
5. Linear resources.

## Backlog

- **Tooling:** `--cache` in the CLI (never run untrusted caches), `kreald` warm daemon, `--changed`, `@budget`, property tests, a small model checker, `SKILL.md`, seeded hashing, `kreal fmt`.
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
- Language: `example` lines on functions, `expect`/`promise` contracts, `unreachable`, unit warnings from names, `within N steps`, capability diff between commits, `kreal explain`.

### Checks for `kreal check`

None are built. A check that cannot prove its finding stays quiet, ships with a program it must flag and a near-identical one it must accept, and never applies a fix on its own.

- **Errors:** use before set.
- **Warnings:** redundancy, dead code, shadowing, raising cleanup, loops that cannot end, recursion without a base case, tests that assert nothing.
- **CI:** both compilers agree, optimized and plain builds agree, size and speed budgets hold.
- **On demand:** mutation testing, once a step limit exists.

Where possible, write lints in `compiler/*.kr` over one shared fact table.

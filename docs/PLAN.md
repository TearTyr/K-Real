# VARIA Master Plan v2.2
## A mobile-first, cross-platform programming language and application ecosystem
### Formerly K-Real — integrated revision of the original 30-section Master Plan v1.2

> **Working brand:** Varia (not trademark/domain-cleared; conduct legal and ecosystem checks before public launch).
> **Existing repository:** https://github.com/TearTyr/K-Real
> **Planning baseline:** original K-Real Master Plan v1.2 plus a public GitHub repository review.
> **What is built:** see [Current status](#current-status-30-december-2026). Numbers in the preserved v1.2 sections are from the older snapshot.
> **Important distinction:** the existing compiler, VM, source format, CLI, and repository still use K-Real names. Varia is the proposed public identity and target architecture, not a claim that the migration has already happened.
> **Compatibility rule:** preserve `.kr`, `.gec`, `.krc` loading, existing `kreal` CLI behavior, and the self-hosted bootstrap while the rebrand is implemented incrementally.

---

## Current status (31 December 2026)

This section says what is built. Update it with each merge. The rest of the document says what is wanted.

Phase numbers changed. "Phase 5" and "Phase 6" in branch names and commits use the old list in section 25. The list in section N is the one to follow.

| Section N phase | State | What exists | What is missing |
|---|---|---|---|
| 0. Repository truth and brand | Partly done | Baseline below | Varia name clearance; no rebrand before it |
| 1. Core and toolchain gaps | **Done** | One opcode table (`scripts/gen_opcodes.py`), `kreal.toml` in `run`/`test`/`check`/`build`/`doc`, `fmt`, `doc`, `clean`, `build --changed`, multi-file cache, JSON errors, `doctor --json` | |
| 2. Integration bridge | Started | `use py`: calls, objects, timeouts, `needs {py}` ([PYTHON.md](PYTHON.md)) | Termux and native-wheel tests, C ABI, Android bindings, .NET |
| 3. UI and renderer | Paused until the move to Varia | Specification ([UI.md](UI.md)) and prototype in K-Real (`apps/lib/ui.kr`): retained tree, state, layout, focus, taps, semantics, partial repaint | Text fields, scrolling, theming, pixel renderer, GPU backend, tests on a phone |
| 4. Android vertical slice | Not started | `aarch64-linux-android` compile check in CI | Everything else; needs the Android SDK and a device |
| 5 to 9 | Not started | | |

Work done under the old numbering: real applications in `apps/` (old Phase 5), the Python bridge (old Phase 6), and heap limits with byte-driven collection.

### Baseline

- **Commit:** `4d778fe` on `main`. [CI run](https://github.com/TearTyr/K-Real/actions/runs/52811591970): every job passed: policy, tests and bootstrap (x86-64, ARM64), fuzz, targets, benchmarks (x86-64, ARM64), Windows and macOS.
- **Before that:** CI on `main` failed at `4d10dbb` (formatting and one bootstrap step). The merge fixed both.
- **Binary:** 1,187,656 of 1,320,000 bytes (x86-64, Rust 1.100).
- **Speed:** the 15 ms target is not met. On 31 December the VM got a fast loop (`src/vm/fast.rs`): 36% fewer instructions on average over the suite, half or less on number loops, calls and fields. Still over 15 ms on a busy x86-64 cloud machine: `fib` 31, `map_ops` 30, `text_ops` 30, `trees` 23, `loop_fn` 22, `json_records` 20, `list_ops` 18, `loop_top` 18, `nbody` 16. At these sizes no benchmark was slower than Python. The comparison under "Goal" is from before this change.

### Goal

A language that reads the way you say it, runs as fast as [Blood](https://github.com/anomalyco/blood), stays small, and needs nothing but itself. K-Real gets there first; the rename to Varia, the UI and the Android host come after.

Measured on 30 December 2026 on a shared x86-64 cloud machine: 12 programs, best time of each, geometric means. K-Real ran on its VM, version 0.4.0.

| | K-Real | Python 3.13 | Lua 5.4 | LuaJIT | Blood 0.0.28 | C (Clang -O3) |
|---|---:|---:|---:|---:|---:|---:|
| Speed, large programs | 1x | 0.82x | 1.9x | 7.4x | 21x | 19x |
| Speed, small programs | 1x | 0.53x | 1.7x | 4.3x | 9.1x | 8.3x |
| Download | 1.3 MB | | 0.4 MB | 0.6 MB | 149.7 MB | 86.2 MB |
| Compile "hello", nothing cached | 1.9 ms | | | | 586 ms | 55 ms |

K-Real already won on size and compile time. Speed was the gap, and a faster VM could not close it: Lua's VM is only twice as fast. Native code can. On 31 December native builds reached 17x the speed of the VM on the same programs, against 14x for Blood ([table](NATIVE.md#speed)).

### Next

1. **Own native compiler** ([NATIVE.md](NATIVE.md)): written in K-Real, straight to machine code, with no Clang, C, assembler or linker.
   1. *(Done)* A real number program (functions, `if`, `while`, `print`) runs on x86-64 with the VM's exact output.
   2. *(Done in CI)* The same on ARM64, tested in CI and then on a phone in Termux. Phones are the main target, so this comes before more language features.
   3. *(Done, except `py` and `dom`)* Floats, lists and models. Then text, maps, closures and errors.
   4. *(Ahead of Blood on average since 31 December)* The optimizer. Mean speed against the VM: 17x, Blood 14x. Target: level with it on every one of the 12 programs. Gaps left: `quicksort` 1.3x, `map_ops` 1.2x, `sieve` 1.1x. It also makes the compiler build itself about 30% slower.
   5. *(Compiles itself since 31 December, on x86-64 and ARM64)* The compiler compiles itself, and Rust is no longer needed (section Q.2). Still in Rust: the `kreal` command with its VM, tests, formatter and package tools.
2. **Speed of the VM.** It stays the reference and runs scripts and the compiler. Target: level with Lua, and 15 ms or less on the benchmark suite. Not ahead of item 1.
3. **Memory:** cheaper allocation, for the VM and the native runtime. Section S rules out hidden collector pauses, and the first native collector stops the program while it works. Measure those pauses on a phone, then choose between collecting in small steps and freeing at once what provably has one owner.
4. **Language and library growth.** Compare with Blood, Zig, Bun and others, and add what passes the say-it-aloud test. In `std/*.kr` where possible. First one: `user.address.city otherwise "unknown"`.
5. **Size.** `kreal` stays under 1,320,000 bytes. New features go into K-Real code before Rust code.
6. Test `use py` on Termux ARM64.

Later, as Varia:

1. Try the UI prototype on a phone in Termux and settle the open questions in [UI.md](UI.md).
2. Text fields and scrolling in the prototype, then a pixel renderer behind the same paint step.
3. Android host (section N, Phase 4).

### Branches

`main` is released code. `dev` is where work is tested: push to `dev`, wait for CI, then fast-forward `main`. No pull request is needed. Delete topic branches once they are on `main`.

---

## v2.2 direction and precedence

This document keeps the original 30-section plan and its technical baseline. The additions below refine and extend it. Where the new direction conflicts with an older roadmap priority, this v2.0 direction takes precedence:

1. **Mobile-first, not Android-only.** Android is the primary development and validation environment because the project is already developed from an ARM64 Android phone using Termux. Windows, Linux, Android, WebAssembly/browser, and practical ARM devices are first-class targets. Apple platforms are explicitly outside the product's supported-target commitment; do not spend roadmap effort on iOS/macOS application SDKs.
2. **Phone-only development is a product requirement.** A developer must be able to create, edit, test, debug, build, package, and manage a real project using only an Android phone. Desktop access may improve convenience but must not be required for the ordinary workflow.
3. **Varia is a language plus platform.** The ambition is a practical, dynamic, approachable systems-and-application language combining Python-like speed of expression with Rust-inspired safety, predictable performance, and tooling. It is not a promise to replace Rust or Python in every workload.
4. **Integrations are a core feature.** Varia should interoperate with existing ecosystems rather than require developers to rewrite everything: Python/PyPI, .NET (C#/F#/CLR), C ABI, Rust libraries during transition and thereafter as foreign libraries, Java/Kotlin Android APIs, JavaScript/TypeScript and Web APIs, native system libraries, assembly/machine-level interfaces, databases, cloud services, and sandboxed plugins.
5. **UI and rendering are independent platform layers.** A first-class declarative, reactive, retained UI framework and portable renderer are required for polished native applications. They must not be placed inside the compiler's zero-dependency core.
6. **Bootstrap, then become self-reliant.** Use the existing Rust implementation as temporary bootstrap infrastructure. The destination is a Varia-written compiler, runtime, standard library, and toolchain that can build and maintain themselves without requiring Rust. Preserve the useful repository architecture and tests during the transition, but do not freeze Rust into the permanent design.
7. **Own the language paradigm.** Varia must not be defined as an object-oriented language or as a functional-language clone. Design an original, coherent programming model that supports dynamic, direct expression while retaining explicit safety, concurrency, and low-level escape hatches. Do not prematurely force a paradigm label before its semantics are specified and tested.
8. **Read and interoperate broadly.** Varia should be able to parse, inspect, call, embed, or exchange data with other languages and formats through explicit adapters. Assembly and machine-code access are advanced backend capabilities, not a shortcut around verification or a requirement for ordinary users.
9. **Measure claims.** Performance, “better than GPUI,” broad device support, and ecosystem compatibility are goals to prove with reproducible benchmarks and real-device tests—not marketing claims made in advance.

### Brand and naming system (provisional)

- **Varia** — language and ecosystem.
- **Varia Language** — syntax, compiler, type/effect/capability model.
- **Varia Runtime** — VM, GC, verifier, native execution.
- **Varia SDK** — application and integration APIs.
- **Varia UI** — declarative/reactive interface framework.
- **Varia Render** — portable 2D rendering and text pipeline.
- **Varia Pocket** — first Android reference application and phone-based development companion.
- **Varia Studio** — later full development environment.
- **Varia Package** — package manager and registry.
- **Varia Bridge** — foreign-language and system interoperability.
- **Varia `.vr`** — proposed future source extension, only after compatibility and migration tooling exist.
- **`.kr` / `.gec` / `.krc`** — retain as supported legacy formats; `.gec` remains the current bytecode format until a justified format revision.

Do not rename every internal symbol or file immediately. First establish a single public brand, compatibility aliases, release metadata, documentation, and a migration tool. The repository URL and Rust crate/package identifiers may remain `K-Real`/`kreal` during the transition.

---

## Preserved v1.2 technical plan — original implementation baseline
### Programming Language, Self-Hosted Toolchain, and Complete Software Ecosystem

> **Status:** The following 30 sections preserve the original v1.2 plan and its K-Real-era names, paths, commands, and measured claims as a historical/current implementation baseline. The v2.2 amendments in this document define the forward-looking Varia direction and override conflicting future priorities.
>
> **Original repository:** https://github.com/TearTyr/K-Real
>
> **Last recorded baseline commit when v1.2 was written:** `b2a93a3` *(updated against December 30, 2026 repository snapshot: 136 files)*
>
> **Current Cargo version:** `0.5.0`
>
> **Last plan update:** December 30, 2026
>
> **Current bootstrap implementation language:** Rust (temporary; not the target architecture)
>
> **Primary development environment:** Android + Termux
>
> **Primary architecture:** ARM64 / AArch64
>
> **Language source extension:** `.kr`
>
> **Bytecode extension:** `.gec` *(legacy `.krc` still loads)*
>
> **Current bytecode version:** 3 *(decoders also accept v2)*
>
> **Minimum Rust version:** 1.88
>
> **Rust edition:** 2024
>
> **Critical interpretation:** These Rust version/edition facts describe only the current bootstrap repository snapshot. They are not requirements for Varia 1.0 or its long-term runtime. Rust is allowed during early development, but the final Varia toolchain must be buildable and runnable without Rust installed.

---

# 1. Project Vision

K-Real is the current implementation baseline for the planned Varia general-purpose programming language and software development ecosystem. The present Rust implementation is temporary bootstrap infrastructure, not a permanent language or runtime dependency.

The goal is not simply to create another programming language or a wrapper around an existing language.

K-Real should eventually become a language that can be used to build actual software, including:

- Command-line applications.
- Desktop applications.
- Android applications.
- System utilities.
- Developer tools.
- Automation scripts.
- Web applications and services.
- Libraries and reusable packages.
- Games and interactive applications.
- Development environments.
- Experimental programming tools.

The long-term goal is to provide a coherent development environment where developers can write, test, debug, build, package, and distribute software without assembling an unnecessarily complicated collection of external tools.

K-Real should remain:

- Lightweight.
- Understandable.
- Predictable.
- Portable.
- Secure by default.
- Easy to learn.
- Practical for real-world development.
- Capable of scaling to advanced applications.
- Open to experimentation and new programming concepts.

The project should not sacrifice its original simplicity just to compete with established programming languages.

Its identity should come from combining useful ideas into a consistent language and ecosystem.

## Main objectives

1. Develop a stable and understandable programming language.
2. Improve the compiler, runtime, and internal architecture.
3. Build a complete command-line development toolchain.
4. Support real desktop and Android software development.
5. Develop an official IDE or development environment.
6. Research useful ideas from existing open-source languages.
7. Introduce original language features where they provide meaningful benefits.
8. Build a reliable standard library.
9. Establish a package and dependency ecosystem.
10. Integrate with existing Python and PyPI packages.
11. Make K-Real capable of compiling and distributing real applications.
12. Progressively make K-Real capable of developing and maintaining its own ecosystem.
13. Preserve the self-hosted compiler and bootstrap guarantees.
14. Maintain excellent performance without making the language unnecessarily difficult to use.

---

# 2. Current Repository and Technical Baseline

Repository:

https://github.com/TearTyr/K-Real

Current known baseline (December 30, 2026 snapshot, 136 files):

- Cargo version: `0.5.0` across `kreal`, `crates/kreal-wasm`, and `crates/kreal-jit`.
- Minimum Rust version: `1.88`, edition `2024`.
- Build tuning: `.cargo/config.toml` sets `-Cllvm-args=--inline-threshold=75` to keep binary size well under the CI limit.
- Source files: `.kr`; bytecode files: `.gec` v3 (opcodes `0..=65`).
- Core implementation: 36 modules in `src/` organized as a strict dependency-free DAG.
- Self-hosted front end & tooling: 8 files in `compiler/*.kr` plus `tools/fmt.kr`.
- Isolated unsafe crates: `crates/kreal-wasm` (browser playground `cdylib`) and `crates/kreal-jit` (standalone W^X JIT runner).
- Test suites: `tests/cli_tests.rs`, `tests/hardening_tests.rs`, `tests/integration_tests.rs`, `tests/phase2_tests.rs`, and `tests/selfhost_tests.rs`.
- Benchmarks & fuzzers: 23 `.kr`/`.py` pairs in `benchmarks/suite/`, `ab.sh`, `run_suite.sh`, `build_pgo.sh`, `pgo_train.kr`, `fuzz.py`, `crossfuzz.py`, `difftest.py`, and `budgets-aarch64.tsv` / `budgets-x86_64.tsv`.
- CI / Automation: `.github/workflows/ci.yml` (`policy-and-lint`, `test-and-bootstrap` on x86-64 and ARM64, `fuzz`, `targets-and-wasm`, `benchmarks`, `cross-platform` Windows), plus `nightly.yml`, `pages.yml`, and `release.yml`.

## Development environment constraints

The primary development device is an ARM64 Android device running Termux.

Important constraints:

- Do not assume Cargo is available directly on the primary device.
- Use GitHub Actions for builds and CI verification when local compilation is impractical.
- Avoid unnecessarily expensive compilation workflows.
- Keep the core dependency-free.
- Preserve compatibility with ARM64.
- Keep release binaries within the established size budget (`1,320,000` bytes on x86-64 CI).
- Avoid unnecessary downloads and large dependencies.
- Prefer tools that can operate in Termux.

## Existing engineering rules

These rules must remain enforced unless a deliberate architectural decision changes them.

### Rust safety

- `#![forbid(unsafe_code)]` in `src/lib.rs` and `src/main.rs` (enforced by CI).
- Unsafe code is restricted to explicitly isolated crates:
  - `crates/kreal-wasm`
  - `crates/kreal-jit`
- Do not introduce unsafe code into the main safe implementation.
- Avoid `.unwrap()` and `.expect()` in `src/` (enforced by CI).
- Avoid `panic!`, `todo!`, `unimplemented!`, and `dbg!` in `src/` (enforced by CI).
- Use explicit `KError` handling with exact `line:col`.
- Use checked integer arithmetic (`checked_*`, including `checked_rem`).

### Dependency policy

- The core `Cargo.toml` must remain free of external dependencies (enforced by CI).
- New dependencies require a clear justification.
- Prefer small, well-maintained dependencies in isolated crates only.
- Avoid introducing frameworks when a smaller implementation is sufficient.
- Isolate optional functionality into separate crates where appropriate.

### Language behavior

- Do not introduce implicit coercion (`5 + "hi"` must raise a runtime error).
- `print` should remain raw and fast with zero diagnostic metadata.
- `show` should provide diagnostic-oriented output (`[elapsed_ms] [line:N] [depth:D] [type] value`).
- Preserve predictable evaluation behavior and `Host` trait portability across native, test, and `wasm32-unknown-unknown`.
- Every new recursive parser path must count against `MAX_NESTING` (`64`) in `src/parser.rs`.

### Source conventions

- Use LF line endings (enforced by CI on `.kr` files).
- Use `#` for comments.
- Use `end` to close language blocks.
- Preserve existing formatting conventions (`tools/fmt.kr`).
- Keep examples readable and beginner-friendly.

### Self-hosting requirements

Every language syntax or bytecode change must be implemented consistently in:

1. The Rust implementation under `src/`.
2. The self-hosted implementation under `compiler/*.kr`.

The compiler must preserve:

- The three-stage bootstrap guarantee: `A == B == C` (byte-identical `.gec` output across stages, including isolated Stage B execution from an empty directory).
- Opcode table parity between `src/regcode.rs`, `compiler/codegen.kr`, and `compiler/bundler.kr` (enforced by `opcode_table_matches_selfhost_and_bundler`).

Never treat a successful Rust compiler build as sufficient proof that a language feature is complete.

---

# 3. Existing Architecture and Implemented Foundations

K-Real already has a complete, layered foundation. Do not replace working systems simply because a different architecture looks more modern. Before restructuring anything, understand the current implementation and its actual boundaries.

## Module DAG (`src/` — 36 modules)

Phase 2 removed the cross-layer couplings (`stdlib <-> vm`, `json -> vm`, `cache -> gec`, and `emit_arm64`/`emit_x64 -> wasm_emit`). All 36 modules in `src/` now form a strict directed acyclic graph:

| Layer | Modules | Role |
|---|---|---|
| **Leaves** | `ast`, `error`, `fasthash` (incl. `crc32`), `token`, `provide`, `testkit`, `emit_elf64` | Core types, errors, FNV/fast hashing, IEEE CRC32, test stand-ins, ELF64 wrapper |
| **Front-end** | `lexer`, `parser`, `dump` | UTF-8 scanning (`line:col`), recursive-descent AST, deterministic parity dumps |
| **Bytecode** | `regcode`, `kir`, `verify`, `gec`, `bundle`, `fuse` | 32-bit register opcodes (`0..=65`), bytecode compiler, `.gec` v2/v3 codec, verifier, `bundle:N` linker, load-time superinstructions (`200..=208`) |
| **Runtime** | `intern`, `shape`, `value` (incl. `itoa`), `arena`, `json`, `stdlib`, `vm` | Interned symbols, hidden-class transition tree (up to 16 keys), 16-byte `Value` + 31-byte `InlineText`, tri-color mark-sweep GC + `TextIndex`, zero-copy JSON, stdlib, register VM + ICs + pure kernels |
| **Analysis** | `store`, `cache`, `needs`, `lint`, `ownership`, `mutate` | SHA-256 content hashing, `.krs` cache codec, `needs`/`fails` checker + `map --caps`/`--diff`, provable lints, intra-procedural escape analysis, AST mutation testing |
| **Backends** | `ssa` (incl. i64 eligibility + CFG), `lir`, `wasm_emit`, `emit_arm64`, `emit_x64` | Flat SSA IR + fold/GVN/DCE + `verify_ssa`, linear-scan register allocator (10 callee-saved regs) + deopt snapshots, zero-import WASM, AArch64 + SysV AMD64 emitters |
| **Top-level** | `lib`, `main` | `Host` trait (`NativeHost`, `BufferHost`), `Session`, CLI command dispatcher |

Intentional cross-layer edges:

- `kir -> provide`: avoids duplicating `provide::mask` capability bits (`FS`, `CLOCK`).
- `vm -> kir, lexer, parser, verify`: supports dynamic runtime `use "./x.kr"` when running directly from source (`.gec` bundles bypass these).
- `mutate -> kir, verify, vm`: executes fuel-capped AST mutants against an isolated `BufferHost`.

## Existing compiler & backend foundation

- **Front-end & bytecode**: Lexer, recursive-descent parser, register-based bytecode compiler (`src/kir.rs`), static bytecode verifier (`src/verify.rs`), multi-file bundler (`src/bundle.rs`), and `.gec` v3 codec (`src/gec.rs`).
- **Self-hosted front-end (`compiler/*.kr`)**: `lexer.kr`, `parser.kr`, `codegen.kr`, `gec.kr`, `bundler.kr`, `build.kr`, `dump_tokens.kr`, `dump_ast.kr`, verified via 3-stage bootstrap (`A == B == C`).
- **SSA & native backends**:
  - `src/ssa.rs`: Lowering from `.gec` v3, constant folding (`ConstInt`, `ConstBool`, `ConstFloat`, `Not`, `IsNone`, `IsNotNone`, constant branches), per-block GVN/CSE, reachability-aware DCE, `CallSelf1` detection, `verify_ssa`, and pure SSA differential evaluator (`eval_ssa_pure`).
  - `src/lir.rs`: Poletto-Sarkar linear-scan allocator (`LIR_NUM_REGS = 10`) and per-block `DeoptSnapshot` tables.
  - `src/wasm_emit.rs`: Zero-import WebAssembly emitter for pure `i64` functions.
  - `src/emit_arm64.rs` & `src/emit_x64.rs`: Position-independent native machine code with hardware overflow flags, positive-constant div/mod guard elision, and `emit_*_checked` entry points returning `(value, trapped)`.
  - `src/emit_elf64.rs`: Standalone W^X ELF64 executable wrapper (`--target elf-arm64`, `--target elf-x64`) with direct exit syscall stub (zero `libc`/`clang`).
- **Isolated W^X JIT (`crates/kreal-jit`)**:
  - Uses `mmap`/`mprotect` (`W^X`) and AArch64 icache flushing.
  - `crates/kreal-jit/src/ranges.rs` rewrites `for each i in range(..)` loops into native-eligible compare-and-jump bytecode (`MAX_RANGE = 1,000,000`).
  - `crates/kreal-jit/src/native.rs` runs a path-sensitive type checker (`well_typed` for `Int`/`Bool`), checks stack depth budget (`4 MiB` / `10,000`), executes single-arg and zero-arg integer functions (including `CallSelf1` recursion and `range` loops), and falls back cleanly to the VM on trap (`trapped != 0`), keeping core `kreal` `#![forbid(unsafe_code)]`.

## Existing runtime & VM foundation

- **Memory & GC (`src/arena.rs`, `src/value.rs`, `src/shape.rs`, `src/intern.rs`)**:
  - Iterative tri-color mark-sweep collector with cycle collection and `scanned` work accounting.
  - 16-byte `Copy` `Value`, 31-byte `InlineText` (zero heap allocation), symbol `Interner` with memoized hashes, hidden-class `ShapeTable` (up to 16 keys before dictionary promotion), and cached `TextIndex` for >64-byte string indexing.
- **VM optimizations (`src/vm.rs`, `src/fuse.rs`)**:
  - 9 load-time superinstructions (`K_ADD`, `K_SUB`, `K_MUL`, `K_MOD`, `K_EQ`, `K_LT`, `INC_G`, `G2`, `G_K_LT`) running on a private code copy with exact fallback to original bytecode.
  - Per-site polymorphic field ICs (`IcState`), 256-slot method IC (`MethodIcEntry`), 128-slot map literal IC (`MapIcEntry`), `EnterRange` zero-allocation loops, `branch_after` fused comparison branching, `bytes_contains` prefilter, `fast_mod_pos`, and pure `map`/`filter` kernels (`FilterModEq`, `MapAddInt`, `MapSubInt`, `MapMulInt`, and register-only `Bytecode` fast path).

## Existing language & tooling features

- **Language fusion features**: `needs`, `fails`, `provide`, `defer`, `raise`, literal `comptime`, `example`.
- **CLI & developer tools**:
  - `kreal new [--template app|cli|lib] <dir>`, `kreal init`, `kreal doctor`.
  - `kreal run`, `kreal test [--json] [--mutate]`, `kreal check [--json]`, `kreal build [--target ...] [--cache dir] [--json]`, `kreal repl`.
  - `kreal map --sig|--own|--caps|--diff`, `kreal dump --tokens|--ast|--ir|--lir|--asm|--x64`, `kreal explain [code]`, `kreal dis`, `kreal guide`.
  - Self-hosted formatter `tools/fmt.kr`.
  - Browser WASM playground (`crates/kreal-wasm` + `web/index.html`).
  - Testing & fuzzing infrastructure (`testkit.rs`, `mutate.rs`, `fuzz.py`, `crossfuzz.py`, `difftest.py`, `budgets-*.tsv`).

## Known architectural boundaries & technical debt

- **`src/vm.rs` size**: `src/vm.rs` (~1,900 lines, with `run_until_depth` as the hot dispatch loop) remains monolithic by design until profiler-guided Phase 3 work justifies extracting cold paths without risking hot-loop codegen regressions.
- **`kreal.toml` manifest consumption**: done. Commands read `entry` when no file is named.
- **`kreal fmt` CLI integration**: done. `tools/fmt.kr` is built into the binary.
- **Native / JIT scope**: Native/WASM/JIT backends cover pure integer/boolean code only; `kreal-jit` is limited to `<= 1`-arg functions with no defaults/upvalues/floats/calls, does not handle top-level global loops (`loop_top.kr`), and is a separate binary from `kreal`.
- **Static analysis limits**:
  - `src/ownership.rs` now has inter-procedural parameter summaries; it does not track top-level globals passed in from outside.
  - `src/needs.rs` now accepts clauses on model methods; it still forbids file imports and method values in files that use `needs`.
- **Bytecode versioning**: `Raise` (49) and `EnterRange` (65) operate inside `.gec` v3; `provide` masks are not serialized into `.gec`, so `provide` tests run from source only.
- **Self-hosted test gap under `gc-stress`**: `codegen_slice4_matches_rust_on_real_programs` is skipped in the CI `gc-stress` pass for runtime speed (it still runs in normal debug and release test jobs).

## Existing language inspirations

| Language | Ideas being explored or adopted |
|---|---|
| Rust | Ownership concepts without requiring lifetime syntax everywhere |
| Zig | Compile-time evaluation and explicit control |
| Go | Simple syntax and predictable development experience |
| Swift | Error handling and structured language ergonomics |
| Blood | Capabilities, content-addressed definitions, examples, capability differences |

These inspirations should remain references rather than templates. K-Real should not become a collection of copied language features; each feature must fit the overall design.

---

# 4. Language Design Philosophy

K-Real should have a recognizable identity. Its design should prioritize practical programming rather than theoretical complexity.

## 4.1 Readability

Code should be understandable without requiring extensive knowledge of compiler internals or complicated syntax.

Prefer:

- Clear names.
- Explicit behavior.
- Simple control flow.
- Predictable expressions.
- Useful diagnostics.
- Consistent syntax.

Avoid:

- Excessively symbolic syntax.
- Deeply nested abstractions.
- Unnecessary language keywords.
- Hidden behavior.
- Features that require extensive documentation to understand.

## 4.2 Explicitness

Developers should be able to understand what their code does and what resources it requires. Capabilities, dependencies, errors, and side effects should be visible where practical.

## 4.3 Progressive complexity

Beginners should be able to write simple programs. Advanced developers should have access to more powerful features without forcing those features into every program.

## 4.4 Practical performance

The language should provide good performance through:

- Efficient bytecode execution and load-time superinstructions.
- Compiler optimization and specialized runtime paths.
- Reduced allocation overhead (`InlineText`, `ShapeTable`, `EnterRange`, pure kernels).
- Better memory management (cycle-collecting mark-sweep GC, future typed lists/nursery).
- Native compilation (`kreal-jit`, ELF64, WASM).

Performance improvements should be measurable.

## 4.5 Predictability

Developers should understand:

- How values are evaluated.
- How errors propagate.
- How memory is managed.
- How capabilities are resolved.
- How programs are compiled.
- How applications are packaged.

---

# 5. Making K-Real Distinctive

K-Real should have a clear identity instead of merely reproducing Rust, Go, Zig, or another language.

## 5.1 Capability-first development

Capabilities (`needs`, `fails`, `provide`, `kreal map --caps`, `kreal map --diff`) are already a defining trait of K-Real.

Potential next improvements:

- Capability clauses on model methods.
- Inter-procedural capability tracking across modules and bundled files.
- Optional runtime capability masks per call.
- Capability visualization and explanations (`kreal explain capability`).
- Capability-aware packages and plugin permissions.

## 5.2 Readable contracts

Explore a contract system that allows developers to describe expected program behavior without complicating ordinary code:

- Preconditions (`expect`) and postconditions (`promise`).
- Invariants and resource requirements.
- Clear contract failure diagnostics.

## 5.3 Reproducible builds

Build outputs should remain deterministic. Existing `store.rs` SHA-256 hashing, `cache.rs` `.krs` artifacts, and byte-identical `.gec` v3 bundles provide the base for:

- Cross-module incremental build caching.
- Dependency integrity verification and lockfiles.
- Reproducible package and application creation (including APKs).
- Compiler version tracking (`kreal-replay-v2` bound tokens already establish this pattern).

## 5.4 Portable runtime

K-Real supports multiple targets behind the `Host` trait and SSA backends:

- Native VM (Linux, macOS, Windows, Android/Termux).
- ARM64 & x86-64 native/JIT backends.
- WebAssembly (`crates/kreal-wasm` host + `--target wasm` pure AOT).
- Future Android APK/AAB and desktop application targets.

## 5.5 Progressive optimization

K-Real allows programs to move seamlessly along a performance ladder:

- Bytecode execution (`kreal run`).
- Cached/bundled bytecode (`kreal build --cache`, `.gec`).
- Superinstructions and inline caches (`fuse.rs`, `vm.rs`).
- Checked native compilation (`kreal-jit`) with safe VM fallback.
- Standalone AOT binaries (`--target wasm`, `--target elf-arm64`, `--target elf-x64`).
- Future multi-arg, float, and loop-level JIT with VM deoptimization.

## 5.6 Integrated testing

Testing is built into the language and CLI:

- Built-in `test` blocks and `example` assertions.
- Stand-in test services (`provide {fs, clock}`).
- AST mutation testing (`kreal test --mutate`).
- Deterministic testing primitives (`OverlayHost`, `TapeRng`, `ddmin` shrinking, bound replay tokens).
- Seeded fuzzing (`fuzz.py`, `crossfuzz.py`) and differential testing (`difftest.py`).
- Future property-based tests and lightweight model checking.

---

# 6. Compiler and Architecture Improvements

The compiler is the foundation of the ecosystem. It must remain reliable and maintainable as the language grows.

## 6.1 Architectural status & goals

With the 36-module DAG in `src/` already established, architectural work should preserve strict layer separation across:

- Lexing and parsing (`lexer.rs`, `parser.rs`, `dump.rs`).
- Bytecode compilation, bundling, and verification (`regcode.rs`, `kir.rs`, `bundle.rs`, `gec.rs`, `verify.rs`).
- Runtime and VM (`intern.rs`, `shape.rs`, `value.rs`, `arena.rs`, `json.rs`, `stdlib.rs`, `vm.rs`, `fuse.rs`).
- Static analysis and testing (`store.rs`, `cache.rs`, `needs.rs`, `lint.rs`, `ownership.rs`, `mutate.rs`, `provide.rs`, `testkit.rs`).
- Optimization and native backends (`ssa.rs`, `lir.rs`, `wasm_emit.rs`, `emit_arm64.rs`, `emit_x64.rs`, `emit_elf64.rs`).

Avoid introducing unnecessary abstraction layers or splitting `src/` into premature micro-crates unless a concrete dependency or build-time boundary justifies it.

## 6.2 Concrete compiler & runtime refactoring priorities

1. **Single generated opcode table** *(done: `scripts/gen_opcodes.py`)*: Replace manual synchronization between `src/regcode.rs`, `compiler/codegen.kr`, and `compiler/bundler.kr` (currently guarded by `opcode_table_matches_selfhost_and_bundler`) with a generated or single-source opcode table before adding new opcodes.
2. **Profile-guided `vm.rs` isolation**: Keep hot dispatch in `run_until_depth` lean while extracting clearly cold helpers only with `ab.sh` benchmark verification so codegen does not regress.
3. **Wire `kreal.toml` and `tools/fmt.kr` into CLI** *(done)*: Make `kreal run`, `kreal test`, `kreal check`, and `kreal build` honor `kreal.toml` (`entry`, project metadata) when present, and expose `kreal fmt` directly.
4. **Broaden static analysis** *(both done)*:
   - Extend `src/ownership.rs` with inter-procedural callee summaries and container escape tracking.
   - Extend `src/needs.rs` to support `needs`/`fails` clauses on model methods.
5. **Expand `kreal-jit` and native lowering**:
   - Support top-level global integer loop outlining (`loop_top.kr`), multi-parameter functions, `f64` math, and `LirFunc` deopt-snapshot transitions back to the VM.
   - Evaluate wiring native integer acceleration cleanly behind a feature or modular boundary without compromising `#![forbid(unsafe_code)]` in core `kreal`.

## 6.3 Intermediate representations

Continue improving `src/ssa.rs` and `src/lir.rs`:

- Loop-invariant code motion and stronger register-resident local allocation across basic blocks.
- Multi-block GVN/CSE where safe under integer overflow and trapping rules.
- Full differential testing of every optimization pass via `eval_ssa_pure` against the VM.

## 6.4 Bytecode evolution (`.gec` v3 vs. v4)

The current `.gec` format is version 3. As documented in `docs/GEC.md`, a `.gec` v4 bump should remain deferred until justified by concrete features. Candidate v4 changes include:

- Single generated opcode table driving both Rust and K-Real emitters/decoders.
- Per-function chunk headers for lazy verification and parallel decoding of large bundles.
- Serializing `provide` capability masks so `test ... provide {fs, clock}` can run from `.gec`.
- Formal version gating for post-v3 opcodes (`Raise` 49, `EnterRange` 65, and future superinstructions).

Decoders must continue accepting v2 and v3 `.gec` files until v4 is formally introduced.

---

# 7. Performance and Reliability

Performance must be treated as an engineering requirement backed by `benchmarks/ab.sh`, `benchmarks/run_suite.sh`, and CI budgets.

## Current performance & size baseline

- **CI speed floor**: All 23 suite benchmarks must stay at or above **0.85× Python** on both `ubuntu-latest` (x86-64) and `ubuntu-24.04-arm` (ARM64).
- **Release binary budget**: `1,320,000` bytes on x86-64 CI (`1,212,752` bytes observed on Rust 1.97 x86-64 with `.cargo/config.toml` inline-threshold tuning).
- **15 ms microbenchmark target**: **Not yet met** across all 23 benchmarks.
  - Current `benchmarks/budgets-aarch64.tsv` (~1.25× of Dec 30, 2026 ARM64 CI baseline) shows 10–11 benchmarks exceeding the ~15 ms target (`fib`: 46 ms ceiling, `map_ops`: 36, `loop_fn`: 34, `text_ops`: 33, `nbody`: 32, `objects`: 31, `trees`: 30, `loop_top`: 28, `list_ops`: 23, `upvalue_hot`: 21, `json_records`: 20, `float_math`/`gc_churn`: 19).
  - Local x86-64 measurements show 10 benchmarks over 15 ms (`fib` 35, `loop_fn` 33, `loop_top` 29, `map_ops` 27, `nbody`/`objects` 21–22, `list_ops`/`text_ops` 20, `float_math`/`trees` 18).
- **PGO status**: Tracked in `nightly.yml` only (`benchmarks/build_pgo.sh`), as PGO improved text/JSON but slowed `fib` on x86-64.

## First performance and reliability task

Verify CI status on `main` across all 6 jobs (`policy-and-lint`, `test-and-bootstrap`, `fuzz`, `targets-and-wasm`, `benchmarks`, `cross-platform`) and resolve any format, Clippy, bootstrap, size, or budget regressions before introducing major new features.

## Concrete performance priorities

1. **Native & JIT expansion**: Outline top-level integer loops (`loop_top.kr`), add `f64` and multi-argument calls to `ssa.rs`/`lir.rs`/`kreal-jit`, and keep register-resident locals in native loops.
2. **Homogeneous typed lists (`IntList`)**: Eliminate boxing/tag checks on integer-heavy list workloads (`list_ops`, `sieve`, `quicksort`) while preserving exact dynamic fallback on mixed-type appends.
3. **Allocation & GC pressure**: Profile `gc_churn`, `trees`, `map_ops`, and `text_ops`; explore a lightweight two-generation nursery collector in `src/arena.rs` if profiling shows mark-sweep overhead dominates.
4. **Startup & binary size**: Keep ~3.5 ms cold CLI startup intact and investigate trimming ~160 KB of stdlib/backtrace footprint where possible without losing error diagnostics.

---

# 8. Standard Library Development

A programming language cannot become practical without a useful standard library. Grow the standard library incrementally alongside real applications.

## Current implemented standard library

| Area | Status | Current surface |
|---|---|---|
| **Built-ins** | Built | `len`, `type_of`, `text`, `num`, `range`, `input` |
| **Core methods** | Built | `text` (`.len`, `.upper`, `.lower`, `.contains`, `.split`, `.trim`, `.replace`, `.starts_with`, `.ends_with`, `.slice`, `.code`, `.bytes`), `list` (`.add`, `.pop`, `.remove`, `.clear`, `.len`, `.get`, `.join`, `.reverse`, `.sort`, `.slice`, `.map`, `.filter`), `map` (`.len`, `.keys`, `.values`, `.has`, `.get`, `.remove`) |
| `math` | Built | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `bit` | Built | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `json` | Built | `parse`, `stringify` (depth 64, cycle-safe, 16 MiB cap) |
| `sys` | Built | `args`, `time_ms`, gated `env` (`--allow-env`) |
| `sys.fs` | Built | Gated `--allow-fs`: `read`, `write`, `append`, `exists`, `list_dir`, `read_bytes`, `write_bytes`, `make_runnable` and more |
| `random` | Built | Seedable deterministic PRNG: `seed`, `int`, `float` |
| `web.dom` | Built | Browser/WASM bridge: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert`, `on_click` |

## Proposed standard library expansion

| Module | Purpose | Priority |
|---|---|---|
| `collections` | Sets, queues, deques, stacks, ordered helpers | Initial |
| `text` | Formatting, regex-lite/pattern matching, path-safe string helpers | Initial |
| `fs` / `path` | Path joining/normalization, mkdir, remove, stat, file metadata | Initial |
| `time` | Monotonic clocks, durations, sleep, ISO date/time formatting | Initial |
| `log` | Structured logging built on K-Real formatting | Initial |
| `testing` | Assertions, property generators, test fixtures | Initial |
| `process` | Spawning subprocesses, exit codes, stdout/stderr capture (capability-gated) | Medium |
| `net` / `http` | TCP/UDP sockets, HTTP client and lightweight server (capability-gated) | Medium |
| `sync` / `task` | Channels, mutexes, structured task execution and cancellation | Medium |
| `crypto` | SHA-256 (exposing existing `store.rs` primitive), HMAC, secure random | Advanced |

## Design requirements

The standard library should:

- Have consistent naming and explicit error messages.
- Map cleanly to `needs` capability categories (`fs`, `io`, `clock`, `env`, `rand`, `dom`, plus future `net`/`proc`).
- Avoid unnecessary external dependencies.
- Work across supported platforms where practical (`Host` trait abstraction).
- Ship with tested examples and documentation in `docs/SPEC.md`.

---

# 9. Python and PyPI Interoperability

## Core Objective

K-Real should eventually be able to access and use existing Python packages installed through `pip`.

Python has a massive ecosystem for data processing, automation, machine learning, scientific computing, image/audio processing, networking, web development, database access, mathematics, AI, and developer utilities. K-Real should not require developers to recreate every Python library before they can use its functionality.

## 9.1 Desired developer experience

```bash
pip install requests
```

```text
# Conceptual future syntax.
import python.requests as requests

response = requests.get("https://example.com")

show(response.status_code)
show(response.text)
```

This syntax is illustrative only; final import syntax must fit K-Real's `use` semantics and `needs` capability system. Developers should not need to manually write a Rust wrapper per Python package.

## 9.2 Dynamic package availability

Investigate a dynamic interoperability layer that can:

1. Locate an available Python installation.
2. Detect its Python version.
3. Locate its package environment (`venv`, site-packages, Termux Python).
4. Discover installed packages.
5. Resolve package imports and load compatible modules.
6. Expose functionality to K-Real with explicit value conversion.
7. Propagate Python exceptions cleanly into K-Real `try`/`catch` errors.
8. Release foreign references safely.

## 9.3 Python interoperability architecture

Evaluate and prototype options before committing to one architecture:

- **Option A — Embedded Python runtime**: Direct in-process calls and low latency, at the cost of binary size, ABI coupling, and GIL/GC coordination.
- **Option B — Python bridge process (IPC/JSON or binary framing)**: Keeps core `kreal` zero-dependency and within the `1,320,000`-byte binary budget, isolates crashes, works across arbitrary virtualenvs and Termux Python, at the cost of IPC serialization overhead.
- **Option C — Native C-API dynamic loading (`libpython` via isolated crate)**: Avoids static linking bloat, requires careful FFI lifetime management in a separate crate (never in safe core `src/`).
- **Option D — Hybrid interoperability**: Process bridge first (zero core bloat, isolated failure, immediate Termux compatibility), with optional native/embedded adapter crate later for high-throughput workloads.

Given K-Real's zero-dependency core rule and `1,320,000`-byte binary limit, **Option B (bridge process) or an isolated optional crate** is the strongest starting point for Phase 6.

## 9.4 Package compatibility

Distinguish clearly between:

- **Pure Python packages**: First interoperability target.
- **Packages with native extensions**: Validate Python version, CPU architecture (ARM64 vs x86-64), ABI, and system shared libraries; report incompatibilities clearly.
- **Packages requiring system dependencies**: Detect and explain missing tools/libraries cleanly.
- **Unsupported packages**: Report package name, detected Python environment, compatibility problem, and suggested steps.

## 9.5 Python value interoperability

| Python | K-Real |
|---|---|
| `None` | `none` |
| `bool` | `bool` |
| `int` | `int` (checked 64-bit signed range; error or explicit handling on overflow) |
| `float` | `float` |
| `str` | `text` |
| `list` | `list` |
| `tuple` | `list` or sequence handle |
| `dict` | `map` (text keys) |
| `bytes` | Byte list / future `bytes` buffer |
| Python function | Callable wrapper |
| Python exception | K-Real runtime error |

Handle large integers, circular/recursive objects, mutable objects, iterators, and ownership explicitly without silent lossy conversions.

## 9.6 Python object handling

Investigate opaque foreign-object handles allowing K-Real to hold references to Python instances without copying entire object graphs (method calls, attribute read/write, passing back to Python, explicit/GC release, type inspection).

## 9.7 Python error handling

Convert Python exceptions into catchable K-Real runtime errors preserving exception type, message, traceback summary, and module/operation context. Never let a Python exception crash the K-Real VM.

## 9.8 Python package discovery

Support active virtual environments (`VIRTUAL_ENV`), `PATH` discovery, Termux `$PREFIX` locations, user site-packages, and explicit project configuration in `kreal.toml`. (`kreal doctor` already checks for `python3` and `pip3` on `PATH`.)

## 9.9 Python package installation

Keep installation explicit and auditable. Later investigate commands such as:

```bash
kreal py detect
kreal py list
kreal py install requests
kreal py check
kreal py doctor
```

Never silently run `pip install` behind the user's back.

## 9.10 Termux and Android compatibility

Account for Termux ARM64 realities:

- Termux Python vs desktop Linux wheels (`manylinux` wheels do not apply directly to Android/Bionic).
- Native extensions requiring `clang`/headers or Android-compatible Termux packages.
- Clearly distinguish pure Python compatibility, Termux-compatible packages, Android-native integration, and desktop-only packages.

## 9.11 Python security

Python code imported by K-Real must not silently bypass K-Real's sandbox (`--allow-fs`, `--allow-env`, future `--allow-py` / `needs {py}` capability). Document filesystem, network, and subprocess risks clearly.

## 9.12–9.14 Priority order & testing

1. Detect installed Python interpreter and environment (`kreal doctor` baseline exists).
2. Prototype IPC/bridge protocol and load a pure Python stdlib module.
3. Call Python functions, convert basic values, and propagate exceptions.
4. Support opaque Python object handles and test common pure Python PyPI packages on Termux ARM64 and Linux x86-64.
5. Investigate native extensions, desktop compatibility, and isolated process/capability controls.

---

# 10. Complete Developer Toolchain

## 10.1 K-Real CLI

Current status across the target CLI surface:

| Command | Status | Notes |
|---|---|---|
| `kreal new` | **Built** | `--template app\|cli\|lib` creates `kreal.toml`, `.gitignore`, starter `.kr` |
| `kreal init` | **Built** | Adds missing `kreal.toml`, `.gitignore`, `main.kr` without overwriting |
| `kreal doctor` | **Built** | Checks OS/arch, Termux, binary, temp dir, `kreal.toml` and its entry, `git`/`python3`/`pip3`/`cargo`/`node`/`ffmpeg`/`kreal-jit` (`--json`) |
| `kreal run` | **Built** | Runs `.kr` or `.gec`/`.krc` (`--allow-fs`, `--allow-env`, `--allow-py`, `--fuel`, `--max-memory`); defaults to the `kreal.toml` entry |
| `kreal build` | **Built** | `--target gec\|wasm\|elf-arm64\|elf-x64`, `--cache dir`, `--changed`, `--json`, `-o` |
| `kreal test` | **Built** | Runs `test` + `example` blocks (`--json`, `--mutate`, `--fuel`, `provide`) |
| `kreal check` | **Built** | Compile + verify + `needs`/`fails` + provable `lint`s (`--json`) |
| `kreal map` | **Built** | `--sig`, `--own`, `--caps`, `--diff old.kr new.kr` |
| `kreal dump` | **Built** | `--tokens`, `--ast`, `--ir`, `--lir`, `--asm`, `--x64` |
| `kreal explain` | **Built** | Explains 13 lint codes and language features |
| `kreal dis` | **Built** | Disassembles `.kr` or `.gec`/`.krc` bytecode |
| `kreal repl` | **Built** | Persistent interactive session (`:help`, `:vars`, `:reset`, `:quit`) |
| `kreal guide` | **Built** | Concise language & CLI quick reference |
| `kreal fmt` | **Built** | `tools/fmt.kr`, built into the binary (`--write`, `--check`) |
| `kreal lint` | **Partial** | Runs inside `kreal check`; decide whether to expose standalone alias |
| `kreal doc` | **Built** | Markdown from signatures and the comments above them (`-o`) |
| `kreal clean` | **Built** | Deletes the entry's build output and `.kreal/cache` (`--dry-run`) |
| `kreal package` / `publish` / `install` / `update` | **Planned** | Package ecosystem commands (Phase 10) |

## 10.2 Project configuration (`kreal.toml`)

`kreal new` and `kreal init` already generate a minimal `kreal.toml`:

```toml
name = "my-app"
version = "0.1.0"
entry = "main.kr"
```

`kreal run`, `test`, `check`, `build` and `doc` read `entry`. Next: targets, declared capabilities and Python requirements. The manifest may ask for permissions but must never grant them; that stays with command-line flags.

## 10.3 Build system

Existing `kreal build --cache <dir>` stores `.krs` content-addressed entries (`src/cache.rs`) for single- and multi-file `.gec` builds and re-verifies cached bytecode on load. `--changed` keeps that cache in `.kreal/cache` and leaves an identical output file alone. Future build system work:

- Recompiling only the changed modules of a bundle (today one change recompiles the bundle).
- Debug/release target profiles and reproducible artifact packaging.

---

# 11. Desktop Application Development

K-Real should eventually be capable of building real desktop software (editors, utilities, developer tools, system monitors, lightweight creative apps).

## Desktop development requirements

Research and implement behind a portable SDK layer:

- Window creation, application lifecycle, resizing.
- Event loop, keyboard, and mouse input.
- 2D/GPU rendering integration.
- File dialogs, clipboard, notifications, settings.
- Platform packaging.

## Evaluation criteria

Evaluate native platform APIs, SDL, GTK, Tauri, or lightweight custom rendering bridges strictly on binary size, Termux/Linux/Windows/macOS portability, performance, licensing, and integration complexity. Do not embed a massive framework inside the core compiler.

---

# 12. Android Application Development

Android support is a major long-term goal: building installable Android apps (`.apk` / `.aab`), not only Termux CLI binaries.

## Potential architecture

```text
K-Real Source (.kr)
      |
      v
K-Real Compiler / VM / Native Backend
      |
      v
Android Native Library (libkreal_app.so, ARM64)
      |
      v
JNI / Native Bridge
      |
      v
Kotlin / Java Android Host
      |
      v
Android Application (APK / AAB)
```

Note: `targets-and-wasm` CI already validates `cargo check --locked --lib --target aarch64-linux-android`, confirming core `kreal` builds cleanly for Android ARM64.

## Android milestones

1. Compile a K-Real runtime + app into a `cdylib` (`aarch64-linux-android`).
2. Load it from a minimal Kotlin/Java Android host via JNI.
3. Expose lifecycle, screen output, touch input, permissions, storage, and networking.
4. Package and test a reproducible APK on an actual Android device (and later investigate AAB).

## Python on Android

Termux Python is **not** available inside a separate sandboxed Android APK. Any Python interoperability inside packaged Android APKs must be evaluated separately (embedded distribution size, NDK ABI, APK permissions).

---

# 13. K-Real Studio and IDE

Provide a lightweight, focused development environment built on top of the official compiler rather than a separate parser/typechecker.

## Priority path: Language Server Protocol (LSP) first

Before building a custom GUI IDE:

1. Build an official K-Real LSP reusing `lexer.rs`, `parser.rs`, `lint.rs`, `needs.rs`, `ownership.rs`, and `store.rs`.
2. Support diagnostics, completion, hover (`store::SymbolInfo` + `explain`), go-to-definition, document symbols (`map --sig`), and formatting (`tools/fmt.kr`).
3. Verify integration in VS Code, Neovim, and Termux-friendly editors.
4. Then build **K-Real Studio** (editor, integrated terminal, build/test runner, VM debugger with breakpoints/step/variable inspection) communicating with the LSP and compiler.

---

# 14. Package Manager and Ecosystem

## Goals

- `kreal.toml` dependency declarations and lockfiles.
- Local path dependencies first, followed by remote Git/registry packages.
- Content-addressed integrity verification (reusing `store::sha256_hex` and `.krs`/`.gec` checksums).
- Capability-based package permissions (users can inspect `map --caps` / `map --diff` on dependency updates).
- Explicit co-existence with Python dependencies (`pip` / isolated environments) without forcing Python and K-Real packages into the same binary format.
- Never execute arbitrary untrusted code silently during package installation.

---

# 15. Plugin and Extension System

Allow extensions (linters, formatters, templates, build tools, runtime plugins) only after core extension boundaries stabilize:

- Prefer WebAssembly-sandboxed plugins or capability-restricted interfaces.
- Explicit filesystem, network, and process permissions.
- Resource caps (fuel and memory limits).
- Version compatibility and integrity verification.

---

# 16. Research and Open-Source Language Study

Continue disciplined study of reference languages (Rust, Zig, Go, Swift, Kotlin, Lua, Nim, Gleam, Python), compiler/runtime backends (LLVM, Cranelift, Wasmtime, WebAssembly, Tree-sitter), and developer tools (Ruff, Deno, Cargo, Tauri, Gradle, Android NDK, pip/PyPA).

For every researched feature:

1. Identify the original problem and study reference solutions.
2. Weigh advantages, disadvantages, and simpler K-Real-native alternatives.
3. Prototype and benchmark (`benchmarks/ab.sh`, `tests/`).
4. Document the decision and implement only when there is a clear net benefit.

---

# 17. Advanced Language Features to Investigate

Candidates for incremental research (not automatic commitments):

- **Structured concurrency**: Simple task ownership, predictable cancellation, `parallel` / `race` / `timeout` semantics.
- **Property-based testing & lightweight model checking**: Build directly on `src/testkit.rs` (`OverlayHost`, `TapeRng`, bound replay tokens `kreal-replay-v2`, `ddmin` shrinker).
- **Advanced contracts**: `expect` / `promise` preconditions/postconditions and `within N steps` bounds.
- **Metaprogramming**: Function-level `comptime` with step limits, `@derive`, controlled code generation.
- **Linear resources**: Explicit ownership transfer for file handles, locks, and sockets compatible with `ownership.rs` and `defer`.
- **Incremental compilation**: Module-level interface/body hash invalidation (`iface_hash` vs `body_hash` already computed in `store.rs`).
- **Safe extensibility**: Capability-masked sandboxing for plugins and third-party modules.

---

# 18. Security and Supply Chain

## Compiler & runtime security

- Maintain `#![forbid(unsafe_code)]`, zero core dependencies, checked arithmetic, and nesting/op/call/memory limits.
- Validate all `.gec` and `.krs` inputs through `verify.rs` and CRC32 checks before execution.
- Enforce `--allow-fs`, `--allow-env`, and `--fuel` sandboxing by default.
- Ensure `mutate.rs` and test harnesses run untrusted/mutated code on locked-down `BufferHost`/`OverlayHost`.

## Supply chain & Python integration security

- Reproducible builds, SHA-256 verification, lockfiles, and capability diffs (`kreal map --diff`) on upgrades.
- Explicit Python environment visibility and opt-in package installation.
- Treat external Python packages as untrusted until authorized by user/project capabilities.

---

# 19. Testing Strategy

Maintain and expand the existing multi-layered verification suite:

- **Unit & integration suites**:
  - `tests/integration_tests.rs` (language semantics, GC cycles, ICs, `needs`/`fails`/`provide`/`defer`/`raise`/`comptime`/`example`, `lint`, `mutate`, SSA/WASM/ARM64/x64/ELF64).
  - `tests/phase2_tests.rs` (module DAG helpers, SSA constant folding/CFG/verification, LIR spills, ownership summaries, `verify_program` negative checks).
  - `tests/hardening_tests.rs` (bound replay tokens, `.gec`/`.krs` bounds and corruption checks, ownership escapes).
  - `tests/cli_tests.rs` (`new`, `init`, `doctor`, templates, `tools/fmt.kr`).
  - `tests/selfhost_tests.rs` (lexer, parser, `.gec` writer, codegen slices 1–4, bundler, opcode table parity, `example` parity).
- **Bootstrap & differential testing**:
  - 3-stage bootstrap `A == B == C` and isolated Stage B execution in CI.
  - `benchmarks/difftest.py` (comparing old vs new binaries) and `eval_ssa_pure` vs VM.
- **Fuzzing & GC stress**:
  - `benchmarks/fuzz.py` (400 in CI, 2,000 nightly) and `benchmarks/crossfuzz.py` (500 in CI against `gc-stress`, 3,000 nightly).
  - `--features gc-stress` runs across `integration_tests` and `selfhost_tests`.
- **Cross-platform CI**: Linux x86-64, Linux ARM64, Windows x86-64, plus compilation checks for `wasm32-unknown-unknown`, `aarch64-apple-ios`, and `aarch64-linux-android`.

---

# 20. Documentation

Maintain `README.md`, `AGENTS.md`, `SKILL.md`, and `docs/` (`SPEC.md`, `PLAN.md`, `ARCHITECTURE.md`, `GEC.md`, `BENCHMARKS.md`) strictly synchronized with code behavior.

As new workflows ship (multi-file project config via `kreal.toml`, `kreal fmt`, Python interoperability, desktop, Android, LSP, packaging), add dedicated user guides and tested examples while keeping beginner tutorials separate from compiler internals.

---

# 21. Cross-Platform Support

Supported platforms earn their status through tested CI workflows:

- **Currently tested in CI**: Linux (`x86_64`, `aarch64`), Windows (`x86_64`), WebAssembly (`crates/kreal-wasm` on Node/browser), Android/Termux (`aarch64-linux-android` compile check; primary device workflow), iOS (`aarch64-apple-ios` compile check), macOS ARM64 (release artifact build).
- **Required expansion**: Validate native Python interoperability independently on Termux ARM64, Linux, Windows, and macOS, and test packaged APK execution on Android devices/emulators before declaring Android app support complete.

---

# 22. Project Structure and Repository Organization

Current clean repository layout (136 files):

```text
K-Real/
├── .cargo/config.toml        # Binary size inline-threshold tuning
├── .github/workflows/        # ci.yml, nightly.yml, pages.yml, release.yml
├── AGENTS.md / SKILL.md      # Contributor & agent rules
├── Cargo.toml / Cargo.lock   # Zero-dep core manifest (kreal v0.5.0)
├── src/                      # 36-module strict DAG (compiler, VM, analysis, backends, CLI)
├── compiler/                 # 8-file self-hosted front end & bundler (.kr)
├── crates/
│   ├── kreal-wasm/           # Browser playground WASM cdylib FFI shim
│   └── kreal-jit/            # Isolated W^X native JIT runner & range-loop lowering
├── tools/fmt.kr              # Self-hosted K-Real code formatter
├── web/index.html            # Browser WASM playground UI
├── examples/                 # basics, defer, fails, needs, ticket_system
├── tests/                    # integration, selfhost, phase2, hardening, cli suites
├── benchmarks/               # 23 .kr/.py benchmarks, budgets-*.tsv, fuzzers, ab.sh
└── docs/                     # SPEC.md, PLAN.md, ARCHITECTURE.md, GEC.md, BENCHMARKS.md
```

Rules for future growth:

- Do not create folders based on temporary development phases.
- Keep optional native/FFI/ecosystem integrations isolated outside the zero-dependency safe core (`crates/`).
- Make structural refactors incrementally and validate with the full CI command set.

---

# 23. Self-Hosting and K-Real-Native Ecosystem

K-Real/Varia should progressively build and maintain its own tooling. Rust is a temporary bootstrap implementation and must not be treated as the permanent place for low-level runtime guarantees. Those guarantees must ultimately be implemented and verified in Varia, its runtime, and its native backends.

Already self-hosted:

- Front-end compiler (`compiler/lexer.kr`, `parser.kr`, `codegen.kr`, `gec.kr`, `bundler.kr`, `build.kr`) with `A == B == C` bootstrap.
- Source formatter (`tools/fmt.kr`).

Next self-hosting candidates:

1. Command-line developer utilities and real K-Real applications exercising `std` and `fs`/`json`/`bit`.
2. K-Real-native `lint` / `doc` / project utilities using shared fact tables where practical.
3. Package management utilities and test/benchmark scripts written in K-Real.
4. Temporarily keep the Rust VM, GC, verifier, and native backends as the bootstrap reference while equivalent Varia implementations mature. Then prove parity and remove Rust from the required build/run path.

---

# 24. Primary Development Environment: Termux

Termux on ARM64 Android remains a first-class environment:

- Keep scripts, CLI tools, `kreal doctor`, `tools/fmt.kr`, and Python bridge workflows Termux-compatible.
- Keep `crates/kreal-jit` fast to rebuild on phones (incremental release settings already in `crates/kreal-jit/Cargo.toml`) and rely on GitHub Actions for heavy matrix/release/fuzz builds when local Cargo is constrained.
- Test Python package discovery, Termux `$PREFIX` paths, and pure-Python vs native-wheel behavior directly on Termux ARM64.

---

# 25. Development Roadmap

Each phase is measured by verified deliverables, not arbitrary file layouts.

## Phase 1 — Stabilize the existing foundation *(Completed / Continuous Gate)*

- Zero-dep `#![forbid(unsafe_code)]` core, 3-stage bootstrap (`A == B == C`), 5 test suites, `fuzz.py`/`crossfuzz.py`, `budgets-*.tsv`, and `1,320,000`-byte binary budget are enforced in CI.
- **Ongoing**: Verify CI green on latest `main` before starting new feature work and address any regressions immediately.

## Phase 2 — Compiler architecture & decoupling *(Largely Complete)*

- **Completed**: All 36 `src/` modules decoupled into a strict DAG (`docs/ARCHITECTURE.md`), `ssa.rs`/`lir.rs` verification & CFG helpers hardened, `ownership.rs` extended, `docs/GEC.md` v4 evaluation documented.
- **Since completed**: shared opcode table, inter-procedural `ownership.rs`, model methods in `needs.rs`.
- **Remaining**: profile-guided extraction of cold paths out of `src/vm.rs`.

## Phase 3 — Improve performance toward the 15 ms target *(Active / High Priority)*

- **Completed**: `fuse.rs` (9 superinstructions), `MethodIcEntry`, `MapIcEntry`, `InlineText`, `TextIndex`, `EnterRange`, pure `map`/`filter` kernels, `CallSelf1` native recursion, `crates/kreal-jit/src/ranges.rs` range-loop lowering, positive-const div/mod guard skip.
- **Remaining**:
  - Top-level global integer loop outlining (`loop_top.kr`).
  - Multi-argument functions, `f64` math, and VM deopt in `ssa.rs`/`lir.rs`/`kreal-jit`.
  - Homogeneous integer lists (`IntList`).
  - GC nursery / allocation reduction for `gc_churn`, `trees`, `map_ops`, `text_ops`.
  - Tighten `benchmarks/budgets-*.tsv` down to `<= 15 ms` on x86-64 and ARM64.

## Phase 4 — Complete the developer toolchain *(Completed)*

- **Completed**: `kreal new --template app|cli|lib`, `kreal init`, `kreal doctor`, `kreal.toml` generation, `tools/fmt.kr`, `check --json`, `test --json --mutate`, `build --cache --target --json`, `map --caps --diff --own --sig`, `explain`.
- **Since completed**: `kreal.toml` in `run`, `test`, `check`, `build` and `doc`; `kreal fmt`; multi-file `build --cache` and `--changed`; `kreal doc`; `kreal clean`.

## Phase 5 — Build the first real K-Real software *(Completed: `apps/`, see [APPS.md](APPS.md) and [findings](PHASE5_FINDINGS.md))*

- Build practical K-Real programs (JSON/NDJSON CLI tool, file/text processor, developer utility, or simple interactive app) to stress-test the standard library and guide stdlib additions (`time`, `collections`, `fs`/`path`, `process`, `http`).

## Phase 6 — Python interoperability prototype *(Built: `use py`; Termux ARM64 still untested)*

- Prototype an isolated Python bridge (process-based IPC or separate optional crate so core `Cargo.toml` stays zero-dependency and within the binary budget).
- Detect Python environment (`python3`, `venv`, Termux), load a pure Python module, invoke functions, convert basic values, map exceptions to K-Real errors, manage foreign object handles, and test pure-Python PyPI packages on Termux ARM64 and Linux.

## Phase 7 — Expand desktop support *(Medium to High)*

- Prototype lightweight windowing, input events, rendering, file dialogs, and packaging behind a clean SDK boundary; build a demonstration desktop application.

## Phase 8 — Android support *(High Long-Term)*

- Build a minimal Kotlin/Java host loading a compiled `aarch64-linux-android` K-Real native library via JNI; expose lifecycle, rendering/UI, touch, storage, and permissions; package and test an APK on device.

## Phase 9 — K-Real Studio *(Medium)*

- Implement the official K-Real LSP first (reusing `src/` front-end and analyzers), verify in VS Code/Neovim, then build debugging and the lightweight K-Real Studio IDE.

## Phase 10 — Package ecosystem *(Medium)*

- Extend `kreal.toml` with K-Real and optional Python dependencies, lockfiles, SHA-256 verification, capability checks, registry infrastructure, and `kreal add`/`remove`/`install`/`update`/`publish`.

## Phase 11 — Advanced ecosystem and 1.0 preparation *(Long-Term)*

- Linear resources, structured concurrency, property-based testing, `.gec` v4 (if justified), then freeze syntax, bytecode ABI, standard library APIs, and cross-platform release tooling for 1.0.

---

# 26. Current Backlog

## Compiler and language

- Homogeneous typed lists (`IntList`) and SIMD-friendly text/numeric kernels.
- Linear resources, structured concurrency, property-based tests, `@derive`, function-level `comptime`.
- `.gec` v4 evaluation (lazy chunks, `provide` serialization) when justified.

## Runtime & native backends

- Top-level loop outlining (`loop_top.kr`), `f64`, multi-arg calls, and deopt in `ssa.rs`/`lir.rs`/`kreal-jit`.
- Two-generation nursery GC investigation and allocation reduction.
- Profile-guided cold-path extraction from `src/vm.rs`.
- Sandbox / capability runtime enforcement research.

## Developer tools

- Tighten `benchmarks/budgets-*.tsv` as benchmarks drop below 15 ms.

## Python interoperability & ecosystem

- Python bridge: Termux validation, packages with native code.
- Standard library expansion (`collections`, `path`, `time`, `process`, `net`/`http`, `log`, `crypto`).
- LSP, K-Real Studio, Desktop SDK, Android APK prototype, Package manager & registry, Plugin sandboxing.

---

# 27. Immediate Priorities

> From v1.2, kept for reference. Items 1, 2, 4, 5 and 6 are done; 3 is open. Section O replaces this list.

1. **Verify CI baseline**: Confirm all 6 jobs in `.github/workflows/ci.yml` (plus Dec 30 `budgets-aarch64.tsv` and `budgets-x86_64.tsv`) are green on `main` before new feature work.
2. **Finish Phase 4 CLI polish**: Wire `kreal.toml` parsing into `run`/`test`/`check`/`build` and add `kreal fmt` over `tools/fmt.kr`.
3. **Close the >15 ms benchmark gap**: Profile the remaining benchmarks above 15 ms (`fib`, `loop_fn`, `loop_top`, `map_ops`, `text_ops`, `nbody`, `objects`, `list_ops`, `trees`, `upvalue_hot`) and prioritize `loop_top` outlining, `IntList`, and multi-arg/float native lowering.
4. **Build the first real K-Real application**: Ship a practical `.kr` tool in the repo to uncover real-world standard library gaps (`time`, `path`, `process`, `http`).
5. **Prototype Python interoperability**: Design and benchmark a zero-core-bloat bridge process prototype loading pure-Python modules on Termux ARM64 and Linux x86-64.
6. **Generate single opcode table**: Eliminate manual opcode duplication between `src/regcode.rs` and `compiler/codegen.kr`.

---

# 28. Definition of Done

A feature is not complete simply because it compiles. Every feature must meet the relevant requirements below.

## Language feature completion

- Syntax, parser (`MAX_NESTING` checked), semantics, and runtime implemented and tested.
- Rust (`src/`) and self-hosted (`compiler/*.kr`) implementations complete and matching.
- 3-stage bootstrap equality (`A == B == C`) preserved.
- `docs/SPEC.md` and examples updated; error cases covered.

## Compiler completion

- `cargo fmt --all -- --check` (including `crates/kreal-wasm` and `crates/kreal-jit`) passes.
- `cargo clippy --locked --all-targets -- -D warnings` and `cargo doc --locked --no-deps` pass.
- Debug, release, and `--features gc-stress` test suites pass.
- `wasm32-unknown-unknown` library and `kreal-wasm` checks pass.
- `fuzz.py` and `crossfuzz.py` pass with zero crashes/mismatches.
- Release binary stays within `1,320,000` bytes (x86-64 CI) and benchmarks meet `0.85× Python` floor and `budgets-*.tsv`.

## Runtime, tooling, Python & platform completion

- **Runtime**: Invalid input handled via `KError` (`line:col`); memory/GC tested under `gc-stress`; cross-arch behavior verified.
- **Developer tools**: CLI flags and failure modes tested in `tests/cli_tests.rs`; Termux compatibility preserved.
- **Python interoperability**: Discovery, module loading, calls, conversions, exceptions, handle lifetimes, and Termux compatibility tested; security risks documented.
- **Application platforms (Desktop / Android)**: Real app created, built, packaged, installed, and executed on target platform with errors reported clearly.

---

# 29. Rules for AI Coding Agents Working on K-Real

Aligned with `AGENTS.md` and `SKILL.md`:

1. **Inspect before modifying**: Read relevant `src/`, `compiler/`, `tests/`, and `docs/` files first; never invent paths or APIs.
2. **Preserve working functionality**: Do not rewrite working systems (`src/vm.rs` hot loop, GC, bootstrap) without profiling evidence and correctness tests.
3. **Keep changes focused**: Smallest complete change that works; never pad code or mix unrelated refactors.
4. **Preserve bootstrap parity**: Any syntax, AST, or bytecode change must ship in both `src/` and `compiler/*.kr` with `A == B == C` intact.
5. **Enforce safety and zero-dep rules**: Keep `#![forbid(unsafe_code)]`, zero external deps in root `Cargo.toml`, no `.unwrap()`/`.expect()`/`panic!()` in `src/`, checked integer math, LF line endings, and exact `print` vs `show` semantics.
6. **Verify thoroughly**: Run formatting, Clippy, tests (debug, release, `gc-stress`), `wasm32` check, rustdoc, and `benchmarks/ab.sh` when changing performance; explicitly state any check that could not be run locally (e.g., on Termux without Cargo).
7. **Maintain K-Real's identity & Termux first**: Adapt borrowed ideas only if they keep K-Real small, readable, and workable in Termux ARM64 + GitHub Actions workflows.
8. **Report accurately**: State changed files, reasons, exact commands run, pass/fail results, known limitations, and next steps.

---

# 30. Final Long-Term Direction

K-Real is growing from a verified, zero-dependency, self-hosted language core into a practical general-purpose software ecosystem:

```text
                     K-REAL ECOSYSTEM
                            |
              +-------------+-------------+
              |             |             |
           LANGUAGE      COMPILER       RUNTIME
        (src + .kr)   (SSA/LIR/JIT)  (VM + GC + ICs)
              |             |             |
              +-------------+-------------+
                            |
                     DEVELOPER TOOLS
              (CLI, fmt, check, map, doctor)
                            |
              +-------------+-------------+
              |             |             |
             LSP       BUILD/CACHE    TESTKIT/FUZZ
                            |
                      DEVELOPMENT SDK
              +-------------+-------------+
              |             |             |
           DESKTOP       ANDROID        WEB
         (planned)     (planned)   (kreal-wasm)
              |             |             |
              +-------------+-------------+
                            |
                PACKAGES & PYTHON BRIDGE
           (kreal.toml + registry + PyPI)
                            |
                      K-REAL STUDIO
```

The compiler, self-hosted front end, verifier, and register VM remain the rock-solid foundation. Closing the 15 ms performance gap, finishing `kreal.toml`/CLI toolchain integration, building real K-Real applications, and prototyping Termux-compatible Python interoperability are the immediate bridges from a strong language core to an everyday software ecosystem—progressively built and maintained in K-Real itself.

---

# v2.0 Integrated Architecture Amendments

The following requirements are part of the master plan and should be implemented through the original sections, not as a separate experimental branch. The existing K-Real core remains the foundation.

## A. Product architecture: Language → Runtime → Platform → Ecosystem

```text
                         VARIA ECOSYSTEM
                                |
              +-----------------+------------------+
              |                 |                  |
         VARIA LANGUAGE    VARIA RUNTIME      VARIA TOOLCHAIN
         syntax + checks   VM + GC + JIT      CLI + LSP + build
              |                 |                  |
              +-----------------+------------------+
                                |
                         VARIA SDK / HOST
                                |
          +---------------------+-----------------------+
          |                     |                       |
       VARIA UI             VARIA BRIDGE            SYSTEM SDK
   state/layout/input     Python/C/Rust/JS/etc.   fs/net/process/db
          |                     |                       |
       VARIA RENDER              +-----------+-----------+
   text/images/GPU/CPU                       |
          |                         APP / SERVICE TARGETS
   +------+------+------+            +------+------+------+
   |             |      |            |      |      |      |
 Android       Desktop Web/WASM     CLI   Android Desktop Web
 (primary)   Win/Linux/browser       |
   |
 Varia Pocket — first reference app
```

**Layer boundaries**
- `src/` remains the compact language/compiler/runtime core. Do not add UI, Android framework, Python embedding, GPU, network stacks, or large third-party dependencies to root `Cargo.toml`.
- `Host` remains the boundary for environment-specific behavior. Extend it through small, explicit host traits/capability interfaces rather than making the VM aware of Android or desktop APIs.
- Platform backends, foreign runtimes, renderers, and package integrations live in isolated crates under `crates/`.
- The application SDK composes these subsystems without requiring application developers to understand compiler internals.
- All new public APIs need a compatibility policy, capability declaration, tests, and examples.

## B. Mobile-first development promise

A developer using only an Android phone should be able to:

1. Install Varia Pocket and/or the Termux CLI.
2. Create a project from a template.
3. Edit `.kr` (and later `.vr`) files with syntax highlighting, completion, diagnostics, formatting, and project navigation.
4. Add packages and integrations with a clear permissions review.
5. Run tests and the app in an on-device preview/runtime.
6. Build a native Android APK, with local ARM64 builds when the toolchain/device permits and reproducible remote CI builds as a fallback.
7. Install, launch, inspect logs, capture crash reports, and profile the app.
8. Commit and push through Git, open issues/PRs, and retrieve build artifacts without switching to a desktop.

**No desktop-only bottleneck:** project creation, code editing, debugging, package management, device testing, release configuration, and publishing must all have phone-usable workflows. Heavy builds may run remotely, but the user must be able to initiate, monitor, cancel, and download them from the phone.

**Android constraints to design around**
- Small screens, one-handed operation, keyboard/IME behavior, gesture navigation, split-screen, rotation, process death, background restrictions, battery/thermal limits, and unreliable networks.
- Termux is a development environment, not the same sandbox as a packaged APK. Do not assume Termux Python, filesystem paths, or permissions exist inside the installed application.
- Support offline editing, local diagnostics, cached dependencies, and queued builds where practical.
- Make remote CI an optional acceleration/fallback, not a hidden requirement for basic editing and testing.

## C. Varia UI — declarative, reactive, retained, and mobile-native

The UI framework should take inspiration from GPUI, Flutter, Jetpack Compose, and SwiftUI without cloning their APIs or internal architecture. Its differentiator is a language-native, capability-aware, mobile-first application model with portable rendering and integrations.

**Required design principles**
- Declarative UI composition with predictable state ownership.
- Retained widget/node tree; update only invalidated nodes and affected layout/render regions.
- Reactive state/signals with explicit subscriptions and deterministic update scheduling.
- Composable components, slots, reusable themes, styles, and design tokens.
- Adaptive layouts for phone, tablet, foldable, desktop, and browser.
- Touch-first controls, gesture recognizers, keyboard/mouse/stylus support, focus and selection.
- Navigation stacks, deep links, state restoration, modal sheets, dialogs, tabs, and split views.
- Accessibility semantics, screen-reader labels, scalable text, contrast, reduced motion, and focus order as first-class APIs.
- Async tasks must never block the UI thread; lifecycle-aware cancellation and scheduling are required.
- UI code must remain testable without a physical display through deterministic layout/input/render test hosts.

**Framework subsystems**
1. `varia-ui-core`: widget tree, component model, reactive state, events, focus, accessibility tree.
2. `varia-layout`: constraints, flex, grid, intrinsic sizing, scrolling, virtualization, adaptive breakpoints.
3. `varia-text`: shaping, bidi, font fallback, emoji, text selection, IME composition, accessibility text metrics.
4. `varia-animation`: timeline, spring/easing curves, gesture-driven transitions, interruptible animations, reduced-motion policy.
5. `varia-render`: display lists, clipping, layers, transforms, images, glyphs, batching, dirty regions.
6. `varia-platform`: lifecycle, windows/surfaces, input, clipboard, file pickers, notifications, permissions.
7. `varia-ui-test`: snapshot, interaction, accessibility, deterministic-clock and fake-platform testing.

**Rendering pipeline**
```text
Varia app source
  -> component tree + reactive state
  -> layout / constraints / text measurement
  -> display list + dirty-region analysis
  -> render graph (layers, clips, images, glyphs, effects)
  -> GPU backend (OpenGL ES first; Vulkan where supported)
     or CPU fallback
  -> Android surface / desktop window / browser canvas
```

Start with a correct CPU renderer and a single practical accelerated backend. OpenGL ES is a pragmatic Android compatibility baseline; Vulkan can be added where device support and measured performance justify it. Keep renderer APIs backend-neutral. Never require Vulkan for the app to start. Add GPU device-loss recovery, context recreation, frame pacing, and memory budgets before claiming production readiness.

**Performance and UX budgets (initial targets, to be validated)**
- Target 60 FPS on supported mid-range devices; support 90/120 Hz when the device and workload allow.
- Aim for frame work within 16.67 ms at 60 Hz and 8.33 ms at 120 Hz; treat these as budgets, not universal guarantees.
- Input-to-visible-response target below 100 ms for ordinary interactions.
- Avoid full-tree rebuilds on state changes; virtualize long lists and recycle expensive image/text resources.
- No unbounded allocations in animation/frame loops; profile startup time, memory, thermal behavior, and battery use.
- Publish device-tier benchmarks with reproducible test scenes and disclose hardware/OS/build configuration.

**Scope control:** do not build a giant widget catalogue before the core is stable. First ship layout, text, scrolling, buttons, text fields, lists, navigation, images, dialogs/sheets, accessibility, and theming.

## D. Varia SDK and native application model

The SDK must make it possible to write the application logic and UI in Varia while using a thin native host only where platform integration requires it.

```text
Varia application (.kr / future .vr)
        |
        v
Varia project manifest + dependency graph
        |
        v
Compiler / bytecode / native backend
        |
        v
Varia Runtime + Varia UI
        |
        v
Platform adapter + FFI boundary
        |
        +--> Android host (Kotlin/Java adapter + NDK bridge)
        +--> Windows host
        +--> Linux host
        +--> WebAssembly/browser host
```

- Keep Kotlin/Java as a small Android lifecycle and platform adapter; business logic, application state, and most UI should be Varia.
- Do not promise that every Android API is directly callable from day one. Provide a generated/curated Android API bridge, typed wrappers, permission declarations, and safe fallbacks.
- Provide native application packaging, signing configuration, versioning, assets, icons, permissions, deep links, and release-channel metadata.
- The Android target must support APK first. Add AAB/Play publishing after reproducible APK packaging, signing, and device validation are stable.
- Desktop application SDKs should target Windows and Linux first. Browser/WASM remains a distinct host. Apple application SDKs are not in scope.

## E. Varia Bridge — broad integration strategy

The ecosystem must be useful on day one by connecting to mature libraries rather than rebuilding every capability.

### Integration tiers

| Tier | Integration | Proposed approach | Priority |
|---|---|---|---|
| 1 | Existing Python and PyPI | Process bridge first; optional embedded runtime only after size/ABI/security evaluation | Highest |
| 1 | C ABI / system libraries | Explicit FFI declarations, generated bindings, safe wrappers, ownership rules | Highest |
| 1 | Android platform APIs | Kotlin/JNI adapter and generated typed API bindings | Highest for Android |
| 2 | Rust libraries | C ABI or carefully versioned bridge; avoid unstable Rust ABI coupling | High |
| 2 | Java/Kotlin libraries | Android/JVM bridge with typed conversions and lifecycle rules | High |
| 2 | JavaScript/TypeScript | Web host bridge, browser APIs, npm interop via a controlled adapter | High |
| 2 | HTTP, WebSocket, databases | Standard protocols and capability-gated clients | High |
| 3 | WebAssembly components/plugins | Sandboxed portable extension ABI with explicit capabilities and resource limits | Medium |
| 3 | Cloud/AI services | Generated API clients, auth providers, streaming, retries, observability | Medium |
| 3 | Native GPU/media/game libraries | Optional platform crates with feature gates and tested fallback | Later |

### Python/PyPI plan

Preserve the original Python interoperability objective and expand it into a first-class bridge:
- Detect Python executable/version, virtual environments, site-packages, and Termux `$PREFIX` paths.
- Resolve installed modules without silently installing packages.
- Support calls, keyword arguments, primitive/list/map conversion, byte buffers, exceptions, and foreign-object handles.
- Provide streaming/async bridging without blocking the Varia event loop.
- Preserve Python reference lifetimes safely and expose explicit close/release behavior.
- Start with process-based IPC and a framed protocol to protect the zero-dependency core and isolate crashes. Evaluate embedded Python only as an optional adapter with explicit ABI, binary-size, GIL, packaging, and security costs.
- Test pure-Python packages first; native extension wheels require per-platform ABI validation and must be reported as unsupported when incompatible.
- For packaged Android apps, Termux's Python installation is not automatically available. Choose deliberately between bundled Python, app-private runtime provisioning, remote service calls, or an optional no-Python build.

### Integration safety contract

Every foreign integration must declare:
- Required capabilities (`net`, `fs`, `proc`, `env`, `camera`, `location`, `notifications`, etc.).
- Whether calls are synchronous, asynchronous, blocking, or callback-based.
- Data conversion and ownership/lifetime rules.
- Error and cancellation mapping.
- Supported platform/ABI/version matrix.
- Whether it runs in-process, in a subprocess, or in a sandbox.
- Package integrity and update policy.

No integration may bypass the `needs`/`fails` capability model or silently gain access to files, environment variables, processes, networks, credentials, or device sensors.

## F. Dynamic language experience with systems-grade discipline

The product goal is “Python-like iteration speed with Rust-inspired engineering guarantees,” not “Rust syntax plus Python syntax.” Keep the current readable language identity and improve its ability to scale.

Prioritize:
- Gradual, opt-in static type annotations and inference without making dynamic scripts cumbersome.
- Explicit ownership/borrowing analysis for foreign handles, files, sockets, GPU resources, and long-lived native objects.
- Structured concurrency, cancellation, timeouts, and clear task ownership.
- Typed interfaces for FFI and generated bindings.
- Capability/effect checking integrated with `needs`, `fails`, `provide`, and package metadata.
- Fast REPL, hot reload for development, good diagnostics, and deterministic builds.
- Native compilation and VM fallback with identical observable semantics where feasible.
- A stable module/package model and cross-module incremental compilation.

Do not add features solely to imitate Rust or Python. Every feature must be justified by a concrete use case, teachability, compatibility, implementation cost, and test plan.

## G. Varia Pocket — first Android reference application

**Varia Pocket is the first flagship app built with the platform.** It is both a real developer utility and the proving ground for the Android SDK, UI framework, renderer, package manager, diagnostics, and phone-only workflow.

### Product purpose

A mobile-first development environment for creating and managing Varia projects directly on Android. It should feel like a polished native Android application—not a desktop IDE squeezed onto a phone.

### Initial screens
1. **Home/dashboard:** recent projects, create/import, build status, quick actions, offline/online state.
2. **Project browser:** files, modules, assets, dependencies, search, Git status.
3. **Editor:** syntax highlighting, diagnostics, completion, symbol navigation, formatter, minimap optional, accessible selection, undo/redo.
4. **Mobile symbol keyboard:** optional row/panel for indentation, brackets, quotes, operators, common Varia keywords; must not fight the Android IME.
5. **Run/test console:** streaming output, structured errors, test results, filters, copy/share logs.
6. **Build center:** local/remote build selection, target configuration, progress, artifact retrieval, signing status.
7. **Preview/device panel:** run app preview, rotate/responsive-size simulation, touch inspection, accessibility tree.
8. **Package/integration manager:** dependencies, versions, permissions, capability diff, install/update/remove.
9. **Diagnostics/profiler:** crash reports, runtime logs, frame time, memory, network requests, renderer/backend status.
10. **Settings:** theme, font size, editor behavior, build provider, Git identity, security and permissions.

### Mobile interaction rules
- One-handed navigation, reachable primary actions, bottom navigation where appropriate, contextual bottom sheets, predictable back behavior.
- Editor adapts to IME resize/pan and split-screen; no hidden critical actions behind hover-only affordances.
- Logs and diagnostics remain readable on narrow screens; errors link directly to source lines.
- Offline-first project browsing and editing; network operations queue and clearly show their state.
- Accessibility is part of acceptance criteria, not a later polish task.
- Keep the first version focused: project management, editor, run/test, diagnostics, Git, and build artifacts. Do not attempt a full desktop IDE on the first release.

### Suggested implementation split
- Varia app logic and UI: written in Varia as soon as the UI runtime supports the required subset.
- Android shell: small Kotlin host for lifecycle, permissions, content URIs, notifications, package install handoff, and platform-specific APIs.
- Compiler/build service: on-device ARM64 when practical; GitHub Actions or a self-hostable remote runner for expensive or unsupported builds.
- Editor engine: reuse the Varia parser/LSP and existing syntax model; do not create a second parser.
- Git: integrate through a maintained native/CLI bridge with safe credential storage; never store tokens in project files or logs.

### Varia Pocket acceptance gates
- Can create, open, edit, save, search, and navigate a multi-file project on a phone.
- Can run examples and tests, show diagnostics with source locations, and format code.
- Can build a reproducible Android APK using a phone-controlled workflow.
- Can install and launch the generated APK on a real supported device.
- Can use Git clone/status/diff/commit/push with secure credential handling.
- Can recover project/editor state after activity recreation and process death.
- Has automated UI tests plus tests on at least one low/mid-range and one higher-tier Android device or emulator.
- No desktop is needed to complete the above workflow.

## H. Build, package, and release architecture

Extend `kreal.toml` compatibly into a project manifest (future `varia.toml`, with migration support):
- Project identity, version, entry point, modules, targets, features, assets, build profiles.
- Dependencies with source, version constraints, checksum, and optional platform conditions.
- Required capabilities and permission rationale.
- Foreign integrations and runtime requirements (including Python version/package declarations).
- Android package ID, min/target SDK, permissions, signing references, icons, version code.
- Desktop bundle metadata and Web/WASM output configuration.
- Reproducible build settings and lockfile.

Build graph requirements:
- Multi-file dependency graph and interface/body hash invalidation.
- Content-addressed cache, verified artifacts, deterministic archive ordering/timestamps.
- Incremental rebuilds and `--changed`.
- Cross-compilation matrix with clear toolchain diagnostics.
- Remote build protocol with signed artifact metadata and checksums.
- Build provenance/SBOM and dependency vulnerability reporting before 1.0.

Do not put signing keys or credentials in the manifest. Use OS-backed secure storage or environment/CI secrets.

## I. CLI and developer experience target

Proposed public CLI (not implemented until shipped):
```bash
varia new my_app
varia doctor
varia run
varia test
varia check
varia fmt
varia add <package>
varia remove <package>
varia update
varia doc
varia clean
varia lsp
varia ui dev
varia android doctor
varia android build
varia android install
varia android logs
varia package
```

During transition, `kreal` remains a fully supported compatibility alias. Every command needs `--json` output where useful, actionable diagnostics, stable exit codes, and automated CLI tests.

## J. Platform support policy

**First-class targets:** Android/ARM64, Linux/x86-64 and ARM64, Windows/x86-64, WebAssembly/browser, and practical ARM64 Linux devices/boards.

**Apple policy:** iOS and macOS application development are explicitly not supported product targets in this roadmap. Existing incidental compile checks may remain temporarily if they are low-cost and do not distort the architecture, but no Apple-specific UI, packaging, release, or support promises should be made.

**Support levels**
- Tier 1: release artifacts, CI tests, documented install path, bug triage, compatibility guarantees.
- Tier 2: compile/test coverage and documented limitations; no release guarantee.
- Experimental: backend prototype, feature-gated, no stability promise.

A target only moves to Tier 1 after real-device or real-OS testing, reproducible packaging, upgrade/uninstall tests, and documented capability coverage.

## K. Revised repository organization (target, not an instruction to create empty folders)

```text
varia/                         # repository rename only after migration decision
├── src/                       # existing compact safe core; keep DAG
├── compiler/                  # existing self-hosted front end and bundler
├── crates/
│   ├── kreal-wasm/            # compatibility crate; rename later
│   ├── kreal-jit/             # existing isolated native JIT
│   ├── varia-platform/        # host/platform abstraction
│   ├── varia-android/        # JNI/NDK + Android adapter
│   ├── varia-ui/             # widget tree, state, events
│   ├── varia-layout/         # constraints, flex/grid, virtualization
│   ├── varia-text/           # shaping, fonts, IME, selection
│   ├── varia-animation/      # scheduler and transitions
│   ├── varia-render/         # display lists and rendering backends
│   ├── varia-bridge-python/  # optional Python bridge
│   ├── varia-bridge-ffi/     # C ABI and generated binding support
│   └── varia-plugin-host/    # sandboxed extension host
├── apps/
│   └── varia-pocket/         # first Android reference app
├── tools/                    # formatter, LSP, inspector, profiler
├── examples/                 # language, integrations, UI, apps
├── tests/                    # existing suites plus UI/platform/bridge suites
├── benchmarks/               # language, startup, UI frame, memory, bridge
├── web/                      # existing browser playground
└── docs/                     # SPEC, ARCHITECTURE, PLAN, SDK, UI, PLATFORM
```

Only create a crate when a real dependency, safety, compilation, or ownership boundary exists. Avoid premature micro-crates and preserve the original rule against folders created merely to mirror roadmap phases.

## L. Expanded verification matrix

Add dedicated suites as the relevant subsystem exists:
- `ui_tests`: state propagation, widget identity, event ordering, disposal.
- `layout_tests`: constraints, text measurement, RTL, adaptive layouts, overflow.
- `render_tests`: clipping, transforms, blending, text/images, context loss, CPU/GPU parity.
- `animation_tests`: deterministic clocks, interruption, reduced motion, lifecycle pause.
- `input_tests`: touch, gesture competition, IME, keyboard, stylus, focus.
- `accessibility_tests`: semantics tree, screen reader labels, focus traversal, scaling.
- `lifecycle_tests`: pause/resume, process death, state restore, permission denial.
- `android_tests`: packaging, install/upgrade/uninstall, content URIs, notifications, signing.
- `bridge_tests`: ABI compatibility, conversion, ownership, exception mapping, cancellation.
- `package_tests`: lockfile integrity, checksum tampering, permission review, rollback.
- `pocket_e2e`: phone-only create/edit/test/build/install workflow.

All performance numbers must be measured on named devices and checked into versioned benchmark reports. Do not compare GPUI, Flutter, Compose, or native apps without equivalent workloads, hardware, compiler modes, and measurement methodology.

## M. Rebrand migration plan

1. Reserve the Varia name only after trademark, domain, GitHub, package-registry, and search collision checks.
2. Add a public rebrand notice and compatibility table to README/docs.
3. Introduce `varia` command as a new binary/alias while keeping `kreal`.
4. Support both `kreal.toml` and future `varia.toml`; provide a migration command and never silently rewrite projects.
5. Keep `.kr` source and `.gec` bytecode readable; introduce `.vr` only with explicit compiler support, editor support, and migration tooling.
6. Rename Cargo crates, package IDs, CI artifacts, docs, badges, and release assets in separate reviewable changes.
7. Rename the GitHub repository only after old links redirect and release automation is tested.
8. Remove legacy aliases only at a major version with a published deprecation schedule. No breaking rename should be mixed with compiler correctness or runtime safety work.

## N. Revised roadmap and critical path

This roadmap replaces the original phase ordering where it conflicts with mobile-first priorities. Deliverables—not calendar estimates—determine completion.

### Phase 0 — Repository truth and brand preparation *(partly done)*
- Verify current `main` CI and document exact baseline commit, tests, benchmark outputs, and known gaps.
- Audit README, SPEC, ARCHITECTURE, Cargo manifests, workflows, releases, and current public naming.
- Run Varia name clearance checks before public rebrand.
- Do not alter syntax, bytecode, or core architecture during the initial naming migration.

### Phase 1 — Close the existing core/toolchain gaps *(done)*
- Complete shared opcode table generation across Rust and self-hosted compiler/bundler.
- Wire project manifest parsing into run/test/check/build.
- Expose formatter as a native CLI command.
- Complete multi-file incremental caching and `--changed`.
- Add `doc`, `clean`, stable JSON diagnostics, and stronger `doctor`.
- Keep `A == B == C`, verifier, zero-dependency core, and all existing hardening tests green.

### Phase 2 — Integration bridge foundation *(started)*
- Prototype process-based Python bridge on Termux ARM64 and Linux.
- Define stable FFI value model, foreign handle lifetime rules, and error mapping.
- Add capability categories and permission review for integrations.
- Validate pure Python package calls, then document native-wheel limitations.
- Establish API generation for C headers and Android/Kotlin bindings.

### Phase 3 — UI and renderer proof of concept *(started)*
- Write UI specification and public component/state model.
- Prototype retained widget tree, reactive updates, layout, text, focus, and input.
- Build CPU renderer and a single Android accelerated backend.
- Ship basic accessibility semantics and deterministic UI tests before expanding widgets.
- Benchmark on actual Android hardware; revise frame/memory budgets from data.

### Phase 4 — Android SDK vertical slice
- Build minimal native host and lifecycle adapter.
- Display a Varia-rendered screen and handle touch, text input, rotation, pause/resume, and process recreation.
- Implement permissions, content URIs, app-private storage, network capability, and notifications through explicit platform APIs.
- Package, sign, install, update, and uninstall a reproducible APK.

### Phase 5 — Varia Pocket alpha
- Project browser/editor, formatter, diagnostics, run/test console, Git, build center, artifact retrieval.
- On-device preview and UI inspector.
- Phone-controlled remote CI workflow.
- Validate the entire create-to-install workflow with no desktop.

### Phase 6 — SDK and integration expansion
- Stabilize Python, C ABI, Android, HTTP/JSON, database, and Web APIs.
- Add package registry, lockfiles, integrity checks, permissions, and rollback.
- Introduce sandboxed WebAssembly plugins only after capability boundaries are proven.

### Phase 7 — Windows/Linux desktop and Web
- Windows and Linux app hosts, packaging, file dialogs, notifications, and input.
- Browser/WASM SDK and web UI backend.
- Reuse UI/state/layout APIs; adapt platform behavior rather than pretending every host is identical.

### Phase 8 — Studio and ecosystem maturity
- LSP, debugger, profiler, UI inspector, package search, project templates.
- Varia Studio may share components with Varia Pocket but must remain usable on desktop and phone form factors.
- Expand self-hosted tooling where the language/runtime are mature.

### Phase 9 — 1.0 stabilization
- Freeze language syntax, module model, bytecode ABI, package metadata, public SDK contracts, and supported target matrix.
- Publish compatibility policy, migration tools, security policy, package governance, and reproducible release process.
- Declare only those features and targets that pass their acceptance suites.

## O. Revised immediate priorities

1. *(Done)* Confirm repository `main` CI status and record the exact commit/benchmark state; the public README and architecture docs are the source of truth for current implementation, not this plan's future goals.
2. *(Done)* Finish the opcode table parity and remaining CLI/project-manifest integration.
3. *(Done)* Prototype the Python bridge as an isolated process adapter; preserve zero-dependency core.
4. *(Done)* Write the Varia UI specification and build a minimal retained-tree + layout prototype.
5. *(Next)* K-Real's own native compiler, then the rest of "Next" at the top of this document.
6. *(Waits for the move to Varia)* Build a minimal Android surface host that can display Varia-rendered UI and process touch/text/lifecycle events.
7. Turn that vertical slice into Varia Pocket, with the phone-only workflow as its acceptance test.
8. Expand integrations and desktop/Web targets only after the Android vertical slice proves the SDK boundary.

## P. Non-negotiable engineering guarantees

- Existing root core remains zero-dependency unless a deliberate, documented architecture decision is approved.
- Preserve `#![forbid(unsafe_code)]` in the safe core; isolate unsafe FFI/GPU/platform code in small audited crates.
- Preserve three-stage self-hosted compiler parity (`A == B == C`) for every compiler syntax/AST/bytecode change.
- Preserve deterministic `.gec` encoding and old decoder compatibility; no format bump without a concrete requirement.
- Verify all untrusted bytecode before execution; keep checked arithmetic, resource caps, and capability-gated host access.
- Do not silently grant network, filesystem, process, environment, sensor, or credential access to apps or plugins.
- No UI framework, foreign runtime, or graphics dependency inside the root core.
- No claims of broad platform support until packaging and runtime tests pass on actual targets.
- Every integration has an explicit support matrix and failure behavior.
- Every benchmark claim is reproducible and includes device/build context.
- AI coding agents must inspect existing code before changes, make focused patches, preserve tests, and report exact verification results.

## Q. Compiler, type system, memory safety, and execution model — expanded requirements

This section is a design target, not a statement that these mechanisms are already implemented in the repository. The current bootstrap compiler/runtime is Rust-based, but Rust is temporary and must not become a permanent dependency. Its use does not automatically make user programs memory-safe, statically type-safe, or universally faster. Those properties must be designed into Varia's language semantics, compiler pipeline, runtime, standard library, and foreign-function boundaries.

### Q1. Temporary Rust bootstrap and the user-language guarantee

- The current Rust compiler/VM is a temporary bootstrap implementation. Do not treat continued Rust development as the long-term default.
- During the bootstrap period, keep `#![forbid(unsafe_code)]` in the Rust core wherever possible and isolate unavoidable unsafe FFI/JIT/platform code behind audited boundaries.
- Use the current Rust implementation to validate early semantics and bootstrap Varia-written replacements, but make all lasting interfaces language- and ABI-neutral.
- Do not claim that a Rust-written VM makes arbitrary Varia programs safe. Varia needs its own checked semantics, bytecode verifier, memory model, and safe interop rules.
- C ABI compatibility is an integration boundary, not a mandate to implement the runtime in C. Likewise, Rust is not a permanent implementation mandate and is not categorically faster than C in every workload.

### Q2. “How you speak it is how you code it” — language identity

Varia should prioritize readable, direct, low-boilerplate code. Syntax should be easy to learn and predictable to read, while the compiler supplies strong inference, optimization, and safety checks behind the scenes.

The default experience should be:
- Beginners can write straightforward code without manually annotating every type or tuning every allocation.
- The compiler infers types and specializes common operations where it can do so without changing observable semantics.
- Errors explain the problem and show a practical correction, rather than requiring the user to understand compiler internals.
- Advanced users can opt into explicit types, constraints, ownership/lifetime annotations for foreign resources, performance controls, and lower-level APIs when they genuinely need them.
- The language avoids requiring users to write unsafe code for ordinary application development.

This is not a promise that every possible program is statically typed. The design should support a friendly dynamic surface with optional/inferred static guarantees and a well-defined gradual-typing boundary.

### Q3. Type system direction

Adopt a staged type model rather than choosing between “everything dynamic” and “everything statically typed”:

1. **Inference-first types:** infer local and cross-module types where declarations and control flow make the result unambiguous.
2. **Gradual typing:** permit dynamic values at explicit boundaries, but track those boundaries and insert checked conversions/guards where required.
3. **Strong typed core:** compiler IR, built-in collections, runtime intrinsics, FFI declarations, and standard-library hot paths should have precise internal types.
4. **Generics and specialization:** monomorphize or specialize performance-critical generic operations when code size and compile time remain reasonable.
5. **Refinement and narrowing:** use control-flow checks to narrow optional/union types and validate external input.
6. **Effect/capability types:** make filesystem, network, process, environment, sensor, and other privileged operations explicit and reviewable.
7. **Foreign-resource types:** represent native handles, Python objects, Java references, buffers, sockets, and GPU resources with explicit ownership/lifetime rules.

Dynamic operations must remain well-defined and safe. A dynamic value should never turn into unchecked memory access. Runtime type checks, bounds checks, null/option checks, and conversion errors must be deterministic and diagnosable.

### Q4. Memory-safety model for Varia programs

Choose and document a memory model before adding more native execution features. The target is memory safety by default, including when users write ordinary dynamic code.

- Managed Varia objects are allocated and reclaimed by the runtime; no raw pointer arithmetic is exposed in safe Varia code.
- The current GC design remains the starting point. Benchmark tracing/collection pauses, heap growth, allocation rate, and object lifetime patterns before deciding whether to add generational, incremental, or concurrent collection.
- Use stack allocation and scalar replacement for proven short-lived values where escape analysis makes it safe.
- Use value types/inline storage for small predictable data where semantics are clear.
- Make mutable aliasing and concurrency rules explicit. Prevent data races in safe code through ownership, isolation, or synchronized shared-state abstractions.
- FFI handles must be opaque and lifetime-managed; a foreign object must not outlive its owner or be released twice.
- All bytecode must pass verification before execution. Validate register indices, operand types, control-flow targets, stack/heap limits, and host-call signatures.
- Keep integer overflow, division, indexing, and conversion behavior specified and checked in safe mode. Any optimized unchecked path must be proven by compiler analysis and preserve the language's specified behavior.
- Resource limits must exist for untrusted code: instruction budgets or cancellation, recursion/stack limits, heap quotas, host-call quotas, and capability restrictions.

### Q5. Compiler pipeline and intermediate representations

Evolve the existing compiler incrementally. Do not replace working pieces merely to adopt a fashionable compiler architecture.

Proposed logical pipeline:

```text
Source (.kr; future .vr)
  -> lexer / parser
  -> AST + source map
  -> name and module resolution
  -> type inference / type checking / effect-capability checking
  -> typed, high-level IR (HIR)
  -> control-flow IR (CFG/SSA where useful)
  -> optimization passes
  -> Varia bytecode (.gec) and/or native code
  -> verifier
  -> runtime execution
```

- Keep the current bytecode/VM as a portable, deterministic execution target and semantic reference while the native backend evolves.
- Introduce typed IR and SSA/CFG analysis only where they improve optimization, diagnostics, or backend portability; preserve the current compiler's working structure during migration.
- Use one authoritative opcode/instruction definition to generate or validate the temporary Rust bootstrap and Varia-native compiler/runtime tables. Preserve three-stage bootstrap parity (`A == B == C`) during migration, then keep the Varia-native definition authoritative.
- Preserve source maps through every lowering stage so runtime errors and optimized native stack traces can point to original source locations.
- Make compiler passes deterministic and independently testable. Add golden tests for IR, bytecode, diagnostics, and optimizer transformations.
- Keep debug and release semantics equivalent. Optimization may remove redundant work but must not change program-visible behavior.

### Q6. Execution strategy: fast by default

A single execution mode is unlikely to satisfy scripts, interactive development, long-running services, and packaged mobile applications equally well. Use a tiered strategy, introduced only when measurements justify it:

1. **Fast startup / interpreter or VM:** compile quickly to verified bytecode; ideal for REPL, scripts, diagnostics, and development iteration.
2. **Baseline native compilation:** compile hot or release-targeted modules to native machine code with modest compile cost.
3. **Optimizing tier:** apply profiling-guided specialization and more expensive optimization to proven hot paths.
4. **AOT release builds:** produce native artifacts for Android ARM64, Linux, Windows, and other supported targets, with a portable bytecode fallback where appropriate.

The VM remains a correctness reference. Native and VM execution must share the same language semantics and pass differential tests. If a JIT is not available on a platform, the application must still run through AOT or the VM rather than fail unexpectedly.

Potential optimization work, prioritized by evidence:
- Inline small functions and remove redundant allocations.
- Specialize arithmetic and collection operations based on inferred types.
- Devirtualize calls and cache dynamic dispatch safely.
- Perform constant folding, dead-code elimination, common-subexpression elimination, and loop optimizations where correctness is proven.
- Use escape analysis and scalar replacement for short-lived objects.
- Reduce FFI boundary crossings and batch calls where possible.
- Optimize startup, code size, and memory footprint as well as peak throughput—especially on Android.

Do not promise that “bad code always beats Python, Lua, JavaScript, or C.” No language can guarantee that across all algorithms, libraries, runtimes, hardware, and workloads. A realistic product goal is that idiomatic Varia code is competitive and often substantially faster than comparable dynamic-language implementations, while beginner code gets good optimization without requiring manual micro-optimization. Publish benchmark suites covering cold start, warm throughput, allocation-heavy code, numeric loops, strings, collections, concurrency, I/O, FFI, and real applications. Compare equivalent algorithms and library behavior on the same hardware.

### Q7. Standard-library performance contract

The standard library is part of the performance promise. It should provide:
- Efficient arrays, maps, sets, strings, byte buffers, iterators, and numeric types.
- Predictable complexity documentation and allocation behavior.
- Fast JSON, HTTP, filesystem, compression, and concurrency primitives where included.
- Async I/O that does not block the UI or runtime scheduler.
- Stable APIs with optimized internal implementations and safe defaults.
- Optional low-level APIs for users who need explicit control, without making those APIs necessary for ordinary programs.

During bootstrap, optimized Rust implementations may sit behind safe Varia APIs. The long-term standard library and runtime must have Varia-owned implementations or stable, documented platform/foreign-library interfaces that do not require Rust. Keep optional third-party dependencies outside the minimal language core when possible.

### Q8. Validation gates before claiming “always fast”

Before making a public performance claim, require:
- A versioned benchmark harness and public methodology.
- Comparisons against current supported releases of Python, Lua, JavaScript runtimes, and relevant compiled-language baselines, including C/Rust where appropriate.
- Same machine, algorithm, input sizes, build modes, warmup, and dependency choices.
- Both startup/latency and throughput/memory measurements.
- Real ARM64 Android measurements, not only desktop benchmarks.
- Results for idiomatic beginner-level Varia code, not only hand-tuned examples.
- Regression thresholds in CI for stable microbenchmarks, with noisy hardware tests reported separately.

The aspiration is “fast without demanding that beginners become performance engineers.” The guarantee is that safe Varia code follows specified semantics and that compiler optimizations preserve those semantics—not that every source program beats every competitor.

### Q9. Originality and differentiation from Blood and other languages

Treat Blood as a performance inspiration, not a specification to copy. Varia needs its own coherent identity:
- **Readable-first syntax:** natural, compact expression with minimal ceremony.
- **Inference-first safety:** strong checks and safe runtime behavior without forcing beginners to annotate everything.
- **Tiered execution:** quick iteration plus optimized native release builds.
- **Capability-native integrations:** permissions and foreign calls are visible, typed, and auditable.
- **Phone-first toolchain:** a complete development and packaging workflow from Android itself.
- **One language across scripts and applications:** the same core language model scales from command-line automation to native UI and services.
- **Portable UI and rendering:** first-class mobile interfaces without tying the language to a single OS toolkit.

Before finalizing syntax or runtime choices, create a “Varia design principles” document that compares candidate features against the goals above. Every unique feature should solve a real developer problem, not exist only to appear different.

---

## Q.2 — Self-hosting as the destination architecture (Rust is temporary)

### Q.2.1 Principle

Rust is currently useful because Varia is young and its compiler/runtime are not yet independently complete. It is a bootstrap tool, not Varia's identity, required runtime, or permanent implementation language. The long-term objective is **Varia builds Varia**: the compiler, runtime, standard library, package manager, formatter, test tooling, language server, and core development tools should be implemented in Varia wherever technically appropriate.

This is stronger than merely having a self-hosted parser or front end. A Varia-written compiler that still links a Rust VM, requires Cargo to build, or depends on a Rust helper executable is not fully Rust-independent.

### Q.2.2 Staged bootstrap chain

1. **Bootstrap A — current host implementation:** use the existing Rust compiler/runtime to build and execute Varia code. Keep interfaces and formats documented so they can be replaced.
2. **Bootstrap B — Varia compiler on the Rust runtime:** implement the compiler in Varia and compile it with the existing bootstrap toolchain.
3. **Bootstrap C — Varia runtime and standard library:** implement the VM/runtime services, verifier, memory manager/GC, scheduler, and standard-library foundations in Varia or in Varia-controlled native backends. Where a tiny platform-specific primitive is unavoidable, define a stable ABI and isolate it.
4. **Bootstrap D — compiler self-rebuild:** compile the Varia compiler with itself. Compare artifacts and behavior against the bootstrap compiler, and run the complete conformance suite.
5. **Bootstrap E — independent build:** build the compiler/runtime from a clean environment with no Rust compiler, Cargo, Rust-built helper executable, or hidden Rust build step installed. Use only the documented Varia toolchain and explicitly declared platform SDK/toolchain dependencies.
6. **Bootstrap F — Rust retirement:** Rust may remain a supported foreign-language integration target, but it is no longer required to build, run, test, package, or maintain Varia.

### Q.2.3 Required proof gates

- Clean-room bootstrap succeeds on supported Linux and Android/Termux ARM64 environments, then Windows.
- Self-build output is reproducible within documented limits; any nondeterminism is measured and explained.
- Compiler and runtime conformance tests pass under both bootstrap and self-hosted implementations.
- Differential tests compare parsing, type/effect checking, bytecode, diagnostics, execution results, exceptions, and observable side effects.
- Bytecode and native backends are verified independently; no backend can silently bypass language safety rules.
- A dependency audit proves no mandatory Rust compiler, Cargo invocation, Rust shared library, or Rust helper is present in the clean build/run path.
- Varia can build its own compiler, runtime, standard library, package manager, and core tools from source using documented commands.

### Q.2.4 What remains allowed

Rust, .NET, C/C++, Python, Java/Kotlin, JavaScript, assembly, and other ecosystems remain valid *foreign integrations*. Removing Rust as a required implementation dependency does not mean banning Rust libraries or forbidding developers from calling them. It means Varia's own compiler/runtime must not depend on Rust to exist.

## Q.3 — Varia's original programming model (not OOP or a functional clone)

### Q.3.1 Design position

Varia must not be designed by taking conventional class-based OOP and renaming classes, nor by requiring developers to adopt a purely functional model. It should define its own programming model from first principles. The exact paradigm name is intentionally open until semantics, examples, and usability tests establish a better description.

The design target is a **direct, dynamic, intent-and-flow-oriented language**: developers express data, transformations, actions, relationships, and effects directly, without mandatory class hierarchies, ceremony-heavy declarations, or a requirement to make everything immutable or compose everything as pure functions.

This is a design direction, not a claim that the final syntax or semantics have already been implemented.

### Q.3.2 Proposed core concepts to investigate

- **Values first:** data and behavior can exist independently; ordinary values do not need to be wrapped in classes or objects.
- **Actions and flows:** describe what should happen and how work proceeds, with clear sequencing, branching, concurrency, and cancellation semantics.
- **Relations and composition:** connect capabilities and behaviors through explicit composition rather than inheritance trees.
- **Context-aware execution:** make scope, available capabilities, resource access, and execution context inspectable and controllable.
- **Dynamic by default, precise when needed:** infer types and validate common operations automatically; allow runtime-flexible values and gradual constraints without making the whole language untyped.
- **Mutable when useful, controlled when shared:** local mutation should be ergonomic; shared mutable state and cross-task access must have explicit rules.
- **First-class effects:** filesystem, network, process, UI, device, database, and foreign-runtime access should be visible to the checker and permission model.
- **Multiple scales:** the same concepts should work for a short script, a long-running service, a game, a UI, or a low-level systems component.

Do not implement every proposed concept at once. Create small executable language experiments and compare their readability, inference, debugging, performance, and implementation cost before freezing the language specification.

### Q.3.3 Explicit non-goals

- No mandatory class/inheritance hierarchy as the universal organization mechanism.
- No requirement that all code be pure or immutable.
- No implicit global access to host resources just because the language is dynamic.
- No hidden conversions or ambiguous dispatch that make errors unpredictable.
- No syntax that only looks novel but has unclear semantics or poor diagnostics.

## Q.4 — Dynamic language and universal interoperability

“Dynamic as possible” should mean flexible at the language boundary and highly interoperable—not untyped, unverifiable, or permissionless internally. Varia should be able to work with other languages at several distinct levels:

1. **Parse/read:** inspect source files, syntax trees, metadata, schemas, configuration, and generated code from other ecosystems.
2. **Import/bind:** generate or consume declarations for foreign libraries and APIs.
3. **Call:** invoke functions and exchange values across a stable ABI or runtime bridge.
4. **Embed/host:** run or host another runtime when the platform and licensing permit it.
5. **Exchange:** communicate through files, pipes, sockets, RPC, HTTP, WebSocket, database protocols, and standard data formats.
6. **Compile/link:** link native libraries or use supported compiler backends without pretending every foreign language has the same ABI or runtime model.

These are different capabilities. Being able to parse C# source does not automatically mean Varia can execute .NET assemblies; being able to call a C ABI does not automatically make arbitrary C++ classes safe to use. Documentation and tooling must identify the exact integration mode and supported versions.

### Q.4.1 .NET and CLR integration

.NET must be a planned first-class ecosystem integration, not an afterthought. Evaluate:
- Calling .NET libraries from Varia through a supported CLR hosting/embedding interface or a separately hosted bridge process.
- Exposing Varia functions to .NET through a stable C ABI or generated interop layer.
- Mapping strings, arrays, spans/buffers, numeric types, exceptions, async tasks, callbacks, and object handles.
- Explicit ownership and lifetime handling for managed/unmanaged objects; prevent callbacks after disposal and define thread-affinity rules.
- Runtime version selection, assembly loading, package restore, trimming/AOT constraints, and platform availability.
- Windows first for broad desktop CLR coverage, with Linux and Android evaluated separately against the actual .NET runtime support and packaging constraints.
- C#, F#, and other CLR languages as ecosystem targets, while avoiding a promise that all CLR features can be represented directly in Varia.

Prefer a stable, documented bridge with generated bindings over coupling Varia's core semantics to undocumented CLR internals. Measure startup, memory, binary size, call overhead, and deployment complexity before choosing in-process hosting versus out-of-process IPC.

### Q.4.2 Other language and platform adapters

Maintain separate adapters for Python, C, C++, Rust, Java/Kotlin, JavaScript/TypeScript, .NET, and WebAssembly. Each adapter must state whether it supports source parsing, library calls, runtime hosting, callbacks, async behavior, debugging, packaging, and cross-compilation. Use stable ABIs and protocols where possible; do not promise universal compatibility from one magical bridge.

## Q.5 — Assembly, machine code, and low-level execution

**ASM** commonly means *assembly language*: a human-readable representation of CPU instructions. **Machine code** is the encoded instruction bytes that a processor actually executes. Assembly is close to the machine, but it is not identical to raw machine-code bytes. The CPU executes machine instructions; lower-level implementation details such as microcode are generally hardware-internal and are not a portable application programming interface. Instruction sets differ (AArch64/ARM64, x86-64, and others), as do calling conventions, object formats, relocation rules, and operating-system ABIs.

Varia should provide a principled low-level path for systems programmers without requiring ordinary developers to write assembly.

### Q.5.1 Proposed low-level layers

- **Portable intrinsics:** expose common operations (atomics, SIMD, bit operations, crypto primitives where appropriate) through typed, target-aware APIs.
- **Inline assembly:** permit constrained, target-specific assembly in explicitly marked low-level modules, with declared inputs, outputs, clobbers, and safety contracts.
- **External assembly modules:** assemble `.s`/`.S` sources using the platform toolchain and link through documented calling conventions.
- **Native ABI/FFI:** call C-compatible functions and expose Varia functions through stable C ABI shims where supported.
- **Backend extensions:** let compiler backends emit target-specific instructions while preserving the language's defined semantics.
- **Raw machine-code buffers:** allow expert tooling to inspect or load code bytes only through a highly restricted executable-memory API, with verification, W^X policy, signing/trust boundaries, and platform-specific permissions.

### Q.5.2 Safety and security boundary

Raw machine-code execution must never be a casual escape hatch that silently disables all protections. It can corrupt memory, violate calling conventions, execute privileged or invalid instructions, or compromise the process. Therefore:
- Mark inline assembly and executable-memory operations as unsafe/privileged capabilities.
- Require explicit target architecture and ABI declarations.
- Validate register/stack alignment, clobbers, calling convention, and memory effects where statically possible.
- Keep executable memory non-writable while executable (W^X) and follow OS code-signing/JIT restrictions.
- Provide a safe default that rejects unsupported or unverifiable operations.
- Run untrusted machine code only in a sandboxed process or similarly isolated environment; never claim a bytecode verifier can prove arbitrary native machine code safe.
- Keep a portable fallback for code that does not require target-specific instructions.

The goal is to let Varia reach the machine when necessary—not to make raw opcodes the normal way to write applications. The best dynamic language should combine a high-level everyday experience with an honest, explicit route down to native code.

## Q.6 — Compiler architecture and backend independence

The compiler should be structured around a language-owned intermediate representation and stable backend contracts. Rust may implement the first version of these components, but their semantics and interfaces must not depend on Rust-specific types, crates, macros, or runtime behavior.

Recommended separation:

- Language front end: lexer, parser, module resolver, diagnostics, type/effect/capability analysis.
- Language-owned IR: typed and untyped representations, control-flow graph, optimization metadata, source mapping.
- Execution engines: interpreter/VM, baseline native compiler, optimizing native compiler, and WebAssembly backend where supported.
- Runtime contract: allocation, GC/ownership, scheduling, exceptions, FFI, reflection, dynamic values, and capability enforcement.
- Platform layer: operating-system services, ABI, linker/object format, JIT policy, and device APIs.
- Bootstrap adapter: temporary Rust host implementation, removable without changing Varia language semantics.

The VM and native backends must implement the same language specification. Backend-specific optimizations may differ, but observable results, errors, resource rules, and safety guarantees must remain consistent.

## Q.7 — Roadmap corrections and release gates

- **Immediate:** document the intended Varia programming model; prototype dynamic values, actions/flows, composition, effects, and diagnostics. Audit the current codebase for Rust dependencies and classify each as bootstrap-only, optional foreign integration, or permanent platform dependency.
- **Near term:** build a clean bootstrap boundary, language-owned IR and ABI specifications, and a .NET interop proof of concept alongside Python/C integration.
- **Mid term:** implement Varia-written compiler and runtime components, expand the native backends, and add assembly/intrinsic experiments on ARM64 and x86-64.
- **Self-hosting milestone:** compile the compiler with itself and pass differential/conformance tests.
- **Rust-independence milestone:** clean-room build and run without Rust installed; publish the dependency audit and reproducible instructions.
- **Ecosystem milestone:** stabilize .NET, Python, C ABI, Java/Kotlin, JS/TS, and WASM bridges with clear compatibility matrices.

Do not call Varia fully self-reliant until the clean-room Rust-free build gate passes. Do not call it a universal language bridge until each claimed adapter has a published and tested capability matrix.

---

## R. Updated final direction

Varia should become an original, highly dynamic, non-OOP-by-default general-purpose language and software platform. It should let developers move from a quick script to a packaged application or low-level system component without abandoning the language. Its identity must come from its own programming model—not from copying an existing paradigm—and from a self-hosted compiler/runtime, broad interop (including .NET), safe access to native capabilities, and a deliberate path from high-level code to assembly and machine-level execution.

Rust is temporary bootstrap infrastructure. The final destination is a Varia-written compiler, runtime, standard library, and toolchain that can build and maintain themselves without requiring Rust. Rust and other languages may still be used as optional foreign libraries. Varia should be approachable and dynamic without becoming untyped or unsafe by default. Android is the first proving ground; Windows, Linux, and Web are the wider platform family. Apple application targets are not part of the commitment.

---

## S. Carried over from the previous plan

Decisions and ideas from the earlier `PLAN.md` that the sections above do not repeat.

- **Ruled out:** lifetime syntax and hidden GC pauses. **Skipped:** explicit allocators, ARC, autofree. No LLVM, Clang or C output: K-Real's native code comes from its own compiler. Rust's `?` is not needed, because errors already propagate.
- **`kreal-jit`** stays a separate binary until native code covers loops, `f64` and calls.
- **Lints:** a check that cannot prove its finding stays quiet, ships with a program it must flag and a near-identical one it must accept, and never applies a fix on its own. Write new lints in `compiler/*.kr` over one shared fact table where possible.
- **Proposed, not decided:** clause checks in `test` and `build`; real error values with a tag and a message; `unreachable`; unit warnings from names; `@budget`; seeded hashing; escape checks on every call; a `kreald` warm daemon.
- **To test:** older binaries should reject `Raise` (49) as unknown, because `defer` and `raise` use it without a `.gec` version change.

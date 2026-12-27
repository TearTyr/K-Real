<div align="center">

# K-Real (KRL)

***"How you say it is how you code it."***

A fast, readable, safe dynamic programming language built in zero-dependency Rust — with a register bytecode VM, a byte-identical self-hosted compiler, and a WebAssembly browser playground.

[![K-Real CI](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/TearTyr/K-Real)](https://github.com/TearTyr/K-Real/releases)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Quick Example](#quick-example) · [Install](#install--cli-usage) · [Self-Hosted Compiler](#self-hosted-compiler) · [Benchmarks](#benchmarks) · [Docs](#documentation)

</div>

---

K-Real (`.kr`) blends **Python readability**, **Lua `end` blocks**, and **C#-style `model` clarity** for both software and the web. It is designed to be learnable in a week as a focused, portable alternative—not a replacement for established industry ecosystems.

## Highlights

- **Plain-intent syntax:** Readable keywords (`when`, `for each`, `repeat ... times`, `end`) with explicit block closers and no strict whitespace rules.
- **Signature `print` vs `show`:** `print` emits raw text with zero diagnostic overhead; `show` prints `[elapsed_ms] [line:N] [depth:D] [type] value` with no debugger setup.
- **Safe & sandboxed by default:** `#![forbid(unsafe_code)]` core crate, checked integer math (including `checked_rem`), strict types (`5 + "hi"` errors cleanly), nesting/call/memory caps, bytecode verification, `--fuel` execution caps, and explicit `--allow-fs` / `--allow-env` gates.
- **Fast register VM:** Hidden shapes, field/map/method inline caches, load-time superinstructions (`src/fuse.rs`), 31-byte inline strings (`InlineText`), pure `map`/`filter` kernels, `.gec` v3 bundles (with IEEE CRC32), and an iterative cycle-collecting mark-sweep GC.
- **Zero-dependency & portable:** No external crates in core `Cargo.toml`. Built around a swappable `Host` trait targeting Linux, macOS, Windows, Android/Termux, iOS, and WebAssembly (`wasm32-unknown-unknown`).
- **Self-hosted front end:** Lexer, parser, bytecode compiler, `.gec` writer, and bundler written in K-Real (`compiler/*.kr`), verified byte-identical to Rust via a 3-stage bootstrap (`A == B == C`) in CI.

> **Honest tradeoffs:** K-Real has a small ecosystem (no package registry or C-extension stack) and does not have a JIT/AOT back end yet—it is not meant to replace Rust, Zig, C, or tuned JIT engines for heavy compute.

---

## Quick Example

Adapted from [`examples/ticket_system.kr`](examples/ticket_system.kr):

```ruby
customers = []
next_ticket = 1

when issue_ticket(customer):
    ticket = {
        id: next_ticket,
        owner: customer,
        status: "open"
    }
    customers.add(ticket)
    next_ticket += 1

    print "Ticket #{ticket.id} issued to {customer}"
    show ticket
    return ticket
end

issue_ticket("Kai")
issue_ticket("Mira")
print "Total issued: {len(customers)}"
```

**Output** *(elapsed time varies per machine)*:

```text
Ticket #1 issued to Kai
[0.042ms] [line:14] [depth:1] [map] {id: 1, owner: "Kai", status: "open"}
Ticket #2 issued to Mira
[0.068ms] [line:14] [depth:1] [map] {id: 2, owner: "Mira", status: "open"}
Total issued: 2
```

---

## Install & CLI Usage

Download pre-built binaries (`linux-x86_64`, `windows-x86_64.exe`, `macos-arm64`, `kreal_wasm.wasm`, `SHA256SUMS.txt`) from [Releases](https://github.com/TearTyr/K-Real/releases), or build from source (Rust 1.88+, edition 2024):

```bash
cargo build --locked --release
```

| Command | Description |
|---|---|
| `kreal repl [--allow-fs] [--allow-env]` | Start an interactive session |
| `kreal run app.kr` | Run sandboxed (no filesystem or env access) |
| `kreal run --allow-fs --allow-env --fuel 100000 app.kr -- arg1 arg2` | Run with explicit permissions, fuel cap, and CLI args |
| `kreal run app.gec` | Run a pre-compiled `.gec` (or legacy `.krc`) bundle |
| `kreal build app.kr -o app.gec` | Bundle multi-file imports & compile to `.gec` v3 |
| `kreal test app_tests.kr` | Run `test "..." : ... end` blocks |
| `kreal check app.kr` | Lex, parse, compile, and verify without running |
| `kreal dump --tokens\|--ast app.kr` | Print deterministic token or AST dumps |
| `kreal dis app.kr\|app.gec` | Disassemble bytecode |
| `kreal version` / `kreal help` | Print version or CLI usage |

---

## Self-Hosted Compiler

`compiler/*.kr` (`lexer.kr`, `parser.kr`, `codegen.kr`, `gec.kr`, `bundler.kr`, `build.kr`) implements the entire front end in K-Real and emits `.gec` v3 bundles byte-identical to Rust. Run the 3-stage bootstrap yourself:

```bash
kreal build compiler/build.kr -o gec_a.gec
kreal run --allow-fs gec_a.gec -- compiler/build.kr -o gec_b.gec
kreal run --allow-fs gec_b.gec -- compiler/build.kr -o gec_c.gec
cmp gec_a.gec gec_b.gec && cmp gec_b.gec gec_c.gec
```

`gec_b.gec` is a standalone bundle and can compile programs from an empty directory with no `.kr` compiler sources present.

---

## Standard Library & Built-ins

**Built-ins:** `len`, `type_of`, `text`, `num`, `range`, `input`

| Import | Binding | Highlights |
|---|---|---|
| `use math` | `math` | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `use bit` | `bit` | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `use json` | `json` | `parse`, `stringify` (depth-, cycle-, and 16 MiB-capped) |
| `use sys` | `sys` | `args()`, `time_ms()`, gated `env(key)` (`--allow-env`) |
| `use sys.fs` | `fs` | Gated `--allow-fs`: `read`, `write`, `append`, `exists`, `list_dir`, `read_bytes`, `write_bytes` |
| `use random` | `random` | Deterministic seedable PRNG: `seed`, `int`, `float` |
| `use web.dom` | `dom` | Browser/WASM host: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert`, `on_click` |

---

## Benchmarks

Recorded median wall-clock times (ms, **including process startup**) from the 13-test x86-64 CI run:

| Test | Plain | PGO | Py | Py/PGO |
|---|---:|---:|---:|---:|
| `closures` | 8.7 | 8.9 | 24.4 | 2.74× |
| `fib` | 32.1 | 29.5 | 30.1 | 1.02× |
| `float_math` | 17.2 | 16.8 | 25.8 | 1.54× |
| `json_records` | 16.6 | 14.0 | 47.8 | 3.41× |
| `list_ops` | 25.8 | 26.0 | 41.3 | 1.59× |
| `loop_fn` | 27.2 | 26.5 | 38.4 | 1.45× |
| `loop_top` | 30.7 | 30.6 | 40.6 | 1.33× |
| `map_ops` | 23.6 | 21.8 | 31.9 | 1.46× |
| `objects` | 16.7 | 16.2 | 16.9 | 1.04× |
| `startup` | 3.3 | 3.5 | 11.0 | 3.14× |
| `text_ops` | 21.4 | 18.0 | 21.3 | 1.18× |
| `tickets` | 12.6 | 12.3 | 27.2 | 2.21× |
| `trees` | 18.3 | 17.2 | 24.3 | 1.41× |

**PGO matches or beats Python on 13 of 13 tests.** Subtracting startup (`3.5 ms` K-Real vs `11.0 ms` Python), K-Real wins **8 of 12** on pure execution (`json_records` 3.50×, `closures` 2.48×, `tickets` 1.84×, `list_ops` 1.35×, `loop_fn` 1.19×, `map_ops` 1.14×, `float_math` 1.11×, `loop_top` 1.09×), while `trees` (0.97×), `fib` (0.73×), `text_ops` (0.71×), and `objects` (0.46×) are targets for the next pass.

> **Expanded suite & PGO note:** `benchmarks/suite/` now covers **23 benchmarks** (adding `bit_crc32`, `dispatch_poly`, `gc_churn`, `gc_large_live`, `log_scan`, `nbody`, `ndjson_filter`, `quicksort`, `sieve`, and `upvalue_hot`). Because PGO showed regressions on recursion in newer x86-64 toolchains, CI benchmarks plain builds on both x86-64 and ARM64 and tracks PGO in `nightly.yml`. Run locally with:
> ```bash
> bash benchmarks/build_pgo.sh && bash benchmarks/run_suite.sh
> ```

---

## Architecture & Playground

```text
Source (.kr) ──► Lexer ──► Parser (AST) ──► Register Compiler (kir.rs) ──► .gec v3 Verifier
                                                                                │
Host (Native / Test / WASM) ◄── Register VM (vm.rs + fuse.rs + GC) ◄────────────┘
```

- `src/` — Zero-dependency `#![forbid(unsafe_code)]` Rust compiler, verifier, `.gec` codec, bundler, GC, and register VM.
- `compiler/` — Self-hosted K-Real front end matching Rust byte-for-byte.
- `crates/kreal-wasm/` — Thin isolated FFI shim keeping core `kreal` safe.
- `web/index.html` — Browser playground deployed via [`.github/workflows/pages.yml`](.github/workflows/pages.yml) (enable **Settings → Pages → Source: GitHub Actions** once on GitHub).
- `benchmarks/` — Suite, A/B runner (`ab.sh`), differential tester (`difftest.py`), and seeded mutation fuzzer (`fuzz.py`).

---

## Roadmap

- [x] **v0.1.0 — Foundation:** Language spec, zero-dep Rust compiler & VM, `print`/`show`, `when`, `model`, `match`, `try/catch`, loops, `use math`, CI + WASM lib check.
- [x] **v0.2.0 — Stdlib, REPL & Web:** `kreal repl`, expanded `text`/`list`/`map`, `input()`, `json`/`sys`/`random`, gated `sys.fs` & `sys.env`, `crates/kreal-wasm` + browser playground, benchmark harness, multi-platform Releases.
- [x] **v0.3.0 — Performance Engine:** Register bytecode VM, `.gec` bundling/verifier, hidden shapes & inline caches, `InlineText`, pure `map`/`filter` kernels, closures/upvalues, multi-file imports, `model` methods, `use bit`, and cycle-collecting Arena GC.
- [ ] **v0.4.0 — Self-Hosted Front End:** Complete & CI-verified (`compiler/*.kr`, 3-stage bootstrap `A == B == C` green); finalizing phone timings and `v0.4.0` tag. See [`docs/PLAN-v0.4.md`](docs/PLAN-v0.4.md).
- [ ] **v0.5+ — IR, Wasm & Native:** Flat SSA IR + GVN, direct `.wasm` AOT emitter, and isolated profile-guided JIT (`crates/kreal-jit/`). See [`docs/PLAN-v0.5.md`](docs/PLAN-v0.5.md) and [`docs/ARCHITECTURE-v0.5.md`](docs/ARCHITECTURE-v0.5.md).

---

## Documentation

- [`docs/SPEC.md`](docs/SPEC.md) — Language specification & limits
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — File-by-file contributor guide
- [`docs/GEC.md`](docs/GEC.md) — `.gec` v3 binary format & opcode reference
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — Benchmark suite & measurement rules
- [`docs/PLAN-v0.4.md`](docs/PLAN-v0.4.md) · [`docs/PLAN-v0.5.md`](docs/PLAN-v0.5.md) · [`docs/ARCHITECTURE-v0.5.md`](docs/ARCHITECTURE-v0.5.md) — Roadmaps
- [`AGENTS.md`](AGENTS.md) — Rules & checks for contributors and AI coding agents

## License

[MIT](LICENSE)

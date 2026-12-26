# K-Real (KRL)

[![K-Real CI](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml)

> ***"How you say it is how you code it."***

**K-Real** (`.kr`) is a personal, open-source dynamic programming language built for **both software and web**. It blends **Python readability**, **Lua simplicity**, and **C#-style `model` clarity**—easy enough to learn in one week, built as a focused alternative rather than a replacement for established industry languages.

## Where K-Real Fits
**Strengths:**
- **Plan it = Type it:** Plain intent keywords (`when`, `for each`, `repeat ... times`, `end`) that read cleanly aloud and keep block structure explicit without strict whitespace rules.
- **Signature `print` vs `show`:** `print` outputs raw text with zero diagnostic overhead; `show` emits `[elapsed_ms] [line:N] [depth:D] [type] value` without setting up a debugger.
- **Safe by Default:** Core crate uses `#![forbid(unsafe_code)]`, checked integer math (including `checked_rem`), strict types (`5 + "hi"` errors cleanly), nesting/call/memory caps, bytecode verification, and explicit `--allow-fs` / `--allow-env` permission gates.
- **Portable & Zero Runtime Dependencies:** Built around a swappable `Host` trait with no external crates in core—runs natively on desktop/server/low-spec systems and in WebAssembly (`wasm32-unknown-unknown`).
- **Fast Bytecode Engine:** Register VM with hidden shapes, field/map/method inline caches, 31-byte inline strings (`InlineText`), pure integer `map`/`filter` kernels, closures/upvalues, `model` methods, multi-file `.kr` imports, `.gec` bundling, and iterative cycle-collecting mark-sweep GC.

**Tradeoffs (vs Python / Lua / JS / Rust):**
- Small ecosystem—no package registry or C-extension stack like Python or npm.
- Bytecode VM without a JIT/AOT back end yet—not meant to replace Rust, Zig, C, or tuned JIT engines for heavy compute (see [`docs/SPEC.md`](docs/SPEC.md)).

## Quick Example (`examples/ticket_system.kr`)
```kreal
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

## Standard Modules (v0.3.0)
| Import | Binding | Highlights |
|---|---|---|
| `use math` | `math` | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `use bit` | `bit` | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `use json` | `json` | `parse`, `stringify` (depth-, cycle-, and 16 MiB-capped) |
| `use sys` | `sys` | `args()`, `time_ms()`, gated `env(key)` (`--allow-env`) |
| `use sys.fs` | `fs` | Gated `--allow-fs`: `read`, `write`, `append`, `exists`, `list_dir`, `read_bytes`, `write_bytes` |
| `use random` | `random` | Deterministic seedable PRNG: `seed`, `int`, `float` |
| `use web.dom` | `dom` | Browser/WASM host: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert`, `on_click` |

Built-ins: `len`, `type_of`, `text`, `num`, `range`, `input`.

## Install & CLI Usage
Download pre-built binaries (`linux-x86_64`, `windows-x86_64.exe`, `macos-arm64`, `kreal_wasm.wasm`, `SHA256SUMS.txt`) from [Releases](https://github.com/TearTyr/K-Real/releases), or build from source (requires Rust 1.88+):

```bash
cargo build --release
./target/release/kreal repl                                  # Interactive session
./target/release/kreal run examples/ticket_system.kr         # Sandboxed (no fs/env access)
./target/release/kreal run --allow-fs --allow-env app.kr -- arg1 arg2
./target/release/kreal test app_tests.kr                     # Run test blocks
./target/release/kreal build app.kr -o app.gec               # Bundle & compile to .gec
./target/release/kreal check examples/ticket_system.kr       # Lex, parse & compile only
./target/release/kreal dump --tokens|--ast app.kr            # Dump tokens or AST
./target/release/kreal dis examples/ticket_system.kr         # Disassemble bytecode
./target/release/kreal version
./target/release/kreal help
```

## Benchmarks (CI, Median Wall-Clock in ms)
Run locally with `bash benchmarks/build_pgo.sh && bash benchmarks/run_suite.sh`. Latest GitHub Actions run (including process startup):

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

**PGO matches or beats Python on 13 of 13 tests.** Subtracting startup (`3.5 ms` K-Real vs `11.0 ms` Python), K-Real wins **8 of 12** on pure execution (`json_records` 3.50×, `closures` 2.48×, `tickets` 1.84×, `list_ops` 1.35×, `loop_fn` 1.19×, `map_ops` 1.14×, `float_math` 1.11×, `loop_top` 1.09×), while `trees` (0.97×), `fib` (0.73×), `text_ops` (0.71×), and `objects` (0.46×) remain targets for the next pass.

## Web Playground
Thin isolated FFI shim in `crates/kreal-wasm/` keeps core `kreal` `#![forbid(unsafe_code)]`; `web/index.html` deploys via `.github/workflows/pages.yml` (enable **Settings → Pages → Source: GitHub Actions** once on GitHub).

## Roadmap
- [x] **v0.1.0 (Foundation):** Spec, zero-dep Rust bytecode compiler & VM, `print`/`show`, `when`, `model`, `match`, `try/catch`, loops, `use math`, CI + WASM lib check.
- [x] **v0.2.0 (Stdlib, REPL, Web & Tooling):** `kreal repl`, expanded `text`/`list`/`map`, `input()`, `json`/`sys`/`random`, math extras, gated `sys.fs` & `sys.env`, `crates/kreal-wasm` + browser playground, benchmark harness, and multi-platform GitHub Releases.
- [x] **v0.3.0 (Performance Engine):** Register bytecode VM + `.gec` bundling/verifier, hidden shapes & field/map/method inline caches, `InlineText`, pure `map`/`filter` kernels, closures/upvalues, multi-file `.kr` imports, methods in `model`, `use bit`, and iterative cycle-collecting Arena GC (13/13 vs Python in CI).
- [x] **v0.4 (Self-hosted front end):** K-Real compiler matching Rust byte for byte (`lexer.kr`, `parser.kr`, `codegen.kr`, `gec.kr`, `bundler.kr`, `build.kr`) with 3-stage CI bootstrap (`A == B == C`). See [`docs/PLAN-v0.4.md`](docs/PLAN-v0.4.md).
- [ ] **v0.5+ (Native):** JIT/AOT back end. **Later:** type hints, `async`, HTTP server.

## Docs
- [`docs/SPEC.md`](docs/SPEC.md) · [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) · [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) · [`docs/GEC.md`](docs/GEC.md) · [`docs/PLAN-v0.4.md`](docs/PLAN-v0.4.md) · [`AGENTS.md`](AGENTS.md)

## License
MIT

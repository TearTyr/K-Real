# K-Real (KRL)

[![K-Real CI](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml)

> ***"How you say it is how you code it."***

**K-Real** (`.kr`) is a personal, open-source dynamic programming language built for **both software and web**. It blends **Python readability**, **Lua simplicity**, and **C#-style `model` clarity**—easy enough to learn in one week, built as a focused alternative rather than a replacement for established industry languages.

## Where K-Real Fits
**Strengths:**
- **Plan it = Type it:** Plain intent keywords (`when`, `for each`, `repeat ... times`, `end`) that read cleanly aloud and keep block structure explicit without strict whitespace rules.
- **Signature `print` vs `show`:** `print` outputs raw text with zero diagnostic overhead; `show` emits `[elapsed_ms] [line:N] [depth:D] [type] value` without setting up a debugger.
- **Safe by Default:** Core crate uses `#![forbid(unsafe_code)]`, checked integer math (including `checked_rem`), strict types (`5 + "hi"` errors cleanly), nesting/call/memory caps, and explicit `--allow-fs` / `--allow-env` permission gates.
- **Portable & Zero Runtime Dependencies:** Built around a swappable `Host` trait with no external crates in core—runs natively on desktop/server/low-spec systems and in WebAssembly (`wasm32-unknown-unknown`).
- **All-in-One CLI & Browser Module:** Ships with `run`, `repl`, `check`, `dis`, built-in `json`/`math`/`random`/`sys`/`sys.fs`/`web.dom`, and a standalone WASM playground (`crates/kreal-wasm` + `web/index.html`).

**Tradeoffs (vs Python / Lua / JS / Rust):**
- Small ecosystem—no package registry or C-extension stack like Python or npm.
- Bytecode VM without a JIT yet—not meant to replace Rust, Zig, C, or tuned JIT engines for heavy compute.
- No closures, multi-file `.kr` imports, methods inside `model`, or cycle-collecting GC yet (see [`docs/SPEC.md`](docs/SPEC.md)).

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

## Standard Modules (v0.2.0)
| Import | Binding | Highlights |
|---|---|---|
| `use math` | `math` | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `use json` | `json` | `parse`, `stringify` (depth-, cycle-, and 16 MiB-capped) |
| `use sys` | `sys` | `args()`, `time_ms()`, gated `env(key)` (`--allow-env`) |
| `use sys.fs` | `fs` | Gated `--allow-fs`: `read`, `write`, `append`, `exists`, `list_dir` |
| `use random` | `random` | Deterministic seedable PRNG: `seed`, `int`, `float` |
| `use web.dom` | `dom` | Browser/WASM host: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert` |

Built-ins: `len`, `type_of`, `text`, `num`, `range`, `input`.

## Install & CLI Usage
Download pre-built binaries (`linux-x86_64`, `windows-x86_64.exe`, `macos-arm64`, `kreal_wasm.wasm`, `SHA256SUMS.txt`) from [Releases](https://github.com/TearTyr/K-Real/releases), or build from source (requires Rust 1.88+):

```bash
cargo build --release
./target/release/kreal repl                                  # Interactive session
./target/release/kreal run examples/ticket_system.kr         # Sandboxed (no fs/env access)
./target/release/kreal run --allow-fs --allow-env app.kr -- arg1 arg2
./target/release/kreal check examples/ticket_system.kr       # Lex, parse & compile only
./target/release/kreal dis examples/ticket_system.kr         # Disassemble bytecode
./target/release/kreal version
./target/release/kreal help
```

## Web Playground & Benchmarks
- **WebAssembly Playground:** Thin isolated FFI shim in `crates/kreal-wasm/` keeps core `kreal` `#![forbid(unsafe_code)]`; `web/index.html` deploys via `.github/workflows/pages.yml` (enable **Settings → Pages → Source: GitHub Actions** once on GitHub).
- **Benchmarks:** Run `bash benchmarks/run_bench.sh` after `cargo build --release` to compare `fib(28)`, `loop(200k)`, `tickets(5k)`, and `print` vs `show` against installed `python3`, `node`, and `lua`. CI also writes the latest run summary straight into GitHub Actions.

## Roadmap
- [x] **v0.1.0 (Foundation):** Spec, zero-dep Rust bytecode compiler & VM, `print`/`show`, `when`, `model`, `match`, `try/catch`, loops, `use math`, CI + WASM lib check.
- [x] **v0.2.0 (Stdlib, REPL, Web & Tooling):** `kreal repl`, expanded `text`/`list`/`map`, `input()`, `json`/`sys`/`random`, math extras, gated `sys.fs` & `sys.env`, `crates/kreal-wasm` + browser playground, benchmark harness, and multi-platform GitHub Releases.
- [ ] **v0.3 (Performance Engine):** Compact `Copy` bytecode + constant pool, flat indexed slots & contiguous stack frames, typed fast-path opcodes, `model` inline caches, bytecode verifier, closures/upvalues, multi-file `.kr` imports, methods in `model`, and Arena GC.
- [ ] **v0.4 (Pro Layer):** Optional static type hints, `async when` / `await`, built-in `kreal test`, HTTP server, `.krc` bytecode cache, fuel budgeting & richer stack traces.
- [ ] **v1.0 (Self-Hosting):** Rewrite lexer, parser, and compiler in K-Real itself.

## Docs
- [`docs/SPEC.md`](docs/SPEC.md) · [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) · [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) · [`AGENTS.md`](AGENTS.md)

## License
MIT

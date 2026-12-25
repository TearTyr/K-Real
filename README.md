# K-Real (KRL)

> ***"How you say it is how you code it."***

**K-Real** (`.kr`) is a personal, open-source dynamic programming language built for **both software and web**. It blends **Python readability**, **Lua simplicity**, and **C#-style `model` clarity**—easy enough to learn in one week, built as a focused alternative rather than a replacement for established industry languages.

## Where K-Real Fits
**Strengths:**
- **Plan it = Type it:** Plain intent keywords (`when`, `for each`, `repeat ... times`, `end`) that read cleanly aloud and keep block structure explicit without strict whitespace rules.
- **Signature `print` vs `show`:** `print` outputs raw text with zero diagnostic overhead; `show` emits `[elapsed_ms] [line:N] [depth:D] [type] value` without setting up a debugger.
- **Safe by Default:** `#![forbid(unsafe_code)]`, checked integer math (including `checked_rem`), strict types (`5 + "hi"` errors cleanly), bounded nesting/calls/memory caps, and `--allow-fs` permission gating for file access.
- **Portable & Lightweight:** Zero external runtime dependencies behind a clean `Host` trait—runs on modern systems, older/low-spec hardware, and WebAssembly (`wasm32-unknown-unknown`).

**Tradeoffs (vs Python / Lua / JS / Rust):**
- Small ecosystem—no large package registry or C-extension stack like Python or npm.
- Bytecode VM without a JIT yet—not intended to replace Rust, Zig, C, or tuned JIT engines for heavy compute.
- No closures or cycle-collecting GC yet (documented in [`docs/SPEC.md`](docs/SPEC.md)).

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
```

## CLI Usage
Requires Rust 1.88 or newer.

```bash
cargo build --release
./target/release/kreal repl                              # Interactive session
./target/release/kreal run examples/ticket_system.kr     # Sandboxed (no file access)
./target/release/kreal run --allow-fs script.kr          # Allow use sys.fs
./target/release/kreal check examples/ticket_system.kr   # Lex, parse & compile only
./target/release/kreal dis examples/ticket_system.kr     # Inspect bytecode
```

## Roadmap
- [x] **v0.1 (Foundation):** Spec, zero-dep Rust bytecode compiler & VM, `print`/`show`, `when`, `model`, `match`, `try/catch`, loops, `use math`, CI + WASM lib check.
- [ ] **v0.2 (Stdlib, REPL & Web Bridge):** `kreal repl`, expanded `text`/`list`/`map`, `input()`, gated `use sys.fs`, `use web.dom` host hook *(done)* → `kreal-wasm` browser playground, real benchmarks & release workflow *(next)*.
- [ ] **v0.3 (Performance Engine):** Indexed local slots, NaN-boxed `Value`, inline caching.
- [ ] **v0.4 (Pro Layer):** Optional static type hints, `async when` / `await`.
- [ ] **v1.0 (Self-Hosting):** Rewrite lexer, parser, and compiler in K-Real itself.

## Docs
- [`docs/SPEC.md`](docs/SPEC.md) · [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) · [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) · [`AGENTS.md`](AGENTS.md)

## License
MIT

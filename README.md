# K-Real (KRL)

> ***"How you say it is how you code it."***

**K-Real** (`.kr`) is a fast, stable, readable dynamic programming language built for **both software and web**. It blends **Python readability**, **Lua simplicity**, and **C#-style structural clarity**—easy enough to learn in one week, deep enough to master for real production systems.

## Why K-Real?
- **Plan it = Type it:** Write logic almost the way you explain it out loud.
- **Signature `print` vs `show`:**
  - `print` = fast, raw output with zero diagnostic overhead.
  - `show` = built-in diagnostic output with `[elapsed_ms] [line:N] [depth:D] [type] value`.
- **Fast & Stable Core:** Compiles directly to bytecode executed by a stack VM with `#![forbid(unsafe_code)]`, checked integer math, and call-depth, stack and nesting limits.
- **Modern *and* Legacy Friendly:** Zero external runtime dependencies and a clean `Host` trait—runs on modern desktops, servers, older/low-spec hardware, embedded wrappers, and WebAssembly (`wasm32-unknown-unknown`).
- **Self-Hosting Roadmap:** Built in Rust today for safety and WASM reach, designed to bootstrap into K-Real itself as the language matures.

## Quick Example (`examples/ticket_system.kr`)
```kreal
# Customer Ticket System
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
./target/release/kreal run examples/ticket_system.kr     # Execute a .kr script
./target/release/kreal check examples/ticket_system.kr   # Lex, parse & compile without running
./target/release/kreal dis examples/ticket_system.kr     # Inspect generated K-Real bytecode
./target/release/kreal version                           # Print version
./target/release/kreal help                              # Print help
```

## Goals & Roadmap
- [x] **v0.1 (Foundation):** Spec, zero-dep Rust bytecode compiler & VM, `print`/`show`, `when`, `model`, `match`, `try/catch`, loops, `use math`, CI + WASM lib check.
- [ ] **v0.2 (Stdlib & Web Bridge):** `web.dom` WASM bindings, `sys.fs` native bindings, REPL, string/list utility expansion.
- [ ] **v0.3 (Performance Engine):** Register-style or superinstruction bytecode, inline caching, NaN-boxed `Value`, automated benchmark CI.
- [ ] **v0.4 (Pro Layer):** Optional static type hints (`when add(a: int, b: int) -> int:`), `async when` / `await`, package manager.
- [ ] **v1.0 (Self-Hosting):** Rewrite lexer, parser, and bytecode compiler in K-Real itself.

## Documentation
- [`docs/SPEC.md`](docs/SPEC.md) — Complete v0.1 language rules & keywords
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — How every file works & how to extend it
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — Projected speed targets & benchmark plan
- [`AGENTS.md`](AGENTS.md) — Guidelines for AI coding assistants

## Developing Without a Laptop
Open this repo in **GitHub Codespaces** (cloud VS Code in browser), or edit directly on GitHub—**GitHub Actions** automatically runs formatting, Clippy lints, tests, release build, example verification, and the WASM check on every push to `main` and every pull request.

## License
MIT

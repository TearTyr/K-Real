# Benchmarks & Projected Speed Targets

> **Honest Note:** The K-Real numbers below are **projected engineering targets**, *not* measured runs yet. Once K-Real v0.1 is running in GitHub Actions, replace each target row with real measured median times from the same runner hardware.

## Reference Context (Dynamic VM Landscape)
General expectations for dynamic-language runtimes:
- **AOT/Native (Rust, Zig, C):** ~1× baseline (machine code).
- **JIT Dynamic VMs (LuaJIT, V8):** ~2×–10× native on hot numeric loops.
- **Fast Bytecode VMs (Lua 5.4, Luau, Cyber, Wren):** typically significantly faster than CPython on call/dispatch-heavy scripts while keeping tiny startup latency (<5 ms) and small RAM usage.
- **Standard CPython:** higher startup overhead and slower tight bytecode dispatch, offset by C-extension libraries.

## K-Real Speed Targets (By Milestone)

| Milestone | Engine Design | Target Startup | Target Dispatch Tier | `print` vs `show` Overhead |
|---|---|---|---|---|
| **v0.1 (Now)** | Rust stack VM, boxed `Value`, `HashMap` locals | < 5 ms | ~0.5×–1.5× CPython (unoptimized dispatch) | `print`: minimal raw write; `show`: adds timestamp + type formatting |
| **v0.3 (Perf)** | Indexed local slots + NaN-boxed `Value` + inline caches | < 3 ms | Target **Lua 5.4** class (2×–5× faster than v0.1) | Same contract (`print` stays zero-metadata) |
| **v0.4+ (Typed)** | Optional type hints enabling unboxed int/float ops | < 3 ms | Target **Luau / fast VM** class | Same contract |
| **v1.0+ (Self-hosted)** | Self-hosted compiler targeting optimized bytecode / optional native or WASM backend | < 5 ms | Competitive with modern fast scripting runtimes | Same contract |

## Reproducible Micro-Benchmark (`examples/fib_bench.kr` — add when measuring)
```kreal
when fib(n):
    if n < 2:
        return n
    end
    return fib(n - 1) + fib(n - 2)
end

print fib(28)
```

## Planned Benchmark Suite (v0.2+)
1. **Recursive Fibonacci (`fib(28)`):** measures call frame creation & dispatch speed.
2. **Tight Integer Loop (`1,000,000` adds):** measures arithmetic & branch overhead.
3. **`print` vs `show` Cost:** measures exact latency delta of diagnostic output.
4. **Ticket System Throughput (`10,000` tickets):** measures real-world map/list allocation speed.
5. **Cold Start & Peak Memory:** measures viability on older/low-spec hardware and WebAssembly.

## Measurement Rules
- Always compile with `cargo build --release`.
- Run each script 10 times; record **median** execution time + peak RSS.
- Compare against installed `python3`, `lua`, and `node` on the *same* GitHub Actions runner for apples-to-apples fairness.

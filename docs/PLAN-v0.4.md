# v0.4 plan: GEC (Get Compiled), written in K-Real

**Goal:** a compiler written in K-Real (`compiler/*.kr`) that produces the same `.gec`
bytes as the Rust compiler and can compile itself. The VM, verifier and GC stay in Rust.

**Not in 0.4:** JIT, AOT, SSA/GVN, Wasm emitter, type hints, async, HTTP, new syntax.
See [`docs/ARCHITECTURE-v0.5.md`](ARCHITECTURE-v0.5.md) for v0.5+ (shared flat SSA IR, GVN,
direct `.wasm` backend, and profile-guided native JIT).

## Rules for the whole release
1. The Rust compiler is the reference. CI compares both outputs at every phase.
2. Syntax and the `.gec` v3 format are frozen until v0.4.0 ships, so we never chase two targets.
3. A phase starts only when the previous gate is green.

## Checked before planning
| Need | State |
|---|---|
| Read text quickly | OK: constant-time indexing. A small K-Real lexer did 100 KB in about 36 ms |
| Recursive parser | OK: 10,000 calls (callbacks in `map`/`filter`: 40) |
| Write binary | OK: `use bit`, `text.bytes()`, `fs.write_bytes` |
| Models, methods, closures, imports, try/catch | OK in small probes |
| Reproducible `.gec` | OK: identical over 30 rebuilds of 3 programs, and after renaming a file |
| `.gec` with imports | OK: bundled into module table in `.gec` v3 (`src/bundle.rs`) |
| Function size | Limit: 250 registers per function, so keep compiler functions small |
| Smallest int literal | OK: `-9223372036854775808` lexes as `IntMin` and parses in `parse_unary` |
| Errors | No `throw`; return `{..., error}` values instead of `assert` for user errors |

## Status
- 0.4.0: bundling, the smallest int literal, `kreal dump`, and full `docs/GEC.md` opcode/allocation spec are done.
- 0.4.1: `compiler/lexer.kr` matches the Rust lexer (`tests/selfhost_tests.rs`).
- 0.4.2: `compiler/parser.kr` matches the Rust parser (`tests/selfhost_tests.rs`).
- 0.4.3: `compiler/gec.kr`, `compiler/codegen.kr` (Slices 1-4), `compiler/bundler.kr`, and `compiler/build.kr` complete and byte-tested against Rust (`tests/selfhost_tests.rs`).
- 0.4.4: 3-stage bootstrap (`A == B == C`) and `tickets.gec` parity gated in `.github/workflows/ci.yml`.
- Found on the way and fixed: imported files could not call built-ins such as `len`.

## Phases and gates
**0.4.0 Ground work (Rust)**
- Bundle static imports into the `.gec`. Gate: delete the sources and it still runs.
- Lex the smallest int literal.
- Add stable `kreal dump --tokens` and `--ast` output to compare against.
- Write `docs/GEC.md`: every byte, opcode, operand, register order, and ordering rule.

**0.4.1 Lexer** (`compiler/lexer.kr`)
- Gate: token dumps match Rust on every `.kr` file in the repo, including error cases.

**0.4.2 Parser** (`compiler/parser.kr`)
- Return errors as values with line and column; do not use `assert` for user errors.
- Keep the same nesting limits as Rust. Gate: AST dumps and error positions match.

**0.4.3 Code generation and writer** (`compiler/gec.kr`, `compiler/codegen.kr`, `compiler/build.kr`)
- Step 1: `compiler/gec.kr` — `.gec` v3 binary encoder, `abc`/`abx`, and table-driven IEEE CRC32.
  Gate: byte-identical to `src/gec.rs` on edge cases (`i64::MIN`, `-0.0`, UTF-8, models, modules, upvalues).
- Step 2: `compiler/codegen.kr` — port `src/kir.rs` in slices:
  expressions -> control flow -> functions & closures -> models -> imports & tests.
  Gate after each slice: `.gec` is byte-identical to Rust for a test file of that feature.
- Step 3: `compiler/build.kr` — CLI bundler matching `src/bundle.rs` (cycle detection + `"bundle:N"` rewrite).

**0.4.4 Bootstrap**
- A = Rust compiles the K-Real compiler. B = A compiles it again. C = B compiles it again.
- Gate: A, B and C are identical, and B passes the whole test corpus.
- Run a mutation fuzzer: both compilers must accept and reject the same programs.

**0.4.5 Release**
- Measure compile time on desktop and on an ARM64 phone (Termux). Target (not yet measured):
  the compiler compiles itself in under 1 s on desktop.
- Tag `v0.4.0`. The Rust compiler stays as the reference and fallback.

## Main risks
- **Ordering differences** between the two compilers. Follow `docs/GEC.md` strictly; never
  depend on hash map iteration.
- **Porting `src/kir.rs` (~1,610 lines)** cleanly without exceeding 250 regs per function.
  Keep helpers small and test each slice against Rust `.gec` output.
- **Speed on phones (Termux/ARM64)** is unmeasured. Measure early once `codegen.kr` runs.
- **A broken bootstrap.** Never require a K-Real-built compiler to build the Rust project.

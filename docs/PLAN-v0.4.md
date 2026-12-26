# v0.4 plan: the compiler front end, written in K-Real

**Goal:** a compiler written in K-Real (`compiler/*.kr`) that produces the same `.krc`
bytes as the Rust compiler and can compile itself. The VM, verifier and GC stay in Rust.

**Not in 0.4:** JIT, AOT, type hints, async, HTTP, new syntax.
The native back end that removes Rust from the build is 0.5 or later.

## Rules for the whole release
1. The Rust compiler is the reference. CI compares both outputs at every phase.
2. Syntax and the `.krc` format are frozen after 0.4.0, so we never chase two targets.
3. A phase starts only when the previous gate is green.

## Checked before planning
| Need | State |
|---|---|
| Read text quickly | OK: constant-time indexing. A small K-Real lexer did 100 KB in about 36 ms |
| Recursive parser | OK: 10,000 calls (callbacks in `map`/`filter`: 40) |
| Write binary | OK: `use bit`, `text.bytes()`, `fs.write_bytes` |
| Models, methods, closures, imports, try/catch | OK in small probes |
| Reproducible `.krc` | OK: identical over 30 rebuilds of 3 programs, and after renaming a file |
| `.krc` with imports | **Missing:** running it still needs the imported source files |
| Function size | Limit: 250 registers per function, so keep compiler functions small |
| Smallest int literal | **Bug:** `-9223372036854775808` does not lex |
| Errors | No `throw`; `assert` messages gain a `[line:N]` prefix from the compiler's own file |

## Status
- 0.4.0: bundling, the smallest int literal and `kreal dump` are done. `docs/KRC.md` covers
  layout and ordering; per-opcode operands are still to be written.
- 0.4.1: `compiler/lexer.kr` matches the Rust lexer (`tests/selfhost_tests.rs`).
- Found on the way and fixed: imported files could not call built-ins such as `len`.

## Phases and gates
**0.4.0 Ground work (Rust)**
- Bundle static imports into the `.krc`. Gate: delete the sources and it still runs.
- Lex the smallest int literal.
- Add stable `kreal dump --tokens` and `--ast` output to compare against.
- Write `docs/KRC.md`: every byte, opcode and ordering rule (constants, globals, functions).

**0.4.1 Lexer** (`compiler/lexer.kr`)
- Gate: token dumps match Rust on every `.kr` file in the repo, including error cases.

**0.4.2 Parser** (`compiler/parser.kr`)
- Return errors as values with line and column; do not use `assert` for user errors.
- Keep the same nesting limits as Rust. Gate: AST dumps and error positions match.

**0.4.3 Code generation and writer** (`compiler/codegen.kr`, `compiler/krc.kr`)
- This is the largest part (`kir.rs` is about 1,600 lines).
- Order: expressions, control flow, functions and closures, models, imports, tests.
- Gate after each step: `.krc` is byte-identical to Rust for a test file of that feature.

**0.4.4 Bootstrap**
- A = Rust compiles the K-Real compiler. B = A compiles it again. C = B compiles it again.
- Gate: A, B and C are identical, and B passes the whole test corpus.
- Run a mutation fuzzer: both compilers must accept and reject the same programs.

**0.4.5 Release**
- Measure compile time on desktop and on an ARM64 phone. Target (not yet measured):
  the compiler compiles itself in under 1 s on desktop.
- Tag `v0.4.0`. The Rust compiler stays as the reference and fallback.

## Main risks
- **Ordering differences** between the two compilers. Specify the order in `KRC.md`; never
  depend on hash map iteration.
- **Porting about 3,700 lines** of lexer, parser, code generator and writer. Small gates keep
  mistakes local.
- **Speed on phones** is unmeasured. Measure at 0.4.1, not at the end.
- **A broken bootstrap.** Never require a K-Real-built compiler to build the Rust project.

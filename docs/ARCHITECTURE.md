# Architecture & Developer Guide

Every `.kr` script passes through a clean 4-stage pipeline:

```text
Source (.kr) ──► Lexer ──► Parser (AST) ──► Bytecode Compiler ──► Stack VM ──► Host (Native / Test / WASM)
```

## File-by-File Guide (Where to Develop)

| File | Responsibility | How to Extend It |
|---|---|---|
| `src/error.rs` | `KError` with `ErrorKind`, `message`, `line`, `col`. | Add new error kinds or richer diagnostic formatting (e.g., source snippets). |
| `src/token.rs` | `TokenKind`, `TemplatePart`, keyword lookup. | Add new keywords or operators here first. |
| `src/lexer.rs` | Converts raw UTF-8 text into `Token`s with `line:col`. Tracks `#` comments and `{expr}` interpolation. | Add hex/binary numbers, multiline strings, or raw strings here. |
| `src/ast.rs` | Tree types (`Stmt`, `Expr`, `BinOp`, `UnaryOp`, `MatchArm`, etc.). | Add AST nodes for new language syntax (e.g., optional type hints, `async`). |
| `src/parser.rs` | Recursive-descent parser matching precedence table in `SPEC.md`, with nesting and operator limits. | Add parsing rules in `parse_stmt` / precedence functions. Never skip newlines before postfix `(`, `[`, `.`. |
| `src/value.rs` | Runtime `Value`, insertion-ordered `OrderedMap`, `ModelDef`, `Instance`, equality & formatting. | Later upgrade `Value` to NaN-boxing or GC handles for higher throughput. |
| `src/bytecode.rs` | `OpCode` enum, `Chunk` disassembler, `Compiler` translating AST to bytecode. | Add peephole optimizations, constant folding, or new opcodes. Keep stack balanced on every branch. |
| `src/vm.rs` | Stack VM with call-depth/stack limits, `try/catch` unwinding, `print`/`show`, methods & `math`. | Add opcodes, inline caches, stdlib methods, and runtime profiling hooks. |
| `src/lib.rs` | Public `Host` trait (`write_out`, `elapsed_ms`), `NativeHost`, `BufferHost`, `run_source`, `check_source`, `disassemble_source`. | Wire JS/WASM `Host` here when targeting browsers. |
| `src/main.rs` | CLI wrapper (`run`, `check`, `dis`, `version`, `help`). | Add REPL mode, `--profile`, or file-watcher flags later. |
| `tests/integration_tests.rs` | End-to-end test suite using `BufferHost`. | Add a test for every feature and every crash/edge case you fix. |

## Compatibility Across Modern & Legacy Systems
- Zero external crates means building needs only `rustc` + `cargo` (1.88 or newer).
- No OS-specific syscalls inside lexer, parser, compiler, or VM—platform differences live solely behind the `Host` trait in `src/lib.rs`.
- `src/lib.rs` is written to compile to `wasm32-unknown-unknown` (checked in CI) so the same VM can power native software and web apps.

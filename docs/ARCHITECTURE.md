# Architecture & Developer Guide

Every `.kr` script passes through a clean 4-stage pipeline:

```text
Source (.kr) -> Lexer -> Parser (AST) -> Register Compiler (kir.rs) -> .gec v3 Verifier
                                                                              |
Host (Native / Test / WASM) <- Register VM (vm.rs + fuse.rs + GC) <-----------+
```

The self-hosted front end (`compiler/*.kr`) produces byte-identical `.gec` v3 bundles,
verified by a 3-stage bootstrap (`A == B == C`) in CI.

## Logical Layers & Module Dependency Map

Phase 2 removed the four unnecessary cross-layer couplings (`stdlib <-> vm`, `json -> vm`,
`cache -> gec`, and `emit_arm64`/`emit_x64 -> wasm_emit`). All 39 modules in `src/` now
follow a strict DAG:

```text
Leaves:     ast, error, fasthash (incl. crc32), token, provide, testkit, emit_elf64,
            sorting, pybridge (native hosts only)
Front-end:  lexer -> error, token
            parser -> ast, error, lexer, token
            dump -> ast, token
Bytecode:   regcode -> error, fasthash, intern, value
            kir -> ast, error, provide, regcode, value
            verify -> error, regcode
            gec -> error, fasthash, regcode, verify   (re-exports gec::crc32)
            bundle -> error, kir, lexer, regcode, verify
            fuse -> regcode
Runtime:    intern -> error, fasthash
            shape -> fasthash, intern
            value (incl. itoa) -> fasthash, intern, shape
            arena -> error, fasthash, intern, shape, value
            json -> arena, error, intern, shape, value
            stdlib -> arena, error, intern, json, shape, value
            vm -> arena, error, fasthash, fuse, intern, kir, lexer,
                  parser, provide, regcode, shape, stdlib, value, verify
Analysis:   store -> ast, dump, error, json, lexer, parser
            cache -> error, fasthash
            needs -> ast, error, store
            lint -> ast, error, json, value
            ownership -> ast, error, json
            mutate -> ast, error, json, kir, verify, vm
            project -> ast, dump, error
Backends:   ssa (incl. i64 eligibility + CFG) -> error, fasthash, regcode, value
            lir -> ssa
            wasm_emit -> error, regcode, ssa   (re-exports i64 eligibility predicates)
            emit_arm64 -> error, lir, ssa
            emit_x64 -> error, lir, ssa
Top-level:  lib -> arena, error, lexer, regcode, value, verify, vm
            main -> CLI dispatcher across all public subsystems
```

Remaining intentional cross-layer edges:
- `kir -> provide`: avoids duplicating `provide::mask` bit flags (`FS`, `CLOCK`).
- `vm -> kir, lexer, parser, verify`: supports dynamic file `use "./x.kr"` at runtime when
  running from source (bundled `.gec` files bypass these).
- `mutate -> kir, verify, vm`: executes fuel-capped AST mutants against an isolated
  `BufferHost`.

## File-by-File Guide

| File | Responsibility | Notes / How to Extend |
|---|---|---|
| `src/error.rs` | `KError` (`Lex`, `Parse`, `Compile`, `Runtime`, `Io`), `line:col`. | Return `KError`; never panic on untrusted input. |
| `src/sorting.rs` | The one stable sort. | Use it instead of `slice::sort*`, which adds 5-20 KB per type. |
| `src/pybridge.rs`, `src/pybridge.py` | Child process and protocol behind `use py`. | Add operations in `pybridge.py`; see [PYTHON.md](PYTHON.md). |
| `src/token.rs` | `TokenKind`, `TemplatePart`, keyword lookup. | Add new keywords/operators here first. |
| `src/lexer.rs` | UTF-8 text -> `Token`s with `line:col`, `#` comments, `{expr}`. | Mirror changes in `compiler/lexer.kr`. |
| `src/ast.rs` | AST nodes (`Stmt`, `Expr`, `BinOp`, `UnaryOp`, `MatchArm`). | Mirror changes in `compiler/parser.kr`. |
| `src/parser.rs` | Recursive-descent parser (nesting cap `64`, op cap `500`). | Count every recursive path against `MAX_NESTING`. |
| `src/dump.rs` | Deterministic token/AST dumps for parity checks. | Update alongside `compiler/lexer.kr` & `parser.kr`. |
| `src/fasthash.rs` | Fast VM map hasher (`FastMap`) and IEEE `crc32`. | Shared leaf used by `gec`, `cache`, and VM tables. |
| `src/regcode.rs` | 32-bit register opcodes (`0..=49` single, `50..=65` + AUX). | Sync `verify.rs`, `gec.rs`, `docs/GEC.md`, `compiler/*.kr`. |
| `src/kir.rs` | AST -> register bytecode (`Program`, `FuncCode`, locals, upvalues). | Mirror changes in `compiler/codegen.kr`. |
| `src/gec.rs` | `.gec` v2/v3 binary codec (14-byte header + 16 MiB payload cap). | Re-exports `crc32` from `fasthash`. |
| `src/verify.rs` | Bounds, jump-boundary, text-const, and arity verifier. | Rejects malformed bytecode before execution. |
| `src/bundle.rs` | Multi-file import linker (`bundle:N`). | Mirrors `compiler/bundler.kr` byte-for-byte. |
| `src/fuse.rs` | Load-time VM-private superinstructions (`200..`). | Every fusion falls back to original code on slow paths. |
| `src/intern.rs` | Global string interner with memoized hashes, and `IdTable`, the hash table that symbols, shapes and ordered maps share. | Symbols are never freed; they count toward the memory limit. |
| `src/shape.rs` | Hidden-class transition tree (up to 16 shaped keys). | Promotes to `OrderedMap` beyond 16 keys or on delete. |
| `src/value.rs` | 16-byte `Value`, `InlineText` (31 B), `MapRepr`, `itoa`. | Shared leaf used by `json`, `stdlib`, and `vm`. |
| `src/arena.rs` | Iterative mark-sweep GC with cycle collection; buffers of freed lists and maps are used again. | Run `--features gc-stress` on root/layout changes. |
| `src/json.rs` | Zero-copy JSON parser and escaped serializer (16 MiB, depth 64). | Uses `value::itoa`; cycle-safe. |
| `src/stdlib.rs` | Built-ins plus `math`, `bit`, `json`, `sys`, `fs`, `random`, `dom`. | No implicit coercion; `checked_*` integer math. |
| `src/vm.rs` | Register VM, shape/field/method/map ICs, pure kernels, fuel. | Hot dispatch stays isolated from cold ops. |
| `src/vm/fast.rs` | The fast loop: plain cases of common instructions. | Leaves no trace when it cannot finish; `Vm::step` then runs the same instruction. Never allocates or raises errors. |
| `src/store.rs` | FIPS 180-4 SHA-256 hashing, iface/body hashes, capability inference. | Deterministic sorted-key JSON output. |
| `src/cache.rs` | `.krs` content-addressed cache codec (12-byte header + 16 MiB cap). | CLI always re-verifies cached `.gec` bytes. |
| `src/needs.rs` | `needs`/`fails` static checker, `map --caps`, and `map --diff`. | Enforces visible-call rules when clauses are present. |
| `src/provide.rs` | In-memory `fs` and stopped `clock` stand-in host for tests. | Source runs only (`.gec` v3 does not carry `provide`). |
| `src/lint.rs` | Provable checks (`use-before-set`, `dead-code`, etc.). | Must stay quiet unless provable; zero autofix. |
| `src/ownership.rs` | Escape/ownership inference (`stack`, `borrow`, `escape`). | Analysis only; includes `summarize_ownership`. |
| `src/mutate.rs` | Fuel-capped AST mutation testing (`kreal test --mutate`). | Runs mutants on isolated `BufferHost`. |
| `src/testkit.rs` | `OverlayHost`, `TapeRng`, bound replay tokens, `ddmin` shrinker. | Ready for property-based test expansion. |
| `src/ssa.rs` | Flat SSA IR, fold/GVN/DCE, `verify_ssa`, CFG & i64 eligibility. | Pure `ConstInt`/`ConstBool`/`ConstFloat` folding. |
| `src/lir.rs` | Linear-scan register allocator (10 callee-saved regs) & deopt snapshots. | Maps to AArch64 `X19..X28` and x86-64 frame slots. |
| `src/wasm_emit.rs` | Zero-import WebAssembly emitter (pure `i64` functions). | Re-exports `ssa::is_*_i64_eligible`. |
| `src/emit_arm64.rs` | AArch64 machine code emitter (incl. `CallSelf1`). | Hardware overflow checks + `BRK #1` traps. |
| `src/emit_x64.rs` | SysV AMD64 machine code emitter (incl. `CallSelf1`). | Hardware overflow checks + `ud2` traps. |
| `src/emit_elf64.rs` | Standalone W^X ELF64 wrapper (zero libc/clang). | Direct exit syscall stub for pure `i64` `main`. |
| `src/project.rs` | `kreal.toml` reader and `kreal doc` writer. | No disk access; `main.rs` does that. |
| `src/lib.rs` | `Host` trait, `NativeHost`, `BufferHost`, `Session`. | Compiles cleanly on `wasm32-unknown-unknown`. |
| `src/main.rs` | CLI: every `kreal` command. Share helpers (`text`, `parse_file`, `load_program`); repeated error code is what fills the size budget. | Sandboxed by default (`--allow-fs`, `--allow-env`, `--allow-py`). |
| `compiler/*.kr` | Self-hosted lexer, parser, codegen, `.gec` writer, bundler. | Must match Rust byte-for-byte (`A == B == C`). |
| `crates/kreal-wasm/` | Isolated `cdylib` FFI shim for browser playground. | Enforces 1 MiB source/output and 4,096 DOM op caps. |
| `crates/kreal-jit/` | Isolated W^X `mmap`/`mprotect` JIT shim (`unsafe` lives here). | Standalone; not yet wired into `kreal` CLI. |

## Diagnostics Pipeline

1. **Front end (`lexer.rs`, `parser.rs`, `kir.rs`)** returns `KError` with `line:col`.
2. **Verifier (`verify.rs`)** rejects malformed opcodes, jump targets, register windows,
   non-text metadata constants, and invalid `EnterRange` arity before VM execution.
3. **Static checks (`needs.rs`, `lint.rs`)** run in `kreal check`; errors exit 1, warnings
   print to stderr or structured JSON under `--json`.
4. **Runtime (`vm.rs`)** attaches source snippets, carets, typo hints, and truncated call
   traces (up to `MAX_TRACE_LINES = 20`, split across both ends).
5. **Explanations (`kreal explain [code]`)** document lint codes and language features.

## Analysis Boundaries & Known Limitations

- **Ownership (`src/ownership.rs`):** escape analysis over top-level functions and model
  methods (including nested `when`/lambda defaults and model field defaults), with
  parameter summaries across top-level calls. It does not track top-level globals passed
  in from outside.
- **Capabilities (`src/needs.rs`):** rejects hidden calls, file imports, and method values
  in files using `needs`/`fails`. Model method calls inside checked functions remain
  rejected until method clauses are specified.
- **SSA & Native Backends (`src/ssa.rs`, `src/lir.rs`, `src/emit_*.rs`):**
  - `optimize` runs constant folding (`ConstInt`, `ConstBool`, `ConstFloat`, `Not`, `IsNone`,
    `IsNotNone`, constant branches), per-block GVN/CSE, and reachability-aware DCE.
  - `verify_ssa` checks block ID ordering, single definitions, self-references, `Param`,
    `LoadLocal`/`StoreLocal` bounds, and `CallSelf1` arity.
  - Native/WASM emitters still target pure `i64` code only; loops over ranges, globals,
    heap values, and VM deoptimization are Phase 3 work.
- **Bytecode format evolution:** see `docs/GEC.md` (*Evaluation: `.gec` v3 vs. potential v4*).
- **Two loops, one meaning:** `src/vm/fast.rs` runs plain cases and `Vm::step` in `src/vm.rs`
  runs everything. A change to an instruction must keep both the same; check it with
  `benchmarks/difftest.py` against an older build.

## Portability & Safety

- Core `Cargo.toml` stays zero-dependency with `#![forbid(unsafe_code)]`.
- All `unsafe` code is isolated in `crates/kreal-wasm/` and `crates/kreal-jit/`.
- Platform differences live strictly behind `Host` in `src/lib.rs` (Linux, macOS, Windows,
  Android/Termux ARM64, iOS, and `wasm32-unknown-unknown`).

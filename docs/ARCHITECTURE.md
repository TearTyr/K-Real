# Which file does what

There are two implementations of Kravo in this repository:

| | Where | State |
|---|---|---|
| The new one, written in Kravo | `cli/`, `compiler/`, `native/` | All new work goes here |
| The old one, written in Rust | `src/`, `crates/` | Frozen: only fixes for wrong results. It goes away step by step ([PLAN.md](PLAN.md#steps)) |

Until the Rust code is gone it is the reference. Both compilers must give the same bytes
for every program that both can read, and a native program must print what the old command
prints. CI checks both.

## The Kravo code

```text
app.kv ─► compiler/ (lexer ─► parser ─► codegen) ─► bytecode ─► native/ (hir ─► infer ─► lower ─► opt ─► regalloc ─► x64 or arm64 ─► elf) ─► executable
                                                                native/rt/ (the runtime) ─► rawlower ─────┘
```

`cli/`, the `kravo` command:

| File | Does |
|---|---|
| `cli/kravo.kv` | Chooses the command. Holds the texts of `help`, `guide` and `explain` |
| `cli/build.kv` | `kravo build`, with its cache |
| `cli/project.kv` | `kravo.toml`, and `new`, `init`, `clean` and `doctor` |
| `cli/fmt.kv` | `kravo fmt`. `tools/fmt.kv` holds the same rules for `kreal`; change both |
| `cli/doc.kv` | `kravo doc` |
| `cli/errors.kv` | How a command fails: one line for people, or JSON with `--json` |

`compiler/`, from text to bytecode:

| File | Does |
|---|---|
| `compiler/lexer.kv` | Text to words and signs |
| `compiler/parser.kv` | Words and signs to a syntax tree. The [spoken forms](SPEC.md#spoken-forms) are here and nowhere else |
| `compiler/codegen.kv` | Syntax tree to register bytecode |
| `compiler/gec.kv` | Bytecode to a `.gec` file ([GEC.md](GEC.md)) |
| `compiler/bundler.kv` | Finds the files that a program uses and joins them |
| `compiler/build.kv`, `dump_ast.kv`, `dump_tokens.kv` | Small commands of their own, for the bootstrap and for tests |

`native/`, from bytecode to an executable. [NATIVE.md](NATIVE.md) explains the design:

| File | Does |
|---|---|
| `native/compile.kv` | Runs all the stages. `kravo build` and `native/build.kv` share it |
| `native/build.kv` | The compiler as a command for tests, with `--emit ir`, `--stress` and `--check` |
| `native/hir.kv`, `infer.kv`, `lower.kv` | Bytecode to SSA; types for the whole program; SSA to the IR |
| `native/ir.kv` | The IR: data structures, text form and checker |
| `native/opt.kv` | The optimizer |
| `native/regalloc.kv`, `x64.kv`, `arm64.kv` | Registers, and the machine code of the two processors |
| `native/elf.kv` | Writes the executable |
| `native/rtsig.kv` | The list of runtime functions that programs may call |
| `native/rawlower.kv` | Compiles the runtime |
| `native/interp.kv` | Runs the IR with simulated memory, for tests |
| `native/ssabuild.kv`, `word.kv`, `sha256.kv`, `rtfiles.kv`, `unicode.kv`, `rttest.kv` | Helpers, and the tests of the runtime |

`native/rt/`, the runtime that goes into every program: only what the program needs.

| File | Has |
|---|---|
| `core.kv`, `err.kv` | Start, exit, output and system calls; errors and call traces |
| `mem.kv` | Memory and the garbage collector |
| `any.kv`, `item.kv` | Values whose type is not known when compiling |
| `text.kv`, `unicode.kv`, `num.kv` | Text, letters, numbers to text and back |
| `list.kv`, `map.kv`, `json.kv` | Lists, maps, JSON |
| `math.kv`, `mathtab.kv` | Powers, logarithms, sine and the like |
| `path.kv`, `sys.kv` | `use path`; random numbers, clocks, input, files and other programs |

The rest:

| Folder | Has |
|---|---|
| `bootstrap/seed.txt` | Which released compiler builds this source, with its hashes |
| `scripts/` | `build.sh` makes `./kravo`; `get-seed.sh` gets the released compiler; `prepush-check.sh` and `ci-watch.sh` go with a push |
| `tests/cli.kv` | Tests of the command, the library, the spoken forms and the examples in the documentation |
| `native/tests/` | Programs with what they must print, random programs, and tests of the compiler's speed |
| `examples/`, `apps/` | Small programs; real programs and their shared library ([APPS.md](APPS.md)) |
| `benchmarks/` | Speed ([BENCHMARKS.md](BENCHMARKS.md)), and fuzzers for the old code |
| `tools/` | `speak.kv` rewrites a program into the spoken forms; `fmt.kv`; `ndjson.kv` works with lines of JSON |
| `web/` | The page of the browser playground |

### How Kravo builds itself

`bash scripts/build.sh` starts from the compiler of the last release, the seed:

1. `kn` is the seed. It is downloaded once and checked against `bootstrap/seed.txt`.
2. `kn` compiles this source to `k1`. That is this compiler, but still with the machine code and the runtime of the release.
3. `k1` compiles the same source to `k2`, which is this compiler through and through.
4. `k2` compiles `cli/kravo.kv` to `kravo`, the command with the whole compiler inside.

`k2` compiling itself gives the same file again. CI checks that.

## The old command, `kreal`

`kreal` is the command of release 0.5.0. It runs programs in a virtual machine, without
building them first. Get it from [Releases](https://github.com/TearTyr/K-Real/releases)
(`kreal-linux-x86_64`, `kreal-windows-x86_64.exe`, `kreal-macos-arm64`, and
`kreal_wasm.wasm` for the browser), or build it from this source with Rust 1.88 or newer:

```bash
cargo build --locked --release      # makes target/release/kreal
```

The released one reads only files called `.kr`; the one from this source reads `.kv` too.
Neither knows the spoken forms.

| Command | Does |
|---|---|
| `kreal new [--template app\|cli\|lib] dir`, `kreal init` | Start a project, with a `kreal.toml` |
| `kreal run app.kv` | Run, without access to files or environment variables |
| `kreal run --allow-fs --allow-env --fuel 100000 app.kv -- a b` | Run with permissions, a limit on the work, and arguments |
| `kreal run --max-memory 200 app.kv` | Run with a limit of 200 MB |
| `kreal run --allow-py app.kv` | Let the program call Python ([PYTHON.md](PYTHON.md)) |
| `kreal run app.gec` | Run bytecode (`.krc` is an older kind of it) |
| `kreal repl [--allow-fs] [--allow-env]` | Try things out, line by line |
| `kreal test [--json] [--mutate] app.kv` | Run `test` blocks and `example` lines. `--mutate` changes the program a little and looks whether a test notices |
| `kreal check [--json] app.kv` | Compile, check `needs` and `fails`, and warn about what is surely wrong |
| `kreal build [--cache dir] [--changed] app.kv -o app.gec` | Put a program and its files into one `.gec` |
| `kreal build --target wasm\|elf-arm64\|elf-x64 app.kv` | WebAssembly or an executable, for code with whole numbers only. For real programs use `kravo build` |
| `kreal map --sig\|--own\|--caps app.kv`, `kreal map --diff old.kv new.kv` | List signatures, ownership or clauses, or what changed in them |
| `kreal dump --tokens\|--ast\|--ir\|--lir\|--asm\|--x64 app.kv` | Print a stage of the compiler |
| `kreal dis app.kv\|app.gec` | Print the bytecode |
| `kreal fmt [--write \| --check] app.kv` | Set the indentation |
| `kreal doc [app.kv] [-o api.md]` | Markdown from signatures and the comments above them |
| `kreal clean [--dry-run]`, `kreal doctor [--json]` | Delete what was built; check the project and the tools around it |
| `kreal explain [code]`, `kreal guide`, `kreal help`, `kreal version` | Explanations |

Three more things belong to it:

- **The bootstrap in bytecode.** The Kravo front end compiles itself three times, and all
  three results are the same bytes as what Rust gives. With a `kreal` built from this source:

  ```bash
  kreal build compiler/build.kv -o gec_a.gec
  kreal run --allow-fs gec_a.gec -- compiler/build.kv -o gec_b.gec
  kreal run --allow-fs gec_b.gec -- compiler/build.kv -o gec_c.gec
  cmp gec_a.gec gec_b.gec && cmp gec_b.gec gec_c.gec
  ```

- **The browser playground.** `web/index.html` runs `kreal` as WebAssembly.
  `.github/workflows/pages.yml` publishes it with each push to `main`, once
  **Settings → Pages → Source: GitHub Actions** is set on GitHub.
- **`kreal-jit`** compiles functions with whole numbers and at most one argument to machine
  code while the program runs, on Linux and Android. All other code runs in the VM. It
  takes no flags, and `native/` has replaced it.

  ```bash
  cargo build --release --manifest-path crates/kreal-jit/Cargo.toml
  crates/kreal-jit/target/release/kreal-jit benchmarks/suite/fib.kv
  ```

# The Rust code

It is frozen, so this part is for fixing wrong results and for writing the successor in Kravo.

```text
Source (.kv) -> Lexer -> Parser (AST) -> Register Compiler (kir.rs) -> .gec v3 Verifier
                                                                              |
Host (Native / Test / WASM) <- Register VM (vm.rs + fuse.rs + GC) <-----------+
```

## Logical Layers & Module Dependency Map

The 39 modules in `src/` use each other in one direction only, without circles:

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
- `vm -> kir, lexer, parser, verify`: supports dynamic file `use "./x.kv"` at runtime when
  running from source (bundled `.gec` files bypass these).
- `mutate -> kir, verify, vm`: executes fuel-capped AST mutants against an isolated
  `BufferHost`.

## File-by-File Guide

| File | Responsibility | Notes |
|---|---|---|
| `src/error.rs` | `KError` (`Lex`, `Parse`, `Compile`, `Runtime`, `Io`), `line:col`. | Return `KError`; never panic on untrusted input. |
| `src/sorting.rs` | The one stable sort. | Use it instead of `slice::sort*`, which adds 5-20 KB per type. |
| `src/pybridge.rs`, `src/pybridge.py` | Child process and protocol behind `use py`. | See [PYTHON.md](PYTHON.md). |
| `src/token.rs` | `TokenKind`, `TemplatePart`, keyword lookup. | New words go into `compiler/parser.kv` only. |
| `src/lexer.rs` | UTF-8 text -> `Token`s with `line:col`, `#` comments, `{expr}`. | Mirror fixes in `compiler/lexer.kv`. |
| `src/ast.rs` | AST nodes (`Stmt`, `Expr`, `BinOp`, `UnaryOp`, `MatchArm`). | Mirror fixes in `compiler/parser.kv`. |
| `src/parser.rs` | Recursive-descent parser (nesting cap `64`, op cap `500`). | Count every recursive path against `MAX_NESTING`. |
| `src/dump.rs` | Deterministic token/AST dumps for parity checks. | Update alongside `compiler/lexer.kv` & `parser.kv`. |
| `src/fasthash.rs` | Fast VM map hasher (`FastMap`) and IEEE `crc32`. | Shared leaf used by `gec`, `cache`, and VM tables. |
| `src/regcode.rs` | 32-bit register opcodes (`0..=49` single, `50..=65` + AUX). | Sync `verify.rs`, `gec.rs`, `docs/GEC.md`, `compiler/*.kv`. |
| `src/kir.rs` | AST -> register bytecode (`Program`, `FuncCode`, locals, upvalues). | Mirror fixes in `compiler/codegen.kv`. |
| `src/gec.rs` | `.gec` v2/v3 binary codec (14-byte header + 16 MiB payload cap). | Re-exports `crc32` from `fasthash`. |
| `src/verify.rs` | Bounds, jump-boundary, text-const, and arity verifier. | Rejects malformed bytecode before execution. |
| `src/bundle.rs` | Multi-file import linker (`bundle:N`). | Mirrors `compiler/bundler.kv` byte-for-byte. |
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
| `compiler/*.kv` | Self-hosted lexer, parser, codegen, `.gec` writer, bundler. | Must match Rust byte for byte in what both can read (`A == B == C`). |
| `crates/kreal-wasm/` | Isolated `cdylib` FFI shim for browser playground. | Enforces 1 MiB source/output and 4,096 DOM op caps. |
| `crates/kreal-jit/` | Isolated W^X `mmap`/`mprotect` JIT shim (`unsafe` lives here). | Not part of the `kreal` command; replaced by `native/`. |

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
  - The native and WASM emitters take pure `i64` code only, and stay that way: `native/`
    compiles whole programs instead.
- **The next bytecode format:** see [GEC.md](GEC.md#evaluation-gec-v3-vs-potential-v4).
- **Two loops, one meaning:** `src/vm/fast.rs` runs plain cases and `Vm::step` in `src/vm.rs`
  runs everything. A change to an instruction must keep both the same; check it with
  `benchmarks/difftest.py` against an older build.

## Portability & Safety

- Core `Cargo.toml` stays zero-dependency with `#![forbid(unsafe_code)]`.
- All `unsafe` code is isolated in `crates/kreal-wasm/` and `crates/kreal-jit/`.
- Platform differences live strictly behind `Host` in `src/lib.rs` (Linux, macOS, Windows,
  Android/Termux ARM64, iOS, and `wasm32-unknown-unknown`).

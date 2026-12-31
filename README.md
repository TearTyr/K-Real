<div align="center">

# Kravo

***"How you say it is how you code it."***

A fast, readable, safe dynamic programming language with a register bytecode VM in zero-dependency Rust, its own native compiler written in Kravo, and a WebAssembly browser playground.

[![Kravo CI](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/TearTyr/K-Real)](https://github.com/TearTyr/K-Real/releases)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Quick Example](#quick-example) · [Install](#install--cli-usage) · [Native Compiler](#native-compiler) · [Self-Hosted Compiler](#self-hosted-compiler) · [Benchmarks](#benchmarks) · [Docs](#documentation)

</div>

---

Kravo (`.kv`) blends **Python readability**, **Lua `end` blocks**, and **C#-style `model` clarity** for both software and the web. It is designed to be learnable in a week as a focused, portable alternative—not a replacement for established industry ecosystems.

> **Status:** Kravo is in active development, and the language, its speed and its tools come first. App screens and Android support come later. **Kravo was called K-Real up to release 0.5.0**, so the command of that release is still `kreal`, and its files are called `.kr`, which still work. The new command, `kravo`, is written in Kravo itself.

## Highlights

- **Speaks like you do:** `if score is at least 90:`, `for each n from 1 to 10:`, `last of names`. Words for asking, looping and naming, signs for arithmetic, `end` instead of whitespace rules.
- **Signature `print` vs `show`:** `print` emits raw text with zero diagnostic overhead; `show` prints `[elapsed_ms] [line:N] [depth:D] [type] value` with no debugger setup.
- **Safe & sandboxed by default:** `#![forbid(unsafe_code)]` core crate, checked integer math (including `checked_rem`), strict types (`5 + "hi"` errors cleanly), nesting and call caps, a 1 GB memory limit (`--max-memory MB` changes it), bytecode verification, `--fuel` execution caps, and explicit `--allow-fs` / `--allow-env` gates.
- **Checked clauses:** `needs {fs}` says what a function can reach and `fails {tag}` what it can raise. `kreal check` enforces both.
- **Cleanup and errors:** `defer`, `raise` and `try`/`catch`; `provide {fs, clock}` gives a test an in-memory filesystem and a stopped clock.
- **`otherwise`:** `user.address.city otherwise "unknown"` gives a value to use when there is nothing at any step of the path.
- **Own native compiler:** [`native/`](docs/NATIVE.md) turns programs into small standalone executables for Linux on x86-64 and ARM64 (Android phones in Termux are the main target, not tested yet). It is written in Kravo, compiles itself, and needs no Clang, C, LLVM, assembler or linker.
- **Fast register VM:** Hidden shapes, field/map/method inline caches, load-time superinstructions (`src/fuse.rs`), 31-byte inline strings (`InlineText`), pure `map`/`filter` kernels, `.gec` v3 bundles (with IEEE CRC32), and an iterative cycle-collecting mark-sweep GC.
- **Zero-dependency & portable:** No external crates in core `Cargo.toml`. Built around a swappable `Host` trait targeting Linux, macOS, Windows, Android/Termux, iOS, and WebAssembly (`wasm32-unknown-unknown`).
- **Self-hosted front end:** Lexer, parser, bytecode compiler, `.gec` writer, and bundler written in Kravo (`compiler/*.kv`), verified byte-identical to Rust via a 3-stage bootstrap (`A == B == C`) in CI.

> **Honest tradeoffs:** Kravo has a small ecosystem (no package registry or C-extension stack). The native compiler is new: it does not support `use py` and `use web.dom`, and its garbage collector stops the program while it works. The WebAssembly back end covers pure integer code only.

---

## Quick Example

[`examples/spoken/scores.kv`](examples/spoken/scores.kv):

```ruby
to greet(name):
    if name is empty:
        return "Hello, stranger!"
    end
    return "Hello, {name}!"
end

print greet("")
print greet("Ada")

scores = [72, 88, 95]
total = 0
for each score in scores:
    total += score
    if score is at least 90:
        print "Top score!"
    else if score is less than 75:
        print "Keep going"
    end
end
print total

for each n from 1 to 3:
    print n
end
print "Last: {last of scores}"
```

**Output:**

```text
Hello, stranger!
Hello, Ada!
Keep going
Top score!
255
1
2
3
Last: 95
```

These *spoken forms* (`to`, `is at least`, `else if`, `from 1 to 3`, `last of`, ...) are new and need [`kravo`](#native-compiler). Each has an older spelling with the same meaning, which release 0.5.0 reads too: `when greet(name):`, `score >= 90`, `elseif`, `range(1, 4)`, `scores[-1]` ([list](docs/SPEC.md#spoken-forms)).

## Clauses, cleanup and `comptime`

```ruby
const DAY = comptime 60 * 60 * 24

when parse_age(n) needs {} fails {bad_age}:
    if n < 0:
        raise "bad_age: {n} is negative"
    end
    return n
end
```

`needs` and `fails` are checked by `kreal check`; `run` and `build` do not enforce them. See [`examples/`](examples) and the [spec](docs/SPEC.md) for the limits.

---

## Install & CLI Usage

This section is about `kreal`, the command of release 0.5.0. For the new `kravo`, see [Native Compiler](#native-compiler).

Start a project (`run` and `test` use `main.kv` when no file is given):

```sh
kreal new hello
cd hello
kreal run
kreal test
```

Download pre-built binaries (`linux-x86_64`, `windows-x86_64.exe`, `macos-arm64`, `kreal_wasm.wasm`, `SHA256SUMS.txt`) from [Releases](https://github.com/TearTyr/K-Real/releases), or build from source (Rust 1.88+, edition 2024):

```bash
cargo build --locked --release
```

| Command | Description |
|---|---|
| `kreal repl [--allow-fs] [--allow-env]` | Start an interactive session |
| `kreal run app.kv` | Run sandboxed (no filesystem or env access) |
| `kreal run --allow-fs --allow-env --fuel 100000 app.kv -- a b` | Run with permissions, a fuel cap and arguments |
| `kreal run --allow-py app.kv` | Let the program call Python with `use py` ([guide](docs/PYTHON.md)) |
| `kreal fmt [--write \| --check] app.kv` | Format source files |
| `kreal run app.gec` | Run a compiled `.gec` (or legacy `.krc`) bundle |
| `kreal test [--json] [--mutate] app.kv` | Run `test` blocks and `example` assertions (with optional mutation testing) |
| `kreal new [--template app\|cli\|lib] dir` / `kreal init` | Start a project, with a `kreal.toml` |
| `kreal check [--json] app.kv` | Compile, verify, check clauses, and run provable lints |
| `kreal build [--cache dir] [--changed] app.kv -o app.gec` | Bundle imports and compile to `.gec` v3 (`--changed` caches in `.kreal/` and keeps an identical output) |
| `kreal build --target wasm\|elf-arm64\|elf-x64 app.kv` | Emit WebAssembly or ELF64 (pure integer code; for whole programs use the [native compiler](#native-compiler)) |
| `kreal map --sig\|--own\|--caps app.kv \| --diff old.kv new.kv` | List signatures, ownership, clauses, or capability diffs |
| `kreal dump --tokens\|--ast\|--ir\|--lir\|--asm\|--x64 app.kv` | Print compiler stages |
| `kreal doc [app.kv] [-o api.md]` | Markdown from signatures and the comments above them |
| `kreal clean [--dry-run]` | Delete the project's build output and cache |
| `kreal doctor [--json]` | Check the project and the tools around it |
| `kreal explain [code]` | Explain lint codes and language features |
| `kreal dis app.kv\|app.gec` | Disassemble bytecode |
| `kreal guide` / `help` / `version` | Quick reference, usage, version |

Inside a project, leave the file out: `run`, `test`, `check`, `build` and `doc` use
`entry` from `kreal.toml`, or `main.kv`.

```toml
name = "my-app"
version = "0.1.0"
entry = "src/app.kv"
```

---

### Formatting

The formatter is written in Kravo. It changes only indentation, trailing
spaces and the final newline, and leaves a file alone if its blocks or
brackets do not balance:

```sh
kreal fmt --write main.kv   # or --check
```

### Optional native integers (`kreal-jit`)

On Linux and Android (x86-64 and ARM64), `kreal-jit` runs a `.kv` file with
integer-only functions of at most one argument (including `range` loops)
compiled to native code:

```sh
cargo build --release --manifest-path crates/kreal-jit/Cargo.toml
crates/kreal-jit/target/release/kreal-jit benchmarks/suite/fib.kv
```

Other code runs in the VM, as do calls that overflow, divide by zero, divide
inexactly or recurse too deeply. It takes no `kreal run` flags.

## Native Compiler

The compiler in `native/` turns whole programs (text, lists, maps, models, closures, errors, files, JSON) straight into machine code. The `kravo` command has it inside, as one 2.6 MB file that needs nothing else. Until release 0.6.0 you build it from a copy of this repository. That takes about 20 seconds on a PC and needs neither Rust nor a C compiler:

```sh
bash scripts/build.sh      # gets the released compiler and makes ./kravo
```

```sh
kravo new hello && cd hello
kravo build                # main.kv becomes ./main; --target arm64 for phones
./main
```

A program may only do what its build permits: `--allow-fs` for files, `--allow-env` for environment variables, `--allow-run` for starting other programs. `kravo help` lists the other commands. `run`, `test`, `check` and `repl` are not in `kravo` yet; `kreal` has them.

A native program prints what `kreal run` prints, with the same errors and line numbers. Only the last digit of functions such as `math.sin` can differ. What the compiler does not support yet it refuses with a reason. Mean speed on 12 programs, measured on x86-64 on 31 December 2026 ([full table](docs/NATIVE.md#speed)):

| | Speed against the VM | "Hello" program |
|---|---:|---:|
| **Kravo native** | **17x** | **6.3 KB** |
| Blood 0.0.28 | 14x | 82.6 KB |
| C (Clang -O3) | 13x | 14.5 KB |

Blood is still faster on `quicksort`, `map_ops`, `sieve` and `fib`.

## Self-Hosted Compiler

`compiler/*.kv` (`lexer.kv`, `parser.kv`, `codegen.kv`, `gec.kv`, `bundler.kv`, `build.kv`) implements the entire front end in Kravo and emits `.gec` v3 bundles byte-identical to Rust. Run the 3-stage bootstrap yourself:

```bash
kreal build compiler/build.kv -o gec_a.gec
kreal run --allow-fs gec_a.gec -- compiler/build.kv -o gec_b.gec
kreal run --allow-fs gec_b.gec -- compiler/build.kv -o gec_c.gec
cmp gec_a.gec gec_b.gec && cmp gec_b.gec gec_c.gec
```

`gec_b.gec` is a standalone bundle and can compile programs from an empty directory with no `.kv` compiler sources present.

---

## Standard Library & Built-ins

**Built-ins:** `len`, `type_of`, `text`, `num`, `range`, `input`

| Import | Binding | Highlights |
|---|---|---|
| `use math` | `math` | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `use bit` | `bit` | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `use json` | `json` | `parse`, `stringify` (depth-, cycle-, and 16 MiB-capped) |
| `use sys` | `sys` | `args()`, `read_line()`, `write(text)`, `time_ms()`, gated `env(key)` (`--allow-env`) |
| `use sys.fs` | `fs` | Gated `--allow-fs`: `read`, `write`, `append`, `exists`, `list_dir`, `make_runnable`, `read_bytes`, `write_bytes` |
| `use py` | `py` | Calls Python packages with `--allow-py`: `call`, `method`, `get`, `release` |
| `use random` | `random` | Deterministic seedable PRNG: `seed`, `int`, `float` |
| `use web.dom` | `dom` | Browser/WASM host: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert`, `on_click` |

---

## Benchmarks

CI runs the 25 programs in `benchmarks/suite/` on x86-64 and ARM64, fails if any drops below 0.85 times Python's speed, and posts the timings in the job summary.

The goal is every benchmark at or under 15 ms in the VM. **It is not met yet.** These 7 are over that line (31 December 2026, 4-core x86-64 machine). None of the 25 was slower than Python:

| Benchmark | ms |
|---|---:|
| `fib` | 25 |
| `text_ops` | 22 |
| `loop_fn` | 21 |
| `map_ops`, `trees` | 18 |
| `loop_top` | 17 |
| `json_records` | 15.4 |

Run the suite with `bash benchmarks/run_suite.sh`. See [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md).

---

## Architecture & Playground

```text
Source (.kv) ──► Lexer ──► Parser (AST) ──► Register Compiler (kir.rs) ──► .gec v3 Verifier
                                                                                │
Host (Native / Test / WASM) ◄── Register VM (vm.rs + fuse.rs + GC) ◄────────────┘
```

- `src/` — Zero-dependency `#![forbid(unsafe_code)]` Rust compiler, verifier, `.gec` codec, bundler, GC, and register VM.
- `compiler/` — Self-hosted Kravo front end matching Rust byte-for-byte.
- `native/` — Native compiler and its runtime, written in Kravo: bytecode → IR → optimizer → x86-64 or ARM64 → ELF file.
- `crates/kreal-wasm/` — Thin isolated FFI shim keeping core `kreal` safe.
- `web/index.html` — Browser playground deployed via [`.github/workflows/pages.yml`](.github/workflows/pages.yml) (enable **Settings → Pages → Source: GitHub Actions** once on GitHub).
- `benchmarks/` — Suite, A/B runner (`ab.sh`), differential tester (`difftest.py`), and seeded mutation fuzzer (`fuzz.py`).

---

## Roadmap

- [x] **v0.1–v0.3:** Language, standard library, REPL, browser playground, register VM and `.gec` bundles.
- [x] **v0.4:** Self-hosted front end with a 3-stage bootstrap (`A == B == C`).
- [x] **Language fusion, first round:** `needs`, `fails`, `provide`, `defer`, `raise`, literal `comptime`, `example`.
- [x] **Tooling & checks:** provable `kreal check` lints, `test --mutate`, `map --diff`, `build --cache`, `explain`, per-benchmark budgets, `CallSelf1` for `fib`.
- [x] **Projects and apps:** `kreal.toml`, `fmt`, `doc`, `clean`, `build --changed`, heap limits, real programs in [`apps/`](docs/APPS.md), and Python through `use py`.
- [x] **v0.5, own native compiler:** whole programs to x86-64 and ARM64 without outside tools; it compiles itself.
- [x] **Spoken forms:** the syntax reads aloud as people speak.
- [ ] **Next, no more Rust:** the compiler is already written in Kravo and builds itself. The first part of the `kravo` command is there; `run`, `test`, `check`, the tests and the releases follow ([steps](docs/PLAN.md#steps)).
- [ ] **Then, in Kravo:** as fast as Blood on every program, shorter garbage collector pauses, a larger language and standard library, and native programs and `use py` tested on a phone in Termux.
- [ ] **Later:** app screens (there is an early [UI experiment](docs/UI.md)) and Android apps.

Full detail is in [`docs/PLAN.md`](docs/PLAN.md).

---

## Documentation

- [`docs/SPEC.md`](docs/SPEC.md): language specification and limits
- [`docs/PLAN.md`](docs/PLAN.md): master plan and current status
- [`docs/NATIVE.md`](docs/NATIVE.md): native compiler, its design, status and speed
- [`docs/UI.md`](docs/UI.md): early UI experiment
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): file-by-file contributor guide
- [`docs/GEC.md`](docs/GEC.md): `.gec` v3 format and opcodes
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md): suite and measurement rules
- [`SKILL.md`](SKILL.md): learn the language on one page, and how to work on it (for people and coding agents)
- [`AGENTS.md`](AGENTS.md): rules for contributors and coding agents

## License

[MIT](LICENSE)

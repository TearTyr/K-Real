# Which file does what

Kravo is written in Kravo. The command, the compiler, the runtime and the tests are `.kv` files,
and the compiler of the last release builds them.

## From text to program

```text
app.kv ─► compiler/ (lexer ─► parser ─► codegen) ─► bytecode ─► native/ (hir ─► infer ─► lower ─► opt ─► regalloc ─► x64 or arm64 ─► elf) ─► executable
                                                                native/rt/ (the runtime) ─► rawlower ─────┘
```

`cli/`, the `kravo` command:

| File | Does |
|---|---|
| `cli/kravo.kv` | Chooses the command. Holds the texts of `help`, `guide` and `explain` |
| `cli/build.kv` | `kravo build`, with its cache |
| `cli/run.kv` | `kravo run`: builds, keeps the program and becomes it; the best build in the background |
| `cli/watch.kv` | `kravo run --watch` |
| `cli/quick.kv` | Where the quick builds of `run` and `build --quick` are kept |
| `cli/test.kv` | `kravo test` |
| `cli/check.kv`, `map.kv` | `kravo check` and `kravo map` |
| `cli/vm.kv`, `repl.kv`, `look.kv` | What runs in the small VM; `kravo repl`; `kravo dis` and `kravo dump` |
| `cli/project.kv` | `kravo.toml`, and `new`, `init`, `clean` and `doctor` |
| `cli/fmt.kv` | `kravo fmt` |
| `cli/translate.kv` | `kravo translate` |
| `cli/doc.kv` | `kravo doc` |
| `cli/errors.kv` | How a command fails: one line for people, or JSON with `--json` |

`check/`, what can be said about a program without running it:

| File | Does |
|---|---|
| `check/tree.kv` | Walks the syntax tree |
| `check/lint.kv` | The warnings and errors of `kravo check` |
| `check/needs.kv` | The clauses `needs` and `fails` |
| `check/summary.kv` | What a file has, for `kravo map` |
| `check/ownership.kv` | Which values leave their function |

`translate/`, from the syntax tree to another language ([TRANSLATE.md](TRANSLATE.md)):

| File | Does |
|---|---|
| `translate/translate.kv` | Writes the program in JavaScript or Python |
| `translate/names.kv` | Where each name is declared, set and used |
| `translate/runtime.js`, `runtime.py` | What Kravo's values need there |

`compiler/`, from text to bytecode:

| File | Does |
|---|---|
| `compiler/lexer.kv` | Text to words and signs |
| `compiler/parser.kv` | Words and signs to a syntax tree. The [spoken forms](SPEC.md#spoken-forms) are here and nowhere else |
| `compiler/codegen.kv` | Syntax tree to register bytecode |
| `compiler/gec.kv` | Bytecode to a `.gec` file ([GEC.md](GEC.md)) |
| `compiler/foreign.kv` | Which endings belong to which other language |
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
| `native/elf.kv`, `native/pe.kv` | Write the executable: for Linux, and for Windows |
| `native/pack.kv` | `--small`: packs the program, for `rt/unpack.kv` to unpack at start |
| `native/rtsig.kv` | The list of runtime functions that programs may call |
| `native/rawlower.kv` | Compiles the runtime |
| `native/interp.kv` | Runs the IR with simulated memory, for tests |
| `native/ready.kv`, `rtcode.kv` | The ready-made runtime inside a compiler: makes it, and puts it into programs |
| `native/short.kv` | The short form of the texts that a compiler carries |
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
| `path.kv`, `sys.kv`, `net.kv` | `use path`; random numbers, clocks, input, files; sockets |
| `proc.kv` | Other programs, and the internal module `kit` |
| `win.kv` | Windows: does what the others ask Linux for ([NATIVE.md](NATIVE.md#windows)) |
| `unpack.kv` | The start of a program built with `--small` |
| `tests.kv` | What only a program under test has: catching its exit, and the stand-ins of `provide` |

`kit/`, the quick build ([NATIVE.md](NATIVE.md#the-quick-build)):

| File | What |
|---|---|
| `kit/program.kv` | Brings a program up to date: its plan, the kept objects, the workers |
| `kit/quick.kv` | One file from bytecode to machine code, in one pass |
| `kit/link.kv` | Puts objects into a program, or changes them there |
| `kit/library.kv` | The library functions that such a program can call, made once |
| `native/rt/kit.kv` | What such a program needs from the runtime |

`vm/`, the small VM, written in Kravo. `repl`, `run --fuel`, `.gec` files and `test --mutate` use it:

| File | Does |
|---|---|
| `vm/gec.kv`, `verify.kv` | Read a `.gec` file, which may be damaged; check every register, jump and table number before anything runs |
| `vm/vm.kv`, `values.kv` | Run the instructions; functions, models, instances and modules as values |
| `vm/library.kv`, `files.kv` | The functions and methods that every program has; files in memory for `provide {fs}` |
| `vm/session.kv`, `mutate.kv` | Programs that grow line by line, for `repl`; programs with one change each, for `--mutate` |

`bridge/`, [files of other languages](LANGUAGES.md) (how it is built: [PLAN.md](PLAN.md#bridge-every-language-in-one-program)):

| File | Does |
|---|---|
| `bridge/read.kv`, `calls.kv`, `make.kv` | Find the functions in a file of another language; write the code that calls them; make a Kravo module of it |
| `bridge/names.kv` | Finds the call of a function that such a file does not have, before the program runs |
| `bridge/build.kv`, `bridge.kv` | Run the other compilers; talk to the workers from inside the program |
| `bridge/py.kv`, `py.py` | `use py` ([PYTHON.md](PYTHON.md)) |
| `compiler/packages.kv`, `cli/get.kv`, `cli/steps.kv` | Packages: which file `use "shapes"` means, `kravo get` and `kravo.lock`; the steps in `kravo.toml` |
| `lib/` | Modules written in Kravo, which programs carry when they use them: `net.kv` (`use sys.net`), with `address.kv` (names and IP addresses), `tls.kv`, `certificate.kv`, `secret.kv` (ciphers), `numbers.kv` (signatures), `hash.kv`; and `zip.kv` |
| `bridge/together.kv`, `in_turn.kv` | What `at the same time` becomes, in an executable and in the small VM |
| `bridge/testing.kv` | Runs the tests of a file, for `kravo test` |
| `bridge/adapters/` | What each language needs on its side |

The rest:

| Folder | Has |
|---|---|
| `bootstrap/seed.txt` | Which released compiler builds this source, with its hashes |
| `scripts/` | `build.sh` makes `./kravo`; `get-seed.sh` gets the released compiler; `prepush-check.sh` and `ci-watch.sh` go with a push |
| `tests/programs.kv`, `tests/programs/`, `tests/quick/` | Runs every program with a stored result, natively or in the VM, and compares. Those in `tests/quick` are for the quick build and the VM only |
| `tests/cli.kv`, `tests/cli/`, `tests/check/`, `tests/bridge/` | The `kravo` command, with stored answers, cases for `check` and `map`, and files of other languages |
| `tests/compiler.kv`, `tests/compiler/` | Tokens, syntax trees, bytecode and errors, compared with stored ones |
| `tests/random.kv` | Random programs, native against the VM, and broken files |
| `tests/speed.kv` | The times of `benchmarks/suite/` |
| `native/tests/` | Programs with what they must print, and how long the compiler takes |
| `examples/`, `apps/` | Small programs; real programs and their shared library ([APPS.md](APPS.md)) |
| `benchmarks/` | Speed and memory ([BENCHMARKS.md](BENCHMARKS.md)); what was learned is in [RESEARCH.md](RESEARCH.md) |
| `tools/` | `speak.kv` rewrites a program into the spoken forms; `ndjson.kv` works with lines of JSON |
| `web/` | The page of the browser playground |

### How Kravo builds itself

`bash scripts/build.sh` starts from the compiler of the last release, the seed:

1. `kn` is the seed. It is downloaded once and checked against `bootstrap/seed.txt`.
2. `kn` compiles this source to `k1`. That is this compiler, but still with the machine code and the runtime of the release.
3. `k1` compiles the same source to `k2`, which is this compiler through and through.
4. `k2` compiles `cli/kravo.kv` to `kravo`, the command with the whole compiler inside.

`k2` compiling itself gives the same file again. CI checks that.

## The small VM and the native compiler

There are two ways to run a program, and they must do the same, down to the text of an error:

- **Machine code**, for `run`, `test` and `build`.
- **The small VM** in `vm/`, for `repl`, `run --fuel`, `.gec` files and `test --mutate`.

`tests/random.kv` writes random programs and compares the two. Where they differ, one of them
is wrong; [SPEC.md](SPEC.md) decides which.

## The past

Until release 0.5.0 the command was `kreal`, another program: a virtual machine that also ran on
Windows, macOS and in the browser. Its files are in
[that release](https://github.com/TearTyr/K-Real/releases/tag/v0.5.0), and its source is
in the history under the tag `v0.5.0`. The `.out` and `.err` files beside the programs here
were written by it.

The browser playground, `web/index.html`, still runs the WebAssembly file of release 0.5.0
until step 11 of the [plan](PLAN.md#11-the-browser). `.github/workflows/pages.yml` publishes it with
each push to `main`.

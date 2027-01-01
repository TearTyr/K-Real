# AGENTS.md

Concise contributor guide for AI coding agents working on **Kravo**, a language written in itself.

## Start here
Read `SKILL.md` (the language and this repository on one page) and "Start here" in `docs/PLAN.md`. Take the first step in "The order" that is not done, and finish it before the next one.

```bash
bash scripts/build.sh          # ./k2 (the compiler) and ./kravo (the command) in about 20 seconds
```

This needs `bash`, `curl` and nothing else: `bootstrap/seed.txt` names the released compiler that builds this source. It works on a PC and in Termux.

Trademark principle: *"How you say it is how you code it."* New words, functions and tools must pass it: read the line aloud, and it should be close to what a person would say. Words before symbols, and one way to say each thing.

## Non-Negotiable Rules
1. **Own work only.** No outside packages, no LLVM, assembler, linker or C library. Other languages are things a program may call, never something Kravo needs.
2. **Never guess.** What the compiler cannot do, it refuses with the line and the reason. A program in input that is wrong gives an error with its line, never a crash of ours.
3. **No silent conversion:** `5 + "hi"` is an error. Whole numbers do not wrap silently.
4. `print` stays raw and fast; `show` gives details: `[elapsed] [line:N] [depth:D] [type] value`.
5. **Permissions are asked for, never assumed:** files, environment, other programs, Python.
6. `#` for comments and `end` for blocks, LF line endings, `kravo fmt` for the indentation.
7. A new recursive path in `compiler/parser.kv` calls `enter()`, and a new operator `count_op()`: nesting has a limit.
8. Machine code and the small VM do the same, down to the text of an error. A change of behavior goes into both, and into `docs/SPEC.md`.
9. **The last release must be able to build this source.** `compiler/`, `native/`, and `bridge/read.kv`, `make.kv`, `calls.kv` and `names.kv` use only what release 0.5.0 (`bootstrap/seed.txt`) knows: no spoken forms, no newer library functions, and no explicit `none` for a parameter with a default value (that release compiles it wrongly). `cli/`, `check/`, `kit/`, `vm/`, `tests/` and the other files of `bridge/` may use everything.
10. The command stays within the limit in `.github/workflows/ci.yml`. Lower the limit when the file shrinks.
11. A speed change must not change what a program prints. Measure it with `tests/speed.kv --old`; drop it if the gain is within the noise.
12. `FILE.kv.out` and `FILE.kv.err` hold what a program must print. If yours differs, your change is wrong, not the file. Write a new one by hand or read it word by word, and never save a wrong result to get green.
13. **One pull request at a time.** Push to its branch, and open it as a draft to `main` when there is none. CI runs on it. It stays open until its release is complete, and only the owner merges. A push to `main` with a new version in `kravo.toml` that does not end in `-dev` publishes a release.
14. **Releases are big.** 0.6.0 comes when every step of the order in `docs/PLAN.md` up to the release is done. From 0.7.0 on, each release is a refactoring of a whole part or a major improvement, planned in `docs/PLAN.md` before the work begins. Nothing small gets a release of its own ([CONTRIBUTING.md](CONTRIBUTING.md)).

## Where things are
`docs/ARCHITECTURE.md` says which file does what.

| Folder | What |
|---|---|
| `compiler/` | Text to bytecode |
| `native/`, `native/rt/` | Bytecode to machine code; the runtime (`docs/NATIVE.md`) |
| `cli/`, `check/`, `vm/` | The command; `check` and `map`; the small VM |
| `kit/` | The quick build: `kravo run`, `build --quick` |
| `bridge/` | Files of other languages in a Kravo program, and `use py` |
| `tests/`, `native/tests/` | The tests |
| `examples/`, `apps/`, `benchmarks/` | Programs |

## Tests
```bash
bash scripts/prepush-check.sh
F="--allow-fs --allow-env --allow-run"
./kravo build tests/programs.kv -o programs $F && ./programs --run "./kravo run" --strict
./kravo build tests/cli.kv -o cli-tests $F && ./cli-tests ./kravo          # --only GROUP for one part
./kravo build tests/random.kv -o random-tests $F && ./random-tests ./kravo --count 500
```
`SKILL.md` (Checks) says what else to run after which change. GitHub Actions decides; `bash scripts/ci-watch.sh` follows a run.

## Definition of Done
CI is green on x86-64 and ARM64, new behavior has a test, `docs/SPEC.md` matches, and `docs/PLAN.md` says so when a step is finished. Say what changed, what was run, what failed and what was not checked.

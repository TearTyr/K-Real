# Kravo: Master Plan v3.1

> **The trademark:** *How you say it is how you code it.*
> **Now:** Kravo builds itself ([Part 1](#part-1-kravo-builds-itself)), building is instant ([GEC](#gec-from-source-to-program-in-no-time)), programs are small, and a program can call files of other languages ([Bridge](#bridge-every-language-in-one-program)). Next: [no slow programs](#s1-no-slow-programs-in-the-quick-build), then all cores for a program's own work. [The order](#the-order) says what comes when and how we know that it is finished, and [RESEARCH.md](RESEARCH.md) why.
> **Later:** app screens and Android apps ([Part 2](#part-2-the-language)).
> **Repository:** https://github.com/TearTyr/Kravo
> **Names:** the language was called K-Real, and Varia was planned as its next name. Since 31 December 2026 it is **Kravo**: the command is `kravo`, projects have a `kravo.toml`, and source files are called `.kv`. They were `.kr` until release 0.5.0; those names still work. `.gec` stays. `kreal` now means only the old command of release 0.5.0. A web and registry search found no other Kravo; no lawyer has checked the name.

Version 3.0 (31 December 2026) replaces v2.2. Sections about the old layout and finished work are gone, so some section numbers in Part 2 are missing. The full v2.2 text: `git show e2c2704:docs/PLAN.md`.

## Start here

For a new session:

1. Read this page up to Part 2, then [`AGENTS.md`](../AGENTS.md) and [`NATIVE.md`](NATIVE.md).
2. Find the first step in [the order](#the-order) that is not marked done: numbers are the [steps](#steps) of Part 1, G-numbers those of [GEC](#gec-from-source-to-program-in-no-time), B-numbers those of the [Bridge](#bridge-every-language-in-one-program), and S, M and D those of [Fast, small and dynamic](#fast-small-and-dynamic). The owner asked on 31 December 2026 for as much as possible at once: finish a step, push it, then go on with the next.
3. Work in the open pull request to `main`. Push, wait for CI, then mark the step here in the same pull request.
   The tests run on GitHub, on x86-64 and ARM64: all of them after each push, and the long weekly ones when asked for, before a merge (`gh workflow run nightly.yml --ref BRANCH`). On your own machine run only what tells you quickly whether your change is right.
4. The owner merges, and not before the release is complete: **0.6.0 is this whole plan**, up to the release in [the order](#the-order). From 0.7.0 on, each release is a refactoring of a whole part or a major improvement. [CONTRIBUTING.md](../CONTRIBUTING.md) has the rules. A push to `main` with a new version number publishes a release.

This works on a PC and on a phone, needs only `bash`, `curl` and `git`, and takes about 20 seconds:

```bash
bash scripts/build.sh                     # gets the released compiler, checks its hash, builds ./k2 and ./kravo
./kravo build app.kv && ./app
./kravo build tests/programs.kv -o programs --allow-fs --allow-env --allow-run
./programs --run "./kravo run"            # programs print what stands beside them
./kravo build tests/cli.kv -o cli-tests --allow-fs --allow-env --allow-run && ./cli-tests ./kravo
```

---

# Part 1: Kravo builds itself

## Where it stands

**Since 31 December 2026 this repository needs nothing but Kravo.** The compiler, the runtime, the command and the tests are written in Kravo. The compiler of the last release builds them, and CI does this on x86-64 and ARM64 with nothing in reach but `bash`, `curl` and basic commands such as `sed`. The command of release 0.5.0 was another program; its last source is in the history under the tag `v0.5.0`. Since 1 January 2027 it also makes programs for Windows, and the playground is a Kravo program. What is left of Part 1 is the run on a phone.

## Decisions

1. **The command, `kravo`, is a Kravo program**, compiled by our own compiler into one file.
2. **`kravo run` compiles to machine code, keeps the result and starts it.** The second start costs no compile time.
3. **A small VM in Kravo** runs `repl`, `--fuel`, `--mutate`, `.gec` files and the playground. It uses Kravo's own lists, maps, texts and collector, and does not have to be fast. It is also the second opinion: native code and VM must do the same.
4. **One compiler builds the next.** Each release carries the compiler as a file. The source must always build with the last release's compiler (the *seed*). So `compiler/` and `native/` may use a new language feature or library function only one release after it was added. `cli/`, `check/` and `vm/` are compiled by the new compiler and may use it at once.
5. **Windows is a target on x86-64**, the browser one through JavaScript. macOS gets no new versions; Apple systems are not a target (section J).
6. **Python stays only where other languages are the subject:** `use py`, the Bridge, and the comparison in `benchmarks/versus`. Three tools in `native/tests/` for work on machine code and `math` still need it too; nothing builds or releases with them.

## Steps

Steps 1 to 9 were done on 31 December 2026: the command, `kravo run`, `kravo test`, `kravo check` and `map`, the small VM, the tests, `use py`, CI and releases, and taking out what came before. [ARCHITECTURE.md](ARCHITECTURE.md) and [NATIVE.md](NATIVE.md) describe the result, and `git show b115a4c:docs/PLAN.md` has the steps in full. What is still worth knowing:

- A compiler packs the runtime of the source it compiles, not its own. So a change to the runtime takes two rounds from the seed: `k1` still has the seed's runtime, `k2` has the new one (`scripts/build.sh`).
- What programs must print (`.out`, `.err`) and what the compiler must give (`tests/compiler/results.txt`) was recorded from the command of release 0.5.0, so two programs that were written independently agree on it.
- A check of `kravo check` that cannot prove its finding stays quiet. A new one comes with a program it must flag and a nearly identical one it must accept.
- `tests/random.kv` writes random programs, sound and broken ones, and compares native code with the VM. `tests/speed.kv` keeps the programs of `benchmarks/suite` under `benchmarks/limits.tsv`.
- `kravo` has at most 2,870,000 bytes (about 2,836,000 on x86-64 and 2,854,000 on ARM64 now, 5,172,992 before [G8](#g8-small-files-done-31-december-2026)). CI checks that. Lower the limit whenever the file shrinks.

Open:

### 0. On a phone

Run the compiler in Termux once, and write down here how it went, also for `use py` and `kravo build --small`. In Termux: `pkg install git curl`, then the commands under [Start here](#start-here), in a folder inside Termux's home (`/sdcard` cannot run programs).

### 9. Release 0.6.0 *(for the owner)*

Set that version in `kravo.toml` and `cli/kravo.kv`, and push to `main`. Then put the version and the hashes of `kravo-linux-x86_64` and `kravo-linux-arm64` into `bootstrap/seed.txt` and let `scripts/build.sh` start from `kravo build`: `kravo` is the new seed, and `kn` goes away.

### 10. Windows

*Done on 1 January 2027.* `kravo build --target windows` makes a `.exe`, on any system. [NATIVE.md](NATIVE.md#windows) says how: a PE file writer, and one file of the runtime that does with `kernel32.dll` what the others ask Linux for. The machine code is the same.

- **On a Windows machine in CI** `kravo.exe` builds itself to the same file, and the command for Linux too. All programs, the tests of the command and the random programs run there.
- `at the same time` uses all cores there too. Windows has nothing like `fork`, so the program copies itself.
- Not there yet: the quick build, `--small`, and files of other languages that must be compiled first. They are refused with the reason. None of them holds up 0.6.0.

### 11. The browser

*Done on 1 January 2027, another way than planned.* The plan was a WebAssembly backend. Then [B3](#b3-translate-done-1-january-2027) came, and `kravo translate` turns the compiler and the small VM into JavaScript as they are. So the playground is a Kravo program now, `web/playground.kv`, and needs no file of release 0.5.0.

- It is 500 KB, starts in a tenth of a second, and needs 0.1 s for 22,000 calls in the VM. What people try there does not need more.
- `use web.dom` works in it, and in every program that is translated.
- It found a mistake that all tests had missed: after an error in a function that `map` calls, the `repl` could call nothing any more. `kravo check` now finds such mistakes (`lost-function`).

**WebAssembly** would make programs in a browser faster, not possible. It stays hard: it has no jumps to any place, hides its stack from the collector, and unwinds errors in its own way. It comes when somebody has a program for it, and is measured against the JavaScript of `kravo translate` first.

## Proof that nothing else is needed

Say that Kravo stands on its own on a system only when all of this holds there:

1. A clean machine without a compiler, linker or Python gets this repository and the seed, and builds `kravo`.
2. That `kravo` builds itself again, and the two files are the same.
3. All tests pass with it.
4. Every command in the README works.

| | x86-64 | ARM64 | Phone in Termux |
|---|---|---|---|
| 1 and 2, builds itself | yes; CI builds with only the basic commands in reach | the same; x86-64 makes the same file for it | open |
| 3, all tests | yes, in CI | yes, in CI | open |
| 4 | yes | the commands ran in the tests of CI | open |

## After that

[The order](#the-order) has all steps in one list. Beyond them:

1. **Speed:** level with [Blood](https://github.com/anomalyco/blood) on each of the 12 programs. On average Kravo is ahead ([table](NATIVE.md#speed)). It was behind on `quicksort` (1.3x), `map_ops` (1.2x) and `sieve` (1.1x); `map_ops` takes 0.76 of the time since then, the others were not compared again.
2. **Language and library:** compare with Blood, Zig, Bun and others, and add what passes the say-it-aloud test. In Kravo only, once.
3. **Platform:** app screens and Android, in Part 2.

## Rules

- **Own work only.** No LLVM, Clang, C, assembler, linker or C library, and no outside packages. Other languages stay possible as things a program may *call* (sections E and Q.4).
- **Never guess.** What the compiler cannot do, it refuses with the line and the reason.
- **Speed must not change output.** Drop an optimization when its gain is within the noise.
- **No silent conversion:** `5 + "hi"` is an error. `print` stays raw; `show` gives details.
- **Checked input.** Whole numbers do not wrap silently. `.gec` files are verified before they run. Nesting, memory and file sizes have limits.
- **Permissions are asked for, never assumed:** files, environment, Python, running programs, and later the network.
- **Files:** `#` comments, `end` blocks, LF line endings. Old `.gec` and `.krc` files stay readable.
- **A step is done** when its test passes in CI on x86-64 and ARM64, `SPEC.md` matches, and this page says so.
- **Report plainly:** what changed, what was run, what failed and what was not checked.
- **Phone first.** Every normal task must be possible in Termux on ARM64. Heavy builds may run on GitHub.

## Status

| | State |
|---|---|
| Release | 0.5.0 |
| Current step | [A1](#a1-apps-for-android): the repository of the drawing diary. Then what is left for the owner (of step 0, the run on a phone is open) |
| Waiting for the owner | try a program on a phone; merge and release 0.6.0 when all of it is done; decide about D2, D4 and the [name](#q31-design-position) for the kind of language |
| Compiler | builds itself on x86-64 and ARM64 to the same file |
| Not tested | anything native on a real phone |

## Bridge: every language in one program

The owner's words: Kravo is "a landscape", "a sandbox that can run everything, at the same time". A program names a file of another language and calls its functions:

```kravo
use "./stats.py" as stats
use "./fast.c" as fast

print stats.mean([1, 2, 3])
print fast.add(2, 3)
```

`kravo build app.kv --allow-run` builds it. The other language's own program (`python3`, `gcc`, `go`, ...) must be installed: for compiled languages when building, for the others when running. Java needs `java` and C# needs `dotnet` for both.

**How it works.** Each file runs in a program of its own, its *worker*. It starts at `use`, stays, and so keeps its state. One line of JSON goes each way. A crash in it is an error that `catch` gets, and the next call starts a new worker.

| Where | What |
|---|---|
| `compiler/foreign.kv` | which endings belong to which language |
| `bridge/read.kv` | finds the functions in a file |
| `bridge/calls.kv` | writes the calling code for C, C++, Rust, Go, Zig |
| `bridge/make.kv` | turns the file into a Kravo module |
| `bridge/names.kv` | finds the call of a function that the file does not have, before the program runs |
| `bridge/build.kv` | runs the compilers, keeps the workers by hash in `~/.cache/kravo/parts`, attaches them to the program |
| `bridge/bridge.kv` | in the finished program: starts workers, asks, takes answers |
| `bridge/adapters/` | the part in each other language |
| `native/rt/proc.kv` | starting, pipes, copies of the program (`kit.*`, `sys.start/send/receive/finish/stop`) |

**Rules.** Same in all compiled languages: a thing whose fields are all public is copied as a map, any other stays in the worker and is passed around as a handle. Functions that cannot be called are left out with a reason. `bridge/read.kv`, `make.kv` and `calls.kv` are inside the compiler, so the released compiler must be able to read them.

### B1. Calls *(done 31 December 2026; Zig, C# and a real ARM64 machine not tried)*

[LANGUAGES.md](LANGUAGES.md) is the page for users, with an example per language that `tests/cli.kv` runs, and [SPEC.md](SPEC.md#files-of-other-languages) has the rules. `test_bridge` also runs `tests/bridge/` in both builds and skips what is not installed.

- A function that the file does not have is an error when building, in both builds, with its line. It is only said where it is sure: the name that `use` gives must always stand before a dot in that file.
- `get`, `has`, `keys`, `values`, `remove` and `call` get a `_` at their end, as the words of the language do. Before, a function named `call` hid `it.call`.
- `--target gec` refuses such files and says why.
- `sys.start`, `send`, `receive`, `finish` and `stop` have a test: `tests/programs/start_and_talk.kv`.
- **Not tried:** Zig and C# in the last session, since neither was installed. On ARM64, JavaScript, TypeScript, Lua, Ruby, PHP, Perl and shell ran in an emulator; the compiled languages did not, since the emulator cannot start a second ARM64 program.
- `entered` in `native/lower.kv` stays: without it the compiler cannot build itself.

### B2. At the same time *(done, 1 January 2027)*

```kravo
at the same time:
    a = slow(1)
    b = stats.mean(numbers)
end
pages = links.map(fetch) at the same time
```

- The parser makes `together.all([...])` and one assignment per line of it (`compiler/parser.kv`). Nothing after the parser knows the words, so both builds, `check` and the small VM have them at once.
- Work in Kravo runs in copies of the program, one per core (`bridge/together.kv`). A direct call of a foreign file is asked at once and answered later (`later` in `bridge/bridge.kv`), so it keeps its state. A copy starts a worker of its own.
- The small VM does the work in turn and then puts back all that it changed (`bridge/in_turn.kv`, `vm/state.kv`), so a program prints the same there.
- Measured with four pieces on four cores that other work also used: 0.40 s in place of 1.02, where four programs of their own came to the same 2.6 times. The block itself takes 0.4 ms.

**Done when** both forms above work in both builds, four equal pieces of work take less than half of the time on four cores, an error in one piece names its line, and `SPEC.md` has the rules.

### B3. Translate *(done, 1 January 2027)*

`kravo translate app.kv --to js|python` writes one file that needs nothing else ([TRANSLATE.md](TRANSLATE.md)). Of the 173 programs here with a `.out` file, 165 print the same in both languages, also the line of an error. The other 8 are left out, each with its reason in `tests/programs.kv`: three start workers or use the network, one has its limit of memory from outside, and four call more than 10,000 deep, which the other languages allow. 1,600 random programs did the same as in the small VM. The compiler and the small VM can be translated too, which step 11 uses.

### B4. Later

`kravo run file.py`; a few lines of another language inside a Kravo file; a sandbox for workers (seccomp, Landlock); a round trip under the 24 µs of today.

## Spoken syntax

The owner's wish of 31 December 2026: the language should read as people speak. The word forms came first as other spellings of what exists. The list is in [SPEC.md](SPEC.md#spoken-forms).

- **Where:** `compiler/parser.kv` only. A spoken form gives the same syntax tree as the older spelling, so the bytecode, the native compiler and the runtime do not know about it.
- **Test:** `tests/cli.kv` compiles each form and its older spelling, and every program of this repository in both (`tools/speak.kv` rewrites them). The bytes must be the same.
- **Choices:** words for asking, looping and naming; signs for arithmetic and assignment, because people read those aloud without trouble. No spoken word is reserved.
- **Not yet:** programs in `compiler/`, `native/`, `examples/`, `apps/` and `benchmarks/` keep the older spelling until the seed is release 0.6.0. New programs outside `compiler/` and `native/` use the spoken forms.
- **With the seed 0.6.0:** `tools/speak.kv` rewrites everything, `kravo fmt` does the same for users, and `kravo check` points at the older spelling. Then there is one way to say each thing again.

Ideas for the next round, each to be read aloud first. The first group needs no new bytecode:

| Idea | Instead of |
|---|---|
| `add x to xs`, `remove x from xs` | `xs.add(x)` |
| `for each n from 10 down to 1:` | `while` and a counter |
| `until done: ... end` | `while not done:` |
| `ask "Name? "` | `input("Name? ")` |
| `each score times 2 in scores` or another short form | `scores.map(when(s): return s * 2 end)` |
| `age is between 18 and 30` | `age >= 18 and age <= 30`; needs bytecode, or `age` would be worked out twice |
| `p is a Player` | nothing yet; needs bytecode |

---

# GEC: from source to program in no time

**GEC** ("Get Compiled") is the whole way from `.kv` files to a finished program: reading, compiling, linking, keeping results, and building projects with everything they need. The owner's wish of 31 December 2026: it should feel instant at any size, build and manage whole projects but be light and fast, and make small files. The file format of the same name is in [GEC.md](GEC.md).

## Where it stands

Measured on 31 December 2026 on a 4-core x86-64 machine whose timings swing by up to a third. One core does all the work.

| | Before | After step G1 |
|---|---:|---:|
| Test program, 3.6 MB, 185,000 lines, 16,000 functions | 31.0 s | **2.9 s** |
| 4,000 tiny functions in one file (`native/tests/scale.kv`) | 19.6 s | **0.53 s** |
| The compiler itself, 0.7 MB, 23,500 lines | 5.4 s | 3.8 s |
| `examples/basics.kv`, 43 lines | 0.03 s | 0.03 s |

Where the time goes for the compiler itself: reading and bytecode 0.4 s, inference and lowering 0.9 s, optimizer 1.3 s, machine code 0.9 s (`native/tests/stages.kv` prints this for any program). The parser alone reads 30 MB/s, so reading is not the problem. About 30% of all time is the memory collector.

What stands in the way of large programs, apart from speed:

- **Memory:** 458 MB for 3.6 MB of source. A compiled program may use 1 GB.
- **Tables:** at most 65,535 constants and 65,535 global names in one program, and 16 MiB in a `.gec` file.
- **Everything again:** one changed letter compiles the whole program anew.

## The goal, in numbers

| | Today | Goal |
|---|---:|---:|
| Change one file and start again, a program of any size | 25 ms with 1,000 files and 191,000 lines, 32 ms with `--watch`; phone not measured | **50 ms** on a PC, 150 ms on a phone |
| Nothing changed | 5 ms to know that, for the same program; 0.2 s for 1 GB | 10 ms, and 1 s for 1 GB |
| "Hello", from nothing | 1.8 ms | 5 ms |
| 1 GB of source from nothing, quick build | 62 s on 4 cores, 129 s on 2; at most 190 MB of memory for each process | **20 s on a PC with 16 cores** |
| The `kravo` file | 2.8 MB, 0.8 MB with `--small` | under 1 MB |

Is 1 GB in 20 seconds realistic? 1 GB is about 33 million lines, roughly the source of Linux. On 16 cores that is 100,000 lines per second on each. Today it is 64,000 for the test program, of which most functions are unused, and 6,000 for the compiler itself, all of it used and fully optimized. So the *quick* build can get there with less work per line and all cores. The *best* build, which looks at the whole program to make the fastest code, cannot, and no optimizing compiler does. On a phone, 1 GB from nothing takes minutes; what counts there is the first row.

## What others do

| From | What to take | Published result |
|---|---|---|
| [TCC](https://github.com/nordlow/compiler-benchmark) | one pass from source to machine code, no trees kept | 1.6 µs per C function in that benchmark; Go needs about 400 |
| [TPDE](https://arxiv.org/abs/2505.22610) | one pass over the IR that picks instructions, places registers and writes code together | 8 to 24 times as fast as LLVM without optimization, equally fast code |
| [Zig](https://ziglang.org/devlog/2026/) | each function can be replaced inside the finished file | rebuilds in milliseconds |
| [mold](https://github.com/rui314/mold) | the linker handles all files at once, on all cores | 1 GB linked in 0.4 s, 4.5 GB in 1.7 s |
| [Carbon](https://github.com/carbon-language/carbon-lang/pull/4124) | a time budget per stage; flat tables instead of objects | goals per second and core: 10 million lines read, 1 million checked, 0.1 million turned into machine code |
| [esbuild](https://github.com/evanw/esbuild/blob/main/docs/architecture.md) | few passes, no unnecessary work, everything that can run at the same time does | |
| [Buck2](https://buck2.build/docs/insights_and_knowledge/modern_dice/) | results are kept by content; if a changed file gives the same result, nothing after it runs again | |
| [Go](https://go.dev/ref/mod) | one manifest, a file with the hashes of all packages, tests and documentation in one command | |

These numbers come from the projects themselves and were not checked here.

## The design

1. **Two builds, one meaning.** The *quick* build is for `kravo run` and daily work; the *best* build is what exists today. Both print the same, and the tests compare them.
2. **Files are the unit.** Each file becomes an *object*: machine code, the names it offers, the names it needs, and hashes. Objects are kept in `~/.cache/kravo/objects` by the SHA-256 of what went in. Their format is private and may change with each version.
3. **Stop early.** A file is compiled again only if its text changed, or something that it *uses* from another file did. A changed function body changes nothing for others.
4. **All cores.** Workers are separate processes that get files and give objects back. The runtime needs no threads for that.
5. **The runtime is ready-made.** It is compiled once and copied in, not read and optimized for every program.
6. **Leave out, then pack.** Only what is used goes into the program. Tables are stored tightly. Compression is a choice (`--small`), because it costs time at each start.
7. **Never at the cost of a wrong program.** A kept result that cannot be proven right is made again.

### KIT: Kept In Time

The name for how Kravo programs are run: neither JIT nor AOT. A piece is compiled when it is first needed, **kept** by the hash of what went in, compiled again only when that changed, and replaced by the best build when that is ready in the background. No memory is ever writable and executable at once, so it works on Android. It is not a separate project; these steps are it, and all of them are done ([how it works](NATIVE.md#the-quick-build)):

| Part of KIT | Step |
|---|---|
| Ready-made runtime, all cores (`kit.copy` in `native/rt/proc.kv` exists for that) | G2, G5 |
| `kravo run` keeps whole programs | step 2 |
| Keep each file, then each function | G3 |
| Quick build first, best build in the background, `--watch` | G4, G7 |

Ideas come from Android's runtime ([ART](https://source.android.com/docs/core/runtime/jit-compiler)), the copy-and-patch JIT of CPython ([PEP 836](https://peps.python.org/pep-0836/)) and Java's kept profiles and code ([JEP 515](https://openjdk.org/jeps/515), [JEP 516](https://openjdk.org/jeps/516)).

Where the time goes since G2, in ms on x86-64:

| | read and check | types and lowering | runtime | optimize | machine code |
|---|---:|---:|---:|---:|---:|
| hello | | | 0.4 | | 0.2 |
| `apps/todo.kv` | 9.8 | 5.5 | 1.5 | 17.6 | 11.9 |
| the compiler | 267 | 755 | 2 | 1,527 | 1,422 |

## Steps

Each step works by itself and is done under the [Rules](#rules) of Part 1.

### G1. No squares *(done 31 December 2026)*

- Constants, exported names, fields and methods are found in a map, not by walking a list. Type inference follows a call at once and goes on, instead of starting the caller again: 0.4 s instead of 1.5 s for the compiler itself.
- `native/tests/scale.kv` runs in CI: four times the program may take at most eight times as long.
- Of the 98 programs here, 93 come out byte for byte the same. Inference meets functions in another order now, so the other five and the compiler itself differ in size, by -2% to +13% (`apps/uidemo.kv`), and print the same. Merging equal copies is part of G8.
- Collecting memory less often brought no clear gain and up to 60% more memory for large heaps. So only small heaps wait longer now, up to 64 MB more: the compiler takes 8% less time and 3% more memory. Fetching objects into the cache before they are marked saved 1% and was dropped.

### G2. The ready-made runtime *(done 31 December 2026)*

- `native/ready.kv` compiles the runtime once, while the compiler itself is built, and a program gets the finished machine code ([NATIVE.md](NATIVE.md#the-ready-made-runtime)). Inside a compiler it takes 0.15 MB per machine, in place of the source.
- `kravo build` of "hello": 1.8 ms instead of 10.5. `apps/todo.kv`: 57 ms instead of 164.
- The same file, byte for byte, as with the runtime compiled from its source: checked for 170 programs on both machines when it was made, and by CI for every test program (`k2 --check`).
- The table of return addresses has one place for neighbouring calls that say the same, not 16 bytes for each call. `kravo` went from 5.4 to 4.6 MB, "hello" from 6.6 to 5.8 KB. This was the largest item of G8.

**Done when** "hello" takes at most 5 ms, and all programs print the same.

### G3. Keep each file *(done 31 December 2026)*

- Objects per file with hashes, early stop as described above, `kravo build --quick`. Shares its cache with `kravo run` (step 2).
- A test changes one file of 1,000 in many ways (a body, a name, a constant, an import, a deleted file) and compares with a build from nothing.

- That test is `tests/keep.kv`: 23 changes, all the same as from nothing. A change in one of 1,000 files (5.5 MB, 191,000 lines) is built in 13 ms.

**Done when** a change in one file of a 3.6 MB program is built in at most 100 ms.

### G4. The quick build *(done 31 December 2026)*

- Measured after G2, for the compiler itself (6.0 s): reading 0.8 s, types and lowering 1.5 s, optimizer 2.1 s, machine code 1.6 s. Leaving out only the optimizer does not do: `apps/todo.kv` would still take two thirds of the time. The quick build needs its own way from bytecode to machine code.
- It comes before G3. Today the types of a function depend on the whole program, so a file has no object that could be kept. In the quick build each function stands for itself.
- What G2 made can be used: the ready-made runtime, and its form for a finished function (code, places to patch, names), which is also the form for a kept one.
- Bytecode to machine code in one pass, function by function, with the types known inside the function and calls to the runtime for the rest. No whole-program inference, no optimizer.
- Measured: 180,000 lines per second on one core with everything, from reading to the finished file. The lexer works on bytes now and is seven times as fast. Flat lists instead of an object per token were not needed for that.
- It runs 27 times as fast as the old VM on average over the 12 programs of `benchmarks/suite` that had a number. **One stays behind:** `float_math` is as fast as the old VM (31 ms, 27 before), because each float gets a cell of its own in memory. The next slowest, `nbody`, is 4.8 times as fast. The best build needs 1.2 ms for `float_math`.
- The same on all test programs on both machines, also with memory collected at every allocation, and on thousands of random ones. Two test programs use a module as a value and get the usual build; so do `use py`, `use dom` and files of other languages.
- Later the same day floats got a place in the word itself, and maps with known names a number for them. `float_math` and `nbody` take less than a quarter of the time they did, `trees` a third. On average the quick build takes 0.68 of the time ([RESEARCH.md](RESEARCH.md#faster-than-python)).

**Done when** it compiles 100,000 lines per second on one core, runs at least three times as fast as the old VM, and prints the same on every test program and 1,000 random ones.

### G5. All cores *(done 31 December 2026)*

- `sys.start(program, args)` gives a running program that can be written to, read from and waited for (done with the Bridge). The build uses as many workers as there are cores, and fewer when memory is short.
- Measured on a PC with four cores, 191,000 lines from nothing: 1,000 to 1,300 ms with one worker, 560 with two, 325 to 350 with four. That is 3.1 to 4 times as fast.
- Only the quick build does this. The best build looks at the whole program and uses one core.

**Done when** four cores are at least three times as fast as one on the 3.6 MB program.

### G6. Large programs *(done 31 December 2026)*

- One file in memory at a time, then only its object. No table of the whole program with 16-bit numbers.
- `./keep-tests ./kravo --large 1000` writes such a program: 74,389 files with 33.8 million lines. It builds in 62 s with four workers, no process needs more than 190 MB, and it prints the right sum. After one change it is up to date in 0.8 s. [`NATIVE.md`](NATIVE.md#the-quick-build) has the table.
- The program is 4.6 GB: the code of the quick build is large. Writing it, and once more as kept objects, takes a good part of the time. **Open:** make that code at least half as large. Floats in it are faster now ([S1](#s1-no-slow-programs-in-the-quick-build)).
- Nearly every program gets the quick build now: modules and imported files as values, `use` in a function, `use py`, files of languages that are not compiled, and models whose defaults are computed in a function. No program in the tests falls back to the usual build.
- `kravo test` too: after a change in one of 1,000 files with a test each it takes 30 ms, and 1,700 ms with the usual build.

- `kravo build --quick --why` tells the reason for each file, as `ninja -d explain` does. `--check` compares with a build from nothing, as Go does with `gocacheverify`. What is kept has a limit, and what was used longest ago goes first, as with `ccache`.

**Done when** a generated program of 1 GB builds with at most 1 GB per worker. Write the time into the table above, whatever it is.

### G7. Change it in place *(done 31 December 2026; a phone was not measured)*

- Our linker leaves room behind functions and replaces only the changed ones in the finished file. `kravo run --watch` builds and starts again when a file is saved.
- Each file has room behind its object, not each function: an object is written in much less than a millisecond, so there is nothing to win.
- `kravo run` starts a larger program with the quick build, and makes the best one in the background ([O1](#o1-one-build-done-1-january-2027)).

**Done when** the first row of the goals holds.

### G8. Small files *(done 31 December 2026)*

| x86-64, bytes | Before | Now | With `--small` |
|---|---:|---:|---:|
| "Hello" | 5,976 | **2,680** | the same |
| `apps/todo.kv` | 135,216 | **90,752** | 37,952 |
| `kravo` | 5,172,992 | **2,760,192** (2,815,184 with G6 and the files in errors) | 777,176 |
| Generated program, 1,000 files, 15,000 functions | 8,612,224 | **4,418,504** | 189,400 |

The speed of the 25 programs in `benchmarks/suite` is the same on average (0.1% apart; single ones differ by up to 6% either way, because their loops land in other places). What did it:

- **Errors.** 10,000 places in `kravo` call a function that only reports an error. They take 7 to 9 bytes instead of about 20, and no longer count as calls where registers are given out ([NATIVE.md](NATIVE.md#calls-that-do-not-come-back)). Operations that can only fail for a type share one branch.
- **Return addresses, texts, labels, lines of source** are held as steps and distances in bytes, not as words. `kravo` has 4,500 places left that must be corrected at start.
- **Texts that a compiler carries** (the ready-made runtime, the files for other languages) have a short form of their own that opens one function at a time ([`native/short.kv`](../native/short.kv)).
- **A program that cannot fail** carries nothing that reports errors.
- Shorter instructions for constants, masks and remainders, and one place in each function that gives the registers back.

Tried and dropped, because the gain was within the noise or below zero: `inc` and `dec` (a byte shorter, calls got slower), no padding between functions (3% smaller, but `fib` and `trees` got 6 to 10% slower), and calls for a list that must grow that keep all registers (larger, not faster).

`kravo build --small` packs the file and unpacks it into memory at start, with a format of our own ([NATIVE.md](NATIVE.md#small-files)). A start takes 45 ms instead of 1 ms for `kravo`, 3 ms for `apps/todo.kv`.

**Open:** whether Android lets a program run code that it unpacked. Only a phone can tell. Where it is not allowed, the program says so and to build without `--small`. Copies of functions that turned out equal are only 1% of `kravo`, so merging them can wait ([ideas](#ideas-from-other-tools)).

**Done when** `kravo` is under 1 MB (it is with `--small`) and "hello" under 5 KB.

### G9. Projects and packages *(done, 1 January 2027)*

- `kravo.toml` names the packages of a project, from a folder or a Git address with a version, and `kravo get` fetches them (`cli/get.kv`). `kravo.lock` holds their SHA-256. Without a network, everything already fetched works, and all projects share what was fetched. `compiler/packages.kv` finds the files, so both builds and the small VM do the same.
- A project names steps in other languages, with their input and output files (`cli/steps.kv`). They run with `--allow-steps`, and only when something changed.
- `examples/packages/` has two projects that share a package, one of them with a step.
- **Later:** a place where packages can be found by name.

### G10. `.gec` version 4 *(measured and dropped, 1 January 2027)*

- The idea: one part per file with its own hash, so that a changed file replaces one part and a program loads only what it needs; and 32-bit tables.
- Measured with `kravo` itself, the largest program there is (2.4 MB of bytecode from 1.8 MB in 60 files): all of it is made in 179 ms, and read and checked in less than 50. A program of 100 KB takes 7 and 4 ms. So parts could save a tenth of a second where somebody changes a file of a very large program, and nobody starts such a program from a `.gec` file.
- Large programs already have what the step is about: the quick build keeps each file by its hash ([G3](#gec-from-source-to-program-in-no-time)), and takes a program with more than 65,535 constants.
- Version 3 stays the format. `vm/gec.kv` and `vm/verify.kv` refuse damaged files, which `tests/random.kv --only broken` tries in CI.

## Ideas from other tools

Collected on 31 December 2026 for the time after G10. The numbers are those of the projects, not checked here. Each needs a measurement first, and is dropped if it brings nothing.

| Idea | From | For Kravo |
|---|---|---|
| Say why something is built again | [Ninja](https://chromium.googlesource.com/chromium/src/+/HEAD/build/docs/debugging_slow_builds.md), `-d explain` | done: `kravo build --quick --why` |
| Prove that kept results are right | [Go](https://go.dev/src/cmd/go/internal/cache/cache.go), `GODEBUG=gocacheverify=1`: builds again and compares bit for bit | done: `kravo build --quick --check` |
| A limit for what is kept, the longest unused goes first | [ccache](https://ccache.dev/manual/4.6.html), 5 GB | done: 2 GB each for programs and parts, or `KRAVO_CACHE_MB` |
| Merge functions with equal code | [gold](https://research.google/pubs/safe-icf-pointer-safe-and-unwinding-aware-identical-code-folding-in-gold/): 6% on Google's programs | 1% in `kravo`; more where a function has copies for several types. A trace must still name the right function |
| Move repeated rows of instructions into functions of their own | [Uber](https://www.uber.com/blog/how-uber-deals-with-large-ios-app-size/), with LLVM: 17 to 23% of its apps | on cold code only, since each use costs a call |
| Put functions that call each other side by side | [BOLT](https://arxiv.org/abs/1807.06735): up to 7% for programs of a data center | order by the calls we know when building, without a trial run; would also fix the 6% that come and go with the place of a loop |
| Short codes for frequent pieces of text, each text readable alone | [FSST](https://www.vldb.org/pvldb/vol13/p2649-boncz.pdf): half the size at 1 to 3 cycles per byte | done for a compiler's own texts; next, the constant texts of large programs |
| Replace one function in the finished file | [Zig](https://ziglang.org/devlog/2026/) | today whole files are replaced, in 13 ms; only worth it for files of more than 10,000 lines |

# Fast, small and dynamic

The owner's wish of 31 December 2026: faster than Python, memory safe, little memory, nearly no CPU, and a truly dynamic language. [RESEARCH.md](RESEARCH.md) has what was read and measured for it.

## The goal, in numbers

| | Now | Goal |
|---|---:|---:|
| Best build against Python 3.13, average of 24 programs | 16x to 17x | 25x |
| the one with the smallest lead | 1.8x to 2.9x (`text_ops`) | 4x |
| Quick build, average | 6.2x to 6.8x (5.6x before S1) | 10x |
| the one with the smallest lead | 1.3x to 1.7x (`text_ops`) | 3x |
| Memory against Python, Node and Ruby, seven kinds of values | least in all seven, in both builds | stays so |
| Quick build against the best build | the same, but for maps with fixed names: 63 MB and 47 | at most 1.35 times as much |
| Longest pause with 100,000 maps alive | 1.5 ms on a PC, not measured on a phone | 4 ms on a phone |
| CPU while waiting | 0% | 0% |

**Bytecode stays**, but as the step between the parser and machine code, for `.gec` files and for the small VM. It is not how a program normally runs, and will not be ([why](RESEARCH.md#is-bytecode-still-the-best)).

## Steps

### O1. One build *(done 1 January 2027)*

The owner's wish: Kravo is there to be fast, so nobody should have to choose between a quick version and the best one, or know that there are two.

1. *(done)* No `--quick` in the help, the README and `SPEC.md`. It stays as a switch for the tests of Kravo itself ([NATIVE.md](NATIVE.md#the-quick-build)).
2. *(done)* `kravo run` takes the best build at once for programs up to 20 KB with their files (8 KB before). A larger one starts at once, and its best build is made in the background from the first start, not from the second. It waits for a second without another start, so somebody who changes and tries all the time does not pay for it.
3. *(done)* The best build is never slower than the other one. `fannkuch` was; the reason is gone ([H1](#h1-hard-benchmarks-done-1-january-2027)). In the 25 programs of `benchmarks/suite` it is 1.15 to 6 times as fast (least CPU time of 15 runs, x86-64), in the 3 hard ones 2.2 to 4.7 times.
4. *(done)* Both take the same programs. The best build now knows an imported file as a value (`x = lib`, `lib.keys()`) and calls a name of a file that is set more than once. One thing is left that only `kit/` can do: a model inside a function whose defaults are worked out there. `kravo build` then takes that code and says so. The small VM let a program change the names of an imported file; now all three give the same error.
5. *(done, another way)* The step was: keep what was made of each function, so that a change costs only the functions it touches. Measured first, and it is not worth it. A store helps from the second build on, and only programs of Kravo's own size need it (1.3 MB, 4.7 s). What people write is small, and there the best build was fast already:

   | Source, with its files | Best build | Other way, first time | Other way, after a change |
   |---|---:|---:|---:|
   | 34 KB (`apps/todo.kv`) | 30 ms | 35 ms | 5 ms |
   | 87 KB (`tests/cli.kv`) | 170 ms | 47 ms | 17 ms |

   So the best build itself got faster, which helps the first start too. Finding the kinds of values grew faster than the program: each change sent every function that reads it through again at once. Now it works in rounds and a function sees several changes together, which halves that part. With the shorter comparison of texts `kravo` builds itself in 4.2 s, not 4.9. And `kravo run` takes the best build at once up to 40 KB, not 20.
6. *(decided)* `kit/quick.kv` stays inside for now: a program of 87 KB starts three to ten times sooner with it. It can go when 100 KB build in 100 ms. What is in the way, in order: the collector (a third of the time in large builds), the optimizer, the machine code.

**Done** on 1 January 2027: each program that one way takes is taken by the other, no program is slower in the best build, and step 5 has its numbers. Left for later: `kravo` needs 550 MB to build itself, with 180 MB alive at most. Making the machine code of each function as soon as it is finished would halve that.

### S1. No slow programs in the quick build

**Done so far (1 January 2027).** Time of the quick build against before, medians of 100 runs in turns: `closures` 0.56, `text_build` 0.70, `map_ops` 0.71, `map_churn` 0.80, `text_ops` 0.85, `gc_churn` 0.87, `log_scan` 0.91; all 25 programs together 0.92, the best build 0.98 (within the noise). No program became slower. What did it: a function with one parameter is called directly by `map` and `filter`, the runtime remembers the key it found last, arguments with names are put in order while compiling, short texts are compared and written by word, and `x % n` with a known `n` needs no division.

What is left, one after the other:

1. **Measure fairly** *(done)*. The programs take 1 to 10 ms, and Kravo's start counted while Python's did not. Now `benchmarks/versus/suite.py` repeats the work of each program for 60 ms in one process, in both languages. All averages went up: the best build from 11x to about 16x, the quick one from 5x to 6.5x. So the goals above went up too. Single numbers still differ by a quarter from run to run on a shared machine. Count instructions when a step is small.
2. **Keep room.** *(done for now)* The ARM64 file is the larger one and has 15 KB left under the limit in CI; look at both before a push. The compiler made a function once more whenever a call gave it other kinds of values: 268 KB of `kravo`. Large functions now share a copy when a value may only also be `none`, something else or left out ([how](NATIVE.md#how-many-copies-of-a-function)). That took 44 KB away, makes every program smaller that has such calls, and `kravo` builds itself 5% faster; the speed of the programs did not change.
3. **Texts:** `split`, `find`, `replace` and `join` in `native/rt/text.kv` and `list.kv`. This is where `text_ops` (1.3x to 1.7x) and `log_scan` (2.3x) spend their time, in both builds.
   *(begun)* 27 steps that programs use all day were measured with 100,000 and with 400,000 elements, to find what becomes slow when there is much of it. One was: `remove(0)`, as in a queue, moved all the rest. 100,000 of them took 12 s and now take 1 ms (Python: 0.75 s). Comparing a value of any kind with a text also goes a shorter way now, which makes the compiler up to 14% faster. The next ones, against Python: `join` 0.8x to 1.0x, `replace` and `split` about 1.3x, a number from a text with a point 1.4x.
4. **Maps:** `map_ops` is at 2.9x, `map_churn` at 2.9x to 3.4x.
5. **`sort` with a function** *(done)*: `people.sort(when(p): return p.age end)`.
6. **Smaller code:** it is 4.5 times as large as its source. Half of that also makes large programs faster to write.

**Closed on 1 January 2027.** Against Python 3.13, the 24 programs of the suite: 15.2x as fast on average, 6.0x with the quick build, which now only programs of more than 40 KB meet, at their first start. In the best build one is under 3x: `text_ops` with 1.9x, whose time is spread over twenty functions of the runtime. In the quick build `text_ops` (1.7x), `log_scan` (2.4x) and `map_ops` (2.8x) are. More would be work for a benchmark's sake.

### H1. Hard benchmarks *(done 1 January 2027)*

The owner's wish: a true benchmark, on GitHub, with programs that others use too, and as fast as Rust where that is possible. The programs of `benchmarks/suite` were written here and are easy. `benchmarks/hard` has the same steps in Kravo, Rust, Go, JavaScript and Python, and GitHub measures them on x86-64 and ARM64 ([`benchmarks.yml`](../.github/workflows/benchmarks.yml)).

The 13 programs, each written here in Kravo, Rust, Go, JavaScript and Python with the same steps:

| Program | What is hard about it |
|---|---|
| `fannkuch`, `spectral_norm`, `mandelbrot`, `pi_digits` | loops over whole numbers, fractions and divisions |
| `binary_trees`, `circles` (which points of a net reach each other and back) | many small values, lists of lists |
| `k_nucleotide`, `reverse_complement`, `word_count`, `json_text` (a parser) | texts and maps |
| `messages` (a small operating system), `collisions` (airplanes), `number_puzzle` | calls that change their function, programs as people write them |

The first seven names are those of the [Benchmarks Game](https://en.wikipedia.org/wiki/The_Computer_Language_Benchmarks_Game). `messages`, `circles`, `number_puzzle` and `collisions` stand for `richards`, `havlak`, `deltablue` and `cd` of [Are We Fast Yet](https://stefan-marr.de/papers/dls-marr-et-al-cross-language-compiler-benchmarking-are-we-fast-yet/): the same kinds of work, but our own programs, and short enough to be read. A server and the [Bridge](#bridge-every-language-in-one-program) have tests of their own; a comparison of them would measure the other language's library.

What they found, and what every program has from it now:

- `fannkuch`: 0.86 s, now 0.27 to 0.33 s. A number that comes from outside may be whole or not, and the best build called the runtime each time such a number was compared or named a place in a list. In a loop, small whole numbers now need no call.
- `spectral_norm`: 0.19 s, now 0.09 s. `a / b` of two whole numbers can be whole or not, so each step after it asked again which one it was. Now up to eight steps after a division are compiled once for each.
- `pi_digits`: 0.45 s, now 0.16 to 0.20 s, and `number_puzzle` 0.25 s, now 0.16 s. `math.floor(a / b)` with `a % b` beside it divided three times; once is enough. This is how every program takes a number apart.
- While testing that: `math.floor`, `ceil` and `round` changed a whole number above 2^53. Now it stays as it is, in all ways of running.

On this machine (best build, x86-64, 1 January 2027) against Rust `-O3`: `binary_trees` 1.8 times faster, `word_count`, `json_text` and `mandelbrot` 1.1 times slower, six others 1.4 to 1.8 times. More than twice as slow, and why:

- `reverse_complement` (4.4 times): Rust keeps letters as numbers, Kravo as texts of one letter, 8 bytes each in a list. Packed lists ([H2](#h2-as-fast-as-rust-in-loops-over-numbers-for-after-060), 2) are for that.
- `k_nucleotide` (2.4 times): each piece of the long text is a new text; in Rust it points into the old one.
- `collisions` (2.3 times): reading two numbers of a model through a list of lists asks each time which kind they have.

**What is possible.** Rust knows every kind when it compiles; a dynamic language must find out. So *faster than Rust everywhere* is not a goal that can be reached honestly. Faster where memory is asked for and given back all the time is possible, and so is at most twice as slow in most others.

**No work for a benchmark's sake.** The owner said on 1 January 2027: real improvements, not numbers. These programs are there to find what is slow for everybody, as `fannkuch` did, and to notice when something gets slower. Nothing goes into the compiler that only helps one of them.

**Done:** all 13 run on GitHub and print the same in five languages; a program that is more than twice as slow as Rust says why, above.

### A1. Apps for Android

The owner's wish of 1 January 2027: an app to install on the phone, made on GitHub, and everything original. `android/apk.kv` makes an APK from a Kravo program and web pages, without the Android SDK, Gradle or Java: binary XML, resources, DEX, ZIP and the signatures v2 and v3 are written here ([ANDROID.md](ANDROID.md)).

1. The page asks, the Kravo program answers; pictures are kept in the app. *(done)*
2. A reminder each day, the camera, and the choice of a picture or a file. *(done; an emulator with Android 17 tests it on GitHub)*
3. The drawing diary itself, **Drawnday**, in a repository of its own that builds with the Kravo of this one. *(written and tried in a browser the size of a phone: 361 KB for both kinds of processor. Its repository is next.)*
4. On a real phone, by the owner.

**Done when** the app of step 3 runs on the owner's phone.

### H2. As fast as Rust in loops over numbers *(for after 0.6.0)*

The owner asked on 1 January 2027 what it would take to beat Rust. On GitHub that day Kravo was 2.3 to 2.7 times as fast in `binary_trees`, and Rust 1.5 to 1.9 times as fast in `fannkuch` and `spectral_norm`. There is no single trick. Rust does less work in such loops, so Kravo must do less too. In this order, each measured first and dropped if it brings nothing:

1. **Tests before the loop, not in it:** that an index is inside its list, and that a whole number still fits, where the loop proves it.
2. **Packed lists:** a list of bytes takes 1 byte for each and not 8, a list of floats lies in one piece.
3. **Several numbers in one instruction** (SSE2 and NEON, which every x86-64 and ARM64 has), for loops over packed lists. In the compiler, never by hand for one program.
4. **What a run has shown:** `kravo run` builds large programs a second time in the background anyway; that build could know which kinds and branches really came up.
5. **Rules that are found, not written** (superoptimization): a Kravo program tries all short sequences of instructions, keeps those that do the same as what the compiler writes today but faster, and proves that they are the same. What it finds goes into the compiler as rules, so a user pays nothing for the search.
6. **Many forms at the same time** (e-graphs): keep all equal forms of an expression and choose the cheapest at the end, instead of one change after the other. Only if 5 finds rules that stand in each other's way.

The owner's idea for 5 and 6, also on 1 January 2027: tools of our own, with what is new, and not a copy of what Rust uses. Read the published work on both before the first line, and compare with it.

**Done when** the loops of `benchmarks/hard` take at most 1.2 times as long as in Rust, and programs with many small values stay ahead of it. Faster *everywhere* is not a goal: Rust may use the same steps.

### S2. Kinds known per block *(counted and dropped, 1 January 2027)*

- The idea: where the best build cannot tell the kind of a value for a whole function, keep up to two versions of a block, so that a kind is tested once and not each time ([Static Basic Block Versioning](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ECOOP.2024.28)).
- Counted in the 25 programs of `benchmarks/suite` and the 6 of `apps/`: with 3 instructions for each test, they are less than 1% of all instructions in 29 programs, 9% in `trees` and 13% in `dispatch_poly`, where the kinds really change. The average is 1%; the limit for this step was 5%. The compiler knows nearly all kinds already.

### M1. Records in the quick build *(done 1 January 2027)*

- A map from `{...}` with 1 to 8 names took 109 bytes there and 47 in the best build. Now it is stored as in the best build, its names only once for all such maps, and one that gets or loses a name becomes an ordinary map in the same place. Nothing that a program can print shows the difference (`tests/programs/maps_that_get_names.kv`).
- A million maps with three names: **63 MB instead of 109**, and programs that make or read many maps are up to a quarter faster.
- The goal was 62 MB, 1.3 times the best build; it is 1.34 times. Such a map keeps room for the five words that an ordinary map needs, and one word less for everybody would not pay for the work.

### M3. Free at once what nobody needs any more *(counted and decided, 1 January 2027)*

The owner asked on 1 January 2027 for memory to be given back as in Rust, which knows when it compiles who owns a value. Counted first, with a compiler that followed every value through the 31 programs of `benchmarks/suite` and `apps/`:

- Much memory never leaves the function that asks for it: 67% of all bytes in `text_ops`, 65% in `tickets`, nearly all in `gc_churn` and `map_ops`.
- But to collect it costs almost nothing, 0 to 4% of a program's instructions. Most of these programs never filled the 4 MB after which the first collection came. So giving values back one by one could save neither a quarter of the time nor of the memory, and each proof would be a place for a mistake.
- What did cost was those 4 MB: every new value came from memory that was not in the cache. **Now the first collection comes after 512 KB**, and the limit grows quickly while a program fills its memory.

| Program | Time | Memory before | Now |
|---|---:|---:|---:|
| `gc_churn` | -33% | 4,108 KB | 520 KB |
| `trees` | -27% | 3,840 KB | 792 KB |
| `closures` | -24% | 4,104 KB | 512 KB |
| `text_ops` | -18% | 4,096 KB | 512 KB |
| `text_build` | -16% | 4,236 KB | 2,336 KB |
| `map_ops`, `json_records` | -13% | 4,376 and 4,100 KB | 780 and 644 KB |
| all 25 programs | -6% | | |

Medians of 25 runs in turns on x86-64. `tickets` and `gc_large_live`, which keep what they make, take 0.1 ms longer. A program with much live data works as before.

### N1. HTTPS and ZIP files *(done, 1 January 2027)*

- `use sys.net` with `--allow-net`: `fetch`, `serve`, `connect`, `listen`. The runtime has only sockets (`native/rt/net.kv`); names, HTTP, TLS 1.3, certificates and ciphers are Kravo programs in `lib/`, so the best build, the quick one and the small VM run the same code.
- `use zip` reads and writes, with Deflate in both directions. 246 files of 4 MB come out in 72 ms, the same as with `unzip`; what it packs is 1% larger than what `zip` makes.
- **Checked:** the ciphers and signatures with the values in their documents and, for about 190 random cases, against OpenSSL. 11 pages and files from 11 servers have the hash that `curl` gets. Of 19 servers with OpenSSL, 7 good ones are accepted, and 12 are refused for the right reason: another name, too old, a stranger, for another use, signed by who may not sign, TLS 1.2. Of 27 connections with one changed byte or a cut end, none gave a page. 4,000 damaged ZIP files gave an error or the right content.
- **Not checked:** nobody from outside has looked at the TLS code. The owner decides with this in mind whether it is in a release. Certificates that were called back are not noticed.
- **Later:** lists of bytes with 1 byte for each instead of 8, keys that a quantum computer cannot break (ML-KEM), TLS for servers.

### M2. Short pauses *(when app screens need it)*

- Measure on a phone first. Then mark in small steps between the work of the program. Hidden pauses are ruled out, and so is a second thread: it would cost CPU while nothing happens.

### D1. Look into a model *(done)*

- `p[name]`, `p[name] = v`, `for each name in p`, `name in p`, `p.has(name)` and `p.keys()` work on a model with the words of a map, and `f = p.go` is the method as a function that remembers `p`. `SPEC.md` (section 5) has the rules, `tests/programs/look_into_a_model.kv` and `methods_as_values.kv` the tests.
- The names of a model stay fixed: `p.z = 1` is an error with its line.
- Programs that use none of it kept their speed: over the 25 programs of `benchmarks/suite`, medians of 120 runs, 0.999 of the time before in the best build and 1.000 in the quick one.

### D2. Own models with `+`, `<` and `print` *(the owner decides about the words)*

- A method with a spoken name that the sign calls: `when plus(other)`, `when is_less_than(other)`, `when as_text()`. Without such a method the sign is an error, as today. Never a conversion that nobody asked for.

### D3. Counting without an end *(done)*

- `for each i in range(3000000)` counts without making a list, so it has no limit. `range` as a value is a list, and keeps its 1,000,000.

### D4. Run a text as code *(the owner decides whether at all)*

- The small VM is there, but not in a finished program. It would need a permission of its own, such as `--allow-code`, and get neither files nor programs without theirs. The VM can already limit how many steps such a text may take (`--fuel`).

## The order

G1 to G8, B1, D1 and D3 are done, and steps 1 to 9 of Part 1, but for the release. From here, one after the other:

| | Step | Why here | Finished when |
|---:|---|---|---|
| 1 | [O1](#o1-one-build-done-1-january-2027) | *(done)* nobody should have to choose between two builds | both ways take the same programs, and the best build is never slower |
| 2 | [S1](#s1-no-slow-programs-in-the-quick-build), parts 1 to 6 | *(closed)* the quick build is what people meet first in large programs | no program under 3 times as fast as Python; four are left, see there |
| 3 | [B2](#b2-at-the-same-time-done-1-january-2027) | *(done)* all cores for a program's own work | `at the same time` works, and four cores halve the time at least |
| 4 | [M3](#m3-free-at-once-what-nobody-needs-any-more-counted-and-decided-1-january-2027) | *(decided)* less memory without giving up speed | an eighth of the memory for programs with much garbage, and a quarter less time |
| 5 | [G9](#g9-projects-and-packages-done-1-january-2027) | *(done)* projects and packages, before others use Kravo | two projects share a package |
| 6 | [N1](#n1-https-and-zip-files-done-1-january-2027) | *(done)* programs of daily life, and the comparison below | a ZIP file comes over HTTPS, unchanged |
| 7 | [S2](#s2-kinds-known-per-block-counted-and-dropped-1-january-2027) | *(dropped)* the tests it would save are 1% of the work | counted first, then done or dropped |
| 8 | [B3](#b3-translate-done-1-january-2027) *(done)*, then [G10](#g10-gec-version-4-measured-and-dropped-1-january-2027) *(dropped)* | nothing waits for them | every program here prints the same after it |
| 9 | [10](#10-windows) *(done)* | the same program, one more system | all tests pass on Windows in CI |
| 10 | [11](#11-the-browser) *(done)* | nothing above needs it | the playground runs without the files of release 0.5.0 |
| 11 | [M1](#m1-records-in-the-quick-build-done-1-january-2027) | *(done)* the last place where the quick build took much more memory | 1.34 times the best build; the goal was 1.3 |
| 12 | [H1](#h1-hard-benchmarks-done-1-january-2027) | *(done)* they find what is slow for everybody; not a goal of their own | 12 programs on GitHub, the same output in all languages |
| 13 | [A1](#a1-apps-for-android) | the owner's wish: a drawing diary on the phone, made with Kravo alone | GitHub makes an app that Android's own tools accept and an emulator runs |
| 14 | [0](#0-on-a-phone), by the owner | the phone comes first, so nothing is released without it | all tests pass in Termux |
| **0.6.0** | [9](#9-release-060-for-the-owner), by the owner | the whole plan in one release | the owner merges the pull request |
| the owner | D2, D4, the [name](#q31-design-position) for the kind of language | need a decision; without one they are not in 0.6.0 | |

**From 0.7.0 on** each release is one large thing: a refactoring of a whole part, or a major improvement. Candidates are app screens with [M2](#m2-short-pauses-when-app-screens-need-it), Android apps, and the rest of [Part 2](#part-2-the-language). Before one begins, its steps and the test that ends it are written down here.

After each step: all tests on GitHub, then this page. `main` changes only with a release.

What was measured and brought nothing is in [RESEARCH.md](RESEARCH.md), so that nobody tries it twice.

**A yardstick from outside:** BloodMC, a Minecraft launcher written in Blood without a window. Its author claims 0% CPU, 1.4 MB of memory and 1.5 MB on disk. A Kravo program that starts another one and waits uses 0% CPU, 164 KB of memory and a 46 KB file. HTTPS and ZIP files, which it would need for a real comparison, are in the library now ([N1](#n1-https-and-zip-files-done-1-january-2027)).

---

# Part 2: The language

What Kravo should become. These sections say what is wanted, not what exists. Where they disagree with Part 1, Part 1 wins.

## Direction

1. **Mobile-first, not Android-only.** Android is the primary development and validation environment because the project is already developed from an ARM64 Android phone using Termux. Windows, Linux, Android, WebAssembly/browser, and practical ARM devices are first-class targets. Apple platforms are explicitly outside the product's supported-target commitment; do not spend roadmap effort on iOS/macOS application SDKs.
2. **Phone-only development is a product requirement.** A developer must be able to create, edit, test, debug, build, package, and manage a real project using only an Android phone. Desktop access may improve convenience but must not be required for the ordinary workflow.
3. **Kravo is a language plus platform.** The ambition is a practical, dynamic, approachable systems-and-application language combining Python-like speed of expression with safety, predictable performance, and tooling. It is not a promise to replace every other language in every workload.
4. **Integrations are a core feature.** Kravo should interoperate with existing ecosystems rather than require developers to rewrite everything: Python/PyPI, .NET (C#/F#/CLR), C ABI, Java/Kotlin Android APIs, JavaScript/TypeScript and Web APIs, native system libraries, assembly/machine-level interfaces, databases, cloud services, and sandboxed plugins.
5. **UI and rendering are independent platform layers.** A first-class declarative, reactive, retained UI framework and portable renderer are required for polished native applications. They must not be placed inside the compiler's zero-dependency core.
6. **Self-reliant.** Compiler, runtime, standard library and tools are written in the language itself and build themselves ([Part 1](#part-1-kravo-builds-itself)).
7. **Own the language paradigm.** Kravo must not be defined as an object-oriented language or as a functional-language clone. Design an original, coherent programming model that supports dynamic, direct expression while retaining explicit safety, concurrency, and low-level escape hatches. Do not prematurely force a paradigm label before its semantics are specified and tested.
8. **Read and interoperate broadly.** Kravo should be able to parse, inspect, call, embed, or exchange data with other languages and formats through explicit adapters. Assembly and machine-code access are advanced backend capabilities, not a shortcut around verification or a requirement for ordinary users.
9. **Measure claims.** Performance, “better than GPUI,” broad device support, and ecosystem compatibility are goals to prove with reproducible benchmarks and real-device tests—not marketing claims made in advance.

### Names

- **Kravo** — language and ecosystem.
- **Kravo Language** — syntax, compiler, type/effect/capability model.
- **Kravo Runtime** — native execution, GC, small VM and verifier.
- **Kravo SDK** — application and integration APIs.
- **Kravo UI** — declarative/reactive interface framework.
- **Kravo Render** — portable 2D rendering and text pipeline.
- **Kravo Pocket** — first Android reference application and phone-based development companion.
- **Kravo Studio** — later full development environment.
- **Kravo Package** — package manager and registry.
- **Kravo Bridge** — foreign-language and system interoperability.
- **`.kv` / `.gec`** — source and bytecode files. The older `.kr` and `.krc` stay readable.

# 1. Project Vision

Kravo is a general-purpose programming language with its own tools. Its compiler is written in Kravo and builds itself; the rest follows in Part 1.

The goal is not simply to create another programming language or a wrapper around an existing language.

Kravo should eventually become a language that can be used to build actual software, including:

- Command-line applications.
- Desktop applications.
- Android applications.
- System utilities.
- Developer tools.
- Automation scripts.
- Web applications and services.
- Libraries and reusable packages.
- Games and interactive applications.
- Development environments.
- Experimental programming tools.

The long-term goal is to provide a coherent development environment where developers can write, test, debug, build, package, and distribute software without assembling an unnecessarily complicated collection of external tools.

Kravo should remain:

- Lightweight.
- Understandable.
- Predictable.
- Portable.
- Secure by default.
- Easy to learn.
- Practical for real-world development.
- Capable of scaling to advanced applications.
- Open to experimentation and new programming concepts.

The project should not sacrifice its original simplicity just to compete with established programming languages.

Its identity should come from combining useful ideas into a consistent language and ecosystem.

## Main objectives

1. Develop a stable and understandable programming language.
2. Improve the compiler, runtime, and internal architecture.
3. Build a complete command-line development toolchain.
4. Support real desktop and Android software development.
5. Develop an official IDE or development environment.
6. Research useful ideas from existing open-source languages.
7. Introduce original language features where they provide meaningful benefits.
8. Build a reliable standard library.
9. Establish a package and dependency ecosystem.
10. Integrate with existing Python and PyPI packages.
11. Make Kravo capable of compiling and distributing real applications.
12. Progressively make Kravo capable of developing and maintaining its own ecosystem.
13. Preserve the self-hosted compiler and bootstrap guarantees.
14. Maintain excellent performance without making the language unnecessarily difficult to use.

# 4. Language Design Philosophy

Kravo should have a recognizable identity. Its design should prioritize practical programming rather than theoretical complexity.

## 4.1 Readability

Code should be understandable without requiring extensive knowledge of compiler internals or complicated syntax.

Prefer:

- Clear names.
- Explicit behavior.
- Simple control flow.
- Predictable expressions.
- Useful diagnostics.
- Consistent syntax.

Avoid:

- Excessively symbolic syntax.
- Deeply nested abstractions.
- Unnecessary language keywords.
- Hidden behavior.
- Features that require extensive documentation to understand.

## 4.2 Explicitness

Developers should be able to understand what their code does and what resources it requires. Capabilities, dependencies, errors, and side effects should be visible where practical.

## 4.3 Progressive complexity

Beginners should be able to write simple programs. Advanced developers should have access to more powerful features without forcing those features into every program.

## 4.4 Practical performance

The language should provide good performance through:

- Native code from Kravo's own compiler.
- Types worked out by the compiler, so numbers and lists are not wrapped.
- Fewer allocations and shorter collector pauses.
- Small files that start quickly.

Performance improvements should be measurable.

## 4.5 Predictability

Developers should understand:

- How values are evaluated.
- How errors propagate.
- How memory is managed.
- How capabilities are resolved.
- How programs are compiled.
- How applications are packaged.

# 5. Making Kravo Distinctive

Kravo should have a clear identity instead of merely reproducing Go, Zig, or another language.

## 5.1 Capability-first development

Capabilities (`needs`, `fails`, `provide`, `kravo map --caps`, `kravo map --diff`) are already a defining trait of Kravo.

Potential next improvements:

- Inter-procedural capability tracking across modules and bundled files.
- Optional runtime capability masks per call.
- Capability visualization and explanations (`kravo explain capability`).
- Capability-aware packages and plugin permissions.

## 5.2 Readable contracts

Explore a contract system that allows developers to describe expected program behavior without complicating ordinary code:

- Preconditions (`expect`) and postconditions (`promise`).
- Invariants and resource requirements.
- Clear contract failure diagnostics.

## 5.3 Reproducible builds

Build outputs should remain deterministic. The compiler already builds itself to the same file every time. That is the base for:

- Cross-module incremental build caching.
- Dependency integrity verification and lockfiles.
- Reproducible package and application creation (including APKs).
- Compiler version tracking.

## 5.4 Portable runtime

One language for several systems, each with its own thin layer under the runtime:

- Linux and Android/Termux on ARM64 and x86-64 (work).
- Android APK/AAB and desktop applications (sections 11, 12 and D).

## 5.5 Progressive optimization

The same program, without changes:

- `kravo repl` and `kravo run` while you write it.
- `kravo build` for one file that runs on its own.
- Later: a compiler that uses measurements from real runs.

## 5.6 Integrated testing

Testing is built into the language and CLI:

- Built-in `test` blocks and `example` assertions.
- Stand-in test services (`provide {fs, clock}`).
- AST mutation testing (`kravo test --mutate`).
- Repeatable runs: a stand-in clock, files and random numbers, and shrinking of failing cases.
- Random programs, compared between native code and the VM.
- Future property-based tests and lightweight model checking.

# 8. Standard Library Development

A programming language cannot become practical without a useful standard library. Grow the standard library incrementally alongside real applications.

## Current implemented standard library

| Area | Status | Current surface |
|---|---|---|
| **Built-ins** | Built | `len`, `type_of`, `text`, `num`, `range`, `input` |
| **Core methods** | Built | `text` (`.len`, `.upper`, `.lower`, `.contains`, `.split`, `.trim`, `.replace`, `.starts_with`, `.ends_with`, `.slice`, `.code`, `.bytes`), `list` (`.add`, `.pop`, `.remove`, `.clear`, `.len`, `.get`, `.join`, `.reverse`, `.sort`, `.slice`, `.map`, `.filter`), `map` (`.len`, `.keys`, `.values`, `.has`, `.get`, `.remove`) |
| `math` | Built | `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round`, `min`, `max`, `pow` |
| `bit` | Built | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `json` | Built | `parse`, `stringify` (depth 64, cycle-safe, 16 MiB cap) |
| `sys` | Built | `args`, `time_ms`, `monotonic_ms`, `write`, `eprint`, `read_line`, `exit`, gated `env` (`--allow-env`) |
| `sys.fs` | Built | Gated `--allow-fs`: `read`, `write`, `replace`, `append`, `exists`, `list_dir`, `read_bytes`, `write_bytes`, `make_runnable` and more |
| `random` | Built | Seedable deterministic PRNG: `seed`, `int`, `float` |
| `web.dom` | Built | Browser/WASM bridge: `set_text`, `get_text`, `create`, `set_style`, `clear`, `alert`, `on_click` |

## Proposed standard library expansion

| Module | Purpose | Priority |
|---|---|---|
| `collections` | Sets, queues, deques, stacks, ordered helpers | Initial |
| `text` | Formatting, regex-lite/pattern matching, path-safe string helpers | Initial |
| `fs` / `path` | Path joining/normalization, mkdir, remove, stat, file metadata | Initial |
| `time` | Monotonic clocks, durations, sleep, ISO date/time formatting | Initial |
| `log` | Structured logging built on Kravo formatting | Initial |
| `testing` | Assertions, property generators, test fixtures | Initial |
| `process` | Running other programs: exit codes, output (capability-gated) | First; Part 1, step 1 |
| `net` / `http` | TCP/UDP sockets, HTTP client and lightweight server (capability-gated) | Medium |
| `sync` / `task` | Channels, mutexes, structured task execution and cancellation | Medium |
| `crypto` | SHA-256 (needed by the cache in Part 1, step 2), HMAC, secure random | Advanced |

## Design requirements

The standard library should:

- Have consistent naming and explicit error messages.
- Map cleanly to `needs` capability categories (`fs`, `io`, `clock`, `env`, `rand`, `dom`, plus future `net`/`proc`).
- Avoid unnecessary external dependencies.
- Work across supported platforms where practical.
- Ship with tested examples and documentation in `docs/SPEC.md`.

# 9. Python and PyPI Interoperability

## Core Objective

Kravo should eventually be able to access and use existing Python packages installed through `pip`.

Python has a massive ecosystem for data processing, automation, machine learning, scientific computing, image/audio processing, networking, web development, database access, mathematics, AI, and developer utilities. Kravo should not require developers to recreate every Python library before they can use its functionality.

## 9.1 What works

`use py` starts `python3` as its own process and exchanges JSON lines: calls, objects, exceptions and timeouts, behind `--allow-py` and `needs {py}` ([PYTHON.md](PYTHON.md)). A separate process keeps Kravo small, keeps a Python crash away from it, and works with any virtual environment and with Termux.

Python inside the Kravo process stays an option for later, as an add-on, if the process bridge proves too slow.

## 9.4 Package compatibility

Distinguish clearly between:

- **Pure Python packages**: First interoperability target.
- **Packages with native extensions**: Validate Python version, CPU architecture (ARM64 vs x86-64), ABI, and system shared libraries; report incompatibilities clearly.
- **Packages requiring system dependencies**: Detect and explain missing tools/libraries cleanly.
- **Unsupported packages**: Report package name, detected Python environment, compatibility problem, and suggested steps.

## 9.5 Python value interoperability

| Python | Kravo |
|---|---|
| `None` | `none` |
| `bool` | `bool` |
| `int` | `int` (checked 64-bit signed range; error or explicit handling on overflow) |
| `float` | `float` |
| `str` | `text` |
| `list` | `list` |
| `tuple` | `list` or sequence handle |
| `dict` | `map` (text keys) |
| `bytes` | Byte list / future `bytes` buffer |
| Python function | Callable wrapper |
| Python exception | Kravo runtime error |

Handle large integers, circular/recursive objects, mutable objects, iterators, and ownership explicitly without silent lossy conversions.

## 9.6 Python object handling

Investigate opaque foreign-object handles allowing Kravo to hold references to Python instances without copying entire object graphs (method calls, attribute read/write, passing back to Python, explicit/GC release, type inspection).

## 9.7 Python error handling

Convert Python exceptions into catchable Kravo runtime errors preserving exception type, message, traceback summary, and module/operation context. A Python exception never crashes the Kravo program.

## 9.8 Python package discovery

Support active virtual environments (`VIRTUAL_ENV`), `PATH` discovery, Termux `$PREFIX` locations, user site-packages, and explicit project configuration in `kravo.toml`. (`kravo doctor` already checks for `python3` and `pip3` on `PATH`.)

## 9.9 Python package installation

Keep installation explicit and auditable. Later investigate commands such as:

```bash
kravo py detect
kravo py list
kravo py install requests
kravo py check
kravo py doctor
```

Never silently run `pip install` behind the user's back.

## 9.10 Termux and Android compatibility

Account for Termux ARM64 realities:

- Termux Python vs desktop Linux wheels (`manylinux` wheels do not apply directly to Android/Bionic).
- Native extensions requiring `clang`/headers or Android-compatible Termux packages.
- Clearly distinguish pure Python compatibility, Termux-compatible packages, Android-native integration, and desktop-only packages.

## 9.11 Python security

Python code imported by Kravo must not silently bypass Kravo's sandbox (`--allow-fs`, `--allow-env`, `--allow-py`). Document filesystem, network, and subprocess risks clearly.

## 9.12 Next

1. Test on Termux ARM64, with common pure Python packages.
2. Packages with native code: say clearly which ones work where.
3. `kravo py detect`, `list` and `check`.

# 10. Complete Developer Toolchain

## 10.1 Commands

`kravo` has all of these.

| Command | What it does | Step |
|---|---|---|
| `new`, `init` | start a project | 1 |
| `build` | make an executable or a `.gec` file | 1 |
| `fmt`, `doc`, `clean`, `doctor`, `explain`, `guide` | format, write docs, clean up, find problems, explain | 1 |
| `run` | run a program | 2 |
| `test` | run `test` blocks and `example` lines; `--mutate` in step 5 | 3 |
| `check`, `map` | find mistakes; show signatures, permissions and what changed | 4 |
| `repl`, `dis`, `dump` | try things out; look inside | 5 |
| `add`, `remove`, `update`, `publish` | packages (section 14) | later |

## 10.2 Project configuration (`kravo.toml`)

`kravo new` and `kravo init` generate a minimal `kravo.toml`:

```toml
name = "my-app"
version = "0.1.0"
entry = "main.kv"
```

`kravo run`, `test`, `check`, `build` and `doc` read `entry`. Next: targets, declared capabilities and Python requirements. The manifest may ask for permissions but must never grant them; that stays with command-line flags.

## 10.3 Build system

- Rebuild only the parts of a program that changed.
- Fast builds while writing, smaller and faster ones for release.
- The same source gives the same file, also for packages.

# 11. Desktop Application Development

Kravo should eventually be capable of building real desktop software (editors, utilities, developer tools, system monitors, lightweight creative apps).

## Desktop development requirements

Research and implement behind a portable SDK layer:

- Window creation, application lifecycle, resizing.
- Event loop, keyboard, and mouse input.
- 2D/GPU rendering integration.
- File dialogs, clipboard, notifications, settings.
- Platform packaging.

## Evaluation criteria

Evaluate native platform APIs, SDL, GTK, Tauri, or lightweight custom rendering bridges strictly on binary size, Termux/Linux/Windows portability, performance, licensing, and integration complexity. Do not embed a massive framework inside the core compiler.

# 12. Android Application Development

Android support is a major long-term goal: building installable Android apps (`.apk` / `.aab`), not only Termux CLI binaries.

## Potential architecture

```text
Kravo Source (.kv)
      |
      v
Kravo Compiler
      |
      v
Android Native Library (libkravo_app.so, ARM64)
      |
      v
JNI / Native Bridge
      |
      v
Kotlin / Java Android Host
      |
      v
Android Application (APK / AAB)
```

The compiler writes ARM64 programs for Linux and Termux today. An app needs a shared library (`.so`) that Android loads, so `native/elf.kv` has to learn that form.

## Android milestones

1. Compile an app into a shared library for Android ARM64.
2. Load it from a minimal Kotlin/Java Android host via JNI.
3. Expose lifecycle, screen output, touch input, permissions, storage, and networking.
4. Package and test a reproducible APK on an actual Android device (and later investigate AAB).

## Python on Android

Termux Python is **not** available inside a separate sandboxed Android APK. Any Python interoperability inside packaged Android APKs must be evaluated separately (embedded distribution size, NDK ABI, APK permissions).

# 13. Kravo Studio and IDE

Provide a lightweight, focused development environment built on top of the official compiler rather than a separate parser/typechecker.

## Priority path: Language Server Protocol (LSP) first

Before building a custom GUI IDE:

1. Build an official Kravo LSP in Kravo, on `compiler/lexer.kv`, `compiler/parser.kv` and the checks of Part 1, step 4.
2. Support diagnostics, completion, hover (signature and `explain`), go-to-definition, document symbols (`map --sig`), and formatting (`cli/fmt.kv`).
3. Verify integration in VS Code, Neovim, and Termux-friendly editors.
4. Then build **Kravo Studio** (editor, integrated terminal, build/test runner, debugger with breakpoints/step/variable inspection) communicating with the LSP and compiler.

# 14. Package Manager and Ecosystem

## Goals

- `kravo.toml` dependency declarations and lockfiles.
- Local path dependencies first, followed by remote Git/registry packages.
- Content-addressed integrity verification (SHA-256).
- Capability-based package permissions (users can inspect `map --caps` / `map --diff` on dependency updates).
- Explicit co-existence with Python dependencies (`pip` / isolated environments) without forcing Python and Kravo packages into the same binary format.
- Never execute arbitrary untrusted code silently during package installation.

# 15. Plugin and Extension System

Allow extensions (linters, formatters, templates, build tools, runtime plugins) only after core extension boundaries stabilize:

- Prefer WebAssembly-sandboxed plugins or capability-restricted interfaces.
- Explicit filesystem, network, and process permissions.
- Resource caps (fuel and memory limits).
- Version compatibility and integrity verification.

# 16. Research and Open-Source Language Study

Continue disciplined study of reference languages (Zig, Go, Swift, Kotlin, Lua, Nim, Gleam, Python), compiler/runtime backends (LLVM, Cranelift, Wasmtime, WebAssembly, Tree-sitter), and developer tools (Ruff, Deno, Gradle, Android NDK, pip/PyPA).

For every researched feature:

1. Identify the original problem and study reference solutions.
2. Weigh advantages, disadvantages, and simpler Kravo-native alternatives.
3. Prototype and benchmark (`benchmarks/`, `tests/`).
4. Document the decision and implement only when there is a clear net benefit.

# 17. Advanced Language Features to Investigate

Candidates for incremental research (not automatic commitments):

- **Structured concurrency**: Simple task ownership, predictable cancellation, `parallel` / `race` / `timeout` semantics.
- **Property-based testing & lightweight model checking**: Build on the stand-ins and shrinking of `kravo test`.
- **Advanced contracts**: `expect` / `promise` preconditions/postconditions and `within N steps` bounds.
- **Metaprogramming**: Function-level `comptime` with step limits, `@derive`, controlled code generation.
- **Linear resources**: Explicit ownership transfer for file handles, locks, and sockets compatible with the ownership checks and `defer`.
- **Incremental compilation**: Module-level interface/body hash invalidation.
- **Safe extensibility**: Capability-masked sandboxing for plugins and third-party modules.

# 18. Security and Supply Chain

## Compiler & runtime security

- Our own compiler and runtime do the checks: bounds, overflow and types are checked, and a check is left out only when it is proven that it cannot fail. The `raw` operations exist only in `native/rt/`.
- `.gec` files are verified and their checksum compared before they run.
- Files, environment and Python need permission. Limits on memory and work are part of every run.
- Changed programs made by `test --mutate` run on stand-ins only.

## Supply chain & Python integration security

- Reproducible builds, SHA-256 verification, lockfiles, and capability diffs (`kravo map --diff`) on upgrades.
- Explicit Python environment visibility and opt-in package installation.
- Treat external Python packages as untrusted until authorized by user/project capabilities.

# Kravo: the platform

## A. Product architecture: Language → Runtime → Platform → Ecosystem

```text
                         KRAVO ECOSYSTEM
                                |
              +-----------------+------------------+
              |                 |                  |
         KRAVO LANGUAGE    KRAVO RUNTIME      KRAVO TOOLCHAIN
         syntax + checks   native + GC + VM   CLI + LSP + build
              |                 |                  |
              +-----------------+------------------+
                                |
                         KRAVO SDK / HOST
                                |
          +---------------------+-----------------------+
          |                     |                       |
       KRAVO UI             KRAVO BRIDGE            SYSTEM SDK
   state/layout/input     Python/C/JS/etc.        fs/net/process/db
          |                     |                       |
       KRAVO RENDER              +-----------+-----------+
   text/images/GPU/CPU                       |
          |                         APP / SERVICE TARGETS
   +------+------+------+            +------+------+------+
   |             |      |            |      |      |      |
 Android       Desktop Web/WASM     CLI   Android Desktop Web
 (primary)   Win/Linux/browser       |
   |
 Kravo Pocket — first reference app
```

**Layer boundaries**
- The compiler, its runtime and the `kravo` command stay small and need nothing from outside. User interface, Android, graphics and network code live outside them.
- What depends on the operating system stays in one place (`native/rt/sys.kv` today), so the rest does not know about Android, Windows or the browser.
- Platform layers, foreign runtimes, renderers and packages are libraries in Kravo, each in a folder of its own.
- The SDK puts these together. Nobody needs to know the inside of the compiler to write an app.
- Each new public function has a permission, tests and an example.

## B. Mobile-first development promise

A developer using only an Android phone should be able to:

1. Install Kravo Pocket and/or the Termux CLI.
2. Create a project from a template.
3. Edit `.kv` files with syntax highlighting, completion, diagnostics, formatting, and project navigation.
4. Add packages and integrations with a clear permissions review.
5. Run tests and the app in an on-device preview/runtime.
6. Build a native Android APK, with local ARM64 builds when the toolchain/device permits and reproducible remote CI builds as a fallback.
7. Install, launch, inspect logs, capture crash reports, and profile the app.
8. Commit and push through Git, open issues/PRs, and retrieve build artifacts without switching to a desktop.

**No desktop-only bottleneck:** project creation, code editing, debugging, package management, device testing, release configuration, and publishing must all have phone-usable workflows. Heavy builds may run remotely, but the user must be able to initiate, monitor, cancel, and download them from the phone.

**Android constraints to design around**
- Small screens, one-handed operation, keyboard/IME behavior, gesture navigation, split-screen, rotation, process death, background restrictions, battery/thermal limits, and unreliable networks.
- Termux is a development environment, not the same sandbox as a packaged APK. Do not assume Termux Python, filesystem paths, or permissions exist inside the installed application.
- Support offline editing, local diagnostics, cached dependencies, and queued builds where practical.
- Make remote CI an optional acceleration/fallback, not a hidden requirement for basic editing and testing.

## C. Kravo UI — declarative, reactive, retained, and mobile-native

The UI framework should take inspiration from GPUI, Flutter, Jetpack Compose, and SwiftUI without cloning their APIs or internal architecture. Its differentiator is a language-native, capability-aware, mobile-first application model with portable rendering and integrations.

**Required design principles**
- Declarative UI composition with predictable state ownership.
- Retained widget/node tree; update only invalidated nodes and affected layout/render regions.
- Reactive state/signals with explicit subscriptions and deterministic update scheduling.
- Composable components, slots, reusable themes, styles, and design tokens.
- Adaptive layouts for phone, tablet, foldable, desktop, and browser.
- Touch-first controls, gesture recognizers, keyboard/mouse/stylus support, focus and selection.
- Navigation stacks, deep links, state restoration, modal sheets, dialogs, tabs, and split views.
- Accessibility semantics, screen-reader labels, scalable text, contrast, reduced motion, and focus order as first-class APIs.
- Async tasks must never block the UI thread; lifecycle-aware cancellation and scheduling are required.
- UI code must remain testable without a physical display through deterministic layout/input/render test hosts.

**Framework subsystems**
1. `kravo-ui-core`: widget tree, component model, reactive state, events, focus, accessibility tree.
2. `kravo-layout`: constraints, flex, grid, intrinsic sizing, scrolling, virtualization, adaptive breakpoints.
3. `kravo-text`: shaping, bidi, font fallback, emoji, text selection, IME composition, accessibility text metrics.
4. `kravo-animation`: timeline, spring/easing curves, gesture-driven transitions, interruptible animations, reduced-motion policy.
5. `kravo-render`: display lists, clipping, layers, transforms, images, glyphs, batching, dirty regions.
6. `kravo-platform`: lifecycle, windows/surfaces, input, clipboard, file pickers, notifications, permissions.
7. `kravo-ui-test`: snapshot, interaction, accessibility, deterministic-clock and fake-platform testing.

**Rendering pipeline**
```text
Kravo app source
  -> component tree + reactive state
  -> layout / constraints / text measurement
  -> display list + dirty-region analysis
  -> render graph (layers, clips, images, glyphs, effects)
  -> GPU backend (OpenGL ES first; Vulkan where supported)
     or CPU fallback
  -> Android surface / desktop window / browser canvas
```

Start with a correct CPU renderer and a single practical accelerated backend. OpenGL ES is a pragmatic Android compatibility baseline; Vulkan can be added where device support and measured performance justify it. Keep renderer APIs backend-neutral. Never require Vulkan for the app to start. Add GPU device-loss recovery, context recreation, frame pacing, and memory budgets before claiming production readiness.

**Performance and UX budgets (initial targets, to be validated)**
- Target 60 FPS on supported mid-range devices; support 90/120 Hz when the device and workload allow.
- Aim for frame work within 16.67 ms at 60 Hz and 8.33 ms at 120 Hz; treat these as budgets, not universal guarantees.
- Input-to-visible-response target below 100 ms for ordinary interactions.
- Avoid full-tree rebuilds on state changes; virtualize long lists and recycle expensive image/text resources.
- No unbounded allocations in animation/frame loops; profile startup time, memory, thermal behavior, and battery use.
- Publish device-tier benchmarks with reproducible test scenes and disclose hardware/OS/build configuration.

**Scope control:** do not build a giant widget catalogue before the core is stable. First ship layout, text, scrolling, buttons, text fields, lists, navigation, images, dialogs/sheets, accessibility, and theming.

## D. Kravo SDK and native application model

The SDK must make it possible to write the application logic and UI in Kravo while using a thin native host only where platform integration requires it.

```text
Kravo application (.kv)
        |
        v
Kravo project manifest + dependency graph
        |
        v
Compiler
        |
        v
Kravo Runtime + Kravo UI
        |
        v
Platform adapter + FFI boundary
        |
        +--> Android host (Kotlin/Java adapter + NDK bridge)
        +--> Windows host
        +--> Linux host
        +--> WebAssembly/browser host
```

- Keep Kotlin/Java as a small Android lifecycle and platform adapter; business logic, application state, and most UI should be Kravo.
- Do not promise that every Android API is directly callable from day one. Provide a generated/curated Android API bridge, typed wrappers, permission declarations, and safe fallbacks.
- Provide native application packaging, signing configuration, versioning, assets, icons, permissions, deep links, and release-channel metadata.
- The Android target must support APK first. Add AAB/Play publishing after reproducible APK packaging, signing, and device validation are stable.
- Desktop application SDKs should target Windows and Linux first. Browser/WASM remains a distinct host. Apple application SDKs are not in scope.

## E. Kravo Bridge — broad integration strategy

The ecosystem must be useful on day one by connecting to mature libraries rather than rebuilding every capability.

### Integration tiers

| Tier | Integration | Proposed approach | Priority |
|---|---|---|---|
| 1 | Existing Python and PyPI | Process bridge (built); optional embedded runtime only after size/ABI/security evaluation | Highest |
| 1 | C ABI / system libraries | Explicit FFI declarations, generated bindings, safe wrappers, ownership rules | Highest |
| 1 | Android platform APIs | Kotlin/JNI adapter and generated typed API bindings | Highest for Android |
| 2 | Java/Kotlin libraries | Android/JVM bridge with typed conversions and lifecycle rules | High |
| 2 | JavaScript/TypeScript | Web host bridge, browser APIs, npm interop via a controlled adapter | High |
| 2 | HTTP, WebSocket, databases | Standard protocols and capability-gated clients | High |
| 3 | WebAssembly components/plugins | Sandboxed portable extension ABI with explicit capabilities and resource limits | Medium |
| 3 | Cloud/AI services | Generated API clients, auth providers, streaming, retries, observability | Medium |
| 3 | Native GPU/media/game libraries | Optional platform libraries that can be left out and tested fallback | Later |

### Python/PyPI plan

Preserve the original Python interoperability objective and expand it into a first-class bridge:
- Detect Python executable/version, virtual environments, site-packages, and Termux `$PREFIX` paths.
- Resolve installed modules without silently installing packages.
- Support calls, keyword arguments, primitive/list/map conversion, byte buffers, exceptions, and foreign-object handles.
- Provide streaming/async bridging without blocking the Kravo event loop.
- Preserve Python reference lifetimes safely and expose explicit close/release behavior.
- Keep the bridge a separate process (section 9.1). Evaluate embedded Python only as an optional adapter with explicit ABI, binary-size, GIL, packaging, and security costs.
- Test pure-Python packages first; native extension wheels require per-platform ABI validation and must be reported as unsupported when incompatible.
- For packaged Android apps, Termux's Python installation is not automatically available. Choose deliberately between bundled Python, app-private runtime provisioning, remote service calls, or an optional no-Python build.

### Integration safety contract

Every foreign integration must declare:
- Required capabilities (`net`, `fs`, `proc`, `env`, `camera`, `location`, `notifications`, etc.).
- Whether calls are synchronous, asynchronous, blocking, or callback-based.
- Data conversion and ownership/lifetime rules.
- Error and cancellation mapping.
- Supported platform/ABI/version matrix.
- Whether it runs in-process, in a subprocess, or in a sandbox.
- Package integrity and update policy.

No integration may bypass the `needs`/`fails` capability model or silently gain access to files, environment variables, processes, networks, credentials, or device sensors.

## F. Dynamic language experience with systems-grade discipline

The product goal is “Python-like iteration speed with strong engineering guarantees.” Keep the current readable language identity and improve its ability to scale.

Prioritize:
- Gradual, opt-in static type annotations and inference without making dynamic scripts cumbersome.
- Explicit ownership/borrowing analysis for foreign handles, files, sockets, GPU resources, and long-lived native objects.
- Structured concurrency, cancellation, timeouts, and clear task ownership.
- Typed interfaces for FFI and generated bindings.
- Capability/effect checking integrated with `needs`, `fails`, `provide`, and package metadata.
- Fast REPL, hot reload for development, good diagnostics, and deterministic builds.
- Native code and the small VM behave the same.
- A stable module/package model and cross-module incremental compilation.

Do not add features solely to imitate another language. Every feature must be justified by a concrete use case, teachability, compatibility, implementation cost, and test plan.

## G. Kravo Pocket — first Android reference application

**Kravo Pocket is the first flagship app built with the platform.** It is both a real developer utility and the proving ground for the Android SDK, UI framework, renderer, package manager, diagnostics, and phone-only workflow.

### Product purpose

A mobile-first development environment for creating and managing Kravo projects directly on Android. It should feel like a polished native Android application—not a desktop IDE squeezed onto a phone.

### Initial screens
1. **Home/dashboard:** recent projects, create/import, build status, quick actions, offline/online state.
2. **Project browser:** files, modules, assets, dependencies, search, Git status.
3. **Editor:** syntax highlighting, diagnostics, completion, symbol navigation, formatter, minimap optional, accessible selection, undo/redo.
4. **Mobile symbol keyboard:** optional row/panel for indentation, brackets, quotes, operators, common Kravo keywords; must not fight the Android IME.
5. **Run/test console:** streaming output, structured errors, test results, filters, copy/share logs.
6. **Build center:** local/remote build selection, target configuration, progress, artifact retrieval, signing status.
7. **Preview/device panel:** run app preview, rotate/responsive-size simulation, touch inspection, accessibility tree.
8. **Package/integration manager:** dependencies, versions, permissions, capability diff, install/update/remove.
9. **Diagnostics/profiler:** crash reports, runtime logs, frame time, memory, network requests, renderer/backend status.
10. **Settings:** theme, font size, editor behavior, build provider, Git identity, security and permissions.

### Mobile interaction rules
- One-handed navigation, reachable primary actions, bottom navigation where appropriate, contextual bottom sheets, predictable back behavior.
- Editor adapts to IME resize/pan and split-screen; no hidden critical actions behind hover-only affordances.
- Logs and diagnostics remain readable on narrow screens; errors link directly to source lines.
- Offline-first project browsing and editing; network operations queue and clearly show their state.
- Accessibility is part of acceptance criteria, not a later polish task.
- Keep the first version focused: project management, editor, run/test, diagnostics, Git, and build artifacts. Do not attempt a full desktop IDE on the first release.

### Suggested implementation split
- Kravo app logic and UI: written in Kravo as soon as the UI runtime supports the required subset.
- Android shell: small Kotlin host for lifecycle, permissions, content URIs, notifications, package install handoff, and platform-specific APIs.
- Compiler/build service: on-device ARM64 when practical; GitHub Actions or a self-hostable remote runner for expensive or unsupported builds.
- Editor engine: reuse the Kravo parser/LSP and existing syntax model; do not create a second parser.
- Git: integrate through a maintained native/CLI bridge with safe credential storage; never store tokens in project files or logs.

### Kravo Pocket acceptance gates
- Can create, open, edit, save, search, and navigate a multi-file project on a phone.
- Can run examples and tests, show diagnostics with source locations, and format code.
- Can build a reproducible Android APK using a phone-controlled workflow.
- Can install and launch the generated APK on a real supported device.
- Can use Git clone/status/diff/commit/push with secure credential handling.
- Can recover project/editor state after activity recreation and process death.
- Has automated UI tests plus tests on at least one low/mid-range and one higher-tier Android device or emulator.
- No desktop is needed to complete the above workflow.

## H. Build, package, and release architecture

Extend `kravo.toml` compatibly into a project manifest:
- Project identity, version, entry point, modules, targets, features, assets, build profiles.
- Dependencies with source, version constraints, checksum, and optional platform conditions.
- Required capabilities and permission rationale.
- Foreign integrations and runtime requirements (including Python version/package declarations).
- Android package ID, min/target SDK, permissions, signing references, icons, version code.
- Desktop bundle metadata and Web/WASM output configuration.
- Reproducible build settings and lockfile.

Build graph requirements:
- Multi-file dependency graph and interface/body hash invalidation.
- Content-addressed cache, verified artifacts, deterministic archive ordering/timestamps.
- Incremental rebuilds and `--changed`.
- Cross-compilation matrix with clear toolchain diagnostics.
- Remote build protocol with signed artifact metadata and checksums.
- Build provenance/SBOM and dependency vulnerability reporting before 1.0.

Do not put signing keys or credentials in the manifest. Use OS-backed secure storage or environment/CI secrets.

## I. CLI and developer experience target

Proposed public CLI (not implemented until shipped):
```bash
kravo new my_app
kravo doctor
kravo run
kravo test
kravo check
kravo fmt
kravo add <package>
kravo remove <package>
kravo update
kravo doc
kravo clean
kravo lsp
kravo ui dev
kravo android doctor
kravo android build
kravo android install
kravo android logs
kravo package
```

Every command needs `--json` output where useful, actionable diagnostics, stable exit codes, and automated CLI tests.

## J. Platform support policy

**First-class targets:** Android/ARM64, Linux/x86-64 and ARM64, Windows/x86-64, WebAssembly/browser, and practical ARM64 Linux devices/boards.

**Apple policy:** iOS and macOS application development are explicitly not supported product targets in this roadmap. Release 0.5.0 is the last one with a macOS file.

**Support levels**
- Tier 1: release artifacts, CI tests, documented install path, bug triage, compatibility guarantees.
- Tier 2: compile/test coverage and documented limitations; no release guarantee.
- Experimental: backend prototype, feature-gated, no stability promise.

A target only moves to Tier 1 after real-device or real-OS testing, reproducible packaging, upgrade/uninstall tests, and documented capability coverage.

## K. Folders

After Part 1:

```text
Kravo/
├── bootstrap/    # which released compiler builds this source
├── cli/          # the kravo command
├── compiler/     # source to bytecode
├── native/       # bytecode to machine code, and the runtime in native/rt
├── vm/           # the small VM and the verifier
├── check/        # kravo check and map
├── tools/        # formatter; later LSP, inspector, profiler
├── apps/         # programs; later apps/kravo-pocket
├── examples/  tests/  benchmarks/  web/  docs/
```

Later, add folders for platform layers, UI, layout, text, animation, render, bridges and plugins when the first real code for them exists. Do not create folders to mirror the plan.

## L. Expanded verification matrix

Add dedicated suites as the relevant subsystem exists:
- `ui_tests`: state propagation, widget identity, event ordering, disposal.
- `layout_tests`: constraints, text measurement, RTL, adaptive layouts, overflow.
- `render_tests`: clipping, transforms, blending, text/images, context loss, CPU/GPU parity.
- `animation_tests`: deterministic clocks, interruption, reduced motion, lifecycle pause.
- `input_tests`: touch, gesture competition, IME, keyboard, stylus, focus.
- `accessibility_tests`: semantics tree, screen reader labels, focus traversal, scaling.
- `lifecycle_tests`: pause/resume, process death, state restore, permission denial.
- `android_tests`: packaging, install/upgrade/uninstall, content URIs, notifications, signing.
- `bridge_tests`: ABI compatibility, conversion, ownership, exception mapping, cancellation.
- `package_tests`: lockfile integrity, checksum tampering, permission review, rollback.
- `pocket_e2e`: phone-only create/edit/test/build/install workflow.

All performance numbers must be measured on named devices and checked into versioned benchmark reports. Do not compare GPUI, Flutter, Compose, or native apps without equivalent workloads, hardware, compiler modes, and measurement methodology.

## M. From K-Real to Kravo

1. *(Done)* Documentation, plan and comments say Kravo. The new command is `kravo`.
2. `kravo` reads `kravo.toml`, and `kreal.toml` where a project still has only that. It never rewrites either.
3. `.kv` and `.gec` stay. There is no new file extension.
4. The files of release 0.5.0 keep their names (`kreal-*`, `kn-*`). From 0.6.0 on they are `kravo-*`.
5. The name `kreal` went with release 0.5.0.
6. Before 1.0: have the name checked by someone who knows trademark law, and reserve it on npm and PyPI.

## N. Revised roadmap and critical path

Deliverables—not calendar estimates—determine completion.

### Phase 0 — Name *(done, except the legal check)*
- Section M.

### Phase 1 — Kravo builds itself *(done, but for the phone)*
- Part 1 of this plan. No other phase starts before step 9 is done.

### Phase 2 — Integration bridge foundation *(started)*
- *(Built)* Python bridge as a separate process. Test it on Termux ARM64.
- Define stable FFI value model, foreign handle lifetime rules, and error mapping.
- Add capability categories and permission review for integrations.
- Validate pure Python package calls, then document native-wheel limitations.
- Establish API generation for C headers and Android/Kotlin bindings.

### Phase 3 — UI and renderer proof of concept *(started, paused)*
- *(Built)* Specification ([UI.md](UI.md)) and prototype in `apps/lib/ui.kv`: tree, state, layout, focus, taps. Try it on a phone in Termux.
- Text fields, scrolling and theming.
- Build CPU renderer and a single Android accelerated backend.
- Ship basic accessibility semantics and deterministic UI tests before expanding widgets.
- Benchmark on actual Android hardware; revise frame/memory budgets from data.

### Phase 4 — Android SDK vertical slice
- Build minimal native host and lifecycle adapter.
- Display a Kravo-rendered screen and handle touch, text input, rotation, pause/resume, and process recreation.
- Implement permissions, content URIs, app-private storage, network capability, and notifications through explicit platform APIs.
- Package, sign, install, update, and uninstall a reproducible APK.

### Phase 5 — Kravo Pocket alpha
- Project browser/editor, formatter, diagnostics, run/test console, Git, build center, artifact retrieval.
- On-device preview and UI inspector.
- Phone-controlled remote CI workflow.
- Validate the entire create-to-install workflow with no desktop.

### Phase 6 — SDK and integration expansion
- Stabilize Python, C ABI, Android, HTTP/JSON, database, and Web APIs.
- Add package registry, lockfiles, integrity checks, permissions, and rollback.
- Introduce sandboxed WebAssembly plugins only after capability boundaries are proven.

### Phase 7 — Windows/Linux desktop and Web
- Windows and Linux app hosts, packaging, file dialogs, notifications, and input.
- Browser/WASM SDK and web UI backend.
- Reuse UI/state/layout APIs; adapt platform behavior rather than pretending every host is identical.

### Phase 8 — Studio and ecosystem maturity
- LSP, debugger, profiler, UI inspector, package search, project templates.
- Kravo Studio may share components with Kravo Pocket but must remain usable on desktop and phone form factors.
- Expand self-hosted tooling where the language/runtime are mature.

### Phase 9 — 1.0 stabilization
- Freeze language syntax, module model, bytecode ABI, package metadata, public SDK contracts, and supported target matrix.
- Publish compatibility policy, migration tools, security policy, package governance, and reproducible release process.
- Declare only those features and targets that pass their acceptance suites.

## P. Guarantees

The rules of Part 1 hold here too. In addition:

- No app or plugin silently gets network, files, processes, environment, sensors or passwords.
- No claim of support for a platform before packaging and tests pass on the real thing.
- Every integration says where it works and how it fails.
- Every speed claim can be repeated and names the device and build.

## Q. Compiler, type system, memory safety, and execution model — expanded requirements

This section is a design target. It says what the language should guarantee; Part 1 and `NATIVE.md` say what is built.

### Q2. “How you speak it is how you code it” — language identity

Kravo should prioritize readable, direct, low-boilerplate code. Syntax should be easy to learn and predictable to read, while the compiler supplies strong inference, optimization, and safety checks behind the scenes.

The default experience should be:
- Beginners can write straightforward code without manually annotating every type or tuning every allocation.
- The compiler infers types and specializes common operations where it can do so without changing observable semantics.
- Errors explain the problem and show a practical correction, rather than requiring the user to understand compiler internals.
- Advanced users can opt into explicit types, constraints, ownership/lifetime annotations for foreign resources, performance controls, and lower-level APIs when they genuinely need them.
- The language avoids requiring users to write unsafe code for ordinary application development.

This is not a promise that every possible program is statically typed. The design should support a friendly dynamic surface with optional/inferred static guarantees and a well-defined gradual-typing boundary.

### Q3. Type system direction

Adopt a staged type model rather than choosing between “everything dynamic” and “everything statically typed”:

1. **Inference-first types:** infer local and cross-module types where declarations and control flow make the result unambiguous.
2. **Gradual typing:** permit dynamic values at explicit boundaries, but track those boundaries and insert checked conversions/guards where required.
3. **Strong typed core:** compiler IR, built-in collections, runtime intrinsics, FFI declarations, and standard-library hot paths should have precise internal types.
4. **Generics and specialization:** monomorphize or specialize performance-critical generic operations when code size and compile time remain reasonable.
5. **Refinement and narrowing:** use control-flow checks to narrow optional/union types and validate external input.
6. **Effect/capability types:** make filesystem, network, process, environment, sensor, and other privileged operations explicit and reviewable.
7. **Foreign-resource types:** represent native handles, Python objects, Java references, buffers, sockets, and GPU resources with explicit ownership/lifetime rules.

Dynamic operations must remain well-defined and safe. A dynamic value should never turn into unchecked memory access. Runtime type checks, bounds checks, null/option checks, and conversion errors must be deterministic and diagnosable.

### Q4. Memory-safety model for Kravo programs

Choose and document a memory model before adding more native execution features. The target is memory safety by default, including when users write ordinary dynamic code.

- Managed Kravo objects are allocated and reclaimed by the runtime; no raw pointer arithmetic is exposed in safe Kravo code.
- The current GC design remains the starting point. Pauses and memory are [measured](RESEARCH.md#little-memory); what comes next is [M2](#m2-short-pauses-when-app-screens-need-it).
- Use stack allocation and scalar replacement for proven short-lived values where escape analysis makes it safe.
- Use value types/inline storage for small predictable data where semantics are clear.
- Make mutable aliasing and concurrency rules explicit. Prevent data races in safe code through ownership, isolation, or synchronized shared-state abstractions.
- FFI handles must be opaque and lifetime-managed; a foreign object must not outlive its owner or be released twice.
- All bytecode must pass verification before execution. Validate register indices, operand types, control-flow targets, stack/heap limits, and host-call signatures.
- Keep integer overflow, division, indexing, and conversion behavior specified and checked in safe mode. Any optimized unchecked path must be proven by compiler analysis and preserve the language's specified behavior.
- Resource limits must exist for untrusted code: instruction budgets or cancellation, recursion/stack limits, heap quotas, host-call quotas, and capability restrictions.

### Q5. Compiler pipeline

Built, and described in [`NATIVE.md`](NATIVE.md): source → tokens → tree → bytecode → typed form → IR → optimizer → machine code. Still wanted:

- Checks of types and permissions as a step of their own, with errors that show how to fix them.
- Tests of each step by itself, with stored results.
- Every step gives the same result each time, keeps source lines, and is checked before the next one runs.
- Fast and careful builds must behave the same. An optimization may remove work, never change what a program does.

### Q6. Execution strategy: fast by default

1. **Native code for everything that runs:** `kravo run` and `kravo build` use the same compiler.
2. **A small VM** where starting at once, limits or a missing backend matter: `repl`, `--fuel`, `.gec` files, the browser. It behaves the same as native code, and the tests compare the two.
3. **Later, if measurements ask for it:** builds that use measurements from real runs.

Potential optimization work, prioritized by evidence:
- Inline small functions and remove redundant allocations.
- Specialize arithmetic and collection operations based on inferred types.
- Devirtualize calls and cache dynamic dispatch safely.
- Perform constant folding, dead-code elimination, common-subexpression elimination, and loop optimizations where correctness is proven.
- Use escape analysis and scalar replacement for short-lived objects.
- Reduce FFI boundary crossings and batch calls where possible.
- Optimize startup, code size, and memory footprint as well as peak throughput—especially on Android.

Do not promise that “bad code always beats Python, Lua, JavaScript, or C.” No language can guarantee that across all algorithms, libraries, runtimes, hardware, and workloads. A realistic product goal is that idiomatic Kravo code is competitive and often substantially faster than comparable dynamic-language implementations, while beginner code gets good optimization without requiring manual micro-optimization. Publish benchmark suites covering cold start, warm throughput, allocation-heavy code, numeric loops, strings, collections, concurrency, I/O, FFI, and real applications. Compare equivalent algorithms and library behavior on the same hardware.

### Q7. Standard-library performance contract

The standard library is part of the performance promise. It should provide:
- Efficient arrays, maps, sets, strings, byte buffers, iterators, and numeric types.
- Predictable complexity documentation and allocation behavior.
- Fast JSON, HTTP, filesystem, compression, and concurrency primitives where included.
- Async I/O that does not block the UI or runtime scheduler.
- Stable APIs with optimized internal implementations and safe defaults.
- Optional low-level APIs for users who need explicit control, without making those APIs necessary for ordinary programs.

The library is written in Kravo, or is a stable, documented door to the platform.

### Q8. Validation gates before claiming “always fast”

Before making a public performance claim, require:
- A versioned benchmark harness and public methodology.
- Comparisons against current supported releases of Python, Lua, JavaScript runtimes, and relevant compiled-language baselines, including Blood and C.
- Same machine, algorithm, input sizes, build modes, warmup, and dependency choices.
- Both startup/latency and throughput/memory measurements.
- Real ARM64 Android measurements, not only desktop benchmarks.
- Results for idiomatic beginner-level Kravo code, not only hand-tuned examples.
- Regression thresholds in CI for stable microbenchmarks, with noisy hardware tests reported separately.

The aspiration is “fast without demanding that beginners become performance engineers.” The guarantee is that safe Kravo code follows specified semantics and that compiler optimizations preserve those semantics—not that every source program beats every competitor.

### Q9. Originality and differentiation from Blood and other languages

Treat Blood as a performance inspiration, not a specification to copy. Kravo needs its own coherent identity:
- **Spoken syntax:** a line read aloud is close to what a person would say ([Spoken syntax](#spoken-syntax)).
- **Inference-first safety:** strong checks and safe runtime behavior without forcing beginners to annotate everything.
- **Tiered execution:** quick iteration plus optimized native release builds.
- **Capability-native integrations:** permissions and foreign calls are visible, typed, and auditable.
- **Phone-first toolchain:** a complete development and packaging workflow from Android itself.
- **One language across scripts and applications:** the same core language model scales from command-line automation to native UI and services.
- **Portable UI and rendering:** first-class mobile interfaces without tying the language to a single OS toolkit.

Before finalizing syntax or runtime choices, create a “Kravo design principles” document that compares candidate features against the goals above. Every unique feature should solve a real developer problem, not exist only to appear different.

## Q.3 — Kravo's original programming model (not OOP or a functional clone)

### Q.3.1 Design position

Kravo must not be designed by taking conventional class-based OOP and renaming classes, nor by requiring developers to adopt a purely functional model. It should define its own programming model from first principles.

**Proposed name: a *sayntax* language** *(the owner decides; the first proposal was "plainspoken", and the owner asked on 1 January 2027 for a cooler, mixed word)*. Say + syntax: how you say it is how you code it. Beside it stands **[GEC](#gec-from-source-to-program-in-no-time)**, "Get Compiled", for how it runs: not JIT (just in time, while the program runs) and not only AOT (ahead of time, a step of its own), but compiled completely in the moment you run it, and kept. Object-oriented programs are built from objects that send each other messages, functional ones from functions that are put together. A sayntax program is a row of things to do, in the words one would say them:

1. **Said as spoken.** Read a line aloud, and it is close to what a person would say.
2. **Values are just values.** Any name holds any kind. Data is plain, and whatever has the right names fits.
3. **It says what it means.** Nothing is converted, wrapped or allowed in silence. What is wrong is an error with its line.
4. **It asks first.** Files, programs and the network need a permission.

No class trees and no rule against changing things: both ways of working are possible, neither is asked for. One sentence for the README: *"Kravo is a sayntax language: dynamic like Python, compiled to small, fast programs, and written the way you would say it."*

"Spoken programming" is not free: [Begel and Graham](https://people.eecs.berkeley.edu/~harmonia/harmonia/research/slssd/index.html) used it for writing code by voice. Searches on 31 December 2026 and 1 January 2027 found no language or kind of programming called "sayntax", "verbatim", "say-so" or "plainspoken". "Verbatim" (word for word) is the second choice; LaTeX has an environment of that name. Languages in plain English exist ([Plain English](https://osdev.org/Plain_English_Programming)), and so do gradual, duck and soft typing, which name only how kinds are checked.

The design target is a **direct, dynamic, intent-and-flow-oriented language**: developers express data, transformations, actions, relationships, and effects directly, without mandatory class hierarchies, ceremony-heavy declarations, or a requirement to make everything immutable or compose everything as pure functions.

This is a design direction, not a claim that the final syntax or semantics have already been implemented.

### Q.3.2 Proposed core concepts to investigate

- **Values first:** data and behavior can exist independently; ordinary values do not need to be wrapped in classes or objects.
- **Actions and flows:** describe what should happen and how work proceeds, with clear sequencing, branching, concurrency, and cancellation semantics.
- **Relations and composition:** connect capabilities and behaviors through explicit composition rather than inheritance trees.
- **Context-aware execution:** make scope, available capabilities, resource access, and execution context inspectable and controllable.
- **Dynamic by default, precise when needed:** infer types and validate common operations automatically; allow runtime-flexible values and gradual constraints without making the whole language untyped.
- **Mutable when useful, controlled when shared:** local mutation should be ergonomic; shared mutable state and cross-task access must have explicit rules.
- **First-class effects:** filesystem, network, process, UI, device, database, and foreign-runtime access should be visible to the checker and permission model.
- **Multiple scales:** the same concepts should work for a short script, a long-running service, a game, a UI, or a low-level systems component.

Do not implement every proposed concept at once. Create small executable language experiments and compare their readability, inference, debugging, performance, and implementation cost before freezing the language specification.

### Q.3.3 Explicit non-goals

- No mandatory class/inheritance hierarchy as the universal organization mechanism.
- No requirement that all code be pure or immutable.
- No implicit global access to host resources just because the language is dynamic.
- No hidden conversions or ambiguous dispatch that make errors unpredictable.
- No syntax that only looks novel but has unclear semantics or poor diagnostics.

## Q.4 — Dynamic language and universal interoperability

“Dynamic as possible” should mean flexible at the language boundary and highly interoperable—not untyped, unverifiable, or permissionless internally. Kravo should be able to work with other languages at several distinct levels:

1. **Parse/read:** inspect source files, syntax trees, metadata, schemas, configuration, and generated code from other ecosystems.
2. **Import/bind:** generate or consume declarations for foreign libraries and APIs.
3. **Call:** invoke functions and exchange values across a stable ABI or runtime bridge.
4. **Embed/host:** run or host another runtime when the platform and licensing permit it.
5. **Exchange:** communicate through files, pipes, sockets, RPC, HTTP, WebSocket, database protocols, and standard data formats.
6. **Compile/link:** link native libraries or use supported compiler backends without pretending every foreign language has the same ABI or runtime model.

These are different capabilities. Being able to parse C# source does not automatically mean Kravo can execute .NET assemblies; being able to call a C ABI does not automatically make arbitrary C++ classes safe to use. Documentation and tooling must identify the exact integration mode and supported versions.

### Q.4.1 .NET and CLR integration

.NET must be a planned first-class ecosystem integration, not an afterthought. Evaluate:
- Calling .NET libraries from Kravo through a supported CLR hosting/embedding interface or a separately hosted bridge process.
- Exposing Kravo functions to .NET through a stable C ABI or generated interop layer.
- Mapping strings, arrays, spans/buffers, numeric types, exceptions, async tasks, callbacks, and object handles.
- Explicit ownership and lifetime handling for managed/unmanaged objects; prevent callbacks after disposal and define thread-affinity rules.
- Runtime version selection, assembly loading, package restore, trimming/AOT constraints, and platform availability.
- Windows first for broad desktop CLR coverage, with Linux and Android evaluated separately against the actual .NET runtime support and packaging constraints.
- C#, F#, and other CLR languages as ecosystem targets, while avoiding a promise that all CLR features can be represented directly in Kravo.

Prefer a stable, documented bridge with generated bindings over coupling Kravo's core semantics to undocumented CLR internals. Measure startup, memory, binary size, call overhead, and deployment complexity before choosing in-process hosting versus out-of-process IPC.

### Q.4.2 Other language and platform adapters

Maintain separate adapters for Python, C, C++, Rust, Java/Kotlin, JavaScript/TypeScript, .NET, and WebAssembly. Each adapter must state whether it supports source parsing, library calls, runtime hosting, callbacks, async behavior, debugging, packaging, and cross-compilation. Use stable ABIs and protocols where possible; do not promise universal compatibility from one magical bridge.

## Q.5 — Assembly, machine code, and low-level execution

**ASM** commonly means *assembly language*: a human-readable representation of CPU instructions. **Machine code** is the encoded instruction bytes that a processor actually executes. Assembly is close to the machine, but it is not identical to raw machine-code bytes. The CPU executes machine instructions; lower-level implementation details such as microcode are generally hardware-internal and are not a portable application programming interface. Instruction sets differ (AArch64/ARM64, x86-64, and others), as do calling conventions, object formats, relocation rules, and operating-system ABIs.

Kravo should provide a principled low-level path for systems programmers without requiring ordinary developers to write assembly.

### Q.5.1 Proposed low-level layers

- **Portable intrinsics:** expose common operations (atomics, SIMD, bit operations, crypto primitives where appropriate) through typed, target-aware APIs.
- **Inline assembly:** permit constrained, target-specific assembly in explicitly marked low-level modules, with declared inputs, outputs, clobbers, and safety contracts.
- **External assembly modules:** assemble `.s`/`.S` sources using the platform toolchain and link through documented calling conventions.
- **Native ABI/FFI:** call C-compatible functions and expose Kravo functions through stable C ABI shims where supported.
- **Backend extensions:** let compiler backends emit target-specific instructions while preserving the language's defined semantics.
- **Raw machine-code buffers:** allow expert tooling to inspect or load code bytes only through a highly restricted executable-memory API, with verification, W^X policy, signing/trust boundaries, and platform-specific permissions.

### Q.5.2 Safety and security boundary

Raw machine-code execution must never be a casual escape hatch that silently disables all protections. It can corrupt memory, violate calling conventions, execute privileged or invalid instructions, or compromise the process. Therefore:
- Mark inline assembly and executable-memory operations as unsafe/privileged capabilities.
- Require explicit target architecture and ABI declarations.
- Validate register/stack alignment, clobbers, calling convention, and memory effects where statically possible.
- Keep executable memory non-writable while executable (W^X) and follow OS code-signing/JIT restrictions.
- Provide a safe default that rejects unsupported or unverifiable operations.
- Run untrusted machine code only in a sandboxed process or similarly isolated environment; never claim a bytecode verifier can prove arbitrary native machine code safe.
- Keep a portable fallback for code that does not require target-specific instructions.

The goal is to let Kravo reach the machine when necessary—not to make raw opcodes the normal way to write applications. The best dynamic language should combine a high-level everyday experience with an honest, explicit route down to native code.

## R. Final direction

Kravo should become an original, highly dynamic, non-OOP-by-default general-purpose language and software platform. It should let developers move from a quick script to a packaged application or low-level system component without abandoning the language. Its identity must come from its own programming model, not from copying an existing paradigm, and from a compiler and runtime that build themselves, broad interop (including .NET), safe access to native capabilities, and a deliberate path from high-level code to assembly and machine-level execution.

It is approachable and dynamic without becoming untyped or unsafe by default. Android is the first proving ground; Windows, Linux and Web are the wider platform family. Apple application targets are not part of the commitment.

## S. Decisions kept from earlier plans

- **Ruled out:** lifetime syntax and hidden GC pauses. **Skipped:** explicit allocators, ARC, autofree. A sign that passes an error on is not needed, because errors already propagate.
- **Proposed, not decided:** clause checks in `test` and `build`; real error values with a tag and a message; `unreachable`; unit warnings from names; `@budget`; seeded hashing.
- **A new `.gec` version** only for a concrete need. Old files stay readable.

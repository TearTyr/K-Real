<div align="center">

# Kravo

***"How you say it is how you code it."***

A programming language that you can read aloud, with a compiler that turns it into small, fast programs.

[![Kravo CI](https://github.com/TearTyr/Kravo/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/Kravo/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/TearTyr/Kravo)](https://github.com/TearTyr/Kravo/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[A first look](#a-first-look) · [Your first program](#your-first-program) · [What is special](#what-is-special) · [Status](#status) · [Documentation](#documentation)

</div>

---

You write what you would say: `if score is at least 90`, `for each n from 1 to 10`, `last of scores`. There are no types to declare. A block ends with the word `end`, so spaces at the start of a line never change what a program does. `kravo build` makes machine code from it.

Kravo was called K-Real up to release 0.5.0.

## A first look

```ruby
to greet(name):
    if name is empty: return "Hello, stranger!" end
    return "Hello, {name}!"
end

print greet("Ada")

scores = [72, 88, 95]
for each score in scores:
    if score is at least 90:
        print "{score}: top score!"
    else if score is less than 75:
        print "{score}: keep going"
    end
end

print "{length of scores} scores, and the last is {last of scores}."
```

It prints:

```text
Hello, Ada!
72: keep going
95: top score!
3 scores, and the last is 95.
```

There is more to read in [`examples/`](examples), and bigger programs are in [`apps/`](docs/APPS.md).

## Your first program

You need Linux on an x86-64 or ARM64 machine, with `git`, `bash` and `curl`. You need no other compiler.

1. Get Kravo. This makes the command `kravo` and takes about 15 seconds on a PC:

   ```sh
   git clone https://github.com/TearTyr/Kravo kravo
   cd kravo
   bash scripts/build.sh
   export PATH="$PWD:$PATH"    # now this terminal finds kravo
   ```

2. Make a project, build it and run it:

   ```sh
   cd ..
   kravo new hello
   cd hello
   kravo run                   # runs main.kv, prints: Hello, world!
   kravo build                 # makes the program ./main, which needs nothing else
   kravo translate --to js     # or the same program in JavaScript or Python
   ```

Change `main.kv`, run it again, and you are programming. `kravo run --watch` does that by itself each time you save. `kravo guide` shows the language on one screen and `kravo help` lists the commands. [`SKILL.md`](SKILL.md) teaches the whole language on one page.

## What is special

- **It reads aloud.** It has words for asking, looping and naming, and signs for arithmetic.
- **A program is one small file.** It needs nothing else on the machine it runs on. "Hello, world!" is less than 3 KB.
- **It does not guess.** `5 + "hi"` is an error, and so is a whole number that grows past 64 bits. Every error names its line.
- **You decide what a program may do.** It can use files, environment variables, other programs or the network only if you run or build it with `--allow-fs`, `--allow-env`, `--allow-run` or `--allow-net`.
- **It speaks with other languages.** `use "./stats.py" as stats` and call its functions. This works with files in Python, JavaScript, TypeScript, Lua, Ruby, PHP, Perl, shell, C, C++, Rust, Go, Zig, Java and C#, if that language is installed. It is new; [here](docs/LANGUAGES.md) is an example of each.
- **It is fast.** In [12 small test programs](docs/NATIVE.md#speed) it is 4 to 100 times as fast as Python, and about as fast as C that makes the same safety checks, compiled with Clang `-O3`.
- **It speaks with the web.** `net.fetch("https://example.org").text()` gets a page, and `net.serve(8080, answer)` is a server. TLS, certificates and ZIP files are its own work too, and [nobody from outside has examined them yet](docs/SPEC.md).
- **It uses all cores when you say so.** `pages = links.map(fetch) at the same time`. The pieces of work cannot get in each other's way, so nobody needs locks.
- **It needs little memory.** A program that keeps a million values took [less than the same one](docs/RESEARCH.md#little-memory) in Python, Node and Ruby, for all seven kinds of values that were tried.
- **It builds itself.** The compiler is written in Kravo and compiles itself in about 3 seconds, without LLVM, an assembler or a linker.

## Status

Kravo is young and changes often. This is where it stands on 1 January 2027, in version 0.6.0-dev:

| | |
|---|---|
| **Works** | The language, and programs for Linux on x86-64 and ARM64 and for Windows on x86-64. The [playground](https://teartyr.github.io/Kravo/) in the browser. The commands `new`, `init`, `run`, `test`, `check`, `map`, `build`, `fmt`, `repl`, `get`, `doc`, `dis`, `dump`, `clean`, `doctor`, `explain` and `guide`. |
| **Not yet** | On Windows: `build --quick`, `--small`, and files of other languages that must be compiled first. |
| **Not tried yet** | A real phone. The programs for ARM64 are tested on Linux servers. |
| **Missing** | A place to find packages by name, and app screens (there is an [experiment](docs/UI.md)). |

**What comes next:** files of other languages in one program, faster building, then a larger language and library, and later app screens and Android. The [plan](docs/PLAN.md) has every step.

## Documentation

| To learn | Read |
|---|---|
| The language on one page | [`SKILL.md`](SKILL.md) |
| Every rule, function and limit | [`docs/SPEC.md`](docs/SPEC.md) |
| Files in Python, C and 13 other languages in your program | [`docs/LANGUAGES.md`](docs/LANGUAGES.md) |
| Programs to try and to learn from | [`docs/APPS.md`](docs/APPS.md) |

| To work on Kravo | Read |
|---|---|
| Rules for contributors | [`AGENTS.md`](AGENTS.md) |
| How to make an app for Android | [`docs/ANDROID.md`](docs/ANDROID.md) |
| The plan and what is done | [`docs/PLAN.md`](docs/PLAN.md) |
| Which file does what | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) |
| How the native compiler works, and its speed | [`docs/NATIVE.md`](docs/NATIVE.md) |
| The bytecode format | [`docs/GEC.md`](docs/GEC.md) |
| How speed is measured | [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) |

## License

[MIT](LICENSE)

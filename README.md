<div align="center">

# Kravo

***"How you say it is how you code it."***

A programming language that you can read aloud, with a compiler that turns it into small, fast programs.

[![Kravo CI](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml/badge.svg)](https://github.com/TearTyr/K-Real/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/TearTyr/K-Real)](https://github.com/TearTyr/K-Real/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[A first look](#a-first-look) · [Your first program](#your-first-program) · [What is special](#what-is-special) · [Status](#status) · [Documentation](#documentation)

</div>

---

You write what you would say: `if score is at least 90`, `for each n from 1 to 10`, `last of scores`. There are no types to declare. A block ends with the word `end`, so spaces at the start of a line never change what a program does. `kravo build` makes machine code from it.

Kravo was called K-Real up to release 0.5.0, and this repository still has that name.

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

You need Linux on an x86-64 or ARM64 machine, with `git`, `bash` and `curl`. You need no Rust and no C compiler.

1. Get Kravo. This makes the command `kravo` and takes about 15 seconds on a PC:

   ```sh
   git clone -b dev https://github.com/TearTyr/K-Real kravo
   cd kravo
   bash scripts/build.sh
   export PATH="$PWD:$PATH"    # now this terminal finds kravo
   ```

2. Make a project, build it and run it:

   ```sh
   cd ..
   kravo new hello
   cd hello
   kravo build                 # makes the program ./main from main.kv
   ./main                      # prints: Hello, world!
   ```

Change `main.kv`, build again, and you are programming. `kravo guide` shows the language on one screen and `kravo help` lists the commands. [`SKILL.md`](SKILL.md) teaches the whole language on one page.

## What is special

- **It reads aloud.** It has words for asking, looping and naming, and signs for arithmetic.
- **A program is one small file.** It needs nothing else on the machine it runs on. "Hello, world!" is 6 KB.
- **It does not guess.** `5 + "hi"` is an error, and so is a whole number that grows past 64 bits. Every error names its line.
- **You decide what a program may do.** It can use files, environment variables or other programs only if you build it with `--allow-fs`, `--allow-env` or `--allow-run`.
- **It speaks with other languages.** `use "./stats.py" as stats` and call its functions. This works with files in Python, JavaScript, Lua, Ruby, PHP, Perl, shell, C, C++, Rust, Go, Zig, Java and C#, if that language is installed. It is new, and tested on x86-64 only.
- **It is fast.** In [12 small test programs](docs/NATIVE.md#speed) it is 4 to 100 times as fast as Python, and about as fast as C that makes the same safety checks, compiled with Clang `-O3`.
- **It builds itself.** The compiler is written in Kravo and compiles itself in about 3 seconds, without LLVM, an assembler or a linker.

## Status

Kravo is young and changes often. This is where it stands on 31 December 2026, in version 0.6.0-dev:

| | |
|---|---|
| **Works** | The language, and programs for Linux on x86-64 and ARM64. The commands `new`, `init`, `build`, `fmt`, `doc`, `clean`, `doctor`, `explain` and `guide`. |
| **Not in `kravo` yet** | `run`, `test`, `check`, `map`, `repl`, `dis` and `dump`. The old command has them, see below. |
| **Only in the old command** | Windows, macOS and the browser, and [calling Python](docs/PYTHON.md) with `use py`. |
| **Not tried yet** | A real phone. The programs for ARM64 are tested on Linux servers. |
| **Missing** | A place to share packages, and app screens (there is an [experiment](docs/UI.md)). |

**The old command** is `kreal`, from [release 0.5.0](https://github.com/TearTyr/K-Real/releases). It runs programs at once, without building them. It knows only files called `.kr` and not the newest way of writing (`to`, `is at least`, `else if`): each of these [has an older spelling](docs/SPEC.md#spoken-forms) that both commands read. It is written in Rust and will go away when `kravo` can do everything. [Architecture](docs/ARCHITECTURE.md#the-old-command-kreal) describes it. Building it from this source needs [![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](Cargo.toml).

**What comes next:** first the missing commands, then no more Rust, then a larger language and library, and later app screens and Android. The [plan](docs/PLAN.md) has every step.

## Documentation

| To learn | Read |
|---|---|
| The language on one page | [`SKILL.md`](SKILL.md) |
| Every rule, function and limit | [`docs/SPEC.md`](docs/SPEC.md) |
| Programs to try and to learn from | [`docs/APPS.md`](docs/APPS.md) |

| To work on Kravo | Read |
|---|---|
| Rules for contributors | [`AGENTS.md`](AGENTS.md) |
| The plan and what is done | [`docs/PLAN.md`](docs/PLAN.md) |
| Which file does what | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) |
| How the native compiler works, and its speed | [`docs/NATIVE.md`](docs/NATIVE.md) |
| The bytecode format | [`docs/GEC.md`](docs/GEC.md) |
| How speed is measured | [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) |

## License

[MIT](LICENSE)

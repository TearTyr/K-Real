# Research: what makes a dynamic language fast and small

Read and measured on 31 December 2026, to decide what [the plan](PLAN.md#the-order) does next. "Read" means the page or
paper itself, unless it says otherwise. Numbers of others were not checked here. Our own come from a container with
4 x86-64 cores whose timings swing by about 15%.

## Is bytecode still the best?

**As the way to run a program: no, and Kravo does not run it.** `kravo run` and `kravo build` make machine code. **As the
step between the parser and the machine code: yes.** It stays.

| What was read | What it says | For Kravo |
|---|---|---|
| [Larose and others, OOPSLA 2023](https://doi.org/10.1145/3622808), interpreters of trees against interpreters of bytecode | The advantage in speed that bytecode is assumed to have was not there. It takes less memory, which matters for large programs | No reason to run bytecode for speed. The small VM may stay simple |
| [V8, Ignition](https://v8.dev/blog/ignition-interpreter) | Bytecode has 25 to 50% of the size of simple machine code | A good form for `.gec` files and for what is kept |
| [V8, Sparkplug](https://v8.dev/blog/sparkplug) | A compiler that goes over the bytecode once and writes machine code, without another form in between | This is our quick build. The design is right |
| [CPython's JIT, PEP 836](https://peps.python.org/pep-0836/) and [its report of March 2026](https://blog.python.org/2026/03/jit-on-track/) | 11 to 12% faster than its interpreter on ARM64 macOS, 5 to 8% on x86-64 Linux; the goal is 20% | Python will not catch up through its JIT soon. Compiling everything before it runs is worth far more |

Bytecode is used for four things: as the input of both compilers, as `.gec` files that are verified before they run,
in the small VM (`repl`, `--fuel`, later the browser), and as the second opinion that finds errors of the compilers.

## Faster than Python

24 programs of `benchmarks/suite` against Python 3.13 (`python3 benchmarks/versus/suite.py`). CPU time for one round, when each program repeats its work for 60 ms in one process, so that no start counts:

| | Best build | Quick build |
|---|---:|---:|
| Before step S1 | 15.0x | 5.6x |
| After its first part | 16x to 17x | 6.2x to 6.8x |
| Least, after | `text_ops` 1.8x to 2.9x | `text_ops` 1.3x to 1.7x, `log_scan` 2.3x, `map_ops` 2.9x |

Until 1 January 2027 each program was started anew for each measurement. That gave 10x to 12x and 3.5x to 5.2x, because
the programs take about 1 ms and the start of Kravo counted. Older numbers in this repository are of that kind.

The larger the program's input, the larger the distance: with the sizes of `benchmarks/versus` the best build is
[32 times](NATIVE.md#speed) as fast on average. On programs that are mostly texts and maps, Python spends its time in
C code too, so that is where the distance is smallest.

What was tried, and what it brought:

| Method | From | Result |
|---|---|---|
| Floats in the word itself | [Float Self-Tagging](https://arxiv.org/abs/2411.16544) | Used. `nbody` in the quick build takes 0.23 of the time, `float_math` 0.22, mixed work in the best build 0.84 |
| A number for the names of a map in its header, so that a field is found in one comparison | hidden classes, as V8 and others have them | Used in the quick build. `trees` 0.32, `gc_large_live` 0.32, `gc_churn` 0.42 of the time |
| Lists and maps of a known size in one piece of memory, texts with a smaller head | our own measurements | Used. See the memory table |
| Fewer reads in inline caches | [The false lead of optimizing inline caches](https://arxiv.org/abs/2502.20547) | Not done: the authors found no gain on today's processors, and that code which never runs can move a time by 5% |
| Up to two versions of each block, by the kinds of its values | [Static Basic Block Versioning, ECOOP 2024](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ECOOP.2024.28) | Planned as [S2](PLAN.md#s2-kinds-known-per-block). For compilers like ours; removes more than half of the tests of kinds, about 10% faster |
| The steps after a division once for a whole result and once for another | the same paper, in its smallest form | Used in the best build. `spectral_norm` 0.47 of the time |
| Giving back at once what never leaves its function | [GoFree](https://homes.cs.washington.edu/~mernst/pubs/explicit-free-cgo2025-abstract.html): 14% of the memory on average in Go programs | Planned as [M3](PLAN.md#m3-free-at-once-what-nobody-needs-any-more) |
| Counting references, and using memory again in place | [Perceus](https://www.microsoft.com/en-us/research/publication/perceus-garbage-free-reference-counting-with-reuse/), for Koka | Not used: each assignment gets dearer, and things that point at each other stay |
| The key that was found last is kept, with its entry | our own measurements: `m[k] = m.get(k, 0) + 1` asks three times for the same | Used. `map_churn` in the quick build 0.80 of the time |
| Arguments with names are put in order while compiling | our own measurements | Used in the quick build; a call by name took 201 instructions in the runtime |
| One pass that also places registers | [TPDE](https://arxiv.org/abs/2505.22610) | A later choice for the quick build |

## Little memory

Peak memory in MB of a program that keeps 1,000,000 values (`bash benchmarks/versus/memory.sh`; Python 3.13, Node 22, Ruby 3.3):

| Values | Best build | Quick build | Python | Node | Ruby |
|---|---:|---:|---:|---:|---:|
| ints | 13.7 | 14.0 | 49.5 | 70.0 | 28.7 |
| floats | 13.7 | 14.0 | 49.5 | 71.2 | 28.8 |
| texts and floats | 13.7 | 14.0 | 39.3 | 82.9 | 41.5 |
| short texts | 55.6 | 55.9 | 80.2 | 116.0 | 76.6 |
| maps with three names | 47.2 | 109.2 | 264.4 | 151.7 | 187.7 |
| lists of two | 62.1 | 62.3 | 156.6 | 141.9 | 69.1 |
| one map of texts to ints | 89.6 | 89.9 | 117.2 | 126.0 | 133.6 |

Before this round `lists` took 83 MB, `texts` 74, `map` 118, more than Python, and `records` in the quick build 154.

**Collector.** It stops the program while it marks. The longest pause, with maps that hold a list and a text each:

| Such maps alive | Longest pause |
|---:|---:|
| 10,000 | 0.1 to 0.4 ms |
| 100,000 | 1.5 ms |
| 1,000,000 | 15.6 ms |

A frame of a screen has 16 ms, and a phone is slower. So this matters for app screens with a lot in memory and hardly
anywhere else. When it does, these are the candidates: [LXR](https://arxiv.org/abs/2210.17175) (short pauses and
counting; far ahead of Shenandoah in tight memory) and [Nofl](https://arxiv.org/abs/2503.16971) (one byte about each
16 bytes, exact use of free places).

## Nearly no CPU

- A program that waits uses none: it sleeps in the kernel until there is something to do. Kravo has no threads of its
  own that wake up, no JIT that compiles beside the program, and no collector in the background.
- A program that works uses what the work needs, and the [energy goes with the time](https://arxiv.org/abs/2410.05460)
  and the number of busy cores, not with the language. So less time is less energy, and there is no other trick.

## Memory safety

What a Kravo program can never do: read or write outside a list or a text, use memory that was given back, mix up the
kinds of two values, or wrap a whole number silently. There are no pointers in the language. Too much memory and too
deep calls are errors with a line.

What that rests on, said plainly: the runtime itself is written with `raw`, which has no such checks, so a mistake in
*our* code can still crash. It is tested, not proven. The tests run every program with memory collected at every single
allocation, on two kinds of processor, in two builds and the small VM, and on thousands of random programs. While maps and texts
got their new form, those runs found a mistake of exactly this sort within seconds. A program that uses C through the
[Bridge](PLAN.md#bridge-every-language-in-one-program) runs that code in a process of its own, so a crash there is an
error that `catch` gets.

## How dynamic is it?

Each line was tried on 1 January 2027, in both builds and the small VM.

| | Kravo |
|---|---|
| A name holds a value of any kind, and another kind later | yes |
| A list or map holds values of all kinds, a map gets names while it runs | yes |
| Functions are values, also with what they captured | yes |
| Two models with a method of the same name can stand for each other | yes |
| A file or a module as a value | yes |
| Read or set a field by a name in a text, `p[name]` | yes |
| Go through the fields of a model, or ask whether it has one | yes |
| A method as a value, `f = p.go` | yes |
| `+` or `<` for own models | no |
| Run a text as code | no |
| Count to more than 1,000,000 with `range` in a loop | yes |
| A new field on a model while it runs | no, so that a typing mistake is found; a map does that |

So Kravo is dynamic in its values, and since steps D1 and D3 also in its models and its loops. What is left,
[signs for own models](PLAN.md#d2-own-models-with---and-print-the-owner-decides-about-the-words) and
[a text as code](PLAN.md#d4-run-a-text-as-code-the-owner-decides-whether-at-all), is for the owner to decide.

## What was not read

Two sources could not be loaded from here, and only their descriptions in search results were seen: Microsoft's paper on
Perceus (counting that is worked out by the compiler) and Serrano's paper on compiling JavaScript ahead of time.

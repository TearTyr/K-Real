---
name: kravo
description: Write, build, test and debug programs in Kravo (.kv files), and work on the Kravo compiler, runtime, standard library and `kravo` command in this repository. Use it for any .kv file, kravo.toml, .gec file, the kravo command, or a change in compiler/, native/, cli/, check/, vm/ or docs/PLAN.md.
---

# Kravo

Kravo is a small dynamic language: *"How you say it is how you code it."* A program is a `.kv` file. `kravo` turns it into one executable for Linux on x86-64 or ARM64 that needs nothing else. The compiler, the runtime and the `kravo` command are written in Kravo and build themselves.

Up to release 0.5.0 the language was called K-Real, its command `kreal` and its files `.kr`. That command was another program; it is gone.

**Where to look:** writing a program → Part 1. Changing this repository → Part 2. When this page and `docs/SPEC.md` differ, the specification is right.

Every example below is compiled and run by `tests/cli.kv`; the box after it is what it prints.

# Part 1: Writing Kravo

## Start

```sh
bash scripts/build.sh          # makes ./kravo in about 20 seconds
export PATH="$PWD:$PATH"       # now the terminal finds kravo
cd .. && kravo new hello       # --template app | cli | lib
cd hello
kravo build                    # main.kv becomes ./main
./main
```

`kravo run app.kv` runs a file at once, and `kravo run --watch app.kv` again after each save. `kravo build app.kv -o out` makes an executable. `--target arm64` builds for phones, `--target windows` for Windows, and `--target gec` gives bytecode. `kravo translate app.kv --to js` (or `python`) writes the program in that language. `--small` packs the executable, which then starts a little later. A program may only do what its build allows: `--allow-fs` (files), `--allow-env` (environment variables), `--allow-run` (starting programs).

## The language in one program

```ruby
# A comment. Blocks open with ':' and close with 'end'.
to greet(name, greeting = "Hello"):
    if name is empty:
        return "{greeting}, stranger!"
    end
    return "{greeting}, {name}!"
end

print greet("")
print greet("Ada", greeting: "Hi")

model Player:
    name
    points = 0

    to win(amount):
        self.points += amount
    end
end

ada = Player("Ada")
ada.win(5)
print "{ada.name} has {ada.points} points"
```

```text
Hello, stranger!
Hi, Ada!
Ada has 5 points
```

## Asking and looping

Say the question; keep the signs for arithmetic and assignment.

| Say it | Older spelling, also valid |
|---|---|
| `to greet(name): ... end` | `when greet(name): ... end` |
| `else if late:` | `elseif late:` |
| `for each n from 1 to 10:` (both ends count) | `for each n in range(1, 11):` |
| `age is 18`, `age is not 18` | `age == 18`, `age != 18` |
| `age is at least 18`, `age is at most 18` | `age >= 18`, `age <= 18` |
| `age is more than 18`, `age is less than 18` | `age > 18`, `age < 18` |
| `name is in names`, `name is not in names` | `name in names`, `not name in names` |
| `names is empty`, `names is not empty` | `len(names) == 0`, `len(names) != 0` |
| `x is a text`, `x is not an int` | `type_of(x) == "text"`, `type_of(x) != "int"` |
| `first of names`, `last of names`, `length of names` | `names[0]`, `names[-1]`, `len(names)` |

Both give the same bytecode. Use the left column in new programs for `kravo`; [some folders](#which-spelling-where) must keep the right one.

```ruby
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
print "Average: {total / length of scores}"

for each n from 1 to 3: print n end

left = 2
while left is more than 0:
    left -= 1
end
repeat 2 times: print "again" end

match last of scores:
    72 -> print "low"
    95 -> print "high"
    default -> print "other"
end
```

```text
Keep going
Top score!
Average: 85
1
2
3
again
again
high
```

```ruby
to sum_up_to(n):
    sum = 0
    for each i from 1 to n: sum += i end
    return sum
end

at the same time:
    a = sum_up_to(1000)
    b = sum_up_to(2000)
end
print "{a} {b}"
print [10, 20, 30].map(sum_up_to) at the same time
```

```text
500500 2001000
[55, 210, 465]
```

This runs on all cores. Each piece of work has a copy of the program, so only results come back: a changed global stays in the copy. Worth it from a millisecond of work on.

`break` and `continue` work in every loop. `for each` over a map gives its keys, over a text its characters.

## Values

| Type | Written | Useful methods |
|---|---|---|
| `int` | `42` | 64-bit; going over is an error, never a silent wrap |
| `float` | `3.14` | |
| `text` | `"hi {name}"` | `.upper()`, `.lower()`, `.trim()`, `.split(sep)`, `.contains(s)`, `.replace(from, to)`, `.starts_with(s)`, `.ends_with(s)`, `.slice(start, end?)` |
| `bool`, `none` | `true`, `false`, `none` | |
| `list` | `[1, "a"]` | `.add(x)`, `.pop()`, `.remove(index)`, `.sort()`, `.sort(f)` (by what `f` gives), `.reverse()`, `.map(f)`, `.filter(f)`, `.join(sep)`, `.slice(start, end?)`, `.get(i)`, `.clear()` |
| `map` | `{name: "Ada", "two words": 2}` | `.has(k)`, `.get(k, default?)`, `.keys()`, `.values()`, `.remove(k)` |

```ruby
user = {name: "Ada", address: {city: none}}
print user.address.city otherwise "unknown"
print user.phone otherwise "no phone"
print user.get("age", 0)
user.age = 36
print user.has("age")

numbers = [3, 1, 2]
numbers.sort()
print numbers.map(when(n): return n * 10 end)
print numbers.filter(when(n): return n is not 2 end)
print "{7 / 2} {6 / 2} {7 % 2} {2 ^ 10}"
print "Curly brackets in a text: \{like this\}"
```

```text
unknown
no phone
0
true
[10, 20, 30]
[1, 3]
3.5 3 1 1024
Curly brackets in a text: {like this}
```

## Errors, cleanup and promises

```ruby
to parse_age(n) needs {} fails {bad_age}:
    if n is less than 0:
        raise "bad_age: {n} is negative"
    end
    return n
end

try:
    parse_age(-1)
catch err:
    print err
end

to work():
    defer print "cleaned up"
    print "working"
end
work()

example parse_age(5) is 5

test "a negative age is refused":
    caught = false
    try: parse_age(-1) catch err: caught = err.contains("bad_age") end
    assert caught, "should fail"
end
```

```text
[line:3] bad_age: -1 is negative
working
cleaned up
```

- `defer` runs when the block around it ends, also after an error. For more than one line, write `defer:` with a block and `end`.
- `raise` takes a text that starts with a tag. `fails {tag}` promises which tags leave the function, `needs {fs}` what it reaches: `clock`, `dom`, `env`, `fs`, `io` (also `print`), `rand`, `run`. Write `needs` before `fails`. `kravo check` proves them; building does not.
- `test` and `example` run only under `kravo test`, never in a built program.
- `show x` prints the time, line, depth and type beside the value. Use it for debugging, `print` for output.

## Library

Built in: `len`, `type_of`, `text`, `num`, `range`, `input`. The rest needs `use`:

| Import | Has |
|---|---|
| `use math` | `PI`, `E`, `abs`, `sqrt`, `floor`, `ceil`, `round`, `min`, `max`, `clamp`, `pow`, `sin`, `cos`, `tan`, `log`, `exp` |
| `use json` | `parse(text)`, `stringify(value)` |
| `use random` | `seed(n)`, `int(low, high)`, `float()` |
| `use bit` | `band`, `bor`, `bxor`, `bnot`, `shl`, `shr`, `chr`, `float_bits`, `float_from_bits` |
| `use path` | `join(a, b)`, `dirname(p)`, `basename(p)`, `ext(p)`, `normalize(p)` |
| `use sys` | `args()`, `write(text)`, `eprint(text)`, `read_line()`, `time_ms()`, `monotonic_ms()`, `exit(code)`, `env(name)`, `run(program, args)` |
| `use sys.fs` | as `fs`: `read`, `read_lines`, `write`, `replace`, `append`, `read_bytes`, `write_bytes`, `exists`, `is_dir`, `size`, `list_dir`, `mkdir`, `remove`, `make_runnable`, `full_path` |
| `use sys.net` | as `net`, with `--allow-net`: `fetch("https://…")` gives `status`, `headers`, `bytes`, `text()`; `serve(port, answer)`, `connect(host, port)`, `listen(port)`, `wait(list)` |
| `use zip` | `files(bytes)`, `unpack(bytes, folder)`, `pack({"a.txt": "hi"})` |
| `use "./lib/str.kv" as str` | another file; the path is relative to the file that says `use` |

`sys.run("git", ["status"])` waits and gives `{code, output, error}`. No shell is involved. `random` gives the same numbers in every run until you call `seed`. What each function does is in [`docs/SPEC.md`](docs/SPEC.md#6-built-ins--standard-modules).

## What goes wrong most often

- `"age: " + 5` is an error. Write `"age: {5}"` or `text(5)`. Nothing is converted silently.
- Only double quotes make a text. `{` in a text starts an expression; write `\{` for the sign itself. A text may span lines.
- `xs + [4]` does not work on lists. Use `xs.add(4)`.
- `.sort()` and `.reverse()` change the list and give `none`. `.map()`, `.filter()` and `.slice()` give a new list.
- `ys = xs` is the same list, not a copy. `xs.slice(0)` copies.
- A missing map key or an index outside the list is an error. Use `otherwise`; for a map also `.get(k)` or `.has(k)`. On a list, `.get(9)` is an error too.
- `==` compares lists and maps by what they hold, but two models are equal only when they are the same one. Compare their fields.
- `p[name]`, `for each name in p`, `p.has(name)` and `p.keys()` reach the fields of a model by name; `f = p.win` is the method as a function that remembers `p`.
- Arguments by name work only in a call by plain name: `greet("Ada", greeting: "Hi")`, not `lib.greet(...)` or `player.win(...)`.
- `lib.count` is what the file had in `count` when it was loaded. For a value that changes, give the file a function. Do not call such a function `len`, `keys`, `values`, `has`, `get` or `remove`.
- Functions made in a `for each` all see its last value. `items.map(when(item): ...)` gives each its own `item`.
- `0`, `""`, `[]`, `{}` and `none` count as false. Ask `is none` or `is empty` when you mean that.
- `and`, `or` give one of the two values: `none or "x"` is `"x"`.
- In a function, assigning to a name that exists outside changes the outer one. Pick another name for a local.
- A line ends at its line break, except in a list, a map or the arguments of a call. A long sum cannot go on in the next line, not even in brackets.
- Words such as `test`, `end`, `match` and `print` are reserved, also as map keys: write `{"end": 1}`.
- What `catch err` gives is a text beginning with `[line:N] `. Look for the tag with `.contains`.
- A function without a name is `when(x): return x * 2 end`, with `return`; `to` always needs a name.

# Part 2: Working on this repository

## First

1. Read `AGENTS.md` (rules) and Part 1 of `docs/PLAN.md` (steps). Take the first step in "The order" (section GEC) that is not done, and only that one.
2. `bash scripts/build.sh`. It gets the released compiler (`bootstrap/seed.txt`), builds `k1`, then `./k2`, then `./kravo`.
3. Work in the open pull request to `main`, or open one as a draft ([CONTRIBUTING.md](CONTRIBUTING.md)). Do not touch `main`: a push there with a new version publishes a release.

## Where things are

```text
app.kv ─► compiler/lexer ─► parser ─► codegen ─► bytecode ─► native/hir ─► infer ─► lower ─► opt ─► regalloc ─► x64 or arm64 ─► elf ─► executable
                                                                             native/rt/*.kv (runtime) ─► rawlower ─┘
```

| Folder | What | May use new syntax and library functions? |
|---|---|---|
| `compiler/` | Lexer, parser, bytecode (`docs/GEC.md`), imports | No: the released compiler must read it |
| `native/` | Machine code and the runtime (`docs/NATIVE.md`) | No, the same |
| `cli/`, `check/`, `vm/` | The `kravo` command; `check` and `map`; the small VM | Yes |
| `kit/` | The quick build (`docs/NATIVE.md`); only `cli/` may import it | Yes |
| `bridge/` | Files of other languages, `use py`, the runner of tests | `read.kv`, `make.kv`, `calls.kv` and `names.kv` no, the rest yes |
| `tests/` | `cli.kv` the command, library and spoken forms; `programs.kv` runs programs; `compiler.kv` the bytecode; `random.kv` random programs; `keep.kv` changes in a program of 1,000 files; `speed.kv` | Yes |
| `apps/`, `examples/`, `benchmarks/`, `tools/` | Programs | Yes; most have the older spelling still |

### Which spelling where

Where the released compiler must read a file, use the older spelling; everywhere else the spoken forms. `tools/speak.kv` rewrites a program into them. `compiler/` and `native/` get that when the next release is the seed.

## Checks

Pick by what changed. Independent ones can run side by side.

| Changed | Run |
|---|---|
| anything | `bash scripts/prepush-check.sh` |
| `compiler/`, `native/` | `bash scripts/build.sh`, then `./programs --build "./k2 --check" --strict`, the same with `--build ./k2 --stress` (collects memory at every allocation), `./random-tests ./kravo --count 1000` and `./kravo run --allow-fs tests/compiler.kv` |
| the compiler's own output | `./k2 native/build.kv -o k3 --allow-fs; ./k3 native/build.kv -o k4 --allow-fs; cmp k3 k4` must find no difference |
| `cli/`, `check/`, the parser, the library, this page | `./cli-tests ./kravo`, or one part with `--only GROUP` |
| `kit/`, `compiler/`, `native/rt/` | `./programs --build "./kravo build --quick" --strict`, the same with `--stress` and with `--target arm64`, `./random-tests ./kravo --quick --count 1000`, `./keep-tests ./kravo`, and `./keep-tests ./kravo --large 250` when the layout changed |
| `vm/` | `./random-tests ./kravo --count 1000` and `./cli-tests ./kravo` |
| speed of compiling | `./k2 native/tests/scale.kv -o scale --allow-fs --allow-run && ./scale ./k2`; `native/tests/stages.kv` shows the time of each stage |
| speed of programs | `./speed ./kravo --old OLD_KRAVO` ([how](docs/BENCHMARKS.md)); drop the change if the gain is within the noise |
| `translate/` | `./programs --translate ./kravo --to js`, the same with `python`, `./random-tests ./kravo --to js --count 500`, and with `python` |
| `android/` | `./kravo test --allow-fs FILE`, `./android-tests ./kravo` ([how](docs/ANDROID.md)); after a change in `android/host/` first `./kravo run --allow-fs android/pack.kv` |
| the ARM64 part | CI, or `./programs --build "./k2 --target arm64"` with `qemu-aarch64` |

Build the test programs first: `for t in programs cli:cli-tests random:random-tests keep:keep-tests speed; do ./kravo build tests/${t%:*}.kv -o ${t#*:} --allow-fs --allow-env --allow-run; done`

- `tests/programs.kv` compares with `FILE.kv.out` and `FILE.kv.err`. If your output differs, your change is wrong, not the file. For a new program `--save` writes them; read them before you keep them.
- GitHub Actions decides. `bash scripts/ci-watch.sh` follows a run.

## Recipes

**A spoken form:**

1. Read it aloud. If nobody would say it, or a spoken form for it exists, stop.
2. In `compiler/parser.kv`, build the tree that the older spelling gives. Compare the word with `at_word`; do not reserve it. Every new recursion needs `enter()`, every operator `count_op()`.
3. Check that the words still work as names, and that no program that was valid changes its meaning.
4. Add a pair to `PAIRS` in `tests/cli.kv`, a rule to `tools/speak.kv`, a row to `docs/SPEC.md` and to the table above.

**A library function:**

1. The code goes into `native/rt/*.kv`, as `rt_...`. Its last parameter is `line` if it can raise an error.
2. Its parameter and result letters go into `native/rtsig.kv`.
3. Its Kravo name goes into the table in `native/lower.kv` (`SYS_RT`, `FS_RT` and so on) and its result type into `MODULE_FNS` in `native/infer.kv`.
4. A new kind of access to the system needs a permission of its own: `ALLOW_...` in `native/compile.kv` and a flag in `cli/build.kv`.
5. Add a test to `tests/cli.kv` and a line to `docs/SPEC.md`. Try it on both processors.

**A command or flag:** `cli/kravo.kv` chooses the command and holds the help. A failure is one line on stderr and exit code 1, or JSON with `--json`. Add a case to `tests/cli.kv`.

**Finishing a step of the plan:** wait for green CI on the pull request, then mark it in `docs/PLAN.md` (heading, Start here, Status) in a commit of its own.

## Traps

- Looking something up by walking a list costs nothing in a small program and minutes in a large one. Use a map.
- `k1` still has the machine code and runtime of the last release. Test a runtime change with `k2`.
- Files in `native/rt/` are read as text: each function needs its `end` alone on a line, so no functions on one line. They work with raw memory, and only the types in `rtsig.kv` protect you.
- An object that is used after an allocation must be known to the collector. `--stress` finds the ones that are not.
- What the native compiler cannot do, it must refuse with the line and the reason. Wrong output is worse than a refusal.
- `native/rtfiles.kv` and `native/rtcode.kv` are replaced while compiling; what is in the files is only a stand-in.
- A compiler carries the runtime as machine code. After a change to `native/`, run `scripts/build.sh`; building `kravo` once with an older `kravo` is not enough.
- `compiler/` and `native/` may use only what release 0.5.0 knows; the seed must be able to build them.
- Give no explicit `none` to a parameter with a default value in `compiler/` and `native/`: release 0.5.0 compiles that wrongly.
- What a program does must be the same in machine code and in `vm/`. Change both.

## Reporting

Say what changed, what was run, what failed and what was not checked. Do not claim that Kravo runs on a phone before someone has tried it.

## Documents

| File | Read it for |
|---|---|
| `docs/PLAN.md` | the steps, the decisions behind them, the status |
| `docs/SPEC.md` | the exact meaning of the language, every function, limits, `kravo.toml` |
| `docs/NATIVE.md` | the native compiler, its runtime, what it refuses, speed |
| `docs/GEC.md` | bytecode files |
| `docs/ARCHITECTURE.md` | which file does what |
| `docs/BENCHMARKS.md` | how to measure |
| `docs/LANGUAGES.md` | files of other languages in a program |
| `docs/ANDROID.md` | apps for Android: how to make one, how it works, what is checked |
| `docs/APPS.md`, `docs/PYTHON.md`, `docs/UI.md` | larger programs, `use py`, the UI experiment |
| `AGENTS.md` | the rules for contributors |

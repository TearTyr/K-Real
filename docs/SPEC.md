# Kravo Language Specification — v0.5

> ***"How you say it is how you code it."***

- **Extension:** `.kv` (compiled bundle: `.gec` v3, see `docs/GEC.md`). Files were called `.kr` up to release 0.5.0, and those still work.
- **Comments:** `#` to end of line
- **Blocks:** `:` to open, `end` to close
- **Safety:** Zero implicit type coercion (`5 + "hi"` errors cleanly), checked integer math (including `checked_rem`), bounded nesting/calls/memory, `--allow-fs` required for native file access.

## 1. Values & Types
| Type | Example | Methods |
|---|---|---|
| `int` | `42`, `-7` | 64-bit signed, overflow-checked |
| `float` | `3.14`, `0.5` | 64-bit IEEE-754 |
| `text` | `"hi"`, `"#{id}"` | `.len()`, `.upper()`, `.lower()`, `.contains(s)`, `.split(sep)`, `.trim()`, `.replace(from, to)`, `.starts_with(s)`, `.ends_with(s)`, `.slice(start, end?)`, `.code()`, `.bytes()` |
| `bool` | `true`, `false` | Truthiness: `false`, `none`, `0`, `0.0`, NaN, `""`, `[]`, `{}` are falsy |
| `none` | `none` | Absence of value |
| `list` | `[1, "a"]` | `.add(x)`, `.pop()`, `.remove(i)`, `.clear()`, `.len()`, `.get(i)`, `.join(sep)`, `.reverse()`, `.sort()`, `.slice(start, end?)`, `.map(fn)`, `.filter(fn)` |
| `map` | `{ id: 1 }` | Insertion-ordered; `.len()`, `.keys()`, `.values()`, `.has(k)`, `.get(k, default?)`, `.remove(k)` |
| `model` | `model Ticket:` | Lightweight named struct with optional defaults |
| `function` | `when f(a):` | First-class callable with fresh default params |
| `module` | `use math` | `math`, `bit`, `json`, `sys`, `fs` (`use sys.fs`), `random`, `dom` (`use web.dom`), or a file: `use "./lib.kv" as lib` |

Notes:
- `slice` is UTF-8 char-safe on `text`, supports negative indices, and clamps to `0..=len`.
- `list.sort()` mutates in place; allows all numbers (no `NaN`) or all `text`; errors on mixed types.
- `text.replace(from, to)` rejects an empty `from` pattern and enforces a 16 MiB size cap.

## 2. Variables, Constants & Modules
- `x = 10` (mutable), `const MAX = 100` (immutable).
- Compound assignment: `+=`, `-=`, `*=`, `/=` (vars, fields, indices).
- Scope: inside functions, params and new vars are local; assigning to an existing global or enclosing local updates it (closures capture). Loop (`for each`), `catch`, `model`, and `use` names are global at top level and local inside functions.
- Dotted imports bind the final segment: `use math` → `math`, `use sys.fs` → `fs`, `use web.dom` → `dom`.
- `use "./lib"` without an ending means `lib.kv`, or `lib.kr` when only that exists.

## 3. Operators (Lowest → Highest)
1. `or` (short-circuit)
2. `and` (short-circuit)
3. `not` (unary)
4. `==`, `!=`, `<`, `>`, `<=`, `>=`, `in`, `is none`, `is not none`, and the [spoken forms](#spoken-forms) with `is`
5. `otherwise`
6. `+`, `-` (`+` joins two `text` values)
7. `*`, `/`, `%` (integer `/` returns `int` if exact, else `float`)
8. unary `-`
9. `^` (right-associative, so `-2 ^ 2` is `-4`)
10. postfix `.field`, `.method(args)`, `[index]`, `(args)`

`a otherwise b` is `a`, or `b` when there is nothing at `a`: `print user.address.city otherwise "unknown"`.
- Nothing means `none`, a key that a map does not have, or an index outside a list or text, at any step of the path on the left. `0`, `false` and `""` are values, so they stay.
- `b` runs only when it is needed. `a otherwise b otherwise c` takes the first that is there.
- Every other mistake is still an error, such as a field that a model does not have.
- `otherwise` is not reserved: `otherwise = 5` still names a variable.

## 4. Output: `print` vs `show`
- `print expr` → raw, fast output (`text` unquoted).
- `show expr` → diagnostic output: `[elapsed_ms] [line:N] [depth:D] [type] value` (`text` quoted).

## 5. Control Flow, Loops, Functions & Models
- `if / elseif / else / end`, `match ... -> ... default -> ... end`.
- `for each` over a list visits the elements the list held when the loop started. Adding, removing or assigning elements in the body changes the list, not the loop. Text yields characters; maps yield keys.
- `for each item in expr: ... end`, `repeat N times: ... end`, `while cond: ... end`, `break`, `continue`.
- `when name(a, b = expr): ... return value end` (positional & named args; fresh defaults).
- `model Name: field; status = "open"; when method(): ... end end` (methods use `self`).
- `test "name": ... end` runs under `kreal test`.
- `try: ... catch err: ... end`, `assert cond, "msg"`.

### Spoken forms

These say the same thing as the older spelling beside them, in words you would use
aloud. Both give the same bytecode. Only `kravo` knows the spoken ones; the old `kreal`
does not.

| Say it | Older spelling |
|---|---|
| `to greet(name): ... end`, also for methods in a `model` | `when greet(name): ... end` |
| `else if late:` | `elseif late:` |
| `for each n from 1 to 10:` (both ends count) | `for each n in range(1, 11):` |
| `age is 18`, `age is not 18` | `age == 18`, `age != 18` |
| `age is at least 18`, `age is at most 18` | `age >= 18`, `age <= 18` |
| `age is more than 18`, `age is less than 18` | `age > 18`, `age < 18` |
| `name is in names`, `name is not in names` | `name in names`, `not name in names` |
| `names is empty`, `names is not empty` | `len(names) == 0`, `len(names) != 0` |
| `x is a text`, `x is not an int` | `type_of(x) == "text"`, `type_of(x) != "int"` |
| `first of names`, `last of names`, `length of names` | `names[0]`, `names[-1]`, `len(names)` |

```ruby
to greet(name):
    if name is empty:
        return "Hello, stranger!"
    end
    return "Hello, {name}!"
end

for each score in [72, 95]:
    if score is at least 90:
        print "Top score!"
    else if score is less than 75:
        print "Keep going"
    end
end
```

- Arithmetic and assignment keep their signs: `total += price * 2`.
- `is not` turns any of them around: `age is not at least 18`.
- `is` binds like `==`, so `x is a + 1` compares with `a + 1`. The part after `of` is a
  name with its fields, calls and indexes: `last of game.players` and
  `(length of names) + 1`, for which `length of names + 1` is enough.
- `is a` takes a type as [`type_of`](#6-built-ins--standard-modules) names it: `int`, `float`, `text`, `bool`,
  `list`, `map`, `function`, `model`, `instance`, `module`.
- `first of` and `last of` an empty list are an error, as `names[0]` is.
- No word here is reserved. `to = 5`, `first = xs[0]` and `x is a` with a variable `a`
  still work. For a variable called `empty`, write `x is (empty)`.
- A function without a name stays `when(x): return x * 2 end`.
- `tools/speak.kv` rewrites a program from the older spelling.

## 6. Built-ins & Standard Modules
- **Built-ins:** `len(x)`, `type_of(x)`, `text(x)`, `num(x)`, `range(end)` / `range(start, end)`, `input(prompt?)`.
- **`use math`:** `PI`, `E`, `abs`, `sqrt`, `sin`, `cos`, `tan`, `log`, `exp`, `clamp`, `floor`, `ceil`, `round` *(finite & `i64`-checked)*, `min`, `max`, `pow`.
- **`use bit`:** `band`, `bor`, `bxor`, `bnot`, `shl`, `shr` *(zero-fill)*, `chr`, `float_bits`, `float_from_bits`.
- **`use json`:** `parse`, `stringify`.
- **`use sys`:** `args()`, `time_ms()`, `env(key)` (needs `--allow-env`).
- **`sys.run(program, args)`** (needs `--allow-run`; native programs only): starts another program, waits for its end and gives `{code, output, error}`: `sys.run("git", ["status"]).output`.
  - The arguments are a list of texts and arrive as they are; no shell reads them. A name without `/` is looked up in `PATH`.
  - The program gets no input. A program ended by signal N has code 128 + N.
  - It raises an error if the program cannot start, or if its output is not UTF-8 or exceeds 16 MiB. A code other than 0 is not an error.
- **`use random`:** `seed`, `int`, `float`.
- **`use sys.fs` (requires `--allow-fs` on CLI; blocked on WASM):** `fs.read(path)`, `fs.write(path, data)`, `fs.append(path, data)`, `fs.exists(path)`, `fs.make_runnable(path)` (whoever may read the file may also run it), `fs.full_path(path)` (from `/`, without links; native programs only), `fs.list_dir(path)`, `fs.read_bytes(path)`, `fs.write_bytes(path, list)` *(ints 0–255)*.
- **`use web.dom` (browser/WASM host; blocked on CLI):** `dom.set_text(id, text)`, `dom.get_text(id)`, `dom.create(parent_id, tag, id, text)`, `dom.set_style(id, prop, val)`, `dom.clear(id)`, `dom.alert(msg)`, `dom.on_click(id, fn)`. *(Raw HTML injection is intentionally omitted.)*

## 7. Interactive REPL (`kreal repl [--allow-fs] [--allow-env]`)
- Keeps variables, constants, functions, and models across prompts.
- Auto-continues multi-line blocks until matching `end`.
- Prints `=> value` when the last statement is a non-`none` expression.
- Commands: `:help`, `:vars`, `:reset`, `:quit`.

## 8. Limits (v0.5)
- Source nesting 64 levels; 500 ops per statement; call depth 10,000; callbacks inside `map`/`filter` nest 40 deep; `range` 1,000,000 items.
- File I/O, `text.replace`, and `list.join` capped at 16 MiB; `fs.list_dir` capped at 10,000 entries; `input()` capped at 64 KiB.
- `text[i]`, `len(text)` and `text.slice(a, b)` count characters. Long strings build an index once, so later access takes constant time.
- Self-referential lists and maps are collected, and printing them is cycle-safe (`[1, [...]]`).
- Planned work is in `docs/PLAN.md`.

## 9. `needs` (capability clauses)

`when load(path) needs {fs}:` declares what a top-level function may reach:
`clock`, `dom`, `env`, `fs`, `io` (`print`, `show`, `input`), `rand` or `run`
(`sys.run`; `kreal check` does not know this one).
`needs {}` means no host access. It does not mean the function leaves lists or
globals unchanged.

`kreal check` enforces it. Running and building do not, and `--allow-fs`,
`--allow-env` and `--allow-run` remain the runtime sandbox.

A file that uses `needs` must keep every call visible:

- no file imports
- no functions as values; lambdas only inside `map()` and `filter()`
- a `needs` function calls only other `needs` functions, pure built-ins and
  module members, not model methods
- model field defaults are literals


## 10. `provide` (stand-in services for tests)

`test "saves" provide {fs}:` runs that one test against an empty in-memory
filesystem, so it needs no `--allow-fs` and touches no real file. `clock` stops
time. Only `fs` and `clock` are supported, and only on `test` blocks. Code
outside the test, including the file's top level, still uses the real host.
`.gec` files do not carry `provide`; run tests from source.

## 11. `defer` and `raise`

`defer <statement>`, or `defer:` … `end`, runs when the enclosing block ends:
falling through, `return`, `break`, `continue` or an error. Several run last
first. A returned value is computed before cleanup runs. An error raised by
cleanup replaces the one in flight. Cleanup cannot contain `return`, `break`,
`continue`, `defer`, `const`, `use`, `model` or `test`. Fuel exhaustion and
other errors that `try` cannot catch skip cleanup.

`raise "message"` (or `raise name`) raises a runtime error that `try` catches.

Neither word is reserved. Both use the `Raise` instruction, which older binaries
reject when loading a `.gec` that contains it.

## 12. `fails` (error clauses)

`when f(x) needs {} fails {bad_input}:` lists the tags the function may `raise`.
A tag is the word before `:` in the raised text, as in `raise "bad_input: {x}"`.
It comes after `needs` when both are present. `kreal check` rejects a tag that
can escape undeclared; errors caught by `try` do not escape. It tracks `raise`
only, not runtime errors such as division by zero, a failed `assert` or a
missing file. The visibility rules listed under `needs` apply.

There is no `?` operator: errors already propagate to the caller.

## 13. `comptime`

`comptime 60 * 60 * 24` is computed by the compiler. It takes `+ - * %` over
whole-number literals, must start with a number, and covers the rest of the
expression. Overflow and `% 0` are compile errors. It cannot call functions or
read names.

## 14. `kreal map --caps`

Prints each top-level function's `needs` and `fails` clauses (`?` if absent) and
the capabilities its own body uses directly. Calls are not followed.

## 15. `example`

`example double(2) == 4` desugars in the parser to a `test` block containing a
single `assert`. It is skipped by `kreal run`, executed by `kreal test`, and
must appear at top level (not inside functions or `defer`). The word `example`
is not reserved, so `example = 1` and `example()` remain valid.

## Additions: input, output, formatting and Python

- `input(prompt?)` returns the next line, or `none` at end of input.
- `sys.write(text)` writes without a newline (`io` capability).
- `kravo fmt [--write | --check] file.kv...` sets the indentation and nothing else.

## Projects: `kravo.toml`

`build` and `doc` (and in `kreal`, `run`, `test` and `check`) use the manifest's `entry` when no file is
named. Without a manifest or an `entry`, that is `main.kv`. Only the current folder
is searched. `kravo` reads `kreal.toml` where there is no `kravo.toml`; `kreal` knows
only `kreal.toml`.

```toml
name = "my-app"
version = "0.1.0"
entry = "src/app.kv"
```

- Values are text in double quotes, without `\`. `#` starts a comment.
- Other keys are ignored, and `kravo doctor` lists them. Everything from the first
  `[table]` on is left for later versions.
- The manifest cannot grant permissions. `--allow-fs` and the others stay flags.
- `kravo build --changed` caches in `.kravo/cache` and does not rewrite an identical
  output. `kravo clean [--dry-run]` deletes that cache, the entry's `.gec` and its
  executable if `kravo` made it, and nothing else.
- `kravo doc [file.kv] [-o out.md]` lists public functions, models and constants with
  the comment lines directly above them. Names starting with `_` are left out.
- Under `--json`, `check`, `build` and `test` print errors found in the program as
  `{"col", "error", "kind", "line", "ok": false, "path"}` on stdout and exit 1.
  `doctor --json` prints its checks, and fails only on a project it cannot use.
- `use py` calls Python with `--allow-py` (`py` capability). See [PYTHON.md](PYTHON.md).

## Memory

- Values may use 1 GB by default; `--max-memory MB` on `run` and `test` changes it.
  Going over raises a catchable `Memory limit` error at the next safe point.
- The limit covers values and map keys, not the interpreter itself or temporary
  copies, so the process can briefly use more.
- Map keys stay in memory until the program ends, even after `remove`.
- `s = s + piece` takes time proportional to `piece` once `s` is 256 bytes long.
  `map.remove` takes constant time on average.
- `==` compares structure at any depth, including cyclic data. Two cyclic values
  are equal when no path through them finds a difference.

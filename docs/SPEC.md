# Kravo Language Specification

> ***"How you say it is how you code it."***

This page describes the language as `kravo` has it, in version 0.6.0-dev. To learn the language, start with [`SKILL.md`](../SKILL.md).

- **Files:** `.kv`, in UTF-8. They were called `.kr` up to release 0.5.0, and those still work. Compiled bytecode is `.gec` ([GEC.md](GEC.md)).
- **Comments:** `#` to the end of the line.
- **Blocks:** `:` opens a block, `end` closes it. Spaces at the start of a line have no meaning.
- **Lines:** a line break ends a statement, and so does `;`. A list, a map and the arguments of a call may go on over several lines, and may end with a comma. An expression in brackets, such as `(a + b)`, may not.
- **Safety:** types are never changed for you (`5 + "hi"` is an error). Whole numbers that grow past 64 bits are an error. Nesting, calls and memory have [limits](#8-limits). A program needs a permission to touch files, environment variables or other programs.

## 1. Values & Types
| Type | Example | Methods |
|---|---|---|
| `int` | `42`, `-7` | 64-bit signed, overflow-checked |
| `float` | `3.14`, `0.5` | 64-bit IEEE-754 |
| `text` | `"hi"`, `"Hello, {name}!"` | `.len()`, `.upper()`, `.lower()`, `.contains(s)`, `.split(sep)`, `.trim()`, `.replace(from, to)`, `.starts_with(s)`, `.ends_with(s)`, `.slice(start, end?)`, `.code()`, `.bytes()` |
| `bool` | `true`, `false` | In a condition, `false`, `none`, `0`, `0.0`, NaN, `""`, `[]` and `{}` count as false, everything else as true |
| `none` | `none` | Nothing there |
| `list` | `[1, "a"]` | `.add(x)`, `.pop()`, `.remove(i)`, `.clear()`, `.len()`, `.get(i)`, `.join(sep)`, `.reverse()`, `.sort(fn?)`, `.slice(start, end?)`, `.map(fn)`, `.filter(fn)` |
| `map` | `{id: 1, "two words": 2}` | Keys are text and keep the order in which they came. `.len()`, `.keys()`, `.values()`, `.has(k)`, `.get(k, default?)`, `.remove(k)` |
| `model` | `model Ticket:` | Named fields with defaults, and methods |
| `function` | `to f(a):`, `when(x): return x end` | Can be stored and passed on like any value. Defaults are made anew for each call |
| `module` | `use math` | One of the [standard modules](#6-built-ins--standard-modules), or a file: `use "./lib.kv" as lib` |

Notes:
- Counting starts at 0. A negative index counts from the end: `xs[-1]` is the last one.
- A place that a list or text does not have is an error, both as `xs[9]` and as `xs.get(9)`. So is a key that a map does not have, as `m.k` and as `m["k"]`. But `m.get(k)` gives `none` then, or the default you pass, and [`xs[9] otherwise 0`](#3-operators-lowest--highest) gives `0`.
- `slice(start, end?)` leaves out `end`. It counts characters, not bytes, takes negative numbers, and gives less when there is less.
- `.sort()`, `.reverse()`, `.add(x)` and `.clear()` change the list itself and give `none`. `.sort()` takes a list of numbers (without NaN) or a list of texts, not a mix. `.sort(f)` sorts by what `f` gives for each element, once for each and with the same rule: `people.sort(when(p): return p.age end)`. Equal ones keep their order.
- `.remove(i)` gives the element and takes it out. A list is a good queue: `add` at the end and `remove(0)` at the front take the same short time, however long the list is.
- `.map(f)`, `.filter(f)` and `.slice(...)` give a new list. `list + list` is an error.
- `.replace(from, to)` refuses an empty `from`.
- `.code()` is the number of the one character in a text, and `bit.chr(n)` the way back. `.bytes()` gives the UTF-8 bytes as a list.
- A second name for a list, map or model is the same one, not a copy: after `b = a`, a change to `b` shows in `a`.
- `==` compares lists and maps by what they hold, at any depth. Two models are equal only when they are the same one, and so are two functions.
- `<` and `>` compare numbers with numbers and texts with texts. Anything else is an error.
- Text can hold `{...}` with any expression inside, and line breaks. Write `\{` for a curly bracket, `\"` for a quote, and `\n`, `\t`, `\r`, `\\`. There are no single quotes.

## 2. Variables, Constants & Modules
- `x = 10` can change later. `const MAX = 100` cannot be set again, but a list in it can still be changed.
- `+=`, `-=`, `*=` and `/=` work on names, fields and indexes.
- A name is made of `A`-`Z`, `a`-`z`, `0`-`9` and `_`, and does not start with a digit.
- These words are reserved: `and`, `assert`, `break`, `catch`, `const`, `continue`, `default`, `each`, `else`, `elseif`, `end`, `false`, `for`, `if`, `in`, `is`, `match`, `model`, `none`, `not`, `or`, `print`, `repeat`, `return`, `show`, `test`, `times`, `true`, `try`, `use`, `when`, `while`. No other word is, `to`, `raise`, `defer` and `otherwise` included.
- **Scope.** In a function, its parameters and new names belong to that call. Setting a name that already exists outside the function changes the one outside. The names of `for each`, `catch`, `model` and `use` follow the same split: global at the top of a file, local in a function.
- A function without a name (`when(x): ...`) and one inside another function can use and change the names around them. A `for each` has one variable for all its turns, so functions made in the loop all see the last value.
- `use math` gives the name `math`, `use sys.fs` the name `fs`, `use web.dom` the name `dom`. A name that is not a module is an error before the program starts, also in a function that nothing calls: `Unknown module 'fs' (Did you mean 'sys.fs'?)`.
- `use "./lib.kv" as lib` loads a file of your own, relative to the file that says it. Without `as`, the name comes from the file. A file runs once, however often it is used. `lib` itself is a value too: a map of its names, which nobody can change. Files that use each other in a circle are an error.
- `use "./lib"` without an ending means `lib.kv`, or in `kravo` also `lib.kr` when only that exists.
- `lib.name` is what `name` held when the file had finished loading. When the file sets it again later, give the file a function that returns it. `lib.name = 5` does not work in native programs ([what they refuse](NATIVE.md#what-it-refuses)).
- Do not call a function of a file `len`, `keys`, `values`, `has`, `get` or `remove`. Behind the name of the file, these are the methods of a map.
- `use "./stats.py" as stats` loads a file of [another language](#files-of-other-languages).

## 3. Operators (Lowest → Highest)
1. `or` (gives the first value that counts as true, else the last one; looks at the right side only if it must)
2. `and` (gives the first value that counts as false, else the last one; the same)
3. `not`
4. `==`, `!=`, `<`, `>`, `<=`, `>=`, `in`, `is none`, `is not none`, and the [spoken forms](#spoken-forms) with `is`
5. `otherwise`
6. `+`, `-` (`+` joins two `text` values)
7. `*`, `/`, `%` (`/` between whole numbers gives an `int` if it comes out even, else a `float`: `6 / 2` is `3`, `7 / 2` is `3.5`)
8. `-` in front of a value
9. `^` (from the right: `2 ^ 3 ^ 2` is `512`, and `-2 ^ 2` is `-4`)
10. postfix `.field`, `.method(args)`, `[index]`, `(args)`

`a otherwise b` is `a`, or `b` when there is nothing at `a`: `print user.address.city otherwise "unknown"`.
- Nothing means `none`, a key that a map does not have, or an index outside a list or text, at any step of the path on the left. `0`, `false` and `""` are values, so they stay.
- `b` runs only when it is needed. `a otherwise b otherwise c` takes the first that is there.
- Every other mistake is still an error, such as a field that a model does not have.
- `otherwise` is not reserved: `otherwise = 5` still names a variable.

Dividing by zero is an error, for `float` too.

## 4. Output: `print` vs `show`
- `print x` writes the value and a line break. Text has no quotes around it.
- `show x` is for finding mistakes: `[time since the start] [line] [call depth] [type] value`, such as `[0.022ms] [line:2] [depth:0] [int] 4`. Text has quotes.
- Both take one value. For several, use a text: `print "{a} {b}"`.
- `sys.write(x)` writes without a line break.

## 5. Control Flow, Loops, Functions & Models
```ruby
model Player:
    name
    points = 0

    to win(amount = 1):
        self.points += amount
    end
end

to medal(points):
    match points:
        0 -> return "nothing yet"
        1 -> return "bronze"
        default -> return "gold"
    end
end

players = [Player("Ada"), Player(name: "Linus", points: 1)]
players[0].win(3)
for each p in players: print "{p.name}: {medal(p.points)}" end

left = 3
while left is more than 0:
    left -= 1
    if left is 1: break end
end
repeat 2 times: print "again" end

try:
    assert left is 5, "left is {left}"
catch err:
    print err
end
```

- `if ...: ... else if ...: ... else: ... end`.
- `match value: ... end` has a line `value -> statement` for each case. If none fits, `default` runs, or nothing when there is no `default`.
- `for each item in xs: ... end`, `for each n from 1 to 10: ... end`, `repeat 3 times: ... end`, `while cond: ... end`. `break` leaves a loop and `continue` starts its next turn.
- `for each` over a list visits what the list held when the loop started. Adding, removing or setting elements in the body changes the list, not the loop. Over a text it gives the characters, over a map the keys.
- `to name(a, b = 1): ... return value end`. Arguments go by position, and in a call by plain name also by name: `name(1, b: 5)`. A call with a dot, such as `player.win(3)` or `lib.name(1)`, takes them by position only.
- A default is worked out anew for each call and can use the parameters before it. Without `return` a function gives `none`.
- A function must be there before a line at the top of the file calls it. Inside a function you may call one that comes later.
- `model Name: field; status = "open"; to method(): ... end end`. A field without a default must be given: `Name(1)` or `Name(field: 1)`. Methods reach the fields through `self`.
- The fields of a model can be reached by a name in a text, with the words of a map: `p["x"]`, `p["x"] = 5`, `for each name in p` (in the order of the model), `"x" in p`, `p.has("x")` and `p.keys()`. A field that the model does not have is an error, and none can be added. A method of its own named `has` or `keys` wins.
- A method without its parentheses is a function that remembers its instance: after `size = p.size`, `size()` is `p.size()`. It can be given on, kept in a list or map, and used with `map` and `filter`. Each `p.size` makes a new one, so `p.size == p.size` is `false`. A field of the same name wins. `p["size"]` and `p.has("size")` are about fields only.
- `try: ... catch err: ... end`. `err` is a text that starts with `[line:N] `.
- An error that nobody catches ends the program with exit code 1. It is told as `RuntimeError at line 3:1 — Division by zero`, with that line of the main file and the calls that led there. An error in another file names the file instead: `RuntimeError at line 3:1 — lib.kv: Division by zero`, and in the calls `in half (line 3 of lib.kv)`. The path is as the folder of the main file sees it. A compiler's error in another file names it in the same way; a circle of files is told by the file that closes it. A `.gec` file does not keep the names of files.
- `assert cond` or `assert cond, "message"` is an error when `cond` counts as false.
- `test "name": ... end` holds a test. `kravo test` runs it after the program itself; a normal run skips it.

### Spoken forms

These say the same thing as the older spelling beside them, in words you would use
aloud. Both give the same bytecode. New programs use the spoken form.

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
**Built-ins** are always there:

| Function | Gives |
|---|---|
| `len(x)` | The number of characters, elements or keys |
| `type_of(x)` | The type as a text: `"int"`, `"float"`, `"text"`, `"bool"`, `"none"`, `"list"`, `"map"`, `"function"`, `"model"` (the model itself), `"instance"` (one made from it), `"module"` |
| `text(x)` | The value as `print` shows it |
| `num(x)` | The number in a text, as `int` or `float`. An error if there is none |
| `range(end)`, `range(start, end)` | A list of whole numbers from 0 or `start`, without `end` |
| `bytes(n)`, `bytes(list)` | A list of `n` zeros, or of the same numbers, that takes one byte for each: see below |
| `input(prompt?)` | The next line of input without its line break, or `none` at the end |

**Lists of bytes** are for pictures, sound and files. `bytes(n)` makes one with up to 1,073,741,824 zeros at once. It is a list in every way: `type_of` says `"list"`, it has all methods of a list, `slice` gives bytes again, `map` and `filter` give usual lists, and it is equal to a usual list with the same numbers. Two things are different:

- An element is a whole number from 0 to 255. Everything else is an error where it is written, and nothing is cut off: `A byte is a whole number from 0 to 255, got 256`.
- Where one variable, field or element can hold both bytes and usual lists, the program works, but `kravo build` cannot give it its best code; it says so and names the line. For nothing yet, take `none` or `bytes(0)`, not `[]`.

A program that has a name `bytes` of its own keeps it.

The rest comes with `use`:

**`use math`**

| Function | Gives |
|---|---|
| `PI`, `E` | The two constants |
| `abs(x)`, `min(a, b)`, `max(a, b)`, `clamp(x, low, high)` | The same type as what goes in |
| `floor(x)`, `ceil(x)`, `round(x)` | An `int`; an `int` stays as it is, and a number that does not fit in 64 bits is an error. `round` takes halves away from zero: `2.5` gives 3, `-2.5` gives -3 |
| `sqrt(x)`, `pow(x, y)`, `exp(x)`, `log(x)` | A `float`. `log` is the natural logarithm |
| `sin(x)`, `cos(x)`, `tan(x)` | A `float`. Angles are in radians |

**`use bit`** works on the 64 bits of an `int`: `band`, `bor`, `bxor`, `bnot`, `shl(x, n)`, `shr(x, n)` (fills with zeros). `chr(n)` gives the character with that number. `float_bits(x)` and `float_from_bits(n)` go from a `float` to its bits and back.

**`use json`**: `parse(text)` and `stringify(value)`. `null` is `none`, and a model becomes a map of its fields. A value that contains itself, a function, and more than 64 levels of nesting are errors.

**`use random`**: `int(low, high)` with both ends, `float()` from 0 up to but not 1, and `seed(n)` with an `int`. The numbers are the same in every run until you give another seed, for example `random.seed(math.floor(sys.time_ms()))`. They are not fit for passwords.

**`use path`** takes texts apart and does not look at the disk: `join(a, b)` (gives `b` when `b` starts with `/`), `dirname(p)`, `basename(p)`, `ext(p)` (without the dot, `""` if there is none), `normalize(p)` (removes `.` and `..`, turns `\` into `/`).

**`use sys`**

| Function | Does |
|---|---|
| `args()` | The arguments of the program, as a list of texts |
| `read_line()` | Like `input()` |
| `write(x)`, `eprint(x)` | Writes without a line break; writes a line to standard error |
| `time_ms()`, `monotonic_ms()` | Milliseconds since 1970; milliseconds since the program started. Both are a `float` |
| `exit(code?)` | Ends the program, with a code from 0 to 255 |
| `env(name)` | An environment variable, or `none` (needs `--allow-env`) |
| `run(program, args)` | Runs another program to its end (needs `--allow-run`) |
| `start(program, args)` | Starts another program that runs beside this one, and gives its number (needs `--allow-run`) |
| `send(n, text)` | Sends it the text as it is; a line needs its `\n` |
| `receive(n)` | The next line that it prints, without the end of the line, or `none` when there is no more |
| `finish(n)` | Tells it that nothing more comes, waits for its end and gives its exit code |
| `stop(n)` | Ends it at once |

`sys.run` waits for the end of the program and gives `{code, output, error}`: `sys.run("git", ["status"]).output`.
  - The arguments are a list of texts and arrive as they are; no shell reads them. A name without `/` is looked up in `PATH`.
  - On Windows the name may leave out `.exe`. `.bat` and `.cmd` files are refused: no safe way to give them arguments exists.
  - The program gets no input. A program ended by signal N has code 128 + N.
  - It raises an error if the program cannot start, or if its output is not UTF-8 or exceeds 16 MiB. A code other than 0 is not an error.

`sys.start` is for a talk with a program: `cat = sys.start("cat", [])`, `sys.send(cat, "hi\n")`, `print sys.receive(cat)`, `sys.finish(cat)`. What it writes to its error output goes to the one of this program. After `finish` and `stop`, the number is no longer good.

**`use sys.fs`** gives the name `fs` (all of it needs `--allow-fs`; not in the browser)

| Function | Does |
|---|---|
| `read(path)`, `read_lines(path)` | The text of a file; its lines without line breaks |
| `write(path, text)`, `append(path, text)` | Writes a new file or replaces the old one; adds to the end |
| `replace(path, text)` | Writes the file so that it is never half written: also after a crash or a power cut, the old text is there or the new one. It is slower than `write`, because it waits for the disk |
| `read_bytes(path)`, `write_bytes(path, list)` | The same with numbers from 0 to 255 |
| `exists(path)`, `is_dir(path)`, `size(path)` | Is anything there; is it a folder; how many bytes |
| `list_dir(path)` | The names in a folder, sorted |
| `mkdir(path)` | Makes a folder and those above it. One that is there already is fine |
| `remove(path)` | Removes a file or an empty folder |
| `make_runnable(path)` | Whoever may read the file may also run it |
| `full_path(path)` | The path from `/`, without links |

On Windows a path may have `/` or `\`, and a drive (`C:/work`). Names that the functions give have `/`.

**`use sys.net`** gives the name `net` (all of it needs `--allow-net`)

```ruby
page = net.fetch("https://example.org")
print page.status
print page.headers["content-type"]
print page.text()
```

| Function | Does |
|---|---|
| `fetch(address, options = {})` | What an `https://` or `http://` address has: `status`, `headers` (names in small letters), `bytes`, `address` (where it came from at last) and `text()` |
| `serve(port, answer, host = "127.0.0.1")` | Answers requests without an end. `answer` gets `method`, `path`, `headers`, `bytes` and `text()`, and gives text, a list of bytes, or `{status: 404, headers: {}, body: "no"}` |
| `connect(host, port, secure = false, seconds = 30)` | A connection to another computer, with TLS if `secure` is `true` |
| `listen(port, host = "127.0.0.1")` | Waits for connections; port 0 takes a free one, which `.port` tells. Only this computer can connect, unless `host` is `"0.0.0.0"` or an address of this computer in its network |
| `wait(list, seconds = none)` | The first of these connections and servers that has something, or `none` after that time |

- A connection has `write(text or bytes)`, `read()` (the bytes that came, `[]` when the other side has ended), `read_line()` (`none` at the end) and `close()`. A server has `accept(seconds = none)` and `close()`.
- `fetch` has the options `method`, `headers`, `body`, `seconds` (to wait for each part, 30) and `most` (bytes, 268435456). It follows up to 10 redirects, but never from `https` to `http`. A status such as 404 is no error; no answer, or half of one, is. It uses the proxy of `https_proxy`, `http_proxy` and `no_proxy`.
- TLS is version 1.3 only, and the certificates are those that the system trusts, or those in the file that `SSL_CERT_FILE` names. A certificate that is too old, for another name or signed by a stranger is an error, and nothing turns that off. Whether a certificate was called back is not checked. Kravo's TLS is its own work, and nobody from outside has examined it yet.
- Files with many bytes need much memory: a list has 8 bytes for each.

**`use zip`** reads and writes ZIP files

| Function | Does |
|---|---|
| `files(bytes)` | The bytes of each file in it by its name: `{"a/b.txt": [104, 105]}` |
| `unpack(bytes, folder)` | Writes them into a folder and gives their names (needs `--allow-fs`) |
| `pack(files)` | The bytes of a ZIP file with these files: text or bytes by name. The same files always give the same bytes |

A damaged file is an error, and so is a name that leads out of the folder. Passwords, files in several parts and ZIP files over 4 GB are not supported.

**`use py`** calls Python and needs `--allow-py` ([PYTHON.md](PYTHON.md)).

**Only in the browser**, `use web.dom` has `dom.set_text(id, text)`, `dom.get_text(id)`, `dom.create(parent_id, tag, id, text)`, `dom.set_style(id, prop, value)`, `dom.clear(id)`, `dom.alert(text)` and `dom.on_click(id, f)`. For a field where people write, `get_text` and `set_text` mean what stands in it. There is no way to put raw HTML into a page, on purpose.

## 7. Interactive REPL

`kravo repl [--allow-fs] [--allow-env] [--allow-run] [--allow-net]` runs what you type, line by line.

- Keeps variables, constants, functions, and models across prompts.
- Waits for the `end` of a block before it runs it.
- Prints `=> value` when the last statement is an expression and not `none`.
- Commands: `:help`, `:vars`, `:reset`, `:quit`.

## 8. Limits

| What | Limit |
|---|---|
| Blocks and brackets inside each other | 64 |
| Operations in one statement | 500 |
| Local names and intermediate results in one function | 250, so one long sum can add about 250 parts |
| Calls inside each other | 10,000, and 40 through `map` and `filter` |
| Elements of a `range` as a list; `for each i in range(...)` makes no list and has no limit | 1,000,000 |
| One file, one JSON text, and a text made by `replace` or `join` | 16 MiB |
| Names that `fs.list_dir` gives | 1,000,000 |
| One line of input | 64 KiB. The rest of a longer line comes with the next call |
| Memory | 1 GB, see [Memory](#memory) |

## 9. `needs` (capability clauses)

`to load(path) needs {fs}:` declares what a top-level function may reach:
`clock`, `dom`, `env`, `fs`, `io` (`print`, `show`, `input`), `net`, `py`, `rand` or `run`
(`sys.run` and the rest that starts programs).
`needs {}` means no host access. It does not mean the function leaves lists or
globals unchanged.

`kravo check` enforces it. Running and building do not. What a
program may really do is decided by `--allow-fs`, `--allow-env`, `--allow-run` and `--allow-net`.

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
Every such test starts with no files; all of them together may hold 16 MiB.
`fs.list_dir` names files and folders in alphabetical order, as on a real disk.
`.gec` files do not carry `provide`; run tests from source.

## 11. `defer` and `raise`

`defer <statement>`, or `defer:` … `end`, runs when the enclosing block ends:
falling through, `return`, `break`, `continue` or an error. Several run last
first. A returned value is computed before cleanup runs. An error raised by
cleanup replaces the one in flight. Cleanup cannot contain `return`, `break`,
`continue`, `defer`, `const`, `use`, `model` or `test`. Errors that `try` cannot
catch skip cleanup, such as running out of `kravo run --fuel`.

`raise "message"` (or `raise name`) raises a runtime error that `try` catches. What
follows must start with a text or a name: `raise "bad: " + reason`.

Neither word is reserved.

## 12. `fails` (error clauses)

`to f(x) needs {} fails {bad_input}:` lists the tags the function may `raise`.
A tag is the word before `:` in the raised text, as in `raise "bad_input: {x}"`.
It comes after `needs` when both are present. `kravo check` rejects a tag that
can escape undeclared; errors caught by `try` do not escape. It tracks `raise`
only, not runtime errors such as division by zero, a failed `assert` or a
missing file. The visibility rules listed under `needs` apply.

There is no `?` operator: errors already propagate to the caller.

## 13. `comptime`

`comptime 60 * 60 * 24` is computed by the compiler. It takes `+ - * %` over
whole-number literals, must start with a number, and covers the rest of the
expression. Overflow and `% 0` are compile errors. It cannot call functions or
read names. `print comptime (5 + 1) * 2` is not `comptime`, because it starts with a bracket.

## 14. `kravo map --caps`

Prints each top-level function's `needs` and `fails` clauses (`?` if absent) and
the capabilities its own body uses directly. Calls are not followed.

## 15. `example`

`example double(2) is 4` is a short way to write a `test` block with one `assert`.
`kravo test` runs it, a normal run skips it. It must stand at the top level, not
inside functions or `defer`. The word `example` is not reserved, so `example = 1`
and `example()` remain valid.

## At the same time

```ruby
at the same time:
    a = slow_work(numbers)
    b = stats.mean(numbers)
end
pages = links.map(fetch) at the same time
```

The block does all its lines at once and goes on when the last is done; `.map(f) at the same time` does the same with the elements of a list. Each piece of work runs in a copy of the program, one for each core, so two can never get in each other's way: nobody needs locks.

- Only results come back: numbers, texts, `true`, `false`, `none`, lists and maps of them. A model comes back as a map. What a function changes, such as a global, changes in the copy alone. A function as a result is an error.
- A block has only lines such as `name = ...`. A line cannot use a name that another line of the block sets, and `xs.pop()` and `xs.remove(0)` are refused, as they would change only the copy.
- What the pieces print comes in the order of the lines, as if they had run in turn. So does an error: it is the first one in this order, with its line, and nothing later is printed. The later pieces have run all the same.
- A line that calls a [file of another language](#files-of-other-languages) directly, as `b` above, works out the arguments and asks the program of that file, which goes on with its state. Called from a piece of work in Kravo, the file is started anew for that copy.
- It pays when the work takes longer than a millisecond: four copies take about 0.4 ms by themselves, and 10 ms when the program uses 200 MB. With `random`, each line and each element has numbers of its own, the same in every run. One copy may do several elements of a `.map(f)`, so an element can see what `f` changed for another: do not build on that. With `--fuel` and in a `.gec` file the work is done in turn, with the same results.

## Files of other languages

`use` can name a file in Python, JavaScript, TypeScript, Lua, Ruby, PHP, Perl, shell, C, C++, Rust, Go, Zig, Java or C#; its ending says which. [LANGUAGES.md](LANGUAGES.md) has an example of each and what must be installed.
- The file runs in a program of its own from `use` to the end, so it needs `--allow-run` and keeps its state. It works in compiled programs only, not with `--fuel`, `--mutate` or in a `.gec` file.
- Numbers, texts, `true`, `false`, `none`, lists and maps are copied in both directions. Anything else stays there, and the program gets something that stands for it.
- An error or a crash there is an error here, and `catch` gets it. After a crash, the next call starts the file anew.
- A name that is a word of Kravo or a method of a map gets a `_` at its end: `it.times_(3, 4)`, `it.get_(1)`.
- A function that cannot be found by reading the file is an error when building. `it.call("name", [1, 2])` calls one that is only made while the file runs.

## Projects: `kravo.toml`

`run`, `test`, `check`, `build` and `doc` use the manifest's `entry` when no file is
named. Without a manifest or an `entry`, that is `main.kv`. Only the current folder
is searched. `kreal.toml`, from before release 0.6.0, counts where there is no
`kravo.toml`.

```toml
name = "my-app"
version = "0.1.0"
entry = "src/app.kv"
```

- Values are text in double quotes, without `\`. `#` starts a comment.
- Other keys are ignored, and `kravo doctor` lists them. `[packages]` and `[steps.name]` are
  explained below; any other `[table]` is left for later versions.
- The manifest cannot grant permissions. `--allow-fs` and the others stay flags.
- `kravo run` and `kravo test` keep the program they made in `~/.cache/kravo/run` (`KRAVO_CACHE` names
  another folder), which only you can read, and start that the next time if nothing changed.
- There is one build. `kravo run` and `kravo test` start a program of more than 40 KB, with its files, at
  once: what changed is compiled in one pass, and a second later its fastest code is made in the background
  and used from the next start on. `kravo build` always makes the fastest code. All of it prints the same.
- `kravo get` fetches the packages that are not here yet, see below.
- `kravo run --watch` starts the program, and starts it again each time one of its files is saved.
  A program that still runs is ended first. An error in the source is shown, and the next save
  tries again. Not for `.gec` files and `--fuel`.
- What `run` and `test` keep has a limit: 2 GB for the programs and 2 GB for the parts, or twice what
  the program needs, and 500 programs. What was used longest ago goes first. `KRAVO_CACHE_MB` sets
  another limit in megabytes.
- `kravo build --small` makes a file of a third to a sixth of the size, which unpacks itself
  into memory at each start. The program does the same. A start takes longer: about 3 ms for
  a small program, 50 ms for one of 5 MB. A file that would not get smaller stays as it is.
- `kravo build --changed` caches in `.kravo/cache` and does not rewrite an identical
  output. `kravo clean [--dry-run]` deletes that cache, the entry's `.gec`, its
  executable if `kravo` made it, and what `run` and
  `test` keep, and nothing else.
- `kravo doc [file.kv] [-o out.md]` lists public functions, models and constants with
  the comment lines directly above them. Names starting with `_` are left out.
- Under `--json`, `check`, `build` and `test` print errors found in the program as
  `{"col", "error", "kind", "line", "ok": false, "path"}` on stdout and exit 1.
  `doctor --json` prints its checks, and fails only on a project it cannot use.
- `kravo fmt [--write | --check] file.kv...` sets the indentation, trailing spaces and the
  final line break, and nothing else. It leaves a file alone when its blocks or brackets do
  not balance.
- `kravo translate [file.kv] --to js|python [--allow-fs] [--allow-env] [--allow-run] [-o out]`
  writes the program in that language, as one file that needs nothing else and prints the
  same. What it cannot translate it refuses with the line ([TRANSLATE.md](TRANSLATE.md)).

### Packages

```toml
[packages]
shapes = "../shapes"
words = "https://github.com/ada/words v1.2.0"
```

- `use "shapes"` loads the `entry` of the package, `use "shapes/area.kv"` another file of it. The name in the manifest counts, also before a folder of this name beside the file. A package is a folder; without a `kravo.toml` its entry is `main.kv`.
- A package has packages of its own in the same way, and sees only those. Two versions of one package do not get in each other's way.
- `kravo get words https://github.com/ada/words v1.2.0` and `kravo get shapes ../shapes` write such a line. `kravo get` alone fetches what is missing, with `git`. The version is a tag or the full number of a commit. Nothing of a package runs while it is fetched, a link in it becomes a small file, and one that came from an address cannot name a folder outside of itself.
- `kravo.lock` has the SHA-256 of every fetched package, of its file names and what is in them. Keep it with the project. If an address later gives something else, `kravo get` refuses it.
- Fetched packages are kept in `~/.cache/kravo/packages`, once for all projects, so without a network everything works that was fetched before. Only `kravo get` uses the network.

### Steps

```toml
[steps.tables]
run = "python3 make_tables.py"
from = ["make_tables.py", "words.txt"]
to = ["tables.kv"]
```

- For files that another program makes. `run`, `test` and `build` do a step when it has changed, or a file of `from` or `to` is not as it was after the last time. A folder stands for all files in it.
- `run` is a line for `sh`, started in the folder of the project. It needs `--allow-steps`; without it, the command says what would run and why, and stops. What it prints goes to the error output.
- Steps are done in their order. Those of a package are never run.

## Memory

- What is no longer used is freed for you, also lists and maps that contain themselves.
  Printing those is safe: `[1, [...]]`.
- The values of a program may use 1 GB. `run` and `build` can change that with
  `--max-memory MB`. Going over raises a
  `Memory limit` error that `try` can catch.
- The limit does not count everything, so the process can use more for a short time.
- `s = s + piece` takes time in proportion to `piece`, not to `s`, once `s` is a few hundred bytes long.
- `text[i]`, `len(text)` and `text.slice(a, b)` count characters. A long text builds an
  index once; after that they take the same short time everywhere in the text.
- `map.remove` takes the same short time on average, however large the map is.
- `==` on two values that contain themselves gives true when no path through them finds a
  difference.

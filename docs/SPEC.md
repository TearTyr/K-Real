# K-Real (KRL) Language Specification — v0.2

> ***"How you say it is how you code it."***

- **Extension:** `.kr`
- **Comments:** `#` to end of line
- **Blocks:** `:` to open, `end` to close
- **Safety:** Zero implicit type coercion (`5 + "hi"` errors cleanly), checked integer math (including `checked_rem`), bounded nesting/calls/memory, `--allow-fs` required for native file access.

## 1. Values & Types
| Type | Example | Methods |
|---|---|---|
| `int` | `42`, `-7` | 64-bit signed, overflow-checked |
| `float` | `3.14`, `0.5` | 64-bit IEEE-754 |
| `text` | `"hi"`, `"#{id}"` | `.len()`, `.upper()`, `.lower()`, `.contains(s)`, `.split(sep)`, `.trim()`, `.replace(from, to)`, `.starts_with(s)`, `.ends_with(s)`, `.slice(start, end?)` |
| `bool` | `true`, `false` | Truthiness: `false`, `none`, `0`, `0.0`, NaN, `""`, `[]`, `{}` are falsy |
| `none` | `none` | Absence of value |
| `list` | `[1, "a"]` | `.add(x)`, `.pop()`, `.remove(i)`, `.clear()`, `.len()`, `.get(i)`, `.join(sep)`, `.reverse()`, `.sort()`, `.slice(start, end?)` |
| `map` | `{ id: 1 }` | Insertion-ordered; `.len()`, `.keys()`, `.values()`, `.has(k)`, `.get(k, default?)`, `.remove(k)` |
| `model` | `model Ticket:` | Lightweight named struct with optional defaults |
| `function` | `when f(a):` | First-class callable with fresh default params |
| `module` | `use math` | `math`, `fs` (`use sys.fs`), `dom` (`use web.dom`) |

Notes:
- `slice` is UTF-8 char-safe on `text`, supports negative indices, and clamps to `0..=len`.
- `list.sort()` mutates in place; allows all numbers (no `NaN`) or all `text`; errors on mixed types.
- `text.replace(from, to)` rejects an empty `from` pattern and enforces a 16 MiB size cap.

## 2. Variables, Constants & Modules
- `x = 10` (mutable), `const MAX = 100` (immutable).
- Compound assignment: `+=`, `-=`, `*=`, `/=` (vars, fields, indices).
- Scope: inside functions, params and new vars are local; assigning to an existing global updates it. Loop (`for each`), `catch`, `model`, and `use` names are global at top level and local inside functions.
- Dotted imports bind the final segment: `use math` → `math`, `use sys.fs` → `fs`, `use web.dom` → `dom`.

## 3. Operators (Lowest → Highest)
1. `or` (short-circuit)
2. `and` (short-circuit)
3. `not` (unary)
4. `==`, `!=`, `<`, `>`, `<=`, `>=`, `in`, `is none`, `is not none`
5. `+`, `-` (`+` joins two `text` values)
6. `*`, `/`, `%` (integer `/` returns `int` if exact, else `float`)
7. unary `-`
8. `^` (right-associative, so `-2 ^ 2` is `-4`)
9. postfix `.field`, `.method(args)`, `[index]`, `(args)`

## 4. Output: `print` vs `show`
- `print expr` → raw, fast output (`text` unquoted).
- `show expr` → diagnostic output: `[elapsed_ms] [line:N] [depth:D] [type] value` (`text` quoted).

## 5. Control Flow, Loops, Functions & Models
- `if / elseif / else / end`, `match ... -> ... default -> ... end`.
- `for each item in expr: ... end`, `repeat N times: ... end`, `while cond: ... end`, `break`, `continue`.
- `when name(a, b = expr): ... return value end` (positional & named args; fresh defaults).
- `model Name: field; status = "open" end`.
- `try: ... catch err: ... end`, `assert cond, "msg"`.

## 6. Built-ins & Standard Modules
- **Built-ins:** `len(x)`, `type_of(x)`, `text(x)`, `num(x)`, `range(end)` / `range(start, end)`, `input(prompt?)`.
- **`use math`:** `math.PI`, `abs`, `sqrt`, `floor`, `ceil`, `round` *(finite & `i64`-checked)*, `min`, `max`, `pow`.
- **`use sys.fs` (requires `--allow-fs` on CLI; blocked on WASM):** `fs.read(path)`, `fs.write(path, data)`, `fs.append(path, data)`, `fs.exists(path)`, `fs.list_dir(path)`.
- **`use web.dom` (browser/WASM host; blocked on CLI):** `dom.set_text(id, text)`, `dom.get_text(id)`, `dom.create(parent_id, tag, id, text)`, `dom.set_style(id, prop, val)`, `dom.clear(id)`, `dom.alert(msg)`. *(Raw HTML injection is intentionally omitted.)*

## 7. Interactive REPL (`kreal repl [--allow-fs]`)
- Keeps variables, constants, functions, and models across prompts.
- Auto-continues multi-line blocks until matching `end`.
- Prints `=> value` when the last statement is a non-`none` expression.
- Commands: `:help`, `:vars`, `:reset`, `:quit`.

## 8. Limits & Known Gaps (v0.2)
- Source nesting limited to 64 levels; 500 ops per statement; call depth 256; VM stack 16,384; `range` 1,000,000 items.
- File I/O, `text.replace`, and `list.join` capped at 16 MiB; `fs.list_dir` capped at 10,000 entries; `input()` capped at 64 KiB.
- No closures over enclosing function locals yet.
- Self-referential lists/maps are not garbage-collected, and deep runtime nesting (`a = [a]` in a long loop) can overflow the native stack.

## Text access, limits and binary data (0.3.x)
- `text[i]`, `len(text)` and `text.slice(a, b)` count characters. Long strings build an index once, so later access takes constant time.
- Calls can nest 10,000 deep. Callbacks inside `map`/`filter` can nest 40 deep.
- `"A".code()` gives the code point; `"é".bytes()` gives the UTF-8 bytes.
- `use bit`: `band`, `bor`, `bxor`, `bnot`, `shl`, `shr` (fills with zeros), `chr`, `float_bits`, `float_from_bits`.
- `sys.fs`: `read_bytes(path)` returns a list of ints; `write_bytes(path, list)` needs values from 0 to 255.

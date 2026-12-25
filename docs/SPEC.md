# K-Real (KRL) Language Specification — v0.1

> ***"How you say it is how you code it."***

- **Extension:** `.kr`
- **Comments:** `#` to end of line
- **Block delimiter:** `:` to open, `end` to close (Lua-style clarity, mobile/web-editor friendly)
- **Safety:** Zero implicit type coercion (`5 + "hi"` errors cleanly), checked integer math, bounded call depth (`256`), catchable runtime errors.

## 1. Values & Types
| Type | Example | Notes |
|---|---|---|
| `int` | `42`, `-7` | 64-bit signed, overflow-checked |
| `float` | `3.14`, `0.5` | 64-bit IEEE-754 |
| `text` | `"hi"`, `"Ticket #{id}"` | Supports `{expr}` interpolation (`\{` escapes `{`) |
| `bool` | `true`, `false` | Truthiness: `false`, `none`, `0`, `0.0`, NaN, `""`, `[]`, `{}` are falsy |
| `none` | `none` | Absence of value |
| `list` | `[1, "a", true]` | Mutable; `.add(x)`, `.pop()`, `.len()`, `.get(i)` |
| `map` | `{ id: 1, owner: "Kai" }` | Insertion-ordered; `.len()`, `.keys()`, `.has(k)` |
| `model` | `model Ticket: ... end` | Lightweight named struct with optional defaults |
| `function` | `when f(a): ... end` | First-class callable with default params |
| `module` | `use math` | Built-in namespaces (`math` in v0.1) |

Text also has `.len()`, `.upper()`, `.lower()`, `.contains(s)`.

## 2. Variables & Constants
- `x = 10` — mutable variable.
- `const MAX = 100` — immutable constant (reassignment raises runtime error).
- Compound assignments: `+=`, `-=`, `*=`, `/=` (supported on vars, fields, and indices).
- Scoping: inside a function, parameters and newly assigned variables are local; assigning to an existing global variable updates that global.
- Loop variables (`for each`) and `catch` names are global at the top level and local inside functions.

## 3. Operators (Lowest → Highest Precedence)
1. `or` (short-circuit)
2. `and` (short-circuit)
3. `not` (unary)
4. `==`, `!=`, `<`, `>`, `<=`, `>=`, `in`, `is none`, `is not none`
5. `+`, `-` (`+` concatenates two `text` values)
6. `*`, `/`, `%` (integer `/` returns `int` if exact, else `float`)
7. unary `-`
8. `^` (right-associative power, so `-2 ^ 2` is `-4`)
9. postfix `.field`, `.method(args)`, `[index]`, `(args)`

## 4. Output: `print` vs `show`
- `print expr` → raw, fast output (`text` unquoted), zero diagnostic metadata.
- `show expr` → diagnostic output: `[elapsed_ms] [line:N] [depth:D] [type] value` (`text` quoted).

## 5. Control Flow & Loops
- **Conditionals:** `if cond: ... elseif cond: ... else: ... end`
- **Match:** `match expr: <pattern> -> <stmt> ... default -> <stmt> end`
- **For-each:** `for each item in expr: ... end` (iterates `list`, `text` chars, or `map` keys)
- **Repeat:** `repeat N times: ... end`
- **While:** `while cond: ... end`
- **Flow keywords:** `break`, `continue`

## 6. Functions, Models & Error Handling
- **Functions:** `when name(a, b = expr): ... return value end`
  - Supports positional and named arguments: `name(b: 2, a: 1)`.
  - Default expressions execute fresh per missing call (no shared mutable-default bug).
- **Models:**
  ```kreal
  model Ticket:
      id
      owner
      status = "open"
  end
  t = Ticket(id: 1, owner: "Kai")
  ```
- **Errors:** `try: ... catch err: ... end`
- **Guardrail:** `assert condition, "message"` (optional message)

## 7. Built-in Functions & Modules
- Built-ins: `len(x)`, `type_of(x)`, `text(x)`, `num(x)`, `range(end)` / `range(start, end)`.
- Module `use math`: `math.PI`, `math.abs(x)`, `math.sqrt(x)`, `math.floor(x)`, `math.ceil(x)`, `math.round(x)`, `math.min(a, b)`, `math.max(a, b)`, `math.pow(a, b)`.
- Planned modules (v0.2+): `use web.dom` (WASM), `use sys.fs` (Native).

## 8. Limits & Known Gaps (v0.1)
- Source nesting (blocks, brackets, unary chains) is limited to 64 levels.
- One statement may hold at most 500 operators, calls, indexes and field reads.
- Nested functions cannot read the enclosing function's local variables (no closures yet).
- Lists or maps nested hundreds of thousands of levels deep at runtime (`a = [a]` in a long loop) can still overflow the native stack.
- Lists that contain themselves are not freed, and printing one with several self-references can be very slow.

## 9. Advanced / Pro Roadmap (Post-v0.1)
- Optional static type annotations (`when add(a: int, b: int) -> int:`).
- `async when` / `await` concurrency for web & I/O.
- NaN-boxed `Value`, inline caches, bytecode superinstructions, optional JIT.
- Self-hosted compiler/VM rewritten in K-Real itself.

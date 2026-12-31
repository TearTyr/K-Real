# Calling Python

`use py` calls what is installed for Python. For functions in a file of your own, `use "./stats.py" as stats`
is simpler ([Bridge](PLAN.md#bridge-every-language-in-one-program)).

```
use py

print py.call("math.sqrt", [16])                      # 4.0
print py.call("json.dumps", [{a: 1}], {indent: 2})    # keyword arguments
print py.call("math.pi")                              # read a value

day = py.call("datetime.date", [2026, 12, 31])        # an object
print py.method(day, "isoformat")                     # 2026-12-31
print py.get(day, "year")                             # 2026
py.release(day)
```

```bash
kravo run --allow-py script.kv
kravo build --allow-py script.kv        # the program still needs python3 where it runs
```

| Function | Does |
|---|---|
| `py.call(target, args?, kwargs?)` | Imports the module part of a name like `"json.dumps"` and calls the result, or returns it when it is not callable. Built-ins need no prefix (`"len"`). `target` can also be an object. |
| `py.method(object, name, args?, kwargs?)` | Calls a method |
| `py.get(object, name)` | Reads an attribute |
| `py.release(object)` | Lets Python free the object |
| `py.timeout(seconds)` | Stops Python when a single later call runs longer. `none` removes the limit. |

## Packages

Install packages yourself with `pip`; Kravo never runs it. `KRAVO_PYTHON` picks
the interpreter, which is how you use a virtual environment that is not active:

```bash
KRAVO_PYTHON=.venv/bin/python kravo run --allow-py script.kv
```

Tried so far on x86-64 Linux: `tabulate`, `Markdown`, `python-dateutil` and
`requests` (creating a session). Termux and packages with native code are untested.

## Values

None, bool, float, text, lists and text-keyed maps are copied, and so are
integers that fit in 64 bits. Tuples become lists. Everything else (objects,
bytes, big integers, maps with other keys) stays in Python, and Kravo gets a
map such as `{__py__: 1, type: "date"}` to pass back. `inf` and `nan` are errors.

Useful calls on objects: `py.call("str", [x])`, `py.call("list", [x])`,
`py.call("operator.getitem", [x, key])`.

Objects are kept until `py.release` or the end of the run, so release them in
long loops.

## Errors and limits

- Python exceptions arrive as catchable `python: Type: message (file.py:line)`, without the
  last part when they come from code that is not a Python file.
- Python's own output goes to stderr, and its stdin is empty.
- A call costs roughly 0.1 ms, so pass one big list instead of making many calls.
- Replies are limited to 16 MiB.
- `--fuel` does not stop a long Python call. Use `py.timeout`; there is no limit by
  default.
- If the Python process dies or times out, the call fails with a catchable error,
  and so do later calls in that run.

## Security

Python is not sandboxed. `--allow-py` grants files, network and subprocesses,
whatever the other flags say. Modules in the current folder can be imported. A
`needs` function that uses `py` must declare it: `needs {py}`.

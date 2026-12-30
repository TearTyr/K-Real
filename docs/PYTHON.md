# Calling Python

```
use py

print py.call("math.sqrt", [16])                      # 4.0
print py.call("json.dumps", [{a: 1}], {indent: 2})    # keyword arguments
print py.call("math.pi")                              # read a value
```

```bash
kreal run --allow-py script.kr
```

`py.call(name, args?, kwargs?)` imports the module part of `name`, then calls the
result, or returns it when it is not callable. Built-ins need no prefix (`len`).

- **Security:** Python is not sandboxed. `--allow-py` grants files, network and
  subprocesses, whatever the other flags say. A `needs` function declares `py`.
- **Process:** one `python3` child per run, started on first use.
  `KREAL_PYTHON` picks the interpreter, for example a virtualenv's.
- **Values:** they cross as JSON: none, bool, numbers, text, lists and maps.
  Objects, bytes, `inf` and `nan` are errors. There are no object handles yet.
- **Errors:** Python exceptions arrive as catchable `python: Type: message`.
  Python's own `print` goes to stderr.
- **Limits:** replies up to 16 MiB. There is no timeout, and `--fuel` does not
  stop a long Python call.
- **Packages:** K-Real never runs `pip`. Install packages yourself.

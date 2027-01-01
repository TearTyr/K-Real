# A Kravo program in JavaScript or Python

```bash
kravo translate app.kv --to js          # app.js, for Node and for browsers
kravo translate app.kv --to python      # app.py, for Python
kravo translate app.kv --to js -o out.js --allow-fs
```

CI runs the results with Node and with Python 3.12 and 3.14. The result is one file that needs nothing else: the program with all files it uses, and below or above it what Kravo's values need in that language. It prints the same as the program in Kravo, also the text and the line of an error. The names and the comments at the start of the file say where it comes from; change the Kravo program and translate again, not the result.

The program may only do what it was allowed when it was translated: `--allow-fs`, `--allow-env` and `--allow-run`, as with `kravo build`.

## What works

Everything in [SPEC.md](SPEC.md) but for this list. `kravo translate` refuses a program that needs one of these and names the line:

| | JavaScript | Python |
|---|---|---|
| `at the same time` | no | no |
| `use sys.net`, `use py`, files of other languages | no | no |
| `sys.start`, `send`, `receive`, `finish`, `stop` with `--allow-run` | no | yes |
| `web.dom` | yes, in a browser; the [playground](../web/playground.kv) is such a program | no |

`test` blocks are left out.

## What may differ

- **Errors** have the same words and the same line, but no excerpt of the source below them and no guess at a name ("Did you mean ...").
- **Calls may go deeper** than 10,000 before "Maximum call depth (10000) exceeded" comes.
- **`show`** names the line and the depth as the other language sees them.
- **Functions** that are printed have a name and not a number: `<fn#double>`.
- **Memory and speed** are those of the other language. A program takes about as long as if it had been written with the same checks there, so Python is many times slower than `kravo build`.

## How values look there

| Kravo | JavaScript | Python |
|---|---|---|
| int | a number, and a BigInt beyond 2^53 | `int`, with the limits of Kravo tested |
| float | a number; whole ones such as `3.0` are a `Whole` | `float` |
| text | a string; places count characters | `str` |
| list, map | `Array`, `Map` | `list`, `dict` |
| model | a function that makes an `Instance` | a `Model` that makes an `Instance` |

## How it is made

`translate/translate.kv` walks the syntax tree, and `translate/names.kv` finds out where each name is declared, set and used. Simple things become simple code: `if`, `while`, functions and names look like a person's. What behaves differently in the other language goes through a function of `translate/runtime.js` or `translate/runtime.py`, for example `kv.add(a, b)`, which refuses a text and a number.

A table at the end of the program says which line of the result belongs to which line of the source. An error reads the other language's own list of calls and looks them up there, so nothing is counted while the program runs.

## Tests

```bash
./programs --translate ./kravo --to js           # every program here, against its .out file
./random-tests ./kravo --to python --count 500   # random ones, against the small VM
```

`NOT_TRANSLATED` in `tests/programs.kv` names the programs that are left out, and why.

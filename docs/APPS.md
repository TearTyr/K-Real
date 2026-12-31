# Kravo applications (Phase 5)

Real programs written in Kravo. They need no dependencies beyond `kreal`.
Run them from the repository root, and put `--allow-fs` on any command that
reads or writes files.

```bash
kreal run --allow-fs apps/<app>.kv -- <command> ...
kreal test apps/<app>.kv     # built-in tests, in memory
```

With no arguments after `--`, an app does nothing. Use `help`.

## textkit: text processing

```bash
kreal run --allow-fs apps/textkit.kv -- count README.md LICENSE
kreal run --allow-fs apps/textkit.kv -- grep todo notes.txt -i -n
kreal run --allow-fs apps/textkit.kv -- freq README.md -n 15
kreal run --allow-fs apps/textkit.kv -- sort data.txt --numeric --reverse --out sorted.txt
```

Also `head`, `tail`, `uniq`, `replace` and `number`. A file name of `-` reads stdin.

## csvq: CSV queries

```bash
kreal run --allow-fs apps/csvq.kv -- headers sales.csv
kreal run --allow-fs apps/csvq.kv -- show sales.csv --where 'total>=100' --sort total --desc --limit 10
kreal run --allow-fs apps/csvq.kv -- stats sales.csv total
kreal run --allow-fs apps/csvq.kv -- group sales.csv region --sum total --format json
```

Operators are `= != > >= < <= ~` (contains). Quote conditions so the shell does
not treat `>` as a redirect. Cells compare as numbers when both sides are numbers.

## todo: task list

```bash
kreal run --allow-fs apps/todo.kv -- add "Ship v0.5" --due 2027-01-15 --pri high --tag work
kreal run --allow-fs apps/todo.kv -- list --sort due
kreal run --allow-fs apps/todo.kv -- done 1
kreal run --allow-fs apps/todo.kv -- repl
```

Data goes to `todo.json` in the current folder (`--file` changes it). A file that
cannot be read as a todo file is reported and left untouched. Dates are UTC.

## calc: calculator

```bash
kreal run apps/calc.kv -- eval "2 + 3 * (4 - 1)"
kreal run apps/calc.kv -- repl
```

## devkit: source tree utility

```bash
kreal run --allow-fs apps/devkit.kv -- tree . --depth 2
kreal run --allow-fs apps/devkit.kv -- loc .
kreal run --allow-fs apps/devkit.kv -- todos src
kreal run --allow-fs apps/devkit.kv -- find '*.kv' compiler
kreal run --allow-fs apps/devkit.kv -- big . -n 5
kreal run --allow-fs apps/devkit.kv -- dupes .
```

## ndjson

`tools/ndjson.kv` validates, filters, selects and counts JSON lines. Its usage
is at the top of the file.

## Shared libraries (`apps/lib/`)

| File | Contents |
|---|---|
| `cli.kv` | Flags, option values and positionals |
| `str.kv` | Padding, lines, words, glob match, number checks |
| `coll.kv` | Sets, stable `sort_by`, tallies, grouping, queue, heap, median |
| `timefmt.kv` | UTC dates, weekdays, durations |
| `csv.kv` | CSV parse and write |
| `table.kv` | Aligned text tables |
| `io.kv` | File or stdin input, output, error text |

## uidemo: the UI prototype

```bash
kreal run apps/uidemo.kv -- show
kreal run apps/uidemo.kv -- play tab enter tab
kreal run apps/uidemo.kv -- repl
```

A shopping list drawn with `apps/lib/ui.kv`. See [UI.md](UI.md).

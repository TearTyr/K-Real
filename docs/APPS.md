# K-Real applications (Phase 5)

Real programs written in K-Real. They need no dependencies beyond `kreal`.
Run them from the repository root, and put `--allow-fs` on any command that
reads or writes files.

```bash
kreal run --allow-fs apps/<app>.kr -- <command> ...
kreal test apps/<app>.kr     # built-in tests, in memory
```

With no arguments after `--`, an app does nothing. Use `help`.

## textkit: text processing

```bash
kreal run --allow-fs apps/textkit.kr -- count README.md LICENSE
kreal run --allow-fs apps/textkit.kr -- grep todo notes.txt -i -n
kreal run --allow-fs apps/textkit.kr -- freq README.md -n 15
kreal run --allow-fs apps/textkit.kr -- sort data.txt --numeric --reverse --out sorted.txt
```

Also `head`, `tail`, `uniq`, `replace` and `number`. A file name of `-` reads stdin.

## csvq: CSV queries

```bash
kreal run --allow-fs apps/csvq.kr -- headers sales.csv
kreal run --allow-fs apps/csvq.kr -- show sales.csv --where 'total>=100' --sort total --desc --limit 10
kreal run --allow-fs apps/csvq.kr -- stats sales.csv total
kreal run --allow-fs apps/csvq.kr -- group sales.csv region --sum total --format json
```

Operators are `= != > >= < <= ~` (contains). Quote conditions so the shell does
not treat `>` as a redirect. Cells compare as numbers when both sides are numbers.

## todo: task list

```bash
kreal run --allow-fs apps/todo.kr -- add "Ship v0.5" --due 2027-01-15 --pri high --tag work
kreal run --allow-fs apps/todo.kr -- list --sort due
kreal run --allow-fs apps/todo.kr -- done 1
kreal run --allow-fs apps/todo.kr -- repl
```

Data goes to `todo.json` in the current folder (`--file` changes it). A file that
cannot be read as a todo file is reported and left untouched. Dates are UTC.

## calc: calculator

```bash
kreal run apps/calc.kr -- eval "2 + 3 * (4 - 1)"
kreal run apps/calc.kr -- repl
```

## devkit: source tree utility

```bash
kreal run --allow-fs apps/devkit.kr -- tree . --depth 2
kreal run --allow-fs apps/devkit.kr -- loc .
kreal run --allow-fs apps/devkit.kr -- todos src
kreal run --allow-fs apps/devkit.kr -- find '*.kr' compiler
kreal run --allow-fs apps/devkit.kr -- big . -n 5
kreal run --allow-fs apps/devkit.kr -- dupes .
```

## ndjson

`tools/ndjson.kr` validates, filters, selects and counts JSON lines. Its usage
is at the top of the file.

## Shared libraries (`apps/lib/`)

| File | Contents |
|---|---|
| `cli.kr` | Flags, option values and positionals |
| `str.kr` | Padding, lines, words, glob match, number checks |
| `coll.kr` | Sets, stable `sort_by`, tallies, grouping, queue, heap, median |
| `timefmt.kr` | UTC dates, weekdays, durations |
| `csv.kr` | CSV parse and write |
| `table.kr` | Aligned text tables |
| `io.kr` | File or stdin input, output, error text |

## uidemo: the UI prototype

```bash
kreal run apps/uidemo.kr -- show
kreal run apps/uidemo.kr -- play tab enter tab
kreal run apps/uidemo.kr -- repl
```

A shopping list drawn with `apps/lib/ui.kr`. See [UI.md](UI.md).

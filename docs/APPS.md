# Kravo applications

Real programs written in Kravo, to use and to learn from. Build one from the top folder of the
repository, then run it:

```bash
kravo build apps/textkit.kv --allow-fs -o textkit
./textkit help
```

What you get is one file that needs nothing else. `--allow-fs` lets it read and write files; `calc`
and `uidemo` do not need it. Every app but `uidemo` explains itself with `help`, and all print nothing
when you give them no words at all.

The apps have tests inside. `kravo test` will run them; until then a `kreal` built from this source
does: `kreal test apps/textkit.kv`.

## textkit: text processing

```bash
kravo build apps/textkit.kv --allow-fs -o textkit
./textkit count README.md LICENSE
./textkit grep todo notes.txt -i -n
./textkit freq README.md -n 15
./textkit sort data.txt --numeric --reverse --out sorted.txt
```

Also `head`, `tail`, `uniq`, `replace` and `number`. A file name of `-` reads the input.

## csvq: questions to CSV files

```bash
kravo build apps/csvq.kv --allow-fs -o csvq
./csvq headers sales.csv
./csvq show sales.csv --where 'total>=100' --sort total --desc --limit 10
./csvq stats sales.csv total
./csvq group sales.csv region --sum total --format json
```

The signs are `= != > >= < <= ~` (contains). Put a condition in quotes, or the shell takes `>` for
the name of a file to write. Cells compare as numbers when both sides are numbers.

## todo: task list

```bash
kravo build apps/todo.kv --allow-fs -o todo
./todo add "Ship v0.6" --due 2027-01-15 --pri high --tag work
./todo list --sort due
./todo done 1
./todo repl
```

The list is in `todo.json` in the current folder (`--file` changes it). A file that cannot be read as
a todo file is reported and left alone. Dates are UTC.

## calc: calculator

```bash
kravo build apps/calc.kv -o calc
./calc eval "2 + 3 * (4 - 1)"
./calc repl
```

## devkit: a look at source code

```bash
kravo build apps/devkit.kv --allow-fs -o devkit
./devkit tree . --depth 2
./devkit loc .
./devkit todos src
./devkit find '*.kv' compiler
./devkit big . -n 5
./devkit dupes .
```

## uidemo: the UI prototype

```bash
kravo build apps/uidemo.kv -o uidemo
./uidemo show
./uidemo play tab enter tab
./uidemo repl
```

A shopping list drawn with `apps/lib/ui.kv`. See [UI.md](UI.md).

## ndjson: lines of JSON

```bash
kravo build tools/ndjson.kv --allow-fs -o ndjson
./ndjson validate log.ndjson
./ndjson filter log.ndjson level=error --fields time,text
```

It also selects fields and counts lines. How to use it is at the top of `tools/ndjson.kv`.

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
| `ui.kv` | The [UI prototype](UI.md) |

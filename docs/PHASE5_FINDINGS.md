# Phase 5 findings

What writing the applications in `apps/` showed about the language and standard
library. Ordered by how much each one gets in the way.

## Language and runtime

1. **`input()` could not report end of input.** Fixed: it now returns `none`.
2. **No way to print without a newline.** Fixed: `sys.write(text)`.
3. **Braces in any string interpolate**, including a `test` description. This broke
   one integration test (`{fs}` in its name) with a confusing parse error.
4. **Importing a file also collects its tests.** `kreal test app.kv` reruns every
   library test. Harmless, but it inflates counts.
5. **`needs` cannot be used with file imports**, so none of these apps can declare
   capabilities. This is the largest gap against the capability-first goal.
6. **Scripts have no `main` guard.** Each app checks `len(sys.args()) > 0` so that
   `kreal test` does not run the program.

## Standard library candidates

| Add | Why | Current stand-in |
|---|---|---|
| `list.sort_by(fn)` | Needed by four apps | `coll.sort_by` |
| `time` module | Dates and durations | `timefmt.kv` |
| `collections` module | Sets, queue, heap | `coll.kv` |
| `text.find`, `pad_left`, `pad_right`, `repeat` | Tables and parsers | `str.kv` |
| `fs.walk` | Every tree command reimplements it | `devkit.walk` |

## Not covered

General `process` and `http` modules. They are later stdlib additions in the
plan and no app here needs them. Python is reachable through `use py`.

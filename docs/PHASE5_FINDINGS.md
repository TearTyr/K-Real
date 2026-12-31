# Phase 5 findings

What writing the applications in `apps/` showed about the language and standard
library, on 30 December 2026. Ordered by how much each one gets in the way. What has
been done since then is marked.

## Language and runtime

1. **`input()` could not report end of input.** Fixed: it now returns `none`.
2. **No way to print without a newline.** Fixed: `sys.write(text)`.
3. **Braces in any string interpolate**, including a `test` description. This broke
   one integration test (`{fs}` in its name) with a confusing parse error. Write
   `\{` for the sign itself.
4. **Importing a file also collects its tests.** `kravo test app.kv` reruns every
   library test. Harmless, but it inflates counts.
5. **`needs` cannot be checked with file imports**, so none of these apps can declare
   capabilities. This is the largest gap against the capability-first goal. Open.
6. **Scripts have no `main` guard.** Each app checks `len(sys.args()) > 0` so that
   `kravo test` does not run the program. Open.

## Standard library candidates

None of these is in the library yet; the stand-ins are.

| Add | Why | Current stand-in |
|---|---|---|
| `list.sort_by(fn)` | Needed by four apps | `coll.sort_by` |
| `time` module | Dates and durations | `timefmt.kv` |
| `collections` module | Sets, queue, heap | `coll.kv` |
| `text.find`, `pad_left`, `pad_right`, `repeat` | Tables and parsers | `str.kv` |
| `fs.walk` | Every tree command reimplements it | `devkit.walk` |

## Not covered

No app here needed other programs or the network. Since then `sys.run` starts other
programs ([SPEC.md](SPEC.md#6-built-ins--standard-modules)). There is no `http` module
yet. `kravo` reaches Python through [`use py`](PYTHON.md).

# Phase 5 findings

What writing the applications in `apps/` showed about the language and standard
library. Ordered by how much each one gets in the way.

## Language and runtime

1. **`input()` cannot report end of input.** It returns `""`, so a read loop spins
   forever on a closed pipe. The apps use `sys.read_line()`, which returns `none`.
2. **No way to print without a newline**, so a REPL using `sys.read_line()` has
   no prompt. Add `sys.write(text)`.
3. **Braces in any string interpolate**, including a `test` description. This broke
   one integration test (`{fs}` in its name) with a confusing parse error.
4. **Importing a file also collects its tests.** `kreal test app.kr` reruns every
   library test. Harmless, but it inflates counts.
5. **`needs` cannot be used with file imports**, so none of these apps can declare
   capabilities. This is the largest gap against the capability-first goal.
6. **Scripts have no `main` guard.** Each app checks `len(sys.args()) > 0` so that
   `kreal test` does not run the program.

## Standard library candidates

| Add | Why | Current stand-in |
|---|---|---|
| `list.sort_by(fn)` | Needed by four apps | `coll.sort_by` |
| `time` module | Dates and durations | `timefmt.kr` |
| `collections` module | Sets, queue, heap | `coll.kr` |
| `text.find`, `pad_left`, `pad_right`, `repeat` | Tables and parsers | `str.kr` |
| `fs.walk` | Every tree command reimplements it | `devkit.walk` |

## Not covered

`process` and `http` are listed in the plan as later stdlib additions. No app
here needs a subprocess or the network, and both need new capability categories
and Rust host code, so they were not added.

## Repository state to fix before merging

The release binary on `varia/batch-ab-core` measures 1,407,632 bytes on Rust
1.97, x86-64, which is over the 1,320,000 CI limit (`main`: 1,317,240). This
comes from the batch A/B Rust changes, not from Phase 5.

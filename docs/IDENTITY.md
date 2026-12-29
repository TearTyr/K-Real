# K-Real identity

How you speak is how you code. A borrowed idea comes in only if it keeps the
core small, safe, dependency-free and readable out loud.

| From | Idea | Status |
|---|---|---|
| Blood | `needs {…}` capability clauses | checked by `kreal check` (top-level functions) |
| Blood | `provide {…}` stand-ins | `fs` and `clock`, on `test` blocks |
| Blood, Rust | `fails {…}` | tags from `raise`, checked by `kreal check`; no `?`, errors propagate already |
| Blood | content-addressed definitions | hashing in `src/store.rs` |
| Rust | ownership without lifetime syntax | analysis only, `kreal map --own` |
| Zig | `comptime` | whole-number literal arithmetic only |
| Zig, Go, Swift | `defer` | runs on every exit; top-level and nested blocks |
| Go | scoped concurrency | not started |
| V, Nim | plain readable syntax | ongoing |

Status describes what the code does today, not the goal.

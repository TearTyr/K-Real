# Plan: after v0.3.x (VM speed, language, tooling)

This plan adds to `ARCHITECTURE-v0.5.md` (SSA, Wasm, JIT). It does not replace it.
Phases are numbered, not versioned, so version numbers are decided at release time.

## Gates for every pull request

1. `fmt`, `clippy -D warnings`, `test` (debug and release), WASM check.
2. Full-corpus token and AST parity, and the 3-stage bootstrap `A == B == C`.
3. A VM change: `benchmarks/difftest.py OLD NEW` reports 0 differences.
4. A speed change: `benchmarks/ab.sh OLD NEW` shows at least 5% on the program it
   targets, on two separate passes, and no program worse than 3% on both.
   Otherwise the change is dropped.
5. A behaviour change is never part of a speed change.
6. One idea per commit, so `git revert` is the rollback.

## Phase 0: close v0.4 (blocks every syntax and format change)

- [ ] Pass CI on the current stable Rust.
- [ ] Set the version to 0.4.0 in `Cargo.toml`, the CLI output and the docs.
- [ ] Measure the self-build on the phone (the 0.4.5 step in `PLAN-v0.4.md`).
- [ ] Tag `v0.4.0`. The syntax and `.gec` v3 freeze ends here.
- [ ] Decide on pinning the toolchain. CI follows `stable`, so a new lint can turn
      an unchanged tree red. Option: pin for pull requests, run `stable` weekly.

## Phase 1: VM changes with no syntax or `.gec` change

Done:

- [x] Float `<`, `>`, `<=`, `>=` fuse with the following forward jump.
- [x] The current function's code is cached beside `cur_func`.
- [x] Unused `remembered` set removed.
- [x] Superinstructions (`src/fuse.rs`): constant operand with `+ * % == <`, global
      increment and two global loads. A VM-private copy; `.gec` is unchanged. Any
      case they do not handle reruns the original instructions.
- [x] All-integer `sort` uses the unstable sort.
- [x] Tests pin `for each` snapshot behaviour.
- [x] `gc-stress` feature (step 1.3): collects at every safepoint. CI runs the
      integration suite under it. 18 of 19 self-host tests also passed by hand;
      `codegen_slice4_matches_rust_on_real_programs` did not finish in 4.5 minutes.

Measured and not adopted (revisit only with a profile that points at them):

| Idea | Result |
|---|---|
| Copy-on-write lists for `for each` | Early-exit loop over 200k items 3.5x faster; `text_ops` about 5% and `json_records` 3-5% slower. Kept as an optional patch |
| Iterating the live list | Changes what programs print. Rejected |
| Instance check before text/`math` method shortcuts | About 1%, within noise |
| `METHOD_IC_SIZE` 256 -> 1024 | No clear gain |
| Matching raw opcode bytes instead of `Op` | No gain alone; adopted so the combined opcodes can be match arms |
| Combined opcodes in a separate function | 3-12% more instructions in the main loop. Keep them inline |
| `panic = "abort"`, `target-cpu=native` | Within noise |
| PGO | Text and JSON 10-25% faster, `fib` about 70% and `trees` about 27% slower (x86-64, Rust 1.97). Measure per device |

Goal not yet met: every benchmark under 20 ms. On the x86-64 test machine
`fib`, `loop_fn`, `loop_top`, `map_ops` and `text_ops` were still 24-31 ms.
The remaining cost is per call and per dispatch, so expect it to need the SSA/JIT
work in `ARCHITECTURE-v0.5.md` or the register `ForLoop` and call changes below.

Next, in this order:

| Step | Work | Main risk | Extra gate |
|---|---|---|---|
| 1.1 | Profile `text_ops`, `objects`, `trees`, `json_records`; write the top costs into `BENCHMARKS.md` | Optimising by guess | Profile attached to the PR |
| 1.2 | Flat or inline field storage for small maps and instances | GC misses a field | Passes under `gc-stress` |
| 1.4 | Per-call-site method cache | Stale target after a model is freed or its slot reused | Test that redefines models in a loop under `gc-stress` |
| 1.5 | Quickening (PEP 659 style) in a per-function copy. `code` is `Rc<[u32]>`, so it needs its own mutable buffer; verify and save only the original | Wrong guard gives wrong results | Difftest with types that change mid-loop |
| 1.6 | Young-generation GC with a write barrier at `Arena::get_mut` | A missed write frees a live object | `gc-stress`; barrier audit |

## Phase 2: `.gec` v4 (new or changed opcodes)

Any new opcode needs, in one series: a format version bump, `verify.rs`, `gec.rs`,
`docs/GEC.md`, `compiler/gec.kr`, `compiler/codegen.kr` and a fresh bootstrap.
Note that opcode numbers 50 and up carry an extra word (`Op::has_aux`).

- [ ] Decide whether v3 bundles still load. Test both the accept and reject paths.
- [ ] Register `ForLoop` for ranges. Gate: `break`, `continue`, `try` and closures
      over the loop variable behave as before, and `--fuel` still counts each pass.
- [ ] Fused compare-and-branch opcodes.
- [ ] Self-field superinstructions for model methods.
- [ ] Tail calls. Decide first: today deep recursion ends in a depth error, and a
      tail call would turn some of those programs into endless loops. Keep a
      depth or fuel limit, and keep error traces useful.
- [ ] Clean up `child_consts` parity debt.

`ARCHITECTURE-v0.5.md` lowers SSA from `.gec` v3. Finish v4 before `src/ssa.rs`,
or the lowering gets written twice.

## Phase 3: syntax (one feature per PR)

Each feature updates `lexer.rs`, `parser.rs`, `dump.rs`, `kir.rs`, `compiler/*.kr`
and `SPEC.md`, with matching error positions and nesting limits in both parsers.
Answer the open question before writing code.

| Feature | Open question |
|---|---|
| `for each i, x in xs` | For maps: index and key, or key and value? |
| `range(start, end, step)` | Negative step; step `0` must error; 1,000,000 cap |
| `a if cond else b` | Precedence against `or`; only the chosen side runs |
| `throw expr` | What `catch err` receives for non-text values |
| `??` and `?.` | Only `none`, never other falsy values; `?` does not lex today |
| Destructuring and `{ a, b }` | Error on a length mismatch |
| Expression lambdas `when(x) -> e` | `->` is already used by `match` |
| Richer `match` | Guard order; no fall-through |
| Raw and multiline strings, format specs | Interaction with `{...}` interpolation |
| Optional type hints | Checked, or documentation only? Never silent coercion |

## Phase 4: tooling and hardening

- [x] Fuzz source and `.gec` input in CI with a fixed seed (`benchmarks/fuzz.py`).
- [x] `benchmarks/crossfuzz.py`: Rust against self-hosted front end (tokens, AST,
      errors, `.gec` bytes), source against `.gec`, normal against `gc-stress`.
      Modelled on Blood's `tools/diff-fuzz`, including the shrinking step.
- [x] Binary size budget in CI. `panic = "abort"` saved 5% more but cost 3-12%
      more instructions, so it is not used.
- [ ] Extend `difftest.py` to closures, maps, text methods and `break`/`continue`.
- [ ] `kreal fmt`. Gate: formatting twice equals once, and `.gec` output is unchanged.
- [ ] Small pattern matching module, `set`, `sys.path` helpers (no dependencies).

SSA, the Wasm emitter and the JIT stay in `ARCHITECTURE-v0.5.md`.

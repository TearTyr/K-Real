# GEC (Get Compiled) `.gec` format, version 3

This page describes the file format. How GEC builds programs, and how it gets faster, is in the
[plan](PLAN.md#gec-from-source-to-program-in-no-time).

The Kravo compiler must produce these bytes exactly. All integers are little-endian.
A `str` is a `u32` byte length followed by UTF-8. Legacy `.krc` files use the same bytes and still load. Source of truth: `src/gec.rs`, `src/regcode.rs`, `src/kir.rs`, `src/verify.rs`, and `src/bundle.rs`.

## Header
`"KRL\x03"`, `u16` version (3), `u32` payload length, `u32` CRC32 (IEEE, reflected,
polynomial `0xEDB88320`) of the payload. Version 2 files (no module table) still load.

Limits enforced by `src/gec.rs` and `src/verify.rs`:
- Maximum encoded payload / file size: `16,777,216` bytes (16 MiB); minimum file size: `14` bytes.
- Maximum table length (`u16` counts and pool/table counts): `65,535`.
- Maximum `code` and `spans` length per function: `1,000,000` words.
- Maximum registers per function (`MAX_REGS`): `250` (`1 <= max_regs <= 250`).
- Maximum arguments per `CallPos`, `CallMethod`, or `CallMeta`: `255`.

## Payload, in order
1. Global names: `u16` count, then `str` each.
2. Constants: `u32` count, then a `u8` tag and value: 0 none, 1 bool (`u8`), 2 int (`i64`),
   3 float (`f64`), 4 text (`str`), 5 function (`u32`).
3. Entry function: `u32`.
4. Tests: `u32` count, then `str` name and `u32` function.
5. Modules: `u32` count, then `u32` entry function, `u16` export count, and for each export
   a `str` name and `u16` global slot.
6. Functions: `u32` count, then for each:
   - `str` name; `u16` parameter count, each `str` name and `u8` has-default
   - `u8` registers; `u16` inline cache count (emitted separately; decoders do **not** infer
     it from `GetField`/`SetField`'s `aux >> 16`)
   - `u16` upvalue count, each `u8` is-local and `u8` index
   - `u32` code length, then `u32` words
   - `u32` span count, each `u32` line and `u16` column
   - `u32` call table count; each `u16` argument count, then per argument `u8` named and,
     if 1, a `str`
   - `u32` model table count; each `str` name; `u16` fields, each `str`, `u8` has-default and,
     if 1, `u8` register; `u16` methods, each `str` and `u32` function

## Ordering rules
- Global slots start with the built-ins in `BUILTIN_NAMES` order
  (`len`, `type_of`, `text`, `num`, `range`, `input`), then follow first use as the compiler
  collects them (`collect_top_level_globals` pre-pass before emitting the entry function body).
  Names inside module `N` (from `0`, scope `N + 1`) are stored as `mod#<scope>.name`.
- Module `exports` record top-level assigned variables, `const`, `when`, `model`, `use`,
  `for each` variables, and `catch` variables in first-seen order during the pre-pass
  (including inside `if`, `match`, loops, and `try/catch` bodies, excluding built-ins unless
  defined at module top level).
- Inside a module, reading a built-in uses the shared scope-0 slot unless the module defines
  `mod#<scope>.name`. Inside `scan_block_locals` for a function:
  - `scope_id == 0` checks `global_index.contains(name)` (which includes built-ins).
  - `scope_id != 0` checks `global_index.contains("mod#<scope>.name")`.
  - Plain assignments skip adding a local if `name` is in any enclosing function's locals or
    is a scoped global; `const`, `model`, `when`, `use`, `for each`, and `catch` always reserve
    a local slot in the function. Local `const` reassignment is enforced dynamically via
    `defined_local_consts` in both `src/kir.rs` and `compiler/codegen.kv`.
- A constant is added on first use and reused if equal (`0.0` equals `-0.0` in Rust `f64`
  equality; `NaN` never equals itself). Preserve raw IEEE-754 bits for floats (from
  `bit.float_bits`) so `-0.0` and literal payloads stay exact.
- Functions are numbered in the order the compiler pushes them (entry function before child
  functions declared inside it; child functions are reserved before compiling their body, so
  nested functions get higher IDs in preorder).
  - Function names: `"<script>"` (scope 0), `"<module#<scope>>"` (scope >= 1),
    `"<lambda>"`, `"test::<name>"`, `"<Model>.<method>"` (methods prepend `self` unless the
    first declared parameter is already named `"self"`).
- `spans` has one entry per `code` word (two-word instructions push the same span twice).
  `src/kir.rs` sets `col = 1` on every span; trailing `LoadNone; Return` at entry end uses
  line `0`; trailing `LoadNone; Return` at child function end is emitted unconditionally with
  the function's opening line.
- Modules are numbered by first import: the entry script's imports in function and
  instruction order, each module's own imports before the next one. Module `N` (from 0)
  uses scope `N + 1`. Each `ImportFile` operand is rewritten to the constant `"bundle:N"`.
  *(If `"bundle:N"` already exists in the constant pool, reuse its index.)*

## Instruction words
`op | a << 8 | b << 16 | c << 24`, or `op | a << 8 | bx << 16` (`a`, `b`, `c` are `u8`; `bx` is
`u16`). Opcodes 50 and above are followed by one extra 32-bit `aux` word. Opcode `49` (`Raise`) is a single word.

| Number | Opcode | Format | Operands & semantics |
|---:|---|---|---|
| 0 | `Nop` | ABC | Unused (`a=0, b=0, c=0`). Verified & executed; not emitted by `src/kir.rs`. |
| 1 | `LoadK` | ABx | `R[a] = consts[bx]`. |
| 2 | `LoadG` | ABx | `R[a] = globals[bx]` (errors if uninitialized). |
| 3 | `StoreG` | ABx | `globals[bx] = R[a]` (errors if `bx` is a const). |
| 4 | `StoreConstG` | ABx | Defines global const `globals[bx] = R[a]` (errors if already defined). |
| 5 | `Move` | ABC | `R[a] = R[b]`, `c=0`. |
| 6 | `LoadNone` | ABC | `R[a] = none`, `b=0, c=0`. |
| 7 | `BuildList` | ABC | `R[a] = list(R[b .. b+c])`; `b=0` when `c=0`. |
| 8 | `ListAppend` | ABC | `R[a].push(R[b])`, `c=0`. |
| 9 | `BuildMap` | ABC | `R[a] = map` from `c` key/value pairs in `R[b .. b+2*c]`; `b=0` when `c=0`. |
| 10 | `MapSet` | ABC | `R[a][R[b]] = R[c]`. |
| 11 | `Concat` | ABC | `R[a] = concat(R[b .. b+c])`. |
| 12 | `GetIndex` | ABC | `R[a] = R[b][R[c]]`. |
| 13 | `SetIndex` | ABC | `R[a][R[b]] = R[c]` (note: `a` is container, `b` is index, `c` is value). |
| 14 | `Neg` | ABC | `R[a] = -R[b]`, `c=0`. |
| 15 | `Not` | ABC | `R[a] = not R[b]`, `c=0`. |
| 16 | `IsNone` | ABC | `R[a] = (R[b] is none)`, `c=0`. |
| 17 | `IsNotNone` | ABC | `R[a] = (R[b] is not none)`, `c=0`. |
| 18 | `Add` | ABC | `R[a] = R[b] + R[c]`. |
| 19 | `Sub` | ABC | `R[a] = R[b] - R[c]`. |
| 20 | `Mul` | ABC | `R[a] = R[b] * R[c]`. |
| 21 | `Div` | ABC | `R[a] = R[b] / R[c]`. |
| 22 | `Mod` | ABC | `R[a] = R[b] % R[c]`. |
| 23 | `Pow` | ABC | `R[a] = R[b] ^ R[c]`. |
| 24 | `Eq` | ABC | `R[a] = (R[b] == R[c])`. |
| 25 | `NotEq` | ABC | `R[a] = (R[b] != R[c])`. |
| 26 | `Lt` | ABC | `R[a] = (R[b] < R[c])`. |
| 27 | `Gt` | ABC | `R[a] = (R[b] > R[c])`. |
| 28 | `LtEq` | ABC | `R[a] = (R[b] <= R[c])`. |
| 29 | `GtEq` | ABC | `R[a] = (R[b] >= R[c])`. |
| 30 | `In` | ABC | `R[a] = (R[b] in R[c])`. |
| 31 | `CallPos` | ABC | `R[c] = R[a](R[a+1 ..= a+b])` (`b` = argc). |
| 32 | `EnterIter` | ABC | Push iterator loop state over `R[a]`, `b=0, c=0`. |
| 33 | `EnterRepeat` | ABC | Push repeat loop state with count `R[a]`, `b=0, c=0`. |
| 34 | `ExitLoop` | ABC | Pop active managed loop state (`a=0, b=0, c=0`). |
| 35 | `PopHandler` | ABC | Pop top exception handler (`a=0, b=0, c=0`). |
| 36 | `Print` | ABC | Raw print `R[a]`, `b=0, c=0`. |
| 37 | `Show` | ABC | Diagnostic show `R[a]`, `b=0, c=0`. |
| 38 | `Assert` | ABC | Assert truthy `R[a]`; if `c == 1`, error message is `R[b]`, else `b=0, c=0`. |
| 39 | `Return` | ABC | Return `R[a]`, `b=0, c=0`. |
| 40 | `AddIK` | ABC | `R[a] = R[b] + c` (`c` is `u8` immediate `0..=255`). |
| 41 | `SubIK` | ABC | `R[a] = R[b] - c` (`c` is `u8` immediate `0..=255`). |
| 42 | `LtIK` | ABC | `R[a] = (R[b] < c)`. |
| 43 | `LeIK` | ABC | `R[a] = (R[b] <= c)`. |
| 44 | `GtIK` | ABC | `R[a] = (R[b] > c)`. |
| 45 | `GeIK` | ABC | `R[a] = (R[b] >= c)`. |
| 46 | `LoadUpval` | ABC | `R[a] = upvalues[b]`, `c=0`. |
| 47 | `StoreUpval` | ABC | `upvalues[b] = R[a]`, `c=0`. |
| 48 | `CloseUpvals` | ABC | Close open upvalues at register `>= a`, `b=0, c=0`. Not emitted by `src/kir.rs`. |
| 49 | `Raise` | ABC | Raise `R[a]`; `b=1` re-raises a caught message and keeps its line. `c=0`. |
| 50 | `Jmp` | AUX | `a=0, bx=0, aux=target_ip`. |
| 51 | `JmpIfFalse` | AUX | If `!truthy(R[a])`, jump to `aux` (`bx=0`). |
| 52 | `JmpIfTrue` | AUX | If `truthy(R[a])`, jump to `aux` (`bx=0`). |
| 53 | `JmpIfSet` | AUX | If `R[a]` is not `Uninit`, jump to `aux` (`bx=0`). Used for parameter defaults. |
| 54 | `StepIter` | ABx+AUX | Next iter item into global (`a=1`) or local (`a=0`) slot `bx`; jump to `aux` when done. |
| 55 | `StepRepeat` | AUX | Decrement repeat counter (`a=0, bx=0`); jump to `aux` when done. |
| 56 | `PushHandler` | ABx+AUX | Push handler storing error text into global (`a=1`) or local (`a=0`) slot `bx`, jumping to `aux`. |
| 57 | `GetField` | ABC+AUX | `R[a] = R[b].consts[aux & 0xffff]`; `c=0`; `ic_id = aux >> 16`. |
| 58 | `SetField` | ABC+AUX | `R[a].consts[aux & 0xffff] = R[b]`; `c=0`; `ic_id = aux >> 16` (`a` is obj, `b` is val). |
| 59 | `CallNamed` | ABx+AUX | Call `R[a]` using `call_metas[bx]` with args `R[a+1 ..= a+argc]`; result to `R[aux]`. |
| 60 | `CallMethod` | ABC+AUX | `R[c] = R[a].consts[aux](R[a+1 ..= a+b])` (`b` = argc). |
| 61 | `DefineModel` | ABx+AUX | Build model from `model_metas[aux]`; store into global (`a=1`) or local (`a=0`) slot `bx`. |
| 62 | `Import` | ABx+AUX | Import built-in module `consts[aux]` (e.g. `"sys.fs"`); store into `(a, bx)`. |
| 63 | `Closure` | ABC+AUX | `R[a] = closure(funcs[aux])`, `b=0, c=0`. Emitted only when `upvalues` is non-empty; else `LoadK(Fn(fid))`. |
| 64 | `ImportFile` | ABx+AUX | Import file `consts[aux]` (or `"bundle:N"` when bundled); store into `(a, bx)`. |
| 65 | `EnterRange` | ABC+AUX | If `R[a]` is built-in `range` with `b` (1 or 2) int args in `R[a+1 ..= a+b]` and span <= 1,000,000, push range loop and jump to `aux`; else fall through to `CallPos` + `EnterIter`. |

## Register allocation & emission order (`src/kir.rs`)
To produce identical bytes to Rust, `compiler/codegen.kv` must follow these exact rules:

- **Fixed locals first:** At top level (`is_top_level = true`), there are no locals (`temp_top = 0`).
  Inside functions, params occupy `0 .. params.len()` in declaration order, followed by new
  locals in AST traversal order from `scan_block_locals`. `temp_top` starts immediately after
  the last local; `max_regs` tracks the high-water mark of `temp_top` (clamped to `max(1)`).
- **Stack discipline for temporaries:** `alloc_temp()` returns `temp_top` and increments it;
  `free_temp(r)` resets `temp_top = r`. Compound blocks save `mark = temp_top` and restore
  `temp_top = mark` at the end.
- **Direct local operands (`operand(expr, direct)`):**
  - `Field` read (`GetField`) allows `direct = true` on `object` (allocates `const` and `ic_id`
    *before* compiling `object`).
  - `AssignTarget::Field` allocates `const` and `ic_id` *before* compiling `object`, and sets
    `direct = rhs_simple` where `rhs_simple` is `Int | Float | Text | Bool | Var | Field(Var, _)`.
  - `Binary` (`And`/`Or`): if `dst` is any local register in the current function, allocates a
    temporary `out` and emits `Move(dst, out)` after the patch so `x = check() or x` cannot
    clobber `x` early.
  - `Binary` (immediate ops): when `right` is `Int(0..=255)` and `op` is
    `Add | Sub | Lt | LtEq | Gt | GtEq`, emits `AddIK | SubIK | LtIK | LeIK | GtIK | GeIK` with
    `operand(left, true)`. Same `AddIK`/`SubIK` shortcut runs in compound assignment (`+=`, `-=`).
  - `Binary` (general): sets `right_is_simple` for `Int | Float | Text | Bool | Var`; passes
    `direct = right_is_simple` for `left` and `direct = true` for `right`.
  - `Unary`: if `dst` is a local register, `src = operand(expr, true)` and the op writes `dst`
    from `src`; otherwise the operand is compiled into `dst` first.
  - `List` over 32 items, `Map` over 16 entries and `Template` over 32 parts: if `dst` is a
    local register, built in a temporary and moved to `dst` at the end.
  - `Return expr`: if `expr` is a local `Var`, emits `Return(local)` directly without a temp.
- **Literal batching:**
  - `List`: `<= 32` items emits temporaries then `BuildList(dst, base, len)`; `> 32` emits
    `BuildList(dst, 0, 0)` then `ListAppend` per item reusing one temp.
  - `Map`: `<= 16` entries emits key/value pairs into consecutive temps then
    `BuildMap(dst, base, len)`; `> 16` emits `BuildMap(dst, 0, 0)` then `MapSet` per entry
    reusing two temps.
  - `Template`: empty emits `LoadK("")`. Otherwise splits into chunks of `32`; chunks after the
    first prepend `Move(acc, dst)` so `Concat` takes up to `33` regs.
- **`ForEach` on `range`:** When `iterable` is a call to `Var("range")` with 1 or 2 positional
  arguments (no named args), emits `EnterRange(iter_r, argc, 0) -> cond_ip`, then fallback
  `CallPos(iter_r, argc, iter_r)` and `EnterIter(iter_r)`, restores `temp_top = mark`, then
  emits `StepIter` at `cond_ip`.
- **`Model`:** Evaluates field defaults into consecutive temps *held live* across
  `DefineModel`, compiles methods (registering `ModelMeta` in declaration order), emits
  `DefineModel`, then restores `temp_top = base_temp`.
- **`Function` / `Lambda`:** If the child captured zero upvalues, emits `LoadK(Fn(child_id))`;
  otherwise emits `Closure(dst, 0, 0)` with `aux = child_id`.
- **Upvalue discovery:** `resolve_upvalue_chain` records upvalues in first-reference order;
  when a nested function references a grandparent local, each intermediate scope gains a
  non-local entry (`is_local = false, index = parent_uv_idx`).
- **Loop `break` / `continue`:** Emit `try_depth - ctx.try_depth` copies of `PopHandler`;
  `break` also emits `ExitLoop` when breaking out of `ForEach` or `Repeat`, followed by a
  patched `Jmp`.
- **Inline cache IDs (`ic_id`):** Allocated sequentially from `0` per function on every
  `GetField` and `AssignTarget::Field` (compound `+=` on a field shares **one** `ic_id` and
  `const_idx` between its `GetField` and `SetField`).

## Evaluation: `.gec` v3 vs. potential v4

No `.gec` v4 bump is made in Phase 2 because v3 remains sufficient while the self-hosted
front end and native/JIT path mature. Concrete reasons to wait until a breaking change is
justified:

| Candidate change | Benefit | Cost / blocker | Recommendation |
|---|---|---|---|
| Per-function chunk headers | Lazy verification & parallel decoding | Touches `gec.rs`, `verify.rs`, `compiler/gec.kv`, and bootstrap fixtures | Defer to v4 once large bundles justify lazy loading |
| Fused compare-and-branch opcodes | Smaller bytecode, simpler VM dispatch | Currently solved load-time in `src/fuse.rs` without breaking v3 | Keep in `fuse.rs` for v3; consider for v4 |
| Field superinstructions | Faster monomorphic field reads/writes | Already covered by per-site `IcState` caches | Re-measure after native/JIT loop work |
| Serializing `provide` masks | Running `test ... provide {fs, clock}` from `.gec` | `kreal test` currently runs from source only | Include if `.gec` test execution becomes a requirement |
| Opcode `49` (`Raise`) version bump | Older v3 binaries reject `Raise` by version header instead of unknown-opcode error | Version 3 readers already reject opcode 49 during `verify_program` | Bump version on the next breaking opcode addition |
| Single generated opcode table | Eliminates manual sync between `regcode.rs` and `codegen.kv` | Parity test (`opcode_table_matches_selfhost_and_bundler`) covers all `0..=65` opcodes today | Implement before adding `.gec` v4 opcodes |

Compatibility rule: decoders continue accepting v2 and v3 `.gec` files until v4 is formally
specified, and any new syntax/opcode must ship simultaneously in `src/` and `compiler/*.kv`
with byte-identical 3-stage bootstrap (`A == B == C`).

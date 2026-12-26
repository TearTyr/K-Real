# GEC (Get Compiled) `.gec` format, version 3

The K-Real compiler must produce these bytes exactly. All integers are little-endian.
A `str` is a `u32` byte length followed by UTF-8. Legacy `.krc` files use the same bytes and still load. Source of truth: `src/gec.rs`.

## Header
`"KRL\x03"`, `u16` version (3), `u32` payload length, `u32` CRC32 (IEEE, reflected,
polynomial `0xEDB88320`) of the payload. Version 2 files (no module table) still load.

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
   - `u8` registers; `u16` inline cache count
   - `u16` upvalue count, each `u8` is-local and `u8` index
   - `u32` code length, then `u32` words
   - `u32` span count, each `u32` line and `u16` column
   - `u32` call table count; each `u16` argument count, then per argument `u8` named and,
     if 1, a `str`
   - `u32` model table count; each `str` name; `u16` fields, each `str`, `u8` has-default and,
     if 1, `u8` register; `u16` methods, each `str` and `u32` function

## Ordering rules
- Global slots start with the built-ins in `BUILTIN_NAMES` order, then follow first use
  as the compiler collects them. Names inside module N are stored as `mod#N.name`.
- A built-in read inside a module uses the shared slot unless the module defines that name.
- A constant is added on first use and reused if equal. Note that `0.0` equals `-0.0`.
- Functions are numbered in the order the compiler creates them.
- Modules are numbered by first import: the entry script's imports in function and
  instruction order, each module's own imports before the next one. Module N (from 0)
  uses scope N+1. Each file import's operand becomes the constant `bundle:N`.

## Instruction words
`op | a << 8 | b << 16 | c << 24`, or `op | a << 8 | bx << 16`. Opcodes 50 and above are
followed by one extra 32-bit word.

| Number | Opcode |
|---|---|
| 0 | Nop |
| 1 | LoadK |
| 2 | LoadG |
| 3 | StoreG |
| 4 | StoreConstG |
| 5 | Move |
| 6 | LoadNone |
| 7 | BuildList |
| 8 | ListAppend |
| 9 | BuildMap |
| 10 | MapSet |
| 11 | Concat |
| 12 | GetIndex |
| 13 | SetIndex |
| 14 | Neg |
| 15 | Not |
| 16 | IsNone |
| 17 | IsNotNone |
| 18 | Add |
| 19 | Sub |
| 20 | Mul |
| 21 | Div |
| 22 | Mod |
| 23 | Pow |
| 24 | Eq |
| 25 | NotEq |
| 26 | Lt |
| 27 | Gt |
| 28 | LtEq |
| 29 | GtEq |
| 30 | In |
| 31 | CallPos |
| 32 | EnterIter |
| 33 | EnterRepeat |
| 34 | ExitLoop |
| 35 | PopHandler |
| 36 | Print |
| 37 | Show |
| 38 | Assert |
| 39 | Return |
| 40 | AddIK |
| 41 | SubIK |
| 42 | LtIK |
| 43 | LeIK |
| 44 | GtIK |
| 45 | GeIK |
| 46 | LoadUpval |
| 47 | StoreUpval |
| 48 | CloseUpvals |
| 50 | Jmp |
| 51 | JmpIfFalse |
| 52 | JmpIfTrue |
| 53 | JmpIfSet |
| 54 | StepIter |
| 55 | StepRepeat |
| 56 | PushHandler |
| 57 | GetField |
| 58 | SetField |
| 59 | CallNamed |
| 60 | CallMethod |
| 61 | DefineModel |
| 62 | Import |
| 63 | Closure |
| 64 | ImportFile |
| 65 | EnterRange |

## Still to document (before 0.4.3)
What `a`, `b`, `c` and the extra word mean for each opcode, and register allocation order.

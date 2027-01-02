# The native compiler

`native/` turns Kravo programs into standalone executables. It is written in
Kravo and uses no outside tool: no Clang, C compiler, assembler, linker or C
library. The released compiler builds this source (`bash scripts/build.sh`), and people use it
through the command:

```bash
kravo build app.kv
./app
```

The compiler alone, with switches for tests (`--emit ir`, `--stress`, `--check`), is
`native/build.kv`. `scripts/build.sh` leaves it as `k2`.
Status: works, and compiles itself. This page is the design. At the end it says [what works](#status),
[what is refused](#what-it-refuses) and [how fast it is](#speed).

## Why this shape

- **Written in Kravo,** so nothing but Kravo is needed to build Kravo, also on a phone.
  The front end was fast enough for that from the start: it compiled its own 5,500 lines
  in about a quarter of a second on a VM, and in 0.1 s now that it is a native program.
- **Starts from bytecode, not syntax.** The bytecode has 66 instructions with
  exact meanings, and scoping, closures, modules, defaults and `defer` are
  already worked out. The VM is the reference: each instruction must do the same
  thing in both.
- **Own machine code.** x86-64 and ARM64 encoders, and an ELF writer.

## Pipeline

| Step | File | In → out |
|---|---|---|
| Front end | `compiler/bundler.kv` | `.kv` files → bytecode program |
| Lower | `native/hir.kv`, `native/infer.kv`, `native/lower.kv` | bytecode → typed SSA → IR |
| Optimize | `native/opt.kv` | IR → IR |
| Machine code | `native/regalloc.kv`, `native/x64.kv`, `native/arm64.kv` | IR → bytes and fixups |
| Write | `native/elf.kv`, `native/pe.kv` for Windows | bytes → executable |
| Runtime | `native/rt/*.kv`, `native/rawlower.kv` | Kravo with `raw` → IR |
| Test oracle | `native/interp.kv` | runs IR with simulated memory |
| Ready-made runtime | `native/ready.kv` | the runtime, compiled once → text inside a compiler → a program |
| All of it | `native/compile.kv` | source → bytes; packs the runtime into a compiler |
| Commands | `cli/build.kv`, `native/build.kv` | `kravo build`, and the one for tests |

`native/ir.kv` is the contract. It has the data structures, a text form
(`show_module`, `parse_module`) and a checker (`verify`). Every step must
produce IR that passes `verify`. Tests may write IR as text.

### The ready-made runtime

The machine code of a runtime function is the same in every program, because runtime
functions are never put into the functions of a program. So a compiler does not compile the
runtime for each program: `native/ready.kv` does that once per machine, while the compiler
itself is compiled, and the result takes the place of `native/rtcode.kv`. For each function
it has the code, the places to patch, and what the function names, in the order in which
lowering would meet it. A program built with it is the same file, byte for byte, as one with
the runtime compiled from `native/rt`; `k2 --check` compares the two, and CI does that for
every test program.

This text and the files for other languages would be a fifth of the compiler if they stood there
as they are. `native/short.kv` gives the pairs of characters that occur most a character of
their own, again and again, so they take less than half the room, and a build still opens
only the functions that it needs.

A compiler makes this code with the back end it runs with. So after a change to `native/`
one round is not enough: `scripts/build.sh` does it right.

### The quick build

For the user there is one build. Inside there are two ways from bytecode to machine code, because the best code
needs a look at the whole program: `kravo run` starts a large program with the code of `kit/`, and the best code
takes its place once it is there. `--quick`, which `kravo help` does not name, is for the tests of Kravo itself:
`run`, `test` and `build` then use only `kit/`. With `build --quick`, `--workers N` sets how many compile at once,
`--why` tells for each file why it was compiled, and `--check` makes everything once more from nothing, compares,
and ends with exit code 1 if anything differs (with `--json`: `why` and `checked`).

The way of `kit/` is another one. It
knows nothing about the whole program, only one file at a time, so a file can be kept as an
*object* and used again. The machine code is slower than that of the usual build, and what it
prints is the same.

```text
app.kv, lib.kv ─► lexer, parser, codegen (one file) ─► kit/quick.kv ─► object ─► kit/link.kv ─► executable
                                          kit/library.kv, native/rt ─► base image ─┘
```

- **One pass** goes over the bytecode of a function and writes x86-64 or ARM64 code at once. Each
  value is a tagged word in a stack of its own, beside the machine's stack; the collector looks
  through it. Whole numbers, comparisons, lists and calls of known functions are done in place.
  Everything else calls the runtime, through a table.
- **Floats:** each object has shared pieces of code for `+`, `-`, `*`, `/`, `==`, `<` and so on, and for a minus
  sign. They do the work when one side is a float in its word and the other one too, or a small int. All else goes
  on to the runtime, so only it decides what is allowed and what an error says.
- **Fields:** the place of `x.name` remembers the header of the last `x` and how far its value is from the start.
  The header of a model tells its fields. A map from `{...}` with 1 to 8 constant names has a number for them
  in bits 8-31, the same for all such maps of the file, and its entries stand right behind the five words.
  `rt_map_resize` and `rt_map_remove` take the number away, since then a value may stand elsewhere.
- **Methods:** where a name belongs to texts, lists or maps, the call looks at the kind and calls the library
  function directly. For a model the place remembers the method it found the last time.
- **The base image** is an ordinary program with the runtime and the library functions that a
  program could call. It is made once for each version of `kravo` and each machine, and copied.
- **After it comes the area:** an index, and each object in a room of its own, whole pages with
  some space to grow. An object finds its state (constants, globals, function objects) at a fixed
  distance after its code, and has no address in it that must be patched. Only the index
  (`native/rt/kit.kv` describes its words) says where objects are, which imports which, and how
  errors name their files.
- **Banks:** in memory an object's state lies 1 GB after its code. So the area is loaded in banks:
  the first GB of it, room for its state, the next GB, and so on, up to 32. Each has two program headers,
  and no object crosses from one to the next. The index holds addresses as they are in memory.
- **Kept objects** lie in `~/.cache/kravo/objects`, named after the SHA-256 of the compiler, the machine
  and the text. The last word is a sum over all others; a damaged one is made again. A **plan** for
  each program tells its files, when each was changed last, and where its object is.
- **To bring a program up to date** (`kit/program.kv`), files with the time that the plan has are not
  even read. The others are read, compiled if there is no object for their text, and put into their
  rooms, or at the end if they no longer fit. The first word of the index is 0 while that goes on,
  and a stamp makes sure that plan and program belong together. The file is written anew when more
  than half of it is waste, or when it is running just now.
- **What is kept has a limit** (`make_room` in `cli/quick.kv`). The time of a kept file says when it was used last,
  give or take a day: using it writes its first bytes once more. Above the limit those that were used
  longest ago go, until a quarter is free. One build in 64 looks at it, and every build when
  `KRAVO_CACHE_MB` is set. If an object goes that a program still needs, it is compiled again.
- **It can prove itself:** `--check` builds the program again in an empty folder and compares every word that counts:
  the base image, the program headers, the index, and each file's object, kept and in the program.
  `tests/keep.kv` does that after each of its changes, and changes a number in a program to see that it is found.
- A file that changed less than 50 ms before it was read is looked at again the next time: it may
  have changed twice at the same time by the system's clock. Linux 6.11 and 6.12 let a program be
  changed while it runs, so there it is always written anew.
- **Workers** are copies of the compiler (`kit.copy`). They take files from a queue, the largest first,
  and write the objects; one for each 100 KB of source, at most one for each core, and at most one
  for each 300 MB of free memory. Each reads its files itself. The process that directs them reads a
  text only to see what it seems to import, and keeps some 2 KB for each file.
- `kravo run` changes a copy and moves it into its place, since somebody may start the program at the same
  time. `--watch` waits for the system to tell of a change (inotify), and looks at the times four times a
  second where it cannot.
- For `kravo test`, a file with tests has an object of its own in which it tells `bridge/testing.kv` its tests, and the main
  file ends with the call that runs them. The base image is another one too: in it `sys.fs` has the stand-ins.

**What it leaves to the usual build:** `use dom`, files of languages that are compiled (C, C++, Rust, Go,
Zig, C#, Java), functions of more than 1 MB on ARM64, files that
import each other, a file name with a tab in it, tests of a program with a `defer` outside its functions, and the
compiler itself. `kravo build --quick` then says why. An error in a program also goes there, so its text is
always the same.

**What it can do and the usual build does not yet**, as the small VM does it. `kravo build` then uses it, and says that
the code is slower than it could be, and why:

- a model with defaults that are computed inside a function or loop. Each run makes a model with its own

Measured on x86-64 with four cores, a program of 1,000 files with 191,000 lines (`./keep-tests ./kravo --speed`):

| | ms |
|---|---:|
| from nothing, one worker | 1,000 to 1,300 |
| from nothing, four workers | 325 to 350 |
| one file changed | 13 |
| nothing changed | 5 |
| `kravo run --watch`, from saving to the first line it prints | 32 |

And large ones, of files of 13 KB (`./keep-tests ./kravo --large 1000`). The cores had other work too:

| Source | Lines | Workers | From nothing | One file changed | Nothing changed | Most memory: main process, worker | Program |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100 MB, 7,439 files | 3,384,743 | 2 | 9.5 s | 0.1 s | 0.05 s | 31 MB, 19 MB | 458 MB |
| 1,011 MB, 74,389 files | 33,846,993 | 2 | 129 s | 0.9 s | 0.2 s | 190 MB, 134 MB | 4,577 MB |
| the same | | 4 | 62 s | 0.8 s | 0.2 s | 164 MB, 127 MB | |

- Such a program is 4.5 times as large as its source, and the kept objects take the same room again.
- A single file needs about 100 MB of memory for each MB of its text, so files of up to 9 MB stay
  under 1 GB. The language itself allows 65,535 constants and as many global names in a file.
- What does not fit is refused: a program with more than 32 GB of objects gets the usual build.

### Small files

`--small` packs the finished program (`native/pack.kv`) into a small program of its own that
holds only the unpacker (`native/rt/unpack.kv`). At start that one asks for memory, unpacks
the program into it, makes the code runnable and no longer writable, and calls it. There is
no second file and no second process. When the result would not be smaller, as for "hello",
the file is the usual one.

Before packing, the program is written so that equal things look equal:

- Calls and the addresses in `lea` (`bl` and `adrp` on ARM64) hold the target, not the
  distance to it, so a call of the same function has the same bytes everywhere.
- The list of places that hold addresses becomes the steps between them.

The packing itself is our own mixture of known ideas: matches with earlier bytes at any
distance, up to 272 bytes long; the last four distances, which cost almost nothing to use
again; and a binary range coder, where each decision has a probability that learns.

- A probability is the mean of two estimates, one that learns fast and one that learns
  slowly. Both are in one register and change with a few instructions and no jump.
- What was guessed for a byte depends on the byte before it and on the byte at the last
  distance; on ARM64 also on its place in the instruction, since those have 4 bytes.
- The packer looks for the cheapest path over 4,096 bytes at a time, with the prices that
  the coder has at that moment.
- 32 bits that must come out right stand at the end. A damaged file ends with "This program
  file is damaged", or does the same as before if the damage does not matter.

`kravo` itself, 2,761,376 bytes on x86-64, packed by:

| | Bytes |
|---|---:|
| gzip, best level | 1,262,229 |
| zstd, level 19 | 1,027,061 |
| LZMA (`xz -9e`) | 963,828 |
| LZMA with its filter for x86 code | 814,572 |
| `--small`, with the unpacker | 761,872 |

A compiler packed this way keeps the texts of `native/short.kv` as they are, because the packer
makes more of those; that is 30,000 bytes of the difference.

It costs time at each start: about 45 ms for `kravo` and 3 ms for `apps/todo.kv`, instead of
1 ms or less. That is why it is a choice.

## IR rules

- Two kinds of values: `i` (64-bit word: int, bool, pointer) and `f` (64-bit float).
  SSA with block parameters instead of phi nodes.
- `add sub mul` wrap. `addc subc mulc` trap on signed overflow; `imm` is the trap id.
  `check v #t` traps when `v` is 0.
- `sdiv` and `srem` must be guarded: the divisor is not 0, and not -1 when the
  dividend is the smallest int. Shift counts are 0 to 63. `clz` and `ctz` of 0 give 64.
  `ftoi` truncates; the input must be in range.
- Comparisons give 0 or 1. Float comparisons are false for NaN, except `fne`.
- Never fuse a multiply and an add: results must equal the VM's.
- `load p #off`, `loadx p i #off` (address `p + i*8 + off`; `loadx8`/`storex8`
  use `p + i + off` and move one byte, zero-extended). `store p v #off`,
  `storex p i v #off`. `copy dst src n` copies `n` bytes; the ranges do not overlap.
- `sload`/`sstore` use numbered 8-byte slots in the frame. Slots start as 0.
- `saddr #off` is an address in the module's zeroed state area, `daddr #d` the
  address of data item `d` (writable, 8-byte aligned), `faddr @f` a function's address.
- `call args @f`, `calli p args`, `syscall n args`. A block that ends in `dead`
  is never reached to its end.
- An op without the `p` flag must not be removed, repeated or reordered with
  another op that has `w` or `x`. An unused `addc` still traps.

### Errors

A runtime error is catchable, so it unwinds the stack.

- `trypush #b` puts a 32-byte record in the frame, `{previous, sp, address of
  block b, depth}`, and stores its address in state word 0. `trypop` restores
  the previous one. Several may be active in one function; each has its own record.
- `unwind p` loads `sp`, depth and the address from the record at `p`, and jumps.
  It does not change state word 0; the runtime does that first.
- A block marked `handler` is entered only that way. No register survives, so
  nothing defined outside may be used there: values go through slots. For
  dominance, handlers count as extra entry points, and `verify` checks this.
- A failing `addc`, `subc`, `mulc`, `check` or `trap` calls the runtime function
  `rt_trap` with the trap id. It does not return. Backends put these calls after
  the function's last block, out of the way.

### Stack and calls

- Calling convention inside a program is the backend's choice. Any number of
  arguments; at most one result.
- One register always holds the call depth left, starting at 9,999 (the VM's limit
  is 10,000 frames including the script). A function marked `counted` takes one on
  entry, gives it back on return, and calls `rt_deep` when none is left. Lowering
  marks every function that can be reached from a recursive one. Runtime functions
  are never counted.
- A call's `pos` is its line and column. The backend writes a frame table as data
  (below), which the runtime uses to print the call trace of an uncaught error, so
  calls cost nothing extra.
- At start the backend's entry code calls `m.entry` with the address of the
  kernel's argument block. The runtime then reserves a large stack with a guard
  page and continues on it with `stackcall f sp arg`.
- `retslot` gives the address of the word that holds this function's own return
  address. A function that uses it is never inlined.
- `savedsp` stores every callee-saved register in the frame and gives the stack
  pointer, so the collector can scan from there to the base.

### Calls that do not come back

A program has many calls that only report an error, from checks that never fail when all is
well: `kravo` has 10,000. Such a call would need about 20 bytes with its arguments. So
functions that never return (`rtsig.NO_RETURN`) and take only whole numbers are called
through one **stub**:

- The code is `call stub` and then a description: a byte with the number of the function in
  this file, and one or more bytes for each argument, which say "register 3", "the constant
  7", "the word 5 of the frame" or "the data at this distance". Most errors take 7 to 9 bytes.
- The stub stores all registers and calls `rt_cold` (`native/rt/err.kv`). That one reads the
  description behind the return address, puts the arguments into their registers and gives
  back the function, and the stub jumps there. So the function sees the stack as if it had
  been called the usual way.
- For the register allocator this is no call. A function whose only calls are errors keeps
  its values in registers and saves none.
- The last argument is often the line of the place. The frame table knows that, so it is not
  in the description.

A program in which nothing can fail, such as "hello", has no `rt_trap`, `rt_deep` or `rt_raise`,
and so none of the code that shows an error. `rt_cold` finds the reader of the frame table
through the data item `"reader"`, which is 0 there.

`rt_trap` takes one word: the kind of error and, times 64, the line.

### Frame table

If `m.named` has `"frames"`, the backend puts the frame table there (`ir.frame_words`). It
tells for each return address of a `call`, `calli` or a call through the stub how large the
frame is, which function that is, and the line. Calls next to each other that say the same
share one place. It is read only when an error is shown or caught, so it is made to be
small. First four words:

1. the number of groups; a group is 64 places;
2. the address of the code minus the address of the table, so the table is the same
   wherever the program is loaded;
3. the size of the largest frame;
4. the unit in which the code is counted: 1 on x86-64, 4 on ARM64.

Then a word for each group: the last return address in it, counted from the code, and
times 2^32 where its bytes begin. Then the bytes, for each place:

- the distance from the place before, in units: 1 to 255 in one byte, or 0 and a number;
- how many lines it is further than the place before, plus 128, in one byte. Where something
  else changed too there is a 0 instead, and then three numbers: how far the function is from
  the one before, the size of the frame in words, and the line.

A *number* has 7 bits in each byte, the lowest first, and 128 more where another byte
follows. A group can be read alone: its first place has all three numbers, and its distance
counts from the last address of the group before.

Size 0 means that a walk up the stack ends there: the entry code's own call, which is the
first place, and `stackcall`. A return address belongs to the first place that ends at or
after it.

`size` is the distance from the stack pointer, as it is when the callee has returned,
to the word that holds the function's own return address. The caller's stack pointer
is always one word above that one. So ARM64 keeps the link register in the top word of
the frame, and walking looks the same on both.

- A function's `label` is its name in the trace. Runtime functions have none and are
  not shown.
- `rt_deep` is called from the entry of the function that has no depth left. The trace
  leaves that function out, as the VM does.
- Inlining a runtime function: calls in it with `pos` 0 get the `pos` of the call that
  is replaced. Inlining a labelled function adds an entry to `m.sites`, and the column in
  the `pos` of its code becomes 2 + the entry's index. In the table, the function is then
  that entry, and the runtime prints the lines of trace that the call would have had.

`m.named` also has `"labels"`: per function where its label is, or 0. `rawlower.finish(m)`
fills it after the optimizer and before the backend. With several files, `"files"` has the number
of each function's file in 16 bits, 0 for the main file, and the names of the files stand behind
the source lines of `INFO_LINES`, name N as line -N. An error keeps the number of its file, and so
does the text that `catch` gets, in its header word: when `defer` raises it again, the report still
names the right file. Only lines of the main file are in the program.

### Data and addresses

A program is loaded at any address. A word of data that holds an address must be corrected
at start, which costs time and 2 to 8 bytes in a list. So data that only the runtime reads
(labels, sites, the lines of the source for error messages) holds **distances**: the entry
`[half word, "r", item]` of a data item stands for 32 bits with the distance from this item
to another one, and the runtime reads them with `rt_near`.

The constant texts of a program lie one after the other in the item `"texts"`: a length and
the bytes. `rt_texts` makes the objects of 48 bytes for them at the start of the program, in
the state area, at places that the compiler knows.

Data items that no code and no other item names are left out (`elf.reached`).

## Values

The lowering works out one type per SSA value over the whole program, and copies
functions per argument type where that keeps a hot path unboxed.

| Known type | Held as |
|---|---|
| int, bool, float | plain `i`, `i` 0 or 1, `f` |
| text, list, map, model, function | pointer |
| not known (`any`) | tagged word |

A tagged word: lowest bit 1 is a 63-bit int (value in the upper bits); lowest
three bits 0 is a pointer; `unset` 2, `none` 10, `false` 18, `true` 26. An int
that needs 64 bits is boxed when it must be `any`.

Lowest three bits `100` is a float, all 64 bits of it: `ror(bits + FLOAT_BIAS, 59)`.
Adding moves the exponents that programs use, and those of 0, infinity and NaN, to a
place where three bits of the sum are always `100`; the rotation brings these three to
the end. So 0 and everything from about 1e-19 to 3.6e19 need no memory, with either sign.
`(x - 4 | y - 4) & 7` is 0 when both are such floats: one test for an operation of two.
Other floats (from 2e-289 to 1e-19, and from 3.6e19 to 2e289) are boxed as before,
and which way it is never shows. The method is "Float Self-Tagging" by Melançon, Serrano
and Feeley ([arXiv 2411.16544](https://arxiv.org/abs/2411.16544)), with one tag, since our
ints take every odd word.

The bytes of a text start at a multiple of 8, and the rest of their last word may be
read. `ir.add_text(m, s)` makes a constant text; `ir.state_place(m, name, bytes)`
reserves state memory.

Every object starts with one header word: bits 0–7 kind, 8–15 element kind or
flags, 32–63 model or function id. In a map bits 8–31 are 0 or a number for its names
([quick build](#the-quick-build)). Sizes are in words; offsets in bytes.

| Kind | Layout after the header |
|---|---|
| 1 float box, 2 int box | 8: value |
| 3 text | 8: bytes, 16: characters in the low half (all ones: not counted) and hash in the high half (0: not computed), 24: address of the bytes, 32: the bytes; or with bit 8 of the header, the buffer they are in |
| 4 list | 8: length, 16: capacity, 24: address of the elements (8 bytes each, 1 byte for BOOL and BYTE, the kind that `bytes` makes). A list made with a known length of at most 480 bytes has them behind these words, otherwise they are a block of their own. Bits 32-63 of the header count the free places in front of the first element: `remove(0)` makes one more and moves nothing |
| 5 map | 8: live entries, the rest belongs to the runtime. A map made with 1 to 8 known keys has the entries in itself |
| 6 model | 8: fields in order |
| 7 function | 8: code address, 16: number of captured cells, 24: cells |
| 8 cell | 8: value |
| 9 buffer | 8: bytes used; data from 16; never scanned |
| 10 words | 8: count; tagged words from 16; scanned |
| 11 builtin, 12 module | 8: number |
| 13 the model itself | nothing; its id is in the header |

Element kinds: 0 `any`, 1 int, 2 float, 3 bool, 4 pointer. A list of ints holds
plain ints, so its elements are not scanned. For models, the runtime table
`rt_model_info` says which fields are pointers or tagged words.

## Memory

A non-moving mark and sweep collector. It runs when a program has made twice as much as was alive
after the last run (at least 512 KB, so that new values stay in the cache; four times as much as long as that is under 4 MB; and in a large heap 64 MB more than was alive). The stack and saved registers are scanned
conservatively: any word that is the start address of a live block counts.
Objects are scanned exactly, by kind. So compiled code needs no root lists, and
one rule: **the start address of an object must stay in a register or slot while
the object, or an address inside it, is in use across a call.** The optimizer
must not keep only `p + off` alive across a call.

`keep v` makes no code. It means that `v` is still needed at this point, so it is in
a register or slot until here. The last pass of the optimizer (`keep_bases`) adds
it where the use of an inner address comes after a call, so lowering need not.

### Alias classes

Lowering can tell the optimizer that two memory ops cannot touch the same place, so
that a list's length and address stay in registers while its elements are written.
The `pos` of `load*`, `store*` and `copy` is a number from 0 to 31 (`!4` in the text
form):

| Class | Meaning |
|---|---|
| 0 | anything; raw runtime code always uses this |
| 1–13 | a field of an object of this kind (`K_LIST` 4, ...). The address operand must be the object's start, with `imm` the offset |
| 14 | the header word of an object of any kind, always read and written with this class |
| 16–20 | an element of a list with element kind 0–4 |
| 21 | the bytes of a text |
| 22 | a global variable (`saddr`) |

Rules: accesses with two different classes, both not 0, never touch the same byte.
Two accesses with the same class from 1 to 15 and different offsets do not either.

## Runtime in Kravo

`native/rt/*.kv` is ordinary Kravo syntax in a small subset: whole numbers,
`if`, `while`, `return`, calls to other runtime functions, top-level `const`.
Every value is one word, `+ - *` wrap, comparisons are signed, and there are no
texts, lists or maps. `use raw` gives the low-level operations, one per IR op:
`raw.load(p, off)`, `raw.store(p, off, v)`, `raw.syscall(n, ...)`, `raw.ult(a, b)`
and so on. `raw.state("name", bytes)` names a place in the state area and gives
its address. Floats are passed as bits, with `raw.bitsf`/`raw.fbits` at the edge.
`native/rtsig.kv` lists every function that lowered code may call, with its types.
Only runtime functions that a program reaches are compiled into it.

## Windows

`--target windows` makes a `.exe` for Windows on x86-64. The machine code is the same as for
Linux; three things differ:

- **The file.** `native/pe.kv` writes it: code, data, the functions it needs from
  `kernel32.dll`, and nothing else. It needs no C library. What a program does not use, such as
  the network (`ws2_32.dll`), is loaded at the first use, and only from the folder of the system.
- **The system calls.** The runtime asks the system in one way, `raw.syscall(number, ...)`
  with the numbers of Linux on x86-64. In a program for Windows that is a call of `rt_win` in
  `native/rt/win.kv`, which does the same with functions of Windows and gives the same numbers
  for errors. So everything else in the runtime is shared, and an error reads the same.
  `raw.import("Name")` is the address of a function of `kernel32.dll`, and `raw.api(f, p)` calls
  it with up to 12 values that stand at `p`.
- **Memory.** Windows wants to be asked for addresses first and for the memory behind them
  later, so the heap asks for more as it grows (`rt_heap_grow`).

**Copies of a program.** [`at the same time`](SPEC.md) works in copies, and Windows cannot copy
a program that runs. Kravo can, because it knows all memory of its programs: `rt_win_fork`
starts the same program once more, and that one reads the memory of the first one (the state
area, the heap in use, the stack, and the other blocks) to the same addresses. Then it sets its
registers and goes on in the same place. If it does not get the same addresses, the work is done one
after the other, as on Linux when there can be no copy.

`native/rtcode.kv` holds only those functions of the ready-made runtime that differ from Linux.

What does not work there yet: `build --quick` (`run` always makes the best build), files of other
languages that must be compiled first, and `--small`. `.bat` and `.cmd` files are not started: cmd.exe
takes their arguments apart in its own way, so an argument could start another program.

## Rules

- The same output, errors, line numbers and exit code as in the small VM (`vm/`). If a
  program uses something not supported yet, the compiler stops with the line and
  the reason. It never guesses.
- A check may be left out only when it is proven that it cannot fail.
- `--allow-fs` and similar permissions are given at build time and stored in the
  program. Without them those calls fail as they do in the VM.
- Pages are never writable and executable at the same time.

## Status

| Part | State |
|---|---|
| IR, text form, checker | works (`kravo test native/ir.kv`) |
| x86-64 and ARM64 code, ELF files | work; compared with the IR interpreter on random programs |
| Numbers, bools, text, lists, maps, models, functions, closures, loops, `try`, `math`, `bit` | work, with the VM's output, error text and exit code |
| `json`, `sys`, `sys.fs`, `random`, `path` | work, with starting other programs (`sys.run`) |
| Windows on x86-64 | works, see [Windows](#windows); CI runs the tests there |
| `web.dom` and a few rare things | refused with the line, see [below](#what-it-refuses) |
| Optimizer | works: small functions go into their callers; lengths, fields and globals stay in registers in loops |
| Compiling itself | works on x86-64 and ARM64 Linux (CI does both): the result compiles itself again to the same 2.0 MB file, byte for byte |
| A real phone | not tried yet |

A compiler that was compiled carries the runtime's sources, so it is one file that does not need this repository. This makes the whole command for an ARM64 machine:

```bash
kravo build --target arm64 cli/kravo.kv --allow-fs --allow-env -o kravo-arm64
```

Tests:

```bash
./kravo build tests/programs.kv -o programs --allow-fs --allow-env --allow-run
./programs --build "./k2 --check" --strict               # all programs; --check looks at the IR after each step
./programs --build "./k2 --target arm64" --strict        # for ARM64, with qemu-aarch64 on another machine
./programs --build ./k2 --target windows --strict        # for Windows, with wine64 on Linux
./programs --build ./k2 --stress                         # memory is collected at every allocation (90 s)
./kravo build tests/random.kv -o random-tests --allow-fs --allow-env --allow-run
./random-tests ./kravo --count 1000                      # random programs, against the small VM
python3 native/tests/check.py --random 1 100             # random IR: machine code against native/interp.kv
python3 native/tests/mathcheck.py --kravo ./kravo        # `math` against exact arithmetic
```

`tests/programs.kv` compares with files beside each program: `.out` and `.err` hold what it must print (`show`'s
time as `[time]`), `.in` and `.args` its input and arguments. Most were written by the command of release 0.5.0,
which was another implementation. For a new program `--save` writes them with this one: read them before you keep them.
The last two tests need Python and do not run in CI.

All programs in `native/tests/programs`, `benchmarks/suite`, `examples` and `apps` build and print what they must.

`math` functions such as `sin` and `exp` round correctly. The math library of a system is off in the last digit for about 1 in 1,000 inputs, so another language can differ there.

### What it refuses

A program that uses one of these stops with the line and the reason. What is refused must
never be compiled wrongly instead.

| In the source | Do this until then |
|---|---|
| Calls to `dom` | Only in a browser: [translate](TRANSLATE.md) the program to JavaScript |
| A `model` inside a function or loop whose defaults are worked out: `size = 2 * n` | Move the model to the top of the file, or use plain values as defaults |

### Imported files

`lib.name` is found while compiling, so it costs no more than a name of the file itself. Everything else that is
done with an imported file (`x = lib`, `print lib`, `lib["name"]`, `lib.keys()`) gets the map of its names
(`give_maps` in `native/hir.kv`). It is made once, when the file has run, and only if the program asks for it.
Nobody can change it, since `lib.name` does not look there: that is an error with its line, in all three ways to run a
program.

### How many copies of a function

A function is compiled once for each set of types that its calls give it, at most 6 times, and 3 times if it is very
large. From 30 operations on, a call uses a copy that is there when the only difference is that a value may also be `none`, a
text, something else or left out: that costs a look, not a copy. Numbers, and lists, maps, functions and models
that differ, still get their own (`near` in `native/infer.kv`).

### Kinds that are only known while it runs

Where the best build cannot tell the kind of a number, it does not always call the runtime:

- **In a loop**, a comparison, or a place in a list, looks at once whether its values are small whole numbers, and
  calls the runtime only when they are not. Outside loops it always calls, because the code is smaller.
- **After a division.** `a / b` of two whole numbers is whole or not. Up to eight steps after it in the same block
  (`+ - * / %` and comparisons of numbers) are compiled twice, once for each (`two_versions` in
  `native/lower.kv`). Not where a `catch` of the same function may need the values.

### Speed

31 December 2026, x86-64, least CPU time in ms. Run it with `bash benchmarks/versus/run.sh`. The VM is that of
release 0.5.0, which was another program.

| Program | VM | Native | Blood 0.0.28 | C (Clang -O3) |
|---|---:|---:|---:|---:|
| `fib` 33 | 230.4 | 16.3 | 15.6 | 17.4 |
| `loop_fn` 10 x 1,000,000 | 175.2 | 4.8 | 6.4 | 6.5 |
| `loop_top` 10,000,000 | 271.4 | 9.0 | 10.2 | 10.2 |
| `sieve` 2,000,000 | 328.0 | 7.8 | 7.1 | 7.6 |
| `quicksort` 100,000 | 93.7 | 9.8 | 7.6 | 8.4 |
| `list_ops` 1,000,000 | 123.6 | 26.5 | 119.1 | 135.2 |
| `nbody` 150,000 | 101.5 | 4.1 | 4.2 | 4.0 |
| `objects` 10,000 | 245.2 | 3.1 | 3.5 | 3.7 |
| `float_math` 1,000,000 | 27.4 | 2.0 | 2.7 | 2.7 |
| `bit_crc32` 3,000,000 | 111.5 | 7.6 | 7.6 | 7.5 |
| `trees` 600 | 137.7 | 7.7 | 9.2 | 18.5 |
| `map_ops` 1,000,000 | 115.0 | 39.3 | 33.8 | 47.1 |
| **Mean speed against the VM** | 1x | 17x | 14x | 13x |

The C programs make the same checks as Kravo: whole numbers that grow too large, and indexes outside a list
(`benchmarks/versus/c/check.h`). Blood is faster on `quicksort`, `map_ops`, `sieve` and `fib`.

The same programs once more, against other languages: 31 December 2026, Intel Xeon at 2.1 GHz, least CPU time
in ms. Times on this machine differ by up to a third from one run to the next.

| Program | Native | C (Clang 18 -O3) | LuaJIT 2.1 | Lua 5.4 | Python 3.13 |
|---|---:|---:|---:|---:|---:|
| `fib` | 16.3 | 17.4 | 39.3 | 204.8 | 361.4 |
| `loop_fn` | 4.4 | 6.4 | 26.8 | 96.2 | 467.7 |
| `loop_top` | 9.0 | 10.2 | 36.6 | 107.2 | 764.7 |
| `sieve` | 8.1 | 7.0 | 26.7 | 127.3 | 219.5 |
| `quicksort` | 8.0 | 7.0 | 17.4 | 47.2 | 157.1 |
| `list_ops` | 28.3 | 135.5 | 393.5 | 472.7 | 532.3 |
| `nbody` | 3.9 | 3.6 | 4.9 | 70.1 | 158.5 |
| `objects` | 3.1 | 3.7 | 28.9 | 291.8 | 281.4 |
| `float_math` | 2.0 | 2.6 | 7.1 | 24.2 | 74.4 |
| `bit_crc32` | 7.6 | 7.5 | 14.7 | 50.1 | 308.7 |
| `trees` | 8.1 | 18.2 | 69.3 | 187.3 | 175.7 |
| `map_ops` | 39.2 | 46.9 | 24.5 | 97.9 | 155.2 |
| **Mean, Native = 1** | 1x | 1.3x as long | 3.4x as long | 14x as long | 32x as long |

Against C, two programs make most of the difference: `list_ops` sorts, where C's `qsort` calls a function for
each comparison, and `trees` asks for memory all the time. Without these two, C takes 1.1 times as long.

Both builds against Python 3.13 with 24 programs, and the memory that values take beside Python, Node and Ruby, are in
[RESEARCH.md](RESEARCH.md#faster-than-python).

**Size and compile time**, on the same machine:

| | |
|---|---|
| "Hello, world!" | 2.7 KB on x86-64, 3.1 KB on ARM64 (Blood 82.6 KB, C 14.5 KB) |
| Compile a "hello" or `fib` | 0.008 s |
| Compile a program of `apps/` | 0.08 to 0.18 s |
| The compiler compiles itself | 3 s, against 20 s when it runs on the VM |

Blood needs about 0.3 to 0.6 s the first time and 0.006 s when nothing changed. How compiling gets faster is in
the [plan](PLAN.md#gec-from-source-to-program-in-no-time).

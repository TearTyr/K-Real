# Files of other languages

A Kravo program can name a file of another language and call its functions:

```python
# stats.py
def mean(numbers):
    return sum(numbers) / len(numbers)
```

```kravo
use "./stats.py" as stats
print stats.mean([1, 2, 6])     # 3.0
```

```bash
kravo run --allow-run app.kv
```

`--allow-run` is needed, since the file runs in another program.

## What must be installed

| Language | Ending | To build | To run the built program |
|---|---|---|---|
| Python | `.py` | nothing | `python3` |
| JavaScript | `.js`, `.mjs`, `.cjs` | nothing | `node`, `bun` or `deno` |
| TypeScript | `.ts`, `.mts`, `.cts`, `.tsx`, `.jsx` | nothing | `bun`, `node` or `deno` |
| Lua | `.lua` | nothing | `lua` or `luajit` |
| Ruby | `.rb` | nothing | `ruby` |
| PHP | `.php` | nothing | `php` |
| Perl | `.pl` | nothing | `perl` |
| Shell | `.sh`, `.bash` | nothing | `bash` |
| C | `.c` | a C compiler such as `gcc` | nothing |
| C++ | `.cpp`, `.cc`, `.cxx` | a C++ compiler such as `g++` | nothing |
| Rust | `.rs` | `rustc` | nothing |
| Go | `.go` | `go` | nothing |
| Zig | `.zig` | `zig` | nothing |
| Java | `.java` | `javac` and `jar` | `java` |
| C# | `.cs` | `dotnet` | `dotnet` |

A first line such as `#!/usr/bin/env luajit` or `#!./venv/bin/python3` picks another program for the file.
A line `// kravo: -lsqlite3 -O3` in a file that is compiled adds options for its compiler.

## How it works

- **Each file runs in a program of its own.** It starts at `use` and stays until the end, so the file keeps what
  its variables hold from call to call.
- **What is passed is copied:** whole numbers, floats, texts, `true`, `false`, `none`, lists and maps, in both
  directions. A change that the other side makes to a list does not come back; let the function return it.
- **An error there is an error here**, with the place in the other file, and `catch` gets it. A crash too: the next
  call starts the file anew, with its variables as they were at the start.
- **What it prints** goes to the same output, in the order it happens.
- **An object that cannot be copied stays there.** You get something that stands for it and can pass it back to
  the same file.
- A call takes about 24 µs, so do much in one call, not a little in many.

## Names

- A name that is a word in Kravo, or a method that every file has, gets a `_` at its end: `times` is
  `it.times_(3, 4)`, and so are `get_`, `has_`, `keys_`, `values_`, `remove_`, `len_`, `print_` and others.
- Kravo finds the functions by reading the file. A name that is not there is an error when you build, with its line:
  `plain.js has no function 'nope' that can be found by reading it, only base, twice.`
- A function that is only made while the file runs is called by its name in a text, with a list of what it gets:
  `it.call("nope", [1, 2])`.
- What may be left out in the other language may be left out here.

## An example for each

Each of these files has a function that adds and one that greets, and this program calls both:

```kravo
use "./them.py" as them
print them.add(2, 3)            # 5
print them.greet("Ann")         # Hello, Ann!
```

**JavaScript**, `them.js`. What the file exports, or every function at its top if it exports nothing:

```javascript
export function add(a, b) { return a + b; }
export const greet = (name = "you") => `Hello, ${name}!`;
```

**TypeScript**, `them.ts`:

```typescript
export function add(a: number, b: number): number { return a + b; }
export function greet(name: string): string { return `Hello, ${name}!`; }
```

**Lua**, `them.lua`. The functions in the table that the file returns, or the global ones:

```lua
local M = {}
function M.add(a, b) return a + b end
function M.greet(name) return "Hello, " .. name .. "!" end
return M
```

**Ruby**, `them.rb`:

```ruby
def add(a, b) = a + b
def greet(name = "you") = "Hello, #{name}!"
```

**PHP**, `them.php`:

```php
<?php
function add($a, $b) { return $a + $b; }
function greet($name = "you") { return "Hello, $name!"; }
```

**Perl**, `them.pl`:

```perl
sub add { my ($x, $y) = @_; return $x + $y; }
sub greet { my ($name) = @_; return "Hello, $name!"; }
```

**Shell**, `them.sh`. A function gets texts and gives what it prints:

```bash
add() { echo $(($1 + $2)); }
greet() { echo "Hello, $1!"; }
```

**C**, `them.c`. No header is needed, and a text is a `const char *`:

```c
#include <stdio.h>
int add(int a, int b) { return a + b; }
const char *greet(const char *name) {
    static char out[100];
    snprintf(out, sizeof out, "Hello, %s!", name);
    return out;
}
```

**C++**, `them.cpp`:

```cpp
#include <string>
int add(int a, int b) { return a + b; }
std::string greet(const std::string &name) { return "Hello, " + name + "!"; }
```

**Rust**, `them.rs`. Functions that are `pub`:

```rust
pub fn add(a: i64, b: i64) -> i64 { a + b }
pub fn greet(name: &str) -> String { format!("Hello, {name}!") }
```

**Go**, `them.go`. Functions with a capital letter, so here `them.Add(2, 3)`:

```go
package them

func Add(a, b int) int { return a + b }
func Greet(name string) string { return "Hello, " + name + "!" }
```

**Zig**, `them.zig`. Functions that are `pub`:

```zig
const std = @import("std");
pub fn add(a: i64, b: i64) i64 { return a + b; }
pub fn greet(gpa: std.mem.Allocator, name: []const u8) ![]const u8 {
    return std.fmt.allocPrint(gpa, "Hello, {s}!", .{name});
}
```

**Java**, `Them.java`. Methods that are `public static`:

```java
public class Them {
    public static int add(int a, int b) { return a + b; }
    public static String greet(String name) { return "Hello, " + name + "!"; }
}
```

**C#**, `them.cs`. Methods that are `public static`, so here `them.Add(2, 3)`:

```csharp
public static class Them {
    public static int Add(int a, int b) => a + b;
    public static string Greet(string name) => $"Hello, {name}!";
}
```

## What does not work

- On Windows, files of Python, JavaScript, Ruby and PHP work. Those that must be compiled first
  (C, C++, Rust, Go, Zig, Java, C#) are refused, and the `bash` and `perl` that come with Git cannot answer.
- `kravo run --fuel`, `--mutate`, `.gec` files and the browser refuse such files, since they start no other programs.
- For packages of Python there is also [`use py`](PYTHON.md).

`bridge/adapters/` holds the part that runs in each language, and `tests/bridge/` the files that the tests use.

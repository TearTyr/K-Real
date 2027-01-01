// What a Kravo program needs in JavaScript, for `kravo translate --to js`. It works in
// browsers and in Node and uses nothing but the language itself.
//
//   int     a number without a part after the point, or a BigInt beyond 2^53
//   float   a number with one; whole floats such as 3.0 are a Whole
//   text    a string, counted in characters and not in units of UTF-16
//   list    an array                map     a Map, in the order of its keys
//   model   a function that makes an Instance
function kravo(table, allowed) {
  const MOST = 9007199254740991;
  const LOW = -(2n ** 63n), HIGH = 2n ** 63n - 1n;
  const node = typeof process !== "undefined" && process.versions && process.versions.node;
  const load = (name) => node ? process.getBuiltinModule(name) : null;
  const files = load("fs");
  const started = performance.now();
  Error.stackTraceLimit = Infinity;

  class Whole { constructor(v) { this.v = v; } }
  class Instance { constructor(model, fields) { this.model = model; this.fields = fields; } }
  class Module { constructor(name, members) { Object.assign(this, members); this.name = name; this.members = members; } }
  class Failure extends Error { constructor(why) { super(why); this.why = why; } }
  class Exit { constructor(code) { this.code = code; } }

  const ABOUT = new WeakMap();      // function -> {name, params, need, kind}
  const isInt = (v) => typeof v === "number" ? Number.isInteger(v) : typeof v === "bigint";
  const isFloat = (v) => typeof v === "number" ? !Number.isInteger(v) : v instanceof Whole;
  const isNumber = (v) => typeof v === "number" || typeof v === "bigint" || v instanceof Whole;
  const real = (v) => v instanceof Whole ? v.v : Number(v);
  const float = (v) => Number.isInteger(v) ? new Whole(v) : v;

  function int(v, what) {           // from a BigInt
    if (v < LOW || v > HIGH) fail("Integer overflow in " + what);
    return v >= -9007199254740991n && v <= 9007199254740991n ? Number(v) : v;
  }

  function type(v) {
    switch (typeof v) {
      case "number": return Number.isInteger(v) ? "int" : "float";
      case "string": return "text";
      case "boolean": return "bool";
      case "bigint": return "int";
      case "function": return about(v).kind;
    }
    if (v === null || v === undefined) return "none";
    if (Array.isArray(v)) return "list";
    if (v instanceof Map) return "map";
    if (v instanceof Whole) return "float";
    return v instanceof Instance ? "instance" : "module";
  }

  // --- errors and their places ---

  function fail(why) { throw new Failure(why); }

  // `table` has a line of this file, the number of its source file and the line there, for
  // each place where the next line is not simply the next one; then the functions.
  const [places, names] = table.split("|").map((part) => part === "" ? [] : part.split(" ").map((x) => x.split(":")));
  const sources = names.shift().map((x) => x.replaceAll("%3", "|").replaceAll("%2", " ").replaceAll("%1", ":").replaceAll("%0", "%"));
  for (const p of places) { p[0] = +p[0]; p[1] = +p[1]; p[2] = +p[2]; }

  function place(line) {
    let low = 0, high = places.length;
    while (low < high) {
      const at = (low + high) >> 1;
      if (places[at][0] <= line) low = at + 1; else high = at;
    }
    const p = places[low - 1];
    if (!p || p[1] < 0) return null;
    let name = "<script>", size = Infinity;
    for (const f of names) {
      if (+f[0] <= line && line <= +f[1] && f[1] - f[0] < size) { name = f[2]; size = f[1] - f[0]; }
    }
    return { file: p[1], line: p[2] + line - p[0], name: name };
  }

  // What stands before the line in a row of a stack, for this file.
  const HERE = (/\(?([^\s(]+):\d+:\d+\)?\s*$/m.exec(String(new Error().stack)) || ["", ""])[1].replace(/^.*@/, "");

  // The calls on the way to an error, the last one first.
  function calls(e) {
    const out = [];
    for (const row of String(e.stack).split("\n")) {
      if (!row.includes(HERE)) continue;
      const m = /:(\d+):\d+\)?\s*$/.exec(row);
      const p = m && place(+m[1]);
      if (p) out.push(p);
    }
    return out;
  }

  function why(e) {
    if (e instanceof Failure) return e.why;
    if (e instanceof RangeError && /call stack|too much recursion/i.test(e.message)) return "Maximum call depth (10000) exceeded";
    if (e instanceof RangeError) return "Memory limit exceeded";
    if (e instanceof ReferenceError) {
      const m = /(?:access |variable:? |variable ')'?([\w$]+)/.exec(e.message);
      if (m) return "Undefined variable '" + m[1].replace(/_$/, "") + "'";
    }
    return null;
  }

  // What `catch` gets.
  function caught(e) {
    if (e instanceof Exit) throw e;
    const text = why(e);
    if (text === null) throw e;
    if (e.line === undefined) e.line = (calls(e)[0] || { line: 0 }).line;
    return "[line:" + e.line + "] " + text;
  }

  function raise(v) { fail(str(v)); }

  function check(good, message) {
    if (!truth(good)) fail(message === undefined ? "Assertion failed" : str(message));
  }

  // --- numbers ---

  function bad(what, a, b) { fail("Cannot apply " + what + " to " + type(a) + " and " + type(b)); }
  function wrong(name, want, v) { fail("'" + name + "' expected " + want + ", got " + type(v)); }

  function add(a, b) {
    if (typeof a === "number" && typeof b === "number") {
      const r = a + b;
      if (Number.isInteger(r)) {
        if (r <= MOST && r >= -MOST && Number.isInteger(a) && Number.isInteger(b)) return r;
      } else return r;
    }
    if (typeof a === "string" && typeof b === "string") return a + b;
    if (isInt(a) && isInt(b)) return int(BigInt(a) + BigInt(b), "addition");
    if (!isNumber(a) || !isNumber(b)) bad("'+'", a, b);
    return float(real(a) + real(b));
  }

  function sub(a, b) {
    if (typeof a === "number" && typeof b === "number") {
      const r = a - b;
      if (Number.isInteger(r)) {
        if (r <= MOST && r >= -MOST && Number.isInteger(a) && Number.isInteger(b)) return r;
      } else return r;
    }
    if (isInt(a) && isInt(b)) return int(BigInt(a) - BigInt(b), "subtraction");
    if (!isNumber(a) || !isNumber(b)) bad("subtraction", a, b);
    return float(real(a) - real(b));
  }

  function mul(a, b) {
    if (typeof a === "number" && typeof b === "number") {
      const r = a * b;
      if (Number.isInteger(r)) {
        if (r <= MOST && r >= -MOST && Number.isInteger(a) && Number.isInteger(b)) return r + 0;
      } else return r;
    }
    if (isInt(a) && isInt(b)) return int(BigInt(a) * BigInt(b), "multiplication");
    if (!isNumber(a) || !isNumber(b)) bad("multiplication", a, b);
    return float(real(a) * real(b));
  }

  function div(a, b) {
    if (isInt(a) && isInt(b)) {
      if (b == 0) fail("Division by zero");
      if (typeof a === "number" && typeof b === "number") {
        // Close to 2^53 a rounded result can look whole; then the rest tells.
        return a % b === 0 ? a / b + 0 : float(a / b);
      }
      const x = BigInt(a), y = BigInt(b);
      return x % y === 0n ? int(x / y, "division") : float(Number(x) / Number(y));
    }
    if (!isNumber(a)) wrong("/", "number", a);
    if (!isNumber(b)) wrong("/", "number", b);
    if (real(b) === 0) fail("Division by zero");
    return float(real(a) / real(b));
  }

  function mod(a, b) {
    if (isInt(a) && isInt(b)) {
      if (b == 0) fail("Modulo by zero");
      if (typeof a === "number" && typeof b === "number") return a % b + 0;
      if (BigInt(a) === LOW && b == -1) fail("Integer overflow in modulo");
      return int(BigInt(a) % BigInt(b), "modulo");
    }
    if (!isNumber(a)) wrong("%", "number", a);
    if (!isNumber(b)) wrong("%", "number", b);
    if (real(b) === 0) fail("Modulo by zero");
    return float(real(a) % real(b));
  }

  function pow(a, b) {
    if (isInt(a) && isInt(b)) {
      if (b < 0 || b > 4294967295) return float(Number(a) ** Number(b));
      let x = BigInt(a), y = Number(b), r = 1n;
      if (y === 0) return 1;
      if (x === 0n || x === 1n) return Number(x);
      if (x === -1n) return y % 2 ? -1 : 1;
      if (y > 64) fail("Integer overflow in power");
      r = x ** BigInt(y);
      return int(r, "power");
    }
    if (!isNumber(a)) wrong("^", "number", a);
    if (!isNumber(b)) wrong("^", "number", b);
    const x = real(a), y = real(b);
    if (x === 1 || x === -1 && !Number.isFinite(y) && !Number.isNaN(y)) return new Whole(1);
    return float(x ** y);
  }

  function neg(a) {
    if (typeof a === "number") return Number.isInteger(a) ? 0 - a : -a;
    if (typeof a === "bigint") return int(-a, "negation");
    if (!(a instanceof Whole)) fail("Cannot negate " + type(a));
    return new Whole(-a.v);
  }

  // -1, 0 or 1; NaN when they have no order.
  function order(a, b) {
    if (typeof a === "number" && typeof b === "number") return a < b ? -1 : a > b ? 1 : a === b ? 0 : NaN;
    if (typeof a === "string" && typeof b === "string") {
      if (a === b) return 0;
      if (!WIDE.test(a) && !WIDE.test(b)) return a < b ? -1 : 1;
      const x = chars(a), y = chars(b);
      for (let i = 0; i < x.length && i < y.length; i++) {
        if (x[i] !== y[i]) return x[i].codePointAt(0) < y[i].codePointAt(0) ? -1 : 1;
      }
      return x.length < y.length ? -1 : 1;
    }
    if (!isNumber(a) || !isNumber(b)) fail("Cannot compare " + type(a) + " and " + type(b));
    if (!isInt(a) || !isInt(b)) { a = real(a); b = real(b); }
    return a < b ? -1 : a > b ? 1 : a == b ? 0 : NaN;
  }

  const lt = (a, b) => typeof a === "number" && typeof b === "number" ? a < b : order(a, b) < 0;
  const le = (a, b) => typeof a === "number" && typeof b === "number" ? a <= b : order(a, b) <= 0;
  const gt = (a, b) => typeof a === "number" && typeof b === "number" ? a > b : order(a, b) > 0;
  const ge = (a, b) => typeof a === "number" && typeof b === "number" ? a >= b : order(a, b) >= 0;

  function eq(a, b) {
    if (a === b) return true;
    if (isNumber(a) && isNumber(b)) return real(a) === real(b) && (!isInt(a) || !isInt(b) || a == b);
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
    return same(a, b);
  }

  // Two lists or maps. Pairs that are already being compared are equal if the rest is.
  function same(a, b) {
    const todo = [a, b], met = new Map();
    while (todo.length) {
      b = todo.pop();
      a = todo.pop();
      if (a === b) continue;
      const lists = Array.isArray(a) && Array.isArray(b);
      if (!lists && !(a instanceof Map && b instanceof Map)) return false;
      if (lists ? a.length !== b.length : a.size !== b.size) return false;
      const known = met.get(a);
      if (known && known.has(b)) continue;
      if (known) known.add(b); else met.set(a, new Set([b]));
      for (const [k, x] of a.entries()) {
        if (!lists && !b.has(k)) return false;
        const y = lists ? b[k] : b.get(k);
        if ((Array.isArray(x) || x instanceof Map) && typeof y === "object" && y !== null) todo.push(x, y);
        else if (!eq(x, y)) return false;
      }
    }
    return true;
  }

  function truth(v) {
    if (typeof v === "boolean") return v;
    if (typeof v === "number") return v !== 0 && v === v;
    if (typeof v === "string") return v !== "";
    if (v === null || v === undefined) return false;
    if (Array.isArray(v)) return v.length > 0;
    if (v instanceof Map) return v.size > 0;
    if (v instanceof Whole) return v.v !== 0;
    return true;
  }

  // --- texts ---

  const WIDE = /[\ud800-\udfff]/;
  let lastText = "", lastChars = [], olderText = "", olderChars = [];

  // The characters, or the text itself when each has one unit.
  function chars(t) {
    if (t.length < 24) return WIDE.test(t) ? Array.from(t) : t;
    if (t === lastText) return lastChars;
    if (t === olderText) return olderChars;
    olderText = lastText; olderChars = lastChars;
    lastText = t;
    lastChars = WIDE.test(t) ? Array.from(t) : t;
    return lastChars;
  }

  // All digits, as Kravo writes them.
  function digits(v) {
    if (!Number.isFinite(v)) return Number.isNaN(v) ? "NaN" : v < 0 ? "-inf" : "inf";
    if (Number.isInteger(v)) return (Object.is(v, -0) || v < 0 ? "-" : "") + BigInt(Math.abs(v)).toString() + ".0";
    return plain(v);
  }

  // The shortest digits, without an exponent.
  function plain(v) {
    const t = String(v), m = /^(-?)(\d)(?:\.(\d+))?e([+-]\d+)$/.exec(t);
    if (!m) return Object.is(v, -0) ? "-0" : t;
    const all = m[2] + (m[3] || ""), at = +m[4];
    if (at < 0) return m[1] + "0." + "0".repeat(-at - 1) + all;
    return m[1] + all + "0".repeat(at - all.length + 1);
  }

  // As `print` writes it.
  function str(v) {
    if (typeof v === "string") return v;
    if (typeof v === "number") return Number.isInteger(v) ? String(v) : digits(v);
    return debug(v);
  }

  const LONGEST = 1048576, DEEPEST = 16;

  // As it stands in a list.
  function debug(v) {
    const out = [], inside = [];
    let size = 0, full = false;
    function put(part) {
      if (full) return;
      if (size >= LONGEST) { full = true; out.push("..."); return; }
      out.push(part);
      size += WIDE.test(part) || /[^\0-\x7f]/.test(part) ? new TextEncoder().encode(part).length : part.length;
    }
    function parts(v, open, close, depth, entries, named) {
      inside.push(v);
      put(open);
      let first = true;
      for (const [k, x] of entries) {
        if (!first) put(", ");
        first = false;
        if (named) put(k + ": ");
        write(x, depth + 1);
        if (full) return;
      }
      put(close);
      put("");
      inside.pop();
    }
    function write(v, depth) {
      if (full) return;
      if (depth > DEEPEST) return put("...");
      if (typeof v === "string") put('"' + v + '"');
      else if (typeof v === "number" || typeof v === "bigint") put(isInt(v) ? String(v) : digits(v));
      else if (v instanceof Whole) put(digits(v.v));
      else if (v === null || v === undefined) put("none");
      else if (typeof v === "boolean") put(String(v));
      else if (typeof v === "function") put(about(v).kind === "model" ? "<model " + about(v).name + ">" : about(v).builtin ? "<builtin " + about(v).name + ">" : "<fn#" + about(v).name.replace(/[<>]/g, "") + ">");
      else if (v instanceof Module) put("<module " + v.name + ">");
      else if (Array.isArray(v)) inside.includes(v) ? put("[...]") : parts(v, "[", "]", depth, v.entries(), false);
      else if (v instanceof Map) inside.includes(v) ? put("{...}") : parts(v, "{", "}", depth, v, true);
      else inside.includes(v) ? put(about(v.model).name + "(...)") : parts(v, about(v.model).name + "(", ")", depth, v.fields, true);
    }
    write(v, 0);
    return out.join("");
  }

  const SPACE = "[\\t-\\r \\x85\\xa0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]*";
  const TRIM = new RegExp("^" + SPACE + "|" + SPACE + "$", "g");
  const trim = (t) => t.replace(TRIM, "");

  function num(v) {
    if (isNumber(v)) return v;
    if (typeof v !== "string") fail("Cannot convert " + type(v) + " to number");
    const t = trim(v);
    if (/^[+-]?\d+$/.test(t)) {
      const n = BigInt(t.replace("+", ""));
      if (n >= LOW && n <= HIGH) return int(n);
    }
    if (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(t)) return float(Number(t));
    const m = /^([+-]?)(inf|infinity|nan)$/i.exec(t);
    if (!m) fail("Cannot convert '" + v + "' to number");
    return /nan/i.test(m[2]) ? NaN : m[1] === "-" ? -Infinity : Infinity;
  }

  function text(name, v) { if (typeof v !== "string") wrong(name, "text", v); return v; }

  function slice(all, args) {
    if (args.length < 1 || args.length > 2) fail("'slice' expected 1 or 2 argument(s), got " + args.length);
    for (const a of args) if (!isInt(a)) wrong("slice", "int", a);
    const n = all.length, at = (i) => Math.max(0, Math.min(n, i < 0 ? Number(i) + n : Number(i)));
    const from = at(args[0]), to = args.length === 2 ? at(args[1]) : n;
    return from < to ? all.slice(from, to) : all.slice(0, 0);
  }

  const LIMIT = 16777216;
  const counts = { len: 0, contains: 1, starts_with: 1, ends_with: 1, split: 1, replace: 2, code: 0, bytes: 0, trim: 0, upper: 0, lower: 0,
    add: 1, pop: 0, get: 1, join: 1, remove: 1, clear: 0, reverse: 0, map: 1, filter: 1, has: 1, keys: 0, values: 0 };

  function count(name, args, want) {
    if (args.length !== want) fail("'" + name + "' expected " + want + " argument(s), got " + args.length);
  }

  const TEXT = {
    slice(t, ...args) { const r = slice(chars(t), args); return typeof r === "string" ? r : r.join(""); },
    len: (t) => chars(t).length,
    contains: (t, x) => t.includes(text("contains", x)),
    starts_with: (t, x) => t.startsWith(text("starts_with", x)),
    ends_with: (t, x) => t.endsWith(text("ends_with", x)),
    split: (t, x) => text("split", x) === "" ? Array.from(t) : t.split(x),
    replace(t, a, b) {
      text("replace", a); text("replace", b);
      if (a === "") fail("replace() pattern cannot be empty");
      const r = t.split(a).join(b);
      if (r.length > LIMIT) fail("replace() result exceeds 16 MiB limit");
      return r;
    },
    code(t) {
      if (chars(t).length !== 1) fail("code() needs exactly one character");
      return t.codePointAt(0);
    },
    bytes: (t) => Array.from(new TextEncoder().encode(t)),
    trim: trim,
    upper: (t) => t.toUpperCase(),
    lower: (t) => t.toLowerCase(),
  };

  // --- lists and maps ---

  function position(i, n) {
    const at = i < 0 ? Number(i) + n : i;
    if (!(at >= 0 && at < n)) fail("Index " + i + " out of bounds for length " + n);
    return at;
  }

  function sorted(xs) {
    const words = xs.every((x) => typeof x === "string");
    if (!words && !xs.every(isNumber)) fail("sort() requires all numbers or all text");
    if (!words && xs.some((x) => Number.isNaN(real(x)))) fail("Cannot sort list containing NaN");
    return xs;
  }

  // For sorting, where an int and a float are compared without rounding the int.
  function exactly(a, b) {
    if (typeof a === "string") return order(a, b);
    if (a instanceof Whole) a = a.v;
    if (b instanceof Whole) b = b.v;
    return a < b ? -1 : a > b ? 1 : 0;
  }

  let callbacks = 0;
  function back(f) {
    if (callbacks >= 40) fail("Maximum callback depth (40) exceeded");
    callbacks++;
    try { return f(); } finally { callbacks--; }
  }

  const LIST = {
    add(xs, x) { xs.push(x); return null; },
    pop(xs) { if (xs.length === 0) fail("Cannot pop from empty list"); return xs.pop(); },
    len: (xs) => xs.length,
    get(xs, i) { if (!isInt(i)) wrong("get", "int", i); return xs[position(i, xs.length)]; },
    slice: (xs, ...args) => slice(xs, args),
    join(xs, by) {
      text("join", by);
      const r = xs.map(str).join(by);
      if (r.length > LIMIT) fail("join() result exceeds 16 MiB limit");
      return r;
    },
    remove(xs, i) { if (!isInt(i)) wrong("remove", "int", i); return xs.splice(position(i, xs.length), 1)[0]; },
    clear(xs) { xs.length = 0; return null; },
    reverse(xs) { xs.reverse(); return null; },
    map(xs, f) { return back(() => xs.slice().map((x) => call(f, x))); },
    filter(xs, f) { return back(() => xs.slice().filter((x) => truth(call(f, x)))); },
    sort(xs, ...by) {
      if (by.length > 1) fail("'sort' expected 0 or 1 argument(s), got " + by.length);
      if (by.length === 0) { sorted(xs).sort(exactly); return null; }
      const keys = LIST.map(xs, by[0]), old = xs.slice();
      if (keys.length !== xs.length) fail("Cannot sort a list that changes while it is sorted");
      sorted(keys);
      const places = keys.map((_, i) => i).sort((a, b) => exactly(keys[a], keys[b]));
      places.forEach((from, to) => { xs[to] = old[from]; });
      return null;
    },
  };

  const key = (name, k) => text(name, k);
  const MAP = {
    get(m, k, ...other) {
      if (other.length > 1) fail("'get' expected 1 or 2 argument(s), got " + (other.length + 1));
      const v = m.get(key("get", k));
      return v === undefined ? (other.length ? other[0] : null) : v;
    },
    has: (m, k) => m.has(key("has", k)),
    len: (m) => m.size,
    keys: (m) => Array.from(m.keys()),
    values: (m) => Array.from(m.values()),
    remove(m, k) {
      change(m);
      const v = m.get(key("remove", k));
      m.delete(k);
      return v === undefined ? null : v;
    },
  };

  const FIXED = new WeakSet();      // the names of a file
  function change(m) { if (FIXED.has(m)) fail("The names of an imported file cannot be changed"); }

  const map = (...pairs) => new Map(pairs);

  // x.name
  function field(x, name) {
    if (x instanceof Instance) {
      const v = x.fields.get(name);
      if (v !== undefined) return v;
      const f = methods(x.model).get(name);
      if (f) {
        const g = tag((...args) => f(x, ...args), about(f).name, about(f).params.slice(1), about(f).need - 1);
        ABOUT.get(g).of = [x, f];
        return g;
      }
      fail("Model '" + about(x.model).name + "' has no field '" + name + "'");
    }
    if (x instanceof Map) {
      const v = x.get(name);
      if (v === undefined) fail("Map has no key '" + name + "'");
      return v;
    }
    if (x instanceof Module && x.name === "math") {
      if (name === "PI" || name === "E") return x.members[name];
      fail("math has no member '" + name + "'");
    }
    fail("Cannot read field '" + name + "' on " + type(x));
  }

  function set_field(x, name, v) {
    if (x instanceof Instance) {
      if (!x.fields.has(name)) fail("Model '" + about(x.model).name + "' has no field '" + name + "'");
      x.fields.set(name, v);
    } else if (x instanceof Map) {
      change(x);
      x.set(name, v);
    } else fail("Cannot set field '" + name + "' on " + type(x));
  }

  // x[i]
  function item(x, i) {
    if (Array.isArray(x)) {
      if (typeof i === "number" && i >= 0 && i < x.length && Number.isInteger(i)) return x[i];
      if (!isInt(i)) fail("Cannot index list with " + type(i));
      return x[position(i, x.length)];
    }
    if (typeof x === "string") {
      if (!isInt(i)) fail("Cannot index text with " + type(i));
      const all = chars(x);
      return all[position(i, all.length)];
    }
    if (x instanceof Map) {
      if (typeof i !== "string") fail("Cannot index map with " + type(i));
      return field(x, i);
    }
    if (x instanceof Instance && typeof i === "string") {
      if (!x.fields.has(i)) fail("Model '" + about(x.model).name + "' has no field '" + i + "'");
      return x.fields.get(i);
    }
    fail("Cannot index " + type(x) + " with " + type(i));
  }

  function set_item(x, i, v) {
    if (Array.isArray(x) && isInt(i)) x[position(i, x.length)] = v;
    else if ((x instanceof Map || x instanceof Instance) && typeof i === "string") set_field(x, i, v);
    else fail("Cannot assign index " + type(i) + " on " + type(x));
  }

  // The steps on the left side of `otherwise`: null where nothing is.
  function find(x, name) {
    if (x === null) return null;
    if (x instanceof Map) { const v = x.get(name); return v === undefined ? null : v; }
    return field(x, name);
  }

  function find_item(x, i) {
    if (x === null) return null;
    if (typeof i === "function") i = i();
    if (x instanceof Map) return MAP.get(x, i);
    if (isInt(i) && (Array.isArray(x) || typeof x === "string")) {
      const n = len(x);
      if (i >= n || i < -n) return null;
    }
    return item(x, i);
  }

  function within(v, x) {
    if (Array.isArray(x)) return x.some((y) => eq(v, y));
    if (typeof x === "string") {
      if (typeof v !== "string") fail("'in' on text requires text needle, got " + type(v));
      return x.includes(v);
    }
    if (x instanceof Map || x instanceof Instance) {
      if (typeof v !== "string") fail("'in' on " + type(x) + " requires text key, got " + type(v));
      return (x.fields || x).has(v);
    }
    fail("Cannot check membership in " + type(x));
  }

  // What a loop goes through: as it is when the loop starts.
  function each(x) {
    if (Array.isArray(x)) return x.slice();
    if (typeof x === "string") return Array.from(x);
    if (x instanceof Map) return Array.from(x.keys());
    if (x instanceof Instance) return Array.from(x.fields.keys());
    fail("Cannot iterate over " + type(x));
  }

  function* between(from, to) {
    for (let i = from; i < to; i++) yield i;
  }

  function numbers(a, b) {
    for (const x of b === undefined ? [a] : [a, b]) if (!isInt(x)) wrong("range", "int", x);
    return b === undefined ? between(0, a) : between(a, b);
  }

  function times(n) {
    if (!isInt(n)) fail("repeat count must be int, got " + type(n));
    if (n < 0) fail("repeat count cannot be negative");
    return between(0, n);
  }

  // --- functions and models ---

  function tag(f, name, params, need, kind = "function") {
    ABOUT.set(f, { name, params, need, kind });
    return f;
  }

  const TRAILING = /_$/;

  // A function without defaults says itself what it takes.
  function about(f) {
    let a = ABOUT.get(f);
    if (!a) {
      const m = /^(?:function\s*([\w$]*))?\s*\(([^)]*)\)/.exec(Function.prototype.toString.call(f)) || [];
      const params = m[2] ? m[2].split(",").map((p) => p.trim().replace(TRAILING, "")) : [];
      a = { name: (m[1] || "<lambda>").replace(TRAILING, ""), params, need: params.length, kind: "function" };
      ABOUT.set(f, a);
    }
    return a;
  }

  // Notes the names of the parameters, and how many must be given.
  const takes = (need, params, f) => tag(f, (/^function\s*([\w$]+)/.exec(Function.prototype.toString.call(f)) || ["", "<lambda>"])[1].replace(TRAILING, ""), params, need);

  function call(f, ...args) {
    if (typeof f !== "function") fail("Value of type " + type(f) + " is not callable");
    const a = ABOUT.get(f) || about(f);
    if (a.kind === "model" || a.builtin) return f(...args);
    if (args.length > a.params.length) fail("Too many arguments for function '" + a.name + "'");
    if (args.length < a.need) fail("Missing required argument '" + a.params[args.length] + "' for '" + a.name + "'");
    return f(...args);
  }

  // Calls with names: `names` has null for an argument without one.
  function named(f, names, args) {
    if (typeof f !== "function") fail("Value of type " + type(f) + " is not callable");
    if (about(f).of) return named(about(f).of[1], [null, ...names], [about(f).of[0], ...args]);
    const a = about(f), model = a.kind === "model", own = new Array(a.params.length);
    if (a.builtin) {
      for (const n of names) if (n !== null) fail("Built-in '" + a.name + "' does not accept named arguments");
      return f(...args);
    }
    let next = 0;
    args.forEach((v, i) => {
      let at = next;
      if (names[i] === null) {
        if (at >= own.length) fail("Too many arguments for " + (model ? "model '" : "function '") + a.name + "'");
        next++;
      } else {
        at = a.params.indexOf(names[i]);
        if (at < 0) fail(model ? "Model '" + a.name + "' has no field '" + names[i] + "'" : "Function '" + a.name + "' has no parameter '" + names[i] + "'");
      }
      if (own[at] !== undefined) fail("Duplicate argument '" + a.params[at] + "' for " + (model ? "model " : "") + "'" + a.name + "'");
      own[at] = v;
    });
    if (!model) for (let i = 0; i < a.need; i++) if (own[i] === undefined) fail("Missing required argument '" + a.params[i] + "' for '" + a.name + "'");
    return f(...own);
  }

  // A function that a name is set to, when that name is set more than once.
  const named_function = (need, name, params, f) => tag(f, name, params, need);

  const or = (a, other) => truth(a) ? a : other();
  const and = (a, other) => truth(a) ? other() : a;

  const lacks = (name, of) => fail("Missing required argument '" + name + "' for '" + of + "'");

  function copy(v, depth = 0) {
    if (depth > 64) fail("Default value nesting exceeds limit (64)");
    if (Array.isArray(v)) return v.map((x) => copy(x, depth + 1));
    if (v instanceof Map) return new Map(Array.from(v, ([k, x]) => [k, copy(x, depth + 1)]));
    return v;
  }

  const METHODS = new WeakMap();
  const methods = (model) => METHODS.get(model);

  // `fields` has [name] or [name, default].
  function model(name, fields, own = {}) {
    const names = fields.map((f) => f[0]);
    const all = new Map();
    const make = function (...args) {
      if (args.length > fields.length) fail("Too many arguments for model '" + name + "'");
      const out = new Map();
      for (let i = 0; i < fields.length; i++) {
        let v = args[i];
        if (v === undefined) {
          if (fields[i].length === 1) fail("Missing required field '" + names[i] + "' for model '" + name + "'");
          v = copy(fields[i][1]);
        }
        out.set(names[i], v);
      }
      return new Instance(make, out);
    };
    tag(make, name, names, 0, "model");
    for (const k of Object.keys(own)) {
      const f = own[k], word = k;
      let a = ABOUT.get(f);
      if (!a) {
        const params = /\(([^)]*)\)/.exec(Function.prototype.toString.call(f))[1].split(",").map((p) => p.trim().replace(TRAILING, ""));
        a = { params, need: params.length, kind: "function" };
      }
      ABOUT.set(f, { ...a, name: name + "." + word });
      all.set(word, f);
    }
    METHODS.set(make, all);
    return make;
  }

  // x.name(...)
  function send(x, name, ...args) {
    if (x instanceof Instance) {
      const f = methods(x.model).get(name);
      if (f) return call(f, x, ...args);
      if (name === "has" || name === "keys") { count(name, args, counts[name]); return MAP[name](x.fields, ...args); }
      fail("Model '" + about(x.model).name + "' has no method '" + name + "'");
    }
    let own = null;
    if (Array.isArray(x)) own = LIST;
    else if (typeof x === "string") own = TEXT;
    else if (x instanceof Map) {
      if (!Object.hasOwn(MAP, name)) {
        const f = x.get(name);
        if (typeof f === "function") return call(f, ...args);
      }
      own = MAP;
    } else if (x instanceof Module) {
      if (!Object.hasOwn(x.members, name) || typeof x.members[name] !== "function") fail(x.name + " has no function '" + name + "'");
      const want = x.counts[name], full = x.name === "bit" ? name : x.name + "." + name;
      if (want !== undefined && args.length !== want) fail("'" + full + "' expected " + want + " argument(s), got " + args.length);
      return x.members[name](...args);
    }
    if (own === null || !Object.hasOwn(own, name)) fail(type(x) + " has no method '" + name + "'");
    if (name === "get" && own === MAP) { if (args.length < 1 || args.length > 2) fail("'get' expected 1 or 2 argument(s), got " + args.length); }
    else if (counts[name] !== undefined) count(name, args, counts[name]);
    return own[name](x, ...args);
  }

  // The same where x may be nothing, left of `otherwise`.
  function ask(x, name, args) { return x === null ? null : send(x, name, ...args()); }

  // --- always there ---

  function len(x) {
    if (typeof x === "string") return chars(x).length;
    if (Array.isArray(x)) return x.length;
    if (x instanceof Map) return x.size;
    fail("len() unsupported for " + type(x));
  }

  function range(...args) {
    if (args.length < 1 || args.length > 2) fail("range() expected 1 or 2 arguments, got " + args.length);
    for (const x of args) if (!isInt(x)) wrong("range", "int", x);
    const from = args.length === 2 ? args[0] : 0, to = args[args.length - 1];
    if (to - from > 1000000) fail("range() size limit (1,000,000) exceeded");
    return Array.from(between(from, to));
  }

  let pending = "", read = new Uint8Array(0), closed = false;

  function out(t) {
    if (globalThis.kravo_output) { globalThis.kravo_output(t); return; }
    pending += t;
    if (pending.length > 65536 || !node) flush();
  }

  // What is wrong, for the one who started the program.
  function tell(t) {
    if (globalThis.kravo_error) globalThis.kravo_error(t); else if (node) put(2, t); else console.error(t);
  }

  function put(fd, t) {
    const all = new TextEncoder().encode(t);
    for (let at = 0; at < all.length;) {
      try { at += files.writeSync(fd, all, at); } catch (e) { if (e.code !== "EAGAIN") throw e; }
    }
  }

  function flush() {
    if (node) {
      const t = pending;
      pending = "";
      if (t !== "") put(1, t);
      return;
    }
    const rows = pending.split("\n");
    pending = rows.pop();
    for (const row of rows) console.log(row);
  }

  function print(v) { out(str(v) + "\n"); }

  function show(v) {
    const at = calls(new Error());
    const depth = at.length - 1, ms = (performance.now() - started).toFixed(3);
    out("[" + ms + "ms] [line:" + at[0].line + "] [depth:" + depth + "] [" + type(v) + "] " + debug(v) + "\n");
  }

  function input(...prompt) {
    if (prompt.length > 1) fail("input() expected 0 or 1 argument(s), got " + prompt.length);
    if (!node) return globalThis.prompt ? globalThis.prompt(prompt.length ? str(prompt[0]) : "") : null;
    if (prompt.length) out(str(prompt[0]));
    flush();
    let at;
    while ((at = read.indexOf(10)) < 0 && !closed) {
      const more = new Uint8Array(65536);
      let n = 0;
      try { n = files.readSync(0, more); } catch (e) { if (e.code === "EAGAIN") continue; if (e.code !== "EOF") throw e; }
      if (n === 0) { closed = true; break; }
      read = Uint8Array.from([...read, ...more.subarray(0, n)]);
    }
    if (read.length === 0) return null;
    if (at < 0) at = read.length;
    let end = at;
    if (end > 0 && read[end - 1] === 13) end--;
    const row = read.subarray(0, end);
    read = read.slice(at + 1);
    try { return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(row); } catch (e) { fail("Failed to read stdin: stream did not contain valid UTF-8"); }
  }

  const one = (name, f) => {
    const g = (...args) => { count(name, args, 1); return f(args[0]); };
    tag(g, name, [], 0).call = undefined;
    ABOUT.get(g).builtin = true;
    return g;
  };
  const wide = (name, f) => { tag(f, name, [], 0); ABOUT.get(f).builtin = true; return f; };
  const builtins = {
    len: one("len", len), type_of: one("type_of", type), text: one("text", str), num: one("num", num),
    range: wide("range", range), input: wide("input", input),
  };

  // --- modules ---

  function module(name, counts, members) {
    const m = new Module(name, members);
    m.counts = counts;
    return m;
  }

  const number = (name, v) => { if (!isNumber(v)) wrong(name, "number", v); return real(v); };
  const whole = (name, v) => { if (!isInt(v)) wrong(name, "int", v); return v; };

  function rounded(name, f) {
    return (x) => {
      if (isInt(x)) return x;
      const r = f(number("math." + name, x));
      if (!(r >= -9223372036854775808 && r < 9223372036854775808)) fail("math." + name + " result is out of int range");
      return int(BigInt(r));
    };
  }

  // The same type as what goes in.
  const pick = (name, f) => (...args) => {
    const [x, y] = args.map((a) => number("math." + name, a));
    return args.every(isInt) ? args[f(args[0], args[1]) ? 0 : 1] : args[f(x, y) || y !== y ? 0 : 1];
  };
  const least = (x, y) => x < y, most = (x, y) => x > y;
  const fl = (name, f) => (x) => float(f(number("math." + name, x)));

  const math = module("math", { abs: 1, sqrt: 1, sin: 1, cos: 1, tan: 1, log: 1, exp: 1, clamp: 3, floor: 1, ceil: 1, round: 1, min: 2, max: 2, pow: 2 }, {
    PI: Math.PI, E: Math.E,
    abs(x) {
      number("math.abs", x);
      return isInt(x) ? (x < 0 ? neg(x) : x) : float(Math.abs(real(x)));
    },
    min: pick("min", least), max: pick("max", most),
    clamp(x, low, high) {
      for (const a of [x, low, high]) number("math.clamp", a);
      if (gt(low, high)) fail("math.clamp requires min <= max");
      return math.members.min(math.members.max(x, low), high);
    },
    floor: rounded("floor", Math.floor), ceil: rounded("ceil", Math.ceil),
    round: rounded("round", (x) => Math.sign(x) * (Math.abs(x) % 1 >= 0.5 ? Math.ceil(Math.abs(x)) : Math.floor(Math.abs(x)))),
    sqrt: fl("sqrt", Math.sqrt), sin: fl("sin", Math.sin), cos: fl("cos", Math.cos), tan: fl("tan", Math.tan),
    log: fl("log", Math.log), exp: fl("exp", Math.exp),
    pow: (x, y) => pow(float(number("math.pow", x)), float(number("math.pow", y))),
  });

  const bits = (name, v) => BigInt(whole(name, v));
  const small = (a, b) => typeof a === "number" && typeof b === "number" && (a | 0) === a && (b | 0) === b;
  const signed = (v) => int(BigInt.asIntN(64, v));
  const view = new DataView(new ArrayBuffer(8));
  const shift = (name, n) => { whole(name, n); if (n < 0 || n > 63) fail("Shift amount must be 0 to 63"); return Number(n); };
  const bit = module("bit", { band: 2, bor: 2, bxor: 2, shl: 2, shr: 2, bnot: 1, chr: 1, float_bits: 1, float_from_bits: 1 }, {
    band: (a, b) => small(a, b) ? a & b : typeof a === "number" && a >= 0 && Number.isInteger(a) && typeof b === "number" && (b | 0) === b && b >= 0 ? (a % 4294967296) & b : signed(bits("band", a) & bits("band", b)),
    bor: (a, b) => small(a, b) ? a | b : signed(bits("bor", a) | bits("bor", b)),
    bxor: (a, b) => small(a, b) ? a ^ b : signed(bits("bxor", a) ^ bits("bxor", b)),
    bnot: (a) => signed(~bits("bnot", a)),
    shl(a, n) {
      n = shift("shl", n);
      if (typeof a === "number" && a >= 0 && Number.isInteger(a)) { const r = a * 2 ** n; if (r <= MOST) return r; }
      return signed(bits("shl", a) << BigInt(n));
    },
    shr(a, n) {
      n = shift("shr", n);
      if (typeof a === "number" && a >= 0 && Number.isInteger(a)) return Math.floor(a / 2 ** n);
      return signed(BigInt.asUintN(64, bits("shr", a)) >> BigInt(n));
    },
    chr(n) {
      whole("chr", n);
      if (n < 0 || n > 0x10ffff || n >= 0xd800 && n <= 0xdfff) fail("chr(): " + n + " is not a character");
      return String.fromCodePoint(Number(n));
    },
    float_bits(x) { view.setFloat64(0, number("float_bits", x)); return signed(view.getBigInt64(0)); },
    float_from_bits(n) { view.setBigInt64(0, bits("float_from_bits", n)); return float(view.getFloat64(0)); },
  });

  // JSON, with Kravo's own errors.
  function parse(t) {
    text("json.parse", t);
    if (t.length > LIMIT) fail("JSON input exceeds 16 MiB size limit");
    let p = 0;
    const space = () => { while (p < t.length && " \t\n\r".includes(t[p])) p++; };
    const digit = (i) => t[i] >= "0" && t[i] <= "9";
    function read_text() {
      let out = "", from = ++p;
      for (;;) {
        if (p >= t.length) fail("Unterminated JSON string");
        const c = t[p];
        if (c === '"') { out += t.slice(from, p++); return out; }
        if (c < " ") fail("Unescaped control character in JSON string");
        if (c !== "\\") { p++; continue; }
        out += t.slice(from, p++);
        if (p >= t.length) fail("Unterminated escape in JSON string");
        const e = t[p++], at = '"\\/bfnrt'.indexOf(e);
        if (at >= 0) out += '"\\/\b\f\n\r\t'[at];
        else if (e === "u") {
          const unit = () => {
            const h = t.slice(p, p + 4);
            if (!/^[0-9a-f]*$/i.test(h)) fail("Invalid hex digit in JSON \\u escape");
            if (h.length < 4) fail("Incomplete \\u escape in JSON string");
            p += 4;
            return parseInt(h, 16);
          };
          const a = unit();
          if (a >= 0xdc00 && a < 0xe000) fail("Invalid lone low surrogate in JSON");
          if (a >= 0xd800 && a < 0xdc00) {
            if (t[p] !== "\\" || t[p + 1] !== "u") fail("Invalid Unicode surrogate in JSON");
            p += 2;
            const b = unit();
            if (b < 0xdc00 || b > 0xdfff) fail("Invalid Unicode surrogate pair in JSON");
            out += String.fromCharCode(a, b);
          } else out += String.fromCharCode(a);
        } else fail("Invalid JSON escape '\\" + String.fromCodePoint(t.codePointAt(p - 1)) + "'");
        from = p;
      }
    }
    function read_number() {
      const from = p;
      if (t[p] === "-") p++;
      if (!digit(p)) fail("Invalid JSON number");
      if (t[p] === "0") p++; else while (digit(p)) p++;
      let is_whole = true;
      if (t[p] === ".") {
        is_whole = false;
        if (!digit(++p)) fail("Invalid fraction in JSON number");
        while (digit(p)) p++;
      }
      if (t[p] === "e" || t[p] === "E") {
        is_whole = false;
        p++;
        if (t[p] === "+" || t[p] === "-") p++;
        if (!digit(p)) fail("Invalid exponent in JSON number");
        while (digit(p)) p++;
      }
      const all = t.slice(from, p);
      if (is_whole) { const n = BigInt(all); if (n >= LOW && n <= HIGH) return int(n); }
      const v = Number(all);
      if (!Number.isFinite(v)) fail("JSON number out of range");
      return float(v);
    }
    function value(depth) {
      space();
      if (p >= t.length) fail("Unexpected end of JSON input");
      const c = t[p];
      for (const [word, v] of [["null", null], ["true", true], ["false", false]]) {
        if (c !== word[0]) continue;
        if (!t.startsWith(word, p)) fail("Invalid JSON token (expected '" + word + "')");
        p += word.length;
        return v;
      }
      if (c === '"') return read_text();
      if (c === "-" || digit(p)) return read_number();
      if (c !== "[" && c !== "{") fail("Unexpected JSON character '" + String.fromCodePoint(t.codePointAt(p)) + "'");
      if (depth >= 64) fail("JSON nesting exceeds limit (64)");
      p++;
      space();
      const out = c === "[" ? [] : new Map(), close = c === "[" ? "]" : "}";
      if (t[p] === close) { p++; return out; }
      for (;;) {
        let k;
        if (c === "{") {
          space();
          if (t[p] !== '"') fail("Expected string key in JSON object");
          k = read_text();
          space();
          if (t[p] !== ":") fail("Expected ':' in JSON object");
          p++;
        }
        const v = value(depth + 1);
        if (c === "[") out.push(v); else out.set(k, v);
        space();
        if (t[p] === ",") { p++; continue; }
        if (t[p] !== close) fail("Expected ',' or '" + close + "' in JSON " + (c === "[" ? "array" : "object"));
        p++;
        return out;
      }
    }
    const v = value(0);
    space();
    if (p < t.length) fail("Unexpected trailing data in JSON");
    return v;
  }

  function stringify(v) {
    const open = [];
    function write(v, depth) {
      if (depth > 64) fail("JSON nesting exceeds limit (64)");
      if (v === null) return "null";
      if (typeof v === "string") return JSON.stringify(v).replace(/[\x7f]/g, "\x7f");
      if (typeof v === "boolean" || isInt(v)) return String(v);
      if (isNumber(v)) {
        if (!Number.isFinite(real(v))) fail("Cannot serialize NaN or Infinity to JSON");
        return plain(real(v));
      }
      const list = Array.isArray(v), kind = type(v);
      if (!list && kind !== "map" && kind !== "instance") fail("Cannot serialize " + kind + " to JSON");
      if (open.includes(v)) fail("Cannot serialize circular " + kind + " to JSON");
      open.push(v);
      const parts = list ? v.map((x) => write(x, depth + 1)) : Array.from(v.fields || v, ([k, x]) => JSON.stringify(k) + ":" + write(x, depth + 1));
      open.pop();
      return list ? "[" + parts.join(",") + "]" : "{" + parts.join(",") + "}";
    }
    const t = write(v, 0);
    if (t.length > LIMIT) fail("JSON output exceeds 16 MiB size limit");
    return t;
  }

  const json = module("json", { parse: 1, stringify: 1 }, { parse, stringify });

  const START = -7046029254386353131n;
  let state = START;
  function next() {
    const cut = (v) => BigInt.asUintN(64, v);
    let x = cut(state);
    x ^= x >> 12n;
    x = cut(x ^ (x << 25n));
    x ^= x >> 27n;
    state = x;
    return cut(x * 2685821657736338717n);
  }
  const random = module("random", { seed: 1, float: 0, int: 2 }, {
    seed(n) { whole("random.seed", n); state = n == 0 ? START : BigInt(n); return null; },
    float: () => float(Number(next() >> 11n) * 0.00000000000000011102230246251565),
    int(low, high) {
      whole("random.int", low); whole("random.int", high);
      if (low > high) fail("random.int requires min <= max");
      return int(BigInt.asIntN(64, BigInt(low) + next() % (BigInt(high) - BigInt(low) + 1n)));
    },
  });

  const slashes = (t) => t.replaceAll("\\", "/");
  const ending = (t) => t.replace(/\/+$/, "");
  const path = module("path", { normalize: 1, join: 2, dirname: 1, basename: 1, ext: 1 }, {
    normalize(t) {
      t = slashes(text("path.normalize", t));
      const out = [], all = t.startsWith("/");
      for (const s of t.split("/")) {
        if (s === "..") { if (out.length && out.at(-1) !== "..") out.pop(); else if (!all) out.push(s); }
        else if (s !== "" && s !== ".") out.push(s);
      }
      return (all ? "/" : "") + out.join("/") || ".";
    },
    join(a, b) {
      text("path.join", a); text("path.join", b);
      return path.members.normalize(a === "" || b.startsWith("/") || b.startsWith("\\") ? b : a + "/" + b);
    },
    dirname(t) {
      t = slashes(text("path.dirname", t));
      if (t === "/") return t;
      const at = ending(t).lastIndexOf("/");
      return at === 0 ? "/" : t.slice(0, Math.max(0, at));
    },
    basename(t) { t = ending(slashes(text("path.basename", t))); return t.slice(t.lastIndexOf("/") + 1); },
    ext(t) {
      text("path.ext", t);
      t = path.members.basename(t);
      const at = t.lastIndexOf(".");
      return at > 0 ? t.slice(at + 1) : "";
    },
  });

  const kit = module("kit", {}, {});        // what only Kravo's own files use; nothing of it is here

  const may = (what) => allowed.includes(what);
  // With --allow-run, `kravo translate` refuses a program that uses one of these.
  const not_here = (name) => () => fail("Running programs disabled — pass --allow-run to enable sys." + name);
  const sys = module("sys", { args: 0, env: 1, time_ms: 0, monotonic_ms: 0, eprint: 1, write: 1, read_line: 0, run: 2, start: 2, send: 2, receive: 1, finish: 1, stop: 1 }, {
    start: not_here("start"), send: not_here("send"), receive: not_here("receive"), finish: not_here("finish"), stop: not_here("stop"),
    args: () => node ? process.argv.slice(2) : [],
    env(name) {
      if (text("sys.env", name) === "") fail("sys.env key cannot be empty");
      if (!may("env")) fail("Environment access disabled — pass --allow-env to enable sys.env");
      const v = node ? process.env[name] : undefined;
      return v === undefined ? null : v;
    },
    time_ms: () => float(Date.now()),
    monotonic_ms: () => float(performance.now() - started),
    write(v) { out(str(v)); return null; },
    eprint(v) { flush(); tell(str(v) + "\n"); return null; },
    read_line: () => input(),
    exit(...args) {
      if (args.length > 1) fail("sys.exit expected 0 or 1 argument(s), got " + args.length);
      const code = args.length ? whole("sys.exit", args[0]) : 0;
      if (code < 0 || code > 255) fail("sys.exit code must be between 0 and 255");
      flush();
      if (node) process.exit(Number(code));
      throw new Exit(code);
    },
    run(program, args) {
      text("sys.run", program);
      if (!Array.isArray(args)) wrong("sys.run", "list", args);
      args.forEach((a) => text("sys.run", a));
      if (!may("run") || !node) fail("Running programs disabled — pass --allow-run to enable sys.run");
      flush();
      const r = load("child_process").spawnSync(program, args, { stdio: ["ignore", "pipe", "pipe"], maxBuffer: LIMIT });
      if (r.error) fail("Cannot run '" + program + "': " + told(r.error));
      const words = (b) => { try { return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(b); } catch (e) { fail("Output of '" + program + "' is not UTF-8"); } };
      const code = r.status === null ? 128 + load("os").constants.signals[r.signal] : r.status;
      return map(["code", code], ["output", words(r.stdout)], ["error", words(r.stderr)]);
    },
  });

  function told(e) {
    if (e.code === "ERR_INVALID_ARG_VALUE") return "file name contained an unexpected NUL byte";
    if (!e.code || e.errno === undefined) return e.message;
    const say = { ENOENT: "No such file or directory", EACCES: "Permission denied", EISDIR: "Is a directory", ENOTDIR: "Not a directory", EEXIST: "File exists", ENOTEMPTY: "Directory not empty", EPERM: "Operation not permitted", ELOOP: "Too many levels of symbolic links", ENAMETOOLONG: "File name too long", EROFS: "Read-only file system", ENOSPC: "No space left on device", EINVAL: "Invalid argument" };
    return (say[e.code] || e.code) + " (os error " + Math.abs(e.errno) + ")";
  }

  function disk(name, what, f) {
    return (p, ...rest) => {
      text("fs." + name, p);
      if (p === "") fail("'fs." + name + "' path cannot be empty");
      for (const r of rest) if (name !== "write_bytes") text("fs." + name, r);
      if (name === "write_bytes" && !(Array.isArray(rest[0]) && rest[0].every((x) => isInt(x) && x >= 0 && x <= 255))) fail("fs.write_bytes needs a list of ints from 0 to 255");
      if (!may("fs") || !node) fail("File access disabled — pass --allow-fs to enable sys.fs");
      try { return f(p, ...rest); } catch (e) {
        if (e instanceof Failure) throw e;
        if (what === null) return false;
        let say = what;
        if (e.code === "ENOTEMPTY") say = "Cannot remove directory";
        if (e.code === "EISDIR") say = what.replace("Cannot open", "Cannot read");
        fail((name === "append" ? "Cannot open '" + p + "' for append: " : say + " '" + p + "': ") + told(e));
      }
    };
  }

  const words_of = (p) => {
    const all = files.readFileSync(p);
    if (all.length > LIMIT) fail("File '" + p + "' exceeds 16 MiB read limit");
    try { return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(all); } catch (e) { fail("File '" + p + "' is not valid UTF-8 text"); }
  };
  const fs = module("fs", { read: 1, read_bytes: 1, write_bytes: 2, write: 2, replace: 2, append: 2, exists: 1, list_dir: 1, read_lines: 1, is_dir: 1, size: 1, make_runnable: 1, mkdir: 1, remove: 1, full_path: 1 }, {
    read: disk("read", "Cannot open", words_of),
    read_bytes: disk("read_bytes", "Cannot open", (p) => Array.from(files.readFileSync(p))),
    read_lines: disk("read_lines", "Cannot open", (p) => {
      const rows = words_of(p).split("\n");
      if (rows.at(-1) === "") rows.pop();
      else return rows.map((r, i) => i < rows.length - 1 ? r.replace(/\r$/, "") : r);
      return rows.map((r) => r.replace(/\r$/, ""));
    }),
    write: disk("write", "Cannot write", (p, t) => { files.writeFileSync(p, t); return null; }),
    replace: disk("replace", "Cannot write", (p, t) => {
      const was = files.statSync(p, { throwIfNoEntry: false }), part = p + ".new";
      if (was && was.isDirectory()) throw Object.assign(new Error(), { code: "EISDIR", errno: -21 });
      if (was && !was.isFile()) throw Object.assign(new Error(), { code: "EINVAL", errno: -22 });
      files.rmSync(part, { force: true });
      const f = files.openSync(part, "wx");
      try {
        if (was) files.fchmodSync(f, was.mode & 511);
        files.writeFileSync(f, t);
        files.fsyncSync(f);
      } catch (e) { files.closeSync(f); files.rmSync(part, { force: true }); throw e; }
      files.closeSync(f);
      try { files.renameSync(part, p); } catch (e) { files.rmSync(part, { force: true }); throw e; }
      return null;
    }),
    write_bytes: disk("write_bytes", "Cannot write", (p, list) => {
      files.writeFileSync(p, Uint8Array.from(list));
      return null;
    }),
    append: disk("append", "Cannot append to", (p, t) => { files.appendFileSync(p, t); return null; }),
    exists: disk("exists", null, (p) => files.existsSync(p)),
    is_dir: disk("is_dir", null, (p) => files.statSync(p).isDirectory()),
    size: disk("size", "Cannot stat", (p) => files.statSync(p).size),
    list_dir: disk("list_dir", "Cannot list directory", (p) => files.readdirSync(p).sort(order)),
    mkdir: disk("mkdir", "Cannot create directory", (p) => {
      // One folder at a time: the `recursive` of Node never comes back from /proc.
      for (let i = 1; i <= p.length; i++) {
        if (i < p.length && p[i] !== "/" || p[i - 1] === "/") continue;
        const part = p.slice(0, i);
        try { files.mkdirSync(part); } catch (e) {
          const there = files.statSync(part, { throwIfNoEntry: false });
          if (there && !there.isDirectory() && i < p.length) files.statSync(part + "/");      // "Not a directory"
          if (!there || !there.isDirectory()) throw e;
        }
      }
      if (p === "") files.mkdirSync(p);
      return null;
    }),
    remove: disk("remove", "Cannot remove", (p) => { if (files.lstatSync(p).isDirectory()) files.rmdirSync(p); else files.unlinkSync(p); return null; }),
    make_runnable: disk("make_runnable", "Cannot make runnable", (p) => { const m = files.statSync(p).mode & 4095; files.chmodSync(p, m | (m & 292) >> 2); return null; }),
    full_path: disk("full_path", "Cannot find", (p) => files.realpathSync(p)),
  });

  // --- a page in a browser ---

  const page = (f) => (...args) => { if (typeof document === "undefined") fail("web.dom is not supported on this host"); return f(...args); };
  const part = (name, id) => document.getElementById(text("dom." + name, id)) || fail("No element with id '" + id + "'");
  const writable = (e) => ["INPUT", "TEXTAREA", "SELECT"].includes(e.tagName);
  const dom = module("dom", { set_text: 2, get_text: 1, create: 4, set_style: 3, clear: 1, alert: 1, on_click: 2 }, {
    set_text: page((id, t) => { const e = part("set_text", id); if (writable(e)) e.value = str(t); else e.textContent = str(t); return null; }),
    get_text: page((id) => { const e = part("get_text", id); return writable(e) ? String(e.value) : e.textContent; }),
    // create(parent, kind, id, text)
    create: page((parent, kind, id, t) => {
      const e = document.createElement(text("dom.create", kind));
      e.id = text("dom.create", id);
      e.textContent = str(t);
      part("create", parent).append(e);
      return null;
    }),
    set_style: page((id, name, v) => { part("set_style", id).style.setProperty(text("dom.set_style", name).replaceAll("_", "-"), str(v)); return null; }),
    clear: page((id) => { part("clear", id).replaceChildren(); return null; }),
    alert: page((t) => { globalThis.alert(str(t)); return null; }),
    on_click: page((id, f) => {
      if (typeof f !== "function") wrong("dom.on_click", "function", f);
      part("on_click", id).addEventListener("click", () => guard(() => call(f)));
      return null;
    }),
  });

  // --- files and the start ---

  // A file of the program: it runs once, when the first `use` comes to it.
  function file(body) {
    let found = null, open = false;
    return () => {
      if (found) return found;
      if (open) fail("Circular import detected");
      open = true;
      found = new Map(body().filter(([, v]) => v !== undefined));
      open = false;
      FIXED.add(found);
      return found;
    };
  }

  // A name that may not have a value yet.
  function got(v, name) { if (v === undefined) fail("Undefined variable '" + name + "'"); return v; }
  function fixed(v, name) { fail("Cannot reassign constant '" + name + "'"); }
  function once(old, v, name) { if (old !== undefined) fail("Constant '" + name + "' is already defined"); return v; }

  function told_error(e) {
    const text = why(e);
    if (text === null) return null;
    const all = calls(e);
    const where = (p) => p.file > 0 ? sources[p.file] + ": " : "";
    let t = all.length ? "RuntimeError at line " + (e.line || all[0].line) + ":1 — " + where(all[0]) + text + "\n" : "RuntimeError — " + text + "\n";
    all.forEach((p, i) => {
      if (all.length > 20 && i === 10) t += "  ... " + (all.length - 20) + " more calls ...\n";
      if (all.length <= 20 || i < 10 || i >= all.length - 10) t += "  in " + p.name + " (line " + p.line + (p.file > 0 ? " of " + sources[p.file] : "") + ")\n";
    });
    return t;
  }

  // Runs it and tells an error that nobody catches.
  function guard(f) {
    try { f(); } catch (e) {
      if (e instanceof Exit) { flush(); return Number(e.code); }
      const t = told_error(e);
      if (t === null) throw e;
      flush();
      tell(t);
      return 1;
    }
    flush();
    return 0;
  }

  function start(body) {
    // The program runs in a thread of its own, because only such a one can have a stack for
    // 10,000 calls.
    const threads = load("worker_threads");
    if (node && threads.isMainThread) {
      const t = new threads.Worker(HERE.startsWith("file:") ? new URL(HERE) : HERE, { argv: process.argv.slice(2), resourceLimits: { stackSizeMb: 64, maxOldGenerationSizeMb: 8192 } });
      t.on("exit", (code) => process.exit(code));
      return 0;
    }
    const code = guard(body);
    if (node && code !== 0) process.exit(code);
    return code;
  }

  return { float, add, sub, mul, div, mod, pow, neg, lt, le, gt, ge, eq, truth, str, map, field, set_field, item, set_item, find, find_item, ask,
    within, each, numbers, times, call, named, takes, lacks, model, send, type, caught, raise, check, print, show, got, fixed, once, file, start,
    or, and, named_function, len, num, range, input, builtins, math, bit, json, random, path, sys, fs, dom, kit };
}

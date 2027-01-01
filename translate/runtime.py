# What a Kravo program needs in Python, for `kravo translate --to python`. It uses nothing
# but Python 3.8 or later and its own library.
#
#   int, float, text, bool, none, list     the same things in Python
#   map     a dict                         model    makes an Instance
import json as _json
import math as _math
import os as _os
import re as _re
import struct as _struct
import subprocess as _subprocess
import sys as _sys
import threading as _threading
import time as _time

kv = _sys.modules[__name__]
unset = type("Unset", (), {})()
LOW, HIGH, LIMIT = -(2 ** 63), 2 ** 63 - 1, 16777216
NUMBERS = (int, float)
_started = _time.monotonic()
_allowed, _places, _names, _sources = "", [], [], []


class Failure(Exception):
    line = None


class Instance:
    __slots__ = ("model", "fields")

    def __init__(self, model, fields):
        self.model, self.fields = model, fields


class Model:
    def __init__(self, name, fields, methods):
        self.name, self.fields, self.methods = name, fields, methods

    def __call__(self, *args):
        return _make(self, args)


class Module:
    def __init__(self, name, counts, **members):
        self.name, self.counts, self.members = name, counts, members
        for k, f in members.items():
            setattr(self, k, f)


class Names(dict):      # those of a file, which nobody can change
    pass


class Builtin:
    def __init__(self, name, f):
        self.name, self.f = name, f

    def __call__(self, *args):
        return self.f(*args)


class Bound:            # a method that remembers its instance
    def __init__(self, of, f):
        self.of, self.f = of, f

    def __call__(self, *args):
        return self.f(self.of, *args)


TYPES = {int: "int", float: "float", str: "text", bool: "bool", type(None): "none", list: "list", dict: "map", Names: "map",
         Instance: "instance", Model: "model", Module: "module"}


def type_of(v):
    return TYPES.get(type(v), "function")


# --- errors and their places ---

def fail(why):
    raise Failure(why)


def _place(line):
    low, high = 0, len(_places)
    while low < high:
        at = (low + high) // 2
        if _places[at][0] <= line:
            low = at + 1
        else:
            high = at
    if low == 0 or _places[low - 1][1] < 0:
        return None
    p = _places[low - 1]
    name, size = "<script>", HIGH
    for start, end, word in _names:
        if start <= line <= end and end - start < size:
            name, size = word, end - start
    return p[1], p[2] + line - p[0], name


# The calls on the way to an error, the last one first.
def _calls(e):
    out, t = [], e.__traceback__
    while t is not None:
        if t.tb_frame.f_code.co_filename == __file__:
            p = _place(t.tb_lineno)
            if p:
                out.append(p)
        t = t.tb_next
    return out[::-1]


def _why(e):
    if isinstance(e, Failure):
        return e.args[0]
    if isinstance(e, RecursionError):
        return "Maximum call depth (10000) exceeded"
    if isinstance(e, MemoryError):
        return "Memory limit exceeded"
    if isinstance(e, NameError):
        m = _re.search(r"(?:variable|name) '(\w+)'", str(e))
        if m:
            return f"Undefined variable '{_re.sub('_$', '', m[1])}'"
    return None


def caught(e):
    why = _why(e)
    if why is None:
        raise e
    if getattr(e, "line", None) is None:
        e.line = (_calls(e) or [(0, 0, "")])[0][1]
    return f"[line:{e.line}] {why}"


def throw(v):
    fail(str_(v))


def check(good, message=unset):
    if not truth(good):
        fail("Assertion failed" if message is unset else str_(message))


# --- numbers ---

def _bad(what, a, b):
    fail(f"Cannot apply {what} to {type_of(a)} and {type_of(b)}")


def _wrong(name, want, v):
    fail(f"'{name}' expected {want}, got {type_of(v)}")


def _fits(v, what):
    if LOW <= v <= HIGH:
        return v
    fail("Integer overflow in " + what)


def _real(v):
    return v if type(v) is float else float(v)


def add(a, b):
    s, t = type(a), type(b)
    if s is int and t is int:
        r = a + b
        return r if LOW <= r <= HIGH else _fits(r, "addition")
    if s is str and t is str or s is float and t is float:
        return a + b
    if s not in NUMBERS or t not in NUMBERS:
        _bad("'+'", a, b)
    return float(a) + float(b)


def sub(a, b):
    s, t = type(a), type(b)
    if s is int and t is int:
        r = a - b
        return r if LOW <= r <= HIGH else _fits(r, "subtraction")
    if s not in NUMBERS or t not in NUMBERS:
        _bad("subtraction", a, b)
    return float(a) - float(b)


def mul(a, b):
    s, t = type(a), type(b)
    if s is int and t is int:
        r = a * b
        return r if LOW <= r <= HIGH else _fits(r, "multiplication")
    if s not in NUMBERS or t not in NUMBERS:
        _bad("multiplication", a, b)
    return float(a) * float(b)


def _both(name, a, b):
    for v in (a, b):
        if type(v) not in NUMBERS:
            _wrong(name, "number", v)
    return float(a), float(b)


def div(a, b):
    if type(a) is int and type(b) is int:
        if b == 0:
            fail("Division by zero")
        return _fits(a // b, "division") if a % b == 0 else float(a) / float(b)
    x, y = _both("/", a, b)
    if y == 0:
        fail("Division by zero")
    return x / y


def mod(a, b):
    if type(a) is int and type(b) is int:
        if b == 0:
            fail("Modulo by zero")
        if a >= 0 and b > 0:
            return a % b
        if a == LOW and b == -1:
            fail("Integer overflow in modulo")
        r = abs(a) % abs(b)
        return -r if a < 0 else r
    x, y = _both("%", a, b)
    if y == 0:
        fail("Modulo by zero")
    return _math.nan if _math.isinf(x) else _math.fmod(x, y)


def _float_pow(x, y):
    try:
        return _math.pow(x, y)
    except OverflowError:
        return -_math.inf if x < 0 and y % 2 == 1 else _math.inf
    except ValueError:
        if x == 0:
            return -_math.inf if _math.copysign(1, x) < 0 and y % 2 == 1 else _math.inf
        return _math.nan


def pow_(a, b):
    if type(a) is int and type(b) is int:
        if not 0 <= b <= 4294967295:
            return _float_pow(float(a), float(b))
        if a in (0, 1, -1) or b < 64:
            return _fits(a ** b if b < 64 else a ** (b % 2 + 2), "power")
        fail("Integer overflow in power")
    return _float_pow(*_both("^", a, b))


def neg(a):
    if type(a) is int:
        return _fits(-a, "negation")
    if type(a) is not float:
        fail("Cannot negate " + type_of(a))
    return -a


def _order(a, b):
    s, t = type(a), type(b)
    if not (s is str and t is str or s in NUMBERS and t in NUMBERS):
        fail(f"Cannot compare {type_of(a)} and {type_of(b)}")
    if s is not t:
        return float(a), float(b)
    return a, b


def lt(a, b):
    if type(a) is int and type(b) is int:
        return a < b
    a, b = _order(a, b)
    return a < b


def le(a, b):
    if type(a) is int and type(b) is int:
        return a <= b
    a, b = _order(a, b)
    return a <= b


def gt(a, b):
    if type(a) is int and type(b) is int:
        return a > b
    a, b = _order(a, b)
    return a > b


def ge(a, b):
    if type(a) is int and type(b) is int:
        return a >= b
    a, b = _order(a, b)
    return a >= b


def eq(a, b):
    s, t = type(a), type(b)
    if a is b:
        return s is not float or a == a
    if s is t:
        if s is list or s is dict or s is Names:
            return _same(a, b)
        return a == b if s in (int, str, float, bool) else a is b
    if s in NUMBERS and t in NUMBERS:
        return float(a) == float(b)
    return s in (dict, Names) and t in (dict, Names) and _same(a, b)


# Two lists or maps. Pairs that are already being compared are equal if the rest is.
def _same(a, b):
    todo, met = [(a, b)], set()
    while todo:
        a, b = todo.pop()
        if a is b or (id(a), id(b)) in met:
            continue
        lists = type(a) is list
        if lists != (type(b) is list) or not isinstance(b, (list, dict)) or len(a) != len(b):
            return False
        met.add((id(a), id(b)))
        for x in range(len(a)) if lists else a:
            if not lists and x not in b:
                return False
            x, y = a[x], b[x]
            if isinstance(x, (list, dict)):
                todo.append((x, y))
            elif not eq(x, y):
                return False
    return True


def truth(v):
    t = type(v)
    if t is bool:
        return v
    if t is float:
        return v != 0 and v == v
    if t in (int, str, list, dict, Names, type(None)):
        return bool(v)
    return True


# --- texts ---

def _shortest(v):
    t = repr(v)
    if "e" not in t:
        return t
    head, power = t.split("e")
    sign = "-" if head[0] == "-" else ""
    whole, _, rest = head.lstrip("-").partition(".")
    at = len(whole) + int(power)
    digits = whole + rest
    if at <= 0:
        return sign + "0." + "0" * -at + digits
    return sign + digits + "0" * (at - len(digits))


def _digits(v):
    if v != v:
        return "NaN"
    if _math.isinf(v):
        return "inf" if v > 0 else "-inf"
    if v == int(v):
        return ("-" if _math.copysign(1, v) < 0 else "") + str(abs(int(v))) + ".0"
    return _shortest(v)


def str_(v):
    t = type(v)
    return v if t is str else str(v) if t is int else debug(v)


def _about(f):
    if isinstance(f, (Model, Builtin)):
        return f.name, [], 0
    skip = 0
    if type(f) is Bound:
        f, skip = f.f, 1
    c, name = f.__code__, f.__name__
    params = [_re.sub("_$", "", p) for p in c.co_varnames[skip:c.co_argcount]]
    name = getattr(f, "kravo_name", None) or ("<lambda>" if name.startswith("kv_f") else _re.sub("_$", "", name))
    return name, params, len(params) - len(f.__defaults__ or ())


def debug(v):
    out, inside = [], []
    size, full = 0, False

    def put(part):
        nonlocal size, full
        if full:
            return
        if size >= 1048576:
            full = True
            part = "..."
        out.append(part)
        size += len(part) if part.isascii() else len(part.encode("utf-8"))

    def parts(v, start, stop, depth, entries):
        inside.append(v)
        put(start)
        first = True
        for k, x in entries:
            if not first:
                put(", ")
            first = False
            if k is not None:
                put(k + ": ")
            write(x, depth + 1)
            if full:
                return
        put(stop)
        put("")
        inside.pop()

    def write(v, depth):
        t = type(v)
        if full:
            return
        if depth > 16:
            put("...")
        elif t is str:
            put('"' + v + '"')
        elif t is int:
            put(str(v))
        elif t is float:
            put(_digits(v))
        elif v is None:
            put("none")
        elif t is bool:
            put("true" if v else "false")
        elif t is Module:
            put(f"<module {v.name}>")
        elif t is list or t is dict or t is Names or t is Instance:
            name = v.model.name + "(" if t is Instance else "[" if t is list else "{"
            stop = ")" if t is Instance else "]" if t is list else "}"
            if any(x is v for x in inside):
                put(name + "..." + stop)
            else:
                parts(v, name, stop, depth, ((None, x) for x in v) if t is list else (v.fields if t is Instance else v).items())
        else:
            put(("<model " if t is Model else "<builtin " if t is Builtin else "<fn#") + _about(v)[0].strip("<>") + ">")

    write(v, 0)
    return "".join(out)


SPACE = "\t\n\v\f\r \x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"


def num(v):
    if type(v) in NUMBERS:
        return v
    if type(v) is not str:
        fail(f"Cannot convert {type_of(v)} to number")
    t = v.strip(SPACE)
    if _re.fullmatch(r"[+-]?[0-9]+", t) and LOW <= int(t) <= HIGH:
        return int(t)
    if not _re.fullmatch(r"[+-]?(([0-9]+\.?[0-9]*|\.[0-9]+)(e[+-]?[0-9]+)?|inf|infinity|nan)", t, _re.I):
        fail(f"Cannot convert '{v}' to number")
    return float(t)


def _text(name, v):
    if type(v) is not str:
        _wrong(name, "text", v)
    return v


def _int(name, v):
    if type(v) is not int:
        _wrong(name, "int", v)
    return v


def _slice(all, *args):
    for a in args:
        _int("slice", a)
    n = len(all)
    at = [max(0, min(n, a + n if a < 0 else a)) for a in args]
    return all[at[0]:at[1] if len(at) == 2 else n]


def _position(i, n):
    at = i + n if i < 0 else i
    if not 0 <= at < n:
        fail(f"Index {i} out of bounds for length {n}")
    return at


def _replace(t, a, b):
    _text("replace", a), _text("replace", b)
    if a == "":
        fail("replace() pattern cannot be empty")
    if len(t) + t.count(a) * (len(b) - len(a)) > LIMIT:
        fail("replace() result exceeds 16 MiB limit")
    return t.replace(a, b)


def _code(t):
    if len(t) != 1:
        fail("code() needs exactly one character")
    return ord(t)


TEXT = {
    "slice": (1, 2, _slice), "len": (0, 0, len), "trim": (0, 0, lambda t: t.strip(SPACE)),
    "contains": (1, 1, lambda t, x: _text("contains", x) in t),
    "starts_with": (1, 1, lambda t, x: t.startswith(_text("starts_with", x))),
    "ends_with": (1, 1, lambda t, x: t.endswith(_text("ends_with", x))),
    "split": (1, 1, lambda t, x: list(t) if _text("split", x) == "" else t.split(x)),
    "replace": (2, 2, _replace), "code": (0, 0, _code), "bytes": (0, 0, lambda t: list(t.encode("utf-8"))),
    "upper": (0, 0, str.upper), "lower": (0, 0, str.lower),
}


# --- lists and maps ---

def _sorted(xs):
    if not all(type(x) is str for x in xs):
        if not all(type(x) in NUMBERS for x in xs):
            fail("sort() requires all numbers or all text")
        if any(x != x for x in xs):
            fail("Cannot sort list containing NaN")
    return xs


def _sort(xs, by=unset):
    if by is unset:
        _sorted(xs).sort()
        return
    keys, old = [call(by, x) for x in xs[:]], xs[:]
    if len(keys) != len(xs):
        fail("Cannot sort a list that changes while it is sorted")
    _sorted(keys)
    xs[:] = [old[i] for i in sorted(range(len(keys)), key=keys.__getitem__)]


def _remove(xs, i):
    return xs.pop(_position(_int("remove", i), len(xs)))


def _join_list(xs, by):
    parts = [str_(x) for x in xs]
    if sum(map(len, parts)) + len(_text("join", by)) * (len(parts) - 1) > LIMIT:
        fail("join() result exceeds 16 MiB limit")
    return by.join(parts)


_callbacks = 0


def _back(f):
    def g(*args):
        global _callbacks
        if _callbacks >= 40:
            fail("Maximum callback depth (40) exceeded")
        _callbacks += 1
        try:
            return f(*args)
        finally:
            _callbacks -= 1
    return g


def _pop(xs):
    if not xs:
        fail("Cannot pop from empty list")
    return xs.pop()


def _map_get(m, k, other=None):
    return m.get(_text("get", k), other)


def _map_remove(m, k):
    _change(m)
    return m.pop(_text("remove", k), None)


LIST = {
    "add": (1, 1, lambda xs, x: xs.append(x)), "pop": (0, 0, _pop), "len": (0, 0, len),
    "get": (1, 1, lambda xs, i: xs[_position(_int("get", i), len(xs))]), "slice": (1, 2, _slice),
    "join": (1, 1, _join_list), "remove": (1, 1, _remove),
    "clear": (0, 0, lambda xs: xs.clear()), "reverse": (0, 0, lambda xs: xs.reverse()),
    "map": (1, 1, _back(lambda xs, f: [call(f, x) for x in xs[:]])), "filter": (1, 1, _back(lambda xs, f: [x for x in xs[:] if truth(call(f, x))])),
    "sort": (0, 1, _sort),
}
MAP = {
    "get": (1, 2, _map_get), "has": (1, 1, lambda m, k: _text("has", k) in m), "len": (0, 0, len),
    "keys": (0, 0, list), "values": (0, 0, lambda m: list(m.values())), "remove": (1, 1, _map_remove),
}


def _change(m):
    if type(m) is Names:
        fail("The names of an imported file cannot be changed")


def field(x, name):
    t = type(x)
    if t is Instance:
        if name in x.fields:
            return x.fields[name]
        if name in x.model.methods:
            return Bound(x, x.model.methods[name])
        fail(f"Model '{x.model.name}' has no field '{name}'")
    if t is dict or t is Names:
        if name in x:
            return x[name]
        fail(f"Map has no key '{name}'")
    if t is Module and x.name == "math":
        if name in ("PI", "E"):
            return x.members[name]
        fail(f"math has no member '{name}'")
    fail(f"Cannot read field '{name}' on {type_of(x)}")


def set_field(x, name, v):
    if type(x) is Instance:
        if name not in x.fields:
            fail(f"Model '{x.model.name}' has no field '{name}'")
        x.fields[name] = v
    elif isinstance(x, dict):
        _change(x)
        x[name] = v
    else:
        fail(f"Cannot set field '{name}' on {type_of(x)}")


def item(x, i):
    t = type(x)
    if t is list or t is str:
        if type(i) is not int:
            fail(f"Cannot index {type_of(x)} with {type_of(i)}")
        if 0 <= i < len(x):
            return x[i]
        return x[_position(i, len(x))]
    if type(i) is not str or t is not dict and t is not Instance and t is not Names:
        fail(f"Cannot index {type_of(x)} with {type_of(i)}")
    if t is Instance and i not in x.fields:
        fail(f"Model '{x.model.name}' has no field '{i}'")
    return field(x, i)


def set_item(x, i, v):
    if type(x) is list and type(i) is int:
        x[_position(i, len(x))] = v
    elif isinstance(x, (dict, Instance)) and type(i) is str:
        set_field(x, i, v)
    else:
        fail(f"Cannot assign index {type_of(i)} on {type_of(x)}")


# The steps on the left side of `otherwise`: None where nothing is.
def find(x, name):
    if x is None:
        return None
    return x.get(name) if isinstance(x, dict) else field(x, name)


def find_item(x, i):
    if x is None:
        return None
    i = i()
    if isinstance(x, dict):
        return _map_get(x, i)
    if type(i) is int and type(x) in (list, str) and not -len(x) <= i < len(x):
        return None
    return item(x, i)


def ask(x, name, args):
    return None if x is None else send(x, name, *args())


def within(v, x):
    if type(x) is list:
        return any(eq(v, y) for y in x)
    if type(x) is str:
        if type(v) is not str:
            fail(f"'in' on text requires text needle, got {type_of(v)}")
        return v in x
    if isinstance(x, (dict, Instance)):
        if type(v) is not str:
            fail(f"'in' on {type_of(x)} requires text key, got {type_of(v)}")
        return v in (x.fields if type(x) is Instance else x)
    fail("Cannot check membership in " + type_of(x))


def each(x):
    if isinstance(x, (list, str, dict)):
        return list(x)
    if type(x) is Instance:
        return list(x.fields)
    fail("Cannot iterate over " + type_of(x))


def numbers(*args):
    for a in args:
        _int("range", a)
    return range(*args)


def times(n):
    if type(n) is not int:
        fail("repeat count must be int, got " + type_of(n))
    if n < 0:
        fail("repeat count cannot be negative")
    return range(n)


# --- functions and models ---

def call(f, *args):
    t = type(f)
    if t is Model:
        return _make(f, args)
    if t is Builtin:
        return f.f(*args)
    if type_of(f) != "function":
        fail(f"Value of type {type_of(f)} is not callable")
    n = len(args)
    if t is Bound or f.__code__.co_argcount != n:
        name, params, need = _about(f)
        if n > len(params):
            fail(f"Too many arguments for function '{name}'")
        if n < need:
            fail(f"Missing required argument '{params[n]}' for '{name}'")
    return f(*args)


def named(f, names, args):
    if type_of(f) not in ("function", "model"):
        fail(f"Value of type {type_of(f)} is not callable")
    if type(f) is Builtin:
        if any(n is not None for n in names):
            fail(f"Built-in '{f.name}' does not accept named arguments")
        return f.f(*args)
    if type(f) is Bound:
        return named(f.f, [None] + names, [f.of] + args)
    name, params, need = _about(f)
    is_model = type(f) is Model
    if is_model:
        params, need = [x[0] for x in f.fields], 0
    own, next_ = [unset] * len(params), 0
    for word, v in zip(names, args):
        at = next_
        if word is None:
            if at >= len(own):
                fail(f"Too many arguments for {'model' if is_model else 'function'} '{name}'")
            next_ += 1
        elif word in params:
            at = params.index(word)
        else:
            fail(f"Model '{name}' has no field '{word}'" if is_model else f"Function '{name}' has no parameter '{word}'")
        if own[at] is not unset:
            fail(f"Duplicate argument '{params[at]}' for {'model ' if is_model else ''}'{name}'")
        own[at] = v
    if is_model:
        return _make(f, own)
    for i in range(need):
        if own[i] is unset:
            fail(f"Missing required argument '{params[i]}' for '{name}'")
    return f(*own)


def lacks(name, of):
    fail(f"Missing required argument '{name}' for '{of}'")


def _copy(v, depth=0):
    if depth > 64:
        fail("Default value nesting exceeds limit (64)")
    if type(v) is list:
        return [_copy(x, depth + 1) for x in v]
    if type(v) is dict:
        return {k: _copy(x, depth + 1) for k, x in v.items()}
    return v


# `fields` has [name] or [name, default].
def model(name, fields, methods={}):
    for k, f in methods.items():
        f.kravo_name = f"{name}.{k}"
    return Model(name, fields, methods)


def _make(m, args):
    if len(args) > len(m.fields):
        fail(f"Too many arguments for model '{m.name}'")
    out = {}
    for i, f in enumerate(m.fields):
        v = args[i] if i < len(args) else unset
        if v is unset:
            if len(f) == 1:
                fail(f"Missing required field '{f[0]}' for model '{m.name}'")
            v = _copy(f[1])
        out[f[0]] = v
    return Instance(m, out)


def send(x, name, *args):
    t = type(x)
    if t is Instance:
        f = x.model.methods.get(name)
        if f is not None:
            return call(f, x, *args)
        if name not in ("has", "keys"):
            fail(f"Model '{x.model.name}' has no method '{name}'")
        x, own = x.fields, MAP
    elif t is list:
        own = LIST
    elif t is str:
        own = TEXT
    elif t is dict or t is Names:
        own = MAP
        if name not in MAP and name in x and (type_of(x[name]) in ("function", "model")):
            return call(x[name], *args)
    elif t is Module:
        f = x.members.get(name)
        if not callable(f):
            fail(f"{x.name} has no function '{name}'")
        want = x.counts.get(name)
        if want is not None and len(args) != want:
            fail(f"'{name if x.name == 'bit' else x.name + '.' + name}' expected {want} argument(s), got {len(args)}")
        return f(*args)
    else:
        own = {}
    if name not in own:
        fail(f"{type_of(x)} has no method '{name}'")
    least, most, f = own[name]
    if not least <= len(args) <= most:
        fail(f"'{name}' expected {least if least == most else f'{least} or {most}'} argument(s), got {len(args)}")
    return f(x, *args)


# --- always there ---

def length(x):
    if isinstance(x, (str, list, dict)):
        return len(x)
    fail("len() unsupported for " + type_of(x))


def range_(*args):
    if not 1 <= len(args) <= 2:
        fail(f"range() expected 1 or 2 arguments, got {len(args)}")
    r = numbers(*args)
    if len(r) > 1000000:
        fail("range() size limit (1,000,000) exceeded")
    return list(r)


def _out(t):
    _sys.stdout.write(t)


def print_(v):
    _out(str_(v) + "\n")


def show(v):
    at, f = [], _sys._getframe(1)
    while f is not None:
        p = _place(f.f_lineno) if f.f_code.co_filename == __file__ else None
        if p:
            at.append(p)
        f = f.f_back
    _out(f"[{(_time.monotonic() - _started) * 1000:.3f}ms] [line:{at[0][1]}] [depth:{len(at) - 1}] [{type_of(v)}] {debug(v)}\n")


def input_(*prompt):
    if len(prompt) > 1:
        fail(f"input() expected 0 or 1 argument(s), got {len(prompt)}")
    if prompt:
        _out(str_(prompt[0]))
    _sys.stdout.flush()
    row = _sys.stdin.buffer.readline()
    if row == b"":
        return None
    if row.endswith(b"\n"):
        row = row[:-1]
    if row.endswith(b"\r"):
        row = row[:-1]
    try:
        return row.decode("utf-8")
    except UnicodeDecodeError:
        fail("Failed to read stdin: stream did not contain valid UTF-8")


def _one(name, f):
    def g(*args):
        if len(args) != 1:
            fail(f"'{name}' expected 1 argument(s), got {len(args)}")
        return f(args[0])
    return Builtin(name, g)


len_ = _one("len", length)
type_ = _one("type_of", type_of)
text_ = _one("text", str_)
num_ = _one("num", num)
all_range = Builtin("range", range_)
all_input = Builtin("input", input_)


# --- modules ---

def _number(name, v):
    if type(v) not in NUMBERS:
        _wrong(name, "number", v)
    return float(v)


def _rounded(name, f):
    def g(x):
        if type(x) is int:
            return x
        x = _number("math." + name, x)
        if not LOW - 1 < x < 2.0 ** 63:
            fail(f"math.{name} result is out of int range")
        return f(x)
    return g


def _abs(x):
    _number("math.abs", x)
    return (neg(x) if x < 0 else x) if type(x) is int else abs(x)


def _least(x, y):
    a, b = _number("math.min", x), _number("math.min", y)
    if type(x) is int and type(y) is int:
        return min(x, y)
    return x if a < b or b != b else y


def _most(x, y):
    a, b = _number("math.max", x), _number("math.max", y)
    if type(x) is int and type(y) is int:
        return max(x, y)
    return x if a > b or b != b else y


def _clamp(x, low, high):
    for a in (x, low, high):
        _number("math.clamp", a)
    if gt(low, high):
        fail("math.clamp requires min <= max")
    return _least(_most(x, low), high)


def _half(x):
    n = _math.floor(abs(x))
    n += abs(x) - n >= 0.5
    return -n if x < 0 else n


def _fl(name, f, outside=_math.nan):
    def g(x):
        x = _number("math." + name, x)
        try:
            return f(x)
        except ValueError:
            return -_math.inf if name == "log" and x == 0 else _math.nan
        except OverflowError:
            return _math.inf
    return g


math = Module("math", dict(abs=1, sqrt=1, sin=1, cos=1, tan=1, log=1, exp=1, clamp=3, floor=1, ceil=1, round=1, min=2, max=2, pow=2),
              PI=_math.pi, E=_math.e, abs=_abs, min=_least, max=_most, clamp=_clamp, floor=_rounded("floor", _math.floor),
              ceil=_rounded("ceil", _math.ceil), round=_rounded("round", _half), sqrt=_fl("sqrt", _math.sqrt), sin=_fl("sin", _math.sin),
              cos=_fl("cos", _math.cos), tan=_fl("tan", _math.tan), log=_fl("log", _math.log), exp=_fl("exp", _math.exp),
              pow=lambda x, y: _float_pow(_number("math.pow", x), _number("math.pow", y)))


def _signed(v):
    v &= 2 ** 64 - 1
    return v - 2 ** 64 if v > HIGH else v


def _shift(name, n):
    _int(name, n)
    if not 0 <= n <= 63:
        fail("Shift amount must be 0 to 63")
    return n


def _chr(n):
    _int("chr", n)
    if not 0 <= n <= 0x10ffff or 0xd800 <= n <= 0xdfff:
        fail(f"chr(): {n} is not a character")
    return chr(n)


bit = Module("bit", dict(band=2, bor=2, bxor=2, shl=2, shr=2, bnot=1, chr=1, float_bits=1, float_from_bits=1),
             band=lambda a, b: _int("band", a) & _int("band", b), bor=lambda a, b: _int("bor", a) | _int("bor", b),
             bxor=lambda a, b: _int("bxor", a) ^ _int("bxor", b), bnot=lambda a: ~_int("bnot", a), chr=_chr,
             shl=lambda a, n: _signed(_int("shl", a) << _shift("shl", n)),
             shr=lambda a, n: _signed((_int("shr", a) & (2 ** 64 - 1)) >> _shift("shr", n)),
             float_bits=lambda x: _struct.unpack(">q", _struct.pack(">d", _number("float_bits", x)))[0],
             float_from_bits=lambda n: _struct.unpack(">d", _struct.pack(">q", _int("float_from_bits", n)))[0])


# JSON, with Kravo's own errors.
def _parse(t):
    _text("json.parse", t)
    if len(t) > LIMIT:
        fail("JSON input exceeds 16 MiB size limit")
    p, end = 0, len(t)
    blank = _re.compile(r"[ \t\n\r]*")
    number = _re.compile(r"-?(0|[1-9][0-9]*)")
    piece = _re.compile(r'[^"\\\x00-\x1f]*')

    def read_text():
        nonlocal p
        out = []
        p += 1
        while True:
            m = piece.match(t, p)
            out.append(m[0])
            p = m.end()
            if p >= end:
                fail("Unterminated JSON string")
            c = t[p]
            p += 1
            if c == '"':
                return "".join(out)
            if c != "\\":
                fail("Unescaped control character in JSON string")
            if p >= end:
                fail("Unterminated escape in JSON string")
            c = t[p]
            p += 1
            at = '"\\/bfnrt'.find(c)
            if at >= 0:
                out.append('"\\/\b\f\n\r\t'[at])
            elif c == "u":
                a = unit()
                if 0xdc00 <= a < 0xe000:
                    fail("Invalid lone low surrogate in JSON")
                if 0xd800 <= a < 0xdc00:
                    if t[p:p + 2] != "\\u":
                        fail("Invalid Unicode surrogate in JSON")
                    p += 2
                    b = unit()
                    if not 0xdc00 <= b < 0xe000:
                        fail("Invalid Unicode surrogate pair in JSON")
                    a = 0x10000 + ((a - 0xd800) << 10) + b - 0xdc00
                out.append(chr(a))
            else:
                fail(f"Invalid JSON escape '\\{c}'")

    def unit():
        nonlocal p
        h = t[p:p + 4]
        if not _re.fullmatch("[0-9a-fA-F]*", h):
            fail("Invalid hex digit in JSON \\u escape")
        if len(h) < 4:
            fail("Incomplete \\u escape in JSON string")
        p += 4
        return int(h, 16)

    def read_number():
        nonlocal p
        start = p
        m = number.match(t, p)
        if not m:
            fail("Invalid JSON number")
        p = m.end()
        whole = True
        if t[p:p + 1] == ".":
            whole = False
            m = _re.compile("[0-9]+").match(t, p + 1)
            if not m:
                fail("Invalid fraction in JSON number")
            p = m.end()
        if t[p:p + 1] in ("e", "E"):
            whole = False
            m = _re.compile("[+-]?[0-9]+").match(t, p + 1)
            if not m:
                fail("Invalid exponent in JSON number")
            p = m.end()
        if whole and LOW <= int(t[start:p]) <= HIGH:
            return int(t[start:p])
        v = float(t[start:p])
        if _math.isinf(v):
            fail("JSON number out of range")
        return v

    def value(depth):
        nonlocal p
        p = blank.match(t, p).end()
        if p >= end:
            fail("Unexpected end of JSON input")
        for word, v in (("null", None), ("true", True), ("false", False)):
            if t[p] == word[0]:
                if not t.startswith(word, p):
                    fail(f"Invalid JSON token (expected '{word}')")
                p += len(word)
                return v
        c = t[p]
        if c == '"':
            return read_text()
        if c in "-0123456789":
            return read_number()
        if c not in "[{":
            fail(f"Unexpected JSON character '{c}'")
        if depth >= 64:
            fail("JSON nesting exceeds limit (64)")
        p = blank.match(t, p + 1).end()
        out, close = ([], "]") if c == "[" else ({}, "}")
        if t[p:p + 1] == close:
            p += 1
            return out
        while True:
            if c == "{":
                p = blank.match(t, p).end()
                if t[p:p + 1] != '"':
                    fail("Expected string key in JSON object")
                k = read_text()
                p = blank.match(t, p).end()
                if t[p:p + 1] != ":":
                    fail("Expected ':' in JSON object")
                p += 1
                out[k] = value(depth + 1)
            else:
                out.append(value(depth + 1))
            p = blank.match(t, p).end()
            p += 1
            if t[p - 1:p] == close:
                return out
            if t[p - 1:p] != ",":
                fail(f"Expected ',' or '{close}' in JSON {'array' if c == '[' else 'object'}")

    v = value(0)
    p = blank.match(t, p).end()
    if p < end:
        fail("Unexpected trailing data in JSON")
    return v


def _stringify(v):
    open = []

    def quoted(t):
        return _json.dumps(t, ensure_ascii=False)

    def write(v, depth):
        if depth > 64:
            fail("JSON nesting exceeds limit (64)")
        t = type(v)
        if v is None:
            return "null"
        if t is str:
            return quoted(v)
        if t is bool:
            return "true" if v else "false"
        if t is int:
            return str(v)
        if t is float:
            if v != v or _math.isinf(v):
                fail("Cannot serialize NaN or Infinity to JSON")
            r = _shortest(v)
            return r[:-2] if r.endswith(".0") else r
        kind = type_of(v)
        if kind not in ("list", "map", "instance"):
            fail(f"Cannot serialize {kind} to JSON")
        if any(x is v for x in open):
            fail(f"Cannot serialize circular {kind} to JSON")
        open.append(v)
        if kind == "list":
            out = "[" + ",".join([write(x, depth + 1) for x in v]) + "]"
        else:
            out = "{" + ",".join([quoted(k) + ":" + write(x, depth + 1) for k, x in (v if kind == "map" else v.fields).items()]) + "}"
        open.pop()
        return out

    t = write(v, 0)
    if len(t) > LIMIT:
        fail("JSON output exceeds 16 MiB size limit")
    return t


json = Module("json", dict(parse=1, stringify=1), parse=_parse, stringify=_stringify)

_START = 2 ** 64 - 7046029254386353131
_state = _START


def _next():
    global _state
    x = _state
    x ^= x >> 12
    x ^= x << 25 & 2 ** 64 - 1
    x ^= x >> 27
    _state = x
    return x * 2685821657736338717 & 2 ** 64 - 1


def _seed(n):
    global _state
    _state = _int("random.seed", n) & 2 ** 64 - 1 or _START


def _random_int(low, high):
    _int("random.int", low), _int("random.int", high)
    if low > high:
        fail("random.int requires min <= max")
    return low + _next() % (high - low + 1)


random = Module("random", dict(seed=1, float=0, int=2), seed=_seed, float=lambda: (_next() >> 11) * 0.00000000000000011102230246251565, int=_random_int)


def _normalize(t):
    t = _text("path.normalize", t).replace("\\", "/")
    out, all = [], t.startswith("/")
    for s in t.split("/"):
        if s == "..":
            if out and out[-1] != "..":
                out.pop()
            elif not all:
                out.append(s)
        elif s not in ("", "."):
            out.append(s)
    return ("/" if all else "") + "/".join(out) or "."


def _join(a, b):
    _text("path.join", a), _text("path.join", b)
    return _normalize(b if a == "" or b[:1] in ("/", "\\") and b else a + "/" + b)


def _dirname(t):
    t = _text("path.dirname", t).replace("\\", "/")
    if t == "/":
        return t
    at = t.rstrip("/").rfind("/")
    return "/" if at == 0 else t[:max(0, at)]


def _basename(t):
    return _text("path.basename", t).replace("\\", "/").rstrip("/").split("/")[-1]


def _ext(t):
    t = _basename(_text("path.ext", t))
    at = t.rfind(".")
    return t[at + 1:] if at > 0 else ""


path = Module("path", dict(normalize=1, join=2, dirname=1, basename=1, ext=1), normalize=_normalize, join=_join, dirname=_dirname, basename=_basename, ext=_ext)


kit = Module("kit", {})         # what only Kravo's own files use; nothing of it is here


def _env(name):
    if _text("sys.env", name) == "":
        fail("sys.env key cannot be empty")
    if "env" not in _allowed:
        fail("Environment access disabled — pass --allow-env to enable sys.env")
    return _os.environ.get(name)


def _quit(code):
    _sys.stdout.flush()
    _sys.stderr.flush()
    _os._exit(code)


def _exit(*args):
    if len(args) > 1:
        fail(f"sys.exit expected 0 or 1 argument(s), got {len(args)}")
    code = _int("sys.exit", args[0]) if args else 0
    if not 0 <= code <= 255:
        fail("sys.exit code must be between 0 and 255")
    _quit(code)


def _eprint(v):
    _sys.stdout.flush()
    _sys.stderr.write(str_(v) + "\n")
    _sys.stderr.flush()


def _told(e):
    return f"{e.strerror} (os error {e.errno})"


def _program(name, program, args):
    _text(name, program)
    if type(args) is not list:
        _wrong(name, "list", args)
    for a in args:
        _text(name, a)
    if "run" not in _allowed:
        fail(f"Running programs disabled — pass --allow-run to enable {name}")
    _sys.stdout.flush()
    return [program] + args


def _ended(code):
    return 128 - code if code < 0 else code


def _run(program, args):
    words = _program("sys.run", program, args)
    try:
        r = _subprocess.run(words, stdin=_subprocess.DEVNULL, stdout=_subprocess.PIPE, stderr=_subprocess.PIPE)
    except OSError as e:
        fail(f"Cannot run '{program}': {_told(e)}")
    try:
        return {"code": _ended(r.returncode), "output": r.stdout.decode("utf-8"), "error": r.stderr.decode("utf-8")}
    except UnicodeDecodeError:
        fail(f"Output of '{program}' is not UTF-8")


_running = {}


def _start(program, args):
    words = _program("sys.start", program, args)
    try:
        p = _subprocess.Popen(words, stdin=_subprocess.PIPE, stdout=_subprocess.PIPE)
    except OSError as e:
        fail(f"Cannot run '{program}': {_told(e)}")
    _running[p.pid] = p
    return p.pid


def _which(name, n):
    _int(name, n)
    if n not in _running:
        fail(f"{name}: no program has this number, or it was finished")
    return _running[n]


def _send(n, t):
    p = _which("sys.send", n)
    try:
        p.stdin.write(_text("sys.send", t).encode("utf-8"))
        p.stdin.flush()
    except OSError as e:
        fail(f"Cannot send to the program: {_told(e)}")


def _receive(n):
    row = _which("sys.receive", n).stdout.readline()
    if row == b"":
        return None
    return _re.sub(r"\r?\n$", "", row.decode("utf-8"))


def _finish(n):
    p = _which("sys.finish", n)
    del _running[n]
    p.communicate()
    return _ended(p.returncode)


def _stop(n):
    p = _which("sys.stop", n)
    del _running[n]
    p.kill()
    p.communicate()


sys = Module("sys", dict(args=0, env=1, time_ms=0, monotonic_ms=0, eprint=1, write=1, read_line=0, run=2, start=2, send=2, receive=1, finish=1, stop=1),
             args=lambda: _sys.argv[1:], env=_env, time_ms=lambda: _time.time() * 1000, monotonic_ms=lambda: (_time.monotonic() - _started) * 1000,
             write=lambda v: _out(str_(v)), eprint=_eprint, read_line=input_, exit=_exit, run=_run, start=_start, send=_send, receive=_receive,
             finish=_finish, stop=_stop)


def _disk(name, what, f):
    def g(p, *rest):
        _text("fs." + name, p)
        if p == "":
            fail(f"'fs.{name}' path cannot be empty")
        if name != "write_bytes":
            for r in rest:
                _text("fs." + name, r)
        elif type(rest[0]) is not list or not all(type(x) is int and 0 <= x <= 255 for x in rest[0]):
            fail("fs.write_bytes needs a list of ints from 0 to 255")
        if "fs" not in _allowed:
            fail("File access disabled — pass --allow-fs to enable sys.fs")
        try:
            return f(p, *rest)
        except (OSError, ValueError) as e:
            if what is None:
                return False
            say = what.replace("Cannot open", "Cannot read") if isinstance(e, IsADirectoryError) else "Cannot remove directory" if name == "remove" and isinstance(e, OSError) and e.errno == 39 else what
            fail((f"Cannot open '{p}' for append: " if name == "append" else f"{say} '{p}': ") + f"{_told(e) if isinstance(e, OSError) else 'file name contained an unexpected NUL byte'}")
    return g


def _read_bytes(p):
    with open(p, "rb") as f:
        t = f.read(LIMIT + 1)
    if len(t) > LIMIT:
        fail(f"File '{p}' exceeds 16 MiB read limit")
    return t


def _read(p):
    try:
        return _read_bytes(p).decode("utf-8")
    except UnicodeDecodeError:
        fail(f"File '{p}' is not valid UTF-8 text")


def _read_lines(p):
    rows = _read(p).replace("\r\n", "\n").split("\n")
    if rows[-1] == "":
        rows.pop()
    return rows


def _write(p, t, how="wb"):
    with open(p, how) as f:
        f.write(t.encode("utf-8") if type(t) is str else t)


# Never half written: beside the file first, and in its place when the disk has all of it.
def _replace(p, t):
    was, part = _os.path.exists(p), p + ".new"
    if _os.path.isdir(p):
        raise IsADirectoryError(21, "Is a directory")
    if was and not _os.path.isfile(p):
        raise OSError(22, "Invalid argument")
    if _os.path.lexists(part):
        _os.unlink(part)
    try:
        with open(part, "xb") as f:
            if was:
                _os.chmod(part, _os.stat(p).st_mode & 511)
            f.write(t.encode("utf-8"))
            f.flush()
            _os.fsync(f.fileno())
        _os.replace(part, p)
    except OSError:
        if _os.path.lexists(part):
            _os.unlink(part)
        raise


def _write_bytes(p, xs):
    _write(p, bytes(xs))


def _remove_file(p):
    _os.rmdir(p) if _os.path.isdir(p) and not _os.path.islink(p) else _os.unlink(p)


def _make_runnable(p):
    mode = _os.stat(p).st_mode & 4095
    _os.chmod(p, mode | (mode & 292) >> 2)


fs = Module("fs", dict(read=1, read_bytes=1, write_bytes=2, write=2, replace=2, append=2, exists=1, list_dir=1, read_lines=1, is_dir=1, size=1, make_runnable=1, mkdir=1, remove=1, full_path=1),
            read=_disk("read", "Cannot open", _read), read_bytes=_disk("read_bytes", "Cannot open", lambda p: list(_read_bytes(p))),
            read_lines=_disk("read_lines", "Cannot open", _read_lines), write=_disk("write", "Cannot write", _write),
            replace=_disk("replace", "Cannot write", _replace),
            write_bytes=_disk("write_bytes", "Cannot write", _write_bytes), append=_disk("append", "Cannot append to", lambda p, t: _write(p, t, "ab")),
            exists=_disk("exists", None, _os.path.exists), is_dir=_disk("is_dir", None, _os.path.isdir),
            size=_disk("size", "Cannot stat", lambda p: _os.stat(p).st_size), list_dir=_disk("list_dir", "Cannot list directory", lambda p: sorted(_os.listdir(p))),
            mkdir=_disk("mkdir", "Cannot create directory", lambda p: _os.makedirs(p, exist_ok=True)), remove=_disk("remove", "Cannot remove", _remove_file),
            make_runnable=_disk("make_runnable", "Cannot make runnable", _make_runnable),
            full_path=_disk("full_path", "Cannot find", lambda p: _os.path.realpath(p, strict=True)))


# --- files and the start ---

def file(body):
    found, open = None, False

    def use():
        nonlocal found, open
        if found is None:
            if open:
                fail("Circular import detected")
            open = True
            found = Names(body())
            open = False
        return found
    return use


# The names of a file that have a value now; `pairs` has a function for each.
def names(**pairs):
    out = {}
    for k, f in pairs.items():
        try:
            out[k[3:]] = f()
        except NameError:
            pass
    return out


def missing(name):
    fail(f"Undefined variable '{name}'")


def fixed(v, name):
    fail(f"Cannot reassign constant '{name}'")


def once(old, v, name):
    try:
        old()
    except NameError:
        return v
    fail(f"Constant '{name}' is already defined")


def _tell(e):
    why, all = _why(e), _calls(e)
    if why is None:
        raise e

    def where(p):
        return _sources[p[0]] + ": " if p[0] > 0 else ""
    t = f"RuntimeError at line {getattr(e, 'line', None) or all[0][1]}:1 — {where(all[0])}{why}\n" if all else f"RuntimeError — {why}\n"
    for i, p in enumerate(all):
        if len(all) > 20 and i == 10:
            t += f"  ... {len(all) - 20} more calls ...\n"
        if len(all) <= 20 or i < 10 or i >= len(all) - 10:
            t += f"  in {p[2]} (line {p[1]}{' of ' + _sources[p[0]] if p[0] > 0 else ''})\n"
    _sys.stdout.flush()
    _sys.stderr.write(t)


def start(body, table, allowed):
    global _allowed, _places, _names, _sources
    _allowed = allowed.split(" ")
    places, words = table.split("|")
    _places = [tuple(int(x) for x in p.split(":")) for p in places.split(" ") if p]
    rows = [w.split(":") for w in words.split(" ")]
    _sources = [x.replace("%3", "|").replace("%2", " ").replace("%1", ":").replace("%0", "%") for x in rows[0]]
    _names = [(int(a), int(b), c) for a, b, c in rows[1:]]
    for f in (_sys.stdout, _sys.stderr):
        f.reconfigure(encoding="utf-8", newline="\n")
    code = 0

    def main():
        nonlocal code
        try:
            body()
        except Exception as e:
            code = 1
            _tell(e)
    _sys.setrecursionlimit(30000)
    _threading.stack_size((255 if _os.name == "nt" else 512) * 1024 * 1024)
    t = _threading.Thread(target=main)
    t.start()
    t.join()
    _quit(code)

# Answers what a Kravo program asks of a Python file (see bridge/bridge.kv).
import json, os, re, sys

asked = os.fdopen(3, encoding="utf-8", newline="\n")
told = os.fdopen(4, "w", encoding="utf-8", newline="\n")
os.set_inheritable(3, False)
os.set_inheritable(4, False)

held = {}  # objects that stay here, by number
MANY_DIGITS = re.compile(r"\d{19}")


def plain(v):
    """What JSON does not know, as something it does."""
    if hasattr(v, "tolist"):  # numpy
        return v.tolist()
    if isinstance(v, (set, frozenset, map, filter, range, zip, type({}.keys()), type({}.values()), type({}.items()))):
        return list(v)
    kind = type(v)
    if kind.__name__ == "generator":
        return list(v)
    if isinstance(v, (bytes, bytearray)):
        return list(v)
    if hasattr(kind, "__dataclass_fields__"):
        return {name: getattr(v, name) for name in kind.__dataclass_fields__}
    if hasattr(v, "isoformat"):
        return v.isoformat()
    if kind.__module__ == "decimal" or hasattr(v, "__fspath__"):
        return str(v)
    if hasattr(v, "to_dict") and hasattr(v, "columns"):  # a table of pandas
        return v.to_dict("records")
    number = len(held) + 1
    held[number] = v
    return {"__held__": number, "type": kind.__name__}


def check(v):
    if isinstance(v, int) and not -(2**63) <= v < 2**63:
        raise OverflowError(f"{v} is too large for Kravo")
    if isinstance(v, dict):
        v = v.values()
    if isinstance(v, (list, type({}.values()))):
        for x in v:
            check(x)


def back(d):
    if "__held__" in d:
        return held[d["__held__"]]
    return d


def load():
    """The file as a module, under its own name and path."""
    path = start["path"]
    name = os.path.splitext(os.path.basename(path))[0]
    module = type(sys)(name)
    module.__file__ = path
    sys.modules[name] = module
    sys.path[0:1] = [os.path.dirname(path)]
    sys.argv = [path]
    exec(compile(start["text"], path, "exec"), module.__dict__)
    return module


def where(e):
    """The last place in the file that the error passed."""
    path, line = start["path"], 0
    if isinstance(e, SyntaxError) and e.filename == path:
        line = e.lineno or 0
    t = e.__traceback__
    while t:
        if t.tb_frame.f_code.co_filename == path:
            line = t.tb_lineno
        t = t.tb_next
    return f"{start['file']}:{line}" if line else start["file"]


def message(e):
    text = e.msg if isinstance(e, SyntaxError) else str(e)
    return f"{type(e).__name__}: {text}" if text else type(e).__name__


start = json.loads(asked.readline() or "null")
module = None
broken = None
for line in asked:
    try:
        if broken:
            raise broken
        if module is None:
            try:
                module = load()
            except BaseException as e:
                broken = e
                raise
        name, *args = json.loads(line, object_hook=back) if '"__held__"' in line else json.loads(line)
        keys = args.pop()["__keys__"] if args and isinstance(args[-1], dict) and "__keys__" in args[-1] else {}
        f = module
        for part in name.split("."):
            if not hasattr(f, part):
                raise LookupError(f"there is no function '{name}'")
            f = getattr(f, part)
        value = f(*args, **keys)
        if hasattr(value, "__await__"):
            import asyncio

            async def wait(v):
                return await v

            value = asyncio.run(wait(value))
        answer = json.dumps([value], default=plain, allow_nan=False, ensure_ascii=False, separators=(",", ":"))
        if MANY_DIGITS.search(answer):
            check(json.loads(answer))
    except BaseException as e:
        answer = json.dumps({"err": message(e), "at": where(e)})
    sys.stdout.flush()
    told.write(answer + "\n")
    told.flush()

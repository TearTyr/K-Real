# The Python side of `use py`. Reads [name, args, kwargs] lines, writes {"ok"} or {"err"}.
import sys, json, importlib

out = sys.stdout
sys.stdout = sys.stderr


def resolve(name):
    parts = name.split(".")
    for i in range(len(parts), 0, -1):
        mod = ".".join(parts[:i])
        try:
            obj = importlib.import_module(mod)
        except ModuleNotFoundError as e:
            if e.name is None or not (mod == e.name or mod.startswith(e.name + ".")):
                raise
            continue
        for p in parts[i:]:
            obj = getattr(obj, p)
        return obj
    return getattr(importlib.import_module("builtins"), name)


for line in sys.stdin:
    try:
        name, args, kwargs = json.loads(line)
        value = resolve(name)
        if callable(value):
            value = value(*args, **kwargs)
        reply = json.dumps({"ok": value}, allow_nan=False)
    except BaseException as e:
        reply = json.dumps({"err": type(e).__name__ + ": " + str(e)})
    out.write(reply + "\n")
    out.flush()

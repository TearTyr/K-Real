# The Python side of `use py`. Each request line is ["op", ...args]; each reply
# line is {"ok": value} or {"err": message}. bridge/py.kv starts it.
import faulthandler, importlib, json, math, os, sys, traceback

# Questions come as file 3 and answers go out as file 4, so Python code that prints or
# reads cannot disturb them. What it prints goes to the error output.
requests = os.fdopen(3, encoding="utf-8", newline="\n")
replies = os.fdopen(4, "w", encoding="utf-8", newline="\n")
os.set_inheritable(3, False)
os.set_inheritable(4, False)
null = os.open(os.devnull, os.O_RDONLY)
os.dup2(null, 0)
os.dup2(2, 1)

held = {}
serial = 0
limit = None


def encode(v):
    global serial
    if v is None or isinstance(v, (bool, str)):
        return v
    if isinstance(v, int) and -(2**63) <= v < 2**63:
        return int(v)
    if isinstance(v, float):
        if not math.isfinite(v):
            raise ValueError(f"{v} cannot cross to Kravo")
        return float(v)
    if isinstance(v, (list, tuple)):
        return [encode(x) for x in v]
    if isinstance(v, dict) and all(isinstance(k, str) for k in v):
        return {k: encode(x) for k, x in v.items()}
    serial += 1
    held[serial] = v
    return {"__py__": serial, "type": type(v).__name__}


def decode(v):
    if isinstance(v, list):
        return [decode(x) for x in v]
    if isinstance(v, dict):
        if "__py__" in v:
            if v["__py__"] not in held:
                raise LookupError("this Python object was released")
            return held[v["__py__"]]
        return {k: decode(x) for k, x in v.items()}
    return v


def walk(obj, names):
    for n in names:
        obj = getattr(obj, n)
    return obj


def resolve(name):
    parts = name.split(".")
    for i in range(len(parts), 0, -1):
        mod = ".".join(parts[:i])
        try:
            found = importlib.import_module(mod)
        except ModuleNotFoundError as e:
            if e.name is None or not (mod == e.name or mod.startswith(e.name + ".")):
                raise
            continue
        return walk(found, parts[i:])
    if len(parts) > 1:
        raise ModuleNotFoundError(f"No module named '{parts[0]}'")
    return getattr(importlib.import_module("builtins"), name)


def call(target, args=(), kwargs={}):
    value = resolve(target) if isinstance(target, str) else target
    return value(*args, **kwargs) if callable(value) else value


def method(obj, name, args=(), kwargs={}):
    return walk(obj, name.split("."))(*args, **kwargs)


def get(obj, name):
    return walk(obj, name.split("."))


def release(obj):
    for k in [k for k, v in held.items() if v is obj]:
        del held[k]


def timeout(seconds):
    global limit
    if seconds is not None and seconds <= 0:
        raise ValueError("timeout must be positive, or none for no limit")
    limit = seconds


ops = {"call": call, "method": method, "get": get, "release": release, "timeout": timeout}
for line in requests:
    try:
        op, *args = json.loads(line)
        if limit:
            # Runs outside the interpreter lock, so it also stops stuck C code.
            faulthandler.dump_traceback_later(limit, exit=True)
        reply = {"ok": encode(ops[op](*map(decode, args)))}
    except BaseException as e:
        where = traceback.extract_tb(e.__traceback__)[-1]
        at = "" if where.filename == "<string>" else f" ({os.path.basename(where.filename)}:{where.lineno})"
        reply = {"err": f"{type(e).__name__}: {e}{at}"}
    faulthandler.cancel_dump_traceback_later()
    replies.write(json.dumps(reply) + "\n")
    replies.flush()

"""Random IR programs for native/tests/check.py. gen(seed) returns the text."""
import random
import re
import struct

INT2 = ["add", "sub", "mul", "mulhu", "band", "bor", "bxor"]
CMP = ["eq", "ne", "lt", "le", "gt", "ge", "ult", "ule"]
FCMP = ["feq", "fne", "flt", "fle", "fgt", "fge"]
FLT2 = ["fadd", "fsub", "fmul", "fdiv"]
FLT1 = ["fneg", "fabs", "fsqrt", "ffloor", "fceil", "ftrunc"]
INTS = [0, 1, 2, 3, 5, 7, 8, 9, 10, 12, 16, 63, 64, 100, 127, 128, 255, 256, 1000, 4096, 65535,
        2**31 - 1, 2**31, 2**32 - 1, 2**32, 2**53, 2**63 - 1, -2**63, -1, -2, -3, -7, -8, -128, -129,
        -1000, -2**31, -2**31 - 1, 0x5555555555555555, 1234567890123456789]
FLOATS = [0.0, -0.0, 1.0, -1.0, 0.5, 2.5, -3.75, 1e10, 1e300, -1e300, 1e-300, float("inf"),
          float("-inf"), float("nan"), 3.141592653589793, 1e16, 4503599627370497.0]
BYTES = 512     # scratch memory in the state area, from offset 64
HELPERS = """func hex(i) - slots 0
b0(v0:i)
  v1:i = saddr #8
  v2:i = iconst #16
  v3:i = iconst #0
  v20:i = iconst #1
  v21:i = iconst #4
  jmp b1(v0 v2)
b1(v4:i v5:i)
  v6:i = sub v5 v20
  v7:i = iconst #15
  v8:i = band v4 v7
  v9:i = iconst #10
  v10:i = lt v8 v9
  v11:i = iconst #48
  v12:i = iconst #87
  v13:i = select v10 v11 v12
  v14:i = add v8 v13
  storex8 v1 v6 v14 #0
  v15:i = shr v4 v21
  v16:i = ne v6 v3
  br v16 b1(v15 v6) b2()
b2()
  v17:i = iconst #10
  store8 v1 v17 #16
  v18:i = iconst #17
  v19:i = iconst #1
  v23:i = iconst #@WRITE
  v22:i = syscall v23 v19 v1 v18
  ret
end
func hexf(f) - slots 0
b0(v0:f)
  v1:i = feq v0 v0
  v2:i = fbits v0
  v3:i = iconst #2989
  v4:i = select v1 v2 v3
  call v4 @hex
  ret
end
func throw(i) - slots 0
b0(v0:i)
  v1:i = saddr #0
  v2:i = load v1 #0
  br v2 b1() b2()
b1()
  v3:i = load v2 #0
  store v1 v3 #0
  store v1 v0 #32
  unwind v2
b2()
  v4:i = iconst #@EXIT
  v5:i = iconst #77
  v6:i = syscall v4 v5
  dead
end
func deep(i i) i slots 0 counted
b0(v0:i v1:i)
  v2:i = iconst #0
  v3:i = eq v0 v2
  br v3 b1() b2()
b1()
  ret v1
b2()
  v4:i = iconst #1
  v5:i = sub v0 v4
  v6:i = add v1 v0
  v7:i = call v5 v6 @deep
  v8:i = add v7 v4
  ret v8
end
"""


class Func:
    def __init__(self, g, name, sig, ret, callees):
        self.g, self.name, self.sig, self.ret, self.callees = g, name, sig, ret, callees
        self.r = g.r
        self.n = 0
        self.blocks = []
        self.slots = self.r.choice([0, 0, 1, 3, 9])
        self.budget = self.r.choice([8, 20, 40, 90])
        self.handler_slots = 0
        self.loops = 0
        self.entered = 0

    def val(self):
        self.n += 1
        return "v%d" % (self.n - 1)

    def block(self, params=(), handler=False):
        b = {"id": len(self.blocks), "params": list(params), "lines": [], "handler": handler}
        self.blocks.append(b)
        return b

    def op(self, ty, text):
        v = self.addr(text, ty)
        self.env[ty].append(v)
        return v

    def addr(self, text, ty="i"):
        """An instruction whose result is not used by chance: addresses differ between runs."""
        v = self.val()
        self.cur["lines"].append("  %s:%s = %s" % (v, ty, text))
        return v

    def do(self, text):
        self.cur["lines"].append("  " + text)

    def iconst(self, x):
        return self.op("i", "iconst #%d" % x)

    def pick(self, ty):
        r = self.r
        if not self.env[ty] or r.random() < 0.12:
            if ty == "i":
                return self.iconst(r.choice(INTS) if r.random() < 0.8 else r.randrange(-2**63, 2**63))
            x = r.choice(FLOATS)
            return self.op("f", "fconst #%d" % struct.unpack("<q", struct.pack("<d", x)))
        e = self.env[ty]
        return e[-1 - min(int(r.expovariate(0.25)), len(e) - 1)] if r.random() < 0.7 else r.choice(e)

    def small(self, limit):
        return self.op("i", "band %s %s" % (self.pick("i"), self.iconst(limit)))

    def place(self):
        """An address in scratch memory and an offset: p + off is inside, on a multiple of 8."""
        r = self.r
        kind = r.randrange(4)
        off = 8 * r.randrange(8)
        if kind == 0:
            return self.addr("saddr #%d" % (64 + 8 * r.randrange(32))), None, off
        base = self.addr("saddr #64") if r.random() < 0.7 else self.addr("daddr #0")
        i = self.small(15)
        if kind == 1:
            return base, i, off
        if kind == 2:
            j = self.op("i", "add %s %s" % (i, self.iconst(r.randrange(8))))
            return base, j, off
        s = self.op("i", "shl %s %s" % (i, self.iconst(3)))
        return self.addr("add %s %s" % ((base, s) if r.random() < 0.5 else (s, base))), None, off

    def step(self):
        r = self.r
        k = r.random()
        self.budget -= 1
        if k < 0.25:
            self.op("i", "%s %s %s" % (r.choice(INT2), self.pick("i"), self.pick("i")))
        elif k < 0.33:
            self.op("i", "%s %s %s" % (r.choice(CMP), self.pick("i"), self.pick("i")))
        elif k < 0.38:
            self.op("i", "%s %s %s" % (r.choice(FCMP), self.pick("f"), self.pick("f")))
        elif k < 0.43:
            c = self.iconst(r.randrange(64)) if r.random() < 0.6 else self.small(63)
            self.op("i", "%s %s %s" % (r.choice(["shl", "shr", "sar", "ror"]), self.pick("i"), c))
        elif k < 0.48:
            a = self.pick("i")
            if r.random() < 0.6:
                d = r.choice([1, 2, 3, 5, 7, 10, 12, 16, 100, 641, 1000, 4096, 2**31, 2**33, 10**12, 2**62,
                              2**63 - 1, -2, -3, -8, -10, -2**40, -2**63 + 1, -2**63])
                self.op("i", "%s %s %s" % (r.choice(["sdiv", "srem"]), a, self.iconst(d)))
            else:
                d = self.op("i", "add %s %s" % (self.small(r.choice([3, 1023, 2**40 - 1])), self.iconst(1)))
                self.op("i", "%s %s %s" % (r.choice(["sdiv", "srem"]), a, d))
        elif k < 0.60:
            self.op("f", "%s %s %s" % (r.choice(FLT2), self.pick("f"), self.pick("f")))
        elif k < 0.65:
            self.op("f", "%s %s" % (r.choice(FLT1), self.pick("f")))
        elif k < 0.68:
            self.op("f", "itof %s" % self.pick("i"))
        elif k < 0.70:
            x = self.pick("f")
            a = self.op("f", "fabs %s" % x)
            lim = self.op("f", "fconst #%d" % struct.unpack("<q", struct.pack("<d", 9e18)))
            c = self.op("i", "flt %s %s" % (a, lim))
            y = self.op("f", "select %s %s %s" % (c, x, lim))
            self.op("i", "ftoi %s" % y)
        elif k < 0.715:
            self.op("i", "%s %s" % (r.choice(["clz", "ctz"]), self.pick("i")))
        elif k < 0.77:
            ty = r.choice("iif")
            c = self.op("i", "%s %s %s" % (r.choice(CMP), self.pick("i"), self.pick("i"))) if r.random() < 0.6 \
                else self.op("i", "%s %s %s" % (r.choice(FCMP), self.pick("f"), self.pick("f"))) if r.random() < 0.6 \
                else self.pick("i")
            self.op(ty, "select %s %s %s" % (c, self.pick(ty), self.pick(ty)))
        elif k < 0.83:
            p, i, off = self.place()
            if i is None:
                o = r.choice(["load", "load8", "loadf", "load"])
                if o == "load8":
                    off += r.randrange(8)
                self.op("f" if o == "loadf" else "i", "%s %s #%d" % (o, p, off))
            else:
                o = r.choice(["loadx", "loadx8", "loadxf", "loadx"])
                self.op("f" if o == "loadxf" else "i", "%s %s %s #%d" % (o, p, i, off))
        elif k < 0.88:
            p, i, off = self.place()
            x = "" if i is None else "x"
            o = r.choice(["", "8", "f"])
            if p is None:
                return
            v = self.pick("f" if o == "f" else "i")
            if o == "f":
                # The bits of a NaN depend on the order of operands.
                c = self.op("i", "feq %s %s" % (v, v))
                v = self.op("f", "select %s %s %s" % (c, v, self.op("f", "itof %s" % c)))
            self.do("store%s%s %s %s%s #%d" % (x, o, p, "" if i is None else i + " ", v, off))
        elif k < 0.90:
            if r.random() < 0.5:
                a, b = self.small(2**31 - 1), self.small(2**31 - 1)
            else:
                a, b = self.pick("i"), self.pick("i")
                if r.random() < 0.8:
                    a = self.op("i", "sar %s %s" % (a, self.iconst(33)))
                    b = self.op("i", "sar %s %s" % (b, self.iconst(33)))
            self.op("i", "%s %s %s #%d" % (r.choice(["addc", "subc", "mulc"]), a, b, r.randrange(4)))
        elif k < 0.91:
            c = self.small(255)
            if r.random() < 0.9:
                c = self.op("i", "bor %s %s" % (c, self.iconst(4)))
            if r.random() < 0.5:
                c = self.op("i", "gt %s %s" % (c, self.iconst(0)))
            self.do("check %s #%d" % (c, r.randrange(4)))
        elif k < 0.94:
            if self.slots:
                s = r.randrange(self.slots)
                # Even slots hold ints, odd ones floats.
                ty = "f" if s % 2 else "i"
                if r.random() < 0.5:
                    self.do("sstore %s #%d" % (self.pick(ty), s))
                else:
                    self.op(ty, "sload #%d" % s)
        elif k < 0.95:
            a = self.addr("saddr #%d" % (64 + 8 * r.randrange(16)))
            b = self.addr("saddr #%d" % (64 + 256 + 8 * r.randrange(16)))
            n = self.iconst(r.randrange(100)) if r.random() < 0.5 else self.small(127)
            self.do("copy %s %s %s" % ((a, b, n) if r.random() < 0.5 else (b, a, n)))
        elif k < 0.96:
            v = self.pick("i")
            self.do("call %s @hex" % v)
        elif self.callees and self.loops < 2:
            self.call()

    def call(self):
        r = self.r
        f = r.choice(self.callees)
        args = " ".join(self.pick(t) for t in f.sig)
        if r.random() < 0.2:
            p = self.addr("faddr @%s" % f.name)
            t = "calli %s %s" % (p, args)
        else:
            t = "call %s @%s" % (args, f.name)
        if f.ret == "-":
            self.do(t)
        else:
            self.op(f.ret, t)

    def scope(self):
        return {"i": list(self.env["i"]), "f": list(self.env["f"])}

    def body(self, depth):
        r = self.r
        for _ in range(r.choice([1, 3, 6, 12])):
            if self.budget <= 0:
                return
            self.step()
        if depth > 0 and self.budget > 0:
            for _ in range(r.choice([1, 1, 2, 3])):
                if self.budget <= 0:
                    break
                k = r.random()
                if k < 0.15 and self.callees and depth == self.top:
                    self.guarded()
                elif k < 0.55:
                    self.cond(depth)
                else:
                    self.loop(depth)
                for _ in range(r.choice([0, 2, 5])):
                    self.step()

    def params(self, most):
        return [(self.val(), self.r.choice("iiif")) for _ in range(self.r.randrange(most + 1))]

    def test(self):
        r = self.r
        k = r.random()
        if k < 0.5:
            return self.op("i", "%s %s %s" % (r.choice(CMP), self.pick("i"), self.pick("i")))
        if k < 0.75:
            return self.op("i", "%s %s %s" % (r.choice(FCMP), self.pick("f"), self.pick("f")))
        if k < 0.9:
            return self.small(r.choice([1, 2, 8, 255, 256, 2**40]))
        return self.pick("i")

    def jump(self, b):
        self.do("jmp b%d(%s)" % (b["id"], " ".join(self.pick(t) for _, t in b["params"])))

    def enter(self, b):
        self.cur = b
        b["at"] = self.entered
        self.entered += 1
        for v, t in b["params"]:
            self.env[t].append(v)

    def cond(self, depth):
        r = self.r
        c = self.test()
        outer = self.scope()
        join = self.block(self.params(4))
        if r.random() < 0.3:
            # One arm goes straight to the end.
            t = self.block()
            args = " ".join(self.pick(ty) for _, ty in join["params"])
            if r.random() < 0.5:
                self.do("br %s b%d() b%d(%s)" % (c, t["id"], join["id"], args))
            else:
                self.do("br %s b%d(%s) b%d()" % (c, join["id"], args, t["id"]))
            arms = [t]
        else:
            t, e = self.block(), self.block()
            self.do("br %s b%d() b%d()" % (c, t["id"], e["id"]))
            arms = [t, e]
        for a in arms:
            self.env = {k: list(v) for k, v in outer.items()}
            self.enter(a)
            self.body(depth - 1)
            k = r.random()
            if k < 0.04:
                self.finish()
            elif k < 0.06:
                self.do("trap #%d" % r.randrange(4))
            elif k < 0.09 and self.name != "main":
                self.do("call %s @throw" % self.pick("i"))
                self.do("dead")
            else:
                self.jump(join)
        self.env = outer
        self.enter(join)

    def loop(self, depth):
        r = self.r
        count = self.iconst(r.randrange(1, 6)) if r.random() < 0.7 else \
            self.op("i", "add %s %s" % (self.small(3), self.iconst(1)))
        zero = self.iconst(0)
        self.loops += 1
        i = self.val()
        extra = self.params(4)
        head = self.block([(i, "i")] + extra)
        after = self.block()
        self.do("jmp b%d(%s)" % (head["id"], " ".join([zero] + [self.pick(t) for _, t in extra])))
        self.enter(head)
        top = r.random() < 0.6
        if top:
            c = self.op("i", "lt %s %s" % (i, count))
            inside = self.block()
            self.do("br %s b%d() b%d()" % (c, inside["id"], after["id"]))
            outer = self.scope()
            self.enter(inside)
            self.body(depth - 1)
            j = self.op("i", "add %s %s" % (i, self.iconst(1)))
            self.do("jmp b%d(%s)" % (head["id"], " ".join([j] + [self.pick(t) for _, t in extra])))
            self.env = outer
        else:
            self.body(depth - 1)
            j = self.op("i", "add %s %s" % (i, self.iconst(1)))
            c = self.op("i", "lt %s %s" % (j, count))
            args = " ".join([j] + [self.pick(t) for _, t in extra])
            self.do("br %s b%d(%s) b%d()" % (c, head["id"], args, after["id"]))
        self.enter(after)
        self.loops -= 1

    def guarded(self):
        """A call whose errors are caught here."""
        r = self.r
        self.handler_slots += 3
        base = self.slots + self.handler_slots - 3
        outer = self.scope()
        keep = [self.pick("i"), self.pick("f"), self.pick("i")]
        for k, v in enumerate(keep):
            self.do("sstore %s #S%d" % (v, base + k))
        h = self.block(handler=True)
        end = self.block([(self.val(), "i"), (self.val(), "f")])
        self.do("trypush #B%d" % h["id"])
        self.call()
        for _ in range(r.randrange(3)):
            self.step()
        self.do("trypop")
        self.jump(end)
        # Nothing from outside may be used after an error.
        self.env = {"i": [], "f": []}
        self.enter(h)
        a = self.op("i", "sload #S%d" % base)
        x = self.op("f", "sload #S%d" % (base + 1))
        p = self.addr("saddr #0")
        e = self.op("i", "load %s #32" % p)
        b = self.op("i", "sload #S%d" % (base + 2))
        a = self.op("i", "add %s %s" % (a, e))
        a = self.op("i", "sub %s %s" % (a, b))
        self.do("jmp b%d(%s %s)" % (end["id"], a, x))
        self.env = {"i": [], "f": []}
        self.enter(end)
        # The end can be reached from the handler: only values that both sides have are left.
        for k, v in enumerate(keep):
            self.op("if"[k % 2], "sload #S%d" % (base + k))

    def finish(self):
        if self.ret == "-":
            self.do("ret")
        else:
            self.do("ret %s" % self.pick(self.ret))

    def text(self):
        ps = [(self.val(), t) for t in self.sig]
        self.env = {"i": [], "f": []}
        self.enter(self.block(ps))
        self.top = self.r.choice([0, 1, 2, 3])
        self.body(self.top)
        if self.name == "main":
            for t, f in (("i", "hex"), ("f", "hexf")):
                for v in self.env[t][-6:]:
                    self.do("call %s @%s" % (v, f))
            p = self.addr("saddr #64")
            for k in range(8):
                self.do("call %s @hex" % self.op("i", "load %s #%d" % (p, 8 * k)))
        self.finish()
        counted = " counted" if self.r.random() < 0.3 else ""
        out = ["func %s(%s) %s slots %d%s" % (self.name, " ".join(self.sig), self.ret,
                                              self.slots + self.handler_slots, counted)]
        # Blocks are numbered in the order they were filled, so values come before their uses.
        num = {b["id"]: b["at"] for b in self.blocks}
        for b in sorted(self.blocks, key=lambda b: b["at"]):
            ps = " ".join("%s:%s" % p for p in b["params"])
            out.append("b%d(%s)%s" % (b["at"], ps, " handler" if b["handler"] else ""))
            for line in b["lines"]:
                if line.startswith(("  jmp", "  br")):
                    line = re.sub(r"\bb(\d+)\(", lambda m: "b%d(" % num[int(m[1])], line)
                elif line.startswith("  trypush"):
                    line = "  trypush #%d" % num[int(line.split("B")[1])]
                out.append(line)
        out.append("end")
        return "\n".join(out).replace("#S", "#") + "\n"


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)

    def module(self, arch):
        r = self.r
        funcs = []
        texts = []
        for k in range(r.randrange(5)):
            sig = [r.choice("iiif") for _ in range(r.choice([0, 1, 2, 3, 5, 8, 14]))]
            f = Func(self, "f%d" % k, sig, r.choice("iif-"), list(funcs))
            texts.append(f.text())
            funcs.append(f)
        main = Func(self, "main", [], "i", funcs)
        texts.append(main.text())
        head = "state %d\n" % (64 + BYTES)
        head += "trapinfo index 1 1\n" * 4
        head += "data " + " ".join(str(r.randrange(-2**63, 2**63)) for _ in range(32)) + " |\n"
        return head + HELPERS.replace("@EXIT", "231" if arch == "x64" else "94").replace("@WRITE", "1" if arch == "x64" else "64") + "".join(texts) + "entry main\n"


def gen(seed, arch="x64"):
    return Gen(seed).module(arch)

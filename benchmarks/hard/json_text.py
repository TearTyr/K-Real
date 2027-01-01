import math
import sys


def written(n):
    parts = []
    seed = 42
    for i in range(n):
        seed = (seed * 3877 + 29573) % 139968
        a = seed % 1000
        half = "-%d" % a if a % 2 == 0 else "%d.5" % a
        old = "true" if a % 3 == 0 else "false"
        parts.append('{"id": %d, "name": "user %d", "old": %s, "scores": [%d, %s, null], "at": {"x": %d, "y": {}}}' % (i, seed, old, a, half, a))
    return "[" + ",\n ".join(parts) + "]"


class Reader:
    def __init__(self, text):
        self.text = text
        self.bytes = text.encode()
        self.at = 0

    def skip(self):
        while self.bytes[self.at] <= 32:
            self.at += 1
        return self.bytes[self.at]

    def string(self):
        start = self.at = self.at + 1
        while self.bytes[self.at] != 34:
            self.at += 1
        self.at += 1
        return self.text[start:self.at - 1]

    def word(self, letters, result):
        self.at += letters
        return result

    def number(self):
        start = self.at
        b = self.bytes[start]
        while b == 45 or b == 46 or 48 <= b <= 57:
            self.at += 1
            b = self.bytes[self.at]
        text = self.text[start:self.at]
        return float(text) if "." in text else int(text)

    def value(self):
        b = self.skip()
        if b == 34:
            return self.string()
        if b == 91:
            return self.list()
        if b == 123:
            return self.map()
        if b == 116:
            return self.word(4, True)
        if b == 102:
            return self.word(5, False)
        if b == 110:
            return self.word(4, None)
        return self.number()

    def list(self):
        out = []
        self.at += 1
        if self.skip() == 93:
            self.at += 1
            return out
        while True:
            out.append(self.value())
            b = self.skip()
            self.at += 1
            if b == 93:
                return out

    def map(self):
        out = {}
        self.at += 1
        if self.skip() == 125:
            self.at += 1
            return out
        while True:
            self.skip()
            name = self.string()
            self.skip()
            self.at += 1
            out[name] = self.value()
            b = self.skip()
            self.at += 1
            if b == 125:
                return out


def total(v):
    if isinstance(v, list):
        return 1 + sum(total(x) for x in v)
    if isinstance(v, dict):
        return 1 + sum(len(name) + total(x) for name, x in v.items())
    if isinstance(v, str):
        return len(v)
    if v is None:
        return 1
    if v is True:
        return 2
    if v is False:
        return 3
    return v


all = written(int(sys.argv[1]) if len(sys.argv) > 1 else 100) + "\n"
found = Reader(all).value()
print(len(all), len(found), math.floor(total(found) * 2))

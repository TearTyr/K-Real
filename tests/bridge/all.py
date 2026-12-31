# def not_me(a): this is a comment
"""def nor_me(a):
def nor_me_either(b):
"""
import os
import sys

TEXT = "def in_a_text(x):"
counter = 0


def add(a, b=10):
    return a + b


def half(x: float) -> float:
    return x / 2


def greet(name: str = "stranger") -> str:
    return f"Hello, {name}!"


def total(numbers):
    return sum(numbers)


def double_all(numbers): return [2 * n for n in numbers]


def describe(person):
    return f"{person['name']} is {person['age']}"


def person(name, age):
    return {"name": name, "age": age, "tags": ("a", "b")}


def is_even(n):
    return n % 2 == 0


def nothing():
    pass


def say(text):
    print(text)


def count():
    global counter
    counter += 1
    return counter


def fail(text):
    raise ValueError(text)


def crash():
    os.abort()


def echo(value):
    return value


def join(*parts, sep="-"):
    def inner(x):
        return str(x)
    return sep.join(inner(p) for p in parts)


def squares(n):
    for i in range(n):
        yield i * i


async def later(x):
    return x + 1


class Box:
    def __init__(self, value):
        self.value = value


def box(value):
    return Box(value)


def unbox(b):
    return b.value


def big():
    return 2**70


def quit_():
    sys.exit(3)


def _hidden():
    return 1

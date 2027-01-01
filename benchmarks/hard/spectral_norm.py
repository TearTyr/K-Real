import math
import sys


def a(i, j):
    return 1.0 / ((i + j) * (i + j + 1) // 2 + i + 1)


def multiply(v, n, turned):
    if turned:
        return [sum(a(j, i) * v[j] for j in range(n)) for i in range(n)]
    return [sum(a(i, j) * v[j] for j in range(n)) for i in range(n)]


n = int(sys.argv[1]) if len(sys.argv) > 1 else 100
u = [1.0] * n
v = []
for _ in range(10):
    v = multiply(multiply(u, n, False), n, True)
    u = multiply(multiply(v, n, False), n, True)
above = sum(x * y for x, y in zip(u, v))
below = sum(y * y for y in v)
print(math.floor(math.sqrt(above / below) * 1e9 + 0.5))

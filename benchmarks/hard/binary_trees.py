import sys


def grow(depth):
    if depth == 0:
        return (None, None)
    return (grow(depth - 1), grow(depth - 1))


def count(node):
    if node[0] is None:
        return 1
    return 1 + count(node[0]) + count(node[1])


n = int(sys.argv[1]) if len(sys.argv) > 1 else 10
print("stretch", count(grow(n + 1)))
long = grow(n)
for depth in range(4, n + 1, 2):
    rounds = 1 << (n - depth + 4)
    print("%d trees of depth %d: %d" % (rounds, depth, sum(count(grow(depth)) for _ in range(rounds))))
print("long", count(long))

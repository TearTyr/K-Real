import sys

n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000


def main():
    ways = []
    seed = 42
    for _ in range(n):
        out = []
        seed = seed * 16807 % 2147483647
        for _ in range(seed // 65536 % 4):
            seed = seed * 16807 % 2147483647
            out.append(seed // 256 % n)
        ways.append(out)
    number, low, open = [0] * n, [0] * n, [False] * n
    count = circles = largest = 0
    stack = []
    for start in range(n):
        if number[start] != 0:
            continue
        walk, next = [start], [0]
        while walk:
            v, at = walk[-1], next[-1]
            if at == 0:
                count += 1
                number[v] = low[v] = count
                stack.append(v)
                open[v] = True
            if at < len(ways[v]):
                next[-1] = at + 1
                w = ways[v][at]
                if number[w] == 0:
                    walk.append(w)
                    next.append(0)
                elif open[w]:
                    low[v] = min(low[v], number[w])
                continue
            walk.pop()
            next.pop()
            if walk:
                low[walk[-1]] = min(low[walk[-1]], low[v])
            if low[v] == number[v]:
                size = 0
                while True:
                    w = stack.pop()
                    open[w] = False
                    size += 1
                    if w == v:
                        break
                if size > 1:
                    circles += 1
                largest = max(largest, size)
    print(circles, largest)


main()

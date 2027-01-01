import sys


class Plane:
    def __init__(self, x, y, dx, dy):
        self.x, self.y, self.dx, self.dy = x, y, dx, dy


seed = 42


def next():
    global seed
    seed = (seed * 3877 + 29573) % 139968
    return seed / 139968


def main():
    planes = [Plane(next() * 1000, next() * 1000, next() * 8 - 4, next() * 8 - 4) for _ in range(2000)]
    frames = int(sys.argv[1]) if len(sys.argv) > 1 else 10
    close = mark = 0
    for _ in range(frames):
        grid = [None] * 10000
        for p in planes:
            p.x += p.dx
            p.y += p.dy
            if p.x < 0 or p.x >= 1000:
                p.dx = -p.dx
                p.x += 2 * p.dx
            if p.y < 0 or p.y >= 1000:
                p.dy = -p.dy
                p.y += 2 * p.dy
            column = int(p.x / 10)
            row = int(p.y / 10)
            for r in range(max(row - 1, 0), min(row + 2, 100)):
                for c in range(max(column - 1, 0), min(column + 2, 100)):
                    others = grid[r * 100 + c]
                    if others is not None:
                        for o in others:
                            a = p.x - o.x
                            b = p.y - o.y
                            d = a * a + b * b
                            if d < 100:
                                close += 1
                                mark = (mark + int(d * 1000)) % 1000003
            at = row * 100 + column
            if grid[at] is None:
                grid[at] = [p]
            else:
                grid[at].append(p)
    print(close, mark)


main()

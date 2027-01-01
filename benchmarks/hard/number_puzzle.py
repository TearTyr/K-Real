import sys

want = int(sys.argv[1]) if len(sys.argv) > 1 else 10
cells, rows, columns, boxes = [0] * 81, [0] * 9, [0] * 9, [0] * 9
found = mark = tried = 0


def put(at, number):
    b = 1 << number
    row, column = at // 9, at % 9
    rows[row] ^= b
    columns[column] ^= b
    boxes[row // 3 * 3 + column // 3] ^= b


def many(mask):
    n = 0
    while mask != 0:
        mask &= mask - 1
        n += 1
    return n


def solve():
    global found, mark, tried
    best, fewest, choices = -1, 10, 0
    for at in range(81):
        if cells[at] == 0:
            row, column = at // 9, at % 9
            free = (rows[row] | columns[column] | boxes[row // 3 * 3 + column // 3]) ^ 1022
            n = many(free)
            if n < fewest:
                fewest, best, choices = n, at, free
    if best == -1:
        found += 1
        for c in cells:
            mark = (mark * 10 + c) % 1000003
        return
    for number in range(1, 10):
        if choices & 1 << number:
            tried += 1
            cells[best] = number
            put(best, number)
            solve()
            put(best, number)
            cells[best] = 0
            if found >= want:
                return


for i in range(9):
    cells[i] = i * 2 % 9 + 1
    put(i, cells[i])
solve()
print(found, tried, mark)

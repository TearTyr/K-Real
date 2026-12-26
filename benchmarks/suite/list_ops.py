def run():
    items = []
    seed = 7
    for _ in range(100000):
        seed = (seed * 1103515245 + 12345) % 2147483648
        items.append(seed % 100000)
    for i in range(len(items)):
        items[i] = items[i] + 1
    items.sort()
    total = 0
    for v in items:
        total += v
    while len(items) > 0:
        total += items.pop() % 3
    return total
print(run())

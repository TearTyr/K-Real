def qsort(items, lo, hi):
    if lo >= hi:
        return
    pivot = items[hi]
    i = lo
    j = lo
    while j < hi:
        if items[j] <= pivot:
            tmp = items[i]
            items[i] = items[j]
            items[j] = tmp
            i += 1
        j += 1
    tmp = items[i]
    items[i] = items[hi]
    items[hi] = tmp
    qsort(items, lo, i - 1)
    qsort(items, i + 1, hi)

def run():
    items = []
    seed = 42
    for _ in range(8000):
        seed = (seed * 1103515245 + 12345) % 2147483648
        items.append(seed % 100000)
    qsort(items, 0, len(items) - 1)
    return items[0] + items[4000] + items[7999]
print(run())

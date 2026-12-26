def run():
    counts = {}
    for i in range(200000):
        key = f"k{i % 500}"
        counts[key] = counts.get(key, 0) + 1
    total = 0
    for k in counts:
        if k in counts:
            total += counts[k]
    return total + len(counts)
print(run())

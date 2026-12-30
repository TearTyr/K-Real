def point(x, y):
    return x * 3 + y


m = {}
for i in range(12000):
    m[f"k{i}"] = point(y=i, x=2)
total = 0
for i in range(12000):
    if i % 3 != 0:
        total += m.pop(f"k{i}")
for k in m:
    total += m[k]
print([total, len(m)])

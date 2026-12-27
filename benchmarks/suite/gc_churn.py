def run():
    total = 0
    for i in range(60000):
        obj = {"a": i, "b": i + 1, "label": f"item-{i % 100}"}
        total += obj["a"] + obj["b"] + len(obj["label"])
    return total
print(run())

def build(depth):
    if depth == 0:
        return {"left": None, "right": None}
    return {"left": build(depth - 1), "right": build(depth - 1)}

def count(node):
    if node["left"] is None:
        return 1
    return 1 + count(node["left"]) + count(node["right"])

def run():
    total = 0
    for _ in range(60):
        total += count(build(10))
    return total
print(run())

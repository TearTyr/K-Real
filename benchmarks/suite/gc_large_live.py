def run():
    live = []
    for i in range(20000):
        live.append({"id": i, "v": i % 17})
    total = 0
    for i in range(30000):
        tmp = {"k": i, "child": {"m": i % 13}}
        total += tmp["k"] + tmp["child"]["m"]
    for item in live:
        total += item["v"]
    return total
print(run())

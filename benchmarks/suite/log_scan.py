def run():
    lines = []
    for i in range(100):
        lvl = "INFO"
        if i % 7 == 0:
            lvl = "ERROR"
        elif i % 3 == 0:
            lvl = "WARN"
        lines.append(f"{lvl} req={i} path=/api/v1/item-{i % 9} ms={(i * 13) % 120}")
    hits = 0
    for _ in range(300):
        for line in lines:
            if line.startswith("ERROR") and "/api/v1/item-" in line:
                parts = line.split(" ")
                hits += len(parts)
    return hits
print(run())

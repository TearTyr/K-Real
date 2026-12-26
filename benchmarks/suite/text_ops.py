def run():
    total = 0
    for i in range(40000):
        line = f"user-{i},active,north"
        parts = line.split(",")
        name = parts[0].upper()
        if name.startswith("USER") and "active" in line:
            total += len(name.replace("-", "_")) + len(";".join(parts))
    return total
print(run())

def run():
    s = ""
    n = 0
    for i in range(60000):
        s += "ab"
        if i % 20000 == 0:
            n += len(s)
    for c in s:
        if c == "a":
            n += 1
    return n


print(run())

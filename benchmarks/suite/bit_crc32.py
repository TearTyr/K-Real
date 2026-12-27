def build_table():
    table = []
    for n in range(256):
        c = n
        for _ in range(8):
            if (c & 1) == 1:
                c = (c >> 1) ^ 3988292384
            else:
                c = c >> 1
        table.append(c)
    return table

def run():
    table = build_table()
    c = 4294967295
    for i in range(120000):
        b = i % 256
        idx = (c ^ b) & 255
        c = table[idx] ^ (c >> 8)
    return (~c) & 4294967295
print(run())

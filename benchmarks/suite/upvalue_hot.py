def make_pair():
    a = 0
    b = 1
    def inner(n):
        nonlocal a, b
        a += n
        b += a % 7
        return b
    return inner

def run():
    step = make_pair()
    acc = 0
    for i in range(150000):
        acc += step(i % 11)
    return acc
print(run())

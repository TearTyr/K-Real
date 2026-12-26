def make_adder(amount):
    return lambda x: x + amount

def run():
    nums = list(range(2000))
    add3 = make_adder(3)
    total = 0
    for _ in range(150):
        picked = list(map(add3, filter(lambda x: x % 2 == 0, nums)))
        for v in picked:
            total += v
    return total
print(run())

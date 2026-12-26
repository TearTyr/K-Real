def run():
    acc = 0
    for i in range(1000000):
        if i % 3 == 0:
            acc += i
        else:
            acc -= 1
    return acc
print(run())

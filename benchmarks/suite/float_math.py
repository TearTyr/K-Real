import math

def run():
    total = 0.0
    for i in range(1, 300000):
        x = i * 0.001
        total += math.sqrt(x * x + 1.0) - x
    return math.floor(total * 1000.0)
print(run())

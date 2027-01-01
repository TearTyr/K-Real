import sys

n = int(sys.argv[1]) if len(sys.argv) > 1 else 100
inside = mark = 0
for y in range(n):
    b = 2.0 * y / n - 1.0
    for x in range(n):
        a = 2.0 * x / n - 1.5
        r = i = 0.0
        steps = 0
        while steps < 50 and r * r + i * i <= 4.0:
            r, i = r * r - i * i + a, 2.0 * r * i + b
            steps += 1
        if steps == 50:
            inside += 1
        mark = (mark * 31 + steps) % 1000003
print(inside, mark)

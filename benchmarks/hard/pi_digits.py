import sys

n = int(sys.argv[1]) if len(sys.argv) > 1 else 100
size = n // 4 * 14
f = [2000] * (size + 1)
out = []
carry = 0
while size > 0:
    d = 0
    i = size
    while True:
        d += f[i] * 10000
        b = 2 * i - 1
        f[i] = d % b
        d //= b
        i -= 1
        if i == 0:
            break
        d *= i
    out.append("%04d" % (carry + d // 10000))
    carry = d % 10000
    size -= 14
print("".join(out))

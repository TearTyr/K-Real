import sys

other = {"A": "T", "C": "G", "G": "C", "T": "A"}


def lines_of(n):
    lines, line, seed = [], [], 42
    for _ in range(n):
        seed = (seed * 3877 + 29573) % 139968
        line.append("ACGT"[seed // 7 % 4])
        if len(line) == 60:
            lines.append("".join(line))
            line = []
    if line:
        lines.append("".join(line))
    return lines


lines = lines_of(int(sys.argv[1]) if len(sys.argv) > 1 else 1000)
letters = []
for line in lines:
    for letter in line:
        letters.append(other[letter])
letters.reverse()
strand = "".join(letters)
mark = 0
for at in range(0, len(strand), 60):
    line = strand[at:at + 60]
    if at == 0:
        print(line)
    for b in line.encode():
        mark = (mark * 31 + b) % 1000000007
    mark = (mark * 31 + 10) % 1000000007
print(mark)

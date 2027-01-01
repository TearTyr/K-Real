import sys


def dna(n):
    out = []
    seed = 42
    for _ in range(n):
        seed = (seed * 3877 + 29573) % 139968
        r = seed / 139968
        out.append("A" if r < 0.302954942668 else "C" if r < 0.5009432431601 else "G" if r < 0.6984905497992 else "T")
    return "".join(out)


def pieces(all, size):
    counts = {}
    for i in range(len(all) - size + 1):
        piece = all[i:i + size]
        counts[piece] = counts.get(piece, 0) + 1
    return counts


all = dna(int(sys.argv[1]) if len(sys.argv) > 1 else 1000)
for size in (1, 2):
    counts = pieces(all, size)
    for name in sorted(counts, key=lambda name: (-counts[name], name)):
        print(name, counts[name])
for name in ("GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"):
    print(name, pieces(all, len(name)).get(name, 0))

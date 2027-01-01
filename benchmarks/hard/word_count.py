import sys


def story(n):
    sounds = ["ka", "ro", "mi", "tel", "su", "van", "o", "li"]
    lines, words, seed = [], [], 42
    for _ in range(n):
        word = ""
        for _ in range(1 + seed % 3):
            seed = (seed * 3877 + 29573) % 139968
            word += sounds[seed // 100 % 8]
        if seed % 5 == 0:
            word = word.upper()
        if seed % 7 == 0:
            word += ","
        words.append(word)
        if len(words) == 12:
            lines.append(" ".join(words))
            words = []
    lines.append(" ".join(words))
    return "\n".join(lines)


counts = {}
for line in story(int(sys.argv[1]) if len(sys.argv) > 1 else 1000).split("\n"):
    for word in line.split(" "):
        word = word.strip().replace(",", "").lower()
        if word:
            counts[word] = counts.get(word, 0) + 1
words = sorted(counts)
words.sort(key=lambda word: -counts[word])
print(len(words))
for word in words[:10]:
    print(counts[word], word)

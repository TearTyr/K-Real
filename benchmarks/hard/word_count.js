function story(n) {
    const sounds = ["ka", "ro", "mi", "tel", "su", "van", "o", "li"];
    const lines = [];
    let words = [], seed = 42;
    for (let i = 0; i < n; i++) {
        let word = "";
        for (let k = 1 + seed % 3; k > 0; k--) {
            seed = (seed * 3877 + 29573) % 139968;
            word += sounds[Math.floor(seed / 100) % 8];
        }
        if (seed % 5 === 0) word = word.toUpperCase();
        if (seed % 7 === 0) word += ",";
        words.push(word);
        if (words.length === 12) {
            lines.push(words.join(" "));
            words = [];
        }
    }
    lines.push(words.join(" "));
    return lines.join("\n");
}

const counts = new Map();
for (const line of story(Number(process.argv[2] ?? 1000)).split("\n")) {
    for (const part of line.split(" ")) {
        const word = part.trim().replaceAll(",", "").toLowerCase();
        if (word) counts.set(word, (counts.get(word) ?? 0) + 1);
    }
}
const words = [...counts.keys()].sort();
words.sort((a, b) => counts.get(b) - counts.get(a));
console.log(String(words.length));
for (const word of words.slice(0, 10)) console.log(`${counts.get(word)} ${word}`);

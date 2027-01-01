const other = { A: "T", C: "G", G: "C", T: "A" };

function linesOf(n) {
    const lines = [];
    let line = [], seed = 42;
    for (let i = 0; i < n; i++) {
        seed = (seed * 3877 + 29573) % 139968;
        line.push("ACGT"[Math.floor(seed / 7) % 4]);
        if (line.length === 60) {
            lines.push(line.join(""));
            line = [];
        }
    }
    if (line.length > 0) lines.push(line.join(""));
    return lines;
}

const letters = [];
for (const line of linesOf(Number(process.argv[2] ?? 1000))) {
    for (const letter of line) letters.push(other[letter]);
}
letters.reverse();
const strand = letters.join("");
let mark = 0;
for (let at = 0; at < strand.length; at += 60) {
    const line = strand.slice(at, at + 60);
    if (at === 0) console.log(line);
    for (const b of Buffer.from(line)) mark = (mark * 31 + b) % 1000000007;
    mark = (mark * 31 + 10) % 1000000007;
}
console.log(String(mark));

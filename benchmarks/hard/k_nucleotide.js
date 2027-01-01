function dna(n) {
    const out = [];
    let seed = 42;
    for (let i = 0; i < n; i++) {
        seed = (seed * 3877 + 29573) % 139968;
        const r = seed / 139968;
        out.push(r < 0.302954942668 ? "A" : r < 0.5009432431601 ? "C" : r < 0.6984905497992 ? "G" : "T");
    }
    return out.join("");
}

function pieces(all, size) {
    const counts = new Map();
    for (let i = 0; i + size <= all.length; i++) {
        const piece = all.slice(i, i + size);
        counts.set(piece, (counts.get(piece) ?? 0) + 1);
    }
    return counts;
}

const all = dna(Number(process.argv[2] ?? 1000));
for (const size of [1, 2]) {
    const counts = [...pieces(all, size)].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1));
    for (const [name, n] of counts) console.log(`${name} ${n}`);
}
for (const name of ["GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"]) {
    console.log(`${name} ${pieces(all, name.length).get(name) ?? 0}`);
}

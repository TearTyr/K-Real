const want = Number(process.argv[2] ?? 10);
const cells = new Array(81).fill(0), rows = new Array(9).fill(0), columns = new Array(9).fill(0), boxes = new Array(9).fill(0);
let found = 0, mark = 0, tried = 0;

function put(at, number) {
    const b = 1 << number, row = Math.floor(at / 9), column = at % 9;
    rows[row] ^= b;
    columns[column] ^= b;
    boxes[Math.floor(row / 3) * 3 + Math.floor(column / 3)] ^= b;
}

function many(mask) {
    let n = 0;
    while (mask !== 0) {
        mask &= mask - 1;
        n++;
    }
    return n;
}

function solve() {
    let best = -1, fewest = 10, choices = 0;
    for (let at = 0; at < 81; at++) {
        if (cells[at] !== 0) continue;
        const row = Math.floor(at / 9), column = at % 9;
        const free = (rows[row] | columns[column] | boxes[Math.floor(row / 3) * 3 + Math.floor(column / 3)]) ^ 1022;
        const n = many(free);
        if (n < fewest) {
            fewest = n;
            best = at;
            choices = free;
        }
    }
    if (best === -1) {
        found++;
        for (const c of cells) mark = (mark * 10 + c) % 1000003;
        return;
    }
    for (let number = 1; number < 10; number++) {
        if ((choices & 1 << number) === 0) continue;
        tried++;
        cells[best] = number;
        put(best, number);
        solve();
        put(best, number);
        cells[best] = 0;
        if (found >= want) return;
    }
}

for (let i = 0; i < 9; i++) {
    cells[i] = i * 2 % 9 + 1;
    put(i, cells[i]);
}
solve();
console.log(`${found} ${tried} ${mark}`);

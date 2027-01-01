const n = Number(process.argv[2] ?? 1000);
const ways = [];
let seed = 42;
for (let i = 0; i < n; i++) {
    const out = [];
    seed = seed * 16807 % 2147483647;
    for (let k = Math.floor(seed / 65536) % 4; k > 0; k--) {
        seed = seed * 16807 % 2147483647;
        out.push(Math.floor(seed / 256) % n);
    }
    ways.push(out);
}
const number = new Array(n).fill(0), low = new Array(n).fill(0), open = new Array(n).fill(false);
let count = 0, circles = 0, largest = 0;
const stack = [];
for (let start = 0; start < n; start++) {
    if (number[start] !== 0) continue;
    const walk = [start], next = [0];
    while (walk.length > 0) {
        const v = walk[walk.length - 1], at = next[next.length - 1];
        if (at === 0) {
            number[v] = low[v] = ++count;
            stack.push(v);
            open[v] = true;
        }
        if (at < ways[v].length) {
            next[next.length - 1] = at + 1;
            const w = ways[v][at];
            if (number[w] === 0) {
                walk.push(w);
                next.push(0);
            } else if (open[w]) {
                low[v] = Math.min(low[v], number[w]);
            }
            continue;
        }
        walk.pop();
        next.pop();
        if (walk.length > 0) low[walk[walk.length - 1]] = Math.min(low[walk[walk.length - 1]], low[v]);
        if (low[v] === number[v]) {
            let size = 0;
            while (true) {
                const w = stack.pop();
                open[w] = false;
                size++;
                if (w === v) break;
            }
            if (size > 1) circles++;
            largest = Math.max(largest, size);
        }
    }
}
console.log(`${circles} ${largest}`);

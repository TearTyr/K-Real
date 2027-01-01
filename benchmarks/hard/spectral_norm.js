const a = (i, j) => 1.0 / ((i + j) * (i + j + 1) / 2 + i + 1);

function multiply(v, n, turned) {
    const out = [];
    for (let i = 0; i < n; i++) {
        let sum = 0.0;
        for (let j = 0; j < n; j++) sum += (turned ? a(j, i) : a(i, j)) * v[j];
        out.push(sum);
    }
    return out;
}

const n = Number(process.argv[2] ?? 100);
let u = new Array(n).fill(1.0), v = [];
for (let i = 0; i < 10; i++) {
    v = multiply(multiply(u, n, false), n, true);
    u = multiply(multiply(v, n, false), n, true);
}
let above = 0.0, below = 0.0;
for (let i = 0; i < n; i++) {
    above += u[i] * v[i];
    below += v[i] * v[i];
}
console.log(String(Math.floor(Math.sqrt(above / below) * 1000000000 + 0.5)));

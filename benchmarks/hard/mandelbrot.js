const n = Number(process.argv[2] ?? 100);
let inside = 0, mark = 0;
for (let y = 0; y < n; y++) {
    const b = 2.0 * y / n - 1.0;
    for (let x = 0; x < n; x++) {
        const a = 2.0 * x / n - 1.5;
        let r = 0, i = 0, steps = 0;
        while (steps < 50 && r * r + i * i <= 4.0) {
            const t = r * r - i * i + a;
            i = 2.0 * r * i + b;
            r = t;
            steps++;
        }
        if (steps === 50) inside++;
        mark = (mark * 31 + steps) % 1000003;
    }
}
console.log(`${inside} ${mark}`);

const n = Number(process.argv[2] ?? 100);
let size = Math.floor(n / 4) * 14;
const f = new Array(size + 1).fill(2000);
const out = [];
let carry = 0;
while (size > 0) {
    let d = 0, i = size;
    while (true) {
        d += f[i] * 10000;
        const b = 2 * i - 1;
        f[i] = d % b;
        d = Math.floor(d / b);
        i--;
        if (i === 0) break;
        d *= i;
    }
    out.push(String(carry + Math.floor(d / 10000)).padStart(4, "0"));
    carry = d % 10000;
    size -= 14;
}
console.log(out.join(""));

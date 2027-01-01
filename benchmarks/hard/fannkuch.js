function fannkuch(n) {
    const perm1 = Array.from({ length: n }, (_, i) => i);
    const perm = perm1.slice(), count = perm1.slice();
    let most = 0, checksum = 0, even = true, r = n;
    while (true) {
        while (r !== 1) {
            count[r - 1] = r;
            r--;
        }
        for (let i = 0; i < n; i++) perm[i] = perm1[i];
        let flips = 0;
        for (let k = perm[0]; k !== 0; k = perm[0]) {
            for (let low = 0, high = k; low < high; low++, high--) {
                const t = perm[low];
                perm[low] = perm[high];
                perm[high] = t;
            }
            flips++;
        }
        if (flips > most) most = flips;
        checksum += even ? flips : -flips;
        while (true) {
            if (r === n) return [checksum, most];
            const first = perm1[0];
            for (let i = 0; i < r; i++) perm1[i] = perm1[i + 1];
            perm1[r] = first;
            count[r]--;
            if (count[r] > 0) break;
            r++;
        }
        even = !even;
    }
}

const n = Number(process.argv[2] ?? 7);
const [checksum, most] = fannkuch(n);
console.log(`${checksum}\nPfannkuchen(${n}) = ${most}`);

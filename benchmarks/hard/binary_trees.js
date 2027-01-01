function grow(depth) {
    if (depth === 0) return { left: null, right: null };
    return { left: grow(depth - 1), right: grow(depth - 1) };
}

function count(node) {
    return node.left === null ? 1 : 1 + count(node.left) + count(node.right);
}

const n = Number(process.argv[2] ?? 10);
console.log(`stretch ${count(grow(n + 1))}`);
const long = grow(n);
for (let depth = 4; depth <= n; depth += 2) {
    const rounds = 2 ** (n - depth + 4);
    let check = 0;
    for (let i = 0; i < rounds; i++) check += count(grow(depth));
    console.log(`${rounds} trees of depth ${depth}: ${check}`);
}
console.log(`long ${count(long)}`);

class Plane {
    constructor(x, y, dx, dy) {
        this.x = x;
        this.y = y;
        this.dx = dx;
        this.dy = dy;
    }
}

let seed = 42;
function next() {
    seed = (seed * 3877 + 29573) % 139968;
    return seed / 139968;
}

const planes = [];
for (let i = 0; i < 2000; i++) planes.push(new Plane(next() * 1000, next() * 1000, next() * 8 - 4, next() * 8 - 4));
const frames = Number(process.argv[2] ?? 10);
let close = 0, mark = 0;
for (let frame = 0; frame < frames; frame++) {
    const grid = new Array(10000).fill(null);
    for (const p of planes) {
        p.x += p.dx;
        p.y += p.dy;
        if (p.x < 0 || p.x >= 1000) {
            p.dx = -p.dx;
            p.x += 2 * p.dx;
        }
        if (p.y < 0 || p.y >= 1000) {
            p.dy = -p.dy;
            p.y += 2 * p.dy;
        }
        const column = Math.floor(p.x / 10), row = Math.floor(p.y / 10);
        for (let r = Math.max(row - 1, 0); r < Math.min(row + 2, 100); r++) {
            for (let c = Math.max(column - 1, 0); c < Math.min(column + 2, 100); c++) {
                const others = grid[r * 100 + c];
                if (others === null) continue;
                for (const o of others) {
                    const a = p.x - o.x, b = p.y - o.y, d = a * a + b * b;
                    if (d < 100) {
                        close++;
                        mark = (mark + Math.floor(d * 1000)) % 1000003;
                    }
                }
            }
        }
        const at = row * 100 + column;
        if (grid[at] === null) grid[at] = [p];
        else grid[at].push(p);
    }
}
console.log(`${close} ${mark}`);

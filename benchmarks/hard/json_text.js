function written(n) {
    const parts = [];
    let seed = 42;
    for (let i = 0; i < n; i++) {
        seed = (seed * 3877 + 29573) % 139968;
        const a = seed % 1000, half = a % 2 === 0 ? `-${a}` : `${a}.5`;
        parts.push(`{"id": ${i}, "name": "user ${seed}", "old": ${a % 3 === 0}, "scores": [${a}, ${half}, null], "at": {"x": ${a}, "y": {}}}`);
    }
    return "[" + parts.join(",\n ") + "]";
}

class Reader {
    constructor(text) {
        this.text = text;
        this.bytes = Buffer.from(text);
        this.at = 0;
    }

    skip() {
        while (this.bytes[this.at] <= 32) this.at++;
        return this.bytes[this.at];
    }

    string() {
        const start = ++this.at;
        while (this.bytes[this.at] !== 34) this.at++;
        this.at++;
        return this.text.slice(start, this.at - 1);
    }

    word(letters, result) {
        this.at += letters;
        return result;
    }

    number() {
        const start = this.at;
        let b = this.bytes[start];
        while (b === 45 || b === 46 || b >= 48 && b <= 57) b = this.bytes[++this.at];
        return Number(this.text.slice(start, this.at));
    }

    value() {
        switch (this.skip()) {
            case 34: return this.string();
            case 91: return this.list();
            case 123: return this.map();
            case 116: return this.word(4, true);
            case 102: return this.word(5, false);
            case 110: return this.word(4, null);
            default: return this.number();
        }
    }

    list() {
        const out = [];
        this.at++;
        if (this.skip() === 93) {
            this.at++;
            return out;
        }
        while (true) {
            out.push(this.value());
            const b = this.skip();
            this.at++;
            if (b === 93) return out;
        }
    }

    map() {
        const out = new Map();
        this.at++;
        if (this.skip() === 125) {
            this.at++;
            return out;
        }
        while (true) {
            this.skip();
            const name = this.string();
            this.skip();
            this.at++;
            out.set(name, this.value());
            const b = this.skip();
            this.at++;
            if (b === 125) return out;
        }
    }
}

function total(v) {
    if (v === null) return 1;
    if (v === true) return 2;
    if (v === false) return 3;
    if (typeof v === "number") return v;
    if (typeof v === "string") return v.length;
    let sum = 1;
    if (Array.isArray(v)) for (const x of v) sum += total(x);
    else for (const [name, x] of v) sum += name.length + total(x);
    return sum;
}

const all = written(Number(process.argv[2] ?? 100)) + "\n";
const found = new Reader(all).value();
console.log(`${all.length} ${found.length} ${Math.floor(total(found) * 2)}`);

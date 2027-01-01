class Packet {
    constructor(data) {
        this.data = data;
        this.hops = 0;
    }
}

class Worker {
    seed = 42;
    done = 0;
    step(p) {
        for (let i = 0; i < 4; i++) {
            this.seed = (this.seed * 3877 + 29573) % 139968;
            p.data[i] = this.seed % 26;
        }
        this.done++;
        return Math.floor(this.seed / 8) % 2 === 0 ? 1 : 2;
    }
}

class Handler {
    seen = 0;
    constructor(device) {
        this.device = device;
    }
    step(p) {
        this.seen++;
        p.hops++;
        return this.seen % 5 === 0 ? 5 : this.device;
    }
}

class Disk {
    sum = 0;
    step(p) {
        for (const letter of p.data) this.sum = (this.sum * 31 + letter) % 1000003;
        return 0;
    }
}

class Network {
    sent = 0;
    step(p) {
        this.sent += p.data[0] + p.hops % 3;
        p.data.reverse();
        return p.data[0] > 12 ? 3 : 0;
    }
}

class Clock {
    ticks = 0;
    step(p) {
        this.ticks++;
        return this.ticks % 2 === 0 ? 4 : 3;
    }
}

const n = Number(process.argv[2] ?? 1000);
const worker = new Worker();
const tasks = [worker, new Handler(3), new Handler(4), new Disk(), new Network(), new Clock()];
const queues = tasks.map(() => []);
for (let i = 0; i < 8; i++) queues[0].push(new Packet([0, 0, 0, 0]));
let steps = 0;
while (worker.done < n) {
    let at = 5;
    while (queues[at].length === 0) at--;
    const p = queues[at].shift();
    queues[tasks[at].step(p)].push(p);
    steps++;
}
console.log(`${steps} ${tasks[1].seen} ${tasks[2].seen} ${tasks[3].sum} ${tasks[4].sent} ${tasks[5].ticks}`);

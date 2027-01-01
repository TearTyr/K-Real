struct Packet { data: Vec<i64>, hops: i64 }

trait Task {
    fn step(&mut self, p: &mut Packet) -> usize;
    fn result(&self) -> i64;
}

struct Worker { seed: i64, done: i64 }
struct Handler { device: usize, seen: i64 }
struct Disk { sum: i64 }
struct Network { sent: i64 }
struct Clock { ticks: i64 }

impl Task for Worker {
    fn step(&mut self, p: &mut Packet) -> usize {
        for i in 0..4 {
            self.seed = (self.seed * 3877 + 29573) % 139968;
            p.data[i] = self.seed % 26;
        }
        self.done += 1;
        if self.seed / 8 % 2 == 0 { 1 } else { 2 }
    }
    fn result(&self) -> i64 { self.done }
}

impl Task for Handler {
    fn step(&mut self, p: &mut Packet) -> usize {
        self.seen += 1;
        p.hops += 1;
        if self.seen % 5 == 0 { 5 } else { self.device }
    }
    fn result(&self) -> i64 { self.seen }
}

impl Task for Disk {
    fn step(&mut self, p: &mut Packet) -> usize {
        for letter in &p.data { self.sum = (self.sum * 31 + letter) % 1000003; }
        0
    }
    fn result(&self) -> i64 { self.sum }
}

impl Task for Network {
    fn step(&mut self, p: &mut Packet) -> usize {
        self.sent += p.data[0] + p.hops % 3;
        p.data.reverse();
        if p.data[0] > 12 { 3 } else { 0 }
    }
    fn result(&self) -> i64 { self.sent }
}

impl Task for Clock {
    fn step(&mut self, _: &mut Packet) -> usize {
        self.ticks += 1;
        if self.ticks % 2 == 0 { 4 } else { 3 }
    }
    fn result(&self) -> i64 { self.ticks }
}

fn main() {
    let n: i64 = std::env::args().nth(1).map_or(1000, |a| a.parse().unwrap());
    let mut tasks: Vec<Box<dyn Task>> = vec![
        Box::new(Worker { seed: 42, done: 0 }),
        Box::new(Handler { device: 3, seen: 0 }),
        Box::new(Handler { device: 4, seen: 0 }),
        Box::new(Disk { sum: 0 }),
        Box::new(Network { sent: 0 }),
        Box::new(Clock { ticks: 0 }),
    ];
    let mut queues: Vec<Vec<Box<Packet>>> = tasks.iter().map(|_| Vec::new()).collect();
    for _ in 0..8 { queues[0].push(Box::new(Packet { data: vec![0; 4], hops: 0 })); }
    let mut steps = 0;
    while tasks[0].result() < n {
        let mut at = 5;
        while queues[at].is_empty() { at -= 1; }
        let mut p = queues[at].remove(0);
        let to = tasks[at].step(&mut p);
        queues[to].push(p);
        steps += 1;
    }
    println!("{} {} {} {} {} {}", steps, tasks[1].result(), tasks[2].result(), tasks[3].result(), tasks[4].result(), tasks[5].result());
}

fn main() {
    let n: usize = std::env::args().nth(1).map_or(1000, |a| a.parse().unwrap());
    let mut ways: Vec<Vec<usize>> = Vec::new();
    let mut seed = 42usize;
    for _ in 0..n {
        let mut out = Vec::new();
        seed = seed * 16807 % 2147483647;
        for _ in 0..seed / 65536 % 4 {
            seed = seed * 16807 % 2147483647;
            out.push(seed / 256 % n);
        }
        ways.push(out);
    }
    let (mut number, mut low, mut open) = (vec![0; n], vec![0; n], vec![false; n]);
    let (mut count, mut circles, mut largest) = (0, 0, 0);
    let mut stack = Vec::new();
    for start in 0..n {
        if number[start] != 0 { continue; }
        let (mut walk, mut next) = (vec![start], vec![0]);
        while let (Some(&v), Some(&at)) = (walk.last(), next.last()) {
            if at == 0 {
                count += 1;
                number[v] = count;
                low[v] = count;
                stack.push(v);
                open[v] = true;
            }
            if at < ways[v].len() {
                *next.last_mut().unwrap() = at + 1;
                let w = ways[v][at];
                if number[w] == 0 {
                    walk.push(w);
                    next.push(0);
                } else if open[w] {
                    low[v] = low[v].min(number[w]);
                }
                continue;
            }
            walk.pop();
            next.pop();
            if let Some(&before) = walk.last() { low[before] = low[before].min(low[v]); }
            if low[v] == number[v] {
                let mut size = 0;
                loop {
                    let w = stack.pop().unwrap();
                    open[w] = false;
                    size += 1;
                    if w == v { break; }
                }
                if size > 1 { circles += 1; }
                largest = largest.max(size);
            }
        }
    }
    println!("{} {}", circles, largest);
}

fn lines_of(n: usize) -> Vec<String> {
    let (mut lines, mut line, mut seed) = (Vec::new(), String::new(), 42usize);
    for _ in 0..n {
        seed = (seed * 3877 + 29573) % 139968;
        line.push(['A', 'C', 'G', 'T'][seed / 7 % 4]);
        if line.len() == 60 { lines.push(std::mem::take(&mut line)); }
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

fn main() {
    let lines = lines_of(std::env::args().nth(1).map_or(1000, |a| a.parse().unwrap()));
    let mut letters = Vec::new();
    for line in &lines {
        for letter in line.chars() {
            letters.push(match letter { 'A' => 'T', 'C' => 'G', 'G' => 'C', _ => 'A' });
        }
    }
    letters.reverse();
    let strand: String = letters.into_iter().collect();
    let (mut mark, mut at) = (0u64, 0);
    while at < strand.len() {
        let line = &strand[at..strand.len().min(at + 60)];
        if at == 0 { println!("{}", line); }
        for b in line.bytes() { mark = (mark * 31 + b as u64) % 1000000007; }
        mark = (mark * 31 + 10) % 1000000007;
        at += 60;
    }
    println!("{}", mark);
}

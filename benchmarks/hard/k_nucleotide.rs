use std::collections::HashMap;

fn dna(n: usize) -> String {
    let mut out = String::new();
    let mut seed = 42i64;
    for _ in 0..n {
        seed = (seed * 3877 + 29573) % 139968;
        let r = seed as f64 / 139968.0;
        out.push(if r < 0.302954942668 { 'A' } else if r < 0.5009432431601 { 'C' } else if r < 0.6984905497992 { 'G' } else { 'T' });
    }
    out
}

fn pieces(all: &str, size: usize) -> HashMap<&str, i64> {
    let mut counts = HashMap::new();
    for i in 0..all.len() + 1 - size { *counts.entry(&all[i..i + size]).or_insert(0) += 1; }
    counts
}

fn main() {
    let all = dna(std::env::args().nth(1).map_or(1000, |a| a.parse().unwrap()));
    for size in 1..3 {
        let mut counts: Vec<(&str, i64)> = pieces(&all, size).into_iter().collect();
        counts.sort_by_key(|&(name, n)| (-n, name));
        for (name, n) in counts { println!("{} {}", name, n); }
    }
    for name in ["GGT", "GGTA", "GGTATT", "GGTATTTTAATT", "GGTATTTTAATTTATAGT"] {
        println!("{} {}", name, pieces(&all, name.len()).get(name).unwrap_or(&0));
    }
}

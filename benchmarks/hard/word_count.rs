use std::collections::HashMap;

fn story(n: usize) -> String {
    let sounds = ["ka", "ro", "mi", "tel", "su", "van", "o", "li"];
    let (mut lines, mut words, mut seed) = (Vec::new(), Vec::new(), 42usize);
    for _ in 0..n {
        let mut word = String::new();
        for _ in 0..1 + seed % 3 {
            seed = (seed * 3877 + 29573) % 139968;
            word += sounds[seed / 100 % 8];
        }
        if seed % 5 == 0 { word = word.to_uppercase(); }
        if seed % 7 == 0 { word += ","; }
        words.push(word);
        if words.len() == 12 {
            lines.push(words.join(" "));
            words.clear();
        }
    }
    lines.push(words.join(" "));
    lines.join("\n")
}

fn main() {
    let mut counts: HashMap<String, i64> = HashMap::new();
    for line in story(std::env::args().nth(1).map_or(1000, |a| a.parse().unwrap())).split('\n') {
        for word in line.split(' ') {
            let word = word.trim().replace(",", "").to_lowercase();
            if !word.is_empty() { *counts.entry(word).or_insert(0) += 1; }
        }
    }
    let mut words: Vec<&String> = counts.keys().collect();
    words.sort();
    words.sort_by_key(|word| -counts[*word]);
    println!("{}", words.len());
    for word in &words[..words.len().min(10)] { println!("{} {}", counts[*word], word); }
}

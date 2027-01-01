fn main() {
    let n: i64 = std::env::args().nth(1).map_or(100, |a| a.parse().unwrap());
    let (mut inside, mut mark) = (0i64, 0i64);
    for y in 0..n {
        let b = 2.0 * y as f64 / n as f64 - 1.0;
        for x in 0..n {
            let a = 2.0 * x as f64 / n as f64 - 1.5;
            let (mut r, mut i, mut steps) = (0.0, 0.0, 0);
            while steps < 50 && r * r + i * i <= 4.0 {
                let t = r * r - i * i + a;
                i = 2.0 * r * i + b;
                r = t;
                steps += 1;
            }
            if steps == 50 { inside += 1; }
            mark = (mark * 31 + steps) % 1000003;
        }
    }
    println!("{} {}", inside, mark);
}

fn a(i: usize, j: usize) -> f64 { 1.0 / (((i + j) * (i + j + 1) / 2 + i + 1) as f64) }

fn multiply(v: &[f64], n: usize, turned: bool) -> Vec<f64> {
    let mut out = Vec::new();
    for i in 0..n {
        let mut sum = 0.0;
        for j in 0..n { sum += if turned { a(j, i) } else { a(i, j) } * v[j]; }
        out.push(sum);
    }
    out
}

fn main() {
    let n = std::env::args().nth(1).map_or(100, |a| a.parse().unwrap());
    let mut u = vec![1.0; n];
    let mut v = vec![];
    for _ in 0..10 {
        v = multiply(&multiply(&u, n, false), n, true);
        u = multiply(&multiply(&v, n, false), n, true);
    }
    let (mut above, mut below) = (0.0, 0.0);
    for i in 0..n { above += u[i] * v[i]; below += v[i] * v[i]; }
    println!("{}", ((above / below as f64).sqrt() * 1e9 + 0.5).floor() as i64);
}

fn main() {
    let n: usize = std::env::args().nth(1).map_or(100, |a| a.parse().unwrap());
    let mut size = n / 4 * 14;
    let mut f = vec![2000i64; size + 1];
    let mut out = String::new();
    let mut carry = 0;
    while size > 0 {
        let mut d = 0i64;
        let mut i = size;
        loop {
            d += f[i] * 10000;
            let b = 2 * i as i64 - 1;
            f[i] = d % b;
            d /= b;
            i -= 1;
            if i == 0 { break; }
            d *= i as i64;
        }
        out.push_str(&format!("{:04}", carry + d / 10000));
        carry = d % 10000;
        size -= 14;
    }
    println!("{}", out);
}

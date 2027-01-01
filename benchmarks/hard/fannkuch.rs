fn fannkuch(n: usize) -> (i64, i64) {
    let mut perm1: Vec<usize> = (0..n).collect();
    let mut perm = perm1.clone();
    let mut count = perm1.clone();
    let (mut most, mut checksum, mut even, mut r) = (0i64, 0i64, true, n);
    loop {
        while r != 1 { count[r - 1] = r; r -= 1; }
        for i in 0..n { perm[i] = perm1[i]; }
        let mut flips = 0;
        let mut k = perm[0];
        while k != 0 {
            let (mut low, mut high) = (0, k);
            while low < high { perm.swap(low, high); low += 1; high -= 1; }
            flips += 1;
            k = perm[0];
        }
        if flips > most { most = flips; }
        if even { checksum += flips } else { checksum -= flips }
        loop {
            if r == n { return (checksum, most); }
            let first = perm1[0];
            for i in 0..r { perm1[i] = perm1[i + 1]; }
            perm1[r] = first;
            count[r] -= 1;
            if count[r] > 0 { break; }
            r += 1;
        }
        even = !even;
    }
}

fn main() {
    let n = std::env::args().nth(1).map_or(7, |a| a.parse().unwrap());
    let (sum, most) = fannkuch(n);
    println!("{}\nPfannkuchen({}) = {}", sum, n, most);
}

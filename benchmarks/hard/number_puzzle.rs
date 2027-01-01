struct Puzzle { cells: Vec<i64>, rows: Vec<i64>, columns: Vec<i64>, boxes: Vec<i64>, want: i64, found: i64, mark: i64, tried: i64 }

fn many(mut mask: i64) -> i64 {
    let mut n = 0;
    while mask != 0 {
        mask &= mask - 1;
        n += 1;
    }
    n
}

impl Puzzle {
    fn put(&mut self, at: usize, number: i64) {
        let (b, row, column) = (1 << number, at / 9, at % 9);
        self.rows[row] ^= b;
        self.columns[column] ^= b;
        self.boxes[row / 3 * 3 + column / 3] ^= b;
    }

    fn solve(&mut self) {
        let (mut best, mut fewest, mut choices) = (usize::MAX, 10, 0);
        for at in 0..81 {
            if self.cells[at] == 0 {
                let (row, column) = (at / 9, at % 9);
                let free = (self.rows[row] | self.columns[column] | self.boxes[row / 3 * 3 + column / 3]) ^ 1022;
                let n = many(free);
                if n < fewest {
                    fewest = n;
                    best = at;
                    choices = free;
                }
            }
        }
        if best == usize::MAX {
            self.found += 1;
            for c in &self.cells { self.mark = (self.mark * 10 + c) % 1000003; }
            return;
        }
        for number in 1..10 {
            if choices & 1 << number != 0 {
                self.tried += 1;
                self.cells[best] = number;
                self.put(best, number);
                self.solve();
                self.put(best, number);
                self.cells[best] = 0;
                if self.found >= self.want { return; }
            }
        }
    }
}

fn main() {
    let want = std::env::args().nth(1).map_or(10, |a| a.parse().unwrap());
    let mut p = Puzzle { cells: vec![0; 81], rows: vec![0; 9], columns: vec![0; 9], boxes: vec![0; 9], want, found: 0, mark: 0, tried: 0 };
    for i in 0..9 {
        p.cells[i] = (i as i64 * 2) % 9 + 1;
        p.put(i, p.cells[i]);
    }
    p.solve();
    println!("{} {} {}", p.found, p.tried, p.mark);
}

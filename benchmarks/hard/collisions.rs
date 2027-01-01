struct Plane { x: f64, y: f64, dx: f64, dy: f64 }

fn main() {
    let frames: i64 = std::env::args().nth(1).map_or(10, |a| a.parse().unwrap());
    let mut seed = 42i64;
    let mut next = || {
        seed = (seed * 3877 + 29573) % 139968;
        seed as f64 / 139968.0
    };
    let mut planes = Vec::new();
    for _ in 0..2000 {
        planes.push(Plane { x: next() * 1000.0, y: next() * 1000.0, dx: next() * 8.0 - 4.0, dy: next() * 8.0 - 4.0 });
    }
    let (mut close, mut mark) = (0, 0i64);
    for _ in 0..frames {
        let mut grid: Vec<Vec<usize>> = vec![Vec::new(); 10000];
        for i in 0..planes.len() {
            let p = &mut planes[i];
            p.x += p.dx;
            p.y += p.dy;
            if p.x < 0.0 || p.x >= 1000.0 {
                p.dx = -p.dx;
                p.x += 2.0 * p.dx;
            }
            if p.y < 0.0 || p.y >= 1000.0 {
                p.dy = -p.dy;
                p.y += 2.0 * p.dy;
            }
            let p = &planes[i];
            let (column, row) = ((p.x / 10.0) as usize, (p.y / 10.0) as usize);
            for r in row.max(1) - 1..(row + 2).min(100) {
                for c in column.max(1) - 1..(column + 2).min(100) {
                    for &o in &grid[r * 100 + c] {
                        let (a, b) = (p.x - planes[o].x, p.y - planes[o].y);
                        let d = a * a + b * b;
                        if d < 100.0 {
                            close += 1;
                            mark = (mark + (d * 1000.0) as i64) % 1000003;
                        }
                    }
                }
            }
            grid[row * 100 + column].push(i);
        }
    }
    println!("{} {}", close, mark);
}

struct Node { left: Option<Box<Node>>, right: Option<Box<Node>> }

fn grow(depth: u32) -> Box<Node> {
    if depth == 0 { return Box::new(Node { left: None, right: None }); }
    Box::new(Node { left: Some(grow(depth - 1)), right: Some(grow(depth - 1)) })
}

fn count(node: &Node) -> i64 {
    match (&node.left, &node.right) {
        (Some(l), Some(r)) => 1 + count(l) + count(r),
        _ => 1,
    }
}

fn main() {
    let n: u32 = std::env::args().nth(1).map_or(10, |a| a.parse().unwrap());
    println!("stretch {}", count(&grow(n + 1)));
    let long = grow(n);
    let mut depth = 4;
    while depth <= n {
        let rounds = 1i64 << (n - depth + 4);
        let mut check = 0;
        for _ in 0..rounds { check += count(&grow(depth)); }
        println!("{} trees of depth {}: {}", rounds, depth, check);
        depth += 2;
    }
    println!("long {}", count(&long));
}
